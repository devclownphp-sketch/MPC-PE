use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use http::{HeaderMap, Method, StatusCode};
use http_body_util::Full;
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, mpsc, watch};

use crate::container_probe::PINNED_HEAD_BYTES;
use crate::error::StreamError;
use crate::logger::log_action;
use crate::range::{ByteRange, parse_http_range_header};
use crate::session::{METADATA_EPOCH_GUARD_DISTANCE, ReadRole, StreamSession};
use crate::url_policy::redact_bridge_path;

type BoxedBody = Box<dyn Body<Data = Bytes, Error = std::io::Error> + Send + Unpin>;

struct ChannelBody {
    rx: mpsc::Receiver<Result<Frame<Bytes>, std::io::Error>>,
    remaining: Option<u64>,
}

impl Body for ChannelBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match Pin::new(&mut self.rx).poll_recv(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(rem) = self.remaining.as_mut()
                    && let Some(data) = frame.data_ref()
                {
                    *rem = rem.saturating_sub(data.len() as u64);
                }
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(Some(Err(e))) => Poll::Ready(Some(Err(e))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }

    fn size_hint(&self) -> SizeHint {
        match self.remaining {
            Some(rem) => SizeHint::with_exact(rem),
            None => SizeHint::default(),
        }
    }
}

fn full_body(bytes: impl Into<Bytes>) -> BoxedBody {
    let b = Full::new(bytes.into());
    Box::new(MapInfallibleBody(b))
}

struct MapInfallibleBody(Full<Bytes>);

impl Body for MapInfallibleBody {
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

#[derive(Clone)]
pub struct BridgeState {
    session: StreamSession,
    stream_token: String,
    control_token: String,
    bound_addr: SocketAddr,
    safe_filename: String,
    shutdown_tx: watch::Sender<bool>,
}

pub struct LocalBridge {
    state: Arc<BridgeState>,
    shutdown_rx: watch::Receiver<bool>,
    join_handle: Option<tokio::task::JoinHandle<()>>,
    shm_mapping_name: Option<String>,
    #[cfg(windows)]
    shm_stop: Option<pe_shm_win::WinShmStopSignal>,
    #[cfg(windows)]
    shm_thread: Option<std::thread::JoinHandle<()>>,
}

impl LocalBridge {
    pub async fn start(session: StreamSession, filename_hint: &str) -> Result<Self, StreamError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| StreamError::Internal(format!("failed to bind loopback bridge: {e}")))?;
        let bound_addr = listener
            .local_addr()
            .map_err(|e| StreamError::Internal(format!("failed to read local addr: {e}")))?;

        let stream_token = generate_hex_token_256()?;
        let control_token = generate_hex_token_256()?;
        let safe_filename = sanitize_filename(
            filename_hint,
            session.metadata().container_format.as_deref(),
        );
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let state = Arc::new(BridgeState {
            session,
            stream_token,
            control_token,
            bound_addr,
            safe_filename,
            shutdown_tx,
        });
        log_action(
            "bridge",
            &format!("listening addr={} file={}", bound_addr, state.safe_filename),
        );

        let accept_state = Arc::clone(&state);
        let mut accept_shutdown = shutdown_rx.clone();
        let conn_semaphore = Arc::new(Semaphore::new(16));

        let join_handle = tokio::spawn(async move {
            loop {
                if *accept_shutdown.borrow() {
                    break;
                }
                let accepted = tokio::select! {
                    _ = accept_shutdown.changed() => break,
                    res = listener.accept() => res,
                };

                let Ok((tcp, peer_addr)) = accepted else {
                    continue;
                };
                if !peer_addr.ip().is_loopback() {
                    continue;
                }
                let Ok(permit) = Arc::clone(&conn_semaphore).try_acquire_owned() else {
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
                        async move { Ok::<_, std::convert::Infallible>(handle_request(st, req).await) }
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

        let mut shm_mapping_name = None;
        #[cfg(windows)]
        let mut shm_stop = None;
        #[cfg(windows)]
        let mut shm_thread = None;

        #[cfg(windows)]
        if let Some(total_len) = state.session.metadata().content_length
            && total_len > 0
            && state.session.metadata().is_seekable
            && state.session.metadata().range_verified
            && let Ok(mut server) = pe_shm_win::WinShmServer::create(
                &state.stream_token,
                total_len,
                pe_shm_bridge::DEFAULT_SHM_SLAB_BYTES,
                true,
            )
        {
            shm_mapping_name = Some(server.names().mapping.clone());
            shm_stop = Some(server.stop_handle());
            let rt_handle = tokio::runtime::Handle::current();
            let shm_session = state.session.clone();
            let shm_shutdown = state.shutdown_tx.subscribe();
            let t_handle = std::thread::spawn(move || {
                let mut active_epoch: u64 = 0;
                let mut last_end: u64 = 0;
                loop {
                    if *shm_shutdown.borrow() || shm_session.is_cancelled() {
                        break;
                    }
                    let res = server.serve_next(50, |req_off, dst| {
                        if *shm_shutdown.borrow() || shm_session.is_cancelled() {
                            return Err(pe_shm_bridge::ShmError::Closed);
                        }
                        let is_meta = shm_session.is_metadata_head_or_tail_offset(req_off);
                        let is_seq = last_end > 0
                            && req_off >= last_end
                            && req_off <= last_end.saturating_add(8 * 1024 * 1024);
                        for attempt in 0..3u8 {
                            if *shm_shutdown.borrow() || shm_session.is_cancelled() {
                                return Err(pe_shm_bridge::ShmError::Closed);
                            }
                            let role = if is_meta || attempt == 2 {
                                ReadRole::Probe
                            } else {
                                if active_epoch == 0
                                    || !is_seq
                                    || !shm_session.is_playback_epoch_current(active_epoch)
                                {
                                    active_epoch = shm_session.begin_playback_epoch();
                                }
                                ReadRole::Playback {
                                    epoch: active_epoch,
                                }
                            };
                            let read_len = if shm_session.is_range_cached(req_off, dst.len() as u64)
                            {
                                dst.len()
                            } else {
                                dst.len().min(512 * 1024)
                            };
                            let mut cancel_watch = shm_shutdown.clone();
                            let read_res = rt_handle.block_on(async {
                                tokio::select! {
                                    biased;
                                    _ = cancel_watch.wait_for(|&v| v) => Err(StreamError::Cancelled),
                                    r = shm_session.read_range_with_role(req_off, read_len as u64, role) => r,
                                }
                            });
                            match read_res {
                                Ok(bytes) => {
                                    let n = bytes.len().min(dst.len());
                                    dst[..n].copy_from_slice(&bytes[..n]);
                                    if !is_meta {
                                        last_end = req_off.saturating_add(n as u64);
                                    }
                                    return Ok(n);
                                }
                                Err(StreamError::Cancelled) => {
                                    if *shm_shutdown.borrow() || shm_session.is_cancelled() {
                                        return Err(pe_shm_bridge::ShmError::Closed);
                                    }
                                    active_epoch = shm_session.begin_playback_epoch();
                                    continue;
                                }
                                Err(e) => {
                                    log_action(
                                        "shm",
                                        &format!(
                                            "read error off={req_off} len={read_len}: {e}"
                                        ),
                                    );
                                    return Err(pe_shm_bridge::ShmError::OutOfBounds);
                                }
                            }
                        }
                        Err(pe_shm_bridge::ShmError::OutOfBounds)
                    });
                    if matches!(res, Err(pe_shm_bridge::ShmError::Closed)) {
                        break;
                    }
                }
                server.mark_closed();
            });
            shm_thread = Some(t_handle);
        }

        Ok(Self {
            state,
            shutdown_rx,
            join_handle: Some(join_handle),
            shm_mapping_name,
            #[cfg(windows)]
            shm_stop,
            #[cfg(windows)]
            shm_thread,
        })
    }

    pub fn shm_mapping_name(&self) -> Option<&str> {
        self.shm_mapping_name.as_deref()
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

    pub fn bound_addr(&self) -> SocketAddr {
        self.state.bound_addr
    }

    pub fn session(&self) -> &StreamSession {
        &self.state.session
    }

    pub async fn wait_for_shutdown(&mut self) {
        while !*self.shutdown_rx.borrow() {
            if self.shutdown_rx.changed().await.is_err() {
                break;
            }
        }
    }

    pub async fn shutdown(mut self) {
        let _ = self.state.shutdown_tx.send(true);
        self.state.session.cancel();
        #[cfg(windows)]
        {
            if let Some(sig) = self.shm_stop.take() {
                sig.signal_stop();
            }
            if let Some(th) = self.shm_thread.take() {
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = th.join();
                })
                .await;
            }
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.await;
        }
    }
}

async fn handle_request(state: Arc<BridgeState>, req: Request<Incoming>) -> Response<BoxedBody> {
    if !is_valid_host(req.headers(), state.bound_addr) {
        log_action("bridge", "rejected request: invalid Host header");
        return text_response(StatusCode::FORBIDDEN, "forbidden host");
    }
    if has_non_empty_origin(req.headers()) {
        log_action("bridge", "rejected request: cross-origin Origin header");
        return text_response(StatusCode::FORBIDDEN, "cross-origin requests forbidden");
    }

    let path = req.uri().path();
    if path == "/control/status" && *req.method() == Method::GET {
        return handle_control_status(&state, req.headers());
    }
    if path == "/control/throttle" && *req.method() == Method::POST {
        return handle_control_throttle(&state, req.uri().query(), req.headers());
    }
    if path == "/control/stop" && *req.method() == Method::POST {
        log_action("bridge", "received /control/stop");
        return handle_control_stop(&state, req.headers());
    }

    if *state.shutdown_tx.borrow() || state.session.is_cancelled() {
        log_action("bridge", "rejected request: stream session closed");
        return text_response(StatusCode::GONE, "stream session closed");
    }

    if !authorize_stream_request(&state, path, req.headers()) {
        log_action(
            "bridge",
            &format!(
                "unauthorized stream access path={}",
                redact_bridge_path(path)
            ),
        );
        return text_response(StatusCode::FORBIDDEN, "unauthorized stream access");
    }

    if *req.method() != Method::GET && *req.method() != Method::HEAD {
        log_action("bridge", &format!("rejected method={}", req.method()));
        return text_response(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
    }

    let range_info = sanitize_log_header(
        req.headers()
            .get(http::header::RANGE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("none"),
    );
    let ua_info = sanitize_log_header(
        req.headers()
            .get(http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("-"),
    );
    log_action(
        "bridge",
        &format!(
            "incoming {} path={} range={} ua={}",
            req.method(),
            redact_bridge_path(path),
            range_info,
            ua_info
        ),
    );

    serve_stream_request(state, req).await
}

fn handle_control_status(state: &BridgeState, headers: &HeaderMap) -> Response<BoxedBody> {
    let provided = headers
        .get("x-control-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !ct_eq(provided.as_bytes(), state.control_token.as_bytes()) {
        return text_response(StatusCode::FORBIDDEN, "unauthorized control access");
    }

    state.session.refresh_ping_background();

    let payload = serde_json::json!({
        "active": !state.session.is_cancelled(),
        "metadata": state.session.metadata(),
        "metrics": state.session.metrics_snapshot(),
    });
    match serde_json::to_vec(&payload) {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(http::header::CONTENT_TYPE, "application/json")
            .header(http::header::CACHE_CONTROL, "no-store")
            .body(full_body(bytes))
            .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "response error")),
        Err(_) => text_response(StatusCode::INTERNAL_SERVER_ERROR, "serialization error"),
    }
}

const MAX_THROTTLE_BPS: u64 = 10_000_000_000;

fn sanitize_log_header(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect()
}

fn handle_control_throttle(
    state: &BridgeState,
    query: Option<&str>,
    headers: &HeaderMap,
) -> Response<BoxedBody> {
    let provided = headers
        .get("x-control-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !ct_eq(provided.as_bytes(), state.control_token.as_bytes()) {
        return text_response(StatusCode::FORBIDDEN, "unauthorized control access");
    }

    let mut bps_opt: Option<u64> = None;
    let Some(q) = query.filter(|s| !s.is_empty()) else {
        return text_response(
            StatusCode::BAD_REQUEST,
            "missing or invalid bps query parameter",
        );
    };
    for pair in q.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            return text_response(StatusCode::BAD_REQUEST, "malformed query parameter");
        };
        if k != "bps" || bps_opt.is_some() {
            return text_response(
                StatusCode::BAD_REQUEST,
                "unexpected or duplicate query parameter",
            );
        }
        let Ok(parsed) = v.trim().parse::<u64>() else {
            return text_response(StatusCode::BAD_REQUEST, "invalid bps value");
        };
        if parsed > MAX_THROTTLE_BPS {
            return text_response(StatusCode::BAD_REQUEST, "bps exceeds maximum allowed cap");
        }
        bps_opt = Some(parsed);
    }
    let Some(bps) = bps_opt else {
        return text_response(
            StatusCode::BAD_REQUEST,
            "missing or invalid bps query parameter",
        );
    };

    state.session.set_max_rx_bytes_per_sec(bps);
    log_action("bridge", &format!("throttle updated bps={bps}"));

    let payload = serde_json::json!({
        "ok": true,
        "max_rx_bytes_per_sec": bps,
    });
    match serde_json::to_vec(&payload) {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(http::header::CONTENT_TYPE, "application/json")
            .header(http::header::CACHE_CONTROL, "no-store")
            .body(full_body(bytes))
            .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "response error")),
        Err(_) => text_response(StatusCode::INTERNAL_SERVER_ERROR, "serialization error"),
    }
}

fn handle_control_stop(state: &BridgeState, headers: &HeaderMap) -> Response<BoxedBody> {
    let provided = headers
        .get("x-control-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !ct_eq(provided.as_bytes(), state.control_token.as_bytes()) {
        return text_response(StatusCode::FORBIDDEN, "unauthorized control access");
    }
    state.session.cancel();
    let _ = state.shutdown_tx.send(true);
    text_response(StatusCode::OK, "stopped")
}

async fn serve_stream_request(
    state: Arc<BridgeState>,
    req: Request<Incoming>,
) -> Response<BoxedBody> {
    let meta = state.session.metadata().clone();
    let is_seekable = meta.range_verified && meta.is_seekable;
    let total_opt = if is_seekable {
        let Some(total) = meta.content_length else {
            return text_response(StatusCode::BAD_GATEWAY, "unknown content length");
        };
        Some(total)
    } else {
        state.session.sequential_total_bytes()
    };

    let range_hdr = req
        .headers()
        .get(http::header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    let total_label = total_opt
        .map(|t| t.to_string())
        .unwrap_or_else(|| "*".to_string());
    let accept_ranges_val = if is_seekable { "bytes" } else { "none" };

    let parsed_range: Option<ByteRange> = match range_hdr {
        Some(raw) => {
            let trimmed = raw.trim().to_ascii_lowercase();
            if !is_seekable && total_opt.is_none() && trimmed == "bytes=0-" {
                None
            } else {
                match parse_http_range_header(&raw, total_opt) {
                    Ok(Some(r)) => {
                        if !is_seekable
                            && r.start > 0
                            && !state.session.sequential_can_serve(r.start)
                        {
                            return Response::builder()
                                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                                .header(http::header::ACCEPT_RANGES, "none")
                                .header(
                                    http::header::CONTENT_RANGE,
                                    format!("bytes */{total_label}"),
                                )
                                .header(http::header::CACHE_CONTROL, "no-store")
                                .body(full_body(Bytes::new()))
                                .unwrap_or_else(|_| {
                                    text_response(StatusCode::RANGE_NOT_SATISFIABLE, "416")
                                });
                        }
                        Some(r)
                    }
                    Ok(None) => None,
                    Err(StreamError::RangeNotSatisfiable)
                    | Err(StreamError::NonSeekableResource) => {
                        return Response::builder()
                            .status(StatusCode::RANGE_NOT_SATISFIABLE)
                            .header(http::header::ACCEPT_RANGES, accept_ranges_val)
                            .header(
                                http::header::CONTENT_RANGE,
                                format!("bytes */{total_label}"),
                            )
                            .header(http::header::CACHE_CONTROL, "no-store")
                            .body(full_body(Bytes::new()))
                            .unwrap_or_else(|_| {
                                text_response(StatusCode::RANGE_NOT_SATISFIABLE, "416")
                            });
                    }
                    Err(_) => {
                        return text_response(StatusCode::BAD_REQUEST, "invalid Range header");
                    }
                }
            }
        }
        None => None,
    };

    let content_type = meta
        .content_type
        .as_deref()
        .unwrap_or("application/octet-stream");

    let (status, serve_range, known_len) = match parsed_range {
        Some(r) => {
            if !is_seekable && r.start == 0 && total_opt.is_some_and(|t| r.end + 1 == t) {
                let len = r.len().ok();
                (StatusCode::OK, r, len)
            } else {
                let Ok(len) = r.len() else {
                    return text_response(StatusCode::INTERNAL_SERVER_ERROR, "range overflow");
                };
                (StatusCode::PARTIAL_CONTENT, r, Some(len))
            }
        }
        None => match total_opt {
            Some(0) => {
                return Response::builder()
                    .status(StatusCode::OK)
                    .header(http::header::CONTENT_TYPE, content_type)
                    .header(http::header::ACCEPT_RANGES, accept_ranges_val)
                    .header(http::header::CONTENT_LENGTH, "0")
                    .header(http::header::CACHE_CONTROL, "no-store")
                    .body(full_body(Bytes::new()))
                    .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "err"));
            }
            Some(total_len) => (
                StatusCode::OK,
                ByteRange {
                    start: 0,
                    end: total_len - 1,
                },
                Some(total_len),
            ),
            None => (
                StatusCode::OK,
                ByteRange {
                    start: 0,
                    end: u64::MAX - 1,
                },
                None,
            ),
        },
    };

    let mut builder = Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, content_type)
        .header(http::header::ACCEPT_RANGES, accept_ranges_val)
        .header(http::header::CACHE_CONTROL, "no-store");

    if let Some(len) = known_len {
        builder = builder.header(http::header::CONTENT_LENGTH, len.to_string());
    }

    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            http::header::CONTENT_RANGE,
            format!(
                "bytes {}-{}/{total_label}",
                serve_range.start, serve_range.end
            ),
        );
    }

    let resp_status = status.as_u16();
    let method_str = req.method().as_str().to_string();
    log_action(
        "bridge",
        &format!(
            "responding {} status={} start={} end={} len={:?} seekable={}",
            method_str, resp_status, serve_range.start, serve_range.end, known_len, is_seekable
        ),
    );

    if *req.method() == Method::HEAD {
        return builder
            .body(full_body(Bytes::new()))
            .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "err"));
    }

    let is_probe_req = known_len.is_some_and(|l| l <= 2 * 1024 * 1024);
    let is_meta_offset = is_seekable
        && state
            .session
            .is_metadata_head_or_tail_offset(serve_range.start);
    let is_meta_head_open =
        is_meta_offset && !is_probe_req && serve_range.start < PINNED_HEAD_BYTES;
    let mut role = if is_seekable && (is_probe_req || is_meta_offset) {
        ReadRole::Probe
    } else if is_seekable {
        let epoch = state.session.begin_playback_epoch();
        ReadRole::Playback { epoch }
    } else {
        ReadRole::Playback { epoch: 0 }
    };
    let mut playback_epoch_opt = match role {
        ReadRole::Playback { epoch } if is_seekable => Some(epoch),
        _ => None,
    };
    let mut is_probe_role = matches!(role, ReadRole::Probe);
    let chan_cap = if is_probe_role { 2 } else { 4 };

    log_action(
        "bridge",
        &format!(
            "role={} meta_guard={} start={} len={:?}",
            if is_probe_role { "probe" } else { "playback" },
            is_meta_offset,
            serve_range.start,
            known_len
        ),
    );

    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, std::io::Error>>(chan_cap);
    let session = state.session.clone();
    let mut shutdown_watch = state.shutdown_tx.subscribe();
    let mut epoch_watch = session.subscribe_playback_epoch();

    tokio::spawn(async move {
        let mut cursor = serve_range.start;
        let mut frame_idx: u64 = 0;

        while cursor <= serve_range.end {
            if *shutdown_watch.borrow() || session.is_cancelled() || tx.is_closed() {
                break;
            }
            if playback_epoch_opt.is_none()
                && is_meta_head_open
                && cursor >= METADATA_EPOCH_GUARD_DISTANCE
            {
                let ep = session.begin_playback_epoch();
                role = ReadRole::Playback { epoch: ep };
                playback_epoch_opt = Some(ep);
                is_probe_role = false;
                epoch_watch = session.subscribe_playback_epoch();
            }
            if let Some(ep) = playback_epoch_opt
                && !session.is_playback_epoch_current(ep)
            {
                break;
            }
            let step = progressive_step(frame_idx, is_probe_role);
            let remaining = serve_range.end.saturating_sub(cursor).saturating_add(1);
            let req_len = remaining.min(step);

            let read_res = tokio::select! {
                _ = shutdown_watch.changed() => break,
                _ = tx.closed() => break,
                _ = async {
                    if let Some(ep) = playback_epoch_opt {
                        loop {
                            if *epoch_watch.borrow() != ep {
                                break;
                            }
                            if epoch_watch.changed().await.is_err() {
                                std::future::pending::<()>().await;
                            }
                        }
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => break,
                r = async {
                    if is_seekable {
                        session.read_range_with_role(cursor, req_len, role).await
                    } else {
                        session.read_sequential_bridge_range(cursor, req_len).await
                    }
                } => r,
            };

            match read_res {
                Ok(chunk) => {
                    if chunk.is_empty() {
                        break;
                    }
                    let got = chunk.len() as u64;
                    if tx.send(Ok(Frame::data(chunk))).await.is_err() {
                        break;
                    }
                    cursor = cursor.saturating_add(got);
                    frame_idx = frame_idx.saturating_add(1);
                }
                Err(StreamError::Cancelled) => {
                    break;
                }
                Err(e) => {
                    log_action(
                        "bridge",
                        &format!("stream read error at offset {}: {}", cursor, e),
                    );
                    let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                    break;
                }
            }
        }
    });

    let body: BoxedBody = Box::new(ChannelBody {
        rx,
        remaining: known_len,
    });

    builder
        .body(body)
        .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "err"))
}

fn progressive_step(frame_idx: u64, is_probe: bool) -> u64 {
    let base = match frame_idx {
        0 => 64 * 1024,
        1 => 256 * 1024,
        _ => 1024 * 1024,
    };
    if is_probe { base.min(256 * 1024) } else { base }
}

fn authorize_stream_request(state: &BridgeState, path: &str, headers: &HeaderMap) -> bool {
    if let Some(rest) = path.strip_prefix("/s/") {
        let token_part = rest.split('/').next().unwrap_or("");
        if ct_eq(token_part.as_bytes(), state.stream_token.as_bytes()) {
            return true;
        }
    }
    if let Some(tok) = headers.get("x-stream-token").and_then(|v| v.to_str().ok())
        && path == format!("/stream/{}", state.safe_filename)
        && ct_eq(tok.as_bytes(), state.stream_token.as_bytes())
    {
        return true;
    }
    false
}

fn is_valid_host(headers: &HeaderMap, bound: SocketAddr) -> bool {
    let Some(host_val) = headers
        .get(http::header::HOST)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let expected_ip = bound.to_string();
    let expected_lh = format!("localhost:{}", bound.port());
    host_val.eq_ignore_ascii_case(&expected_ip) || host_val.eq_ignore_ascii_case(&expected_lh)
}

fn has_non_empty_origin(headers: &HeaderMap) -> bool {
    headers
        .get(http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_hex_token_256() -> Result<String, StreamError> {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|e| StreamError::Internal(format!("CSPRNG error: {e}")))?;
    let mut hex = String::with_capacity(64);
    for byte in buf {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok(hex)
}

fn ext_from_container_format(container_format: Option<&str>) -> &'static str {
    let Some(fmt) = container_format else {
        return ".mkv";
    };
    let lower = fmt.to_ascii_lowercase();
    if lower.contains("mp4") || lower.contains("m4a") {
        ".mp4"
    } else if lower.contains("quicktime") || lower.contains("mov") {
        ".mov"
    } else if lower.contains("webm") {
        ".webm"
    } else if lower.contains("avi") {
        ".avi"
    } else if lower.contains("mpeg-ts") {
        ".ts"
    } else if lower.contains("flv") {
        ".flv"
    } else if lower.contains("flac") {
        ".flac"
    } else if lower.contains("wav") {
        ".wav"
    } else if lower.contains("mp3") {
        ".mp3"
    } else {
        ".mkv"
    }
}

fn sanitize_filename(raw: &str, container_format: Option<&str>) -> String {
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or("stream.mkv");
    let cleaned_all: String = leaf
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if cleaned_all.is_empty() || cleaned_all == "." || cleaned_all == ".." {
        return format!("stream{}", ext_from_container_format(container_format));
    }

    let (stem_raw, ext_raw) = match cleaned_all.rfind('.') {
        Some(dot) if dot > 0 && cleaned_all.len() - dot <= 8 => {
            (&cleaned_all[..dot], &cleaned_all[dot..])
        }
        _ => (
            cleaned_all.as_str(),
            ext_from_container_format(container_format),
        ),
    };

    let stem: String = stem_raw.chars().take(52).collect();
    if stem.is_empty() {
        format!("stream{ext_raw}")
    } else {
        format!("{stem}{ext_raw}")
    }
}

fn text_response(status: StatusCode, msg: &str) -> Response<BoxedBody> {
    Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(http::header::CACHE_CONTROL, "no-store")
        .body(full_body(Bytes::copy_from_slice(msg.as_bytes())))
        .unwrap_or_else(|_| Response::new(full_body(Bytes::new())))
}
