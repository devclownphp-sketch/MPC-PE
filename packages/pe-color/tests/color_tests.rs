#![forbid(unsafe_code)]

use pe_color::{
    ColorPipelineInput, DolbyVisionProfile, HdrFormat, RendererKind, hdr_subtitle_brightness_byte,
    inspect_color_pipeline, parse_dv_profile, pq_oetf,
};

#[test]
fn parses_dolby_vision_profiles_and_reports_honest_windows_path() {
    assert_eq!(
        parse_dv_profile("Movie.dvhe.05.06.mkv"),
        DolbyVisionProfile::Profile5
    );
    assert_eq!(
        parse_dv_profile("Remux.DV.Profile 7.BL+EL.mkv"),
        DolbyVisionProfile::Profile7
    );
    assert_eq!(
        parse_dv_profile("Show.dvhe.08.06.mkv"),
        DolbyVisionProfile::Profile81
    );
    assert_eq!(
        parse_dv_profile("Clip.dvhe.08.04.mp4"),
        DolbyVisionProfile::Profile84
    );
    assert_eq!(
        parse_dv_profile("Normal.HDR10.mkv"),
        DolbyVisionProfile::None
    );

    let dv_hdr = ColorPipelineInput {
        hdr_kind: HdrFormat::DolbyVision,
        dv_profile: DolbyVisionProfile::Profile81,
        has_hdr10_plus_dynamic_meta: false,
        primaries: "BT.2020".to_string(),
        transfer: "PQ".to_string(),
        renderer: RendererKind::MpcVideoRenderer,
        os_hdr_display_active: true,
        display_peak_nits: 1000,
    };
    let report = inspect_color_pipeline(&dv_hdr);
    assert!(report.source_summary.contains("Profile 8.1"));
    assert!(report.actual_output_path.contains("HDR10 PQ"));
    assert!(report.honest_dv_note.contains("not native HDMI DV"));
    assert!(report.subtitle_nit_cap_recommended);
}

#[test]
fn pq_oetf_and_subtitle_nit_cap_are_monotonic_and_bounded() {
    assert!(pq_oetf(100.0) < pq_oetf(200.0));
    assert!(pq_oetf(200.0) < pq_oetf(1000.0));
    assert_eq!(hdr_subtitle_brightness_byte(0), 255);
    let b120 = hdr_subtitle_brightness_byte(120);
    let b200 = hdr_subtitle_brightness_byte(200);
    let b400 = hdr_subtitle_brightness_byte(400);
    assert!(b120 >= 108 && b120 < b200 && b200 < b400);
}
