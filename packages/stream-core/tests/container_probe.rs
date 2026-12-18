#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::Bytes;
use http::{HeaderMap, Method, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use stream_core::container_probe::parse_container_head;
use stream_core::range::parse_http_range_header;
use stream_core::session::{SessionConfig, StreamSession};
use stream_core::url_policy::UrlPolicy;
use tokio::net::TcpListener;

fn build_test_ebml_mkv() -> Vec<u8> {
    fn elem(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(id);
        let len = payload.len() as u64;
        if len < 0x7F {
            out.push((len as u8) | 0x80);
        } else {
            let v = len | 0x4000;
            out.extend_from_slice(&(v as u16).to_be_bytes());
        }
        out.extend_from_slice(payload);
        out
    }

    let doc_type = elem(&[0x42, 0x82], b"matroska");
    let ebml_hdr = elem(&[0x1A, 0x45, 0xDF, 0xA3], &doc_type);

    let mut info_payload = Vec::new();
    info_payload.extend_from_slice(&elem(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()));
    info_payload.extend_from_slice(&elem(&[0x44, 0x89], &7_200_000.0f64.to_be_bytes()));
    let info = elem(&[0x15, 0x49, 0xA9, 0x66], &info_payload);

    let mut vid_dims = Vec::new();
    vid_dims.extend_from_slice(&elem(&[0xB0], &3840u16.to_be_bytes()));
    vid_dims.extend_from_slice(&elem(&[0xBA], &2160u16.to_be_bytes()));
    let video_box = elem(&[0xE0], &vid_dims);

    let mut vtrack_payload = Vec::new();
    vtrack_payload.extend_from_slice(&elem(&[0x83], &[1u8]));
    vtrack_payload.extend_from_slice(&elem(&[0x86], b"V_MPEGH/ISO/HEVC"));
    vtrack_payload.extend_from_slice(&video_box);
    let vtrack = elem(&[0xAE], &vtrack_payload);

    let mut atrack_payload = Vec::new();
    atrack_payload.extend_from_slice(&elem(&[0x83], &[2u8]));
    atrack_payload.extend_from_slice(&elem(&[0x86], b"A_TRUEHD"));
    let atrack = elem(&[0xAE], &atrack_payload);

    let mut tracks_payload = Vec::new();
    tracks_payload.extend_from_slice(&vtrack);
    tracks_payload.extend_from_slice(&atrack);
    let tracks = elem(&[0x16, 0x54, 0xAE, 0x6B], &tracks_payload);

    let mut seg_payload = Vec::new();
    seg_payload.extend_from_slice(&info);
    seg_payload.extend_from_slice(&tracks);
    let segment = elem(&[0x18, 0x53, 0x80, 0x67], &seg_payload);

    let mut full = Vec::new();
    full.extend_from_slice(&ebml_hdr);
    full.extend_from_slice(&segment);
    full
}

fn mp4_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(fourcc);
    out.extend_from_slice(payload);
    out
}

fn build_test_mp4_moov(timescale: u32, duration: u32) -> Vec<u8> {
    let mut mvhd_payload = vec![0u8; 20];
    mvhd_payload[12..16].copy_from_slice(&timescale.to_be_bytes());
    mvhd_payload[16..20].copy_from_slice(&duration.to_be_bytes());
    let mvhd = mp4_box(b"mvhd", &mvhd_payload);

    let mut hvc1_payload = vec![0u8; 36];
    hvc1_payload[24..26].copy_from_slice(&3840u16.to_be_bytes());
    hvc1_payload[26..28].copy_from_slice(&2160u16.to_be_bytes());
    let hvc1 = mp4_box(b"hvc1", &hvc1_payload);

    let mut stsd_payload = vec![0u8; 8];
    stsd_payload[4..8].copy_from_slice(&1u32.to_be_bytes());
    stsd_payload.extend_from_slice(&hvc1);
    let stsd = mp4_box(b"stsd", &stsd_payload);

    let stbl = mp4_box(b"stbl", &stsd);
    let minf = mp4_box(b"minf", &stbl);
    let mdia = mp4_box(b"mdia", &minf);
    let v_trak = mp4_box(b"trak", &mdia);

    let ec3 = mp4_box(b"ec-3", &vec![0u8; 16]);
    let mut a_stsd_payload = vec![0u8; 8];
    a_stsd_payload[4..8].copy_from_slice(&1u32.to_be_bytes());
    a_stsd_payload.extend_from_slice(&ec3);
    let a_stsd = mp4_box(b"stsd", &a_stsd_payload);
    let a_trak = mp4_box(
        b"trak",
        &mp4_box(b"mdia", &mp4_box(b"minf", &mp4_box(b"stbl", &a_stsd))),
    );

    let mut moov_payload = Vec::new();
    moov_payload.extend_from_slice(&mvhd);
    moov_payload.extend_from_slice(&v_trak);
    moov_payload.extend_from_slice(&a_trak);
    mp4_box(b"moov", &moov_payload)
}

#[test]
fn parses_mkv_duration_and_codecs() {
    let mkv = build_test_ebml_mkv();
    let meta = parse_container_head(&mkv, Some("video/x-matroska"), Some("movie.mkv"));
    assert_eq!(meta.container_format.as_deref(), Some("Matroska (MKV)"));
    let dur = meta.duration_seconds.expect("expected MKV duration");
    assert!((dur - 7200.0).abs() < 0.01);
    assert_eq!(meta.video_codec.as_deref(), Some("HEVC / H.265"));
    assert_eq!(meta.audio_codec.as_deref(), Some("TrueHD"));
    assert_eq!(meta.video_width, Some(3840));
    assert_eq!(meta.video_height, Some(2160));
}

#[test]
fn parses_mp4_head_moov_duration_and_codecs() {
    let ftyp = mp4_box(b"ftyp", b"isom\0\0\x02\0isomiso2mp41");
    let moov = build_test_mp4_moov(1000, 5_400_000);
    let mut data = Vec::new();
    data.extend_from_slice(&ftyp);
    data.extend_from_slice(&moov);

    let meta = parse_container_head(&data, Some("video/mp4"), Some("sample.mp4"));
    assert_eq!(meta.container_format.as_deref(), Some("MP4"));
    let dur = meta.duration_seconds.expect("expected MP4 duration");
    assert!((dur - 5400.0).abs() < 0.01);
    assert_eq!(meta.video_codec.as_deref(), Some("HEVC / H.265"));
    assert_eq!(meta.audio_codec.as_deref(), Some("E-AC-3 (DD+)"));
    assert_eq!(meta.video_width, Some(3840));
    assert_eq!(meta.video_height, Some(2160));
}

#[test]
fn handles_truncated_headers_without_panicking() {
    let mut truncated_mkv = build_test_ebml_mkv();
    truncated_mkv.truncate(24);
    let mkv_meta = parse_container_head(&truncated_mkv, None, Some("broken.mkv"));
    assert_eq!(mkv_meta.container_format.as_deref(), Some("Matroska (MKV)"));

    let bad_mp4 = vec![
        0, 0, 0, 12, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm', 0, 0, 0, 1,
    ];
    let mp4_meta = parse_container_head(&bad_mp4, None, Some("broken.mp4"));
    assert_eq!(mp4_meta.container_format.as_deref(), Some("MP4"));
}

#[tokio::test]
async fn probes_remote_100gb_mp4_with_tail_moov_without_full_download() {
    let ftyp = Arc::new(mp4_box(b"ftyp", b"isom\0\0\x02\0isomiso2mp41"));
    let moov = Arc::new(build_test_mp4_moov(1000, 8_072_000));
    let mdat_offset = ftyp.len() as u64;
    let mdat_size: u64 = 100_000_000_000;
    let moov_offset = mdat_offset + mdat_size;
    let total_len = moov_offset + moov.len() as u64;
    let rx_budget_check = Arc::new(AtomicU64::new(0));

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let rx_counter = Arc::clone(&rx_budget_check);

    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let ftyp_c = Arc::clone(&ftyp);
            let moov_c = Arc::clone(&moov);
            let rx_c = Arc::clone(&rx_counter);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let ftyp_i = Arc::clone(&ftyp_c);
                    let moov_i = Arc::clone(&moov_c);
                    let rx_i = Arc::clone(&rx_c);
                    async move {
                        let mut mdat_hdr = [0u8; 16];
                        mdat_hdr[0..4].copy_from_slice(&1u32.to_be_bytes());
                        mdat_hdr[4..8].copy_from_slice(b"mdat");
                        mdat_hdr[8..16].copy_from_slice(&mdat_size.to_be_bytes());

                        let resp = if *req.method() == Method::HEAD {
                            Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                .header(http::header::CONTENT_TYPE, "video/mp4")
                                .header(http::header::ACCEPT_RANGES, "bytes")
                                .body(Full::new(Bytes::new()))
                                .unwrap()
                        } else {
                            let hdrs: &HeaderMap = req.headers();
                            let range_str = hdrs
                                .get(http::header::RANGE)
                                .and_then(|v| v.to_str().ok())
                                .unwrap();
                            let br = parse_http_range_header(range_str, Some(total_len))
                                .unwrap()
                                .unwrap();
                            let len = br.len().unwrap();
                            rx_i.fetch_add(len, Ordering::Relaxed);
                            let mut out = vec![0u8; len as usize];
                            for (i, byte) in out.iter_mut().enumerate() {
                                let pos = br.start + i as u64;
                                *byte = if pos < ftyp_i.len() as u64 {
                                    ftyp_i[pos as usize]
                                } else if pos < mdat_offset + 16 {
                                    mdat_hdr[(pos - mdat_offset) as usize]
                                } else if pos >= moov_offset && pos < total_len {
                                    moov_i[(pos - moov_offset) as usize]
                                } else {
                                    0
                                };
                            }
                            Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header(
                                    http::header::CONTENT_RANGE,
                                    format!("bytes {}-{}/{total_len}", br.start, br.end),
                                )
                                .header(http::header::CONTENT_LENGTH, len.to_string())
                                .header(http::header::CONTENT_TYPE, "video/mp4")
                                .body(Full::new(Bytes::from(out)))
                                .unwrap()
                        };
                        Ok::<_, Infallible>(resp)
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });

    let mut cfg = SessionConfig::new(format!("http://{addr}/remux-100gb.mp4"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    let meta = StreamSession::probe_metadata(cfg, Some("remux-100gb.mp4"))
        .await
        .expect("probe 100GB tail moov MP4");

    assert_eq!(meta.content_length, Some(total_len));
    assert_eq!(meta.container_format.as_deref(), Some("MP4"));
    let dur = meta.duration_seconds.expect("duration from tail moov");
    assert!((dur - 8072.0).abs() < 0.01);
    assert_eq!(meta.video_codec.as_deref(), Some("HEVC / H.265"));
    assert_eq!(meta.audio_codec.as_deref(), Some("E-AC-3 (DD+)"));
    assert!(rx_budget_check.load(Ordering::Relaxed) < 1024 * 1024);
}

#[tokio::test]
async fn extracts_mkv_title_multiple_audio_subtitle_tracks_and_content_disposition() {
    fn elem(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(id);
        let len = payload.len() as u64;
        if len < 0x7F {
            out.push((len as u8) | 0x80);
        } else {
            let v = len | 0x4000;
            out.extend_from_slice(&(v as u16).to_be_bytes());
        }
        out.extend_from_slice(payload);
        out
    }

    let ebml_hdr = elem(&[0x1A, 0x45, 0xDF, 0xA3], &elem(&[0x42, 0x82], b"matroska"));

    let mut info_payload = Vec::new();
    info_payload.extend_from_slice(&elem(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()));
    info_payload.extend_from_slice(&elem(&[0x44, 0x89], &100_000.0f64.to_be_bytes()));
    info_payload.extend_from_slice(&elem(&[0x7B, 0xA9], b"Interstellar 2014 2160p REMUX"));
    let info = elem(&[0x15, 0x49, 0xA9, 0x66], &info_payload);

    let mut a1_audio = Vec::new();
    a1_audio.extend_from_slice(&elem(&[0x9F], &[8u8]));
    let mut a1_payload = Vec::new();
    a1_payload.extend_from_slice(&elem(&[0x83], &[2u8]));
    a1_payload.extend_from_slice(&elem(&[0x86], b"A_TRUEHD"));
    a1_payload.extend_from_slice(&elem(&[0x22, 0xB5, 0x9C], b"eng"));
    a1_payload.extend_from_slice(&elem(&[0x53, 0x6E], b"English Atmos"));
    a1_payload.extend_from_slice(&elem(&[0xE1], &a1_audio));
    let a1 = elem(&[0xAE], &a1_payload);

    let mut a2_audio = Vec::new();
    a2_audio.extend_from_slice(&elem(&[0x9F], &[6u8]));
    let mut a2_payload = Vec::new();
    a2_payload.extend_from_slice(&elem(&[0x83], &[2u8]));
    a2_payload.extend_from_slice(&elem(&[0x86], b"A_EAC3"));
    a2_payload.extend_from_slice(&elem(&[0x22, 0xB5, 0x9C], b"hin"));
    a2_payload.extend_from_slice(&elem(&[0x53, 0x6E], b"Hindi 5.1"));
    a2_payload.extend_from_slice(&elem(&[0xE1], &a2_audio));
    let a2 = elem(&[0xAE], &a2_payload);

    let mut s1_payload = Vec::new();
    s1_payload.extend_from_slice(&elem(&[0x83], &[0x11u8]));
    s1_payload.extend_from_slice(&elem(&[0x86], b"S_TEXT/UTF8"));
    s1_payload.extend_from_slice(&elem(&[0x22, 0xB5, 0x9C], b"eng"));
    s1_payload.extend_from_slice(&elem(&[0x53, 0x6E], b"English SDH"));
    let s1 = elem(&[0xAE], &s1_payload);

    let mut tracks_payload = Vec::new();
    tracks_payload.extend_from_slice(&a1);
    tracks_payload.extend_from_slice(&a2);
    tracks_payload.extend_from_slice(&s1);
    let tracks = elem(&[0x16, 0x54, 0xAE, 0x6B], &tracks_payload);

    let mut seg_payload = Vec::new();
    seg_payload.extend_from_slice(&info);
    seg_payload.extend_from_slice(&tracks);
    let segment = elem(&[0x18, 0x53, 0x80, 0x67], &seg_payload);

    let mut raw_body = Vec::new();
    raw_body.extend_from_slice(&ebml_hdr);
    raw_body.extend_from_slice(&segment);
    raw_body.resize(128 * 1024, 0);
    let data = Arc::new(raw_body);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let data_srv = Arc::clone(&data);

    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let io = TokioIo::new(stream);
            let data_conn = Arc::clone(&data_srv);
            tokio::spawn(async move {
                let svc = service_fn(move |req: Request<Incoming>| {
                    let body_bytes = Arc::clone(&data_conn);
                    async move {
                        let total_len = body_bytes.len() as u64;
                        let resp = if *req.method() == Method::HEAD {
                            Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                .header(http::header::ACCEPT_RANGES, "bytes")
                                .header(
                                    http::header::CONTENT_DISPOSITION,
                                    "attachment; filename=\"Interstellar.2014.2160p.REMUX.mkv\"",
                                )
                                .body(Full::new(Bytes::new()))
                                .unwrap()
                        } else {
                            let hdrs: &HeaderMap = req.headers();
                            let range_str = hdrs
                                .get(http::header::RANGE)
                                .and_then(|v| v.to_str().ok())
                                .unwrap();
                            let br = parse_http_range_header(range_str, Some(total_len))
                                .unwrap()
                                .unwrap();
                            let slice = &body_bytes[br.start as usize..=br.end as usize];
                            Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header(
                                    http::header::CONTENT_RANGE,
                                    format!("bytes {}-{}/{total_len}", br.start, br.end),
                                )
                                .header(http::header::CONTENT_LENGTH, slice.len().to_string())
                                .header(
                                    http::header::CONTENT_DISPOSITION,
                                    "attachment; filename=\"Interstellar.2014.2160p.REMUX.mkv\"",
                                )
                                .body(Full::new(Bytes::copy_from_slice(slice)))
                                .unwrap()
                        };
                        Ok::<_, Infallible>(resp)
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });

    let mut cfg = SessionConfig::new(format!("http://{addr}/dl?token=abc"));
    cfg.hot_start = true;
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    let session = StreamSession::open_with_hint(cfg, Some("dl"))
        .await
        .expect("hot start session");
    let meta = session.metadata();

    assert_eq!(
        meta.movie_title.as_deref(),
        Some("Interstellar 2014 2160p REMUX")
    );
    assert_eq!(
        meta.display_filename.as_deref(),
        Some("Interstellar.2014.2160p.REMUX.mkv")
    );
    assert_eq!(meta.audio_tracks.len(), 2);
    assert!(meta.audio_tracks[0].contains("[eng]"));
    assert!(meta.audio_tracks[0].contains("TrueHD"));
    assert!(meta.audio_tracks[0].contains("7.1"));
    assert!(meta.audio_tracks[0].contains("English Atmos"));
    assert!(meta.audio_tracks[1].contains("[hin]"));
    assert!(meta.audio_tracks[1].contains("Hindi 5.1"));
    assert_eq!(meta.subtitle_tracks.len(), 1);
    assert!(meta.subtitle_tracks[0].contains("[eng]"));
    assert!(meta.subtitle_tracks[0].contains("SRT"));
    assert!(meta.subtitle_tracks[0].contains("English SDH"));

    session.cancel();
}

#[test]
fn evicts_watched_chunks_behind_playhead_while_pinning_header() {
    use stream_core::buffer::BoundedChunkCache;

    let mut cache = BoundedChunkCache::new(1024 * 1024, 512 * 1024 * 1024);
    cache.pin_chunk(0);
    cache.pin_chunk(60);

    for idx in 0..=40u64 {
        cache.insert_chunk(idx, Bytes::from(vec![idx as u8; 1024 * 1024]));
    }
    assert_eq!(cache.current_bytes(), 41 * 1024 * 1024);

    cache.evict_past_window(25);
    assert!(cache.contains_chunk(0));
    assert!(!cache.contains_chunk(1));
    assert!(!cache.contains_chunk(24));
    assert!(cache.contains_chunk(25));
    assert!(cache.contains_chunk(40));
    assert_eq!(cache.current_bytes(), 17 * 1024 * 1024);

    let ahead = cache.ahead_bytes_from(25 * 1024 * 1024);
    assert_eq!(ahead, 15 * 1024 * 1024);
}
