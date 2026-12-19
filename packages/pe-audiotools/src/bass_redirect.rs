use std::f64::consts::PI;

use crate::convert::{
    double_to_float, float_to_int16, float_to_int32, float_to_uint8, int16_to_float,
    int24_le_to_int32, int32_to_float, int32_to_int24_le, uint8_to_float,
};
use crate::sample_format::SampleFormat;

pub const SPEAKER_FRONT_LEFT: u32 = 0x1;
pub const SPEAKER_FRONT_RIGHT: u32 = 0x2;
pub const SPEAKER_FRONT_CENTER: u32 = 0x4;
pub const SPEAKER_LOW_FREQUENCY: u32 = 0x8;

fn bit_position_in_mask(mask: u32, bit: u32) -> Option<usize> {
    if (mask & bit) == 0 {
        return None;
    }
    Some((mask & (bit - 1)).count_ones() as usize)
}

pub struct BassRedirect {
    format: SampleFormat,
    layout: u32,
    channels: usize,
    lfe_pos: Option<usize>,
    sample_rate: i32,
    cutoff_hz: i32,
    coeff_a: f32,
    coeff_b: f32,
    state: f32,
}

impl Default for BassRedirect {
    fn default() -> Self {
        Self::new(120)
    }
}

impl BassRedirect {
    pub const fn new(cutoff_hz: i32) -> Self {
        Self {
            format: SampleFormat::None,
            layout: 0,
            channels: 0,
            lfe_pos: None,
            sample_rate: 0,
            cutoff_hz,
            coeff_a: 0.0,
            coeff_b: 0.0,
            state: 0.0,
        }
    }

    fn recalc_coeffs(&mut self) {
        if self.sample_rate > 0 && self.cutoff_hz > 0 {
            let fc = self.cutoff_hz as f64 / self.sample_rate as f64;
            let x = (-2.0 * PI * fc).exp() as f32;
            self.coeff_a = 1.0 - x;
            self.coeff_b = x;
        }
        self.state = 0.0;
    }

    pub fn set_cutoff_hz(&mut self, cutoff_hz: i32) {
        if cutoff_hz != self.cutoff_hz {
            self.cutoff_hz = cutoff_hz;
            self.recalc_coeffs();
        }
    }

    pub fn update_input(&mut self, format: SampleFormat, layout: u32, sample_rate: i32) {
        self.format = format;
        if layout != self.layout {
            self.layout = layout;
            self.channels = layout.count_ones() as usize;
            self.lfe_pos = bit_position_in_mask(layout, SPEAKER_LOW_FREQUENCY);
            self.state = 0.0;
        }
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.recalc_coeffs();
        }
    }

    pub fn process_in_place(&mut self, buffer: &mut [u8], frames: usize) -> usize {
        let required = SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_LOW_FREQUENCY;
        if (self.layout & required) != required || self.channels < 3 {
            return 0;
        }
        let Some(lfe_pos) = self.lfe_pos else {
            return 0;
        };
        let frame_bytes = self.format.frame_bytes(self.channels);
        if frame_bytes == 0 {
            return 0;
        }
        let max_frames = frames.min(buffer.len() / frame_bytes);
        match self.format {
            SampleFormat::U8 => {
                for f in 0..max_frames {
                    let base = f * self.channels;
                    let sample =
                        0.5 * (uint8_to_float(buffer[base]) + uint8_to_float(buffer[base + 1]));
                    self.state = sample * self.coeff_a + self.state * self.coeff_b;
                    buffer[base + lfe_pos] = float_to_uint8(self.state);
                }
            }
            SampleFormat::S16 => {
                for f in 0..max_frames {
                    let base = f * self.channels * 2;
                    let l = i16::from_le_bytes([buffer[base], buffer[base + 1]]);
                    let r = i16::from_le_bytes([buffer[base + 2], buffer[base + 3]]);
                    let sample = 0.5 * (int16_to_float(l) + int16_to_float(r));
                    self.state = sample * self.coeff_a + self.state * self.coeff_b;
                    let out = float_to_int16(self.state).to_le_bytes();
                    let lfe_off = base + lfe_pos * 2;
                    buffer[lfe_off] = out[0];
                    buffer[lfe_off + 1] = out[1];
                }
            }
            SampleFormat::S24 => {
                for f in 0..max_frames {
                    let base = f * self.channels * 3;
                    let l = int24_le_to_int32([buffer[base], buffer[base + 1], buffer[base + 2]]);
                    let r =
                        int24_le_to_int32([buffer[base + 3], buffer[base + 4], buffer[base + 5]]);
                    let sample = 0.5 * (int32_to_float(l) + int32_to_float(r));
                    self.state = sample * self.coeff_a + self.state * self.coeff_b;
                    let out = int32_to_int24_le(float_to_int32(self.state));
                    let lfe_off = base + lfe_pos * 3;
                    buffer[lfe_off] = out[0];
                    buffer[lfe_off + 1] = out[1];
                    buffer[lfe_off + 2] = out[2];
                }
            }
            SampleFormat::S32 => {
                for f in 0..max_frames {
                    let base = f * self.channels * 4;
                    let l = i32::from_le_bytes([
                        buffer[base],
                        buffer[base + 1],
                        buffer[base + 2],
                        buffer[base + 3],
                    ]);
                    let r = i32::from_le_bytes([
                        buffer[base + 4],
                        buffer[base + 5],
                        buffer[base + 6],
                        buffer[base + 7],
                    ]);
                    let sample = 0.5 * (int32_to_float(l) + int32_to_float(r));
                    self.state = sample * self.coeff_a + self.state * self.coeff_b;
                    let out = float_to_int32(self.state).to_le_bytes();
                    let lfe_off = base + lfe_pos * 4;
                    buffer[lfe_off..lfe_off + 4].copy_from_slice(&out);
                }
            }
            SampleFormat::Flt => {
                for f in 0..max_frames {
                    let base = f * self.channels * 4;
                    let l = f32::from_le_bytes([
                        buffer[base],
                        buffer[base + 1],
                        buffer[base + 2],
                        buffer[base + 3],
                    ]);
                    let r = f32::from_le_bytes([
                        buffer[base + 4],
                        buffer[base + 5],
                        buffer[base + 6],
                        buffer[base + 7],
                    ]);
                    let sample = 0.5 * (l + r);
                    self.state = sample * self.coeff_a + self.state * self.coeff_b;
                    let out = self.state.to_le_bytes();
                    let lfe_off = base + lfe_pos * 4;
                    buffer[lfe_off..lfe_off + 4].copy_from_slice(&out);
                }
            }
            SampleFormat::Dbl => {
                for f in 0..max_frames {
                    let base = f * self.channels * 8;
                    let l = f64::from_le_bytes([
                        buffer[base],
                        buffer[base + 1],
                        buffer[base + 2],
                        buffer[base + 3],
                        buffer[base + 4],
                        buffer[base + 5],
                        buffer[base + 6],
                        buffer[base + 7],
                    ]);
                    let r = f64::from_le_bytes([
                        buffer[base + 8],
                        buffer[base + 9],
                        buffer[base + 10],
                        buffer[base + 11],
                        buffer[base + 12],
                        buffer[base + 13],
                        buffer[base + 14],
                        buffer[base + 15],
                    ]);
                    let sample = 0.5 * (double_to_float(l) + double_to_float(r));
                    self.state = sample * self.coeff_a + self.state * self.coeff_b;
                    let out = (self.state as f64).to_le_bytes();
                    let lfe_off = base + lfe_pos * 8;
                    buffer[lfe_off..lfe_off + 8].copy_from_slice(&out);
                }
            }
            _ => return 0,
        }
        max_frames
    }
}
