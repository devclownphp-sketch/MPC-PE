use std::f64::consts::PI;

use pe_audiotools::{
    EQ_BAND_COUNT, EQ_MAX_GAIN_DB, EQ_MAX_SAMPLE_RATE, EQ_MIN_GAIN_DB, EQ_MIN_SAMPLE_RATE,
    EqPreset, LoudnessNormalizer, NightModeCompressor, StereoWidener, TenBandEq,
};

fn generate_sine_interleaved(
    sample_rate: u32,
    channels: usize,
    frames: usize,
    freq_hz: f64,
    amplitude: f32,
) -> Vec<f32> {
    let mut out = vec![0.0f32; frames * channels];
    for f in 0..frames {
        let phase = 2.0 * PI * freq_hz * (f as f64) / (sample_rate as f64);
        let sample = (phase.sin() as f32) * amplitude;
        for ch in 0..channels {
            out[f * channels + ch] = sample;
        }
    }
    out
}

fn rms_slice(buffer: &[f32], start_frame: usize, channels: usize) -> f64 {
    let start = start_frame * channels;
    let slice = &buffer[start..];
    let sum: f64 = slice.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum / (slice.len() as f64)).sqrt()
}

fn peak_abs(buffer: &[f32], start_frame: usize, channels: usize) -> f32 {
    buffer[start_frame * channels..]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max)
}

#[test]
fn flat_eq_preserves_sine_amplitude() {
    let sr = 48_000;
    let ch = 2;
    let frames = 9_600;
    let mut eq = TenBandEq::new(sr, ch);
    eq.set_preset(EqPreset::Flat);

    let orig = generate_sine_interleaved(sr, ch, frames, 1_000.0, 0.5);
    let mut buf = orig.clone();
    eq.process_interleaved(&mut buf);

    let orig_rms = rms_slice(&orig, 4_800, ch);
    let out_rms = rms_slice(&buf, 4_800, ch);
    assert!((orig_rms - out_rms).abs() < 1e-6);
    for (&a, &b) in orig.iter().zip(buf.iter()) {
        assert!((a - b).abs() < 1e-6);
    }
}

#[test]
fn bass_boost_amplifies_62hz_relative_to_8khz() {
    let sr = 48_000;
    let ch = 2;
    let frames = 14_400;

    let mut eq_low = TenBandEq::new(sr, ch);
    eq_low.set_preset(EqPreset::BassBoost);
    let mut low = generate_sine_interleaved(sr, ch, frames, 62.0, 0.25);
    let low_in_rms = rms_slice(&low, 9_600, ch);
    eq_low.process_interleaved(&mut low);
    let low_out_rms = rms_slice(&low, 9_600, ch);

    let mut eq_high = TenBandEq::new(sr, ch);
    eq_high.set_preset(EqPreset::BassBoost);
    let mut high = generate_sine_interleaved(sr, ch, frames, 8_000.0, 0.25);
    let high_in_rms = rms_slice(&high, 9_600, ch);
    eq_high.process_interleaved(&mut high);
    let high_out_rms = rms_slice(&high, 9_600, ch);

    let low_gain = low_out_rms / low_in_rms;
    let high_gain = high_out_rms / high_in_rms;
    assert!(low_gain > 2.0);
    assert!(high_gain < 1.0);
    assert!(low_gain > high_gain * 2.5);
}

#[test]
fn vocal_clarity_boosts_2khz() {
    let sr = 48_000;
    let ch = 2;
    let frames = 14_400;

    let mut eq = TenBandEq::new(sr, ch);
    eq.set_preset(EqPreset::VocalClarity);
    let mut mid = generate_sine_interleaved(sr, ch, frames, 2_000.0, 0.25);
    let in_rms = rms_slice(&mid, 9_600, ch);
    eq.process_interleaved(&mut mid);
    let out_rms = rms_slice(&mid, 9_600, ch);

    assert!(out_rms / in_rms > 1.8);
}

#[test]
fn eq_clamps_params_and_sanitizes_non_finite() {
    let mut eq = TenBandEq::new(100, 32);
    assert_eq!(eq.sample_rate(), EQ_MIN_SAMPLE_RATE);
    assert_eq!(eq.channels(), 8);

    let eq_high = TenBandEq::new(999_999, 0);
    assert_eq!(eq_high.sample_rate(), EQ_MAX_SAMPLE_RATE);
    assert_eq!(eq_high.channels(), 1);

    let mut custom = [0.0f32; EQ_BAND_COUNT];
    custom[0] = 99.0;
    custom[1] = -99.0;
    custom[2] = f32::NAN;
    custom[3] = f32::INFINITY;
    eq.set_preset(EqPreset::Custom(custom));
    assert_eq!(eq.band_db(0), Some(EQ_MAX_GAIN_DB));
    assert_eq!(eq.band_db(1), Some(EQ_MIN_GAIN_DB));
    assert_eq!(eq.band_db(2), Some(0.0));
    assert_eq!(eq.band_db(3), Some(0.0));

    eq.set_band_db(EQ_BAND_COUNT, 6.0);
    eq.set_band_db(4, f32::NEG_INFINITY);
    assert_eq!(eq.band_db(4), Some(0.0));

    let mut buf = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.25].repeat(64);
    eq.process_interleaved(&mut buf);
    assert!(buf.iter().all(|s| s.is_finite()));

    let mut low_sr_eq = TenBandEq::new(8_000, 2);
    low_sr_eq.set_preset(EqPreset::Cinema);
    let mut tone = generate_sine_interleaved(8_000, 2, 1_024, 1_000.0, 0.25);
    low_sr_eq.process_interleaved(&mut tone);
    assert!(tone.iter().all(|s| s.is_finite()));
}

#[test]
fn night_mode_compressor_tames_peaks_and_lifts_quiet_dialogue() {
    let sr = 48_000;
    let ch = 2;
    let frames = 24_000;

    let mut comp_loud = NightModeCompressor::new(sr, ch);
    let mut loud = generate_sine_interleaved(sr, ch, frames, 1_000.0, 1.0);
    let loud_in_peak = peak_abs(&loud, 12_000, ch);
    comp_loud.process_interleaved(&mut loud);
    assert!(loud.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    let loud_out_peak = peak_abs(&loud, 12_000, ch);
    assert!(loud_out_peak < loud_in_peak * 0.6);
    assert!(comp_loud.gain_reduction_db() < -6.0);

    let quiet_amp = 10.0_f32.powf(-30.0 / 20.0);
    let mut comp_quiet = NightModeCompressor::new(sr, ch);
    let mut quiet = generate_sine_interleaved(sr, ch, frames, 1_000.0, quiet_amp);
    let quiet_in_rms = rms_slice(&quiet, 12_000, ch);
    comp_quiet.process_interleaved(&mut quiet);
    assert!(quiet.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    let quiet_out_rms = rms_slice(&quiet, 12_000, ch);
    assert!(quiet_out_rms > quiet_in_rms * 1.5);

    let mut bypass = NightModeCompressor::new(sr, ch);
    bypass.set_enabled(false);
    let orig = generate_sine_interleaved(sr, ch, 256, 440.0, 0.8);
    let mut buf = orig.clone();
    bypass.process_interleaved(&mut buf);
    assert_eq!(buf, orig);
}

#[test]
fn loudness_normalizer_converges_quiet_signal_without_non_finite() {
    let sr = 48_000;
    let ch = 2;
    let frames = 96_000;

    let mut norm = LoudnessNormalizer::new(sr, ch);
    norm.set_target_lufs(-16.0);

    let mut quiet = generate_sine_interleaved(sr, ch, frames, 1_000.0, 0.05);
    quiet[0] = f32::NAN;
    quiet[1] = f32::INFINITY;
    let in_rms = rms_slice(&quiet, 72_000, ch);

    norm.process_interleaved(&mut quiet);
    assert!(quiet.iter().all(|s| s.is_finite() && s.abs() <= 0.98));

    let out_rms = rms_slice(&quiet, 72_000, ch);
    let gain_db = norm.current_gain_db();
    assert!(gain_db.is_finite() && gain_db > 6.0 && gain_db <= 12.0);
    assert!(out_rms > in_rms * 2.5);
    assert!(norm.momentary_lufs().is_finite());
    assert!(norm.short_term_lufs().is_finite());

    let mut hot = generate_sine_interleaved(sr, ch, 4_800, 1_000.0, 1.0);
    norm.process_interleaved(&mut hot);
    assert!(hot.iter().all(|s| s.is_finite() && s.abs() as f64 <= 0.98));

    norm.reset();
    assert!(norm.current_gain_db().abs() < 1e-6);
}

#[test]
fn stereo_widener_handles_mono_neutral_and_wide() {
    let base = [0.6f32, -0.2, 0.4, 0.4, 1.0, -1.0];

    let mut mono = base;
    StereoWidener::new(0.0).process_interleaved(&mut mono);
    assert!((mono[0] - mono[1]).abs() < 1e-6);
    assert!((mono[0] - 0.2).abs() < 1e-6);
    assert!((mono[2] - 0.4).abs() < 1e-6);
    assert!((mono[3] - 0.4).abs() < 1e-6);
    assert!(mono[4].abs() < 1e-6);
    assert!(mono[5].abs() < 1e-6);

    let mut neutral = base;
    StereoWidener::new(1.0).process_interleaved(&mut neutral);
    for (&a, &b) in base.iter().zip(neutral.iter()) {
        assert!((a - b).abs() < 1e-6);
    }

    let mut wide = base;
    StereoWidener::new(1.5).process_interleaved(&mut wide);
    assert!((wide[0] - 0.8).abs() < 1e-6);
    assert!((wide[1] + 0.4).abs() < 1e-6);
    assert!((wide[2] - 0.4).abs() < 1e-6);
    assert!((wide[3] - 0.4).abs() < 1e-6);
    assert!((wide[4] - 1.0).abs() < 1e-6);
    assert!((wide[5] + 1.0).abs() < 1e-6);

    let mut nan_buf = [f32::NAN, f32::INFINITY, 0.5, f32::NEG_INFINITY];
    StereoWidener::new(2.0).process_interleaved(&mut nan_buf);
    assert!(nan_buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
}
