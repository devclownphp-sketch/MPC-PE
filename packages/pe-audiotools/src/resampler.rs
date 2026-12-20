#![forbid(unsafe_code)]

pub const MAX_CLOCK_DRIFT_RATIO: f64 = 1.06;
pub const MIN_CLOCK_DRIFT_RATIO: f64 = 0.94;
pub const MAX_RESAMPLE_CHANNELS: usize = 8;

pub struct ClockSyncResampler {
    channels: usize,
    ratio: f64,
    phase: f64,
    history: Vec<[f32; 4]>,
}

impl ClockSyncResampler {
    pub fn new(channels: usize) -> Self {
        let ch = channels.clamp(1, MAX_RESAMPLE_CHANNELS);
        Self {
            channels: ch,
            ratio: 1.0,
            phase: 0.0,
            history: vec![[0.0; 4]; ch],
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.ratio = if ratio.is_finite() {
            ratio.clamp(MIN_CLOCK_DRIFT_RATIO, MAX_CLOCK_DRIFT_RATIO)
        } else {
            1.0
        };
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    pub fn is_bypass(&self) -> bool {
        (self.ratio - 1.0).abs() < 1e-6
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        for h in &mut self.history {
            *h = [0.0; 4];
        }
    }

    pub fn compute_display_sync_ratio(video_fps: f64, display_hz: f64) -> f64 {
        if !video_fps.is_finite()
            || !display_hz.is_finite()
            || video_fps < 10.0
            || display_hz < 20.0
        {
            return 1.0;
        }
        let mult = (display_hz / video_fps).round().max(1.0);
        let target_fps = display_hz / mult;
        let ratio = target_fps / video_fps;
        if (ratio - 1.0).abs() <= 0.045 {
            ratio.clamp(MIN_CLOCK_DRIFT_RATIO, MAX_CLOCK_DRIFT_RATIO)
        } else {
            1.0
        }
    }

    fn hermite4(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
        let c0 = y1;
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        (((c3 * t + c2) * t + c1) * t + c0).clamp(-1.0, 1.0)
    }

    pub fn process_interleaved(&mut self, input: &[f32], out: &mut Vec<f32>) {
        out.clear();
        let ch = self.channels;
        let in_frames = input.len() / ch;
        if in_frames == 0 {
            return;
        }
        if self.is_bypass() {
            out.reserve(in_frames * ch);
            for &s in &input[..in_frames * ch] {
                out.push(if s.is_finite() { s } else { 0.0 });
            }
            return;
        }

        let est_out = ((in_frames as f64) / self.ratio).ceil() as usize + 4;
        out.reserve(est_out * ch);

        for f in 0..in_frames {
            for c in 0..ch {
                let s = input[f * ch + c];
                let clean = if s.is_finite() { s } else { 0.0 };
                let h = &mut self.history[c];
                h[0] = h[1];
                h[1] = h[2];
                h[2] = h[3];
                h[3] = clean;
            }
            while self.phase < 1.0 {
                let t = self.phase as f32;
                for c in 0..ch {
                    let h = self.history[c];
                    out.push(Self::hermite4(h[0], h[1], h[2], h[3], t));
                }
                self.phase += self.ratio;
            }
            self.phase -= 1.0;
        }
    }
}
