pub mod batch;
pub mod bisect;
pub mod cgroup;
pub mod compiler_env;
pub mod errors;
pub mod experimental;
pub mod flakehub;
pub mod generator;
pub mod launcher;
pub mod logger;
pub mod metadata;
pub mod migrate;
pub mod mock;
pub mod models;
pub mod nix_edit;
pub mod nix_progress;
pub mod nixcli;
pub mod options_index;
pub mod scanner;
pub mod search;
pub mod store_audit;
pub mod store_bridge;
pub mod templates;
pub mod workflow;

use models::{
    AppState, BisectResult, DetectedTools, DiscoverFlakesResult, DryBuildResult, FlakeHubResult,
    FlakeInputPreview, Generation, GitInfo, NixModule, RepoStatus, Scope, SearchResult,
    TemplateRequest, TemplateResult,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

fn resolve_repo_file(repo: &str, path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if p.is_absolute() {
        return Ok(p.to_path_buf());
    }
    if repo.trim().is_empty() {
        return Err("No repository selected.".to_string());
    }
    Ok(Path::new(repo).join(p))
}

#[tauri::command]
fn get_mock_mode(state: State<AppState>) -> bool {
    *state.mock_mode.lock().unwrap()
}

#[tauri::command]
fn set_mock_mode(state: State<AppState>, enabled: bool) -> bool {
    *state.mock_mode.lock().unwrap() = enabled;
    enabled
}

#[tauri::command]
async fn open_repo(state: State<'_, AppState>, path: String) -> Result<RepoStatus, String> {
    if *state.mock_mode.lock().unwrap() {
        *state.repo_path.lock().unwrap() = path;
        *state.last_dry_build_passed.lock().unwrap() = false;
        return Ok(mock::mock_repo_status());
    }

    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err("Repository path cannot be empty.".to_string());
    }
    let base = Path::new(&trimmed);
    if !base.exists() || !base.is_dir() {
        return Err(format!("Selected path is not a directory: {}", trimmed));
    }

    *state.repo_path.lock().unwrap() = trimmed.clone();
    *state.last_dry_build_passed.lock().unwrap() = false;
    nixcli::get_repo_status(&trimmed).await
}

#[tauri::command]
async fn get_repo_status(state: State<'_, AppState>) -> Result<RepoStatus, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_repo_status());
    }
    let path = state.repo_path.lock().unwrap().clone();
    nixcli::get_repo_status(&path).await
}

#[tauri::command]
fn scan_modules(state: State<AppState>) -> Result<Vec<NixModule>, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_scan_modules(&state));
    }
    let path = state.repo_path.lock().unwrap().clone();
    scanner::scan_modules(&path)
}

#[tauri::command]
fn read_file(state: State<AppState>, path: String) -> Result<String, String> {
    if *state.mock_mode.lock().unwrap() {
        mock::init_mock_data(&state);
        let files = state.mock_files.lock().unwrap();
        if let Some(c) = files.get(&path) {
            return Ok(c.clone());
        }
        let rel = path.strip_prefix("~/nixos-config/").unwrap_or(&path);
        return files
            .get(rel)
            .cloned()
            .ok_or_else(|| format!("Mock file not found: {}", path));
    }
    let repo = state.repo_path.lock().unwrap().clone();
    let full = resolve_repo_file(&repo, &path)?;
    fs::read_to_string(&full).map_err(|e| format!("Failed to read {}: {}", full.display(), e))
}

#[tauri::command]
fn write_file(state: State<AppState>, path: String, content: String) -> Result<(), String> {
    *state.last_dry_build_passed.lock().unwrap() = false;
    if *state.mock_mode.lock().unwrap() {
        let rel = path.strip_prefix("~/nixos-config/").unwrap_or(&path).to_string();
        state.mock_files.lock().unwrap().insert(rel, content);
        return Ok(());
    }
    let repo = state.repo_path.lock().unwrap().clone();
    let full = resolve_repo_file(&repo, &path)?;
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&full, content).map_err(|e| format!("Failed to write {}: {}", full.display(), e))
}

#[tauri::command]
fn generate_imports(state: State<AppState>, modules: Vec<NixModule>) -> Result<String, String> {
    *state.last_dry_build_passed.lock().unwrap() = false;
    if *state.mock_mode.lock().unwrap() {
        let mut enabled_map = state.mock_enabled.lock().unwrap();
        for m in &modules {
            enabled_map.insert(m.rel_path.clone(), m.enabled);
        }
        return Ok(generator::build_generated_imports_content(&modules));
    }
    let repo = state.repo_path.lock().unwrap().clone();
    generator::write_generated_imports(&repo, &modules)
}

#[tauri::command]
fn add_package_module(
    state: State<AppState>,
    pkg_name: String,
    description: String,
    scope: Scope,
    sudo_password: Option<String>,
) -> Result<NixModule, String> {
    let clean_name = pkg_name.trim().replace('/', "-");
    let dir = match scope {
        Scope::System => "apps/system",
        Scope::Home => "apps/home",
    };
    let rel_path = format!("{}/{}.nix", dir, clean_name);
    let body = match scope {
        Scope::System => format!(
            "# {}\n{{ pkgs, ... }}:\n{{\n  environment.systemPackages = with pkgs; [\n    {}\n  ];\n}}\n",
            description, clean_name
        ),
        Scope::Home => format!(
            "# {}\n{{ pkgs, ... }}:\n{{\n  home.packages = with pkgs; [\n    {}\n  ];\n}}\n",
            description, clean_name
        ),
    };

    *state.last_dry_build_passed.lock().unwrap() = false;

    if *state.mock_mode.lock().unwrap() {
        state
            .mock_files
            .lock()
            .unwrap()
            .insert(rel_path.clone(), body.clone());
        state
            .mock_enabled
            .lock()
            .unwrap()
            .insert(rel_path.clone(), true);
        return Ok(NixModule {
            id: rel_path.clone(),
            path: format!("~/nixos-config/{}", rel_path),
            rel_path,
            name: clean_name,
            category: "Packages".to_string(),
            description,
            scope,
            enabled: true,
            status: "Selected".to_string(),
            last_dry_build: "Not run".to_string(),
            error_line: None,
            error_message: None,
            size_bytes: body.len() as u64,
            modified_at: "2026-12-19 18:00:00".to_string(),
            kind: if scope == Scope::Home {
                "home".to_string()
            } else {
                "system".to_string()
            },
            has_flake_lock: true,
            has_git: true,
            is_flake: false,
            writable: true,
        });
    }

    let repo = state.repo_path.lock().unwrap().clone();
    if repo.trim().is_empty() {
        return Err("No writable flake repository selected. Open a flake directory via File -> Open Custom Directory... first.".to_string());
    }
    let full = Path::new(&repo).join(&rel_path);
    options_index::write_file_with_optional_sudo(&full, &body, sudo_password.as_deref())?;
    options_index::git_stage_file_if_repo(Path::new(&repo), &full);

    let meta = fs::metadata(&full).ok();
    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(body.len() as u64);
    let modified_at = meta
        .and_then(|m| m.modified().ok())
        .map(scanner::format_system_time)
        .unwrap_or_else(|| "-".to_string());

    Ok(NixModule {
        id: rel_path.clone(),
        path: full.to_string_lossy().to_string(),
        rel_path,
        name: clean_name,
        category: "Packages".to_string(),
        description,
        scope,
        enabled: true,
        status: "Selected".to_string(),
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
        has_flake_lock: Path::new(&repo).join("flake.lock").exists(),
        has_git: Path::new(&repo).join(".git").exists(),
        is_flake: false,
        writable: true,
    })
}

#[tauri::command]
async fn search_packages(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<SearchResult>, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_search(&query));
    }
    let repo = state.repo_path.lock().unwrap().clone();
    let (results, _) = search::search_nixpkgs_ranked(&repo, &query).await?;
    Ok(results)
}

#[tauri::command]
async fn unified_search(
    state: State<'_, AppState>,
    query: String,
    modules: Vec<NixModule>,
    discovered_flakes: Vec<models::DiscoveredFlake>,
) -> Result<models::UnifiedSearchResponse, String> {
    if *state.mock_mode.lock().unwrap() {
        let pkgs = mock::mock_search(&query);
        let items: Vec<models::UnifiedSearchItem> = pkgs
            .into_iter()
            .map(|p| models::UnifiedSearchItem {
                id: format!("pkg:{}", p.attr_path),
                cache_key: format!("pkg:nixpkgs:{}", p.pname),
                kind: "package".to_string(),
                title: p.pname.clone(),
                subtitle: p.attr_path,
                version: Some(p.version),
                description: p.description,
                score: 500,
                source: "mock".to_string(),
                unfree_hint: false,
                cached_hint: false,
                cache_status: models::CacheFreshness::Fresh,
                fetched_at: None,
                last_seen_at: None,
                flake_lock_hash: None,
                missing_reason: None,
                flake_ref: Some(format!("nixpkgs#{}", p.pname)),
                run_ref: Some(format!("nixpkgs#{}", p.pname)),
                option_name: None,
                sub_options: Vec::new(),
                snippet: None,
                target_scope: None,
                module_id: None,
                dir_path: None,
                launcher_id: None,
            })
            .collect();
        let all = items.len();
        return Ok(models::UnifiedSearchResponse {
            query,
            normalized_slug: String::new(),
            items,
            counts: models::UnifiedScopeCounts {
                all,
                packages: all,
                hm_options: 0,
                nixos_options: 0,
                flakes: 0,
            },
            options_source: "mock".to_string(),
            warnings: Vec::new(),
        });
    }
    let repo = state.repo_path.lock().unwrap().clone();
    search::unified_search(&repo, &query, &modules, &discovered_flakes).await
}

#[tauri::command]
async fn refresh_options_index(state: State<'_, AppState>) -> Result<String, String> {
    let repo = state.repo_path.lock().unwrap().clone();
    let attr = state.flake_attr.lock().unwrap().clone();
    let attr_opt = if attr.trim().is_empty() {
        None
    } else {
        Some(attr.as_str())
    };
    let (count, source) = options_index::refresh_options_index(&repo, attr_opt).await?;
    Ok(format!("Indexed {} options ({})", count, source))
}

#[tauri::command]
fn insert_option_snippet(
    state: State<'_, AppState>,
    target_mode: String,
    module_path: Option<String>,
    option_name: String,
    snippet: String,
    scope: Scope,
    sudo_password: Option<String>,
) -> Result<TemplateResult, String> {
    let repo = state.repo_path.lock().unwrap().clone();
    options_index::insert_option_snippet(
        &repo,
        &target_mode,
        module_path.as_deref(),
        &option_name,
        &snippet,
        scope,
        sudo_password.as_deref(),
    )
}

#[tauri::command]
fn set_flake_attr(state: State<AppState>, attr: String) -> String {
    let trimmed = attr.trim().to_string();
    *state.flake_attr.lock().unwrap() = trimmed.clone();
    *state.last_dry_build_passed.lock().unwrap() = false;
    trimmed
}

#[tauri::command]
async fn list_flake_hosts(repo_path: String) -> Vec<String> {
    nixcli::discover_nixos_hosts(&repo_path).await
}

#[tauri::command]
async fn run_dry_build(
    app: AppHandle,
    state: State<'_, AppState>,
    modules: Vec<NixModule>,
    flake_attr: Option<String>,
    sudo_password: Option<String>,
) -> Result<DryBuildResult, String> {
    if *state.mock_mode.lock().unwrap() {
        {
            let mut enabled_map = state.mock_enabled.lock().unwrap();
            for m in &modules {
                enabled_map.insert(m.rel_path.clone(), m.enabled);
            }
        }
        let res = mock::mock_dry_build(&app, &state).await;
        *state.last_dry_build_passed.lock().unwrap() = res.success;
        *state.last_dry_build_hash.lock().unwrap() = res.module_hash.clone();
        return Ok(res);
    }

    let repo = state.repo_path.lock().unwrap().clone();
    let attr = flake_attr.or_else(|| {
        let a = state.flake_attr.lock().unwrap().clone();
        if a.is_empty() { None } else { Some(a) }
    });
    let res = nixcli::run_dry_build(&app, &state, &repo, attr.as_deref(), &modules, sudo_password).await?;
    *state.last_dry_build_passed.lock().unwrap() = res.success;
    *state.last_dry_build_hash.lock().unwrap() = res.module_hash.clone();
    Ok(res)
}

#[tauri::command]
async fn run_bisect(
    app: AppHandle,
    state: State<'_, AppState>,
    modules: Vec<NixModule>,
) -> Result<BisectResult, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_bisect(&app, &state).await);
    }
    let repo = state.repo_path.lock().unwrap().clone();
    bisect::run_bisect(&app, &repo, &modules).await
}

#[tauri::command]
async fn run_switch(
    app: AppHandle,
    state: State<'_, AppState>,
    modules: Vec<NixModule>,
    flake_attr: Option<String>,
    sudo_password: Option<String>,
) -> Result<String, String> {
    let passed = *state.last_dry_build_passed.lock().unwrap();
    if !passed {
        return Err("Switch blocked: run a passing Dry-Build first.".to_string());
    }
    let current_hash = generator::compute_modules_hash(&modules);
    let last_hash = state.last_dry_build_hash.lock().unwrap().clone();
    if !*state.mock_mode.lock().unwrap() && current_hash != last_hash {
        return Err("Switch blocked: modules changed since last Dry-Build.".to_string());
    }

    if *state.mock_mode.lock().unwrap() {
        let _ = app.emit("log-line", "[NixDock] Running mock nixos-rebuild switch...");
        return Ok("Mock system switched successfully!".to_string());
    }
    let repo = state.repo_path.lock().unwrap().clone();
    let attr = flake_attr.or_else(|| {
        let a = state.flake_attr.lock().unwrap().clone();
        if a.is_empty() { None } else { Some(a) }
    });
    nixcli::run_switch(&app, &repo, attr.as_deref(), sudo_password).await
}

#[tauri::command]
async fn run_rollback(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    if *state.mock_mode.lock().unwrap() {
        let _ = app.emit("log-line", "[NixDock] Rolling back to generation 141...");
        return Ok("Rolled back to generation 141 (mock)".to_string());
    }
    nixcli::run_rollback(&app).await
}

#[tauri::command]
async fn format_nix_code(state: State<'_, AppState>, content: String) -> Result<String, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(content);
    }
    nixcli::format_nix(&content).await
}

#[tauri::command]
async fn get_git_info(state: State<'_, AppState>) -> Result<GitInfo, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_git_info());
    }
    let repo = state.repo_path.lock().unwrap().clone();
    nixcli::get_git_info(&repo).await
}

#[tauri::command]
async fn list_generations(state: State<'_, AppState>) -> Result<Vec<Generation>, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_generations());
    }
    nixcli::list_generations().await
}

#[tauri::command]
fn detect_tools(state: State<AppState>) -> DetectedTools {
    if *state.mock_mode.lock().unwrap() {
        return mock::mock_tools();
    }
    nixcli::detect_tools()
}

#[tauri::command]
fn launch_external_tool(
    state: State<AppState>,
    tool: String,
    arg: Option<String>,
) -> Result<(), String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(());
    }
    let repo = state.repo_path.lock().unwrap().clone();
    let mut cmd = std::process::Command::new(&tool);
    if let Some(a) = arg {
        cmd.arg(a);
    }
    if !repo.trim().is_empty() {
        cmd.current_dir(&repo);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch {}: {}", tool, e))?;
    Ok(())
}

#[tauri::command]
async fn search_flakehub(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<FlakeHubResult>, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(vec![FlakeHubResult {
            org: "DeterminateSystems".to_string(),
            repo: "nix-installer".to_string(),
            full_name: "DeterminateSystems/nix-installer".to_string(),
            latest_version: "0.28.0".to_string(),
            description: "Install Nix and Determinate Nix".to_string(),
            url: "https://flakehub.com/f/DeterminateSystems/nix-installer/*.tar.gz".to_string(),
        }]);
    }
    flakehub::search_flakehub(&query).await
}

#[tauri::command]
async fn inspect_flakehub(
    state: State<'_, AppState>,
    org: String,
    repo: String,
) -> Result<String, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(format!("# FlakeHub: {}/{}\n\nMock README preview.", org, repo));
    }
    flakehub::inspect_flakehub(&org, &repo).await
}

#[tauri::command]
fn preview_add_flakehub_input(
    state: State<'_, AppState>,
    org: String,
    repo: String,
    follows_nixpkgs: bool,
) -> Result<FlakeInputPreview, String> {
    let repo_path = state.repo_path.lock().unwrap().clone();
    flakehub::preview_add_flakehub_input(&repo_path, &org, &repo, follows_nixpkgs)
}

#[tauri::command]
fn apply_flake_input(state: State<'_, AppState>, updated_content: String) -> Result<(), String> {
    let repo_path = state.repo_path.lock().unwrap().clone();
    flakehub::apply_flake_input(&repo_path, &updated_content)
}

#[tauri::command]
async fn create_from_template(
    state: State<'_, AppState>,
    request: TemplateRequest,
) -> Result<TemplateResult, String> {
    let repo_path = state.repo_path.lock().unwrap().clone();
    templates::create_from_template(&repo_path, request).await
}

#[tauri::command]
async fn run_flake_check(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok("Mock nix flake check --no-build passed".to_string());
    }
    let repo_path = state.repo_path.lock().unwrap().clone();
    if repo_path.trim().is_empty() {
        return Err("No repository selected.".to_string());
    }
    let _ = app.emit("log-line", format!("[NixDock] Running nix flake check --no-build in {}", repo_path));
    let out = tokio::process::Command::new("nix")
        .args(["flake", "check", "--no-build"])
        .current_dir(&repo_path)
        .output()
        .await
        .map_err(|e| format!("Failed to run nix flake check: {}", e))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !stdout.is_empty() {
        let _ = app.emit("log-line", stdout);
    }
    if !stderr.is_empty() {
        let _ = app.emit("log-line", stderr.clone());
    }
    if out.status.success() {
        Ok("nix flake check --no-build passed".to_string())
    } else {
        Err(if stderr.trim().is_empty() {
            "nix flake check --no-build failed".to_string()
        } else {
            stderr
        })
    }
}

static ACTIVE_RUN_JOB: std::sync::Mutex<Option<cgroup::ActiveJob>> = std::sync::Mutex::new(None);

#[tauri::command]
fn cancel_active_search() {
    search::cancel_active_search();
    options_index::cancel_active_eval();
}

#[tauri::command]
async fn nix_run_temp(
    app: AppHandle,
    state: State<'_, AppState>,
    flake_ref: String,
    args: Vec<String>,
    allow_unfree: bool,
) -> Result<String, String> {
    if *state.mock_mode.lock().unwrap() {
        return Err("nix run is disabled in Mock Mode.".to_string());
    }
    let mut trimmed = flakehub::normalize_flake_ref(&flake_ref);
    if trimmed.is_empty() {
        return Err("Flake reference cannot be empty.".to_string());
    }
    if let Some(attr) = trimmed.strip_prefix("nixpkgs#") {
        let repo = state.repo_path.lock().unwrap().clone();
        let (locked_ref, _, is_locked) = search::resolve_locked_nixpkgs_ref(&repo);
        if is_locked {
            trimmed = format!("{}#{}", locked_ref, attr);
        }
    }
    if !nixcli::which_exists("nix") {
        return Err("'nix' CLI is not available on PATH.".to_string());
    }

    let limits = cgroup::ResourceLimits::build_or_run("run");
    let mut nix_args: Vec<String> = vec!["run".to_string()];
    if allow_unfree {
        nix_args.push("--impure".to_string());
    }
    nix_args.push(trimmed.clone());
    if !args.is_empty() {
        nix_args.push("--".to_string());
        for a in &args {
            if !a.is_empty() {
                nix_args.push(a.clone());
            }
        }
    }
    let nix_arg_refs: Vec<&str> = nix_args.iter().map(|s| s.as_str()).collect();
    let (mut cmd, scope_unit) = cgroup::build_scoped_command("nix", &nix_arg_refs, &limits);
    if allow_unfree {
        cmd.env("NIXPKGS_ALLOW_UNFREE", "1");
    }

    let _ = app.emit(
        "log-line",
        format!(
            "[nix run] Running{} (MemoryHigh={}, MemoryMax={}, CPUQuota={}): nix {}",
            scope_unit
                .as_ref()
                .map(|u| format!(" in cgroup {}", u))
                .unwrap_or_default(),
            limits.memory_high,
            limits.memory_max,
            limits.cpu_quota,
            nix_args.join(" ")
        ),
    );

    cmd.current_dir("/tmp")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn nix run: {}", e))?;

    let pid = child.id();
    let cancelled = cgroup::register_active_job(&ACTIVE_RUN_JOB, scope_unit.clone(), pid);
    if let Some(p) = pid {
        *state.running_pid.lock().unwrap() = Some(p);
    }

    let mut err_buf = String::new();
    if let Some(stdout) = child.stdout.take() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut reader = BufReader::new(stdout).lines();
        let app_clone = app.clone();
        tokio::spawn(async move {
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = app_clone.emit("log-line", line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            err_buf.push_str(&line);
            err_buf.push('\n');
            let _ = app.emit("log-line", line);
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for nix run: {}", e))?;

    *state.running_pid.lock().unwrap() = None;
    cgroup::clear_active_job(&ACTIVE_RUN_JOB, pid);

    #[cfg(unix)]
    let sigkill = {
        use std::os::unix::process::ExitStatusExt;
        status.signal() == Some(9) || status.code() == Some(137)
    };
    #[cfg(not(unix))]
    let sigkill = status.code() == Some(137);

    if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
        let msg = "[nix run] Cancelled by user (cgroup scope stopped).";
        let _ = app.emit("log-line", msg);
        return Err(msg.to_string());
    }

    if status.success() {
        let _ = app.emit("log-line", "[nix run] Process exited cleanly (0).");
        Ok(format!("nix run {} finished", trimmed))
    } else if sigkill {
        let msg = format!(
            "[nix run] Subprocess killed by SIGKILL / MemoryMax={} cgroup limit (exit 137) — desktop protected from OOM.",
            limits.memory_max
        );
        let _ = app.emit("log-line", msg.clone());
        Err(msg)
    } else {
        let raw_msg = err_buf
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("nix run exited with non-zero status")
            .to_string();
        if raw_msg.contains("does not provide attribute") {
            Err(format!(
                "This flake does not expose a runnable default app/package (it may be a NixOS/Home Manager config flake). Raw error: {}",
                raw_msg
            ))
        } else {
            Err(raw_msg)
        }
    }
}

#[tauri::command]
fn stop_nix_run(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    cgroup::cancel_active_job(&ACTIVE_RUN_JOB);
    nixcli::cancel_active_build();
    let pid_opt = state.running_pid.lock().unwrap().take();
    if let Some(pid) = pid_opt {
        cgroup::stop_scope_and_pid(None, Some(pid));
        let _ = app.emit("log-line", format!("[nix] Stopped active cgroup scope & process {}", pid));
        Ok(())
    } else {
        let _ = app.emit("log-line", "[nix] Stopped active cgroup scope.");
        Ok(())
    }
}

#[tauri::command]
async fn discover_flakes(
    state: State<'_, AppState>,
    roots: Vec<String>,
    max_depth: Option<usize>,
    exclude_dirs: Option<Vec<String>>,
) -> Result<DiscoverFlakesResult, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(DiscoverFlakesResult {
            flakes: Vec::new(),
            errors: Vec::new(),
            cancelled: false,
        });
    }
    state.scan_cancel.store(false, Ordering::Relaxed);
    let cancel_flag = state.scan_cancel.clone();
    let depth = max_depth.unwrap_or(4);
    let excludes = exclude_dirs.unwrap_or_default();

    tokio::task::spawn_blocking(move || {
        scanner::discover_flakes_sync(roots, depth, excludes, &cancel_flag)
    })
    .await
    .map_err(|e| format!("Discovery task failed: {}", e))
}

#[tauri::command]
fn cancel_discover_flakes(state: State<AppState>) {
    state.scan_cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn auto_scan_nix(
    state: State<'_, AppState>,
    extra_roots: Option<Vec<String>>,
) -> Result<Vec<NixModule>, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(mock::mock_scan_modules(&state));
    }
    state.scan_cancel.store(false, Ordering::Relaxed);
    let cancel_flag = state.scan_cancel.clone();
    let extras = extra_roots.unwrap_or_default();

    tokio::task::spawn_blocking(move || scanner::auto_scan_default_roots(extras, &cancel_flag))
        .await
        .map_err(|e| format!("Auto-scan task failed: {}", e))
}

#[tauri::command]
async fn update_flake_lock(app: AppHandle, dir_path: String) -> Result<String, String> {
    let _ = app.emit("log-line", format!("[NixDock] Running nix flake update in {}", dir_path));
    let out = tokio::process::Command::new("nix")
        .arg("flake")
        .arg("update")
        .current_dir(&dir_path)
        .output()
        .await
        .map_err(|e| format!("Failed to run nix flake update: {}", e))?;

    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !stderr.is_empty() {
        let _ = app.emit("log-line", stderr.clone());
    }
    if out.status.success() {
        Ok("flake.lock updated".to_string())
    } else {
        Err(if stderr.trim().is_empty() {
            "nix flake update failed".to_string()
        } else {
            stderr
        })
    }
}

#[tauri::command]
async fn inspect_flake_capabilities(
    state: State<'_, AppState>,
    flake_ref: String,
) -> Result<models::FlakeCapability, String> {
    if *state.mock_mode.lock().unwrap() {
        return Ok(models::FlakeCapability {
            flake_ref,
            runnable: true,
            has_devshell: false,
            has_nixos_module: false,
            has_hm_module: false,
            is_config_only: false,
            label: "Runnable App".to_string(),
        });
    }
    flakehub::inspect_flake_capabilities(&flake_ref).await
}

#[tauri::command]
fn stage_install_module(
    target_dir: String,
    module_path: String,
    scope: Scope,
) -> Result<models::InstallModuleResult, String> {
    generator::stage_install_module(&target_dir, &module_path, scope)
}

#[tauri::command]
fn open_devshell(dir_path: String) -> Result<(), String> {
    let terms = [
        "qterminal",
        "x-terminal-emulator",
        "kitty",
        "alacritty",
        "wezterm",
        "foot",
        "konsole",
        "gnome-terminal",
        "xterm",
    ];
    for term in terms {
        if nixcli::which_exists(term) {
            let mut cmd = std::process::Command::new(term);
            cmd.env_remove("LD_LIBRARY_PATH")
                .env_remove("LIBRARY_PATH")
                .current_dir(&dir_path);
            if term == "gnome-terminal" {
                cmd.args(["--", "nix", "develop"]);
            } else {
                cmd.args(["-e", "nix", "develop"]);
            }
            cmd.spawn()
                .map_err(|e| format!("Failed to launch {}: {}", term, e))?;
            return Ok(());
        }
    }
    Err("No terminal emulator found on PATH to open nix develop.".to_string())
}

#[tauri::command]
fn open_in_file_manager(path: String) -> Result<(), String> {
    let expanded = generator::expand_tilde(path.trim());
    let target = expanded.to_string_lossy().to_string();
    let openers: &[(&str, &[&str])] = &[
        ("xdg-open", &[]),
        ("gio", &["open"]),
        ("pcmanfm-qt", &[]),
        ("thunar", &[]),
        ("pcmanfm", &[]),
        ("dolphin", &[]),
        ("nautilus", &[]),
        ("nemo", &[]),
    ];
    for (bin, prefix_args) in openers {
        if nixcli::which_exists(bin) {
            let mut cmd = std::process::Command::new(bin);
            cmd.args(*prefix_args)
                .arg(&target)
                .env_remove("LD_LIBRARY_PATH")
                .env_remove("LIBRARY_PATH")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            cmd.spawn()
                .map_err(|e| format!("Failed to open {}: {}", bin, e))?;
            return Ok(());
        }
    }
    Err("No file manager or xdg-open found on PATH.".to_string())
}

#[tauri::command]
async fn run_shell_command(
    state: State<'_, AppState>,
    command: String,
    cwd: Option<String>,
) -> Result<String, String> {
    let dir = cwd.unwrap_or_else(|| state.repo_path.lock().unwrap().clone());
    let expanded = if dir.trim().is_empty() {
        std::path::PathBuf::from("/tmp")
    } else {
        generator::expand_tilde(dir.trim())
    };

    let out = tokio::process::Command::new("bash")
        .args(["-c", &command])
        .current_dir(&expanded)
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .output()
        .await
        .map_err(|e| format!("Failed to run shell command: {}", e))?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut combined = String::new();
    if !stdout.is_empty() {
        combined.push_str(&stdout);
    }
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    Ok(combined)
}

#[tauri::command]
async fn run_workspace_migration(
    source_dirs: Option<Vec<String>>,
    target_workspace: String,
) -> Result<models::MigrationManifest, String> {
    let dirs = source_dirs.unwrap_or_default();
    tokio::task::spawn_blocking(move || migrate::migrate_flakes_to_workspace(dirs, target_workspace))
        .await
        .map_err(|e| format!("Migration task failed: {}", e))?
}

#[tauri::command]
async fn switch_to_migrated_workspace(
    state: State<'_, AppState>,
    workspace_dir: String,
) -> Result<RepoStatus, String> {
    *state.repo_path.lock().unwrap() = workspace_dir.clone();
    *state.last_dry_build_passed.lock().unwrap() = false;
    nixcli::get_repo_status(&workspace_dir).await
}

#[tauri::command]
fn list_launch_profiles() -> Vec<models::LaunchProfile> {
    launcher::list_launch_profiles(&launcher::default_state_dir())
}

#[tauri::command]
fn save_launch_profile(profile: models::LaunchProfile) -> Result<models::LaunchProfile, String> {
    launcher::save_launch_profile(&launcher::default_state_dir(), profile)
}

#[tauri::command]
fn delete_launch_profile(id: String) -> Result<(), String> {
    launcher::delete_launch_profile(&launcher::default_state_dir(), &id)
}

#[tauri::command]
async fn run_launch_profile(id: String) -> Result<models::LaunchProfile, String> {
    tokio::task::spawn_blocking(move || {
        launcher::run_launch_profile(&launcher::default_state_dir(), &id).map(|(p, _)| p)
    })
    .await
    .map_err(|e| format!("Run profile task failed: {}", e))?
}

#[tauri::command]
fn clear_profile_cache(id: String) -> Result<models::LaunchProfile, String> {
    launcher::clear_profile_cache(&launcher::default_state_dir(), &id)
}

#[tauri::command]
fn export_desktop_shortcut(id: String, terminal: bool) -> Result<models::LaunchProfile, String> {
    launcher::export_desktop_shortcut(
        &launcher::default_state_dir(),
        &launcher::default_applications_dir(),
        &id,
        terminal,
    )
}

#[tauri::command]
fn remove_desktop_shortcut(id: String) -> Result<models::LaunchProfile, String> {
    launcher::remove_desktop_shortcut(&launcher::default_state_dir(), &id)
}

#[tauri::command]
fn preview_batch_install(
    state: State<AppState>,
    items: Vec<models::UnifiedSearchItem>,
    default_scope: Scope,
    layout_mode: batch::BatchLayoutMode,
    active_module_path: Option<String>,
) -> Result<batch::BatchPreview, String> {
    let repo = state.repo_path.lock().unwrap().clone();
    batch::preview_batch_install(
        &repo,
        &items,
        default_scope,
        layout_mode,
        active_module_path.as_deref(),
    )
}

#[tauri::command]
fn apply_batch_install(
    state: State<AppState>,
    preview: batch::BatchPreview,
) -> Result<usize, String> {
    let repo = state.repo_path.lock().unwrap().clone();
    batch::apply_batch_install(&repo, &preview)
}

#[tauri::command]
fn rollback_last_batch() -> Result<String, String> {
    batch::rollback_last_batch()
}

#[tauri::command]
fn preview_experimental_merge(
    sources: Vec<String>,
    target_path: String,
) -> Result<batch::BatchPreview, String> {
    use experimental::ModuleRefactorEngine;
    experimental::ExperimentalStubEngine.merge_modules(&sources, &target_path)
}

#[tauri::command]
fn preview_experimental_atomize(
    source_path: String,
    out_dir: String,
) -> Result<batch::BatchPreview, String> {
    use experimental::ModuleRefactorEngine;
    experimental::ExperimentalStubEngine.atomize_module(&source_path, &out_dir)
}

#[tauri::command]
fn read_nix_data_config() -> Option<serde_json::Value> {
    let home = std::env::var("HOME").unwrap_or_default();
    for p in [
        format!("{}/.config/nix-data/config.json", home),
        "/etc/nix-data/config.json".to_string(),
    ] {
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(v) = serde_json::from_str(&raw) {
                return Some(v);
            }
        }
    }
    None
}

#[tauri::command]
async fn update_single_flake_input(
    app: AppHandle,
    dir_path: String,
    input_name: String,
) -> Result<String, String> {
    let _ = app.emit(
        "log-line",
        format!("[NixDock] Updating flake input '{}' in {}", input_name, dir_path),
    );
    let out = tokio::process::Command::new("nix")
        .args(["flake", "update", &input_name])
        .current_dir(&dir_path)
        .output()
        .await
        .map_err(|e| format!("Failed to update input {}: {}", input_name, e))?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !stderr.is_empty() {
        let _ = app.emit("log-line", stderr.clone());
    }
    if out.status.success() {
        Ok(format!("Updated input '{}'", input_name))
    } else {
        Err(if stderr.trim().is_empty() {
            format!("Failed to update input '{}'", input_name)
        } else {
            stderr
        })
    }
}

#[tauri::command]
fn list_profile_packages() -> Vec<String> {
    store_audit::list_profile_packages()
}

#[tauri::command]
fn get_app_logs() -> Vec<logger::AppLogEntry> {
    logger::get_logs()
}

#[tauri::command]
fn check_generated_imports_wired(state: State<AppState>) -> bool {
    let repo = state.repo_path.lock().unwrap().clone();
    generator::is_generated_imports_wired(&repo)
}

#[tauri::command]
fn preview_compiler_env(
    state: State<AppState>,
    request: compiler_env::CompilerEnvRequest,
) -> Result<batch::BatchPreview, String> {
    let repo = state.repo_path.lock().unwrap().clone();
    compiler_env::preview_compiler_env(&repo, &request)
}

#[tauri::command]
async fn verify_compiler_env(
    state: State<'_, AppState>,
    file_path: String,
    enable_flamegraph: bool,
) -> Result<compiler_env::CompilerEnvVerification, String> {
    let repo = state.repo_path.lock().unwrap().clone();
    let dir = if repo.trim().is_empty() {
        None
    } else {
        Some(repo.as_str())
    };
    compiler_env::verify_compiler_env(&file_path, dir, enable_flamegraph).await
}

#[tauri::command]
fn build_workflow_graph(
    state: State<AppState>,
    modules: Vec<NixModule>,
    repo_rev: String,
    dirty: bool,
    dry_build_passed: bool,
) -> workflow::WorkflowGraph {
    let repo = state.repo_path.lock().unwrap().clone();
    let host = state.flake_attr.lock().unwrap().clone();
    workflow::build_workflow_graph(&repo, &host, &modules, &repo_rev, dirty, dry_build_passed)
}

#[tauri::command]
fn load_workflow_layout(repo_path: String) -> Option<workflow::cache::WorkflowLayoutState> {
    let path = workflow::cache::default_layout_path(&repo_path);
    workflow::cache::load_layout_file(&path)
}

#[tauri::command]
fn save_workflow_layout(
    layout: workflow::cache::WorkflowLayoutState,
) -> Result<(), String> {
    let path = workflow::cache::default_layout_path(&layout.repo_path);
    workflow::cache::save_layout_file(&path, &layout)
}

#[tauri::command]
fn list_workflow_opcodes() -> Vec<workflow::sequencer::OpcodeSpec> {
    workflow::sequencer::known_opcodes()
}

#[tauri::command]
fn dispatch_workflow_opcode(
    state: State<AppState>,
    opcode: String,
    sync_state: workflow::SyncState,
) -> workflow::sequencer::OpcodeDispatchResult {
    let repo = state.repo_path.lock().unwrap().clone();
    let host = state.flake_attr.lock().unwrap().clone();
    workflow::sequencer::dispatch_opcode(&opcode, &repo, &host, sync_state)
}

#[tauri::command]
fn preview_workflow_patch(
    request: workflow::patch::WorkflowPatchRequest,
) -> workflow::patch::WorkflowPatchPreview {
    workflow::patch::preview_patch(&request)
}

#[tauri::command]
async fn list_dead_store_candidates() -> Result<Vec<store_bridge::DeadStoreItem>, String> {
    tokio::task::spawn_blocking(store_bridge::scan_dead_store_candidates)
        .await
        .map_err(|e| format!("GC scan task failed: {e}"))?
}

#[tauri::command]
fn rescue_dead_store_item(
    store_path: String,
    app_name: String,
    enabled: bool,
) -> Result<store_bridge::GeneratedAppModule, String> {
    store_bridge::pin_gc_root(&store_path, &app_name)?;
    let content = store_bridge::render_garbage_app_module(&app_name, &store_path, enabled);
    store_bridge::write_app_module(&app_name, &content, "garbage", enabled)
}

#[tauri::command]
fn generate_flake_app_module(
    app_name: String,
    flake_ref: String,
    locked_rev: Option<String>,
    enabled: bool,
) -> Result<store_bridge::GeneratedAppModule, String> {
    let content = store_bridge::render_flake_app_module(
        &app_name,
        &flake_ref,
        locked_rev.as_deref(),
        enabled,
    );
    store_bridge::write_app_module(&app_name, &content, "flake", enabled)
}

#[tauri::command]
fn list_avalaunch_gcroots() -> Vec<String> {
    store_bridge::list_gc_roots()
}

#[tauri::command]
fn remove_avalaunch_gcroot(app_name: String) -> Result<(), String> {
    store_bridge::remove_gc_root(&app_name)
}

#[tauri::command]
fn get_local_limits() -> serde_json::Value {
    let path = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".config/avalaunch/limits.json");
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            return v;
        }
    }
    serde_json::json!({
        "memory_high": "4G",
        "memory_max": "6G",
        "cpu_quota": "200%"
    })
}

#[tauri::command]
fn save_local_limits(
    memory_high: String,
    memory_max: String,
    cpu_quota: String,
) -> Result<(), String> {
    let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".config/avalaunch");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    let json = serde_json::json!({
        "memory_high": memory_high.trim(),
        "memory_max": memory_max.trim(),
        "cpu_quota": cpu_quota.trim()
    });
    std::fs::write(
        dir.join("limits.json"),
        serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Failed to write limits.json: {e}"))
}

#[tauri::command]
fn clear_avalaunch_cache() -> Result<usize, String> {
    let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".cache/avalaunch");
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

#[derive(serde::Serialize)]
struct InstalledApp {
    name: String,
    exec: String,
    desktop_file: String,
}

#[tauri::command]
fn list_installed_desktop_apps() -> Vec<InstalledApp> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        "/run/current-system/sw/share/applications".to_string(),
        format!("{home}/.nix-profile/share/applications"),
        format!("{home}/.local/share/applications"),
    ];
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for d in dirs {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&p) else { continue };
            let mut name = None;
            let mut exec = None;
            let mut no_display = false;
            for line in raw.lines() {
                let t = line.trim();
                if t.starts_with('[') && t != "[Desktop Entry]" {
                    break;
                }
                if let Some(v) = t.strip_prefix("Name=") {
                    if name.is_none() {
                        name = Some(v.trim().to_string());
                    }
                } else if let Some(v) = t.strip_prefix("Exec=") {
                    if exec.is_none() {
                        let cleaned = v
                            .split_whitespace()
                            .filter(|a| !a.starts_with('%'))
                            .collect::<Vec<_>>()
                            .join(" ");
                        exec = Some(cleaned);
                    }
                } else if t == "NoDisplay=true" || t == "Hidden=true" {
                    no_display = true;
                }
            }
            if no_display {
                continue;
            }
            if let (Some(n), Some(e)) = (name, exec) {
                if !n.is_empty() && !e.is_empty() && seen.insert(n.to_lowercase()) {
                    apps.push(InstalledApp {
                        name: n,
                        exec: e,
                        desktop_file: p.to_string_lossy().to_string(),
                    });
                }
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

#[tauri::command]
fn launch_desktop_app(exec_cmd: String) -> Result<(), String> {
    let parts: Vec<&str> = exec_cmd.split_whitespace().collect();
    let Some((prog, args)) = parts.split_first() else {
        return Err("Empty Exec command".to_string());
    };
    std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch '{prog}': {e}"))?;
    Ok(())
}

#[tauri::command]
fn run_store_path(store_path: String) -> Result<String, String> {
    let expanded = if let Some(rest) = store_path.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{home}/{rest}")
    } else {
        store_path
    };
    let bin_dir = std::path::Path::new(&expanded).join("bin");
    let entries = std::fs::read_dir(&bin_dir)
        .map_err(|_| format!("No bin/ directory in {expanded}"))?;
    let mut bins: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() || p.is_symlink())
        .collect();
    bins.sort();
    let Some(exe) = bins.first() else {
        return Err(format!("No executables found in {}", bin_dir.display()));
    };
    let name = exe
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("app")
        .to_string();
    std::process::Command::new(exe)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))?;
    Ok(name)
}

#[tauri::command]
fn clear_app_logs() -> Result<(), String> {
    logger::clear_logs()
}

#[tauri::command]
fn log_app_event(app: AppHandle, level: String, source: String, message: String) {
    logger::record(Some(&app), &level, &source, message);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            get_mock_mode,
            set_mock_mode,
            open_repo,
            get_repo_status,
            scan_modules,
            read_file,
            write_file,
            generate_imports,
            add_package_module,
            search_packages,
            run_dry_build,
            run_bisect,
            run_switch,
            run_rollback,
            format_nix_code,
            get_git_info,
            list_generations,
            detect_tools,
            launch_external_tool,
            search_flakehub,
            inspect_flakehub,
            preview_add_flakehub_input,
            apply_flake_input,
            create_from_template,
            run_flake_check,
            nix_run_temp,
            stop_nix_run,
            discover_flakes,
            cancel_discover_flakes,
            auto_scan_nix,
            update_flake_lock,
            open_devshell,
            open_in_file_manager,
            run_shell_command,
            inspect_flake_capabilities,
            stage_install_module,
            run_workspace_migration,
            switch_to_migrated_workspace,
            list_launch_profiles,
            save_launch_profile,
            delete_launch_profile,
            run_launch_profile,
            clear_profile_cache,
            export_desktop_shortcut,
            remove_desktop_shortcut,
            set_flake_attr,
            list_flake_hosts,
            unified_search,
            cancel_active_search,
            refresh_options_index,
            insert_option_snippet,
            preview_batch_install,
            apply_batch_install,
            rollback_last_batch,
            preview_experimental_merge,
            preview_experimental_atomize,
            read_nix_data_config,
            update_single_flake_input,
            list_profile_packages,
            get_app_logs,
            clear_app_logs,
            log_app_event,
            check_generated_imports_wired,
            preview_compiler_env,
            verify_compiler_env,
            build_workflow_graph,
            load_workflow_layout,
            save_workflow_layout,
            list_workflow_opcodes,
            dispatch_workflow_opcode,
            preview_workflow_patch,
            list_dead_store_candidates,
            rescue_dead_store_item,
            generate_flake_app_module,
            list_avalaunch_gcroots,
            remove_avalaunch_gcroot,
            get_local_limits,
            save_local_limits,
            clear_avalaunch_cache,
            list_installed_desktop_apps,
            launch_desktop_app,
            run_store_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::Instant;

    #[test]
    fn detached_opener_returns_immediately() {
        let start = Instant::now();
        let child = Command::new("sleep")
            .arg("5")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("sleep should spawn");
        drop(child);
        assert!(
            start.elapsed().as_millis() < 500,
            "spawn must return in < 500ms"
        );
    }
}
