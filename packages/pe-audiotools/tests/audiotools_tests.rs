use pe_audiotools::convert::{
    convert_int24_to_int32_slice, convert_int32_to_int24_slice, deinterleave_to_planar_f32,
    float_to_int16, int16_to_float, int24_le_to_int32, int32_to_int24_le, interleave_planar_f32,
    uint8_to_float,
};
use pe_audiotools::{
    BassRedirect, DitherInt16, LAYOUT_5POINT1, LAYOUT_STEREO, MixerOptions, SPEAKER_FRONT_CENTER,
    SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, SPEAKER_LOW_FREQUENCY, SampleFormat, build_mix_matrix,
};

#[test]
fn sample_format_metrics_match_mpc_be() {
    assert_eq!(SampleFormat::None.bits_per_sample(), 0);
    assert_eq!(SampleFormat::U8.bytes_per_sample(), 1);
    assert_eq!(SampleFormat::S16.bytes_per_sample(), 2);
    assert_eq!(SampleFormat::S24.bits_per_sample(), 24);
    assert_eq!(SampleFormat::Fltp.bytes_per_sample(), 4);
    assert!(SampleFormat::Fltp.is_planar());
    assert!(!SampleFormat::Flt.is_planar());
    assert_eq!(SampleFormat::S24.frame_bytes(6), 18);
}

#[test]
fn pcm_converters_clamp_and_round_trip() {
    assert_eq!(uint8_to_float(128), 0.0);
    assert_eq!(float_to_int16(2.0), i16::MAX);
    assert_eq!(float_to_int16(-2.0), i16::MIN);
    assert!((int16_to_float(16384) - 0.5).abs() < 1e-6);

    let s24 = [0x12, 0x34, 0x56];
    let i32v = int24_le_to_int32(s24);
    assert_eq!(int32_to_int24_le(i32v), s24);

    let mut i32_buf = [0i32; 2];
    assert_eq!(
        convert_int24_to_int32_slice(&[0x01, 0x02, 0x03, 0x10, 0x20, 0x30], &mut i32_buf),
        2
    );
    let mut back = [0u8; 6];
    assert_eq!(convert_int32_to_int24_slice(&i32_buf, &mut back), 2);
    assert_eq!(back, [0x01, 0x02, 0x03, 0x10, 0x20, 0x30]);

    let l = [1.0f32, 2.0, 3.0];
    let r = [10.0f32, 20.0, 30.0];
    let mut inter = [0.0f32; 6];
    assert_eq!(interleave_planar_f32(&[&l, &r], 3, &mut inter), 3);
    assert_eq!(inter, [1.0, 10.0, 2.0, 20.0, 3.0, 30.0]);
    let mut ol = [0.0f32; 3];
    let mut or = [0.0f32; 3];
    assert_eq!(
        deinterleave_to_planar_f32(&inter, 2, &mut [&mut ol, &mut or]),
        3
    );
    assert_eq!(ol, l);
    assert_eq!(or, r);
}

#[test]
fn tpdf_dither_is_deterministic_and_bounded() {
    let mut d1 = DitherInt16::new();
    let mut d2 = DitherInt16::new();
    d1.update_input(SampleFormat::Flt, 2);
    d2.update_input(SampleFormat::Flt, 2);
    let src = [0.25f32, -0.25, 0.5, -0.5, 1.0, -1.0];
    let mut out1 = [0i16; 6];
    let mut out2 = [0i16; 6];
    assert_eq!(d1.process_float(&src, &mut out1, 3), 3);
    assert_eq!(d2.process_float(&src, &mut out2, 3), 3);
    assert_eq!(out1, out2);
    assert!(out1[4] > 32000 && out1[5] < -32000);
}

#[test]
fn bass_redirect_lowpasses_front_into_lfe_slot() {
    let layout =
        SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_FRONT_CENTER | SPEAKER_LOW_FREQUENCY;
    let mut br = BassRedirect::new(120);
    br.update_input(SampleFormat::Flt, layout, 48000);

    let frames = 64usize;
    let mut buf = vec![0u8; frames * 4 * 4];
    for f in 0..frames {
        let base = f * 16;
        let l = 1.0f32.to_le_bytes();
        let r = 1.0f32.to_le_bytes();
        buf[base..base + 4].copy_from_slice(&l);
        buf[base + 4..base + 8].copy_from_slice(&r);
    }
    assert_eq!(br.process_in_place(&mut buf, frames), frames);
    let last_lfe_off = (frames - 1) * 16 + 3 * 4;
    let first_lfe_off = 3 * 4;
    let first_lfe = f32::from_le_bytes(buf[first_lfe_off..first_lfe_off + 4].try_into().unwrap());
    let last_lfe = f32::from_le_bytes(buf[last_lfe_off..last_lfe_off + 4].try_into().unwrap());
    assert!(first_lfe > 0.0 && last_lfe > first_lfe && last_lfe <= 1.0);
}

#[test]
fn mixer_builds_51_to_stereo_and_normalizes() {
    let m = build_mix_matrix(
        LAYOUT_5POINT1,
        LAYOUT_STEREO,
        MixerOptions {
            center_level: 1.0,
            surround_level: 1.0,
            lfe_level: 0.0,
            normalize_matrix: true,
            dummy_channels: false,
        },
    )
    .expect("5.1->2.0 matrix");
    assert_eq!(m.in_channels, 6);
    assert_eq!(m.out_channels, 2);

    let left_sum: f64 = (0..6).map(|i| m.get(0, i).abs()).sum();
    let right_sum: f64 = (0..6).map(|i| m.get(1, i).abs()).sum();
    assert!((left_sum - 1.0).abs() < 1e-6);
    assert!((right_sum - 1.0).abs() < 1e-6);

    let input = [1.0f32, 0.0, 1.0, 1.0, 1.0, 0.0];
    let mut output = [0.0f32; 2];
    assert_eq!(m.apply_interleaved_f32(&input, &mut output, 1), 1);
    assert!(output[0] > output[1] && output[0] <= 1.0);
}
