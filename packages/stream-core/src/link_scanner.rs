use std::collections::HashSet;
use std::io::Read;
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use url::Url;

use crate::probe::ResourceMetadata;
use crate::retry::RetryPolicy;
use crate::session::{SessionConfig, StreamSession};
use crate::url_policy::{UrlPolicy, is_forbidden_ip, redact_url, validate_url};

pub const MAX_TEXT_INPUT_BYTES: usize = 512 * 1024;
pub const MAX_LINK_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_EXTRACTED_LINKS: usize = 50;
pub const MAX_SCAN_CONCURRENCY: usize = 6;
const YTDLP_TIMEOUT_SECS: u64 = 20;
const MAX_YTDLP_STDOUT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_YTDLP_STDERR_BYTES: u64 = 64 * 1024;

const ALLOWED_MEDIA_EXTS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "m4v",
    "vob", "ogv", "3gp", "3g2", "rmvb", "divx", "asf", "f4v", "mp3", "flac", "wav", "aac", "m4a",
    "opus", "ogg",
];

const BLOCKED_LINK_FILE_EXTS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "bz2", "xz", "exe", "dll", "msi", "iso", "pdf", "doc", "docx",
    "xls", "xlsx", "png", "jpg", "jpeg", "gif", "webp", "bmp", "bin", "apk", "cab", "bat", "cmd",
    "ps1", "sh", "js",
];

const YTDLP_PAGE_DOMAINS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "music.youtube.com",
    "twitch.tv",
    "vimeo.com",
    "dailymotion.com",
    "soundcloud.com",
    "tiktok.com",
    "twitter.com",
    "x.com",
    "reddit.com",
    "facebook.com",
    "instagram.com",
    "bilibili.com",
    "kick.com",
    "streamable.com",
];

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ScanInputItem {
    pub url: String,
    #[serde(default)]
    pub was_playable: bool,
    #[serde(default)]
    pub expired_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScannedLinkEntry {
    pub url: String,
    pub redacted_url: String,
    pub title: String,
    pub source: String,
    pub content_type: Option<String>,
    pub content_length: Option<u64>,
    pub duration_seconds: Option<f64>,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
    pub seekable: bool,
    pub resolved_url: Option<String>,
    pub error: Option<String>,
    pub checked_at_ms: u64,
    pub expired_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub total_found: usize,
    pub truncated_count: usize,
    pub max_links: usize,
    pub yt_dlp_available: bool,
    pub yt_dlp_path: Option<String>,
    pub playable: Vec<ScannedLinkEntry>,
    pub not_playable: Vec<ScannedLinkEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractionResult {
    pub urls: Vec<String>,
    pub truncated_count: usize,
}

#[derive(Debug, Clone)]
pub struct YtDlpResolved {
    pub media_url: String,
    pub title: String,
    pub duration_seconds: Option<f64>,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
    pub ext: Option<String>,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn has_allowed_media_ext(path_or_url: &str) -> bool {
    let clean = path_or_url
        .split('?')
        .next()
        .unwrap_or(path_or_url)
        .split('#')
        .next()
        .unwrap_or(path_or_url);
    let leaf = clean.rsplit(['/', '\\']).next().unwrap_or(clean);
    let Some((_, ext)) = leaf.rsplit_once('.') else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    ALLOWED_MEDIA_EXTS.contains(&lower.as_str())
}

pub fn validate_link_file_path(path: &Path) -> Result<(), String> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("link file path must not contain '..' traversal".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if BLOCKED_LINK_FILE_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "unsupported file type '.{ext}' (only .txt link lists and video files are allowed)"
        ));
    }
    if ext != "txt" {
        return Err("link file must have .txt extension".to_string());
    }
    Ok(())
}

pub fn validate_link_file_bytes(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() as u64 > MAX_LINK_FILE_BYTES {
        return Err(format!(
            "link file exceeds {} MB limit",
            MAX_LINK_FILE_BYTES / (1024 * 1024)
        ));
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return Err("archive/ZIP files are not allowed for link scanning".to_string());
    }
    if bytes.starts_with(b"MZ") {
        return Err("executable files are not allowed for link scanning".to_string());
    }
    if bytes.starts_with(b"Rar!") {
        return Err("RAR archive files are not allowed for link scanning".to_string());
    }
    if bytes.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return Err("7z archive files are not allowed for link scanning".to_string());
    }
    if bytes.starts_with(b"\x1f\x8b") {
        return Err("gzip archive files are not allowed for link scanning".to_string());
    }
    if bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"%PDF")
    {
        return Err("binary document/image files are not allowed for link scanning".to_string());
    }
    if bytes.contains(&0u8) {
        return Err("binary data detected in link file (expected plain UTF-8 .txt)".to_string());
    }
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(trimmed)
        .map_err(|_| "link file must be valid UTF-8 plain text".to_string())?;
    Ok(text.to_string())
}

pub fn read_validated_link_file(path: &Path) -> Result<String, String> {
    validate_link_file_path(path)?;
    let meta =
        std::fs::symlink_metadata(path).map_err(|e| format!("failed to inspect link file: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("selected path must be a regular non-symlink .txt file".to_string());
    }
    if meta.len() > MAX_LINK_FILE_BYTES {
        return Err(format!(
            "link file exceeds {} MB limit ({} bytes)",
            MAX_LINK_FILE_BYTES / (1024 * 1024),
            meta.len()
        ));
    }
    let file = std::fs::File::open(path).map_err(|e| format!("failed to open link file: {e}"))?;
    let mut raw = Vec::new();
    file.take(MAX_LINK_FILE_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("failed to read link file: {e}"))?;
    validate_link_file_bytes(&raw)
}

pub fn extract_urls_from_text(raw: &str) -> ExtractionResult {
    let slice = if raw.len() > MAX_TEXT_INPUT_BYTES {
        let mut end = MAX_TEXT_INPUT_BYTES;
        while end > 0 && !raw.is_char_boundary(end) {
            end -= 1;
        }
        &raw[..end]
    } else {
        raw
    };

    let mut seen: HashSet<String> = HashSet::new();
    let mut urls: Vec<String> = Vec::new();
    let mut truncated_count: usize = 0;

    let mut idx = 0usize;
    let bytes = slice.as_bytes();
    while idx < bytes.len() {
        let rest = &slice[idx..];
        let next_pos = match (rest.find("https://"), rest.find("http://")) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let abs_start = idx + next_pos;
        if abs_start > 0 {
            let prev = slice[..abs_start].chars().next_back().unwrap_or(' ');
            if prev.is_ascii_alphanumeric() {
                idx = abs_start + 7;
                continue;
            }
        }
        let mut abs_end = abs_start;
        for ch in slice[abs_start..].chars() {
            if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'' | '`') {
                break;
            }
            abs_end += ch.len_utf8();
        }
        let candidate = slice[abs_start..abs_end].trim_end_matches(|c: char| {
            matches!(c, '.' | ',' | ';' | ':' | ')' | ']' | '}' | '!' | '?')
        });
        idx = abs_end.max(abs_start + 7);
        if candidate.is_empty() {
            continue;
        }
        let Ok(parsed) = validate_url(candidate) else {
            continue;
        };
        let normalized = parsed.as_str().to_string();
        if !seen.insert(normalized.clone()) {
            continue;
        }
        if urls.len() >= MAX_EXTRACTED_LINKS {
            truncated_count = truncated_count.saturating_add(1);
        } else {
            urls.push(normalized);
        }
    }

    ExtractionResult {
        urls,
        truncated_count,
    }
}

pub fn is_ytdlp_page_url(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    YTDLP_PAGE_DOMAINS
        .iter()
        .any(|d| lower == *d || lower.ends_with(&format!(".{d}")))
}

pub fn is_valid_ytdlp_override_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return false;
    }
    let p = Path::new(trimmed);
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    let Some(leaf) = p.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !leaf.eq_ignore_ascii_case("yt-dlp.exe") && !leaf.eq_ignore_ascii_case("yt-dlp") {
        return false;
    }
    match std::fs::symlink_metadata(p) {
        Ok(meta) => !meta.file_type().is_symlink() && meta.is_file(),
        Err(_) => false,
    }
}

pub fn find_ytdlp_binary(configured_path: Option<&str>) -> Option<PathBuf> {
    if let Some(raw) = configured_path {
        if is_valid_ytdlp_override_path(raw) {
            return Some(PathBuf::from(raw.trim()));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["yt-dlp.exe", "yt-dlp"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in ["yt-dlp.exe", "yt-dlp"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub async fn validate_resolved_media_url(
    raw_url: &str,
    allow_local_targets: bool,
) -> Result<Url, String> {
    let validated = validate_url(raw_url).map_err(|e| format!("invalid media URL: {e}"))?;
    if allow_local_targets {
        return Ok(validated);
    }
    let host_raw = validated
        .host_str()
        .ok_or_else(|| "resolved media URL is missing host".to_string())?;
    let host = host_raw.trim_matches(['[', ']']);
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return Err("yt-dlp resolved to a blocked local address".to_string());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_forbidden_ip(ip, false) {
            return Err("yt-dlp resolved to a blocked private/local IP address".to_string());
        }
        return Ok(validated);
    }
    let port = validated.port_or_known_default().unwrap_or(443);
    let addrs = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::lookup_host((host, port)),
    )
    .await
    .map_err(|_| "DNS check timed out for resolved media URL".to_string())?
    .map_err(|e| format!("DNS resolution failed for resolved media URL: {e}"))?;
    for addr in addrs {
        if is_forbidden_ip(addr.ip(), false) {
            return Err("yt-dlp resolved to a blocked private/local IP address".to_string());
        }
    }
    Ok(validated)
}

pub async fn resolve_with_ytdlp(
    bin: &Path,
    raw_url: &str,
    allow_local_targets: bool,
) -> Result<YtDlpResolved, String> {
    let parsed_in = validate_url(raw_url).map_err(|e| e.to_string())?;
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args([
        "--no-playlist",
        "--no-exec",
        "--no-warnings",
        "--dump-single-json",
        "--skip-download",
        "-f",
        "best[ext=mp4]/best[vcodec!=none][acodec!=none]/best",
        "--",
        parsed_in.as_str(),
    ]);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to execute yt-dlp: {e}"))?;
    let Some(stdout_pipe) = child.stdout.take() else {
        let _ = child.kill().await;
        return Err("failed to capture yt-dlp stdout".to_string());
    };
    let Some(stderr_pipe) = child.stderr.take() else {
        let _ = child.kill().await;
        return Err("failed to capture yt-dlp stderr".to_string());
    };

    let read_all = async {
        let mut out_buf = Vec::new();
        let mut err_buf = Vec::new();
        let mut out_take = stdout_pipe.take(MAX_YTDLP_STDOUT_BYTES + 1);
        let mut err_take = stderr_pipe.take(MAX_YTDLP_STDERR_BYTES);
        let (out_res, err_res) = tokio::join!(
            out_take.read_to_end(&mut out_buf),
            err_take.read_to_end(&mut err_buf)
        );
        out_res.map_err(|e| format!("failed reading yt-dlp stdout: {e}"))?;
        err_res.map_err(|e| format!("failed reading yt-dlp stderr: {e}"))?;
        if out_buf.len() as u64 > MAX_YTDLP_STDOUT_BYTES {
            return Err("yt-dlp JSON output exceeded 16 MiB limit".to_string());
        }
        let status = child
            .wait()
            .await
            .map_err(|e| format!("failed waiting for yt-dlp: {e}"))?;
        Ok::<_, String>((status, out_buf, err_buf))
    };

    let (status, stdout_bytes, stderr_bytes) =
        match tokio::time::timeout(Duration::from_secs(YTDLP_TIMEOUT_SECS), read_all).await {
            Ok(res) => res?,
            Err(_) => {
                let _ = child.kill().await;
                return Err("yt-dlp timed out after 20s".to_string());
            }
        };

    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let first_line = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("yt-dlp failed");
        return Err(first_line.chars().take(180).collect());
    }

    let val: serde_json::Value = serde_json::from_slice(&stdout_bytes)
        .map_err(|_| "yt-dlp returned invalid JSON metadata".to_string())?;

    let direct_url = val
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| {
            val.get("requested_formats")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("url"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .ok_or_else(|| "yt-dlp did not return a playable media URL".to_string())?;

    let validated = validate_resolved_media_url(&direct_url, allow_local_targets).await?;

    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Stream Video")
        .to_string();
    let duration_seconds = val
        .get("duration")
        .and_then(|v| v.as_f64())
        .filter(|d| d.is_finite() && *d > 0.0);
    let video_width = val.get("width").and_then(|v| v.as_u64()).map(|w| w as u32);
    let video_height = val.get("height").and_then(|v| v.as_u64()).map(|h| h as u32);
    let ext = val.get("ext").and_then(|v| v.as_str()).map(str::to_string);

    Ok(YtDlpResolved {
        media_url: validated.as_str().to_string(),
        title,
        duration_seconds,
        video_width,
        video_height,
        ext,
    })
}

fn validate_direct_media_metadata(meta: &ResourceMetadata, raw_url: &str) -> Result<(), String> {
    let ctype = meta
        .content_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ctype_main = ctype.split(';').next().unwrap_or("").trim();

    if matches!(
        ctype_main,
        "text/html"
            | "application/xhtml+xml"
            | "application/json"
            | "text/plain"
            | "application/xml"
            | "text/xml"
            | "application/zip"
            | "application/x-zip-compressed"
            | "application/x-rar-compressed"
            | "application/x-7z-compressed"
            | "application/pdf"
            | "application/x-msdownload"
    ) || ctype_main.starts_with("image/")
    {
        return Err(format!("Not a video stream ({ctype_main})"));
    }

    if ctype_main.starts_with("video/") || ctype_main.starts_with("audio/") {
        return Ok(());
    }
    if meta.container_format.is_some() || meta.video_codec.is_some() || meta.audio_codec.is_some() {
        return Ok(());
    }
    if let Some(name) = meta.display_filename.as_deref() {
        if has_allowed_media_ext(name) {
            return Ok(());
        }
    }
    if has_allowed_media_ext(raw_url) {
        return Ok(());
    }
    if ctype_main.is_empty() || ctype_main == "application/octet-stream" {
        return Err("Unrecognized file type (not a verified video/audio stream)".to_string());
    }
    Err(format!("Unsupported content type ({ctype_main})"))
}

fn build_failed_entry(
    item: &ScanInputItem,
    source: &str,
    reason: String,
    checked_at_ms: u64,
) -> ScannedLinkEntry {
    let redacted = validate_url(&item.url)
        .map(|u| redact_url(&u))
        .unwrap_or_else(|_| "<invalid-url>".to_string());
    let expired_at_ms = if item.was_playable {
        Some(checked_at_ms)
    } else {
        item.expired_at_ms.or(Some(checked_at_ms))
    };
    let final_error = if item.was_playable && !reason.starts_with("Expired:") {
        format!("Expired: {reason}")
    } else {
        reason
    };
    ScannedLinkEntry {
        url: item.url.clone(),
        redacted_url: redacted,
        title: item
            .url
            .rsplit('/')
            .next()
            .unwrap_or("link")
            .split('?')
            .next()
            .unwrap_or("link")
            .to_string(),
        source: source.to_string(),
        content_type: None,
        content_length: None,
        duration_seconds: None,
        video_width: None,
        video_height: None,
        seekable: false,
        resolved_url: None,
        error: Some(final_error),
        checked_at_ms,
        expired_at_ms,
    }
}

pub async fn scan_single_link(
    item: ScanInputItem,
    yt_dlp_enabled: bool,
    yt_dlp_bin: Option<Arc<PathBuf>>,
    allow_local_targets: bool,
) -> ScannedLinkEntry {
    let checked_at_ms = now_epoch_ms();
    let parsed = match validate_url(&item.url) {
        Ok(u) => u,
        Err(e) => return build_failed_entry(&item, "direct", e.to_string(), checked_at_ms),
    };

    if is_ytdlp_page_url(&parsed) {
        if !yt_dlp_enabled {
            return build_failed_entry(
                &item,
                "yt-dlp",
                "yt-dlp is disabled (turn on 'Use yt-dlp' to stream YouTube/Twitch/etc.)"
                    .to_string(),
                checked_at_ms,
            );
        }
        let Some(bin) = yt_dlp_bin else {
            return build_failed_entry(
                &item,
                "yt-dlp",
                "yt-dlp.exe not found next to player or in PATH".to_string(),
                checked_at_ms,
            );
        };
        match resolve_with_ytdlp(bin.as_path(), parsed.as_str(), allow_local_targets).await {
            Ok(resolved) => {
                return ScannedLinkEntry {
                    url: item.url,
                    redacted_url: redact_url(&parsed),
                    title: resolved.title,
                    source: "yt-dlp".to_string(),
                    content_type: resolved.ext.map(|e| format!("video/{e}")),
                    content_length: None,
                    duration_seconds: resolved.duration_seconds,
                    video_width: resolved.video_width,
                    video_height: resolved.video_height,
                    seekable: true,
                    resolved_url: Some(resolved.media_url),
                    error: None,
                    checked_at_ms,
                    expired_at_ms: None,
                };
            }
            Err(err) => {
                return build_failed_entry(&item, "yt-dlp", err, checked_at_ms);
            }
        }
    }

    let mut cfg = SessionConfig::new(parsed.as_str().to_string());
    cfg.policy = UrlPolicy {
        allow_local_targets,
        ..UrlPolicy::default()
    };
    cfg.retry_policy = RetryPolicy {
        max_attempts: 1,
        ..RetryPolicy::default()
    };

    let hint = parsed
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|s| !s.is_empty());

    let probe_res = tokio::time::timeout(
        Duration::from_secs(10),
        StreamSession::probe_metadata(cfg, hint),
    )
    .await;

    let meta = match probe_res {
        Ok(Ok(m)) => m,
        Ok(Err(e)) => return build_failed_entry(&item, "direct", e.to_string(), checked_at_ms),
        Err(_) => {
            return build_failed_entry(
                &item,
                "direct",
                "Timed out checking URL (10s)".to_string(),
                checked_at_ms,
            );
        }
    };

    if let Err(reason) = validate_direct_media_metadata(&meta, parsed.as_str()) {
        if yt_dlp_enabled {
            if let Some(bin) = yt_dlp_bin {
                if let Ok(resolved) =
                    resolve_with_ytdlp(bin.as_path(), parsed.as_str(), allow_local_targets).await
                {
                    return ScannedLinkEntry {
                        url: item.url,
                        redacted_url: redact_url(&parsed),
                        title: resolved.title,
                        source: "yt-dlp".to_string(),
                        content_type: resolved.ext.map(|e| format!("video/{e}")),
                        content_length: None,
                        duration_seconds: resolved.duration_seconds,
                        video_width: resolved.video_width,
                        video_height: resolved.video_height,
                        seekable: true,
                        resolved_url: Some(resolved.media_url),
                        error: None,
                        checked_at_ms,
                        expired_at_ms: None,
                    };
                }
            }
        }
        return build_failed_entry(&item, "direct", reason, checked_at_ms);
    }

    let title = meta
        .movie_title
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            meta.display_filename
                .clone()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| hint.map(str::to_string))
        .unwrap_or_else(|| "Stream Video".to_string());

    ScannedLinkEntry {
        url: item.url,
        redacted_url: redact_url(&parsed),
        title,
        source: "direct".to_string(),
        content_type: meta.content_type,
        content_length: meta.content_length,
        duration_seconds: meta.duration_seconds,
        video_width: meta.video_width,
        video_height: meta.video_height,
        seekable: meta.is_seekable,
        resolved_url: None,
        error: None,
        checked_at_ms,
        expired_at_ms: None,
    }
}

pub fn sort_not_playable_recent_first(entries: &mut [ScannedLinkEntry]) {
    entries.sort_by(|a, b| {
        b.expired_at_ms
            .unwrap_or(b.checked_at_ms)
            .cmp(&a.expired_at_ms.unwrap_or(a.checked_at_ms))
            .then_with(|| b.checked_at_ms.cmp(&a.checked_at_ms))
    });
}

pub async fn scan_links(
    items: Vec<ScanInputItem>,
    truncated_count: usize,
    yt_dlp_enabled: bool,
    yt_dlp_path: Option<&str>,
    allow_local_targets: bool,
) -> ScanReport {
    let found_bin = find_ytdlp_binary(yt_dlp_path).map(Arc::new);
    let total_found = items.len().saturating_add(truncated_count);
    let sem = Arc::new(Semaphore::new(MAX_SCAN_CONCURRENCY));
    let mut set: JoinSet<(usize, ScannedLinkEntry)> = JoinSet::new();

    for (idx, item) in items.into_iter().take(MAX_EXTRACTED_LINKS).enumerate() {
        let permit_sem = Arc::clone(&sem);
        let bin_clone = found_bin.clone();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                let fallback = build_failed_entry(
                    &item,
                    "direct",
                    "scanner cancelled".to_string(),
                    now_epoch_ms(),
                );
                return (idx, fallback);
            };
            let entry =
                scan_single_link(item, yt_dlp_enabled, bin_clone, allow_local_targets).await;
            (idx, entry)
        });
    }

    let mut indexed_results: Vec<(usize, ScannedLinkEntry)> = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(pair) = res {
            indexed_results.push(pair);
        }
    }
    indexed_results.sort_by_key(|(idx, _)| *idx);

    let mut playable = Vec::new();
    let mut not_playable = Vec::new();
    for (_, entry) in indexed_results {
        if entry.error.is_none() {
            playable.push(entry);
        } else {
            not_playable.push(entry);
        }
    }

    sort_not_playable_recent_first(&mut not_playable);

    ScanReport {
        total_found,
        truncated_count,
        max_links: MAX_EXTRACTED_LINKS,
        yt_dlp_available: found_bin.is_some(),
        yt_dlp_path: found_bin.map(|p| p.to_string_lossy().to_string()),
        playable,
        not_playable,
    }
}
