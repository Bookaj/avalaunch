use crate::models::{NixModule, Scope};
use chrono::{DateTime, Local};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use walkdir::{DirEntry, WalkDir};

pub fn parse_header_metadata(content: &str, rel_path: &str) -> (String, String, String, Scope) {
    let file_stem = Path::new(rel_path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| rel_path.to_string());

    let mut name = file_stem;
    let mut category = "General".to_string();
    let mut description = String::new();
    let mut scope = if rel_path.to_lowercase().contains("home") {
        Scope::Home
    } else {
        Scope::System
    };

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !trimmed.starts_with('#') {
            break;
        }
        let comment = trimmed.trim_start_matches('#').trim();
        if let Some(val) = comment.strip_prefix("@name:") {
            let v = val.trim();
            if !v.is_empty() {
                name = v.to_string();
            }
        } else if let Some(val) = comment.strip_prefix("@category:") {
            let v = val.trim();
            if !v.is_empty() {
                category = v.to_string();
            }
        } else if let Some(val) = comment.strip_prefix("@desc:") {
            description = val.trim().to_string();
        } else if let Some(val) = comment.strip_prefix("@scope:") {
            let v = val.trim().to_lowercase();
            if v == "home" {
                scope = Scope::Home;
            } else if v == "system" {
                scope = Scope::System;
            }
        }
    }

    (name, category, description, scope)
}

pub fn read_enabled_from_generated(repo_path: &str) -> HashSet<String> {
    let mut enabled = HashSet::new();
    let gen_path = Path::new(repo_path).join("generated-imports.nix");
    if let Ok(content) = fs::read_to_string(&gen_path) {
        for line in content.lines() {
            let t = line.trim();
            if t.starts_with("./") && t.ends_with(".nix") {
                enabled.insert(t.trim_start_matches("./").to_string());
            }
        }
    }
    enabled
}

fn is_ignored_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let name = entry.file_name().to_string_lossy();
    matches!(name.as_ref(), ".git" | "result" | "node_modules" | "target")
}

pub fn format_system_time(time: std::time::SystemTime) -> String {
    let dt: DateTime<Local> = time.into();
    dt.format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn scan_modules(repo_path: &str) -> Result<Vec<NixModule>, String> {
    if repo_path.trim().is_empty() {
        return Err("No flake repository selected.".to_string());
    }
    let base = Path::new(repo_path);
    if !base.exists() || !base.is_dir() {
        return Err(format!("Repository directory does not exist: {}", repo_path));
    }
    if !base.join("flake.nix").exists() {
        return Err(format!("Directory does not contain flake.nix: {}", repo_path));
    }

    let enabled_set = read_enabled_from_generated(repo_path);
    let mut modules = Vec::new();

    let walker = WalkDir::new(base)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_ignored_dir(e));

    for entry in walker.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("nix") {
            let abs_path = path.to_string_lossy().to_string();
            let rel_path = path
                .strip_prefix(base)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| abs_path.clone());

            let meta = fs::metadata(path).ok();
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_at = meta
                .and_then(|m| m.modified().ok())
                .map(format_system_time)
                .unwrap_or_else(|| "-".to_string());

            let content = fs::read_to_string(path).unwrap_or_default();
            let (name, category, description, scope) = parse_header_metadata(&content, &rel_path);
            let enabled = enabled_set.contains(&rel_path);

            modules.push(NixModule {
                id: rel_path.clone(),
                path: abs_path,
                rel_path: rel_path.clone(),
                name,
                category,
                description,
                scope,
                enabled,
                status: if enabled {
                    "OK".to_string()
                } else {
                    "Disabled".to_string()
                },
                last_dry_build: "Not run".to_string(),
                error_line: None,
                error_message: None,
                size_bytes,
                modified_at,
            });
        }
    }

    modules.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(modules)
}
