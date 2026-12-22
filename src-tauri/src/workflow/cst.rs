//! Lossless `rnix` / `rowan` Red-Green CST extraction into the 4-layer
//! Nodal Workflow IR, preserving exact byte spans and anchoring non-linear
//! expressions (`overrideAttrs`, `mkMerge`, `callPackage`, `let/in`) as
//! `RawNixNode` escape hatches.

use super::{
    DependencyColor, Provenance, SyncState, WorkflowEdge, WorkflowLayer, WorkflowNode,
    WorkflowNodeKind,
};
use rnix::SyntaxKind;
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CstDiagnostic {
    pub message: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawEscapeHatch {
    pub kind_label: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedNixFileSummary {
    pub diagnostics: Vec<CstDiagnostic>,
    pub escape_hatches: Vec<RawEscapeHatch>,
    pub has_imports: bool,
    pub has_overlays: bool,
    pub has_nixos_configs: Vec<String>,
    pub has_hm_configs: Vec<String>,
    pub comment_count: usize,
    pub dependency_colors: Vec<DependencyColor>,
}

fn line_number_at(src: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(src.len());
    src[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Parses a `.nix` file with `rnix` (lossless `rowan` Green/Red tree).
/// Comments, whitespace, and error tokens are preserved verbatim in the Green tree.
pub fn inspect_nix_cst(src: &str) -> ParsedNixFileSummary {
    let parsed = rnix::Root::parse(src);
    let root = parsed.syntax();

    let diagnostics: Vec<CstDiagnostic> = parsed
        .errors()
        .iter()
        .map(|e| CstDiagnostic {
            message: e.to_string(),
            start: 0,
            end: src.len(),
        })
        .collect();

    let mut escape_hatches = Vec::new();
    let mut comment_count = 0usize;
    let mut has_imports = false;
    let mut has_overlays = false;
    let mut has_nixos_configs = Vec::new();
    let mut has_hm_configs = Vec::new();
    let mut dependency_colors = Vec::new();

    for elem in root.descendants_with_tokens() {
        if let Some(tok) = elem.as_token() {
            if tok.kind() == SyntaxKind::TOKEN_COMMENT {
                comment_count += 1;
            }
            continue;
        }
        let Some(node) = elem.as_node() else {
            continue;
        };
        let range: Range<usize> = node.text_range().into();
        let text = node.text().to_string();

        match node.kind() {
            SyntaxKind::NODE_LET_IN => {
                let preview = text.lines().next().unwrap_or("let ... in").trim().to_string();
                escape_hatches.push(RawEscapeHatch {
                    kind_label: "let/in".to_string(),
                    start: range.start,
                    end: range.end,
                    line: line_number_at(src, range.start),
                    preview: preview.chars().take(64).collect(),
                });
            }
            SyntaxKind::NODE_APPLY => {
                let head = text.split_whitespace().next().unwrap_or("");
                for marker in ["overrideAttrs", "mkMerge", "callPackage"] {
                    if head.contains(marker) && escape_hatches.len() < 24 {
                        escape_hatches.push(RawEscapeHatch {
                            kind_label: marker.to_string(),
                            start: range.start,
                            end: range.end,
                            line: line_number_at(src, range.start),
                            preview: text
                                .lines()
                                .next()
                                .unwrap_or(marker)
                                .trim()
                                .chars()
                                .take(64)
                                .collect(),
                        });
                        break;
                    }
                }
            }
            SyntaxKind::NODE_ATTRPATH_VALUE => {
                let first_line = text.lines().next().unwrap_or("").trim();
                if first_line.starts_with("imports") {
                    has_imports = true;
                }
                if first_line.starts_with("overlays") || first_line.contains("nixpkgs.overlays") {
                    has_overlays = true;
                }
                if first_line.starts_with("nixosConfigurations.") {
                    if let Some(name) = first_line
                        .strip_prefix("nixosConfigurations.")
                        .and_then(|s| s.split(|c: char| c == '=' || c == '.' || c.is_whitespace()).next())
                    {
                        let clean = name.trim_matches('"');
                        if !clean.is_empty() && !has_nixos_configs.contains(&clean.to_string()) {
                            has_nixos_configs.push(clean.to_string());
                        }
                    }
                }
                if first_line.starts_with("homeConfigurations.") {
                    if let Some(name) = first_line
                        .strip_prefix("homeConfigurations.")
                        .and_then(|s| s.split(|c: char| c == '=' || c == '.' || c.is_whitespace()).next())
                    {
                        let clean = name.trim_matches('"');
                        if !clean.is_empty() && !has_hm_configs.contains(&clean.to_string()) {
                            has_hm_configs.push(clean.to_string());
                        }
                    }
                }
                if first_line.starts_with("nativeBuildInputs")
                    || first_line.starts_with("depsBuildHost")
                    || first_line.starts_with("depsBuildBuild")
                {
                    if !dependency_colors.contains(&DependencyColor::Build) {
                        dependency_colors.push(DependencyColor::Build);
                    }
                }
                if first_line.starts_with("buildInputs")
                    || first_line.starts_with("depsHostTarget")
                {
                    if !dependency_colors.contains(&DependencyColor::Host) {
                        dependency_colors.push(DependencyColor::Host);
                    }
                }
                if first_line.starts_with("crossSystem") || first_line.starts_with("pkgsCross") {
                    if !dependency_colors.contains(&DependencyColor::Target) {
                        dependency_colors.push(DependencyColor::Target);
                    }
                }
            }
            _ => {}
        }
    }

    ParsedNixFileSummary {
        diagnostics,
        escape_hatches,
        has_imports,
        has_overlays,
        has_nixos_configs,
        has_hm_configs,
        comment_count,
        dependency_colors,
    }
}

/// Builds `RawNixNode` escape-hatch nodes and edges for a module.
pub fn escape_hatch_nodes(
    parent_id: &str,
    file_path: &str,
    repo_rev: &str,
    lock_hash: &str,
    summary: &ParsedNixFileSummary,
) -> (Vec<WorkflowNode>, Vec<WorkflowEdge>) {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (idx, eh) in summary.escape_hatches.iter().take(6).enumerate() {
        let id = format!("{parent_id}:raw:{idx}");
        nodes.push(WorkflowNode {
            id: id.clone(),
            label: format!("Raw ({})", eh.kind_label),
            subtitle: eh.preview.clone(),
            space: super::WorkflowSpace::Config,
            layer: WorkflowLayer::RawEscape,
            kind: WorkflowNodeKind::RawNixNode,
            sync_state: if summary.diagnostics.is_empty() {
                SyncState::Synced
            } else {
                SyncState::Conflict
            },
            dep_colors: summary.dependency_colors.clone(),
            provenance: Provenance {
                repo_rev: repo_rev.to_string(),
                flake_lock_hash: lock_hash.to_string(),
                file_path: file_path.to_string(),
                cst_byte_range: Some([eh.start, eh.end]),
                line: Some(eh.line),
                attr_path: None,
            },
            runtime_badge: None,
            group_id: Some("group:raw".to_string()),
            detail: Some(eh.preview.clone()),
            canonical_path: None,
            writable: None,
        });
        edges.push(WorkflowEdge {
            id: format!("edge:{parent_id}->{id}"),
            source: parent_id.to_string(),
            target: id,
            label: "cst-span".to_string(),
            edge_kind: super::EdgeKind::IntraConfig,
            dep_color: None,
            conflict: !summary.diagnostics.is_empty(),
        });
    }
    (nodes, edges)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cst_preserves_comments_and_detects_escape_hatches() {
        let src = r#"
{ pkgs, ... }:
# preserve this comment
let
  helper = pkgs.hello.overrideAttrs (old: { });
in
{
  nativeBuildInputs = [ pkgs.cmake ];
  buildInputs = [ pkgs.openssl ];
  imports = [ ];
}
"#;
        let summary = inspect_nix_cst(src);
        assert!(summary.diagnostics.is_empty());
        assert_eq!(summary.comment_count, 1);
        assert!(summary.has_imports);
        assert!(summary.dependency_colors.contains(&DependencyColor::Build));
        assert!(summary.dependency_colors.contains(&DependencyColor::Host));
        assert!(summary.escape_hatches.iter().any(|e| e.kind_label == "let/in"));
    }
}
