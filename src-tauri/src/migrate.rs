use crate::generator::{expand_tilde, write_generated_imports};
use crate::models::{
    InputCollision, MigratedFileMapping, MigrationManifest, MigrationSource, NixModule, Scope,
};
use crate::nixcli::which_exists;
use crate::scanner::discover_flakes_sync;
use chrono::Local;
use rnix::ast::HasEntry;
use rnix::{ast, SyntaxKind};
use rowan::ast::AstNode;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use walkdir::{DirEntry, WalkDir};

fn count_comments_in_cst(content: &str) -> usize {
    let parsed = rnix::Root::parse(content);
    parsed
        .syntax()
        .descendants_with_tokens()
        .filter(|el| el.kind() == SyntaxKind::TOKEN_COMMENT)
        .count()
}

fn classify_flake_by_cst(content: &str) -> String {
    let parsed = rnix::Root::parse(content);
    let text = parsed.syntax().text().to_string();
    if text.contains("nixosConfigurations") || text.contains("nixosModules") {
        "system".to_string()
    } else if text.contains("homeConfigurations") || text.contains("homeManagerModules") {
        "home".to_string()
    } else {
        "project".to_string()
    }
}

fn extract_inputs_from_cst(content: &str) -> BTreeMap<String, String> {
    let mut inputs = BTreeMap::new();
    let parsed = rnix::Root::parse(content);
    let root = parsed.tree();

    if let Some(expr) = root.expr() {
        if let ast::Expr::AttrSet(attrset) = expr {
            for entry in attrset.entries() {
                if let ast::Entry::AttrpathValue(kv) = entry {
                    let path_str = kv
                        .attrpath()
                        .map(|p| p.to_string().trim().to_string())
                        .unwrap_or_default();

                    if path_str == "inputs" {
                        if let Some(ast::Expr::AttrSet(inner)) = kv.value() {
                            for inner_entry in inner.entries() {
                                if let ast::Entry::AttrpathValue(ikv) = inner_entry {
                                    let ipath = ikv
                                        .attrpath()
                                        .map(|p| p.to_string().trim().to_string())
                                        .unwrap_or_default();
                                    let key = ipath.split('.').next().unwrap_or("").trim().to_string();
                                    if !key.is_empty() {
                                        let val_text = ikv
                                            .value()
                                            .map(|v| v.syntax().text().to_string().trim().to_string())
                                            .unwrap_or_default();
                                        inputs.insert(key, val_text);
                                    }
                                }
                            }
                        }
                    } else if let Some(rest) = path_str.strip_prefix("inputs.") {
                        let key = rest.split('.').next().unwrap_or("").trim().to_string();
                        if !key.is_empty() {
                            let val_text = kv
                                .value()
                                .map(|v| v.syntax().text().to_string().trim().to_string())
                                .unwrap_or_default();
                            inputs.insert(key, val_text);
                        }
                    }
                }
            }
        }
    }

    inputs
}

fn is_ignored_copy_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let name = entry.file_name().to_string_lossy();
    matches!(name.as_ref(), ".git" | "target" | "node_modules" | "result")
        || name.starts_with("result-")
}

pub fn migrate_flakes_to_workspace(
    source_dirs: Vec<String>,
    target_workspace: String,
) -> Result<MigrationManifest, String> {
    let workspace = expand_tilde(if target_workspace.trim().is_empty() {
        "~/avalaunch-workspace"
    } else {
        target_workspace.trim()
    });

    let dirs_to_migrate: Vec<PathBuf> = if source_dirs.is_empty() {
        let cancel = AtomicBool::new(false);
        let discovered = discover_flakes_sync(Vec::new(), 4, Vec::new(), &cancel);
        discovered
            .flakes
            .into_iter()
            .map(|f| PathBuf::from(f.dir_path))
            .collect()
    } else {
        source_dirs
            .into_iter()
            .map(|d| expand_tilde(d.trim()))
            .collect()
    };

    if dirs_to_migrate.is_empty() {
        return Err("No flake repositories found to migrate.".to_string());
    }

    fs::create_dir_all(&workspace)
        .map_err(|e| format!("Failed to create workspace {}: {}", workspace.display(), e))?;

    let mut sources = Vec::new();
    let mut files = Vec::new();
    let mut collisions = Vec::new();
    let mut merged_inputs: BTreeMap<String, (String, String)> = BTreeMap::new(); // name -> (val, source_name)
    let mut os_modules: Vec<NixModule> = Vec::new();
    let mut used_source_names: HashSet<String> = HashSet::new();

    for src_dir in &dirs_to_migrate {
        let flake_path = src_dir.join("flake.nix");
        if !flake_path.exists() {
            continue;
        }

        let flake_content = fs::read_to_string(&flake_path)
            .map_err(|e| format!("Failed to read {}: {}", flake_path.display(), e))?;

        let kind = classify_flake_by_cst(&flake_content);
        let base_name = src_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "flake".to_string());
        let mut src_name = base_name.clone();
        let mut idx = 2;
        while !used_source_names.insert(src_name.clone()) {
            src_name = format!("{}-{}", base_name, idx);
            idx += 1;
        }

        let flake_inputs = extract_inputs_from_cst(&flake_content);
        let mut input_names = Vec::new();
        for (iname, ival) in flake_inputs {
            input_names.push(iname.clone());
            if let Some((existing_val, existing_src)) = merged_inputs.get(&iname) {
                if existing_val != &ival {
                    let resolved = format!("{}_{}", iname, src_name.replace('-', "_"));
                    collisions.push(InputCollision {
                        input_name: iname.clone(),
                        original_url: existing_val.clone(),
                        colliding_url: ival.clone(),
                        source_a: existing_src.clone(),
                        source_b: src_name.clone(),
                        resolved_name: resolved.clone(),
                    });
                    merged_inputs.insert(resolved, (ival, src_name.clone()));
                }
            } else {
                merged_inputs.insert(iname, (ival, src_name.clone()));
            }
        }

        let dest_sub = match kind.as_str() {
            "system" => workspace.join("modules/system").join(&src_name),
            "home" => workspace.join("modules/home").join(&src_name),
            _ => workspace.join("projects").join(&src_name),
        };
        fs::create_dir_all(&dest_sub).map_err(|e| e.to_string())?;

        let mut total_comments = 0;

        let walker = WalkDir::new(src_dir)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !is_ignored_copy_dir(e));

        for entry in walker.filter_map(|e| e.ok()) {
            let p = entry.path();
            if !p.is_file() || p.extension().and_then(|s| s.to_str()) != Some("nix") {
                continue;
            }
            let rel = p.strip_prefix(src_dir).unwrap_or(p);
            let rel_str = rel.to_string_lossy().replace('\\', "/");

            // For system/home sources, rename inner flake.nix to original-flake.nix so it isn't confused with root flake
            let dest_rel = if (kind == "system" || kind == "home") && rel_str == "flake.nix" {
                "original-flake.nix".to_string()
            } else {
                rel_str.clone()
            };

            let dest_file = dest_sub.join(&dest_rel);
            if let Some(parent) = dest_file.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }

            let content = fs::read_to_string(p).unwrap_or_default();
            let comments = count_comments_in_cst(&content);
            total_comments += comments;

            // Write verbatim to preserve 100% of comments & formatting
            fs::write(&dest_file, &content)
                .map_err(|e| format!("Failed to write {}: {}", dest_file.display(), e))?;

            let dest_str = dest_file.to_string_lossy().to_string();
            files.push(MigratedFileMapping {
                original_path: p.to_string_lossy().to_string(),
                migrated_path: dest_str.clone(),
                kind: kind.clone(),
                comments_count: comments,
            });

            // Only wire non-flake.nix modules from system/home into generated-imports.nix
            if (kind == "system" || kind == "home")
                && rel_str != "flake.nix"
                && !rel_str.contains(".broken-")
            {
                let ws_rel = dest_file
                    .strip_prefix(&workspace)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| dest_rel.clone());
                let scope = if kind == "home" {
                    Scope::Home
                } else {
                    Scope::System
                };
                os_modules.push(NixModule {
                    id: dest_str.clone(),
                    path: dest_str,
                    rel_path: ws_rel,
                    name: p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    category: kind.clone(),
                    description: String::new(),
                    scope,
                    enabled: true,
                    status: "OK".to_string(),
                    last_dry_build: "Not run".to_string(),
                    error_line: None,
                    error_message: None,
                    size_bytes: content.len() as u64,
                    modified_at: "-".to_string(),
                    kind: kind.clone(),
                    has_flake_lock: false,
                    has_git: false,
                    is_flake: false,
                    writable: true,
                });
            }
        }

        sources.push(MigrationSource {
            source_dir: src_dir.to_string_lossy().to_string(),
            flake_path: flake_path.to_string_lossy().to_string(),
            kind,
            inputs: input_names,
            comments_preserved: total_comments,
        });
    }

    // Build unified root flake.nix
    let mut input_lines = Vec::new();
    if !merged_inputs.contains_key("nixpkgs") {
        input_lines.push("    nixpkgs.url = \"github:NixOS/nixpkgs/nixos-unstable\";".to_string());
    }
    for (name, (val, _)) in &merged_inputs {
        if val.starts_with('"') || val.starts_with('{') {
            input_lines.push(format!("    {} = {};", name, val));
        } else {
            input_lines.push(format!("    {}.url = \"{}\";", name, val));
        }
    }
    // Reference standalone project flakes as path inputs
    for s in &sources {
        if s.kind == "project" {
            let pname = Path::new(&s.source_dir)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "project".to_string());
            let clean = pname.replace('-', "_");
            if !merged_inputs.contains_key(&clean) {
                input_lines.push(format!(
                    "    {}.url = \"path:./projects/{}\";",
                    clean, pname
                ));
            }
        }
    }

    let root_flake = format!(
        "# Unified workspace flake generated by Avalaunch\n{{\n  description = \"Avalaunch Unified NixOS & Projects Workspace\";\n\n  inputs = {{\n{}\n  }};\n\n  outputs = {{ self, nixpkgs, ... }}:\n    let\n      generated = import ./generated-imports.nix;\n    in\n    {{\n      inherit generated;\n    }};\n}}\n",
        input_lines.join("\n")
    );
    fs::write(workspace.join("flake.nix"), &root_flake)
        .map_err(|e| format!("Failed to write root flake.nix: {}", e))?;

    let gen_imports = write_generated_imports(&workspace.to_string_lossy(), &os_modules)?;

    // Parse check with nix-instantiate --parse
    let mut parse_ok = true;
    if which_exists("nix-instantiate") {
        for f in [
            workspace.join("flake.nix"),
            workspace.join("generated-imports.nix"),
        ] {
            if let Ok(out) = Command::new("nix-instantiate").args(["--parse"]).arg(&f).output() {
                if !out.status.success() {
                    parse_ok = false;
                }
            }
        }
    }

    // Optional nix flake check --no-build
    let mut flake_check_ok = false;
    if parse_ok && which_exists("nix") {
        if let Ok(out) = Command::new("nix")
            .args([
                "--extra-experimental-features",
                "nix-command flakes",
                "flake",
                "check",
                "--no-build",
            ])
            .env_remove("LD_LIBRARY_PATH")
            .env_remove("LIBRARY_PATH")
            .current_dir(&workspace)
            .output()
        {
            flake_check_ok = out.status.success();
        }
    }

    let summary = format!(
        "Migrated {} flake(s), {} file(s), {} collision(s) resolved",
        sources.len(),
        files.len(),
        collisions.len()
    );
    let diff_preview = format!(
        "=== Unified Workspace: {} ===\nSources: {}\nCollisions: {}\n\n--- generated-imports.nix ---\n{}\n--- root flake.nix ---\n{}",
        workspace.display(),
        sources.len(),
        collisions.len(),
        gen_imports,
        root_flake
    );

    let manifest = MigrationManifest {
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        workspace_dir: workspace.to_string_lossy().to_string(),
        sources,
        files,
        collisions,
        parse_ok,
        flake_check_ok,
        summary,
        diff_preview,
    };

    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(workspace.join("MIGRATION_MANIFEST.json"), manifest_json)
        .map_err(|e| format!("Failed to write MIGRATION_MANIFEST.json: {}", e))?;

    Ok(manifest)
}
