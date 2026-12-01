use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::AppConfig;
use crate::engine::{execute_directory_rename, plan_directory_rename};
use crate::explorer::notify_explorer_refresh;
use crate::zip_engine::{execute_zip_rename, plan_zip_rename};

fn is_zip(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
}

fn same_path_ci(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

fn unique_zip_target(parent: &Path, base_name: &str, original: &Path) -> PathBuf {
    let clean = base_name.trim().trim_end_matches(".zip");
    let first = parent.join(format!("{}.zip", clean));
    if !first.exists() || same_path_ci(&first, original) {
        return first;
    }
    for i in 1..1000 {
        let candidate = parent.join(format!("{}_{}.zip", clean, i));
        if !candidate.exists() || same_path_ci(&candidate, original) {
            return candidate;
        }
    }
    first
}

fn unique_file_target(parent: &Path, base_name: &str, ext: Option<&str>, original: &Path) -> PathBuf {
    let make = |stem: &str| match ext {
        Some(e) if !e.is_empty() => parent.join(format!("{}.{}", stem, e)),
        _ => parent.join(stem),
    };
    let first = make(base_name);
    if !first.exists() || same_path_ci(&first, original) {
        return first;
    }
    for i in 1..1000 {
        let candidate = make(&format!("{}_{}", base_name, i));
        if !candidate.exists() || same_path_ci(&candidate, original) {
            return candidate;
        }
    }
    first
}

pub fn perform_silent_rename(targets: &[PathBuf], cfg: &AppConfig) -> Result<String> {
    let base_name = cfg.saved_name.trim();
    if base_name.is_empty() {
        anyhow::bail!("No default name configured. Open Name Changer settings to set your name first.");
    }
    if targets.is_empty() {
        anyhow::bail!("No file or folder selected in Explorer. Click or hover over a .zip file first.");
    }

    let rules = cfg.to_rename_rules();
    let mut summary_parts = Vec::new();

    for path in targets {
        if !path.exists() {
            continue;
        }
        let parent = path.parent().unwrap_or_else(|| Path::new("."));

        if is_zip(path) {
            let plan = plan_zip_rename(path, &rules)?;
            let out_zip = if cfg.rename_outer_zip {
                Some(unique_zip_target(parent, base_name, path))
            } else {
                None
            };

            let updated_count = execute_zip_rename(&plan, out_zip.as_deref())?;
            let final_path = out_zip.as_deref().unwrap_or(path);
            let final_name = final_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "archive.zip".to_string());

            notify_explorer_refresh(parent);
            summary_parts.push(format!("{} ({} items updated)", final_name, updated_count));
        } else if path.is_dir() {
            let mut plan = plan_directory_rename(path, &rules, false)?;
            if plan.error_count > 0 && rules.number_start.is_none() {
                let mut numbered_rules = rules.clone();
                numbered_rules.number_start = Some(1);
                numbered_rules.number_padding = 3;
                numbered_rules.number_prefix = Some("_".to_string());
                plan = plan_directory_rename(path, &numbered_rules, false)?;
            }
            let count = execute_directory_rename(&plan)?;
            notify_explorer_refresh(path);
            notify_explorer_refresh(parent);
            let dir_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "folder".to_string());
            summary_parts.push(format!("{}/ ({} files renamed)", dir_name, count));
        } else if path.is_file() {
            let ext = path.extension().and_then(|e| e.to_str());
            let target_file = unique_file_target(parent, base_name, ext, path);
            if !same_path_ci(path, &target_file) {
                fs::rename(path, &target_file)?;
            }
            notify_explorer_refresh(parent);
            let final_name = target_file
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            summary_parts.push(final_name);
        }
    }

    if summary_parts.is_empty() {
        anyhow::bail!("No matching files or archives were renamed.");
    }

    Ok(format!("Renamed: {}", summary_parts.join(", ")))
}
