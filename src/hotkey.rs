use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, VK_CONTROL, VK_LCONTROL, VK_LSHIFT, VK_N, VK_R, VK_RCONTROL, VK_RSHIFT, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::config::HotkeyPreset;

pub const WM_APP_TRIGGER_RENAME: u32 = WM_APP + 101;
pub const HOTKEY_ID: i32 = 1;

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static HOOK_ENABLED: AtomicBool = AtomicBool::new(false);
static CTRL_DOWN: AtomicBool = AtomicBool::new(false);
static SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
static OTHER_KEY_PRESSED: AtomicBool = AtomicBool::new(false);
static CHORD_ARMED: AtomicBool = AtomicBool::new(false);
static LAST_TRIGGER_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn is_ctrl_vk(vk: u16) -> bool {
    vk == VK_CONTROL.0 || vk == VK_LCONTROL.0 || vk == VK_RCONTROL.0
}

fn is_shift_vk(vk: u16) -> bool {
    vk == VK_SHIFT.0 || vk == VK_LSHIFT.0 || vk == VK_RSHIFT.0
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && HOOK_ENABLED.load(Ordering::Relaxed) {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode as u16;
        let msg = wparam.0 as u32;

        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

        if is_down {
            if is_ctrl_vk(vk) {
                CTRL_DOWN.store(true, Ordering::Relaxed);
                if SHIFT_DOWN.load(Ordering::Relaxed) && !OTHER_KEY_PRESSED.load(Ordering::Relaxed) {
                    CHORD_ARMED.store(true, Ordering::Relaxed);
                }
            } else if is_shift_vk(vk) {
                SHIFT_DOWN.store(true, Ordering::Relaxed);
                if CTRL_DOWN.load(Ordering::Relaxed) && !OTHER_KEY_PRESSED.load(Ordering::Relaxed) {
                    CHORD_ARMED.store(true, Ordering::Relaxed);
                }
            } else {
                // Any non-Ctrl/non-Shift key invalidates the pure Ctrl+Shift tap chord
                OTHER_KEY_PRESSED.store(true, Ordering::Relaxed);
                CHORD_ARMED.store(false, Ordering::Relaxed);
            }
        } else if is_up {
            if is_ctrl_vk(vk) || is_shift_vk(vk) {
                if CHORD_ARMED.swap(false, Ordering::Relaxed)
                    && !OTHER_KEY_PRESSED.load(Ordering::Relaxed)
                {
                    let now = now_ms();
                    let prev = LAST_TRIGGER_MS.load(Ordering::Relaxed);
                    if now.saturating_sub(prev) > 400 {
                        LAST_TRIGGER_MS.store(now, Ordering::Relaxed);
                        let raw_hwnd = TARGET_HWND.load(Ordering::Relaxed);
                        if raw_hwnd != 0 {
                            let _ = PostMessageW(
                                HWND(raw_hwnd as *mut _),
                                WM_APP_TRIGGER_RENAME,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
                if is_ctrl_vk(vk) {
                    CTRL_DOWN.store(false, Ordering::Relaxed);
                } else {
                    SHIFT_DOWN.store(false, Ordering::Relaxed);
                }
                if !CTRL_DOWN.load(Ordering::Relaxed) && !SHIFT_DOWN.load(Ordering::Relaxed) {
                    OTHER_KEY_PRESSED.store(false, Ordering::Relaxed);
                }
            }
        }
    }

    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

pub struct HotkeyManager {
    hwnd: HWND,
    hook: Option<HHOOK>,
    registered_hotkey: bool,
}

impl HotkeyManager {
    pub fn new(hwnd: HWND) -> Self {
        TARGET_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        Self {
            hwnd,
            hook: None,
            registered_hotkey: false,
        }
    }

    pub fn apply(&mut self, preset: HotkeyPreset, active: bool) {
        self.clear();
        if !active {
            return;
        }

        match preset {
            HotkeyPreset::CtrlShift => {
                CTRL_DOWN.store(false, Ordering::Relaxed);
                SHIFT_DOWN.store(false, Ordering::Relaxed);
                OTHER_KEY_PRESSED.store(false, Ordering::Relaxed);
                CHORD_ARMED.store(false, Ordering::Relaxed);
                HOOK_ENABLED.store(true, Ordering::Relaxed);
                if let Ok(h) = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0) } {
                    self.hook = Some(h);
                }
            }
            HotkeyPreset::AltShiftR => {
                self.register_combo(MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_R.0 as u32);
            }
            HotkeyPreset::CtrlShiftR => {
                self.register_combo(MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_R.0 as u32);
            }
            HotkeyPreset::CtrlAltN => {
                self.register_combo(MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_N.0 as u32);
            }
        }
    }

    fn register_combo(&mut self, mods: HOT_KEY_MODIFIERS, vk: u32) {
        let ok = unsafe { RegisterHotKey(self.hwnd, HOTKEY_ID, mods, vk) }.is_ok();
        self.registered_hotkey = ok;
    }

    pub fn clear(&mut self) {
        HOOK_ENABLED.store(false, Ordering::Relaxed);
        if let Some(h) = self.hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(h);
            }
        }
        if self.registered_hotkey {
            unsafe {
                let _ = UnregisterHotKey(self.hwnd, HOTKEY_ID);
            }
            self.registered_hotkey = false;
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.clear();
    }
}
