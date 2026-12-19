#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use pe_installer_win::cli::{
    CliCommand, extract_binary_path_from_command, normalize_dir_no_slash, update_path_env_string,
};

#[test]
fn cli_parses_silent_dir_flags_and_defaults() {
    let args: Vec<String> = vec![
        "setup.exe",
        "--silent",
        "--dir",
        "C:\\Tools\\MPC-PE",
        "--no-path",
        "--shortcuts",
        "--wait-pid",
        "4242",
        "--relaunch",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    let cmd = CliCommand::parse(&args, PathBuf::from("C:\\Default\\MPC-PE"));
    assert!(cmd.options.silent);
    assert_eq!(cmd.options.target_dir, PathBuf::from("C:\\Tools\\MPC-PE"));
    assert!(!cmd.options.add_to_path);
    assert!(cmd.options.create_shortcuts);
    assert_eq!(cmd.wait_pid, 4242);
    assert!(cmd.relaunch);
    assert!(!cmd.uninstall);
    assert!(!cmd.register_only);
}

#[test]
fn path_env_update_deduplicates_case_insensitively() {
    let cur = "C:\\Windows\\System32;C:\\Tools\\MPC-PE\\;C:\\Rust\\bin";
    let added = update_path_env_string(cur, Path::new("c:\\tools\\mpc-pe"), true);
    assert_eq!(
        added,
        "C:\\Windows\\System32;c:\\tools\\mpc-pe;C:\\Rust\\bin"
    );

    let removed = update_path_env_string(&added, Path::new("C:\\TOOLS\\MPC-PE"), false);
    assert_eq!(removed, "C:\\Windows\\System32;C:\\Rust\\bin");
}

#[test]
fn binary_path_and_slash_normalization_handle_quotes_and_icons() {
    assert_eq!(
        extract_binary_path_from_command("\"C:\\Apps\\MPC-PE\\mpc-pe64.exe\" \"%1\""),
        "C:\\Apps\\MPC-PE\\mpc-pe64.exe"
    );
    assert_eq!(
        extract_binary_path_from_command("C:\\Apps\\mpciconlib.dll,12"),
        "C:\\Apps\\mpciconlib.dll"
    );
    assert_eq!(
        normalize_dir_no_slash("C:\\Apps\\MPC-PE\\\\"),
        "C:\\Apps\\MPC-PE"
    );
    assert_eq!(normalize_dir_no_slash("C:\\"), "C:\\");
}
