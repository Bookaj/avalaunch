use crate::errors::parse_nix_errors;
use crate::generator::write_generated_imports;
use crate::models::{BisectResult, NixError, NixModule};
use crate::nixcli::parse_check;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter};
use tokio::process::Command;

async fn eval_subset(repo_path: &str, subset: &[NixModule]) -> Result<(), Vec<NixError>> {
    if let Err(e) = write_generated_imports(repo_path, subset) {
        return Err(vec![NixError {
            item: "generated-imports.nix".to_string(),
            file: "generated-imports.nix".to_string(),
            phase: "Syntax".to_string(),
            message: e,
            line: 1,
        }]);
    }

    let output = Command::new("nix")
        .args([
            "eval",
            "--raw",
            &format!("{}#nixosConfigurations.default.config.system.build.toplevel.drvPath", repo_path),
        ])
        .current_dir(repo_path)
        .output()
        .await;

    match output {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            Err(parse_nix_errors(&stderr, "Eval"))
        }
        Err(e) => Err(vec![NixError {
            item: "nix".to_string(),
            file: "flake.nix".to_string(),
            phase: "Eval".to_string(),
            message: e.to_string(),
            line: 1,
        }]),
    }
}

pub async fn run_bisect(
    app: &AppHandle,
    repo_path: &str,
    modules: &[NixModule],
) -> Result<BisectResult, String> {
    let enabled: Vec<NixModule> = modules.iter().filter(|m| m.enabled).cloned().collect();
    if enabled.is_empty() {
        return Ok(BisectResult {
            culprits: Vec::new(),
            errors: Vec::new(),
            steps_taken: 0,
            summary: "No enabled modules to bisect.".to_string(),
        });
    }

    let _ = app.emit(
        "log-line",
        format!("[Bisect] Phase 1: Syntax-checking {} enabled modules...", enabled.len()),
    );

    let mut culprits = Vec::new();
    let mut all_errors = Vec::new();
    let mut steps = 0;

    // Phase 1: Fast syntax check per module
    for m in &enabled {
        steps += 1;
        if let Ok(errs) = parse_check(&m.path).await {
            if !errs.is_empty() {
                culprits.push(m.rel_path.clone());
                all_errors.extend(errs);
            }
        }
    }

    if !culprits.is_empty() {
        return Ok(BisectResult {
            summary: format!("Found {} syntax error culprit(s)", culprits.len()),
            culprits,
            errors: all_errors,
            steps_taken: steps,
        });
    }

    // Backup original generated-imports.nix
    let gen_path = Path::new(repo_path).join("generated-imports.nix");
    let backup = fs::read_to_string(&gen_path).ok();

    let _ = app.emit(
        "log-line",
        "[Bisect] Phase 2: Binary-searching evaluation across enabled modules...",
    );

    // Recursive binary search
    let mut stack: Vec<Vec<NixModule>> = vec![enabled];
    while let Some(slice) = stack.pop() {
        if slice.is_empty() {
            continue;
        }
        steps += 1;
        if slice.len() == 1 {
            let m = &slice[0];
            let _ = app.emit("log-line", format!("[Bisect] Testing single module: {}", m.rel_path));
            if let Err(errs) = eval_subset(repo_path, &slice).await {
                culprits.push(m.rel_path.clone());
                all_errors.extend(errs);
            }
            continue;
        }

        let mid = slice.len() / 2;
        let (left, right) = slice.split_at(mid);

        let _ = app.emit(
            "log-line",
            format!("[Bisect] Testing left half ({} modules)...", left.len()),
        );
        if eval_subset(repo_path, left).await.is_err() {
            stack.push(left.to_vec());
        }

        let _ = app.emit(
            "log-line",
            format!("[Bisect] Testing right half ({} modules)...", right.len()),
        );
        if eval_subset(repo_path, right).await.is_err() {
            stack.push(right.to_vec());
        }
    }

    // Restore original generated-imports.nix
    if let Some(orig) = backup {
        let _ = fs::write(&gen_path, orig);
    }

    let summary = if culprits.is_empty() {
        "Bisect completed: no single module culprit isolated.".to_string()
    } else {
        format!("Bisect isolated {} culprit(s): {}", culprits.len(), culprits.join(", "))
    };

    Ok(BisectResult {
        culprits,
        errors: all_errors,
        steps_taken: steps,
        summary,
    })
}
