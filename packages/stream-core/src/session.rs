use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use http::{Method, StatusCode};
use http_body_util::BodyExt;
use tokio::sync::{Notify, Semaphore, watch};
use url::Url;

use crate::buffer::{BoundedChunkCache, compute_pinned_chunks};
use crate::container_probe::{PINNED_HEAD_BYTES, PINNED_TAIL_BYTES, inspect_remote_container};

pub(crate) const METADATA_EPOCH_GUARD_DISTANCE: u64 = 16 * 1024 * 1024;
const HOT_START_PIN_WAIT: Duration = Duration::from_millis(2500);
use crate::error::StreamError;
use crate::logger::log_action;
use crate::metrics::{MetricsSnapshot, StreamMetrics};
use crate::probe::{ResourceMetadata, header_string, probe_resource};
use crate::range::{ByteRange, ContentRange};
use crate::retry::RetryPolicy;
use crate::transport::{CustomHeader, HttpTransport};
use crate::url_policy::{UrlPolicy, validate_url};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadRole {
    Playback { epoch: u64 },
    Probe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MemoryBudgetProfile {
    #[default]
    DesktopBalanced,
    Mobile,
    DesktopExtreme,
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub raw_url: String,
    pub custom_headers: Vec<CustomHeader>,
    pub policy: UrlPolicy,
    pub chunk_size: u64,
    pub max_buffer_bytes: u64,
    pub read_ahead_chunks: u64,
    pub max_concurrent_fetches: usize,
    pub retry_policy: RetryPolicy,
    pub hot_start: bool,
    pub hot_start_min_secs: u64,
    pub hot_start_max_secs: u64,
    pub max_rx_bytes_per_sec: u64,
    pub memory_profile: MemoryBudgetProfile,
    pub auto_tune_bitrate: bool,
}

impl SessionConfig {
    pub fn new(raw_url: impl Into<String>) -> Self {
        Self {
            raw_url: raw_url.into(),
            custom_headers: Vec::new(),
            policy: UrlPolicy::default(),
            chunk_size: 1024 * 1024,
            max_buffer_bytes: 3200 * 1024 * 1024,
            read_ahead_chunks: 1600,
            max_concurrent_fetches: 6,
            retry_policy: RetryPolicy::default(),
            hot_start: false,
            hot_start_min_secs: 10,
            hot_start_max_secs: 100,
            max_rx_bytes_per_sec: 0,
            memory_profile: MemoryBudgetProfile::DesktopBalanced,
            auto_tune_bitrate: false,
        }
    }
}

fn compute_hot_start_chunks(
    total_opt: Option<u64>,
    duration_opt: Option<f64>,
    chunk_size: u64,
    min_secs: u64,
    max_secs: u64,
    read_ahead_chunks: u64,
) -> u64 {
    let min_s = min_secs.max(1);
    let max_s = max_secs.max(min_s);
    let csz = chunk_size.max(64 * 1024) as f64;
    let chunks = match (total_opt, duration_opt) {
        (Some(t), Some(d)) if t > 0 && d > 1.0 => {
            let bps = (t as f64) / d;
            let min_c = ((bps * min_s as f64) / csz).ceil().max(4.0);
            let max_c = ((bps * max_s as f64) / csz).ceil().max(min_c);
            (max_c as u64).max(min_c as u64)
        }
        _ => {
            let est_bps = 2_500_000.0;
            let min_c = ((est_bps * min_s as f64) / csz).ceil().max(4.0) as u64;
            let max_c = ((est_bps * max_s as f64) / csz).ceil().max(min_c as f64) as u64;
            80u64.clamp(min_c, max_c)
        }
    };
    chunks.max(4).min(read_ahead_chunks.max(4)).min(600)
}

fn select_adaptive_tuning(
    profile: MemoryBudgetProfile,
    total_opt: Option<u64>,
    duration_opt: Option<f64>,
    default_chunk: u64,
    default_buf: u64,
    default_ahead: u64,
    default_workers: usize,
) -> (u64, u64, u64, usize) {
    let bps = match (total_opt, duration_opt) {
        (Some(t), Some(d)) if t > 0 && d > 1.0 => (t as f64) / d,
        _ => 0.0,
    };

    match profile {
        MemoryBudgetProfile::Mobile => {
            if bps >= 18_750_000.0 {
                (2 * 1024 * 1024, 384 * 1024 * 1024, 128, 8)
            } else {
                (1024 * 1024, 256 * 1024 * 1024, 128, 6)
            }
        }
        MemoryBudgetProfile::DesktopExtreme => (2 * 1024 * 1024, 3200 * 1024 * 1024, 1536, 12),
        MemoryBudgetProfile::DesktopBalanced => {
            if bps >= 25_000_000.0 {
                (2 * 1024 * 1024, 3200 * 1024 * 1024, 1536, 12)
            } else if bps >= 10_000_000.0 {
                (1024 * 1024, 3200 * 1024 * 1024, 3072, 10)
            } else {
                (
                    default_chunk,
                    default_buf.min(3200 * 1024 * 1024),
                    default_ahead.max(3072),
                    default_workers.max(8),
                )
            }
        }
    }
}

struct SessionInner {
    final_url: Url,
    metadata: ResourceMetadata,
    custom_headers: Vec<CustomHeader>,
    transport: HttpTransport,
    cache: Mutex<BoundedChunkCache>,
    metrics: Arc<StreamMetrics>,
    retry_policy: RetryPolicy,
    fetch_permits: Arc<Semaphore>,
    max_workers: usize,
    cancel_tx: watch::Sender<bool>,
    cancel_rx: watch::Receiver<bool>,
    playback_epoch: AtomicU64,
    playback_epoch_tx: watch::Sender<u64>,
    playback_epoch_rx: watch::Receiver<u64>,
    prefetch_cancel: Mutex<Option<watch::Sender<bool>>>,
    prefetch_inflight: Mutex<HashSet<u64>>,
    prefetch_workers: Mutex<(u64, usize)>,
    prefetch_generation: AtomicU64,
    next_prefetch_cursor: AtomicU64,
    last_read_end: Mutex<u64>,
    playhead_byte: AtomicU64,
    read_ahead_chunks: u64,
    hot_start_enabled: bool,
    hot_start_chunks: u64,
    reading_started: AtomicBool,
    sequential_started: AtomicBool,
    sequential_finished: AtomicBool,
    sequential_write_pos: AtomicU64,
    sequential_total_known: AtomicU64,
    sequential_error: Mutex<Option<String>>,
    sequential_staging: Mutex<(u64, Vec<u8>)>,
    sequential_notify: Arc<Notify>,
}

struct PrefetchWorkerGuard {
    session: StreamSession,
    epoch: u64,
}

impl Drop for PrefetchWorkerGuard {
    fn drop(&mut self) {
        let mut guard = self
            .session
            .inner
            .prefetch_workers
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.0 == self.epoch && guard.1 > 0 {
            guard.1 -= 1;
        }
    }
}

#[derive(Clone)]
pub struct StreamSession {
    inner: Arc<SessionInner>,
}

impl StreamSession {
    pub async fn open(config: SessionConfig) -> Result<Self, StreamError> {
        Self::open_with_hint(config, None).await
    }

    pub async fn open_with_hint(
        config: SessionConfig,
        filename_hint: Option<&str>,
    ) -> Result<Self, StreamError> {
        let initial_url = validate_url(&config.raw_url)?;
        let transport = HttpTransport::new(config.policy.clone())?;
        let metrics = Arc::new(StreamMetrics::new(config.max_buffer_bytes));
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let (playback_epoch_tx, playback_epoch_rx) = watch::channel(0u64);

        let mut metadata = probe_resource(
            &transport,
            &initial_url,
            &config.custom_headers,
            &config.retry_policy,
            &metrics,
            &cancel_rx,
        )
        .await?;

        let mut cache = BoundedChunkCache::new(config.chunk_size, config.max_buffer_bytes);
        let head_probe_cap = if config.hot_start {
            256 * 1024
        } else {
            64 * 1024
        };

        let _ = Self::inspect_and_populate_metadata(
            &transport,
            &config.custom_headers,
            &metrics,
            &cancel_rx,
            &mut metadata,
            filename_hint,
            head_probe_cap,
        )
        .await;

        let total_opt = metadata.content_length.filter(|&v| v > 0);
        let (tuned_chunk, tuned_buf, tuned_ahead, tuned_workers) = if config.auto_tune_bitrate {
            select_adaptive_tuning(
                config.memory_profile,
                total_opt,
                metadata.duration_seconds,
                config.chunk_size,
                config.max_buffer_bytes,
                config.read_ahead_chunks,
                config.max_concurrent_fetches,
            )
        } else {
            (
                config.chunk_size,
                config.max_buffer_bytes,
                config.read_ahead_chunks,
                config.max_concurrent_fetches,
            )
        };
        cache.reconfigure(tuned_chunk, tuned_buf);
        metrics.set_buffer_capacity(tuned_buf);
        metrics.set_max_rx_bytes_per_sec(config.max_rx_bytes_per_sec);
        let permits = tuned_workers.clamp(1, 16);

        let csz = cache.chunk_size().max(1);
        let (pinned_head, pinned_tail) = if metadata.is_seekable && metadata.range_verified {
            if let Some(total) = total_opt {
                let (head, tail) = compute_pinned_chunks(total, csz, tuned_buf);
                for &idx in head.iter().chain(tail.iter()) {
                    cache.pin_chunk(idx);
                }
                (head, tail)
            } else {
                cache.pin_chunk(0);
                (vec![0], Vec::new())
            }
        } else {
            for idx in 0..=3 {
                cache.pin_chunk(idx);
            }
            (vec![0, 1, 2, 3], Vec::new())
        };
        let pinned_head_count = pinned_head.len();
        let pinned_tail_count = pinned_tail.len();

        let effective_ahead = tuned_ahead.min(3200);
        let hot_start_chunks = compute_hot_start_chunks(
            total_opt,
            metadata.duration_seconds,
            csz,
            config.hot_start_min_secs,
            config.hot_start_max_secs,
            effective_ahead,
        );
        let hot_ready = config.hot_start
            && ((metadata.is_seekable && metadata.range_verified && total_opt.is_some())
                || !metadata.is_seekable);

        log_action(
            "session",
            &format!(
                "opened url={} len={:?} seekable={} format={:?} dur={:?} vcodec={:?} acodec={:?} title={:?} hot={} hot_chunks={} pinned_head={} pinned_tail={}",
                metadata.final_url_redacted,
                metadata.content_length,
                metadata.is_seekable,
                metadata.container_format,
                metadata.duration_seconds,
                metadata.video_codec,
                metadata.audio_codec,
                metadata.movie_title,
                hot_ready,
                hot_start_chunks,
                pinned_head_count,
                pinned_tail_count
            ),
        );

        let session = Self {
            inner: Arc::new(SessionInner {
                final_url: metadata.final_url.clone(),
                metadata,
                custom_headers: config.custom_headers,
                transport,
                cache: Mutex::new(cache),
                metrics,
                retry_policy: config.retry_policy,
                fetch_permits: Arc::new(Semaphore::new(permits)),
                max_workers: permits,
                cancel_tx,
                cancel_rx,
                playback_epoch: AtomicU64::new(0),
                playback_epoch_tx,
                playback_epoch_rx,
                prefetch_cancel: Mutex::new(None),
                prefetch_inflight: Mutex::new(HashSet::new()),
                prefetch_workers: Mutex::new((0, 0)),
                prefetch_generation: AtomicU64::new(0),
                next_prefetch_cursor: AtomicU64::new(0),
                last_read_end: Mutex::new(0),
                playhead_byte: AtomicU64::new(0),
                read_ahead_chunks: effective_ahead,
                hot_start_enabled: config.hot_start,
                hot_start_chunks,
                reading_started: AtomicBool::new(false),
                sequential_started: AtomicBool::new(false),
                sequential_finished: AtomicBool::new(false),
                sequential_write_pos: AtomicU64::new(0),
                sequential_total_known: AtomicU64::new(total_opt.unwrap_or(0)),
                sequential_error: Mutex::new(None),
                sequential_staging: Mutex::new((0, Vec::new())),
                sequential_notify: Arc::new(Notify::new()),
            }),
        };

        if hot_ready {
            if session.inner.metadata.is_seekable && session.inner.metadata.range_verified {
                if let Some(total) = total_opt {
                    let mut pinned_indices = pinned_head;
                    pinned_indices.extend(pinned_tail);
                    session
                        .prefetch_pinned_chunks(&pinned_indices, total, csz, HOT_START_PIN_WAIT)
                        .await;
                    session.ensure_prefetch_running(0, total, csz, permits);
                }
            } else {
                session.ensure_sequential_feeder();
            }
        }

        Ok(session)
    }

    pub async fn probe_metadata(
        config: SessionConfig,
        filename_hint: Option<&str>,
    ) -> Result<ResourceMetadata, StreamError> {
        let initial_url = validate_url(&config.raw_url)?;
        let transport = HttpTransport::new(config.policy.clone())?;
        let metrics = Arc::new(StreamMetrics::new(config.max_buffer_bytes));
        let (_cancel_tx, cancel_rx) = watch::channel(false);

        let mut metadata = probe_resource(
            &transport,
            &initial_url,
            &config.custom_headers,
            &config.retry_policy,
            &metrics,
            &cancel_rx,
        )
        .await?;

        let _ = Self::inspect_and_populate_metadata(
            &transport,
            &config.custom_headers,
            &metrics,
            &cancel_rx,
            &mut metadata,
            filename_hint,
            256 * 1024,
        )
        .await;

        log_action(
            "probe",
            &format!(
                "probe_only url={} len={:?} seekable={} format={:?} dur={:?} vcodec={:?} acodec={:?}",
                metadata.final_url_redacted,
                metadata.content_length,
                metadata.is_seekable,
                metadata.container_format,
                metadata.duration_seconds,
                metadata.video_codec,
                metadata.audio_codec
            ),
        );

        Ok(metadata)
    }

    async fn inspect_and_populate_metadata(
        transport: &HttpTransport,
        custom_headers: &[CustomHeader],
        metrics: &StreamMetrics,
        cancel_rx: &watch::Receiver<bool>,
        metadata: &mut ResourceMetadata,
        filename_hint: Option<&str>,
        head_cap: u64,
    ) -> Option<Bytes> {
        let total_opt = metadata.content_length;
        let head_bytes = if metadata.is_seekable {
            if let Some(total) = total_opt.filter(|&v| v > 0) {
                let cap = total.min(head_cap.max(1));
                Self::fetch_unvalidated_probe_slice(
                    transport,
                    &metadata.final_url,
                    0,
                    cap - 1,
                    total,
                    custom_headers,
                    metadata.allow_sensitive_headers,
                    metrics,
                    cancel_rx,
                )
                .await
            } else {
                None
            }
        } else {
            None
        };

        let head_slice = head_bytes.as_deref().unwrap_or(&[]);
        let final_url_ref = &metadata.final_url;
        let allow_sensitive = metadata.allow_sensitive_headers;
        let ctype = metadata.content_type.clone();
        let seekable = metadata.is_seekable;
        let effective_hint = metadata
            .display_filename
            .as_deref()
            .filter(|h| h.contains('.'))
            .or(filename_hint);

        let container_meta = inspect_remote_container(
            total_opt,
            seekable,
            ctype.as_deref(),
            effective_hint,
            head_slice,
            |off, len| async move {
                let total = total_opt?;
                if len == 0 || off >= total {
                    return None;
                }
                let capped_len = len.min(total - off).min(512 * 1024);
                let end = off.checked_add(capped_len - 1)?;
                Self::fetch_unvalidated_probe_slice(
                    transport,
                    final_url_ref,
                    off,
                    end,
                    total,
                    custom_headers,
                    allow_sensitive,
                    metrics,
                    cancel_rx,
                )
                .await
                .map(|b| b.to_vec())
            },
        )
        .await;

        metadata.container_format = container_meta.container_format;
        metadata.duration_seconds = container_meta.duration_seconds;
        metadata.video_codec = container_meta.video_codec;
        metadata.audio_codec = container_meta.audio_codec;
        metadata.video_width = container_meta.video_width;
        metadata.video_height = container_meta.video_height;
        metadata.movie_title = container_meta.movie_title;
        metadata.audio_tracks = container_meta.audio_tracks;
        metadata.subtitle_tracks = container_meta.subtitle_tracks;

        head_bytes
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_unvalidated_probe_slice(
        transport: &HttpTransport,
        url: &Url,
        start: u64,
        end: u64,
        total: u64,
        custom_headers: &[CustomHeader],
        allow_sensitive: bool,
        metrics: &StreamMetrics,
        cancel_rx: &watch::Receiver<bool>,
    ) -> Option<Bytes> {
        let range = ByteRange::new(start, end).ok()?;
        let range_header = range.to_http_header();
        let resp = transport
            .execute_with_redirects(
                Method::GET,
                url,
                Some(&range_header),
                None,
                custom_headers,
                allow_sensitive,
                true,
                metrics,
                cancel_rx,
            )
            .await
            .ok()?;
        if resp.status != StatusCode::PARTIAL_CONTENT {
            return None;
        }
        let cr = header_string(&resp.headers, http::header::CONTENT_RANGE)?;
        let expected_len = range.len().ok()?;
        match ContentRange::parse(&cr).ok()? {
            ContentRange::Satisfied {
                start: r_start,
                end: r_end,
                total: r_total,
            } if r_start == start
                && r_end == end
                && r_total.map(|t| t == total).unwrap_or(true)
                && resp.body.len() as u64 == expected_len =>
            {
                Some(resp.body)
            }
            _ => None,
        }
    }

    pub fn metadata(&self) -> &ResourceMetadata {
        &self.inner.metadata
    }

    pub fn metrics_snapshot(&self) -> MetricsSnapshot {
        self.inner.metrics.snapshot()
    }

    pub fn is_cancelled(&self) -> bool {
        *self.inner.cancel_rx.borrow()
    }

    pub fn begin_playback_epoch(&self) -> u64 {
        let next = self
            .inner
            .playback_epoch
            .fetch_add(1, Ordering::SeqCst)
            .wrapping_add(1);
        let _ = self.inner.playback_epoch_tx.send(next);
        next
    }

    pub fn subscribe_playback_epoch(&self) -> watch::Receiver<u64> {
        self.inner.playback_epoch_rx.clone()
    }

    pub fn is_playback_epoch_current(&self, epoch: u64) -> bool {
        self.inner.playback_epoch.load(Ordering::SeqCst) == epoch
    }

    pub fn set_max_rx_bytes_per_sec(&self, bytes_per_sec: u64) {
        self.inner.metrics.set_max_rx_bytes_per_sec(bytes_per_sec);
    }

    pub fn sequential_write_pos(&self) -> u64 {
        self.inner.sequential_write_pos.load(Ordering::Acquire)
    }

    pub fn sequential_total_bytes(&self) -> Option<u64> {
        let v = self.inner.sequential_total_known.load(Ordering::Acquire);
        if v > 0 {
            Some(v)
        } else {
            self.inner.metadata.content_length
        }
    }

    pub fn sequential_can_serve(&self, start: u64) -> bool {
        let pos = self.inner.sequential_write_pos.load(Ordering::Acquire);
        start <= pos.saturating_add(16 * 1024 * 1024)
    }

    pub fn playhead_byte(&self) -> u64 {
        self.inner.playhead_byte.load(Ordering::Relaxed)
    }

    pub fn is_range_cached(&self, start: u64, len: u64) -> bool {
        if len == 0 {
            return true;
        }
        let Some(total) = self.inner.metadata.content_length.filter(|&v| v > 0) else {
            return false;
        };
        if start >= total {
            return false;
        }
        let effective = len.min(total - start);
        let end = start.saturating_add(effective.saturating_sub(1));
        let cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        let csz = cache.chunk_size();
        cache.is_range_cached(start / csz, end / csz)
    }

    pub fn is_metadata_head_or_tail_offset(&self, start: u64) -> bool {
        let Some(total) = self.inner.metadata.content_length.filter(|&v| v > 0) else {
            return false;
        };
        if start >= total {
            return false;
        }
        let ph = self.inner.playhead_byte.load(Ordering::Relaxed);
        let in_head_while_playing_far =
            start < PINNED_HEAD_BYTES && ph >= METADATA_EPOCH_GUARD_DISTANCE;
        let in_tail_while_playing_far = total.saturating_sub(start) <= PINNED_TAIL_BYTES
            && ph.saturating_add(METADATA_EPOCH_GUARD_DISTANCE) < total;
        in_head_while_playing_far || in_tail_while_playing_far
    }

    fn effective_ahead_chunks(&self) -> u64 {
        if self.inner.hot_start_enabled && !self.inner.reading_started.load(Ordering::Relaxed) {
            self.inner.hot_start_chunks
        } else {
            self.inner.read_ahead_chunks
        }
    }

    pub fn cancel(&self) {
        let _ = self.inner.cancel_tx.send(true);
        self.cancel_prefetch();
        self.inner.sequential_notify.notify_waiters();
        let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.clear();
        self.inner.metrics.set_buffered_bytes(0);
        self.inner.metrics.set_ahead_bytes(0);
    }

    pub fn refresh_ping_background(&self) {
        if self.is_cancelled() {
            return;
        }
        let session = self.clone();
        tokio::spawn(async move {
            session
                .inner
                .transport
                .measure_tcp_ping(&session.inner.final_url, &session.inner.metrics)
                .await;
        });
    }

    fn cancel_prefetch(&self) {
        let new_epoch = self
            .inner
            .prefetch_generation
            .fetch_add(1, Ordering::SeqCst)
            .wrapping_add(1);
        {
            let mut inflight = self
                .inner
                .prefetch_inflight
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            inflight.clear();
        }
        {
            let mut workers = self
                .inner
                .prefetch_workers
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *workers = (new_epoch, 0);
        }
        let mut guard = self
            .inner
            .prefetch_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.take() {
            let _ = prev.send(true);
        }
    }

    pub async fn read_range(&self, start: u64, len: u64) -> Result<Bytes, StreamError> {
        let epoch = self.inner.playback_epoch.load(Ordering::SeqCst);
        self.read_range_with_role(start, len, ReadRole::Playback { epoch })
            .await
    }

    pub async fn read_range_with_role(
        &self,
        start: u64,
        len: u64,
        role: ReadRole,
    ) -> Result<Bytes, StreamError> {
        if self.is_cancelled() {
            return Err(StreamError::Cancelled);
        }
        if let ReadRole::Playback { epoch } = role
            && !self.is_playback_epoch_current(epoch)
        {
            return Err(StreamError::Cancelled);
        }
        if !self.inner.metadata.range_verified || !self.inner.metadata.is_seekable {
            return Err(StreamError::NonSeekableResource);
        }
        let is_playback = matches!(role, ReadRole::Playback { .. });
        if is_playback {
            let expanded = !self.inner.reading_started.swap(true, Ordering::SeqCst);
            if expanded {
                self.inner.sequential_notify.notify_waiters();
            }
        }
        if len == 0 {
            return Ok(Bytes::new());
        }
        let total = self
            .inner
            .metadata
            .content_length
            .ok_or(StreamError::NonSeekableResource)?;
        if start >= total {
            return Err(StreamError::RangeNotSatisfiable);
        }

        let remaining = total.saturating_sub(start);
        let effective_len = len.min(remaining);
        let requested_end = start
            .checked_add(effective_len - 1)
            .ok_or(StreamError::IntegerOverflow)?;

        let (chunk_size, all_cached, is_pinned_target) = {
            let cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
            let csz = cache.chunk_size();
            let first = start / csz;
            let last = requested_end / csz;
            let cached = cache.is_range_cached(first, last);
            let far_from_playhead = start
                .abs_diff(self.inner.playhead_byte.load(Ordering::Relaxed))
                > PINNED_HEAD_BYTES;
            let pinned = cache.is_range_pinned(first, last) && far_from_playhead;
            (csz, cached, pinned)
        };

        let first_chunk = start / chunk_size;
        let last_chunk = requested_end / chunk_size;

        if !is_playback {
            let cap = usize::try_from(effective_len).map_err(|_| StreamError::IntegerOverflow)?;
            let mut out = BytesMut::with_capacity(cap.min(8 * 1024 * 1024));
            for chunk_idx in first_chunk..=last_chunk {
                if self.is_cancelled() {
                    return Err(StreamError::Cancelled);
                }
                let chunk_start = chunk_idx
                    .checked_mul(chunk_size)
                    .ok_or(StreamError::IntegerOverflow)?;
                let chunk_end = chunk_start
                    .checked_add(chunk_size - 1)
                    .ok_or(StreamError::IntegerOverflow)?
                    .min(total - 1);
                let chunk_bytes = self
                    .get_or_fetch_chunk(
                        chunk_idx,
                        chunk_start,
                        chunk_end,
                        total,
                        &self.inner.cancel_rx,
                    )
                    .await?;
                let slice_start = start.saturating_sub(chunk_start) as usize;
                let slice_end = (requested_end.min(chunk_end) - chunk_start + 1) as usize;
                if slice_start < slice_end && slice_end <= chunk_bytes.len() {
                    out.extend_from_slice(&chunk_bytes[slice_start..slice_end]);
                }
            }
            return Ok(out.freeze());
        }

        let epoch = match role {
            ReadRole::Playback { epoch } => epoch,
            ReadRole::Probe => unreachable!(),
        };

        if all_cached {
            let cap = usize::try_from(effective_len).map_err(|_| StreamError::IntegerOverflow)?;
            let mut out = BytesMut::with_capacity(cap.min(8 * 1024 * 1024));
            let mut cache_hit_ok = true;
            {
                let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
                for chunk_idx in first_chunk..=last_chunk {
                    let chunk_start = chunk_idx
                        .checked_mul(chunk_size)
                        .ok_or(StreamError::IntegerOverflow)?;
                    let chunk_end = chunk_start
                        .checked_add(chunk_size - 1)
                        .ok_or(StreamError::IntegerOverflow)?
                        .min(total - 1);
                    if let Some(chunk_bytes) = cache.get_chunk(chunk_idx) {
                        let slice_start = start.saturating_sub(chunk_start) as usize;
                        let slice_end = (requested_end.min(chunk_end) - chunk_start + 1) as usize;
                        if slice_start < slice_end && slice_end <= chunk_bytes.len() {
                            out.extend_from_slice(&chunk_bytes[slice_start..slice_end]);
                        }
                    } else {
                        cache_hit_ok = false;
                        break;
                    }
                }
            }
            if !cache_hit_ok {
                return self
                    .read_range_cold_playback(
                        start,
                        requested_end,
                        effective_len,
                        total,
                        chunk_size,
                        first_chunk,
                        last_chunk,
                        is_pinned_target,
                        epoch,
                    )
                    .await;
            }
            if !self.is_playback_epoch_current(epoch) {
                return Err(StreamError::Cancelled);
            }
            if !is_pinned_target {
                {
                    let mut last_end = self
                        .inner
                        .last_read_end
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    *last_end = requested_end.saturating_add(1);
                }
                self.inner.playhead_byte.store(start, Ordering::Relaxed);
                self.evict_behind_playhead(start, total, chunk_size);
                self.ensure_prefetch_running(
                    last_chunk.saturating_add(1),
                    total,
                    chunk_size,
                    self.inner.max_workers,
                );
            }
            return Ok(out.freeze());
        }

        self.read_range_cold_playback(
            start,
            requested_end,
            effective_len,
            total,
            chunk_size,
            first_chunk,
            last_chunk,
            is_pinned_target,
            epoch,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn read_range_cold_playback(
        &self,
        start: u64,
        requested_end: u64,
        effective_len: u64,
        total: u64,
        chunk_size: u64,
        first_chunk: u64,
        last_chunk: u64,
        is_pinned_target: bool,
        epoch: u64,
    ) -> Result<Bytes, StreamError> {
        let disjoint = {
            let mut last_end = self
                .inner
                .last_read_end
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let is_disjoint = *last_end != start;
            if !is_pinned_target {
                *last_end = requested_end.saturating_add(1);
            }
            is_disjoint
        };

        if disjoint && !is_pinned_target && self.is_playback_epoch_current(epoch) {
            self.cancel_prefetch();
            self.inner.playhead_byte.store(start, Ordering::Relaxed);
            self.inner
                .next_prefetch_cursor
                .store(last_chunk.saturating_add(1), Ordering::SeqCst);
            let ramp_workers = self.inner.max_workers.clamp(1, 4);
            self.ensure_prefetch_running(
                last_chunk.saturating_add(1),
                total,
                chunk_size,
                ramp_workers,
            );
        }

        let (local_cancel_tx, local_cancel_rx) = watch::channel(false);
        let mut epoch_watch = self.subscribe_playback_epoch();
        let watcher = if epoch != 0 {
            let cancel_tx = local_cancel_tx.clone();
            let expected = epoch;
            Some(tokio::spawn(async move {
                loop {
                    if *epoch_watch.borrow() != expected {
                        let _ = cancel_tx.send(true);
                        break;
                    }
                    if epoch_watch.changed().await.is_err() {
                        break;
                    }
                }
            }))
        } else {
            None
        };

        let cap = usize::try_from(effective_len).map_err(|_| StreamError::IntegerOverflow)?;
        let mut out = BytesMut::with_capacity(cap.min(8 * 1024 * 1024));

        let read_res: Result<(), StreamError> = async {
            for chunk_idx in first_chunk..=last_chunk {
                if self.is_cancelled() || !self.is_playback_epoch_current(epoch) {
                    return Err(StreamError::Cancelled);
                }
                let chunk_start = chunk_idx
                    .checked_mul(chunk_size)
                    .ok_or(StreamError::IntegerOverflow)?;
                let chunk_end = chunk_start
                    .checked_add(chunk_size - 1)
                    .ok_or(StreamError::IntegerOverflow)?
                    .min(total - 1);

                let chunk_bytes = self
                    .get_or_fetch_chunk(chunk_idx, chunk_start, chunk_end, total, &local_cancel_rx)
                    .await?;

                let slice_start = start.saturating_sub(chunk_start) as usize;
                let slice_end = (requested_end.min(chunk_end) - chunk_start + 1) as usize;
                if slice_start < slice_end && slice_end <= chunk_bytes.len() {
                    out.extend_from_slice(&chunk_bytes[slice_start..slice_end]);
                }
            }
            Ok(())
        }
        .await;

        let _ = local_cancel_tx.send(true);
        if let Some(handle) = watcher {
            handle.abort();
        }
        read_res?;

        if !self.is_playback_epoch_current(epoch) {
            return Err(StreamError::Cancelled);
        }
        if !is_pinned_target {
            self.inner.playhead_byte.store(start, Ordering::Relaxed);
            self.evict_behind_playhead(start, total, chunk_size);
            self.ensure_prefetch_running(
                last_chunk.saturating_add(1),
                total,
                chunk_size,
                self.inner.max_workers,
            );
        }
        Ok(out.freeze())
    }

    pub async fn read_range_into(&self, start: u64, dst: &mut [u8]) -> Result<usize, StreamError> {
        if dst.is_empty() {
            return Ok(0);
        }
        let data = self.read_range(start, dst.len() as u64).await?;
        let copy_len = data.len().min(dst.len());
        dst[..copy_len].copy_from_slice(&data[..copy_len]);
        Ok(copy_len)
    }

    pub fn trim_memory_to(&self, target_bytes: u64) {
        let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.shrink_to(target_bytes);
        self.inner.metrics.set_buffered_bytes(cache.current_bytes());
        let total = self.inner.metadata.content_length.unwrap_or(0);
        let ph = self.inner.playhead_byte.load(Ordering::Relaxed);
        self.update_window_metrics(&cache, ph, total);
    }

    fn update_window_metrics(&self, cache: &BoundedChunkCache, playhead_byte: u64, _total: u64) {
        let ahead = cache.ahead_bytes_from(playhead_byte);
        self.inner.metrics.set_ahead_bytes(ahead);
    }

    fn evict_behind_playhead(&self, playhead_start: u64, total: u64, chunk_size: u64) {
        if total == 0 || chunk_size == 0 {
            return;
        }
        let ph_chunk = playhead_start / chunk_size;
        let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        let cushion_chunks = cache.back_cushion_chunks();
        let min_keep_chunk = ph_chunk.saturating_sub(cushion_chunks);
        if min_keep_chunk > 0 {
            cache.evict_past_window(min_keep_chunk);
            self.inner.metrics.set_buffered_bytes(cache.current_bytes());
        }
        self.update_window_metrics(&cache, playhead_start, total);
    }

    async fn get_or_fetch_chunk(
        &self,
        chunk_idx: u64,
        chunk_start: u64,
        chunk_end: u64,
        total: u64,
        local_cancel: &watch::Receiver<bool>,
    ) -> Result<Bytes, StreamError> {
        {
            let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(hit) = cache.get_chunk(chunk_idx) {
                return Ok(hit);
            }
        }

        let data = self
            .fetch_validated_range_with_retry(
                ByteRange::new(chunk_start, chunk_end)?,
                total,
                local_cancel,
                false,
            )
            .await?;

        {
            let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
            cache.insert_chunk(chunk_idx, data.clone());
            self.inner.metrics.set_buffered_bytes(cache.current_bytes());
        }

        Ok(data)
    }

    fn ensure_prefetch_running(
        &self,
        from_chunk: u64,
        total: u64,
        chunk_size: u64,
        target_workers: usize,
    ) {
        if self.inner.read_ahead_chunks == 0 || self.is_cancelled() || total == 0 || chunk_size == 0
        {
            return;
        }
        let max_chunk_idx = (total.saturating_sub(1)) / chunk_size;
        let ahead_cap = self.effective_ahead_chunks();
        let ph_chunk = self.inner.playhead_byte.load(Ordering::Relaxed) / chunk_size.max(1);
        let upper = max_chunk_idx.min(ph_chunk.saturating_add(ahead_cap));
        if from_chunk > upper {
            return;
        }

        let cur = self.inner.next_prefetch_cursor.load(Ordering::Relaxed);
        if cur < from_chunk || cur > upper {
            self.inner
                .next_prefetch_cursor
                .store(from_chunk, Ordering::SeqCst);
        }

        let has_work = {
            let cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
            if cache.current_bytes() >= (cache.max_bytes().saturating_mul(95) / 100) {
                false
            } else {
                let inflight = self
                    .inner
                    .prefetch_inflight
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                cache
                    .next_uncached_skipping(from_chunk, upper, &inflight)
                    .is_some()
            }
        };
        if !has_work {
            return;
        }

        let local_cancel = {
            let mut guard = self
                .inner
                .prefetch_cancel
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(tx) = guard.as_ref() {
                tx.subscribe()
            } else {
                let (pf_tx, pf_rx) = watch::channel(false);
                *guard = Some(pf_tx);
                pf_rx
            }
        };

        let epoch = self.inner.prefetch_generation.load(Ordering::SeqCst);
        let desired = target_workers.clamp(1, self.inner.max_workers);
        let to_spawn = {
            let mut workers = self
                .inner
                .prefetch_workers
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if workers.0 != epoch {
                *workers = (epoch, 0);
            }
            let avail = desired.saturating_sub(workers.1);
            workers.1 = workers.1.saturating_add(avail);
            avail
        };

        for _ in 0..to_spawn {
            let session = self.clone();
            let worker_cancel = local_cancel.clone();
            let mut main_cancel = self.inner.cancel_rx.clone();
            tokio::spawn(async move {
                let _guard = PrefetchWorkerGuard {
                    session: session.clone(),
                    epoch,
                };
                let mut wc = worker_cancel;
                loop {
                    if *main_cancel.borrow()
                        || *wc.borrow()
                        || session.inner.prefetch_generation.load(Ordering::SeqCst) != epoch
                    {
                        break;
                    }
                    let Some(idx) = session.claim_next_uncached_chunk(total, chunk_size) else {
                        break;
                    };
                    let Some(c_start) = idx.checked_mul(chunk_size) else {
                        session.release_inflight(idx);
                        break;
                    };
                    let c_end = c_start.saturating_add(chunk_size - 1).min(total - 1);
                    let Ok(range) = ByteRange::new(c_start, c_end) else {
                        session.release_inflight(idx);
                        break;
                    };

                    let wc_arg = wc.clone();
                    let res = tokio::select! {
                        _ = main_cancel.changed() => Err(StreamError::Cancelled),
                        _ = wc.changed() => Err(StreamError::Cancelled),
                        r = session.fetch_validated_range_with_retry(range, total, &wc_arg, true) => r,
                    };

                    let mut keep_going = false;
                    match res {
                        Ok(bytes) => {
                            if !(*main_cancel.borrow() || *wc.borrow())
                                && session.inner.prefetch_generation.load(Ordering::SeqCst) == epoch
                            {
                                let mut cache = session
                                    .inner
                                    .cache
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                cache.insert_chunk(idx, bytes);
                                session
                                    .inner
                                    .metrics
                                    .set_buffered_bytes(cache.current_bytes());
                                let ph = session.inner.playhead_byte.load(Ordering::Relaxed);
                                session.update_window_metrics(&cache, ph, total);
                                keep_going = cache.current_bytes()
                                    < (cache.max_bytes().saturating_mul(95) / 100);
                            }
                        }
                        Err(StreamError::Cancelled) => {}
                        Err(_) => {
                            let cur = session.inner.next_prefetch_cursor.load(Ordering::Relaxed);
                            if idx < cur {
                                session
                                    .inner
                                    .next_prefetch_cursor
                                    .store(idx, Ordering::Relaxed);
                            }
                        }
                    }

                    session.release_inflight(idx);
                    if !keep_going {
                        break;
                    }
                }
            });
        }
    }

    fn claim_next_uncached_chunk(&self, total: u64, chunk_size: u64) -> Option<u64> {
        let max_chunk_idx = (total.saturating_sub(1)) / chunk_size.max(1);
        let ph_chunk = self.inner.playhead_byte.load(Ordering::Relaxed) / chunk_size.max(1);
        let ahead_cap = self.effective_ahead_chunks();
        let upper = max_chunk_idx.min(ph_chunk.saturating_add(ahead_cap));
        let floor = if ph_chunk == 0 && !self.inner.reading_started.load(Ordering::Relaxed) {
            0
        } else {
            ph_chunk.saturating_add(1)
        };
        let cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.current_bytes() >= (cache.max_bytes().saturating_mul(95) / 100) {
            return None;
        }
        let mut inflight = self
            .inner
            .prefetch_inflight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let cursor = self.inner.next_prefetch_cursor.load(Ordering::Relaxed);
        let start = if cursor >= floor && cursor <= upper {
            cursor
        } else {
            floor
        };
        let picked = cache
            .next_uncached_skipping(start, upper, &inflight)
            .or_else(|| {
                if start > floor {
                    cache.next_uncached_skipping(floor, start.saturating_sub(1), &inflight)
                } else {
                    None
                }
            })?;
        inflight.insert(picked);
        self.inner
            .next_prefetch_cursor
            .store(picked.saturating_add(1), Ordering::Relaxed);
        Some(picked)
    }

    fn release_inflight(&self, idx: u64) {
        let mut inflight = self
            .inner
            .prefetch_inflight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        inflight.remove(&idx);
    }

    async fn prefetch_pinned_chunks(
        &self,
        indices: &[u64],
        total: u64,
        chunk_size: u64,
        wait_budget: Duration,
    ) {
        let mut handles = Vec::with_capacity(indices.len());
        for &idx in indices {
            if self.is_cancelled() {
                break;
            }
            if let Some(handle) = self.spawn_pinned_chunk(idx, total, chunk_size) {
                handles.push(handle);
            }
        }
        if handles.is_empty() {
            return;
        }
        let mut cancel_rx = self.inner.cancel_rx.clone();
        let wait_all = async move {
            for handle in handles {
                let _ = handle.await;
            }
        };
        let _ = tokio::time::timeout(wait_budget, async {
            tokio::select! {
                _ = cancel_rx.changed() => {}
                _ = wait_all => {}
            }
        })
        .await;
    }

    fn spawn_pinned_chunk(
        &self,
        idx: u64,
        total: u64,
        chunk_size: u64,
    ) -> Option<tokio::task::JoinHandle<()>> {
        if self.is_cancelled() {
            return None;
        }
        {
            let cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
            if cache.contains_chunk(idx) || cache.current_bytes() >= cache.max_bytes() {
                return None;
            }
        }
        {
            let mut inflight = self
                .inner
                .prefetch_inflight
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !inflight.insert(idx) {
                return None;
            }
        }
        let Some(c_start) = idx.checked_mul(chunk_size) else {
            self.release_inflight(idx);
            return None;
        };
        let c_end = c_start.saturating_add(chunk_size - 1).min(total - 1);
        let Ok(range) = ByteRange::new(c_start, c_end) else {
            self.release_inflight(idx);
            return None;
        };
        let session = self.clone();
        let local_cancel = self.inner.cancel_rx.clone();
        let mut main_cancel = self.inner.cancel_rx.clone();
        Some(tokio::spawn(async move {
            if !*main_cancel.borrow() {
                let res = tokio::select! {
                    _ = main_cancel.changed() => Err(StreamError::Cancelled),
                    r = session.fetch_validated_range_with_retry(range, total, &local_cancel, true) => r,
                };
                if let Ok(bytes) = res
                    && !*main_cancel.borrow()
                {
                    let mut cache = session
                        .inner
                        .cache
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    cache.insert_chunk(idx, bytes);
                    session
                        .inner
                        .metrics
                        .set_buffered_bytes(cache.current_bytes());
                    let ph = session.inner.playhead_byte.load(Ordering::Relaxed);
                    session.update_window_metrics(&cache, ph, total);
                }
            }
            session.release_inflight(idx);
        }))
    }

    async fn fetch_validated_range_with_retry(
        &self,
        range: ByteRange,
        expected_total: u64,
        local_cancel: &watch::Receiver<bool>,
        use_prefetch_permit: bool,
    ) -> Result<Bytes, StreamError> {
        let _permit = if use_prefetch_permit {
            let mut lc = local_cancel.clone();
            let permit = tokio::select! {
                p = self.inner.fetch_permits.acquire() => {
                    p.map_err(|_| StreamError::Cancelled)?
                }
                _ = async {
                    let mut mc = self.inner.cancel_rx.clone();
                    let _ = mc.changed().await;
                } => return Err(StreamError::Cancelled),
                _ = lc.changed() => return Err(StreamError::Cancelled),
            };
            Some(permit)
        } else {
            None
        };

        let expected_len = range.len()?;
        let range_hdr = range.to_http_header();
        let if_range = self.inner.metadata.etag.as_deref().or(self
            .inner
            .metadata
            .last_modified
            .as_deref());

        let mut attempt: u32 = 0;
        loop {
            if self.is_cancelled() || *local_cancel.borrow() {
                return Err(StreamError::Cancelled);
            }

            let resp_res = self
                .inner
                .transport
                .execute_with_redirects(
                    Method::GET,
                    &self.inner.final_url,
                    Some(&range_hdr),
                    if_range,
                    &self.inner.custom_headers,
                    self.inner.metadata.allow_sensitive_headers,
                    true,
                    &self.inner.metrics,
                    local_cancel,
                )
                .await;

            match resp_res {
                Ok(resp) => {
                    if resp.status == StatusCode::PARTIAL_CONTENT {
                        let cr_raw = header_string(&resp.headers, http::header::CONTENT_RANGE)
                            .ok_or_else(|| {
                                StreamError::MalformedContentRange(
                                    "missing Content-Range on 206".to_string(),
                                )
                            })?;
                        let cr = ContentRange::parse(&cr_raw)?;
                        let (got_start, got_end, got_total) = match cr {
                            ContentRange::Satisfied { start, end, total } => (start, end, total),
                            ContentRange::Unsatisfied { .. } => {
                                return Err(StreamError::MalformedContentRange(
                                    "unsatisfied Content-Range on 206".to_string(),
                                ));
                            }
                        };
                        if got_start != range.start || got_end != range.end {
                            return Err(StreamError::MalformedContentRange(format!(
                                "expected {}-{}, got {}-{}",
                                range.start, range.end, got_start, got_end
                            )));
                        }
                        if let Some(t) = got_total
                            && t != expected_total
                        {
                            return Err(StreamError::ValidatorChanged);
                        }
                        if (resp.body.len() as u64) != expected_len {
                            return Err(StreamError::MalformedContentRange(
                                "206 body length mismatch".to_string(),
                            ));
                        }
                        self.verify_validators(&resp.headers)?;
                        return Ok(resp.body);
                    }

                    if resp.status == StatusCode::OK {
                        if if_range.is_some() {
                            return Err(StreamError::ValidatorChanged);
                        }
                        return Err(StreamError::RangeIgnored);
                    }

                    if resp.status == StatusCode::RANGE_NOT_SATISFIABLE {
                        return Err(StreamError::RangeNotSatisfiable);
                    }

                    let retry_after = resp
                        .headers
                        .get(http::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok());

                    let err = StreamError::HttpStatus {
                        status: resp.status.as_u16(),
                        reason: resp
                            .status
                            .canonical_reason()
                            .unwrap_or("http error")
                            .to_string(),
                    };

                    if !err.is_retryable() || attempt >= self.inner.retry_policy.max_attempts {
                        return Err(err);
                    }
                    self.inner.metrics.inc_retry();
                    let delay = self
                        .inner
                        .retry_policy
                        .delay_for_attempt(attempt, retry_after);
                    attempt = attempt.saturating_add(1);
                    self.sleep_cancellable(delay, local_cancel).await?;
                }
                Err(err) => {
                    if !err.is_retryable() || attempt >= self.inner.retry_policy.max_attempts {
                        return Err(err);
                    }
                    self.inner.metrics.inc_retry();
                    let delay = self.inner.retry_policy.delay_for_attempt(attempt, None);
                    attempt = attempt.saturating_add(1);
                    self.sleep_cancellable(delay, local_cancel).await?;
                }
            }
        }
    }

    fn verify_validators(&self, headers: &http::HeaderMap) -> Result<(), StreamError> {
        if let Some(expected_etag) = &self.inner.metadata.etag
            && let Some(got_etag) = header_string(headers, http::header::ETAG)
            && &got_etag != expected_etag
        {
            return Err(StreamError::ValidatorChanged);
        }
        if let Some(expected_lm) = &self.inner.metadata.last_modified
            && let Some(got_lm) = header_string(headers, http::header::LAST_MODIFIED)
            && &got_lm != expected_lm
        {
            return Err(StreamError::ValidatorChanged);
        }
        Ok(())
    }

    async fn sleep_cancellable(
        &self,
        delay: std::time::Duration,
        local_cancel: &watch::Receiver<bool>,
    ) -> Result<(), StreamError> {
        let mut mc = self.inner.cancel_rx.clone();
        let mut lc = local_cancel.clone();
        tokio::select! {
            _ = tokio::time::sleep(delay) => Ok(()),
            _ = mc.changed() => Err(StreamError::Cancelled),
            _ = lc.changed() => Err(StreamError::Cancelled),
        }
    }

    fn ensure_sequential_feeder(&self) {
        if self.inner.sequential_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let session = self.clone();
        tokio::spawn(async move {
            let res = session
                .inner
                .transport
                .open_stream_with_redirects(
                    &session.inner.final_url,
                    None,
                    &session.inner.custom_headers,
                    session.inner.metadata.allow_sensitive_headers,
                    &session.inner.metrics,
                    &session.inner.cancel_rx,
                )
                .await;

            let mut stream_resp = match res {
                Ok(r) => r,
                Err(e) => {
                    let mut err_guard = session
                        .inner
                        .sequential_error
                        .lock()
                        .unwrap_or_else(|x| x.into_inner());
                    *err_guard = Some(e.to_string());
                    session
                        .inner
                        .sequential_finished
                        .store(true, Ordering::Release);
                    session.inner.sequential_notify.notify_waiters();
                    return;
                }
            };

            if stream_resp.status != StatusCode::OK
                && stream_resp.status != StatusCode::PARTIAL_CONTENT
            {
                let mut err_guard = session
                    .inner
                    .sequential_error
                    .lock()
                    .unwrap_or_else(|x| x.into_inner());
                *err_guard = Some(format!(
                    "HTTP {}: {}",
                    stream_resp.status.as_u16(),
                    stream_resp
                        .status
                        .canonical_reason()
                        .unwrap_or("http error")
                ));
                session
                    .inner
                    .sequential_finished
                    .store(true, Ordering::Release);
                session.inner.sequential_notify.notify_waiters();
                return;
            }

            if session.inner.sequential_total_known.load(Ordering::Acquire) == 0
                && let Some(len) = header_string(&stream_resp.headers, http::header::CONTENT_LENGTH)
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .filter(|&v| v > 0)
            {
                session
                    .inner
                    .sequential_total_known
                    .store(len, Ordering::Release);
            }

            let csz = {
                let cache = session
                    .inner
                    .cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                cache.chunk_size().max(1) as usize
            };
            let mut cancel_rx = session.inner.cancel_rx.clone();
            let mut written_total: u64 = 0;

            loop {
                if *cancel_rx.borrow() {
                    break;
                }

                let frame_opt = tokio::select! {
                    _ = cancel_rx.changed() => break,
                    f = stream_resp.body.frame() => f,
                };

                let Some(frame_res) = frame_opt else {
                    let mut flush_idx: u64 = 0;
                    {
                        let mut staging = session
                            .inner
                            .sequential_staging
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let mut cache = session
                            .inner
                            .cache
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        if !staging.1.is_empty() {
                            flush_idx = staging.0;
                            let rem = std::mem::take(&mut staging.1);
                            if flush_idx <= 3 {
                                cache.pin_chunk(flush_idx);
                            }
                            cache.insert_chunk(flush_idx, Bytes::from(rem));
                            staging.0 = staging.0.saturating_add(1);
                        }
                        session
                            .inner
                            .metrics
                            .set_buffered_bytes(cache.current_bytes());
                        let ph = session.inner.playhead_byte.load(Ordering::Relaxed);
                        session.update_window_metrics(&cache, ph, written_total);
                    }
                    let _ = flush_idx;
                    if session.inner.sequential_total_known.load(Ordering::Acquire) == 0
                        && written_total > 0
                    {
                        session
                            .inner
                            .sequential_total_known
                            .store(written_total, Ordering::Release);
                    }
                    break;
                };

                let frame = match frame_res {
                    Ok(f) => f,
                    Err(e) => {
                        let mut err_guard = session
                            .inner
                            .sequential_error
                            .lock()
                            .unwrap_or_else(|x| x.into_inner());
                        *err_guard = Some(format!("upstream stream read failed: {e}"));
                        break;
                    }
                };

                let Some(data) = frame.data_ref() else {
                    continue;
                };
                if data.is_empty() {
                    continue;
                }

                let len_u64 = data.len() as u64;
                session.inner.metrics.add_rx(len_u64);
                if session
                    .inner
                    .metrics
                    .throttle_rx(len_u64, &cancel_rx)
                    .await
                    .is_err()
                {
                    break;
                }

                let current_stage_idx = {
                    let mut staging = session
                        .inner
                        .sequential_staging
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let mut cache = session
                        .inner
                        .cache
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    staging.1.extend_from_slice(data);
                    while staging.1.len() >= csz {
                        let chunk_vec: Vec<u8> = staging.1.drain(..csz).collect();
                        let done_idx = staging.0;
                        staging.0 = staging.0.saturating_add(1);
                        if done_idx <= 3 {
                            cache.pin_chunk(done_idx);
                        }
                        cache.insert_chunk(done_idx, Bytes::from(chunk_vec));
                    }
                    let ph = session.inner.playhead_byte.load(Ordering::Relaxed);
                    let ph_chunk = ph / (csz as u64);
                    let cushion = cache.back_cushion_chunks();
                    cache.evict_past_window(ph_chunk.saturating_sub(cushion));
                    let total_buf = cache.current_bytes().saturating_add(staging.1.len() as u64);
                    session.inner.metrics.set_buffered_bytes(total_buf);
                    let ahead = cache
                        .ahead_bytes_from(ph)
                        .saturating_add(staging.1.len() as u64);
                    session.inner.metrics.set_ahead_bytes(ahead);
                    staging.0
                };

                written_total = written_total.saturating_add(len_u64);
                session
                    .inner
                    .sequential_write_pos
                    .store(written_total, Ordering::Release);
                session.inner.sequential_notify.notify_waiters();

                loop {
                    if *cancel_rx.borrow() {
                        break;
                    }
                    let ph_chunk =
                        session.inner.playhead_byte.load(Ordering::Relaxed) / (csz as u64);
                    let ahead_cap = session.effective_ahead_chunks().max(8);
                    if current_stage_idx <= ph_chunk.saturating_add(ahead_cap) {
                        break;
                    }
                    tokio::select! {
                        _ = cancel_rx.changed() => break,
                        _ = session.inner.sequential_notify.notified() => {}
                        _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                    }
                }
            }

            session
                .inner
                .sequential_finished
                .store(true, Ordering::Release);
            session.inner.sequential_notify.notify_waiters();
        });
    }

    pub async fn read_sequential_bridge_range(
        &self,
        start: u64,
        len: u64,
    ) -> Result<Bytes, StreamError> {
        if self.is_cancelled() {
            return Err(StreamError::Cancelled);
        }
        if !self.inner.reading_started.swap(true, Ordering::SeqCst) {
            self.inner.sequential_notify.notify_waiters();
        }
        self.read_sequential_range(start, len).await
    }

    async fn read_sequential_range(&self, start: u64, len: u64) -> Result<Bytes, StreamError> {
        if len == 0 {
            return Ok(Bytes::new());
        }
        if let Some(total) = self.sequential_total_bytes()
            && start >= total
        {
            return Err(StreamError::RangeNotSatisfiable);
        }
        let pos_now = self.inner.sequential_write_pos.load(Ordering::Acquire);
        if start > pos_now.saturating_add(16 * 1024 * 1024) {
            return Err(StreamError::NonSeekableResource);
        }

        self.ensure_sequential_feeder();

        let mut cancel_rx = self.inner.cancel_rx.clone();
        loop {
            if self.is_cancelled() {
                return Err(StreamError::Cancelled);
            }
            let pos = self.inner.sequential_write_pos.load(Ordering::Acquire);
            let finished = self.inner.sequential_finished.load(Ordering::Acquire);

            if pos > start {
                let target_end = start.saturating_add(len).min(pos);
                let out_res = {
                    let staging = self
                        .inner
                        .sequential_staging
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
                    let csz = cache.chunk_size().max(1);
                    let first_chunk = start / csz;
                    let last_chunk = target_end.saturating_sub(1) / csz;
                    let mut out = BytesMut::with_capacity((target_end - start) as usize);
                    let mut missing = false;

                    for cidx in first_chunk..=last_chunk {
                        let c_start = cidx * csz;
                        let slice_start = start.saturating_sub(c_start) as usize;
                        if cidx == staging.0 {
                            let c_end = c_start + staging.1.len() as u64;
                            let want_end = target_end.min(c_end);
                            let slice_end = (want_end - c_start) as usize;
                            if slice_start < slice_end && slice_end <= staging.1.len() {
                                out.extend_from_slice(&staging.1[slice_start..slice_end]);
                            }
                        } else if let Some(chunk_bytes) = cache.get_chunk(cidx) {
                            let c_end = c_start + chunk_bytes.len() as u64;
                            let want_end = target_end.min(c_end);
                            let slice_end = (want_end - c_start) as usize;
                            if slice_start < slice_end && slice_end <= chunk_bytes.len() {
                                out.extend_from_slice(&chunk_bytes[slice_start..slice_end]);
                            }
                        } else {
                            missing = true;
                            break;
                        }
                    }

                    if missing {
                        Err(StreamError::NonSeekableResource)
                    } else {
                        let ph_chunk = start / csz;
                        let cushion = cache.back_cushion_chunks();
                        cache.evict_past_window(ph_chunk.saturating_sub(cushion));
                        let total_buf =
                            cache.current_bytes().saturating_add(staging.1.len() as u64);
                        self.inner.metrics.set_buffered_bytes(total_buf);
                        let ahead = cache
                            .ahead_bytes_from(start)
                            .saturating_add(staging.1.len() as u64);
                        self.inner.metrics.set_ahead_bytes(ahead);
                        Ok(out.freeze())
                    }
                };

                self.inner.playhead_byte.store(start, Ordering::Relaxed);
                self.inner.sequential_notify.notify_waiters();
                return out_res;
            }

            if finished {
                let err_opt = self
                    .inner
                    .sequential_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                if let Some(err) = err_opt {
                    return Err(StreamError::Network(err));
                }
                if start == pos {
                    return Ok(Bytes::new());
                }
                return Err(StreamError::RangeNotSatisfiable);
            }

            tokio::select! {
                _ = cancel_rx.changed() => return Err(StreamError::Cancelled),
                _ = self.inner.sequential_notify.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(50)) => {}
            }
        }
    }
}
