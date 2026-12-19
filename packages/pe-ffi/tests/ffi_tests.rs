use std::ffi::{CStr, CString, c_char};
use std::ptr;

use pe_audiotools::{LAYOUT_5POINT1, LAYOUT_STEREO};
use pe_ffi::{
    pe_audio_build_mix_matrix, pe_audio_dither_config, pe_audio_dither_free, pe_audio_dither_new,
    pe_audio_dither_process_f32, pe_avg_bitrate_mbps, pe_detect_container_id,
    pe_parse_timestamp_ticks, pe_pink_accent_rgb, pe_product_name_utf8, pe_sub_active_text_at,
    pe_sub_cue_count, pe_sub_free, pe_sub_open_bytes, pe_sub_shift_ms, pe_version_utf8,
};

#[test]
fn ffi_brand_time_and_null_guards() {
    unsafe {
        let ver = CStr::from_ptr(pe_version_utf8()).to_str().unwrap();
        assert_eq!(ver, "1.9.3.2.2");
        let name = CStr::from_ptr(pe_product_name_utf8()).to_str().unwrap();
        assert_eq!(name, "MPC-PE (Pink Edition)");
        assert_eq!(pe_pink_accent_rgb(), 0x00FF_5CA8);

        let ts = CString::new("00:01:02.500").unwrap();
        let mut ticks = 0i64;
        assert_eq!(pe_parse_timestamp_ticks(ts.as_ptr(), &mut ticks), 1);
        assert_eq!(ticks, 62_500 * 10_000);
        assert_eq!(pe_parse_timestamp_ticks(ptr::null(), &mut ticks), 0);

        let mut mbps = 0.0f64;
        assert_eq!(pe_avg_bitrate_mbps(20_000_000_000, 7200.0, &mut mbps), 1);
        assert!((mbps - 22.222_222).abs() < 1e-3);
        assert_eq!(pe_avg_bitrate_mbps(100, 0.0, &mut mbps), 0);
        assert_eq!(pe_detect_container_id(ptr::null(), 0), 0);
        let flac = b"fLaC\x80\x00\x00\x22";
        assert_eq!(pe_detect_container_id(flac.as_ptr(), flac.len()), 11);
        let avi = b"RIFF\x24\x00\x00\x00AVI ";
        assert_eq!(pe_detect_container_id(avi.as_ptr(), avi.len()), 5);
    }
}

#[test]
fn ffi_subtitle_dither_and_mixer_round_trip() {
    unsafe {
        let srt = "1\n00:00:01,000 --> 00:00:03,000\nPink Line \u{1F3AC}\n".as_bytes();
        let h = pe_sub_open_bytes(srt.as_ptr(), srt.len());
        assert!(!h.is_null());
        assert_eq!(pe_sub_cue_count(h), 1);

        let mut small = [0 as c_char; 12];
        let _ = pe_sub_active_text_at(h, 2_000 * 10_000, small.as_mut_ptr(), small.len());
        let trunc = CStr::from_ptr(small.as_ptr())
            .to_str()
            .expect("valid utf8 boundary");
        assert!(trunc.starts_with("Pink Line"));

        let mut buf = [0 as c_char; 64];
        let _ = pe_sub_active_text_at(h, 2_000 * 10_000, buf.as_mut_ptr(), buf.len());
        assert_eq!(
            CStr::from_ptr(buf.as_ptr()).to_str().unwrap(),
            "Pink Line \u{1F3AC}"
        );

        pe_sub_shift_ms(h, 5000);
        assert_eq!(
            pe_sub_active_text_at(h, 2_000 * 10_000, buf.as_mut_ptr(), buf.len()),
            0
        );
        assert!(pe_sub_active_text_at(h, 6_500 * 10_000, buf.as_mut_ptr(), buf.len()) > 0);
        pe_sub_free(h);
        assert_eq!(pe_sub_cue_count(ptr::null()), 0);

        let dh = pe_audio_dither_new();
        assert!(!dh.is_null());
        pe_audio_dither_config(dh, 3, 2);
        let src = [0.5f32, -0.5f32, 1.0f32, -1.0f32];
        let mut dst = [0i16; 4];
        assert_eq!(
            pe_audio_dither_process_f32(dh, src.as_ptr(), dst.as_mut_ptr(), 2),
            2
        );
        assert!(dst[2] > 32000 && dst[3] < -32000);
        pe_audio_dither_free(dh);

        let mut coeffs = [0.0f64; 12];
        let mut in_ch = 0usize;
        let mut out_ch = 0usize;
        assert_eq!(
            pe_audio_build_mix_matrix(
                LAYOUT_5POINT1,
                LAYOUT_STEREO,
                f64::NAN,
                1.0,
                0.0,
                1,
                coeffs.as_mut_ptr(),
                coeffs.len(),
                &mut in_ch,
                &mut out_ch
            ),
            0
        );
        assert_eq!(
            pe_audio_build_mix_matrix(
                LAYOUT_5POINT1,
                LAYOUT_STEREO,
                1.0,
                1.0,
                0.0,
                1,
                coeffs.as_mut_ptr(),
                coeffs.len(),
                &mut in_ch,
                &mut out_ch
            ),
            1
        );
        assert_eq!((in_ch, out_ch), (6, 2));
    }
}
