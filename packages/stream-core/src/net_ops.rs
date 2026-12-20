use std::fs;
use std::path::Path;

use bytes::Bytes;
use http::{Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper_util::rt::TokioIo;
use pe_network::{
    NetworkEntry, normalize_unc_path, parse_http_directory_index, parse_webdav_propfind,
};
use tokio::net::TcpStream;
use tokio::sync::watch;
use url::Url;

use crate::metrics::StreamMetrics;
use crate::transport::HttpTransport;
use crate::url_policy::{UrlPolicy, is_forbidden_ip, validate_url};

const MAX_BROWSE_BYTES: usize = 4 * 1024 * 1024;

pub async fn browse_network_target(
    raw_url: &str,
    allow_local_targets: bool,
) -> Result<Vec<NetworkEntry>, String> {
    if raw_url.trim().starts_with("\\\\") {
        let normalized = normalize_unc_path(raw_url)
            .ok_or_else(|| "invalid or unsafe UNC share path".to_string())?;
        let dir = Path::new(&normalized);
        let meta = fs::symlink_metadata(dir).map_err(|e| format!("UNC access failed: {e}"))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("UNC path is not a regular directory".to_string());
        }
        let mut entries = Vec::new();
        let read_dir = fs::read_dir(dir).map_err(|e| format!("UNC read failed: {e}"))?;
        for item in read_dir.flatten().take(500) {
            let p = item.path();
            let im = match fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if im.file_type().is_symlink() {
                continue;
            }
            let name = item.file_name().to_string_lossy().to_string();
            entries.push(NetworkEntry {
                name,
                url: p.to_string_lossy().to_string(),
                is_dir: im.is_dir(),
                size_bytes: if im.is_file() { Some(im.len()) } else { None },
                content_type: None,
            });
        }
        return Ok(entries);
    }

    let url = validate_url(raw_url).map_err(|e| e.to_string())?;
    let policy = UrlPolicy {
        allow_local_targets,
        ..UrlPolicy::default()
    };
    let transport = HttpTransport::new(policy).map_err(|e| e.to_string())?;
    let metrics = StreamMetrics::new(MAX_BROWSE_BYTES as u64);
    let (_tx, rx) = watch::channel(false);

    if url.scheme() == "http"
        && let Ok((status, body_text)) = send_plain_http_request(
            &url,
            "PROPFIND",
            Some(&[("Depth", "1")]),
            None,
            None,
            allow_local_targets,
        )
        .await
        && (status == StatusCode::MULTI_STATUS || status == StatusCode::OK)
        && body_text.to_ascii_lowercase().contains("multistatus")
    {
        return parse_webdav_propfind(&body_text, &url);
    }

    let resp = transport
        .execute_with_redirects(
            Method::GET,
            &url,
            None,
            None,
            &[],
            false,
            false,
            &metrics,
            &rx,
        )
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status.is_success() {
        return Err(format!("browse returned HTTP {}", resp.status.as_u16()));
    }
    if resp.body.len() > MAX_BROWSE_BYTES {
        return Err("directory response exceeds 4 MiB safety limit".to_string());
    }
    let body_text = String::from_utf8_lossy(&resp.body).to_string();
    if body_text.to_ascii_lowercase().contains("multistatus") {
        parse_webdav_propfind(&body_text, &resp.final_url)
    } else {
        Ok(parse_http_directory_index(&body_text, &resp.final_url))
    }
}

async fn send_plain_http_request(
    url: &Url,
    method_str: &str,
    extra_headers: Option<&[(&str, &str)]>,
    _unused: Option<()>,
    body: Option<Vec<u8>>,
    allow_local_targets: bool,
) -> Result<(StatusCode, String), String> {
    let host = url.host_str().ok_or_else(|| "missing host".to_string())?;
    let port = url.port_or_known_default().unwrap_or(80);
    let addrs: Vec<_> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| format!("DNS failed: {e}"))?
        .collect();
    let Some(target) = addrs.first().copied() else {
        return Err("no resolved addresses".to_string());
    };
    if is_forbidden_ip(target.ip(), allow_local_targets) {
        return Err("local/private address blocked without allow_local_targets".to_string());
    }
    let stream = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        TcpStream::connect(target),
    )
    .await
    .map_err(|_| "connect timed out".to_string())?
    .map_err(|e| format!("connect failed: {e}"))?;
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .map_err(|e| format!("HTTP handshake failed: {e}"))?;
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });

    let method = Method::from_bytes(method_str.as_bytes()).map_err(|e| e.to_string())?;
    let path_q = match url.query() {
        Some(q) => format!("{}?{}", url.path(), q),
        None => url.path().to_string(),
    };
    let host_hdr = if port == 80 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    };
    let mut builder = Request::builder()
        .method(method)
        .uri(path_q)
        .header(http::header::HOST, host_hdr)
        .header(http::header::USER_AGENT, "MPC-PE/2.0");
    if let Some(hdrs) = extra_headers {
        for (k, v) in hdrs {
            builder = builder.header(*k, *v);
        }
    }
    let payload = body.unwrap_or_default();
    if !payload.is_empty() {
        builder = builder.header(http::header::CONTENT_LENGTH, payload.len().to_string());
    }
    let req = builder
        .body(Full::new(Bytes::from(payload)))
        .map_err(|e| e.to_string())?;
    let resp = sender
        .send_request(req)
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;
    let status = resp.status();
    let collected = resp
        .into_body()
        .collect()
        .await
        .map_err(|e| format!("body read failed: {e}"))?
        .to_bytes();
    conn_task.abort();
    if collected.len() > MAX_BROWSE_BYTES {
        return Err("response exceeded 4 MiB limit".to_string());
    }
    Ok((status, String::from_utf8_lossy(&collected).to_string()))
}
