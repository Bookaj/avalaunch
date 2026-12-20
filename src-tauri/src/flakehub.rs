use crate::models::{FlakeHubResult, FlakeInputPreview};
use crate::nixcli::which_exists;
use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;
use tokio::process::Command;

pub async fn search_flakehub(query: &str) -> Result<Vec<FlakeHubResult>, String> {
    if which_exists("fh") {
        let mut args = vec!["search", "--json"];
        let q = query.trim();
        if !q.is_empty() {
            args.push(q);
        }
        let out = Command::new("fh")
            .args(&args)
            .output()
            .await
            .map_err(|e| format!("Failed to run fh search: {}", e))?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("fh search failed: {}", err));
        }

        let json: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("Failed to parse fh search JSON: {}", e))?;
        return parse_flakehub_json(&json);
    }

    let client = reqwest::Client::builder()
        .user_agent("nixdock/0.1.0")
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {}", e))?;

    let url = if query.trim().is_empty() {
        "https://api.flakehub.com/flakes".to_string()
    } else {
        format!(
            "https://api.flakehub.com/flakes?q={}",
            urlencoding_simple(query.trim())
        )
    };

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("FlakeHub request failed: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("FlakeHub API error ({}): {}", status, body));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse FlakeHub API JSON: {}", e))?;

    parse_flakehub_json(&json)
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn parse_flakehub_json(json: &serde_json::Value) -> Result<Vec<FlakeHubResult>, String> {
    let arr = if let Some(a) = json.as_array() {
        a
    } else if let Some(a) = json.get("flakes").and_then(|v| v.as_array()) {
        a
    } else {
        return Ok(Vec::new());
    };

    let mut results = Vec::new();
    for item in arr.iter().take(50) {
        let org = item
            .get("org")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let repo = item
            .get("project")
            .or_else(|| item.get("repo"))
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let full_name = if !org.is_empty() && !repo.is_empty() {
            format!("{}/{}", org, repo)
        } else {
            item.get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string()
        };
        let latest_version = item
            .get("simplified_version")
            .or_else(|| item.get("version"))
            .or_else(|| item.get("latest_version"))
            .and_then(|v| v.as_str())
            .unwrap_or("*")
            .to_string();
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        results.push(FlakeHubResult {
            url: format!("https://flakehub.com/f/{}/*.tar.gz", full_name),
            org,
            repo,
            full_name,
            latest_version,
            description,
        });
    }
    Ok(results)
}

pub async fn inspect_flakehub(org: &str, repo: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("nixdock/0.1.0")
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {}", e))?;

    let url = format!("https://api.flakehub.com/f/{}/{}", org, repo);
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to inspect {}/{}: {}", org, repo, e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("FlakeHub inspect error ({}): {}", status, body));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse FlakeHub metadata: {}", e))?;

    let desc = json
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("No description provided.");
    let readme = json
        .get("readme")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let mut out = format!(
        "# FlakeHub: {}/{}\n# URL: https://flakehub.com/f/{}/{}/*.tar.gz\n# Description: {}\n\n",
        org, repo, org, repo, desc
    );
    if !readme.is_empty() {
        out.push_str(readme);
    } else {
        out.push_str(&serde_json::to_string_pretty(&json).unwrap_or_default());
    }
    Ok(out)
}

pub fn preview_add_flakehub_input(
    repo_path: &str,
    org: &str,
    repo: &str,
    follows_nixpkgs: bool,
) -> Result<FlakeInputPreview, String> {
    if repo_path.trim().is_empty() {
        return Err("No repository selected.".to_string());
    }
    let flake_path = Path::new(repo_path).join("flake.nix");
    if !flake_path.exists() {
        return Err("Root flake.nix not found in repository.".to_string());
    }

    let original_content =
        fs::read_to_string(&flake_path).map_err(|e| format!("Failed to read flake.nix: {}", e))?;

    let input_name: String = repo
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();

    let url = format!("https://flakehub.com/f/{}/{}/*.tar.gz", org, repo);
    let block = if follows_nixpkgs {
        format!(
            "    {} = {{\n      url = \"{}\";\n      inputs.nixpkgs.follows = \"nixpkgs\";\n    }};",
            input_name, url
        )
    } else {
        format!("    {}.url = \"{}\";", input_name, url)
    };

    let updated_content = insert_input_into_flake(&original_content, &block)?;
    let diff_text = build_simple_diff(&original_content, &updated_content, "flake.nix");

    Ok(FlakeInputPreview {
        input_name,
        flake_path: flake_path.to_string_lossy().to_string(),
        original_content,
        updated_content,
        diff_text,
    })
}

fn insert_input_into_flake(content: &str, block: &str) -> Result<String, String> {
    if let Some(pos) = content.find("inputs = {") {
        let insert_at = pos + "inputs = {".len();
        let mut out = String::with_capacity(content.len() + block.len() + 4);
        out.push_str(&content[..insert_at]);
        out.push('\n');
        out.push_str(block);
        out.push_str(&content[insert_at..]);
        return Ok(out);
    }
    if let Some(pos) = content.find("inputs={") {
        let insert_at = pos + "inputs={".len();
        let mut out = String::with_capacity(content.len() + block.len() + 4);
        out.push_str(&content[..insert_at]);
        out.push('\n');
        out.push_str(block);
        out.push_str(&content[insert_at..]);
        return Ok(out);
    }
    // Fallback: insert an inputs block after the opening '{'
    if let Some(pos) = content.find('{') {
        let insert_at = pos + 1;
        let mut out = String::with_capacity(content.len() + block.len() + 32);
        out.push_str(&content[..insert_at]);
        out.push_str("\n  inputs = {\n");
        out.push_str(block);
        out.push_str("\n  };");
        out.push_str(&content[insert_at..]);
        return Ok(out);
    }
    Err("Could not locate 'inputs = {' or root attrset in flake.nix".to_string())
}

fn build_simple_diff(orig: &str, updated: &str, file_label: &str) -> String {
    let mut out = format!("--- a/{}\n+++ b/{}\n", file_label, file_label);
    let orig_lines: Vec<&str> = orig.lines().collect();
    let new_lines: Vec<&str> = updated.lines().collect();
    for line in &new_lines {
        if !orig_lines.contains(line) {
            out.push_str(&format!("+{}\n", line));
        } else {
            out.push_str(&format!(" {}\n", line));
        }
    }
    out
}

pub fn apply_flake_input(repo_path: &str, updated_content: &str) -> Result<(), String> {
    if repo_path.trim().is_empty() {
        return Err("No repository selected.".to_string());
    }
    let base = Path::new(repo_path);
    let tmp_path = base.join(".flake.nix.tmp");
    let final_path = base.join("flake.nix");

    fs::write(&tmp_path, updated_content)
        .map_err(|e| format!("Failed to write temp flake.nix: {}", e))?;

    if which_exists("nix-instantiate") {
        let output = StdCommand::new("nix-instantiate")
            .arg("--parse")
            .arg(&tmp_path)
            .output()
            .map_err(|e| format!("Failed to run nix-instantiate: {}", e))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).to_string();
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Syntax validation failed for flake.nix: {}", err));
        }
    }

    fs::rename(&tmp_path, &final_path)
        .map_err(|e| format!("Failed to update flake.nix: {}", e))?;
    Ok(())
}

pub async fn inspect_flake_capabilities(
    flake_ref: &str,
) -> Result<crate::models::FlakeCapability, String> {
    let trimmed = flake_ref.trim();
    if trimmed.is_empty() {
        return Err("Flake reference cannot be empty.".to_string());
    }

    let out = Command::new("nix")
        .args([
            "--extra-experimental-features",
            "nix-command flakes",
            "flake",
            "show",
            "--json",
            trimmed,
        ])
        .current_dir("/tmp")
        .output()
        .await
        .map_err(|e| format!("Failed to run nix flake show: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "nix flake show failed".to_string()
        } else {
            err
        });
    }

    let json: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Failed to parse nix flake show JSON: {}", e))?;

    let has_default_in = |key: &str| -> bool {
        json.get(key)
            .and_then(|v| v.as_object())
            .map(|sys_map| {
                sys_map.values().any(|attrs| {
                    attrs
                        .as_object()
                        .map(|m| m.contains_key("default"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false)
    };

    let runnable = has_default_in("apps") || has_default_in("packages");
    let has_devshell = has_default_in("devShells");
    let has_nixos_module = json
        .get("nixosModules")
        .and_then(|v| v.as_object())
        .map(|m| !m.is_empty())
        .unwrap_or(false);
    let has_hm_module = json
        .get("homeManagerModules")
        .and_then(|v| v.as_object())
        .map(|m| !m.is_empty())
        .unwrap_or(false);
    let has_config = json
        .get("nixosConfigurations")
        .and_then(|v| v.as_object())
        .map(|m| !m.is_empty())
        .unwrap_or(false)
        || json
            .get("homeConfigurations")
            .and_then(|v| v.as_object())
            .map(|m| !m.is_empty())
            .unwrap_or(false);

    let is_config_only = !runnable && has_config;
    let label = if runnable {
        "Runnable App".to_string()
    } else if has_devshell {
        "DevShell".to_string()
    } else if has_nixos_module || has_hm_module {
        "NixOS/HM Module".to_string()
    } else if is_config_only {
        "Config — Not directly runnable".to_string()
    } else {
        "Not directly runnable".to_string()
    };

    Ok(crate::models::FlakeCapability {
        flake_ref: trimmed.to_string(),
        runnable,
        has_devshell,
        has_nixos_module,
        has_hm_module,
        is_config_only,
        label,
    })
}
