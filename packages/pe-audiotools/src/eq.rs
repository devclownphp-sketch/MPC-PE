use std::f64::consts::{PI, SQRT_2};

pub const EQ_BAND_COUNT: usize = 10;
pub const EQ_BAND_FREQUENCIES: [f64; EQ_BAND_COUNT] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];
pub const EQ_MIN_GAIN_DB: f32 = -12.0;
pub const EQ_MAX_GAIN_DB: f32 = 12.0;
pub const EQ_MIN_SAMPLE_RATE: u32 = 8_000;
pub const EQ_MAX_SAMPLE_RATE: u32 = 384_000;
pub const EQ_MAX_CHANNELS: usize = 8;

const PEAKING_Q: f64 = SQRT_2;

pub(crate) fn clamp_sample_rate(sample_rate: u32) -> u32 {
    sample_rate.clamp(EQ_MIN_SAMPLE_RATE, EQ_MAX_SAMPLE_RATE)
}

pub(crate) fn clamp_channels(channels: usize) -> usize {
    channels.clamp(1, EQ_MAX_CHANNELS)
}

pub(crate) fn sanitize_sample(sample: f32) -> f64 {
    if sample.is_finite() {
        sample as f64
    } else {
        0.0
    }
}

pub(crate) fn sanitize_f32_out(sample: f64) -> f32 {
    if sample.is_finite() {
        sample as f32
    } else {
        0.0
    }
}

fn sanitize_gain_db(db: f32) -> f32 {
    if db.is_finite() {
        db.clamp(EQ_MIN_GAIN_DB, EQ_MAX_GAIN_DB)
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BiquadCoeffs {
    pub(crate) b0: f64,
    pub(crate) b1: f64,
    pub(crate) b2: f64,
    pub(crate) a1: f64,
    pub(crate) a2: f64,
}

impl BiquadCoeffs {
    pub(crate) const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    pub(crate) fn is_finite(self) -> bool {
        self.b0.is_finite()
            && self.b1.is_finite()
            && self.b2.is_finite()
            && self.a1.is_finite()
            && self.a2.is_finite()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    pub(crate) const ZERO: Self = Self { z1: 0.0, z2: 0.0 };

    pub(crate) fn process(&mut self, x: f64, c: BiquadCoeffs) -> f64 {
        if !x.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return 0.0;
        }
        let y = c.b0 * x + self.z1;
        let mut z1 = c.b1 * x - c.a1 * y + self.z2;
        let mut z2 = c.b2 * x - c.a2 * y;
        if !y.is_finite() || !z1.is_finite() || !z2.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return 0.0;
        }
        if z1.abs() < 1e-24 {
            z1 = 0.0;
        }
        if z2.abs() < 1e-24 {
            z2 = 0.0;
        }
        self.z1 = z1;
        self.z2 = z2;
        y
    }
}

fn compute_peaking_coeffs(sample_rate: u32, freq_hz: f64, gain_db: f32) -> BiquadCoeffs {
    let db = sanitize_gain_db(gain_db) as f64;
    let fs = sample_rate as f64;
    if db.abs() < 1e-6 || freq_hz <= 0.0 || freq_hz >= 0.49 * fs {
        return BiquadCoeffs::IDENTITY;
    }
    let amp = 10.0_f64.powf(db / 40.0);
    let w0 = 2.0 * PI * freq_hz / fs;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / (2.0 * PEAKING_Q);

    let a0 = 1.0 + alpha / amp;
    if !a0.is_finite() || a0.abs() < 1e-12 {
        return BiquadCoeffs::IDENTITY;
    }
    let inv_a0 = 1.0 / a0;
    let coeffs = BiquadCoeffs {
        b0: (1.0 + alpha * amp) * inv_a0,
        b1: (-2.0 * cos_w0) * inv_a0,
        b2: (1.0 - alpha * amp) * inv_a0,
        a1: (-2.0 * cos_w0) * inv_a0,
        a2: (1.0 - alpha / amp) * inv_a0,
    };
    if coeffs.is_finite() {
        coeffs
    } else {
        BiquadCoeffs::IDENTITY
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum EqPreset {
    #[default]
    Flat,
    Cinema,
    NightDialogue,
    BassBoost,
    VocalClarity,
    Custom([f32; EQ_BAND_COUNT]),
}

impl EqPreset {
    pub fn gains_db(self) -> [f32; EQ_BAND_COUNT] {
        let raw = match self {
            Self::Flat => [0.0; EQ_BAND_COUNT],
            Self::Cinema => [4.0, 3.0, 1.5, 0.0, -1.0, 0.5, 2.0, 2.5, 2.0, 1.0],
            Self::NightDialogue => [-6.0, -4.0, -1.5, 1.0, 3.0, 4.5, 5.0, 3.0, 0.0, -2.0],
            Self::BassBoost => [7.5, 8.0, 5.5, 2.0, 0.0, 0.0, 0.0, -0.5, -1.0, -1.0],
            Self::VocalClarity => [-2.0, -1.5, -0.5, 1.0, 3.0, 4.5, 6.0, 3.5, 1.0, 0.0],
            Self::Custom(gains) => gains,
        };
        let mut clamped = [0.0f32; EQ_BAND_COUNT];
        for (dst, src) in clamped.iter_mut().zip(raw) {
            *dst = sanitize_gain_db(src);
        }
        clamped
    }
}

pub struct TenBandEq {
    sample_rate: u32,
    channels: usize,
    preset: EqPreset,
    gains_db: [f32; EQ_BAND_COUNT],
    enabled: bool,
    coeffs: [BiquadCoeffs; EQ_BAND_COUNT],
    state: [[BiquadState; EQ_MAX_CHANNELS]; EQ_BAND_COUNT],
}

impl TenBandEq {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        Self {
            sample_rate: clamp_sample_rate(sample_rate),
            channels: clamp_channels(channels),
            preset: EqPreset::Flat,
            gains_db: [0.0; EQ_BAND_COUNT],
            enabled: true,
            coeffs: [BiquadCoeffs::IDENTITY; EQ_BAND_COUNT],
            state: [[BiquadState::ZERO; EQ_MAX_CHANNELS]; EQ_BAND_COUNT],
        }
    }

    pub fn set_preset(&mut self, preset: EqPreset) {
        let gains = preset.gains_db();
        self.preset = match preset {
            EqPreset::Custom(_) => EqPreset::Custom(gains),
            other => other,
        };
        self.gains_db = gains;
        self.recalc_all_coeffs();
    }

    pub fn preset(&self) -> EqPreset {
        self.preset
    }

    pub fn set_band_db(&mut self, band: usize, db: f32) {
        if band >= EQ_BAND_COUNT {
            return;
        }
        let clamped = sanitize_gain_db(db);
        self.gains_db[band] = clamped;
        self.preset = EqPreset::Custom(self.gains_db);
        self.coeffs[band] =
            compute_peaking_coeffs(self.sample_rate, EQ_BAND_FREQUENCIES[band], clamped);
    }

    pub fn band_db(&self, band: usize) -> Option<f32> {
        self.gains_db.get(band).copied()
    }

    pub fn gains_db(&self) -> [f32; EQ_BAND_COUNT] {
        self.gains_db
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        if !self.enabled {
            return;
        }
        let ch_count = self.channels;
        for frame in buffer.chunks_exact_mut(ch_count) {
            for (ch, sample_ref) in frame.iter_mut().enumerate() {
                let mut x = sanitize_sample(*sample_ref);
                for (coeff, band_states) in self.coeffs.iter().zip(self.state.iter_mut()) {
                    x = band_states[ch].process(x, *coeff);
                }
                *sample_ref = sanitize_f32_out(x);
            }
        }
    }

    pub fn reset(&mut self) {
        self.state = [[BiquadState::ZERO; EQ_MAX_CHANNELS]; EQ_BAND_COUNT];
    }

    fn recalc_all_coeffs(&mut self) {
        for ((coeff, freq), gain) in self
            .coeffs
            .iter_mut()
            .zip(EQ_BAND_FREQUENCIES)
            .zip(self.gains_db)
        {
            *coeff = compute_peaking_coeffs(self.sample_rate, freq, gain);
        }
    }
}
