//! Custom Salsa/Adapton-inspired revision-keyed memo cache with `PartialEq`
//! early-cutoff backdating and sidecar layout persistence.
//!
//! No external `salsa` crate is required: keeps compile times fast and offline
//! Nix builds lean while guaranteeing whitespace-only edits do not invalidate
//! downstream workflow graph queries.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Computes a SHA-256 hex digest for arbitrary text.
pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Normalizes Nix source text by stripping `#` line comments, `/* ... */` block
/// comments, and collapsing ASCII whitespace so whitespace/comment-only edits
/// yield the same structural hash (early cutoff).
pub fn structural_nix_hash(src: &str) -> String {
    let parsed = rnix::Root::parse(src);
    let mut hasher = Sha256::new();
    for elem in parsed.syntax().descendants_with_tokens() {
        if let Some(tok) = elem.into_token() {
            match tok.kind() {
                rnix::SyntaxKind::TOKEN_WHITESPACE | rnix::SyntaxKind::TOKEN_COMMENT => continue,
                kind => {
                    hasher.update([kind as u8]);
                    hasher.update(tok.text().as_bytes());
                }
            }
        }
    }
    hex::encode(hasher.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MemoEntry<V> {
    input_hash: String,
    changed_at_rev: u64,
    verified_at_rev: u64,
    value: V,
}

/// Generic revision-keyed memo table with `PartialEq` early-cutoff.
#[derive(Debug, Clone)]
pub struct MemoCache<V> {
    revision: u64,
    entries: HashMap<String, MemoEntry<V>>,
}

impl<V: Clone + PartialEq> Default for MemoCache<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: Clone + PartialEq> MemoCache<V> {
    pub fn new() -> Self {
        Self {
            revision: 0,
            entries: HashMap::new(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Evaluates or returns the memoized value for `key`.
    /// Returns `(value, changed_at_rev, cache_hit)`.
    ///
    /// If `input_hash` matches the stored entry, it is returned immediately.
    /// If `input_hash` changed but the recomputed `value == old_value`
    /// (`PartialEq`), `changed_at_rev` is **backdated** (early cutoff) so
    /// downstream dependents do not recompute unnecessarily.
    pub fn get_or_compute<F>(&mut self, key: &str, input_hash: &str, compute: F) -> (V, u64, bool)
    where
        F: FnOnce() -> V,
    {
        if let Some(entry) = self.entries.get_mut(key) {
            if entry.input_hash == input_hash {
                entry.verified_at_rev = self.revision;
                return (entry.value.clone(), entry.changed_at_rev, true);
            }
        }

        self.revision += 1;
        let rev = self.revision;
        let new_value = compute();

        if let Some(entry) = self.entries.get_mut(key) {
            let early_cutoff = entry.value == new_value;
            entry.input_hash = input_hash.to_string();
            entry.verified_at_rev = rev;
            if !early_cutoff {
                entry.changed_at_rev = rev;
                entry.value = new_value;
            }
            return (entry.value.clone(), entry.changed_at_rev, early_cutoff);
        }

        self.entries.insert(
            key.to_string(),
            MemoEntry {
                input_hash: input_hash.to_string(),
                changed_at_rev: rev,
                verified_at_rev: rev,
                value: new_value.clone(),
            },
        );
        (new_value, rev, false)
    }

    pub fn invalidate(&mut self, key: &str) {
        self.entries.remove(key);
    }
}

/// Sidecar layout state persisted outside `.nix` files.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct NodePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct WorkflowLayoutState {
    pub repo_path: String,
    pub positions: HashMap<String, NodePosition>,
    pub collapsed_groups: Vec<String>,
    pub updated_at: String,
}

pub fn default_layout_path(repo_path: &str) -> PathBuf {
    let base = dirs_cache_dir().join("avalaunch");
    let key = hash_bytes(repo_path.as_bytes());
    base.join(format!("workflow_layout_{}.json", &key[..12]))
}

fn dirs_cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache");
    }
    PathBuf::from("/tmp")
}

pub fn load_layout_file(path: &Path) -> Option<WorkflowLayoutState> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_layout_file(path: &Path, state: &WorkflowLayoutState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create layout dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed to serialize workflow layout: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write workflow layout: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_cutoff_on_whitespace_and_comment_edits() {
        let a = "{ pkgs, ... }: { # comment one\n  foo = 1;\n}";
        let b = "{ pkgs, ... }: {   # different comment\n\n  foo = 1;  \n}";
        let c = "{ pkgs, ... }: { foo = 2; }";
        assert_eq!(structural_nix_hash(a), structural_nix_hash(b));
        assert_ne!(structural_nix_hash(a), structural_nix_hash(c));
    }

    #[test]
    fn memo_cache_backdates_when_value_unchanged() {
        let mut cache: MemoCache<String> = MemoCache::new();
        let (v1, rev1, hit1) = cache.get_or_compute("k", "h1", || "same".to_string());
        assert_eq!(v1, "same");
        assert!(!hit1);

        // Same input hash -> direct hit.
        let (v2, rev2, hit2) = cache.get_or_compute("k", "h1", || panic!("should not recompute"));
        assert_eq!(v2, "same");
        assert_eq!(rev2, rev1);
        assert!(hit2);

        // Different input hash, equal output -> backdated changed_at_rev.
        let (v3, rev3, hit3) = cache.get_or_compute("k", "h2", || "same".to_string());
        assert_eq!(v3, "same");
        assert_eq!(rev3, rev1);
        assert!(hit3);

        // Different input hash, different output -> rev advances.
        let (v4, rev4, hit4) = cache.get_or_compute("k", "h3", || "changed".to_string());
        assert_eq!(v4, "changed");
        assert!(rev4 > rev1);
        assert!(!hit4);
    }
}
