//! Explicit override/overlay patch generator respecting fixed-point `prev`
//! consumption and NixOS module priority semantics (`mkDefault` = 1000,
//! standard = 100, `mkForce` = 50).

use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NixPriority {
    Default,
    Standard,
    Force,
}

impl NixPriority {
    pub fn value(self) -> u16 {
        match self {
            Self::Default => 1000,
            Self::Standard => 100,
            Self::Force => 50,
        }
    }

    pub fn wrap_expr(self, expr: &str) -> String {
        match self {
            Self::Default => format!("lib.mkDefault ({expr})"),
            Self::Standard => expr.to_string(),
            Self::Force => format!("lib.mkForce ({expr})"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowPatchRequest {
    pub kind: String, // "overlay" | "option_override"
    pub target_name: String,
    pub expr: String,
    pub priority: NixPriority,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowPatchPreview {
    pub patch_nix: String,
    pub syntax_ok: bool,
    pub validation_message: String,
    pub priority_value: u16,
}

/// Generates an explicit override or overlay Nix snippet.
/// Overlays always consume `prev.<pkg>` to avoid infinite fixed-point recursion.
pub fn generate_patch(req: &WorkflowPatchRequest) -> String {
    let wrapped = req.priority.wrap_expr(req.expr.trim());
    if req.kind == "overlay" {
        format!(
            "final: prev: {{\n  {name} = prev.{name}.overrideAttrs (old: {body});\n}}\n",
            name = req.target_name.trim(),
            body = req.expr.trim()
        )
    } else {
        format!(
            "{{ lib, ... }}:\n{{\n  {name} = {wrapped};\n}}\n",
            name = req.target_name.trim(),
            wrapped = wrapped
        )
    }
}

/// Validates a generated Nix snippet with `nix-instantiate --parse -` when
/// available, falling back to `rnix::Root::parse`.
pub fn preview_patch(req: &WorkflowPatchRequest) -> WorkflowPatchPreview {
    let patch_nix = generate_patch(req);
    let rnix_parsed = rnix::Root::parse(&patch_nix);
    if !rnix_parsed.errors().is_empty() {
        return WorkflowPatchPreview {
            patch_nix,
            syntax_ok: false,
            validation_message: rnix_parsed.errors()[0].to_string(),
            priority_value: req.priority.value(),
        };
    }

    let nix_check = Command::new("nix-instantiate")
        .args(["--parse", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn();

    match nix_check {
        Ok(mut child) => {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(patch_nix.as_bytes());
            }
            match child.wait_with_output() {
                Ok(out) if out.status.success() => WorkflowPatchPreview {
                    patch_nix,
                    syntax_ok: true,
                    validation_message: "Validated via rnix + nix-instantiate --parse".to_string(),
                    priority_value: req.priority.value(),
                },
                Ok(out) => WorkflowPatchPreview {
                    patch_nix,
                    syntax_ok: false,
                    validation_message: String::from_utf8_lossy(&out.stderr).trim().to_string(),
                    priority_value: req.priority.value(),
                },
                Err(e) => WorkflowPatchPreview {
                    patch_nix,
                    syntax_ok: false,
                    validation_message: format!("Failed to wait on nix-instantiate: {e}"),
                    priority_value: req.priority.value(),
                },
            }
        }
        Err(_) => WorkflowPatchPreview {
            patch_nix,
            syntax_ok: true,
            validation_message: "Validated via rnix CST parser".to_string(),
            priority_value: req.priority.value(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_uses_prev_and_priorities_match_nixos() {
        let req = WorkflowPatchRequest {
            kind: "overlay".to_string(),
            target_name: "hello".to_string(),
            expr: "{ doCheck = false; }".to_string(),
            priority: NixPriority::Force,
        };
        let nix = generate_patch(&req);
        assert!(nix.contains("prev.hello.overrideAttrs"));
        assert!(!nix.contains("final.hello"));

        let opt_default = generate_patch(&WorkflowPatchRequest {
            kind: "option_override".to_string(),
            target_name: "services.openssh.enable".to_string(),
            expr: "true".to_string(),
            priority: NixPriority::Default,
        });
        assert!(opt_default.contains("lib.mkDefault (true)"));
        assert_eq!(NixPriority::Default.value(), 1000);
        assert_eq!(NixPriority::Standard.value(), 100);
        assert_eq!(NixPriority::Force.value(), 50);
    }
}
