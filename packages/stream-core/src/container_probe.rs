#![forbid(unsafe_code)]

use std::future::Future;

#[derive(Debug, Clone, Default)]
pub struct ContainerMetadata {
    pub container_format: Option<String>,
    pub duration_seconds: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
    pub movie_title: Option<String>,
    pub audio_tracks: Vec<String>,
    pub subtitle_tracks: Vec<String>,
}

const MAX_MKV_DEPTH: usize = 6;
const MAX_MKV_ELEMENTS: usize = 8192;
const MAX_MP4_DEPTH: usize = 8;
const MAX_MP4_BOXES: usize = 4096;
const MAX_MP4_HOPS: usize = 10;

pub async fn inspect_remote_container<F, Fut>(
    total_len: Option<u64>,
    is_seekable: bool,
    content_type: Option<&str>,
    filename_hint: Option<&str>,
    head_bytes: &[u8],
    mut fetch_range: F,
) -> ContainerMetadata
where
    F: FnMut(u64, u64) -> Fut,
    Fut: Future<Output = Option<Vec<u8>>>,
{
    let mut meta = parse_container_head(head_bytes, content_type, filename_hint);

    if meta.duration_seconds.is_none() && is_seekable {
        if let Some(total) = total_len {
            if is_mp4_head(head_bytes) && total > head_bytes.len() as u64 {
                if let Some(moov_meta) =
                    find_and_parse_mp4_moov(total, head_bytes, &mut fetch_range).await
                {
                    merge_container_meta(&mut meta, moov_meta);
                }
            }
        }
    }

    if meta.container_format.is_none() {
        meta.container_format = infer_format_from_mime_or_ext(content_type, filename_hint);
    }

    meta
}

fn merge_container_meta(dst: &mut ContainerMetadata, src: ContainerMetadata) {
    if src.container_format.is_some() {
        dst.container_format = src.container_format;
    }
    if src.duration_seconds.is_some() {
        dst.duration_seconds = src.duration_seconds;
    }
    if src.video_codec.is_some() {
        dst.video_codec = src.video_codec;
    }
    if src.audio_codec.is_some() {
        dst.audio_codec = src.audio_codec;
    }
    if src.video_width.is_some() {
        dst.video_width = src.video_width;
    }
    if src.video_height.is_some() {
        dst.video_height = src.video_height;
    }
    if src.movie_title.is_some() {
        dst.movie_title = src.movie_title;
    }
    if !src.audio_tracks.is_empty() {
        dst.audio_tracks = src.audio_tracks;
    }
    if !src.subtitle_tracks.is_empty() {
        dst.subtitle_tracks = src.subtitle_tracks;
    }
}

pub fn parse_container_head(
    data: &[u8],
    content_type: Option<&str>,
    filename_hint: Option<&str>,
) -> ContainerMetadata {
    if data.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return parse_ebml_matroska(data);
    }
    if is_mp4_head(data) {
        return parse_mp4_bytes(data);
    }
    if data.len() >= 12 && &data[0..4] == b"RIFF" {
        if &data[8..12] == b"AVI " {
            return parse_avi(data);
        }
        if &data[8..12] == b"WAVE" {
            return parse_wav(data);
        }
    }
    if data.starts_with(b"fLaC") {
        return parse_flac(data);
    }
    if data.starts_with(b"OggS") {
        return ContainerMetadata {
            container_format: Some("Ogg".to_string()),
            ..ContainerMetadata::default()
        };
    }
    if data.starts_with(b"FLV") {
        return ContainerMetadata {
            container_format: Some("Flash Video (FLV)".to_string()),
            ..ContainerMetadata::default()
        };
    }
    if is_mpeg_ts(data) {
        return ContainerMetadata {
            container_format: Some("MPEG-TS".to_string()),
            ..ContainerMetadata::default()
        };
    }
    if data.starts_with(b"ID3") || (data.len() >= 2 && data[0] == 0xFF && (data[1] & 0xE0) == 0xE0)
    {
        return ContainerMetadata {
            container_format: Some("MP3 / MPEG Audio".to_string()),
            ..ContainerMetadata::default()
        };
    }

    ContainerMetadata {
        container_format: infer_format_from_mime_or_ext(content_type, filename_hint),
        ..ContainerMetadata::default()
    }
}

fn infer_format_from_mime_or_ext(
    content_type: Option<&str>,
    filename_hint: Option<&str>,
) -> Option<String> {
    if let Some(mime) = content_type {
        let low = mime.to_ascii_lowercase();
        if low.contains("matroska") {
            return Some("Matroska (MKV)".to_string());
        }
        if low.contains("webm") {
            return Some("WebM".to_string());
        }
        if low.contains("mp4") {
            return Some("MP4".to_string());
        }
        if low.contains("quicktime") {
            return Some("QuickTime (MOV)".to_string());
        }
        if low.contains("mp2t") || low.contains("mpegts") {
            return Some("MPEG-TS".to_string());
        }
        if low.contains("x-msvideo") || low.contains("avi") {
            return Some("AVI".to_string());
        }
        if low.contains("flac") {
            return Some("FLAC".to_string());
        }
        if low.contains("flv") {
            return Some("Flash Video (FLV)".to_string());
        }
        if low.contains("ogg") {
            return Some("Ogg".to_string());
        }
        if low.contains("mpeg") {
            return Some("MPEG / MP3".to_string());
        }
    }
    if let Some(name) = filename_hint {
        let low = name.to_ascii_lowercase();
        if low.ends_with(".mkv") {
            return Some("Matroska (MKV)".to_string());
        }
        if low.ends_with(".webm") {
            return Some("WebM".to_string());
        }
        if low.ends_with(".mp4") || low.ends_with(".m4v") {
            return Some("MP4".to_string());
        }
        if low.ends_with(".mov") {
            return Some("QuickTime (MOV)".to_string());
        }
        if low.ends_with(".ts") || low.ends_with(".m2ts") {
            return Some("MPEG-TS".to_string());
        }
        if low.ends_with(".avi") {
            return Some("AVI".to_string());
        }
        if low.ends_with(".flv") {
            return Some("Flash Video (FLV)".to_string());
        }
        if low.ends_with(".flac") {
            return Some("FLAC".to_string());
        }
    }
    None
}

fn is_mp4_head(data: &[u8]) -> bool {
    if data.len() < 12 {
        return false;
    }
    matches!(
        &data[4..8],
        b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide"
    )
}

fn is_mpeg_ts(data: &[u8]) -> bool {
    if data.len() < 377 {
        return false;
    }
    data[0] == 0x47 && data[188] == 0x47 && data[376] == 0x47
}

fn read_ebml_id(data: &[u8], pos: usize) -> Option<(u32, usize)> {
    let first = *data.get(pos)?;
    if first == 0 {
        return None;
    }
    let width = first.leading_zeros() as usize + 1;
    if width > 4 || pos.checked_add(width)? > data.len() {
        return None;
    }
    let mut id: u32 = 0;
    for &b in &data[pos..pos + width] {
        id = (id << 8) | u32::from(b);
    }
    Some((id, pos + width))
}

fn read_ebml_vint_size(data: &[u8], pos: usize) -> Option<(Option<u64>, usize)> {
    let first = *data.get(pos)?;
    if first == 0 {
        return None;
    }
    let width = first.leading_zeros() as usize + 1;
    if width > 8 || pos.checked_add(width)? > data.len() {
        return None;
    }
    let mask = 1u8 << (8 - width);
    let mut val = u64::from(first & !mask);
    let mut all_ones = (first & !mask) == (mask - 1);
    for &b in &data[pos + 1..pos + width] {
        if b != 0xFF {
            all_ones = false;
        }
        val = (val << 8) | u64::from(b);
    }
    if all_ones {
        Some((None, pos + width))
    } else {
        Some((Some(val), pos + width))
    }
}

fn read_ebml_uint(slice: &[u8]) -> Option<u64> {
    if slice.is_empty() || slice.len() > 8 {
        return None;
    }
    let mut val: u64 = 0;
    for &b in slice {
        val = (val << 8) | u64::from(b);
    }
    Some(val)
}

fn read_ebml_float(slice: &[u8]) -> Option<f64> {
    match slice.len() {
        4 => {
            let arr: [u8; 4] = slice.try_into().ok()?;
            let v = f64::from(f32::from_be_bytes(arr));
            v.is_finite().then_some(v)
        }
        8 => {
            let arr: [u8; 8] = slice.try_into().ok()?;
            let v = f64::from_be_bytes(arr);
            v.is_finite().then_some(v)
        }
        _ => None,
    }
}

#[derive(Default)]
struct EbmlTrack {
    track_type: Option<u64>,
    codec: Option<String>,
    language: Option<String>,
    name: Option<String>,
    channels: Option<u64>,
}

#[derive(Default)]
struct EbmlAcc {
    doc_type: Option<String>,
    timecode_scale: Option<u64>,
    raw_duration: Option<f64>,
    movie_title: Option<String>,
    video_codec: Option<String>,
    audio_codec: Option<String>,
    video_width: Option<u32>,
    video_height: Option<u32>,
    current_track: Option<EbmlTrack>,
    audio_tracks: Vec<String>,
    subtitle_tracks: Vec<String>,
    elements_seen: usize,
}

fn format_channels(ch: Option<u64>) -> String {
    match ch {
        Some(8) => "7.1ch".to_string(),
        Some(6) => "5.1ch".to_string(),
        Some(2) => "2.0ch".to_string(),
        Some(1) => "1.0ch".to_string(),
        Some(n) if n > 0 => format!("{n}ch"),
        _ => String::new(),
    }
}

fn finalize_ebml_track(acc: &mut EbmlAcc) {
    let Some(t) = acc.current_track.take() else {
        return;
    };
    let lang = t.language.unwrap_or_else(|| "und".to_string());
    let codec = t.codec.unwrap_or_else(|| "Unknown".to_string());
    let ch = format_channels(t.channels);
    match t.track_type {
        Some(2) => {
            if acc.audio_codec.is_none() {
                acc.audio_codec = Some(codec.clone());
            }
            let mut label = format!("[{lang}] {codec}");
            if !ch.is_empty() {
                label.push(' ');
                label.push_str(&ch);
            }
            if let Some(name) = t.name {
                label.push_str(" - ");
                label.push_str(&name);
            }
            if acc.audio_tracks.len() < 16 {
                acc.audio_tracks.push(label);
            }
        }
        Some(17) => {
            let mut label = format!("[{lang}] {codec}");
            if let Some(name) = t.name {
                label.push_str(" - ");
                label.push_str(&name);
            }
            if acc.subtitle_tracks.len() < 32 {
                acc.subtitle_tracks.push(label);
            }
        }
        _ => {}
    }
}

fn parse_ebml_matroska(data: &[u8]) -> ContainerMetadata {
    let mut acc = EbmlAcc::default();
    parse_ebml_range(data, 0, data.len(), 0, &mut acc);
    finalize_ebml_track(&mut acc);

    let container_format = match acc.doc_type.as_deref() {
        Some(dt) if dt.eq_ignore_ascii_case("webm") => Some("WebM".to_string()),
        _ => Some("Matroska (MKV)".to_string()),
    };

    let duration_seconds = match acc.raw_duration {
        Some(raw) if raw > 0.0 => {
            let scale_ns = acc.timecode_scale.unwrap_or(1_000_000) as f64;
            let secs = (raw * scale_ns) / 1_000_000_000.0;
            (secs.is_finite() && secs > 0.0).then_some(secs)
        }
        _ => None,
    };

    ContainerMetadata {
        container_format,
        duration_seconds,
        video_codec: acc.video_codec,
        audio_codec: acc.audio_codec,
        video_width: acc.video_width,
        video_height: acc.video_height,
        movie_title: acc.movie_title,
        audio_tracks: acc.audio_tracks,
        subtitle_tracks: acc.subtitle_tracks,
    }
}

fn is_ebml_master(id: u32) -> bool {
    matches!(
        id,
        0x1A45_DFA3 | 0x1853_8067 | 0x1549_A966 | 0x1654_AE6B | 0xAE | 0xE0 | 0xE1
    )
}

fn friendly_mkv_codec(raw: &str) -> String {
    match raw {
        "V_MPEGH/ISO/HEVC" => "HEVC / H.265".to_string(),
        "V_MPEG4/ISO/AVC" => "H.264 / AVC".to_string(),
        "V_AV1" => "AV1".to_string(),
        "V_VP9" => "VP9".to_string(),
        "V_VP8" => "VP8".to_string(),
        "A_TRUEHD" => "TrueHD".to_string(),
        "A_EAC3" => "E-AC-3 (DD+)".to_string(),
        "A_AC3" => "AC-3".to_string(),
        "A_DTS" => "DTS".to_string(),
        "A_DTS/EXPRESS" | "A_DTS/LOSSLESS" => "DTS-HD MA".to_string(),
        "A_AAC" => "AAC".to_string(),
        "A_OPUS" => "Opus".to_string(),
        "A_FLAC" => "FLAC".to_string(),
        "A_VORBIS" => "Vorbis".to_string(),
        "S_HDMV/PGS" => "PGS".to_string(),
        "S_TEXT/UTF8" => "SRT".to_string(),
        "S_TEXT/ASS" => "ASS".to_string(),
        "S_TEXT/SSA" => "SSA".to_string(),
        "S_VOBSUB" => "VobSub".to_string(),
        "S_TEXT/WEBVTT" => "WebVTT".to_string(),
        other => other.trim_matches('\0').to_string(),
    }
}

fn parse_ebml_range(data: &[u8], start: usize, end: usize, depth: usize, acc: &mut EbmlAcc) {
    if depth > MAX_MKV_DEPTH {
        return;
    }
    let mut pos = start;
    while pos < end && acc.elements_seen < MAX_MKV_ELEMENTS {
        let Some((id, after_id)) = read_ebml_id(data, pos) else {
            break;
        };
        let Some((size_opt, after_size)) = read_ebml_vint_size(data, after_id) else {
            break;
        };
        acc.elements_seen = acc.elements_seen.saturating_add(1);

        let child_end = match size_opt {
            Some(sz) => {
                let sz_usize = usize::try_from(sz).unwrap_or(usize::MAX);
                after_size.saturating_add(sz_usize).min(end)
            }
            None => end,
        };

        if is_ebml_master(id) {
            if id == 0xAE {
                finalize_ebml_track(acc);
                acc.current_track = Some(EbmlTrack::default());
            }
            parse_ebml_range(data, after_size, child_end, depth + 1, acc);
            if id == 0xAE {
                finalize_ebml_track(acc);
            }
        } else if let Some(payload) = data.get(after_size..child_end) {
            match id {
                0x4282 => {
                    let s = String::from_utf8_lossy(payload)
                        .trim_matches('\0')
                        .to_string();
                    if !s.is_empty() {
                        acc.doc_type = Some(s);
                    }
                }
                0x2AD7B1 => {
                    if let Some(scale) = read_ebml_uint(payload) {
                        acc.timecode_scale = Some(scale);
                    }
                }
                0x4489 => {
                    if let Some(dur) = read_ebml_float(payload) {
                        acc.raw_duration = Some(dur);
                    }
                }
                0x7BA9 => {
                    let t = String::from_utf8_lossy(payload)
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !t.is_empty() && acc.movie_title.is_none() {
                        acc.movie_title = Some(t);
                    }
                }
                0x83 => {
                    let tt = read_ebml_uint(payload);
                    if let Some(tr) = acc.current_track.as_mut() {
                        tr.track_type = tt;
                    }
                }
                0x86 => {
                    let codec = String::from_utf8_lossy(payload)
                        .trim_matches('\0')
                        .to_string();
                    if !codec.is_empty() {
                        let nice = friendly_mkv_codec(&codec);
                        let cur_tt = acc.current_track.as_ref().and_then(|t| t.track_type);
                        if cur_tt == Some(1) || (cur_tt.is_none() && codec.starts_with("V_")) {
                            if acc.video_codec.is_none() {
                                acc.video_codec = Some(nice.clone());
                            }
                        }
                        if let Some(tr) = acc.current_track.as_mut() {
                            tr.codec = Some(nice);
                        }
                    }
                }
                0x22B59C | 0x22B59D => {
                    let lang = String::from_utf8_lossy(payload)
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !lang.is_empty() {
                        if let Some(tr) = acc.current_track.as_mut() {
                            if tr.language.is_none() || id == 0x22B59D {
                                tr.language = Some(lang);
                            }
                        }
                    }
                }
                0x536E => {
                    let tname = String::from_utf8_lossy(payload)
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !tname.is_empty() {
                        if let Some(tr) = acc.current_track.as_mut() {
                            tr.name = Some(tname);
                        }
                    }
                }
                0x9F => {
                    if let Some(ch) = read_ebml_uint(payload) {
                        if let Some(tr) = acc.current_track.as_mut() {
                            tr.channels = Some(ch);
                        }
                    }
                }
                0xB0 => {
                    if acc.video_width.is_none() {
                        if let Some(w) = read_ebml_uint(payload).and_then(|v| u32::try_from(v).ok())
                        {
                            if w > 0 {
                                acc.video_width = Some(w);
                            }
                        }
                    }
                }
                0xBA => {
                    if acc.video_height.is_none() {
                        if let Some(h) = read_ebml_uint(payload).and_then(|v| u32::try_from(v).ok())
                        {
                            if h > 0 {
                                acc.video_height = Some(h);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if child_end <= pos {
            break;
        }
        pos = child_end;
    }
}

fn read_u32_be(data: &[u8], off: usize) -> Option<u32> {
    let arr: [u8; 4] = data.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(arr))
}

fn read_u16_be(data: &[u8], off: usize) -> Option<u16> {
    let arr: [u8; 2] = data.get(off..off.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_be_bytes(arr))
}

fn read_u64_be(data: &[u8], off: usize) -> Option<u64> {
    let arr: [u8; 8] = data.get(off..off.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_be_bytes(arr))
}

fn parse_mp4_box_header(data: &[u8], pos: usize) -> Option<([u8; 4], usize, u64)> {
    let size32 = u64::from(read_u32_be(data, pos)?);
    let kind: [u8; 4] = data.get(pos + 4..pos + 8)?.try_into().ok()?;
    if size32 == 1 {
        let size64 = read_u64_be(data, pos + 8)?;
        if size64 < 16 {
            return None;
        }
        Some((kind, 16, size64))
    } else if size32 == 0 || size32 < 8 {
        None
    } else {
        Some((kind, 8, size32))
    }
}

async fn find_and_parse_mp4_moov<F, Fut>(
    total_len: u64,
    head_bytes: &[u8],
    fetch_range: &mut F,
) -> Option<ContainerMetadata>
where
    F: FnMut(u64, u64) -> Fut,
    Fut: Future<Output = Option<Vec<u8>>>,
{
    let mut offset: u64 = 0;
    for _ in 0..MAX_MP4_HOPS {
        if offset.saturating_add(16) > total_len {
            break;
        }
        let header_slice_owned;
        let header_slice: &[u8] = if offset.saturating_add(16) <= head_bytes.len() as u64 {
            &head_bytes[offset as usize..(offset as usize + 16)]
        } else {
            header_slice_owned = fetch_range(offset, 16).await?;
            &header_slice_owned
        };
        let (kind, _hdr_len, box_size) = parse_mp4_box_header(header_slice, 0)?;
        if &kind == b"moov" {
            let capped_len = box_size.min(512 * 1024);
            let moov_bytes = fetch_range(offset, capped_len).await?;
            return Some(parse_mp4_bytes(&moov_bytes));
        }
        let next = offset.checked_add(box_size)?;
        if next <= offset || next >= total_len {
            break;
        }
        offset = next;
    }

    let tail_len = total_len.min(512 * 1024);
    let tail_start = total_len.saturating_sub(tail_len);
    if tail_start > 0 {
        let tail = fetch_range(tail_start, tail_len).await?;
        if let Some(pos) = find_subslice(&tail, b"moov") {
            if pos >= 4 {
                let candidate_start = pos - 4;
                if let Some((kind, _, _)) = parse_mp4_box_header(&tail, candidate_start) {
                    if &kind == b"moov" {
                        return Some(parse_mp4_bytes(&tail[candidate_start..]));
                    }
                }
            }
        }
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[derive(Default)]
struct Mp4TrakAcc {
    lang: Option<String>,
    handler: Option<[u8; 4]>,
    codec: Option<String>,
    is_audio: bool,
    is_subtitle: bool,
}

fn parse_mp4_bytes(data: &[u8]) -> ContainerMetadata {
    let mut meta = ContainerMetadata {
        container_format: Some("MP4".to_string()),
        ..ContainerMetadata::default()
    };
    let mut seen = 0usize;
    let mut cur_trak: Option<Mp4TrakAcc> = None;
    parse_mp4_range(data, 0, data.len(), 0, &mut seen, &mut meta, &mut cur_trak);
    meta
}

fn friendly_mp4_codec(fourcc: &[u8; 4]) -> String {
    match fourcc {
        b"avc1" | b"avc3" => "H.264 / AVC".to_string(),
        b"hvc1" | b"hev1" => "HEVC / H.265".to_string(),
        b"av01" => "AV1".to_string(),
        b"vp09" => "VP9".to_string(),
        b"mp4a" => "AAC".to_string(),
        b"ec-3" => "E-AC-3 (DD+)".to_string(),
        b"ac-3" => "AC-3".to_string(),
        b"mlpa" => "TrueHD".to_string(),
        b"Opus" => "Opus".to_string(),
        b"fLaC" => "FLAC".to_string(),
        b"dtsc" | b"dtsh" | b"dtsl" | b"dtse" => "DTS".to_string(),
        b"tx3g" | b"wvtt" | b"stpp" | b"c608" => "Subtitles".to_string(),
        _ => String::from_utf8_lossy(fourcc).to_string(),
    }
}

fn decode_mp4_lang(code: u16) -> String {
    let c1 = (((code >> 10) & 0x1F) + 0x60) as u8;
    let c2 = (((code >> 5) & 0x1F) + 0x60) as u8;
    let c3 = ((code & 0x1F) + 0x60) as u8;
    if c1.is_ascii_lowercase() && c2.is_ascii_lowercase() && c3.is_ascii_lowercase() {
        String::from_utf8_lossy(&[c1, c2, c3]).to_string()
    } else {
        "und".to_string()
    }
}

fn parse_mp4_range(
    data: &[u8],
    start: usize,
    end: usize,
    depth: usize,
    seen: &mut usize,
    meta: &mut ContainerMetadata,
    cur_trak: &mut Option<Mp4TrakAcc>,
) {
    if depth > MAX_MP4_DEPTH {
        return;
    }
    let mut pos = start;
    while pos + 8 <= end && *seen < MAX_MP4_BOXES {
        let Some((kind, hdr_len, box_size)) = parse_mp4_box_header(data, pos) else {
            break;
        };
        *seen = seen.saturating_add(1);
        let box_end = pos
            .saturating_add(usize::try_from(box_size).unwrap_or(usize::MAX))
            .min(end);
        let payload_start = pos.saturating_add(hdr_len).min(box_end);
        let payload = &data[payload_start..box_end];

        match &kind {
            b"ftyp" => {
                if payload.len() >= 4 && &payload[0..4] == b"qt  " {
                    meta.container_format = Some("QuickTime (MOV)".to_string());
                }
            }
            b"trak" => {
                let t = Mp4TrakAcc::default();
                let mut t_opt = Some(t);
                parse_mp4_range(
                    data,
                    payload_start,
                    box_end,
                    depth + 1,
                    seen,
                    meta,
                    &mut t_opt,
                );
                if let Some(done) = t_opt {
                    let lang = done.lang.unwrap_or_else(|| "und".to_string());
                    let codec = done.codec.unwrap_or_else(|| "Track".to_string());
                    let h = done.handler.unwrap_or([0; 4]);
                    if (&h == b"soun" || done.is_audio) && meta.audio_tracks.len() < 16 {
                        meta.audio_tracks.push(format!("[{lang}] {codec}"));
                    } else if (matches!(&h, b"sbtl" | b"subt" | b"text") || done.is_subtitle)
                        && meta.subtitle_tracks.len() < 32
                    {
                        meta.subtitle_tracks.push(format!("[{lang}] {codec}"));
                    }
                }
            }
            b"moov" | b"mdia" | b"minf" | b"stbl" | b"udta" | b"meta" | b"ilst" => {
                let recurse_start = if &kind == b"meta" && payload.len() >= 4 {
                    payload_start + 4
                } else {
                    payload_start
                };
                parse_mp4_range(
                    data,
                    recurse_start,
                    box_end,
                    depth + 1,
                    seen,
                    meta,
                    cur_trak,
                );
            }
            b"mdhd" => {
                if let Some(version) = payload.first().copied() {
                    let lang_off = if version == 0 { 20 } else { 32 };
                    if let Some(lval) = read_u16_be(payload, lang_off) {
                        if let Some(tr) = cur_trak.as_mut() {
                            tr.lang = Some(decode_mp4_lang(lval));
                        }
                    }
                }
            }
            b"hdlr" => {
                if payload.len() >= 12 {
                    if let Ok(h) = <[u8; 4]>::try_from(&payload[8..12]) {
                        if let Some(tr) = cur_trak.as_mut() {
                            tr.handler = Some(h);
                        }
                    }
                }
            }
            b"mvhd" => {
                if let Some(version) = payload.first().copied() {
                    if version == 0 && payload.len() >= 20 {
                        let timescale = read_u32_be(payload, 12).unwrap_or(0);
                        let duration = read_u32_be(payload, 16).unwrap_or(0);
                        if timescale > 0 && duration > 0 {
                            meta.duration_seconds =
                                Some(f64::from(duration) / f64::from(timescale));
                        }
                    } else if version == 1 && payload.len() >= 32 {
                        let timescale = read_u32_be(payload, 20).unwrap_or(0);
                        let duration = read_u64_be(payload, 24).unwrap_or(0);
                        if timescale > 0 && duration > 0 {
                            meta.duration_seconds = Some((duration as f64) / f64::from(timescale));
                        }
                    }
                }
            }
            b"stsd" => {
                if payload.len() >= 24 {
                    let entry_count = read_u32_be(payload, 4).unwrap_or(0);
                    if entry_count > 0 {
                        if let Some((entry_fourcc, _, entry_sz)) = parse_mp4_box_header(payload, 8)
                        {
                            let friendly = friendly_mp4_codec(&entry_fourcc);
                            let is_video = matches!(
                                &entry_fourcc,
                                b"avc1" | b"avc3" | b"hvc1" | b"hev1" | b"av01" | b"vp09" | b"mp4v"
                            );
                            let is_audio = matches!(
                                &entry_fourcc,
                                b"mp4a"
                                    | b"ec-3"
                                    | b"ac-3"
                                    | b"mlpa"
                                    | b"Opus"
                                    | b"fLaC"
                                    | b"dtsc"
                                    | b"dtsh"
                                    | b"dtsl"
                                    | b"dtse"
                            );
                            let is_sub =
                                matches!(&entry_fourcc, b"tx3g" | b"wvtt" | b"stpp" | b"c608");
                            if is_video {
                                if meta.video_codec.is_none() {
                                    meta.video_codec = Some(friendly);
                                }
                                if entry_sz >= 42 && payload.len() >= 8 + 36 {
                                    let w = read_u16_be(payload, 8 + 32).map(u32::from);
                                    let h = read_u16_be(payload, 8 + 34).map(u32::from);
                                    if matches!((w, h), (Some(wv), Some(hv)) if wv > 0 && hv > 0) {
                                        meta.video_width = w;
                                        meta.video_height = h;
                                    }
                                }
                            } else if is_audio {
                                if meta.audio_codec.is_none() {
                                    meta.audio_codec = Some(friendly.clone());
                                }
                                if let Some(tr) = cur_trak.as_mut() {
                                    tr.is_audio = true;
                                    tr.codec = Some(friendly);
                                }
                            } else if is_sub {
                                if let Some(tr) = cur_trak.as_mut() {
                                    tr.is_subtitle = true;
                                    tr.codec = Some(friendly);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }

        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let arr: [u8; 4] = data.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn parse_avi(data: &[u8]) -> ContainerMetadata {
    let mut meta = ContainerMetadata {
        container_format: Some("AVI".to_string()),
        ..ContainerMetadata::default()
    };
    if let Some(pos) = find_subslice(data, b"avih") {
        let base = pos + 8;
        if let (Some(us_per_frame), Some(total_frames), Some(w), Some(h)) = (
            read_u32_le(data, base),
            read_u32_le(data, base + 16),
            read_u32_le(data, base + 32),
            read_u32_le(data, base + 36),
        ) {
            if us_per_frame > 0 && total_frames > 0 {
                meta.duration_seconds =
                    Some((f64::from(us_per_frame) * f64::from(total_frames)) / 1_000_000.0);
            }
            if w > 0 && h > 0 {
                meta.video_width = Some(w);
                meta.video_height = Some(h);
            }
        }
    }
    meta
}

fn parse_wav(data: &[u8]) -> ContainerMetadata {
    let mut meta = ContainerMetadata {
        container_format: Some("WAV".to_string()),
        audio_codec: Some("PCM".to_string()),
        audio_tracks: vec!["[und] PCM".to_string()],
        ..ContainerMetadata::default()
    };
    if let Some(fmt_pos) = find_subslice(data, b"fmt ") {
        if let Some(byte_rate) = read_u32_le(data, fmt_pos + 16) {
            if byte_rate > 0 {
                if let Some(data_pos) = find_subslice(data, b"data") {
                    if let Some(data_size) = read_u32_le(data, data_pos + 4) {
                        meta.duration_seconds = Some(f64::from(data_size) / f64::from(byte_rate));
                    }
                }
            }
        }
    }
    meta
}

fn parse_flac(data: &[u8]) -> ContainerMetadata {
    let mut meta = ContainerMetadata {
        container_format: Some("FLAC".to_string()),
        audio_codec: Some("FLAC".to_string()),
        audio_tracks: vec!["[und] FLAC".to_string()],
        ..ContainerMetadata::default()
    };
    if data.len() >= 26 && (data[4] & 0x7F) == 0 {
        let sr =
            (u32::from(data[18]) << 12) | (u32::from(data[19]) << 4) | (u32::from(data[20]) >> 4);
        let total_samples = (u64::from(data[21] & 0x0F) << 32)
            | (u64::from(data[22]) << 24)
            | (u64::from(data[23]) << 16)
            | (u64::from(data[24]) << 8)
            | u64::from(data[25]);
        if sr > 0 && total_samples > 0 {
            meta.duration_seconds = Some((total_samples as f64) / f64::from(sr));
        }
    }
    meta
}
