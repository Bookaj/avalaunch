use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    System,
    Home,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NixModule {
    pub id: String,
    pub path: String,
    pub rel_path: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub scope: Scope,
    pub enabled: bool,
    pub status: String, // "OK" | "Selected" | "Disabled" | "Error (Syntax)" | "Error (Eval)" | "Error (Build)"
    pub last_dry_build: String,
    pub error_line: Option<usize>,
    pub error_message: Option<String>,
    pub size_bytes: u64,
    pub modified_at: String,
    pub kind: String, // "system" | "home" | "project" | "module"
    pub has_flake_lock: bool,
    pub has_git: bool,
    pub is_flake: bool,
    pub writable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NixError {
    pub item: String,
    pub file: String,
    pub phase: String, // "Syntax" | "Eval" | "Build" | "CLI"
    pub message: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub attr_path: String,
    pub pname: String,
    pub version: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlakeHubResult {
    pub org: String,
    pub repo: String,
    pub full_name: String,
    pub latest_version: String,
    pub description: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlakeInputPreview {
    pub input_name: String,
    pub flake_path: String,
    pub original_content: String,
    pub updated_content: String,
    pub diff_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateKind {
    HomeModule,
    SystemModule,
    DevShell,
    StandaloneFlake,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateRequest {
    pub kind: TemplateKind,
    pub name: String,
    pub rel_path: String,
    pub packages: Vec<String>,
    pub category: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateResult {
    pub module: NixModule,
    pub content: String,
    pub syntax_errors: Vec<NixError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredFlake {
    pub flake_path: String,
    pub dir_path: String,
    pub name: String,
    pub has_lock: bool,
    pub modified_at: String,
    pub has_git: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverFlakesResult {
    pub flakes: Vec<DiscoveredFlake>,
    pub errors: Vec<NixError>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlakeCapability {
    pub flake_ref: String,
    pub runnable: bool,
    pub has_devshell: bool,
    pub has_nixos_module: bool,
    pub has_hm_module: bool,
    pub is_config_only: bool,
    pub label: String, // "Runnable App" | "DevShell" | "NixOS/HM Module" | "Config — Not directly runnable"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallModuleResult {
    pub success: bool,
    pub generated_content: String,
    pub errors: Vec<NixError>,
    pub read_only_command: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationSource {
    pub source_dir: String,
    pub flake_path: String,
    pub kind: String, // "system" | "home" | "project"
    pub inputs: Vec<String>,
    pub comments_preserved: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputCollision {
    pub input_name: String,
    pub original_url: String,
    pub colliding_url: String,
    pub source_a: String,
    pub source_b: String,
    pub resolved_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigratedFileMapping {
    pub original_path: String,
    pub migrated_path: String,
    pub kind: String,
    pub comments_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationManifest {
    pub created_at: String,
    pub workspace_dir: String,
    pub sources: Vec<MigrationSource>,
    pub files: Vec<MigratedFileMapping>,
    pub collisions: Vec<InputCollision>,
    pub parse_ok: bool,
    pub flake_check_ok: bool,
    pub summary: String,
    pub diff_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchProfile {
    pub id: String,
    pub name: String,
    pub uri: String,
    pub attr: String,
    pub cwd: String,
    pub args: Vec<String>,
    pub env: std::collections::BTreeMap<String, String>,
    pub allow_unfree: bool,
    pub impure: bool,
    pub status: String, // "Cached / Ready" | "Cold (needs eval/download)" | "Last Run Failed"
    pub last_error: Option<String>,
    pub gc_root_path: Option<String>,
    pub desktop_entry_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffEntry {
    pub name: String,
    pub action: String, // "Added" | "Removed" | "Upgraded" | "Downgraded" | "Changed"
    pub old_version: String,
    pub new_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Generation {
    pub id: u32,
    pub date: String,
    pub nixos_version: String,
    pub kernel: String,
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoStatus {
    pub path: String,
    pub name: String,
    pub branch: String,
    pub lock_status: String,
    pub lock_modified_at: Option<String>,
    pub git_dirty_count: usize,
    pub has_flake: bool,
    pub has_lock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitInfo {
    pub status_porcelain: String,
    pub diff: String,
    pub dirty_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryBuildResult {
    pub success: bool,
    pub module_hash: String,
    pub errors: Vec<NixError>,
    pub diffs: Vec<DiffEntry>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectResult {
    pub culprits: Vec<String>,
    pub errors: Vec<NixError>,
    pub steps_taken: usize,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedTools {
    pub nix_software_center: bool,
    pub nixos_conf_editor: bool,
    pub nix_gui: bool,
    pub vscode: bool,
    pub nh: bool,
    pub nvd: bool,
    pub nom: bool,
    pub nixfmt: bool,
    pub nixpkgs_fmt: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchScope {
    All,
    Packages,
    HmOptions,
    NixosOptions,
    Flakes,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CacheFreshness {
    Fresh,
    StaleTtl,
    LockMismatch,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedSearchItem {
    pub id: String,
    pub cache_key: String,
    pub kind: String, // "package" | "hm_option" | "nixos_option" | "flake" | "snippet" | "launcher"
    pub title: String,
    pub subtitle: String,
    pub version: Option<String>,
    pub description: String,
    pub score: i32,
    pub source: String,
    pub unfree_hint: bool,
    pub cached_hint: bool,
    pub cache_status: CacheFreshness,
    pub fetched_at: Option<String>,
    pub last_seen_at: Option<String>,
    pub flake_lock_hash: Option<String>,
    pub missing_reason: Option<String>,
    pub flake_ref: Option<String>,
    pub run_ref: Option<String>,
    pub option_name: Option<String>,
    pub sub_options: Vec<String>,
    pub snippet: Option<String>,
    pub target_scope: Option<Scope>,
    pub module_id: Option<String>,
    pub dir_path: Option<String>,
    pub launcher_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UnifiedScopeCounts {
    pub all: usize,
    pub packages: usize,
    pub hm_options: usize,
    pub nixos_options: usize,
    pub flakes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedSearchResponse {
    pub query: String,
    pub normalized_slug: String,
    pub items: Vec<UnifiedSearchItem>,
    pub counts: UnifiedScopeCounts,
    pub options_source: String,
    pub warnings: Vec<String>,
}

pub struct AppState {
    pub repo_path: Mutex<String>,
    pub flake_attr: Mutex<String>,
    pub mock_mode: Mutex<bool>,
    pub last_dry_build_passed: Mutex<bool>,
    pub last_dry_build_hash: Mutex<String>,
    pub mock_files: Mutex<HashMap<String, String>>,
    pub mock_enabled: Mutex<HashMap<String, bool>>,
    pub running_pid: Mutex<Option<u32>>,
    pub scan_cancel: Arc<AtomicBool>,
}

impl AppState {
    pub fn new() -> Self {
        let explicit_mock = std::env::args().any(|a| a == "--mock");
        Self {
            repo_path: Mutex::new(String::new()),
            flake_attr: Mutex::new(String::new()),
            mock_mode: Mutex::new(explicit_mock),
            last_dry_build_passed: Mutex::new(false),
            last_dry_build_hash: Mutex::new(String::new()),
            mock_files: Mutex::new(HashMap::new()),
            mock_enabled: Mutex::new(HashMap::new()),
            running_pid: Mutex::new(None),
            scan_cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}
