#![forbid(unsafe_code)]

use std::f32::consts::PI;

use pe_audiotools::{
    ClockSyncResampler, ReplayGainMode, WsolaTimeStretcher, apply_linear_gain_f32,
    compute_linear_gain, parse_replaygain_tags,
};

#[test]
fn wsola_compresses_duration_and_preserves_zero_crossing_pitch() {
    let sr = 48_000u32;
    let freq = 440.0f32;
    let in_frames = 48_000usize;
    let mut input = Vec::with_capacity(in_frames * 2);
    for i in 0..in_frames {
        let v = 0.5 * (2.0 * PI * freq * (i as f32) / (sr as f32)).sin();
        input.push(v);
        input.push(v);
    }

    let mut stretcher = WsolaTimeStretcher::new(sr, 2);
    stretcher.set_rate(1.5, true);
    let mut out = Vec::new();
    stretcher.process_interleaved(&input, &mut out);
    let out_frames = out.len() / 2;
    assert!(out_frames > 26_000 && out_frames < 36_000);
    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));

    let mut crossings = 0usize;
    for f in 1..out_frames {
        let prev = out[(f - 1) * 2];
        let curr = out[f * 2];
        if prev <= 0.0 && curr > 0.0 {
            crossings += 1;
        }
    }
    let est_freq = (crossings as f32) * (sr as f32) / (out_frames as f32);
    assert!(
        (est_freq - freq).abs() < 25.0,
        "expected pitch near {freq} Hz, got {est_freq} Hz"
    );
}

#[test]
fn wsola_bypass_and_in_place_window_are_finite() {
    let mut stretcher = WsolaTimeStretcher::new(48_000, 2);
    assert!(stretcher.is_bypass());
    let mut buf = vec![0.25f32; 4096 * 2];
    let mut out = Vec::new();
    stretcher.process_interleaved(&buf, &mut out);
    assert_eq!(out.len(), buf.len());

    stretcher.set_rate(2.0, true);
    let processed = stretcher.process_in_place_resample_window(&mut buf);
    assert_eq!(processed, 4096);
    assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
}

#[test]
fn replaygain_parses_standard_and_r128_tags_with_clip_guard() {
    let meta = parse_replaygain_tags([
        ("REPLAYGAIN_TRACK_GAIN", "-6.00 dB"),
        ("REPLAYGAIN_TRACK_PEAK", "0.95"),
        ("REPLAYGAIN_ALBUM_GAIN", "+6.00 dB"),
        ("REPLAYGAIN_ALBUM_PEAK", "0.90"),
    ]);
    let track_g = compute_linear_gain(&meta, ReplayGainMode::Track, 0.0, true);
    assert!((track_g - 0.5012).abs() < 0.02);

    let album_g = compute_linear_gain(&meta, ReplayGainMode::Album, 0.0, true);
    assert!(album_g * 0.90 <= 0.991);

    let r128_meta = parse_replaygain_tags([("R128_TRACK_GAIN", "-1280")]);
    let r128_g = compute_linear_gain(&r128_meta, ReplayGainMode::Track, 0.0, false);
    assert!((r128_g - 1.0).abs() < 0.01);

    let mut samples = [0.5f32, -0.5, f32::NAN];
    apply_linear_gain_f32(&mut samples, track_g);
    assert!(samples[0].abs() < 0.3 && samples[2] == 0.0);
}

#[test]
fn clock_sync_resampler_computes_display_ratio_and_resamples_cleanly() {
    let ratio = ClockSyncResampler::compute_display_sync_ratio(23.976, 24.0);
    assert!((ratio - (24.0 / 23.976)).abs() < 1e-5);
    assert_eq!(
        ClockSyncResampler::compute_display_sync_ratio(23.976, 60.0),
        1.0
    );

    let mut resampler = ClockSyncResampler::new(2);
    resampler.set_ratio(ratio);
    let mut input = Vec::with_capacity(4800 * 2);
    for i in 0..4800 {
        let v = 0.4 * (2.0 * PI * 300.0 * (i as f32) / 48_000.0).sin();
        input.push(v);
        input.push(v);
    }
    let mut out = Vec::new();
    resampler.process_interleaved(&input, &mut out);
    assert!(!out.is_empty());
    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
}
