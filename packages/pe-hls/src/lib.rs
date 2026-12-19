#![forbid(unsafe_code)]

pub mod dash;

use pe_types::{HdrMetadataKind, MediaResolution, TrackKind};
use url::Url;

pub const MAX_HLS_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_HLS_ENTRIES: usize = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub struct HlsVariant {
    pub url: String,
    pub bandwidth: u64,
    pub average_bandwidth: Option<u64>,
    pub resolution: Option<MediaResolution>,
    pub frame_rate: Option<f64>,
    pub codecs: Option<String>,
    pub video_range: HdrMetadataKind,
    pub audio_group: Option<String>,
    pub subtitle_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsRendition {
    pub kind: TrackKind,
    pub group_id: String,
    pub name: String,
    pub language: Option<String>,
    pub uri: Option<String>,
    pub is_default: bool,
    pub auto_select: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MasterPlaylist {
    pub variants: Vec<HlsVariant>,
    pub renditions: Vec<HlsRendition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsByteRange {
    pub length: u64,
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsSegment {
    pub sequence: u64,
    pub url: String,
    pub duration_secs: f64,
    pub title: Option<String>,
    pub byte_range: Option<HlsByteRange>,
    pub discontinuity: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlaylist {
    pub target_duration_secs: Option<f64>,
    pub media_sequence: u64,
    pub playlist_type: Option<String>,
    pub is_vod_or_ended: bool,
    pub init_map_url: Option<String>,
    pub segments: Vec<HlsSegment>,
    pub total_duration_secs: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HlsPlaylist {
    Master(MasterPlaylist),
    Media(MediaPlaylist),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityPreference {
    Auto,
    MaxHeight(u32),
    AudioOnly,
}

pub fn pick_best_variant(
    variants: &[HlsVariant],
    max_bandwidth: Option<u64>,
) -> Option<&HlsVariant> {
    if let Some(cap) = max_bandwidth {
        let within = variants
            .iter()
            .filter(|v| v.bandwidth <= cap)
            .max_by_key(|v| v.bandwidth);
        if within.is_some() {
            return within;
        }
        return variants.iter().min_by_key(|v| v.bandwidth);
    }
    variants.iter().max_by_key(|v| v.bandwidth)
}

pub fn pick_variant_by_preference(
    variants: &[HlsVariant],
    pref: QualityPreference,
    max_bandwidth: Option<u64>,
) -> Option<&HlsVariant> {
    match pref {
        QualityPreference::Auto => pick_best_variant(variants, max_bandwidth),
        QualityPreference::MaxHeight(max_h) => {
            let matching_best = match max_bandwidth {
                Some(cap) => variants
                    .iter()
                    .filter(|v| {
                        v.resolution.is_some_and(|r| r.height <= max_h) && v.bandwidth <= cap
                    })
                    .max_by_key(|v| v.bandwidth)
                    .or_else(|| {
                        variants
                            .iter()
                            .filter(|v| v.resolution.is_some_and(|r| r.height <= max_h))
                            .min_by_key(|v| v.bandwidth)
                    }),
                None => variants
                    .iter()
                    .filter(|v| v.resolution.is_some_and(|r| r.height <= max_h))
                    .max_by_key(|v| v.bandwidth),
            };
            matching_best.or_else(|| {
                variants
                    .iter()
                    .min_by_key(|v| (v.resolution.map_or(u32::MAX, |r| r.height), v.bandwidth))
            })
        }
        QualityPreference::AudioOnly => variants
            .iter()
            .filter(|v| v.resolution.is_none())
            .min_by_key(|v| v.bandwidth)
            .or_else(|| variants.iter().min_by_key(|v| v.bandwidth)),
    }
}

pub fn ytdlp_format_selector(pref: QualityPreference) -> &'static str {
    match pref {
        QualityPreference::Auto => {
            "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best[ext=mkv]/best"
        }
        QualityPreference::MaxHeight(2160..) => {
            "bestvideo[height<=2160]+bestaudio/best[height<=2160]/best"
        }
        QualityPreference::MaxHeight(1080..=2159) => {
            "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best"
        }
        QualityPreference::MaxHeight(720..=1079) => {
            "bestvideo[height<=720]+bestaudio/best[height<=720]/best"
        }
        QualityPreference::MaxHeight(..=719) => {
            "bestvideo[height<=480]+bestaudio/best[height<=480]/best"
        }
        QualityPreference::AudioOnly => "bestaudio/best",
    }
}

pub fn parse_hls(raw: &str, base_url: Option<&Url>) -> Result<HlsPlaylist, String> {
    if raw.len() > MAX_HLS_BYTES {
        return Err("HLS playlist exceeds 4 MiB safety limit".to_string());
    }
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut lines = clean.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return Err("HLS playlist is empty".to_string());
    };
    if first != "#EXTM3U" {
        return Err("missing #EXTM3U header".to_string());
    }

    let rest: Vec<&str> = lines.collect();
    let is_master = rest
        .iter()
        .any(|l| l.starts_with("#EXT-X-STREAM-INF:") || l.starts_with("#EXT-X-MEDIA:"));

    if is_master {
        Ok(HlsPlaylist::Master(parse_master(&rest, base_url)?))
    } else {
        Ok(HlsPlaylist::Media(parse_media(&rest, base_url)?))
    }
}

fn parse_master(lines: &[&str], base_url: Option<&Url>) -> Result<MasterPlaylist, String> {
    let mut variants = Vec::new();
    let mut renditions = Vec::new();
    let mut pending_variant: Option<HlsVariant> = None;

    for &line in lines {
        if let Some(attrs_raw) = line.strip_prefix("#EXT-X-MEDIA:") {
            if renditions.len() >= MAX_HLS_ENTRIES {
                break;
            }
            let attrs = parse_attr_list(attrs_raw);
            let kind = match get_attr(&attrs, "TYPE").unwrap_or("") {
                "AUDIO" => TrackKind::Audio,
                "SUBTITLES" => TrackKind::Subtitle,
                "VIDEO" => TrackKind::Video,
                _ => continue,
            };
            let group_id = get_attr(&attrs, "GROUP-ID").unwrap_or("").to_string();
            let name = get_attr(&attrs, "NAME").unwrap_or("").to_string();
            let language = get_attr(&attrs, "LANGUAGE").map(str::to_string);
            let uri = match get_attr(&attrs, "URI") {
                Some(raw_uri) if !raw_uri.is_empty() => Some(resolve_http_url(raw_uri, base_url)?),
                _ => None,
            };
            let is_default = get_attr(&attrs, "DEFAULT")
                .map(|v| v.eq_ignore_ascii_case("YES"))
                .unwrap_or(false);
            let auto_select = get_attr(&attrs, "AUTOSELECT")
                .map(|v| v.eq_ignore_ascii_case("YES"))
                .unwrap_or(false);
            renditions.push(HlsRendition {
                kind,
                group_id,
                name,
                language,
                uri,
                is_default,
                auto_select,
            });
            continue;
        }
        if let Some(attrs_raw) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let attrs = parse_attr_list(attrs_raw);
            let bandwidth = get_attr(&attrs, "BANDWIDTH")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let average_bandwidth =
                get_attr(&attrs, "AVERAGE-BANDWIDTH").and_then(|v| v.parse::<u64>().ok());
            let resolution = get_attr(&attrs, "RESOLUTION").and_then(parse_resolution);
            let frame_rate = get_attr(&attrs, "FRAME-RATE")
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|f| f.is_finite() && *f > 0.0);
            let codecs = get_attr(&attrs, "CODECS").map(str::to_string);
            let video_range = match get_attr(&attrs, "VIDEO-RANGE") {
                Some("PQ") => HdrMetadataKind::Hdr10,
                Some("HLG") => HdrMetadataKind::Hlg,
                _ => HdrMetadataKind::Sdr,
            };
            let audio_group = get_attr(&attrs, "AUDIO").map(str::to_string);
            let subtitle_group = get_attr(&attrs, "SUBTITLES").map(str::to_string);
            pending_variant = Some(HlsVariant {
                url: String::new(),
                bandwidth,
                average_bandwidth,
                resolution,
                frame_rate,
                codecs,
                video_range,
                audio_group,
                subtitle_group,
            });
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(mut v) = pending_variant.take() {
            if variants.len() >= MAX_HLS_ENTRIES {
                break;
            }
            v.url = resolve_http_url(line, base_url)?;
            variants.push(v);
        }
    }

    Ok(MasterPlaylist {
        variants,
        renditions,
    })
}

fn parse_media(lines: &[&str], base_url: Option<&Url>) -> Result<MediaPlaylist, String> {
    let mut target_duration_secs = None;
    let mut media_sequence = 0u64;
    let mut playlist_type = None;
    let mut is_vod_or_ended = false;
    let mut init_map_url = None;
    let mut segments = Vec::new();
    let mut total_duration_secs = 0.0f64;

    let mut pending_dur: Option<(f64, Option<String>)> = None;
    let mut pending_range: Option<HlsByteRange> = None;
    let mut pending_discont = false;
    let mut next_seq = 0u64;

    for &line in lines {
        if let Some(val) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            target_duration_secs = val
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|d| d.is_finite() && *d > 0.0);
        } else if let Some(val) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            if let Ok(seq) = val.trim().parse::<u64>() {
                media_sequence = seq;
                if segments.is_empty() {
                    next_seq = seq;
                }
            }
        } else if let Some(val) = line.strip_prefix("#EXT-X-PLAYLIST-TYPE:") {
            playlist_type = Some(val.trim().to_string());
        } else if line == "#EXT-X-ENDLIST" {
            is_vod_or_ended = true;
        } else if line == "#EXT-X-DISCONTINUITY" {
            pending_discont = true;
        } else if let Some(attrs_raw) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attr_list(attrs_raw);
            if let Some(uri_raw) = get_attr(&attrs, "URI") {
                init_map_url = Some(resolve_http_url(uri_raw, base_url)?);
            }
        } else if let Some(val) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            pending_range = parse_byte_range(val.trim());
        } else if let Some(val) = line.strip_prefix("#EXTINF:") {
            let (dur_s, title_s) = val
                .split_once(',')
                .map(|(a, b)| (a.trim(), Some(b.trim())))
                .unwrap_or((val.trim(), None));
            if let Ok(d) = dur_s.parse::<f64>()
                && d.is_finite()
                && d >= 0.0
            {
                let title = title_s.filter(|t| !t.is_empty()).map(str::to_string);
                pending_dur = Some((d, title));
            }
        } else if !line.starts_with('#')
            && let Some((duration_secs, title)) = pending_dur.take()
        {
            if segments.len() >= MAX_HLS_ENTRIES {
                break;
            }
            let url = resolve_http_url(line, base_url)?;
            total_duration_secs += duration_secs;
            segments.push(HlsSegment {
                sequence: next_seq,
                url,
                duration_secs,
                title,
                byte_range: pending_range.take(),
                discontinuity: pending_discont,
            });
            pending_discont = false;
            next_seq = next_seq.saturating_add(1);
        }
    }

    Ok(MediaPlaylist {
        target_duration_secs,
        media_sequence,
        playlist_type,
        is_vod_or_ended,
        init_map_url,
        segments,
        total_duration_secs,
    })
}

fn parse_resolution(raw: &str) -> Option<MediaResolution> {
    let (w_s, h_s) = raw.split_once('x').or_else(|| raw.split_once('X'))?;
    let w = w_s.trim().parse::<u32>().ok()?;
    let h = h_s.trim().parse::<u32>().ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    Some(MediaResolution::new(w, h))
}

fn parse_byte_range(raw: &str) -> Option<HlsByteRange> {
    let (len_s, off_opt) = match raw.split_once('@') {
        Some((l, o)) => (l, Some(o)),
        None => (raw, None),
    };
    let length = len_s.trim().parse::<u64>().ok()?;
    let offset = match off_opt {
        Some(o) => Some(o.trim().parse::<u64>().ok()?),
        None => None,
    };
    Some(HlsByteRange { length, offset })
}

fn parse_attr_list(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b',') {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b',' {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            break;
        }
        let key = raw[key_start..i].trim().to_ascii_uppercase();
        i += 1;
        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let v_start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            let v = raw[v_start..i].to_string();
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let v_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            raw[v_start..i].trim().to_string()
        };
        if !key.is_empty() {
            out.push((key, val));
        }
    }
    out
}

fn get_attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn resolve_http_url(candidate: &str, base: Option<&Url>) -> Result<String, String> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("invalid URI in HLS playlist".to_string());
    }
    let parsed = match Url::parse(trimmed) {
        Ok(u) => u,
        Err(_) => {
            let Some(b) = base else {
                return Err(format!("relative HLS URI requires base URL: {trimmed}"));
            };
            b.join(trimmed)
                .map_err(|e| format!("failed resolving HLS URI: {e}"))?
        }
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(format!(
            "blocked non-HTTP HLS URI scheme '{}'",
            parsed.scheme()
        ));
    }
    Ok(parsed.as_str().to_string())
}
