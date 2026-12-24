use crate::cgroup::{
    build_scoped_command, cancel_active_job, clear_active_job, register_active_job, ActiveJob,
    ResourceLimits,
};
use crate::errors::parse_nix_errors;
use crate::generator::{compute_modules_hash, expand_tilde, write_generated_imports};
use crate::models::{
    AppState, DetectedTools, DiffEntry, DryBuildResult, Generation, GitInfo, NixError, NixModule,
    RepoStatus, SearchResult,
};
use crate::nix_progress::{BuildProgressPayload, NixProgressParser};
use crate::scanner::format_system_time;
use std::fs;
use std::path::Path;
use std::process::Stdio;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

pub fn format_flake_target(repo_path: &str, flake_attr: Option<&str>) -> String {
    let expanded = expand_tilde(repo_path.trim());
    let base = expanded.to_string_lossy();
    match flake_attr.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(attr) => format!("{}#{}", base, attr),
        None => {
            if let Ok(text) = fs::read_to_string(expanded.join("flake.nix")) {
                if text.contains("nixosConfigurations.nixos") {
                    return format!("{}#nixos", base);
                }
            }
            format!("{}#", base)
        }
    }
}

pub async fn discover_nixos_hosts(repo_path: &str) -> Vec<String> {
    let expanded = expand_tilde(repo_path.trim());
    let flake_path = expanded.join("flake.nix");
    if !flake_path.exists() {
        return Vec::new();
    }
    let out = Command::new("nix")
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .args([
            "--extra-experimental-features",
            "nix-command flakes",
            "eval",
            "--json",
            &format!("{}#nixosConfigurations", expanded.display()),
            "--apply",
            "builtins.attrNames",
        ])
        .current_dir("/tmp")
        .output()
        .await;

    if let Ok(o) = out {
        if o.status.success() {
            if let Ok(hosts) = serde_json::from_slice::<Vec<String>>(&o.stdout) {
                return hosts;
            }
        }
    }
    Vec::new()
}

pub fn which_exists(bin: &str) -> bool {
    std::process::Command::new("which")
        .arg(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn detect_tools() -> DetectedTools {
    DetectedTools {
        nix_software_center: which_exists("nix-software-center"),
        nixos_conf_editor: which_exists("nixos-conf-editor"),
        nix_gui: which_exists("nix-gui"),
        vscode: which_exists("code"),
        nh: which_exists("nh"),
        nvd: which_exists("nvd"),
        nom: which_exists("nom"),
        nixfmt: which_exists("nixfmt"),
        nixpkgs_fmt: which_exists("nixpkgs-fmt"),
    }
}

pub async fn get_git_info(repo_path: &str) -> Result<GitInfo, String> {
    if repo_path.trim().is_empty() {
        return Err("No repository selected".to_string());
    }
    let status_out = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(repo_path)
        .output()
        .await
        .map_err(|e| format!("Failed to run git status: {}", e))?;

    if !status_out.status.success() {
        let err = String::from_utf8_lossy(&status_out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "git status failed".to_string()
        } else {
            err
        });
    }

    let status_porcelain = String::from_utf8_lossy(&status_out.stdout).to_string();
    let dirty_count = status_porcelain
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();

    let diff_out = Command::new("git")
        .args(["diff", "--no-color"])
        .current_dir(repo_path)
        .output()
        .await
        .map_err(|e| format!("Failed to run git diff: {}", e))?;

    let diff = String::from_utf8_lossy(&diff_out.stdout).to_string();

    Ok(GitInfo {
        status_porcelain,
        diff,
        dirty_count,
    })
}

pub async fn get_repo_status(repo_path: &str) -> Result<RepoStatus, String> {
    if repo_path.trim().is_empty() {
        return Err("No repository selected".to_string());
    }
    let base = Path::new(repo_path);
    let name = base
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| repo_path.to_string());

    let has_flake = base.join("flake.nix").exists();
    let lock_path = base.join("flake.lock");
    let has_lock = lock_path.exists();

    let lock_modified_at = if has_lock {
        fs::metadata(&lock_path)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(format_system_time)
    } else {
        None
    };

    let branch = match Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(repo_path)
        .output()
        .await
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => "no-git".to_string(),
    };

    let git_info = get_git_info(repo_path).await.ok();
    let git_dirty_count = git_info.as_ref().map(|g| g.dirty_count).unwrap_or(0);
    let lock_modified_in_git = git_info
        .as_ref()
        .map(|g| g.status_porcelain.lines().any(|l| l.contains("flake.lock")))
        .unwrap_or(false);

    let lock_status = if !has_flake {
        "no flake.nix".to_string()
    } else if !has_lock {
        "missing flake.lock".to_string()
    } else if lock_modified_in_git {
        "modified".to_string()
    } else {
        "synced".to_string()
    };

    Ok(RepoStatus {
        path: repo_path.to_string(),
        name,
        branch,
        lock_status,
        lock_modified_at,
        git_dirty_count,
        has_flake,
        has_lock,
    })
}

pub async fn search_nixpkgs(query: &str) -> Result<Vec<SearchResult>, String> {
    let (results, _) = crate::search::search_nixpkgs_ranked("", query).await?;
    Ok(results)
}

pub async fn parse_check(file_path: &str) -> Result<Vec<NixError>, String> {
    let output = Command::new("nix-instantiate")
        .args(["--parse", file_path])
        .output()
        .await
        .map_err(|e| format!("Failed to run nix-instantiate: {}", e))?;

    if output.status.success() {
        Ok(Vec::new())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Ok(parse_nix_errors(&stderr, "Syntax"))
    }
}

static ACTIVE_BUILD_JOB: std::sync::Mutex<Option<ActiveJob>> = std::sync::Mutex::new(None);

pub fn cancel_active_build() {
    cancel_active_job(&ACTIVE_BUILD_JOB);
}

pub async fn run_dry_build(
    app: &AppHandle,
    state: &AppState,
    repo_path: &str,
    flake_attr: Option<&str>,
    modules: &[NixModule],
    sudo_password: Option<String>,
) -> Result<DryBuildResult, String> {
    if repo_path.trim().is_empty() {
        return Err("No repository selected.".to_string());
    }
    let expanded_repo = expand_tilde(repo_path.trim());
    let expanded_str = expanded_repo.to_string_lossy().to_string();
    let flake_target = format_flake_target(repo_path, flake_attr);
    // Only write generated-imports.nix if the target repo is writable (e.g. skip for read-only /etc/nixos)
    let probe = expanded_repo.join(".nixdock-dry-probe");
    let is_writable = fs::write(&probe, "").is_ok();
    if is_writable {
        let _ = fs::remove_file(&probe);
        write_generated_imports(&expanded_str, modules)?;
    } else {
        let _ = app.emit(
            "log-line",
            format!("[NixDock] {} is read-only; running dry-build without modifying generated-imports.nix", expanded_str),
        );
    }
    let module_hash = compute_modules_hash(modules);

    let use_nh = which_exists("nh");
    let use_rebuild = which_exists("nixos-rebuild");

    if !use_nh && !use_rebuild {
        let msg = "Neither 'nh' nor 'nixos-rebuild' is available on PATH.".to_string();
        let _ = app.emit("log-line", format!("[Error] {}", msg));
        return Ok(DryBuildResult {
            success: false,
            module_hash,
            errors: vec![NixError {
                item: "CLI".to_string(),
                file: "flake.nix".to_string(),
                phase: "CLI".to_string(),
                message: msg.clone(),
                line: 1,
            }],
            diffs: Vec::new(),
            summary: "Dry-build failed (CLI missing)".to_string(),
        });
    }

    let build_limits = ResourceLimits::build_or_run("dry-build");
    let (mut cmd, scope_unit) = if sudo_password.is_some() {
        let mut c = Command::new("sudo");
        c.args([
            "-S",
            "-p",
            "",
            "nixos-rebuild",
            "dry-build",
            "build",
            "--out-link",
            "/tmp/avalaunch-result",
            "--log-format",
            "internal-json",
            "--flake",
            &flake_target,
        ]);
        (c, None)
    } else if !is_writable && which_exists("pkexec") {
        let mut c = Command::new("pkexec");
        c.env("SHELL", "/bin/sh");
        c.args([
            "nixos-rebuild",
            "dry-build",
            "build",
            "--out-link",
            "/tmp/avalaunch-result",
            "--log-format",
            "internal-json",
            "--flake",
            &flake_target,
        ]);
        (c, None)
    } else {
        build_scoped_command(
            "nixos-rebuild",
            &[
                "dry-build",
                "build",
                "--out-link",
                "/tmp/avalaunch-result",
                "--log-format",
                "internal-json",
                "--flake",
                &flake_target,
            ],
            &build_limits,
        )
    };

    if let Some(ref u) = scope_unit {
        let _ = app.emit(
            "log-line",
            format!(
                "[NixDock] Dry-build isolated in cgroup {} (MemoryHigh={}, MemoryMax={}, CPUQuota={})",
                u, build_limits.memory_high, build_limits.memory_max, build_limits.cpu_quota
            ),
        );
    }

    cmd.current_dir(&expanded_str)
        .stdin(if sudo_password.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start dry-build: {}", e))?;

    let pid = child.id();
    let cancelled = register_active_job(&ACTIVE_BUILD_JOB, scope_unit, pid);
    if let Some(p) = pid {
        *state.running_pid.lock().unwrap() = Some(p);
    }

    if let Some(pw) = sudo_password {
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let _ = stdin.write_all(format!("{}\n", pw).as_bytes()).await;
            drop(stdin);
        }
    }

    let mut parser = NixProgressParser::new();
    let _ = app.emit("build-progress", parser.snapshot());

    let mut full_log = String::new();

    if let Some(stdout) = child.stdout.take() {
        let mut reader = BufReader::new(stdout).lines();
        let app_clone = app.clone();
        tokio::spawn(async move {
            while let Ok(Some(line)) = reader.next_line().await {
                if !line.trim_start().starts_with("@nix ") {
                    let _ = app_clone.emit("log-line", line);
                }
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if let Some((payload, clean_log)) = parser.feed_line_with_log(&line) {
                let _ = app.emit("build-progress", payload);
                let _ = app.emit("raw-log-line", line);
                if let Some(msg) = clean_log {
                    let _ = app.emit("log-line", msg);
                }
            } else {
                full_log.push_str(&line);
                full_log.push('\n');
                let _ = app.emit("log-line", line.clone());
                let _ = app.emit("raw-log-line", line);
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for dry-build: {}", e))?;

    *state.running_pid.lock().unwrap() = None;
    clear_active_job(&ACTIVE_BUILD_JOB, pid);

    #[cfg(unix)]
    let sigkill = {
        use std::os::unix::process::ExitStatusExt;
        status.signal() == Some(9) || status.code() == Some(137)
    };
    #[cfg(not(unix))]
    let sigkill = status.code() == Some(137);

    let was_cancelled = cancelled.load(std::sync::atomic::Ordering::SeqCst);
    let success = status.success() && !was_cancelled;
    let status_item = if success {
        "Dry-build passed".to_string()
    } else if was_cancelled {
        "Dry-build cancelled (cgroup scope stopped)".to_string()
    } else if sigkill {
        format!(
            "Dry-build killed by MemoryMax={} cgroup limit (exit 137)",
            build_limits.memory_max
        )
    } else {
        "Dry-build failed".to_string()
    };

    if was_cancelled || sigkill {
        let _ = app.emit("log-line", format!("[NixDock] {}", status_item));
    }

    let _ = app.emit(
        "build-finished",
        BuildProgressPayload {
            phase: if success { "done" } else { "failed" }.to_string(),
            done: parser.done,
            expected: parser.expected,
            running: 0,
            current_item: status_item.clone(),
        },
    );
    let errors = if success {
        Vec::new()
    } else if was_cancelled || sigkill {
        vec![NixError {
            item: "nixos-rebuild".to_string(),
            file: "flake.nix".to_string(),
            phase: "Build".to_string(),
            message: status_item.clone(),
            line: 1,
        }]
    } else {
        let mut parsed = parse_nix_errors(&full_log, "Eval");
        if parsed.is_empty() {
            let fallback_msg = full_log
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("Dry-build failed with non-zero exit code")
                .to_string();
            parsed.push(NixError {
                item: "nixos-rebuild".to_string(),
                file: "flake.nix".to_string(),
                phase: "Build".to_string(),
                message: fallback_msg,
                line: 1,
            });
        }
        parsed
    };

    let diffs = if success {
        compute_diff(repo_path).await.unwrap_or_default()
    } else {
        Vec::new()
    };

    let summary = if success {
        "Dry-build passed".to_string()
    } else {
        format!("Dry-build failed ({} error(s))", errors.len())
    };

    Ok(DryBuildResult {
        success,
        module_hash,
        errors,
        diffs,
        summary,
    })
}

pub async fn compute_diff(repo_path: &str) -> Result<Vec<DiffEntry>, String> {
    let repo_result = Path::new(repo_path).join("result");
    let tmp_result = Path::new("/tmp/avalaunch-result").to_path_buf();
    let result_link = if repo_result.exists() {
        repo_result
    } else if tmp_result.exists() {
        tmp_result
    } else {
        return Ok(Vec::new());
    };
    let out = if which_exists("nvd") {
        Command::new("nvd")
            .args(["diff", "/run/current-system", &result_link.to_string_lossy()])
            .output()
            .await
    } else if which_exists("nix") {
        Command::new("nix")
            .args([
                "store",
                "diff-closures",
                "/run/current-system",
                &result_link.to_string_lossy(),
            ])
            .output()
            .await
    } else {
        return Err("Neither 'nvd' nor 'nix' found on PATH for diffing.".to_string());
    };

    let output = out.map_err(|e| format!("Failed to run diff: {}", e))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("Diff command failed: {}", err));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut entries = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("[U") || t.starts_with("[A") || t.starts_with("[R") || t.starts_with("[D") {
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.len() >= 3 {
                let action = if t.starts_with("[A") {
                    "Added"
                } else if t.starts_with("[R") {
                    "Removed"
                } else if t.starts_with("[U") {
                    "Upgraded"
                } else {
                    "Downgraded"
                };
                entries.push(DiffEntry {
                    name: parts[1].to_string(),
                    action: action.to_string(),
                    old_version: parts.get(2).unwrap_or(&"").to_string(),
                    new_version: parts.get(4).unwrap_or(&"").to_string(),
                });
            }
        }
    }
    Ok(entries)
}

pub async fn run_switch(
    app: &AppHandle,
    repo_path: &str,
    flake_attr: Option<&str>,
    sudo_password: Option<String>,
) -> Result<String, String> {
    let expanded_repo = expand_tilde(repo_path.trim());
    let expanded_str = expanded_repo.to_string_lossy().to_string();
    let flake_target = format_flake_target(repo_path, flake_attr);

    let mut cmd = if sudo_password.is_some() {
        let mut c = Command::new("sudo");
        c.args([
            "-S",
            "-p",
            "",
            "nixos-rebuild",
            "switch",
            "--flake",
            &flake_target,
        ]);
        c
    } else if which_exists("nixos-rebuild") {
        if which_exists("pkexec") {
            let mut c = Command::new("pkexec");
            c.env("SHELL", "/bin/sh");
            c.args([
                "nixos-rebuild",
                "switch",
                "--log-format",
                "internal-json",
                "--flake",
                &flake_target,
            ]);
            c
        } else {
            let mut c = Command::new("nixos-rebuild");
            c.args([
                "switch",
                "--log-format",
                "internal-json",
                "--flake",
                &flake_target,
            ]);
            c
        }
    } else {
        return Err("'nixos-rebuild' is not available on PATH.".to_string());
    };

    cmd.current_dir(&expanded_str)
        .stdin(if sudo_password.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("Failed to start switch: {}", e))?;
    if let Some(pw) = sudo_password {
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let _ = stdin.write_all(format!("{}\n", pw).as_bytes()).await;
            drop(stdin);
        }
    }
    let mut parser = NixProgressParser::new();
    parser.phase = "activating".to_string();
    let _ = app.emit("build-progress", parser.snapshot());

    let mut err_log = String::new();
    if let Some(stderr) = child.stderr.take() {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if let Some((payload, clean_log)) = parser.feed_line_with_log(&line) {
                let _ = app.emit("build-progress", payload);
                let _ = app.emit("raw-log-line", line);
                if let Some(msg) = clean_log {
                    let _ = app.emit("log-line", msg);
                }
            } else {
                err_log.push_str(&line);
                err_log.push('\n');
                let _ = app.emit("log-line", line.clone());
                let _ = app.emit("raw-log-line", line);
            }
        }
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    let success = status.success();
    let _ = app.emit(
        "build-finished",
        BuildProgressPayload {
            phase: if success { "done" } else { "failed" }.to_string(),
            done: parser.done,
            expected: parser.expected,
            running: 0,
            current_item: if success {
                "System switched successfully".to_string()
            } else {
                "Switch failed".to_string()
            },
        },
    );
    if success {
        Ok("System switched successfully".to_string())
    } else {
        Err(if err_log.trim().is_empty() {
            "nixos-rebuild switch failed".to_string()
        } else {
            err_log
        })
    }
}

pub async fn run_rollback(app: &AppHandle) -> Result<String, String> {
    if !which_exists("nixos-rebuild") {
        return Err("'nixos-rebuild' is not available on PATH.".to_string());
    }
    let mut child = Command::new("nixos-rebuild")
        .args(["switch", "--rollback"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start rollback: {}", e))?;

    let mut err_log = String::new();
    if let Some(stderr) = child.stderr.take() {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            err_log.push_str(&line);
            err_log.push('\n');
            let _ = app.emit("log-line", line);
        }
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    if status.success() {
        Ok("Rolled back to previous generation".to_string())
    } else {
        Err(if err_log.trim().is_empty() {
            "Rollback failed".to_string()
        } else {
            err_log
        })
    }
}

pub async fn format_nix(content: &str) -> Result<String, String> {
    let bin = if which_exists("nixfmt") {
        "nixfmt"
    } else if which_exists("nixpkgs-fmt") {
        "nixpkgs-fmt"
    } else {
        return Err("Neither 'nixfmt' nor 'nixpkgs-fmt' found on PATH.".to_string());
    };

    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn {}: {}", bin, e))?;

    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin
            .write_all(content.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    }

    let output = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    }
}

pub async fn list_generations() -> Result<Vec<Generation>, String> {
    if !which_exists("nixos-rebuild") {
        return Err("'nixos-rebuild' is not available on PATH.".to_string());
    }
    let output = Command::new("nixos-rebuild")
        .args(["list-generations", "--json"])
        .output()
        .await
        .map_err(|e| format!("Failed to list generations: {}", e))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("list-generations failed: {}", err));
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse generations JSON: {}", e))?;
    let mut gens = Vec::new();
    if let Some(arr) = json.as_array() {
        for item in arr {
            gens.push(Generation {
                id: item.get("generation").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                date: item
                    .get("date")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                nixos_version: item
                    .get("nixosVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                kernel: item
                    .get("kernelVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                current: item
                    .get("current")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            });
        }
    }
    Ok(gens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_flake_target_with_tilde_and_host() {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/user".to_string());
        let with_host = format_flake_target("~/Projects/nixos-homelab", Some("laptop"));
        assert_eq!(with_host, format!("{}/Projects/nixos-homelab#laptop", home));

        let empty_host = format_flake_target("~/Projects/nixos-homelab", Some("  "));
        assert_eq!(empty_host, format!("{}/Projects/nixos-homelab#", home));

        let none_host = format_flake_target("/etc/nixos", None);
        assert_eq!(none_host, "/etc/nixos#nixos");
    }
}
