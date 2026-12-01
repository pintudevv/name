use std::path::{Path, PathBuf};
use windows::core::{Interface, PCWSTR, PWSTR, VARIANT, w};
use windows::Win32::Foundation::{HWND, MAX_PATH, POINT, S_OK};
use windows::Win32::System::Com::{
    CoCreateInstance, IServiceProvider, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IFolderView, IPersistFolder2, IShellBrowser, IShellItem, IShellItemArray, IShellWindows,
    SHChangeNotify, SHGetPathFromIDListW, ShellWindows, IWebBrowserApp, SHCNE_UPDATEDIR,
    SHCNF_PATHW, SIGDN_FILESYSPATH, SVGIO_SELECTION, SWC_DESKTOP, SWFO_NEEDDISPATCH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, IsWindowVisible,
    WindowFromPoint, GA_ROOT,
};

/// SID_STopLevelBrowser = {4C96BE40-915C-11CF-99D3-00AA004AE837}
const SID_STOP_LEVEL_BROWSER: windows::core::GUID =
    windows::core::GUID::from_u128(0x4C96BE40_915C_11CF_99D3_00AA004AE837);

fn get_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn classify_shell_window(hwnd: HWND) -> (bool, bool) {
    if hwnd.0.is_null() {
        return (false, false);
    }
    let cls = get_window_class(hwnd);
    let is_desktop = cls == "Progman" || cls == "WorkerW";
    let is_explorer = cls == "CabinetWClass" || cls == "ExploreWClass";
    (is_desktop, is_explorer)
}

/// Finds the currently visible ShellTabWindowClass child inside a Win11 Explorer window.
fn find_active_explorer_tab(fg_hwnd: HWND) -> Option<HWND> {
    let mut child = HWND::default();
    loop {
        child = unsafe { FindWindowExW(fg_hwnd, child, w!("ShellTabWindowClass"), PCWSTR::null()) }
            .unwrap_or(HWND::default());
        if child.0.is_null() {
            break;
        }
        if unsafe { IsWindowVisible(child) }.as_bool() {
            return Some(child);
        }
    }
    None
}

pub fn is_explorer_or_desktop_foreground() -> bool {
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let (is_desktop, is_explorer) = classify_shell_window(fg_hwnd);
    is_desktop || is_explorer
}

fn find_target_shell_hwnd(allow_hover: bool) -> Option<(HWND, bool, bool)> {
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let (fg_desk, fg_exp) = classify_shell_window(fg_hwnd);
    if fg_desk || fg_exp {
        return Some((fg_hwnd, fg_desk, true));
    }

    if allow_hover {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            let under = unsafe { WindowFromPoint(pt) };
            if !under.0.is_null() {
                let root = unsafe { GetAncestor(under, GA_ROOT) };
                let (h_desk, h_exp) = classify_shell_window(root);
                if h_desk || h_exp {
                    return Some((root, h_desk, false));
                }
            }
        }
    }

    None
}

fn get_browser_for_target(target_hwnd: HWND, is_desktop: bool) -> Option<IShellBrowser> {
    let shell_windows: IShellWindows =
        unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL) }.ok()?;

    if is_desktop {
        let mut desktop_hwnd = 0i32;
        let vt_empty = VARIANT::default();
        let disp = unsafe {
            shell_windows.FindWindowSW(
                &vt_empty,
                &vt_empty,
                SWC_DESKTOP,
                &mut desktop_hwnd,
                SWFO_NEEDDISPATCH,
            )
        }
        .ok()?;
        let browser: IWebBrowserApp = disp.cast().ok()?;
        let sp: IServiceProvider = browser.cast().ok()?;
        let sb: IShellBrowser = unsafe { sp.QueryService(&SID_STOP_LEVEL_BROWSER) }.ok()?;
        return Some(sb);
    }

    // Explorer window (Win10 or Win11 tabbed)
    let active_tab = find_active_explorer_tab(target_hwnd);
    let count = unsafe { shell_windows.Count() }.ok()?;
    let mut fallback_sb: Option<IShellBrowser> = None;

    for i in 0..count {
        let vt_idx = VARIANT::from(i);
        let Ok(disp) = (unsafe { shell_windows.Item(&vt_idx) }) else {
            continue;
        };
        let Ok(browser) = disp.cast::<IWebBrowserApp>() else {
            continue;
        };
        let Ok(hwnd_val) = (unsafe { browser.HWND() }) else {
            continue;
        };
        if hwnd_val.0 != target_hwnd.0 as isize {
            continue;
        }

        let Ok(sp) = browser.cast::<IServiceProvider>() else {
            continue;
        };
        let Ok(sb) = (unsafe { sp.QueryService::<IShellBrowser>(&SID_STOP_LEVEL_BROWSER) }) else {
            continue;
        };

        if let Some(tab_hwnd) = active_tab {
            if let Ok(sb_hwnd) = unsafe { sb.GetWindow() } {
                if sb_hwnd == tab_hwnd {
                    return Some(sb);
                }
            }
        }

        // On Win11 tabbed Explorer, only the active tab's view window is visible
        if let Ok(view) = unsafe { sb.QueryActiveShellView() } {
            if let Ok(view_hwnd) = unsafe { view.GetWindow() } {
                if unsafe { IsWindowVisible(view_hwnd) }.as_bool() {
                    return Some(sb);
                }
            }
        }

        if fallback_sb.is_none() {
            fallback_sb = Some(sb);
        }
    }

    fallback_sb
}

fn get_folder_path_from_view(folder_view: &IFolderView, is_desktop: bool) -> Option<PathBuf> {
    if let Ok(persist) = unsafe { folder_view.GetFolder::<IPersistFolder2>() } {
        if let Ok(pidl) = unsafe { persist.GetCurFolder() } {
            let mut path_buf = [0u16; MAX_PATH as usize];
            let ok = unsafe { SHGetPathFromIDListW(pidl, &mut path_buf) };
            unsafe {
                windows::Win32::System::Com::CoTaskMemFree(Some(pidl as *const _));
            }
            if ok.as_bool() {
                let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
                let s = String::from_utf16_lossy(&path_buf[..len]);
                if !s.is_empty() {
                    return Some(PathBuf::from(s));
                }
            }
        }
    }

    if is_desktop {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let desktop = PathBuf::from(profile).join("Desktop");
            if desktop.is_dir() {
                return Some(desktop);
            }
        }
    }

    None
}

fn match_name_in_dir(folder_dir: &Path, raw_name: &str) -> Option<PathBuf> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = folder_dir.join(trimmed);
    if direct.exists() {
        return Some(direct);
    }
    let with_zip = folder_dir.join(format!("{}.zip", trimmed));
    if with_zip.is_file() {
        return Some(with_zip);
    }
    None
}

fn get_hovered_item_path(folder_dir: &Path) -> Option<PathBuf> {
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return None;
    }

    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let mut current = unsafe { uia.ElementFromPoint(pt) }.ok()?;
    let walker = unsafe { uia.ControlViewWalker() }.ok();

    for _ in 0..4 {
        if let Ok(bstr_name) = unsafe { current.CurrentName() } {
            if let Some(found) = match_name_in_dir(folder_dir, &bstr_name.to_string()) {
                return Some(found);
            }
        }
        let Some(ref w) = walker else {
            break;
        };
        let Ok(parent) = (unsafe { w.GetParentElement(&current) }) else {
            break;
        };
        current = parent;
    }

    None
}

/// Gets the clicked/selected (or hovered, if `allow_hover` is true) file or folder paths
/// from the currently active Windows Explorer window or Desktop.
pub fn get_active_explorer_targets(allow_hover: bool) -> Vec<PathBuf> {
    let Some((target_hwnd, is_desktop, is_fg)) = find_target_shell_hwnd(allow_hover) else {
        return Vec::new();
    };

    let Some(sb) = get_browser_for_target(target_hwnd, is_desktop) else {
        // Desktop fallback if IShellBrowser lookup failed while hovering Desktop
        if is_desktop && allow_hover {
            if let Ok(profile) = std::env::var("USERPROFILE") {
                let desktop = PathBuf::from(profile).join("Desktop");
                if let Some(hovered) = get_hovered_item_path(&desktop) {
                    return vec![hovered];
                }
            }
        }
        return Vec::new();
    };

    let Ok(shell_view) = (unsafe { sb.QueryActiveShellView() }) else {
        return Vec::new();
    };
    let Ok(folder_view) = shell_view.cast::<IFolderView>() else {
        return Vec::new();
    };

    // 1. Try selected/clicked items first (when Explorer/Desktop is focused)
    if is_fg {
        let mut selected = Vec::new();
        if let Ok(item_array) = unsafe { folder_view.Items::<IShellItemArray>(SVGIO_SELECTION) } {
            if let Ok(count) = unsafe { item_array.GetCount() } {
                for i in 0..count {
                    if let Ok(shell_item) = unsafe { item_array.GetItemAt(i) } {
                        if let Some(p) = shell_item_to_path(&shell_item) {
                            selected.push(p);
                        }
                    }
                }
            }
        }
        if !selected.is_empty() {
            return selected;
        }
    }

    // 2. Hover fallback: check if cursor is hovering over an item in the target folder
    if allow_hover {
        if let Some(folder_dir) = get_folder_path_from_view(&folder_view, is_desktop) {
            if let Some(hovered_path) = get_hovered_item_path(&folder_dir) {
                return vec![hovered_path];
            }
        }
    }

    Vec::new()
}

fn shell_item_to_path(item: &IShellItem) -> Option<PathBuf> {
    let pwstr: PWSTR = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    if pwstr.0.is_null() {
        return None;
    }
    let s = unsafe { pwstr.to_string() }.ok();
    unsafe {
        windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0 as *const _));
    }
    s.map(PathBuf::from)
}

/// Notifies Windows Explorer that the parent directory contents changed so it refreshes immediately.
pub fn notify_explorer_refresh(dir: &Path) {
    let mut path_w: Vec<u16> = dir.to_string_lossy().encode_utf16().collect();
    path_w.push(0);
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEDIR,
            SHCNF_PATHW,
            Some(path_w.as_ptr() as *const _),
            None,
        );
    }
}

#[allow(dead_code)]
fn _check_s_ok() {
    let _ = S_OK;
    let _ = std::mem::size_of::<ITEMIDLIST>();
}
