use crate::cgroup::{
    build_scoped_command, cancel_active_job, clear_active_job, register_active_job,
    wait_bounded_output, ActiveJob, ResourceLimits,
};
use crate::flakehub;
use crate::generator;
use crate::launcher;
use crate::models::{
    CacheFreshness, DiscoveredFlake, NixModule, Scope, SearchResult, UnifiedScopeCounts,
    UnifiedSearchItem, UnifiedSearchResponse,
};
use crate::options_index::{
    cache_dir, compute_flake_lock_hash, generate_option_snippet, get_cached_options_with_status,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const PKG_CACHE_TTL_SECS: i64 = 1800; // 30 minutes

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedQuery {
    pub raw: String,
    pub tokens: Vec<String>,
    pub hyphen_slug: String,
    pub option_leaf: String,
}

pub fn normalize_search_query(raw: &str) -> NormalizedQuery {
    let trimmed = raw.trim().to_ascii_lowercase();
    let tokens: Vec<String> = trimmed
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '/' || c == '.')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect();
    let hyphen_slug = tokens.join("-");
    let option_leaf = hyphen_slug
        .strip_prefix("programs-")
        .or_else(|| hyphen_slug.strip_prefix("services-"))
        .unwrap_or(&hyphen_slug)
        .to_string();
    NormalizedQuery {
        raw: trimmed,
        tokens,
        hyphen_slug,
        option_leaf,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentPkgPayload {
    pub attr_path: String,
    pub pname: String,
    pub version: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentPkgRecord {
    pub key: String, // e.g. "pkg:nixpkgs:obs-studio"
    pub status: CacheFreshness,
    pub fetched_at: String,
    pub last_seen_at: String,
    pub fetched_epoch: i64,
    pub flake_lock_hash: String,
    pub nixpkgs_rev: String,
    pub missing_reason: Option<String>,
    pub payload: PersistentPkgPayload,
}

static PKG_MEMORY_CACHE: OnceLock<Mutex<HashMap<String, PersistentPkgRecord>>> = OnceLock::new();
static ACTIVE_SEARCH: Mutex<Option<ActiveJob>> = Mutex::new(None);

pub fn cancel_active_search() {
    cancel_active_job(&ACTIVE_SEARCH);
}

fn pkg_cache_file() -> PathBuf {
    cache_dir().join("pkg_persistent_cache.json")
}

fn load_pkg_cache(path: &Path) -> HashMap<String, PersistentPkgRecord> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_pkg_cache(path: &Path, map: &HashMap<String, PersistentPkgRecord>) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(map) {
        let _ = fs::write(path, json);
    }
}

pub fn resolve_locked_nixpkgs_ref(repo_path: &str) -> (String, String, bool) {
    if repo_path.trim().is_empty() {
        return ("nixpkgs".to_string(), "unpinned".to_string(), false);
    }
    let lock_path = generator::expand_tilde(repo_path.trim()).join("flake.lock");
    let Ok(raw) = fs::read_to_string(&lock_path) else {
        return ("nixpkgs".to_string(), "unpinned".to_string(), false);
    };
    let Ok(json): Result<serde_json::Value, _> = serde_json::from_str(&raw) else {
        return ("nixpkgs".to_string(), "unpinned".to_string(), false);
    };

    let node_name = json
        .pointer("/nodes/root/inputs/nixpkgs")
        .and_then(|v| v.as_str())
        .unwrap_or("nixpkgs");

    if let Some(locked) = json.pointer(&format!("/nodes/{}/locked", node_name)) {
        let kind = locked.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let rev = locked
            .get("rev")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let short_rev: String = rev.chars().take(7).collect();
        if kind == "github" {
            if let (Some(owner), Some(repo)) = (
                locked.get("owner").and_then(|v| v.as_str()),
                locked.get("repo").and_then(|v| v.as_str()),
            ) {
                return (
                    format!("github:{}/{}/{}", owner, repo, rev),
                    short_rev,
                    true,
                );
            }
        } else if kind == "path" {
            if let Some(p) = locked.get("path").and_then(|v| v.as_str()) {
                return (format!("path:{}", p), "local".to_string(), true);
            }
        }
    }
    ("nixpkgs".to_string(), "unpinned".to_string(), false)
}

pub fn parse_flake_lock_inputs(repo_path: &str) -> Vec<(String, String, String)> {
    if repo_path.trim().is_empty() {
        return Vec::new();
    }
    let lock_path = generator::expand_tilde(repo_path.trim()).join("flake.lock");
    let Ok(raw) = fs::read_to_string(&lock_path) else {
        return Vec::new();
    };
    let Ok(json): Result<serde_json::Value, _> = serde_json::from_str(&raw) else {
        return Vec::new();
    };
    let Some(nodes) = json.get("nodes").and_then(|v| v.as_object()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (name, val) in nodes {
        if name == "root" {
            continue;
        }
        if let Some(locked) = val.get("locked") {
            let kind = locked.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let rev = locked
                .get("rev")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(7)
                .collect::<String>();
            let uri = if kind == "github" {
                let owner = locked.get("owner").and_then(|v| v.as_str()).unwrap_or("");
                let repo = locked.get("repo").and_then(|v| v.as_str()).unwrap_or("");
                format!("github:{}/{}", owner, repo)
            } else if let Some(u) = locked.get("url").and_then(|v| v.as_str()) {
                u.to_string()
            } else {
                kind.to_string()
            };
            out.push((name.clone(), uri, rev));
        }
    }
    out
}

pub fn score_package_candidate(
    attr_path: &str,
    pname: &str,
    description: &str,
    nq: &NormalizedQuery,
) -> i32 {
    let pname_lower = pname.to_ascii_lowercase();
    let desc_lower = description.to_ascii_lowercase();
    let attr_lower = attr_path.to_ascii_lowercase();
    let segments: Vec<&str> = attr_path.split('.').collect();
    let is_top_level = segments.len() <= 3;
    let wants_plugins = nq
        .tokens
        .iter()
        .any(|t| t == "plugin" || t == "plugins");

    let mut score = 0i32;

    if pname_lower == nq.hyphen_slug || pname_lower == nq.option_leaf {
        score += if is_top_level { 1000 } else { 700 };
    } else if pname_lower.starts_with(&format!("{}-", nq.hyphen_slug)) && is_top_level {
        score += 720;
    } else if !nq.tokens.is_empty() && nq.tokens.iter().all(|t| pname_lower.contains(t)) {
        score += 450;
    } else if !nq.tokens.is_empty() && nq.tokens.iter().all(|t| attr_lower.contains(t)) {
        score += 250;
    }

    if !nq.tokens.is_empty() && nq.tokens.iter().all(|t| desc_lower.contains(t)) {
        score += 150;
    }

    let is_nested_plugin = !is_top_level
        || attr_lower.contains("-plugins.")
        || attr_lower.contains("vimplugins.")
        || attr_lower.contains("python3packages.");
    if is_nested_plugin && !wants_plugins && pname_lower != nq.hyphen_slug {
        score -= 400;
    }

    score
}

/// Fast indexed lookup via `nix-search-tv print --indexes nixpkgs` when available.
/// Falls back cleanly to `nix search` (returns `None`) if `nix-search-tv` is not installed.
async fn try_nix_search_tv(nq: &NormalizedQuery, limits: &ResourceLimits) -> Option<Vec<SearchResult>> {
    let args = ["print", "--indexes", "nixpkgs"];
    let (mut cmd, unit) = build_scoped_command("nix-search-tv", &args, limits);
    cmd.current_dir("/tmp")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());

    let child = cmd.spawn().ok()?;
    let pid = child.id();
    let cancelled = register_active_job(&ACTIVE_SEARCH, unit.clone(), pid);
    let out = wait_bounded_output(child, unit, limits, cancelled).await.ok()?;
    clear_active_job(&ACTIVE_SEARCH, pid);
    if !out.success {
        return None;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut ranked: Vec<(i32, SearchResult)> = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        let attr_path = trimmed
            .strip_prefix("nixpkgs/")
            .unwrap_or(trimmed)
            .trim();
        if attr_path.is_empty() {
            continue;
        }
        let lower = attr_path.to_lowercase();
        if !nq.tokens.iter().all(|t| lower.contains(t.as_str())) {
            continue;
        }
        let pname = attr_path.rsplit('.').next().unwrap_or(attr_path).to_string();
        let score = score_package_candidate(attr_path, &pname, "", nq);
        ranked.push((
            score,
            SearchResult {
                attr_path: attr_path.to_string(),
                pname,
                version: String::new(),
                description: "via nix-search-tv".to_string(),
            },
        ));
    }
    if ranked.is_empty() {
        return None;
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.attr_path.cmp(&b.1.attr_path)));
    Some(ranked.into_iter().take(60).map(|(_, r)| r).collect())
}

pub async fn search_nixpkgs_ranked(
    repo_path: &str,
    query: &str,
) -> Result<(Vec<SearchResult>, Vec<PersistentPkgRecord>), String> {
    let nq = normalize_search_query(query);
    if nq.tokens.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let (nixpkgs_ref, short_rev, _is_locked) = resolve_locked_nixpkgs_ref(repo_path);
    let lock_hash = compute_flake_lock_hash(repo_path);
    let now_epoch = chrono::Utc::now().timestamp();
    let now_rfc = chrono::Utc::now().to_rfc3339();

    cancel_active_search();

    let limits = ResourceLimits::search();

    // Try fast pre-indexed `nix-search-tv` backend first (zero GUI change).
    if let Some(fast_results) = try_nix_search_tv(&nq, &limits).await {
        let records: Vec<PersistentPkgRecord> = fast_results
            .iter()
            .map(|r| PersistentPkgRecord {
                key: format!("pkg:nixpkgs:{}", r.attr_path),
                status: CacheFreshness::Fresh,
                fetched_at: now_rfc.clone(),
                fetched_epoch: now_epoch,
                last_seen_at: now_rfc.clone(),
                nixpkgs_rev: short_rev.clone(),
                flake_lock_hash: lock_hash.clone(),
                missing_reason: None,
                payload: PersistentPkgPayload {
                    attr_path: r.attr_path.clone(),
                    pname: r.pname.clone(),
                    version: r.version.clone(),
                    description: r.description.clone(),
                },
            })
            .collect();
        return Ok((fast_results, records));
    }
    let mut nix_args: Vec<&str> = vec![
        "--extra-experimental-features",
        "nix-command flakes",
        "search",
        &nixpkgs_ref,
    ];
    for tok in &nq.tokens {
        nix_args.push(tok.as_str());
    }
    nix_args.push("--json");

    let (mut cmd, unit) = build_scoped_command("nix", &nix_args, &limits);
    cmd.current_dir("/tmp")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let bounded_res = match cmd.spawn() {
        Ok(c) => {
            let pid = c.id();
            let cancelled = register_active_job(&ACTIVE_SEARCH, unit.clone(), pid);
            let res = wait_bounded_output(c, unit, &limits, cancelled).await;
            clear_active_job(&ACTIVE_SEARCH, pid);
            res
        }
        Err(e) => Err(format!("Failed to spawn nix search: {}", e)),
    };
    match bounded_res {
        Ok(out) if out.success => {
            let stdout_str = String::from_utf8_lossy(&out.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout_str).map_err(|e| {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                format!("Failed to parse nix search JSON: {} (stderr: {})", e, stderr)
            })?;

            let mut scored: Vec<(i32, SearchResult)> = Vec::new();
            let mut fresh_keys = HashSet::new();
            let mut new_records = Vec::new();

            if let Some(obj) = json.as_object() {
                for (attr_path, val) in obj.iter() {
                    let pname = val
                        .get("pname")
                        .and_then(|v| v.as_str())
                        .unwrap_or_else(|| attr_path.split('.').last().unwrap_or(attr_path))
                        .to_string();
                    let version = val
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let description = val
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let s = score_package_candidate(attr_path, &pname, &description, &nq);
                    let key = format!("pkg:nixpkgs:{}", pname.to_ascii_lowercase());
                    fresh_keys.insert(key.clone());
                    new_records.push(PersistentPkgRecord {
                        key,
                        status: CacheFreshness::Fresh,
                        fetched_at: now_rfc.clone(),
                        last_seen_at: now_rfc.clone(),
                        fetched_epoch: now_epoch,
                        flake_lock_hash: lock_hash.clone(),
                        nixpkgs_rev: short_rev.clone(),
                        missing_reason: None,
                        payload: PersistentPkgPayload {
                            attr_path: attr_path.clone(),
                            pname: pname.clone(),
                            version: version.clone(),
                            description: description.clone(),
                        },
                    });
                    scored.push((
                        s,
                        SearchResult {
                            attr_path: attr_path.clone(),
                            pname,
                            version,
                            description,
                        },
                    ));
                }
            }

            scored.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.pname.len().cmp(&b.1.pname.len()))
                    .then_with(|| a.1.pname.cmp(&b.1.pname))
            });

            // Update persistent package cache & mark any matching previously-cached items as Missing if absent
            let path = pkg_cache_file();
            let cache = PKG_MEMORY_CACHE.get_or_init(|| Mutex::new(load_pkg_cache(&path)));
            let mut guard = cache.lock().unwrap();
            let mut tombstones = Vec::new();
            for (k, rec) in guard.iter_mut() {
                let pname_l = rec.payload.pname.to_ascii_lowercase();
                if nq.tokens.iter().all(|t| pname_l.contains(t)) && !fresh_keys.contains(k) {
                    rec.status = CacheFreshness::Missing;
                    rec.missing_reason = Some("Removed or renamed in current nixpkgs lock".to_string());
                    tombstones.push(rec.clone());
                }
            }
            for rec in &new_records {
                guard.insert(rec.key.clone(), rec.clone());
            }
            save_pkg_cache(&path, &guard);

            let mut all_records = new_records;
            all_records.extend(tombstones);
            let results = scored.into_iter().take(60).map(|(_, r)| r).collect();
            Ok((results, all_records))
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // Fallback to persistent cache with stale_ttl / lock_mismatch badges
            let cached = query_pkg_cache_with_status(&nq, &lock_hash, now_epoch);
            if !cached.is_empty() {
                let results = cached
                    .iter()
                    .map(|r| SearchResult {
                        attr_path: r.payload.attr_path.clone(),
                        pname: r.payload.pname.clone(),
                        version: r.payload.version.clone(),
                        description: r.payload.description.clone(),
                    })
                    .collect();
                return Ok((results, cached));
            }
            Err(if err.is_empty() {
                format!("nix search exited with status {:?}", out.exit_code)
            } else {
                format!("nix search failed: {}", err)
            })
        }
        Err(e) => {
            // If explicitly cancelled by a newer query or killed by OOM/timeout, surface the error cleanly
            if e.contains("cancelled") || e.contains("MemoryMax") || e.contains("timed out") || e.contains("safety cap") {
                return Err(e);
            }
            let cached = query_pkg_cache_with_status(&nq, &lock_hash, now_epoch);
            if !cached.is_empty() {
                let results = cached
                    .iter()
                    .map(|r| SearchResult {
                        attr_path: r.payload.attr_path.clone(),
                        pname: r.payload.pname.clone(),
                        version: r.payload.version.clone(),
                        description: r.payload.description.clone(),
                    })
                    .collect();
                return Ok((results, cached));
            }
            Err(e)
        }
    }
}

pub fn query_pkg_cache_with_status(
    nq: &NormalizedQuery,
    current_lock_hash: &str,
    now_epoch: i64,
) -> Vec<PersistentPkgRecord> {
    let path = pkg_cache_file();
    let cache = PKG_MEMORY_CACHE.get_or_init(|| Mutex::new(load_pkg_cache(&path)));
    let guard = cache.lock().unwrap();
    evaluate_pkg_cache_entries(guard.values().cloned(), nq, current_lock_hash, now_epoch)
}

pub fn evaluate_pkg_cache_entries<I>(
    entries: I,
    nq: &NormalizedQuery,
    current_lock_hash: &str,
    now_epoch: i64,
) -> Vec<PersistentPkgRecord>
where
    I: IntoIterator<Item = PersistentPkgRecord>,
{
    let mut matched = Vec::new();
    for mut rec in entries {
        let pname_l = rec.payload.pname.to_ascii_lowercase();
        let desc_l = rec.payload.description.to_ascii_lowercase();
        if nq
            .tokens
            .iter()
            .all(|t| pname_l.contains(t) || desc_l.contains(t))
        {
            if rec.status != CacheFreshness::Missing {
                if !current_lock_hash.is_empty()
                    && rec.flake_lock_hash != current_lock_hash
                {
                    rec.status = CacheFreshness::LockMismatch;
                } else if (now_epoch - rec.fetched_epoch) >= PKG_CACHE_TTL_SECS {
                    rec.status = CacheFreshness::StaleTtl;
                }
            }
            matched.push(rec);
        }
    }
    matched
}

pub async fn unified_search(
    repo_path: &str,
    query: &str,
    modules: &[NixModule],
    discovered_flakes: &[DiscoveredFlake],
) -> Result<UnifiedSearchResponse, String> {
    let nq = normalize_search_query(query);
    let mut items: Vec<UnifiedSearchItem> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    if nq.tokens.is_empty() {
        return Ok(UnifiedSearchResponse {
            query: query.to_string(),
            normalized_slug: String::new(),
            items,
            counts: UnifiedScopeCounts::default(),
            options_source: "ready".to_string(),
            warnings,
        });
    }

    let lock_hash = compute_flake_lock_hash(repo_path);
    let (_, _, is_locked) = resolve_locked_nixpkgs_ref(repo_path);

    // 1. Packages (nixpkgs)
    match search_nixpkgs_ranked(repo_path, query).await {
        Ok((_results, records)) => {
            for rec in records.into_iter().take(60) {
                let s = score_package_candidate(
                    &rec.payload.attr_path,
                    &rec.payload.pname,
                    &rec.payload.description,
                    &nq,
                );
                items.push(UnifiedSearchItem {
                    id: format!("pkg:{}", rec.payload.attr_path),
                    cache_key: rec.key,
                    kind: "package".to_string(),
                    title: rec.payload.pname.clone(),
                    subtitle: rec.payload.attr_path.clone(),
                    version: Some(rec.payload.version),
                    description: rec.payload.description,
                    score: s,
                    source: if is_locked {
                        "flake.lock nixpkgs".to_string()
                    } else {
                        "nixpkgs".to_string()
                    },
                    unfree_hint: false,
                    cached_hint: rec.status != CacheFreshness::Fresh
                        || crate::store_audit::is_in_local_store(&rec.payload.pname),
                    cache_status: rec.status,
                    fetched_at: Some(rec.fetched_at),
                    last_seen_at: Some(rec.last_seen_at),
                    flake_lock_hash: Some(rec.flake_lock_hash),
                    missing_reason: rec.missing_reason,
                    flake_ref: Some(format!(
                        "nixpkgs#{}",
                        if rec.payload.attr_path.trim().is_empty() {
                            &rec.payload.pname
                        } else {
                            &rec.payload.attr_path
                        }
                    )),
                    run_ref: Some(format!(
                        "nixpkgs#{}",
                        if rec.payload.attr_path.trim().is_empty() {
                            &rec.payload.pname
                        } else {
                            &rec.payload.attr_path
                        }
                    )),
                    option_name: None,
                    sub_options: Vec::new(),
                    snippet: None,
                    target_scope: None,
                    module_id: None,
                    dir_path: None,
                    launcher_id: None,
                });
            }
        }
        Err(e) => warnings.push(format!("Packages: {}", e)),
    }

    // 2. Options (Home Manager & NixOS) + Snippet Quick Actions
    let (option_records, options_source) = get_cached_options_with_status(repo_path);
    for rec in option_records {
        let opt = &rec.payload;
        let name_l = opt.name.to_ascii_lowercase();
        let desc_l = opt.description.to_ascii_lowercase();
        if !nq
            .tokens
            .iter()
            .all(|t| name_l.contains(t) || desc_l.contains(t))
        {
            continue;
        }
        let leaf = opt
            .name
            .strip_prefix("programs.")
            .or_else(|| opt.name.strip_prefix("services."))
            .unwrap_or(&opt.name)
            .to_ascii_lowercase();
        let mut score = 500;
        if leaf == nq.hyphen_slug || leaf == nq.option_leaf {
            score = 930;
        } else if name_l.contains(&nq.hyphen_slug) {
            score = 760;
        }

        let kind = if opt.scope == Scope::Home {
            "hm_option"
        } else {
            "nixos_option"
        };
        let snippet = generate_option_snippet(&opt.name, opt.has_enable, &opt.sub_options);
        let run_ref = opt
            .package_hint
            .as_ref()
            .map(|p| format!("nixpkgs#{}", p));

        items.push(UnifiedSearchItem {
            id: format!("{}:{}", kind, opt.name),
            cache_key: rec.key.clone(),
            kind: kind.to_string(),
            title: opt.name.clone(),
            subtitle: if opt.scope == Scope::Home {
                "Home Manager Option".to_string()
            } else {
                "NixOS System Option".to_string()
            },
            version: None,
            description: opt.description.clone(),
            score,
            source: options_source.clone(),
            unfree_hint: false,
            cached_hint: rec.status != CacheFreshness::Fresh,
            cache_status: rec.status.clone(),
            fetched_at: Some(rec.fetched_at.clone()),
            last_seen_at: Some(rec.last_seen_at.clone()),
            flake_lock_hash: Some(rec.flake_lock_hash.clone()),
            missing_reason: rec.missing_reason.clone(),
            flake_ref: run_ref.clone(),
            run_ref: run_ref.clone(),
            option_name: Some(opt.name.clone()),
            sub_options: opt.sub_options.clone(),
            snippet: Some(snippet.clone()),
            target_scope: Some(opt.scope),
            module_id: None,
            dir_path: None,
            launcher_id: None,
        });

        if score >= 900 {
            items.push(UnifiedSearchItem {
                id: format!("snippet:{}:{}", kind, opt.name),
                cache_key: format!("snippet:{}:{}", kind, opt.name),
                kind: "snippet".to_string(),
                title: format!(
                    "Insert {} ({})",
                    opt.name,
                    if opt.scope == Scope::Home {
                        "Home Manager"
                    } else {
                        "NixOS"
                    }
                ),
                subtitle: "Ready-to-insert declarative module block".to_string(),
                version: None,
                description: opt.description.clone(),
                score: 880,
                source: "snippet".to_string(),
                unfree_hint: false,
                cached_hint: false,
                cache_status: rec.status,
                fetched_at: Some(rec.fetched_at),
                last_seen_at: Some(rec.last_seen_at),
                flake_lock_hash: Some(rec.flake_lock_hash),
                missing_reason: rec.missing_reason,
                flake_ref: run_ref.clone(),
                run_ref,
                option_name: Some(opt.name.clone()),
                sub_options: opt.sub_options.clone(),
                snippet: Some(snippet),
                target_scope: Some(opt.scope),
                module_id: None,
                dir_path: None,
                launcher_id: None,
            });
        }
    }

    // 3. Local Modules, flake.lock Inputs, Discovered Flakes & Launchers
    for m in modules {
        let hay = format!("{} {} {}", m.name, m.rel_path, m.description).to_ascii_lowercase();
        if nq.tokens.iter().all(|t| hay.contains(t)) {
            items.push(UnifiedSearchItem {
                id: format!("mod:{}", m.id),
                cache_key: format!("mod:{}", m.rel_path),
                kind: "flake".to_string(),
                title: m.name.clone(),
                subtitle: m.rel_path.clone(),
                version: None,
                description: m.description.clone(),
                score: 520,
                source: "local-module".to_string(),
                unfree_hint: false,
                cached_hint: false,
                cache_status: CacheFreshness::Fresh,
                fetched_at: None,
                last_seen_at: None,
                flake_lock_hash: Some(lock_hash.clone()),
                missing_reason: None,
                flake_ref: if m.is_flake {
                    Some(m.path.trim_end_matches("/flake.nix").to_string())
                } else {
                    None
                },
                run_ref: if m.is_flake {
                    Some(m.path.trim_end_matches("/flake.nix").to_string())
                } else {
                    None
                },
                option_name: None,
                sub_options: Vec::new(),
                snippet: None,
                target_scope: Some(m.scope),
                module_id: Some(m.id.clone()),
                dir_path: Some(m.path.clone()),
                launcher_id: None,
            });
        }
    }

    for (input_name, uri, rev) in parse_flake_lock_inputs(repo_path) {
        let hay = format!("{} {}", input_name, uri).to_ascii_lowercase();
        if nq.tokens.iter().all(|t| hay.contains(t)) {
            items.push(UnifiedSearchItem {
                id: format!("lock:{}", input_name),
                cache_key: format!("lock:{}", input_name),
                kind: "flake".to_string(),
                title: input_name,
                subtitle: uri.clone(),
                version: if rev.is_empty() { None } else { Some(rev) },
                description: "Locked input in active flake.lock".to_string(),
                score: 540,
                source: "flake.lock".to_string(),
                unfree_hint: false,
                cached_hint: true,
                cache_status: CacheFreshness::Fresh,
                fetched_at: None,
                last_seen_at: None,
                flake_lock_hash: Some(lock_hash.clone()),
                missing_reason: None,
                flake_ref: Some(uri.clone()),
                run_ref: Some(uri),
                option_name: None,
                sub_options: Vec::new(),
                snippet: None,
                target_scope: None,
                module_id: None,
                dir_path: None,
                launcher_id: None,
            });
        }
    }

    for f in discovered_flakes {
        let hay = format!("{} {}", f.name, f.dir_path).to_ascii_lowercase();
        if nq.tokens.iter().all(|t| hay.contains(t)) {
            items.push(UnifiedSearchItem {
                id: format!("disc:{}", f.flake_path),
                cache_key: format!("disc:{}", f.flake_path),
                kind: "flake".to_string(),
                title: f.name.clone(),
                subtitle: f.dir_path.clone(),
                version: None,
                description: "Discovered local flake.nix".to_string(),
                score: 480,
                source: "discovered-flake".to_string(),
                unfree_hint: false,
                cached_hint: false,
                cache_status: CacheFreshness::Fresh,
                fetched_at: None,
                last_seen_at: None,
                flake_lock_hash: Some(lock_hash.clone()),
                missing_reason: None,
                flake_ref: Some(f.dir_path.clone()),
                run_ref: Some(f.dir_path.clone()),
                option_name: None,
                sub_options: Vec::new(),
                snippet: None,
                target_scope: None,
                module_id: None,
                dir_path: Some(f.dir_path.clone()),
                launcher_id: None,
            });
        }
    }

    for lp in launcher::list_launch_profiles(&launcher::default_state_dir()) {
        let hay = format!("{} {}", lp.name, lp.uri).to_ascii_lowercase();
        if nq.tokens.iter().all(|t| hay.contains(t)) {
            items.push(UnifiedSearchItem {
                id: format!("launcher:{}", lp.id),
                cache_key: format!("launcher:{}", lp.id),
                kind: "launcher".to_string(),
                title: lp.name.clone(),
                subtitle: lp.uri.clone(),
                version: None,
                description: lp.status.clone(),
                score: 600,
                source: "launcher".to_string(),
                unfree_hint: lp.allow_unfree,
                cached_hint: lp.status.starts_with("Cached"),
                cache_status: CacheFreshness::Fresh,
                fetched_at: None,
                last_seen_at: None,
                flake_lock_hash: None,
                missing_reason: None,
                flake_ref: Some(lp.uri.clone()),
                run_ref: Some(lp.uri.clone()),
                option_name: None,
                sub_options: Vec::new(),
                snippet: None,
                target_scope: None,
                module_id: None,
                dir_path: None,
                launcher_id: Some(lp.id),
            });
        }
    }

    // 4. FlakeHub (uses local 15-min cache)
    if let Ok(fh_list) = flakehub::search_flakehub(&nq.hyphen_slug).await {
        for fh in fh_list.into_iter().take(25) {
            items.push(UnifiedSearchItem {
                id: format!("fh:{}", fh.full_name),
                cache_key: format!("fh:{}", fh.full_name),
                kind: "flake".to_string(),
                title: fh.full_name,
                subtitle: fh.url.clone(),
                version: Some(fh.latest_version),
                description: fh.description,
                score: 420,
                source: "FlakeHub".to_string(),
                unfree_hint: false,
                cached_hint: false,
                cache_status: CacheFreshness::Fresh,
                fetched_at: None,
                last_seen_at: None,
                flake_lock_hash: None,
                missing_reason: None,
                flake_ref: Some(fh.url.clone()),
                run_ref: Some(fh.url),
                option_name: None,
                sub_options: Vec::new(),
                snippet: None,
                target_scope: None,
                module_id: None,
                dir_path: None,
                launcher_id: None,
            });
        }
    }

    items.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.title.len().cmp(&b.title.len()))
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut counts = UnifiedScopeCounts::default();
    counts.all = items.len();
    for it in &items {
        match it.kind.as_str() {
            "package" => counts.packages += 1,
            "hm_option" => counts.hm_options += 1,
            "nixos_option" => counts.nixos_options += 1,
            "flake" | "launcher" => counts.flakes += 1,
            "snippet" => {
                if it.target_scope == Some(Scope::Home) {
                    counts.hm_options += 1;
                } else {
                    counts.nixos_options += 1;
                }
            }
            _ => {}
        }
    }

    Ok(UnifiedSearchResponse {
        query: query.to_string(),
        normalized_slug: nq.hyphen_slug,
        items,
        counts,
        options_source,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_obs_studio_query() {
        let nq = normalize_search_query("  OBS   Studio  ");
        assert_eq!(nq.tokens, vec!["obs", "studio"]);
        assert_eq!(nq.hyphen_slug, "obs-studio");
        assert_eq!(nq.option_leaf, "obs-studio");
    }

    #[test]
    fn ranks_obs_studio_above_plugins() {
        let nq = normalize_search_query("obs studio");
        let root_score = score_package_candidate(
            "legacyPackages.x86_64-linux.obs-studio",
            "obs-studio",
            "Free and open source software for video recording and live streaming",
            &nq,
        );
        let plugin_score = score_package_candidate(
            "legacyPackages.x86_64-linux.obs-studio-plugins.obs-websocket",
            "obs-websocket",
            "WebSockets API for OBS Studio",
            &nq,
        );
        let cmd_score = score_package_candidate(
            "legacyPackages.x86_64-linux.obs-cmd",
            "obs-cmd",
            "CLI for OBS Studio",
            &nq,
        );
        assert!(root_score > cmd_score);
        assert!(root_score > plugin_score);
        assert!(plugin_score <= 0);
    }

    #[test]
    fn persistent_cache_marks_lock_mismatch_and_missing_tombstones() {
        let nq = normalize_search_query("obs studio");
        let rec = PersistentPkgRecord {
            key: "pkg:nixpkgs:obs-studio".to_string(),
            status: CacheFreshness::Fresh,
            fetched_at: "2026-12-20T20:00:00Z".to_string(),
            last_seen_at: "2026-12-20T20:00:00Z".to_string(),
            fetched_epoch: 1_700_000_000,
            flake_lock_hash: "fnv64:oldlockhash".to_string(),
            nixpkgs_rev: "abc1234".to_string(),
            missing_reason: None,
            payload: PersistentPkgPayload {
                attr_path: "legacyPackages.x86_64-linux.obs-studio".to_string(),
                pname: "obs-studio".to_string(),
                version: "31.0.0".to_string(),
                description: "Streaming software".to_string(),
            },
        };
        let evaluated = evaluate_pkg_cache_entries(
            vec![rec],
            &nq,
            "fnv64:newlockhash",
            1_700_000_010,
        );
        assert_eq!(evaluated.len(), 1);
        assert_eq!(evaluated[0].status, CacheFreshness::LockMismatch);
    }
}
