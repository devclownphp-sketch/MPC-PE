use serde::Serialize;
use url::Url;

pub const MAX_NET_ENTRIES: usize = 1_000;
pub const MAX_NET_XML_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkEntry {
    pub name: String,
    pub url: String,
    pub is_dir: bool,
    pub size_bytes: Option<u64>,
    pub content_type: Option<String>,
}

pub fn normalize_unc_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with("\\\\") || trimmed.len() < 5 {
        return None;
    }
    if trimmed.chars().any(|c| c.is_control()) || trimmed.contains("..") {
        return None;
    }
    let body = trimmed.trim_start_matches('\\');
    let mut parts = body.split('\\').filter(|s| !s.is_empty());
    let server = parts.next()?;
    let share = parts.next()?;
    if server.is_empty() || share.is_empty() {
        return None;
    }
    let mut normalized = format!("\\\\{server}\\{share}");
    for seg in parts {
        if seg == "." || seg == ".." {
            return None;
        }
        normalized.push('\\');
        normalized.push_str(seg);
    }
    Some(normalized)
}

pub fn parse_webdav_propfind(xml: &str, base_url: &Url) -> Result<Vec<NetworkEntry>, String> {
    if xml.len() > MAX_NET_XML_BYTES {
        return Err("WebDAV PROPFIND response exceeds 4 MiB safety limit".to_string());
    }
    let mut entries = Vec::new();
    let lower = xml.to_ascii_lowercase();
    let mut pos = 0usize;

    while let Some((resp_start, resp_end)) = find_ns_block(xml, &lower, pos, "response") {
        if entries.len() >= MAX_NET_ENTRIES {
            break;
        }
        let block = &xml[resp_start..resp_end];
        let block_lower = &lower[resp_start..resp_end];
        pos = resp_end;

        let Some(href_raw) = extract_ns_text(block, block_lower, "href") else {
            continue;
        };
        let href_clean = decode_xml_entities(href_raw.trim());
        let Ok(resolved) = base_url.join(&href_clean) else {
            continue;
        };
        if resolved.scheme() != "http" && resolved.scheme() != "https" {
            continue;
        }
        let is_dir = block_lower.contains(":collection")
            || block_lower.contains("<collection")
            || resolved.path().ends_with('/');
        let size_bytes = extract_ns_text(block, block_lower, "getcontentlength")
            .and_then(|s| s.trim().parse::<u64>().ok());
        let content_type = extract_ns_text(block, block_lower, "getcontenttype")
            .map(|s| decode_xml_entities(s.trim()));
        let display_name = extract_ns_text(block, block_lower, "displayname")
            .map(|s| decode_xml_entities(s.trim()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| leaf_name_from_url(&resolved));

        if resolved.path() == base_url.path() {
            continue;
        }
        entries.push(NetworkEntry {
            name: display_name,
            url: resolved.as_str().to_string(),
            is_dir,
            size_bytes,
            content_type,
        });
    }

    Ok(entries)
}

pub fn parse_http_directory_index(html: &str, base_url: &Url) -> Vec<NetworkEntry> {
    if html.len() > MAX_NET_XML_BYTES {
        return Vec::new();
    }
    let lower = html.to_ascii_lowercase();
    let mut entries = Vec::new();
    let mut pos = 0usize;

    while let Some(rel) = lower[pos..].find("href=") {
        if entries.len() >= MAX_NET_ENTRIES {
            break;
        }
        let eq_after = pos + rel + 5;
        if eq_after >= html.len() {
            break;
        }
        let quote = html.as_bytes()[eq_after];
        let (href_raw, next_pos) = if quote == b'"' || quote == b'\'' {
            let start = eq_after + 1;
            let Some(end_rel) = html[start..].find(quote as char) else {
                break;
            };
            (&html[start..start + end_rel], start + end_rel + 1)
        } else {
            let end_rel = html[eq_after..]
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(html.len() - eq_after);
            (&html[eq_after..eq_after + end_rel], eq_after + end_rel)
        };
        pos = next_pos;

        let trimmed = href_raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with('?')
            || trimmed == "../"
            || trimmed == ".."
        {
            continue;
        }
        let decoded = decode_xml_entities(trimmed);
        let Ok(resolved) = base_url.join(&decoded) else {
            continue;
        };
        if resolved.scheme() != "http" && resolved.scheme() != "https" {
            continue;
        }
        if resolved.origin() != base_url.origin() {
            continue;
        }
        let is_dir = resolved.path().ends_with('/');
        let name = leaf_name_from_url(&resolved);
        if name.is_empty() || name == ".." {
            continue;
        }
        if !entries
            .iter()
            .any(|e: &NetworkEntry| e.url == resolved.as_str())
        {
            entries.push(NetworkEntry {
                name,
                url: resolved.as_str().to_string(),
                is_dir,
                size_bytes: None,
                content_type: None,
            });
        }
    }

    entries
}

fn find_ns_block(xml: &str, lower: &str, from: usize, local_name: &str) -> Option<(usize, usize)> {
    let mut scan = from;
    while scan < lower.len() {
        let lt = scan + lower[scan..].find('<')?;
        if lower[lt..].starts_with("</") {
            scan = lt + 2;
            continue;
        }
        let gt_rel = lower[lt..].find('>')?;
        let gt = lt + gt_rel;
        let tag_head = lower[lt + 1..gt].split_whitespace().next().unwrap_or("");
        let stripped = tag_head
            .rsplit_once(':')
            .map(|(_, r)| r)
            .unwrap_or(tag_head);
        if stripped == local_name {
            let prefix = tag_head
                .rsplit_once(':')
                .map(|(p, _)| format!("</{p}:{local_name}>"))
                .unwrap_or_else(|| format!("</{local_name}>"));
            if let Some(close_rel) = lower[gt + 1..].find(&prefix) {
                let end = gt + 1 + close_rel + prefix.len();
                return Some((gt + 1, end));
            }
            if let Some(close_rel) = lower[gt + 1..].find(&format!("</{local_name}>")) {
                let end = gt + 1 + close_rel + local_name.len() + 3;
                return Some((gt + 1, end));
            }
            let _ = xml;
        }
        scan = gt + 1;
    }
    None
}

fn extract_ns_text<'a>(xml: &'a str, lower: &str, local_name: &str) -> Option<&'a str> {
    let (body_start, close_end) = find_ns_block(xml, lower, 0, local_name)?;
    let close_lt = lower[body_start..close_end].rfind("</")? + body_start;
    Some(&xml[body_start..close_lt])
}

fn leaf_name_from_url(url: &Url) -> String {
    let trimmed = url.path().trim_end_matches('/');
    let raw = trimmed.rsplit('/').next().unwrap_or(trimmed);
    percent_decode_simple(raw)
}

fn percent_decode_simple(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}
