use std::fs;
use std::path::Path;

use pe_installer::{
    build_default_install_plan, remove_managed_files, validate_relative_entry, validate_target_dir,
};

#[test]
fn validates_install_paths_and_removes_only_managed_entries() {
    assert!(validate_target_dir(Path::new("relative/dir")).is_err());
    assert!(validate_relative_entry("../evil.exe").is_err());
    assert!(validate_relative_entry("C:\\evil.exe").is_err());
    assert!(validate_relative_entry("Shaders/hdr.hlsl").is_ok());

    let root = std::env::temp_dir().join("mpc_pe_installer_unit_test");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("Shaders")).unwrap();
    fs::write(root.join("yt-dlp.exe"), b"bin").unwrap();
    fs::write(root.join("Shaders").join("s.hlsl"), b"hlsl").unwrap();
    fs::write(root.join("user_keep.txt"), b"keep").unwrap();

    let plan = build_default_install_plan(&root).expect("plan");
    assert!(plan.files.iter().any(|f| f == "yt-dlp.exe"));
    let count = remove_managed_files(&root).expect("cleanup");
    assert_eq!(count, 2);
    assert!(!root.join("yt-dlp.exe").exists());
    assert!(root.join("user_keep.txt").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refuses_to_overwrite_source_code_repository_directory() {
    let repo = std::env::temp_dir().join("mpc_pe_installer_repo_guard_test");
    let _ = fs::remove_dir_all(&repo);
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::write(repo.join("Cargo.toml"), b"[workspace]\n").unwrap();
    let res = validate_target_dir(&repo);
    assert!(res.is_err());
    let err = res.unwrap_err();
    assert!(err.contains("source repository"));
    let _ = fs::remove_dir_all(&repo);
}
