//! Decoupled opcode sequencer (Scratch VM pattern) mapping prefix-keyed
//! opcodes (`nix_*`, `hm_*`, `flake_*`, `shell_*`) to Avalaunch's existing
//! Rust execution pipeline without tying process lifetime to React components.

use super::SyncState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpcodeSpec {
    pub opcode: String,
    pub family: String,
    pub gate: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpcodeDispatchResult {
    pub allowed: bool,
    pub opcode: String,
    pub resolved_command: String,
    pub message: String,
}

pub fn known_opcodes() -> Vec<OpcodeSpec> {
    vec![
        OpcodeSpec {
            opcode: "nix_parse_check".into(),
            family: "nix".into(),
            gate: "ParseCheck".into(),
            description: "Validate Nix syntax via rnix + nix-instantiate --parse".into(),
        },
        OpcodeSpec {
            opcode: "nix_dry_build".into(),
            family: "nix".into(),
            gate: "DryBuild".into(),
            description: "Run nixos-rebuild dry-build with @nix internal-json stream".into(),
        },
        OpcodeSpec {
            opcode: "nix_eval_profiler".into(),
            family: "nix".into(),
            gate: "EvalGuard".into(),
            description: "Opt-in --eval-profiler flamegraph sampling into nix.profile".into(),
        },
        OpcodeSpec {
            opcode: "flake_check".into(),
            family: "flake".into(),
            gate: "EvalGuard".into(),
            description: "Run nix flake check --no-build on active repository".into(),
        },
        OpcodeSpec {
            opcode: "hm_switch_gate".into(),
            family: "hm".into(),
            gate: "Switch".into(),
            description: "Gated switch (blocked on SyncState::Conflict)".into(),
        },
        OpcodeSpec {
            opcode: "shell_escape".into(),
            family: "shell".into(),
            gate: "ShellEscape".into(),
            description: "Open interactive Shell tab at active flake directory".into(),
        },
    ]
}

/// Validates and translates a workflow opcode into a concrete CLI preview.
/// Hard-blocks `hm_switch_gate` / `nix_switch` when `has_conflict` is true.
pub fn dispatch_opcode(
    opcode: &str,
    repo_path: &str,
    host: &str,
    sync_state: SyncState,
) -> OpcodeDispatchResult {
    let target = if host.trim().is_empty() {
        repo_path.to_string()
    } else {
        format!("{repo_path}#{}", host.trim())
    };

    if matches!(opcode, "hm_switch_gate" | "nix_switch") && sync_state == SyncState::Conflict {
        return OpcodeDispatchResult {
            allowed: false,
            opcode: opcode.to_string(),
            resolved_command: String::new(),
            message: "Switch blocked: resolve SyncState::Conflict nodes first.".to_string(),
        };
    }

    match opcode {
        "nix_parse_check" => OpcodeDispatchResult {
            allowed: true,
            opcode: opcode.into(),
            resolved_command: format!("nix-instantiate --parse {repo_path}/flake.nix"),
            message: "Parse gate ready.".into(),
        },
        "nix_dry_build" => OpcodeDispatchResult {
            allowed: true,
            opcode: opcode.into(),
            resolved_command: format!("nixos-rebuild dry-build --flake {target} --log-format internal-json"),
            message: "Dry-build gate ready.".into(),
        },
        "nix_eval_profiler" => OpcodeDispatchResult {
            allowed: true,
            opcode: opcode.into(),
            resolved_command: format!(
                "nix-instantiate --eval-profiler flamegraph {repo_path}/flake.nix"
            ),
            message: "Opt-in eval profiler command prepared (writes nix.profile).".into(),
        },
        "flake_check" => OpcodeDispatchResult {
            allowed: true,
            opcode: opcode.into(),
            resolved_command: format!("nix flake check --no-build {repo_path}"),
            message: "Flake check gate ready.".into(),
        },
        "hm_switch_gate" | "nix_switch" => OpcodeDispatchResult {
            allowed: true,
            opcode: opcode.into(),
            resolved_command: format!("pkexec nixos-rebuild switch --flake {target}"),
            message: "Switch gate unlocked (no conflicts).".into(),
        },
        "shell_escape" => OpcodeDispatchResult {
            allowed: true,
            opcode: opcode.into(),
            resolved_command: format!("cd {repo_path}"),
            message: "Focus bottom Shell tab.".into(),
        },
        _ => OpcodeDispatchResult {
            allowed: false,
            opcode: opcode.into(),
            resolved_command: String::new(),
            message: format!("Unknown workflow opcode: {opcode}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_opcode_is_blocked_on_conflict() {
        let blocked = dispatch_opcode("hm_switch_gate", "/etc/nixos", "nixos", SyncState::Conflict);
        assert!(!blocked.allowed);
        assert!(blocked.message.contains("Conflict"));

        let ok = dispatch_opcode("hm_switch_gate", "/etc/nixos", "nixos", SyncState::Synced);
        assert!(ok.allowed);
        assert!(ok.resolved_command.contains("/etc/nixos#nixos"));
    }
}
