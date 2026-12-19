#![forbid(unsafe_code)]

use pe_codec_probe::{
    ChromaSubsampling, GpuDecodeCapabilities, GpuVendor, VideoCodecId, VideoStreamProfile,
    parse_codec_name, select_decoder, vendor_from_pci_id,
};

#[test]
fn selects_hw_for_supported_hevc_and_explains_sw_fallback_for_422_and_hi10p() {
    let radeon_860m = GpuDecodeCapabilities {
        adapter_name: "AMD Radeon 860M Graphics".to_string(),
        vendor: vendor_from_pci_id(0x1002),
        hevc_10bit_420: true,
        hevc_10bit_422: false,
        av1_10bit_420: true,
        max_width: 7680,
        max_height: 4320,
        ..GpuDecodeCapabilities::default()
    };

    let hevc_main10 = VideoStreamProfile {
        codec: parse_codec_name("HEVC Main10"),
        bit_depth: 10,
        chroma: ChromaSubsampling::Yuv420,
        width: 3840,
        height: 2160,
        interlaced: false,
    };
    let sel_hw = select_decoder(&hevc_main10, &radeon_860m);
    assert!(sel_hw.use_hardware);
    assert_eq!(sel_hw.backend, "D3D11 / AMD VCN");
    assert!(sel_hw.zero_copy_preferred);

    let hevc_422 = VideoStreamProfile {
        codec: VideoCodecId::Hevc,
        bit_depth: 10,
        chroma: ChromaSubsampling::Yuv422,
        width: 3840,
        height: 2160,
        interlaced: false,
    };
    let sel_sw = select_decoder(&hevc_422, &radeon_860m);
    assert!(!sel_sw.use_hardware);
    assert!(sel_sw.reason.contains("4:2:2"));

    let h264_hi10p = VideoStreamProfile {
        codec: parse_codec_name("H.264 AVC"),
        bit_depth: 10,
        chroma: ChromaSubsampling::Yuv420,
        width: 1920,
        height: 1080,
        interlaced: false,
    };
    let sel_hi10p = select_decoder(&h264_hi10p, &radeon_860m);
    assert!(!sel_hi10p.use_hardware);
    assert!(sel_hi10p.reason.contains("Hi10P"));

    let av1_8k_444 = VideoStreamProfile {
        codec: parse_codec_name("av01"),
        bit_depth: 10,
        chroma: ChromaSubsampling::Yuv444,
        width: 3840,
        height: 2160,
        interlaced: false,
    };
    let sel_av1_sw = select_decoder(&av1_8k_444, &radeon_860m);
    assert!(!sel_av1_sw.use_hardware);
    assert_eq!(sel_av1_sw.backend, "dav1d SW (MT)");

    let sw_adapter = GpuDecodeCapabilities {
        adapter_name: "Microsoft Basic Render Driver".to_string(),
        vendor: GpuVendor::Software,
        ..GpuDecodeCapabilities::default()
    };
    assert!(!select_decoder(&hevc_main10, &sw_adapter).use_hardware);
}
