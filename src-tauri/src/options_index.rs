use crate::cgroup::{
    build_scoped_command, cancel_active_job, clear_active_job, register_active_job,
    wait_bounded_output, ActiveJob, ResourceLimits,
};
use crate::errors::parse_nix_errors;
use crate::generator;
use crate::models::{CacheFreshness, NixError, NixModule, Scope, TemplateResult};
use crate::nixcli::{format_flake_target, which_exists};
use rnix::SyntaxKind;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionEntry {
    pub name: String,
    pub scope: Scope, // System (NixOS) or Home (Home Manager)
    pub has_enable: bool,
    pub description: String,
    pub sub_options: Vec<String>,
    pub package_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentOptionRecord {
    pub key: String, // e.g. "hm_opt:programs.obs-studio" or "nixos_opt:programs.obs-studio"
    pub status: CacheFreshness,
    pub fetched_at: String,
    pub last_seen_at: String,
    pub flake_lock_hash: String,
    pub missing_reason: Option<String>,
    pub payload: OptionEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct OptionsCacheStore {
    flake_lock_hash: String,
    source: String,
    entries: HashMap<String, PersistentOptionRecord>,
}

static OPTIONS_MEMORY_CACHE: OnceLock<Mutex<OptionsCacheStore>> = OnceLock::new();
static ACTIVE_EVAL: Mutex<Option<ActiveJob>> = Mutex::new(None);

pub fn cancel_active_eval() {
    cancel_active_job(&ACTIVE_EVAL);
}

pub fn cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("avalaunch");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".cache").join("avalaunch")
}

fn options_cache_file() -> PathBuf {
    cache_dir().join("options_persistent_cache.json")
}

pub fn compute_flake_lock_hash(repo_path: &str) -> String {
    if repo_path.trim().is_empty() {
        return "none".to_string();
    }
    let lock_path = generator::expand_tilde(repo_path.trim()).join("flake.lock");
    let Ok(bytes) = fs::read(&lock_path) else {
        return "no-lock".to_string();
    };
    // Deterministic FNV-1a 64-bit hash
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv64:{:016x}", hash)
}

fn load_options_store(path: &Path) -> OptionsCacheStore {
    let Ok(raw) = fs::read_to_string(path) else {
        return OptionsCacheStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_options_store(path: &Path, store: &OptionsCacheStore) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(store) {
        let _ = fs::write(path, json);
    }
}

pub fn infer_package_hint(option_name: &str) -> Option<String> {
    let leaf = option_name
        .strip_prefix("programs.")
        .or_else(|| option_name.strip_prefix("services."))?;
    let pkg = leaf.split('.').next()?.trim();
    if pkg.is_empty() {
        return None;
    }
    Some(pkg.to_string())
}

pub fn generate_option_snippet(
    option_name: &str,
    has_enable: bool,
    sub_options: &[String],
) -> String {
    if has_enable {
        let extra = if sub_options.is_empty() {
            String::new()
        } else {
            let preview: Vec<&str> = sub_options
                .iter()
                .filter(|s| s.as_str() != "enable")
                .take(5)
                .map(|s| s.as_str())
                .collect();
            if preview.is_empty() {
                String::new()
            } else {
                format!("\n  # Sub-options: {}", preview.join(", "))
            }
        };
        format!("{} = {{\n  enable = true;{}\n}};", option_name, extra)
    } else if option_name == "home.packages" {
        "home.packages = with pkgs; [\n  # hello\n];".to_string()
    } else if option_name == "environment.systemPackages" {
        "environment.systemPackages = with pkgs; [\n  # hello\n];".to_string()
    } else {
        format!("{} = {{}};", option_name)
    }
}

pub fn builtin_fallback_options() -> Vec<OptionEntry> {
    let specs: &[(&str, Scope, bool, &str, &[&str], Option<&str>)] = &[
        (
            "programs.obs-studio",
            Scope::Home,
            true,
            "Whether to enable obs-studio (Home Manager).",
            &["enable", "finalPackage", "package", "plugins"],
            Some("obs-studio"),
        ),
        (
            "programs.obs-studio",
            Scope::System,
            true,
            "Whether to enable Free and open source software for video recording and live streaming (NixOS).",
            &["enable", "enableVirtualCamera", "finalPackage", "package", "plugins"],
            Some("obs-studio"),
        ),
        (
            "programs.neovim",
            Scope::Home,
            true,
            "Whether to enable Neovim (Home Manager).",
            &["enable", "defaultEditor", "viAlias", "vimAlias", "plugins"],
            Some("neovim"),
        ),
        (
            "programs.neovim",
            Scope::System,
            true,
            "Whether to enable Neovim (NixOS).",
            &["enable", "defaultEditor", "viAlias", "vimAlias"],
            Some("neovim"),
        ),
        (
            "programs.git",
            Scope::Home,
            true,
            "Whether to enable Git (Home Manager).",
            &["enable", "userName", "userEmail", "extraConfig"],
            Some("git"),
        ),
        (
            "programs.git",
            Scope::System,
            true,
            "Whether to enable Git (NixOS).",
            &["enable", "config", "lfs"],
            Some("git"),
        ),
        (
            "programs.zsh",
            Scope::Home,
            true,
            "Whether to enable Zsh (Home Manager).",
            &["enable", "autosuggestion", "syntaxHighlighting", "oh-my-zsh"],
            Some("zsh"),
        ),
        (
            "programs.zsh",
            Scope::System,
            true,
            "Whether to enable Zsh (NixOS).",
            &["enable", "autosuggestions", "syntaxHighlighting"],
            Some("zsh"),
        ),
        (
            "programs.firefox",
            Scope::Home,
            true,
            "Whether to enable Firefox (Home Manager).",
            &["enable", "package", "profiles"],
            Some("firefox"),
        ),
        (
            "programs.firefox",
            Scope::System,
            true,
            "Whether to enable Firefox (NixOS).",
            &["enable", "package", "policies"],
            Some("firefox"),
        ),
        (
            "programs.chromium",
            Scope::Home,
            true,
            "Whether to enable Chromium (Home Manager).",
            &["enable", "package", "extensions"],
            Some("chromium"),
        ),
        (
            "programs.alacritty",
            Scope::Home,
            true,
            "Whether to enable Alacritty terminal emulator.",
            &["enable", "package", "settings"],
            Some("alacritty"),
        ),
        (
            "programs.kitty",
            Scope::Home,
            true,
            "Whether to enable Kitty terminal emulator.",
            &["enable", "package", "settings", "themeFile"],
            Some("kitty"),
        ),
        (
            "programs.tmux",
            Scope::Home,
            true,
            "Whether to enable tmux terminal multiplexer.",
            &["enable", "shortcut", "terminal", "plugins"],
            Some("tmux"),
        ),
        (
            "programs.starship",
            Scope::Home,
            true,
            "Whether to enable Starship prompt.",
            &["enable", "settings"],
            Some("starship"),
        ),
        (
            "programs.direnv",
            Scope::Home,
            true,
            "Whether to enable direnv.",
            &["enable", "nix-direnv"],
            Some("direnv"),
        ),
        (
            "programs.vscode",
            Scope::Home,
            true,
            "Whether to enable Visual Studio Code.",
            &["enable", "package", "profiles"],
            Some("vscode"),
        ),
        (
            "home.packages",
            Scope::Home,
            false,
            "The set of packages to appear in the user environment.",
            &[],
            None,
        ),
        (
            "xdg.configFile",
            Scope::Home,
            false,
            "Attribute set of files to link into XDG_CONFIG_HOME.",
            &[],
            None,
        ),
        (
            "virtualisation.docker",
            Scope::System,
            true,
            "Whether to enable Docker daemon.",
            &["enable", "rootless"],
            Some("docker"),
        ),
        (
            "services.tailscale",
            Scope::System,
            true,
            "Whether to enable Tailscale mesh VPN daemon.",
            &["enable", "package", "useRoutingFeatures"],
            Some("tailscale"),
        ),
        (
            "services.openssh",
            Scope::System,
            true,
            "Whether to enable OpenSSH daemon.",
            &["enable", "settings", "ports"],
            Some("openssh"),
        ),
    ];

    specs
        .iter()
        .map(|(name, scope, has_enable, desc, subs, pkg)| OptionEntry {
            name: (*name).to_string(),
            scope: *scope,
            has_enable: *has_enable,
            description: (*desc).to_string(),
            sub_options: subs.iter().map(|s| (*s).to_string()).collect(),
            package_hint: pkg.map(|p| p.to_string()),
        })
        .collect()
}

pub fn get_cached_options_with_status(
    repo_path: &str,
) -> (Vec<PersistentOptionRecord>, String) {
    let lock_hash = compute_flake_lock_hash(repo_path);
    let path = options_cache_file();
    let cache = OPTIONS_MEMORY_CACHE.get_or_init(|| Mutex::new(load_options_store(&path)));
    let guard = cache.lock().unwrap();

    if guard.entries.is_empty() {
        let now = chrono::Utc::now().to_rfc3339();
        let fallback = builtin_fallback_options()
            .into_iter()
            .map(|entry| {
                let prefix = if entry.scope == Scope::Home {
                    "hm_opt"
                } else {
                    "nixos_opt"
                };
                PersistentOptionRecord {
                    key: format!("{}:{}", prefix, entry.name),
                    status: CacheFreshness::Fresh,
                    fetched_at: now.clone(),
                    last_seen_at: now.clone(),
                    flake_lock_hash: lock_hash.clone(),
                    missing_reason: None,
                    payload: entry,
                }
            })
            .collect();
        return (fallback, "builtin-fallback".to_string());
    }

    let records: Vec<PersistentOptionRecord> = guard
        .entries
        .values()
        .cloned()
        .map(|mut rec| {
            if rec.status == CacheFreshness::Fresh
                && !lock_hash.is_empty()
                && rec.flake_lock_hash != lock_hash
            {
                rec.status = CacheFreshness::LockMismatch;
            }
            rec
        })
        .collect();

    let source = if guard.source.is_empty() {
        "flake-eval (cached)".to_string()
    } else {
        guard.source.clone()
    };
    (records, source)
}

pub async fn refresh_options_index(
    repo_path: &str,
    flake_attr: Option<&str>,
) -> Result<(usize, String), String> {
    if repo_path.trim().is_empty() {
        return Err("No active flake repository selected.".to_string());
    }
    let lock_hash = compute_flake_lock_hash(repo_path);
    let target = format_flake_target(repo_path, flake_attr);
    let expr = r#"
opts:
let
  extract = prefix: set:
    builtins.concatLists (map (k:
      let
        v = set.${k};
        full = "${prefix}.${k}";
        hasEnable = builtins.isAttrs v && (v ? enable);
        descTry = if hasEnable then builtins.tryEval (v.enable.description or "") else builtins.tryEval (v.description or "");
        desc = if descTry.success && builtins.isString descTry.value then descTry.value else "";
        subKeys = if builtins.isAttrs v then builtins.filter (sk: sk != "_module" && !(builtins.elem sk ["functor" "type"])) (builtins.attrNames v) else [];
      in
        if (v._type or "") == "option" || hasEnable then
          [{ name = full; inherit hasEnable desc; subOptions = builtins.filter (sk: (v.${sk}._type or "") == "option") subKeys; }]
        else []
    ) (builtins.attrNames set));
  safeExtract = prefix: set:
    let res = builtins.tryEval (extract prefix set);
    in if res.success then res.value else [];
  nixos = (safeExtract "programs" (opts.programs or {}))
    ++ (safeExtract "services" (opts.services or {}))
    ++ (safeExtract "virtualisation" (opts.virtualisation or {}));
  hmTry = builtins.tryEval (opts.home-manager.users.type.nestedTypes.elemType.getSubOptions []);
  hm = if hmTry.success then
    (safeExtract "programs" (hmTry.value.programs or {}))
    ++ (safeExtract "services" (hmTry.value.services or {}))
    ++ (safeExtract "home" (hmTry.value.home or {}))
    ++ (safeExtract "xdg" (hmTry.value.xdg or {}))
  else [];
in { inherit nixos hm; }
"#;

    let eval_target = if let Some((base, host)) = target.split_once('#') {
        let h = if host.trim().is_empty() { "nixos" } else { host.trim() };
        format!("{}#nixosConfigurations.{}.options", base, h)
    } else {
        format!("{}#nixosConfigurations.nixos.options", target)
    };

    cancel_active_eval();
    let limits = ResourceLimits::eval();
    let (mut cmd, unit) = build_scoped_command(
        "nix",
        &[
            "--extra-experimental-features",
            "nix-command flakes",
            "eval",
            "--json",
            &eval_target,
            "--apply",
            expr,
        ],
        &limits,
    );
    cmd.current_dir("/tmp")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn nix eval for options: {}", e))?;
    let pid = child.id();
    let cancelled = register_active_job(&ACTIVE_EVAL, unit.clone(), pid);
    let out = wait_bounded_output(child, unit, &limits, cancelled).await;
    clear_active_job(&ACTIVE_EVAL, pid);
    let out = out?;

    if !out.success {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "nix eval for options failed".to_string()
        } else {
            err
        });
    }

    #[derive(Deserialize)]
    struct RawOpt {
        name: String,
        #[serde(rename = "hasEnable")]
        has_enable: bool,
        desc: String,
        #[serde(rename = "subOptions")]
        sub_options: Vec<String>,
    }
    #[derive(Deserialize)]
    struct EvalPayload {
        nixos: Vec<RawOpt>,
        hm: Vec<RawOpt>,
    }

    let parsed: EvalPayload = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Failed to parse options JSON: {}", e))?;

    let now = chrono::Utc::now().to_rfc3339();
    let mut fresh_keys = std::collections::HashSet::new();
    let mut new_entries = Vec::new();

    for opt in parsed.nixos {
        let key = format!("nixos_opt:{}", opt.name);
        fresh_keys.insert(key.clone());
        new_entries.push((
            key,
            OptionEntry {
                package_hint: infer_package_hint(&opt.name),
                name: opt.name,
                scope: Scope::System,
                has_enable: opt.has_enable,
                description: opt.desc,
                sub_options: opt.sub_options,
            },
        ));
    }
    for opt in parsed.hm {
        let key = format!("hm_opt:{}", opt.name);
        fresh_keys.insert(key.clone());
        new_entries.push((
            key,
            OptionEntry {
                package_hint: infer_package_hint(&opt.name),
                name: opt.name,
                scope: Scope::Home,
                has_enable: opt.has_enable,
                description: opt.desc,
                sub_options: opt.sub_options,
            },
        ));
    }

    let path = options_cache_file();
    let cache = OPTIONS_MEMORY_CACHE.get_or_init(|| Mutex::new(load_options_store(&path)));
    let mut guard = cache.lock().unwrap();

    // Mark previously known entries not in fresh_keys as Missing (archival tombstone)
    for (k, rec) in guard.entries.iter_mut() {
        if !fresh_keys.contains(k) {
            rec.status = CacheFreshness::Missing;
            rec.missing_reason = Some("Option not present in current flake evaluation".to_string());
        }
    }

    let count = new_entries.len();
    for (k, entry) in new_entries {
        guard.entries.insert(
            k.clone(),
            PersistentOptionRecord {
                key: k,
                status: CacheFreshness::Fresh,
                fetched_at: now.clone(),
                last_seen_at: now.clone(),
                flake_lock_hash: lock_hash.clone(),
                missing_reason: None,
                payload: entry,
            },
        );
    }
    guard.flake_lock_hash = lock_hash;
    guard.source = "flake-eval (cached)".to_string();
    save_options_store(&path, &guard);

    Ok((count, guard.source.clone()))
}

pub fn splice_snippet_with_rnix(source: &str, snippet: &str) -> Result<String, String> {
    let parse = rnix::Root::parse(source);
    let root = parse.syntax();
    // Find the last '}' token in the file (closing the top-level module attrset)
    let close_brace = root
        .descendants_with_tokens()
        .filter_map(|el| el.into_token())
        .filter(|tok| tok.kind() == SyntaxKind::TOKEN_R_BRACE)
        .last()
        .ok_or_else(|| "Could not find closing '}' of module attrset".to_string())?;

    let offset: usize = close_brace.text_range().start().into();
    let indented = snippet
        .lines()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                format!("  {}", l)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let mut out = String::with_capacity(source.len() + indented.len() + 8);
    out.push_str(&source[..offset]);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&indented);
    out.push('\n');
    out.push_str(&source[offset..]);
    Ok(out)
}

pub fn git_stage_file_if_repo(repo_path: &Path, file_path: &Path) {
    if !repo_path.join(".git").exists() {
        return;
    }
    let _ = StdCommand::new("git")
        .args(["add", "--", file_path.to_str().unwrap_or("")])
        .current_dir(repo_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

pub fn write_file_with_optional_sudo(
    full_path: &Path,
    content: &str,
    sudo_password: Option<&str>,
) -> Result<(), String> {
    if let Some(parent) = full_path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            if e.raw_os_error() == Some(13) {
                return write_via_sudo(full_path, content, sudo_password);
            }
            return Err(e.to_string());
        }
    }
    match fs::write(full_path, content) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(13) => write_via_sudo(full_path, content, sudo_password),
        Err(e) => Err(format!("Failed to write {}: {}", full_path.display(), e)),
    }
}

fn write_via_sudo(
    full_path: &Path,
    content: &str,
    sudo_password: Option<&str>,
) -> Result<(), String> {
    let Some(pw) = sudo_password else {
        return Err(format!(
            "SUDO_REQUIRED: Cannot write {} without administrator privileges.",
            full_path.display()
        ));
    };
    let tmp = std::env::temp_dir().join(format!(
        "avalaunch-sudo-write-{}.nix",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    fs::write(&tmp, content).map_err(|e| format!("Failed to write temp file: {}", e))?;

    let mut child = StdCommand::new("sudo")
        .args([
            "-S",
            "-p",
            "",
            "install",
            "-D",
            "-m",
            "644",
            tmp.to_str().unwrap_or(""),
            full_path.to_str().unwrap_or(""),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Failed to invoke sudo: {}", e)
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(format!("{}\n", pw).as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed waiting for sudo: {}", e)
    })?;
    let _ = fs::remove_file(&tmp);

    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "sudo install failed (check password).".to_string()
        } else {
            format!("sudo install failed: {}", err)
        })
    }
}

pub fn insert_option_snippet(
    repo_path: &str,
    target_mode: &str, // "active_module" | "new_module"
    module_path: Option<&str>,
    option_name: &str,
    snippet: &str,
    scope: Scope,
    sudo_password: Option<&str>,
) -> Result<TemplateResult, String> {
    let expanded_repo = if repo_path.trim().is_empty() {
        PathBuf::new()
    } else {
        generator::expand_tilde(repo_path.trim())
    };

    let (full_path, rel_path, new_content) = if target_mode == "active_module" {
        let mp = module_path
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "No active module selected to insert snippet into.".to_string())?;
        let full = if Path::new(mp).is_absolute() {
            PathBuf::from(mp)
        } else {
            expanded_repo.join(mp)
        };
        let existing = fs::read_to_string(&full)
            .map_err(|e| format!("Failed to read {}: {}", full.display(), e))?;
        let updated = splice_snippet_with_rnix(&existing, snippet)?;
        let rel = full
            .strip_prefix(&expanded_repo)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| mp.to_string());
        (full, rel, updated)
    } else {
        if expanded_repo.as_os_str().is_empty() {
            return Err("No writable flake repository selected.".to_string());
        }
        let slug: String = option_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let dir = if scope == Scope::Home {
            "apps/home"
        } else {
            "apps/system"
        };
        let rel = format!("{}/{}.nix", dir, slug);
        let full = expanded_repo.join(&rel);
        let indented = snippet
            .lines()
            .map(|l| format!("  {}", l))
            .collect::<Vec<_>>()
            .join("\n");
        let content = format!("{{ pkgs, ... }}:\n{{\n{}\n}}\n", indented);
        (full, rel, content)
    };

    write_file_with_optional_sudo(&full_path, &new_content, sudo_password)?;
    git_stage_file_if_repo(&expanded_repo, &full_path);

    let mut syntax_errors: Vec<NixError> = Vec::new();
    if which_exists("nix-instantiate") {
        if let Ok(out) = StdCommand::new("nix-instantiate")
            .arg("--parse")
            .arg(&full_path)
            .output()
        {
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                syntax_errors = parse_nix_errors(&stderr, "Syntax");
            }
        }
    }

    let module = NixModule {
        id: rel_path.clone(),
        path: full_path.to_string_lossy().to_string(),
        rel_path,
        name: option_name.to_string(),
        category: "Options".to_string(),
        description: format!("Module snippet for {}", option_name),
        scope,
        enabled: true,
        status: if syntax_errors.is_empty() {
            "Selected".to_string()
        } else {
            "Error (Syntax)".to_string()
        },
        last_dry_build: "Not run".to_string(),
        error_line: syntax_errors.first().map(|e| e.line),
        error_message: syntax_errors.first().map(|e| e.message.clone()),
        size_bytes: new_content.len() as u64,
        modified_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        kind: if scope == Scope::Home {
            "home".to_string()
        } else {
            "system".to_string()
        },
        has_flake_lock: expanded_repo.join("flake.lock").exists(),
        has_git: expanded_repo.join(".git").exists(),
        is_flake: false,
        writable: true,
    };

    Ok(TemplateResult {
        module,
        content: new_content,
        syntax_errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cst_inserts_snippet_preserving_comments() {
        let orig = "# Top comment\n{ pkgs, ... }:\n{\n  # Keep this inline comment\n  home.stateVersion = \"24.11\";\n}\n";
        let snippet = "programs.obs-studio = {\n  enable = true;\n};";
        let updated = splice_snippet_with_rnix(orig, snippet).expect("splice should succeed");
        assert!(updated.contains("# Top comment"));
        assert!(updated.contains("# Keep this inline comment"));
        assert!(updated.contains("programs.obs-studio = {"));
        assert!(updated.contains("  enable = true;"));
    }
}
