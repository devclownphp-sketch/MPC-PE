#![forbid(unsafe_code)]

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

fn is_safe_json_path(path: &Path) -> bool {
    let raw_str = path.to_string_lossy();
    if raw_str.trim().is_empty() || raw_str.contains('\0') {
        return false;
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("json") => {}
        _ => return false,
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeSettings {
    pub schema_version: u32,
    pub seek_small_ms: u32,
    pub seek_med_ms: u32,
    pub seek_large_ms: u32,
    pub seek_coalesce_ms: u32,
    pub fast_seek_keyframe: bool,
    pub hud_visible: bool,
    pub hud_mask: u32,
    pub pink_accent_enabled: bool,
    pub yt_dlp_enabled: bool,
    pub yt_dlp_path: String,
    pub hot_start_min_secs: u64,
    pub hot_start_max_secs: u64,
    pub auto_update_check_days: u32,
    pub bass_redirect_cutoff_hz: u32,
    pub audio_normalize_matrix: bool,
    pub subtitle_delay_ms: i32,
    pub subtitle_scale_pct: u32,
}

impl Default for PeSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            seek_small_ms: 1000,
            seek_med_ms: 5000,
            seek_large_ms: 20000,
            seek_coalesce_ms: 35,
            fast_seek_keyframe: true,
            hud_visible: true,
            hud_mask: 0x1F,
            pink_accent_enabled: true,
            yt_dlp_enabled: false,
            yt_dlp_path: String::new(),
            hot_start_min_secs: 10,
            hot_start_max_secs: 100,
            auto_update_check_days: 7,
            bass_redirect_cutoff_hz: 120,
            audio_normalize_matrix: false,
            subtitle_delay_ms: 0,
            subtitle_scale_pct: 100,
        }
    }
}

impl PeSettings {
    pub fn clamped(mut self) -> Self {
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        self.seek_small_ms = self.seek_small_ms.clamp(100, 3_600_000);
        self.seek_med_ms = self.seek_med_ms.clamp(100, 3_600_000);
        self.seek_large_ms = self.seek_large_ms.clamp(100, 3_600_000);
        self.seek_coalesce_ms = self.seek_coalesce_ms.clamp(0, 500);
        self.hud_mask &= 0x1F;
        self.hot_start_min_secs = self.hot_start_min_secs.clamp(5, 600);
        self.hot_start_max_secs = self.hot_start_max_secs.clamp(self.hot_start_min_secs, 600);
        self.auto_update_check_days = self.auto_update_check_days.clamp(0, 365);
        self.bass_redirect_cutoff_hz = self.bass_redirect_cutoff_hz.clamp(40, 300);
        self.subtitle_delay_ms = self.subtitle_delay_ms.clamp(-60_000, 60_000);
        self.subtitle_scale_pct = self.subtitle_scale_pct.clamp(50, 300);
        if self.yt_dlp_path.len() > 1024 || self.yt_dlp_path.contains('\0') {
            self.yt_dlp_path.clear();
        }
        self
    }

    pub fn load_or_default(path: &Path) -> Self {
        if !is_safe_json_path(path) {
            return Self::default();
        }
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        if raw.len() > 256 * 1024 {
            return Self::default();
        }
        let Ok(parsed) = serde_json::from_str::<Self>(&raw) else {
            return Self::default();
        };
        parsed.clamped()
    }

    pub fn save_atomic(&self, path: &Path) -> Result<Self, String> {
        if !is_safe_json_path(path) {
            return Err("invalid or unsafe settings file path (must be a non-symlink .json file without '..')".to_string());
        }
        let normalized = self.clone().clamped();
        let bytes = serde_json::to_vec_pretty(&normalized)
            .map_err(|e| format!("failed to serialize settings: {e}"))?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create settings directory: {e}"))?;
            }
        }
        let tmp_path = path.with_extension("json.tmp");
        if let Ok(meta) = std::fs::symlink_metadata(&tmp_path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("refusing to write through symlink temp file".to_string());
            }
        }
        std::fs::write(&tmp_path, &bytes)
            .map_err(|e| format!("failed to write temporary settings file: {e}"))?;
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp_path, path)
            .map_err(|e| format!("failed to commit settings file: {e}"))?;
        Ok(normalized)
    }
}
