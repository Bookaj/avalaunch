use crate::models::{FlakeHubResult, FlakeInputPreview};
use crate::nixcli::which_exists;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::{Mutex, OnceLock};
use tokio::process::Command;

const FLAKEHUB_SEARCH_TTL_SECS: i64 = 900;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSearchEntry {
    fetched_at: i64,
    results: Vec<FlakeHubResult>,
}

static SEARCH_CACHE: OnceLock<Mutex<HashMap<String, CachedSearchEntry>>> = OnceLock::new();

fn default_cache_file() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg)
                .join("avalaunch")
                .join("flakehub_search_cache.json");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home)
        .join(".cache")
        .join("avalaunch")
        .join("flakehub_search_cache.json")
}

fn load_cache_from_disk(path: &Path) -> HashMap<String, CachedSearchEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_cache_to_disk(path: &Path, map: &HashMap<String, CachedSearchEntry>) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(map) {
        let _ = fs::write(path, json);
    }
}

fn get_cached_search(key: &str, now: i64, allow_stale: bool) -> Option<Vec<FlakeHubResult>> {
    let cache = SEARCH_CACHE.get_or_init(|| Mutex::new(load_cache_from_disk(&default_cache_file())));
    let guard = cache.lock().unwrap();
    guard.get(key).and_then(|entry| {
        if allow_stale || (now - entry.fetched_at) < FLAKEHUB_SEARCH_TTL_SECS {
            Some(entry.results.clone())
        } else {
            None
        }
    })
}

fn put_cached_search(key: String, results: Vec<FlakeHubResult>, now: i64) {
    let path = default_cache_file();
    let cache = SEARCH_CACHE.get_or_init(|| Mutex::new(load_cache_from_disk(&path)));
    let mut guard = cache.lock().unwrap();
    guard.insert(
        key,
        CachedSearchEntry {
            fetched_at: now,
            results,
        },
    );
    save_cache_to_disk(&path, &guard);
}

pub async fn search_flakehub(query: &str) -> Result<Vec<FlakeHubResult>, String> {
    let key = query.trim().to_ascii_lowercase();
    let now = chrono::Utc::now().timestamp();

    if let Some(cached) = get_cached_search(&key, now, false) {
        return Ok(cached);
    }

    match fetch_flakehub_uncached(query).await {
        Ok(results) => {
            put_cached_search(key, results.clone(), now);
            Ok(results)
        }
        Err(err) => {
            if let Some(stale) = get_cached_search(&key, now, true) {
                return Ok(stale);
            }
            Err(err)
        }
    }
}

async fn fetch_flakehub_uncached(query: &str) -> Result<Vec<FlakeHubResult>, String> {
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
            "https://api.flakehub.com/search?q={}",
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

    let mut results = Vec::with_capacity(arr.len());
    for item in arr.iter() {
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

pub fn normalize_flake_ref(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let (base, fragment) = match trimmed.split_once('#') {
        Some((b, f)) => (b.trim(), Some(f.trim())),
        None => (trimmed, None),
    };

    let lower = base.to_ascii_lowercase();
    let is_archive = lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".zip");

    let normalized_base = if !is_archive && !lower.starts_with("https://flakehub.com/") {
        if let Some(rest) = base
            .strip_prefix("https://github.com/")
            .or_else(|| base.strip_prefix("http://github.com/"))
        {
            normalize_git_host_path("github", rest, "/tree/")
                .unwrap_or_else(|| base.to_string())
        } else if let Some(rest) = base
            .strip_prefix("https://gitlab.com/")
            .or_else(|| base.strip_prefix("http://gitlab.com/"))
        {
            normalize_git_host_path("gitlab", rest, "/-/tree/")
                .or_else(|| normalize_git_host_path("gitlab", rest, "/tree/"))
                .unwrap_or_else(|| base.to_string())
        } else if (lower.starts_with("https://codeberg.org/")
            || lower.starts_with("http://codeberg.org/"))
            && !lower.starts_with("git+")
        {
            let clean = base.trim_end_matches('/').trim_end_matches(".git");
            format!("git+{}", clean)
        } else {
            base.to_string()
        }
    } else {
        base.to_string()
    };

    match fragment {
        Some(f) if !f.is_empty() => format!("{}#{}", normalized_base, f),
        _ => normalized_base,
    }
}

fn normalize_git_host_path(scheme: &str, rest: &str, tree_marker: &str) -> Option<String> {
    let clean = rest.trim_matches('/');
    if let Some((repo_part, branch_part)) = clean.split_once(tree_marker) {
        let mut parts = repo_part.split('/');
        let owner = parts.next()?.trim();
        let repo = parts.next()?.trim().trim_end_matches(".git");
        let branch = branch_part.trim_matches('/');
        if !owner.is_empty() && !repo.is_empty() && !branch.is_empty() {
            return Some(format!("{}:{}/{}/{}", scheme, owner, repo, branch));
        }
    }
    let mut parts = clean.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim().trim_end_matches(".git");
    if !owner.is_empty() && !repo.is_empty() && parts.next().is_none() {
        Some(format!("{}:{}/{}", scheme, owner, repo))
    } else {
        None
    }
}

fn current_nix_system() -> &'static str {
    match (std::env::consts::ARCH, std::env::consts::OS) {
        ("x86_64", "linux") => "x86_64-linux",
        ("aarch64", "linux") => "aarch64-linux",
        ("x86_64", "macos") => "x86_64-darwin",
        ("aarch64", "macos") => "aarch64-darwin",
        _ => "x86_64-linux",
    }
}

async fn nix_eval_type(attr_ref: &str) -> Result<Option<String>, String> {
    let out = Command::new("nix")
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .env("NIXPKGS_ALLOW_UNFREE", "1")
        .args([
            "--extra-experimental-features",
            "nix-command flakes",
            "eval",
            "--impure",
            "--json",
            attr_ref,
        ])
        .current_dir("/tmp")
        .output()
        .await
        .map_err(|e| format!("Failed to run nix eval: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(err);
    }
    let parsed: Option<String> = serde_json::from_slice(&out.stdout).ok();
    Ok(parsed)
}

pub async fn inspect_flake_capabilities(
    flake_ref: &str,
) -> Result<crate::models::FlakeCapability, String> {
    let normalized = normalize_flake_ref(flake_ref);
    if normalized.is_empty() {
        return Err("Flake reference cannot be empty.".to_string());
    }

    if let Some((base_ref, attr)) = normalized.split_once('#') {
        let attr = attr.trim();
        if !attr.is_empty() {
            let sys = current_nix_system();
            let is_qualified = attr.starts_with("apps.")
                || attr.starts_with("packages.")
                || attr.starts_with("legacyPackages.")
                || attr.starts_with("devShells.")
                || attr.starts_with("nixosConfigurations.")
                || attr.starts_with("homeConfigurations.");

            if is_qualified {
                let is_config = attr.starts_with("nixosConfigurations.")
                    || attr.starts_with("homeConfigurations.");
                let has_devshell = attr.starts_with("devShells.");
                let runnable = !is_config && !has_devshell;
                let label = if runnable {
                    format!("Runnable App ({})", attr)
                } else if has_devshell {
                    format!("DevShell ({})", attr)
                } else {
                    "Config — Not directly runnable".to_string()
                };
                return Ok(crate::models::FlakeCapability {
                    flake_ref: normalized.clone(),
                    runnable,
                    has_devshell,
                    has_nixos_module: false,
                    has_hm_module: false,
                    is_config_only: is_config,
                    label,
                });
            }

            let candidates = [
                (format!("{}#apps.{}.{}.type", base_ref, sys, attr), true, false),
                (format!("{}#packages.{}.{}.type", base_ref, sys, attr), true, false),
                (format!("{}#legacyPackages.{}.{}.type", base_ref, sys, attr), true, false),
                (format!("{}#devShells.{}.{}.type", base_ref, sys, attr), false, true),
            ];

            let mut last_err = String::new();
            for (expr, is_runnable, is_devshell) in candidates {
                match nix_eval_type(&expr).await {
                    Ok(Some(_)) => {
                        let label = if is_runnable {
                            format!("Runnable App ({})", attr)
                        } else {
                            format!("DevShell ({})", attr)
                        };
                        return Ok(crate::models::FlakeCapability {
                            flake_ref: normalized.clone(),
                            runnable: is_runnable,
                            has_devshell: is_devshell,
                            has_nixos_module: false,
                            has_hm_module: false,
                            is_config_only: false,
                            label,
                        });
                    }
                    Ok(None) => {}
                    Err(e) => last_err = e,
                }
            }

            return Err(if last_err.is_empty() {
                format!("Attribute '{}' not found in {}", attr, base_ref)
            } else {
                last_err
            });
        }
    }

    let out = Command::new("nix")
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .args([
            "--extra-experimental-features",
            "nix-command flakes",
            "flake",
            "show",
            "--json",
            &normalized,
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
        flake_ref: normalized,
        runnable,
        has_devshell,
        has_nixos_module,
        has_hm_module,
        is_config_only,
        label,
    })
}

#[cfg(test)]
mod tests {
    use super::normalize_flake_ref;

    #[test]
    fn normalizes_github_and_gitlab_browser_urls() {
        assert_eq!(
            normalize_flake_ref("https://github.com/jacopone/antigravity-nix"),
            "github:jacopone/antigravity-nix"
        );
        assert_eq!(
            normalize_flake_ref("https://github.com/jacopone/antigravity-nix/"),
            "github:jacopone/antigravity-nix"
        );
        assert_eq!(
            normalize_flake_ref("https://github.com/jacopone/antigravity-nix.git#antigravity"),
            "github:jacopone/antigravity-nix#antigravity"
        );
        assert_eq!(
            normalize_flake_ref("https://github.com/owner/repo/tree/main"),
            "github:owner/repo/main"
        );
        assert_eq!(
            normalize_flake_ref("https://gitlab.com/owner/repo"),
            "gitlab:owner/repo"
        );
        assert_eq!(
            normalize_flake_ref("https://flakehub.com/f/DeterminateSystems/nix-installer/*.tar.gz"),
            "https://flakehub.com/f/DeterminateSystems/nix-installer/*.tar.gz"
        );
        assert_eq!(
            normalize_flake_ref("nixpkgs#antigravity"),
            "nixpkgs#antigravity"
        );
    }

    #[test]
    fn caches_flakehub_searches_to_disk() {
        let tmp = std::env::temp_dir().join(format!(
            "avalaunch-fh-cache-test-{}.json",
            std::process::id()
        ));
        let mut map = std::collections::HashMap::new();
        map.insert(
            "neovim".to_string(),
            super::CachedSearchEntry {
                fetched_at: 1_700_000_000,
                results: vec![crate::models::FlakeHubResult {
                    org: "test".to_string(),
                    repo: "nvim".to_string(),
                    full_name: "test/nvim".to_string(),
                    latest_version: "0.1.0".to_string(),
                    description: "Cached neovim".to_string(),
                    url: "https://flakehub.com/f/test/nvim/*.tar.gz".to_string(),
                }],
            },
        );
        super::save_cache_to_disk(&tmp, &map);
        let loaded = super::load_cache_from_disk(&tmp);
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded.get("neovim").map(|e| e.results.len()), Some(1));
        assert_eq!(loaded["neovim"].results[0].full_name, "test/nvim");
    }
}
