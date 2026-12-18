use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use stream_core::error::StreamError;
use stream_core::range::parse_http_range_header;
use stream_core::session::{SessionConfig, StreamSession};
use stream_core::url_policy::UrlPolicy;

fn synth_byte(offset: u64) -> u8 {
    ((offset.wrapping_mul(1_140_071_481_932_319_848) >> 56) ^ offset) as u8
}

fn synth_slice(start: u64, len: usize) -> Bytes {
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        out.push(synth_byte(start + i as u64));
    }
    Bytes::from(out)
}

async fn spawn_large_logical_server(
    total_len: u64,
    rate_limit_429_count: Arc<AtomicU32>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let rl = Arc::clone(&rate_limit_429_count);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let rl = Arc::clone(&rl);
                    async move {
                        if *req.method() == Method::HEAD {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::ETAG, "\"large-v1\"")
                                    .body(Full::new(Bytes::new()))
                                    .expect("resp"),
                            );
                        }

                        if rl.load(Ordering::SeqCst) > 0 && rl.fetch_sub(1, Ordering::SeqCst) > 0 {
                            return Ok(Response::builder()
                                .status(StatusCode::TOO_MANY_REQUESTS)
                                .header(http::header::RETRY_AFTER, "0")
                                .body(Full::new(Bytes::new()))
                                .expect("resp"));
                        }

                        let Some(range_raw) = req
                            .headers()
                            .get(http::header::RANGE)
                            .and_then(|v| v.to_str().ok())
                        else {
                            return Ok(Response::builder()
                                .status(StatusCode::BAD_REQUEST)
                                .body(Full::new(Bytes::new()))
                                .expect("resp"));
                        };

                        match parse_http_range_header(range_raw, Some(total_len)) {
                            Ok(Some(r)) => {
                                let len = r.len().expect("len") as usize;
                                let body = synth_slice(r.start, len);
                                Ok(Response::builder()
                                    .status(StatusCode::PARTIAL_CONTENT)
                                    .header(http::header::CONTENT_LENGTH, len.to_string())
                                    .header(
                                        http::header::CONTENT_RANGE,
                                        format!("bytes {}-{}/{total_len}", r.start, r.end),
                                    )
                                    .header(http::header::ETAG, "\"large-v1\"")
                                    .body(Full::new(body))
                                    .expect("resp"))
                            }
                            _ => Ok(Response::builder()
                                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                                .header(http::header::CONTENT_RANGE, format!("bytes */{total_len}"))
                                .body(Full::new(Bytes::new()))
                                .expect("resp")),
                        }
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

#[tokio::test]
async fn phase9_large_logical_sizes_5gb_to_150gb_and_rapid_seeks() {
    let sizes: &[u64] = &[
        5_000_000_000,
        20_000_000_000,
        50_000_000_000,
        80_000_000_000,
        100_000_000_000,
        120_000_000_000,
        150_000_000_000,
    ];

    for &total in sizes {
        let rl = Arc::new(AtomicU32::new(0));
        let addr = spawn_large_logical_server(total, rl).await;

        let mut cfg = SessionConfig::new(format!("http://{addr}/remux.mkv"));
        cfg.policy = UrlPolicy {
            allow_local_targets: true,
            ..UrlPolicy::default()
        };
        cfg.chunk_size = 64 * 1024;
        cfg.max_buffer_bytes = 512 * 1024;
        cfg.read_ahead_chunks = 1;

        let t0 = Instant::now();
        let session = StreamSession::open(cfg).await.expect("open");
        assert_eq!(session.metadata().content_length, Some(total));

        let offsets = [
            0u64,
            total / 3,
            total.saturating_sub(8192),
            total / 7,
            total.saturating_sub(2048),
        ];
        for &off in &offsets {
            let got = session.read_range(off, 1024).await.expect("seek read");
            assert_eq!(got, synth_slice(off, 1024));
        }

        let oob = session
            .read_range(total, 1024)
            .await
            .expect_err("416 past EOF");
        assert_eq!(oob, StreamError::RangeNotSatisfiable);

        let snap = session.metrics_snapshot();
        assert!(snap.buffered_bytes <= 512 * 1024);
        assert!(snap.rx_bytes_total < 4 * 1024 * 1024);
        assert!(t0.elapsed().as_secs_f64() < 5.0);
        session.cancel();
    }
}

#[tokio::test]
async fn phase9_recovers_from_429_throttling_with_retry_after() {
    let total = 10_000_000_000u64;
    let rl = Arc::new(AtomicU32::new(2));
    let addr = spawn_large_logical_server(total, rl).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/throttled.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 64 * 1024;
    cfg.read_ahead_chunks = 0;

    let session = StreamSession::open(cfg).await.expect("open after 429");
    let data = session
        .read_range(4_000_000_000, 1024)
        .await
        .expect("read after 429");
    assert_eq!(data, synth_slice(4_000_000_000, 1024));
    assert!(session.metrics_snapshot().retry_count >= 1);
    session.cancel();
}

#[tokio::test]
async fn phase9_recovers_from_jitter_and_short_drop() {
    let total = 25_000_000_000u64;
    let drop_counter = Arc::new(AtomicU32::new(2));
    let drop_clone = Arc::clone(&drop_counter);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let drops = Arc::clone(&drop_clone);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let drops = Arc::clone(&drops);
                    async move {
                        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
                        if *req.method() == Method::HEAD {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total.to_string())
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::ETAG, "\"jitter-v1\"")
                                    .body(Full::new(Bytes::new()))
                                    .expect("resp"),
                            );
                        }
                        if drops.load(Ordering::SeqCst) > 0
                            && drops.fetch_sub(1, Ordering::SeqCst) > 0
                        {
                            return Ok(Response::builder()
                                .status(StatusCode::SERVICE_UNAVAILABLE)
                                .body(Full::new(Bytes::new()))
                                .expect("resp"));
                        }
                        let range_raw = req
                            .headers()
                            .get(http::header::RANGE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("bytes=0-0");
                        match parse_http_range_header(range_raw, Some(total)) {
                            Ok(Some(r)) => {
                                let len = r.len().expect("len") as usize;
                                Ok(Response::builder()
                                    .status(StatusCode::PARTIAL_CONTENT)
                                    .header(http::header::CONTENT_LENGTH, len.to_string())
                                    .header(
                                        http::header::CONTENT_RANGE,
                                        format!("bytes {}-{}/{total}", r.start, r.end),
                                    )
                                    .header(http::header::ETAG, "\"jitter-v1\"")
                                    .body(Full::new(synth_slice(r.start, len)))
                                    .expect("resp"))
                            }
                            _ => Ok(Response::builder()
                                .status(StatusCode::BAD_REQUEST)
                                .body(Full::new(Bytes::new()))
                                .expect("resp")),
                        }
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });

    let mut cfg = SessionConfig::new(format!("http://{addr}/jitter.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 64 * 1024;
    cfg.read_ahead_chunks = 0;

    let session = StreamSession::open(cfg).await.expect("open jitter");
    let slice = session
        .read_range(12_345_678_900, 4096)
        .await
        .expect("read under jitter/drop");
    assert_eq!(slice, synth_slice(12_345_678_900, 4096));
    assert!(session.metrics_snapshot().retry_count >= 1);
    session.cancel();
}
