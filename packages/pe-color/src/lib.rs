#![forbid(unsafe_code)]

use pe_types::HdrMetadataKind;
use serde::{Deserialize, Serialize};

pub const MIN_HDR_SUB_NITS: u32 = 80;
pub const MAX_HDR_SUB_NITS: u32 = 400;
pub const DEFAULT_HDR_SUB_NITS: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DolbyVisionProfile {
    None,
    Profile5,
    Profile7,
    Profile81,
    Profile84,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RendererKind {
    MpcVideoRenderer,
    EvrCustomPresenter,
    EvrStandard,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HdrFormat {
    Sdr,
    Hdr10,
    Hdr10Plus,
    Hlg,
    DolbyVision,
}

impl From<HdrMetadataKind> for HdrFormat {
    fn from(k: HdrMetadataKind) -> Self {
        match k {
            HdrMetadataKind::Sdr => Self::Sdr,
            HdrMetadataKind::Hdr10 => Self::Hdr10,
            HdrMetadataKind::Hdr10Plus => Self::Hdr10Plus,
            HdrMetadataKind::Hlg => Self::Hlg,
            HdrMetadataKind::DolbyVision => Self::DolbyVision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorPipelineInput {
    pub hdr_kind: HdrFormat,
    pub dv_profile: DolbyVisionProfile,
    pub has_hdr10_plus_dynamic_meta: bool,
    pub primaries: String,
    pub transfer: String,
    pub renderer: RendererKind,
    pub os_hdr_display_active: bool,
    pub display_peak_nits: u32,
}

impl Default for ColorPipelineInput {
    fn default() -> Self {
        Self {
            hdr_kind: HdrFormat::Sdr,
            dv_profile: DolbyVisionProfile::None,
            has_hdr10_plus_dynamic_meta: false,
            primaries: "BT.709".to_string(),
            transfer: "BT.709".to_string(),
            renderer: RendererKind::MpcVideoRenderer,
            os_hdr_display_active: false,
            display_peak_nits: 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPathReport {
    pub source_summary: String,
    pub actual_output_path: String,
    pub honest_dv_note: String,
    pub subtitle_nit_cap_recommended: bool,
    pub recommended_sub_nits: u32,
}

pub fn parse_dv_profile(codec_or_title: &str) -> DolbyVisionProfile {
    let lower = codec_or_title.to_ascii_lowercase();
    if !(lower.contains("dvhe")
        || lower.contains("dvh1")
        || lower.contains("dolby vision")
        || lower.contains("dovi")
        || lower.contains(".dv."))
    {
        return DolbyVisionProfile::None;
    }
    if lower.contains("dvhe.05") || lower.contains("profile 5") || lower.contains("p5") {
        DolbyVisionProfile::Profile5
    } else if lower.contains("dvhe.07") || lower.contains("profile 7") || lower.contains("p7") {
        DolbyVisionProfile::Profile7
    } else if lower.contains("dvhe.08.04")
        || lower.contains("profile 8.4")
        || lower.contains("p8.4")
    {
        DolbyVisionProfile::Profile84
    } else if lower.contains("dvhe.08") || lower.contains("profile 8") || lower.contains("p8.1") {
        DolbyVisionProfile::Profile81
    } else {
        DolbyVisionProfile::Other
    }
}

pub fn inspect_color_pipeline(input: &ColorPipelineInput) -> ColorPathReport {
    let dv_label = match input.dv_profile {
        DolbyVisionProfile::None => "",
        DolbyVisionProfile::Profile5 => "Dolby Vision Profile 5 (IPTPQc2)",
        DolbyVisionProfile::Profile7 => "Dolby Vision Profile 7 (BL+EL+RPU)",
        DolbyVisionProfile::Profile81 => "Dolby Vision Profile 8.1 (HDR10 Base+RPU)",
        DolbyVisionProfile::Profile84 => "Dolby Vision Profile 8.4 (HLG Base+RPU)",
        DolbyVisionProfile::Other => "Dolby Vision",
    };

    let is_hdr = input.hdr_kind != HdrFormat::Sdr
        || input.dv_profile != DolbyVisionProfile::None
        || input.has_hdr10_plus_dynamic_meta;

    let source_summary = if !dv_label.is_empty() {
        format!("{dv_label} ({} / {})", input.primaries, input.transfer)
    } else if input.has_hdr10_plus_dynamic_meta || input.hdr_kind == HdrFormat::Hdr10Plus {
        format!("HDR10+ Dynamic ({} / PQ)", input.primaries)
    } else if input.hdr_kind == HdrFormat::Hdr10 {
        format!("HDR10 Static ({} / PQ)", input.primaries)
    } else if input.hdr_kind == HdrFormat::Hlg {
        format!("HLG ({} / HLG)", input.primaries)
    } else {
        format!("SDR ({} / {})", input.primaries, input.transfer)
    };

    let (actual_output_path, honest_dv_note) = if !is_hdr {
        ("SDR BT.709 direct output".to_string(), String::new())
    } else if input.dv_profile != DolbyVisionProfile::None {
        match (input.renderer, input.os_hdr_display_active) {
            (RendererKind::MpcVideoRenderer, true) => (
                "MPCVR DV RPU processing -> Windows HDR10 PQ passthrough".to_string(),
                "Windows desktop players output HDR10 PQ (not native HDMI DV signaling)"
                    .to_string(),
            ),
            (RendererKind::MpcVideoRenderer, false) => (
                "MPCVR DV RPU processing -> SDR BT.709 tone-mapping".to_string(),
                "Display HDR off; MPCVR tone-maps DV RPU cleanly to SDR".to_string(),
            ),
            _ => (
                "EVR fallback -> HDR10/SDR base layer only (no DV RPU)".to_string(),
                "Switch renderer to MPC Video Renderer for DV RPU processing".to_string(),
            ),
        }
    } else {
        match (input.renderer, input.os_hdr_display_active) {
            (RendererKind::MpcVideoRenderer, true) => (
                "MPCVR 10-bit HDR10/HLG passthrough (Windows OS HDR active)".to_string(),
                String::new(),
            ),
            (RendererKind::MpcVideoRenderer, false) => (
                "MPCVR HDR -> SDR BT.709 tone-mapping".to_string(),
                String::new(),
            ),
            _ => ("EVR fallback -> SDR output".to_string(), String::new()),
        }
    };

    ColorPathReport {
        source_summary,
        actual_output_path,
        honest_dv_note,
        subtitle_nit_cap_recommended: is_hdr && input.os_hdr_display_active,
        recommended_sub_nits: DEFAULT_HDR_SUB_NITS,
    }
}

pub fn pq_oetf(nits: f64) -> f64 {
    if !nits.is_finite() || nits <= 0.0 {
        return 0.0;
    }
    let y = (nits / 10_000.0).clamp(0.0, 1.0);
    let m1 = 2610.0 / 16384.0;
    let m2 = 2523.0 / 4096.0 * 128.0;
    let c1 = 3424.0 / 4096.0;
    let c2 = 2413.0 / 4096.0 * 32.0;
    let c3 = 2392.0 / 4096.0 * 32.0;
    let ym1 = y.powf(m1);
    ((c1 + c2 * ym1) / (1.0 + c3 * ym1))
        .powf(m2)
        .clamp(0.0, 1.0)
}

pub fn hdr_subtitle_brightness_byte(target_nits: u32) -> u8 {
    if target_nits == 0 {
        return 255;
    }
    let clamped = target_nits.clamp(MIN_HDR_SUB_NITS, MAX_HDR_SUB_NITS);
    let pq_target = pq_oetf(clamped as f64);
    let pq_white = pq_oetf(1000.0);
    let ratio = (pq_target / pq_white).clamp(0.42, 1.0);
    (ratio * 255.0).round().clamp(108.0, 255.0) as u8
}
