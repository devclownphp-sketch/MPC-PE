#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli;
#[cfg(windows)]
mod win32;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let default_dir = win32::compute_default_dir();
    let cmd = cli::CliCommand::parse(&args, default_dir);

    if cmd.help {
        win32::show_help_box();
        return;
    }
    if cmd.uninstall {
        win32::run_uninstall(&cmd.options.target_dir, cmd.options.silent);
        return;
    }
    if cmd.fix_legacy_admin {
        win32::register_per_user_media_associations(&cmd.options.target_dir);
        let ok = win32::fix_legacy_hklm_associations(&cmd.options.target_dir);
        std::process::exit(if ok { 0 } else { 2 });
    }
    if cmd.register_only {
        win32::register_per_user_media_associations(&cmd.options.target_dir);
        if cmd.options.add_to_path {
            win32::update_user_path_env(&cmd.options.target_dir, true);
        }
        return;
    }
    if cmd.options.silent {
        if !win32::wait_for_parent_pid(cmd.wait_pid) {
            std::process::exit(2);
        }
        if win32::execute_install_pipeline(&cmd.options, std::ptr::null_mut()).is_err() {
            std::process::exit(1);
        }
        if cmd.relaunch {
            win32::launch_installed_player(&cmd.options.target_dir);
        }
        return;
    }
    let code = win32::run_wizard_ui(cmd.options);
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("pe-installer-win targets Windows only");
    std::process::exit(1);
}
