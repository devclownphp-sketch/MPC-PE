#![allow(clippy::missing_safety_doc)]

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr;
use std::slice;

use pe_archive::inspect_archive;
use pe_audiotools::{
    ClockSyncResampler, DitherInt16, EQ_BAND_COUNT, EqPreset, LoudnessNormalizer, MixerOptions,
    NightModeCompressor, ReplayGainMetadata, ReplayGainMode, SampleFormat, TenBandEq,
    WsolaTimeStretcher, apply_linear_gain_f32, build_mix_matrix, compute_linear_gain,
};
use pe_chapters::{ChapterCategory, ChapterTimeline, SkipPolicy, classify_chapter_title};
use pe_clipper::{ClipRequest, build_lossless_clip_plan};
use pe_codec_probe::{GpuDecodeCapabilities, VideoStreamProfile, select_decoder};
use pe_color::{ColorPipelineInput, hdr_subtitle_brightness_byte, inspect_color_pipeline};
use pe_demux_avi::detect_container;
use pe_demux_mkv::parse_mkv_slice;
use pe_demux_mp4::parse_mp4_slice;
use pe_demux_mpeg::detect_packet_layout;
use pe_ipc::{IpcAuthToken, parse_and_auth_request};
use pe_library::{PeLibrary, WatchLaterState};
use pe_network::{classify_network_url, smb_url_to_unc};
use pe_palette::{
    LiveStatsSnapshot, default_palette_actions, format_stats_overlay, format_stats_overlay_page,
    fuzzy_filter_actions,
};
use pe_playlist::{export_m3u, parse_m3u, parse_pls, parse_xspf, sort_series_items};
use pe_profiles::{
    MediaProfileContext, ShaderPreset, TrackCandidate, TrackPreferenceRules,
    evaluate_default_profile, select_best_tracks,
};
use pe_search::search_options;
use pe_shm_bridge::run_synthetic_shm_benchmark;
use pe_subtitles::{
    SubtitleTrack, auto_parse_bytes, clean_track_sdh, export_srt, rescale_track_fps,
    strip_sdh_annotations,
};
use pe_theme::{ThemeId, palette_for, theme_color_slot_bgr};
use pe_types::{
    CURRENT_VERSION, HdrMetadataKind, MediaContainer, PINK_ACCENT_RGB, PRODUCT_FULL_NAME,
    ReferenceTime, avg_bitrate_mbps,
};
use pe_ui_nav::{
    ControlKind, NavKey, NavZone, format_search_card, range_preset, route_options_key,
};
use serde::{Deserialize, Serialize};

const VERSION_C: &[u8] = concat!("1.9.3.1.2", "\0").as_bytes();
const PRODUCT_C: &[u8] = concat!("MPC-PE (Pink Edition)", "\0").as_bytes();
const MAX_FFI_DITHER_CHANNELS: usize = 32;
const MAX_FFI_DITHER_SAMPLES: usize = 16 * 1024 * 1024;
const MAX_FFI_TEXT_BYTES: usize = 4 * 1024 * 1024;
const MAX_FFI_KEYFRAMES: usize = 250_000;

pub struct PeSubtitleHandle {
    track: SubtitleTrack,
}

pub struct PeDitherHandle {
    dither: DitherInt16,
    channels: usize,
}

pub struct PeAudioDspHandle {
    eq: TenBandEq,
    night: NightModeCompressor,
    loudness: LoudnessNormalizer,
    wsola: WsolaTimeStretcher,
    resampler: ClockSyncResampler,
    replaygain_linear: f32,
    channels: usize,
    eq_active: bool,
    night_active: bool,
    loudness_active: bool,
}

pub struct PeLibraryHandle {
    library: PeLibrary,
}

fn read_c_str_bounded<'a>(ptr: *const c_char, max_bytes: usize) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    let cstr = unsafe { CStr::from_ptr(ptr) };
    let bytes = cstr.to_bytes();
    if bytes.len() > max_bytes {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

fn write_utf8_buf(text: &str, buf: *mut c_char, cap: usize) -> usize {
    let raw = text.as_bytes();
    if !buf.is_null() && cap > 0 {
        let mut copy_len = raw.len().min(cap - 1);
        while copy_len > 0 && copy_len < raw.len() && (raw[copy_len] & 0xC0) == 0x80 {
            copy_len -= 1;
        }
        unsafe {
            if copy_len > 0 {
                ptr::copy_nonoverlapping(raw.as_ptr(), buf as *mut u8, copy_len);
            }
            *buf.add(copy_len) = 0;
        }
    }
    raw.len()
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_version_utf8() -> *const c_char {
    debug_assert_eq!(CURRENT_VERSION, "1.9.3.1.2");
    VERSION_C.as_ptr() as *const c_char
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_detect_container_id(data: *const u8, len: usize) -> i32 {
    if data.is_null() || len < 4 {
        return 0;
    }
    let bounded = len.min(64 * 1024);
    catch_unwind(AssertUnwindSafe(|| {
        let slice = unsafe { slice::from_raw_parts(data, bounded) };
        let c = match detect_container(slice) {
            MediaContainer::Unknown => {
                if let Some(m) = parse_mkv_slice(slice) {
                    m.container
                } else if let Some(m) = parse_mp4_slice(slice) {
                    m.container
                } else if detect_packet_layout(slice).is_some() {
                    MediaContainer::MpegTs
                } else {
                    MediaContainer::Unknown
                }
            }
            other => other,
        };
        match c {
            MediaContainer::Unknown => 0,
            MediaContainer::Matroska => 1,
            MediaContainer::WebM => 2,
            MediaContainer::Mp4 => 3,
            MediaContainer::Mov => 4,
            MediaContainer::Avi => 5,
            MediaContainer::MpegTs => 6,
            MediaContainer::MpegPs => 7,
            MediaContainer::Flv => 8,
            MediaContainer::Ogg => 9,
            MediaContainer::Wav => 10,
            MediaContainer::Flac => 11,
            MediaContainer::Hls => 12,
            MediaContainer::Dash => 13,
        }
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_product_name_utf8() -> *const c_char {
    debug_assert_eq!(PRODUCT_FULL_NAME, "MPC-PE (Pink Edition)");
    PRODUCT_C.as_ptr() as *const c_char
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_pink_accent_rgb() -> u32 {
    let (r, g, b) = PINK_ACCENT_RGB;
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_parse_timestamp_ticks(utf8: *const c_char, out_ticks: *mut i64) -> i32 {
    if utf8.is_null() || out_ticks.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(s) = unsafe { CStr::from_ptr(utf8) }.to_str() else {
            return 0;
        };
        let Some(rt) = ReferenceTime::parse_timestamp(s) else {
            return 0;
        };
        unsafe {
            *out_ticks = rt.ticks();
        }
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_avg_bitrate_mbps(
    size_bytes: u64,
    duration_secs: f64,
    out_mbps: *mut f64,
) -> i32 {
    if out_mbps.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(val) = avg_bitrate_mbps(size_bytes, duration_secs) else {
            return 0;
        };
        unsafe {
            *out_mbps = val;
        }
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_open_bytes(data: *const u8, len: usize) -> *mut PeSubtitleHandle {
    if data.is_null() || len == 0 || len > 32 * 1024 * 1024 {
        return ptr::null_mut();
    }
    catch_unwind(AssertUnwindSafe(|| {
        let bytes = unsafe { slice::from_raw_parts(data, len) };
        let track = auto_parse_bytes(bytes);
        Box::into_raw(Box::new(PeSubtitleHandle { track }))
    }))
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_cue_count(handle: *const PeSubtitleHandle) -> usize {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &*handle };
        h.track.len()
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_active_text_at(
    handle: *const PeSubtitleHandle,
    ticks: i64,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &*handle };
        let active = h.track.active_cues_at(ReferenceTime::from_ticks(ticks));
        if active.is_empty() {
            if !buf.is_null() && cap > 0 {
                unsafe {
                    *buf = 0;
                }
            }
            return 0;
        }
        let mut joined = String::new();
        for (i, cue) in active.iter().enumerate() {
            if i > 0 {
                joined.push('\n');
            }
            joined.push_str(&cue.text);
        }
        write_utf8_buf(&joined, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_shift_ms(handle: *mut PeSubtitleHandle, delta_ms: i64) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        h.track.shift_all_ms(delta_ms);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_clean_sdh_utf8(
    raw_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(raw_utf8, MAX_FFI_TEXT_BYTES) else {
            return 0;
        };
        let cleaned = strip_sdh_annotations(raw);
        write_utf8_buf(&cleaned, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_clean_file_srt(
    in_path_utf8: *const c_char,
    out_path_utf8: *const c_char,
    strip_sdh: i32,
    src_fps: f64,
    dst_fps: f64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(in_str) = read_c_str_bounded(in_path_utf8, 4096) else {
            return 0;
        };
        let Some(out_str) = read_c_str_bounded(out_path_utf8, 4096) else {
            return 0;
        };
        let in_path = Path::new(in_str);
        let out_path = Path::new(out_str);
        if let Ok(meta) = std::fs::symlink_metadata(out_path)
            && meta.file_type().is_symlink()
        {
            return 0;
        }
        let Ok(raw_bytes) = std::fs::read(in_path) else {
            return 0;
        };
        if raw_bytes.len() > 16 * 1024 * 1024 {
            return 0;
        }
        let mut track = auto_parse_bytes(&raw_bytes);
        if track.is_empty() {
            return 0;
        }
        if strip_sdh != 0 {
            track = clean_track_sdh(&track);
        }
        if src_fps.is_finite()
            && dst_fps.is_finite()
            && src_fps > 0.0
            && dst_fps > 0.0
            && (src_fps - dst_fps).abs() > 1e-6
        {
            let Ok(rescaled) = rescale_track_fps(&track, src_fps, dst_fps) else {
                return 0;
            };
            track = rescaled;
        }
        let srt = export_srt(&track);
        let tmp_name = format!(
            "{}.pe_tmp_{}",
            out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("sub.srt"),
            std::process::id()
        );
        let tmp_path = out_path.with_file_name(tmp_name);
        if let Ok(meta) = std::fs::symlink_metadata(&tmp_path)
            && meta.file_type().is_symlink()
        {
            return 0;
        }
        if std::fs::write(&tmp_path, srt.as_bytes()).is_err() {
            let _ = std::fs::remove_file(&tmp_path);
            return 0;
        }
        if std::fs::rename(&tmp_path, out_path).is_err() {
            let _ = std::fs::remove_file(&tmp_path);
            return 0;
        }
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_sub_free(handle: *mut PeSubtitleHandle) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(unsafe { Box::from_raw(handle) });
    }));
}

fn format_from_id(id: i32) -> SampleFormat {
    match id {
        0 => SampleFormat::U8,
        1 => SampleFormat::S16,
        2 => SampleFormat::S32,
        3 => SampleFormat::Flt,
        4 => SampleFormat::Dbl,
        13 => SampleFormat::S24,
        _ => SampleFormat::None,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_audio_dither_new() -> *mut PeDitherHandle {
    catch_unwind(|| {
        Box::into_raw(Box::new(PeDitherHandle {
            dither: DitherInt16::new(),
            channels: 0,
        }))
    })
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dither_config(
    handle: *mut PeDitherHandle,
    sample_format_id: i32,
    channels: usize,
) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let clamped = channels.min(MAX_FFI_DITHER_CHANNELS);
        h.channels = clamped;
        h.dither
            .update_input(format_from_id(sample_format_id), clamped);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dither_process_f32(
    handle: *mut PeDitherHandle,
    src: *const f32,
    dst: *mut i16,
    frames: usize,
) -> usize {
    if handle.is_null() || src.is_null() || dst.is_null() || frames == 0 {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let Some(total) = frames.checked_mul(h.channels) else {
            return 0;
        };
        if total == 0 || total > MAX_FFI_DITHER_SAMPLES {
            return 0;
        }
        let src_slice = unsafe { slice::from_raw_parts(src, total) };
        let dst_slice = unsafe { slice::from_raw_parts_mut(dst, total) };
        h.dither.process_float(src_slice, dst_slice, frames)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dither_free(handle: *mut PeDitherHandle) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(unsafe { Box::from_raw(handle) });
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_eq_preset_gains(
    preset_id: i32,
    out_gains_db: *mut f32,
    out_cap: usize,
) -> usize {
    if out_gains_db.is_null() || out_cap < EQ_BAND_COUNT {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let preset = match preset_id {
            0 => EqPreset::Flat,
            1 => EqPreset::Cinema,
            2 => EqPreset::NightDialogue,
            3 => EqPreset::BassBoost,
            4 => EqPreset::VocalClarity,
            _ => return 0,
        };
        let gains = preset.gains_db();
        unsafe {
            ptr::copy_nonoverlapping(gains.as_ptr(), out_gains_db, EQ_BAND_COUNT);
        }
        EQ_BAND_COUNT
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_audio_dsp_new(sample_rate: u32, channels: usize) -> *mut PeAudioDspHandle {
    catch_unwind(|| {
        let eq = TenBandEq::new(sample_rate, channels);
        let mut night = NightModeCompressor::new(sample_rate, channels);
        night.set_enabled(false);
        let mut loudness = LoudnessNormalizer::new(sample_rate, channels);
        loudness.set_enabled(false);
        let clamped_channels = eq.channels();
        let wsola = WsolaTimeStretcher::new(sample_rate, clamped_channels);
        let resampler = ClockSyncResampler::new(clamped_channels);
        Box::into_raw(Box::new(PeAudioDspHandle {
            eq,
            night,
            loudness,
            wsola,
            resampler,
            replaygain_linear: 1.0,
            channels: clamped_channels,
            eq_active: false,
            night_active: false,
            loudness_active: false,
        }))
    })
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_set_eq_preset(
    handle: *mut PeAudioDspHandle,
    preset_id: i32,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let preset = match preset_id {
            0 => EqPreset::Flat,
            1 => EqPreset::Cinema,
            2 => EqPreset::NightDialogue,
            3 => EqPreset::BassBoost,
            4 => EqPreset::VocalClarity,
            _ => return 0,
        };
        h.eq.set_preset(preset);
        h.eq_active = preset_id != 0;
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_set_night_mode(handle: *mut PeAudioDspHandle, enabled: i32) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let on = enabled != 0;
        h.night.set_enabled(on);
        h.night_active = on;
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_set_loudness(handle: *mut PeAudioDspHandle, enabled: i32) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let on = enabled != 0;
        h.loudness.set_enabled(on);
        h.loudness_active = on;
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_reset(handle: *mut PeAudioDspHandle) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        h.eq.reset();
        h.night.reset();
        h.loudness.reset();
        h.wsola.reset();
        h.resampler.reset();
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_set_pitch_speed(
    handle: *mut PeAudioDspHandle,
    rate: f64,
    preserve_pitch: i32,
) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        h.wsola.set_rate(rate, preserve_pitch != 0);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_set_replaygain(
    handle: *mut PeAudioDspHandle,
    linear_gain: f32,
) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        h.replaygain_linear = if linear_gain.is_finite() && linear_gain > 0.0 {
            linear_gain.clamp(0.05, 8.0)
        } else {
            1.0
        };
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_set_clock_ratio(handle: *mut PeAudioDspHandle, ratio: f64) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        h.resampler.set_ratio(ratio);
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_audio_display_sync_ratio(video_fps: f64, display_hz: f64) -> f64 {
    catch_unwind(|| ClockSyncResampler::compute_display_sync_ratio(video_fps, display_hz))
        .unwrap_or(1.0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_process_f32(
    handle: *mut PeAudioDspHandle,
    samples_inout: *mut f32,
    frames: usize,
) -> usize {
    if handle.is_null() || samples_inout.is_null() || frames == 0 {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let rg_active = (h.replaygain_linear - 1.0).abs() >= 1e-4;
        let wsola_active = !h.wsola.is_bypass();
        if !h.eq_active && !h.night_active && !h.loudness_active && !rg_active && !wsola_active {
            return frames;
        }
        let Some(total) = frames.checked_mul(h.channels) else {
            return 0;
        };
        if total == 0 || total > MAX_FFI_DITHER_SAMPLES {
            return 0;
        }
        let buf = unsafe { slice::from_raw_parts_mut(samples_inout, total) };
        if rg_active {
            apply_linear_gain_f32(buf, h.replaygain_linear);
        }
        if h.eq_active {
            h.eq.process_interleaved(buf);
        }
        if h.night_active {
            h.night.process_interleaved(buf);
        }
        if h.loudness_active {
            h.loudness.process_interleaved(buf);
        }
        if wsola_active {
            h.wsola.process_in_place_resample_window(buf);
        }
        frames
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_dsp_free(handle: *mut PeAudioDspHandle) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(unsafe { Box::from_raw(handle) });
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_audio_build_mix_matrix(
    in_layout: u32,
    out_layout: u32,
    center_level: f64,
    surround_level: f64,
    lfe_level: f64,
    normalize_matrix: i32,
    out_coeffs: *mut f64,
    out_cap: usize,
    out_in_channels: *mut usize,
    out_out_channels: *mut usize,
) -> i32 {
    if !center_level.is_finite()
        || !surround_level.is_finite()
        || !lfe_level.is_finite()
        || center_level < 0.0
        || surround_level < 0.0
        || lfe_level < 0.0
    {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(m) = build_mix_matrix(
            in_layout,
            out_layout,
            MixerOptions {
                center_level,
                surround_level,
                lfe_level,
                normalize_matrix: normalize_matrix != 0,
                dummy_channels: false,
            },
        ) else {
            return 0;
        };
        if !out_in_channels.is_null() {
            unsafe {
                *out_in_channels = m.in_channels;
            }
        }
        if !out_out_channels.is_null() {
            unsafe {
                *out_out_channels = m.out_channels;
            }
        }
        if out_coeffs.is_null() || out_cap < m.coeffs.len() {
            return 0;
        }
        unsafe {
            ptr::copy_nonoverlapping(m.coeffs.as_ptr(), out_coeffs, m.coeffs.len());
        }
        1
    }))
    .unwrap_or(0)
}

#[derive(Serialize)]
struct SearchHitWire<'a> {
    id: &'a str,
    page_id: u32,
    page_name: &'a str,
    title: &'a str,
    description: &'a str,
    control_id: u32,
    score: u32,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_search_options_json(
    query_utf8: *const c_char,
    max_results: usize,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(query) = read_c_str_bounded(query_utf8, 4096) else {
            return 0;
        };
        let hits = search_options(query, max_results.clamp(1, 64));
        let wire: Vec<SearchHitWire<'_>> = hits
            .iter()
            .map(|h| SearchHitWire {
                id: h.entry.id,
                page_id: h.entry.page_id,
                page_name: h.entry.page_name,
                title: h.entry.title,
                description: h.entry.description,
                control_id: h.entry.control_id,
                score: h.score,
            })
            .collect();
        let Ok(json) = serde_json::to_string(&wire) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_search_options_best(
    query_utf8: *const c_char,
    out_page_id: *mut u32,
    title_buf: *mut c_char,
    title_cap: usize,
) -> i32 {
    if out_page_id.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(query) = read_c_str_bounded(query_utf8, 4096) else {
            return 0;
        };
        let hits = search_options(query, 1);
        let Some(first) = hits.first() else {
            return 0;
        };
        unsafe {
            *out_page_id = first.entry.page_id;
        }
        let label = format!("{} - {}", first.entry.page_name, first.entry.title);
        let _ = write_utf8_buf(&label, title_buf, title_cap);
        1
    }))
    .unwrap_or(0)
}

#[derive(Serialize)]
struct PaletteHitWire {
    id: String,
    category: String,
    label: String,
    shortcut: String,
    score: u32,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_palette_filter_json(
    query_utf8: *const c_char,
    max_results: usize,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(query) = read_c_str_bounded(query_utf8, 4096) else {
            return 0;
        };
        let actions = default_palette_actions();
        let hits = fuzzy_filter_actions(&actions, query, max_results.clamp(1, 64));
        let wire: Vec<PaletteHitWire> = hits
            .into_iter()
            .map(|(a, score)| PaletteHitWire {
                id: a.id,
                category: a.category,
                label: a.label,
                shortcut: a.shortcut,
                score,
            })
            .collect();
        let Ok(json) = serde_json::to_string(&wire) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StatsSnapshotInput {
    title: String,
    container: String,
    video_codec: String,
    width: u32,
    height: u32,
    fps: f64,
    dropped_frames: u64,
    hdr_kind: String,
    audio_codec: String,
    audio_channels: u16,
    bitrate_mbps: f64,
    dl_mbps: f64,
    ping_ms: u64,
    ahead_mb: f64,
    buf_mb: f64,
    theme_name: String,
    decoder_backend: String,
    decoder_reason: String,
    renderer_name: String,
    color_output_path: String,
    dv_note: String,
    display_hz: f64,
    subtitle_nits_cap: u32,
    pitch_speed_rate: f64,
}

fn parse_hdr_kind(raw: &str) -> HdrMetadataKind {
    match raw.trim().to_ascii_lowercase().as_str() {
        "hdr10" => HdrMetadataKind::Hdr10,
        "hdr10+" | "hdr10plus" => HdrMetadataKind::Hdr10Plus,
        "hlg" => HdrMetadataKind::Hlg,
        "dolbyvision" | "dolby vision" | "dv" => HdrMetadataKind::DolbyVision,
        _ => HdrMetadataKind::Sdr,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_palette_format_stats_json(
    snapshot_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(snapshot_json_utf8, 256 * 1024) else {
            return 0;
        };
        let Ok(input) = serde_json::from_str::<StatsSnapshotInput>(raw) else {
            return 0;
        };
        let snap = LiveStatsSnapshot {
            title: input.title,
            container: input.container,
            video_codec: input.video_codec,
            width: input.width,
            height: input.height,
            fps: input.fps,
            dropped_frames: input.dropped_frames,
            hdr_kind: parse_hdr_kind(&input.hdr_kind),
            audio_codec: input.audio_codec,
            audio_channels: input.audio_channels,
            bitrate_mbps: input.bitrate_mbps,
            dl_mbps: input.dl_mbps,
            ping_ms: input.ping_ms,
            ahead_mb: input.ahead_mb,
            buf_mb: input.buf_mb,
            theme_name: input.theme_name,
            decoder_backend: input.decoder_backend,
            decoder_reason: input.decoder_reason,
            renderer_name: input.renderer_name,
            color_output_path: input.color_output_path,
            dv_note: input.dv_note,
            display_hz: input.display_hz,
            subtitle_nits_cap: input.subtitle_nits_cap,
            pitch_speed_rate: input.pitch_speed_rate,
        };
        let formatted = format_stats_overlay(&snap);
        write_utf8_buf(&formatted, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_palette_format_stats_page_json(
    page_idx: u32,
    snapshot_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(snapshot_json_utf8, 256 * 1024) else {
            return 0;
        };
        let Ok(input) = serde_json::from_str::<StatsSnapshotInput>(raw) else {
            return 0;
        };
        let snap = LiveStatsSnapshot {
            title: input.title,
            container: input.container,
            video_codec: input.video_codec,
            width: input.width,
            height: input.height,
            fps: input.fps,
            dropped_frames: input.dropped_frames,
            hdr_kind: parse_hdr_kind(&input.hdr_kind),
            audio_codec: input.audio_codec,
            audio_channels: input.audio_channels,
            bitrate_mbps: input.bitrate_mbps,
            dl_mbps: input.dl_mbps,
            ping_ms: input.ping_ms,
            ahead_mb: input.ahead_mb,
            buf_mb: input.buf_mb,
            theme_name: input.theme_name,
            decoder_backend: input.decoder_backend,
            decoder_reason: input.decoder_reason,
            renderer_name: input.renderer_name,
            color_output_path: input.color_output_path,
            dv_note: input.dv_note,
            display_hz: input.display_hz,
            subtitle_nits_cap: input.subtitle_nits_cap,
            pitch_speed_rate: input.pitch_speed_rate,
        };
        let formatted = format_stats_overlay_page(page_idx, &snap);
        write_utf8_buf(&formatted, buf, cap)
    }))
    .unwrap_or(0)
}

#[derive(Serialize)]
struct ShaderPlanWire {
    preset_id: &'static str,
    display_name: String,
    description: String,
    is_active: bool,
    pre_resize_labels: Vec<String>,
    post_resize_labels: Vec<String>,
    d3d11_post_scale_labels: Vec<String>,
    pre_resize_ini: String,
    post_resize_ini: String,
    d3d11_post_scale_ini: String,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_profiles_shader_plan_json(
    preset_id_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(preset_raw) = read_c_str_bounded(preset_id_utf8, 128) else {
            return 0;
        };
        let Some(preset) = ShaderPreset::from_id(preset_raw) else {
            return 0;
        };
        let plan = preset.plan();
        let wire = ShaderPlanWire {
            preset_id: preset.id(),
            is_active: plan.is_active(),
            pre_resize_ini: plan.pre_resize_ini(),
            post_resize_ini: plan.post_resize_ini(),
            d3d11_post_scale_ini: plan.d3d11_post_scale_ini(),
            display_name: plan.display_name,
            description: plan.description,
            pre_resize_labels: plan.pre_resize_labels,
            post_resize_labels: plan.post_resize_labels,
            d3d11_post_scale_labels: plan.d3d11_post_scale_labels,
        };
        let Ok(json) = serde_json::to_string(&wire) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_profiles_evaluate_json(
    ctx_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(ctx_json_utf8, 256 * 1024) else {
            return 0;
        };
        let Ok(ctx) = serde_json::from_str::<MediaProfileContext>(raw) else {
            return 0;
        };
        let rec = evaluate_default_profile(&ctx);
        let Ok(json) = serde_json::to_string(&rec) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

fn chapter_category_id(cat: ChapterCategory) -> i32 {
    match cat {
        ChapterCategory::Content => 0,
        ChapterCategory::Opening => 1,
        ChapterCategory::Recap => 2,
        ChapterCategory::Ending => 3,
        ChapterCategory::Preview => 4,
        ChapterCategory::Credits => 5,
        ChapterCategory::Sponsor => 6,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_chapters_classify(
    title_utf8: *const c_char,
    start_secs: f64,
    duration_secs: f64,
    total_duration_secs: f64,
) -> i32 {
    if !start_secs.is_finite() || !duration_secs.is_finite() {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(title) = read_c_str_bounded(title_utf8, 4096) else {
            return -1;
        };
        let total = if total_duration_secs.is_finite() && total_duration_secs > 0.0 {
            Some(total_duration_secs)
        } else {
            None
        };
        chapter_category_id(classify_chapter_title(
            title,
            start_secs,
            duration_secs,
            total,
        ))
    }))
    .unwrap_or(-1)
}

#[derive(Deserialize)]
struct ChapterInputWire {
    title: String,
    start_ms: i64,
}

#[derive(Serialize)]
struct SkipActionWire {
    from_ms: i64,
    to_ms: i64,
    category_id: i32,
    category: ChapterCategory,
    title: String,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_chapters_find_skip_json(
    chapters_json_utf8: *const c_char,
    total_ms: i64,
    position_ms: i64,
    policy_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw_chapters) = read_c_str_bounded(chapters_json_utf8, MAX_FFI_TEXT_BYTES) else {
            return 0;
        };
        let Ok(parsed_chapters) = serde_json::from_str::<Vec<ChapterInputWire>>(raw_chapters)
        else {
            return 0;
        };
        let policy = if let Some(raw_pol) = read_c_str_bounded(policy_json_utf8, 64 * 1024)
            && !raw_pol.trim().is_empty()
        {
            let Ok(p) = serde_json::from_str::<SkipPolicy>(raw_pol) else {
                return 0;
            };
            p
        } else {
            SkipPolicy::default()
        };
        let raw_list: Vec<(String, ReferenceTime)> = parsed_chapters
            .into_iter()
            .map(|c| (c.title, ReferenceTime::from_millis(c.start_ms)))
            .collect();
        let timeline = ChapterTimeline::from_raw(raw_list, ReferenceTime::from_millis(total_ms));
        let Some(action) =
            timeline.find_skip_target(ReferenceTime::from_millis(position_ms), &policy)
        else {
            return 0;
        };
        let wire = SkipActionWire {
            from_ms: action.from.to_millis(),
            to_ms: action.to.to_millis(),
            category_id: chapter_category_id(action.category),
            category: action.category,
            title: action.title,
        };
        let Ok(json) = serde_json::to_string(&wire) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_library_new() -> *mut PeLibraryHandle {
    catch_unwind(|| {
        Box::into_raw(Box::new(PeLibraryHandle {
            library: PeLibrary::default(),
        }))
    })
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_load_json(path_utf8: *const c_char) -> *mut PeLibraryHandle {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(path_str) = read_c_str_bounded(path_utf8, 4096) else {
            return ptr::null_mut();
        };
        let library = PeLibrary::load_or_default(Path::new(path_str));
        Box::into_raw(Box::new(PeLibraryHandle { library }))
    }))
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_record_progress(
    handle: *mut PeLibraryHandle,
    media_path_utf8: *const c_char,
    pos_ms: u64,
    dur_ms: u64,
    now_ms: u64,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let Some(media_path) = read_c_str_bounded(media_path_utf8, 4096) else {
            return 0;
        };
        i32::from(
            h.library
                .record_progress(media_path, pos_ms, dur_ms, now_ms),
        )
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_add_bookmark(
    handle: *mut PeLibraryHandle,
    media_path_utf8: *const c_char,
    name_utf8: *const c_char,
    pos_ms: u64,
    created_at_ms: u64,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *handle };
        let Some(media_path) = read_c_str_bounded(media_path_utf8, 4096) else {
            return 0;
        };
        let Some(name) = read_c_str_bounded(name_utf8, 1024) else {
            return 0;
        };
        i32::from(
            h.library
                .add_bookmark(media_path, name, pos_ms, created_at_ms),
        )
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_get_resume_ms(
    handle: *const PeLibraryHandle,
    media_path_utf8: *const c_char,
    out_pos_ms: *mut u64,
) -> i32 {
    if handle.is_null() || out_pos_ms.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &*handle };
        let Some(media_path) = read_c_str_bounded(media_path_utf8, 4096) else {
            return 0;
        };
        let Some(pos) = h.library.get_resume_ms(media_path) else {
            return 0;
        };
        unsafe {
            *out_pos_ms = pos;
        }
        1
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_save_atomic(
    handle: *const PeLibraryHandle,
    path_utf8: *const c_char,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &*handle };
        let Some(path_str) = read_c_str_bounded(path_utf8, 4096) else {
            return 0;
        };
        i32::from(h.library.save_atomic(Path::new(path_str)).is_ok())
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_free(handle: *mut PeLibraryHandle) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(unsafe { Box::from_raw(handle) });
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_clipper_plan_json(
    input_utf8: *const c_char,
    output_utf8: *const c_char,
    start_ms: i64,
    end_ms: i64,
    copy_streams: i32,
    keyframes_ms: *const i64,
    keyframe_count: usize,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(input_str) = read_c_str_bounded(input_utf8, 4096) else {
            return 0;
        };
        let Some(output_str) = read_c_str_bounded(output_utf8, 4096) else {
            return 0;
        };
        let keyframes: Vec<ReferenceTime> = if !keyframes_ms.is_null() && keyframe_count > 0 {
            let bounded = keyframe_count.min(MAX_FFI_KEYFRAMES);
            let slice = unsafe { slice::from_raw_parts(keyframes_ms, bounded) };
            slice
                .iter()
                .map(|&ms| ReferenceTime::from_millis(ms))
                .collect()
        } else {
            Vec::new()
        };
        let req = ClipRequest {
            input_path: Path::new(input_str).to_path_buf(),
            output_path: Path::new(output_str).to_path_buf(),
            start: ReferenceTime::from_millis(start_ms),
            end: ReferenceTime::from_millis(end_ms),
            copy_streams: copy_streams != 0,
        };
        let Ok(plan) = build_lossless_clip_plan(&req, &keyframes) else {
            return 0;
        };
        let Ok(json) = serde_json::to_string(&plan) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_ipc_generate_token(buf: *mut c_char, cap: usize) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(tok) = IpcAuthToken::generate() else {
            return 0;
        };
        write_utf8_buf(tok.as_str(), buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_ipc_parse_and_auth_json(
    raw_line_utf8: *const c_char,
    expected_token_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw_line) = read_c_str_bounded(raw_line_utf8, 64 * 1024) else {
            return -1;
        };
        let Some(tok_hex) = read_c_str_bounded(expected_token_utf8, 256) else {
            return -1;
        };
        let Ok(expected) = IpcAuthToken::from_hex(tok_hex) else {
            return -1;
        };
        match parse_and_auth_request(raw_line, &expected) {
            Ok(req) => {
                let Ok(json) = serde_json::to_string(&req) else {
                    return -1;
                };
                let _ = write_utf8_buf(&json, buf, cap);
                1
            }
            Err(resp) => {
                let Ok(json) = serde_json::to_string(&resp) else {
                    return -1;
                };
                let _ = write_utf8_buf(&json, buf, cap);
                0
            }
        }
    }))
    .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_playlist_parse_and_sort_json(
    format_utf8: *const c_char,
    raw_utf8: *const c_char,
    sort_series: i32,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(fmt) = read_c_str_bounded(format_utf8, 32) else {
            return 0;
        };
        let Some(raw) = read_c_str_bounded(raw_utf8, MAX_FFI_TEXT_BYTES) else {
            return 0;
        };
        let parsed = match fmt.trim().to_ascii_lowercase().as_str() {
            "m3u" | "m3u8" => parse_m3u(raw),
            "pls" => parse_pls(raw),
            "xspf" => parse_xspf(raw),
            _ => return 0,
        };
        let Ok(mut items) = parsed else {
            return 0;
        };
        if sort_series != 0 {
            sort_series_items(&mut items);
        }
        let Ok(json) = serde_json::to_string(&items) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_playlist_export_m3u(
    items_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(items_json_utf8, MAX_FFI_TEXT_BYTES) else {
            return 0;
        };
        let Ok(items) = serde_json::from_str::<Vec<pe_playlist::PlaylistItem>>(raw) else {
            return 0;
        };
        let m3u = export_m3u(&items);
        write_utf8_buf(&m3u, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_codec_select_decoder_json(
    profile_json_utf8: *const c_char,
    caps_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(p_raw) = read_c_str_bounded(profile_json_utf8, 64 * 1024) else {
            return 0;
        };
        let Some(c_raw) = read_c_str_bounded(caps_json_utf8, 64 * 1024) else {
            return 0;
        };
        let Ok(profile) = serde_json::from_str::<VideoStreamProfile>(p_raw) else {
            return 0;
        };
        let Ok(caps) = serde_json::from_str::<GpuDecodeCapabilities>(c_raw) else {
            return 0;
        };
        let sel = select_decoder(&profile, &caps);
        let Ok(json) = serde_json::to_string(&sel) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_color_inspect_pipeline_json(
    input_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(input_json_utf8, 64 * 1024) else {
            return 0;
        };
        let Ok(input) = serde_json::from_str::<ColorPipelineInput>(raw) else {
            return 0;
        };
        let report = inspect_color_pipeline(&input);
        let Ok(json) = serde_json::to_string(&report) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_color_hdr_sub_brightness(target_nits: u32) -> u8 {
    catch_unwind(|| hdr_subtitle_brightness_byte(target_nits)).unwrap_or(255)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TrackSelectInput {
    audio: Vec<TrackCandidate>,
    subtitles: Vec<TrackCandidate>,
    rules: Option<TrackPreferenceRules>,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_profiles_select_tracks_json(
    req_json_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(req_json_utf8, 256 * 1024) else {
            return 0;
        };
        let Ok(req) = serde_json::from_str::<TrackSelectInput>(raw) else {
            return 0;
        };
        let rules = req.rules.unwrap_or_default();
        let res = select_best_tracks(&req.audio, &req.subtitles, &rules);
        let Ok(json) = serde_json::to_string(&res) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_record_watch_later(
    handle: *mut PeLibraryHandle,
    media_path_utf8: *const c_char,
    pos_ms: u64,
    dur_ms: u64,
    now_ms: u64,
    audio_track: i32,
    sub_track: i32,
    audio_delay_ms: i32,
    sub_delay_ms: i32,
    eq_preset: i32,
    speed_rate_x100: u32,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(path) = read_c_str_bounded(media_path_utf8, 4096) else {
            return 0;
        };
        let h = unsafe { &mut *handle };
        let wl = WatchLaterState {
            audio_track,
            sub_track,
            audio_delay_ms,
            sub_delay_ms,
            eq_preset,
            speed_rate_x100,
        };
        i32::from(
            h.library
                .record_watch_later(path, pos_ms, dur_ms, now_ms, wl),
        )
    }))
    .unwrap_or(0)
}

#[derive(Serialize)]
struct WatchLaterWire {
    position_ms: u64,
    state: WatchLaterState,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_library_get_watch_later_json(
    handle: *const PeLibraryHandle,
    media_path_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(path) = read_c_str_bounded(media_path_utf8, 4096) else {
            return 0;
        };
        let h = unsafe { &*handle };
        let Some((position_ms, state)) = h.library.get_watch_later(path) else {
            return 0;
        };
        let Ok(json) = serde_json::to_string(&WatchLaterWire { position_ms, state }) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_audio_replaygain_linear_from_db(
    track_gain_db: f32,
    track_peak: f32,
    preamp_db: f32,
) -> f32 {
    catch_unwind(|| {
        let meta = ReplayGainMetadata {
            track_gain_db: if track_gain_db.is_finite() {
                Some(track_gain_db)
            } else {
                None
            },
            track_peak: if track_peak.is_finite() && track_peak > 0.0 {
                Some(track_peak)
            } else {
                None
            },
            ..ReplayGainMetadata::default()
        };
        compute_linear_gain(&meta, ReplayGainMode::Track, preamp_db, true)
    })
    .unwrap_or(1.0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_shm_benchmark_json(
    iterations: usize,
    chunk_bytes: usize,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let res = run_synthetic_shm_benchmark(iterations, chunk_bytes);
        let Ok(json) = serde_json::to_string(&res) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_network_classify_url_json(
    url_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(url_utf8, 8192) else {
            return 0;
        };
        let parsed = classify_network_url(raw);
        let Ok(json) = serde_json::to_string(&parsed) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_network_smb_to_unc(
    url_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str_bounded(url_utf8, 8192) else {
            return 0;
        };
        let Some(unc) = smb_url_to_unc(raw) else {
            return 0;
        };
        write_utf8_buf(&unc, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_archive_list_media_json(
    path_utf8: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(path_str) = read_c_str_bounded(path_utf8, 4096) else {
            return 0;
        };
        let Ok(mut f) = std::fs::File::open(Path::new(path_str)) else {
            return 0;
        };
        let Ok(index) = inspect_archive(&mut f) else {
            return 0;
        };
        let Ok(json) = serde_json::to_string(&index) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_theme_color_bgr(theme_id: u8, slot: u32) -> u32 {
    catch_unwind(|| theme_color_slot_bgr(theme_id, slot)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_theme_is_dark(theme_id: u8) -> i32 {
    catch_unwind(|| i32::from(ThemeId::from_u8(theme_id).is_dark())).unwrap_or(1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_theme_palette_json(
    theme_id: u8,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let pal = palette_for(ThemeId::from_u8(theme_id));
        let Ok(json) = serde_json::to_string(&pal) else {
            return 0;
        };
        write_utf8_buf(&json, buf, cap)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_ui_nav_route_key(
    zone: u8,
    key: u8,
    list_len: usize,
    list_sel: isize,
    control_kind: u8,
    search_has_text: i32,
    direct_editing: i32,
    out_arg: *mut i32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(k) = NavKey::from_u8(key) else {
            return 0;
        };
        let action = route_options_key(
            NavZone::from_u8(zone),
            k,
            list_len,
            list_sel,
            ControlKind::from_u8(control_kind),
            search_has_text != 0,
            direct_editing != 0,
        );
        let (code, arg) = action.encode_code_and_arg();
        if !out_arg.is_null() {
            unsafe {
                *out_arg = arg;
            }
        }
        code
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_ui_nav_step_clamped(
    preset_id: u32,
    current: f64,
    direction: i32,
    fast: i32,
) -> f64 {
    catch_unwind(|| range_preset(preset_id).step_value(current, direction, fast != 0))
        .unwrap_or(current)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_ui_nav_parse_clamped(
    preset_id: u32,
    raw_utf8: *const c_char,
    fallback: f64,
    out_formatted: *mut c_char,
    cap: usize,
) -> f64 {
    catch_unwind(AssertUnwindSafe(|| {
        let range = range_preset(preset_id);
        let raw = read_c_str_bounded(raw_utf8, 256).unwrap_or("");
        let clamped = range.parse_and_clamp(raw, fallback);
        if !out_formatted.is_null() && cap > 0 {
            let formatted = range.format_value(clamped);
            let _ = write_utf8_buf(&formatted, out_formatted, cap);
        }
        clamped
    }))
    .unwrap_or(fallback)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_ui_nav_format_search_card(
    title_utf8: *const c_char,
    page_utf8: *const c_char,
    desc_utf8: *const c_char,
    max_title_chars: usize,
    max_sub_chars: usize,
    out_title: *mut c_char,
    title_cap: usize,
    out_sub: *mut c_char,
    sub_cap: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let title = read_c_str_bounded(title_utf8, 1024).unwrap_or("");
        let page = read_c_str_bounded(page_utf8, 256).unwrap_or("");
        let desc = read_c_str_bounded(desc_utf8, 2048).unwrap_or("");
        let (line1, line2) = format_search_card(title, page, desc, max_title_chars, max_sub_chars);
        let _ = write_utf8_buf(&line1, out_title, title_cap);
        let _ = write_utf8_buf(&line2, out_sub, sub_cap);
        1
    }))
    .unwrap_or(0)
}
