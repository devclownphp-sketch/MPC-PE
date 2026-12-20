#![forbid(unsafe_code)]

use pe_types::HdrMetadataKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteAction {
    pub id: String,
    pub category: String,
    pub label: String,
    pub shortcut: String,
    pub keywords: String,
}

impl PaletteAction {
    fn new(id: &str, category: &str, label: &str, shortcut: &str, keywords: &str) -> Self {
        Self {
            id: id.to_string(),
            category: category.to_string(),
            label: label.to_string(),
            shortcut: shortcut.to_string(),
            keywords: keywords.to_string(),
        }
    }
}

pub fn default_palette_actions() -> Vec<PaletteAction> {
    vec![
        PaletteAction::new(
            "file.open",
            "Media",
            "Open Media/Stream",
            "Ctrl+O",
            "file url network play load browse",
        ),
        PaletteAction::new(
            "file.open_local",
            "Media",
            "Open Local File...",
            "Ctrl+Shift+O",
            "open file local video movie mkv mp4 browse disk",
        ),
        PaletteAction::new(
            "app.options",
            "Settings",
            "Options",
            "O",
            "preferences config settings dialog",
        ),
        PaletteAction::new(
            "queue.next",
            "Playlist",
            "Next Queue Video",
            "Ctrl+Shift+N",
            "skip playlist advance item next",
        ),
        PaletteAction::new(
            "view.stats",
            "View",
            "Toggle Stats",
            "Shift+I",
            "osd overlay hud bitrate fps buffer metrics info",
        ),
        PaletteAction::new(
            "theme.pink_dark",
            "Theme",
            "Theme: Pink Black (Pink Dark)",
            "",
            "appearance color dark pink black edition skin",
        ),
        PaletteAction::new(
            "theme.default_black",
            "Theme",
            "Theme: Black Classic",
            "",
            "appearance color dark black classic default skin",
        ),
        PaletteAction::new(
            "theme.white_classic",
            "Theme",
            "Theme: White Classic",
            "",
            "appearance color light white classic bright skin",
        ),
        PaletteAction::new(
            "theme.pink_light",
            "Theme",
            "Theme: Pink White (Pink Light)",
            "",
            "appearance color light pink white bright gradient skin",
        ),
        PaletteAction::new(
            "audio.night_mode",
            "Audio",
            "Audio Night Mode",
            "",
            "sound dynamic range compression normalize quiet late",
        ),
        PaletteAction::new(
            "audio.flat",
            "Audio",
            "Audio Flat",
            "",
            "sound equalizer eq reset neutral default",
        ),
        PaletteAction::new(
            "audio.bass_boost",
            "Audio",
            "Audio Bass Boost",
            "",
            "sound equalizer eq low frequency subwoofer punch",
        ),
        PaletteAction::new(
            "audio.cinema",
            "Audio",
            "Audio Cinema EQ",
            "",
            "sound equalizer eq movie theater surround cinema",
        ),
        PaletteAction::new(
            "audio.vocal_clarity",
            "Audio",
            "Audio Vocal Clarity EQ",
            "",
            "sound equalizer eq speech voice dialogue clear",
        ),
        PaletteAction::new(
            "audio.loudness_toggle",
            "Audio",
            "Toggle EBU R128 Loudness Leveler",
            "",
            "sound loudness normalize lufs leveler r128 auto volume",
        ),
        PaletteAction::new(
            "playback.skip_intro",
            "Playback",
            "Skip Intro/Chapter",
            "",
            "jump opening op chapter next segment",
        ),
        PaletteAction::new(
            "shader.anime_crisp",
            "Shaders",
            "Shader Preset Anime Crisp",
            "",
            "video filter sharpen upscale line art animation",
        ),
        PaletteAction::new(
            "shader.deband",
            "Shaders",
            "Shader Preset Deband",
            "",
            "video filter smoothing gradient banding cleanup",
        ),
        PaletteAction::new(
            "shader.cinema_sharpen",
            "Shaders",
            "Shader Preset Cinema Sharpen",
            "",
            "video filter sharpen cinema film crisp detail",
        ),
        PaletteAction::new(
            "shader.off",
            "Shaders",
            "Shader Preset Off",
            "",
            "video filter disable none reset bypass",
        ),
        PaletteAction::new(
            "stream.quality_auto",
            "Stream",
            "Stream Quality: Auto (ABR)",
            "",
            "hls dash quality resolution adaptive bitrate auto switch",
        ),
        PaletteAction::new(
            "stream.quality_2160",
            "Stream",
            "Stream Quality: 4K (2160p)",
            "",
            "hls dash quality resolution 4k uhd 2160p switch",
        ),
        PaletteAction::new(
            "stream.quality_1080",
            "Stream",
            "Stream Quality: 1080p Full HD",
            "",
            "hls dash quality resolution 1080p fhd hd switch",
        ),
        PaletteAction::new(
            "stream.quality_720",
            "Stream",
            "Stream Quality: 720p HD",
            "",
            "hls dash quality resolution 720p hd switch",
        ),
        PaletteAction::new(
            "stream.quality_480",
            "Stream",
            "Stream Quality: 480p SD",
            "",
            "hls dash quality resolution 480p sd data saver switch",
        ),
        PaletteAction::new(
            "stream.quality_audio",
            "Stream",
            "Stream Quality: Audio Only",
            "",
            "hls dash quality audio only podcast music low bandwidth",
        ),
        PaletteAction::new(
            "clip.export_ab",
            "Tools",
            "Export Lossless A-B Clip",
            "",
            "clip cut trim extract ffmpeg lossless segment ab repeat",
        ),
        PaletteAction::new(
            "sub.clean_sdh",
            "Subtitles",
            "Subtitles: Clean [SDH] Tags",
            "",
            "subtitle clean strip sdh brackets hearing impaired srt",
        ),
        PaletteAction::new(
            "sub.resync_25_to_23976",
            "Subtitles",
            "Subtitles: Resync 25 -> 23.976 fps",
            "",
            "subtitle resync pal ntsc 25 23.976 fps timing sync srt",
        ),
        PaletteAction::new(
            "sub.resync_23976_to_25",
            "Subtitles",
            "Subtitles: Resync 23.976 -> 25 fps",
            "",
            "subtitle resync ntsc pal 23.976 25 fps timing sync srt",
        ),
        PaletteAction::new(
            "playlist.sort_series",
            "Playlist",
            "Sort Playlist Episodes (S01E01 -> S01E10)",
            "",
            "playlist sort natural episode series season order anime",
        ),
        PaletteAction::new(
            "playlist.import_sort",
            "Playlist",
            "Import & Natural-Sort M3U / PLS / XSPF Playlist...",
            "",
            "playlist import m3u m3u8 pls xspf load sort episode natural",
        ),
        PaletteAction::new(
            "ipc.toggle",
            "Tools",
            "Toggle Loopback JSON-RPC Server",
            "",
            "ipc rpc json api loopback stream deck automation remote",
        ),
        PaletteAction::new(
            "audio.pitch_speed_100",
            "Audio",
            "Pitch-Locked Speed: 1.00x (Normal)",
            "",
            "speed rate pitch wsola scaletempo normal reset",
        ),
        PaletteAction::new(
            "audio.pitch_speed_125",
            "Audio",
            "Pitch-Locked Speed: 1.25x",
            "",
            "speed rate pitch wsola scaletempo fast lecture",
        ),
        PaletteAction::new(
            "audio.pitch_speed_150",
            "Audio",
            "Pitch-Locked Speed: 1.50x",
            "",
            "speed rate pitch wsola scaletempo fast lecture",
        ),
        PaletteAction::new(
            "audio.pitch_speed_200",
            "Audio",
            "Pitch-Locked Speed: 2.00x",
            "",
            "speed rate pitch wsola scaletempo fast double",
        ),
        PaletteAction::new(
            "sub.hdr_nits_200",
            "Subtitles",
            "HDR Subtitle Brightness Cap: 200 nits",
            "",
            "hdr subtitle brightness nits dim cap white glare",
        ),
        PaletteAction::new(
            "sub.hdr_nits_off",
            "Subtitles",
            "HDR Subtitle Brightness Cap: Off (Full White)",
            "",
            "hdr subtitle brightness nits full off reset",
        ),
        PaletteAction::new(
            "view.gpu_probe",
            "View",
            "Show GPU Hardware Decoder Capability Report",
            "",
            "gpu dxva d3d11 nvdec vcn qsv codec probe hevc av1",
        ),
        PaletteAction::new(
            "library.restore_watch_later",
            "Library",
            "Restore Saved Watch-Later State",
            "",
            "watch later resume tracks delay eq local file",
        ),
        PaletteAction::new(
            "library.bookmark_scene",
            "Library",
            "Bookmark Scene",
            "",
            "save timestamp marker position favorite moment",
        ),
        PaletteAction::new(
            "view.fullscreen",
            "View",
            "Toggle Fullscreen",
            "Alt+Enter",
            "window maximize expand screen cinema",
        ),
        PaletteAction::new(
            "app.check_updates",
            "App",
            "Check Updates",
            "",
            "upgrade release version download updater",
        ),
    ]
}

fn to_chars_lower(input: &str) -> Vec<char> {
    input.to_lowercase().chars().collect()
}

fn has_word_boundary_match(haystack: &[char], needle: &[char]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .enumerate()
        .any(|(idx, window)| window == needle && (idx == 0 || !haystack[idx - 1].is_alphanumeric()))
}

fn contains_subslice(haystack: &[char], needle: &[char]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn subsequence_score(token: &[char], field: &[char]) -> Option<u32> {
    if token.is_empty() || token.len() > field.len() {
        return None;
    }
    let mut ti = 0usize;
    let mut score = 0u32;
    let mut prev_match: Option<usize> = None;
    let mut first_match: Option<usize> = None;

    for (fi, &fc) in field.iter().enumerate() {
        if fc == token[ti] {
            if first_match.is_none() {
                first_match = Some(fi);
            }
            if let Some(prev) = prev_match {
                if fi == prev + 1 {
                    score = score.saturating_add(8);
                } else {
                    let gap = fi.saturating_sub(prev + 1);
                    let penalty = u32::try_from(gap).unwrap_or(u32::MAX).min(6);
                    score = score.saturating_add(6u32.saturating_sub(penalty));
                }
            } else {
                score = score.saturating_add(4);
            }
            if fi == 0 || !field[fi - 1].is_alphanumeric() {
                score = score.saturating_add(6);
            }
            prev_match = Some(fi);
            ti += 1;
            if ti == token.len() {
                break;
            }
        }
    }

    if ti != token.len() {
        return None;
    }

    let start_penalty = first_match
        .and_then(|idx| u32::try_from(idx).ok())
        .unwrap_or(10)
        .min(10);
    let bounded = 10u32
        .saturating_add(score)
        .saturating_sub(start_penalty)
        .min(39);
    Some(bounded)
}

fn score_token_in_field(token: &[char], field: &[char], field_weight: u32) -> Option<u32> {
    if field == token {
        return Some(100u32.saturating_add(field_weight));
    }
    if field.starts_with(token) {
        return Some(80u32.saturating_add(field_weight));
    }
    if has_word_boundary_match(field, token) {
        return Some(65u32.saturating_add(field_weight));
    }
    if contains_subslice(field, token) {
        return Some(50u32.saturating_add(field_weight));
    }
    subsequence_score(token, field).map(|s| s.saturating_add(field_weight / 2))
}

fn score_action(action: &PaletteAction, tokens: &[Vec<char>], full_query: &[char]) -> Option<u32> {
    let label = to_chars_lower(&action.label);
    let id = to_chars_lower(&action.id);
    let keywords = to_chars_lower(&action.keywords);
    let category = to_chars_lower(&action.category);
    let shortcut = to_chars_lower(&action.shortcut);

    let mut total = 0u32;
    for token in tokens {
        let best = [
            score_token_in_field(token, &label, 40),
            score_token_in_field(token, &id, 30),
            score_token_in_field(token, &keywords, 25),
            score_token_in_field(token, &category, 20),
            score_token_in_field(token, &shortcut, 15),
        ]
        .into_iter()
        .flatten()
        .max()?;
        total = total.saturating_add(best);
    }

    if tokens.len() > 1 && contains_subslice(&label, full_query) {
        total = total.saturating_add(40);
    }

    Some(total)
}

pub fn fuzzy_filter_actions(
    actions: &[PaletteAction],
    query: &str,
    max_results: usize,
) -> Vec<(PaletteAction, u32)> {
    if max_results == 0 || actions.is_empty() {
        return Vec::new();
    }

    let trimmed = query.trim();
    if trimmed.is_empty() {
        return actions
            .iter()
            .take(max_results)
            .cloned()
            .map(|action| (action, 0))
            .collect();
    }

    let tokens: Vec<Vec<char>> = trimmed.split_whitespace().map(to_chars_lower).collect();
    if tokens.is_empty() {
        return actions
            .iter()
            .take(max_results)
            .cloned()
            .map(|action| (action, 0))
            .collect();
    }

    let normalized_query = trimmed.split_whitespace().collect::<Vec<&str>>().join(" ");
    let full_query = to_chars_lower(&normalized_query);

    let mut scored: Vec<(usize, PaletteAction, u32)> = actions
        .iter()
        .enumerate()
        .filter_map(|(idx, action)| {
            score_action(action, &tokens, &full_query).map(|score| (idx, action.clone(), score))
        })
        .collect();

    scored.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    scored.truncate(max_results);
    scored
        .into_iter()
        .map(|(_, action, score)| (action, score))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveStatsSnapshot {
    pub title: String,
    pub container: String,
    pub video_codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub dropped_frames: u64,
    pub hdr_kind: HdrMetadataKind,
    pub audio_codec: String,
    pub audio_channels: u16,
    pub bitrate_mbps: f64,
    pub dl_mbps: f64,
    pub ping_ms: u64,
    pub ahead_mb: f64,
    pub buf_mb: f64,
    pub theme_name: String,
    pub decoder_backend: String,
    pub decoder_reason: String,
    pub renderer_name: String,
    pub color_output_path: String,
    pub dv_note: String,
    pub display_hz: f64,
    pub subtitle_nits_cap: u32,
    pub pitch_speed_rate: f64,
}

impl Default for LiveStatsSnapshot {
    fn default() -> Self {
        Self {
            title: String::new(),
            container: String::new(),
            video_codec: String::new(),
            width: 0,
            height: 0,
            fps: 0.0,
            dropped_frames: 0,
            hdr_kind: HdrMetadataKind::Sdr,
            audio_codec: String::new(),
            audio_channels: 0,
            bitrate_mbps: 0.0,
            dl_mbps: 0.0,
            ping_ms: 0,
            ahead_mb: 0.0,
            buf_mb: 0.0,
            theme_name: String::new(),
            decoder_backend: String::new(),
            decoder_reason: String::new(),
            renderer_name: String::new(),
            color_output_path: String::new(),
            dv_note: String::new(),
            display_hz: 0.0,
            subtitle_nits_cap: 0,
            pitch_speed_rate: 1.0,
        }
    }
}

fn sanitize_overlay_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '\n' | '\r' | '\t') {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "-".to_string()
    } else {
        trimmed.to_string()
    }
}

fn safe_non_negative(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        0.0
    }
}

fn format_hdr_kind(kind: HdrMetadataKind) -> &'static str {
    match kind {
        HdrMetadataKind::Sdr => "SDR",
        HdrMetadataKind::Hdr10 => "HDR10",
        HdrMetadataKind::Hdr10Plus => "HDR10+",
        HdrMetadataKind::Hlg => "HLG",
        HdrMetadataKind::DolbyVision => "Dolby Vision",
    }
}

fn format_audio_channels(channels: u16) -> String {
    match channels {
        0 => "-".to_string(),
        1 => "1.0 (Mono)".to_string(),
        2 => "2.0 (Stereo)".to_string(),
        6 => "5.1".to_string(),
        8 => "7.1".to_string(),
        n => format!("{n}ch"),
    }
}

pub fn format_stats_overlay(stats: &LiveStatsSnapshot) -> String {
    format_stats_overlay_page(1, stats)
}

pub fn format_stats_overlay_page(page: u32, stats: &LiveStatsSnapshot) -> String {
    let title = sanitize_overlay_text(&stats.title);
    let container = sanitize_overlay_text(&stats.container);
    let video_codec = sanitize_overlay_text(&stats.video_codec);
    let audio_codec = sanitize_overlay_text(&stats.audio_codec);
    let theme_name = sanitize_overlay_text(&stats.theme_name);
    let decoder_backend = sanitize_overlay_text(&stats.decoder_backend);
    let decoder_reason = sanitize_overlay_text(&stats.decoder_reason);
    let renderer_name = sanitize_overlay_text(&stats.renderer_name);
    let color_path = sanitize_overlay_text(&stats.color_output_path);
    let dv_note = sanitize_overlay_text(&stats.dv_note);
    let channels = format_audio_channels(stats.audio_channels);
    let hdr = format_hdr_kind(stats.hdr_kind);
    let fps = safe_non_negative(stats.fps);
    let display_hz = safe_non_negative(stats.display_hz);
    let bitrate = safe_non_negative(stats.bitrate_mbps);
    let dl = safe_non_negative(stats.dl_mbps);
    let ahead = safe_non_negative(stats.ahead_mb);
    let buf = safe_non_negative(stats.buf_mb);
    let speed = if stats.pitch_speed_rate.is_finite() && stats.pitch_speed_rate > 0.0 {
        stats.pitch_speed_rate
    } else {
        1.0
    };
    let sub_cap = if stats.subtitle_nits_cap == 0 {
        "Off".to_string()
    } else {
        format!("{} nits", stats.subtitle_nits_cap)
    };

    match page {
        2 => {
            let est_secs = if bitrate > 0.05 && ahead > 0.0 {
                format!("{:.1}s (estimated)", (ahead * 8.0) / bitrate)
            } else {
                "-".to_string()
            };
            format!(
                "MPC-PE Diagnostics [Page 2/3: Network & Buffer] (Shift+I)\n\
                 Title     : {title}\n\
                 Download  : {dl:.2} Mbps (measured) | Ping: {} ms (measured)\n\
                 Avg Rate  : {bitrate:.2} Mbps (estimated from size/duration)\n\
                 Forward   : {ahead:.2} MB | Horizon: {est_secs}\n\
                 RAM Cache : {buf:.2} MB total buffered (measured)\n\
                 Audio DSP : Pitch-Speed {speed:.2}x | Sub Nit-Cap: {sub_cap}\n\
                 Theme     : {theme_name}",
                stats.ping_ms
            )
        }
        3 => {
            format!(
                "MPC-PE Diagnostics [Page 3/3: Decoder, HDR & Color Truth] (Shift+I)\n\
                 Title     : {title}\n\
                 Container : {container} | Video: {video_codec} ({}x{})\n\
                 Decoder   : {decoder_backend}\n\
                 Decision  : {decoder_reason}\n\
                 Renderer  : {renderer_name} | Display: {display_hz:.2} Hz\n\
                 Color     : {hdr} -> {color_path}\n\
                 DV / Note : {dv_note}",
                stats.width, stats.height
            )
        }
        _ => {
            format!(
                "MPC-PE Live Stats [Page 1/3] (Shift+I)\n\
                 Title     : {title}\n\
                 Container : {container} | Renderer: {renderer_name}\n\
                 Video     : {video_codec} | {}x{} @ {fps:.2} fps | {hdr} | Dropped: {}\n\
                 Audio     : {audio_codec} | {channels} | Speed: {speed:.2}x\n\
                 Rate      : {bitrate:.2} Mbps avg | DL: {dl:.2} Mbps | Ping: {} ms\n\
                 Buffer    : Ahead {ahead:.2} MB | Total {buf:.2} MB\n\
                 Theme     : {theme_name} | Decoder: {decoder_backend}",
                stats.width, stats.height, stats.dropped_frames, stats.ping_ms
            )
        }
    }
}
