#![forbid(unsafe_code)]

use std::f32::consts::PI;

pub const WSOLA_MIN_RATE: f64 = 0.25;
pub const WSOLA_MAX_RATE: f64 = 4.0;
pub const WSOLA_MAX_CHANNELS: usize = 8;

pub struct WsolaTimeStretcher {
    sample_rate: u32,
    channels: usize,
    rate: f64,
    preserve_pitch: bool,
    window_frames: usize,
    overlap_frames: usize,
    search_frames: usize,
    hann: Vec<f32>,
    input_buf: Vec<f32>,
    overlap_tail: Vec<f32>,
    has_tail: bool,
    input_pos: f64,
}

impl WsolaTimeStretcher {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let sr = sample_rate.clamp(8_000, 384_000);
        let ch = channels.clamp(1, WSOLA_MAX_CHANNELS);
        let window_frames = ((sr as usize) * 32 / 1000).clamp(256, 4096);
        let overlap_frames = (window_frames / 2).max(64);
        let search_frames = ((sr as usize) * 10 / 1000).clamp(32, 1024);

        let mut hann = Vec::with_capacity(overlap_frames);
        for i in 0..overlap_frames {
            let phase = PI * (i as f32) / (overlap_frames as f32);
            hann.push(0.5 * (1.0 - phase.cos()));
        }

        Self {
            sample_rate: sr,
            channels: ch,
            rate: 1.0,
            preserve_pitch: true,
            window_frames,
            overlap_frames,
            search_frames,
            hann,
            input_buf: Vec::with_capacity((window_frames + search_frames) * ch * 2),
            overlap_tail: vec![0.0; overlap_frames * ch],
            has_tail: false,
            input_pos: 0.0,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn preserve_pitch(&self) -> bool {
        self.preserve_pitch
    }

    pub fn set_rate(&mut self, rate: f64, preserve_pitch: bool) {
        let clamped = if rate.is_finite() {
            rate.clamp(WSOLA_MIN_RATE, WSOLA_MAX_RATE)
        } else {
            1.0
        };
        if (clamped - self.rate).abs() > 1e-4 || preserve_pitch != self.preserve_pitch {
            self.rate = clamped;
            self.preserve_pitch = preserve_pitch;
            if self.is_bypass() {
                self.reset();
            }
        }
    }

    pub fn is_bypass(&self) -> bool {
        !self.preserve_pitch || (self.rate - 1.0).abs() < 0.005
    }

    pub fn reset(&mut self) {
        self.input_buf.clear();
        self.overlap_tail.fill(0.0);
        self.has_tail = false;
        self.input_pos = 0.0;
    }

    fn find_best_offset(&self, nominal_frame: usize, total_in_frames: usize) -> usize {
        if !self.has_tail || total_in_frames < self.window_frames {
            return nominal_frame;
        }
        let max_start = total_in_frames.saturating_sub(self.window_frames);
        let lo = nominal_frame.saturating_sub(self.search_frames);
        let hi = (nominal_frame + self.search_frames).min(max_start);
        if lo >= hi {
            return nominal_frame.min(max_start);
        }

        let ch = self.channels;
        let cmp_len = self.overlap_frames.min(256);
        let step = (cmp_len / 48).max(1);
        let mut best_offset = nominal_frame.clamp(lo, hi);
        let mut best_score = f32::NEG_INFINITY;

        for cand in (lo..=hi).step_by(2) {
            let mut dot = 0.0f32;
            let mut norm_a = 1e-9f32;
            let mut norm_b = 1e-9f32;
            let mut i = 0usize;
            while i < cmp_len {
                let a = self.overlap_tail[i * ch];
                let b = self.input_buf[(cand + i) * ch];
                dot += a * b;
                norm_a += a * a;
                norm_b += b * b;
                i += step;
            }
            let score = dot / (norm_a * norm_b).sqrt();
            if score > best_score {
                best_score = score;
                best_offset = cand;
            }
        }
        best_offset
    }

    pub fn process_interleaved(&mut self, input: &[f32], out: &mut Vec<f32>) {
        out.clear();
        if input.is_empty() {
            return;
        }
        let ch = self.channels;
        let in_frames = input.len() / ch;
        let usable = in_frames * ch;
        if usable == 0 {
            return;
        }
        if self.is_bypass() {
            out.reserve(usable);
            for &s in &input[..usable] {
                out.push(if s.is_finite() { s } else { 0.0 });
            }
            return;
        }

        self.input_buf.reserve(usable);
        for &s in &input[..usable] {
            self.input_buf.push(if s.is_finite() { s } else { 0.0 });
        }

        let synth_hop = self.window_frames - self.overlap_frames;
        let analysis_hop = (synth_hop as f64) * self.rate;

        loop {
            let total_frames = self.input_buf.len() / ch;
            let nominal = self.input_pos.round() as usize;
            if nominal + self.window_frames + self.search_frames > total_frames {
                break;
            }

            let best = self.find_best_offset(nominal, total_frames);
            out.reserve(synth_hop * ch);

            if !self.has_tail {
                let slice_end = (best + synth_hop) * ch;
                out.extend_from_slice(&self.input_buf[best * ch..slice_end]);
            } else {
                for f in 0..self.overlap_frames {
                    let w_in = self.hann[f];
                    let w_out = 1.0 - w_in;
                    let base_tail = f * ch;
                    let base_in = (best + f) * ch;
                    for c in 0..ch {
                        let mixed = self.overlap_tail[base_tail + c] * w_out
                            + self.input_buf[base_in + c] * w_in;
                        out.push(mixed.clamp(-1.0, 1.0));
                    }
                }
                if synth_hop > self.overlap_frames {
                    let start = (best + self.overlap_frames) * ch;
                    let end = (best + synth_hop) * ch;
                    out.extend_from_slice(&self.input_buf[start..end]);
                }
            }

            let tail_start = (best + synth_hop) * ch;
            let tail_end = (best + self.window_frames) * ch;
            self.overlap_tail
                .copy_from_slice(&self.input_buf[tail_start..tail_end]);
            self.has_tail = true;

            self.input_pos += analysis_hop;
            let keep_from = (self.input_pos.floor() as usize).saturating_sub(self.search_frames);
            if keep_from > 0 {
                self.input_buf.drain(0..keep_from * ch);
                self.input_pos -= keep_from as f64;
            }
        }
    }

    pub fn process_in_place_resample_window(&mut self, samples_inout: &mut [f32]) -> usize {
        let ch = self.channels;
        let total_frames = samples_inout.len() / ch;
        if total_frames == 0 || self.is_bypass() {
            return total_frames;
        }
        let mut stretched = Vec::with_capacity(samples_inout.len());
        self.process_interleaved(samples_inout, &mut stretched);
        let out_frames = stretched.len() / ch;
        if out_frames == 0 {
            return total_frames;
        }
        for dst_f in 0..total_frames {
            let src_pos = (dst_f as f64) * (out_frames as f64) / (total_frames as f64);
            let idx0 = (src_pos.floor() as usize).min(out_frames - 1);
            let idx1 = (idx0 + 1).min(out_frames - 1);
            let frac = (src_pos - idx0 as f64) as f32;
            for c in 0..ch {
                let s0 = stretched[idx0 * ch + c];
                let s1 = stretched[idx1 * ch + c];
                samples_inout[dst_f * ch + c] = (s0 + (s1 - s0) * frac).clamp(-1.0, 1.0);
            }
        }
        total_frames
    }
}
