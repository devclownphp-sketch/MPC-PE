use std::collections::HashSet;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::{HeaderMap, HeaderValue, Method, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use pe_hls::dash::{DashManifest, expand_segment_template, parse_dash_mpd, pick_best_dash_video};
use pe_hls::{
    HlsPlaylist, HlsVariant, MediaPlaylist, QualityPreference, parse_hls, pick_best_variant,
    pick_variant_by_preference,
};
use pe_types::HdrMetadataKind;
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, mpsc, watch};
use url::Url;

use crate::error::StreamError;
use crate::logger::log_action;
use crate::metrics::StreamMetrics;
use crate::probe::ResourceMetadata;
use crate::transport::{CustomHeader, HttpTransport};
use crate::url_policy::{UrlPolicy, redact_url, validate_url};

const MAX_ADAPTIVE_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_ADAPTIVE_SEGMENT_BYTES: usize = 64 * 1024 * 1024;

type BoxedAdaptiveBody = Box<dyn Body<Data = Bytes, Error = std::io::Error> + Send + Unpin>;

struct AdaptiveChannelBody {
    rx: mpsc::Receiver<Result<Frame<Bytes>, std::io::Error>>,
}

impl Body for AdaptiveChannelBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        Pin::new(&mut self.rx).poll_recv(cx)
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::default()
    }
}

struct FullAdaptiveBody(Full<Bytes>);

impl Body for FullAdaptiveBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match Pin::new(&mut self.0).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => Poll::Ready(Some(Ok(frame))),
            Poll::Ready(Some(Err(e))) => match e {},
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }

    fn size_hint(&self) -> SizeHint {
        self.0.size_hint()
    }
}

fn full_adaptive(bytes: impl Into<Bytes>) -> BoxedAdaptiveBody {
    Box::new(FullAdaptiveBody(Full::new(bytes.into())))
}

pub fn is_adaptive_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    let lower = parsed.path().to_ascii_lowercase();
    lower.ends_with(".m3u8") || lower.ends_with(".m3u") || lower.ends_with(".mpd")
}

#[derive(Clone)]
pub struct AdaptiveBridgeConfig {
    pub url: String,
    pub headers: Vec<CustomHeader>,
    pub policy: UrlPolicy,
    pub max_rx_bytes_per_sec: u64,
}

#[derive(Clone)]
struct AdaptiveState {
    transport: HttpTransport,
    manifest_url: Url,
    headers: Vec<CustomHeader>,
    metrics: Arc<StreamMetrics>,
    is_dash: bool,
    master_variants: Vec<HlsVariant>,
    initial_media: Option<MediaPlaylist>,
    initial_dash: Option<DashManifest>,
    is_fmp4: bool,
    max_rx_bps: Arc<AtomicU64>,
    target_max_height: Arc<AtomicU64>,
    buffered_bytes: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
    stream_token: String,
    control_token: String,
    bound_addr: SocketAddr,
    safe_filename: String,
    shutdown_tx: watch::Sender<bool>,
}

pub struct AdaptiveBridge {
    state: Arc<AdaptiveState>,
    metadata: ResourceMetadata,
    shutdown_rx: watch::Receiver<bool>,
    join_handle: Option<tokio::task::JoinHandle<()>>,
}

impl AdaptiveBridge {
    pub async fn start(cfg: AdaptiveBridgeConfig) -> Result<Self, StreamError> {
        let manifest_url = validate_url(&cfg.url)?;
        let transport = HttpTransport::new(cfg.policy.clone())?;
        let metrics = Arc::new(StreamMetrics::new(MAX_ADAPTIVE_SEGMENT_BYTES as u64));
        metrics.set_max_rx_bytes_per_sec(cfg.max_rx_bytes_per_sec);
        transport.measure_tcp_ping(&manifest_url, &metrics).await;

        let (final_url, body_bytes, content_type) = fetch_bytes_capped(
            &transport,
            &manifest_url,
            &cfg.headers,
            None,
            MAX_ADAPTIVE_MANIFEST_BYTES,
            &metrics,
        )
        .await?;
        let body_text = String::from_utf8_lossy(&body_bytes).to_string();
        let lower_path = final_url.path().to_ascii_lowercase();
        let lower_ct = content_type.to_ascii_lowercase();
        let is_dash = lower_path.ends_with(".mpd")
            || lower_ct.contains("dash+xml")
            || body_text.contains("<MPD");

        let mut master_variants = Vec::new();
        let mut initial_media = None;
        let mut initial_dash = None;
        let mut is_fmp4 = false;
        let mut duration_secs: Option<f64> = None;
        let mut width: Option<u32> = None;
        let mut height: Option<u32> = None;
        let mut video_codec: Option<String> = None;
        let mut container_label = "MPEG-TS".to_string();
        let mut safe_ext = "ts";

        if is_dash {
            let dash = parse_dash_mpd(&body_text, Some(&final_url))
                .map_err(|e| StreamError::InvalidRequest(format!("DASH parse failed: {e}")))?;
            if let Some(best) = pick_best_dash_video(&dash, max_bps_opt(cfg.max_rx_bytes_per_sec)) {
                width = best.resolution.map(|r| r.width);
                height = best.resolution.map(|r| r.height);
                video_codec = best.codecs.clone();
                if best.initialization_url.is_some()
                    || best.mime_type.as_deref().unwrap_or("").contains("mp4")
                {
                    is_fmp4 = true;
                    container_label = "DASH fMP4".to_string();
                    safe_ext = "mp4";
                } else {
                    container_label = "DASH".to_string();
                }
            }
            duration_secs = dash.media_presentation_duration_secs;
            initial_dash = Some(dash);
        } else {
            match parse_hls(&body_text, Some(&final_url))
                .map_err(|e| StreamError::InvalidRequest(format!("HLS parse failed: {e}")))?
            {
                HlsPlaylist::Master(master) => {
                    if let Some(best) =
                        pick_best_variant(&master.variants, max_bps_opt(cfg.max_rx_bytes_per_sec))
                    {
                        width = best.resolution.map(|r| r.width);
                        height = best.resolution.map(|r| r.height);
                        video_codec = best.codecs.clone();
                        let v_url = validate_url(&best.url)?;
                        let (vm_url, vm_bytes, _) = fetch_bytes_capped(
                            &transport,
                            &v_url,
                            &cfg.headers,
                            None,
                            MAX_ADAPTIVE_MANIFEST_BYTES,
                            &metrics,
                        )
                        .await?;
                        let vm_text = String::from_utf8_lossy(&vm_bytes);
                        if let Ok(HlsPlaylist::Media(media)) = parse_hls(&vm_text, Some(&vm_url)) {
                            if media.init_map_url.is_some() {
                                is_fmp4 = true;
                                container_label = "HLS fMP4".to_string();
                                safe_ext = "mp4";
                            } else {
                                container_label = "HLS MPEG-TS".to_string();
                            }
                            if media.is_vod_or_ended && media.total_duration_secs > 0.0 {
                                duration_secs = Some(media.total_duration_secs);
                            }
                            initial_media = Some(media);
                        }
                    }
                    master_variants = master.variants;
                }
                HlsPlaylist::Media(media) => {
                    if media.init_map_url.is_some() {
                        is_fmp4 = true;
                        container_label = "HLS fMP4".to_string();
                        safe_ext = "mp4";
                    } else {
                        container_label = "HLS MPEG-TS".to_string();
                    }
                    if media.is_vod_or_ended && media.total_duration_secs > 0.0 {
                        duration_secs = Some(media.total_duration_secs);
                    }
                    initial_media = Some(media);
                }
            }
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| StreamError::Internal(format!("adaptive bridge bind failed: {e}")))?;
        let bound_addr = listener
            .local_addr()
            .map_err(|e| StreamError::Internal(format!("adaptive bridge addr failed: {e}")))?;

        let stream_token = generate_hex_token_256()?;
        let control_token = generate_hex_token_256()?;
        let safe_filename = format!("adaptive_stream.{safe_ext}");
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let metadata = ResourceMetadata {
            final_url_redacted: redact_url(&final_url),
            content_length: None,
            content_type: Some(if is_fmp4 {
                "video/mp4".to_string()
            } else {
                "video/mp2t".to_string()
            }),
            accept_ranges_bytes: false,
            range_verified: false,
            is_seekable: false,
            etag: None,
            last_modified: None,
            container_format: Some(container_label),
            duration_seconds: duration_secs,
            video_codec,
            audio_codec: None,
            video_width: width,
            video_height: height,
            movie_title: None,
            display_filename: Some(safe_filename.clone()),
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            final_url: final_url.clone(),
            allow_sensitive_headers: false,
        };

        let state = Arc::new(AdaptiveState {
            transport,
            manifest_url: final_url,
            headers: cfg.headers,
            metrics,
            is_dash,
            master_variants,
            initial_media,
            initial_dash,
            is_fmp4,
            max_rx_bps: Arc::new(AtomicU64::new(cfg.max_rx_bytes_per_sec)),
            target_max_height: Arc::new(AtomicU64::new(0)),
            buffered_bytes: Arc::new(AtomicU64::new(0)),
            cancelled: Arc::new(AtomicBool::new(false)),
            stream_token,
            control_token,
            bound_addr,
            safe_filename,
            shutdown_tx,
        });

        log_action(
            "adaptive",
            &format!(
                "listening addr={} file={} is_dash={} fmp4={}",
                bound_addr, state.safe_filename, state.is_dash, state.is_fmp4
            ),
        );

        let accept_state = Arc::clone(&state);
        let mut accept_shutdown = shutdown_rx.clone();
        let conn_sem = Arc::new(Semaphore::new(16));

        let join_handle = tokio::spawn(async move {
            loop {
                if *accept_shutdown.borrow() {
                    break;
                }
                let accepted = tokio::select! {
                    _ = accept_shutdown.changed() => break,
                    res = listener.accept() => res,
                };
                let Ok((tcp, peer)) = accepted else {
                    continue;
                };
                if !peer.ip().is_loopback() {
                    continue;
                }
                let Ok(permit) = Arc::clone(&conn_sem).try_acquire_owned() else {
                    continue;
                };
                let svc_state = Arc::clone(&accept_state);
                let mut conn_shutdown = accept_state.shutdown_tx.subscribe();
                let _ = tcp.set_nodelay(true);
                tokio::spawn(async move {
                    let _permit = permit;
                    let io = TokioIo::new(tcp);
                    let service = service_fn(move |req| {
                        let st = Arc::clone(&svc_state);
                        async move { Ok::<_, std::convert::Infallible>(handle_req(st, req).await) }
                    });
                    let conn = hyper::server::conn::http1::Builder::new()
                        .max_buf_size(64 * 1024)
                        .serve_connection(io, service);
                    tokio::pin!(conn);
                    tokio::select! {
                        _ = conn.as_mut() => {}
                        _ = conn_shutdown.changed() => {
                            conn.as_mut().graceful_shutdown();
                        }
                    }
                });
            }
        });

        Ok(Self {
            state,
            metadata,
            shutdown_rx,
            join_handle: Some(join_handle),
        })
    }

    pub fn bridge_url(&self) -> String {
        format!(
            "http://{}/s/{}/{}",
            self.state.bound_addr, self.state.stream_token, self.state.safe_filename
        )
    }

    pub fn control_url(&self) -> String {
        format!("http://{}/control", self.state.bound_addr)
    }

    pub fn control_token(&self) -> &str {
        &self.state.control_token
    }

    pub fn metadata(&self) -> &ResourceMetadata {
        &self.metadata
    }

    pub async fn wait_for_shutdown(&mut self) {
        while !*self.shutdown_rx.borrow() {
            if self.shutdown_rx.changed().await.is_err() {
                break;
            }
        }
    }

    pub async fn shutdown(mut self) {
        self.state.cancelled.store(true, Ordering::Release);
        let _ = self.state.shutdown_tx.send(true);
        if let Some(h) = self.join_handle.take() {
            let _ = h.await;
        }
    }
}

async fn handle_req(
    state: Arc<AdaptiveState>,
    req: Request<Incoming>,
) -> Response<BoxedAdaptiveBody> {
    if !valid_host(req.headers(), state.bound_addr) {
        return text_resp(StatusCode::FORBIDDEN, "forbidden host");
    }
    if req
        .headers()
        .get(http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| !v.trim().is_empty())
    {
        return text_resp(StatusCode::FORBIDDEN, "cross-origin forbidden");
    }

    let path = req.uri().path();
    if path == "/control/status" && *req.method() == Method::GET {
        if !valid_control_token(&state, req.headers()) {
            return text_resp(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        state
            .metrics
            .set_buffered_bytes(state.buffered_bytes.load(Ordering::Relaxed));
        let snap = state.metrics.snapshot();
        let json = serde_json::to_vec(&snap).unwrap_or_default();
        return Response::builder()
            .status(StatusCode::OK)
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(full_adaptive(json))
            .unwrap();
    }
    if path == "/control/throttle" && *req.method() == Method::POST {
        if !valid_control_token(&state, req.headers()) {
            return text_resp(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        if let Some(bps) = parse_bps_query(req.uri().query()) {
            state.max_rx_bps.store(bps, Ordering::Relaxed);
            state.metrics.set_max_rx_bytes_per_sec(bps);
            return text_resp(StatusCode::OK, "ok");
        }
        return text_resp(StatusCode::BAD_REQUEST, "invalid bps");
    }
    if path == "/control/qualities" && *req.method() == Method::GET {
        if !valid_control_token(&state, req.headers()) {
            return text_resp(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        let current_raw = state.target_max_height.load(Ordering::Relaxed);
        let variants = state
            .master_variants
            .iter()
            .map(|v| QualityVariantInfo {
                width: v.resolution.map(|r| r.width),
                height: v.resolution.map(|r| r.height),
                bandwidth: v.bandwidth,
                video_range: hdr_kind_label(v.video_range),
            })
            .collect();
        let payload = QualitiesResponse {
            mode: quality_mode_label(current_raw),
            variants,
        };
        let json = serde_json::to_vec(&payload).unwrap_or_default();
        return Response::builder()
            .status(StatusCode::OK)
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(full_adaptive(json))
            .unwrap();
    }
    if path == "/control/quality" && *req.method() == Method::POST {
        if !valid_control_token(&state, req.headers()) {
            return text_resp(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        if let Some(code) = parse_quality_mode_query(req.uri().query()) {
            state.target_max_height.store(code, Ordering::Relaxed);
            return text_resp(StatusCode::OK, "ok");
        }
        return text_resp(StatusCode::BAD_REQUEST, "invalid quality mode");
    }
    if path == "/control/stop" && *req.method() == Method::POST {
        if !valid_control_token(&state, req.headers()) {
            return text_resp(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        state.cancelled.store(true, Ordering::Release);
        let _ = state.shutdown_tx.send(true);
        return text_resp(StatusCode::OK, "stopping");
    }

    let expected_prefix = format!("/s/{}/", state.stream_token);
    if !path.starts_with(&expected_prefix) {
        return text_resp(StatusCode::NOT_FOUND, "not found");
    }
    let content_type = if state.is_fmp4 {
        "video/mp4"
    } else {
        "video/mp2t"
    };
    if *req.method() == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(http::header::CONTENT_TYPE, content_type)
            .header(http::header::ACCEPT_RANGES, "none")
            .body(full_adaptive(Bytes::new()))
            .unwrap();
    }
    if *req.method() != Method::GET {
        return text_resp(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
    }

    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, std::io::Error>>(16);
    let feeder_state = Arc::clone(&state);
    tokio::spawn(async move {
        if feeder_state.is_dash {
            feed_dash(feeder_state, tx).await;
        } else {
            feed_hls(feeder_state, tx).await;
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, content_type)
        .header(http::header::ACCEPT_RANGES, "none")
        .header(http::header::CACHE_CONTROL, "no-store")
        .body(Box::new(AdaptiveChannelBody { rx }) as BoxedAdaptiveBody)
        .unwrap()
}

async fn feed_hls(
    state: Arc<AdaptiveState>,
    tx: mpsc::Sender<Result<Frame<Bytes>, std::io::Error>>,
) {
    let mut seen_seqs: HashSet<u64> = HashSet::new();
    let mut init_sent = false;
    let mut throughput_bps_ema: f64 = 0.0;
    let mut last_target_quality = state.target_max_height.load(Ordering::Relaxed);
    let mut first_media = if last_target_quality == 0 {
        state.initial_media.clone()
    } else {
        None
    };

    let mut active_variant_url = if !state.master_variants.is_empty() {
        pick_variant_by_preference(
            &state.master_variants,
            decode_quality_pref(last_target_quality),
            max_bps_opt(state.max_rx_bps.load(Ordering::Relaxed)),
        )
        .and_then(|v| validate_url(&v.url).ok())
        .unwrap_or_else(|| state.manifest_url.clone())
    } else {
        state.manifest_url.clone()
    };

    loop {
        if state.cancelled.load(Ordering::Acquire) || tx.is_closed() {
            break;
        }

        let media = if let Some(cached) = first_media.take() {
            cached
        } else {
            if !state.is_fmp4 && state.master_variants.len() > 1 {
                let current_target = state.target_max_height.load(Ordering::Relaxed);
                let quality_changed = current_target != last_target_quality;
                if quality_changed || throughput_bps_ema > 0.0 {
                    let pref = decode_quality_pref(current_target);
                    let user_cap = max_bps_opt(state.max_rx_bps.load(Ordering::Relaxed));
                    let cap = if pref == QualityPreference::Auto && throughput_bps_ema > 0.0 {
                        let ema_cap = (throughput_bps_ema * 0.85) as u64;
                        Some(user_cap.map(|u| u.min(ema_cap)).unwrap_or(ema_cap))
                    } else {
                        user_cap
                    };
                    if let Some(best) =
                        pick_variant_by_preference(&state.master_variants, pref, cap)
                        && let Ok(u) = validate_url(&best.url)
                    {
                        active_variant_url = u;
                    }
                    last_target_quality = current_target;
                }
            }
            let Ok((m_url, m_bytes, _)) = fetch_bytes_capped(
                &state.transport,
                &active_variant_url,
                &state.headers,
                None,
                MAX_ADAPTIVE_MANIFEST_BYTES,
                &state.metrics,
            )
            .await
            else {
                break;
            };
            let m_text = String::from_utf8_lossy(&m_bytes);
            let Ok(HlsPlaylist::Media(media)) = parse_hls(&m_text, Some(&m_url)) else {
                break;
            };
            media
        };

        if !init_sent {
            if let Some(ref init_raw) = media.init_map_url
                && let Ok(init_url) = validate_url(init_raw)
                && let Ok((_, init_bytes, _)) = fetch_bytes_capped(
                    &state.transport,
                    &init_url,
                    &state.headers,
                    None,
                    MAX_ADAPTIVE_SEGMENT_BYTES,
                    &state.metrics,
                )
                .await
            {
                let len = init_bytes.len() as u64;
                state.buffered_bytes.fetch_add(len, Ordering::Relaxed);
                if tx.send(Ok(Frame::data(init_bytes))).await.is_err() {
                    break;
                }
                state.metrics.add_tx(len);
            }
            init_sent = true;
        }

        let mut sent_any = false;
        let mut last_byte_end = 0u64;
        for seg in &media.segments {
            if state.cancelled.load(Ordering::Acquire) || tx.is_closed() {
                return;
            }
            if !seen_seqs.insert(seg.sequence) {
                continue;
            }
            let range_hdr = seg.byte_range.as_ref().map(|br| {
                let start = br.offset.unwrap_or(last_byte_end);
                let end = start.saturating_add(br.length).saturating_sub(1);
                last_byte_end = end.saturating_add(1);
                format!("bytes={start}-{end}")
            });
            let Ok(seg_url) = validate_url(&seg.url) else {
                continue;
            };
            let t0 = Instant::now();
            let Ok((_, seg_bytes, _)) = fetch_bytes_capped(
                &state.transport,
                &seg_url,
                &state.headers,
                range_hdr.as_deref(),
                MAX_ADAPTIVE_SEGMENT_BYTES,
                &state.metrics,
            )
            .await
            else {
                return;
            };
            let elapsed = t0.elapsed().as_secs_f64().max(0.001);
            let bps = (seg_bytes.len() as f64 * 8.0) / elapsed;
            throughput_bps_ema = if throughput_bps_ema <= 0.0 {
                bps
            } else {
                throughput_bps_ema * 0.6 + bps * 0.4
            };
            let len = seg_bytes.len() as u64;
            state.buffered_bytes.fetch_add(len, Ordering::Relaxed);
            if tx.send(Ok(Frame::data(seg_bytes))).await.is_err() {
                return;
            }
            state.metrics.add_tx(len);
            sent_any = true;
        }

        if media.is_vod_or_ended {
            break;
        }
        let wait_secs = media.target_duration_secs.unwrap_or(4.0).clamp(1.0, 10.0)
            * if sent_any { 0.5 } else { 0.75 };
        tokio::time::sleep(Duration::from_secs_f64(wait_secs)).await;
    }
}

async fn feed_dash(
    state: Arc<AdaptiveState>,
    tx: mpsc::Sender<Result<Frame<Bytes>, std::io::Error>>,
) {
    let Some(ref dash) = state.initial_dash else {
        return;
    };
    let Some(rep) =
        pick_best_dash_video(dash, max_bps_opt(state.max_rx_bps.load(Ordering::Relaxed)))
    else {
        return;
    };

    if let Some(ref init_raw) = rep.initialization_url
        && let Ok(init_url) = validate_url(init_raw)
        && let Ok((_, init_bytes, _)) = fetch_bytes_capped(
            &state.transport,
            &init_url,
            &state.headers,
            None,
            MAX_ADAPTIVE_SEGMENT_BYTES,
            &state.metrics,
        )
        .await
    {
        let len = init_bytes.len() as u64;
        state.buffered_bytes.fetch_add(len, Ordering::Relaxed);
        if tx.send(Ok(Frame::data(init_bytes))).await.is_err() {
            return;
        }
        state.metrics.add_tx(len);
    }

    let Some(ref tmpl) = rep.media_template else {
        return;
    };
    let base_opt = rep
        .base_url
        .as_deref()
        .and_then(|s| Url::parse(s).ok())
        .or_else(|| Some(state.manifest_url.clone()));

    let max_segments: u64 = match (dash.media_presentation_duration_secs, rep.segment_duration) {
        (Some(total), dur) if dur > 0 && rep.timescale > 0 => {
            let seg_secs = dur as f64 / rep.timescale as f64;
            ((total / seg_secs).ceil() as u64).clamp(1, 20_000)
        }
        _ => 20_000,
    };

    let mut number = rep.start_number;
    let end_number = rep.start_number.saturating_add(max_segments);
    while number < end_number {
        if state.cancelled.load(Ordering::Acquire) || tx.is_closed() {
            break;
        }
        let expanded = expand_segment_template(tmpl, &rep.id, rep.bandwidth, number);
        let seg_url = match Url::parse(&expanded) {
            Ok(u) => u,
            Err(_) => {
                let Some(ref base) = base_opt else { break };
                let Ok(u) = base.join(&expanded) else { break };
                u
            }
        };
        let Ok(seg_url) = validate_url(seg_url.as_str()) else {
            break;
        };
        let Ok((_, seg_bytes, _)) = fetch_bytes_capped(
            &state.transport,
            &seg_url,
            &state.headers,
            None,
            MAX_ADAPTIVE_SEGMENT_BYTES,
            &state.metrics,
        )
        .await
        else {
            break;
        };
        let len = seg_bytes.len() as u64;
        state.buffered_bytes.fetch_add(len, Ordering::Relaxed);
        if tx.send(Ok(Frame::data(seg_bytes))).await.is_err() {
            break;
        }
        state.metrics.add_tx(len);
        number = number.saturating_add(1);
    }
}

async fn fetch_bytes_capped(
    transport: &HttpTransport,
    url: &Url,
    headers: &[CustomHeader],
    range_header: Option<&str>,
    max_bytes: usize,
    metrics: &StreamMetrics,
) -> Result<(Url, Bytes, String), StreamError> {
    let (_tx, rx) = watch::channel(false);
    let mut resp = transport
        .open_stream_with_redirects(url, range_header, headers, true, metrics, &rx)
        .await?;
    if resp.status != StatusCode::OK && resp.status != StatusCode::PARTIAL_CONTENT {
        return Err(StreamError::HttpStatus {
            status: resp.status.as_u16(),
            reason: "adaptive fetch failed".to_string(),
        });
    }
    let final_url = resp.final_url.clone();
    let content_type = resp
        .headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let mut buf = Vec::new();
    while let Some(frame_res) = resp.body.frame().await {
        let frame = frame_res.map_err(|e| StreamError::Network(e.to_string()))?;
        if let Some(chunk) = frame.data_ref() {
            if buf.len().saturating_add(chunk.len()) > max_bytes {
                return Err(StreamError::InvalidRequest(
                    "adaptive response exceeds cap".to_string(),
                ));
            }
            buf.extend_from_slice(chunk);
            metrics.add_rx(chunk.len() as u64);
        }
    }
    metrics.throttle_rx(buf.len() as u64, &rx).await?;
    Ok((final_url, Bytes::from(buf), content_type))
}

fn max_bps_opt(bytes_per_sec: u64) -> Option<u64> {
    if bytes_per_sec == 0 {
        None
    } else {
        Some(bytes_per_sec.saturating_mul(8))
    }
}

fn valid_host(headers: &HeaderMap, bound_addr: SocketAddr) -> bool {
    let Some(val) = headers
        .get(http::header::HOST)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let expected = bound_addr.to_string();
    let alt = format!("localhost:{}", bound_addr.port());
    val == expected || val.eq_ignore_ascii_case(&alt)
}

fn valid_control_token(state: &AdaptiveState, headers: &HeaderMap) -> bool {
    let Some(val) = headers.get("x-stream-token").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let a = val.as_bytes();
    let b = state.control_token.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Serialize)]
struct QualityVariantInfo {
    width: Option<u32>,
    height: Option<u32>,
    bandwidth: u64,
    video_range: &'static str,
}

#[derive(Serialize)]
struct QualitiesResponse {
    mode: String,
    variants: Vec<QualityVariantInfo>,
}

fn hdr_kind_label(kind: HdrMetadataKind) -> &'static str {
    match kind {
        HdrMetadataKind::Sdr => "sdr",
        HdrMetadataKind::Hdr10 => "hdr10",
        HdrMetadataKind::Hdr10Plus => "hdr10_plus",
        HdrMetadataKind::Hlg => "hlg",
        HdrMetadataKind::DolbyVision => "dolby_vision",
    }
}

fn decode_quality_pref(raw: u64) -> QualityPreference {
    match raw {
        1 => QualityPreference::AudioOnly,
        144.. => QualityPreference::MaxHeight(u32::try_from(raw).unwrap_or(u32::MAX)),
        _ => QualityPreference::Auto,
    }
}

fn quality_mode_label(raw: u64) -> String {
    match raw {
        1 => "audio".to_string(),
        144.. => raw.to_string(),
        _ => "auto".to_string(),
    }
}

fn parse_quality_mode_query(query: Option<&str>) -> Option<u64> {
    let q = query?;
    let mut found = None;
    for pair in q.split('&') {
        if let Some(val) = pair.strip_prefix("mode=") {
            if found.is_some() {
                return None;
            }
            let code = match val {
                "auto" => 0,
                "2160" => 2160,
                "1080" => 1080,
                "720" => 720,
                "480" => 480,
                "audio" => 1,
                _ => return None,
            };
            found = Some(code);
        }
    }
    found
}

fn parse_bps_query(query: Option<&str>) -> Option<u64> {
    let q = query?;
    let mut found = None;
    for pair in q.split('&') {
        if let Some(val) = pair.strip_prefix("bps=") {
            if found.is_some() {
                return None;
            }
            let parsed = val.parse::<u64>().ok()?;
            if parsed > 10_000_000_000 {
                return None;
            }
            found = Some(parsed);
        }
    }
    found
}

fn text_resp(status: StatusCode, msg: &str) -> Response<BoxedAdaptiveBody> {
    Response::builder()
        .status(status)
        .header(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        )
        .body(full_adaptive(msg.as_bytes().to_vec()))
        .unwrap()
}

fn generate_hex_token_256() -> Result<String, StreamError> {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|e| StreamError::Internal(format!("CSPRNG failed: {e}")))?;
    let mut out = String::with_capacity(64);
    for b in buf {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}
