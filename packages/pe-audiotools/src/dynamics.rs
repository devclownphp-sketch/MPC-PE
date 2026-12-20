use std::f64::consts::PI;

use crate::eq::{
    BiquadCoeffs, BiquadState, EQ_MAX_CHANNELS, clamp_channels, clamp_sample_rate,
    sanitize_f32_out, sanitize_sample,
};

const COMP_KNEE_DB: f64 = 6.0;
const COMP_LIMITER_KNEE: f64 = 0.85;
const TRUE_PEAK_CEILING: f64 = 0.979_999_9;
const LOUDNESS_LIMITER_KNEE: f64 = 0.882;
const LOUDNESS_MIN_GAIN_DB: f64 = -12.0;
const LOUDNESS_MAX_GAIN_DB: f64 = 12.0;
const LOUDNESS_GATE_LUFS: f64 = -70.0;
const LOUDNESS_OFFSET_DB: f64 = -0.691;
const LOUDNESS_BLOCKS_SHORT_TERM: usize = 30;
const LOUDNESS_BLOCKS_MOMENTARY: usize = 4;
const LOUDNESS_SMOOTH_SECONDS: f64 = 0.25;

fn sanitize_range(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn time_coeff_ms(sample_rate: u32, ms: f32) -> f64 {
    let samples = (ms as f64) * 0.001 * (sample_rate as f64);
    if samples <= 0.0 {
        0.0
    } else {
        (-1.0 / samples).exp()
    }
}

fn soft_limit(sample: f64, knee: f64, ceiling: f64) -> f64 {
    if !sample.is_finite() {
        return 0.0;
    }
    let abs = sample.abs();
    if abs <= knee {
        return sample;
    }
    let headroom = ceiling - knee;
    let excess = abs - knee;
    let limited = knee + headroom * (excess / headroom).tanh();
    limited.clamp(0.0, ceiling).copysign(sample)
}

fn compute_compressor_gain_db(level_db: f64, threshold_db: f64, ratio: f64) -> f64 {
    let half_knee = COMP_KNEE_DB * 0.5;
    let diff = level_db - threshold_db;
    let slope = 1.0 - 1.0 / ratio;
    if diff <= -half_knee {
        0.0
    } else if diff >= half_knee {
        -diff * slope
    } else {
        let x = diff + half_knee;
        -slope * (x * x) / (2.0 * COMP_KNEE_DB)
    }
}

pub struct NightModeCompressor {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
    pub enabled: bool,
    sample_rate: u32,
    channels: usize,
    envelope: f64,
    gain_reduction_db: f32,
    attack_coeff: f64,
    release_coeff: f64,
    cached_attack_bits: u32,
    cached_release_bits: u32,
}

impl NightModeCompressor {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let sr = clamp_sample_rate(sample_rate);
        let attack_ms = 5.0_f32;
        let release_ms = 120.0_f32;
        Self {
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms,
            release_ms,
            makeup_db: 6.0,
            enabled: true,
            sample_rate: sr,
            channels: clamp_channels(channels),
            envelope: 0.0,
            gain_reduction_db: 0.0,
            attack_coeff: time_coeff_ms(sr, attack_ms),
            release_coeff: time_coeff_ms(sr, release_ms),
            cached_attack_bits: attack_ms.to_bits(),
            cached_release_bits: release_ms.to_bits(),
        }
    }

    pub fn set_threshold_db(&mut self, threshold_db: f32) {
        self.threshold_db = sanitize_range(threshold_db, -60.0, 0.0, -20.0);
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = sanitize_range(ratio, 1.0, 20.0, 4.0);
    }

    pub fn set_attack_ms(&mut self, attack_ms: f32) {
        let clamped = sanitize_range(attack_ms, 0.1, 200.0, 5.0);
        self.attack_ms = clamped;
        self.attack_coeff = time_coeff_ms(self.sample_rate, clamped);
        self.cached_attack_bits = clamped.to_bits();
    }

    pub fn set_release_ms(&mut self, release_ms: f32) {
        let clamped = sanitize_range(release_ms, 10.0, 2_000.0, 120.0);
        self.release_ms = clamped;
        self.release_coeff = time_coeff_ms(self.sample_rate, clamped);
        self.cached_release_bits = clamped.to_bits();
    }

    pub fn set_makeup_db(&mut self, makeup_db: f32) {
        self.makeup_db = sanitize_range(makeup_db, -12.0, 24.0, 6.0);
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gain_reduction_db
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        if !self.enabled {
            return;
        }
        self.refresh_time_coeffs();
        let threshold_db = sanitize_range(self.threshold_db, -60.0, 0.0, -20.0) as f64;
        let ratio = sanitize_range(self.ratio, 1.0, 20.0, 4.0) as f64;
        let makeup_db = sanitize_range(self.makeup_db, -12.0, 24.0, 6.0) as f64;
        let ch_count = self.channels;

        for frame in buffer.chunks_exact_mut(ch_count) {
            let mut peak = 0.0_f64;
            for sample_ref in frame.iter_mut() {
                let s = sanitize_sample(*sample_ref);
                *sample_ref = s as f32;
                let abs = s.abs();
                if abs > peak {
                    peak = abs;
                }
            }
            let coeff = if peak > self.envelope {
                self.attack_coeff
            } else {
                self.release_coeff
            };
            self.envelope = peak + coeff * (self.envelope - peak);
            if !self.envelope.is_finite() || self.envelope < 1e-12 {
                self.envelope = 0.0;
            }
            let level_db = if self.envelope > 1e-9 {
                20.0 * self.envelope.log10()
            } else {
                -180.0
            };
            let reduction_db = compute_compressor_gain_db(level_db, threshold_db, ratio);
            self.gain_reduction_db = sanitize_f32_out(reduction_db);
            let gain = 10.0_f64.powf((reduction_db + makeup_db) / 20.0);
            for sample_ref in frame.iter_mut() {
                let amplified = (*sample_ref as f64) * gain;
                let limited = soft_limit(amplified, COMP_LIMITER_KNEE, TRUE_PEAK_CEILING);
                *sample_ref = sanitize_f32_out(limited);
            }
        }
    }

    pub fn reset(&mut self) {
        self.envelope = 0.0;
        self.gain_reduction_db = 0.0;
    }

    fn refresh_time_coeffs(&mut self) {
        let atk = sanitize_range(self.attack_ms, 0.1, 200.0, 5.0);
        let atk_bits = atk.to_bits();
        if atk_bits != self.cached_attack_bits {
            self.attack_coeff = time_coeff_ms(self.sample_rate, atk);
            self.cached_attack_bits = atk_bits;
        }
        let rel = sanitize_range(self.release_ms, 10.0, 2_000.0, 120.0);
        let rel_bits = rel.to_bits();
        if rel_bits != self.cached_release_bits {
            self.release_coeff = time_coeff_ms(self.sample_rate, rel);
            self.cached_release_bits = rel_bits;
        }
    }
}

fn compute_k_weight_stage1(sample_rate: u32) -> BiquadCoeffs {
    let fs = sample_rate as f64;
    let f0 = 1_681.974_450_955_53_f64;
    let g_db = 3.999_843_853_973_35_f64;
    let q = 0.707_175_236_955_42_f64;
    let k = (PI * f0 / fs).tan();
    let vh = 10.0_f64.powf(g_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_54);
    let a0 = 1.0 + k / q + k * k;
    if !a0.is_finite() || a0.abs() < 1e-12 {
        return BiquadCoeffs::IDENTITY;
    }
    let inv_a0 = 1.0 / a0;
    let coeffs = BiquadCoeffs {
        b0: (vh + vb * k / q + k * k) * inv_a0,
        b1: (2.0 * (k * k - vh)) * inv_a0,
        b2: (vh - vb * k / q + k * k) * inv_a0,
        a1: (2.0 * (k * k - 1.0)) * inv_a0,
        a2: (1.0 - k / q + k * k) * inv_a0,
    };
    if coeffs.is_finite() {
        coeffs
    } else {
        BiquadCoeffs::IDENTITY
    }
}

fn compute_k_weight_stage2(sample_rate: u32) -> BiquadCoeffs {
    let fs = sample_rate as f64;
    let f0 = 38.135_470_876_024_4_f64;
    let q = 0.500_327_037_323_88_f64;
    let k = (PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    if !a0.is_finite() || a0.abs() < 1e-12 {
        return BiquadCoeffs::IDENTITY;
    }
    let inv_a0 = 1.0 / a0;
    let coeffs = BiquadCoeffs {
        b0: inv_a0,
        b1: -2.0 * inv_a0,
        b2: inv_a0,
        a1: (2.0 * (k * k - 1.0)) * inv_a0,
        a2: (1.0 - k / q + k * k) * inv_a0,
    };
    if coeffs.is_finite() {
        coeffs
    } else {
        BiquadCoeffs::IDENTITY
    }
}

fn energy_to_lufs(energy: f64) -> f64 {
    if energy.is_finite() && energy > 1e-12 {
        (LOUDNESS_OFFSET_DB + 10.0 * energy.log10()).max(LOUDNESS_GATE_LUFS)
    } else {
        LOUDNESS_GATE_LUFS
    }
}

pub struct LoudnessNormalizer {
    pub target_lufs: f32,
    pub enabled: bool,
    sample_rate: u32,
    channels: usize,
    stage1_coeffs: BiquadCoeffs,
    stage2_coeffs: BiquadCoeffs,
    stage1_state: [BiquadState; EQ_MAX_CHANNELS],
    stage2_state: [BiquadState; EQ_MAX_CHANNELS],
    blocks: [f64; LOUDNESS_BLOCKS_SHORT_TERM],
    block_index: usize,
    block_count: usize,
    block_len: usize,
    current_block_energy: f64,
    current_block_samples: usize,
    momentary_lufs: f64,
    short_term_lufs: f64,
    target_gain_db: f64,
    current_gain_db: f64,
    smooth_coeff: f64,
}

impl LoudnessNormalizer {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let sr = clamp_sample_rate(sample_rate);
        let smooth_coeff = 1.0 - (-1.0 / (LOUDNESS_SMOOTH_SECONDS * sr as f64)).exp();
        Self {
            target_lufs: -16.0,
            enabled: true,
            sample_rate: sr,
            channels: clamp_channels(channels),
            stage1_coeffs: compute_k_weight_stage1(sr),
            stage2_coeffs: compute_k_weight_stage2(sr),
            stage1_state: [BiquadState::ZERO; EQ_MAX_CHANNELS],
            stage2_state: [BiquadState::ZERO; EQ_MAX_CHANNELS],
            blocks: [0.0; LOUDNESS_BLOCKS_SHORT_TERM],
            block_index: 0,
            block_count: 0,
            block_len: (sr as usize / 10).max(1),
            current_block_energy: 0.0,
            current_block_samples: 0,
            momentary_lufs: LOUDNESS_GATE_LUFS,
            short_term_lufs: LOUDNESS_GATE_LUFS,
            target_gain_db: 0.0,
            current_gain_db: 0.0,
            smooth_coeff,
        }
    }

    pub fn set_target_lufs(&mut self, target_lufs: f32) {
        self.target_lufs = sanitize_range(target_lufs, -36.0, -6.0, -16.0);
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn momentary_lufs(&self) -> f32 {
        sanitize_f32_out(self.momentary_lufs)
    }

    pub fn short_term_lufs(&self) -> f32 {
        sanitize_f32_out(self.short_term_lufs)
    }

    pub fn current_gain_db(&self) -> f32 {
        sanitize_f32_out(self.current_gain_db)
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
        let target_lufs = sanitize_range(self.target_lufs, -36.0, -6.0, -16.0) as f64;
        let ch_count = self.channels;

        for frame in buffer.chunks_exact_mut(ch_count) {
            let mut frame_energy = 0.0_f64;
            for (ch, sample_ref) in frame.iter_mut().enumerate() {
                let x = sanitize_sample(*sample_ref);
                *sample_ref = x as f32;
                let k1 = self.stage1_state[ch].process(x, self.stage1_coeffs);
                let k2 = self.stage2_state[ch].process(k1, self.stage2_coeffs);
                let sq = k2 * k2;
                if sq.is_finite() {
                    frame_energy += sq;
                }
            }
            if frame_energy.is_finite() && frame_energy >= 0.0 {
                self.current_block_energy += frame_energy;
            }
            self.current_block_samples += 1;
            if self.current_block_samples >= self.block_len {
                self.commit_block(target_lufs);
            }

            self.current_gain_db +=
                self.smooth_coeff * (self.target_gain_db - self.current_gain_db);
            if !self.current_gain_db.is_finite() {
                self.current_gain_db = 0.0;
            }
            self.current_gain_db = self
                .current_gain_db
                .clamp(LOUDNESS_MIN_GAIN_DB, LOUDNESS_MAX_GAIN_DB);
            let gain = 10.0_f64.powf(self.current_gain_db / 20.0);

            for sample_ref in frame.iter_mut() {
                let out = (*sample_ref as f64) * gain;
                let guarded = soft_limit(out, LOUDNESS_LIMITER_KNEE, TRUE_PEAK_CEILING);
                *sample_ref = sanitize_f32_out(guarded);
            }
        }
    }

    pub fn reset(&mut self) {
        self.stage1_state = [BiquadState::ZERO; EQ_MAX_CHANNELS];
        self.stage2_state = [BiquadState::ZERO; EQ_MAX_CHANNELS];
        self.blocks = [0.0; LOUDNESS_BLOCKS_SHORT_TERM];
        self.block_index = 0;
        self.block_count = 0;
        self.current_block_energy = 0.0;
        self.current_block_samples = 0;
        self.momentary_lufs = LOUDNESS_GATE_LUFS;
        self.short_term_lufs = LOUDNESS_GATE_LUFS;
        self.target_gain_db = 0.0;
        self.current_gain_db = 0.0;
    }

    fn commit_block(&mut self, target_lufs: f64) {
        let block_mean = if self.current_block_samples > 0 {
            self.current_block_energy / (self.current_block_samples as f64)
        } else {
            0.0
        };
        self.blocks[self.block_index] = if block_mean.is_finite() && block_mean >= 0.0 {
            block_mean
        } else {
            0.0
        };
        self.block_index = (self.block_index + 1) % LOUDNESS_BLOCKS_SHORT_TERM;
        self.block_count = (self.block_count + 1).min(LOUDNESS_BLOCKS_SHORT_TERM);
        self.current_block_energy = 0.0;
        self.current_block_samples = 0;

        let m_count = self.block_count.min(LOUDNESS_BLOCKS_MOMENTARY);
        let mut m_sum = 0.0_f64;
        for k in 0..m_count {
            let idx = (self.block_index + LOUDNESS_BLOCKS_SHORT_TERM - 1 - k)
                % LOUDNESS_BLOCKS_SHORT_TERM;
            m_sum += self.blocks[idx];
        }
        self.momentary_lufs = energy_to_lufs(m_sum / (m_count as f64));

        let mut s_sum = 0.0_f64;
        for k in 0..self.block_count {
            let idx = (self.block_index + LOUDNESS_BLOCKS_SHORT_TERM - 1 - k)
                % LOUDNESS_BLOCKS_SHORT_TERM;
            s_sum += self.blocks[idx];
        }
        self.short_term_lufs = energy_to_lufs(s_sum / (self.block_count as f64));

        let active_lufs = if self.block_count >= LOUDNESS_BLOCKS_MOMENTARY {
            self.short_term_lufs
        } else {
            self.momentary_lufs
        };
        if active_lufs > LOUDNESS_GATE_LUFS {
            self.target_gain_db =
                (target_lufs - active_lufs).clamp(LOUDNESS_MIN_GAIN_DB, LOUDNESS_MAX_GAIN_DB);
        }
    }
}

pub struct StereoWidener {
    pub width: f32,
    pub enabled: bool,
    channels: usize,
}

impl Default for StereoWidener {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl StereoWidener {
    pub fn new(width: f32) -> Self {
        Self::with_channels(width, 2)
    }

    pub fn with_channels(width: f32, channels: usize) -> Self {
        Self {
            width: sanitize_range(width, 0.0, 2.0, 1.0),
            enabled: true,
            channels: clamp_channels(channels),
        }
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = sanitize_range(width, 0.0, 2.0, 1.0);
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn set_channels(&mut self, channels: usize) {
        self.channels = clamp_channels(channels);
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn process_interleaved(&self, buffer: &mut [f32]) {
        if !self.enabled {
            return;
        }
        let w = sanitize_range(self.width, 0.0, 2.0, 1.0) as f64;
        let ch_count = self.channels;
        if ch_count == 1 {
            for sample_ref in buffer.iter_mut() {
                *sample_ref = sanitize_sample(*sample_ref).clamp(-1.0, 1.0) as f32;
            }
            return;
        }
        for frame in buffer.chunks_exact_mut(ch_count) {
            let l = sanitize_sample(frame[0]);
            let r = sanitize_sample(frame[1]);
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r);
            frame[0] = (mid + side * w).clamp(-1.0, 1.0) as f32;
            frame[1] = (mid - side * w).clamp(-1.0, 1.0) as f32;
            for sample_ref in frame.iter_mut().skip(2) {
                *sample_ref = sanitize_sample(*sample_ref).clamp(-1.0, 1.0) as f32;
            }
        }
    }
}
