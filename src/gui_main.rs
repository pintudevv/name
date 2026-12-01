#![windows_subsystem = "windows"]
#![allow(dead_code)]

mod auto_rename;
mod config;
mod engine;
mod explorer;
mod hotkey;
mod installer;
mod rules;
mod ui;
mod zip_engine;

use std::path::PathBuf;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

use installer::uninstall_app;
use ui::{init_dpi, run_context_menu_rename, run_tray_and_gui};

fn main() {
    init_dpi();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = std::env::args().collect();

    if args.len() >= 2 {
        match args[1].as_str() {
            "--tray" => {
                run_tray_and_gui(false, false);
            }
            "--tray-installed" => {
                run_tray_and_gui(false, true);
            }
            "--rename" => {
                if let Some(target) = args.get(2) {
                    run_context_menu_rename(PathBuf::from(target));
                }
            }
            "--uninstall" => {
                let _ = uninstall_app();
            }
            other if !other.starts_with('-') => {
                // Dragged & dropped a file/folder onto NameChanger.exe
                let p = PathBuf::from(other);
                if p.exists() {
                    run_context_menu_rename(p);
                } else {
                    run_tray_and_gui(true, false);
                }
            }
            _ => {
                run_tray_and_gui(true, false);
            }
        }
    } else {
        // Double-clicked NameChanger.exe: open Settings / Setup GUI + Tray
        run_tray_and_gui(true, false);
    }

    unsafe {
        CoUninitialize();
    }
}
