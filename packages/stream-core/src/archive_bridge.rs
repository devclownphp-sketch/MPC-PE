#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderMap, Method, StatusCode};
use http_body_util::Full;
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use pe_archive::{ArchiveEntry, inspect_archive};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, mpsc, watch};

use crate::error::StreamError;
use crate::range::parse_http_range_header;

type BoxedBody = Box<dyn Body<Data = Bytes, Error = std::io::Error> + Send + Unpin>;

struct ArchiveChanBody {
    rx: mpsc::Receiver<Result<Frame<Bytes>, std::io::Error>>,
    remaining: u64,
}

impl Body for ArchiveChanBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match std::pin::Pin::new(&mut self.rx).poll_recv(cx) {
            std::task::Poll::Ready(Some(Ok(frame))) => {
                if let Some(d) = frame.data_ref() {
                    self.remaining = self.remaining.saturating_sub(d.len() as u64);
                }
                std::task::Poll::Ready(Some(Ok(frame)))
            }
            other => other,
        }
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.remaining)
    }
}

struct FullBodyWrap(Full<Bytes>);

impl Body for FullBodyWrap {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match std::pin::Pin::new(&mut self.0).poll_frame(cx) {
            std::task::Poll::Ready(Some(Ok(f))) => std::task::Poll::Ready(Some(Ok(f))),
            std::task::Poll::Ready(Some(Err(e))) => match e {},
            std::task::Poll::Ready(None) => std::task::Poll::Ready(None),
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    }

    fn size_hint(&self) -> SizeHint {
        self.0.size_hint()
    }
}

fn full_boxed(body: impl Into<Bytes>) -> BoxedBody {
    Box::new(FullBodyWrap(Full::new(body.into())))
}

fn plain_resp(status: StatusCode, body: impl Into<Bytes>) -> Response<BoxedBody> {
    Response::builder()
        .status(status)
        .header(http::header::CACHE_CONTROL, "no-store")
        .body(full_boxed(body))
        .unwrap_or_else(|_| Response::new(full_boxed(Bytes::from_static(b"err"))))
}

struct ArchiveBridgeState {
    archive_path: PathBuf,
    entry: ArchiveEntry,
    token: String,
    bound_addr: SocketAddr,
    safe_name: String,
    shutdown_tx: watch::Sender<bool>,
}

pub struct LocalArchiveBridge {
    state: Arc<ArchiveBridgeState>,
    shutdown_rx: watch::Receiver<bool>,
    join_handle: Option<tokio::task::JoinHandle<()>>,
}

impl LocalArchiveBridge {
    pub async fn start(
        archive_path: &Path,
        requested_index: Option<usize>,
    ) -> Result<(Self, ArchiveEntry), StreamError> {
        let mut f = File::open(archive_path)
            .map_err(|e| StreamError::Internal(format!("open archive failed: {e}")))?;
        let index = inspect_archive(&mut f)
            .map_err(|e| StreamError::Internal(format!("archive inspect failed: {e:?}")))?;

        let selected = match requested_index {
            Some(idx) => index
                .entries
                .into_iter()
                .find(|e| e.index == idx && e.stored_uncompressed && e.byte_len > 0),
            None => index
                .entries
                .into_iter()
                .filter(|e| e.stored_uncompressed && e.is_media && e.byte_len > 0)
                .max_by_key(|e| e.byte_len),
        }
        .ok_or_else(|| {
            StreamError::Internal(
                "No uncompressed stored media entry found in archive (store mode 0 required for zero-extraction streaming)".to_string(),
            )
        })?;

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| StreamError::Internal(format!("archive bridge bind failed: {e}")))?;
        let bound_addr = listener
            .local_addr()
            .map_err(|e| StreamError::Internal(format!("archive bridge addr failed: {e}")))?;

        let mut raw_tok = [0u8; 32];
        getrandom::fill(&mut raw_tok)
            .map_err(|e| StreamError::Internal(format!("csprng failed: {e}")))?;
        let token: String = raw_tok.iter().map(|b| format!("{b:02x}")).collect();

        let base_leaf = selected
            .name
            .rsplit('/')
            .next()
            .unwrap_or("archive_media.mkv");
        let safe_name: String = base_leaf
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .take(96)
            .collect();
        let safe_name = if safe_name.is_empty() {
            "archive_media.mkv".to_string()
        } else {
            safe_name
        };

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let state = Arc::new(ArchiveBridgeState {
            archive_path: archive_path.to_path_buf(),
            entry: selected.clone(),
            token,
            bound_addr,
            safe_name,
            shutdown_tx,
        });

        let accept_state = Arc::clone(&state);
        let mut accept_shutdown = shutdown_rx.clone();
        let sem = Arc::new(Semaphore::new(8));

        let join_handle = tokio::spawn(async move {
            loop {
                if *accept_shutdown.borrow() {
                    break;
                }
                let accepted = tokio::select! {
                    _ = accept_shutdown.changed() => break,
                    res = listener.accept() => res,
                };
                let Ok((tcp, peer)) = accepted else {
                    continue;
                };
                if !peer.ip().is_loopback() {
                    continue;
                }
                let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else {
                    continue;
                };
                let st = Arc::clone(&accept_state);
                let mut conn_sd = accept_state.shutdown_tx.subscribe();
                let _ = tcp.set_nodelay(true);
                tokio::spawn(async move {
                    let _permit = permit;
                    let io = TokioIo::new(tcp);
                    let svc = service_fn(move |req| {
                        let st2 = Arc::clone(&st);
                        async move { Ok::<_, std::convert::Infallible>(handle_archive_req(st2, req)) }
                    });
                    let conn = hyper::server::conn::http1::Builder::new().serve_connection(io, svc);
                    tokio::pin!(conn);
                    tokio::select! {
                        _ = conn.as_mut() => {}
                        _ = conn_sd.changed() => { conn.as_mut().graceful_shutdown(); }
                    }
                });
            }
        });

        Ok((
            Self {
                state,
                shutdown_rx,
                join_handle: Some(join_handle),
            },
            selected,
        ))
    }

    pub fn bridge_url(&self) -> String {
        format!(
            "http://{}/a/{}/{}",
            self.state.bound_addr, self.state.token, self.state.safe_name
        )
    }

    pub fn control_token(&self) -> &str {
        &self.state.token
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
        if let Some(h) = self.join_handle.take() {
            let _ = h.await;
        }
    }
}

fn check_host(headers: &HeaderMap, addr: SocketAddr) -> bool {
    let Some(h) = headers
        .get(http::header::HOST)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    h == addr.to_string() || h == format!("localhost:{}", addr.port())
}

fn handle_archive_req(
    state: Arc<ArchiveBridgeState>,
    req: Request<Incoming>,
) -> Response<BoxedBody> {
    if !check_host(req.headers(), state.bound_addr) {
        return plain_resp(StatusCode::FORBIDDEN, "forbidden host");
    }
    if req.headers().get(http::header::ORIGIN).is_some() {
        return plain_resp(StatusCode::FORBIDDEN, "cross-origin forbidden");
    }
    let expected = format!("/a/{}/{}", state.token, state.safe_name);
    if req.uri().path() != expected {
        return plain_resp(StatusCode::NOT_FOUND, "not found");
    }
    if *req.method() != Method::GET && *req.method() != Method::HEAD {
        return plain_resp(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
    }

    let total = state.entry.byte_len;
    let range_hdr = req
        .headers()
        .get(http::header::RANGE)
        .and_then(|v| v.to_str().ok());

    let (status, start, end) = if let Some(rh) = range_hdr {
        match parse_http_range_header(rh, Some(total)) {
            Ok(Some(br)) => (StatusCode::PARTIAL_CONTENT, br.start, br.end),
            Ok(None) => (StatusCode::OK, 0, total.saturating_sub(1)),
            Err(_) => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(http::header::CONTENT_RANGE, format!("bytes */{total}"))
                    .body(full_boxed(Bytes::new()))
                    .unwrap_or_else(|_| plain_resp(StatusCode::RANGE_NOT_SATISFIABLE, ""));
            }
        }
    } else {
        (StatusCode::OK, 0, total.saturating_sub(1))
    };

    let len = end.saturating_sub(start).saturating_add(1);
    let mut builder = Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, "application/octet-stream")
        .header(http::header::ACCEPT_RANGES, "bytes")
        .header(http::header::CONTENT_LENGTH, len.to_string())
        .header(http::header::CACHE_CONTROL, "no-store");
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            http::header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total}"),
        );
    }

    if *req.method() == Method::HEAD {
        return builder
            .body(full_boxed(Bytes::new()))
            .unwrap_or_else(|_| plain_resp(StatusCode::INTERNAL_SERVER_ERROR, "err"));
    }

    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, std::io::Error>>(4);
    let path = state.archive_path.clone();
    let base_off = state.entry.data_offset;
    tokio::task::spawn_blocking(move || {
        let Ok(mut f) = File::open(&path) else {
            return;
        };
        if f.seek(SeekFrom::Start(base_off + start)).is_err() {
            return;
        }
        let mut rem = len;
        let mut buf = vec![0u8; 256 * 1024];
        while rem > 0 && !tx.is_closed() {
            let want = (rem as usize).min(buf.len());
            match f.read(&mut buf[..want]) {
                Ok(0) => break,
                Ok(n) => {
                    rem = rem.saturating_sub(n as u64);
                    if tx
                        .blocking_send(Ok(Frame::data(Bytes::copy_from_slice(&buf[..n]))))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let body: BoxedBody = Box::new(ArchiveChanBody { rx, remaining: len });
    builder
        .body(body)
        .unwrap_or_else(|_| plain_resp(StatusCode::INTERNAL_SERVER_ERROR, "err"))
}
