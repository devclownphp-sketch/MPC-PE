#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

static LOGGER: OnceLock<Mutex<LogState>> = OnceLock::new();

struct LogState {
    path: Option<PathBuf>,
}

fn default_log_path() -> Option<PathBuf> {
    let base_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())?;
    Some(base_dir.join("logs").join("mpc-be-stream.log"))
}

pub fn init_logger() {
    let _ = LOGGER.get_or_init(|| {
        Mutex::new(LogState {
            path: default_log_path(),
        })
    });
}

fn format_timestamp_utc() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = now.as_secs();
    let millis = now.subsec_millis();
    let days = (total_secs / 86_400) as i64;
    let secs_of_day = total_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn open_rotated_log(path: &Path) -> Option<File> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return None;
        }
        if meta.len() >= MAX_LOG_BYTES {
            let backup = path.with_extension("prev.log");
            if let Ok(bmeta) = fs::symlink_metadata(&backup) {
                if bmeta.file_type().is_symlink() {
                    return None;
                }
            }
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(path, backup);
        }
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}

pub fn log_action(component: &str, message: &str) {
    let lock = LOGGER.get_or_init(|| {
        Mutex::new(LogState {
            path: default_log_path(),
        })
    });
    let Ok(guard) = lock.lock() else {
        return;
    };
    let Some(path) = guard.path.as_ref() else {
        return;
    };
    let Some(mut file) = open_rotated_log(path) else {
        return;
    };
    let clean_msg = message.replace(['\r', '\n'], " ");
    let ts = format_timestamp_utc();
    let pid = std::process::id();
    let _ = writeln!(
        file,
        "[{ts}] [pid:{pid}] [stream-core:{component}] {clean_msg}"
    );
}
