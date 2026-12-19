pub const INT8_PEAK: f32 = 128.0;
pub const INT16_PEAK: f32 = 32768.0;
pub const INT32_PEAK: f64 = 2_147_483_648.0;

pub const F8_MAX: f32 = i8::MAX as f32 / INT8_PEAK;
pub const F16_MAX: f32 = i16::MAX as f32 / INT16_PEAK;
pub const D32_MAX: f64 = i32::MAX as f64 / INT32_PEAK;

#[inline]
fn round_f32_away(x: f32) -> f32 {
    if x > 0.0 { x + 0.5 } else { x - 0.5 }
}

#[inline]
fn round_f64_away(x: f64) -> f64 {
    if x > 0.0 { x + 0.5 } else { x - 0.5 }
}

#[inline]
pub fn int16_to_uint8(sample: i16) -> u8 {
    ((sample >> 8) as u8) ^ 0x80
}

#[inline]
pub fn float_to_uint8(sample: f32) -> u8 {
    if sample < -1.0 {
        0
    } else if sample > F8_MAX {
        u8::MAX
    } else {
        let v = round_f32_away(sample * INT8_PEAK) as i8;
        (v as u8) ^ 0x80
    }
}

#[inline]
pub fn uint8_to_int16(sample: u8) -> i16 {
    ((sample ^ 0x80) as i8 as i16) << 8
}

#[inline]
pub fn int32_to_int16(sample: i32) -> i16 {
    (sample >> 16) as i16
}

#[inline]
pub fn float_to_int16(sample: f32) -> i16 {
    if sample < -1.0 {
        i16::MIN
    } else if sample > F16_MAX {
        i16::MAX
    } else {
        round_f32_away(sample * INT16_PEAK) as i16
    }
}

#[inline]
pub fn double_to_int16(sample: f64) -> i16 {
    if sample < -1.0 {
        i16::MIN
    } else if sample > F16_MAX as f64 {
        i16::MAX
    } else {
        round_f64_away(sample * INT16_PEAK as f64) as i16
    }
}

#[inline]
pub fn uint8_to_int32(sample: u8) -> i32 {
    ((sample ^ 0x80) as i8 as i32) << 24
}

#[inline]
pub fn int16_to_int32(sample: i16) -> i32 {
    (sample as i32) << 16
}

#[inline]
pub fn float_to_int32(sample: f32) -> i32 {
    let s = sample as f64;
    if s < -1.0 {
        i32::MIN
    } else if s > D32_MAX {
        i32::MAX
    } else {
        round_f64_away(s * INT32_PEAK) as i32
    }
}

#[inline]
pub fn double_to_int32(sample: f64) -> i32 {
    if sample < -1.0 {
        i32::MIN
    } else if sample > D32_MAX {
        i32::MAX
    } else {
        round_f64_away(sample * INT32_PEAK) as i32
    }
}

#[inline]
pub fn uint8_to_float(sample: u8) -> f32 {
    ((sample ^ 0x80) as i8 as f32) / INT8_PEAK
}

#[inline]
pub fn int16_to_float(sample: i16) -> f32 {
    sample as f32 / INT16_PEAK
}

#[inline]
pub fn int32_to_float(sample: i32) -> f32 {
    (sample as f64 / INT32_PEAK) as f32
}

#[inline]
pub fn double_to_float(sample: f64) -> f32 {
    sample as f32
}

#[inline]
pub fn uint8_to_double(sample: u8) -> f64 {
    ((sample ^ 0x80) as i8 as f64) / INT8_PEAK as f64
}

#[inline]
pub fn int16_to_double(sample: i16) -> f64 {
    sample as f64 / INT16_PEAK as f64
}

#[inline]
pub fn int32_to_double(sample: i32) -> f64 {
    sample as f64 / INT32_PEAK
}

#[inline]
pub fn int24_le_to_int32(bytes: [u8; 3]) -> i32 {
    (((bytes[0] as u32) << 8) | ((bytes[1] as u32) << 16) | ((bytes[2] as u32) << 24)) as i32
}

#[inline]
pub fn int32_to_int24_le(sample: i32) -> [u8; 3] {
    [
        (sample >> 8) as u8,
        (sample >> 16) as u8,
        (sample >> 24) as u8,
    ]
}

pub fn convert_int24_to_int32_slice(input: &[u8], out: &mut [i32]) -> usize {
    let count = (input.len() / 3).min(out.len());
    for (i, slot) in out.iter_mut().enumerate().take(count) {
        let base = i * 3;
        *slot = int24_le_to_int32([input[base], input[base + 1], input[base + 2]]);
    }
    count
}

pub fn convert_int32_to_int24_slice(input: &[i32], out: &mut [u8]) -> usize {
    let count = input.len().min(out.len() / 3);
    for (i, &sample) in input.iter().take(count).enumerate() {
        let b = int32_to_int24_le(sample);
        let base = i * 3;
        out[base] = b[0];
        out[base + 1] = b[1];
        out[base + 2] = b[2];
    }
    count
}

pub fn interleave_planar_f32(planes: &[&[f32]], frames: usize, out: &mut [f32]) -> usize {
    let ch = planes.len();
    if ch == 0 {
        return 0;
    }
    let max_frames = out
        .len()
        .checked_div(ch)
        .unwrap_or(0)
        .min(frames)
        .min(planes.iter().map(|p| p.len()).min().unwrap_or(0));
    for f in 0..max_frames {
        let base = f * ch;
        for (c, plane) in planes.iter().enumerate() {
            out[base + c] = plane[f];
        }
    }
    max_frames
}

pub fn deinterleave_to_planar_f32(
    interleaved: &[f32],
    channels: usize,
    out: &mut [&mut [f32]],
) -> usize {
    if channels == 0 || out.len() < channels {
        return 0;
    }
    let max_frames = (interleaved.len() / channels).min(
        out.iter()
            .take(channels)
            .map(|p| p.len())
            .min()
            .unwrap_or(0),
    );
    for f in 0..max_frames {
        let base = f * channels;
        for (c, plane) in out.iter_mut().take(channels).enumerate() {
            plane[f] = interleaved[base + c];
        }
    }
    max_frames
}
