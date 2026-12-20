#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

pub const MEDIA_EXTENSIONS: &[&str] = &[
    ".mkv", ".mp4", ".m4v", ".mov", ".avi", ".webm", ".ts", ".m2ts", ".mts", ".flv", ".wmv",
    ".mpg", ".mpeg", ".vob", ".3gp", ".mxf", ".ogm", ".ogv", ".rmvb", ".rm", ".divx", ".mp3",
    ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".wma", ".ac3", ".eac3", ".dts", ".mka",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOptions {
    pub target_dir: PathBuf,
    pub add_to_path: bool,
    pub register_assoc: bool,
    pub create_shortcuts: bool,
    pub fix_legacy_hklm: bool,
    pub launch_on_finish: bool,
    pub silent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliCommand {
    pub options: InstallOptions,
    pub help: bool,
    pub register_only: bool,
    pub fix_legacy_admin: bool,
    pub uninstall: bool,
    pub relaunch: bool,
    pub wait_pid: u32,
}

impl CliCommand {
    pub fn parse(args: &[String], default_dir: PathBuf) -> Self {
        let mut cmd = Self {
            options: InstallOptions {
                target_dir: default_dir,
                add_to_path: true,
                register_assoc: true,
                create_shortcuts: false,
                fix_legacy_hklm: false,
                launch_on_finish: true,
                silent: false,
            },
            help: false,
            register_only: false,
            fix_legacy_admin: false,
            uninstall: false,
            relaunch: false,
            wait_pid: 0,
        };

        let mut i = 1usize;
        while i < args.len() {
            let arg = args[i].as_str();
            if arg.eq_ignore_ascii_case("--silent") || arg.eq_ignore_ascii_case("/S") {
                cmd.options.silent = true;
            } else if arg == "--help" || arg == "-h" || arg == "/?" {
                cmd.help = true;
            } else if arg.eq_ignore_ascii_case("--register") {
                cmd.register_only = true;
            } else if arg.eq_ignore_ascii_case("--fix-legacy-admin") {
                cmd.fix_legacy_admin = true;
            } else if arg.eq_ignore_ascii_case("--uninstall") {
                cmd.uninstall = true;
            } else if arg.eq_ignore_ascii_case("--relaunch") {
                cmd.relaunch = true;
            } else if arg.eq_ignore_ascii_case("--wait-pid") && i + 1 < args.len() {
                i += 1;
                cmd.wait_pid = args[i].trim().parse::<u32>().unwrap_or(0);
            } else if arg.eq_ignore_ascii_case("--no-path") {
                cmd.options.add_to_path = false;
            } else if arg.eq_ignore_ascii_case("--shortcuts") {
                cmd.options.create_shortcuts = true;
            } else if arg.eq_ignore_ascii_case("--dir") && i + 1 < args.len() {
                i += 1;
                let trimmed = args[i].trim();
                if !trimmed.is_empty() {
                    cmd.options.target_dir = PathBuf::from(trimmed);
                }
            }
            i += 1;
        }

        cmd
    }
}

pub fn normalize_dir_no_slash(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    while s.len() > 3 && (s.ends_with('\\') || s.ends_with('/')) {
        s.pop();
    }
    s
}

pub fn update_path_env_string(current: &str, dir: &Path, add: bool) -> String {
    let clean_dir = normalize_dir_no_slash(&dir.to_string_lossy());
    let mut parts: Vec<String> = Vec::new();
    let mut found = false;

    for seg in current.split(';') {
        let trimmed = seg.trim();
        if trimmed.is_empty() {
            continue;
        }
        let norm_seg = normalize_dir_no_slash(trimmed);
        if norm_seg.eq_ignore_ascii_case(&clean_dir) {
            found = true;
            if add {
                parts.push(clean_dir.clone());
            }
        } else {
            parts.push(trimmed.to_string());
        }
    }

    if add && !found && !clean_dir.is_empty() {
        parts.push(clean_dir);
    }

    parts.join(";")
}

pub fn extract_binary_path_from_command(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix('"')
        && let Some(end_q) = rest.find('"')
    {
        return rest[..end_q].to_string();
    }
    let lower = s.to_ascii_lowercase();
    if let Some(pos) = lower.find(".exe") {
        return s[..pos + 4].to_string();
    }
    if let Some(pos) = lower.find(".dll") {
        return s[..pos + 4].to_string();
    }
    if let Some(comma) = s.find(',') {
        return s[..comma].to_string();
    }
    s.to_string()
}

pub fn is_stale_old_mpcbe_value(raw_value: &str) -> bool {
    let path_str = extract_binary_path_from_command(raw_value);
    if path_str.is_empty() {
        return false;
    }
    if !path_str.contains("MPC-BE.1.9.1.x64") && !path_str.contains("mpcbevideorender") {
        return false;
    }
    !Path::new(&path_str).exists()
}
