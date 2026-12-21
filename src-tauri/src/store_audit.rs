use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

static STORE_INDEX: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn build_store_pname_set() -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(entries) = fs::read_dir("/nix/store") else {
        return set;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        // Store paths are `<32-char-hash>-<name>[-<version>]`
        if name.len() > 33 && name.as_bytes()[32] == b'-' {
            let rest = &name[33..];
            if rest.ends_with(".drv") {
                continue;
            }
            // Strip trailing `-<digit...>` version suffix for quick pname lookup
            let pname = match rest.rfind('-') {
                Some(idx) => {
                    let tail = &rest[idx + 1..];
                    if tail.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        &rest[..idx]
                    } else {
                        rest
                    }
                }
                None => rest,
            };
            if !pname.is_empty() {
                set.insert(pname.to_ascii_lowercase());
            }
        }
    }
    set
}

/// Fast local check whether a package name is already present in `/nix/store` without waking nix-daemon.
pub fn is_in_local_store(pname: &str) -> bool {
    let key = pname.trim().to_ascii_lowercase();
    if key.is_empty() {
        return false;
    }
    let cache = STORE_INDEX.get_or_init(|| Mutex::new(build_store_pname_set()));
    cache.lock().unwrap().contains(&key)
}

pub fn refresh_store_index() -> usize {
    let fresh = build_store_pname_set();
    let count = fresh.len();
    let cache = STORE_INDEX.get_or_init(|| Mutex::new(HashSet::new()));
    *cache.lock().unwrap() = fresh;
    count
}

/// Lists packages declared in `~/.nix-profile/manifest.json` if present (nix-data pattern).
pub fn list_profile_packages() -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let candidates = [
        format!("{}/.nix-profile/manifest.json", home),
        format!("{}/.local/state/nix/profiles/profile/manifest.json", home),
    ];
    for c in &candidates {
        if Path::new(c).exists() {
            if let Ok(raw) = fs::read_to_string(c) {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let mut out = Vec::new();
                    if let Some(elems) = json.get("elements").and_then(|v| v.as_object()) {
                        for k in elems.keys() {
                            out.push(k.clone());
                        }
                    } else if let Some(elems) = json.get("elements").and_then(|v| v.as_array()) {
                        for el in elems {
                            if let Some(ap) = el.get("attrPath").and_then(|v| v.as_str()) {
                                out.push(ap.to_string());
                            }
                        }
                    }
                    return out;
                }
            }
        }
    }
    Vec::new()
}
