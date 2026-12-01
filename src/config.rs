use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::rules::RenameRules;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HotkeyPreset {
    #[serde(alias = "AltShift")]
    CtrlShift,
    CtrlShiftR,
    AltShiftR,
    CtrlAltN,
}

impl Default for HotkeyPreset {
    fn default() -> Self {
        Self::CtrlShift
    }
}

impl HotkeyPreset {
    pub fn label(&self) -> &'static str {
        match self {
            Self::CtrlShift => "Ctrl + Shift (Tap)",
            Self::CtrlShiftR => "Ctrl + Shift + R",
            Self::AltShiftR => "Alt + Shift + R",
            Self::CtrlAltN => "Ctrl + Alt + N",
        }
    }

    pub fn all() -> &'static [HotkeyPreset] {
        &[
            Self::CtrlShift,
            Self::CtrlShiftR,
            Self::AltShiftR,
            Self::CtrlAltN,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub saved_name: String,
    pub hotkey: HotkeyPreset,
    pub rename_outer_zip: bool,
    pub rename_zip_folders: bool,
    pub flatten_zip_folders: bool,
    pub add_numbering: bool,
    pub number_start: usize,
    pub number_padding: usize,
    pub run_at_startup: bool,
    pub context_menu: bool,
    pub hover_fallback: bool,
    pub installed: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            saved_name: String::new(),
            hotkey: HotkeyPreset::CtrlShift,
            rename_outer_zip: true,
            rename_zip_folders: true,
            flatten_zip_folders: true,
            add_numbering: false,
            number_start: 1,
            number_padding: 3,
            run_at_startup: true,
            context_menu: true,
            hover_fallback: true,
            installed: false,
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata).join("NameChanger")
        } else {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| PathBuf::from("."))
        }
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn install_dir() -> PathBuf {
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local_appdata).join("NameChanger")
        } else {
            Self::config_dir()
        }
    }

    pub fn installed_exe_path() -> PathBuf {
        Self::install_dir().join("NameChanger.exe")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(data) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&data) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed creating config dir '{}'", dir.display()))?;
        let json = serde_json::to_string_pretty(self)?;
        fs::write(Self::config_path(), json)
            .with_context(|| "Failed writing config.json")?;
        Ok(())
    }

    pub fn to_rename_rules(&self) -> RenameRules {
        RenameRules {
            replace_name: Some(self.saved_name.trim().to_string()),
            rename_zip_folders: self.rename_zip_folders,
            flatten_zip_folders: self.flatten_zip_folders,
            number_start: if self.add_numbering {
                Some(self.number_start)
            } else {
                None
            },
            number_padding: self.number_padding,
            number_prefix: Some("_".to_string()),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legacy_alt_shift_deserializes_to_ctrl_shift() {
        let json = r#"{"saved_name":"demo","hotkey":"AltShift"}"#;
        let cfg: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.hotkey, HotkeyPreset::CtrlShift);
    }
}
