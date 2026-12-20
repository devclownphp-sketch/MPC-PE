#![forbid(unsafe_code)]

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

pub const LIBRARY_SCHEMA_VERSION: u32 = 1;
pub const MAX_LIBRARY_ENTRIES: usize = 500;
pub const MAX_BOOKMARKS_PER_ENTRY: usize = 100;
pub const MAX_LOOPS_PER_ENTRY: usize = 32;
pub const MAX_LIBRARY_FILE_BYTES: u64 = 8 * 1024 * 1024;

const MAX_LOCAL_PATH_BYTES: usize = 4096;
const MAX_ITEM_NAME_CHARS: usize = 128;

const NETWORK_SCHEME_PREFIXES: &[&str] = &[
    "http://", "https://", "rtsp://", "rtsps://", "rtmp://", "rtmps://", "mms://", "mmsh://",
    "mmst://", "ftp://", "ftps://", "magnet:",
];

fn has_uri_authority_scheme(normalized_lower: &str) -> bool {
    let Some((scheme, _)) = normalized_lower.split_once("://") else {
        return false;
    };
    let bytes = scheme.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

pub fn is_private_or_network_uri(path_or_url: &str) -> bool {
    let trimmed = path_or_url.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('?') {
        return true;
    }
    let normalized = trimmed.replace('\\', "/").to_ascii_lowercase();
    if NETWORK_SCHEME_PREFIXES
        .iter()
        .any(|prefix| normalized.starts_with(prefix))
    {
        return true;
    }
    has_uri_authority_scheme(&normalized)
}

fn is_storable_local_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_LOCAL_PATH_BYTES
        || trimmed.chars().any(char::is_control)
    {
        return false;
    }
    !is_private_or_network_uri(trimmed)
}

fn sanitize_name(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut char_count = 0usize;
    for ch in raw.chars() {
        if char_count >= MAX_ITEM_NAME_CHARS {
            break;
        }
        if matches!(ch, '\n' | '\r' | '\t') {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
                char_count += 1;
            }
        } else if !ch.is_control() {
            out.push(ch);
            char_count += 1;
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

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
    if matches!(
        std::fs::symlink_metadata(path),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file()
    ) {
        return false;
    }
    true
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneBookmark {
    pub name: String,
    pub position_ms: u64,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAbLoop {
    pub name: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchLaterState {
    pub audio_track: i32,
    pub sub_track: i32,
    pub audio_delay_ms: i32,
    pub sub_delay_ms: i32,
    pub eq_preset: i32,
    pub speed_rate_x100: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaLibraryEntry {
    pub path: String,
    pub last_position_ms: u64,
    pub duration_ms: u64,
    pub play_count: u32,
    pub updated_at_ms: u64,
    pub bookmarks: Vec<SceneBookmark>,
    pub loops: Vec<SavedAbLoop>,
    pub watch_later: Option<WatchLaterState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeLibrary {
    pub schema_version: u32,
    pub entries: Vec<MediaLibraryEntry>,
}

impl Default for PeLibrary {
    fn default() -> Self {
        Self {
            schema_version: LIBRARY_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

impl PeLibrary {
    fn evict_oldest_entry(&mut self) {
        while self.entries.len() >= MAX_LIBRARY_ENTRIES {
            let Some((oldest_idx, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(idx, entry)| (entry.updated_at_ms, *idx))
            else {
                break;
            };
            self.entries.remove(oldest_idx);
        }
    }

    fn ensure_entry_index(&mut self, clean_path: &str, now_ms: u64) -> usize {
        if let Some(idx) = self.entries.iter().position(|e| e.path == clean_path) {
            return idx;
        }
        self.evict_oldest_entry();
        self.entries.push(MediaLibraryEntry {
            path: clean_path.to_string(),
            last_position_ms: 0,
            duration_ms: 0,
            play_count: 0,
            updated_at_ms: now_ms,
            bookmarks: Vec::new(),
            loops: Vec::new(),
            watch_later: None,
        });
        self.entries.len() - 1
    }

    pub fn record_watch_later(
        &mut self,
        path: &str,
        pos_ms: u64,
        dur_ms: u64,
        now_ms: u64,
        state: WatchLaterState,
    ) -> bool {
        if !self.record_progress(path, pos_ms, dur_ms, now_ms) {
            return false;
        }
        let clean = path.trim();
        if let Some(entry) = self.entries.iter_mut().find(|e| e.path == clean) {
            let clamped = WatchLaterState {
                audio_track: state.audio_track.clamp(-1, 256),
                sub_track: state.sub_track.clamp(-1, 256),
                audio_delay_ms: state.audio_delay_ms.clamp(-60_000, 60_000),
                sub_delay_ms: state.sub_delay_ms.clamp(-60_000, 60_000),
                eq_preset: state.eq_preset.clamp(0, 4),
                speed_rate_x100: state.speed_rate_x100.clamp(25, 400),
            };
            entry.watch_later = Some(clamped);
            true
        } else {
            false
        }
    }

    pub fn get_watch_later(&self, path: &str) -> Option<(u64, WatchLaterState)> {
        if !is_storable_local_path(path) {
            return None;
        }
        let clean = path.trim();
        self.entries
            .iter()
            .find(|e| e.path == clean)
            .and_then(|e| e.watch_later.clone().map(|wl| (e.last_position_ms, wl)))
    }

    pub fn record_progress(&mut self, path: &str, pos_ms: u64, dur_ms: u64, now_ms: u64) -> bool {
        if !is_storable_local_path(path) {
            return false;
        }
        let clean_path = path.trim();
        let clamped_pos = if dur_ms > 0 {
            pos_ms.min(dur_ms)
        } else {
            pos_ms
        };
        let idx = self.ensure_entry_index(clean_path, now_ms);
        let entry = &mut self.entries[idx];
        entry.last_position_ms = clamped_pos;
        if dur_ms > 0 {
            entry.duration_ms = dur_ms;
        }
        entry.play_count = entry.play_count.saturating_add(1);
        entry.updated_at_ms = now_ms;
        true
    }

    pub fn add_bookmark(
        &mut self,
        path: &str,
        name: &str,
        position_ms: u64,
        created_at_ms: u64,
    ) -> bool {
        if !is_storable_local_path(path) {
            return false;
        }
        let Some(clean_name) = sanitize_name(name) else {
            return false;
        };
        let clean_path = path.trim();
        let idx = self.ensure_entry_index(clean_path, created_at_ms);
        let entry = &mut self.entries[idx];
        while entry.bookmarks.len() >= MAX_BOOKMARKS_PER_ENTRY {
            let Some((oldest_idx, _)) = entry
                .bookmarks
                .iter()
                .enumerate()
                .min_by_key(|(i, bm)| (bm.created_at_ms, *i))
            else {
                break;
            };
            entry.bookmarks.remove(oldest_idx);
        }
        entry.bookmarks.push(SceneBookmark {
            name: clean_name,
            position_ms,
            created_at_ms,
        });
        entry.updated_at_ms = entry.updated_at_ms.max(created_at_ms);
        true
    }

    pub fn add_loop(&mut self, path: &str, name: &str, start_ms: u64, end_ms: u64) -> bool {
        if !is_storable_local_path(path) || end_ms <= start_ms {
            return false;
        }
        let Some(clean_name) = sanitize_name(name) else {
            return false;
        };
        let clean_path = path.trim();
        let idx = self.ensure_entry_index(clean_path, 0);
        let entry = &mut self.entries[idx];
        while entry.loops.len() >= MAX_LOOPS_PER_ENTRY {
            entry.loops.remove(0);
        }
        entry.loops.push(SavedAbLoop {
            name: clean_name,
            start_ms,
            end_ms,
        });
        true
    }

    pub fn get_resume_ms(&self, path: &str) -> Option<u64> {
        if !is_storable_local_path(path) {
            return None;
        }
        let clean_path = path.trim();
        self.entries
            .iter()
            .find(|e| e.path == clean_path)
            .map(|e| e.last_position_ms)
            .filter(|&pos| pos > 0)
    }

    pub fn get_entry(&self, path: &str) -> Option<&MediaLibraryEntry> {
        if !is_storable_local_path(path) {
            return None;
        }
        let clean_path = path.trim();
        self.entries.iter().find(|e| e.path == clean_path)
    }

    pub fn remove_entry(&mut self, path: &str) -> bool {
        let clean_path = path.trim();
        let Some(idx) = self.entries.iter().position(|e| e.path == clean_path) else {
            return false;
        };
        self.entries.remove(idx);
        true
    }

    fn sanitized(self) -> Self {
        let mut clean_entries: Vec<MediaLibraryEntry> = Vec::new();
        for mut entry in self.entries {
            if !is_storable_local_path(&entry.path) {
                continue;
            }
            entry.path = entry.path.trim().to_string();
            if entry.duration_ms > 0 {
                entry.last_position_ms = entry.last_position_ms.min(entry.duration_ms);
            }
            entry.bookmarks = entry
                .bookmarks
                .into_iter()
                .filter_map(|mut bm| {
                    bm.name = sanitize_name(&bm.name)?;
                    Some(bm)
                })
                .collect();
            while entry.bookmarks.len() > MAX_BOOKMARKS_PER_ENTRY {
                let Some((oldest_idx, _)) = entry
                    .bookmarks
                    .iter()
                    .enumerate()
                    .min_by_key(|(i, bm)| (bm.created_at_ms, *i))
                else {
                    break;
                };
                entry.bookmarks.remove(oldest_idx);
            }
            entry.loops = entry
                .loops
                .into_iter()
                .filter(|lp| lp.end_ms > lp.start_ms)
                .filter_map(|mut lp| {
                    lp.name = sanitize_name(&lp.name)?;
                    Some(lp)
                })
                .collect();
            if entry.loops.len() > MAX_LOOPS_PER_ENTRY {
                let drop_count = entry.loops.len() - MAX_LOOPS_PER_ENTRY;
                entry.loops.drain(0..drop_count);
            }

            if let Some(existing_idx) = clean_entries.iter().position(|e| e.path == entry.path) {
                if entry.updated_at_ms >= clean_entries[existing_idx].updated_at_ms {
                    clean_entries[existing_idx] = entry;
                }
            } else {
                clean_entries.push(entry);
            }
        }

        while clean_entries.len() > MAX_LIBRARY_ENTRIES {
            let Some((oldest_idx, _)) = clean_entries
                .iter()
                .enumerate()
                .min_by_key(|(idx, entry)| (entry.updated_at_ms, *idx))
            else {
                break;
            };
            clean_entries.remove(oldest_idx);
        }

        Self {
            schema_version: LIBRARY_SCHEMA_VERSION,
            entries: clean_entries,
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        if !is_safe_json_path(path) {
            return Self::default();
        }
        let Ok(file) = std::fs::File::open(path) else {
            return Self::default();
        };
        let Ok(meta) = file.metadata() else {
            return Self::default();
        };
        if !meta.is_file() || meta.len() > MAX_LIBRARY_FILE_BYTES {
            return Self::default();
        }
        let mut bytes = Vec::new();
        if file
            .take(MAX_LIBRARY_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return Self::default();
        }
        if bytes.len() as u64 > MAX_LIBRARY_FILE_BYTES {
            return Self::default();
        }
        let Ok(parsed) = serde_json::from_slice::<Self>(&bytes) else {
            return Self::default();
        };
        parsed.sanitized()
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if !is_safe_json_path(path) {
            return Err(
                "invalid or unsafe library file path (must be a non-symlink .json file without '..')"
                    .to_string(),
            );
        }
        let normalized = self.clone().sanitized();
        let bytes = serde_json::to_vec_pretty(&normalized)
            .map_err(|e| format!("failed to serialize library: {e}"))?;
        if bytes.len() as u64 > MAX_LIBRARY_FILE_BYTES {
            return Err("library file exceeds maximum allowed size".to_string());
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create library directory: {e}"))?;
        }
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            return Err("library file path must have a valid UTF-8 file name".to_string());
        };
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|e| format!("failed generating temp nonce: {e}"))?;
        let tmp_path = path.with_file_name(format!("{file_name}.{}.tmp", hex_encode(&nonce)));
        if matches!(
            std::fs::symlink_metadata(&tmp_path),
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_file()
        ) {
            return Err("refusing to write through symlink temp file".to_string());
        }
        let mut tmp_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|e| format!("failed to create temporary library file: {e}"))?;
        if let Err(e) = tmp_file.write_all(&bytes) {
            drop(tmp_file);
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("failed to write temporary library file: {e}"));
        }
        if let Err(e) = tmp_file.sync_all() {
            drop(tmp_file);
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("failed to sync temporary library file: {e}"));
        }
        drop(tmp_file);

        if matches!(
            std::fs::symlink_metadata(path),
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_file()
        ) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err("refusing to overwrite symlink or non-file target".to_string());
        }

        if let Err(e) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("failed to commit library file: {e}"));
        }
        Ok(())
    }
}
