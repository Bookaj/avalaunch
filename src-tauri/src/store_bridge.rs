//! Avalaunch Store-to-Config Bridge (`C'` ephemeral disk state -> `C` declarative config).
//!
//! Layout:
//! - Flake index cache:   `~/.cache/avalaunch/flake_index.json`
//! - Persistent GC roots: `~/.local/share/avalaunch/gcroots/`
//! - Generated app mods:  `~/.config/avalaunch/apps/<app>.nix`

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CachedFlakeEntry {
    pub flake_path: String,
    pub dir_path: String,
    pub name: String,
    pub has_lock: bool,
    pub mount_point: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeadStoreItem {
    pub store_path: String,
    pub name: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GeneratedAppModule {
    pub app_name: String,
    pub file_path: String,
    pub source_kind: String, // "flake" | "garbage"
    pub enabled: bool,
    pub content: String,
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
}

pub fn flake_index_path() -> PathBuf {
    home_dir().join(".cache/avalaunch/flake_index.json")
}

pub fn gcroots_dir() -> PathBuf {
    home_dir().join(".local/share/avalaunch/gcroots")
}

pub fn apps_modules_dir() -> PathBuf {
    home_dir().join(".config/avalaunch/apps")
}

/// Loads the cached flake index for instant UI dropdown rendering.
pub fn load_flake_index(path: &Path) -> Vec<CachedFlakeEntry> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Saves the discovered flake index to disk.
pub fn save_flake_index(path: &Path, entries: &[CachedFlakeEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create index dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("Failed to serialize flake index: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write flake index: {e}"))
}

/// Sanitizes an app/package name for use as a `.nix` filename and option key.
pub fn sanitize_app_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "app".to_string()
    } else {
        trimmed
    }
}

/// Parses a `/nix/store/<hash>-<name>` path and filters out internal noise
/// (`.drv`, `-source`, `-dev`, `-doc`, `-man`, `-info`, `-debug`, `-lib`, `source`).
pub fn filter_dead_store_paths(lines: &[String]) -> Vec<DeadStoreItem> {
    let noise_suffixes = [
        ".drv",
        "-source",
        "-src",
        "-dev",
        "-doc",
        "-man",
        "-info",
        "-debug",
        "-lib",
        "-static",
        ".tar.gz",
        ".zip",
        ".patch",
        ".sh",
        ".lock",
    ];
    let mut out = Vec::new();
    for line in lines {
        let p = line.trim();
        let Some(rest) = p.strip_prefix("/nix/store/") else {
            continue;
        };
        if rest.contains('/') || noise_suffixes.iter().any(|s| rest.ends_with(s)) {
            continue;
        }
        let Some((hash, name)) = rest.split_once('-') else {
            continue;
        };
        if hash.len() < 16 || name.is_empty() || name.starts_with("lib") {
            continue;
        }
        out.push(DeadStoreItem {
            store_path: p.to_string(),
            name: name.to_string(),
            hash: hash.to_string(),
        });
    }
    out
}

/// Queries `nix-store --gc --print-dead` and returns filtered runnable/top-level candidates.
pub fn scan_dead_store_candidates() -> Result<Vec<DeadStoreItem>, String> {
    let output = Command::new("nix-store")
        .args(["--gc", "--print-dead"])
        .output()
        .map_err(|e| format!("Failed to run nix-store --gc --print-dead: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("nix-store failed: {}", err.trim()));
    }
    let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect();
    Ok(filter_dead_store_paths(&lines))
}

/// Pins a `/nix/store/...` path as an indirect GC root under `~/.local/share/avalaunch/gcroots/`.
pub fn pin_gc_root(store_path: &str, app_name: &str) -> Result<String, String> {
    let dir = gcroots_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create gcroots dir: {e}"))?;
    let root_path = dir.join(sanitize_app_name(app_name));
    let output = Command::new("nix-store")
        .args([
            "--add-root",
            root_path.to_string_lossy().as_ref(),
            "--indirect",
            "-r",
            store_path,
        ])
        .output()
        .map_err(|e| format!("Failed to run nix-store --add-root: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Failed to pin GC root: {}", err.trim()));
    }
    Ok(root_path.to_string_lossy().to_string())
}

/// Generates a toggleable `.nix` module for a flake-based `nix run` / `nix shell` app.
pub fn render_flake_app_module(
    app_name: &str,
    flake_ref: &str,
    locked_rev: Option<&str>,
    enabled: bool,
) -> String {
    let safe = sanitize_app_name(app_name);
    let pinned_ref = match locked_rev {
        Some(rev) if !rev.trim().is_empty() => format!("{flake_ref}?rev={}", rev.trim()),
        _ => flake_ref.to_string(),
    };
    let enable_str = if enabled { "true" } else { "false" };
    format!(
        r#"# Generated by Avalaunch — flake-based app module
# Import this file into any #host (e.g. #laptop, #p253).
{{ config, lib, pkgs, ... }}:
let
  cfg = config.avalaunch.apps."{safe}";
in
{{
  options.avalaunch.apps."{safe}".enable = lib.mkOption {{
    type = lib.types.bool;
    default = {enable_str};
    description = "Enable Avalaunch-cached flake app '{safe}' ({pinned_ref}).";
  }};

  config = lib.mkIf cfg.enable {{
    environment.systemPackages = [
      (pkgs.writeShellScriptBin "{safe}" ''
        exec nix run --offline --no-update-lock-file "{pinned_ref}" -- "$@"
      '')
    ];
  }};
}}
"#
    )
}

/// Generates a toggleable `.nix` module wrapping a garbage-rescued `/nix/store/<hash>-<name>` path.
pub fn render_garbage_app_module(app_name: &str, store_path: &str, enabled: bool) -> String {
    let safe = sanitize_app_name(app_name);
    let enable_str = if enabled { "true" } else { "false" };
    format!(
        r#"# Generated by Avalaunch — garbage-rescued /nix/store module
# Import this file into any #host (e.g. #laptop, #p253).
{{ config, lib, pkgs, ... }}:
let
  cfg = config.avalaunch.apps."{safe}";
  rescuedPath = builtins.storePath "{store_path}";
in
{{
  options.avalaunch.apps."{safe}".enable = lib.mkOption {{
    type = lib.types.bool;
    default = {enable_str};
    description = "Enable Avalaunch-rescued store path '{store_path}'.";
  }};

  config = lib.mkIf cfg.enable {{
    environment.systemPackages = [
      (pkgs.runCommand "{safe}-rescued" {{}} ''
        mkdir -p $out
        ln -s ${{rescuedPath}}/* $out/ 2>/dev/null || ln -s ${{rescuedPath}} $out/bin-{safe}
      '')
    ];
  }};
}}
"#
    )
}

/// Writes a generated app module to `~/.config/avalaunch/apps/<app>.nix`.
pub fn write_app_module(app_name: &str, content: &str, source_kind: &str, enabled: bool) -> Result<GeneratedAppModule, String> {
    let dir = apps_modules_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create apps module dir: {e}"))?;
    let safe = sanitize_app_name(app_name);
    let file_path = dir.join(format!("{safe}.nix"));
    fs::write(&file_path, content).map_err(|e| format!("Failed to write app module: {e}"))?;
    Ok(GeneratedAppModule {
        app_name: safe,
        file_path: file_path.to_string_lossy().to_string(),
        source_kind: source_kind.to_string(),
        enabled,
        content: content.to_string(),
    })
}

/// Lists all GC-rooted cached entries under `~/.local/share/avalaunch/gcroots/`.
pub fn list_gc_roots() -> Vec<String> {
    let dir = gcroots_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    names.sort();
    names
}

/// Removes a pinned GC root to reclaim disk space on the next `nix-collect-garbage`.
pub fn remove_gc_root(app_name: &str) -> Result<(), String> {
    let path = gcroots_dir().join(sanitize_app_name(app_name));
    if path.exists() || path.is_symlink() {
        fs::remove_file(&path).map_err(|e| format!("Failed to remove GC root: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_filter_keeps_apps_and_drops_noise() {
        let lines = vec![
            "/nix/store/0123456789abcdef0123456789abcdef-obs-studio-30.2.3".into(),
            "/nix/store/0123456789abcdef0123456789abcdef-obs-studio-30.2.3.drv".into(),
            "/nix/store/0123456789abcdef0123456789abcdef-source".into(),
            "/nix/store/0123456789abcdef0123456789abcdef-libxml2-2.12".into(),
            "/nix/store/0123456789abcdef0123456789abcdef-openssl-3.0-dev".into(),
            "/nix/store/0123456789abcdef0123456789abcdef-ripgrep-14.1.0".into(),
        ];
        let filtered = filter_dead_store_paths(&lines);
        let names: Vec<&str> = filtered.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["obs-studio-30.2.3", "ripgrep-14.1.0"]);
    }

    #[test]
    fn renders_flake_and_garbage_modules_with_toggle() {
        let flake_nix = render_flake_app_module(
            "obs-studio",
            "github:NixOS/nixpkgs",
            Some("deadbeef"),
            true,
        );
        assert!(flake_nix.contains("options.avalaunch.apps.\"obs-studio\".enable"));
        assert!(flake_nix.contains("default = true;"));
        assert!(flake_nix.contains("--offline --no-update-lock-file"));
        assert!(flake_nix.contains("github:NixOS/nixpkgs?rev=deadbeef"));

        let garbage_nix = render_garbage_app_module(
            "ripgrep",
            "/nix/store/0123456789abcdef0123456789abcdef-ripgrep-14.1.0",
            false,
        );
        assert!(garbage_nix.contains("default = false;"));
        assert!(garbage_nix.contains("builtins.storePath"));
        assert!(garbage_nix.contains("ripgrep-14.1.0"));
    }

    #[test]
    fn flake_index_roundtrips_cleanly() {
        let tmp = std::env::temp_dir().join("avalaunch_test_flake_index.json");
        let sample = vec![CachedFlakeEntry {
            flake_path: "/etc/nixos/flake.nix".into(),
            dir_path: "/etc/nixos".into(),
            name: "nixos".into(),
            has_lock: true,
            mount_point: "/".into(),
        }];
        save_flake_index(&tmp, &sample).unwrap();
        let loaded = load_flake_index(&tmp);
        assert_eq!(loaded, sample);
        let _ = fs::remove_file(&tmp);
    }
}
