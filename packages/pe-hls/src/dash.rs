use pe_types::{HdrMetadataKind, MediaResolution, TrackKind};
use url::Url;

pub const MAX_DASH_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_DASH_ITEMS: usize = 2_000;

#[derive(Debug, Clone, PartialEq)]
pub struct DashRepresentation {
    pub id: String,
    pub kind: TrackKind,
    pub mime_type: Option<String>,
    pub codecs: Option<String>,
    pub bandwidth: u64,
    pub resolution: Option<MediaResolution>,
    pub frame_rate: Option<String>,
    pub language: Option<String>,
    pub base_url: Option<String>,
    pub initialization_url: Option<String>,
    pub media_template: Option<String>,
    pub start_number: u64,
    pub timescale: u64,
    pub segment_duration: u64,
    pub video_range: HdrMetadataKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashManifest {
    pub is_live: bool,
    pub media_presentation_duration_secs: Option<f64>,
    pub min_buffer_time_secs: Option<f64>,
    pub representations: Vec<DashRepresentation>,
}

pub fn pick_best_dash_video(
    manifest: &DashManifest,
    max_bandwidth: Option<u64>,
) -> Option<&DashRepresentation> {
    let videos: Vec<&DashRepresentation> = manifest
        .representations
        .iter()
        .filter(|r| r.kind == TrackKind::Video)
        .collect();
    if let Some(cap) = max_bandwidth {
        let within = videos
            .iter()
            .copied()
            .filter(|v| v.bandwidth <= cap)
            .max_by_key(|v| v.bandwidth);
        if within.is_some() {
            return within;
        }
        return videos.iter().copied().min_by_key(|v| v.bandwidth);
    }
    videos.iter().copied().max_by_key(|v| v.bandwidth)
}

pub fn expand_segment_template(
    template: &str,
    rep_id: &str,
    bandwidth: u64,
    number: u64,
) -> String {
    template
        .replace("$RepresentationID$", rep_id)
        .replace("$Bandwidth$", &bandwidth.to_string())
        .replace("$Number$", &number.to_string())
}

pub fn parse_dash_mpd(raw: &str, base_url: Option<&Url>) -> Result<DashManifest, String> {
    if raw.len() > MAX_DASH_BYTES {
        return Err("DASH manifest exceeds 4 MiB safety limit".to_string());
    }
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mpd_attrs = find_first_tag_attrs(clean, "MPD")
        .ok_or_else(|| "missing <MPD> root element".to_string())?;
    let mpd_type = get_xml_attr(&mpd_attrs, "type").unwrap_or("static");
    let is_live = mpd_type.eq_ignore_ascii_case("dynamic");
    let media_presentation_duration_secs =
        get_xml_attr(&mpd_attrs, "mediaPresentationDuration").and_then(parse_iso_duration_secs);
    let min_buffer_time_secs =
        get_xml_attr(&mpd_attrs, "minBufferTime").and_then(parse_iso_duration_secs);

    let global_base = extract_direct_base_url(clean, base_url)?;
    let mut representations = Vec::new();
    let mut cursor = 0usize;

    while let Some((rel_start, tag_end, attrs_str)) = next_open_tag(clean, cursor, "AdaptationSet")
    {
        let abs_start = rel_start;
        let Some((close_start, close_end)) = find_matching_close(clean, tag_end, "AdaptationSet")
        else {
            cursor = tag_end;
            continue;
        };
        let as_body = &clean[tag_end..close_start];
        let as_attrs = parse_xml_attrs(attrs_str);
        let as_mime = get_xml_attr(&as_attrs, "mimeType").map(str::to_string);
        let as_lang = get_xml_attr(&as_attrs, "lang").map(str::to_string);
        let as_content_type = get_xml_attr(&as_attrs, "contentType").map(str::to_string);
        let as_codecs = get_xml_attr(&as_attrs, "codecs").map(str::to_string);
        let as_base = resolve_opt_url(
            extract_direct_base_url_text(as_body),
            global_base.as_ref().or(base_url),
        )?;
        let as_tmpl = parse_segment_template(as_body);
        let as_kind = classify_kind(as_content_type.as_deref(), as_mime.as_deref());
        let as_hdr = detect_dash_hdr(as_body);

        let mut r_cur = 0usize;
        while let Some((_r_start, r_end, r_attrs_str, self_closing)) =
            next_element(as_body, r_cur, "Representation")
        {
            if representations.len() >= MAX_DASH_ITEMS {
                break;
            }
            let r_attrs = parse_xml_attrs(r_attrs_str);
            let r_body = if self_closing {
                r_cur = r_end;
                ""
            } else if let Some((rc_start, rc_end)) =
                find_matching_close(as_body, r_end, "Representation")
            {
                r_cur = rc_end;
                &as_body[r_end..rc_start]
            } else {
                r_cur = r_end;
                ""
            };

            let id = get_xml_attr(&r_attrs, "id").unwrap_or("rep").to_string();
            let mime_type = get_xml_attr(&r_attrs, "mimeType")
                .map(str::to_string)
                .or_else(|| as_mime.clone());
            let codecs = get_xml_attr(&r_attrs, "codecs")
                .map(str::to_string)
                .or_else(|| as_codecs.clone());
            let bandwidth = get_xml_attr(&r_attrs, "bandwidth")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let width = get_xml_attr(&r_attrs, "width")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            let height = get_xml_attr(&r_attrs, "height")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            let resolution = if width > 0 && height > 0 {
                Some(MediaResolution::new(width, height))
            } else {
                None
            };
            let frame_rate = get_xml_attr(&r_attrs, "frameRate").map(str::to_string);
            let language = get_xml_attr(&r_attrs, "lang")
                .map(str::to_string)
                .or_else(|| as_lang.clone());

            let rep_base_text = extract_direct_base_url_text(r_body);
            let eff_base_url = resolve_opt_url(
                rep_base_text,
                as_base.as_ref().or(global_base.as_ref()).or(base_url),
            )?
            .or_else(|| as_base.clone())
            .or_else(|| global_base.clone());

            let rep_tmpl = parse_segment_template(r_body);
            let tmpl = rep_tmpl.or_else(|| as_tmpl.clone());
            let (initialization_url, media_template, start_number, timescale, segment_duration) =
                if let Some(t) = tmpl {
                    let init_resolved = match t.initialization {
                        Some(ref init_raw) => {
                            let expanded =
                                expand_segment_template(init_raw, &id, bandwidth, t.start_number);
                            Some(resolve_http_url(
                                &expanded,
                                eff_base_url.as_ref().or(base_url),
                            )?)
                        }
                        None => None,
                    };
                    let media_resolved = match t.media {
                        Some(ref m_raw) if !m_raw.is_empty() => Some(m_raw.clone()),
                        _ => None,
                    };
                    (
                        init_resolved,
                        media_resolved,
                        t.start_number,
                        t.timescale,
                        t.duration,
                    )
                } else {
                    (None, None, 1, 1, 0)
                };

            let kind = classify_kind(None, mime_type.as_deref()).or(as_kind);
            let hdr = if r_body.is_empty() {
                as_hdr
            } else {
                let rh = detect_dash_hdr(r_body);
                if rh != HdrMetadataKind::Sdr {
                    rh
                } else {
                    as_hdr
                }
            };

            representations.push(DashRepresentation {
                id,
                kind: kind.unwrap_or(TrackKind::Video),
                mime_type,
                codecs,
                bandwidth,
                resolution,
                frame_rate,
                language,
                base_url: eff_base_url.map(|u| u.as_str().to_string()),
                initialization_url,
                media_template,
                start_number,
                timescale,
                segment_duration,
                video_range: hdr,
            });
        }
        let _ = abs_start;
        cursor = close_end;
    }

    Ok(DashManifest {
        is_live,
        media_presentation_duration_secs,
        min_buffer_time_secs,
        representations,
    })
}

#[derive(Clone)]
struct RawSegTemplate {
    initialization: Option<String>,
    media: Option<String>,
    start_number: u64,
    timescale: u64,
    duration: u64,
}

fn parse_segment_template(xml: &str) -> Option<RawSegTemplate> {
    let (_s, _e, attrs_str, _sc) = next_element(xml, 0, "SegmentTemplate")?;
    let attrs = parse_xml_attrs(attrs_str);
    Some(RawSegTemplate {
        initialization: get_xml_attr(&attrs, "initialization").map(str::to_string),
        media: get_xml_attr(&attrs, "media").map(str::to_string),
        start_number: get_xml_attr(&attrs, "startNumber")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1),
        timescale: get_xml_attr(&attrs, "timescale")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(1),
        duration: get_xml_attr(&attrs, "duration")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0),
    })
}

fn classify_kind(content_type: Option<&str>, mime_type: Option<&str>) -> Option<TrackKind> {
    let ct = content_type.unwrap_or("").to_ascii_lowercase();
    if ct == "video" {
        return Some(TrackKind::Video);
    }
    if ct == "audio" {
        return Some(TrackKind::Audio);
    }
    if ct == "text" || ct == "subtitle" {
        return Some(TrackKind::Subtitle);
    }
    let mt = mime_type.unwrap_or("").to_ascii_lowercase();
    if mt.starts_with("video/") {
        Some(TrackKind::Video)
    } else if mt.starts_with("audio/") {
        Some(TrackKind::Audio)
    } else if mt.starts_with("text/") || mt.contains("ttml") || mt.contains("vtt") {
        Some(TrackKind::Subtitle)
    } else {
        None
    }
}

fn detect_dash_hdr(xml: &str) -> HdrMetadataKind {
    let has_tf = xml.contains("23001-8") || xml.contains("cicp:TransferCharacteristics");
    if has_tf && xml.contains("value=\"16\"") {
        HdrMetadataKind::Hdr10
    } else if has_tf && xml.contains("value=\"18\"") {
        HdrMetadataKind::Hlg
    } else {
        HdrMetadataKind::Sdr
    }
}

fn extract_direct_base_url(xml: &str, base: Option<&Url>) -> Result<Option<Url>, String> {
    let text = extract_direct_base_url_text(xml);
    resolve_opt_url(text, base)
}

fn extract_direct_base_url_text(xml: &str) -> Option<&str> {
    let needle = "<BaseURL";
    let start = xml.find(needle)?;
    if let Some(as_pos) = xml.find("<AdaptationSet") {
        if start > as_pos {
            return None;
        }
    }
    let gt = xml[start..].find('>')? + start;
    let end = xml[gt + 1..].find("</BaseURL>")? + gt + 1;
    let val = xml[gt + 1..end].trim();
    if val.is_empty() { None } else { Some(val) }
}

fn resolve_opt_url(raw: Option<&str>, base: Option<&Url>) -> Result<Option<Url>, String> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let resolved = resolve_http_url(s, base)?;
    Url::parse(&resolved)
        .map(Some)
        .map_err(|e| format!("invalid DASH URL: {e}"))
}

fn resolve_http_url(candidate: &str, base: Option<&Url>) -> Result<String, String> {
    let trimmed = decode_xml_entities(candidate.trim());
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("invalid URI in DASH manifest".to_string());
    }
    let parsed = match Url::parse(&trimmed) {
        Ok(u) => u,
        Err(_) => {
            let Some(b) = base else {
                return Err(format!("relative DASH URI requires base URL: {trimmed}"));
            };
            b.join(&trimmed)
                .map_err(|e| format!("failed resolving DASH URI: {e}"))?
        }
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(format!(
            "blocked non-HTTP DASH URI scheme '{}'",
            parsed.scheme()
        ));
    }
    Ok(parsed.as_str().to_string())
}

fn find_first_tag_attrs(xml: &str, tag: &str) -> Option<Vec<(String, String)>> {
    let (_s, _e, attrs, _sc) = next_element(xml, 0, tag)?;
    Some(parse_xml_attrs(attrs))
}

fn next_open_tag<'a>(xml: &'a str, from: usize, tag: &str) -> Option<(usize, usize, &'a str)> {
    let (start, end, attrs, self_closing) = next_element(xml, from, tag)?;
    if self_closing {
        return None;
    }
    Some((start, end, attrs))
}

fn next_element<'a>(xml: &'a str, from: usize, tag: &str) -> Option<(usize, usize, &'a str, bool)> {
    let open = format!("<{tag}");
    let mut pos = from;
    while pos < xml.len() {
        let rel = xml[pos..].find(&open)?;
        let start = pos + rel;
        let after = start + open.len();
        let next_ch = xml[after..].chars().next()?;
        if !next_ch.is_whitespace() && next_ch != '>' && next_ch != '/' {
            pos = after;
            continue;
        }
        let gt_rel = xml[after..].find('>')?;
        let gt = after + gt_rel;
        let raw_attrs = &xml[after..gt];
        let trimmed = raw_attrs.trim_end();
        let (attrs, self_closing) = match trimmed.strip_suffix('/') {
            Some(stripped) => (stripped.trim(), true),
            None => (trimmed.trim(), false),
        };
        return Some((start, gt + 1, attrs, self_closing));
    }
    None
}

fn find_matching_close(xml: &str, from: usize, tag: &str) -> Option<(usize, usize)> {
    let close = format!("</{tag}>");
    let rel = xml[from..].find(&close)?;
    let start = from + rel;
    Some((start, start + close.len()))
}

fn parse_xml_attrs(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let k_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = raw[k_start..i].trim();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let v_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let val = decode_xml_entities(&raw[v_start..i]);
        if i < bytes.len() {
            i += 1;
        }
        if !key.is_empty() {
            out.push((key.to_string(), val));
        }
    }
    out
}

fn get_xml_attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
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

pub fn parse_iso_duration_secs(raw: &str) -> Option<f64> {
    let body = raw.trim().strip_prefix("PT")?;
    let mut total = 0.0f64;
    let mut num_buf = String::new();
    for ch in body.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            num_buf.push(ch);
        } else {
            let v = num_buf.parse::<f64>().ok()?;
            num_buf.clear();
            match ch {
                'H' => total += v * 3600.0,
                'M' => total += v * 60.0,
                'S' => total += v,
                _ => return None,
            }
        }
    }
    if !num_buf.is_empty() || !total.is_finite() {
        return None;
    }
    Some(total)
}
