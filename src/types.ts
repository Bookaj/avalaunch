export type Scope = "system" | "home";

export interface NixModule {
  id: string;
  path: string;
  rel_path: string;
  name: string;
  category: string;
  description: string;
  scope: Scope;
  enabled: boolean;
  status: string;
  last_dry_build: string;
  error_line: number | null;
  error_message: string | null;
  size_bytes: number;
  modified_at: string;
  kind: "system" | "home" | "project" | "module";
  has_flake_lock: boolean;
  has_git: boolean;
  is_flake: boolean;
  writable: boolean;
}

export interface NixError {
  item: string;
  file: string;
  phase: "Syntax" | "Eval" | "Build" | "CLI" | string;
  message: string;
  line: number;
}

export interface SearchResult {
  attr_path: string;
  pname: string;
  version: string;
  description: string;
}

export interface FlakeHubResult {
  org: string;
  repo: string;
  full_name: string;
  latest_version: string;
  description: string;
  url: string;
}

export interface FlakeInputPreview {
  input_name: string;
  flake_path: string;
  original_content: string;
  updated_content: string;
  diff_text: string;
}

export type TemplateKind =
  | "home_module"
  | "system_module"
  | "dev_shell"
  | "standalone_flake";

export interface TemplateRequest {
  kind: TemplateKind;
  name: string;
  rel_path: string;
  packages: string[];
  category: string;
  description: string;
}

export interface TemplateResult {
  module: NixModule;
  content: string;
  syntax_errors: NixError[];
}

export interface DiscoveredFlake {
  flake_path: string;
  dir_path: string;
  name: string;
  has_lock: boolean;
  modified_at: string;
  has_git: boolean;
}

export interface DiscoverFlakesResult {
  flakes: DiscoveredFlake[];
  errors: NixError[];
  cancelled: boolean;
}

export interface FlakeCapability {
  flake_ref: string;
  runnable: boolean;
  has_devshell: boolean;
  has_nixos_module: boolean;
  has_hm_module: boolean;
  is_config_only: boolean;
  label: string;
}

export interface InstallModuleResult {
  success: boolean;
  generated_content: string;
  errors: NixError[];
  read_only_command: string | null;
  message: string;
}

export interface MigrationSource {
  source_dir: string;
  flake_path: string;
  kind: string;
  inputs: string[];
  comments_preserved: number;
}

export interface InputCollision {
  input_name: string;
  original_url: string;
  colliding_url: string;
  source_a: string;
  source_b: string;
  resolved_name: string;
}

export interface MigratedFileMapping {
  original_path: string;
  migrated_path: string;
  kind: string;
  comments_count: number;
}

export interface MigrationManifest {
  created_at: string;
  workspace_dir: string;
  sources: MigrationSource[];
  files: MigratedFileMapping[];
  collisions: InputCollision[];
  parse_ok: boolean;
  flake_check_ok: boolean;
  summary: string;
  diff_preview: string;
}

export interface LaunchProfile {
  id: string;
  name: string;
  uri: string;
  attr: string;
  cwd: string;
  args: string[];
  env: Record<string, string>;
  allow_unfree: boolean;
  impure: boolean;
  status: string;
  last_error: string | null;
  gc_root_path: string | null;
  desktop_entry_path: string | null;
}

export interface BuildProgressPayload {
  phase: "evaluating" | "downloading" | "building" | "activating" | "done" | "failed" | string;
  done: number;
  expected: number;
  running: number;
  current_item: string;
}

export interface DiffEntry {
  name: string;
  action: "Added" | "Removed" | "Upgraded" | "Downgraded" | "Changed" | string;
  old_version: string;
  new_version: string;
}

export interface Generation {
  id: number;
  date: string;
  nixos_version: string;
  kernel: string;
  current: boolean;
}

export interface RepoStatus {
  path: string;
  name: string;
  branch: string;
  lock_status: string;
  lock_modified_at: string | null;
  git_dirty_count: number;
  has_flake: boolean;
  has_lock: boolean;
}

export interface GitInfo {
  status_porcelain: string;
  diff: string;
  dirty_count: number;
}

export interface DryBuildResult {
  success: boolean;
  module_hash: string;
  errors: NixError[];
  diffs: DiffEntry[];
  summary: string;
}

export interface BisectResult {
  culprits: string[];
  errors: NixError[];
  steps_taken: number;
  summary: string;
}

export interface DetectedTools {
  nix_software_center: boolean;
  nixos_conf_editor: boolean;
  nix_gui: boolean;
  vscode: boolean;
  nh: boolean;
  nvd: boolean;
  nom: boolean;
  nixfmt: boolean;
  nixpkgs_fmt: boolean;
}

export type SearchScope =
  | "all"
  | "packages"
  | "hm_options"
  | "nixos_options"
  | "flakes";

export type CacheFreshness =
  | "fresh"
  | "stale_ttl"
  | "lock_mismatch"
  | "missing";

export interface UnifiedSearchItem {
  id: string;
  cache_key: string;
  kind:
    | "package"
    | "hm_option"
    | "nixos_option"
    | "flake"
    | "snippet"
    | "launcher"
    | string;
  title: string;
  subtitle: string;
  version: string | null;
  description: string;
  score: number;
  source: string;
  unfree_hint: boolean;
  cached_hint: boolean;
  cache_status: CacheFreshness;
  fetched_at: string | null;
  last_seen_at: string | null;
  flake_lock_hash: string | null;
  missing_reason: string | null;
  flake_ref: string | null;
  run_ref: string | null;
  option_name: string | null;
  sub_options: string[];
  snippet: string | null;
  target_scope: Scope | null;
  module_id: string | null;
  dir_path: string | null;
  launcher_id: string | null;
}

export interface UnifiedScopeCounts {
  all: number;
  packages: number;
  hm_options: number;
  nixos_options: number;
  flakes: number;
}

export interface UnifiedSearchResponse {
  query: string;
  normalized_slug: string;
  items: UnifiedSearchItem[];
  counts: UnifiedScopeCounts;
  options_source: string;
  warnings: string[];
}

export type BatchLayoutMode = "separate" | "combined" | "append_active";

export interface PlannedFileWrite {
  path: string;
  rel_path: string;
  content: string;
  original_content: string | null;
  scope: Scope | null;
  description: string;
}

export interface BatchPreview {
  files: PlannedFileWrite[];
  skipped_duplicates: string[];
  warnings: string[];
  diff_text: string;
  layout_mode: BatchLayoutMode;
  blocked_reason: string | null;
}

export interface AppLogEntry {
  ts: string;
  level: "INFO" | "WARN" | "ERROR" | "DEBUG" | string;
  source: string;
  message: string;
}

export type CompilerEnvPreset =
  | "gcc_stdenv"
  | "clang_stdenv"
  | "libcxx_stdenv"
  | "pkgs_llvm"
  | "pkgs_static"
  | "pkgs_cross"
  | "wrap_cc"
  | "build_fhs_env";

export type CompilerEnvTargetMode = "shell_nix" | "package_nix" | "flake_wire";

export interface CompilerEnvRequest {
  preset: CompilerEnvPreset;
  name: string;
  target_mode: CompilerEnvTargetMode;
  rel_path: string;
  strict_deps: boolean;
  native_build_inputs: string[];
  build_inputs: string[];
  deps_build_build: string[];
  native_check_inputs: string[];
  cross_target: string;
  rust_static_caveat: boolean;
  hardening_disable: string[];
  hardening_enable: string[];
  nix_debug: number | null;
  pre_configure_ld_cc: boolean;
  wrap_cc: {
    cc: string;
    bintools: string;
    libc: string;
    no_libc: boolean;
    native_libc: boolean;
    libcxx: string;
    is_clang: boolean;
    is_gnu: boolean;
    is_ccache: boolean;
    extra_tools: string[];
    extra_packages: string[];
    extra_build_commands: string;
  } | null;
  fhs: {
    name: string;
    target_pkgs: string[];
    multi_pkgs: string[];
    run_script: string;
    profile: string;
  } | null;
}

export type WorkflowLayer =
  | "system_topology"
  | "composition"
  | "execution"
  | "raw_escape";

export type WorkflowSpace = "config" | "disk" | "pipeline";
export type EdgeKind = "intra_config" | "intra_disk" | "symlink_bridge" | "gate";

export type SyncState = "synced" | "drifted" | "conflict";
export type DependencyColor = "build" | "host" | "target";

export interface WorkflowProvenance {
  repo_rev: string;
  flake_lock_hash: string;
  file_path: string;
  cst_byte_range: [number, number] | null;
  line: number | null;
  attr_path: string | null;
}

export interface WorkflowNode {
  id: string;
  label: string;
  subtitle: string;
  space: WorkflowSpace;
  layer: WorkflowLayer;
  kind: string;
  sync_state: SyncState;
  dep_colors: DependencyColor[];
  provenance: WorkflowProvenance;
  runtime_badge: string | null;
  group_id: string | null;
  detail: string | null;
  canonical_path: string | null;
  writable: boolean | null;
}

export interface WorkflowEdge {
  id: string;
  source: string;
  target: string;
  label: string;
  edge_kind: EdgeKind;
  dep_color: DependencyColor | null;
  conflict: boolean;
}

export interface CriticalPathSummary {
  source: string;
  total_nodes: number;
  conflict_count: number;
  drifted_count: number;
  eval_profiler_available: boolean;
  note: string;
}

export interface WorkflowGraph {
  repo_path: string;
  host: string;
  revision: number;
  cache_hit: boolean;
  has_conflict: boolean;
  conflict_node_ids: string[];
  nodes: WorkflowNode[];
  edges: WorkflowEdge[];
  profiling: CriticalPathSummary;
}

export interface WorkflowLayoutState {
  repo_path: string;
  positions: Record<string, { x: number; y: number }>;
  collapsed_groups: string[];
  updated_at: string;
}

export interface WorkflowOpcodeSpec {
  opcode: string;
  family: string;
  gate: string;
  description: string;
}

export interface WorkflowOpcodeDispatchResult {
  allowed: boolean;
  opcode: string;
  resolved_command: string;
  message: string;
}

export interface WorkflowPatchRequest {
  kind: "overlay" | "option_override";
  target_name: string;
  expr: string;
  priority: "default" | "standard" | "force";
}

export interface WorkflowPatchPreview {
  patch_nix: string;
  syntax_ok: boolean;
  validation_message: string;
  priority_value: number;
}
