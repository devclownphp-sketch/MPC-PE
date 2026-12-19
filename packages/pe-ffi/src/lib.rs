#![allow(clippy::missing_safety_doc)]

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::slice;

use pe_audiotools::{DitherInt16, MixerOptions, SampleFormat, build_mix_matrix};
use pe_demux_avi::detect_container;
use pe_demux_mkv::parse_mkv_slice;
use pe_demux_mp4::parse_mp4_slice;
use pe_demux_mpeg::detect_packet_layout;
use pe_subtitles::{SubtitleTrack, auto_parse_bytes};
use pe_types::{
    CURRENT_VERSION, MediaContainer, PINK_ACCENT_RGB, PRODUCT_FULL_NAME, ReferenceTime,
    avg_bitrate_mbps,
};

const VERSION_C: &[u8] = concat!("1.9.3.2.1", "\0").as_bytes();
const PRODUCT_C: &[u8] = concat!("MPC-PE (Pink Edition)", "\0").as_bytes();
const MAX_FFI_DITHER_CHANNELS: usize = 32;
const MAX_FFI_DITHER_SAMPLES: usize = 16 * 1024 * 1024;

pub struct PeSubtitleHandle {
    track: SubtitleTrack,
}

pub struct PeDitherHandle {
    dither: DitherInt16,
    channels: usize,
}

#[unsafe(no_mangle)]
pub extern "C" fn pe_version_utf8() -> *const c_char {
    debug_assert_eq!(CURRENT_VERSION, "1.9.3.2.1");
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
        let raw = joined.as_bytes();
        if !buf.is_null() && cap > 0 {
            let mut copy_len = raw.len().min(cap - 1);
            while copy_len > 0 && copy_len < raw.len() && (raw[copy_len] & 0xC0) == 0x80 {
                copy_len -= 1;
            }
            unsafe {
                ptr::copy_nonoverlapping(raw.as_ptr(), buf as *mut u8, copy_len);
                *buf.add(copy_len) = 0;
            }
        }
        raw.len()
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
