use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use stream_core::buffer::BoundedChunkCache;
use stream_core::range::parse_http_range_header;
use stream_core::session::{ReadRole, SessionConfig, StreamSession};
use stream_core::url_policy::UrlPolicy;

fn synthetic_byte(offset: u64) -> u8 {
    ((offset.wrapping_mul(2_654_435_761) >> 24) ^ offset) as u8
}

fn synthetic_slice(start: u64, len: usize) -> Bytes {
    let mut buf = Vec::with_capacity(len);
    for i in 0..len {
        buf.push(synthetic_byte(start + i as u64));
    }
    Bytes::from(buf)
}

async fn spawn_slow_range_server(
    total_len: u64,
    delay_ms: u64,
    reqs: Arc<AtomicU64>,
    last_requested_start: Arc<AtomicU64>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let reqs = Arc::clone(&reqs);
            let last_start = Arc::clone(&last_requested_start);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let reqs = Arc::clone(&reqs);
                    let last_start = Arc::clone(&last_start);
                    async move {
                        if *req.method() == Method::HEAD {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                    .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::ETAG, "\"seek-v1\"")
                                    .body(Full::new(Bytes::new()))
                                    .expect("resp"),
                            );
                        }
                        if delay_ms > 0 {
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }
                        let Some(range_val) = req
                            .headers()
                            .get(http::header::RANGE)
                            .and_then(|v| v.to_str().ok())
                        else {
                            return Ok(Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                .body(Full::new(Bytes::new()))
                                .expect("resp"));
                        };
                        let parsed = parse_http_range_header(range_val, Some(total_len))
                            .expect("valid range")
                            .expect("some");
                        reqs.fetch_add(1, Ordering::SeqCst);
                        last_start.store(parsed.start, Ordering::SeqCst);
                        let len = parsed.len().expect("len") as usize;
                        let body = synthetic_slice(parsed.start, len);
                        let cr = format!("bytes {}-{}/{}", parsed.start, parsed.end, total_len);
                        Ok(Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(http::header::CONTENT_LENGTH, len.to_string())
                            .header(http::header::CONTENT_RANGE, cr)
                            .header(http::header::CONTENT_TYPE, "video/x-matroska")
                            .header(http::header::ETAG, "\"seek-v1\"")
                            .body(Full::new(body))
                            .expect("resp"))
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });

    addr
}

#[test]
fn indexed_cache_handles_3200_chunks_fast_and_finds_gaps() {
    let chunk_size = 64 * 1024u64;
    let count = 3200u64;
    let mut cache = BoundedChunkCache::new(chunk_size, count * chunk_size);
    let data = Bytes::from(vec![7u8; chunk_size as usize]);

    let t0 = Instant::now();
    for idx in 0..count {
        cache.insert_chunk(idx, data.clone());
    }
    for idx in (0..count).step_by(3) {
        assert!(cache.get_chunk(idx).is_some());
    }
    assert!(cache.is_range_cached(100, 150));
    let empty_inflight = std::collections::HashSet::new();
    assert_eq!(
        cache.next_uncached_skipping(0, 4000, &empty_inflight),
        Some(3200)
    );
    cache.evict_past_window(1600);
    let elapsed = t0.elapsed();

    assert_eq!(cache.current_bytes(), 1600 * chunk_size);
    assert!(!cache.contains_chunk(0));
    assert!(cache.contains_chunk(1600));
    assert!(
        elapsed < Duration::from_millis(500),
        "cache ops took too long: {elapsed:?}"
    );
}

#[tokio::test]
async fn buffered_seeks_complete_under_100ms_and_tail_probe_does_not_wipe_cache() {
    let total_len: u64 = 32 * 1024 * 1024;
    let chunk_size: u64 = 256 * 1024;
    let reqs = Arc::new(AtomicU64::new(0));
    let last_start = Arc::new(AtomicU64::new(0));
    let addr =
        spawn_slow_range_server(total_len, 15, Arc::clone(&reqs), Arc::clone(&last_start)).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/buffered-seek.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = chunk_size;
    cfg.max_buffer_bytes = 32 * 1024 * 1024;
    cfg.read_ahead_chunks = 96;
    cfg.max_concurrent_fetches = 6;
    cfg.hot_start = true;

    let session = StreamSession::open(cfg).await.expect("open");
    let wait_deadline = Instant::now() + Duration::from_secs(3);
    while session.metrics_snapshot().buffered_bytes < chunk_size * 22
        && Instant::now() < wait_deadline
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(session.metrics_snapshot().buffered_bytes >= chunk_size * 22);

    let epoch = session.begin_playback_epoch();
    let probe_tail = session
        .read_range_with_role(total_len - 4096, 4096, ReadRole::Probe)
        .await
        .expect("tail probe");
    assert_eq!(probe_tail, synthetic_slice(total_len - 4096, 4096));
    assert!(
        session.metrics_snapshot().buffered_bytes >= chunk_size * 22,
        "tail probe must never wipe buffered playback chunks"
    );

    let reqs_before_seeks = reqs.load(Ordering::SeqCst);
    let t_seek = Instant::now();
    for cidx in [2u64, 4, 8, 10, 12, 16] {
        let off = cidx * chunk_size + 123;
        let data = session
            .read_range_with_role(off, 65536, ReadRole::Playback { epoch })
            .await
            .expect("buffered seek");
        assert_eq!(data, synthetic_slice(off, 65536));
    }
    let seek_elapsed = t_seek.elapsed();
    assert!(
        seek_elapsed < Duration::from_millis(100),
        "6 buffered seeks took {seek_elapsed:?}, expected < 100ms"
    );

    let after_buf = session.metrics_snapshot().buffered_bytes;
    assert!(after_buf >= chunk_size * 10);
    let _ = reqs_before_seeks;
    session.cancel();
}

#[tokio::test]
async fn seek_inside_buffered_window_resumes_prefetch_beyond_existing_buffer() {
    let total_len: u64 = 32 * 1024 * 1024;
    let chunk_size: u64 = 256 * 1024;
    let reqs = Arc::new(AtomicU64::new(0));
    let last_start = Arc::new(AtomicU64::new(0));
    let addr =
        spawn_slow_range_server(total_len, 0, Arc::clone(&reqs), Arc::clone(&last_start)).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/resume-prefetch.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = chunk_size;
    cfg.max_buffer_bytes = 32 * 1024 * 1024;
    cfg.read_ahead_chunks = 100;
    cfg.max_concurrent_fetches = 4;

    let session = StreamSession::open(cfg).await.expect("open");
    let epoch1 = session.begin_playback_epoch();
    let _ = session
        .read_range_with_role(0, 4096, ReadRole::Playback { epoch: epoch1 })
        .await
        .expect("initial read");

    let wait_deadline = Instant::now() + Duration::from_secs(3);
    while session.metrics_snapshot().buffered_bytes < chunk_size * 70
        && Instant::now() < wait_deadline
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let buffered_before = session.metrics_snapshot().buffered_bytes;
    assert!(
        buffered_before >= chunk_size * 70,
        "expected >= 70 chunks before seek, got {}",
        buffered_before / chunk_size
    );

    let epoch2 = session.begin_playback_epoch();
    let mid_off = 5 * chunk_size;
    let mid = session
        .read_range_with_role(mid_off, 4096, ReadRole::Playback { epoch: epoch2 })
        .await
        .expect("seek inside buffered window");
    assert_eq!(mid, synthetic_slice(mid_off, 4096));

    let after_deadline = Instant::now() + Duration::from_secs(2);
    while session.metrics_snapshot().buffered_bytes < buffered_before
        && Instant::now() < after_deadline
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let buffered_after = session.metrics_snapshot().buffered_bytes;
    assert!(
        buffered_after >= buffered_before,
        "prefetch must resume beyond already-cached window ({buffered_before} -> {buffered_after})"
    );
    session.cancel();
}

#[tokio::test]
async fn stale_playback_epoch_is_rejected_without_clobbering_playhead() {
    let total_len: u64 = 16 * 1024 * 1024;
    let chunk_size: u64 = 256 * 1024;
    let reqs = Arc::new(AtomicU64::new(0));
    let last_start = Arc::new(AtomicU64::new(0));
    let addr =
        spawn_slow_range_server(total_len, 1, Arc::clone(&reqs), Arc::clone(&last_start)).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/epoch.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = chunk_size;
    cfg.max_buffer_bytes = 16 * 1024 * 1024;
    cfg.read_ahead_chunks = 4;

    let session = StreamSession::open(cfg).await.expect("open");
    let old_epoch = session.begin_playback_epoch();
    let new_epoch = session.begin_playback_epoch();

    let target_off = 8 * chunk_size;
    let data = session
        .read_range_with_role(target_off, 4096, ReadRole::Playback { epoch: new_epoch })
        .await
        .expect("new epoch read");
    assert_eq!(data, synthetic_slice(target_off, 4096));

    let err = session
        .read_range_with_role(0, 4096, ReadRole::Playback { epoch: old_epoch })
        .await
        .expect_err("old epoch must be cancelled");
    assert_eq!(err, stream_core::error::StreamError::Cancelled);
    assert_eq!(session.playhead_byte(), target_off);
    session.cancel();
}
