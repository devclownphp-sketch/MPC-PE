use std::ffi::{CStr, CString, c_char};
use std::ptr;

use pe_audiotools::{EQ_BAND_COUNT, LAYOUT_5POINT1, LAYOUT_STEREO};
use pe_ffi::{
    pe_audio_build_mix_matrix, pe_audio_dither_config, pe_audio_dither_free, pe_audio_dither_new,
    pe_audio_dither_process_f32, pe_audio_dsp_free, pe_audio_dsp_new, pe_audio_dsp_process_f32,
    pe_audio_dsp_reset, pe_audio_dsp_set_eq_preset, pe_audio_dsp_set_loudness,
    pe_audio_dsp_set_night_mode, pe_audio_eq_preset_gains, pe_avg_bitrate_mbps,
    pe_chapters_classify, pe_chapters_find_skip_json, pe_clipper_plan_json, pe_detect_container_id,
    pe_ipc_generate_token, pe_ipc_parse_and_auth_json, pe_library_add_bookmark, pe_library_free,
    pe_library_get_resume_ms, pe_library_load_json, pe_library_new, pe_library_record_progress,
    pe_library_save_atomic, pe_palette_filter_json, pe_palette_format_stats_json,
    pe_parse_timestamp_ticks, pe_pink_accent_rgb, pe_playlist_export_m3u,
    pe_playlist_parse_and_sort_json, pe_product_name_utf8, pe_profiles_evaluate_json,
    pe_profiles_shader_plan_json, pe_search_options_best, pe_search_options_json,
    pe_sub_active_text_at, pe_sub_clean_file_srt, pe_sub_clean_sdh_utf8, pe_sub_cue_count,
    pe_sub_free, pe_sub_open_bytes, pe_sub_shift_ms, pe_version_utf8,
};

#[test]
fn ffi_brand_time_and_null_guards() {
    unsafe {
        let ver = CStr::from_ptr(pe_version_utf8()).to_str().unwrap();
        assert_eq!(ver, "1.9.3.2.4");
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

        let sdh = CString::new("[music] Hello world (sighs)").unwrap();
        let mut clean_buf = [0 as c_char; 64];
        let clean_len =
            pe_sub_clean_sdh_utf8(sdh.as_ptr(), clean_buf.as_mut_ptr(), clean_buf.len());
        assert!(clean_len > 0);
        assert_eq!(
            CStr::from_ptr(clean_buf.as_ptr()).to_str().unwrap(),
            "Hello world"
        );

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

        let mut eq_gains = [0.0f32; EQ_BAND_COUNT];
        assert_eq!(
            pe_audio_eq_preset_gains(2, eq_gains.as_mut_ptr(), eq_gains.len()),
            EQ_BAND_COUNT
        );
        assert!(eq_gains[5] > 0.0);
        assert_eq!(
            pe_audio_eq_preset_gains(99, eq_gains.as_mut_ptr(), eq_gains.len()),
            0
        );

        let dsp = pe_audio_dsp_new(48_000, 2);
        assert!(!dsp.is_null());
        assert_eq!(pe_audio_dsp_set_eq_preset(dsp, 3), 1);
        pe_audio_dsp_set_night_mode(dsp, 1);
        pe_audio_dsp_set_loudness(dsp, 1);
        let mut pcm = [0.25f32; 256];
        assert_eq!(pe_audio_dsp_process_f32(dsp, pcm.as_mut_ptr(), 128), 128);
        assert!(pcm.iter().all(|s| s.is_finite()));
        pe_audio_dsp_reset(dsp);
        pe_audio_dsp_free(dsp);

        let tmp_dir = std::env::temp_dir();
        let sub_in = tmp_dir.join(format!("pe_ffi_sub_in_{}.srt", std::process::id()));
        let sub_out = tmp_dir.join(format!("pe_ffi_sub_out_{}.srt", std::process::id()));
        std::fs::write(
            &sub_in,
            "1\n00:00:10,000 --> 00:00:12,000\n[music] Hello (whispering)\n",
        )
        .unwrap();
        let in_c = CString::new(sub_in.to_str().unwrap()).unwrap();
        let out_c = CString::new(sub_out.to_str().unwrap()).unwrap();
        assert_eq!(
            pe_sub_clean_file_srt(in_c.as_ptr(), out_c.as_ptr(), 1, 25.0, 23.976),
            1
        );
        let cleaned_disk = std::fs::read_to_string(&sub_out).unwrap();
        assert!(cleaned_disk.contains("Hello"));
        assert!(!cleaned_disk.contains("[music]"));
        let _ = std::fs::remove_file(&sub_in);
        let _ = std::fs::remove_file(&sub_out);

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

#[test]
fn ffi_search_palette_profiles_and_chapters() {
    unsafe {
        let q = CString::new("pink theme").unwrap();
        let mut buf = [0 as c_char; 8192];
        let n = pe_search_options_json(q.as_ptr(), 5, buf.as_mut_ptr(), buf.len());
        assert!(n > 2);
        let json = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(json.contains("\"page_id\":26"));
        assert!(json.contains("\"control_id\":22141"));

        let mut page_id = 0u32;
        let mut title = [0 as c_char; 256];
        assert_eq!(
            pe_search_options_best(q.as_ptr(), &mut page_id, title.as_mut_ptr(), title.len()),
            1
        );
        assert_eq!(page_id, 26);
        assert!(!CStr::from_ptr(title.as_ptr()).to_str().unwrap().is_empty());

        let pq = CString::new("theme pink").unwrap();
        let pn = pe_palette_filter_json(pq.as_ptr(), 5, buf.as_mut_ptr(), buf.len());
        assert!(pn > 2);
        let pjson = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(pjson.contains("theme.pink_dark"));

        let snap = CString::new(r#"{"title":"Demo","container":"Matroska","width":3840,"height":2160,"hdr_kind":"hdr10"}"#).unwrap();
        let sn = pe_palette_format_stats_json(snap.as_ptr(), buf.as_mut_ptr(), buf.len());
        assert!(sn > 10);
        let stxt = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(stxt.contains("3840x2160") && stxt.contains("HDR10"));

        let preset = CString::new("anime_crisp").unwrap();
        let shn = pe_profiles_shader_plan_json(preset.as_ptr(), buf.as_mut_ptr(), buf.len());
        assert!(shn > 10);
        let shjson = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(shjson.contains("Debanding|Edge sharpen|LumaSharpen|"));

        let ctx = CString::new(r#"{"title_or_filename":"[SubsPlease] Episode 01.mkv","container":"Matroska","resolution":{"width":1920,"height":1080},"hdr_kind":"Sdr","color_transfer":"Bt709","color_primaries":"Bt709","color_range":"Limited","audio_track_count":1,"audio_channels":2,"subtitle_format":"Ass","subtitle_track_count":1,"local_hour":23,"night_audio_preferred":false}"#).unwrap();
        let rn = pe_profiles_evaluate_json(ctx.as_ptr(), buf.as_mut_ptr(), buf.len());
        assert!(rn > 10);
        let rjson = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(rjson.contains("AnimeCrisp") && rjson.contains("\"night_mode_recommended\":true"));

        let op = CString::new("OP").unwrap();
        assert_eq!(pe_chapters_classify(op.as_ptr(), 10.0, 90.0, 1440.0), 1);

        let chaps =
            CString::new(r#"[{"title":"Intro","start_ms":0},{"title":"Main","start_ms":90000}]"#)
                .unwrap();
        let kn = pe_chapters_find_skip_json(
            chaps.as_ptr(),
            1_440_000,
            15_000,
            ptr::null(),
            buf.as_mut_ptr(),
            buf.len(),
        );
        assert!(kn > 5);
        let kjson = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(kjson.contains("\"to_ms\":90000"));
    }
}

#[test]
fn ffi_library_clipper_ipc_and_playlist() {
    unsafe {
        let mut buf = [0 as c_char; 8192];

        let mut tok_buf = [0 as c_char; 128];
        let tlen = pe_ipc_generate_token(tok_buf.as_mut_ptr(), tok_buf.len());
        assert_eq!(tlen, 64);
        let tok_str = CStr::from_ptr(tok_buf.as_ptr()).to_str().unwrap();
        let line = CString::new(format!(
            r#"{{"id":7,"token":"{tok_str}","command":"Ping"}}"#
        ))
        .unwrap();
        assert_eq!(
            pe_ipc_parse_and_auth_json(
                line.as_ptr(),
                tok_buf.as_ptr(),
                buf.as_mut_ptr(),
                buf.len()
            ),
            1
        );
        let bad = CString::new(r#"{"id":7,"token":"deadbeef","command":"Ping"}"#).unwrap();
        assert_eq!(
            pe_ipc_parse_and_auth_json(bad.as_ptr(), tok_buf.as_ptr(), buf.as_mut_ptr(), buf.len()),
            0
        );

        let in_p = CString::new("C:\\Videos\\movie.mkv").unwrap();
        let out_p = CString::new("C:\\Videos\\clip.mkv").unwrap();
        let kfs = [0i64, 5_000, 12_000];
        let cn = pe_clipper_plan_json(
            in_p.as_ptr(),
            out_p.as_ptr(),
            7_500,
            18_000,
            1,
            kfs.as_ptr(),
            kfs.len(),
            buf.as_mut_ptr(),
            buf.len(),
        );
        assert!(cn > 10);
        let cjson = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(cjson.contains("\"aligned_start\":50000000"));

        let fmt = CString::new("m3u").unwrap();
        let raw_pl = CString::new("#EXTM3U\nShow.S01E02.mkv\nShow.S01E01.mkv\n").unwrap();
        let pln = pe_playlist_parse_and_sort_json(
            fmt.as_ptr(),
            raw_pl.as_ptr(),
            1,
            buf.as_mut_ptr(),
            buf.len(),
        );
        assert!(pln > 10);
        let pljson = CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
        assert!(pljson.find("S01E01").unwrap() < pljson.find("S01E02").unwrap());

        let mut exp_buf = [0 as c_char; 4096];
        let items_c = CString::new(pljson).unwrap();
        let en = pe_playlist_export_m3u(items_c.as_ptr(), exp_buf.as_mut_ptr(), exp_buf.len());
        assert!(en > 10);

        let lib = pe_library_new();
        assert!(!lib.is_null());
        let mpath = CString::new("C:\\Media\\Episode01.mkv").unwrap();
        let bname = CString::new("Cool Scene").unwrap();
        assert_eq!(
            pe_library_record_progress(lib, mpath.as_ptr(), 42_000, 120_000, 1_700_000_000),
            1
        );
        assert_eq!(
            pe_library_add_bookmark(lib, mpath.as_ptr(), bname.as_ptr(), 42_000, 1_700_000_001),
            1
        );
        let mut resume_ms = 0u64;
        assert_eq!(
            pe_library_get_resume_ms(lib, mpath.as_ptr(), &mut resume_ms),
            1
        );
        assert_eq!(resume_ms, 42_000);

        let tmp_dir = std::env::temp_dir();
        let lib_file = tmp_dir.join(format!("pe_ffi_lib_test_{}.json", std::process::id()));
        let lib_c = CString::new(lib_file.to_string_lossy().as_ref()).unwrap();
        assert_eq!(pe_library_save_atomic(lib, lib_c.as_ptr()), 1);
        pe_library_free(lib);

        let lib2 = pe_library_load_json(lib_c.as_ptr());
        assert!(!lib2.is_null());
        let mut resume2 = 0u64;
        assert_eq!(
            pe_library_get_resume_ms(lib2, mpath.as_ptr(), &mut resume2),
            1
        );
        assert_eq!(resume2, 42_000);
        pe_library_free(lib2);
        let _ = std::fs::remove_file(&lib_file);
    }
}
