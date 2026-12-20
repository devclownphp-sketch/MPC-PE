use std::ffi::c_void;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr;
use std::sync::Mutex;

use pe_installer::{remove_managed_files, validate_target_dir};
use pe_types::{CURRENT_VERSION, PINK_ACCENT_RGB};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, FALSE, HANDLE, HWND, LPARAM, LRESULT,
    MAX_PATH, RECT, TRUE, WAIT_TIMEOUT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteObject, FW_BOLD,
    FW_NORMAL, HDC, HFONT, SetBkColor, SetTextColor, UpdateWindow,
};
use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::System::LibraryLoader::{
    FindResourceW, GetModuleFileNameW, GetModuleHandleW, LoadResource, LockResource, SizeofResource,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE,
    KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ, REG_NONE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, ICC_LINK_CLASS, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES,
    INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_CLICK, NM_RETURN, NMHDR, PBM_SETPOS,
    PBM_SETRANGE, PBS_SMOOTH, PROGRESS_CLASSW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, FOLDERID_Desktop, FOLDERID_Programs,
    SHBrowseForFolderW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath,
    SHGetPathFromIDListW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRect, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL, GetDlgCtrlID,
    GetDlgItem, GetDlgItemTextW, GetMessageW, GetSystemMetrics, HICON, HMENU, HWND_BROADCAST,
    ICON_BIG, IDC_ARROW, IMAGE_ICON, IsDialogMessageW, IsWindow, LR_DEFAULTCOLOR, LoadCursorW,
    LoadImageW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MSG, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SMTO_ABORTIFHUNG,
    STM_SETICON, SW_SHOW, SW_SHOWDEFAULT, SendMessageTimeoutW, SendMessageW, SetDlgItemTextW,
    ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORDLG,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_NOTIFY, WM_SETFONT, WM_SETICON, WM_SETTINGCHANGE,
    WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE,
};
use windows_sys::core::GUID;

use crate::cli::{
    InstallOptions, MEDIA_EXTENSIONS, extract_binary_path_from_command, is_stale_old_mpcbe_value,
    update_path_env_string,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SS_ICON: u32 = 0x0000_0003;
const SS_PATHELLIPSIS: u32 = 0x0000_4000;
const RT_RCDATA_ID: *const u16 = ptr::without_provenance(10);
const RES_PAYLOAD_ID: *const u16 = ptr::without_provenance(101);
const RES_ICON_ID: *const u16 = ptr::without_provenance(1);

const IDC_WIZ_TITLE: i32 = 1001;
const IDC_WIZ_LINK: i32 = 1002;
const IDC_WIZ_SUB: i32 = 1003;
const IDC_WIZ_DIR_EDIT: i32 = 1004;
const IDC_WIZ_BROWSE: i32 = 1005;
const IDC_WIZ_CHK_PATH: i32 = 1006;
const IDC_WIZ_CHK_ASSOC: i32 = 1007;
const IDC_WIZ_CHK_SHORTCUTS: i32 = 1008;
const IDC_WIZ_CHK_FIXHKLM: i32 = 1009;
const IDC_WIZ_CHK_LAUNCH: i32 = 1010;
const IDC_WIZ_PROGRESS: i32 = 1011;
const IDC_WIZ_STATUS: i32 = 1012;
const IDC_WIZ_INSTALL: i32 = 1013;
const IDC_WIZ_CANCEL: i32 = 1014;

const WM_APP_STATUS: u32 = WM_APP + 10;
const WM_APP_DONE: u32 = WM_APP + 11;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide_slice(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

pub fn get_self_exe_path() -> PathBuf {
    let mut buf = [0u16; MAX_PATH as usize];
    let len = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), MAX_PATH) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..len]))
}

pub fn compute_default_dir() -> PathBuf {
    let candidates = [
        read_reg_sz(HKEY_CURRENT_USER, "Software\\MPC-PE", Some("InstallDir")),
        read_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-PE Pink Edition",
            Some("InstallLocation"),
        ),
    ];
    for raw in candidates.into_iter().flatten() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = PathBuf::from(trimmed);
        if p.is_dir()
            && (p.join("mpc-pe64.exe").is_file() || p.join("mpc-be64.exe").is_file())
            && validate_target_dir(&p).is_ok()
        {
            return p;
        }
    }
    let exe = get_self_exe_path();
    exe.parent()
        .unwrap_or_else(|| Path::new("C:\\"))
        .join("MPC-PE")
}

pub fn show_message_box(title: &str, text: &str, flags: u32) {
    let t = to_wide(title);
    let m = to_wide(text);
    unsafe {
        MessageBoxW(ptr::null_mut(), m.as_ptr(), t.as_ptr(), flags);
    }
}

pub fn show_help_box() {
    let text = format!(
        "MPC-PE {CURRENT_VERSION} (Pink Edition) Pure-Rust Setup (@code_ec - https://t.me/code_ec)\n\n\
         GUI Wizard:\n  Run without arguments for interactive wizard.\n\n\
         Silent CLI:\n  --silent --dir \"C:\\Path\\MPC-PE\" [--no-path] [--shortcuts] [--wait-pid PID] [--relaunch]\n  \
         --register --dir \"C:\\Path\\MPC-PE\"\n  \
         --fix-legacy-admin --dir \"C:\\Path\\MPC-PE\"\n  \
         --uninstall --dir \"C:\\Path\\MPC-PE\""
    );
    show_message_box(
        "MPC-PE (Pink Edition) Setup",
        &text,
        MB_OK | MB_ICONINFORMATION,
    );
}

fn set_reg_value(
    root: HKEY,
    subkey: &str,
    value_name: Option<&str>,
    reg_type: u32,
    data: &str,
) -> bool {
    let sub_w = to_wide(subkey);
    let mut hkey: HKEY = ptr::null_mut();
    let st = unsafe {
        RegCreateKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            ptr::null(),
            &mut hkey,
            ptr::null_mut(),
        )
    };
    if st != ERROR_SUCCESS {
        return false;
    }
    let name_w = value_name.map(to_wide);
    let name_ptr = name_w.as_ref().map_or(ptr::null(), |v| v.as_ptr());
    let data_w = to_wide(data);
    let bytes = (data_w.len() * std::mem::size_of::<u16>()) as u32;
    let res = unsafe {
        RegSetValueExW(
            hkey,
            name_ptr,
            0,
            reg_type,
            data_w.as_ptr() as *const u8,
            bytes,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    res == ERROR_SUCCESS
}

fn set_reg_sz(root: HKEY, subkey: &str, value_name: Option<&str>, data: &str) -> bool {
    set_reg_value(root, subkey, value_name, REG_SZ, data)
}

fn set_reg_none(root: HKEY, subkey: &str, value_name: &str) -> bool {
    let sub_w = to_wide(subkey);
    let mut hkey: HKEY = ptr::null_mut();
    let st = unsafe {
        RegCreateKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            ptr::null(),
            &mut hkey,
            ptr::null_mut(),
        )
    };
    if st != ERROR_SUCCESS {
        return false;
    }
    let name_w = to_wide(value_name);
    let res = unsafe { RegSetValueExW(hkey, name_w.as_ptr(), 0, REG_NONE, ptr::null(), 0) };
    unsafe {
        RegCloseKey(hkey);
    }
    res == ERROR_SUCCESS
}

fn set_reg_dword(root: HKEY, subkey: &str, value_name: &str, val: u32) -> bool {
    let sub_w = to_wide(subkey);
    let mut hkey: HKEY = ptr::null_mut();
    let st = unsafe {
        RegCreateKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            ptr::null(),
            &mut hkey,
            ptr::null_mut(),
        )
    };
    if st != ERROR_SUCCESS {
        return false;
    }
    let name_w = to_wide(value_name);
    let bytes = val.to_le_bytes();
    let res = unsafe {
        RegSetValueExW(
            hkey,
            name_w.as_ptr(),
            0,
            REG_DWORD,
            bytes.as_ptr(),
            bytes.len() as u32,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    res == ERROR_SUCCESS
}

fn read_reg_sz(root: HKEY, subkey: &str, value_name: Option<&str>) -> Option<String> {
    let sub_w = to_wide(subkey);
    let mut hkey: HKEY = ptr::null_mut();
    let st = unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_QUERY_VALUE, &mut hkey) };
    if st != ERROR_SUCCESS {
        return None;
    }
    let name_w = value_name.map(to_wide);
    let name_ptr = name_w.as_ref().map_or(ptr::null(), |v| v.as_ptr());
    let mut reg_type = 0u32;
    let mut bytes = 0u32;
    let mut out = None;
    let q1 = unsafe {
        RegQueryValueExW(
            hkey,
            name_ptr,
            ptr::null_mut(),
            &mut reg_type,
            ptr::null_mut(),
            &mut bytes,
        )
    };
    if q1 == ERROR_SUCCESS && (reg_type == REG_SZ || reg_type == REG_EXPAND_SZ) && bytes >= 2 {
        let mut buf = vec![0u16; (bytes as usize) / 2 + 1];
        let q2 = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut bytes,
            )
        };
        if q2 == ERROR_SUCCESS {
            out = Some(from_wide_slice(&buf));
        }
    }
    unsafe {
        RegCloseKey(hkey);
    }
    out
}

pub fn update_user_path_env(dir: &Path, add: bool) {
    let cur = read_reg_sz(HKEY_CURRENT_USER, "Environment", Some("Path")).unwrap_or_default();
    let rebuilt = update_path_env_string(&cur, dir, add);
    set_reg_value(
        HKEY_CURRENT_USER,
        "Environment",
        Some("Path"),
        REG_EXPAND_SZ,
        &rebuilt,
    );
    let env_w = to_wide("Environment");
    let mut res: usize = 0;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            env_w.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            3000,
            &mut res,
        );
    }
}

fn delete_stale_named_values(root: HKEY, subkey: &str, needle: &str) {
    let sub_w = to_wide(subkey);
    let mut hkey: HKEY = ptr::null_mut();
    if unsafe {
        RegOpenKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut hkey,
        )
    } != ERROR_SUCCESS
    {
        return;
    }
    let mut to_delete = Vec::new();
    let mut idx = 0u32;
    let mut name_buf = [0u16; 2048];
    loop {
        let mut name_len = name_buf.len() as u32;
        let st = unsafe {
            RegEnumValueW(
                hkey,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if st == ERROR_NO_MORE_ITEMS {
            break;
        }
        if st == ERROR_SUCCESS {
            let val_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if val_name.contains(needle) {
                let bin = extract_binary_path_from_command(&val_name);
                if bin.is_empty() || !Path::new(&bin).exists() {
                    to_delete.push(val_name);
                }
            }
        }
        idx += 1;
    }
    for name in to_delete {
        let nw = to_wide(&name);
        unsafe {
            RegDeleteValueW(hkey, nw.as_ptr());
        }
    }
    unsafe {
        RegCloseKey(hkey);
    }
}

fn clean_open_with_list_setup_entries() {
    for ext in MEDIA_EXTENSIONS {
        let list_key = format!(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\{ext}\\OpenWithList"
        );
        let sub_w = to_wide(&list_key);
        let mut hkey: HKEY = ptr::null_mut();
        if unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                sub_w.as_ptr(),
                0,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                &mut hkey,
            )
        } != ERROR_SUCCESS
        {
            continue;
        }
        let mut to_remove = Vec::new();
        let mut idx = 0u32;
        let mut name_buf = [0u16; 128];
        let mut data_buf = [0u16; 512];
        loop {
            let mut n_len = name_buf.len() as u32;
            let mut d_bytes = (data_buf.len() * 2) as u32;
            let mut reg_type = 0u32;
            let st = unsafe {
                RegEnumValueW(
                    hkey,
                    idx,
                    name_buf.as_mut_ptr(),
                    &mut n_len,
                    ptr::null_mut(),
                    &mut reg_type,
                    data_buf.as_mut_ptr() as *mut u8,
                    &mut d_bytes,
                )
            };
            if st == ERROR_NO_MORE_ITEMS {
                break;
            }
            if st == ERROR_SUCCESS && reg_type == REG_SZ {
                let val_str = from_wide_slice(&data_buf);
                if val_str == "MPC-BE-Stream-Portable-Setup.exe"
                    || val_str == "MPC-BE-Stream-Setup.exe"
                    || val_str == "MPC-PE-Portable-Setup.exe"
                {
                    to_remove.push(String::from_utf16_lossy(&name_buf[..n_len as usize]));
                }
            }
            idx += 1;
        }
        for n in to_remove {
            let nw = to_wide(&n);
            unsafe {
                RegDeleteValueW(hkey, nw.as_ptr());
            }
        }
        unsafe {
            RegCloseKey(hkey);
        }
    }
}

fn enum_mpcbe64_prog_ids_from_hklm() -> Vec<String> {
    let mut out = Vec::new();
    let sub_w = to_wide("SOFTWARE\\Classes");
    let mut hclasses: HKEY = ptr::null_mut();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            sub_w.as_ptr(),
            0,
            KEY_ENUMERATE_SUB_KEYS,
            &mut hclasses,
        )
    } != ERROR_SUCCESS
    {
        return out;
    }
    let mut idx = 0u32;
    let mut name_buf = [0u16; 256];
    loop {
        let mut n_len = name_buf.len() as u32;
        let st = unsafe {
            RegEnumKeyExW(
                hclasses,
                idx,
                name_buf.as_mut_ptr(),
                &mut n_len,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if st == ERROR_NO_MORE_ITEMS {
            break;
        }
        if st == ERROR_SUCCESS {
            let name = String::from_utf16_lossy(&name_buf[..n_len as usize]);
            if name.starts_with("mpc-be64.") {
                out.push(name);
            }
        }
        idx += 1;
    }
    unsafe {
        RegCloseKey(hclasses);
    }
    out
}

pub fn register_per_user_media_associations(target_dir: &Path) {
    let exe_path = target_dir.join("mpc-pe64.exe");
    let icon_lib = target_dir.join("mpciconlib.dll");
    let shell_ext = target_dir.join("MPCBEShellExt64.dll");
    let mpc_vr_ax = target_dir.join("MpcVideoRenderer64.ax");
    let exe_str = exe_path.to_string_lossy().to_string();
    let exe_quoted_open = format!("\"{exe_str}\" \"%1\"");
    let exe_default_icon = format!("\"{exe_str}\",0");

    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\MPC-PE.ShellExt",
        Some("MpcPath"),
        &exe_str,
    );
    if shell_ext.exists() {
        let s = shell_ext.to_string_lossy();
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32",
            None,
            &s,
        );
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32",
            Some("ThreadingModel"),
            "Apartment",
        );
    }
    if mpc_vr_ax.exists() {
        let s = mpc_vr_ax.to_string_lossy();
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}",
            None,
            "MPC Video Renderer",
        );
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32",
            None,
            &s,
        );
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32",
            Some("ThreadingModel"),
            "Both",
        );
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{083863F1-70DE-11D0-BD40-00A0C911CE86}\\Instance\\{71F080AA-8661-4093-B15E-4F6903E77D0A}",
            Some("FriendlyName"),
            "MPC Video Renderer",
        );
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\CLSID\\{083863F1-70DE-11D0-BD40-00A0C911CE86}\\Instance\\{71F080AA-8661-4093-B15E-4F6903E77D0A}",
            Some("CLSID"),
            "{71F080AA-8661-4093-B15E-4F6903E77D0A}",
        );
    }

    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\Applications\\mpc-pe64.exe",
        Some("FriendlyAppName"),
        "MPC-PE Pink Edition (@code_ec)",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\Applications\\mpc-pe64.exe\\DefaultIcon",
        None,
        &exe_default_icon,
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\Applications\\mpc-pe64.exe\\shell\\open\\command",
        None,
        &exe_quoted_open,
    );
    for ext in MEDIA_EXTENSIONS {
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Classes\\Applications\\mpc-pe64.exe\\SupportedTypes",
            Some(ext),
            "",
        );
    }

    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\MPCPE.Media",
        None,
        "MPC-PE Pink Edition Media (@code_ec)",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\MPCPE.Media",
        Some("FriendlyTypeName"),
        "MPC-PE Pink Edition Media (@code_ec)",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\MPCPE.Media\\DefaultIcon",
        None,
        &exe_default_icon,
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\MPCPE.Media\\shell\\open\\command",
        None,
        &exe_quoted_open,
    );

    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Clients\\Media\\MPC-PE\\Capabilities",
        Some("ApplicationName"),
        "MPC-PE Pink Edition (@code_ec)",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Clients\\Media\\MPC-PE\\Capabilities",
        Some("ApplicationDescription"),
        "MPC-PE Pink Edition media & streaming player by @code_ec (https://t.me/code_ec)",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Clients\\Media\\MPC-PE\\Capabilities",
        Some("ApplicationIcon"),
        &exe_default_icon,
    );
    for ext in MEDIA_EXTENSIONS {
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Clients\\Media\\MPC-PE\\Capabilities\\FileAssociations",
            Some(ext),
            "MPCPE.Media",
        );
        set_reg_none(
            HKEY_CURRENT_USER,
            &format!("Software\\Classes\\{ext}\\OpenWithProgids"),
            "MPCPE.Media",
        );
        set_reg_none(
            HKEY_CURRENT_USER,
            &format!(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\{ext}\\OpenWithProgids"
            ),
            "MPCPE.Media",
        );
    }
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\RegisteredApplications",
        Some("MPC-PE"),
        "Software\\Clients\\Media\\MPC-PE\\Capabilities",
    );

    let has_icon_lib = icon_lib.exists();
    for prog_id in enum_mpcbe64_prog_ids_from_hklm() {
        let hkcu_base = format!("Software\\Classes\\{prog_id}");
        set_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{hkcu_base}\\shell\\open\\command"),
            None,
            &exe_quoted_open,
        );
        let mut new_icon = exe_default_icon.clone();
        if has_icon_lib
            && let Some(old_icon) = read_reg_sz(
                HKEY_LOCAL_MACHINE,
                &format!("SOFTWARE\\Classes\\{prog_id}\\DefaultIcon"),
                None,
            )
            && let Some(comma) = old_icon.rfind(',')
        {
            new_icon = format!("\"{}\"{}", icon_lib.to_string_lossy(), &old_icon[comma..]);
        }
        set_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{hkcu_base}\\DefaultIcon"),
            None,
            &new_icon,
        );
    }

    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\Applications\\MPC-BE-Stream-Portable-Setup.exe",
        Some("NoOpenWith"),
        "",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\Classes\\Applications\\MPC-PE-Portable-Setup.exe",
        Some("NoOpenWith"),
        "",
    );
    clean_open_with_list_setup_entries();
    for stale_key in [
        "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache",
        "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Compatibility Assistant\\Store",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppBadgeUpdated",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppLaunch",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppSwitched",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\ShowJumpView",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Search\\JumplistData",
    ] {
        delete_stale_named_values(HKEY_CURRENT_USER, stale_key, "MPC-BE.1.9.1.x64");
    }

    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            ptr::null(),
            ptr::null(),
        );
    }
}

pub fn has_stale_hklm_mpcbe() -> bool {
    if let Some(val) = read_reg_sz(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Classes\\mpc-be64.mkv\\shell\\open\\command",
        None,
    ) && is_stale_old_mpcbe_value(&val)
    {
        return true;
    }
    if let Some(val) = read_reg_sz(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities",
        Some("ApplicationIcon"),
    ) && is_stale_old_mpcbe_value(&val)
    {
        return true;
    }
    false
}

pub fn fix_legacy_hklm_associations(target_dir: &Path) -> bool {
    let test_sub = to_wide("SOFTWARE\\Clients\\Media");
    let mut test_key: HKEY = ptr::null_mut();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            test_sub.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut test_key,
        )
    } != ERROR_SUCCESS
    {
        return false;
    }
    unsafe {
        RegCloseKey(test_key);
    }

    let exe_path = target_dir.join("mpc-pe64.exe");
    let icon_lib = target_dir.join("mpciconlib.dll");
    let shell_ext = target_dir.join("MPCBEShellExt64.dll");
    let mpc_vr_ax = target_dir.join("MpcVideoRenderer64.ax");
    let exe_str = exe_path.to_string_lossy().to_string();
    let exe_quoted_open = format!("\"{exe_str}\" \"%1\"");
    let exe_default_icon = format!("\"{exe_str}\",0");
    let has_icon_lib = icon_lib.exists();

    if let Some(val) = read_reg_sz(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities",
        Some("ApplicationIcon"),
    ) && is_stale_old_mpcbe_value(&val)
    {
        set_reg_sz(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities",
            Some("ApplicationIcon"),
            &exe_default_icon,
        );
        set_reg_sz(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities",
            Some("ApplicationName"),
            "MPC-PE Pink Edition (@code_ec)",
        );
    }

    if shell_ext.exists()
        && let Some(val) = read_reg_sz(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32",
            None,
        )
        && is_stale_old_mpcbe_value(&val)
    {
        set_reg_sz(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32",
            None,
            &shell_ext.to_string_lossy(),
        );
    }

    if mpc_vr_ax.exists()
        && let Some(val) = read_reg_sz(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32",
            None,
        )
        && is_stale_old_mpcbe_value(&val)
    {
        set_reg_sz(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32",
            None,
            &mpc_vr_ax.to_string_lossy(),
        );
    }

    for prog_id in enum_mpcbe64_prog_ids_from_hklm() {
        let cmd_key = format!("SOFTWARE\\Classes\\{prog_id}\\shell\\open\\command");
        if let Some(val) = read_reg_sz(HKEY_LOCAL_MACHINE, &cmd_key, None)
            && is_stale_old_mpcbe_value(&val)
        {
            set_reg_sz(HKEY_LOCAL_MACHINE, &cmd_key, None, &exe_quoted_open);
        }
        let icon_key = format!("SOFTWARE\\Classes\\{prog_id}\\DefaultIcon");
        if let Some(val) = read_reg_sz(HKEY_LOCAL_MACHINE, &icon_key, None)
            && is_stale_old_mpcbe_value(&val)
        {
            let mut new_icon = exe_default_icon.clone();
            if has_icon_lib && let Some(comma) = val.rfind(',') {
                new_icon = format!("\"{}\"{}", icon_lib.to_string_lossy(), &val[comma..]);
            }
            set_reg_sz(HKEY_LOCAL_MACHINE, &icon_key, None, &new_icon);
        }
    }

    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            ptr::null(),
            ptr::null(),
        );
    }
    true
}

fn get_known_folder_path(rfid: &GUID) -> Option<PathBuf> {
    let mut psz: *mut u16 = ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(rfid, 0, ptr::null_mut(), &mut psz) };
    if hr == 0 && !psz.is_null() {
        let mut len = 0usize;
        unsafe {
            while *psz.add(len) != 0 {
                len += 1;
            }
        }
        let slice = unsafe { std::slice::from_raw_parts(psz, len) };
        let path = PathBuf::from(String::from_utf16_lossy(slice));
        unsafe {
            CoTaskMemFree(psz as *const c_void);
        }
        Some(path)
    } else {
        None
    }
}

const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

#[repr(C)]
struct IShellLinkWVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_path: *const c_void,
    get_id_list: *const c_void,
    set_id_list: *const c_void,
    get_description: *const c_void,
    set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_working_directory: *const c_void,
    set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_arguments: *const c_void,
    set_arguments: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_hotkey: *const c_void,
    set_hotkey: *const c_void,
    get_show_cmd: *const c_void,
    set_show_cmd: *const c_void,
    get_icon_location: *const c_void,
    set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
    set_relative_path: *const c_void,
    resolve: *const c_void,
    set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
}

#[repr(C)]
struct IPersistFileVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_class_id: *const c_void,
    is_dirty: *const c_void,
    load: *const c_void,
    save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
}

fn create_shell_shortcut(
    link_path: &Path,
    target_exe: &Path,
    work_dir: &Path,
    args: &str,
    desc: &str,
) -> bool {
    let hr_co = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    let mut psl: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_SHELL_LINK,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut psl,
        )
    };
    let mut ok = false;
    if hr >= 0 && !psl.is_null() {
        unsafe {
            let vtbl = *(psl as *const *const IShellLinkWVtbl);
            let target_w = to_wide(&target_exe.to_string_lossy());
            let dir_w = to_wide(&work_dir.to_string_lossy());
            let desc_w = to_wide(desc);
            ((*vtbl).set_path)(psl, target_w.as_ptr());
            ((*vtbl).set_working_directory)(psl, dir_w.as_ptr());
            if !args.is_empty() {
                let args_w = to_wide(args);
                ((*vtbl).set_arguments)(psl, args_w.as_ptr());
            }
            ((*vtbl).set_description)(psl, desc_w.as_ptr());
            ((*vtbl).set_icon_location)(psl, target_w.as_ptr(), 0);

            let mut ppf: *mut c_void = ptr::null_mut();
            if ((*vtbl).query_interface)(psl, &IID_IPERSIST_FILE, &mut ppf) >= 0 && !ppf.is_null() {
                if let Some(parent) = link_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let pf_vtbl = *(ppf as *const *const IPersistFileVtbl);
                let link_w = to_wide(&link_path.to_string_lossy());
                ok = ((*pf_vtbl).save)(ppf, link_w.as_ptr(), TRUE) >= 0;
                ((*pf_vtbl).release)(ppf);
            }
            ((*vtbl).release)(psl);
        }
    }
    if hr_co >= 0 {
        unsafe {
            CoUninitialize();
        }
    }
    ok
}

fn create_desktop_and_start_menu_shortcuts(target_dir: &Path) {
    let player_exe = target_dir.join("mpc-pe64.exe");
    let uninst_exe = target_dir.join("uninstall.exe");
    let desc = format!("MPC-PE {CURRENT_VERSION} (Pink Edition) (@code_ec)");

    if let Some(desktop) = get_known_folder_path(&FOLDERID_Desktop) {
        create_shell_shortcut(
            &desktop.join("MPC-PE Pink Edition.lnk"),
            &player_exe,
            target_dir,
            "",
            &desc,
        );
    }
    if let Some(programs) = get_known_folder_path(&FOLDERID_Programs) {
        let menu_dir = programs.join("MPC-PE Pink Edition");
        create_shell_shortcut(
            &menu_dir.join("MPC-PE Pink Edition.lnk"),
            &player_exe,
            target_dir,
            "",
            &desc,
        );
        if uninst_exe.exists() {
            let uninst_args = format!("--uninstall --dir \"{}\"", target_dir.to_string_lossy());
            create_shell_shortcut(
                &menu_dir.join("Uninstall MPC-PE Pink Edition.lnk"),
                &uninst_exe,
                target_dir,
                &uninst_args,
                "Uninstall MPC-PE (Pink Edition)",
            );
        }
    }
}

fn register_uninstall_entry(target_dir: &Path) {
    let self_path = get_self_exe_path();
    let uninst_exe = target_dir.join("uninstall.exe");
    let _ = fs::copy(&self_path, &uninst_exe);

    let uninst_cmd = format!(
        "\"{}\" --uninstall --dir \"{}\"",
        uninst_exe.to_string_lossy(),
        target_dir.to_string_lossy()
    );
    let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-PE Pink Edition";
    let display_name = format!("MPC-PE {CURRENT_VERSION} (Pink Edition) (@code_ec)");
    set_reg_sz(HKEY_CURRENT_USER, key, Some("DisplayName"), &display_name);
    set_reg_sz(
        HKEY_CURRENT_USER,
        key,
        Some("DisplayVersion"),
        CURRENT_VERSION,
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        key,
        Some("Publisher"),
        "@code_ec (https://t.me/code_ec)",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        key,
        Some("URLInfoAbout"),
        "https://t.me/code_ec",
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        key,
        Some("InstallLocation"),
        &target_dir.to_string_lossy(),
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        "Software\\MPC-PE",
        Some("InstallDir"),
        &target_dir.to_string_lossy(),
    );
    set_reg_sz(
        HKEY_CURRENT_USER,
        key,
        Some("DisplayIcon"),
        &target_dir.join("mpc-pe64.exe").to_string_lossy(),
    );
    set_reg_sz(HKEY_CURRENT_USER, key, Some("UninstallString"), &uninst_cmd);
    set_reg_dword(HKEY_CURRENT_USER, key, "NoModify", 1);
    set_reg_dword(HKEY_CURRENT_USER, key, "NoRepair", 1);
}

pub fn run_uninstall(target_dir: &Path, silent: bool) -> bool {
    update_user_path_env(target_dir, false);

    if let Some(desktop) = get_known_folder_path(&FOLDERID_Desktop) {
        let _ = fs::remove_file(desktop.join("MPC-PE Pink Edition.lnk"));
        let _ = fs::remove_file(desktop.join("MPC-BE Stream.lnk"));
    }
    if let Some(programs) = get_known_folder_path(&FOLDERID_Programs) {
        let _ = fs::remove_dir_all(programs.join("MPC-PE Pink Edition"));
        let _ = fs::remove_dir_all(programs.join("MPC-BE Stream"));
    }

    for tree in [
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-PE Pink Edition",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-BE Stream",
        "Software\\Clients\\Media\\MPC-PE",
        "Software\\Clients\\Media\\MPC-BE Stream",
    ] {
        let tw = to_wide(tree);
        unsafe {
            RegDeleteTreeW(HKEY_CURRENT_USER, tw.as_ptr());
        }
    }
    let reg_sub = to_wide("Software\\RegisteredApplications");
    let mut hreg: HKEY = ptr::null_mut();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            reg_sub.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hreg,
        )
    } == ERROR_SUCCESS
    {
        for val_name in ["MPC-PE", "MPC-BE Stream"] {
            let vw = to_wide(val_name);
            unsafe {
                RegDeleteValueW(hreg, vw.as_ptr());
            }
        }
        unsafe {
            RegCloseKey(hreg);
        }
    }

    let _ = remove_managed_files(target_dir);

    let uninst_w = to_wide(&target_dir.join("uninstall.exe").to_string_lossy());
    let dir_w = to_wide(&target_dir.to_string_lossy());
    unsafe {
        MoveFileExW(uninst_w.as_ptr(), ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
        MoveFileExW(dir_w.as_ptr(), ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
    }

    if !silent {
        show_message_box(
            "MPC-PE Uninstall",
            "MPC-PE (Pink Edition) has been uninstalled.",
            MB_OK | MB_ICONINFORMATION,
        );
    }
    true
}

fn post_status(hwnd: HWND, pct: usize, msg: &str) {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let boxed = Box::new(msg.to_string());
    let raw = Box::into_raw(boxed);
    unsafe {
        PostMessageW(hwnd, WM_APP_STATUS, pct, raw as LPARAM);
    }
}

fn extract_tar_xz_payload(target_dir: &Path, notify_hwnd: HWND) -> Result<(), String> {
    let validated = validate_target_dir(target_dir)?;

    let (raw_ptr, res_size) = unsafe {
        let hres = FindResourceW(ptr::null_mut(), RES_PAYLOAD_ID, RT_RCDATA_ID);
        if hres.is_null() {
            return Err("Embedded compressed payload missing.".to_string());
        }
        let hmem = LoadResource(ptr::null_mut(), hres);
        let sz = SizeofResource(ptr::null_mut(), hres) as usize;
        let ptr = LockResource(hmem) as *const u8;
        if ptr.is_null() || sz < 32 {
            return Err("Invalid compressed payload resource.".to_string());
        }
        (ptr, sz)
    };
    let payload = unsafe { std::slice::from_raw_parts(raw_ptr, res_size) };

    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|e| format!("CSPRNG failed: {e}"))?;
    let hex_nonce: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let tmp_xz = std::env::temp_dir().join(format!("mpcpepkg_{hex_nonce}.tar.xz"));

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_xz)
        .map_err(|_| "Cannot create unique temporary archive file.".to_string())?;
    if file.write_all(payload).is_err() {
        drop(file);
        let _ = fs::remove_file(&tmp_xz);
        return Err("Failed writing temporary archive.".to_string());
    }
    drop(file);

    if let Err(e) = fs::create_dir_all(&validated) {
        let _ = fs::remove_file(&tmp_xz);
        return Err(format!(
            "Cannot create destination folder {}: {e}",
            validated.display()
        ));
    }

    for lockable in [
        "MPCBEShellExt64.dll",
        "pe_ffi.dll",
        "MpcVideoRenderer64.ax",
        "mpciconlib.dll",
    ] {
        let target = validated.join(lockable);
        let staged_old = validated.join(format!("{lockable}.old"));
        let _ = fs::remove_file(&staged_old);
        if target.exists()
            && fs::OpenOptions::new().write(true).open(&target).is_err()
            && fs::rename(&target, &staged_old).is_ok()
        {
            let old_w = to_wide(&staged_old.to_string_lossy());
            unsafe {
                MoveFileExW(old_w.as_ptr(), ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
            }
        }
    }

    let mut sys_buf = [0u16; MAX_PATH as usize];
    let sys_len = unsafe { GetSystemDirectoryW(sys_buf.as_mut_ptr(), MAX_PATH) } as usize;
    let tar_exe = PathBuf::from(String::from_utf16_lossy(&sys_buf[..sys_len])).join("tar.exe");

    let mut child = Command::new(&tar_exe)
        .arg("-xvJf")
        .arg(&tmp_xz)
        .arg("-C")
        .arg(&validated)
        .current_dir(&validated)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&tmp_xz);
            format!("Failed to invoke system tar.exe: {e}")
        })?;

    if let Some(stderr) = child.stderr.take() {
        let reader = BufReader::new(stderr);
        for (idx, line) in reader.lines().enumerate() {
            if let Ok(text) = line {
                let t = text.trim();
                if !t.is_empty() {
                    let pct = 10 + (idx.min(64) * 70 / 64);
                    post_status(notify_hwnd, pct, &format!("Extracting: {t}"));
                }
            }
        }
    }

    let status = child.wait().map_err(|e| {
        let _ = fs::remove_file(&tmp_xz);
        format!("tar.exe wait failed: {e}")
    })?;
    let _ = fs::remove_file(&tmp_xz);

    if !status.success() || !validated.join("mpc-pe64.exe").exists() {
        return Err(format!(
            "Archive extraction failed (tar exit {:?}).",
            status.code()
        ));
    }

    let _ = fs::remove_file(validated.join("mpc-be64.exe"));

    let launcher = validated.join("start-player.cmd");
    let _ = fs::write(
        launcher,
        b"@echo off\r\nstart \"\" \"%~dp0mpc-pe64.exe\" %*\r\n",
    );
    Ok(())
}

pub fn execute_install_pipeline(opts: &InstallOptions, notify_hwnd: HWND) -> Result<(), String> {
    post_status(notify_hwnd, 5, "Preparing compressed payload...");
    extract_tar_xz_payload(&opts.target_dir, notify_hwnd)?;

    if !opts.silent || opts.add_to_path {
        set_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\MPC-PE",
            Some("InstallDir"),
            &opts.target_dir.to_string_lossy(),
        );
    }

    if opts.add_to_path {
        post_status(
            notify_hwnd,
            85,
            "Adding installation folder to Windows PATH...",
        );
        update_user_path_env(&opts.target_dir, true);
    }

    if opts.register_assoc {
        post_status(
            notify_hwnd,
            90,
            "Registering Open With & file associations (@code_ec)...",
        );
        register_per_user_media_associations(&opts.target_dir);
    }

    if opts.create_shortcuts {
        post_status(notify_hwnd, 94, "Registering Windows uninstaller entry...");
        register_uninstall_entry(&opts.target_dir);
        post_status(
            notify_hwnd,
            96,
            "Creating Desktop & Start Menu shortcuts...",
        );
        create_desktop_and_start_menu_shortcuts(&opts.target_dir);
    }

    if opts.fix_legacy_hklm {
        post_status(notify_hwnd, 98, "Updating legacy HKLM MPC-BE entries...");
        if !fix_legacy_hklm_associations(&opts.target_dir) && !opts.silent {
            let self_w = to_wide(&get_self_exe_path().to_string_lossy());
            let params_w = to_wide(&format!(
                "--fix-legacy-admin --silent --dir \"{}\"",
                opts.target_dir.to_string_lossy()
            ));
            let verb_w = to_wide("runas");
            unsafe {
                ShellExecuteW(
                    ptr::null_mut(),
                    verb_w.as_ptr(),
                    self_w.as_ptr(),
                    params_w.as_ptr(),
                    ptr::null(),
                    0,
                );
            }
        }
    }

    post_status(
        notify_hwnd,
        100,
        "Installation complete! (@code_ec - https://t.me/code_ec)",
    );
    Ok(())
}

pub fn wait_for_parent_pid(pid: u32) -> bool {
    if pid == 0 {
        return true;
    }
    let handle: HANDLE = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, FALSE, pid) };
    if handle.is_null() {
        return true;
    }
    let wr = unsafe { WaitForSingleObject(handle, 30_000) };
    unsafe {
        CloseHandle(handle);
    }
    if wr == WAIT_TIMEOUT {
        return false;
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    true
}

pub fn launch_installed_player(target_dir: &Path) {
    let player_exe = target_dir.join("mpc-pe64.exe");
    let _ = Command::new(&player_exe).current_dir(target_dir).spawn();
}

struct WizardState {
    hfont_title: usize,
    hfont_ui: usize,
    hicon: usize,
    hbg_brush: usize,
    installing: bool,
    finished: bool,
    opts: InstallOptions,
}

static WIZ_STATE: Mutex<Option<WizardState>> = Mutex::new(None);

fn pick_folder_dialog(owner: HWND) -> Option<PathBuf> {
    let title_w = to_wide("Select Destination Folder for MPC-PE");
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    bi.hwndOwner = owner;
    bi.lpszTitle = title_w.as_ptr();
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let pidl = unsafe { SHBrowseForFolderW(&bi) };
    if pidl.is_null() {
        return None;
    }
    let mut path_buf = [0u16; MAX_PATH as usize];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) };
    unsafe {
        CoTaskMemFree(pidl as *const c_void);
    }
    if ok == 0 {
        return None;
    }
    let chosen = PathBuf::from(from_wide_slice(&path_buf));
    if chosen
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("MPC-PE"))
    {
        Some(chosen)
    } else {
        Some(chosen.join("MPC-PE"))
    }
}

struct CtrlRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct CtrlCtx {
    parent: HWND,
    hinst: *mut c_void,
    font: HFONT,
}

unsafe fn create_ctrl(
    ctx: &CtrlCtx,
    class: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    rect: CtrlRect,
    id: i32,
) -> HWND {
    let cls_w = to_wide(class);
    let txt_w = to_wide(text);
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            cls_w.as_ptr(),
            txt_w.as_ptr(),
            style,
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            ctx.parent,
            id as isize as HMENU,
            ctx.hinst,
            ptr::null(),
        )
    };
    if !hwnd.is_null() && !ctx.font.is_null() {
        unsafe {
            SendMessageW(hwnd, WM_SETFONT, ctx.font as usize, TRUE as LPARAM);
        }
    }
    hwnd
}

unsafe extern "system" fn wizard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let hinst = unsafe { GetModuleHandleW(ptr::null()) };
            let hbg = unsafe { CreateSolidBrush(rgb(29, 23, 27)) };
            let hicon =
                unsafe { LoadImageW(hinst, RES_ICON_ID, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR) };
            let face = to_wide("Segoe UI");
            let hfont_title = unsafe {
                CreateFontW(
                    -18,
                    0,
                    0,
                    0,
                    FW_BOLD as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    face.as_ptr(),
                )
            };
            let hfont_ui = unsafe {
                CreateFontW(
                    -13,
                    0,
                    0,
                    0,
                    FW_NORMAL as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    face.as_ptr(),
                )
            };

            let (target_str, add_path, reg_assoc, shortcuts) = {
                let mut guard = WIZ_STATE.lock().unwrap();
                let st = guard.as_mut().unwrap();
                st.hbg_brush = hbg as usize;
                st.hicon = hicon as usize;
                st.hfont_title = hfont_title as usize;
                st.hfont_ui = hfont_ui as usize;
                (
                    st.opts.target_dir.to_string_lossy().to_string(),
                    st.opts.add_to_path,
                    st.opts.register_assoc,
                    st.opts.create_shortcuts,
                )
            };

            let ctx_ui = CtrlCtx {
                parent: hwnd,
                hinst,
                font: hfont_ui,
            };
            let ctx_title = CtrlCtx {
                parent: hwnd,
                hinst,
                font: hfont_title,
            };
            let ctx_none = CtrlCtx {
                parent: hwnd,
                hinst,
                font: ptr::null_mut(),
            };

            if !hicon.is_null() {
                unsafe {
                    SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, hicon as LPARAM);
                    let hico = create_ctrl(
                        &ctx_none,
                        "STATIC",
                        "",
                        WS_CHILD | WS_VISIBLE | SS_ICON,
                        0,
                        CtrlRect {
                            x: 16,
                            y: 16,
                            w: 32,
                            h: 32,
                        },
                        0,
                    );
                    SendMessageW(hico, STM_SETICON, hicon as usize, 0);
                }
            }

            let title = format!("MPC-PE {CURRENT_VERSION} - Pink Edition Portable Setup");
            unsafe {
                create_ctrl(
                    &ctx_title,
                    "STATIC",
                    &title,
                    WS_CHILD | WS_VISIBLE,
                    0,
                    CtrlRect {
                        x: 58,
                        y: 14,
                        w: 430,
                        h: 24,
                    },
                    IDC_WIZ_TITLE,
                );
                create_ctrl(
                    &ctx_ui,
                    "SysLink",
                    "MPC-PE by @code_ec (<a>https://t.me/code_ec</a>)",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    0,
                    CtrlRect {
                        x: 58,
                        y: 40,
                        w: 360,
                        h: 18,
                    },
                    IDC_WIZ_LINK,
                );
                create_ctrl(
                    &ctx_ui,
                    "STATIC",
                    "Destination Folder:",
                    WS_CHILD | WS_VISIBLE,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 74,
                        w: 220,
                        h: 18,
                    },
                    IDC_WIZ_SUB,
                );
                create_ctrl(
                    &ctx_ui,
                    "EDIT",
                    &target_str,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    WS_EX_CLIENTEDGE,
                    CtrlRect {
                        x: 18,
                        y: 96,
                        w: 386,
                        h: 24,
                    },
                    IDC_WIZ_DIR_EDIT,
                );
                create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Browse...",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    0,
                    CtrlRect {
                        x: 412,
                        y: 95,
                        w: 84,
                        h: 26,
                    },
                    IDC_WIZ_BROWSE,
                );

                let h_path = create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Add install folder to Windows PATH (run anywhere)",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 134,
                        w: 460,
                        h: 20,
                    },
                    IDC_WIZ_CHK_PATH,
                );
                SendMessageW(
                    h_path,
                    BM_SETCHECK,
                    if add_path { BST_CHECKED } else { BST_UNCHECKED } as usize,
                    0,
                );

                let h_assoc = create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Register Video/Audio Open With && File Associations (@code_ec)",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 158,
                        w: 460,
                        h: 20,
                    },
                    IDC_WIZ_CHK_ASSOC,
                );
                SendMessageW(
                    h_assoc,
                    BM_SETCHECK,
                    if reg_assoc {
                        BST_CHECKED
                    } else {
                        BST_UNCHECKED
                    } as usize,
                    0,
                );

                let h_short = create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Create Desktop && Start Menu shortcuts",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 182,
                        w: 460,
                        h: 20,
                    },
                    IDC_WIZ_CHK_SHORTCUTS,
                );
                SendMessageW(
                    h_short,
                    BM_SETCHECK,
                    if shortcuts {
                        BST_CHECKED
                    } else {
                        BST_UNCHECKED
                    } as usize,
                    0,
                );

                let stale_hklm = has_stale_hklm_mpcbe();
                let h_hklm = create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Fix old deleted MPC-BE 1.9.1 HKLM Open With entries (UAC)",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 206,
                        w: 460,
                        h: 20,
                    },
                    IDC_WIZ_CHK_FIXHKLM,
                );
                SendMessageW(
                    h_hklm,
                    BM_SETCHECK,
                    if stale_hklm {
                        BST_CHECKED
                    } else {
                        BST_UNCHECKED
                    } as usize,
                    0,
                );
                if !stale_hklm {
                    EnableWindow(h_hklm, FALSE);
                }

                let h_launch = create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Launch MPC-PE (Pink Edition) after setup finishes",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 230,
                        w: 460,
                        h: 20,
                    },
                    IDC_WIZ_CHK_LAUNCH,
                );
                SendMessageW(h_launch, BM_SETCHECK, BST_CHECKED as usize, 0);

                let prog = CreateWindowExW(
                    0,
                    PROGRESS_CLASSW,
                    ptr::null(),
                    WS_CHILD | WS_VISIBLE | PBS_SMOOTH,
                    18,
                    266,
                    478,
                    20,
                    hwnd,
                    IDC_WIZ_PROGRESS as isize as HMENU,
                    hinst,
                    ptr::null(),
                );
                SendMessageW(prog, PBM_SETRANGE, 0, (100u32 << 16) as LPARAM);
                SendMessageW(prog, PBM_SETPOS, 0, 0);

                create_ctrl(
                    &ctx_ui,
                    "STATIC",
                    "Ready to install (Pure-Rust LZMA2 portable setup).",
                    WS_CHILD | WS_VISIBLE | SS_PATHELLIPSIS,
                    0,
                    CtrlRect {
                        x: 18,
                        y: 294,
                        w: 478,
                        h: 20,
                    },
                    IDC_WIZ_STATUS,
                );
                create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Install",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                    0,
                    CtrlRect {
                        x: 314,
                        y: 326,
                        w: 88,
                        h: 28,
                    },
                    IDC_WIZ_INSTALL,
                );
                create_ctrl(
                    &ctx_ui,
                    "BUTTON",
                    "Cancel",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    0,
                    CtrlRect {
                        x: 408,
                        y: 326,
                        w: 88,
                        h: 28,
                    },
                    IDC_WIZ_CANCEL,
                );
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let hctrl = lparam as HWND;
            let ctrl_id = if !hctrl.is_null() {
                unsafe { GetDlgCtrlID(hctrl) }
            } else {
                0
            };
            let accent = rgb(PINK_ACCENT_RGB.0, PINK_ACCENT_RGB.1, PINK_ACCENT_RGB.2);
            unsafe {
                SetTextColor(
                    hdc,
                    if ctrl_id == IDC_WIZ_TITLE {
                        accent
                    } else {
                        rgb(245, 235, 241)
                    },
                );
                SetBkColor(hdc, rgb(29, 23, 27));
            }
            let guard = WIZ_STATE.lock().unwrap();
            guard.as_ref().map_or(0, |s| s.hbg_brush as LRESULT)
        }
        WM_CTLCOLORDLG => {
            let guard = WIZ_STATE.lock().unwrap();
            guard.as_ref().map_or(0, |s| s.hbg_brush as LRESULT)
        }
        WM_NOTIFY => {
            let pnm = lparam as *const NMHDR;
            if !pnm.is_null() {
                let hdr = unsafe { &*pnm };
                if hdr.idFrom == IDC_WIZ_LINK as usize
                    && (hdr.code == NM_CLICK || hdr.code == NM_RETURN)
                {
                    let open_w = to_wide("open");
                    let url_w = to_wide("https://t.me/code_ec");
                    unsafe {
                        ShellExecuteW(
                            hwnd,
                            open_w.as_ptr(),
                            url_w.as_ptr(),
                            ptr::null(),
                            ptr::null(),
                            SW_SHOWDEFAULT,
                        );
                    }
                    return 0;
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_COMMAND => {
            let cid = (wparam & 0xFFFF) as i32;
            if cid == IDC_WIZ_BROWSE {
                let busy = WIZ_STATE
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|s| s.installing);
                if !busy && let Some(chosen) = pick_folder_dialog(hwnd) {
                    let cw = to_wide(&chosen.to_string_lossy());
                    unsafe {
                        SetDlgItemTextW(hwnd, IDC_WIZ_DIR_EDIT, cw.as_ptr());
                    }
                }
            } else if cid == IDC_WIZ_CANCEL {
                let busy = WIZ_STATE
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|s| s.installing);
                if !busy {
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                }
            } else if cid == IDC_WIZ_INSTALL {
                let (finished, installing, dir_to_launch) = {
                    let guard = WIZ_STATE.lock().unwrap();
                    let st = guard.as_ref().unwrap();
                    (st.finished, st.installing, st.opts.target_dir.clone())
                };
                if finished {
                    let chk = unsafe {
                        SendMessageW(GetDlgItem(hwnd, IDC_WIZ_CHK_LAUNCH), BM_GETCHECK, 0, 0)
                    };
                    if chk == BST_CHECKED as isize {
                        launch_installed_player(&dir_to_launch);
                    }
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                    return 0;
                }
                if installing {
                    return 0;
                }
                let mut buf = [0u16; MAX_PATH as usize];
                let n = unsafe {
                    GetDlgItemTextW(hwnd, IDC_WIZ_DIR_EDIT, buf.as_mut_ptr(), MAX_PATH as i32)
                } as usize;
                let dir_str = String::from_utf16_lossy(&buf[..n]);
                if dir_str.trim().is_empty() {
                    show_message_box(
                        "Invalid Path",
                        "Please enter a valid destination folder.",
                        MB_OK | MB_ICONWARNING,
                    );
                    return 0;
                }

                let job_opts = {
                    let mut guard = WIZ_STATE.lock().unwrap();
                    let st = guard.as_mut().unwrap();
                    st.opts.target_dir = PathBuf::from(dir_str.trim());
                    st.opts.add_to_path = unsafe {
                        SendMessageW(GetDlgItem(hwnd, IDC_WIZ_CHK_PATH), BM_GETCHECK, 0, 0)
                    } == BST_CHECKED as isize;
                    st.opts.register_assoc = unsafe {
                        SendMessageW(GetDlgItem(hwnd, IDC_WIZ_CHK_ASSOC), BM_GETCHECK, 0, 0)
                    } == BST_CHECKED as isize;
                    st.opts.create_shortcuts = unsafe {
                        SendMessageW(GetDlgItem(hwnd, IDC_WIZ_CHK_SHORTCUTS), BM_GETCHECK, 0, 0)
                    } == BST_CHECKED as isize;
                    st.opts.fix_legacy_hklm = unsafe {
                        SendMessageW(GetDlgItem(hwnd, IDC_WIZ_CHK_FIXHKLM), BM_GETCHECK, 0, 0)
                    } == BST_CHECKED as isize;
                    st.installing = true;
                    st.opts.clone()
                };

                for id in [
                    IDC_WIZ_INSTALL,
                    IDC_WIZ_CANCEL,
                    IDC_WIZ_BROWSE,
                    IDC_WIZ_DIR_EDIT,
                ] {
                    unsafe {
                        EnableWindow(GetDlgItem(hwnd, id), FALSE);
                    }
                }

                let hwnd_raw = hwnd as usize;
                std::thread::spawn(move || {
                    let target = hwnd_raw as HWND;
                    let res = execute_install_pipeline(&job_opts, target);
                    let (ok_flag, err_msg) = match res {
                        Ok(()) => (1usize, String::new()),
                        Err(e) => (0usize, e),
                    };
                    let raw = Box::into_raw(Box::new(err_msg));
                    unsafe {
                        PostMessageW(target, WM_APP_DONE, ok_flag, raw as LPARAM);
                    }
                });
            }
            0
        }
        WM_APP_STATUS => {
            unsafe {
                SendMessageW(GetDlgItem(hwnd, IDC_WIZ_PROGRESS), PBM_SETPOS, wparam, 0);
            }
            if lparam != 0 {
                let txt = unsafe { Box::from_raw(lparam as *mut String) };
                let tw = to_wide(&txt);
                unsafe {
                    SetDlgItemTextW(hwnd, IDC_WIZ_STATUS, tw.as_ptr());
                }
            }
            0
        }
        WM_APP_DONE => {
            let err = if lparam != 0 {
                Some(unsafe { Box::from_raw(lparam as *mut String) })
            } else {
                None
            };
            {
                let mut guard = WIZ_STATE.lock().unwrap();
                if let Some(st) = guard.as_mut() {
                    st.installing = false;
                    if wparam == 1 {
                        st.finished = true;
                    }
                }
            }
            if wparam == 1 {
                let fin_w = to_wide("Finish");
                unsafe {
                    SetDlgItemTextW(hwnd, IDC_WIZ_INSTALL, fin_w.as_ptr());
                    EnableWindow(GetDlgItem(hwnd, IDC_WIZ_INSTALL), TRUE);
                    EnableWindow(GetDlgItem(hwnd, IDC_WIZ_CANCEL), TRUE);
                }
            } else {
                for id in [
                    IDC_WIZ_INSTALL,
                    IDC_WIZ_CANCEL,
                    IDC_WIZ_BROWSE,
                    IDC_WIZ_DIR_EDIT,
                ] {
                    unsafe {
                        EnableWindow(GetDlgItem(hwnd, id), TRUE);
                    }
                }
                let msg_text = err
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map_or("Installation failed.", String::as_str);
                show_message_box("Setup Error", msg_text, MB_OK | MB_ICONERROR);
            }
            0
        }
        WM_CLOSE => {
            let busy = WIZ_STATE
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|s| s.installing);
            if !busy {
                unsafe {
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_DESTROY => {
            let mut guard = WIZ_STATE.lock().unwrap();
            if let Some(st) = guard.take() {
                unsafe {
                    if st.hfont_title != 0 {
                        DeleteObject(st.hfont_title as *mut c_void);
                    }
                    if st.hfont_ui != 0 {
                        DeleteObject(st.hfont_ui as *mut c_void);
                    }
                    if st.hbg_brush != 0 {
                        DeleteObject(st.hbg_brush as *mut c_void);
                    }
                    if st.hicon != 0 {
                        DestroyIcon(st.hicon as HICON);
                    }
                }
            }
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn run_wizard_ui(opts: InstallOptions) -> i32 {
    {
        let mut guard = WIZ_STATE.lock().unwrap();
        *guard = Some(WizardState {
            hfont_title: 0,
            hfont_ui: 0,
            hicon: 0,
            hbg_brush: 0,
            installing: false,
            finished: false,
            opts,
        });
    }

    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_PROGRESS_CLASS | ICC_LINK_CLASS | ICC_STANDARD_CLASSES,
    };
    unsafe {
        InitCommonControlsEx(&icc);
    }

    let hinst = unsafe { GetModuleHandleW(ptr::null()) };
    let cls_w = to_wide("MpcPeRustSetupWizardClass");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wizard_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: ptr::null_mut(),
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: cls_w.as_ptr(),
        hIconSm: ptr::null_mut(),
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 514,
        bottom: 370,
    };
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    unsafe {
        AdjustWindowRect(&mut rc, style, FALSE);
    }
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    let sx = (unsafe { GetSystemMetrics(SM_CXSCREEN) } - w) / 2;
    let sy = (unsafe { GetSystemMetrics(SM_CYSCREEN) } - h) / 2;

    let win_title = to_wide(&format!(
        "MPC-PE {CURRENT_VERSION} (Pink Edition) Portable Setup (@code_ec)"
    ));
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls_w.as_ptr(),
            win_title.as_ptr(),
            style,
            sx,
            sy,
            w,
            h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        )
    };
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    0
}
