use crate::models::LaunchProfile;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn default_state_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("avalaunch");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".local/share/avalaunch")
}

pub fn default_applications_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".local/share/applications")
}

fn profiles_file(state_dir: &Path) -> PathBuf {
    state_dir.join("launch_profiles.json")
}

fn gc_roots_dir(state_dir: &Path) -> PathBuf {
    state_dir.join("gc-roots")
}

pub fn list_launch_profiles(state_dir: &Path) -> Vec<LaunchProfile> {
    let path = profiles_file(state_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut profiles: Vec<LaunchProfile> = serde_json::from_str(&raw).unwrap_or_default();
    for p in &mut profiles {
        if let Some(ref gc) = p.gc_root_path {
            if !Path::new(gc).exists() && p.status == "Cached / Ready" {
                p.status = "Cold (needs eval/download)".to_string();
                p.gc_root_path = None;
            }
        }
    }
    profiles
}

fn write_profiles(state_dir: &Path, profiles: &[LaunchProfile]) -> Result<(), String> {
    fs::create_dir_all(state_dir).map_err(|e| format!("Failed to create state dir: {}", e))?;
    let json = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())?;
    fs::write(profiles_file(state_dir), json)
        .map_err(|e| format!("Failed to write launch_profiles.json: {}", e))
}

pub fn save_launch_profile(
    state_dir: &Path,
    mut profile: LaunchProfile,
) -> Result<LaunchProfile, String> {
    if profile.id.trim().is_empty() {
        let clean: String = profile
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        profile.id = format!("{}-{}", clean.trim_matches('-'), chrono::Local::now().timestamp());
    }
    if profile.cwd.trim().is_empty() {
        profile.cwd = "/tmp".to_string();
    }
    if profile.status.trim().is_empty() {
        profile.status = "Cold (needs eval/download)".to_string();
    }

    let mut profiles = list_launch_profiles(state_dir);
    if let Some(pos) = profiles.iter().position(|p| p.id == profile.id) {
        profiles[pos] = profile.clone();
    } else {
        profiles.push(profile.clone());
    }
    write_profiles(state_dir, &profiles)?;
    Ok(profile)
}

pub fn delete_launch_profile(state_dir: &Path, id: &str) -> Result<(), String> {
    let _ = remove_desktop_shortcut(state_dir, id);
    let _ = clear_profile_cache(state_dir, id);
    let mut profiles = list_launch_profiles(state_dir);
    profiles.retain(|p| p.id != id);
    write_profiles(state_dir, &profiles)
}

fn build_target_ref(profile: &LaunchProfile) -> String {
    let uri = crate::flakehub::normalize_flake_ref(&profile.uri);
    if uri.contains('#') {
        uri
    } else if profile.attr.trim().is_empty() || profile.attr == "default" {
        uri
    } else {
        format!("{}#{}", uri, profile.attr)
    }
}

pub fn run_launch_profile(state_dir: &Path, id: &str) -> Result<(LaunchProfile, String), String> {
    let mut profiles = list_launch_profiles(state_dir);
    let idx = profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| format!("Launch profile not found: {}", id))?;

    let profile = &mut profiles[idx];
    let target_ref = build_target_ref(profile);
    let gc_dir = gc_roots_dir(state_dir);
    fs::create_dir_all(&gc_dir).map_err(|e| e.to_string())?;
    let gc_link = gc_dir.join(&profile.id);

    // 1. Build & pin GC root
    let mut build_cmd = Command::new("nix");
    build_cmd
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .env_remove("NIX_LDFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("GIO_MODULE_DIR")
        .args([
            "--extra-experimental-features",
            "nix-command flakes",
            "build",
            "--out-link",
            &gc_link.to_string_lossy(),
        ]);
    if profile.allow_unfree || profile.impure {
        build_cmd.arg("--impure");
    }
    if profile.allow_unfree {
        build_cmd.env("NIXPKGS_ALLOW_UNFREE", "1");
    }
    build_cmd.arg(&target_ref).current_dir(&profile.cwd);

    if let Ok(bout) = build_cmd.output() {
        if bout.status.success() && gc_link.exists() {
            profile.gc_root_path = Some(gc_link.to_string_lossy().to_string());
        }
    }

    // 2. Run via nix run
    let mut run_cmd = Command::new("nix");
    run_cmd
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .env_remove("NIX_LDFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("GIO_MODULE_DIR")
        .args([
            "--extra-experimental-features",
            "nix-command flakes",
            "run",
        ]);
    if profile.allow_unfree || profile.impure {
        run_cmd.arg("--impure");
    }
    if profile.allow_unfree {
        run_cmd.env("NIXPKGS_ALLOW_UNFREE", "1");
    }
    for (k, v) in &profile.env {
        run_cmd.env(k, v);
    }
    run_cmd.arg(&target_ref);
    if !profile.args.is_empty() {
        run_cmd.arg("--");
        for a in &profile.args {
            run_cmd.arg(a);
        }
    }
    run_cmd.current_dir(&profile.cwd);

    let out = run_cmd
        .output()
        .map_err(|e| format!("Failed to execute nix run: {}", e))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();

    if out.status.success() {
        profile.status = "Cached / Ready".to_string();
        profile.last_error = None;
        let updated = profile.clone();
        write_profiles(state_dir, &profiles)?;
        Ok((updated, stdout))
    } else {
        let snippet = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("nix run failed")
            .to_string();
        profile.status = "Last Run Failed".to_string();
        profile.last_error = Some(snippet.clone());
        write_profiles(state_dir, &profiles)?;
        Err(snippet)
    }
}

pub fn clear_profile_cache(state_dir: &Path, id: &str) -> Result<LaunchProfile, String> {
    let mut profiles = list_launch_profiles(state_dir);
    let idx = profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| format!("Launch profile not found: {}", id))?;

    let gc_link = gc_roots_dir(state_dir).join(id);
    if gc_link.exists() || fs::symlink_metadata(&gc_link).is_ok() {
        let _ = fs::remove_file(&gc_link);
    }
    profiles[idx].gc_root_path = None;
    profiles[idx].status = "Cold (needs eval/download)".to_string();
    let updated = profiles[idx].clone();
    write_profiles(state_dir, &profiles)?;
    Ok(updated)
}

pub fn export_desktop_shortcut(
    state_dir: &Path,
    apps_dir: &Path,
    id: &str,
    terminal: bool,
) -> Result<LaunchProfile, String> {
    let mut profiles = list_launch_profiles(state_dir);
    let idx = profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| format!("Launch profile not found: {}", id))?;

    fs::create_dir_all(apps_dir)
        .map_err(|e| format!("Failed to create applications dir: {}", e))?;

    let profile = &mut profiles[idx];
    let target_ref = build_target_ref(profile);
    let args_part = if profile.args.is_empty() {
        String::new()
    } else {
        format!(" -- {}", profile.args.join(" "))
    };
    let exec_line = format!(
        "nix --extra-experimental-features \"nix-command flakes\" run {}{}{}",
        if profile.allow_unfree || profile.impure {
            "--impure "
        } else {
            ""
        },
        target_ref,
        args_part
    );

    let desktop_content = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nTerminal={}\nCategories=Utility;\n",
        profile.name,
        exec_line,
        if terminal { "true" } else { "false" }
    );

    let desktop_path = apps_dir.join(format!("avalaunch-{}.desktop", profile.id));
    fs::write(&desktop_path, desktop_content)
        .map_err(|e| format!("Failed to write .desktop file: {}", e))?;

    profile.desktop_entry_path = Some(desktop_path.to_string_lossy().to_string());
    let updated = profile.clone();
    write_profiles(state_dir, &profiles)?;
    Ok(updated)
}

pub fn remove_desktop_shortcut(state_dir: &Path, id: &str) -> Result<LaunchProfile, String> {
    let mut profiles = list_launch_profiles(state_dir);
    let idx = profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| format!("Launch profile not found: {}", id))?;

    if let Some(ref dp) = profiles[idx].desktop_entry_path {
        let _ = fs::remove_file(dp);
    }
    profiles[idx].desktop_entry_path = None;
    let updated = profiles[idx].clone();
    write_profiles(state_dir, &profiles)?;
    Ok(updated)
}
