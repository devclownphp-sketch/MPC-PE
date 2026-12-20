#![forbid(unsafe_code)]

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const MANAGED_FILES: &[&str] = &[
    "mpc-pe64.exe",
    "mpc-be64.exe",
    "stream-core.exe",
    "pe_ffi.dll",
    "yt-dlp.exe",
    "mpciconlib.dll",
    "MPCBEShellExt64.dll",
    "MpcVideoRenderer64.ax",
    "start-player.cmd",
    "Authors.txt",
    "Authors mpc-hc team.txt",
    "LICENSE.txt",
    "THIRD_PARTY_LICENSES.txt",
    "README.md",
];

pub const MANAGED_DIRS: &[&str] = &["Shaders", "Shaders11", "logs"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallPlan {
    pub target_dir: PathBuf,
    pub files: Vec<String>,
    pub dirs: Vec<String>,
}

pub fn validate_target_dir(dir: &Path) -> Result<PathBuf, String> {
    if !dir.is_absolute() {
        return Err("install target directory must be absolute".to_string());
    }
    let raw = dir.to_string_lossy();
    if raw.chars().any(|c| c.is_control()) {
        return Err("install target directory contains control characters".to_string());
    }
    for comp in dir.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("install target directory must not contain parent traversal".to_string());
        }
    }
    if dir.parent().is_none() {
        return Err("refusing to use filesystem root as install directory".to_string());
    }
    if let Ok(meta) = fs::symlink_metadata(dir)
        && meta.file_type().is_symlink()
    {
        return Err("refusing symlink install target directory".to_string());
    }
    if dir.join(".git").exists() && dir.join("Cargo.toml").exists() {
        return Err(
            "refusing to overwrite source repository directory (contains .git and Cargo.toml)"
                .to_string(),
        );
    }
    Ok(dir.to_path_buf())
}

pub fn validate_relative_entry(entry: &str) -> Result<String, String> {
    let trimmed = entry.trim();
    if trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.starts_with('/')
    {
        return Err(format!("unsafe archive entry path: {entry}"));
    }
    let path = Path::new(trimmed);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(format!("blocked archive traversal component: {entry}")),
        }
    }
    Ok(trimmed.to_string())
}

pub fn build_default_install_plan(target_dir: &Path) -> Result<InstallPlan, String> {
    let validated = validate_target_dir(target_dir)?;
    Ok(InstallPlan {
        target_dir: validated,
        files: MANAGED_FILES.iter().map(|s| (*s).to_string()).collect(),
        dirs: MANAGED_DIRS.iter().map(|s| (*s).to_string()).collect(),
    })
}

pub fn remove_managed_files(target_dir: &Path) -> Result<usize, String> {
    let validated = validate_target_dir(target_dir)?;
    let mut removed = 0usize;
    for name in MANAGED_FILES {
        let p = validated.join(name);
        if let Ok(meta) = fs::symlink_metadata(&p)
            && !meta.file_type().is_symlink()
            && meta.is_file()
            && fs::remove_file(&p).is_ok()
        {
            removed += 1;
        }
    }
    for dir in MANAGED_DIRS {
        let p = validated.join(dir);
        if let Ok(meta) = fs::symlink_metadata(&p)
            && !meta.file_type().is_symlink()
            && meta.is_dir()
            && fs::remove_dir_all(&p).is_ok()
        {
            removed += 1;
        }
    }
    Ok(removed)
}
