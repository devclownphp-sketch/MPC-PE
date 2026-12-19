use std::collections::HashSet;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use serde::Serialize;
use url::Url;

pub const SSDP_MULTICAST_ADDR: &str = "239.255.255.250:1900";
pub const MAX_SSDP_DEVICES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DlnaDevice {
    pub location: String,
    pub server: String,
    pub search_target: String,
    pub usn: String,
    pub is_renderer: bool,
}

pub fn build_ssdp_msearch(target: &str, mx_secs: u8) -> String {
    let safe_mx = mx_secs.clamp(1, 3);
    format!(
        "M-SEARCH * HTTP/1.1\r\nHOST: {SSDP_MULTICAST_ADDR}\r\nMAN: \"ssdp:discover\"\r\nMX: {safe_mx}\r\nST: {target}\r\n\r\n"
    )
}

pub fn parse_ssdp_response(packet: &str) -> Option<DlnaDevice> {
    let mut location = None;
    let mut server = String::new();
    let mut search_target = String::new();
    let mut usn = String::new();

    for line in packet.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "location" => {
                if let Ok(parsed) = Url::parse(val) {
                    if parsed.scheme() == "http" || parsed.scheme() == "https" {
                        location = Some(parsed.as_str().to_string());
                    }
                }
            }
            "server" => server = val.to_string(),
            "st" | "nt" => search_target = val.to_string(),
            "usn" => usn = val.to_string(),
            _ => {}
        }
    }

    let loc = location?;
    let is_renderer = search_target.to_ascii_lowercase().contains("mediarenderer")
        || usn.to_ascii_lowercase().contains("mediarenderer");

    Some(DlnaDevice {
        location: loc,
        server,
        search_target,
        usn,
        is_renderer,
    })
}

pub fn discover_dlna_devices(timeout: Duration) -> Vec<DlnaDevice> {
    let bounded = timeout.min(Duration::from_secs(3));
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
        return Vec::new();
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));
    let Ok(dest) = SSDP_MULTICAST_ADDR.parse::<SocketAddr>() else {
        return Vec::new();
    };
    for st in [
        "urn:schemas-upnp-org:device:MediaRenderer:1",
        "urn:schemas-upnp-org:device:MediaServer:1",
    ] {
        let msg = build_ssdp_msearch(st, 2);
        let _ = sock.send_to(msg.as_bytes(), dest);
    }

    let start = Instant::now();
    let mut buf = [0u8; 4096];
    let mut seen: HashSet<String> = HashSet::new();
    let mut devices = Vec::new();

    while start.elapsed() < bounded && devices.len() < MAX_SSDP_DEVICES {
        let Ok((n, _)) = sock.recv_from(&mut buf) else {
            continue;
        };
        let text = String::from_utf8_lossy(&buf[..n]);
        if let Some(dev) = parse_ssdp_response(&text) {
            if seen.insert(dev.location.clone()) {
                devices.push(dev);
            }
        }
    }

    devices
}

pub fn build_avtransport_set_uri_soap(media_url: &str, title: &str) -> Result<String, String> {
    let parsed = Url::parse(media_url.trim()).map_err(|e| format!("invalid media URL: {e}"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("DLNA cast URI must use http or https".to_string());
    }
    let safe_uri = xml_escape(parsed.as_str());
    let safe_title = xml_escape(title);
    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"><item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{safe_title}</dc:title><upnp:class>object.item.videoItem</upnp:class><res protocolInfo=\"http-get:*:*:*\">{safe_uri}</res></item></DIDL-Lite>"
    );
    let escaped_didl = xml_escape(&didl);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:SetAVTransportURI xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><CurrentURI>{safe_uri}</CurrentURI><CurrentURIMetaData>{escaped_didl}</CurrentURIMetaData></u:SetAVTransportURI></s:Body></s:Envelope>"
    ))
}

pub fn build_avtransport_play_soap() -> String {
    "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play></s:Body></s:Envelope>".to_string()
}

pub fn build_avtransport_stop_soap() -> String {
    "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:Stop xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Stop></s:Body></s:Envelope>".to_string()
}

pub fn parse_avtransport_control_url(device_xml: &str, location_url: &Url) -> Option<String> {
    let lower = device_xml.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("<service>") {
        let s_start = pos + rel + 9;
        let Some(end_rel) = lower[s_start..].find("</service>") else {
            break;
        };
        let block = &device_xml[s_start..s_start + end_rel];
        let block_lower = &lower[s_start..s_start + end_rel];
        pos = s_start + end_rel + 10;
        if !block_lower.contains("urn:schemas-upnp-org:service:avtransport:") {
            continue;
        }
        let Some(c_rel) = block_lower.find("<controlurl>") else {
            continue;
        };
        let c_start = c_rel + 12;
        let Some(c_end_rel) = block_lower[c_start..].find("</controlurl>") else {
            continue;
        };
        let raw_ctrl = block[c_start..c_start + c_end_rel]
            .trim()
            .replace("&amp;", "&");
        if raw_ctrl.is_empty() {
            continue;
        }
        if let Ok(resolved) = location_url.join(&raw_ctrl) {
            if resolved.scheme() == "http" || resolved.scheme() == "https" {
                return Some(resolved.as_str().to_string());
            }
        }
    }
    None
}

pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != ' ' => {}
            c => out.push(c),
        }
    }
    out
}
