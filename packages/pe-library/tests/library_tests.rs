use std::path::{Path, PathBuf};

use pe_library::{
    MAX_BOOKMARKS_PER_ENTRY, MAX_LIBRARY_ENTRIES, MAX_LIBRARY_FILE_BYTES, MAX_LOOPS_PER_ENTRY,
    MediaLibraryEntry, PeLibrary, is_private_or_network_uri,
};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).expect("nonce");
        let mut suffix = String::with_capacity(16);
        for b in nonce {
            suffix.push_str(&format!("{b:02x}"));
        }
        let path = std::env::temp_dir().join(format!("{prefix}_{suffix}"));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn privacy_guard_blocks_all_network_and_signed_uris() {
    let blocked = [
        "http://example.com/video.mp4",
        "https://cdn.example.com/live/master.m3u8?token=secret",
        "  HTTPS://EXAMPLE.COM/SIGNED.MP4?sig=abc123  ",
        "https:\\\\cdn.example.com\\video.mp4",
        "rtsp://cam.local:554/stream",
        "rtsps://cam.local:322/stream",
        "rtmp://live.example.com/app/key",
        "rtmps://live.example.com/app/key",
        "mms://media.example.com/show",
        "mmsh://media.example.com/show",
        "mmst://media.example.com/show",
        "ftp://files.example.com/movie.mkv",
        "ftps://files.example.com/movie.mkv",
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
        "sftp://host/video.mkv",
        "file:///C:/Videos/movie.mp4",
        "cdn.example.com/video.mp4?expires=999999",
        "C:\\Videos\\movie.mp4?token=secret",
    ];
    for uri in blocked {
        assert!(is_private_or_network_uri(uri), "must block {uri}");
    }

    let allowed = [
        "C:\\Videos\\Anime\\Episode 01 [1080p].mkv",
        "D:/Movies/Film (2026).mp4",
        "/home/user/Videos/Episode #1.mkv",
        "./relative/sample.mp4",
    ];
    for path in allowed {
        assert!(!is_private_or_network_uri(path), "must allow {path}");
    }
}

#[test]
fn library_never_persists_network_or_signed_urls_even_if_injected() {
    let tmp = TempDirGuard::new("mpc_pe_library_privacy");
    let json_path = tmp.path.join("library.json");
    let secret_url = "https://cdn.example.com/private.m3u8?token=supersecret";
    let local_path = "C:\\Videos\\Movie.mkv";

    let mut lib = PeLibrary::default();
    assert!(!lib.record_progress(secret_url, 15_000, 90_000, 100));
    assert!(!lib.add_bookmark(secret_url, "Leak", 12_000, 100));
    assert!(!lib.add_loop(secret_url, "LeakLoop", 1_000, 2_000));
    assert_eq!(lib.get_resume_ms(secret_url), None);
    assert!(lib.entries.is_empty());

    assert!(lib.record_progress(local_path, 45_000, 120_000, 200));

    lib.entries.push(MediaLibraryEntry {
        path: secret_url.to_string(),
        last_position_ms: 999,
        duration_ms: 2000,
        play_count: 1,
        updated_at_ms: 300,
        bookmarks: Vec::new(),
        loops: Vec::new(),
        watch_later: None,
    });

    lib.save_atomic(&json_path).expect("save library");
    let raw = std::fs::read_to_string(&json_path).expect("read raw json");
    assert!(!raw.contains("supersecret"));
    assert!(!raw.contains("https://"));
    assert!(raw.contains("Movie.mkv"));

    let reloaded = PeLibrary::load_or_default(&json_path);
    assert_eq!(reloaded.entries.len(), 1);
    assert_eq!(reloaded.entries[0].path, local_path);
    assert_eq!(reloaded.get_resume_ms(local_path), Some(45_000));

    let wl = pe_library::WatchLaterState {
        audio_track: 2,
        sub_track: 1,
        audio_delay_ms: -150,
        sub_delay_ms: 200,
        eq_preset: 3,
        speed_rate_x100: 150,
    };
    assert!(!lib.record_watch_later(secret_url, 10_000, 60_000, 500, wl.clone()));
    assert!(lib.record_watch_later(local_path, 48_000, 120_000, 500, wl.clone()));
    assert_eq!(lib.get_watch_later(local_path), Some((48_000, wl)));
    assert_eq!(lib.get_watch_later(secret_url), None);

    let poisoned = r#"{
        "schema_version": 1,
        "entries": [
            {"path": "https://evil.example/video.mp4?token=leakme", "last_position_ms": 100, "duration_ms": 200, "play_count": 1, "updated_at_ms": 10},
            {"path": "C:\\Videos\\Clean.mkv", "last_position_ms": 5000, "duration_ms": 60000, "play_count": 2, "updated_at_ms": 20}
        ]
    }"#;
    std::fs::write(&json_path, poisoned).expect("write poisoned");
    let sanitized = PeLibrary::load_or_default(&json_path);
    assert_eq!(sanitized.entries.len(), 1);
    assert_eq!(sanitized.entries[0].path, "C:\\Videos\\Clean.mkv");
}

#[test]
fn local_resume_bookmarks_loops_and_removal_round_trip_atomically() {
    let tmp = TempDirGuard::new("mpc_pe_library_roundtrip");
    let json_path = tmp.path.join("nested").join("library.json");
    let local = "D:\\Shows\\Episode01.mkv";

    let mut lib = PeLibrary::default();
    assert!(lib.record_progress(local, 150_000, 120_000, 1000));
    assert_eq!(lib.get_resume_ms(local), Some(120_000));

    assert!(lib.record_progress(local, 64_500, 120_000, 2000));
    assert_eq!(lib.get_resume_ms(local), Some(64_500));

    assert!(lib.add_bookmark(local, "Intro\nEnd\x1b", 88_000, 2100));
    assert!(!lib.add_bookmark(local, "\r\n\t", 10_000, 2200));

    assert!(lib.add_loop(local, "Chorus", 30_000, 45_000));
    assert!(!lib.add_loop(local, "Invalid", 45_000, 30_000));
    assert!(!lib.add_loop(local, "Empty", 10_000, 10_000));

    lib.save_atomic(&json_path).expect("save");
    let leftover_tmp = std::fs::read_dir(json_path.parent().expect("parent"))
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .count();
    assert_eq!(leftover_tmp, 0);

    let mut reloaded = PeLibrary::load_or_default(&json_path);
    assert_eq!(reloaded.get_resume_ms(local), Some(64_500));
    let entry = reloaded.get_entry(local).expect("entry");
    assert_eq!(entry.play_count, 2);
    assert_eq!(entry.bookmarks.len(), 1);
    assert_eq!(entry.bookmarks[0].name, "Intro End");
    assert_eq!(entry.bookmarks[0].position_ms, 88_000);
    assert_eq!(entry.loops.len(), 1);
    assert_eq!(entry.loops[0].name, "Chorus");
    assert_eq!(entry.loops[0].start_ms, 30_000);
    assert_eq!(entry.loops[0].end_ms, 45_000);

    assert!(reloaded.remove_entry(local));
    assert!(!reloaded.remove_entry(local));
    assert_eq!(reloaded.get_resume_ms(local), None);
}

#[test]
fn library_enforces_entry_bookmark_and_loop_caps() {
    let mut lib = PeLibrary::default();
    for i in 0..(MAX_LIBRARY_ENTRIES + 25) {
        let path = format!("C:\\Videos\\item_{i}.mkv");
        assert!(lib.record_progress(&path, 1_000, 60_000, i as u64 + 1));
    }
    assert_eq!(lib.entries.len(), MAX_LIBRARY_ENTRIES);
    assert!(lib.get_entry("C:\\Videos\\item_0.mkv").is_none());
    assert!(
        lib.get_entry(&format!(
            "C:\\Videos\\item_{}.mkv",
            MAX_LIBRARY_ENTRIES + 24
        ))
        .is_some()
    );

    let media = format!("C:\\Videos\\item_{}.mkv", MAX_LIBRARY_ENTRIES + 24);
    for i in 0..(MAX_BOOKMARKS_PER_ENTRY + 10) {
        assert!(lib.add_bookmark(&media, &format!("BM {i}"), i as u64 * 100, i as u64 + 10));
    }
    for i in 0..(MAX_LOOPS_PER_ENTRY + 5) {
        assert!(lib.add_loop(
            &media,
            &format!("Loop {i}"),
            i as u64 * 10,
            i as u64 * 10 + 5
        ));
    }

    let entry = lib.get_entry(&media).expect("media entry");
    assert_eq!(entry.bookmarks.len(), MAX_BOOKMARKS_PER_ENTRY);
    assert_eq!(entry.bookmarks[0].name, "BM 10");
    assert_eq!(entry.loops.len(), MAX_LOOPS_PER_ENTRY);
    assert_eq!(entry.loops[0].name, "Loop 5");
}

#[test]
fn library_rejects_traversal_non_json_and_oversized_files() {
    let lib = PeLibrary::default();
    assert!(lib.save_atomic(Path::new("")).is_err());
    assert!(lib.save_atomic(Path::new("C:\\temp\\library.txt")).is_err());
    assert!(lib.save_atomic(Path::new("C:\\temp\\library.exe")).is_err());
    assert!(
        lib.save_atomic(Path::new("C:\\temp\\..\\escape.json"))
            .is_err()
    );
    assert!(lib.save_atomic(Path::new("C:\\temp\\bad\0.json")).is_err());

    let tmp = TempDirGuard::new("mpc_pe_library_limits");
    let big_path = tmp.path.join("oversized.json");
    let big_file = std::fs::File::create(&big_path).expect("create big");
    big_file
        .set_len(MAX_LIBRARY_FILE_BYTES + 1)
        .expect("set len");
    assert_eq!(PeLibrary::load_or_default(&big_path), PeLibrary::default());

    assert_eq!(
        PeLibrary::load_or_default(Path::new("C:\\temp\\..\\escape.json")),
        PeLibrary::default()
    );
    assert_eq!(
        PeLibrary::load_or_default(Path::new("C:\\temp\\bad.exe")),
        PeLibrary::default()
    );
}
