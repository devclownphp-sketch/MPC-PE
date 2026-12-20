#![forbid(unsafe_code)]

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

use stream_core::buffer::{BoundedChunkCache, compute_pinned_chunks};
use stream_core::range::parse_http_range_header;
use stream_core::session::{SessionConfig, StreamSession};
use stream_core::url_policy::UrlPolicy;

fn synth_byte(offset: u64) -> u8 {
    ((offset.wrapping_mul(2_862_933_555_777_941_757) >> 56) ^ offset.rotate_right(11)) as u8
}

fn synth_slice(start: u64, len: usize) -> Bytes {
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        out.push(synth_byte(start + i as u64));
    }
    Bytes::from(out)
}

async fn spawn_hostile_cdn_server(
    total_len: u64,
    fail_every_n: u64,
    delay_ms: u64,
    req_counter: Arc<AtomicU64>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let _ = tcp.set_nodelay(true);
            let counter = Arc::clone(&req_counter);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let counter = Arc::clone(&counter);
                    async move {
                        if *req.method() == Method::HEAD {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                    .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::ETAG, "\"soak-v1\"")
                                    .body(Full::new(Bytes::new()))
                                    .expect("head"),
                            );
                        }
                        let seq = counter.fetch_add(1, Ordering::Relaxed) + 1;
                        if fail_every_n > 0 && seq.is_multiple_of(fail_every_n) {
                            let code = if (seq / fail_every_n).is_multiple_of(2) {
                                StatusCode::TOO_MANY_REQUESTS
                            } else {
                                StatusCode::SERVICE_UNAVAILABLE
                            };
                            return Ok(Response::builder()
                                .status(code)
                                .header(http::header::RETRY_AFTER, "0")
                                .body(Full::new(Bytes::new()))
                                .expect("transient error"));
                        }
                        if delay_ms > 0 {
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }
                        let Some(range_raw) = req
                            .headers()
                            .get(http::header::RANGE)
                            .and_then(|v| v.to_str().ok())
                        else {
                            return Ok(Response::builder()
                                .status(StatusCode::BAD_REQUEST)
                                .body(Full::new(Bytes::new()))
                                .expect("bad req"));
                        };
                        let Ok(Some(parsed)) = parse_http_range_header(range_raw, Some(total_len))
                        else {
                            return Ok(Response::builder()
                                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                                .body(Full::new(Bytes::new()))
                                .expect("416"));
                        };
                        let len = parsed.len().expect("len") as usize;
                        let body = synth_slice(parsed.start, len);
                        let cr = format!("bytes {}-{}/{total_len}", parsed.start, parsed.end);
                        Ok(Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(http::header::CONTENT_LENGTH, len.to_string())
                            .header(http::header::CONTENT_RANGE, cr)
                            .header(http::header::CONTENT_TYPE, "video/x-matroska")
                            .header(http::header::ETAG, "\"soak-v1\"")
                            .body(Full::new(body))
                            .expect("206"))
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hostile_cdn_flaky_503_429_and_trickle_recovers_cleanly() {
    let total_len: u64 = 16 * 1024 * 1024;
    let counter = Arc::new(AtomicU64::new(0));
    let addr = spawn_hostile_cdn_server(total_len, 4, 8, Arc::clone(&counter)).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/hostile_trickle.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 256 * 1024;
    cfg.max_buffer_bytes = 4 * 1024 * 1024;
    cfg.max_concurrent_fetches = 4;
    cfg.read_ahead_chunks = 4;
    cfg.hot_start = false;

    let session = StreamSession::open(cfg).await.expect("open hostile cdn");
    for step in 0..8u64 {
        let off = step * 512 * 1024;
        let data = session
            .read_range(off, 4096)
            .await
            .expect("hostile read must recover");
        assert_eq!(data.len(), 4096);
        assert_eq!(data, synth_slice(off, 4096));
    }
    assert!(counter.load(Ordering::Relaxed) >= 4);
    drop(session);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rapid_fifty_jump_seek_stress_never_exceeds_ram_ceiling() {
    let total_len: u64 = 20 * 1024 * 1024 * 1024;
    let counter = Arc::new(AtomicU64::new(0));
    let addr = spawn_hostile_cdn_server(total_len, 0, 0, Arc::clone(&counter)).await;

    let max_buf: u64 = 8 * 1024 * 1024;
    let mut cfg = SessionConfig::new(format!("http://{addr}/twenty_gig_stress.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 512 * 1024;
    cfg.max_buffer_bytes = max_buf;
    cfg.max_concurrent_fetches = 4;
    cfg.read_ahead_chunks = 4;
    cfg.hot_start = false;

    let session = StreamSession::open(cfg).await.expect("open 20gb stress");

    let mut visited = Vec::with_capacity(50);
    for jump in 0..50u64 {
        let off = ((jump.wrapping_mul(389_000_000)) % (total_len - 1024 * 1024)) & !4095;
        let data = session.read_range(off, 4096).await.expect("jump read");
        assert_eq!(data, synth_slice(off, 4096));
        visited.push(off);

        let snap = session.metrics_snapshot();
        assert!(
            snap.buffered_bytes <= max_buf + 2 * 1024 * 1024,
            "RAM buffer {} exceeded ceiling on jump {}",
            snap.buffered_bytes,
            jump
        );
    }

    let last_off = *visited.last().expect("last jump");
    let t0 = Instant::now();
    let cached = session
        .read_range(last_off, 4096)
        .await
        .expect("cached hot re-seek");
    let elapsed = t0.elapsed();
    assert_eq!(cached, synth_slice(last_off, 4096));
    assert!(
        elapsed < Duration::from_millis(15),
        "cached re-seek too slow: {:?}",
        elapsed
    );

    drop(session);
}

#[test]
fn sustained_chunk_soak_keeps_bounded_cache_strict() {
    let chunk_size: u64 = 64 * 1024;
    let max_bytes: u64 = 16 * chunk_size;
    let total_len: u64 = 2000 * chunk_size;
    let mut cache = BoundedChunkCache::new(chunk_size, max_bytes);
    let (head, tail) = compute_pinned_chunks(total_len, chunk_size, max_bytes);

    let mut pinned = Vec::new();
    pinned.extend(head);
    pinned.extend(tail);
    let payload = Bytes::from(vec![0xA5u8; chunk_size as usize]);
    for &p in &pinned {
        cache.pin_chunk(p);
        cache.insert_chunk(p, payload.clone());
    }

    for i in 0..1200u64 {
        let idx = (i * 7) % 1990;
        cache.insert_chunk(idx, payload.clone());
        assert!(
            cache.current_bytes() <= max_bytes,
            "cache {} exceeded strict cap {} at iter {}",
            cache.current_bytes(),
            max_bytes,
            i
        );
    }

    for &p in &pinned {
        assert!(
            cache.contains_chunk(p),
            "pinned head/tail chunk {p} was evicted during 1200-cycle soak"
        );
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shm_reads_survive_http_probe_epoch_bumps_and_repeated_seeks() {
    let total_len: usize = 24 * 1024 * 1024;
    let payload: Vec<u8> = (0..total_len)
        .map(|i| ((i.wrapping_mul(31) ^ (i >> 8)) & 0xFF) as u8)
        .collect();
    let payload_arc = Arc::new(payload);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let serve_data = Arc::clone(&payload_arc);
    let server_task = tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let data = Arc::clone(&serve_data);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let data = Arc::clone(&data);
                    async move {
                        let total = data.len() as u64;
                        if *req.method() == Method::HEAD {
                            return Ok::<_, std::convert::Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header("Content-Length", total.to_string())
                                    .header("Accept-Ranges", "bytes")
                                    .body(Full::new(Bytes::new()))
                                    .unwrap(),
                            );
                        }
                        if let Some(rh) = req
                            .headers()
                            .get(http::header::RANGE)
                            .and_then(|v| v.to_str().ok())
                            && let Some(spec) = rh.strip_prefix("bytes=")
                        {
                            let mut parts = spec.splitn(2, '-');
                            let s: u64 = parts.next().unwrap_or("0").parse().unwrap_or(0);
                            let e: u64 = parts
                                .next()
                                .filter(|x| !x.is_empty())
                                .and_then(|x| x.parse().ok())
                                .unwrap_or(total - 1)
                                .min(total - 1);
                            let slice = Bytes::copy_from_slice(&data[s as usize..=e as usize]);
                            return Ok(Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header("Accept-Ranges", "bytes")
                                .header("Content-Range", format!("bytes {s}-{e}/{total}"))
                                .header("Content-Length", slice.len().to_string())
                                .body(Full::new(slice))
                                .unwrap());
                        }
                        let full = Bytes::copy_from_slice(&data[..]);
                        Ok(Response::builder()
                            .status(StatusCode::OK)
                            .header("Accept-Ranges", "bytes")
                            .header("Content-Length", total.to_string())
                            .body(Full::new(full))
                            .unwrap())
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });

    let url = format!("http://{addr}/movie.mkv");
    let mut cfg = SessionConfig::new(&url);
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 256 * 1024;
    cfg.max_buffer_bytes = 16 * 1024 * 1024;

    let session = StreamSession::open(cfg).await.expect("open session");
    let bridge = stream_core::bridge::LocalBridge::start(session.clone(), "movie.mkv")
        .await
        .expect("start bridge");

    for _ in 0..5 {
        let _ = session.begin_playback_epoch();
    }

    let bridge_url = bridge.bridge_url();
    let token_start = bridge_url.find("/s/").unwrap() + 3;
    let token_end = bridge_url[token_start..].find('/').unwrap() + token_start;
    let stream_token = bridge_url[token_start..token_end].to_string();

    let verify_data = Arc::clone(&payload_arc);
    let shm_res = tokio::task::spawn_blocking(move || {
        let mut client = pe_shm_win::WinShmClient::open(&stream_token).expect("open WinShmClient");
        let offsets: [u64; 8] = [
            0,
            2 * 1024 * 1024,
            9 * 1024 * 1024,
            11 * 1024 * 1024,
            15 * 1024 * 1024,
            19 * 1024 * 1024,
            4 * 1024 * 1024,
            22 * 1024 * 1024,
        ];
        let mut buf = vec![0u8; 64 * 1024];
        for off in offsets {
            let (n, _hit) = client
                .read_at(off, &mut buf, 10_000)
                .expect("SHM read must succeed after HTTP epoch bumps and seeks");
            assert_eq!(n, buf.len());
            assert_eq!(
                &buf[..],
                &verify_data[off as usize..(off as usize + n)],
                "SHM payload mismatch at offset {off}"
            );
        }
    })
    .await;

    bridge.shutdown().await;
    server_task.abort();
    shm_res.expect("SHM test thread panicked");
}
