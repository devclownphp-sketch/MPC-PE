use std::convert::Infallible;
use std::net::SocketAddr;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::watch;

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
