#![forbid(unsafe_code)]

pub mod engine;
pub mod shaders;

pub use engine::{
    AudioPresetHint, AutoProfileRule, BuiltinRuleKind, HdrToneMapHint, MediaProfileContext,
    ProfileRecommendation, ProfileRuleEngine, ProfileTag, ProfileTrigger, SubtitleFormatHint,
    evaluate_default_profile,
};
pub use shaders::{
    ShaderChainPlan, ShaderDirectoryReport, ShaderPreset, ShaderVerifyError,
    format_mpc_shader_list, shader_filename_from_label, validate_shader_label,
    verify_shader_directory,
};
