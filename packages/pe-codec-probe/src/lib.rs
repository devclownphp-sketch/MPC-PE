#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodecId {
    H264,
    Hevc,
    Av1,
    Vp9,
    Vp8,
    Mpeg2,
    Vc1,
    ProRes,
    Dnxhd,
    Ffv1,
    Vvc,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChromaSubsampling {
    Yuv420,
    Yuv422,
    Yuv444,
    Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuVendor {
    Amd,
    Nvidia,
    Intel,
    Software,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuDecodeCapabilities {
    pub adapter_name: String,
    pub vendor: GpuVendor,
    pub h264_8bit_420: bool,
    pub h264_10bit: bool,
    pub hevc_8bit_420: bool,
    pub hevc_10bit_420: bool,
    pub hevc_12bit_420: bool,
    pub hevc_10bit_422: bool,
    pub hevc_10bit_444: bool,
    pub av1_8bit_420: bool,
    pub av1_10bit_420: bool,
    pub vp9_8bit_420: bool,
    pub vp9_10bit_420: bool,
    pub mpeg2_8bit: bool,
    pub vc1_8bit: bool,
    pub vvc_10bit: bool,
    pub max_width: u32,
    pub max_height: u32,
}

impl Default for GpuDecodeCapabilities {
    fn default() -> Self {
        Self {
            adapter_name: "Unknown GPU".to_string(),
            vendor: GpuVendor::Unknown,
            h264_8bit_420: true,
            h264_10bit: false,
            hevc_8bit_420: true,
            hevc_10bit_420: true,
            hevc_12bit_420: false,
            hevc_10bit_422: false,
            hevc_10bit_444: false,
            av1_8bit_420: false,
            av1_10bit_420: false,
            vp9_8bit_420: true,
            vp9_10bit_420: true,
            mpeg2_8bit: true,
            vc1_8bit: true,
            vvc_10bit: false,
            max_width: 4096,
            max_height: 2304,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoStreamProfile {
    pub codec: VideoCodecId,
    pub bit_depth: u8,
    pub chroma: ChromaSubsampling,
    pub width: u32,
    pub height: u32,
    pub interlaced: bool,
}

impl Default for VideoStreamProfile {
    fn default() -> Self {
        Self {
            codec: VideoCodecId::Unknown,
            bit_depth: 8,
            chroma: ChromaSubsampling::Yuv420,
            width: 1920,
            height: 1080,
            interlaced: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecoderSelection {
    pub use_hardware: bool,
    pub backend: String,
    pub reason: String,
    pub zero_copy_preferred: bool,
}

pub fn vendor_from_pci_id(vendor_id: u32) -> GpuVendor {
    match vendor_id {
        0x1002 | 0x1022 => GpuVendor::Amd,
        0x10DE => GpuVendor::Nvidia,
        0x8086 => GpuVendor::Intel,
        0x1414 => GpuVendor::Software,
        _ => GpuVendor::Unknown,
    }
}

pub fn parse_codec_name(raw: &str) -> VideoCodecId {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.contains("vvc") || lower.contains("h266") || lower.contains("h.266") {
        VideoCodecId::Vvc
    } else if lower.contains("av1") || lower.contains("av01") {
        VideoCodecId::Av1
    } else if lower.contains("hevc")
        || lower.contains("h265")
        || lower.contains("h.265")
        || lower.contains("hvc1")
        || lower.contains("hev1")
    {
        VideoCodecId::Hevc
    } else if lower.contains("h264")
        || lower.contains("h.264")
        || lower.contains("avc")
        || lower.contains("x264")
    {
        VideoCodecId::H264
    } else if lower.contains("vp9") || lower.contains("vp09") {
        VideoCodecId::Vp9
    } else if lower.contains("vp8") {
        VideoCodecId::Vp8
    } else if lower.contains("mpeg2") || lower.contains("mpeg-2") || lower.contains("mpg2") {
        VideoCodecId::Mpeg2
    } else if lower.contains("vc1") || lower.contains("vc-1") || lower.contains("wvc1") {
        VideoCodecId::Vc1
    } else if lower.contains("prores") {
        VideoCodecId::ProRes
    } else if lower.contains("dnxh") {
        VideoCodecId::Dnxhd
    } else if lower.contains("ffv1") {
        VideoCodecId::Ffv1
    } else {
        VideoCodecId::Unknown
    }
}

pub fn select_decoder(
    profile: &VideoStreamProfile,
    caps: &GpuDecodeCapabilities,
) -> DecoderSelection {
    let hw_backend = match caps.vendor {
        GpuVendor::Nvidia => "D3D11 / NVDEC",
        GpuVendor::Amd => "D3D11 / AMD VCN",
        GpuVendor::Intel => "D3D11 / Intel QSV",
        GpuVendor::Software => {
            return DecoderSelection {
                use_hardware: false,
                backend: "FFmpeg SW (MT)".to_string(),
                reason: format!(
                    "Software adapter ({}) detected; using multithreaded FFmpeg software decoder",
                    caps.adapter_name
                ),
                zero_copy_preferred: false,
            };
        }
        GpuVendor::Unknown => "D3D11 HW",
    };

    if profile.width > caps.max_width || profile.height > caps.max_height {
        return DecoderSelection {
            use_hardware: false,
            backend: "FFmpeg SW (MT)".to_string(),
            reason: format!(
                "Resolution {}x{} exceeds {} hardware limit {}x{}",
                profile.width, profile.height, caps.adapter_name, caps.max_width, caps.max_height
            ),
            zero_copy_preferred: false,
        };
    }

    let (supported, detail) = match profile.codec {
        VideoCodecId::H264 => {
            if profile.chroma != ChromaSubsampling::Yuv420 {
                (false, "H.264 4:2:2/4:4:4 chroma unsupported in D3D11 HW")
            } else if profile.bit_depth > 8 {
                (
                    caps.h264_10bit,
                    "H.264 10-bit (Hi10P) unsupported by standard GPU DXVA/D3D11",
                )
            } else {
                (
                    caps.h264_8bit_420,
                    "H.264 8-bit 4:2:0 D3D11 hardware decode",
                )
            }
        }
        VideoCodecId::Hevc => match (profile.bit_depth, profile.chroma) {
            (0..=8, ChromaSubsampling::Yuv420) => {
                (caps.hevc_8bit_420, "HEVC Main 8-bit 4:2:0 D3D11 HW")
            }
            (9..=10, ChromaSubsampling::Yuv420) => {
                (caps.hevc_10bit_420, "HEVC Main10 4:2:0 D3D11 HW")
            }
            (11..=12, ChromaSubsampling::Yuv420) => {
                (caps.hevc_12bit_420, "HEVC Main12 4:2:0 hardware support")
            }
            (9..=10, ChromaSubsampling::Yuv422) => {
                (caps.hevc_10bit_422, "HEVC 10-bit 4:2:2 hardware support")
            }
            (9..=10, ChromaSubsampling::Yuv444) => {
                (caps.hevc_10bit_444, "HEVC 10-bit 4:4:4 hardware support")
            }
            _ => (
                false,
                "Unsupported HEVC chroma/bit-depth combination for D3D11 HW",
            ),
        },
        VideoCodecId::Av1 => {
            if profile.chroma != ChromaSubsampling::Yuv420 {
                (
                    false,
                    "AV1 non-4:2:0 chroma requires dav1d software decoder",
                )
            } else if profile.bit_depth > 8 {
                (caps.av1_10bit_420, "AV1 Main 10-bit 4:2:0 D3D11 HW")
            } else {
                (caps.av1_8bit_420, "AV1 Main 8-bit 4:2:0 D3D11 HW")
            }
        }
        VideoCodecId::Vp9 => {
            if profile.chroma != ChromaSubsampling::Yuv420 {
                (false, "VP9 non-4:2:0 chroma requires software decoder")
            } else if profile.bit_depth > 8 {
                (caps.vp9_10bit_420, "VP9 Profile 2 10-bit D3D11 HW")
            } else {
                (caps.vp9_8bit_420, "VP9 Profile 0 8-bit D3D11 HW")
            }
        }
        VideoCodecId::Mpeg2 => (caps.mpeg2_8bit, "MPEG-2 D3D11 hardware decode"),
        VideoCodecId::Vc1 => (caps.vc1_8bit, "VC-1 D3D11 hardware decode"),
        VideoCodecId::Vvc => (
            caps.vvc_10bit,
            "VVC/H.266 hardware decode (routes to vvdec SW when absent)",
        ),
        VideoCodecId::ProRes | VideoCodecId::Dnxhd | VideoCodecId::Ffv1 => (
            false,
            "Professional/lossless intra codec uses multithreaded FFmpeg software decoder",
        ),
        VideoCodecId::Vp8 | VideoCodecId::Unknown => (
            false,
            "Codec uses multithreaded FFmpeg software decoder for broad compatibility",
        ),
    };

    if supported {
        DecoderSelection {
            use_hardware: true,
            backend: hw_backend.to_string(),
            reason: format!("{detail} active on {}", caps.adapter_name),
            zero_copy_preferred: !profile.interlaced,
        }
    } else {
        let sw_name = match profile.codec {
            VideoCodecId::Av1 => "dav1d SW (MT)",
            VideoCodecId::Vvc => "vvdec SW (MT)",
            _ => "FFmpeg SW (MT)",
        };
        DecoderSelection {
            use_hardware: false,
            backend: sw_name.to_string(),
            reason: format!("{detail} on {} -> {sw_name}", caps.adapter_name),
            zero_copy_preferred: false,
        }
    }
}
