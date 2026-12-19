use std::fs;
use std::path::Path;

use bytes::Bytes;
use http::{Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper_util::rt::TokioIo;
use pe_network::{
    DlnaDevice, NetworkEntry, build_avtransport_play_soap, build_avtransport_set_uri_soap,
    build_avtransport_stop_soap, normalize_unc_path, parse_avtransport_control_url,
    parse_http_directory_index, parse_webdav_propfind,
};
use pe_subtitles::ass::merge_dual_tracks;
use pe_subtitles::auto_parse_bytes;
use serde::Serialize;
use tokio::net::TcpStream;
use tokio::sync::watch;
use url::Url;

use crate::metrics::StreamMetrics;
use crate::transport::HttpTransport;
use crate::url_policy::{UrlPolicy, is_forbidden_ip, validate_url};

const MAX_SUB_FILE_BYTES: u64 = 16 * 1024 * 1024;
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

    if url.scheme() == "http" {
        if let Ok((status, body_text)) = send_plain_http_request(
            &url,
            "PROPFIND",
            Some(&[("Depth", "1")]),
            None,
            None,
            allow_local_targets,
        )
        .await
        {
            if (status == StatusCode::MULTI_STATUS || status == StatusCode::OK)
                && body_text.to_ascii_lowercase().contains("multistatus")
            {
                return parse_webdav_propfind(&body_text, &url);
            }
        }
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

async fn resolve_dlna_control_url(raw: &str, allow_local_targets: bool) -> Result<Url, String> {
    let input_url = validate_url(raw).map_err(|e| e.to_string())?;
    if input_url.scheme() != "http" {
        return Err("DLNA endpoint must use http on local LAN".to_string());
    }
    if input_url.path().to_ascii_lowercase().ends_with(".xml") {
        let (st, xml) =
            send_plain_http_request(&input_url, "GET", None, None, None, allow_local_targets)
                .await?;
        if st.is_success() {
            if let Some(ctrl_str) = parse_avtransport_control_url(&xml, &input_url) {
                return validate_url(&ctrl_str).map_err(|e| e.to_string());
            }
        }
        return Err("device XML did not expose an AVTransport:1 controlURL".to_string());
    }
    Ok(input_url)
}

pub async fn cast_dlna_play(
    control_url_raw: &str,
    media_url_raw: &str,
    title: &str,
    allow_local_targets: bool,
) -> Result<String, String> {
    let control_url = resolve_dlna_control_url(control_url_raw, allow_local_targets).await?;
    let set_soap = build_avtransport_set_uri_soap(media_url_raw, title)?;
    let (status_set, _) = send_plain_http_request(
        &control_url,
        "POST",
        Some(&[
            ("Content-Type", "text/xml; charset=\"utf-8\""),
            (
                "SOAPAction",
                "\"urn:schemas-upnp-org:service:AVTransport:1#SetAVTransportURI\"",
            ),
        ]),
        None,
        Some(set_soap.into_bytes()),
        allow_local_targets,
    )
    .await?;
    if !status_set.is_success() {
        return Err(format!(
            "DLNA SetAVTransportURI failed with HTTP {}",
            status_set.as_u16()
        ));
    }

    let play_soap = build_avtransport_play_soap();
    let (status_play, _) = send_plain_http_request(
        &control_url,
        "POST",
        Some(&[
            ("Content-Type", "text/xml; charset=\"utf-8\""),
            (
                "SOAPAction",
                "\"urn:schemas-upnp-org:service:AVTransport:1#Play\"",
            ),
        ]),
        None,
        Some(play_soap.into_bytes()),
        allow_local_targets,
    )
    .await?;
    if !status_play.is_success() {
        return Err(format!(
            "DLNA Play failed with HTTP {}",
            status_play.as_u16()
        ));
    }
    Ok("playing".to_string())
}

pub async fn cast_dlna_stop(
    control_url_raw: &str,
    allow_local_targets: bool,
) -> Result<String, String> {
    let control_url = resolve_dlna_control_url(control_url_raw, allow_local_targets).await?;
    let stop_soap = build_avtransport_stop_soap();
    let (status_stop, _) = send_plain_http_request(
        &control_url,
        "POST",
        Some(&[
            ("Content-Type", "text/xml; charset=\"utf-8\""),
            (
                "SOAPAction",
                "\"urn:schemas-upnp-org:service:AVTransport:1#Stop\"",
            ),
        ]),
        None,
        Some(stop_soap.into_bytes()),
        allow_local_targets,
    )
    .await?;
    if !status_stop.is_success() {
        return Err(format!(
            "DLNA Stop failed with HTTP {}",
            status_stop.as_u16()
        ));
    }
    Ok("stopped".to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct SubtitleSearchHit {
    pub file_id: u64,
    pub language: String,
    pub release: String,
    pub download_count: u64,
}

pub async fn search_opensubtitles(
    query: &str,
    language: &str,
    api_key_override: Option<&str>,
) -> Result<Vec<SubtitleSearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("subtitle search query is empty".to_string());
    }
    let api_key = api_key_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| std::env::var("OPENSUBTITLES_API_KEY").ok())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            "OpenSubtitles API key required (set OPENSUBTITLES_API_KEY or pass sub_api_key)"
                .to_string()
        })?;

    let mut api_url =
        Url::parse("https://api.opensubtitles.com/api/v1/subtitles").map_err(|e| e.to_string())?;
    let lang_clean = if language.trim().is_empty() {
        "en"
    } else {
        language.trim()
    };
    api_url
        .query_pairs_mut()
        .append_pair("query", q)
        .append_pair("languages", lang_clean);

    let transport = HttpTransport::new(UrlPolicy::default()).map_err(|e| e.to_string())?;
    let metrics = StreamMetrics::new(MAX_BROWSE_BYTES as u64);
    let (_tx, rx) = watch::channel(false);
    let headers = vec![
        crate::transport::CustomHeader {
            name: "Api-Key".to_string(),
            value: api_key,
        },
        crate::transport::CustomHeader {
            name: "Accept".to_string(),
            value: "application/json".to_string(),
        },
    ];
    let resp = transport
        .execute_with_redirects(
            Method::GET,
            &api_url,
            None,
            None,
            &headers,
            true,
            false,
            &metrics,
            &rx,
        )
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status.is_success() {
        return Err(format!(
            "OpenSubtitles returned HTTP {}",
            resp.status.as_u16()
        ));
    }
    let val: serde_json::Value =
        serde_json::from_slice(&resp.body).map_err(|_| "invalid OpenSubtitles JSON".to_string())?;
    let mut hits = Vec::new();
    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for item in arr.iter().take(20) {
            let attrs = match item.get("attributes") {
                Some(a) => a,
                None => continue,
            };
            let lang = attrs
                .get("language")
                .and_then(|v| v.as_str())
                .unwrap_or(lang_clean)
                .to_string();
            let release = attrs
                .get("release")
                .and_then(|v| v.as_str())
                .unwrap_or("Subtitle")
                .to_string();
            let dl_count = attrs
                .get("download_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if let Some(fid) = attrs
                .get("files")
                .and_then(|v| v.as_array())
                .and_then(|f| f.first())
                .and_then(|f| f.get("file_id"))
                .and_then(|v| v.as_u64())
            {
                hits.push(SubtitleSearchHit {
                    file_id: fid,
                    language: lang,
                    release,
                    download_count: dl_count,
                });
            }
        }
    }
    Ok(hits)
}

pub fn validate_subtitle_download_dest(path: &Path) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.contains("..") {
        return Err("subtitle destination traversal rejected".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa") {
        return Err(format!("unsupported subtitle extension '.{ext}'"));
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err("refusing symlink subtitle destination".to_string());
        }
    }
    Ok(())
}

pub fn discover_lan_dlna(timeout_ms: u64) -> Vec<DlnaDevice> {
    let clamped = timeout_ms.clamp(250, 3000);
    pe_network::discover_dlna_devices(std::time::Duration::from_millis(clamped))
}

pub fn merge_dual_subtitle_files(
    primary_path: &Path,
    secondary_path: &Path,
    out_path: &Path,
    play_res_x: u32,
    play_res_y: u32,
) -> Result<usize, String> {
    let p_bytes = read_safe_sub_file(primary_path)?;
    let s_bytes = read_safe_sub_file(secondary_path)?;
    let p_track = auto_parse_bytes(&p_bytes);
    let s_track = auto_parse_bytes(&s_bytes);
    validate_ass_output_path(out_path)?;
    let merged = merge_dual_tracks(&p_track, &s_track, play_res_x, play_res_y);
    let count = p_track.cues().len() + s_track.cues().len();
    fs::write(out_path, merged.as_bytes()).map_err(|e| format!("failed writing dual ASS: {e}"))?;
    Ok(count)
}

fn read_safe_sub_file(path: &Path) -> Result<Vec<u8>, String> {
    let raw = path.to_string_lossy();
    if raw.contains("..") {
        return Err("subtitle path traversal rejected".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa") {
        return Err(format!("unsupported subtitle extension '.{ext}'"));
    }
    let meta = fs::symlink_metadata(path).map_err(|e| format!("subtitle stat failed: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("subtitle path must be a regular non-symlink file".to_string());
    }
    if meta.len() > MAX_SUB_FILE_BYTES {
        return Err("subtitle file exceeds 16 MiB safety limit".to_string());
    }
    fs::read(path).map_err(|e| format!("subtitle read failed: {e}"))
}

fn validate_ass_output_path(path: &Path) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.contains("..") {
        return Err("output subtitle path traversal rejected".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "ass" {
        return Err("dual subtitle output must use .ass extension".to_string());
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err("refusing symlink subtitle output path".to_string());
        }
    }
    Ok(())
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
