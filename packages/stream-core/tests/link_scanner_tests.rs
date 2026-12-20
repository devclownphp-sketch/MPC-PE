use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::Path;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use stream_core::link_scanner::{
    MAX_EXTRACTED_LINKS, MAX_LINK_FILE_BYTES, ScanInputItem, ScannedLinkEntry,
    extract_urls_from_text, has_allowed_media_ext, is_valid_ytdlp_override_path, scan_links,
    sort_not_playable_recent_first, validate_link_file_bytes, validate_link_file_path,
    validate_resolved_media_url,
};

async fn spawn_mixed_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| async move {
                    let path = req.uri().path().to_string();
                    let resp = match path.as_str() {
                        "/ok.mkv" => {
                            let total = 1048576usize;
                            if *req.method() == Method::HEAD {
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total.to_string())
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                    .body(Full::new(Bytes::new()))
                                    .expect("resp")
                            } else if let Some(rng) = req
                                .headers()
                                .get(http::header::RANGE)
                                .and_then(|v| v.to_str().ok())
                            {
                                let parsed = stream_core::range::parse_http_range_header(
                                    rng,
                                    Some(total as u64),
                                )
                                .expect("range")
                                .expect("some");
                                let len = parsed.len().expect("len") as usize;
                                Response::builder()
                                    .status(StatusCode::PARTIAL_CONTENT)
                                    .header(http::header::CONTENT_LENGTH, len.to_string())
                                    .header(
                                        http::header::CONTENT_RANGE,
                                        format!("bytes {}-{}/{total}", parsed.start, parsed.end),
                                    )
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                    .body(Full::new(Bytes::from(vec![0x1Au8; len])))
                                    .expect("resp")
                            } else {
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total.to_string())
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                    .body(Full::new(Bytes::from(vec![0x1Au8; total])))
                                    .expect("resp")
                            }
                        }
                        "/page.html" => Response::builder()
                            .status(StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "text/html; charset=utf-8")
                            .header(http::header::CONTENT_LENGTH, "20")
                            .body(Full::new(if *req.method() == Method::HEAD {
                                Bytes::new()
                            } else {
                                Bytes::from_static(b"<html>not vid</html>")
                            }))
                            .expect("resp"),
                        "/expired.mkv" => Response::builder()
                            .status(StatusCode::FORBIDDEN)
                            .header(http::header::CONTENT_LENGTH, "0")
                            .body(Full::new(Bytes::new()))
                            .expect("resp"),
                        _ => Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .header(http::header::CONTENT_LENGTH, "0")
                            .body(Full::new(Bytes::new()))
                            .expect("resp"),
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

#[test]
fn extracts_deduplicates_trims_and_caps_urls() {
    let text = "Check this: (https://cdn.example.com/a.mkv), also http://cdn.example.com/b.mp4. \
                Dup https://cdn.example.com/a.mkv! Ignore ftp://evil.example.com/c.mkv.";
    let res = extract_urls_from_text(text);
    assert_eq!(res.urls.len(), 2);
    assert_eq!(res.urls[0], "https://cdn.example.com/a.mkv");
    assert_eq!(res.urls[1], "http://cdn.example.com/b.mp4");
    assert_eq!(res.truncated_count, 0);

    let mut many = String::new();
    for i in 0..(MAX_EXTRACTED_LINKS + 12) {
        many.push_str(&format!("https://cdn.example.com/video_{i}.mkv\n"));
    }
    let capped = extract_urls_from_text(&many);
    assert_eq!(capped.urls.len(), MAX_EXTRACTED_LINKS);
    assert_eq!(capped.truncated_count, 12);
}

#[test]
fn rejects_zip_exe_oversize_and_non_txt_files() {
    assert!(validate_link_file_path(Path::new("links.txt")).is_ok());
    assert!(validate_link_file_path(Path::new("../escape.txt")).is_err());
    assert!(validate_link_file_path(Path::new("bundle.zip")).is_err());
    assert!(validate_link_file_path(Path::new("setup.exe")).is_err());
    assert!(validate_link_file_path(Path::new("movie.mkv")).is_err());

    assert!(validate_link_file_bytes(b"PK\x03\x04fakezip").is_err());
    assert!(validate_link_file_bytes(b"MZfakeexe").is_err());
    assert!(validate_link_file_bytes(b"hello\0world").is_err());
    assert!(validate_link_file_bytes(&vec![b'a'; (MAX_LINK_FILE_BYTES + 1) as usize]).is_err());
    assert!(validate_link_file_bytes(b"https://example.com/v.mkv\n").is_ok());

    assert!(has_allowed_media_ext(
        "https://cdn.example.com/movie.mkv?sig=1"
    ));
    assert!(!has_allowed_media_ext(
        "https://cdn.example.com/archive.zip"
    ));
}

#[test]
fn sorts_not_playable_by_most_recently_expired_first() {
    let mk = |title: &str, exp: u64| ScannedLinkEntry {
        url: format!("https://example.com/{title}.mkv"),
        redacted_url: format!("https://example.com/{title}.mkv"),
        title: title.to_string(),
        source: "direct".to_string(),
        content_type: None,
        content_length: None,
        duration_seconds: None,
        video_width: None,
        video_height: None,
        seekable: false,
        resolved_url: None,
        error: Some("Expired".to_string()),
        checked_at_ms: exp,
        expired_at_ms: Some(exp),
    };
    let mut list = vec![mk("old", 100), mk("newest", 300), mk("mid", 200)];
    sort_not_playable_recent_first(&mut list);
    assert_eq!(list[0].title, "newest");
    assert_eq!(list[1].title, "mid");
    assert_eq!(list[2].title, "old");
}

#[tokio::test]
async fn scan_links_separates_playable_expired_html_and_ytdlp_disabled() {
    let addr = spawn_mixed_server().await;
    let items = vec![
        ScanInputItem {
            url: format!("http://{addr}/ok.mkv"),
            was_playable: false,
            expired_at_ms: None,
        },
        ScanInputItem {
            url: format!("http://{addr}/page.html"),
            was_playable: false,
            expired_at_ms: None,
        },
        ScanInputItem {
            url: format!("http://{addr}/expired.mkv"),
            was_playable: true,
            expired_at_ms: None,
        },
        ScanInputItem {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            was_playable: false,
            expired_at_ms: None,
        },
    ];

    let report = scan_links(items, 0, false, None, true).await;
    assert_eq!(report.playable.len(), 1);
    assert!(report.playable[0].url.ends_with("/ok.mkv"));
    assert_eq!(report.not_playable.len(), 3);
    assert!(
        report
            .not_playable
            .iter()
            .any(|e| e.url.ends_with("/expired.mkv")
                && e.error.as_deref().unwrap_or("").starts_with("Expired:"))
    );
    assert!(
        report
            .not_playable
            .iter()
            .any(|e| e.url.ends_with("/page.html")
                && e.error.as_deref().unwrap_or("").contains("Not a video"))
    );
    assert!(
        report
            .not_playable
            .iter()
            .any(|e| e.url.contains("youtube.com")
                && e.error.as_deref().unwrap_or("").contains("yt-dlp"))
    );
}

#[tokio::test]
async fn security_guards_block_ssrf_and_invalid_ytdlp_override() {
    assert!(!is_valid_ytdlp_override_path(
        "C:\\Windows\\System32\\cmd.exe"
    ));
    assert!(!is_valid_ytdlp_override_path("..\\yt-dlp.exe"));
    assert!(!is_valid_ytdlp_override_path("C:\\nope\\yt-dlp.exe"));

    for bad in [
        "http://127.0.0.1/video.mkv",
        "http://10.0.0.5/video.mkv",
        "http://172.16.0.1/video.mkv",
        "http://192.168.1.10/video.mkv",
        "http://169.254.169.254/latest/meta-data/",
        "http://0.0.0.0/video.mkv",
        "http://[::1]/video.mkv",
        "http://[::ffff:127.0.0.1]/video.mkv",
        "http://localhost/video.mkv",
        "http://sub.localhost/video.mkv",
    ] {
        assert!(
            validate_resolved_media_url(bad, false).await.is_err(),
            "expected SSRF block for {bad}"
        );
    }
    assert!(
        validate_resolved_media_url("http://127.0.0.1/video.mkv", true)
            .await
            .is_ok()
    );
}
