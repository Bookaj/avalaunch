use crate::models::{DiscoverFlakesResult, DiscoveredFlake, NixError, NixModule, Scope};
use chrono::{DateTime, Local};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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
        return Ok(Vec::new());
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
                kind: if scope == Scope::Home {
                    "home".to_string()
                } else {
                    "system".to_string()
                },
                has_flake_lock: base.join("flake.lock").exists(),
                has_git: has_git_in_ancestors(base),
                is_flake: rel_path.ends_with("flake.nix"),
                writable: fs::OpenOptions::new().write(true).open(path).is_ok(),
            });
        }
    }

    modules.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(modules)
}

fn has_git_in_ancestors(dir: &Path) -> bool {
    let mut cur = Some(dir);
    while let Some(p) = cur {
        if p.join(".git").exists() {
            return true;
        }
        cur = p.parent();
    }
    false
}

fn is_excluded_for_discovery(entry: &DirEntry, extra_excludes: &HashSet<String>) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let name = entry.file_name().to_string_lossy();
    if matches!(name.as_ref(), ".git" | "target" | "node_modules" | "result")
        || name.starts_with("result-")
    {
        return true;
    }
    if extra_excludes.contains(name.as_ref()) {
        return true;
    }
    let full = entry.path().to_string_lossy();
    if full == "/nix/store"
        || full.starts_with("/nix/store/")
        || full == "/proc"
        || full.starts_with("/proc/")
        || full == "/sys"
        || full.starts_with("/sys/")
        || full == "/dev"
        || full.starts_with("/dev/")
    {
        return true;
    }
    false
}

pub fn discover_flakes_sync(
    roots: Vec<String>,
    max_depth: usize,
    exclude_dirs: Vec<String>,
    cancel_flag: &AtomicBool,
) -> DiscoverFlakesResult {
    let mut flakes = Vec::new();
    let mut errors = Vec::new();
    let mut seen_paths = HashSet::new();

    let extra_excludes: HashSet<String> = exclude_dirs.into_iter().collect();
    let effective_roots: Vec<PathBuf> = if roots.is_empty() {
        if let Ok(home) = std::env::var("HOME") {
            vec![PathBuf::from(home)]
        } else {
            Vec::new()
        }
    } else {
        roots
            .into_iter()
            .map(|r| {
                if r == "~" {
                    if let Ok(home) = std::env::var("HOME") {
                        return PathBuf::from(home);
                    }
                } else if let Some(rest) = r.strip_prefix("~/") {
                    if let Ok(home) = std::env::var("HOME") {
                        return PathBuf::from(home).join(rest);
                    }
                }
                PathBuf::from(r)
            })
            .collect()
    };

    for root in effective_roots {
        if cancel_flag.load(Ordering::Relaxed) {
            return DiscoverFlakesResult {
                flakes,
                errors,
                cancelled: true,
            };
        }
        let root_str = root.to_string_lossy();
        if root_str.starts_with("/nix/store")
            || root_str.starts_with("/proc")
            || root_str.starts_with("/sys")
            || root_str.starts_with("/dev")
        {
            continue;
        }
        if !root.exists() || !root.is_dir() {
            errors.push(NixError {
                item: root_str.to_string(),
                file: root_str.to_string(),
                phase: "Scan".to_string(),
                message: "Root directory does not exist or is not a directory".to_string(),
                line: 1,
            });
            continue;
        }

        let walker = WalkDir::new(&root)
            .max_depth(max_depth)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !is_excluded_for_discovery(e, &extra_excludes));

        for entry_res in walker {
            if cancel_flag.load(Ordering::Relaxed) {
                return DiscoverFlakesResult {
                    flakes,
                    errors,
                    cancelled: true,
                };
            }
            match entry_res {
                Ok(entry) => {
                    let path = entry.path();
                    if path.is_file()
                        && path.file_name().and_then(|s| s.to_str()) == Some("flake.nix")
                    {
                        let flake_str = path.to_string_lossy().to_string();
                        if !seen_paths.insert(flake_str.clone()) {
                            continue;
                        }
                        if let Some(dir) = path.parent() {
                            let dir_str = dir.to_string_lossy().to_string();
                            let name = dir
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| dir_str.clone());
                            let has_lock = dir.join("flake.lock").exists();
                            let modified_at = fs::metadata(path)
                                .ok()
                                .and_then(|m| m.modified().ok())
                                .map(format_system_time)
                                .unwrap_or_else(|| "-".to_string());
                            let has_git = has_git_in_ancestors(dir);

                            flakes.push(DiscoveredFlake {
                                flake_path: flake_str,
                                dir_path: dir_str,
                                name,
                                has_lock,
                                modified_at,
                                has_git,
                            });
                        }
                    }
                }
                Err(e) => {
                    let err_path = e
                        .path()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| root_str.to_string());
                    errors.push(NixError {
                        item: Path::new(&err_path)
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| err_path.clone()),
                        file: err_path,
                        phase: "Scan".to_string(),
                        message: e.to_string(),
                        line: 1,
                    });
                }
            }
        }
    }

    flakes.sort_by(|a, b| a.dir_path.cmp(&b.dir_path));
    DiscoverFlakesResult {
        flakes,
        errors,
        cancelled: false,
    }
}

fn read_head_256kb(path: &Path) -> String {
    use std::io::Read;
    let Ok(file) = fs::File::open(path) else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = file.take(256 * 1024).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).to_string()
}

pub fn classify_nix_file(path: &Path, content: &str) -> String {
    let path_str = path.to_string_lossy();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    if path_str.starts_with("/etc/nixos")
        || file_name == "configuration.nix"
        || file_name == "hardware-configuration.nix"
        || content.contains("nixosConfigurations")
        || content.contains("boot.loader")
        || content.contains("networking.hostName")
        || content.contains("environment.systemPackages")
        || content.contains("system.stateVersion")
    {
        return "system".to_string();
    }

    if path_str.contains("home-manager")
        || content.contains("homeConfigurations")
        || content.contains("home.packages")
        || content.contains("home.stateVersion")
        || content.contains("xdg.configFile")
    {
        return "home".to_string();
    }

    if file_name == "flake.nix"
        && (content.contains("devShells")
            || content.contains("packages")
            || content.contains("apps"))
    {
        return "project".to_string();
    }

    "module".to_string()
}

pub fn auto_scan_default_roots(
    extra_roots: Vec<String>,
    cancel_flag: &AtomicBool,
) -> Vec<NixModule> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut roots: Vec<(PathBuf, usize)> = Vec::new();

    roots.push((PathBuf::from("/etc/nixos"), 6));
    if !home.is_empty() {
        let h = PathBuf::from(&home);
        roots.push((h.join(".config/nixos"), 6));
        roots.push((h.join(".config/home-manager"), 6));
        roots.push((h.join("nixos"), 6));
        roots.push((h.join("nixos-config"), 6));
        roots.push((h.join("dotfiles"), 6));
        roots.push((h, 4));
    }

    for r in extra_roots {
        let trimmed = r.trim();
        if !trimmed.is_empty() {
            roots.push((PathBuf::from(trimmed), 6));
        }
    }

    let empty_excludes: HashSet<String> = HashSet::new();
    let mut seen = HashSet::new();
    let mut modules = Vec::new();

    for (root, max_depth) in roots {
        if cancel_flag.load(Ordering::Relaxed) {
            break;
        }
        let root_str = root.to_string_lossy();
        if root_str.starts_with("/nix/store")
            || root_str.starts_with("/proc")
            || root_str.starts_with("/sys")
            || root_str.starts_with("/dev")
        {
            continue;
        }
        if !root.exists() || !root.is_dir() {
            continue;
        }

        let walker = WalkDir::new(&root)
            .max_depth(max_depth)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !is_excluded_for_discovery(e, &empty_excludes));

        for entry_res in walker {
            if cancel_flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("nix") {
                continue;
            }

            let abs_path = path.to_string_lossy().to_string();
            if !seen.insert(abs_path.clone()) {
                continue;
            }

            let content = read_head_256kb(path);
            let kind = classify_nix_file(path, &content);
            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let is_flake = file_name == "flake.nix";
            let parent = path.parent().unwrap_or(path);
            let has_flake_lock = parent.join("flake.lock").exists();
            let has_git = has_git_in_ancestors(parent);
            let writable = fs::OpenOptions::new().write(true).open(path).is_ok();

            let rel_path = if !home.is_empty() && abs_path.starts_with(&home) {
                format!("~{}", &abs_path[home.len()..])
            } else {
                abs_path.clone()
            };

            let (name, category, description, mut scope) =
                parse_header_metadata(&content, &rel_path);
            if kind == "home" {
                scope = Scope::Home;
            } else if kind == "system" {
                scope = Scope::System;
            }

            let meta = fs::metadata(path).ok();
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_at = meta
                .and_then(|m| m.modified().ok())
                .map(format_system_time)
                .unwrap_or_else(|| "-".to_string());

            modules.push(NixModule {
                id: abs_path.clone(),
                path: abs_path,
                rel_path,
                name,
                category,
                description,
                scope,
                enabled: true,
                status: if writable { "OK" } else { "Read-only" }.to_string(),
                last_dry_build: "Not run".to_string(),
                error_line: None,
                error_message: None,
                size_bytes,
                modified_at,
                kind,
                has_flake_lock,
                has_git,
                is_flake,
                writable,
            });
        }
    }

    modules.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    modules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_nix_files_correctly() {
        assert_eq!(
            classify_nix_file(Path::new("/etc/nixos/configuration.nix"), "{}"),
            "system"
        );
        assert_eq!(
            classify_nix_file(Path::new("/home/u/.config/home-manager/home.nix"), "{ home.packages = []; }"),
            "home"
        );
        assert_eq!(
            classify_nix_file(Path::new("/home/u/proj/flake.nix"), "{ outputs = { ... }: { devShells.x86_64-linux.default = {}; }; }"),
            "project"
        );
        assert_eq!(
            classify_nix_file(Path::new("/home/u/proj/lib.nix"), "{ pkgs }: {}"),
            "module"
        );
    }
}
