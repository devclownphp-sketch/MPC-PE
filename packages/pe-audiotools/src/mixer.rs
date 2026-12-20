use std::f64::consts::FRAC_1_SQRT_2;

pub const SPEAKER_FRONT_LEFT: u32 = 0x1;
pub const SPEAKER_FRONT_RIGHT: u32 = 0x2;
pub const SPEAKER_FRONT_CENTER: u32 = 0x4;
pub const SPEAKER_LOW_FREQUENCY: u32 = 0x8;
pub const SPEAKER_BACK_LEFT: u32 = 0x10;
pub const SPEAKER_BACK_RIGHT: u32 = 0x20;
pub const SPEAKER_BACK_CENTER: u32 = 0x100;
pub const SPEAKER_SIDE_LEFT: u32 = 0x200;
pub const SPEAKER_SIDE_RIGHT: u32 = 0x400;

pub const LAYOUT_MONO: u32 = SPEAKER_FRONT_CENTER;
pub const LAYOUT_STEREO: u32 = SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT;
pub const LAYOUT_5POINT1: u32 = LAYOUT_STEREO
    | SPEAKER_FRONT_CENTER
    | SPEAKER_LOW_FREQUENCY
    | SPEAKER_BACK_LEFT
    | SPEAKER_BACK_RIGHT;
pub const LAYOUT_5POINT1_SIDE: u32 = LAYOUT_STEREO
    | SPEAKER_FRONT_CENTER
    | SPEAKER_LOW_FREQUENCY
    | SPEAKER_SIDE_LEFT
    | SPEAKER_SIDE_RIGHT;
pub const LAYOUT_7POINT1: u32 = LAYOUT_5POINT1 | SPEAKER_SIDE_LEFT | SPEAKER_SIDE_RIGHT;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixerOptions {
    pub center_level: f64,
    pub surround_level: f64,
    pub lfe_level: f64,
    pub normalize_matrix: bool,
    pub dummy_channels: bool,
}

impl Default for MixerOptions {
    fn default() -> Self {
        Self {
            center_level: 1.0,
            surround_level: 1.0,
            lfe_level: 0.0,
            normalize_matrix: false,
            dummy_channels: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixMatrix {
    pub in_channels: usize,
    pub out_channels: usize,
    pub coeffs: Vec<f64>,
}

impl MixMatrix {
    pub fn get(&self, out_ch: usize, in_ch: usize) -> f64 {
        self.coeffs[out_ch * self.in_channels + in_ch]
    }

    pub fn set(&mut self, out_ch: usize, in_ch: usize, val: f64) {
        self.coeffs[out_ch * self.in_channels + in_ch] = val;
    }

    pub fn apply_interleaved_f32(&self, input: &[f32], output: &mut [f32], frames: usize) -> usize {
        if self.in_channels == 0 || self.out_channels == 0 {
            return 0;
        }
        let max_frames = frames
            .min(input.len() / self.in_channels)
            .min(output.len() / self.out_channels);
        for f in 0..max_frames {
            let in_base = f * self.in_channels;
            let out_base = f * self.out_channels;
            for o in 0..self.out_channels {
                let mut acc = 0.0f64;
                let row = o * self.in_channels;
                for i in 0..self.in_channels {
                    acc += self.coeffs[row + i] * input[in_base + i] as f64;
                }
                output[out_base + o] = acc.clamp(-1.0, 1.0) as f32;
            }
        }
        max_frames
    }
}

fn channel_bits(layout: u32) -> Vec<u32> {
    let mut bits = Vec::with_capacity(layout.count_ones() as usize);
    let mut rem = layout;
    while rem != 0 {
        let lowest = rem & rem.wrapping_neg();
        bits.push(lowest);
        rem &= !lowest;
    }
    bits
}

pub fn build_mix_matrix(in_layout: u32, out_layout: u32, opts: MixerOptions) -> Option<MixMatrix> {
    if !opts.center_level.is_finite()
        || !opts.surround_level.is_finite()
        || !opts.lfe_level.is_finite()
        || opts.center_level < 0.0
        || opts.surround_level < 0.0
        || opts.lfe_level < 0.0
    {
        return None;
    }
    let in_bits = channel_bits(in_layout);
    let out_bits = channel_bits(out_layout);
    if in_bits.is_empty() || out_bits.is_empty() {
        return None;
    }
    let in_ch = in_bits.len();
    let out_ch = out_bits.len();
    let mut m = MixMatrix {
        in_channels: in_ch,
        out_channels: out_ch,
        coeffs: vec![0.0; in_ch * out_ch],
    };

    if opts.dummy_channels && (out_layout & in_layout) == in_layout {
        for (o, &ob) in out_bits.iter().enumerate() {
            for (i, &ib) in in_bits.iter().enumerate() {
                if ib == ob {
                    m.set(o, i, 1.0);
                }
            }
        }
    } else if in_layout == out_layout {
        for (i, &b) in in_bits.iter().enumerate().take(in_ch) {
            let gain = if b == SPEAKER_FRONT_CENTER {
                opts.center_level
            } else if matches!(
                b,
                SPEAKER_BACK_LEFT
                    | SPEAKER_BACK_RIGHT
                    | SPEAKER_BACK_CENTER
                    | SPEAKER_SIDE_LEFT
                    | SPEAKER_SIDE_RIGHT
            ) {
                opts.surround_level
            } else {
                1.0
            };
            m.set(i, i, gain);
        }
    } else if in_layout == LAYOUT_MONO && (out_layout & LAYOUT_STEREO) == LAYOUT_STEREO {
        if let Some(ol) = out_bits.iter().position(|&b| b == SPEAKER_FRONT_LEFT) {
            m.set(ol, 0, FRAC_1_SQRT_2);
        }
        if let Some(or) = out_bits.iter().position(|&b| b == SPEAKER_FRONT_RIGHT) {
            m.set(or, 0, FRAC_1_SQRT_2);
        }
    } else if in_layout == LAYOUT_STEREO && out_ch >= 4 {
        if let Some(ol) = out_bits.iter().position(|&b| b == SPEAKER_FRONT_LEFT) {
            m.set(ol, 0, 1.0);
        }
        if let Some(or) = out_bits.iter().position(|&b| b == SPEAKER_FRONT_RIGHT) {
            m.set(or, 1, 1.0);
        }
        if let Some(oc) = out_bits.iter().position(|&b| b == SPEAKER_FRONT_CENTER) {
            m.set(oc, 0, 0.5);
            m.set(oc, 1, 0.5);
        }
        for (o, &ob) in out_bits.iter().enumerate() {
            if ob == SPEAKER_BACK_LEFT || ob == SPEAKER_SIDE_LEFT {
                m.set(o, 0, 0.6666);
                m.set(o, 1, -0.2222);
            } else if ob == SPEAKER_BACK_RIGHT || ob == SPEAKER_SIDE_RIGHT {
                m.set(o, 0, -0.2222);
                m.set(o, 1, 0.6666);
            }
        }
    } else {
        let out_l = out_bits.iter().position(|&b| b == SPEAKER_FRONT_LEFT);
        let out_r = out_bits.iter().position(|&b| b == SPEAKER_FRONT_RIGHT);
        let center_mix = FRAC_1_SQRT_2 * opts.center_level;
        let surr_mix = FRAC_1_SQRT_2 * opts.surround_level;

        for (i, &ib) in in_bits.iter().enumerate() {
            if let Some(o) = out_bits.iter().position(|&ob| ob == ib) {
                m.set(o, i, 1.0);
                continue;
            }
            match ib {
                SPEAKER_FRONT_CENTER => {
                    if let Some(ol) = out_l {
                        m.set(ol, i, center_mix);
                    }
                    if let Some(or) = out_r {
                        m.set(or, i, center_mix);
                    }
                }
                SPEAKER_BACK_LEFT | SPEAKER_SIDE_LEFT => {
                    if let Some(ol) = out_l {
                        m.set(ol, i, surr_mix);
                    }
                }
                SPEAKER_BACK_RIGHT | SPEAKER_SIDE_RIGHT => {
                    if let Some(or) = out_r {
                        m.set(or, i, surr_mix);
                    }
                }
                SPEAKER_BACK_CENTER => {
                    if let Some(ol) = out_l {
                        m.set(ol, i, surr_mix * FRAC_1_SQRT_2);
                    }
                    if let Some(or) = out_r {
                        m.set(or, i, surr_mix * FRAC_1_SQRT_2);
                    }
                }
                SPEAKER_LOW_FREQUENCY if opts.lfe_level > 0.0 => {
                    let lfe = FRAC_1_SQRT_2 * opts.lfe_level;
                    if let Some(ol) = out_l {
                        m.set(ol, i, lfe);
                    }
                    if let Some(or) = out_r {
                        m.set(or, i, lfe);
                    }
                }
                _ => {}
            }
        }
    }

    if opts.normalize_matrix {
        let mut peak_max = 0.0f64;
        for o in 0..out_ch {
            let mut row_sum = 0.0f64;
            for i in 0..in_ch {
                row_sum += m.get(o, i).abs();
            }
            if row_sum > peak_max {
                peak_max = row_sum;
            }
        }
        if peak_max > 1.0 {
            let inv = 1.0 / peak_max;
            for v in &mut m.coeffs {
                *v *= inv;
            }
        }
    }

    Some(m)
}
