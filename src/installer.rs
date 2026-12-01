use anyhow::{Context, Result};
use std::fs;
use std::path::Path;
use windows::core::{PCWSTR, w};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

use crate::config::AppConfig;

pub const TRAY_WINDOW_CLASS: &str = "NameChangerTrayHiddenClass";

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_set_sz(root: HKEY, subkey: &str, value_name: Option<&str>, data: &str) -> Result<()> {
    let subkey_w = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status.is_err() {
        anyhow::bail!("RegCreateKeyExW failed for '{}': {:?}", subkey, status);
    }

    let val_w = value_name.map(to_wide_null);
    let data_w = to_wide_null(data);
    let data_bytes = unsafe {
        std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2)
    };

    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            val_w.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            0,
            REG_SZ,
            Some(data_bytes),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_res.is_err() {
        anyhow::bail!("RegSetValueExW failed for '{}': {:?}", subkey, set_res);
    }
    Ok(())
}

fn reg_delete_value(root: HKEY, subkey: &str, value_name: &str) {
    let subkey_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status.is_ok() {
        unsafe {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
    }
}

fn reg_delete_tree(root: HKEY, subkey: &str) {
    let subkey_w = to_wide_null(subkey);
    unsafe {
        let _ = RegDeleteTreeW(root, PCWSTR(subkey_w.as_ptr()));
    }
}

/// Closes any existing background tray instance so the exe can be replaced cleanly.
pub fn stop_running_tray_instance() {
    let class_w = to_wide_null(TRAY_WINDOW_CLASS);
    for _ in 0..10 {
        let hwnd: HWND = unsafe {
            FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null())
        }.unwrap_or(HWND::default());
        if hwnd.0.is_null() {
            break;
        }
        unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, None, None);
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

pub fn apply_system_integration(cfg: &AppConfig, exe_path: &Path) -> Result<()> {
    let exe_str = exe_path.to_string_lossy().to_string();

    // 1. Windows Startup
    let run_key = r"Software\Microsoft\Windows\CurrentVersion\Run";
    if cfg.run_at_startup {
        let cmd = format!("\"{}\" --tray", exe_str);
        reg_set_sz(HKEY_CURRENT_USER, run_key, Some("NameChanger"), &cmd)?;
    } else {
        reg_delete_value(HKEY_CURRENT_USER, run_key, "NameChanger");
    }

    // 2. Right-Click Context Menu for .zip and folders
    let zip_menu_key = r"Software\Classes\SystemFileAssociations\.zip\shell\NameChanger";
    let zip_cmd_key = r"Software\Classes\SystemFileAssociations\.zip\shell\NameChanger\command";
    let dir_menu_key = r"Software\Classes\Directory\shell\NameChanger";
    let dir_cmd_key = r"Software\Classes\Directory\shell\NameChanger\command";

    if cfg.context_menu {
        let label = if cfg.saved_name.trim().is_empty() {
            "Rename with Name Changer".to_string()
        } else {
            format!("Rename to \"{}\" (Name Changer)", cfg.saved_name.trim())
        };
        let icon = format!("{},0", exe_str);
        let cmd = format!("\"{}\" --rename \"%1\"", exe_str);

        reg_set_sz(HKEY_CURRENT_USER, zip_menu_key, None, &label)?;
        reg_set_sz(HKEY_CURRENT_USER, zip_menu_key, Some("Icon"), &icon)?;
        reg_set_sz(HKEY_CURRENT_USER, zip_cmd_key, None, &cmd)?;

        reg_set_sz(HKEY_CURRENT_USER, dir_menu_key, None, &label)?;
        reg_set_sz(HKEY_CURRENT_USER, dir_menu_key, Some("Icon"), &icon)?;
        reg_set_sz(HKEY_CURRENT_USER, dir_cmd_key, None, &cmd)?;
    } else {
        reg_delete_tree(HKEY_CURRENT_USER, zip_menu_key);
        reg_delete_tree(HKEY_CURRENT_USER, dir_menu_key);
    }

    Ok(())
}

pub fn install_app(cfg: &mut AppConfig) -> Result<std::path::PathBuf> {
    let install_dir = AppConfig::install_dir();
    fs::create_dir_all(&install_dir)
        .with_context(|| format!("Failed creating install dir '{}'", install_dir.display()))?;

    let target_exe = AppConfig::installed_exe_path();
    let current_exe = std::env::current_exe()?;

    // Copy current exe to %LOCALAPPDATA%\NameChanger\NameChanger.exe if running from elsewhere
    let same_path = current_exe.to_string_lossy().eq_ignore_ascii_case(&target_exe.to_string_lossy());
    if !same_path {
        stop_running_tray_instance();
        fs::copy(&current_exe, &target_exe).with_context(|| {
            format!(
                "Failed copying '{}' to '{}'",
                current_exe.display(),
                target_exe.display()
            )
        })?;

        // Also copy CLI companion if present alongside current exe
        if let Some(cur_dir) = current_exe.parent() {
            let cli_src = cur_dir.join("name_changer_cli.exe");
            if cli_src.exists() {
                let _ = fs::copy(&cli_src, install_dir.join("name_changer_cli.exe"));
            }
        }
    }

    cfg.installed = true;
    cfg.save()?;
    apply_system_integration(cfg, &target_exe)?;

    Ok(target_exe)
}

pub fn uninstall_app() -> Result<()> {
    stop_running_tray_instance();

    reg_delete_value(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        "NameChanger",
    );
    reg_delete_tree(
        HKEY_CURRENT_USER,
        r"Software\Classes\SystemFileAssociations\.zip\shell\NameChanger",
    );
    reg_delete_tree(
        HKEY_CURRENT_USER,
        r"Software\Classes\Directory\shell\NameChanger",
    );

    let mut cfg = AppConfig::load();
    cfg.installed = false;
    let _ = cfg.save();

    // Remove installed binary if not currently running from it
    let target_exe = AppConfig::installed_exe_path();
    if let Ok(cur) = std::env::current_exe() {
        if !cur.to_string_lossy().eq_ignore_ascii_case(&target_exe.to_string_lossy()) {
            let _ = fs::remove_file(&target_exe);
        }
    }

    Ok(())
}

/// Ensures unused `w` import warning doesn't fire if unused.
#[allow(dead_code)]
fn _unused_marker() {
    let _ = w!("");
}
