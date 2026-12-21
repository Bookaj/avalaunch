use crate::generator;
use crate::models::{CacheFreshness, Scope, UnifiedSearchItem};
use crate::nix_edit::append_packages_to_array;
use crate::nixcli::which_exists;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BatchLayoutMode {
    Separate,
    Combined,
    AppendActive,
}

impl Default for BatchLayoutMode {
    fn default() -> Self {
        BatchLayoutMode::Separate
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedFileWrite {
    pub path: String,
    pub rel_path: String,
    pub content: String,
    pub original_content: Option<String>, // None if newly created
    pub scope: Option<Scope>,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchPreview {
    pub files: Vec<PlannedFileWrite>,
    pub skipped_duplicates: Vec<String>,
    pub warnings: Vec<String>,
    pub diff_text: String,
    pub layout_mode: BatchLayoutMode,
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionSnapshot {
    pub created_at: String,
    pub repo_path: String,
    pub files: Vec<SnapshotFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotFile {
    pub path: String,
    pub original_content: Option<String>,
}

fn snapshot_file_path() -> PathBuf {
    let dir = crate::launcher::default_state_dir();
    dir.join("last_transaction.json")
}

fn slugify(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

pub fn build_simple_diff(label: &str, orig: Option<&str>, updated: &str) -> String {
    let mut out = format!(
        "--- {}\n+++ {}\n",
        orig.map(|_| format!("a/{}", label))
            .unwrap_or_else(|| "/dev/null".to_string()),
        format!("b/{}", label)
    );
    let orig_lines: Vec<&str> = orig.unwrap_or("").lines().collect();
    for line in updated.lines() {
        if orig.is_none() || !orig_lines.contains(&line) {
            out.push_str(&format!("+{}\n", line));
        } else {
            out.push_str(&format!(" {}\n", line));
        }
    }
    out
}

pub fn preview_batch_install(
    repo_path: &str,
    items: &[UnifiedSearchItem],
    default_scope: Scope,
    layout_mode: BatchLayoutMode,
    active_module_path: Option<&str>,
) -> Result<BatchPreview, String> {
    if items.is_empty() {
        return Err("No items selected in batch queue.".to_string());
    }
    let expanded_repo = if repo_path.trim().is_empty() {
        PathBuf::new()
    } else {
        generator::expand_tilde(repo_path.trim())
    };

    let mut warnings = Vec::new();
    let mut blocked_reason = None;
    for it in items {
        if it.cache_status == CacheFreshness::Missing {
            blocked_reason = Some(format!(
                "Item '{}' is marked Missing (tombstone) and cannot be installed.",
                it.title
            ));
        }
        if it.unfree_hint {
            warnings.push(format!("'{}' is marked unfree.", it.title));
        }
    }

    // Detect options present in batch for deduplication of (pkg: X, opt: programs.X)
    let mut option_pkgs_home: HashSet<String> = HashSet::new();
    let mut option_pkgs_sys: HashSet<String> = HashSet::new();
    for it in items {
        if it.kind == "hm_option" || (it.kind == "snippet" && it.target_scope == Some(Scope::Home)) {
            if let Some(leaf) = it.option_name.as_deref().unwrap_or(&it.title).strip_prefix("programs.") {
                option_pkgs_home.insert(leaf.to_ascii_lowercase());
            }
        } else if it.kind == "nixos_option" || (it.kind == "snippet" && it.target_scope == Some(Scope::System)) {
            if let Some(leaf) = it.option_name.as_deref().unwrap_or(&it.title).strip_prefix("programs.") {
                option_pkgs_sys.insert(leaf.to_ascii_lowercase());
            }
        }
    }

    let mut skipped_duplicates = Vec::new();
    let mut home_pkgs = Vec::new();
    let mut sys_pkgs = Vec::new();
    let mut home_opts = Vec::new();
    let mut sys_opts = Vec::new();

    for it in items {
        let scope = it.target_scope.unwrap_or(default_scope);
        match it.kind.as_str() {
            "package" => {
                let p_low = it.title.to_ascii_lowercase();
                if (scope == Scope::Home && option_pkgs_home.contains(&p_low))
                    || (scope == Scope::System && option_pkgs_sys.contains(&p_low))
                {
                    skipped_duplicates.push(format!(
                        "{} (superseded by programs.{})",
                        it.title, it.title
                    ));
                    continue;
                }
                if scope == Scope::Home {
                    home_pkgs.push(it.title.clone());
                } else {
                    sys_pkgs.push(it.title.clone());
                }
            }
            "hm_option" | "nixos_option" | "snippet" => {
                let snippet = it
                    .snippet
                    .clone()
                    .unwrap_or_else(|| format!("{}.enable = true;", it.option_name.as_deref().unwrap_or(&it.title)));
                if scope == Scope::Home {
                    home_opts.push((it.title.clone(), snippet));
                } else {
                    sys_opts.push((it.title.clone(), snippet));
                }
            }
            "flake" => {
                warnings.push(format!(
                    "Flake '{}' should be added to root flake.nix inputs separately via Add to Root flake.nix.",
                    it.title
                ));
            }
            _ => {}
        }
    }

    let mut files: Vec<PlannedFileWrite> = Vec::new();

    if layout_mode == BatchLayoutMode::AppendActive {
        if let Some(mp) = active_module_path.filter(|s| !s.trim().is_empty()) {
            let full = PathBuf::from(mp);
            if let Ok(orig) = fs::read_to_string(&full) {
                let target_attr = if !home_pkgs.is_empty() {
                    ("home.packages", &home_pkgs, Scope::Home)
                } else {
                    ("environment.systemPackages", &sys_pkgs, Scope::System)
                };
                if !target_attr.1.is_empty() {
                    if let Ok((updated, _)) = append_packages_to_array(&orig, target_attr.0, target_attr.1) {
                        let rel = full
                            .strip_prefix(&expanded_repo)
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_else(|_| mp.to_string());
                        files.push(PlannedFileWrite {
                            path: full.to_string_lossy().to_string(),
                            rel_path: rel,
                            content: updated,
                            original_content: Some(orig),
                            scope: Some(target_attr.2),
                            description: format!("Append {} package(s) to {}", target_attr.1.len(), target_attr.0),
                        });
                        if target_attr.2 == Scope::Home {
                            home_pkgs.clear();
                        } else {
                            sys_pkgs.clear();
                        }
                    } else {
                        warnings.push("Could not append to active module list; falling back to separate .nix files.".to_string());
                    }
                }
            }
        }
    }

    if layout_mode == BatchLayoutMode::Combined {
        if !home_pkgs.is_empty() || !home_opts.is_empty() {
            let mut body = String::from("{ pkgs, ... }:\n{\n");
            if !home_pkgs.is_empty() {
                body.push_str("  home.packages = with pkgs; [\n");
                for p in &home_pkgs {
                    body.push_str(&format!("    {}\n", p));
                }
                body.push_str("  ];\n");
            }
            for (_, snip) in &home_opts {
                for l in snip.lines() {
                    body.push_str(&format!("  {}\n", l));
                }
            }
            body.push_str("}\n");
            let rel = "apps/home/batch-bundle.nix".to_string();
            let full = expanded_repo.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            files.push(PlannedFileWrite {
                path: full.to_string_lossy().to_string(),
                rel_path: rel,
                content: body,
                original_content: orig,
                scope: Some(Scope::Home),
                description: "Combined Home Manager batch bundle".to_string(),
            });
        }
        if !sys_pkgs.is_empty() || !sys_opts.is_empty() {
            let mut body = String::from("{ pkgs, ... }:\n{\n");
            if !sys_pkgs.is_empty() {
                body.push_str("  environment.systemPackages = with pkgs; [\n");
                for p in &sys_pkgs {
                    body.push_str(&format!("    {}\n", p));
                }
                body.push_str("  ];\n");
            }
            for (_, snip) in &sys_opts {
                for l in snip.lines() {
                    body.push_str(&format!("  {}\n", l));
                }
            }
            body.push_str("}\n");
            let rel = "apps/system/batch-bundle.nix".to_string();
            let full = expanded_repo.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            files.push(PlannedFileWrite {
                path: full.to_string_lossy().to_string(),
                rel_path: rel,
                content: body,
                original_content: orig,
                scope: Some(Scope::System),
                description: "Combined NixOS system batch bundle".to_string(),
            });
        }
    } else {
        // Default: Separate .nix per item (best for bisect and toggling)
        for p in &home_pkgs {
            let rel = format!("apps/home/{}.nix", slugify(p));
            let full = expanded_repo.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            let content = format!(
                "{{ pkgs, ... }}:\n{{\n  home.packages = with pkgs; [\n    {}\n  ];\n}}\n",
                p
            );
            files.push(PlannedFileWrite {
                path: full.to_string_lossy().to_string(),
                rel_path: rel,
                content,
                original_content: orig,
                scope: Some(Scope::Home),
                description: format!("Home package module for {}", p),
            });
        }
        for p in &sys_pkgs {
            let rel = format!("apps/system/{}.nix", slugify(p));
            let full = expanded_repo.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            let content = format!(
                "{{ pkgs, ... }}:\n{{\n  environment.systemPackages = with pkgs; [\n    {}\n  ];\n}}\n",
                p
            );
            files.push(PlannedFileWrite {
                path: full.to_string_lossy().to_string(),
                rel_path: rel,
                content,
                original_content: orig,
                scope: Some(Scope::System),
                description: format!("System package module for {}", p),
            });
        }
        for (title, snip) in &home_opts {
            let rel = format!("apps/home/{}.nix", slugify(title));
            let full = expanded_repo.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            let ind = snip
                .lines()
                .map(|l| format!("  {}", l))
                .collect::<Vec<_>>()
                .join("\n");
            let content = format!("{{ pkgs, ... }}:\n{{\n{}\n}}\n", ind);
            files.push(PlannedFileWrite {
                path: full.to_string_lossy().to_string(),
                rel_path: rel,
                content,
                original_content: orig,
                scope: Some(Scope::Home),
                description: format!("Home Manager option module for {}", title),
            });
        }
        for (title, snip) in &sys_opts {
            let rel = format!("apps/system/{}.nix", slugify(title));
            let full = expanded_repo.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            let ind = snip
                .lines()
                .map(|l| format!("  {}", l))
                .collect::<Vec<_>>()
                .join("\n");
            let content = format!("{{ pkgs, ... }}:\n{{\n{}\n}}\n", ind);
            files.push(PlannedFileWrite {
                path: full.to_string_lossy().to_string(),
                rel_path: rel,
                content,
                original_content: orig,
                scope: Some(Scope::System),
                description: format!("NixOS option module for {}", title),
            });
        }
    }

    let mut diff_text = String::new();
    if !skipped_duplicates.is_empty() {
        diff_text.push_str(&format!(
            "# Deduplicated: {}\n",
            skipped_duplicates.join(", ")
        ));
    }
    for w in &warnings {
        diff_text.push_str(&format!("# WARNING: {}\n", w));
    }
    if !diff_text.is_empty() {
        diff_text.push('\n');
    }
    for f in &files {
        diff_text.push_str(&build_simple_diff(
            &f.rel_path,
            f.original_content.as_deref(),
            &f.content,
        ));
        diff_text.push('\n');
    }

    Ok(BatchPreview {
        files,
        skipped_duplicates,
        warnings,
        diff_text,
        layout_mode,
        blocked_reason,
    })
}

pub fn apply_batch_install(repo_path: &str, preview: &BatchPreview) -> Result<usize, String> {
    if let Some(ref reason) = preview.blocked_reason {
        return Err(reason.clone());
    }
    if repo_path.trim().is_empty() {
        return Err("No writable flake repository selected.".to_string());
    }

    // Syntax check every file before mutating anything
    for f in &preview.files {
        let tmp = PathBuf::from("/tmp").join(format!("avalaunch-batch-{}.nix", slugify(&f.rel_path)));
        fs::write(&tmp, &f.content).map_err(|e| e.to_string())?;
        if which_exists("nix-instantiate") {
            let out = Command::new("nix-instantiate")
                .args(["--parse", tmp.to_str().unwrap_or("")])
                .output();
            let _ = fs::remove_file(&tmp);
            if let Ok(o) = out {
                if !o.status.success() {
                    return Err(format!(
                        "Syntax validation failed for {}: {}",
                        f.rel_path,
                        String::from_utf8_lossy(&o.stderr)
                    ));
                }
            }
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }

    // Record snapshot for atomic rollback
    let snapshot = TransactionSnapshot {
        created_at: chrono::Utc::now().to_rfc3339(),
        repo_path: repo_path.to_string(),
        files: preview
            .files
            .iter()
            .map(|f| SnapshotFile {
                path: f.path.clone(),
                original_content: f.original_content.clone(),
            })
            .collect(),
    };
    let snap_path = snapshot_file_path();
    if let Some(parent) = snap_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
        let _ = fs::write(&snap_path, json);
    }

    // Write files; auto-rollback on write error
    for (idx, f) in preview.files.iter().enumerate() {
        let p = Path::new(&f.path);
        if let Some(parent) = p.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                let _ = restore_snapshot(&snapshot, idx);
                return Err(format!("Failed to create dir for {}: {}", f.rel_path, e));
            }
        }
        if let Err(e) = fs::write(p, &f.content) {
            let _ = restore_snapshot(&snapshot, idx);
            return Err(format!("Failed to write {}: {}", f.rel_path, e));
        }
        crate::options_index::git_stage_file_if_repo(Path::new(repo_path), p);
    }

    Ok(preview.files.len())
}

fn restore_snapshot(snapshot: &TransactionSnapshot, count: usize) -> Result<usize, String> {
    let mut restored = 0;
    for f in snapshot.files.iter().take(count) {
        let p = Path::new(&f.path);
        match &f.original_content {
            Some(orig) => {
                fs::write(p, orig)
                    .map_err(|e| format!("Failed restoring {}: {}", f.path, e))?;
            }
            None => {
                if p.exists() {
                    fs::remove_file(p)
                        .map_err(|e| format!("Failed removing {}: {}", f.path, e))?;
                }
            }
        }
        restored += 1;
    }
    Ok(restored)
}

pub fn rollback_last_batch() -> Result<String, String> {
    let snap_path = snapshot_file_path();
    let raw = fs::read_to_string(&snap_path)
        .map_err(|_| "No previous batch transaction snapshot found.".to_string())?;
    let snapshot: TransactionSnapshot = serde_json::from_str(&raw)
        .map_err(|e| format!("Corrupt transaction snapshot: {}", e))?;
    let n = restore_snapshot(&snapshot, snapshot.files.len())?;
    let _ = fs::remove_file(&snap_path);
    Ok(format!("Rolled back {} file(s) from {}", n, snapshot.created_at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_item(kind: &str, title: &str, scope: Scope, opt: Option<&str>) -> UnifiedSearchItem {
        UnifiedSearchItem {
            id: format!("{}:{}", kind, title),
            cache_key: format!("{}:{}", kind, title),
            kind: kind.to_string(),
            title: title.to_string(),
            subtitle: String::new(),
            version: None,
            description: String::new(),
            score: 100,
            source: "test".to_string(),
            unfree_hint: false,
            cached_hint: false,
            cache_status: CacheFreshness::Fresh,
            fetched_at: None,
            last_seen_at: None,
            flake_lock_hash: None,
            missing_reason: None,
            flake_ref: None,
            run_ref: None,
            option_name: opt.map(|s| s.to_string()),
            sub_options: Vec::new(),
            snippet: Some(format!("{}.enable = true;", opt.unwrap_or(title))),
            target_scope: Some(scope),
            module_id: None,
            dir_path: None,
            launcher_id: None,
        }
    }

    #[test]
    fn defaults_to_separate_files_and_deduplicates_obs() {
        let items = vec![
            mk_item("package", "obs-studio", Scope::Home, None),
            mk_item("hm_option", "programs.obs-studio", Scope::Home, Some("programs.obs-studio")),
            mk_item("package", "ripgrep", Scope::Home, None),
        ];
        let preview = preview_batch_install(
            "/tmp/avalaunch-batch-test",
            &items,
            Scope::Home,
            BatchLayoutMode::Separate,
            None,
        )
        .expect("preview should succeed");
        assert_eq!(preview.skipped_duplicates.len(), 1);
        assert!(preview.skipped_duplicates[0].contains("obs-studio"));
        assert_eq!(preview.files.len(), 2);
        assert!(preview.files.iter().any(|f| f.rel_path == "apps/home/ripgrep.nix"));
        assert!(preview.files.iter().any(|f| f.rel_path == "apps/home/programs-obs-studio.nix"));
    }
}
