#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use url::Url;

pub const MAX_PLAYLIST_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PLAYLIST_ITEMS: usize = 5000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistItem {
    pub uri: String,
    pub title: Option<String>,
    pub duration_secs: Option<f64>,
}

pub fn natural_compare(a: &str, b: &str) -> Ordering {
    let mut ai = 0usize;
    let mut bi = 0usize;
    let ab = a.as_bytes();
    let bb = b.as_bytes();

    while ai < ab.len() && bi < bb.len() {
        if ab[ai].is_ascii_digit() && bb[bi].is_ascii_digit() {
            let a_start = ai;
            while ai < ab.len() && ab[ai].is_ascii_digit() {
                ai += 1;
            }
            let b_start = bi;
            while bi < bb.len() && bb[bi].is_ascii_digit() {
                bi += 1;
            }
            let a_sig = strip_leading_zeros(&ab[a_start..ai]);
            let b_sig = strip_leading_zeros(&bb[b_start..bi]);
            let cmp = a_sig.len().cmp(&b_sig.len()).then_with(|| a_sig.cmp(b_sig));
            if cmp != Ordering::Equal {
                return cmp;
            }
            continue;
        }

        let ca = a[ai..].chars().next().unwrap_or('\0');
        let cb = b[bi..].chars().next().unwrap_or('\0');
        let cmp = ca.to_lowercase().cmp(cb.to_lowercase());
        if cmp != Ordering::Equal {
            return cmp;
        }
        ai += ca.len_utf8();
        bi += cb.len_utf8();
    }

    (ai < ab.len()).cmp(&(bi < bb.len()))
}

pub fn extract_episode_key(name: &str) -> Option<(u32, u32)> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let bytes = base.as_bytes();

    if let Some(key) = parse_sxe(bytes) {
        return Some(key);
    }
    if let Some(key) = parse_nxm(bytes) {
        return Some(key);
    }
    if let Some(key) = parse_ep_word(bytes) {
        return Some(key);
    }
    parse_anime_dash(bytes)
}

pub fn sort_series_items(items: &mut [PlaylistItem]) {
    items.sort_by(|a, b| {
        let ka = item_episode_key(a);
        let kb = item_episode_key(b);
        let la = item_label(a);
        let lb = item_label(b);
        match (ka, kb) {
            (Some(ak), Some(bk)) => ak
                .cmp(&bk)
                .then_with(|| natural_compare(la, lb))
                .then_with(|| natural_compare(&a.uri, &b.uri)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => natural_compare(la, lb).then_with(|| natural_compare(&a.uri, &b.uri)),
        }
    });
}

pub fn find_next_episode<'a>(
    items: &'a [PlaylistItem],
    current_uri: &str,
) -> Option<&'a PlaylistItem> {
    let idx = items.iter().position(|item| item.uri == current_uri)?;
    items.get(idx + 1)
}

pub fn parse_m3u(raw: &str) -> Result<Vec<PlaylistItem>, String> {
    check_playlist_size(raw)?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut items = Vec::new();
    let mut pending_meta: Option<(Option<f64>, Option<String>)> = None;

    for raw_line in clean.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            let (dur_part, title_part) = info
                .split_once(',')
                .map(|(a, b)| (a.trim(), Some(b.trim())))
                .unwrap_or((info.trim(), None));
            let duration_secs = dur_part
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|d| d.is_finite() && *d >= 0.0);
            let title = title_part.filter(|t| !t.is_empty()).map(str::to_string);
            pending_meta = Some((duration_secs, title));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if items.len() >= MAX_PLAYLIST_ITEMS {
            return Err(format!("playlist exceeds {MAX_PLAYLIST_ITEMS} item limit"));
        }
        let uri = validate_uri(line)?;
        let (duration_secs, title) = pending_meta.take().unwrap_or((None, None));
        items.push(PlaylistItem {
            uri,
            title,
            duration_secs,
        });
    }

    Ok(items)
}

enum PlsField {
    File,
    Title,
    Length,
}

#[derive(Default)]
struct PlsEntry {
    uri: Option<String>,
    title: Option<String>,
    duration_secs: Option<f64>,
}

pub fn parse_pls(raw: &str) -> Result<Vec<PlaylistItem>, String> {
    check_playlist_size(raw)?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut entries: BTreeMap<usize, PlsEntry> = BTreeMap::new();
    let mut in_playlist_section = true;

    for raw_line in clean.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            in_playlist_section = section.trim().eq_ignore_ascii_case("playlist");
            continue;
        }
        if !in_playlist_section {
            continue;
        }
        let Some((key_raw, val_raw)) = line.split_once('=') else {
            continue;
        };
        let Some((field, index)) = parse_pls_key(key_raw.trim()) else {
            continue;
        };
        if !entries.contains_key(&index) && entries.len() >= MAX_PLAYLIST_ITEMS {
            return Err(format!("playlist exceeds {MAX_PLAYLIST_ITEMS} item limit"));
        }
        let entry = entries.entry(index).or_default();
        let value = val_raw.trim();
        match field {
            PlsField::File => {
                if !value.is_empty() {
                    entry.uri = Some(value.to_string());
                }
            }
            PlsField::Title => {
                entry.title = (!value.is_empty()).then(|| value.to_string());
            }
            PlsField::Length => {
                entry.duration_secs = value
                    .parse::<f64>()
                    .ok()
                    .filter(|d| d.is_finite() && *d >= 0.0);
            }
        }
    }

    let mut items = Vec::new();
    for entry in entries.into_values() {
        let Some(raw_uri) = entry.uri else {
            continue;
        };
        if items.len() >= MAX_PLAYLIST_ITEMS {
            return Err(format!("playlist exceeds {MAX_PLAYLIST_ITEMS} item limit"));
        }
        let uri = validate_uri(&raw_uri)?;
        items.push(PlaylistItem {
            uri,
            title: entry.title,
            duration_secs: entry.duration_secs,
        });
    }

    Ok(items)
}

pub fn parse_xspf(raw: &str) -> Result<Vec<PlaylistItem>, String> {
    check_playlist_size(raw)?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    if clean.to_ascii_uppercase().contains("<!ENTITY") {
        return Err("XSPF DTD entity declarations are not allowed".to_string());
    }
    let owned: String;
    let source = if clean.contains("<!--") {
        owned = strip_xml_comments(clean);
        owned.as_str()
    } else {
        clean
    };
    let lower = source.to_ascii_lowercase();
    let mut items = Vec::new();
    let mut pos = 0usize;

    while let Some((t_start, t_end, after_track)) = find_xml_element(source, &lower, pos, "track")?
    {
        pos = after_track;
        let block = &source[t_start..t_end];
        let block_lower = &lower[t_start..t_end];

        let Some((l_start, l_end, _)) = find_xml_element(block, block_lower, 0, "location")? else {
            continue;
        };
        if items.len() >= MAX_PLAYLIST_ITEMS {
            return Err(format!("playlist exceeds {MAX_PLAYLIST_ITEMS} item limit"));
        }
        let loc_decoded = extract_element_content(&block[l_start..l_end]);
        let uri = validate_uri(loc_decoded.trim())?;

        let title = match find_xml_element(block, block_lower, 0, "title")? {
            Some((ti_start, ti_end, _)) => {
                let decoded = extract_element_content(&block[ti_start..ti_end]);
                let trimmed = decoded.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            None => None,
        };

        let duration_secs = match find_xml_element(block, block_lower, 0, "duration")? {
            Some((d_start, d_end, _)) => {
                let decoded = extract_element_content(&block[d_start..d_end]);
                decoded
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|ms| ms.is_finite() && *ms >= 0.0)
                    .map(|ms| ms / 1000.0)
            }
            None => None,
        };

        items.push(PlaylistItem {
            uri,
            title,
            duration_secs,
        });
    }

    Ok(items)
}

pub fn export_m3u(items: &[PlaylistItem]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for item in items {
        let valid_dur = item.duration_secs.filter(|d| d.is_finite() && *d >= 0.0);
        let clean_title = item.title.as_deref().map(sanitize_m3u_title);
        let has_title = clean_title.as_deref().is_some_and(|t| !t.is_empty());

        if valid_dur.is_some() || has_title {
            let dur = valid_dur.map(|d| if d == 0.0 { 0.0 } else { d });
            let title_text = clean_title.as_deref().unwrap_or("");
            match dur {
                Some(d) => {
                    let _ = writeln!(out, "#EXTINF:{d},{title_text}");
                }
                None => {
                    let _ = writeln!(out, "#EXTINF:-1,{title_text}");
                }
            }
        }

        let clean_uri: String = item.uri.chars().filter(|c| !c.is_control()).collect();
        let _ = writeln!(out, "{}", clean_uri.trim());
    }
    out
}

fn check_playlist_size(raw: &str) -> Result<(), String> {
    if raw.len() > MAX_PLAYLIST_BYTES {
        return Err("playlist exceeds 4 MiB safety limit".to_string());
    }
    Ok(())
}

fn sanitize_m3u_title(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    cleaned.trim().to_string()
}

fn item_episode_key(item: &PlaylistItem) -> Option<(u32, u32)> {
    item.title
        .as_deref()
        .and_then(extract_episode_key)
        .or_else(|| extract_episode_key(&item.uri))
}

fn item_label(item: &PlaylistItem) -> &str {
    item.title
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(&item.uri)
}

fn strip_leading_zeros(digits: &[u8]) -> &[u8] {
    let first_nonzero = digits
        .iter()
        .position(|&b| b != b'0')
        .unwrap_or(digits.len());
    &digits[first_nonzero..]
}

fn is_valid_ep_end(bytes: &[u8], end: usize) -> bool {
    let Some(&next) = bytes.get(end) else {
        return true;
    };
    if !next.is_ascii_alphanumeric() {
        return true;
    }
    matches!(next, b'v' | b'V' | b'e' | b'E') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
}

fn read_digits(bytes: &[u8], start: usize, max_len: usize) -> Option<(u32, usize)> {
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    let len = end - start;
    if len == 0 || len > max_len {
        return None;
    }
    let s = std::str::from_utf8(&bytes[start..end]).ok()?;
    let value = s.parse::<u32>().ok()?;
    Some((value, end))
}

fn parse_sxe(bytes: &[u8]) -> Option<(u32, u32)> {
    for i in 0..bytes.len() {
        if !matches!(bytes[i], b's' | b'S') {
            continue;
        }
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            continue;
        }
        let Some((season, e_pos)) = read_digits(bytes, i + 1, 3) else {
            continue;
        };
        if !matches!(bytes.get(e_pos), Some(b'e' | b'E')) {
            continue;
        }
        let Some((episode, ep_end)) = read_digits(bytes, e_pos + 1, 4) else {
            continue;
        };
        if is_valid_ep_end(bytes, ep_end) {
            return Some((season, episode));
        }
    }
    None
}

fn parse_nxm(bytes: &[u8]) -> Option<(u32, u32)> {
    for i in 0..bytes.len() {
        if !bytes[i].is_ascii_digit() {
            continue;
        }
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            continue;
        }
        let Some((season, x_pos)) = read_digits(bytes, i, 2) else {
            continue;
        };
        if !matches!(bytes.get(x_pos), Some(b'x' | b'X')) {
            continue;
        }
        let Some((episode, ep_end)) = read_digits(bytes, x_pos + 1, 3) else {
            continue;
        };
        if is_valid_ep_end(bytes, ep_end) {
            return Some((season, episode));
        }
    }
    None
}

fn find_season_number(bytes: &[u8]) -> Option<u32> {
    for i in 0..bytes.len() {
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            continue;
        }
        if !bytes
            .get(i..i + 6)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"season"))
        {
            continue;
        }
        let mut p = i + 6;
        while p < bytes.len() && matches!(bytes[p], b' ' | b'.' | b'_' | b'-') {
            p += 1;
        }
        let Some((season, end)) = read_digits(bytes, p, 3) else {
            continue;
        };
        if bytes.get(end).is_none_or(|b| !b.is_ascii_alphanumeric()) {
            return Some(season);
        }
    }
    None
}

fn parse_ep_word(bytes: &[u8]) -> Option<(u32, u32)> {
    for i in 0..bytes.len() {
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            continue;
        }
        let after_kw = if bytes
            .get(i..i + 7)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"episode"))
        {
            i + 7
        } else if bytes
            .get(i..i + 2)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"ep"))
        {
            i + 2
        } else {
            continue;
        };
        let mut p = after_kw;
        while p < bytes.len() && matches!(bytes[p], b' ' | b'.' | b'_' | b'-') {
            p += 1;
        }
        let Some((episode, ep_end)) = read_digits(bytes, p, 4) else {
            continue;
        };
        if is_valid_ep_end(bytes, ep_end) {
            let season = find_season_number(bytes).unwrap_or(1);
            return Some((season, episode));
        }
    }
    None
}

fn parse_anime_dash(bytes: &[u8]) -> Option<(u32, u32)> {
    for i in 0..bytes.len() {
        if bytes[i] != b'-' {
            continue;
        }
        if i > 0 && !bytes[i - 1].is_ascii_whitespace() {
            continue;
        }
        let mut p = i + 1;
        if !bytes.get(p).is_some_and(u8::is_ascii_whitespace) {
            continue;
        }
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        let Some((episode, ep_end)) = read_digits(bytes, p, 3) else {
            continue;
        };
        if is_valid_ep_end(bytes, ep_end) {
            let season = find_season_number(bytes).unwrap_or(1);
            return Some((season, episode));
        }
    }
    None
}

fn parse_pls_key(key: &str) -> Option<(PlsField, usize)> {
    let lower = key.to_ascii_lowercase();
    let (field, rest) = if let Some(r) = lower.strip_prefix("file") {
        (PlsField::File, r)
    } else if let Some(r) = lower.strip_prefix("title") {
        (PlsField::Title, r)
    } else {
        let r = lower.strip_prefix("length")?;
        (PlsField::Length, r)
    };
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let index = rest.parse::<usize>().ok()?;
    if index == 0 {
        return None;
    }
    Some((field, index))
}

fn validate_uri(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("playlist contains an empty URI".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("playlist URI contains disallowed control characters".to_string());
    }
    if is_windows_drive_path(trimmed) {
        return Ok(trimmed.to_string());
    }
    match Url::parse(trimmed) {
        Ok(parsed) => match parsed.scheme() {
            "http" | "https" => {
                if parsed.host_str().is_none() {
                    return Err(format!("invalid HTTP URI without host: {trimmed}"));
                }
                Ok(trimmed.to_string())
            }
            "file" => Ok(trimmed.to_string()),
            other => Err(format!("blocked disallowed URI scheme '{other}'")),
        },
        Err(_) => {
            if has_scheme_prefix(trimmed) {
                return Err(format!("blocked invalid or unsupported URI: {trimmed}"));
            }
            Ok(trimmed.to_string())
        }
    }
}

fn is_windows_drive_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn has_scheme_prefix(s: &str) -> bool {
    for (i, ch) in s.char_indices() {
        if matches!(ch, '/' | '\\' | '?' | '#') {
            return false;
        }
        if ch == ':' {
            let candidate = &s[..i];
            let mut chars = candidate.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            return first.is_ascii_alphabetic()
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        }
    }
    false
}

fn strip_xml_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pos = 0usize;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let Some(lt_rel) = rest.find('<') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..lt_rel]);
        pos += lt_rel;
        let at_lt = &raw[pos..];
        if at_lt.starts_with("<![CDATA[") {
            if let Some(end_rel) = at_lt.find("]]>") {
                let end = pos + end_rel + 3;
                out.push_str(&raw[pos..end]);
                pos = end;
            } else {
                out.push_str(at_lt);
                break;
            }
        } else if let Some(after_comment) = at_lt.strip_prefix("<!--") {
            if let Some(end_rel) = after_comment.find("-->") {
                pos += 4 + end_rel + 3;
            } else {
                break;
            }
        } else {
            out.push('<');
            pos += 1;
        }
    }
    out
}

fn find_tag_end(raw: &str, start: usize) -> Option<(usize, bool)> {
    let bytes = raw.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    let mut last_non_ws: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
                last_non_ws = Some(b);
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some((i, last_non_ws == Some(b'/')));
        } else if !b.is_ascii_whitespace() {
            last_non_ws = Some(b);
        }
        i += 1;
    }
    None
}

fn find_xml_element(
    raw: &str,
    lower: &str,
    start: usize,
    local_name: &str,
) -> Result<Option<(usize, usize, usize)>, String> {
    let bytes = lower.as_bytes();
    let mut pos = start;
    while let Some(lt_rel) = lower[pos..].find('<') {
        let lt = pos + lt_rel;
        let rest = &lower[lt..];
        if rest.starts_with("<![cdata[") {
            let Some(end_rel) = rest.find("]]>") else {
                return Ok(None);
            };
            pos = lt + end_rel + 3;
            continue;
        }
        if rest.starts_with("<?") {
            let Some(end_rel) = rest.find("?>") else {
                return Ok(None);
            };
            pos = lt + end_rel + 2;
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("</") {
            let Some(gt_rel) = rest.find('>') else {
                return Ok(None);
            };
            pos = lt + gt_rel + 1;
            continue;
        }
        let name_start = lt + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && !bytes[name_end].is_ascii_whitespace()
            && bytes[name_end] != b'>'
            && bytes[name_end] != b'/'
        {
            name_end += 1;
        }
        let tag_name = &lower[name_start..name_end];
        let local = tag_name.rsplit(':').next().unwrap_or(tag_name);
        let Some((gt, is_self_closing)) = find_tag_end(raw, name_end) else {
            return Ok(None);
        };
        if is_self_closing || local != local_name {
            pos = gt + 1;
            continue;
        }
        let content_start = gt + 1;
        let Some((content_end, after_close)) = find_close_tag(lower, content_start, local_name)
        else {
            return Err(format!("unclosed <{local_name}> element in XSPF playlist"));
        };
        return Ok(Some((content_start, content_end, after_close)));
    }
    Ok(None)
}

fn find_close_tag(lower: &str, start: usize, local_name: &str) -> Option<(usize, usize)> {
    let bytes = lower.as_bytes();
    let mut pos = start;
    while let Some(lt_rel) = lower[pos..].find('<') {
        let lt = pos + lt_rel;
        let rest = &lower[lt..];
        if rest.starts_with("<![cdata[") {
            let end_rel = rest.find("]]>")?;
            pos = lt + end_rel + 3;
            continue;
        }
        if rest.starts_with("</") {
            let name_start = lt + 2;
            let mut name_end = name_start;
            while name_end < bytes.len()
                && !bytes[name_end].is_ascii_whitespace()
                && bytes[name_end] != b'>'
            {
                name_end += 1;
            }
            let raw_name = &lower[name_start..name_end];
            let local = raw_name.rsplit(':').next().unwrap_or(raw_name);
            let gt_rel = lower[name_end..].find('>')?;
            let after_gt = name_end + gt_rel + 1;
            if local == local_name && lower[name_end..name_end + gt_rel].trim().is_empty() {
                return Some((lt, after_gt));
            }
            pos = after_gt;
            continue;
        }
        pos = lt + 1;
    }
    None
}

fn extract_element_content(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pos = 0usize;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let Some(cd_rel) = rest.find("<![CDATA[") else {
            out.push_str(&decode_xml_entities(rest));
            break;
        };
        out.push_str(&decode_xml_entities(&rest[..cd_rel]));
        let body_start = pos + cd_rel + 9;
        if let Some(end_rel) = raw[body_start..].find("]]>") {
            out.push_str(&raw[body_start..body_start + end_rel]);
            pos = body_start + end_rel + 3;
        } else {
            out.push_str(&raw[body_start..]);
            break;
        }
    }
    out
}

fn decode_xml_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        if let Some(semi) = after_amp.find(';') {
            let entity = &after_amp[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after_amp[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}
