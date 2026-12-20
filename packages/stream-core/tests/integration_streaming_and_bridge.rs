use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use stream_core::bridge::LocalBridge;
use stream_core::error::StreamError;
use stream_core::range::parse_http_range_header;
use stream_core::session::{SessionConfig, StreamSession};
use stream_core::transport::CustomHeader;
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

#[derive(Clone)]
struct MockBehavior {
    total_len: u64,
    support_range: bool,
    full_stream_on_no_range: bool,
    etag: Arc<Mutex<String>>,
    fail_503_count: Arc<AtomicU32>,
    redirect_to: Option<String>,
    observed_auth_headers: Arc<Mutex<Vec<String>>>,
    range_requests_served: Arc<AtomicU64>,
    corrupt_content_range: Arc<AtomicBool>,
}

impl MockBehavior {
    fn new(total_len: u64) -> Self {
        Self {
            total_len,
            support_range: true,
            full_stream_on_no_range: false,
            etag: Arc::new(Mutex::new("\"v1\"".to_string())),
            fail_503_count: Arc::new(AtomicU32::new(0)),
            redirect_to: None,
            observed_auth_headers: Arc::new(Mutex::new(Vec::new())),
            range_requests_served: Arc::new(AtomicU64::new(0)),
            corrupt_content_range: Arc::new(AtomicBool::new(false)),
        }
    }
}

async fn spawn_mock_server(behavior: MockBehavior) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let b = behavior.clone();
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let b = b.clone();
                    async move {
                        if let Some(auth) = req.headers().get(http::header::AUTHORIZATION)
                            && let Ok(s) = auth.to_str()
                        {
                            b.observed_auth_headers.lock().await.push(s.to_string());
                        }

                        if let Some(target) = &b.redirect_to
                            && req.uri().path() == "/redir"
                        {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::FOUND)
                                    .header(http::header::LOCATION, target.as_str())
                                    .body(Full::new(Bytes::new()))
                                    .expect("resp"),
                            );
                        }

                        let remaining_503 = b.fail_503_count.load(Ordering::SeqCst);
                        if remaining_503 > 0
                            && *req.method() == Method::GET
                            && req.headers().contains_key(http::header::RANGE)
                            && b.fail_503_count.fetch_sub(1, Ordering::SeqCst) > 0
                        {
                            return Ok(Response::builder()
                                .status(StatusCode::SERVICE_UNAVAILABLE)
                                .header(http::header::RETRY_AFTER, "0")
                                .body(Full::new(Bytes::new()))
                                .expect("resp"));
                        }

                        let etag = b.etag.lock().await.clone();

                        if *req.method() == Method::HEAD {
                            return Ok(Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, b.total_len.to_string())
                                .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                .header(
                                    http::header::ACCEPT_RANGES,
                                    if b.support_range { "bytes" } else { "none" },
                                )
                                .header(http::header::ETAG, etag.as_str())
                                .body(Full::new(Bytes::new()))
                                .expect("resp"));
                        }

                        if !b.support_range {
                            let body_len = if b.full_stream_on_no_range {
                                b.total_len as usize
                            } else {
                                b.total_len.min(65536) as usize
                            };
                            let body = synthetic_slice(0, body_len);
                            let actual_len = body.len();
                            return Ok(Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, actual_len.to_string())
                                .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                .body(Full::new(body))
                                .expect("resp"));
                        }

                        let Some(range_val) = req
                            .headers()
                            .get(http::header::RANGE)
                            .and_then(|v| v.to_str().ok())
                        else {
                            let body = synthetic_slice(0, b.total_len.min(65536) as usize);
                            return Ok(Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, b.total_len.to_string())
                                .header(http::header::ETAG, etag.as_str())
                                .body(Full::new(body))
                                .expect("resp"));
                        };

                        let parsed = parse_http_range_header(range_val, Some(b.total_len))
                            .expect("valid range")
                            .expect("some");
                        b.range_requests_served.fetch_add(1, Ordering::SeqCst);
                        let len = parsed.len().expect("len") as usize;
                        let body = synthetic_slice(parsed.start, len);

                        let cr = if b.corrupt_content_range.load(Ordering::SeqCst) {
                            format!("bytes 0-{}/{}", parsed.end, b.total_len)
                        } else {
                            format!("bytes {}-{}/{}", parsed.start, parsed.end, b.total_len)
                        };

                        Ok(Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(http::header::CONTENT_LENGTH, len.to_string())
                            .header(http::header::CONTENT_RANGE, cr)
                            .header(http::header::CONTENT_TYPE, "video/x-matroska")
                            .header(http::header::ETAG, etag.as_str())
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

async fn raw_http_request(
    addr: SocketAddr,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, http::HeaderMap, Bytes) {
    let tcp = TcpStream::connect(addr).await.expect("connect");
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
        .await
        .expect("handshake");
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let mut builder = Request::builder().method(method).uri(path);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let req = builder.body(Empty::<Bytes>::new()).expect("req");
    let resp = sender.send_request(req).await.expect("send");
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    let body = resp
        .into_body()
        .collect()
        .await
        .expect("collect")
        .to_bytes();
    (status, resp_headers, body)
}

#[tokio::test]
async fn streams_120gb_logical_file_with_tail_seek_and_bounded_cache() {
    let total_120gb: u64 = 120_000_000_000;
    let mock = MockBehavior::new(total_120gb);
    let addr = spawn_mock_server(mock.clone()).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/movie-remux.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 64 * 1024;
    cfg.max_buffer_bytes = 256 * 1024;
    cfg.read_ahead_chunks = 1;

    let session = StreamSession::open(cfg).await.expect("open session");
    assert!(session.metadata().range_verified);
    assert!(session.metadata().is_seekable);
    assert_eq!(session.metadata().content_length, Some(total_120gb));

    let head = session.read_range(0, 4096).await.expect("head read");
    assert_eq!(head, synthetic_slice(0, 4096));

    let mid_offset = 65_000_000_123u64;
    let mid = session
        .read_range(mid_offset, 2048)
        .await
        .expect("mid read");
    assert_eq!(mid, synthetic_slice(mid_offset, 2048));

    let tail_offset = total_120gb - 4096;
    let tail = session
        .read_range(tail_offset, 4096)
        .await
        .expect("tail read");
    assert_eq!(tail, synthetic_slice(tail_offset, 4096));

    let snap = session.metrics_snapshot();
    assert!(snap.buffered_bytes <= 256 * 1024);
    assert!(snap.rx_bytes_total < 2 * 1024 * 1024);

    session.cancel();
}

#[tokio::test]
async fn detects_range_ignoring_server_without_downloading_full_file() {
    let mut mock = MockBehavior::new(50_000_000);
    mock.support_range = false;
    let addr = spawn_mock_server(mock).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/noranges.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };

    let session = StreamSession::open(cfg)
        .await
        .expect("probe returns non-seekable");
    assert!(!session.metadata().range_verified);
    assert!(!session.metadata().is_seekable);
    assert!(session.metrics_snapshot().rx_bytes_total < 4096);

    let err = session
        .read_range(0, 1024)
        .await
        .expect_err("must reject seek");
    assert_eq!(err, StreamError::NonSeekableResource);
}

#[tokio::test]
async fn rejects_changed_etag_mid_stream() {
    let mock = MockBehavior::new(10_000_000);
    let addr = spawn_mock_server(mock.clone()).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/changing.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 64 * 1024;
    cfg.read_ahead_chunks = 0;

    let session = StreamSession::open(cfg).await.expect("open");
    {
        let mut etag = mock.etag.lock().await;
        *etag = "\"v2\"".to_string();
    }

    let err = session.read_range(0, 1024).await.expect_err("etag changed");
    assert_eq!(err, StreamError::ValidatorChanged);
}

#[tokio::test]
async fn retries_transient_503_and_recovers() {
    let mock = MockBehavior::new(1_000_000);
    mock.fail_503_count.store(2, Ordering::SeqCst);
    let addr = spawn_mock_server(mock).await;

    let mut cfg = SessionConfig::new(format!("http://{addr}/flaky.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 64 * 1024;
    cfg.read_ahead_chunks = 0;

    let session = StreamSession::open(cfg).await.expect("open");
    let data = session
        .read_range(0, 512)
        .await
        .expect("recovered after retries");
    assert_eq!(data, synthetic_slice(0, 512));
    assert!(session.metrics_snapshot().retry_count >= 2);
}

#[tokio::test]
async fn strips_authorization_on_cross_origin_redirect_and_blocks_ssrf_by_default() {
    let target_mock = MockBehavior::new(100_000);
    let target_addr = spawn_mock_server(target_mock.clone()).await;

    let mut redir_mock = MockBehavior::new(100_000);
    redir_mock.redirect_to = Some(format!("http://{target_addr}/final.mkv"));
    let redir_addr = spawn_mock_server(redir_mock.clone()).await;

    let ssrf_cfg = SessionConfig::new(format!("http://{redir_addr}/redir"));
    let ssrf_err = StreamSession::open(ssrf_cfg)
        .await
        .err()
        .expect("default policy blocks loopback");
    assert!(matches!(ssrf_err, StreamError::SsrfBlocked(_)));

    let mut cfg = SessionConfig::new(format!("http://{redir_addr}/redir"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.custom_headers = vec![CustomHeader {
        name: "Authorization".to_string(),
        value: "Bearer super-secret-token".to_string(),
    }];

    let _session = StreamSession::open(cfg).await.expect("redirect open");
    assert!(!redir_mock.observed_auth_headers.lock().await.is_empty());
    assert!(target_mock.observed_auth_headers.lock().await.is_empty());
}

#[tokio::test]
async fn local_bridge_serves_ranges_and_enforces_token_host_origin_and_shutdown() {
    let total_10gb: u64 = 10_000_000_000;
    let mock = MockBehavior::new(total_10gb);
    let upstream_addr = spawn_mock_server(mock).await;

    let mut cfg = SessionConfig::new(format!("http://{upstream_addr}/remux.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = 64 * 1024;
    cfg.max_buffer_bytes = 512 * 1024;

    let session = StreamSession::open(cfg).await.expect("open");
    let bridge = LocalBridge::start(session, "movie-remux.mkv")
        .await
        .expect("start bridge");

    let addr = bridge.bound_addr();
    let host_str = addr.to_string();
    let bridge_url = url::Url::parse(&bridge.bridge_url()).expect("valid bridge url");
    let valid_path = bridge_url.path().to_string();

    let (st_no_tok, _, _) = raw_http_request(
        addr,
        Method::GET,
        "/s/wrongtoken/movie-remux.mkv",
        &[("Host", &host_str)],
    )
    .await;
    assert_eq!(st_no_tok, StatusCode::FORBIDDEN);

    let (st_bad_host, _, _) = raw_http_request(
        addr,
        Method::GET,
        &valid_path,
        &[("Host", "evil.example:80")],
    )
    .await;
    assert_eq!(st_bad_host, StatusCode::FORBIDDEN);

    let (st_origin, _, _) = raw_http_request(
        addr,
        Method::GET,
        &valid_path,
        &[("Host", &host_str), ("Origin", "https://attacker.example")],
    )
    .await;
    assert_eq!(st_origin, StatusCode::FORBIDDEN);

    let (st_head, head_hdrs, _) =
        raw_http_request(addr, Method::HEAD, &valid_path, &[("Host", &host_str)]).await;
    assert_eq!(st_head, StatusCode::OK);
    assert_eq!(
        head_hdrs
            .get(http::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some("10000000000")
    );

    let tail_start = total_10gb - 1024;
    let range_hdr = format!("bytes={tail_start}-");
    let (st_tail, tail_hdrs, tail_body) = raw_http_request(
        addr,
        Method::GET,
        &valid_path,
        &[("Host", &host_str), ("Range", &range_hdr)],
    )
    .await;
    assert_eq!(st_tail, StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        tail_hdrs
            .get(http::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()),
        Some("bytes 9999998976-9999999999/10000000000")
    );
    assert_eq!(tail_body, synthetic_slice(tail_start, 1024));

    let (st_ctrl_denied, _, _) =
        raw_http_request(addr, Method::GET, "/control/status", &[("Host", &host_str)]).await;
    assert_eq!(st_ctrl_denied, StatusCode::FORBIDDEN);

    let (st_ctrl_ok, _, ctrl_body) = raw_http_request(
        addr,
        Method::GET,
        "/control/status",
        &[
            ("Host", &host_str),
            ("X-Control-Token", bridge.control_token()),
        ],
    )
    .await;
    assert_eq!(st_ctrl_ok, StatusCode::OK);
    assert!(String::from_utf8_lossy(&ctrl_body).contains("\"active\":true"));

    let (st_stop, _, _) = raw_http_request(
        addr,
        Method::POST,
        "/control/stop",
        &[
            ("Host", &host_str),
            ("X-Control-Token", bridge.control_token()),
        ],
    )
    .await;
    assert_eq!(st_stop, StatusCode::OK);

    bridge.shutdown().await;
}

#[tokio::test]
async fn local_bridge_streams_non_seekable_200_ok_sequential_url() {
    let total_len: u64 = 3 * 1024 * 1024;
    let mut behavior = MockBehavior::new(total_len);
    behavior.support_range = false;
    behavior.full_stream_on_no_range = true;
    let addr = spawn_mock_server(behavior).await;

    let mut cfg = SessionConfig::new(format!("http://127.0.0.1:{}/google-video.mkv", addr.port()));
    cfg.policy.allow_local_targets = true;
    cfg.chunk_size = 256 * 1024;
    cfg.max_buffer_bytes = 8 * 1024 * 1024;

    let session = StreamSession::open(cfg)
        .await
        .expect("non-seekable open should succeed");
    assert!(!session.metadata().is_seekable);

    let bridge = LocalBridge::start(session, "google-video.mkv")
        .await
        .expect("bridge should bind");
    let baddr = bridge.bound_addr();
    let host_str = baddr.to_string();
    let valid_path = bridge
        .bridge_url()
        .strip_prefix(&format!("http://{host_str}"))
        .expect("path")
        .to_string();

    let (st_head, hdr_head, _) =
        raw_http_request(baddr, Method::HEAD, &valid_path, &[("Host", &host_str)]).await;
    assert_eq!(st_head, StatusCode::OK);
    assert_eq!(
        hdr_head
            .get(http::header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok()),
        Some("none")
    );

    let (st_probe, _, probe_body) = raw_http_request(
        baddr,
        Method::GET,
        &valid_path,
        &[("Host", &host_str), ("Range", "bytes=0-65535")],
    )
    .await;
    assert_eq!(st_probe, StatusCode::PARTIAL_CONTENT);
    assert_eq!(probe_body, synthetic_slice(0, 65536));

    let (st_far_seek, _, _) = raw_http_request(
        baddr,
        Method::GET,
        &valid_path,
        &[("Host", &host_str), ("Range", "bytes=19500000-19501023")],
    )
    .await;
    assert_eq!(st_far_seek, StatusCode::RANGE_NOT_SATISFIABLE);

    let (st_throttle_denied, _, _) = raw_http_request(
        baddr,
        Method::POST,
        "/control/throttle?bps=1048576",
        &[("Host", &host_str)],
    )
    .await;
    assert_eq!(st_throttle_denied, StatusCode::FORBIDDEN);

    let (st_throttle_ok, _, thr_body) = raw_http_request(
        baddr,
        Method::POST,
        "/control/throttle?bps=1048576",
        &[
            ("Host", &host_str),
            ("X-Control-Token", bridge.control_token()),
        ],
    )
    .await;
    assert_eq!(st_throttle_ok, StatusCode::OK);
    assert!(String::from_utf8_lossy(&thr_body).contains("1048576"));

    let (st_unthrottle, _, _) = raw_http_request(
        baddr,
        Method::POST,
        "/control/throttle?bps=0",
        &[
            ("Host", &host_str),
            ("X-Control-Token", bridge.control_token()),
        ],
    )
    .await;
    assert_eq!(st_unthrottle, StatusCode::OK);

    let (st_full, hdr_full, full_body) =
        raw_http_request(baddr, Method::GET, &valid_path, &[("Host", &host_str)]).await;
    assert_eq!(st_full, StatusCode::OK);
    assert_eq!(
        hdr_full
            .get(http::header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok()),
        Some("none")
    );
    assert_eq!(full_body, synthetic_slice(0, total_len as usize));

    bridge.shutdown().await;
}

#[tokio::test]
async fn hot_start_bounds_initial_preload_window_and_throttle() {
    let total_len: u64 = 16 * 1024 * 1024;
    let addr = spawn_mock_server(MockBehavior::new(total_len)).await;

    let mut cfg = SessionConfig::new(format!("http://127.0.0.1:{}/movie.mkv", addr.port()));
    cfg.policy.allow_local_targets = true;
    cfg.chunk_size = 256 * 1024;
    cfg.max_buffer_bytes = 16 * 1024 * 1024;
    cfg.read_ahead_chunks = 64;
    cfg.hot_start = true;
    cfg.hot_start_min_secs = 10;
    cfg.hot_start_max_secs = 100;
    cfg.max_rx_bytes_per_sec = 4 * 1024 * 1024;

    let session = StreamSession::open(cfg)
        .await
        .expect("hot start open should succeed");

    tokio::time::sleep(Duration::from_millis(250)).await;
    let snap = session.metrics_snapshot();
    assert!(snap.rx_bytes_total > 0);
    session.set_max_rx_bytes_per_sec(0);

    let data = session.read_range(0, 65536).await.expect("read chunk 0");
    assert_eq!(data, synthetic_slice(0, 65536));
    session.cancel();
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_bridge_exposes_real_win32_shared_memory_slab() {
    let total_10gb: u64 = 10_000_000_000;
    let upstream = spawn_mock_server(MockBehavior::new(total_10gb)).await;

    let mut cfg = SessionConfig::new(format!(
        "http://127.0.0.1:{}/shm_movie.mkv",
        upstream.port()
    ));
    cfg.policy.allow_local_targets = true;
    cfg.chunk_size = 256 * 1024;
    cfg.max_buffer_bytes = 32 * 1024 * 1024;
    cfg.read_ahead_chunks = 8;

    let session = StreamSession::open(cfg).await.expect("open 10gb session");
    let bridge = LocalBridge::start(session, "shm_movie.mkv")
        .await
        .expect("start bridge with SHM");

    assert!(bridge.shm_mapping_name().is_some());
    let token = pe_shm_bridge::extract_stream_token_from_loopback_url(&bridge.bridge_url())
        .expect("extract loopback token");

    let (head_bytes, hit_seq, tail_bytes) = tokio::task::spawn_blocking(move || {
        let mut client = pe_shm_win::WinShmClient::open(&token).expect("open Win32 SHM");
        assert_eq!(client.total_size(), total_10gb);

        let mut head = vec![0u8; 64 * 1024];
        let (n1, _hit1) = client.read_at(0, &mut head, 5000).expect("shm read head");
        assert_eq!(n1, head.len());

        let mut next = vec![0u8; 64 * 1024];
        let (n2, hit2) = client
            .read_at(64 * 1024, &mut next, 5000)
            .expect("shm read sequential");
        assert_eq!(n2, next.len());

        let tail_off = total_10gb - 4096;
        let mut tail = vec![0u8; 4096];
        let (n3, _) = client
            .read_at(tail_off, &mut tail, 5000)
            .expect("shm read tail");
        assert_eq!(n3, tail.len());

        (head, hit2, tail)
    })
    .await
    .expect("shm worker join");

    assert_eq!(head_bytes, synthetic_slice(0, 64 * 1024));
    assert!(hit_seq);
    assert_eq!(tail_bytes, synthetic_slice(total_10gb - 4096, 4096));

    bridge.shutdown().await;
}
