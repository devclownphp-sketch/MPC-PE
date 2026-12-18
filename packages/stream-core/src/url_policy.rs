use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::Url;

use crate::error::StreamError;

#[derive(Debug, Clone)]
pub struct UrlPolicy {
    pub allow_local_targets: bool,
    pub max_redirects: u8,
    pub max_header_bytes: usize,
    pub max_custom_headers: usize,
}

impl Default for UrlPolicy {
    fn default() -> Self {
        Self {
            allow_local_targets: false,
            max_redirects: 5,
            max_header_bytes: 8192,
            max_custom_headers: 16,
        }
    }
}

pub fn validate_url(raw: &str) -> Result<Url, StreamError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(StreamError::InvalidUrl("URL is empty".to_string()));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(StreamError::InvalidUrl(
            "URL contains whitespace or control characters".to_string(),
        ));
    }
    let parsed = Url::parse(trimmed).map_err(|e| StreamError::InvalidUrl(e.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(StreamError::UnsupportedScheme(other.to_string())),
    }
    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err(StreamError::InvalidUrl("URL host is missing".to_string()));
    }
    Ok(parsed)
}

pub fn redact_url(url: &Url) -> String {
    let mut copy = url.clone();
    if !copy.username().is_empty() {
        let _ = copy.set_username("REDACTED");
    }
    if copy.password().is_some() {
        let _ = copy.set_password(Some("REDACTED"));
    }
    if copy.query().is_some() {
        copy.set_query(Some("REDACTED"));
    }
    copy.set_fragment(None);
    copy.to_string()
}

pub fn redact_bridge_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("/s/") {
        if let Some((_tok, tail)) = rest.split_once('/') {
            return format!("/s/<REDACTED>/{tail}");
        }
        return "/s/<REDACTED>".to_string();
    }
    path.to_string()
}

pub fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str()
            .zip(b.host_str())
            .map(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
            .unwrap_or(false)
        && a.port_or_known_default() == b.port_or_known_default()
}

pub fn is_forbidden_ip(ip: IpAddr, allow_local_targets: bool) -> bool {
    if allow_local_targets {
        return false;
    }
    match ip {
        IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        IpAddr::V6(v6) => is_forbidden_ipv6(v6),
    }
}

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_unspecified()
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        || o[0] >= 240
}

fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped_v4) = ip.to_ipv4_mapped() {
        return is_forbidden_ipv4(mapped_v4);
    }
    let segs = ip.segments();
    let is_ula = (segs[0] & 0xfe00) == 0xfc00;
    let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
    let is_doc = segs[0] == 0x2001 && segs[1] == 0x0db8;
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_ula
        || is_link_local
        || is_doc
}

pub fn is_allowed_custom_header_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    !matches!(
        lower.as_str(),
        "host"
            | "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "content-length"
            | "range"
            | "if-range"
    )
}
