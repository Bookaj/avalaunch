use crate::batch::{BatchLayoutMode, BatchPreview};

/// Pluggable provider slot for future external CLI tools or Rust libraries.
#[derive(Debug, Clone)]
pub enum RefactorProvider {
    /// Not yet wired to an external tool; returns a safe preview stub.
    Placeholder,
    /// Future external binary executed inside `cgroup.rs`.
    ExternalCommand { binary: String, args: Vec<String> },
}

pub trait ModuleRefactorEngine: Send + Sync {
    /// Codename `snowman`: merge multiple small `.nix` modules into one larger module.
    fn merge_modules(
        &self,
        sources: &[String],
        target_path: &str,
    ) -> Result<BatchPreview, String>;

    /// Codename `snowpiercer`: split a large `.nix` module / `flake.nix` into smaller modules.
    fn atomize_module(
        &self,
        source_path: &str,
        out_dir: &str,
    ) -> Result<BatchPreview, String>;
}

pub struct ExperimentalStubEngine;

impl ModuleRefactorEngine for ExperimentalStubEngine {
    fn merge_modules(
        &self,
        sources: &[String],
        target_path: &str,
    ) -> Result<BatchPreview, String> {
        let mut diff_text = format!(
            "# [EXPERIMENTAL: Snowman (flake-merger)]\n# Provider slot ready for external tool integration.\n# Target: {}\n# Sources ({}):\n",
            target_path,
            sources.len()
        );
        for s in sources {
            diff_text.push_str(&format!("#   - {}\n", s));
        }
        Ok(BatchPreview {
            files: Vec::new(),
            skipped_duplicates: Vec::new(),
            warnings: vec![
                "Snowman (flake-merger) is an experimental placeholder slot; attach an external CLI/engine to apply merges."
                    .to_string(),
            ],
            diff_text,
            layout_mode: BatchLayoutMode::Combined,
            blocked_reason: Some("Experimental Snowman engine is not attached yet.".to_string()),
        })
    }

    fn atomize_module(
        &self,
        source_path: &str,
        out_dir: &str,
    ) -> Result<BatchPreview, String> {
        let diff_text = format!(
            "# [EXPERIMENTAL: Snowpiercer (flake-atomizer)]\n# Provider slot ready for external tool integration.\n# Source: {}\n# Output directory: {}\n",
            source_path, out_dir
        );
        Ok(BatchPreview {
            files: Vec::new(),
            skipped_duplicates: Vec::new(),
            warnings: vec![
                "Snowpiercer (flake-atomizer) is an experimental placeholder slot; attach an external CLI/engine to apply splits."
                    .to_string(),
            ],
            diff_text,
            layout_mode: BatchLayoutMode::Separate,
            blocked_reason: Some("Experimental Snowpiercer engine is not attached yet.".to_string()),
        })
    }
}
