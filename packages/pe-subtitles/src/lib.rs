#![forbid(unsafe_code)]

pub mod ass;
pub mod cleaner;
pub mod cue;
pub mod encoding;
pub mod srt;
pub mod webvtt;

pub use cleaner::{
    clean_track_sdh, export_srt, rescale_track_fps, shift_track_ms, strip_sdh_annotations,
};
pub use cue::{SubtitleCue, SubtitleFormat, SubtitleTrack, strip_markup_tags};
pub use encoding::{decode_subtitle_bytes, normalize_newlines};

pub const MAX_SUBTITLE_INPUT_BYTES: usize = 32 * 1024 * 1024;

pub fn auto_parse_text(raw: &str) -> SubtitleTrack {
    if raw.len() > MAX_SUBTITLE_INPUT_BYTES {
        return SubtitleTrack::new(SubtitleFormat::Srt, Vec::new());
    }
    let normalized = normalize_newlines(raw);
    let trimmed = normalized.trim_start();
    if trimmed.starts_with("WEBVTT") {
        webvtt::parse_webvtt(&normalized)
    } else if trimmed.contains("[Script Info]")
        || trimmed.contains("[Events]")
        || trimmed.contains("[V4+ Styles]")
        || trimmed.contains("[V4 Styles]")
    {
        ass::parse_ass(&normalized)
    } else {
        srt::parse_srt(&normalized)
    }
}

pub fn auto_parse_bytes(bytes: &[u8]) -> SubtitleTrack {
    if bytes.len() > MAX_SUBTITLE_INPUT_BYTES {
        return SubtitleTrack::new(SubtitleFormat::Srt, Vec::new());
    }
    let decoded = decode_subtitle_bytes(bytes);
    auto_parse_text(&decoded)
}
