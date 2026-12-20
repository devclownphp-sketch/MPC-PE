use pe_types::{
    CURRENT_VERSION, FourCc, MediaResolution, PINK_ACCENT_HEX, PINK_ACCENT_RGB, PRODUCT_EDITION,
    PRODUCT_FULL_NAME, PRODUCT_NAME, ReferenceTime, avg_bitrate_mbps, suggested_throughput_mbps,
};

#[test]
fn brand_identity_is_pink_edition() {
    assert_eq!(PRODUCT_NAME, "MPC-PE");
    assert_eq!(PRODUCT_EDITION, "Pink Edition");
    assert_eq!(PRODUCT_FULL_NAME, "MPC-PE (Pink Edition)");
    assert_eq!(CURRENT_VERSION, "1.9.3.1.2");
    assert_eq!(PINK_ACCENT_RGB, (255, 92, 168));
    assert_eq!(PINK_ACCENT_HEX, "#FF5CA8");
}

#[test]
fn reference_time_round_trips_and_rejects_invalid_inputs() {
    let t = ReferenceTime::parse_timestamp("01:23:45.678").expect("parse");
    assert_eq!(t.format_hms_ms(), "01:23:45.678");
    assert_eq!(t.to_millis(), 5_025_678);

    let srt = ReferenceTime::parse_timestamp("00:05:12,4").expect("srt parse");
    assert_eq!(srt.format_hms_ms(), "00:05:12.400");

    let neg = ReferenceTime::from_millis(-1500);
    assert_eq!(neg.format_hms_ms(), "-00:00:01.500");

    assert_eq!(ReferenceTime::parse_timestamp("00:99:00"), None);
    assert_eq!(ReferenceTime::parse_timestamp(""), None);
    assert_eq!(ReferenceTime::from_secs_f64(f64::NAN), None);
}

#[test]
fn media_math_and_fourcc_work() {
    let h265 = FourCc(*b"HEVC");
    assert_eq!(h265.as_ascii_lossy(), "HEVC");
    assert_eq!(FourCc::from_u32_le(h265.to_u32_le()), h265);

    let res = MediaResolution::new(3840, 2160);
    assert!(res.is_4k_or_higher());
    assert_eq!(res.pixel_count(), 8_294_400);
    assert!((res.aspect_ratio().unwrap() - (16.0 / 9.0)).abs() < 1e-6);

    let avg = avg_bitrate_mbps(20_000_000_000, 7200.0).unwrap();
    assert!((avg - 22.222_222).abs() < 1e-3);
    let sug = suggested_throughput_mbps(20_000_000_000, 7200.0, 1.5).unwrap();
    assert!((sug - 33.333_333).abs() < 1e-3);
    assert_eq!(avg_bitrate_mbps(0, 100.0), None);
}
