use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, GetStockObject, HBRUSH, HFONT, HGDIOBJ,
    SetBkMode, SetTextColor, DEFAULT_CHARSET, DEFAULT_GUI_FONT, FW_BOLD, FW_NORMAL, HDC,
    TRANSPARENT,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, Shell_NotifyIconW, FOS_FILEMUSTEXIST,
    FOS_PATHMUSTEXIST, NIIF_ERROR, NIIF_INFO, NIIF_WARNING, NIF_ICON, NIF_INFO, NIF_MESSAGE,
    NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuItem, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessageW, GetWindowTextLengthW, GetWindowTextW, HICON, LoadCursorW, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TrackPopupMenu, TranslateMessage,
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CB_ADDSTRING,
    CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW,
    CW_USEDEFAULT, ES_AUTOHSCROLL, GWLP_USERDATA, IDC_ARROW, IDYES, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MF_CHECKED, MF_DISABLED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE, SW_RESTORE,
    SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NCCREATE,
    WM_RBUTTONUP, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_TOOLWINDOW,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::auto_rename::perform_silent_rename;
use crate::config::{AppConfig, HotkeyPreset};
use crate::explorer::{get_active_explorer_targets, is_explorer_or_desktop_foreground};
use crate::hotkey::{HotkeyManager, HOTKEY_ID, WM_APP_TRIGGER_RENAME};
use crate::installer::{
    apply_system_integration, install_app, uninstall_app, TRAY_WINDOW_CLASS,
};

pub const WM_APP_TRAY_ICON: u32 = WM_APP + 100;
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 102;

const SETTINGS_WINDOW_CLASS: &str = "NameChangerSettingsWindowClass";

// Tray popup menu IDs
const IDM_OPEN_SETTINGS: usize = 1001;
const IDM_QUICK_RENAME: usize = 1002;
const IDM_TOGGLE_ACTIVE: usize = 1003;
const IDM_UNINSTALL: usize = 1004;
const IDM_EXIT: usize = 1005;

// Settings window control IDs
const IDC_EDIT_NAME: i32 = 2001;
const IDC_COMBO_HOTKEY: i32 = 2002;
const IDC_CHK_OUTER_ZIP: i32 = 2003;
const IDC_CHK_FLATTEN: i32 = 2004;
const IDC_CHK_NUMBERING: i32 = 2005;
const IDC_CHK_HOVER: i32 = 2006;
const IDC_CHK_CONTEXT_MENU: i32 = 2007;
const IDC_CHK_STARTUP: i32 = 2008;
const IDC_BTN_INSTALL_SAVE: i32 = 2009;
const IDC_BTN_RENAME_NOW: i32 = 2010;
const IDC_BTN_UNINSTALL: i32 = 2011;
const IDC_LBL_STATUS: i32 = 2012;

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide_slice(dst: &mut [u16], src: &str) {
    dst.fill(0);
    for (i, ch) in src.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = ch;
    }
}

pub fn init_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Generates a crisp 32x32 branded teal/indigo badge icon with a bold 'N' in pure Rust.
pub fn create_app_icon() -> HICON {
    const W: i32 = 32;
    const H: i32 = 32;
    let mut pixels = vec![0u8; (W * H * 4) as usize];
    let and_mask = vec![0u8; (W * H / 8) as usize];

    for y in 0..H {
        for x in 0..W {
            let idx = ((y * W + x) * 4) as usize;
            // Rounded square bounds
            let margin = 2;
            let in_box = x >= margin && x < W - margin && y >= margin && y < H - margin;
            let corner_cut = (x < margin + 3 && y < margin + 3 && (x - margin) + (y - margin) < 3)
                || (x >= W - margin - 3 && y < margin + 3 && (W - 1 - margin - x) + (y - margin) < 3)
                || (x < margin + 3 && y >= H - margin - 3 && (x - margin) + (H - 1 - margin - y) < 3)
                || (x >= W - margin - 3
                    && y >= H - margin - 3
                    && (W - 1 - margin - x) + (H - 1 - margin - y) < 3);

            if !in_box || corner_cut {
                // Transparent
                pixels[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            // Draw bold white 'N' inside
            let is_left_bar = x >= 8 && x <= 11 && y >= 8 && y <= 23;
            let is_right_bar = x >= 20 && x <= 23 && y >= 8 && y <= 23;
            let diag_x = 9 + ((y - 8) * 12) / 15;
            let is_diag = y >= 8 && y <= 23 && (x - diag_x).abs() <= 1 && x >= 9 && x <= 22;

            if is_left_bar || is_right_bar || is_diag {
                pixels[idx] = 255; // B
                pixels[idx + 1] = 255; // G
                pixels[idx + 2] = 255; // R
                pixels[idx + 3] = 255; // A
            } else {
                // Gradient teal-blue background (BGRA)
                let t = (x + y) as f32 / 62.0;
                let r = (14.0 + t * 22.0) as u8;
                let g = (116.0 + t * 48.0) as u8;
                let b = (144.0 + t * 70.0) as u8;
                pixels[idx] = b;
                pixels[idx + 1] = g;
                pixels[idx + 2] = r;
                pixels[idx + 3] = 255;
            }
        }
    }

    unsafe {
        CreateIcon(None, W, H, 1, 32, and_mask.as_ptr(), pixels.as_ptr())
            .unwrap_or(HICON::default())
    }
}

pub fn show_message_box(parent: HWND, title: &str, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    let title_w = to_wide_null(title);
    let text_w = to_wide_null(text);
    unsafe { MessageBoxW(parent, PCWSTR(text_w.as_ptr()), PCWSTR(title_w.as_ptr()), flags).0 }
}

pub fn pick_zip_or_file(owner: HWND) -> Option<PathBuf> {
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }.ok()?;

    let filter_name = to_wide_null("ZIP Archives (*.zip)");
    let filter_spec = to_wide_null("*.zip");
    let all_name = to_wide_null("All Files (*.*)");
    let all_spec = to_wide_null("*.*");

    let filters = [
        COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        },
        COMDLG_FILTERSPEC {
            pszName: PCWSTR(all_name.as_ptr()),
            pszSpec: PCWSTR(all_spec.as_ptr()),
        },
    ];

    unsafe {
        let _ = dialog.SetFileTypes(&filters);
        let opts = dialog.GetOptions().unwrap_or_default();
        let _ = dialog.SetOptions(opts | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST);
        let title_w = to_wide_null("Select ZIP archive or file to rename");
        let _ = dialog.SetTitle(PCWSTR(title_w.as_ptr()));
        if dialog.Show(owner).is_err() {
            return None;
        }
        let item: IShellItem = dialog.GetResult().ok()?;
        let pwstr: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        if pwstr.0.is_null() {
            return None;
        }
        let s = pwstr.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0 as *const _));
        s.map(PathBuf::from)
    }
}

struct AppState {
    config: AppConfig,
    active: bool,
    tray_hwnd: HWND,
    settings_hwnd: HWND,
    app_icon: HICON,
    bg_brush: HBRUSH,
    font_regular: HFONT,
    font_bold: HFONT,
    hotkey_mgr: Option<HotkeyManager>,
}

impl AppState {
    fn update_tray_tooltip(&self) {
        if self.tray_hwnd.0.is_null() {
            return;
        }
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.tray_hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_TIP;
        let tip = if self.config.saved_name.trim().is_empty() {
            "Name Changer (Click to set name)".to_string()
        } else if self.active {
            format!(
                "Name Changer: {} [{}]",
                self.config.saved_name.trim(),
                self.config.hotkey.label()
            )
        } else {
            "Name Changer (Paused)".to_string()
        };
        copy_wide_slice(&mut nid.szTip, &tip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn show_balloon(&self, title: &str, msg: &str, is_error: bool, is_warning: bool) {
        if self.tray_hwnd.0.is_null() {
            return;
        }
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.tray_hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = if is_error {
            NIIF_ERROR
        } else if is_warning {
            NIIF_WARNING
        } else {
            NIIF_INFO
        };
        copy_wide_slice(&mut nid.szInfoTitle, title);
        copy_wide_slice(&mut nid.szInfo, msg);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn refresh_hotkeys(&mut self) {
        if let Some(ref mut mgr) = self.hotkey_mgr {
            let should_enable = self.active && !self.config.saved_name.trim().is_empty();
            mgr.apply(self.config.hotkey, should_enable);
        }
        self.update_tray_tooltip();
    }
}

type SharedState = Rc<RefCell<AppState>>;

fn get_control_text(hwnd: HWND, id: i32) -> String {
    let ctrl = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, id) }
        .unwrap_or(HWND::default());
    if ctrl.0.is_null() {
        return String::new();
    }
    let len = unsafe { GetWindowTextLengthW(ctrl) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = unsafe { GetWindowTextW(ctrl, &mut buf) };
    String::from_utf16_lossy(&buf[..copied as usize])
}

fn set_control_text(hwnd: HWND, id: i32, text: &str) {
    let ctrl = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, id) }
        .unwrap_or(HWND::default());
    if !ctrl.0.is_null() {
        let w = to_wide_null(text);
        unsafe {
            let _ = SetWindowTextW(ctrl, PCWSTR(w.as_ptr()));
        }
    }
}

fn is_checked(hwnd: HWND, id: i32) -> bool {
    let ctrl = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, id) }
        .unwrap_or(HWND::default());
    if ctrl.0.is_null() {
        return false;
    }
    let res = unsafe { SendMessageW(ctrl, BM_GETCHECK, WPARAM(0), LPARAM(0)) };
    res.0 == 1
}

fn set_checked(hwnd: HWND, id: i32, checked: bool) {
    let ctrl = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, id) }
        .unwrap_or(HWND::default());
    if !ctrl.0.is_null() {
        unsafe {
            let _ = SendMessageW(ctrl, BM_SETCHECK, WPARAM(if checked { 1 } else { 0 }), LPARAM(0));
        }
    }
}

fn sync_ui_from_config(hwnd: HWND, cfg: &AppConfig) {
    set_control_text(hwnd, IDC_EDIT_NAME, &cfg.saved_name);

    let combo = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_COMBO_HOTKEY) }
        .unwrap_or(HWND::default());
    if !combo.0.is_null() {
        let idx = HotkeyPreset::all()
            .iter()
            .position(|&p| p == cfg.hotkey)
            .unwrap_or(0);
        unsafe {
            let _ = SendMessageW(combo, CB_SETCURSEL, WPARAM(idx), LPARAM(0));
        }
    }

    set_checked(hwnd, IDC_CHK_OUTER_ZIP, cfg.rename_outer_zip);
    set_checked(hwnd, IDC_CHK_FLATTEN, cfg.flatten_zip_folders);
    set_checked(hwnd, IDC_CHK_NUMBERING, cfg.add_numbering);
    set_checked(hwnd, IDC_CHK_HOVER, cfg.hover_fallback);
    set_checked(hwnd, IDC_CHK_CONTEXT_MENU, cfg.context_menu);
    set_checked(hwnd, IDC_CHK_STARTUP, cfg.run_at_startup);

    let status_text = if cfg.installed {
        format!(
            "Status: Installed & Running in Background Tray ({})",
            cfg.hotkey.label()
        )
    } else {
        "Status: Ready to Install (No CMD window — runs silently in Tray)".to_string()
    };
    set_control_text(hwnd, IDC_LBL_STATUS, &status_text);

    let install_btn_text = if cfg.installed {
        "Save && Hide to Tray"
    } else {
        "Install && Activate"
    };
    set_control_text(hwnd, IDC_BTN_INSTALL_SAVE, install_btn_text);

    let uninstall_btn =
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_BTN_UNINSTALL) }
            .unwrap_or(HWND::default());
    if !uninstall_btn.0.is_null() {
        unsafe {
            let _ = EnableWindow(uninstall_btn, cfg.installed);
        }
    }
}

fn read_config_from_ui(hwnd: HWND, cfg: &mut AppConfig) {
    cfg.saved_name = get_control_text(hwnd, IDC_EDIT_NAME).trim().to_string();

    let combo = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_COMBO_HOTKEY) }
        .unwrap_or(HWND::default());
    if !combo.0.is_null() {
        let idx = unsafe { SendMessageW(combo, CB_GETCURSEL, WPARAM(0), LPARAM(0)) }.0;
        if idx >= 0 && (idx as usize) < HotkeyPreset::all().len() {
            cfg.hotkey = HotkeyPreset::all()[idx as usize];
        }
    }

    cfg.rename_outer_zip = is_checked(hwnd, IDC_CHK_OUTER_ZIP);
    cfg.flatten_zip_folders = is_checked(hwnd, IDC_CHK_FLATTEN);
    cfg.rename_zip_folders = true;
    cfg.add_numbering = is_checked(hwnd, IDC_CHK_NUMBERING);
    cfg.hover_fallback = is_checked(hwnd, IDC_CHK_HOVER);
    cfg.context_menu = is_checked(hwnd, IDC_CHK_CONTEXT_MENU);
    cfg.run_at_startup = is_checked(hwnd, IDC_CHK_STARTUP);
}

fn create_control(
    parent: HWND,
    hinst: HINSTANCE,
    class_name: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: i32,
    font: HFONT,
) -> HWND {
    let cls_w = to_wide_null(class_name);
    let txt_w = to_wide_null(text);
    let hwnd = unsafe {
        CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(ex_style),
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(txt_w.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(style),
            x,
            y,
            w,
            h,
            parent,
            windows::Win32::UI::WindowsAndMessaging::HMENU(id as isize as *mut _),
            hinst,
            None,
        )
    }
    .unwrap_or(HWND::default());

    if !hwnd.0.is_null() && !font.0.is_null() {
        unsafe {
            let _ = SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        }
    }
    hwnd
}

fn scale(val: i32, dpi: u32) -> i32 {
    (val * dpi as i32) / 96
}

fn build_settings_controls(hwnd: HWND, state: &AppState) {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let s = |v: i32| scale(v, dpi);
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map(|m| m.into())
        .unwrap_or(HINSTANCE::default());

    let f_reg = state.font_regular;
    let f_bold = state.font_bold;

    let mut y = s(16);
    let margin = s(22);
    let width = s(456);

    // Title
    create_control(
        hwnd,
        hinst,
        "STATIC",
        "Name Changer — One-Click & Shortcut ZIP Renamer",
        WS_CHILD.0 | WS_VISIBLE.0,
        0,
        margin,
        y,
        width,
        s(24),
        0,
        f_bold,
    );
    y += s(26);

    // Status label
    create_control(
        hwnd,
        hinst,
        "STATIC",
        "",
        WS_CHILD.0 | WS_VISIBLE.0,
        0,
        margin,
        y,
        width,
        s(20),
        IDC_LBL_STATUS,
        f_reg,
    );
    y += s(30);

    // Saved Name Label + Input
    create_control(
        hwnd,
        hinst,
        "STATIC",
        "Target Name (used when pressing shortcut or right-click):",
        WS_CHILD.0 | WS_VISIBLE.0,
        0,
        margin,
        y,
        width,
        s(18),
        0,
        f_bold,
    );
    y += s(22);

    create_control(
        hwnd,
        hinst,
        "EDIT",
        "",
        WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32,
        0,
        margin,
        y,
        width,
        s(28),
        IDC_EDIT_NAME,
        f_reg,
    );
    y += s(38);

    // Hotkey selector
    create_control(
        hwnd,
        hinst,
        "STATIC",
        "Shortcut Key (click or hover a .zip in Explorer, then press):",
        WS_CHILD.0 | WS_VISIBLE.0,
        0,
        margin,
        y,
        width,
        s(18),
        0,
        f_bold,
    );
    y += s(22);

    let combo = create_control(
        hwnd,
        hinst,
        "COMBOBOX",
        "",
        WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | CBS_DROPDOWNLIST as u32,
        0,
        margin,
        y,
        width,
        s(140),
        IDC_COMBO_HOTKEY,
        f_reg,
    );
    for preset in HotkeyPreset::all() {
        let lbl = to_wide_null(preset.label());
        unsafe {
            let _ = SendMessageW(combo, CB_ADDSTRING, WPARAM(0), LPARAM(lbl.as_ptr() as isize));
        }
    }
    y += s(36);

    // Checkboxes
    let chk_style = WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32;
    let checkboxes = [
        (IDC_CHK_OUTER_ZIP, "Rename the .zip file itself to match"),
        (IDC_CHK_FLATTEN, "Rename & clean inner folders inside .zip into 1 folder"),
        (IDC_CHK_NUMBERING, "Add sequential numbers (_001, _002...)"),
        (IDC_CHK_HOVER, "Also detect hovered .zip file when none is clicked"),
        (IDC_CHK_CONTEXT_MENU, "Add Windows Right-Click menu (\"Rename with Name Changer\")"),
        (IDC_CHK_STARTUP, "Start silently in System Tray when Windows starts"),
    ];

    for (id, label) in checkboxes {
        create_control(
            hwnd,
            hinst,
            "BUTTON",
            label,
            chk_style,
            0,
            margin,
            y,
            width,
            s(22),
            id,
            f_reg,
        );
        y += s(26);
    }

    y += s(14);

    // Action Buttons
    create_control(
        hwnd,
        hinst,
        "BUTTON",
        "Install && Activate",
        WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
        0,
        margin,
        y,
        s(165),
        s(34),
        IDC_BTN_INSTALL_SAVE,
        f_bold,
    );

    create_control(
        hwnd,
        hinst,
        "BUTTON",
        "Rename a ZIP Now...",
        WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | BS_PUSHBUTTON as u32,
        0,
        margin + s(175),
        y,
        s(155),
        s(34),
        IDC_BTN_RENAME_NOW,
        f_reg,
    );

    create_control(
        hwnd,
        hinst,
        "BUTTON",
        "Uninstall",
        WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | BS_PUSHBUTTON as u32,
        0,
        margin + s(340),
        y,
        s(116),
        s(34),
        IDC_BTN_UNINSTALL,
        f_reg,
    );
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let raw_ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw_ptr == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state_rc = &*(raw_ptr as *const SharedState);

    match msg {
        WM_CREATE => {
            let st = state_rc.borrow();
            build_settings_controls(hwnd, &st);
            sync_ui_from_config(hwnd, &st.config);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut _);
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00222222));
            let st = state_rc.borrow();
            LRESULT(st.bg_brush.0 as isize)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            match id {
                IDC_BTN_INSTALL_SAVE => {
                    let mut cfg = {
                        let st = state_rc.borrow();
                        st.config.clone()
                    };
                    read_config_from_ui(hwnd, &mut cfg);
                    if cfg.saved_name.is_empty() {
                        show_message_box(
                            hwnd,
                            "Name Required",
                            "Please enter a Target Name (for example: Pintu_chaudhary_06_DS_sem5) before activating.",
                            MB_OK | MB_ICONWARNING,
                        );
                        return LRESULT(0);
                    }

                    let _was_installed = cfg.installed;
                    match install_app(&mut cfg) {
                        Ok(installed_exe) => {
                            {
                                let mut st = state_rc.borrow_mut();
                                st.config = cfg.clone();
                                st.active = true;
                                st.refresh_hotkeys();
                                sync_ui_from_config(hwnd, &st.config);
                            }

                            // Check if running from the install directory or portable location
                            let cur_exe = std::env::current_exe().unwrap_or_default();
                            let same_exe = cur_exe
                                .to_string_lossy()
                                .eq_ignore_ascii_case(&installed_exe.to_string_lossy());

                            if !same_exe {
                                // Destroy current window cleanly BEFORE spawning the installed tray instance
                                // so FindWindowW in the new process does not see our closing tray window.
                                let tray_hwnd = state_rc.borrow().tray_hwnd;
                                let _ = DestroyWindow(tray_hwnd);
                                let _ = std::process::Command::new(&installed_exe)
                                    .arg("--tray-installed")
                                    .spawn();
                            } else {
                                let _ = ShowWindow(hwnd, SW_HIDE);
                                let st = state_rc.borrow();
                                st.show_balloon(
                                    "Name Changer Active",
                                    &format!(
                                        "Target: '{}' | Click or hover a .zip and press {}!",
                                        cfg.saved_name,
                                        cfg.hotkey.label()
                                    ),
                                    false,
                                    false,
                                );
                            }
                        }
                        Err(e) => {
                            show_message_box(
                                hwnd,
                                "Install Failed",
                                &format!("Could not install Name Changer:\n{}", e),
                                MB_OK | MB_ICONERROR,
                            );
                        }
                    }
                }
                IDC_BTN_RENAME_NOW => {
                    let mut cfg = state_rc.borrow().config.clone();
                    read_config_from_ui(hwnd, &mut cfg);
                    if cfg.saved_name.is_empty() {
                        show_message_box(
                            hwnd,
                            "Name Required",
                            "Please enter a Target Name first.",
                            MB_OK | MB_ICONWARNING,
                        );
                        return LRESULT(0);
                    }
                    if let Some(file_path) = pick_zip_or_file(hwnd) {
                        let _ = cfg.save();
                        state_rc.borrow_mut().config = cfg.clone();
                        match perform_silent_rename(&[file_path], &cfg) {
                            Ok(summary) => {
                                show_message_box(
                                    hwnd,
                                    "Renamed Successfully",
                                    &summary,
                                    MB_OK | MB_ICONINFORMATION,
                                );
                            }
                            Err(e) => {
                                show_message_box(
                                    hwnd,
                                    "Rename Error",
                                    &format!("{}", e),
                                    MB_OK | MB_ICONERROR,
                                );
                            }
                        }
                    }
                }
                IDC_BTN_UNINSTALL => {
                    let answer = show_message_box(
                        hwnd,
                        "Uninstall Name Changer",
                        "Remove Windows startup, right-click context menu, and background service?",
                        MB_YESNO | MB_ICONWARNING,
                    );
                    if answer == IDYES.0 {
                        let _ = uninstall_app();
                        show_message_box(
                            hwnd,
                            "Uninstalled",
                            "Name Changer has been removed from startup and context menus.",
                            MB_OK | MB_ICONINFORMATION,
                        );
                        let tray_hwnd = state_rc.borrow().tray_hwnd;
                        let _ = PostMessageW(tray_hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let installed = state_rc.borrow().config.installed;
            if installed {
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                let tray_hwnd = state_rc.borrow().tray_hwnd;
                let _ = PostMessageW(tray_hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            state_rc.borrow_mut().settings_hwnd = HWND::default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Box::from_raw(raw_ptr as *mut SharedState);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_or_focus_settings(state_rc: &SharedState) {
    let existing = state_rc.borrow().settings_hwnd;
    if !existing.0.is_null() {
        unsafe {
            let _ = ShowWindow(existing, SW_RESTORE);
            let _ = ShowWindow(existing, SW_SHOW);
            let _ = SetForegroundWindow(existing);
        }
        return;
    }

    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map(|m| m.into())
        .unwrap_or(HINSTANCE::default());

    let cls_w = to_wide_null(SETTINGS_WINDOW_CLASS);
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(settings_wnd_proc),
        hInstance: hinst,
        hIcon: state_rc.borrow().app_icon,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        hbrBackground: state_rc.borrow().bg_brush,
        lpszClassName: PCWSTR(cls_w.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let title_w = to_wide_null("Name Changer — Setup & Settings");
    let raw_ptr = Box::into_raw(Box::new(Rc::clone(state_rc)));

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            516,
            456,
            None,
            None,
            hinst,
            Some(raw_ptr as *const _),
        )
    }
    .unwrap_or(HWND::default());

    if !hwnd.0.is_null() {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        let w = scale(516, dpi);
        let h = scale(456, dpi);
        unsafe {
            let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        state_rc.borrow_mut().settings_hwnd = hwnd;
    }
}

fn show_tray_context_menu(hwnd: HWND, state_rc: &SharedState) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };

    let (saved_name, hotkey_label, active, installed) = {
        let st = state_rc.borrow();
        (
            st.config.saved_name.clone(),
            st.config.hotkey.label().to_string(),
            st.active,
            st.config.installed,
        )
    };

    let header_str = if saved_name.trim().is_empty() {
        "Target Name: (Not Set)".to_string()
    } else {
        format!("Target: {} [{}]", saved_name.trim(), hotkey_label)
    };

    let header_w = to_wide_null(&header_str);
    let settings_w = to_wide_null("Settings / Change Target Name...");
    let quick_w = to_wide_null("Rename a ZIP File Now...");
    let active_w = to_wide_null("Shortcut Listener Active");
    let uninstall_w = to_wide_null("Uninstall Name Changer");
    let exit_w = to_wide_null("Exit");

    unsafe {
        let _ = AppendMenuW(menu, MF_STRING | MF_DISABLED | MF_GRAYED, 0, PCWSTR(header_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN_SETTINGS, PCWSTR(settings_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, IDM_QUICK_RENAME, PCWSTR(quick_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, IDM_TOGGLE_ACTIVE, PCWSTR(active_w.as_ptr()));
        let _ = CheckMenuItem(
            menu,
            IDM_TOGGLE_ACTIVE as u32,
            if active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        if installed {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, IDM_UNINSTALL, PCWSTR(uninstall_w.as_ptr()));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, IDM_EXIT, PCWSTR(exit_w.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
    }
}

fn handle_hotkey_rename(state_rc: &SharedState) {
    let (active, cfg) = {
        let st = state_rc.borrow();
        (st.active, st.config.clone())
    };
    if !active {
        return;
    }

    // Only act when user is in Windows File Explorer or Desktop (or hovering over one)
    if !is_explorer_or_desktop_foreground() && (!cfg.hover_fallback || get_active_explorer_targets(true).is_empty()) {
        return;
    }

    if cfg.saved_name.trim().is_empty() {
        open_or_focus_settings(state_rc);
        return;
    }

    let targets = get_active_explorer_targets(cfg.hover_fallback);
    if targets.is_empty() {
        state_rc.borrow().show_balloon(
            "Name Changer",
            "Click or hover over a .zip file in Explorer, then press the shortcut.",
            false,
            true,
        );
        return;
    }

    match perform_silent_rename(&targets, &cfg) {
        Ok(summary) => {
            state_rc
                .borrow()
                .show_balloon("Name Changer", &summary, false, false);
        }
        Err(e) => {
            state_rc.borrow().show_balloon(
                "Name Changer Error",
                &format!("{}", e),
                true,
                false,
            );
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let raw_ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw_ptr == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state_rc = &*(raw_ptr as *const SharedState);

    match msg {
        WM_APP_TRAY_ICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP {
                show_tray_context_menu(hwnd, state_rc);
            } else if event == WM_LBUTTONDBLCLK || event == WM_LBUTTONUP {
                open_or_focus_settings(state_rc);
            }
            LRESULT(0)
        }
        WM_APP_SHOW_SETTINGS => {
            open_or_focus_settings(state_rc);
            LRESULT(0)
        }
        WM_APP_TRIGGER_RENAME => {
            handle_hotkey_rename(state_rc);
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_ID {
                handle_hotkey_rename(state_rc);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                IDM_OPEN_SETTINGS => open_or_focus_settings(state_rc),
                IDM_QUICK_RENAME => {
                    let cfg = state_rc.borrow().config.clone();
                    if cfg.saved_name.trim().is_empty() {
                        open_or_focus_settings(state_rc);
                    } else if let Some(path) = pick_zip_or_file(hwnd) {
                        match perform_silent_rename(&[path], &cfg) {
                            Ok(msg) => state_rc.borrow().show_balloon("Name Changer", &msg, false, false),
                            Err(e) => state_rc.borrow().show_balloon("Rename Error", &e.to_string(), true, false),
                        }
                    }
                }
                IDM_TOGGLE_ACTIVE => {
                    let mut st = state_rc.borrow_mut();
                    st.active = !st.active;
                    st.refresh_hotkeys();
                }
                IDM_UNINSTALL => {
                    let _ = uninstall_app();
                    let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                IDM_EXIT => {
                    let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            state_rc.borrow_mut().hotkey_mgr.take();
            let settings = state_rc.borrow().settings_hwnd;
            if !settings.0.is_null() {
                let _ = DestroyWindow(settings);
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Box::from_raw(raw_ptr as *mut SharedState);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_tray_and_gui(show_settings_on_start: bool, show_installed_toast: bool) {
    // If background tray is already running, focus its settings window and exit
    let class_w = to_wide_null(TRAY_WINDOW_CLASS);
    let existing = unsafe { FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) }
        .unwrap_or(HWND::default());
    if !existing.0.is_null() {
        if show_settings_on_start {
            unsafe {
                let _ = PostMessageW(existing, WM_APP_SHOW_SETTINGS, WPARAM(0), LPARAM(0));
            }
        }
        return;
    }

    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map(|m| m.into())
        .unwrap_or(HINSTANCE::default());

    let app_icon = create_app_icon();
    let bg_brush = unsafe { CreateSolidBrush(COLORREF(0x00F9F9F9)) };

    let segoe = to_wide_null("Segoe UI");
    let font_regular = unsafe {
        CreateFontW(
            -15,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            0,
            0,
            0,
            0,
            PCWSTR(segoe.as_ptr()),
        )
    };
    let font_bold = unsafe {
        CreateFontW(
            -16,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            0,
            0,
            0,
            0,
            PCWSTR(segoe.as_ptr()),
        )
    };

    let cfg = AppConfig::load();
    // Refresh registry integration if installed
    if cfg.installed {
        if let Ok(cur) = std::env::current_exe() {
            let _ = apply_system_integration(&cfg, &cur);
        }
    }

    let state = Rc::new(RefCell::new(AppState {
        config: cfg,
        active: true,
        tray_hwnd: HWND::default(),
        settings_hwnd: HWND::default(),
        app_icon,
        bg_brush,
        font_regular: if font_regular.0.is_null() {
            HFONT(unsafe { GetStockObject(DEFAULT_GUI_FONT) }.0)
        } else {
            font_regular
        },
        font_bold: if font_bold.0.is_null() {
            HFONT(unsafe { GetStockObject(DEFAULT_GUI_FONT) }.0)
        } else {
            font_bold
        },
        hotkey_mgr: None,
    }));

    let wc = WNDCLASSW {
        lpfnWndProc: Some(tray_wnd_proc),
        hInstance: hinst,
        hIcon: app_icon,
        lpszClassName: PCWSTR(class_w.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let title_w = to_wide_null("NameChangerTray");
    let raw_ptr = Box::into_raw(Box::new(Rc::clone(&state)));

    let tray_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            Some(raw_ptr as *const _),
        )
    }
    .unwrap_or(HWND::default());

    if tray_hwnd.0.is_null() {
        return;
    }

    // Add Tray Icon
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = tray_hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY_ICON;
    nid.hIcon = app_icon;
    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    copy_wide_slice(&mut nid.szTip, "Name Changer");
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }

    {
        let mut st = state.borrow_mut();
        st.tray_hwnd = tray_hwnd;
        st.hotkey_mgr = Some(HotkeyManager::new(tray_hwnd));
        st.refresh_hotkeys();
    }

    if show_installed_toast {
        let st = state.borrow();
        st.show_balloon(
            "Name Changer Installed!",
            &format!(
                "Running in tray. Click or hover a .zip and press {} to rename to '{}'.",
                st.config.hotkey.label(),
                st.config.saved_name
            ),
            false,
            false,
        );
    } else if show_settings_on_start {
        open_or_focus_settings(&state);
    }

    // Standard Win32 Message Loop
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let settings_hwnd = state.borrow().settings_hwnd;
            if !settings_hwnd.0.is_null()
                && windows::Win32::UI::WindowsAndMessaging::IsDialogMessageW(settings_hwnd, &msg)
                    .as_bool()
            {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !app_icon.0.is_null() {
            let _ = DestroyIcon(app_icon);
        }
        if !bg_brush.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(bg_brush.0));
        }
        if !font_regular.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(font_regular.0));
        }
        if !font_bold.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(font_bold.0));
        }
    }
}

/// Runs a one-shot silent rename from Windows Right-Click Context Menu (`--rename <path>`).
pub fn run_context_menu_rename(path: PathBuf) {
    let cfg = AppConfig::load();
    if cfg.saved_name.trim().is_empty() {
        run_tray_and_gui(true, false);
        return;
    }

    match perform_silent_rename(&[path], &cfg) {
        Ok(summary) => {
            // If tray is already running, ask it or just show a brief non-blocking notification?
            // Even cleaner: spawn a tiny 3-second temporary tray balloon OR check if tray exists.
            show_transient_balloon("Name Changer", &summary, false);
        }
        Err(e) => {
            show_message_box(
                HWND::default(),
                "Name Changer Error",
                &format!("Failed to rename:\n{}", e),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

unsafe extern "system" fn toast_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn show_transient_balloon(title: &str, msg: &str, is_error: bool) {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map(|m| m.into())
        .unwrap_or(HINSTANCE::default());
    let icon = create_app_icon();
    let cls_w = to_wide_null("NameChangerToastTmpClass");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(toast_wnd_proc),
        hInstance: hinst,
        lpszClassName: PCWSTR(cls_w.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR::null(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
    }
    .unwrap_or(HWND::default());

    if !hwnd.0.is_null() {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 99;
        nid.uFlags = NIF_ICON | NIF_INFO | NIF_TIP;
        nid.hIcon = icon;
        nid.dwInfoFlags = if is_error { NIIF_ERROR } else { NIIF_INFO };
        copy_wide_slice(&mut nid.szTip, "Name Changer");
        copy_wide_slice(&mut nid.szInfoTitle, title);
        copy_wide_slice(&mut nid.szInfo, msg);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
        std::thread::sleep(std::time::Duration::from_millis(2500));
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            let _ = DestroyWindow(hwnd);
        }
    }
    if !icon.0.is_null() {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}

#[allow(dead_code)]
fn _unused_rect(_r: RECT) {}
