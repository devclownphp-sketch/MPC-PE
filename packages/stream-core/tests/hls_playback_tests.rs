use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use url::Url;

use stream_core::hls_session::{AdaptiveBridge, AdaptiveBridgeConfig, is_adaptive_url};
use stream_core::metrics::StreamMetrics;
use stream_core::transport::HttpTransport;
use stream_core::url_policy::{UrlPolicy, validate_url};

async fn spawn_adaptive_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| async move {
                    let resp = match req.uri().path() {
                        "/master.m3u8" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                            .body(Full::new(Bytes::from_static(
                                b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=500000,RESOLUTION=640x360\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1920x1080\nhigh.m3u8\n",
                            )))
                            .unwrap(),
                        "/high.m3u8" | "/low.m3u8" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                            .body(Full::new(Bytes::from_static(
                                b"#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:1\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.0,\nseg1.m4s\n#EXTINF:2.0,\nseg2.m4s\n#EXT-X-ENDLIST\n",
                            )))
                            .unwrap(),
                        "/init.mp4" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"INIT")))
                            .unwrap(),
                        "/seg1.m4s" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"-SEG1")))
                            .unwrap(),
                        "/seg2.m4s" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"-SEG2")))
                            .unwrap(),
                        "/movie.mpd" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "application/dash+xml")
                            .body(Full::new(Bytes::from_static(
                                br#"<?xml version="1.0"?><MPD type="static" mediaPresentationDuration="PT4S"><Period><AdaptationSet contentType="video" mimeType="video/mp4"><SegmentTemplate timescale="1" duration="2" startNumber="1" initialization="dash_init.mp4" media="dash_seg_$Number$.m4s"/><Representation id="v1" bandwidth="1000000" width="1280" height="720"/></AdaptationSet></Period></MPD>"#,
                            )))
                            .unwrap(),
                        "/dash_init.mp4" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"DINIT")))
                            .unwrap(),
                        "/dash_seg_1.m4s" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"-D1")))
                            .unwrap(),
                        "/dash_seg_2.m4s" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"-D2")))
                            .unwrap(),
                        _ => Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .body(Full::new(Bytes::new()))
                            .unwrap(),
                    };
                    Ok::<_, Infallible>(resp)
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });
    addr
}

async fn read_all(url: &str) -> Vec<u8> {
    let policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    let transport = HttpTransport::new(policy).unwrap();
    let parsed = validate_url(url).unwrap();
    let metrics = StreamMetrics::new(1024 * 1024);
    let (_tx, rx) = watch::channel(false);
    let resp = transport
        .execute_with_redirects(
            Method::GET,
            &parsed,
            None,
            None,
            &[],
            false,
            false,
            &metrics,
            &rx,
        )
        .await
        .expect("bridge GET");
    assert_eq!(resp.status, StatusCode::OK);
    resp.body.to_vec()
}

#[tokio::test]
async fn streams_hls_master_fmp4_and_dash_mpd_through_loopback_bridge() {
    assert!(is_adaptive_url(
        "https://cdn.example/live/master.m3u8?tok=1"
    ));
    assert!(is_adaptive_url("https://cdn.example/vod/movie.mpd"));
    assert!(!is_adaptive_url("https://cdn.example/movie.mkv"));

    let addr = spawn_adaptive_server().await;
    let policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };

    let hls_bridge = AdaptiveBridge::start(AdaptiveBridgeConfig {
        url: format!("http://{addr}/master.m3u8"),
        headers: Vec::new(),
        policy: policy.clone(),
        max_rx_bytes_per_sec: 0,
    })
    .await
    .expect("hls bridge");
    assert_eq!(
        hls_bridge.metadata().container_format.as_deref(),
        Some("HLS fMP4")
    );
    assert_eq!(hls_bridge.metadata().video_width, Some(1920));
    let hls_bytes = read_all(&hls_bridge.bridge_url()).await;
    assert_eq!(hls_bytes, b"INIT-SEG1-SEG2");
    hls_bridge.shutdown().await;

    let dash_bridge = AdaptiveBridge::start(AdaptiveBridgeConfig {
        url: format!("http://{addr}/movie.mpd"),
        headers: Vec::new(),
        policy,
        max_rx_bytes_per_sec: 0,
    })
    .await
    .expect("dash bridge");
    assert_eq!(
        dash_bridge.metadata().container_format.as_deref(),
        Some("DASH fMP4")
    );
    let dash_bytes = read_all(&dash_bridge.bridge_url()).await;
    assert_eq!(dash_bytes, b"DINIT-D1-D2");
    dash_bridge.shutdown().await;
}

async fn send_control_req(
    base_control_url: &str,
    method: Method,
    path_and_query: &str,
    token: Option<&str>,
    origin: Option<&str>,
) -> (StatusCode, Vec<u8>) {
    let parsed = Url::parse(base_control_url).expect("control url");
    let host = parsed.host_str().expect("host");
    let port = parsed.port().expect("port");
    let addr = format!("{host}:{port}");
    let tcp = TcpStream::connect(&addr).await.expect("connect control");
    let io = TokioIo::new(tcp);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .expect("handshake");
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let mut builder = Request::builder()
        .method(method)
        .uri(path_and_query)
        .header(http::header::HOST, addr.as_str());
    if let Some(tok) = token {
        builder = builder.header("x-stream-token", tok);
    }
    if let Some(orig) = origin {
        builder = builder.header(http::header::ORIGIN, orig);
    }
    let req = builder.body(Empty::<Bytes>::new()).unwrap();
    let resp = sender.send_request(req).await.expect("send control");
    let status = resp.status();
    let body = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes()
        .to_vec();
    (status, body)
}

async fn spawn_live_ts_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| async move {
                    let resp = match req.uri().path() {
                        "/live_master.m3u8" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                            .body(Full::new(Bytes::from_static(
                                b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=500000,RESOLUTION=640x360\nts_360.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=1500000,RESOLUTION=1280x720\nts_720.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=4000000,RESOLUTION=1920x1080\nts_1080.m3u8\n",
                            )))
                            .unwrap(),
                        "/ts_1080.m3u8" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                            .body(Full::new(Bytes::from_static(
                                b"#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:1\n#EXTINF:1.0,\nseg_1080_1.ts\n",
                            )))
                            .unwrap(),
                        "/ts_720.m3u8" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                            .body(Full::new(Bytes::from_static(
                                b"#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:1\n#EXTINF:1.0,\nseg_720_1.ts\n#EXTINF:1.0,\nseg_720_2.ts\n#EXT-X-ENDLIST\n",
                            )))
                            .unwrap(),
                        "/seg_1080_1.ts" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"TS1080_1")))
                            .unwrap(),
                        "/seg_720_1.ts" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"TS720_1")))
                            .unwrap(),
                        "/seg_720_2.ts" => Response::builder()
                            .status(StatusCode::OK)
                            .body(Full::new(Bytes::from_static(b"TS720_2")))
                            .unwrap(),
                        _ => Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .body(Full::new(Bytes::new()))
                            .unwrap(),
                    };
                    Ok::<_, Infallible>(resp)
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
async fn quality_control_endpoints_enforce_auth_and_update_mode() {
    let addr = spawn_adaptive_server().await;
    let policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    let bridge = AdaptiveBridge::start(AdaptiveBridgeConfig {
        url: format!("http://{addr}/master.m3u8"),
        headers: Vec::new(),
        policy,
        max_rx_bytes_per_sec: 0,
    })
    .await
    .expect("hls bridge");

    let ctrl_url = bridge.control_url();
    let tok = bridge.control_token();

    let (st, _) = send_control_req(&ctrl_url, Method::GET, "/control/qualities", None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = send_control_req(
        &ctrl_url,
        Method::GET,
        "/control/qualities",
        Some("bad"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=720",
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=720",
        Some(tok),
        Some("https://evil.example"),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let (st, body) = send_control_req(
        &ctrl_url,
        Method::GET,
        "/control/qualities",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let val: serde_json::Value = serde_json::from_slice(&body).expect("qualities json");
    assert_eq!(val["mode"], "auto");
    let variants = val["variants"].as_array().expect("variants array");
    assert_eq!(variants.len(), 2);
    assert_eq!(variants[0]["width"], 640);
    assert_eq!(variants[0]["height"], 360);
    assert_eq!(variants[0]["bandwidth"], 500000);
    assert_eq!(variants[0]["video_range"], "sdr");
    assert_eq!(variants[1]["width"], 1920);
    assert_eq!(variants[1]["height"], 1080);
    assert_eq!(variants[1]["bandwidth"], 2000000);
    assert_eq!(variants[1]["video_range"], "sdr");

    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=720",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, body) = send_control_req(
        &ctrl_url,
        Method::GET,
        "/control/qualities",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let val: serde_json::Value = serde_json::from_slice(&body).expect("qualities json");
    assert_eq!(val["mode"], "720");

    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=audio",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, body) = send_control_req(
        &ctrl_url,
        Method::GET,
        "/control/qualities",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let val: serde_json::Value = serde_json::from_slice(&body).expect("qualities json");
    assert_eq!(val["mode"], "audio");

    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=auto",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=invalid",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = send_control_req(
        &ctrl_url,
        Method::POST,
        "/control/quality?mode=720&mode=480",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    bridge.shutdown().await;
}

#[tokio::test]
async fn live_ts_switches_variant_after_quality_control_update() {
    let addr = spawn_live_ts_server().await;
    let policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    let bridge = AdaptiveBridge::start(AdaptiveBridgeConfig {
        url: format!("http://{addr}/live_master.m3u8"),
        headers: Vec::new(),
        policy,
        max_rx_bytes_per_sec: 0,
    })
    .await
    .expect("live ts bridge");
    assert_eq!(
        bridge.metadata().container_format.as_deref(),
        Some("HLS MPEG-TS")
    );
    assert_eq!(bridge.metadata().video_height, Some(1080));

    let parsed = Url::parse(&bridge.bridge_url()).expect("bridge url");
    let host = parsed.host_str().expect("host");
    let port = parsed.port().expect("port");
    let addr_str = format!("{host}:{port}");
    let tcp = TcpStream::connect(&addr_str).await.expect("connect stream");
    let io = TokioIo::new(tcp);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .expect("stream handshake");
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let req = Request::builder()
        .method(Method::GET)
        .uri(parsed.path())
        .header(http::header::HOST, addr_str.as_str())
        .body(Empty::<Bytes>::new())
        .unwrap();
    let resp = sender.send_request(req).await.expect("stream GET");
    assert_eq!(resp.status(), StatusCode::OK);
    let mut body = resp.into_body();
    let mut collected = Vec::new();
    let first_frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
        .await
        .expect("first frame timeout")
        .expect("first frame present")
        .expect("first frame ok");
    if let Some(chunk) = first_frame.data_ref() {
        collected.extend_from_slice(chunk);
    }
    assert_eq!(collected, b"TS1080_1");

    let (status, _) = send_control_req(
        &bridge.control_url(),
        Method::POST,
        "/control/quality?mode=720",
        Some(bridge.control_token()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let rest = tokio::time::timeout(Duration::from_secs(5), body.collect())
        .await
        .expect("rest timeout")
        .expect("rest ok")
        .to_bytes();
    collected.extend_from_slice(&rest);
    assert_eq!(collected, b"TS1080_1TS720_2");

    bridge.shutdown().await;
}
