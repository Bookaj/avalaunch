//! Nodal Workflow Inspection & Scripting Layer (4th lens for Avalaunch).
//!
//! Connects:
//! - Lossless `rnix` / `rowan` CST extraction (`cst.rs`)
//! - Salsa/Adapton-style revision-keyed memo cache with `PartialEq` early cutoff (`cache.rs`)
//! - Decoupled prefix-keyed opcode sequencer (`sequencer.rs`)
//! - Explicit override/overlay patch generator (`patch.rs`)

pub mod cache;
pub mod cst;
pub mod patch;
pub mod sequencer;

use crate::models::NixModule;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

static GRAPH_CACHE: once_cell_lite::LazyCache<WorkflowGraph> = once_cell_lite::LazyCache::new();

mod once_cell_lite {
    use super::cache::MemoCache;
    use std::sync::Mutex;

    pub struct LazyCache<V> {
        inner: Mutex<Option<MemoCache<V>>>,
    }

    impl<V: Clone + PartialEq> LazyCache<V> {
        pub const fn new() -> Self {
            Self {
                inner: Mutex::new(None),
            }
        }

        pub fn with<R>(&self, f: impl FnOnce(&mut MemoCache<V>) -> R) -> R {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let cache = guard.get_or_insert_with(MemoCache::new);
            f(cache)
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowLayer {
    SystemTopology,
    Composition,
    Execution,
    RawEscape,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowSpace {
    Config,
    Disk,
    Pipeline,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    IntraConfig,
    IntraDisk,
    SymlinkBridge,
    Gate,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowNodeKind {
    FlakeRoot,
    LockGraph,
    Host,
    UserProfile,
    HardwareMount,
    NixModule,
    OptionBlock,
    Overlay,
    PackageSet,
    ImportManifest,
    ParseCheck,
    EvalGuard,
    DryBuild,
    DiffGate,
    Switch,
    Rollback,
    ShellEscape,
    RawNixNode,
    OpaquePatch,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    Synced,
    Drifted,
    Conflict,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DependencyColor {
    Build,
    Host,
    Target,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Provenance {
    pub repo_rev: String,
    pub flake_lock_hash: String,
    pub file_path: String,
    pub cst_byte_range: Option<[usize; 2]>,
    pub line: Option<usize>,
    pub attr_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowNode {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub space: WorkflowSpace,
    pub layer: WorkflowLayer,
    pub kind: WorkflowNodeKind,
    pub sync_state: SyncState,
    pub dep_colors: Vec<DependencyColor>,
    pub provenance: Provenance,
    pub runtime_badge: Option<String>,
    pub group_id: Option<String>,
    pub detail: Option<String>,
    pub canonical_path: Option<String>,
    pub writable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub label: String,
    pub edge_kind: EdgeKind,
    pub dep_color: Option<DependencyColor>,
    pub conflict: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CriticalPathSummary {
    pub source: String,
    pub total_nodes: usize,
    pub conflict_count: usize,
    pub drifted_count: usize,
    pub eval_profiler_available: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowGraph {
    pub repo_path: String,
    pub host: String,
    pub revision: u64,
    pub cache_hit: bool,
    pub has_conflict: bool,
    pub conflict_node_ids: Vec<String>,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
    pub profiling: CriticalPathSummary,
}

/// Resolves a filesystem path through symlinks via `fs::canonicalize`, falling
/// back to the raw string when the path does not exist on disk.
pub fn resolve_canonical_path(path: &str) -> (String, bool) {
    match fs::canonicalize(path) {
        Ok(canon) => {
            let canon_str = canon.to_string_lossy().to_string();
            let is_symlink = canon_str != path;
            (canon_str, is_symlink)
        }
        Err(_) => (path.to_string(), false),
    }
}

/// Checks whether a logical Configuration requirement is satisfied by the
/// physical Disk resource (exists + writable when targeted for edits).
pub fn check_requirement_against_disk(
    file_path: &str,
    exists_on_disk: bool,
    writable: bool,
    requires_write: bool,
) -> Option<String> {
    if !exists_on_disk {
        return Some(format!("Missing backing disk resource: {file_path}"));
    }
    if requires_write && !writable {
        return Some(format!("Read-only disk target: {file_path}"));
    }
    None
}

/// Computes the flake.lock SHA-256 hash (shortened to 12 chars) if present.
fn read_lock_hash(repo_path: &str) -> String {
    let lock_path = Path::new(repo_path).join("flake.lock");
    match fs::read(&lock_path) {
        Ok(bytes) => cache::hash_bytes(&bytes)[..12].to_string(),
        Err(_) => "unlocked".to_string(),
    }
}

/// Computes a structural input hash across active modules so whitespace/comment
/// edits trigger early cutoff in `GRAPH_CACHE`.
fn compute_graph_input_hash(repo_path: &str, host: &str, modules: &[NixModule], lock_hash: &str) -> String {
    let mut material = format!("{repo_path}|{host}|{lock_hash}");
    for m in modules {
        material.push('|');
        material.push_str(&m.id);
        material.push(':');
        material.push_str(if m.enabled { "1" } else { "0" });
        material.push(':');
        material.push_str(&m.status);
        material.push(':');
        material.push_str(&m.size_bytes.to_string());
    }
    cache::hash_bytes(material.as_bytes())
}

/// Builds the 4-layer canonical WorkflowGraph using the custom memo cache.
pub fn build_workflow_graph(
    repo_path: &str,
    host: &str,
    modules: &[NixModule],
    repo_rev: &str,
    dirty: bool,
    dry_build_passed: bool,
) -> WorkflowGraph {
    let lock_hash = read_lock_hash(repo_path);
    let active_host = if host.trim().is_empty() {
        "nixos".to_string()
    } else {
        host.trim().to_string()
    };
    let input_hash = compute_graph_input_hash(repo_path, &active_host, modules, &lock_hash);
    let cache_key = format!("graph:{repo_path}:{active_host}");

    let (mut graph, rev, hit) = GRAPH_CACHE.with(|c| {
        c.get_or_compute(&cache_key, &input_hash, || {
            assemble_graph(
                repo_path,
                &active_host,
                modules,
                repo_rev,
                &lock_hash,
                dirty,
                dry_build_passed,
            )
        })
    });
    graph.revision = rev;
    graph.cache_hit = hit;
    graph
}

fn assemble_graph(
    repo_path: &str,
    host: &str,
    modules: &[NixModule],
    repo_rev: &str,
    lock_hash: &str,
    dirty: bool,
    dry_build_passed: bool,
) -> WorkflowGraph {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut conflict_node_ids = Vec::new();

    let base_prov = |file: &str| Provenance {
        repo_rev: repo_rev.to_string(),
        flake_lock_hash: lock_hash.to_string(),
        file_path: file.to_string(),
        cst_byte_range: None,
        line: Some(1),
        attr_path: None,
    };

    // Layer 1: System Topology (Disk Space anchor + Config Space host)
    let flake_path = format!("{repo_path}/flake.nix");
    let (flake_canon, flake_is_sym) = resolve_canonical_path(&flake_path);
    let flake_id = "topo:flake-root".to_string();
    nodes.push(WorkflowNode {
        id: flake_id.clone(),
        label: "FlakeRoot".to_string(),
        subtitle: Path::new(repo_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("flake")
            .to_string(),
        space: WorkflowSpace::Disk,
        layer: WorkflowLayer::SystemTopology,
        kind: WorkflowNodeKind::FlakeRoot,
        sync_state: if dirty {
            SyncState::Drifted
        } else {
            SyncState::Synced
        },
        dep_colors: vec![],
        provenance: base_prov(&flake_path),
        runtime_badge: Some(if flake_is_sym { "symlink" } else { "flake.nix" }.into()),
        group_id: Some("group:disk".into()),
        detail: Some(format!("flake.lock: {lock_hash}")),
        canonical_path: Some(flake_canon),
        writable: None,
    });

    let lock_id = "topo:lock-graph".to_string();
    let lock_path = format!("{repo_path}/flake.lock");
    let (lock_canon, _) = resolve_canonical_path(&lock_path);
    nodes.push(WorkflowNode {
        id: lock_id.clone(),
        label: "LockGraph".to_string(),
        subtitle: format!("lock:{lock_hash}"),
        space: WorkflowSpace::Disk,
        layer: WorkflowLayer::SystemTopology,
        kind: WorkflowNodeKind::LockGraph,
        sync_state: if lock_hash == "unlocked" {
            SyncState::Drifted
        } else {
            SyncState::Synced
        },
        dep_colors: vec![],
        provenance: base_prov(&lock_path),
        runtime_badge: Some("flake.lock".into()),
        group_id: Some("group:disk".into()),
        detail: Some("Pins flake inputs under a single root lock".into()),
        canonical_path: Some(lock_canon),
        writable: None,
    });
    edges.push(WorkflowEdge {
        id: format!("edge:{flake_id}->{lock_id}"),
        source: flake_id.clone(),
        target: lock_id,
        label: "locks".into(),
        edge_kind: EdgeKind::IntraDisk,
        dep_color: None,
        conflict: false,
    });

    let host_id = format!("topo:host:{host}");
    nodes.push(WorkflowNode {
        id: host_id.clone(),
        label: format!("Host #{host}"),
        subtitle: "nixosConfigurations".into(),
        space: WorkflowSpace::Config,
        layer: WorkflowLayer::SystemTopology,
        kind: WorkflowNodeKind::Host,
        sync_state: SyncState::Synced,
        dep_colors: vec![DependencyColor::Host, DependencyColor::Target],
        provenance: base_prov(&flake_path),
        runtime_badge: None,
        group_id: Some("group:config".into()),
        detail: Some(format!("Target configuration: {repo_path}#{host}")),
        canonical_path: None,
        writable: None,
    });
    edges.push(WorkflowEdge {
        id: format!("edge:{flake_id}->{host_id}"),
        source: flake_id.clone(),
        target: host_id.clone(),
        label: "symlink-bridge".into(),
        edge_kind: EdgeKind::SymlinkBridge,
        dep_color: Some(DependencyColor::Target),
        conflict: false,
    });

    let manifest_id = "comp:generated-imports".to_string();
    nodes.push(WorkflowNode {
        id: manifest_id.clone(),
        label: "ImportManifest".to_string(),
        subtitle: "generated-imports.nix".into(),
        space: WorkflowSpace::Config,
        layer: WorkflowLayer::Composition,
        kind: WorkflowNodeKind::ImportManifest,
        sync_state: SyncState::Synced,
        dep_colors: vec![],
        provenance: base_prov(&format!("{repo_path}/generated-imports.nix")),
        runtime_badge: None,
        group_id: Some("group:config".into()),
        detail: Some("OS imports manifest (strictly isolated from standalone projects)".into()),
        canonical_path: None,
        writable: None,
    });
    edges.push(WorkflowEdge {
        id: format!("edge:{host_id}->{manifest_id}"),
        source: host_id.clone(),
        target: manifest_id.clone(),
        label: "imports".into(),
        edge_kind: EdgeKind::IntraConfig,
        dep_color: None,
        conflict: false,
    });

    // Layer 2 & 4: Modules + Raw Escape Hatches
    let mut drifted_count = 0usize;
    for m in modules.iter().take(48) {
        let mod_id = format!("mod:{}", m.id);
        let is_error = m.error_line.is_some() || m.status.to_lowercase().contains("error");
        let sync_state = if is_error {
            SyncState::Conflict
        } else if !m.enabled {
            SyncState::Drifted
        } else {
            SyncState::Synced
        };
        if sync_state == SyncState::Conflict {
            conflict_node_ids.push(mod_id.clone());
        } else if sync_state == SyncState::Drifted {
            drifted_count += 1;
        }

        let kind = if m.kind == "home" {
            WorkflowNodeKind::UserProfile
        } else if m.kind == "project" {
            WorkflowNodeKind::PackageSet
        } else if m.rel_path.contains("hardware") {
            WorkflowNodeKind::HardwareMount
        } else {
            WorkflowNodeKind::NixModule
        };

        let mut dep_colors = Vec::new();
        let mut raw_nodes = Vec::new();
        let mut raw_edges = Vec::new();
        if let Ok(src) = fs::read_to_string(&m.path) {
            let summary = cst::inspect_nix_cst(&src);
            dep_colors = summary.dependency_colors.clone();
            if !summary.diagnostics.is_empty() && sync_state != SyncState::Conflict {
                conflict_node_ids.push(mod_id.clone());
            }
            let (rn, re) = cst::escape_hatch_nodes(&mod_id, &m.path, repo_rev, lock_hash, &summary);
            raw_nodes = rn;
            raw_edges = re;
        }

        let (canon_path, is_symlink) = resolve_canonical_path(&m.path);

        nodes.push(WorkflowNode {
            id: mod_id.clone(),
            label: m.name.clone(),
            subtitle: m.rel_path.clone(),
            space: WorkflowSpace::Config,
            layer: WorkflowLayer::Composition,
            kind,
            sync_state,
            dep_colors,
            provenance: Provenance {
                repo_rev: repo_rev.to_string(),
                flake_lock_hash: lock_hash.to_string(),
                file_path: m.path.clone(),
                cst_byte_range: None,
                line: m.error_line.map(|l| l as usize).or(Some(1)),
                attr_path: None,
            },
            runtime_badge: if !m.enabled {
                Some("disabled".into())
            } else if is_error {
                Some("error".into())
            } else {
                None
            },
            group_id: Some("group:config".into()),
            detail: m.error_message.clone().or_else(|| Some(m.description.clone())),
            canonical_path: Some(canon_path.clone()),
            writable: Some(m.writable),
        });
        edges.push(WorkflowEdge {
            id: format!("edge:{manifest_id}->{mod_id}"),
            source: manifest_id.clone(),
            target: mod_id.clone(),
            label: if m.kind == "project" {
                "isolated-project".into()
            } else {
                "imports".into()
            },
            edge_kind: EdgeKind::IntraConfig,
            dep_color: None,
            conflict: is_error,
        });

        // Backing Disk Space node + SymlinkBridge cross-layer edge.
        let disk_id = format!("disk:{}", m.id);
        nodes.push(WorkflowNode {
            id: disk_id.clone(),
            label: m.name.clone(),
            subtitle: m.path.clone(),
            space: WorkflowSpace::Disk,
            layer: WorkflowLayer::SystemTopology,
            kind: if m.is_flake {
                WorkflowNodeKind::FlakeRoot
            } else {
                WorkflowNodeKind::HardwareMount
            },
            sync_state: if m.writable {
                SyncState::Synced
            } else {
                SyncState::Drifted
            },
            dep_colors: vec![],
            provenance: base_prov(&m.path),
            runtime_badge: Some(
                if is_symlink {
                    "symlink"
                } else if m.writable {
                    "RW"
                } else {
                    "RO"
                }
                .into(),
            ),
            group_id: Some("group:disk".into()),
            detail: Some(format!("canonical: {canon_path}")),
            canonical_path: Some(canon_path),
            writable: Some(m.writable),
        });
        edges.push(WorkflowEdge {
            id: format!("bridge:{mod_id}->{disk_id}"),
            source: mod_id,
            target: disk_id,
            label: if is_symlink {
                "symlink".into()
            } else {
                "backed-by".into()
            },
            edge_kind: EdgeKind::SymlinkBridge,
            dep_color: None,
            conflict: is_error,
        });

        nodes.extend(raw_nodes);
        edges.extend(raw_edges);
    }

    // Layer 3: Execution & Pipeline Gates
    let has_conflict = !conflict_node_ids.is_empty();
    let gate_specs = [
        ("gate:parse", "ParseCheck", WorkflowNodeKind::ParseCheck, "rnix / nix-instantiate --parse"),
        ("gate:eval", "EvalGuard", WorkflowNodeKind::EvalGuard, "builtins.tryEval + timeout"),
        ("gate:drybuild", "DryBuild", WorkflowNodeKind::DryBuild, "--log-format internal-json"),
        ("gate:diff", "DiffGate", WorkflowNodeKind::DiffGate, "nvd / store diff-closures"),
        ("gate:switch", "Switch", WorkflowNodeKind::Switch, "pkexec / nh (blocked on Conflict)"),
        ("gate:rollback", "Rollback", WorkflowNodeKind::Rollback, "safe rollback target"),
        ("gate:shell", "ShellEscape", WorkflowNodeKind::ShellEscape, "interactive PTY shell"),
    ];

    let mut prev_gate = manifest_id;
    for (gid, label, kind, subtitle) in gate_specs {
        let gstate = if gid == "gate:switch" && has_conflict {
            SyncState::Conflict
        } else if gid == "gate:drybuild" && dry_build_passed {
            SyncState::Synced
        } else {
            SyncState::Synced
        };
        let badge = if gid == "gate:switch" && has_conflict {
            Some("blocked".into())
        } else if gid == "gate:drybuild" && dry_build_passed {
            Some("passed".into())
        } else {
            None
        };
        nodes.push(WorkflowNode {
            id: gid.to_string(),
            label: label.to_string(),
            subtitle: subtitle.to_string(),
            space: WorkflowSpace::Pipeline,
            layer: WorkflowLayer::Execution,
            kind,
            sync_state: gstate,
            dep_colors: vec![],
            provenance: base_prov(&format!("{repo_path}/flake.nix")),
            runtime_badge: badge,
            group_id: Some("group:gates".into()),
            detail: Some(subtitle.to_string()),
            canonical_path: None,
            writable: None,
        });
        edges.push(WorkflowEdge {
            id: format!("edge:{prev_gate}->{gid}"),
            source: prev_gate,
            target: gid.to_string(),
            label: "gate".into(),
            edge_kind: EdgeKind::Gate,
            dep_color: None,
            conflict: gid == "gate:switch" && has_conflict,
        });
        prev_gate = gid.to_string();
    }

    let profiling = CriticalPathSummary {
        source: "@nix internal-json + nix path-info --json".to_string(),
        total_nodes: nodes.len(),
        conflict_count: conflict_node_ids.len(),
        drifted_count,
        eval_profiler_available: true,
        note: "Critical-path timing wired via @nix stream; --eval-profiler flamegraph is opt-in.".into(),
    };

    WorkflowGraph {
        repo_path: repo_path.to_string(),
        host: host.to_string(),
        revision: 0,
        cache_hit: false,
        has_conflict,
        conflict_node_ids,
        nodes,
        edges,
        profiling,
    }
}

/// Ensures global Mutex import doesn't trigger unused warning.
#[allow(dead_code)]
fn _touch_mutex(_: &Mutex<()>) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_module(id: &str, name: &str, error_line: Option<usize>) -> NixModule {
        NixModule {
            id: id.into(),
            path: "/tmp/nonexistent-workflow-test.nix".into(),
            rel_path: format!("modules/{name}.nix"),
            name: name.into(),
            category: "System".into(),
            description: "test module".into(),
            scope: crate::models::Scope::System,
            enabled: true,
            status: if error_line.is_some() {
                "Error".into()
            } else {
                "OK".into()
            },
            last_dry_build: "Not run".into(),
            error_line,
            error_message: error_line.map(|_| "syntax error".into()),
            size_bytes: 42,
            modified_at: "2026-12-22 00:00:00".into(),
            kind: "system".into(),
            has_flake_lock: false,
            has_git: false,
            is_flake: false,
            writable: true,
        }
    }

    #[test]
    fn workflow_graph_flags_conflict_and_blocks_switch_gate() {
        let mods = vec![sample_module("m1", "good", None), sample_module("m2", "bad", Some(3))];
        let g = build_workflow_graph("/tmp/fake-repo", "laptop", &mods, "abc123", false, false);
        assert!(g.has_conflict);
        assert!(g.conflict_node_ids.iter().any(|id| id == "mod:m2"));
        let switch_node = g.nodes.iter().find(|n| n.id == "gate:switch").unwrap();
        assert_eq!(switch_node.sync_state, SyncState::Conflict);
        assert_eq!(switch_node.runtime_badge.as_deref(), Some("blocked"));
        assert!(g.edges.iter().any(|e| e.edge_kind == EdgeKind::SymlinkBridge));
        assert!(g.nodes.iter().any(|n| n.space == WorkflowSpace::Config));
        assert!(g.nodes.iter().any(|n| n.space == WorkflowSpace::Disk));
    }

    #[test]
    fn requirement_check_flags_missing_and_readonly_targets() {
        assert!(check_requirement_against_disk("/etc/nixos/a.nix", false, true, false)
            .unwrap()
            .contains("Missing"));
        assert!(check_requirement_against_disk("/etc/nixos/a.nix", true, false, true)
            .unwrap()
            .contains("Read-only"));
        assert!(check_requirement_against_disk("/home/u/a.nix", true, true, true).is_none());
    }

    #[test]
    fn canonical_path_resolves_without_panicking() {
        let (canon, _is_sym) = resolve_canonical_path("/tmp");
        assert!(!canon.is_empty());
        let (missing, is_sym2) = resolve_canonical_path("/tmp/definitely-missing-avalaunch-path");
        assert_eq!(missing, "/tmp/definitely-missing-avalaunch-path");
        assert!(!is_sym2);
    }
}
