#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};

use stream_core::bridge::LocalBridge;
use stream_core::buffer::{BoundedChunkCache, compute_pinned_chunks};
use stream_core::container_probe::{PINNED_HEAD_BYTES, PINNED_TAIL_BYTES};
use stream_core::range::parse_http_range_header;
use stream_core::session::{ReadRole, SessionConfig, StreamSession};
use stream_core::url_policy::UrlPolicy;

const DUNE_TOTAL_BYTES: u64 = 69_717_430_000;
const DUNE_CUES_OFFSET: u64 = 69_715_711_417;
const DUNE_PLAY_OFFSET: u64 = 14_400_000_000;

fn synth_byte(offset: u64) -> u8 {
    ((offset.wrapping_mul(6_364_136_223_846_793_005) >> 56) ^ offset.rotate_right(13)) as u8
}

fn synth_slice(start: u64, len: usize) -> Bytes {
    let mut buf = Vec::with_capacity(len);
    for i in 0..len {
        buf.push(synth_byte(start + i as u64));
    }
    Bytes::from(buf)
}

const DUNE_CHUNK_SIZE: u64 = 1024 * 1024;

async fn spawn_virtual_dune_server(
    total_len: u64,
    fetched_chunks: Arc<Mutex<Vec<u64>>>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let _ = tcp.set_nodelay(true);
            let fetched = Arc::clone(&fetched_chunks);
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let fetched = Arc::clone(&fetched);
                    async move {
                        if *req.method() == Method::HEAD {
                            return Ok::<_, Infallible>(
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_LENGTH, total_len.to_string())
                                    .header(http::header::CONTENT_TYPE, "video/x-matroska")
                                    .header(http::header::ACCEPT_RANGES, "bytes")
                                    .header(http::header::ETAG, "\"dune-v1\"")
                                    .body(Full::new(Bytes::new()))
                                    .expect("head resp"),
                            );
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
                                .header(http::header::CONTENT_RANGE, format!("bytes */{total_len}"))
                                .body(Full::new(Bytes::new()))
                                .expect("416"));
                        };
                        let first_chunk = parsed.start / DUNE_CHUNK_SIZE;
                        let last_chunk = parsed.end / DUNE_CHUNK_SIZE;
                        if let Ok(mut guard) = fetched.lock() {
                            for c in first_chunk..=last_chunk {
                                guard.push(c);
                            }
                        }
                        let len = parsed.len().expect("len") as usize;
                        let body = synth_slice(parsed.start, len);
                        let cr = format!("bytes {}-{}/{total_len}", parsed.start, parsed.end);
                        Ok(Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(http::header::CONTENT_LENGTH, len.to_string())
                            .header(http::header::CONTENT_RANGE, cr)
                            .header(http::header::CONTENT_TYPE, "video/x-matroska")
                            .header(http::header::ETAG, "\"dune-v1\"")
                            .body(Full::new(body))
                            .expect("206 resp"))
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

fn count_chunk_hits(fetched: &Arc<Mutex<Vec<u64>>>, target: u64) -> usize {
    fetched
        .lock()
        .expect("lock")
        .iter()
        .filter(|&&c| c == target)
        .count()
}

fn count_range_hits(fetched: &Arc<Mutex<Vec<u64>>>, start: u64, end: u64) -> usize {
    fetched
        .lock()
        .expect("lock")
        .iter()
        .filter(|&&c| c >= start && c <= end)
        .count()
}

async fn read_bridge_prefix(
    addr: SocketAddr,
    path: &str,
    range_hdr: &str,
    max_bytes: usize,
) -> (StatusCode, Bytes, usize) {
    let tcp = TcpStream::connect(addr).await.expect("connect bridge");
    let _ = tcp.set_nodelay(true);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
        .await
        .expect("handshake");
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });

    let host = addr.to_string();
    let req = Request::builder()
        .method(Method::GET)
        .uri(path)
        .header(http::header::HOST, &host)
        .header(http::header::RANGE, range_hdr)
        .body(Empty::<Bytes>::new())
        .expect("req");

    let mut resp = sender.send_request(req).await.expect("send");
    let status = resp.status();
    let mut collected = Vec::with_capacity(max_bytes);
    let mut first_frame_len = 0usize;

    while collected.len() < max_bytes {
        let Some(frame_res) = resp.frame().await else {
            break;
        };
        let frame = frame_res.expect("frame ok");
        if let Some(chunk) = frame.data_ref() {
            if first_frame_len == 0 && !chunk.is_empty() {
                first_frame_len = chunk.len();
            }
            let need = max_bytes - collected.len();
            let take = need.min(chunk.len());
            collected.extend_from_slice(&chunk[..take]);
        }
    }

    drop(resp);
    drop(sender);
    conn_task.abort();
    (status, Bytes::from(collected), first_frame_len)
}

#[test]
fn pinned_chunks_and_cushion_cover_head_tail_and_respect_bounds() {
    let csz = 1024 * 1024u64;
    let (head, tail) = compute_pinned_chunks(DUNE_TOTAL_BYTES, csz, 3200 * 1024 * 1024);
    assert_eq!(head, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    assert!(tail.first().copied().unwrap() * csz <= DUNE_TOTAL_BYTES - PINNED_TAIL_BYTES);
    assert_eq!(tail.last().copied().unwrap(), (DUNE_TOTAL_BYTES - 1) / csz);
    assert!(tail.contains(&(DUNE_CUES_OFFSET / csz)));
    assert!(head.len() == 8);
    assert!(tail.len() >= 4 && tail.len() <= 5);

    let (head2, tail2) = compute_pinned_chunks(DUNE_TOTAL_BYTES, 2 * csz, 3200 * 1024 * 1024);
    assert_eq!(head2, vec![0, 1, 2, 3]);
    assert!(tail2.first().copied().unwrap() * (2 * csz) <= DUNE_TOTAL_BYTES - PINNED_TAIL_BYTES);

    let (head_s, tail_s) = compute_pinned_chunks(128 * 1024, csz, 3200 * 1024 * 1024);
    assert_eq!(head_s, vec![0]);
    assert!(tail_s.is_empty());

    let (head_tiny, tail_tiny) = compute_pinned_chunks(120_000_000_000, 64 * 1024, 256 * 1024);
    assert_eq!(head_tiny, vec![0]);
    assert!(tail_tiny.first().copied().unwrap() * (64 * 1024) <= 120_000_000_000 - 64 * 1024);
    assert_eq!(
        tail_tiny.last().copied(),
        Some((120_000_000_000 - 1) / (64 * 1024))
    );
    assert!(head_tiny.len() + tail_tiny.len() <= 4);

    let desktop = BoundedChunkCache::new(csz, 3200 * csz);
    assert_eq!(desktop.back_cushion_chunks(), 64);

    let mid = BoundedChunkCache::new(csz, 512 * csz);
    assert_eq!(mid.back_cushion_chunks(), 32);

    let mobile = BoundedChunkCache::new(csz, 256 * csz);
    assert_eq!(mobile.back_cushion_chunks(), 16);

    let tiny = BoundedChunkCache::new(64 * 1024, 512 * 1024);
    assert_eq!(tiny.back_cushion_chunks(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dune_69gb_hot_start_pins_head_tail_guards_epoch_and_seeks_in_ram() {
    let fetched_chunks = Arc::new(Mutex::new(Vec::<u64>::new()));
    let upstream_addr =
        spawn_virtual_dune_server(DUNE_TOTAL_BYTES, Arc::clone(&fetched_chunks)).await;

    let mut cfg = SessionConfig::new(format!("http://{upstream_addr}/Dune.Part.Two.4K.Remux.mkv"));
    cfg.policy = UrlPolicy {
        allow_local_targets: true,
        ..UrlPolicy::default()
    };
    cfg.chunk_size = DUNE_CHUNK_SIZE;
    cfg.max_buffer_bytes = 1024 * 1024 * 1024;
    cfg.read_ahead_chunks = 64;
    cfg.max_concurrent_fetches = 8;
    cfg.hot_start = true;

    let session = StreamSession::open(cfg).await.expect("open 69.7GB session");
    let bridge = LocalBridge::start(session.clone(), "Dune.Part.Two.4K.Remux.mkv")
        .await
        .expect("start bridge");

    let baddr = bridge.bound_addr();
    let bridge_url = url::Url::parse(&bridge.bridge_url()).expect("valid bridge url");
    let bridge_path = bridge_url.path().to_string();

    let (pinned_head, pinned_tail) =
        compute_pinned_chunks(DUNE_TOTAL_BYTES, DUNE_CHUNK_SIZE, 1024 * 1024 * 1024);
    let tail_first = pinned_tail.first().copied().unwrap();
    let tail_last = pinned_tail.last().copied().unwrap();
    {
        let seen: HashSet<u64> = fetched_chunks
            .lock()
            .expect("lock")
            .iter()
            .copied()
            .collect();
        for c in pinned_head.iter().chain(pinned_tail.iter()) {
            assert!(
                seen.contains(c),
                "expected pinned chunk {c} to be prefetched during hot-start"
            );
        }
    }

    let head_hits_before = count_range_hits(&fetched_chunks, 0, 7);
    let tail_hits_before = count_range_hits(&fetched_chunks, tail_first, tail_last);

    let t_pinned = Instant::now();
    let head = session
        .read_range_with_role(0, PINNED_HEAD_BYTES, ReadRole::Probe)
        .await
        .expect("pinned head read");
    let tail_start = DUNE_TOTAL_BYTES - PINNED_TAIL_BYTES;
    let tail = session
        .read_range_with_role(tail_start, PINNED_TAIL_BYTES, ReadRole::Probe)
        .await
        .expect("pinned tail read");
    let pinned_elapsed = t_pinned.elapsed();

    assert_eq!(head.len() as u64, PINNED_HEAD_BYTES);
    assert_eq!(head, synth_slice(0, PINNED_HEAD_BYTES as usize));
    assert_eq!(tail.len() as u64, PINNED_TAIL_BYTES);
    assert_eq!(tail, synth_slice(tail_start, PINNED_TAIL_BYTES as usize));
    assert_eq!(count_range_hits(&fetched_chunks, 0, 7), head_hits_before);
    assert_eq!(
        count_range_hits(&fetched_chunks, tail_first, tail_last),
        tail_hits_before
    );
    assert!(
        pinned_elapsed < Duration::from_millis(15),
        "pinned 8MB head + 4MB tail took {pinned_elapsed:?}, expected < 15ms"
    );

    let preload_start = DUNE_PLAY_OFFSET - 20 * DUNE_CHUNK_SIZE;
    let (st_pre, pre_bytes, pre_first_frame) = read_bridge_prefix(
        baddr,
        &bridge_path,
        &format!("bytes={preload_start}-"),
        256 * 1024,
    )
    .await;
    assert_eq!(st_pre, StatusCode::PARTIAL_CONTENT);
    assert_eq!(pre_bytes, synth_slice(preload_start, 256 * 1024));
    assert!(
        pre_first_frame <= 64 * 1024,
        "expected progressive first frame <= 64 KiB, got {pre_first_frame}"
    );

    let wait_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < wait_deadline {
        let snap = session.metrics_snapshot();
        if snap.ahead_bytes >= 36 * DUNE_CHUNK_SIZE {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        session.metrics_snapshot().ahead_bytes >= 36 * DUNE_CHUNK_SIZE,
        "expected prefetch ahead window >= 36 MiB before seeking to 14.4 GB"
    );

    let epoch_rx = session.subscribe_playback_epoch();
    let (st_play, play_bytes, play_first_frame) = read_bridge_prefix(
        baddr,
        &bridge_path,
        &format!("bytes={DUNE_PLAY_OFFSET}-"),
        256 * 1024,
    )
    .await;
    assert_eq!(st_play, StatusCode::PARTIAL_CONTENT);
    assert_eq!(play_bytes, synth_slice(DUNE_PLAY_OFFSET, 256 * 1024));
    assert!(
        play_first_frame <= 64 * 1024,
        "expected progressive first frame <= 64 KiB, got {play_first_frame}"
    );

    tokio::time::sleep(Duration::from_millis(20)).await;
    let epoch_at_14gb = *epoch_rx.borrow();
    let playhead_at_14gb = session.playhead_byte();
    assert!(
        (DUNE_PLAY_OFFSET..DUNE_PLAY_OFFSET + 8 * DUNE_CHUNK_SIZE).contains(&playhead_at_14gb),
        "unexpected playhead_at_14gb={playhead_at_14gb}"
    );
    assert!(session.is_metadata_head_or_tail_offset(52));
    assert!(session.is_metadata_head_or_tail_offset(DUNE_CUES_OFFSET));
    assert!(!session.is_metadata_head_or_tail_offset(DUNE_PLAY_OFFSET));

    let buffered_before_peeks = session.metrics_snapshot().buffered_bytes;

    let t_head_peek = Instant::now();
    let (st_h, head_peek, head_first_frame) =
        read_bridge_prefix(baddr, &bridge_path, "bytes=52-", 64 * 1024).await;
    let head_peek_elapsed = t_head_peek.elapsed();
    assert_eq!(st_h, StatusCode::PARTIAL_CONTENT);
    assert_eq!(head_peek, synth_slice(52, 64 * 1024));
    assert!(head_first_frame <= 64 * 1024);
    let head_limit_ms = if cfg!(debug_assertions) { 120 } else { 15 };
    assert!(
        head_peek_elapsed < Duration::from_millis(head_limit_ms),
        "bytes=52- peek took {head_peek_elapsed:?} (limit {head_limit_ms}ms)"
    );

    let cues_len = (DUNE_TOTAL_BYTES - DUNE_CUES_OFFSET) as usize;
    let t_cues_peek = Instant::now();
    let (st_c, cues_peek, cues_first_frame) = read_bridge_prefix(
        baddr,
        &bridge_path,
        &format!("bytes={DUNE_CUES_OFFSET}-"),
        cues_len,
    )
    .await;
    let cues_peek_elapsed = t_cues_peek.elapsed();
    assert_eq!(st_c, StatusCode::PARTIAL_CONTENT);
    assert_eq!(cues_peek, synth_slice(DUNE_CUES_OFFSET, cues_len));
    assert!(cues_first_frame <= 64 * 1024);
    let cues_limit_ms = if cfg!(debug_assertions) { 150 } else { 15 };
    assert!(
        cues_peek_elapsed < Duration::from_millis(cues_limit_ms),
        "Cues peek took {cues_peek_elapsed:?} (limit {cues_limit_ms}ms)"
    );

    assert_eq!(count_range_hits(&fetched_chunks, 0, 7), head_hits_before);
    assert_eq!(
        count_range_hits(&fetched_chunks, tail_first, tail_last),
        tail_hits_before
    );
    assert!(
        session.is_playback_epoch_current(epoch_at_14gb),
        "metadata peeks must NEVER bump playback_epoch"
    );
    let playhead_after_peeks = session.playhead_byte();
    assert!(
        playhead_after_peeks >= playhead_at_14gb
            && playhead_after_peeks < DUNE_PLAY_OFFSET + 16 * DUNE_CHUNK_SIZE,
        "metadata peeks must NEVER reset or hijack playhead_byte (before={playhead_at_14gb}, after={playhead_after_peeks})"
    );
    assert!(
        session.metrics_snapshot().buffered_bytes >= buffered_before_peeks,
        "metadata peeks must NEVER wipe buffered chunks"
    );

    let back_10mb = DUNE_PLAY_OFFSET - 10 * DUNE_CHUNK_SIZE;
    let back_chunk = back_10mb / DUNE_CHUNK_SIZE;
    let back_hits_before = count_chunk_hits(&fetched_chunks, back_chunk);

    let t_back = Instant::now();
    let back_data = session
        .read_range_with_role(
            back_10mb,
            64 * 1024,
            ReadRole::Playback {
                epoch: epoch_at_14gb,
            },
        )
        .await
        .expect("back-step inside cushion");
    let back_elapsed = t_back.elapsed();
    assert_eq!(back_data, synth_slice(back_10mb, 64 * 1024));
    assert_eq!(
        count_chunk_hits(&fetched_chunks, back_chunk),
        back_hits_before
    );
    let back_limit_ms = if cfg!(debug_assertions) { 80 } else { 5 };
    assert!(
        back_elapsed < Duration::from_millis(back_limit_ms),
        "-10MB cushion seek took {back_elapsed:?}, expected < {back_limit_ms}ms"
    );

    let t_bridge_back = Instant::now();
    let (st_b, back_http, _) = read_bridge_prefix(
        baddr,
        &bridge_path,
        &format!("bytes={back_10mb}-"),
        64 * 1024,
    )
    .await;
    let bridge_back_elapsed = t_bridge_back.elapsed();
    assert_eq!(st_b, StatusCode::PARTIAL_CONTENT);
    assert_eq!(back_http, synth_slice(back_10mb, 64 * 1024));
    assert_eq!(
        count_chunk_hits(&fetched_chunks, back_chunk),
        back_hits_before
    );
    let bridge_back_limit_ms = if cfg!(debug_assertions) { 80 } else { 5 };
    assert!(
        bridge_back_elapsed < Duration::from_millis(bridge_back_limit_ms),
        "bridge -10MB cushion seek took {bridge_back_elapsed:?}, expected < {bridge_back_limit_ms}ms"
    );

    let far_offset = 15_000_000_000u64;
    let far_epoch = session.begin_playback_epoch();
    let far_data = session
        .read_range_with_role(
            far_offset,
            64 * 1024,
            ReadRole::Playback { epoch: far_epoch },
        )
        .await
        .expect("far jump");
    assert_eq!(far_data, synth_slice(far_offset, 64 * 1024));

    let _ = session
        .read_range_with_role(back_10mb, 64, ReadRole::Probe)
        .await
        .expect("re-read evicted chunk");
    assert!(
        count_chunk_hits(&fetched_chunks, back_chunk) > back_hits_before,
        "chunks older than the 64 MiB cushion must be evicted after jumping far forward"
    );

    let _ = session
        .read_range_with_role(0, 64, ReadRole::Probe)
        .await
        .expect("pinned head survives eviction");
    let _ = session
        .read_range_with_role(DUNE_CUES_OFFSET, 64, ReadRole::Probe)
        .await
        .expect("pinned tail survives eviction");
    assert_eq!(count_range_hits(&fetched_chunks, 0, 7), head_hits_before);
    assert_eq!(
        count_range_hits(&fetched_chunks, tail_first, tail_last),
        tail_hits_before
    );

    bridge.shutdown().await;
}
