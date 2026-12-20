#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use url::Url;

use crate::webdav::{NetworkEntry, normalize_unc_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkScheme {
    Http,
    Https,
    Smb,
    Sftp,
    Ftp,
    Ftps,
    Srt,
    Rtsp,
    Rtsps,
    Rtmp,
    Rtmps,
    Unc,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteBackend {
    StreamCoreBridge,
    NativeWindowsUnc,
    NativeDirectShowLive,
    FtpStream,
    SftpExternalOrBridge,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedNetworkUrl {
    pub scheme: NetworkScheme,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
    pub redacted_display: String,
    pub unc_target: Option<String>,
    pub backend: RouteBackend,
    pub is_live_stream: bool,
    pub has_embedded_credentials: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SrtStreamParams {
    pub mode: String,
    pub latency_ms: Option<u32>,
    pub stream_id: Option<String>,
    pub encrypted_passphrase_set: bool,
}

pub fn smb_url_to_unc(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("\\\\") {
        return normalize_unc_path(trimmed);
    }
    let lower_raw = trimmed.to_ascii_lowercase();
    if lower_raw.contains("/../")
        || lower_raw.ends_with("/..")
        || lower_raw.contains("\\..\\")
        || lower_raw.contains("%2e%2e")
        || lower_raw.contains("%2e.")
        || lower_raw.contains(".%2e")
    {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if !parsed.scheme().eq_ignore_ascii_case("smb") {
        return None;
    }
    let host = parsed.host_str()?.trim();
    if host.is_empty()
        || host.contains(['/', '\\', ':', '\0'])
        || host.chars().any(|c| c.is_control())
    {
        return None;
    }
    let raw_path = parsed.path();
    let mut segments = Vec::new();
    for seg in raw_path.split('/') {
        if seg.is_empty() {
            continue;
        }
        let decoded = percent_decode_safe(seg)?;
        if decoded.is_empty()
            || decoded == "."
            || decoded == ".."
            || decoded.contains(['\\', '/', ':', '\0'])
            || decoded.chars().any(|c| c.is_control())
        {
            return None;
        }
        segments.push(decoded);
    }
    if segments.is_empty() {
        return None;
    }
    let candidate = format!("\\\\{}\\{}", host, segments.join("\\"));
    normalize_unc_path(&candidate)
}

pub fn classify_network_url(raw: &str) -> ParsedNetworkUrl {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return unsupported_result("Empty or control-character input");
    }

    if trimmed.starts_with("\\\\") {
        return match normalize_unc_path(trimmed) {
            Some(unc) => {
                let without = unc.trim_start_matches('\\');
                let mut parts = without.splitn(2, '\\');
                let host = parts.next().unwrap_or_default().to_string();
                let path = format!("/{}", parts.next().unwrap_or_default().replace('\\', "/"));
                ParsedNetworkUrl {
                    scheme: NetworkScheme::Unc,
                    host,
                    port: Some(445),
                    path,
                    redacted_display: unc.clone(),
                    unc_target: Some(unc),
                    backend: RouteBackend::NativeWindowsUnc,
                    is_live_stream: false,
                    has_embedded_credentials: false,
                    note: "Direct Windows SMB2/3 UNC share path".to_string(),
                }
            }
            None => unsupported_result("Invalid UNC path (requires \\\\server\\share without ..)"),
        };
    }

    let Ok(parsed) = Url::parse(trimmed) else {
        return unsupported_result("Malformed network URL");
    };

    let scheme_lc = parsed.scheme().to_ascii_lowercase();
    let scheme = match scheme_lc.as_str() {
        "http" => NetworkScheme::Http,
        "https" => NetworkScheme::Https,
        "smb" => NetworkScheme::Smb,
        "sftp" => NetworkScheme::Sftp,
        "ftp" => NetworkScheme::Ftp,
        "ftps" => NetworkScheme::Ftps,
        "srt" => NetworkScheme::Srt,
        "rtsp" => NetworkScheme::Rtsp,
        "rtsps" => NetworkScheme::Rtsps,
        "rtmp" => NetworkScheme::Rtmp,
        "rtmps" => NetworkScheme::Rtmps,
        _ => NetworkScheme::Unsupported,
    };

    if scheme == NetworkScheme::Unsupported {
        return unsupported_result(&format!("Unsupported URL scheme '{scheme_lc}'"));
    }

    let Some(host) = parsed.host_str().map(str::trim).filter(|h| !h.is_empty()) else {
        return unsupported_result("Network URL requires a non-empty host");
    };

    let has_creds = !parsed.username().is_empty() || parsed.password().is_some();
    let default_port = match scheme {
        NetworkScheme::Http => 80,
        NetworkScheme::Https => 443,
        NetworkScheme::Smb | NetworkScheme::Unc => 445,
        NetworkScheme::Sftp => 22,
        NetworkScheme::Ftp => 21,
        NetworkScheme::Ftps => 990,
        NetworkScheme::Srt => 9000,
        NetworkScheme::Rtsp => 554,
        NetworkScheme::Rtsps => 322,
        NetworkScheme::Rtmp => 1935,
        NetworkScheme::Rtmps => 443,
        NetworkScheme::Unsupported => 0,
    };
    let port = parsed.port().or(Some(default_port));

    let redacted_host_port = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    };
    let path = parsed.path().to_string();
    let redacted_display = format!("{scheme_lc}://{redacted_host_port}{path}");

    let (backend, is_live_stream, unc_target, note) = match scheme {
        NetworkScheme::Http | NetworkScheme::Https => (
            RouteBackend::StreamCoreBridge,
            false,
            None,
            "Bounded RAM cache + Shared-Memory zero-socket DirectShow bridge".to_string(),
        ),
        NetworkScheme::Smb => match smb_url_to_unc(trimmed) {
            Some(unc) => (
                RouteBackend::NativeWindowsUnc,
                false,
                Some(unc),
                "Mapped safely to Windows kernel SMB2/3 UNC share".to_string(),
            ),
            None => {
                return unsupported_result("Invalid SMB path (requires smb://host/share/file)");
            }
        },
        NetworkScheme::Srt
        | NetworkScheme::Rtsp
        | NetworkScheme::Rtsps
        | NetworkScheme::Rtmp
        | NetworkScheme::Rtmps => (
            RouteBackend::NativeDirectShowLive,
            true,
            None,
            "Live broadcast/IPTV stream routed to native FFmpeg/StreamReader pipeline".to_string(),
        ),
        NetworkScheme::Ftp | NetworkScheme::Ftps => (
            RouteBackend::FtpStream,
            false,
            None,
            "FTP/FTPS network media endpoint (credentials redacted in UI and logs)".to_string(),
        ),
        NetworkScheme::Sftp => (
            RouteBackend::SftpExternalOrBridge,
            false,
            None,
            "SFTP endpoint validated (credentials never logged or persisted)".to_string(),
        ),
        NetworkScheme::Unc | NetworkScheme::Unsupported => (
            RouteBackend::Unsupported,
            false,
            None,
            "Unsupported route".to_string(),
        ),
    };

    ParsedNetworkUrl {
        scheme,
        host: host.to_string(),
        port,
        path,
        redacted_display,
        unc_target,
        backend,
        is_live_stream,
        has_embedded_credentials: has_creds,
        note,
    }
}

pub fn parse_srt_params(raw: &str) -> Option<SrtStreamParams> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if !parsed.scheme().eq_ignore_ascii_case("srt") {
        return None;
    }
    let mut mode = "caller".to_string();
    let mut latency_ms = None;
    let mut stream_id = None;
    let mut encrypted_passphrase_set = false;

    for (k, v) in parsed.query_pairs() {
        match k.to_ascii_lowercase().as_str() {
            "mode" => {
                let m = v.to_ascii_lowercase();
                if matches!(m.as_str(), "caller" | "listener" | "rendezvous") {
                    mode = m;
                }
            }
            "latency" => {
                if let Ok(ms) = v.parse::<u32>() {
                    latency_ms = Some(ms.clamp(20, 8000));
                }
            }
            "streamid" => {
                if !v.is_empty() && v.len() <= 256 {
                    stream_id = Some(v.into_owned());
                }
            }
            "passphrase" | "pbkeylen" if !v.is_empty() => {
                encrypted_passphrase_set = true;
            }
            _ => {}
        }
    }
    Some(SrtStreamParams {
        mode,
        latency_ms,
        stream_id,
        encrypted_passphrase_set,
    })
}

pub fn parse_ftp_list_line(base_url: &str, line: &str) -> Option<NetworkEntry> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with("total ") {
        return None;
    }

    let first = trimmed.as_bytes()[0];
    if matches!(first, b'd' | b'-' | b'l') && trimmed.len() >= 25 {
        let is_directory = first == b'd';
        let mut parts = trimmed.split_whitespace();
        let _perms = parts.next()?;
        let _links = parts.next()?;
        let _owner = parts.next()?;
        let _group = parts.next()?;
        let size_str = parts.next()?;
        let _mon = parts.next()?;
        let _day = parts.next()?;
        let _time_or_yr = parts.next()?;
        let name_parts: Vec<&str> = parts.collect();
        if name_parts.is_empty() {
            return None;
        }
        let name = name_parts.join(" ");
        if name == "." || name == ".." {
            return None;
        }
        let size_bytes = if is_directory {
            None
        } else {
            size_str.parse::<u64>().ok()
        };
        let sep = if base_url.ends_with('/') { "" } else { "/" };
        return Some(NetworkEntry {
            name: name.clone(),
            url: format!("{base_url}{sep}{name}"),
            is_dir: is_directory,
            size_bytes,
            content_type: None,
        });
    }

    let mut cols = trimmed.split_whitespace();
    let _date = cols.next()?;
    let _time = cols.next()?;
    let size_or_dir = cols.next()?;
    let rest: Vec<&str> = cols.collect();
    if rest.is_empty() {
        return None;
    }
    let name = rest.join(" ");
    if name == "." || name == ".." {
        return None;
    }
    let is_directory = size_or_dir.eq_ignore_ascii_case("<DIR>");
    let size_bytes = if is_directory {
        None
    } else {
        size_or_dir.parse::<u64>().ok()
    };
    let sep = if base_url.ends_with('/') { "" } else { "/" };
    Some(NetworkEntry {
        name: name.clone(),
        url: format!("{base_url}{sep}{name}"),
        is_dir: is_directory,
        size_bytes,
        content_type: None,
    })
}

fn unsupported_result(reason: &str) -> ParsedNetworkUrl {
    ParsedNetworkUrl {
        scheme: NetworkScheme::Unsupported,
        host: String::new(),
        port: None,
        path: String::new(),
        redacted_display: String::new(),
        unc_target: None,
        backend: RouteBackend::Unsupported,
        is_live_stream: false,
        has_embedded_credentials: false,
        note: reason.to_string(),
    }
}

fn percent_decode_safe(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
