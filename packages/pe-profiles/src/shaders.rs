use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShaderPreset {
    #[default]
    Off,
    AnimeCrisp,
    Deband,
    CinemaSharpen,
}

const ALL_PRESETS: [ShaderPreset; 4] = [
    ShaderPreset::Off,
    ShaderPreset::AnimeCrisp,
    ShaderPreset::Deband,
    ShaderPreset::CinemaSharpen,
];

impl ShaderPreset {
    pub fn all() -> &'static [ShaderPreset] {
        &ALL_PRESETS
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::AnimeCrisp => "anime_crisp",
            Self::Deband => "deband",
            Self::CinemaSharpen => "cinema_sharpen",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::AnimeCrisp => "Anime Crisp",
            Self::Deband => "Deband",
            Self::CinemaSharpen => "Cinema Sharpen",
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match normalized.as_str() {
            "off" | "none" | "disabled" => Some(Self::Off),
            "anime_crisp" | "anime" => Some(Self::AnimeCrisp),
            "deband" | "debanding" => Some(Self::Deband),
            "cinema_sharpen" | "cinema" | "sharpen" => Some(Self::CinemaSharpen),
            _ => None,
        }
    }

    pub fn plan(self) -> ShaderChainPlan {
        match self {
            Self::Off => ShaderChainPlan {
                preset: Self::Off,
                display_name: self.display_name().to_string(),
                description: "Bypass all custom HLSL pixel shaders for unmodified reference output."
                    .to_string(),
                pre_resize_labels: Vec::new(),
                post_resize_labels: Vec::new(),
                d3d11_post_scale_labels: Vec::new(),
            },
            Self::AnimeCrisp => ShaderChainPlan {
                preset: Self::AnimeCrisp,
                display_name: self.display_name().to_string(),
                description: "Smooths cel-shaded gradient banding and crisps anime line art without harsh halos."
                    .to_string(),
                pre_resize_labels: vec!["Debanding".to_string()],
                post_resize_labels: vec!["Edge sharpen".to_string(), "LumaSharpen".to_string()],
                d3d11_post_scale_labels: vec![
                    "Debanding".to_string(),
                    "Edge sharpen".to_string(),
                    "LumaSharpen".to_string(),
                ],
            },
            Self::Deband => ShaderChainPlan {
                preset: Self::Deband,
                display_name: self.display_name().to_string(),
                description: "Reduces compression banding and posterization in dark scenes and smooth gradients."
                    .to_string(),
                pre_resize_labels: vec!["Debanding".to_string()],
                post_resize_labels: Vec::new(),
                d3d11_post_scale_labels: vec!["Debanding".to_string()],
            },
            Self::CinemaSharpen => ShaderChainPlan {
                preset: Self::CinemaSharpen,
                display_name: self.display_name().to_string(),
                description: "Enhances live-action film micro-contrast and edge clarity with adaptive anti-ringing."
                    .to_string(),
                pre_resize_labels: Vec::new(),
                post_resize_labels: vec!["Adaptive sharpen".to_string()],
                d3d11_post_scale_labels: vec!["Adaptive sharpen".to_string()],
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderChainPlan {
    pub preset: ShaderPreset,
    pub display_name: String,
    pub description: String,
    pub pre_resize_labels: Vec<String>,
    pub post_resize_labels: Vec<String>,
    pub d3d11_post_scale_labels: Vec<String>,
}

impl ShaderChainPlan {
    pub fn is_active(&self) -> bool {
        !self.pre_resize_labels.is_empty()
            || !self.post_resize_labels.is_empty()
            || !self.d3d11_post_scale_labels.is_empty()
    }

    pub fn unique_labels(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for label in self
            .pre_resize_labels
            .iter()
            .chain(self.post_resize_labels.iter())
            .chain(self.d3d11_post_scale_labels.iter())
        {
            let s = label.as_str();
            if seen.insert(s) {
                out.push(s);
            }
        }
        out
    }

    pub fn unique_shader_files(&self) -> Vec<String> {
        self.unique_labels()
            .into_iter()
            .filter_map(|label| shader_filename_from_label(label).ok())
            .collect()
    }

    pub fn pre_resize_ini(&self) -> String {
        format_mpc_shader_list(&self.pre_resize_labels)
    }

    pub fn post_resize_ini(&self) -> String {
        format_mpc_shader_list(&self.post_resize_labels)
    }

    pub fn d3d11_post_scale_ini(&self) -> String {
        format_mpc_shader_list(&self.d3d11_post_scale_labels)
    }
}

pub fn format_mpc_shader_list<S: AsRef<str>>(labels: &[S]) -> String {
    if labels.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for label in labels {
        let trimmed = label.as_ref().trim();
        if !trimmed.is_empty() {
            out.push_str(trimmed);
            out.push('|');
        }
    }
    out
}

pub fn validate_shader_label(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return false;
    }
    if trimmed == "." || trimmed == ".." || trimmed.contains("..") {
        return false;
    }
    if trimmed
        .chars()
        .any(|c| c == '/' || c == '\\' || c == ':' || c == '|' || c == '\0' || c.is_control())
    {
        return false;
    }
    !trimmed.to_ascii_lowercase().ends_with(".hlsl")
}

pub fn shader_filename_from_label(label: &str) -> Result<String, ShaderVerifyError> {
    if !validate_shader_label(label) {
        return Err(ShaderVerifyError::InvalidShaderLabel(label.to_string()));
    }
    Ok(format!("{}.hlsl", label.trim()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderVerifyError {
    InvalidDirectoryPath(String),
    DirectoryNotFound(String),
    InvalidShaderLabel(String),
}

impl fmt::Display for ShaderVerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDirectoryPath(p) => {
                write!(f, "invalid or unsafe shader directory path: {p}")
            }
            Self::DirectoryNotFound(p) => write!(f, "shader directory does not exist: {p}"),
            Self::InvalidShaderLabel(l) => write!(f, "invalid shader label: {l}"),
        }
    }
}

impl std::error::Error for ShaderVerifyError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderDirectoryReport {
    pub preset: ShaderPreset,
    pub verified_files: Vec<String>,
    pub missing_files: Vec<String>,
}

impl ShaderDirectoryReport {
    pub fn is_complete(&self) -> bool {
        self.missing_files.is_empty()
    }
}

fn is_safe_directory_path(dir: &Path) -> bool {
    let raw = dir.to_string_lossy();
    if raw.trim().is_empty() || raw.contains('\0') {
        return false;
    }
    !dir.components()
        .any(|component| matches!(component, Component::ParentDir))
}

pub fn verify_shader_directory(
    plan: &ShaderChainPlan,
    shaders_dir: &Path,
) -> Result<ShaderDirectoryReport, ShaderVerifyError> {
    if !is_safe_directory_path(shaders_dir) {
        return Err(ShaderVerifyError::InvalidDirectoryPath(
            shaders_dir.to_string_lossy().into_owned(),
        ));
    }

    let dir_meta = fs::symlink_metadata(shaders_dir).map_err(|_| {
        ShaderVerifyError::DirectoryNotFound(shaders_dir.to_string_lossy().into_owned())
    })?;
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return Err(ShaderVerifyError::InvalidDirectoryPath(
            shaders_dir.to_string_lossy().into_owned(),
        ));
    }

    let mut verified_files = Vec::new();
    let mut missing_files = Vec::new();

    for label in plan.unique_labels() {
        let filename = shader_filename_from_label(label)?;
        let candidate = shaders_dir.join(&filename);
        match fs::symlink_metadata(&candidate) {
            Ok(meta) if !meta.file_type().is_symlink() && meta.is_file() => {
                verified_files.push(filename);
            }
            _ => {
                missing_files.push(filename);
            }
        }
    }

    Ok(ShaderDirectoryReport {
        preset: plan.preset,
        verified_files,
        missing_files,
    })
}
