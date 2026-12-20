use crate::models::{NixModule, Scope, TemplateKind, TemplateRequest, TemplateResult};
use crate::nixcli::{parse_check, which_exists};
use crate::scanner::format_system_time;
use std::fs;
use std::path::Path;

pub fn render_template(req: &TemplateRequest) -> String {
    let clean_pkgs: Vec<String> = req
        .packages
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let pkg_lines = if clean_pkgs.is_empty() {
        "    # hello".to_string()
    } else {
        clean_pkgs
            .iter()
            .map(|p| format!("    {}", p))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let cat = if req.category.trim().is_empty() {
        "General"
    } else {
        req.category.trim()
    };
    let desc = if req.description.trim().is_empty() {
        req.name.trim()
    } else {
        req.description.trim()
    };

    match req.kind {
        TemplateKind::HomeModule => format!(
            "# @name: {}\n# @category: {}\n# @desc: {}\n# @scope: home\n{{ pkgs, ... }}:\n{{\n  home.packages = with pkgs; [\n{}\n  ];\n}}\n",
            req.name.trim(),
            cat,
            desc,
            pkg_lines
        ),
        TemplateKind::SystemModule => format!(
            "# @name: {}\n# @category: {}\n# @desc: {}\n# @scope: system\n{{ config, pkgs, ... }}:\n{{\n  environment.systemPackages = with pkgs; [\n{}\n  ];\n}}\n",
            req.name.trim(),
            cat,
            desc,
            pkg_lines
        ),
        TemplateKind::DevShell => format!(
            "# @name: {}\n# @category: {}\n# @desc: {}\n# @scope: system\n{{ pkgs ? import <nixpkgs> {{}} }}:\npkgs.mkShell {{\n  packages = with pkgs; [\n{}\n  ];\n}}\n",
            req.name.trim(),
            cat,
            desc,
            pkg_lines
        ),
        TemplateKind::StandaloneFlake => format!(
            "# @name: {}\n# @category: {}\n# @desc: {}\n# @scope: system\n# Wired to root flake.lock (do not generate a per-app flake.lock)\n{{\n  description = \"{}\";\n\n  inputs = {{\n    nixpkgs.url = \"github:NixOS/nixpkgs/nixos-unstable\";\n  }};\n\n  outputs = {{ self, nixpkgs }}:\n    let\n      system = \"x86_64-linux\";\n      pkgs = import nixpkgs {{ inherit system; }};\n    in\n    {{\n      devShells.${{system}}.default = pkgs.mkShell {{\n        packages = with pkgs; [\n{}\n        ];\n      }};\n    }};\n}}\n",
            req.name.trim(),
            cat,
            desc,
            desc,
            pkg_lines
        ),
    }
}

pub async fn create_from_template(
    repo_path: &str,
    req: TemplateRequest,
) -> Result<TemplateResult, String> {
    if repo_path.trim().is_empty() {
        return Err("No repository selected.".to_string());
    }
    let rel_path = req
        .rel_path
        .trim()
        .trim_start_matches("./")
        .replace('\\', "/");
    if rel_path.is_empty() || !rel_path.ends_with(".nix") {
        return Err("Path must end with .nix (e.g. apps/my-tool.nix)".to_string());
    }

    let full = Path::new(repo_path).join(&rel_path);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {}", e))?;
    }

    let content = render_template(&req);
    fs::write(&full, &content).map_err(|e| format!("Failed to write {}: {}", rel_path, e))?;

    let syntax_errors = if which_exists("nix-instantiate") {
        parse_check(&full.to_string_lossy()).await.unwrap_or_default()
    } else {
        Vec::new()
    };

    let meta = fs::metadata(&full).ok();
    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(content.len() as u64);
    let modified_at = meta
        .and_then(|m| m.modified().ok())
        .map(format_system_time)
        .unwrap_or_else(|| "-".to_string());

    let scope = match req.kind {
        TemplateKind::HomeModule => Scope::Home,
        _ => Scope::System,
    };

    let is_flake = rel_path.ends_with("flake.nix");
    let kind = match req.kind {
        TemplateKind::HomeModule => "home".to_string(),
        TemplateKind::SystemModule => "system".to_string(),
        TemplateKind::DevShell | TemplateKind::StandaloneFlake => "project".to_string(),
    };

    let module = NixModule {
        id: rel_path.clone(),
        path: full.to_string_lossy().to_string(),
        rel_path,
        name: req.name.trim().to_string(),
        category: if req.category.trim().is_empty() {
            "General".to_string()
        } else {
            req.category.trim().to_string()
        },
        description: req.description.trim().to_string(),
        scope,
        enabled: false,
        status: if syntax_errors.is_empty() {
            "Disabled".to_string()
        } else {
            "Error (Syntax)".to_string()
        },
        last_dry_build: "Not run".to_string(),
        error_line: syntax_errors.first().map(|e| e.line),
        error_message: syntax_errors.first().map(|e| e.message.clone()),
        size_bytes,
        modified_at,
        kind,
        has_flake_lock: false,
        has_git: false,
        is_flake,
        writable: true,
    };

    Ok(TemplateResult {
        module,
        content,
        syntax_errors,
    })
}
