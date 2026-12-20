use crate::convert::{double_to_float, int24_le_to_int32, int32_to_float, uint8_to_float};
use crate::sample_format::SampleFormat;

const MAX_DITHER_CHANNELS: usize = 32;

struct ChannelRng {
    state: u64,
}

impl ChannelRng {
    const fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    fn next_unit_f32(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

pub struct DitherInt16 {
    format: SampleFormat,
    channels: usize,
    previous: [f32; MAX_DITHER_CHANNELS],
    rngs: [ChannelRng; MAX_DITHER_CHANNELS],
    scratch_f32: Vec<f32>,
}

impl Default for DitherInt16 {
    fn default() -> Self {
        Self::new()
    }
}

impl DitherInt16 {
    pub fn new() -> Self {
        let rngs = std::array::from_fn(|i| ChannelRng::new(12345 + i as u64));
        Self {
            format: SampleFormat::None,
            channels: 0,
            previous: [0.0; MAX_DITHER_CHANNELS],
            rngs,
            scratch_f32: Vec::new(),
        }
    }

    pub fn initialize(&mut self) {
        self.scratch_f32.clear();
        self.previous = [0.0; MAX_DITHER_CHANNELS];
        for (i, rng) in self.rngs.iter_mut().enumerate() {
            *rng = ChannelRng::new(12345 + i as u64);
        }
    }

    pub fn update_input(&mut self, format: SampleFormat, channels: usize) {
        let clamped = channels.min(MAX_DITHER_CHANNELS);
        if format != self.format || clamped != self.channels {
            self.format = format;
            self.channels = clamped;
            self.initialize();
        }
    }

    pub fn process_float(&mut self, src: &[f32], dst: &mut [i16], frames: usize) -> usize {
        if self.channels == 0 {
            return 0;
        }
        let max_frames = frames
            .min(src.len() / self.channels)
            .min(dst.len() / self.channels);
        let scale = (i16::MAX - 1) as f32;
        for f in 0..max_frames {
            let base = f * self.channels;
            for c in 0..self.channels {
                let raw_in = src[base + c];
                let input_sample = if raw_in.is_finite() {
                    raw_in * scale
                } else {
                    0.0
                };
                let r = self.rngs[c].next_unit_f32();
                let noise = r - self.previous[c];
                self.previous[c] = r;
                let out = (input_sample + noise)
                    .round()
                    .clamp(i16::MIN as f32, i16::MAX as f32);
                dst[base + c] = out as i16;
            }
        }
        max_frames
    }

    pub fn process_bytes(&mut self, src: &[u8], dst: &mut [i16], frames: usize) -> usize {
        let ch = self.channels;
        if ch == 0 {
            return 0;
        }
        let total = frames.saturating_mul(ch);
        match self.format {
            SampleFormat::Flt => {
                if src.len() < total * 4 {
                    return 0;
                }
                self.scratch_f32.resize(total, 0.0);
                for (i, chunk) in src.chunks_exact(4).take(total).enumerate() {
                    self.scratch_f32[i] =
                        f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                }
                let buf = std::mem::take(&mut self.scratch_f32);
                let done = self.process_float(&buf, dst, frames);
                self.scratch_f32 = buf;
                done
            }
            SampleFormat::S24 => {
                if src.len() < total * 3 {
                    return 0;
                }
                self.scratch_f32.resize(total, 0.0);
                for (i, chunk) in src.chunks_exact(3).take(total).enumerate() {
                    self.scratch_f32[i] =
                        int32_to_float(int24_le_to_int32([chunk[0], chunk[1], chunk[2]]));
                }
                let buf = std::mem::take(&mut self.scratch_f32);
                let done = self.process_float(&buf, dst, frames);
                self.scratch_f32 = buf;
                done
            }
            SampleFormat::S32 => {
                if src.len() < total * 4 {
                    return 0;
                }
                self.scratch_f32.resize(total, 0.0);
                for (i, chunk) in src.chunks_exact(4).take(total).enumerate() {
                    let s = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    self.scratch_f32[i] = int32_to_float(s);
                }
                let buf = std::mem::take(&mut self.scratch_f32);
                let done = self.process_float(&buf, dst, frames);
                self.scratch_f32 = buf;
                done
            }
            SampleFormat::Dbl => {
                if src.len() < total * 8 {
                    return 0;
                }
                self.scratch_f32.resize(total, 0.0);
                for (i, chunk) in src.chunks_exact(8).take(total).enumerate() {
                    let s = f64::from_le_bytes([
                        chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6],
                        chunk[7],
                    ]);
                    self.scratch_f32[i] = double_to_float(s);
                }
                let buf = std::mem::take(&mut self.scratch_f32);
                let done = self.process_float(&buf, dst, frames);
                self.scratch_f32 = buf;
                done
            }
            SampleFormat::U8 => {
                if src.len() < total {
                    return 0;
                }
                self.scratch_f32.resize(total, 0.0);
                for (i, &b) in src.iter().take(total).enumerate() {
                    self.scratch_f32[i] = uint8_to_float(b);
                }
                let buf = std::mem::take(&mut self.scratch_f32);
                let done = self.process_float(&buf, dst, frames);
                self.scratch_f32 = buf;
                done
            }
            _ => 0,
        }
    }
}
