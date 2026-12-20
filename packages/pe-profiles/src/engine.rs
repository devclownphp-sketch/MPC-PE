use pe_types::{
    ColorPrimaries, ColorRange, ColorTransfer, HdrMetadataKind, MediaContainer, MediaResolution,
};
use serde::{Deserialize, Serialize};

use crate::shaders::{ShaderChainPlan, ShaderPreset};

mod serde_pe {
    use pe_types::{
        ColorPrimaries, ColorRange, ColorTransfer, HdrMetadataKind, MediaContainer, MediaResolution,
    };
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct ResolutionRepr {
        width: u32,
        height: u32,
    }

    pub mod resolution {
        use super::*;

        pub fn serialize<S: Serializer>(val: &MediaResolution, ser: S) -> Result<S::Ok, S::Error> {
            ResolutionRepr {
                width: val.width,
                height: val.height,
            }
            .serialize(ser)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<MediaResolution, D::Error> {
            let repr = ResolutionRepr::deserialize(de)?;
            Ok(MediaResolution::new(repr.width, repr.height))
        }
    }

    pub mod container {
        use super::*;

        pub fn serialize<S: Serializer>(val: &MediaContainer, ser: S) -> Result<S::Ok, S::Error> {
            let label = match val {
                MediaContainer::Unknown => "Unknown",
                MediaContainer::Matroska => "Matroska",
                MediaContainer::WebM => "WebM",
                MediaContainer::Mp4 => "Mp4",
                MediaContainer::Mov => "Mov",
                MediaContainer::Avi => "Avi",
                MediaContainer::MpegTs => "MpegTs",
                MediaContainer::MpegPs => "MpegPs",
                MediaContainer::Flv => "Flv",
                MediaContainer::Ogg => "Ogg",
                MediaContainer::Wav => "Wav",
                MediaContainer::Flac => "Flac",
                MediaContainer::Hls => "Hls",
                MediaContainer::Dash => "Dash",
            };
            ser.serialize_str(label)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<MediaContainer, D::Error> {
            let raw = String::deserialize(de)?;
            match raw.as_str() {
                "Unknown" => Ok(MediaContainer::Unknown),
                "Matroska" => Ok(MediaContainer::Matroska),
                "WebM" => Ok(MediaContainer::WebM),
                "Mp4" => Ok(MediaContainer::Mp4),
                "Mov" => Ok(MediaContainer::Mov),
                "Avi" => Ok(MediaContainer::Avi),
                "MpegTs" => Ok(MediaContainer::MpegTs),
                "MpegPs" => Ok(MediaContainer::MpegPs),
                "Flv" => Ok(MediaContainer::Flv),
                "Ogg" => Ok(MediaContainer::Ogg),
                "Wav" => Ok(MediaContainer::Wav),
                "Flac" => Ok(MediaContainer::Flac),
                "Hls" => Ok(MediaContainer::Hls),
                "Dash" => Ok(MediaContainer::Dash),
                other => Err(serde::de::Error::custom(format!(
                    "unknown MediaContainer: {other}"
                ))),
            }
        }
    }

    pub mod hdr_kind {
        use super::*;

        pub fn serialize<S: Serializer>(val: &HdrMetadataKind, ser: S) -> Result<S::Ok, S::Error> {
            let label = match val {
                HdrMetadataKind::Sdr => "Sdr",
                HdrMetadataKind::Hdr10 => "Hdr10",
                HdrMetadataKind::Hdr10Plus => "Hdr10Plus",
                HdrMetadataKind::Hlg => "Hlg",
                HdrMetadataKind::DolbyVision => "DolbyVision",
            };
            ser.serialize_str(label)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<HdrMetadataKind, D::Error> {
            let raw = String::deserialize(de)?;
            match raw.as_str() {
                "Sdr" => Ok(HdrMetadataKind::Sdr),
                "Hdr10" => Ok(HdrMetadataKind::Hdr10),
                "Hdr10Plus" => Ok(HdrMetadataKind::Hdr10Plus),
                "Hlg" => Ok(HdrMetadataKind::Hlg),
                "DolbyVision" => Ok(HdrMetadataKind::DolbyVision),
                other => Err(serde::de::Error::custom(format!(
                    "unknown HdrMetadataKind: {other}"
                ))),
            }
        }
    }

    pub mod color_transfer {
        use super::*;

        pub fn serialize<S: Serializer>(val: &ColorTransfer, ser: S) -> Result<S::Ok, S::Error> {
            let label = match val {
                ColorTransfer::Unknown => "Unknown",
                ColorTransfer::Bt709 => "Bt709",
                ColorTransfer::PqSmpte2084 => "PqSmpte2084",
                ColorTransfer::HlgStdB67 => "HlgStdB67",
                ColorTransfer::Bt2020_10 => "Bt2020_10",
                ColorTransfer::Bt2020_12 => "Bt2020_12",
                ColorTransfer::Srgb => "Srgb",
            };
            ser.serialize_str(label)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<ColorTransfer, D::Error> {
            let raw = String::deserialize(de)?;
            match raw.as_str() {
                "Unknown" => Ok(ColorTransfer::Unknown),
                "Bt709" => Ok(ColorTransfer::Bt709),
                "PqSmpte2084" => Ok(ColorTransfer::PqSmpte2084),
                "HlgStdB67" => Ok(ColorTransfer::HlgStdB67),
                "Bt2020_10" => Ok(ColorTransfer::Bt2020_10),
                "Bt2020_12" => Ok(ColorTransfer::Bt2020_12),
                "Srgb" => Ok(ColorTransfer::Srgb),
                other => Err(serde::de::Error::custom(format!(
                    "unknown ColorTransfer: {other}"
                ))),
            }
        }
    }

    pub mod color_primaries {
        use super::*;

        pub fn serialize<S: Serializer>(val: &ColorPrimaries, ser: S) -> Result<S::Ok, S::Error> {
            let label = match val {
                ColorPrimaries::Unknown => "Unknown",
                ColorPrimaries::Bt601 => "Bt601",
                ColorPrimaries::Bt709 => "Bt709",
                ColorPrimaries::Bt2020 => "Bt2020",
                ColorPrimaries::DciP3 => "DciP3",
            };
            ser.serialize_str(label)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<ColorPrimaries, D::Error> {
            let raw = String::deserialize(de)?;
            match raw.as_str() {
                "Unknown" => Ok(ColorPrimaries::Unknown),
                "Bt601" => Ok(ColorPrimaries::Bt601),
                "Bt709" => Ok(ColorPrimaries::Bt709),
                "Bt2020" => Ok(ColorPrimaries::Bt2020),
                "DciP3" => Ok(ColorPrimaries::DciP3),
                other => Err(serde::de::Error::custom(format!(
                    "unknown ColorPrimaries: {other}"
                ))),
            }
        }
    }

    pub mod color_range {
        use super::*;

        pub fn serialize<S: Serializer>(val: &ColorRange, ser: S) -> Result<S::Ok, S::Error> {
            let label = match val {
                ColorRange::Unknown => "Unknown",
                ColorRange::Limited => "Limited",
                ColorRange::Full => "Full",
            };
            ser.serialize_str(label)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<ColorRange, D::Error> {
            let raw = String::deserialize(de)?;
            match raw.as_str() {
                "Unknown" => Ok(ColorRange::Unknown),
                "Limited" => Ok(ColorRange::Limited),
                "Full" => Ok(ColorRange::Full),
                other => Err(serde::de::Error::custom(format!(
                    "unknown ColorRange: {other}"
                ))),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubtitleFormatHint {
    #[default]
    None,
    Srt,
    Ass,
    Ssa,
    Vtt,
    Pgs,
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioPresetHint {
    #[default]
    Flat,
    Cinema,
    NightDialogue,
    BassBoost,
    VocalClarity,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HdrToneMapHint {
    #[default]
    NoneOrSdr,
    PassthroughOrAuto,
    ToneMapToSdr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProfileTag {
    Hdr,
    Anime,
    FourK,
    NightAudio,
    Cinema,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuiltinRuleKind {
    Hdr,
    Anime,
    FourK,
    NightAudio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaProfileContext {
    pub title_or_filename: String,
    #[serde(with = "serde_pe::container")]
    pub container: MediaContainer,
    #[serde(with = "serde_pe::resolution")]
    pub resolution: MediaResolution,
    #[serde(with = "serde_pe::hdr_kind")]
    pub hdr_kind: HdrMetadataKind,
    #[serde(with = "serde_pe::color_transfer")]
    pub color_transfer: ColorTransfer,
    #[serde(with = "serde_pe::color_primaries")]
    pub color_primaries: ColorPrimaries,
    #[serde(with = "serde_pe::color_range")]
    pub color_range: ColorRange,
    pub audio_track_count: u16,
    pub audio_channels: u16,
    pub subtitle_format: SubtitleFormatHint,
    pub subtitle_track_count: u16,
    pub local_hour: Option<u8>,
    pub night_audio_preferred: bool,
}

impl Default for MediaProfileContext {
    fn default() -> Self {
        Self {
            title_or_filename: String::new(),
            container: MediaContainer::Unknown,
            resolution: MediaResolution::new(0, 0),
            hdr_kind: HdrMetadataKind::Sdr,
            color_transfer: ColorTransfer::Unknown,
            color_primaries: ColorPrimaries::Unknown,
            color_range: ColorRange::Unknown,
            audio_track_count: 0,
            audio_channels: 0,
            subtitle_format: SubtitleFormatHint::None,
            subtitle_track_count: 0,
            local_hour: None,
            night_audio_preferred: false,
        }
    }
}

impl MediaProfileContext {
    pub fn has_hdr_signal(&self) -> bool {
        !matches!(self.hdr_kind, HdrMetadataKind::Sdr)
            || matches!(
                self.color_transfer,
                ColorTransfer::PqSmpte2084 | ColorTransfer::HlgStdB67
            )
            || matches!(self.color_primaries, ColorPrimaries::Bt2020)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileTrigger {
    KeywordInTitle(String),
    ContainerIs(#[serde(with = "serde_pe::container")] MediaContainer),
    MinWidth(u32),
    MinHeight(u32),
    Is4kOrHigher,
    IsHdr,
    HdrKindIs(#[serde(with = "serde_pe::hdr_kind")] HdrMetadataKind),
    SubtitleFormatIs(SubtitleFormatHint),
    MinAudioChannels(u16),
    HourWindow { start_hour: u8, end_hour: u8 },
    NightPreferred,
}

impl ProfileTrigger {
    fn matches(&self, ctx: &MediaProfileContext) -> bool {
        match self {
            Self::KeywordInTitle(keyword) => {
                let needle = keyword.trim().to_ascii_lowercase();
                if needle.is_empty() {
                    return false;
                }
                ctx.title_or_filename.to_ascii_lowercase().contains(&needle)
            }
            Self::ContainerIs(container) => ctx.container == *container,
            Self::MinWidth(min_w) => ctx.resolution.width >= *min_w,
            Self::MinHeight(min_h) => ctx.resolution.height >= *min_h,
            Self::Is4kOrHigher => ctx.resolution.is_4k_or_higher(),
            Self::IsHdr => ctx.has_hdr_signal(),
            Self::HdrKindIs(kind) => ctx.hdr_kind == *kind,
            Self::SubtitleFormatIs(fmt) => ctx.subtitle_format == *fmt,
            Self::MinAudioChannels(min_ch) => ctx.audio_channels >= *min_ch,
            Self::HourWindow {
                start_hour,
                end_hour,
            } => {
                let Some(hour) = ctx.local_hour else {
                    return false;
                };
                if hour >= 24 || *start_hour >= 24 || *end_hour >= 24 {
                    return false;
                }
                if *start_hour <= *end_hour {
                    hour >= *start_hour && hour <= *end_hour
                } else {
                    hour >= *start_hour || hour <= *end_hour
                }
            }
            Self::NightPreferred => ctx.night_audio_preferred,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoProfileRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub priority: i32,
    pub tag: ProfileTag,
    pub match_all: bool,
    pub triggers: Vec<ProfileTrigger>,
    pub shader_preset: Option<ShaderPreset>,
    pub audio_preset: Option<AudioPresetHint>,
    pub night_mode: Option<bool>,
    pub hdr_passthrough: Option<bool>,
    pub tone_mapping_hint: Option<HdrToneMapHint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRecommendation {
    pub matched_rule_ids: Vec<String>,
    pub matched_tags: Vec<ProfileTag>,
    pub shader_preset: ShaderPreset,
    pub shader_plan: ShaderChainPlan,
    pub audio_preset: AudioPresetHint,
    pub night_mode_recommended: bool,
    pub hdr_passthrough_recommended: bool,
    pub tone_mapping_hint: HdrToneMapHint,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct BuiltinRuleConfig {
    kind: BuiltinRuleKind,
    id: String,
    enabled: bool,
    priority: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRuleEngine {
    builtins: Vec<BuiltinRuleConfig>,
    custom_rules: Vec<AutoProfileRule>,
}

impl Default for ProfileRuleEngine {
    fn default() -> Self {
        Self::new_with_builtins()
    }
}

const ANIME_RELEASE_TAGS: [&str; 11] = [
    "[subsplease]",
    "[horriblesubs]",
    "[ember]",
    "[erai-raws]",
    "[judas]",
    "[commie]",
    "[asw]",
    "[yameii]",
    "[varyg]",
    "[golumpa]",
    "[toonshub]",
];

fn tokenize_ascii_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn detect_hdr(ctx: &MediaProfileContext) -> Option<String> {
    if !matches!(ctx.hdr_kind, HdrMetadataKind::Sdr) {
        return Some(format!("HDR metadata detected ({:?})", ctx.hdr_kind));
    }
    if matches!(
        ctx.color_transfer,
        ColorTransfer::PqSmpte2084 | ColorTransfer::HlgStdB67
    ) {
        return Some(format!("HDR transfer curve ({:?})", ctx.color_transfer));
    }
    if matches!(ctx.color_primaries, ColorPrimaries::Bt2020) {
        return Some("BT.2020 wide color primaries detected".to_string());
    }
    None
}

fn detect_anime(ctx: &MediaProfileContext) -> Option<String> {
    let lower = ctx.title_or_filename.trim().to_ascii_lowercase();
    for tag in ANIME_RELEASE_TAGS {
        if lower.contains(tag) {
            return Some(format!("Anime release tag matched ({tag})"));
        }
    }

    let words = tokenize_ascii_words(&lower);
    if words.iter().any(|w| w == "anime") {
        return Some("Anime keyword matched in title".to_string());
    }
    if words.iter().any(|w| w == "hi10p" || w == "hi10") {
        return Some("Hi10P anime encode marker matched".to_string());
    }

    if matches!(
        ctx.subtitle_format,
        SubtitleFormatHint::Ass | SubtitleFormatHint::Ssa
    ) {
        return Some("Styled ASS/SSA subtitles detected".to_string());
    }

    if lower.ends_with(".ass")
        || lower.ends_with(".ssa")
        || lower.contains(".ass.")
        || lower.contains(".ssa.")
        || lower.contains("[ass]")
        || lower.contains("[ssa]")
    {
        return Some("ASS/SSA subtitle marker in filename".to_string());
    }

    let has_10bit_token = words.iter().any(|w| w == "10bit") || lower.contains("10-bit");
    if has_10bit_token && !ctx.has_hdr_signal() && !ctx.resolution.is_4k_or_higher() {
        return Some("SDR 10-bit encode heuristic matched".to_string());
    }

    None
}

fn detect_four_k(ctx: &MediaProfileContext) -> Option<String> {
    if ctx.resolution.is_4k_or_higher() {
        Some(format!(
            "4K+ resolution detected ({}x{})",
            ctx.resolution.width, ctx.resolution.height
        ))
    } else {
        None
    }
}

fn is_night_hour(hour: u8) -> bool {
    hour < 24 && !(6..22).contains(&hour)
}

fn detect_night_audio(ctx: &MediaProfileContext) -> Option<String> {
    if ctx.night_audio_preferred {
        return Some("User night-audio preference enabled".to_string());
    }
    if let Some(hour) = ctx.local_hour
        && is_night_hour(hour)
    {
        return Some(format!("Late-night playback hour ({hour:02}:00)"));
    }
    None
}

struct MatchedAction {
    id: String,
    priority: i32,
    is_custom: bool,
    tag: ProfileTag,
    reason: String,
    shader_preset: Option<ShaderPreset>,
    audio_preset: Option<AudioPresetHint>,
    night_mode: Option<bool>,
    hdr_passthrough: Option<bool>,
    tone_mapping_hint: Option<HdrToneMapHint>,
}

impl ProfileRuleEngine {
    pub fn new_with_builtins() -> Self {
        Self {
            builtins: vec![
                BuiltinRuleConfig {
                    kind: BuiltinRuleKind::Hdr,
                    id: "builtin.hdr".to_string(),
                    enabled: true,
                    priority: 220,
                },
                BuiltinRuleConfig {
                    kind: BuiltinRuleKind::Anime,
                    id: "builtin.anime".to_string(),
                    enabled: true,
                    priority: 200,
                },
                BuiltinRuleConfig {
                    kind: BuiltinRuleKind::FourK,
                    id: "builtin.4k".to_string(),
                    enabled: true,
                    priority: 180,
                },
                BuiltinRuleConfig {
                    kind: BuiltinRuleKind::NightAudio,
                    id: "builtin.night_audio".to_string(),
                    enabled: true,
                    priority: 160,
                },
            ],
            custom_rules: Vec::new(),
        }
    }

    pub fn empty() -> Self {
        Self {
            builtins: Vec::new(),
            custom_rules: Vec::new(),
        }
    }

    pub fn set_builtin_enabled(&mut self, kind: BuiltinRuleKind, enabled: bool) -> bool {
        if let Some(rule) = self.builtins.iter_mut().find(|r| r.kind == kind) {
            rule.enabled = enabled;
            true
        } else {
            false
        }
    }

    pub fn is_builtin_enabled(&self, kind: BuiltinRuleKind) -> bool {
        self.builtins
            .iter()
            .find(|r| r.kind == kind)
            .is_some_and(|r| r.enabled)
    }

    pub fn add_rule(&mut self, rule: AutoProfileRule) {
        self.upsert_rule(rule);
    }

    pub fn upsert_rule(&mut self, rule: AutoProfileRule) {
        if let Some(existing) = self.custom_rules.iter_mut().find(|r| r.id == rule.id) {
            *existing = rule;
        } else {
            self.custom_rules.push(rule);
        }
    }

    pub fn remove_rule(&mut self, id: &str) -> bool {
        let before = self.custom_rules.len();
        self.custom_rules.retain(|r| r.id != id);
        self.custom_rules.len() != before
    }

    pub fn set_rule_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if let Some(rule) = self.custom_rules.iter_mut().find(|r| r.id == id) {
            rule.enabled = enabled;
            return true;
        }
        if let Some(builtin) = self.builtins.iter_mut().find(|r| r.id == id) {
            builtin.enabled = enabled;
            return true;
        }
        false
    }

    pub fn custom_rules(&self) -> &[AutoProfileRule] {
        &self.custom_rules
    }

    pub fn evaluate(&self, ctx: &MediaProfileContext) -> ProfileRecommendation {
        let mut matched: Vec<MatchedAction> = Vec::new();

        for builtin in &self.builtins {
            if !builtin.enabled {
                continue;
            }
            match builtin.kind {
                BuiltinRuleKind::Hdr => {
                    if let Some(reason) = detect_hdr(ctx) {
                        matched.push(MatchedAction {
                            id: builtin.id.clone(),
                            priority: builtin.priority,
                            is_custom: false,
                            tag: ProfileTag::Hdr,
                            reason,
                            shader_preset: Some(ShaderPreset::Off),
                            audio_preset: None,
                            night_mode: None,
                            hdr_passthrough: Some(true),
                            tone_mapping_hint: Some(HdrToneMapHint::PassthroughOrAuto),
                        });
                    }
                }
                BuiltinRuleKind::Anime => {
                    if let Some(reason) = detect_anime(ctx) {
                        matched.push(MatchedAction {
                            id: builtin.id.clone(),
                            priority: builtin.priority,
                            is_custom: false,
                            tag: ProfileTag::Anime,
                            reason,
                            shader_preset: Some(ShaderPreset::AnimeCrisp),
                            audio_preset: None,
                            night_mode: None,
                            hdr_passthrough: None,
                            tone_mapping_hint: None,
                        });
                    }
                }
                BuiltinRuleKind::FourK => {
                    if let Some(reason) = detect_four_k(ctx) {
                        matched.push(MatchedAction {
                            id: builtin.id.clone(),
                            priority: builtin.priority,
                            is_custom: false,
                            tag: ProfileTag::FourK,
                            reason,
                            shader_preset: Some(ShaderPreset::Off),
                            audio_preset: None,
                            night_mode: None,
                            hdr_passthrough: None,
                            tone_mapping_hint: None,
                        });
                    }
                }
                BuiltinRuleKind::NightAudio => {
                    if let Some(reason) = detect_night_audio(ctx) {
                        matched.push(MatchedAction {
                            id: builtin.id.clone(),
                            priority: builtin.priority,
                            is_custom: false,
                            tag: ProfileTag::NightAudio,
                            reason,
                            shader_preset: None,
                            audio_preset: Some(AudioPresetHint::NightDialogue),
                            night_mode: Some(true),
                            hdr_passthrough: None,
                            tone_mapping_hint: None,
                        });
                    }
                }
            }
        }

        for rule in &self.custom_rules {
            if !rule.enabled || rule.triggers.is_empty() {
                continue;
            }
            let is_match = if rule.match_all {
                rule.triggers.iter().all(|t| t.matches(ctx))
            } else {
                rule.triggers.iter().any(|t| t.matches(ctx))
            };
            if is_match {
                matched.push(MatchedAction {
                    id: rule.id.clone(),
                    priority: rule.priority,
                    is_custom: true,
                    tag: rule.tag,
                    reason: format!("Custom rule '{}' matched", rule.name),
                    shader_preset: rule.shader_preset,
                    audio_preset: rule.audio_preset,
                    night_mode: rule.night_mode,
                    hdr_passthrough: rule.hdr_passthrough,
                    tone_mapping_hint: rule.tone_mapping_hint,
                });
            }
        }

        matched.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| b.is_custom.cmp(&a.is_custom))
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut shader_preset: Option<ShaderPreset> = None;
        let mut audio_preset: Option<AudioPresetHint> = None;
        let mut night_mode: Option<bool> = None;
        let mut hdr_passthrough: Option<bool> = None;
        let mut tone_mapping_hint: Option<HdrToneMapHint> = None;

        let mut matched_rule_ids = Vec::with_capacity(matched.len());
        let mut matched_tags = Vec::new();
        let mut reasons = Vec::with_capacity(matched.len());

        for item in matched {
            matched_rule_ids.push(item.id);
            if !matched_tags.contains(&item.tag) {
                matched_tags.push(item.tag);
            }
            reasons.push(item.reason);

            if shader_preset.is_none() {
                shader_preset = item.shader_preset;
            }
            if audio_preset.is_none() {
                audio_preset = item.audio_preset;
            }
            if night_mode.is_none() {
                night_mode = item.night_mode;
            }
            if hdr_passthrough.is_none() {
                hdr_passthrough = item.hdr_passthrough;
            }
            if tone_mapping_hint.is_none() {
                tone_mapping_hint = item.tone_mapping_hint;
            }
        }

        let resolved_shader = shader_preset.unwrap_or(ShaderPreset::Off);

        ProfileRecommendation {
            matched_rule_ids,
            matched_tags,
            shader_preset: resolved_shader,
            shader_plan: resolved_shader.plan(),
            audio_preset: audio_preset.unwrap_or(AudioPresetHint::Flat),
            night_mode_recommended: night_mode.unwrap_or(false),
            hdr_passthrough_recommended: hdr_passthrough.unwrap_or(false),
            tone_mapping_hint: tone_mapping_hint.unwrap_or(HdrToneMapHint::NoneOrSdr),
            reasons,
        }
    }
}

pub fn evaluate_default_profile(ctx: &MediaProfileContext) -> ProfileRecommendation {
    ProfileRuleEngine::new_with_builtins().evaluate(ctx)
}
