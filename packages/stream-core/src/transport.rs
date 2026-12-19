use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use http_body_util::{BodyExt, Empty};
use hyper::Request;
use hyper::client::conn::http1::SendRequest;
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::net::{TcpStream, lookup_host};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;
use url::Url;

use crate::error::StreamError;
use crate::metrics::StreamMetrics;
use crate::url_policy::{
    UrlPolicy, is_allowed_custom_header_name, is_forbidden_ip, same_origin, validate_url,
};

const DEFAULT_BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
pub struct CustomHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct HttpResponseData {
    pub final_url: Url,
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

pub struct HttpStreamResponse {
    pub final_url: Url,
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: hyper::body::Incoming,
    _conn: PooledConn,
}

struct PooledConn {
    sender: SendRequest<Empty<Bytes>>,
    conn_task: JoinHandle<()>,
    last_used: Instant,
}

impl Drop for PooledConn {
    fn drop(&mut self) {
        self.conn_task.abort();
    }
}

type PoolKey = (String, u16, bool);
type DnsCacheMap = HashMap<(String, u16), (Vec<SocketAddr>, Instant)>;

#[derive(Clone)]
pub struct HttpTransport {
    policy: UrlPolicy,
    tls_config: Arc<rustls::ClientConfig>,
    connect_timeout: Duration,
    request_timeout: Duration,
    dns_cache: Arc<Mutex<DnsCacheMap>>,
    conn_pool: Arc<Mutex<HashMap<PoolKey, Vec<PooledConn>>>>,
    last_ping_at: Arc<Mutex<Instant>>,
}

impl HttpTransport {
    #[allow(deprecated)]
    pub fn new(policy: UrlPolicy) -> Result<Self, StreamError> {
        let root_store =
            rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let mut tls_config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|e| StreamError::Tls(e.to_string()))?
        .with_root_certificates(root_store)
        .with_no_client_auth();
        tls_config.alpn_protocols = vec![b"http/1.1".to_vec()];

        Ok(Self {
            policy,
            tls_config: Arc::new(tls_config),
            connect_timeout: Duration::from_secs(8),
            request_timeout: Duration::from_secs(20),
            dns_cache: Arc::new(Mutex::new(HashMap::new())),
            conn_pool: Arc::new(Mutex::new(HashMap::new())),
            last_ping_at: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(60))),
        })
    }

    pub fn policy(&self) -> &UrlPolicy {
        &self.policy
    }

    pub async fn measure_tcp_ping(&self, url: &Url, metrics: &StreamMetrics) {
        let Some(host) = url.host_str() else {
            return;
        };
        let Some(port) = url.port_or_known_default() else {
            return;
        };
        {
            let mut guard = self.last_ping_at.lock().unwrap_or_else(|e| e.into_inner());
            if guard.elapsed() < Duration::from_secs(2) {
                return;
            }
            *guard = Instant::now();
        }
        let Ok(addrs) = self.resolve_and_validate_addrs(host, port).await else {
            return;
        };
        let Some(&addr) = addrs.first() else {
            return;
        };
        let t0 = Instant::now();
        if let Ok(Ok(stream)) =
            tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(addr)).await
        {
            let ms = (t0.elapsed().as_millis() as u64).max(1);
            metrics.set_ping_ms(ms);
            drop(stream);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_with_redirects(
        &self,
        method: Method,
        initial_url: &Url,
        range_header: Option<&str>,
        if_range_header: Option<&str>,
        custom_headers: &[CustomHeader],
        initial_allow_sensitive: bool,
        skip_body_on_200_range: bool,
        metrics: &StreamMetrics,
        cancel_rx: &watch::Receiver<bool>,
    ) -> Result<HttpResponseData, StreamError> {
        let mut current_url = initial_url.clone();
        let mut active_method = method;
        let mut redirect_count: u8 = 0;
        let mut allow_sensitive = initial_allow_sensitive;

        loop {
            if *cancel_rx.borrow() {
                return Err(StreamError::Cancelled);
            }

            let resp = self
                .send_single(
                    active_method.clone(),
                    &current_url,
                    range_header,
                    if_range_header,
                    custom_headers,
                    allow_sensitive,
                    skip_body_on_200_range && range_header.is_some(),
                    metrics,
                    cancel_rx,
                )
                .await?;

            if resp.status.is_redirection() {
                if redirect_count >= self.policy.max_redirects {
                    return Err(StreamError::TooManyRedirects(self.policy.max_redirects));
                }
                let Some(loc_val) = resp.headers.get(http::header::LOCATION) else {
                    return Err(StreamError::HttpStatus {
                        status: resp.status.as_u16(),
                        reason: "redirect missing Location header".to_string(),
                    });
                };
                let loc_str = loc_val.to_str().map_err(|_| {
                    StreamError::InvalidUrl("non-ASCII redirect Location".to_string())
                })?;
                let next_url = current_url
                    .join(loc_str)
                    .map_err(|e| StreamError::InvalidUrl(e.to_string()))?;
                let validated = validate_url(next_url.as_str())?;
                allow_sensitive &= same_origin(&current_url, &validated);
                if resp.status == StatusCode::SEE_OTHER {
                    active_method = Method::GET;
                }
                current_url = validated;
                redirect_count = redirect_count.saturating_add(1);
                continue;
            }

            return Ok(resp);
        }
    }

    pub async fn open_stream_with_redirects(
        &self,
        initial_url: &Url,
        range_header: Option<&str>,
        custom_headers: &[CustomHeader],
        initial_allow_sensitive: bool,
        metrics: &StreamMetrics,
        cancel_rx: &watch::Receiver<bool>,
    ) -> Result<HttpStreamResponse, StreamError> {
        let mut current_url = initial_url.clone();
        let mut redirect_count: u8 = 0;
        let mut allow_sensitive = initial_allow_sensitive;

        loop {
            if *cancel_rx.borrow() {
                return Err(StreamError::Cancelled);
            }

            let host = current_url
                .host_str()
                .ok_or_else(|| StreamError::InvalidUrl("missing host".to_string()))?;
            let port = current_url
                .port_or_known_default()
                .ok_or_else(|| StreamError::InvalidUrl("missing port".to_string()))?;
            let is_tls = current_url.scheme().eq_ignore_ascii_case("https");

            let req = self.build_request(
                &Method::GET,
                &current_url,
                host,
                port,
                range_header,
                None,
                custom_headers,
                allow_sensitive,
            )?;
            let approx_tx = estimate_request_tx_bytes(&req);
            metrics.inc_connections();

            let mut conn = match self.open_fresh_conn(host, port, is_tls).await {
                Ok(c) => c,
                Err(e) => {
                    metrics.dec_connections();
                    return Err(e);
                }
            };
            metrics.add_tx(approx_tx);
            let res = tokio::time::timeout(self.request_timeout, conn.sender.send_request(req))
                .await
                .map_err(|_| StreamError::Network("upstream stream request timed out".to_string()))?
                .map_err(|e| StreamError::Network(e.to_string()));
            metrics.dec_connections();

            let resp = res?;
            let status = resp.status();
            let headers = resp.headers().clone();

            if status.is_redirection() {
                if redirect_count >= self.policy.max_redirects {
                    return Err(StreamError::TooManyRedirects(self.policy.max_redirects));
                }
                let Some(loc_val) = headers.get(http::header::LOCATION) else {
                    return Err(StreamError::HttpStatus {
                        status: status.as_u16(),
                        reason: "redirect missing Location header".to_string(),
                    });
                };
                let loc_str = loc_val.to_str().map_err(|_| {
                    StreamError::InvalidUrl("non-ASCII redirect Location".to_string())
                })?;
                let next_url = current_url
                    .join(loc_str)
                    .map_err(|e| StreamError::InvalidUrl(e.to_string()))?;
                let validated = validate_url(next_url.as_str())?;
                allow_sensitive &= same_origin(&current_url, &validated);
                current_url = validated;
                redirect_count = redirect_count.saturating_add(1);
                continue;
            }

            let (_parts, body) = resp.into_parts();
            return Ok(HttpStreamResponse {
                final_url: current_url,
                status,
                headers,
                body,
                _conn: conn,
            });
        }
    }

    fn take_pooled_conn(&self, key: &PoolKey) -> Option<PooledConn> {
        let mut pool = self.conn_pool.lock().unwrap_or_else(|e| e.into_inner());
        let list = pool.get_mut(key)?;
        while let Some(conn) = list.pop() {
            if conn.last_used.elapsed() < Duration::from_secs(45) && !conn.sender.is_closed() {
                return Some(conn);
            }
            conn.conn_task.abort();
        }
        None
    }

    fn return_pooled_conn(&self, key: PoolKey, mut conn: PooledConn) {
        if conn.sender.is_closed() {
            conn.conn_task.abort();
            return;
        }
        conn.last_used = Instant::now();
        let mut pool = self.conn_pool.lock().unwrap_or_else(|e| e.into_inner());
        let list = pool.entry(key).or_default();
        if list.len() < 16 {
            list.push(conn);
        } else {
            conn.conn_task.abort();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_request(
        &self,
        method: &Method,
        url: &Url,
        host: &str,
        port: u16,
        range_header: Option<&str>,
        if_range_header: Option<&str>,
        custom_headers: &[CustomHeader],
        send_sensitive_headers: bool,
    ) -> Result<Request<Empty<Bytes>>, StreamError> {
        let path_and_query = match url.query() {
            Some(q) => format!("{}?{q}", url.path()),
            None => url.path().to_string(),
        };
        let host_header = if url.port().is_some() {
            format!("{host}:{port}")
        } else {
            host.to_string()
        };

        let has_custom_ua = custom_headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("user-agent"));
        let mut req_builder = Request::builder()
            .method(method.clone())
            .uri(path_and_query.as_str())
            .header(http::header::HOST, host_header.as_str())
            .header(http::header::ACCEPT, "*/*")
            .header(http::header::CONNECTION, "keep-alive");
        if !has_custom_ua {
            req_builder = req_builder.header(http::header::USER_AGENT, DEFAULT_BROWSER_USER_AGENT);
        }

        if let Some(range_val) = range_header {
            req_builder = req_builder.header(http::header::RANGE, range_val);
        }
        if let Some(if_range_val) = if_range_header {
            req_builder = req_builder.header(http::header::IF_RANGE, if_range_val);
        }

        let mut header_count = 0usize;
        let mut header_bytes = 0usize;
        for hdr in custom_headers {
            if !is_allowed_custom_header_name(&hdr.name) {
                continue;
            }
            let lower = hdr.name.trim().to_ascii_lowercase();
            let is_sensitive = matches!(lower.as_str(), "authorization" | "cookie")
                || lower.starts_with("x-api-key")
                || lower.starts_with("x-auth");
            if is_sensitive && !send_sensitive_headers {
                continue;
            }
            header_count = header_count.saturating_add(1);
            header_bytes = header_bytes
                .saturating_add(hdr.name.len())
                .saturating_add(hdr.value.len());
            if header_count > self.policy.max_custom_headers
                || header_bytes > self.policy.max_header_bytes
            {
                return Err(StreamError::HeaderLimitExceeded);
            }
            let name = HeaderName::from_bytes(hdr.name.trim().as_bytes())
                .map_err(|_| StreamError::InvalidRequest("invalid header name".to_string()))?;
            let value = HeaderValue::from_str(hdr.value.trim())
                .map_err(|_| StreamError::InvalidRequest("invalid header value".to_string()))?;
            req_builder = req_builder.header(name, value);
        }

        req_builder
            .body(Empty::<Bytes>::new())
            .map_err(|e| StreamError::InvalidRequest(e.to_string()))
    }

    async fn open_fresh_conn(
        &self,
        host: &str,
        port: u16,
        is_tls: bool,
    ) -> Result<PooledConn, StreamError> {
        let validated_addrs = self.resolve_and_validate_addrs(host, port).await?;
        let per_addr_timeout = if validated_addrs.len() > 1 {
            Duration::from_secs(4)
        } else {
            self.connect_timeout
        };
        let mut last_err: Option<StreamError> = None;
        let mut connected_tcp: Option<TcpStream> = None;
        for addr in validated_addrs {
            match tokio::time::timeout(per_addr_timeout, TcpStream::connect(addr)).await {
                Ok(Ok(stream)) => {
                    connected_tcp = Some(stream);
                    break;
                }
                Ok(Err(e)) => last_err = Some(StreamError::Network(e.to_string())),
                Err(_) => {
                    last_err = Some(StreamError::Network("TCP connect timed out".to_string()))
                }
            }
        }
        let tcp = match connected_tcp {
            Some(s) => s,
            None => {
                return Err(last_err
                    .unwrap_or_else(|| StreamError::Network("no reachable address".to_string())));
            }
        };
        let _ = tcp.set_nodelay(true);

        if is_tls {
            let server_name = ServerName::try_from(host.to_string())
                .map_err(|_| StreamError::Tls("invalid TLS server name".to_string()))?;
            let connector = TlsConnector::from(Arc::clone(&self.tls_config));
            let tls_stream = match tokio::time::timeout(
                self.connect_timeout,
                connector.connect(server_name, tcp),
            )
            .await
            {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => return Err(StreamError::Tls(e.to_string())),
                Err(_) => return Err(StreamError::Tls("TLS handshake timed out".to_string())),
            };
            let (sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tls_stream))
                .await
                .map_err(|e| StreamError::Network(e.to_string()))?;
            let conn_task = tokio::spawn(async move {
                let _ = conn.await;
            });
            Ok(PooledConn {
                sender,
                conn_task,
                last_used: Instant::now(),
            })
        } else {
            let (sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
                .await
                .map_err(|e| StreamError::Network(e.to_string()))?;
            let conn_task = tokio::spawn(async move {
                let _ = conn.await;
            });
            Ok(PooledConn {
                sender,
                conn_task,
                last_used: Instant::now(),
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_single(
        &self,
        method: Method,
        url: &Url,
        range_header: Option<&str>,
        if_range_header: Option<&str>,
        custom_headers: &[CustomHeader],
        send_sensitive_headers: bool,
        skip_body_on_200: bool,
        metrics: &StreamMetrics,
        cancel_rx: &watch::Receiver<bool>,
    ) -> Result<HttpResponseData, StreamError> {
        let host = url
            .host_str()
            .ok_or_else(|| StreamError::InvalidUrl("missing host".to_string()))?;
        let port = url
            .port_or_known_default()
            .ok_or_else(|| StreamError::InvalidUrl("missing port".to_string()))?;
        let is_tls = url.scheme().eq_ignore_ascii_case("https");
        let pool_key: PoolKey = (host.to_ascii_lowercase(), port, is_tls);

        let req_proto = self.build_request(
            &method,
            url,
            host,
            port,
            range_header,
            if_range_header,
            custom_headers,
            send_sensitive_headers,
        )?;
        let approx_tx = estimate_request_tx_bytes(&req_proto);
        metrics.inc_connections();

        let mut used_pooled = false;
        let conn = if let Some(mut c) = self.take_pooled_conn(&pool_key) {
            if c.sender.ready().await.is_ok() {
                used_pooled = true;
                c
            } else {
                match self.open_fresh_conn(host, port, is_tls).await {
                    Ok(fresh) => fresh,
                    Err(e) => {
                        metrics.dec_connections();
                        return Err(e);
                    }
                }
            }
        } else {
            match self.open_fresh_conn(host, port, is_tls).await {
                Ok(fresh) => fresh,
                Err(e) => {
                    metrics.dec_connections();
                    return Err(e);
                }
            }
        };

        let mut request = req_proto;
        metrics.add_tx(approx_tx);
        let first_attempt = self
            .drive_http1_pooled(
                conn,
                request,
                url,
                &method,
                skip_body_on_200,
                metrics,
                cancel_rx,
                &pool_key,
            )
            .await;

        let result = match first_attempt {
            Ok(data) => Ok(data),
            Err(StreamError::Network(_)) if used_pooled && !*cancel_rx.borrow() => {
                let fresh = match self.open_fresh_conn(host, port, is_tls).await {
                    Ok(c) => c,
                    Err(e) => {
                        metrics.dec_connections();
                        return Err(e);
                    }
                };
                request = self.build_request(
                    &method,
                    url,
                    host,
                    port,
                    range_header,
                    if_range_header,
                    custom_headers,
                    send_sensitive_headers,
                )?;
                metrics.add_tx(approx_tx);
                self.drive_http1_pooled(
                    fresh,
                    request,
                    url,
                    &method,
                    skip_body_on_200,
                    metrics,
                    cancel_rx,
                    &pool_key,
                )
                .await
            }
            Err(e) => Err(e),
        };

        metrics.dec_connections();
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn drive_http1_pooled(
        &self,
        mut conn: PooledConn,
        request: Request<Empty<Bytes>>,
        url: &Url,
        method: &Method,
        skip_body_on_200: bool,
        metrics: &StreamMetrics,
        cancel_rx: &watch::Receiver<bool>,
        pool_key: &PoolKey,
    ) -> Result<HttpResponseData, StreamError> {
        let mut cancel_watch = cancel_rx.clone();
        let req_start = Instant::now();
        let resp = tokio::select! {
            _ = cancel_watch.changed() => {
                return Err(StreamError::Cancelled);
            }
            res = tokio::time::timeout(self.request_timeout, conn.sender.send_request(request)) => {
                match res {
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => {
                        return Err(StreamError::Network(e.to_string()));
                    }
                    Err(_) => {
                        return Err(StreamError::Network("HTTP response headers timed out".to_string()));
                    }
                }
            }
        };

        let rtt_ms = (req_start.elapsed().as_millis() as u64).max(1);
        metrics.set_ping_ms(rtt_ms);
        {
            let mut ping_guard = self.last_ping_at.lock().unwrap_or_else(|e| e.into_inner());
            *ping_guard = Instant::now();
        }

        let status = resp.status();
        let headers = resp.headers().clone();
        let server_wants_close = headers
            .get(http::header::CONNECTION)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_ascii_lowercase().contains("close"))
            .unwrap_or(false);

        if status.is_redirection() || (skip_body_on_200 && status != StatusCode::PARTIAL_CONTENT) {
            return Ok(HttpResponseData {
                final_url: url.clone(),
                status,
                headers,
                body: Bytes::new(),
            });
        }

        if *method == Method::HEAD {
            let _ = resp.into_body().collect().await;
            if !server_wants_close {
                self.return_pooled_conn(pool_key.clone(), conn);
            }
            return Ok(HttpResponseData {
                final_url: url.clone(),
                status,
                headers,
                body: Bytes::new(),
            });
        }

        let mut body = resp.into_body();
        let mut buf = BytesMut::new();
        let max_single_response_bytes: usize = 32 * 1024 * 1024;

        loop {
            if *cancel_watch.borrow() {
                return Err(StreamError::Cancelled);
            }
            let frame_opt = tokio::select! {
                _ = cancel_watch.changed() => {
                    return Err(StreamError::Cancelled);
                }
                res = tokio::time::timeout(self.request_timeout, body.frame()) => {
                    match res {
                        Ok(opt) => opt,
                        Err(_) => {
                            return Err(StreamError::Network("body read timed out".to_string()));
                        }
                    }
                }
            };

            let Some(frame_res) = frame_opt else {
                break;
            };
            let frame = frame_res.map_err(|e| StreamError::Network(e.to_string()))?;
            if let Some(chunk) = frame.data_ref() {
                if buf.len().saturating_add(chunk.len()) > max_single_response_bytes {
                    return Err(StreamError::HeaderLimitExceeded);
                }
                metrics.add_rx(chunk.len() as u64);
                buf.extend_from_slice(chunk);
                metrics.throttle_rx(chunk.len() as u64, cancel_rx).await?;
            }
        }

        if !server_wants_close {
            self.return_pooled_conn(pool_key.clone(), conn);
        }

        Ok(HttpResponseData {
            final_url: url.clone(),
            status,
            headers,
            body: buf.freeze(),
        })
    }

    async fn resolve_and_validate_addrs(
        &self,
        host: &str,
        port: u16,
    ) -> Result<Vec<SocketAddr>, StreamError> {
        let host_clean = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(ip) = host_clean.parse::<std::net::IpAddr>() {
            if is_forbidden_ip(ip, self.policy.allow_local_targets) {
                return Err(StreamError::SsrfBlocked(format!("IP {ip} is disallowed")));
            }
            return Ok(vec![SocketAddr::new(ip, port)]);
        }

        let cache_key = (host_clean.to_ascii_lowercase(), port);
        {
            let cache = self.dns_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((addrs, cached_at)) = cache.get(&cache_key) {
                if cached_at.elapsed() < Duration::from_secs(60)
                    && !addrs.is_empty()
                    && addrs
                        .iter()
                        .all(|a| !is_forbidden_ip(a.ip(), self.policy.allow_local_targets))
                {
                    return Ok(addrs.clone());
                }
            }
        }

        let mut addrs: Vec<SocketAddr> = lookup_host((host_clean, port))
            .await
            .map_err(|e| StreamError::DnsResolutionFailed(e.to_string()))?
            .collect();

        if addrs.is_empty() {
            return Err(StreamError::DnsResolutionFailed(
                "no addresses resolved".to_string(),
            ));
        }

        for addr in &addrs {
            if is_forbidden_ip(addr.ip(), self.policy.allow_local_targets) {
                return Err(StreamError::SsrfBlocked(format!(
                    "resolved address {} is disallowed",
                    addr.ip()
                )));
            }
        }

        addrs.sort_by_key(|a| if a.is_ipv4() { 0u8 } else { 1u8 });
        addrs.dedup();
        {
            let mut cache = self.dns_cache.lock().unwrap_or_else(|e| e.into_inner());
            if cache.len() > 64 {
                cache.clear();
            }
            cache.insert(cache_key, (addrs.clone(), Instant::now()));
        }

        Ok(addrs)
    }
}

fn estimate_request_tx_bytes(req: &Request<Empty<Bytes>>) -> u64 {
    let mut total =
        req.method().as_str().len() + req.uri().to_string().len() + " HTTP/1.1\r\n\r\n".len();
    for (name, value) in req.headers() {
        total = total
            .saturating_add(name.as_str().len())
            .saturating_add(value.as_bytes().len())
            .saturating_add(4);
    }
    total as u64
}
