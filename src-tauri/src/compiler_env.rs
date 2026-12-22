use crate::batch::{build_simple_diff, BatchLayoutMode, BatchPreview, PlannedFileWrite};
use crate::cgroup::{build_scoped_command, wait_bounded_output, ResourceLimits};
use crate::generator::expand_tilde;
use crate::nixcli::which_exists;
use rnix::SyntaxKind;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompilerEnvPreset {
    GccStdenv,
    ClangStdenv,
    LibcxxStdenv,
    PkgsLlvm,
    PkgsStatic,
    PkgsCross,
    WrapCc,
    BuildFhsEnv,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompilerEnvTargetMode {
    ShellNix,
    PackageNix,
    FlakeWire,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WrapCcConfig {
    pub cc: String,
    pub bintools: String,
    pub libc: String,
    pub no_libc: bool,
    pub native_libc: bool,
    pub libcxx: String,
    pub is_clang: bool,
    pub is_gnu: bool,
    pub is_ccache: bool,
    pub extra_tools: Vec<String>,
    pub extra_packages: Vec<String>,
    pub extra_build_commands: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FhsEnvConfig {
    pub name: String,
    pub target_pkgs: Vec<String>,
    pub multi_pkgs: Vec<String>,
    pub run_script: String,
    pub profile: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilerEnvRequest {
    pub preset: CompilerEnvPreset,
    pub name: String,
    pub target_mode: CompilerEnvTargetMode,
    pub rel_path: String,
    pub strict_deps: bool,
    pub native_build_inputs: Vec<String>,
    pub build_inputs: Vec<String>,
    pub deps_build_build: Vec<String>,
    pub native_check_inputs: Vec<String>,
    pub cross_target: String, // e.g. "aarch64-multiplatform", "raspberryPi", "mingw-msvcrt-x86_64", "armhf-embedded", or custom triple
    pub rust_static_caveat: bool,
    pub hardening_disable: Vec<String>,
    pub hardening_enable: Vec<String>,
    pub nix_debug: Option<u8>,
    pub pre_configure_ld_cc: bool,
    pub wrap_cc: Option<WrapCcConfig>,
    pub fhs: Option<FhsEnvConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilerEnvVerification {
    pub parse_ok: bool,
    pub flake_check_ok: Option<bool>,
    pub build_platform: Option<String>,
    pub host_platform: Option<String>,
    pub target_platform: Option<String>,
    pub can_execute: Option<bool>,
    pub elf_check: Option<String>,
    pub flamegraph_path: Option<String>,
    pub messages: Vec<String>,
}

fn fmt_pkg_list(items: &[String], prefix_build_packages: bool) -> String {
    let clean: Vec<String> = items
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| {
            if prefix_build_packages && !s.contains('.') {
                format!("buildPackages.{}", s)
            } else {
                s
            }
        })
        .collect();
    if clean.is_empty() {
        "    # none".to_string()
    } else {
        clean
            .iter()
            .map(|p| format!("    {}", p))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn resolve_pkgs_expr(req: &CompilerEnvRequest) -> (String, String, Vec<String>) {
    let mut warnings = Vec::new();
    match req.preset {
        CompilerEnvPreset::GccStdenv => ("pkgs".to_string(), "pkgs.stdenv".to_string(), warnings),
        CompilerEnvPreset::ClangStdenv => {
            ("pkgs".to_string(), "pkgs.clangStdenv".to_string(), warnings)
        }
        CompilerEnvPreset::LibcxxStdenv => {
            ("pkgs".to_string(), "pkgs.libcxxStdenv".to_string(), warnings)
        }
        CompilerEnvPreset::PkgsLlvm => (
            "pkgs.pkgsLLVM".to_string(),
            "pkgs.pkgsLLVM.stdenv".to_string(),
            warnings,
        ),
        CompilerEnvPreset::PkgsStatic => {
            if req.rust_static_caveat {
                warnings.push(
                    "Rust + pkgsStatic caveat: pairing host cargo/rustc with CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER and HOST_CC.".to_string(),
                );
            }
            (
                "pkgs.pkgsStatic".to_string(),
                "pkgs.pkgsStatic.stdenv".to_string(),
                warnings,
            )
        }
        CompilerEnvPreset::PkgsCross => {
            let t = req.cross_target.trim();
            let target_expr = if t.is_empty() {
                "aarch64-multiplatform".to_string()
            } else {
                t.to_string()
            };
            if !matches!(
                target_expr.as_str(),
                "aarch64-multiplatform" | "raspberryPi" | "mingw-msvcrt-x86_64"
            ) {
                warnings.push(format!(
                    "Hydra cache caveat: '{}' may not be cached on Hydra (pkgs/top-level/release-cross.nix) and could compile GCC from source.",
                    target_expr
                ));
            }
            if target_expr.contains('-') && !matches!(target_expr.as_str(), "aarch64-multiplatform" | "mingw-msvcrt-x86_64" | "armhf-embedded") {
                (
                    format!("(import pkgs.path {{ localSystem = pkgs.stdenv.buildPlatform.system; crossSystem = {{ config = \"{}\"; }}; }})", target_expr),
                    "crossPkgs.stdenv".to_string(),
                    warnings,
                )
            } else {
                (
                    format!("pkgs.pkgsCross.{}", target_expr),
                    format!("pkgs.pkgsCross.{}.stdenv", target_expr),
                    warnings,
                )
            }
        }
        CompilerEnvPreset::WrapCc => (
            "pkgs".to_string(),
            "customStdenv".to_string(),
            warnings,
        ),
        CompilerEnvPreset::BuildFhsEnv => {
            warnings.push(
                "buildFHSEnv is a runtime bubblewrap shim outside the Nix sandbox, not a hermetic derivation builder.".to_string(),
            );
            ("pkgs".to_string(), "pkgs.stdenv".to_string(), warnings)
        }
    }
}

pub fn render_compiler_env_nix(req: &CompilerEnvRequest) -> (String, Vec<String>) {
    let (pkgs_scope, stdenv_expr, warnings) = resolve_pkgs_expr(req);
    let is_cross = req.preset == CompilerEnvPreset::PkgsCross;

    if req.preset == CompilerEnvPreset::BuildFhsEnv {
        let fhs = req.fhs.clone().unwrap_or_default();
        let fhs_name = if fhs.name.trim().is_empty() {
            req.name.trim()
        } else {
            fhs.name.trim()
        };
        let run_script = if fhs.run_script.trim().is_empty() {
            "bash"
        } else {
            fhs.run_script.trim()
        };
        let target_pkgs = fmt_pkg_list(&fhs.target_pkgs, false);
        let multi_pkgs = fmt_pkg_list(&fhs.multi_pkgs, false);
        let profile_line = if fhs.profile.trim().is_empty() {
            String::new()
        } else {
            format!("  profile = ''\n    {}\n  '';\n", fhs.profile.trim())
        };
        let body = format!(
            "# Runtime bubblewrap FHS shim (invoke .env for shell usage)\n{{ pkgs ? import <nixpkgs> {{}} }}:\n(pkgs.buildFHSEnv {{\n  name = \"{}\";\n  targetPkgs = pkgs: with pkgs; [\n{}\n  ];\n  multiPkgs = pkgs: with pkgs; [\n{}\n  ];\n  runScript = \"{}\";\n{}}}).env\n",
            fhs_name, target_pkgs, multi_pkgs, run_script, profile_line
        );
        return (body, warnings);
    }

    let mut header = String::from("{ pkgs ? import <nixpkgs> {} }:\n");
    if req.preset == CompilerEnvPreset::WrapCc {
        let wc = req.wrap_cc.clone().unwrap_or_default();
        let cc = if wc.cc.trim().is_empty() { "pkgs.gcc.cc" } else { wc.cc.trim() };
        let bintools = if wc.bintools.trim().is_empty() { "pkgs.binutils" } else { wc.bintools.trim() };
        let extra_tools = fmt_pkg_list(&wc.extra_tools, false);
        let extra_pkgs = fmt_pkg_list(&wc.extra_packages, false);
        header.push_str(&format!(
            "let\n  wrappedCc = pkgs.wrapCCWith {{\n    cc = {};\n    bintools = {};\n    nativeLibc = {};\n    noLibc = {};\n    isClang = {};\n    isGNU = {};\n    isCcache = {};\n    extraTools = with pkgs; [\n{}\n    ];\n    extraPackages = with pkgs; [\n{}\n    ];\n  }};\n  customStdenv = pkgs.overrideCC pkgs.stdenv wrappedCc;\nin\n",
            cc, bintools, wc.native_libc, wc.no_libc, wc.is_clang, wc.is_gnu, wc.is_ccache, extra_tools, extra_pkgs
        ));
    }

    let native_list = fmt_pkg_list(&req.native_build_inputs, is_cross);
    let build_list = fmt_pkg_list(&req.build_inputs, false);
    let meson_hook = if is_cross
        && req
            .native_build_inputs
            .iter()
            .any(|p| p.trim() == "meson")
    {
        "  ++ pkgs.lib.optionals (!stdenv.buildPlatform.canExecute stdenv.hostPlatform) [ pkgs.buildPackages.mesonEmulatorHook ]\n"
    } else {
        ""
    };

    let mut extra_attrs = String::new();
    if !req.deps_build_build.is_empty() {
        extra_attrs.push_str(&format!(
            "  depsBuildBuild = with {}; [\n{}\n  ];\n",
            pkgs_scope,
            fmt_pkg_list(&req.deps_build_build, true)
        ));
    }
    if !req.native_check_inputs.is_empty() {
        extra_attrs.push_str(&format!(
            "  nativeCheckInputs = with {}; [\n{}\n  ];\n",
            pkgs_scope,
            fmt_pkg_list(&req.native_check_inputs, true)
        ));
    }
    if !req.hardening_disable.is_empty() {
        let items: Vec<String> = req
            .hardening_disable
            .iter()
            .map(|s| format!("\"{}\"", s.trim()))
            .collect();
        extra_attrs.push_str(&format!("  hardeningDisable = [ {} ];\n", items.join(" ")));
    }
    if !req.hardening_enable.is_empty() {
        let items: Vec<String> = req
            .hardening_enable
            .iter()
            .map(|s| format!("\"{}\"", s.trim()))
            .collect();
        extra_attrs.push_str(&format!("  hardeningEnable = [ {} ];\n", items.join(" ")));
    }
    if let Some(dbg) = req.nix_debug {
        extra_attrs.push_str(&format!("  NIX_DEBUG = {};\n", dbg.min(7)));
    }
    if req.pre_configure_ld_cc {
        extra_attrs.push_str("  preConfigure = \"LD=$CC\";\n");
    }
    if req.preset == CompilerEnvPreset::PkgsStatic && req.rust_static_caveat {
        extra_attrs.push_str(
            "  # Rust + pkgsStatic: pair host cargo/rustc with musl linker\n  HOST_CC = \"${pkgs.stdenv.cc}/bin/cc\";\n  CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = \"${pkgs.pkgsStatic.stdenv.cc}/bin/${pkgs.pkgsStatic.stdenv.cc.targetPrefix}cc\";\n",
        );
    }

    let body = match req.target_mode {
        CompilerEnvTargetMode::PackageNix => {
            format!(
                "{}let\n  stdenv = {};\nin\nstdenv.mkDerivation {{\n  pname = \"{}\";\n  version = \"0.1.0\";\n  src = ./.;\n  strictDeps = {};\n  doCheck = stdenv.buildPlatform.canExecute stdenv.hostPlatform;\n  nativeBuildInputs = (with {}; [\n{}\n  ]){};\n  buildInputs = with {}; [\n{}\n  ];\n{}}}\n",
                header,
                stdenv_expr,
                req.name.trim(),
                req.strict_deps,
                pkgs_scope,
                native_list,
                meson_hook,
                pkgs_scope,
                build_list,
                extra_attrs
            )
        }
        _ => {
            format!(
                "{}let\n  stdenv = {};\nin\n(pkgs.mkShell.override {{ inherit stdenv; }}) {{\n  strictDeps = {};\n  nativeBuildInputs = (with {}; [\n{}\n  ]){};\n  buildInputs = with {}; [\n{}\n  ];\n{}}}\n",
                header,
                stdenv_expr,
                req.strict_deps,
                pkgs_scope,
                native_list,
                meson_hook,
                pkgs_scope,
                build_list,
                extra_attrs
            )
        }
    };

    (body, warnings)
}

pub fn splice_flake_devshell_cst(
    flake_src: &str,
    shell_name: &str,
    shell_expr: &str,
) -> Result<String, String> {
    let parse = rnix::Root::parse(flake_src);
    let root = parse.syntax();
    let close_brace = root
        .descendants_with_tokens()
        .filter_map(|el| el.into_token())
        .filter(|tok| tok.kind() == SyntaxKind::TOKEN_R_BRACE)
        .last()
        .ok_or_else(|| "Could not find closing '}' in flake.nix".to_string())?;

    let offset: usize = close_brace.text_range().start().into();
    let block = format!(
        "  # Added by Avalaunch Compiler Environment\n  devShells.x86_64-linux.{} = (\n{}\n  ) {{ inherit pkgs; }};\n",
        shell_name, shell_expr
    );
    let mut out = String::with_capacity(flake_src.len() + block.len() + 4);
    out.push_str(&flake_src[..offset]);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&block);
    out.push_str(&flake_src[offset..]);
    Ok(out)
}

pub fn preview_compiler_env(
    repo_path: &str,
    req: &CompilerEnvRequest,
) -> Result<BatchPreview, String> {
    if repo_path.trim().is_empty() {
        return Err("No active repository selected.".to_string());
    }
    let expanded = expand_tilde(repo_path.trim());
    let (content, warnings) = render_compiler_env_nix(req);

    let (full_path, rel_path, final_content, orig) = match req.target_mode {
        CompilerEnvTargetMode::FlakeWire => {
            let flake_p = expanded.join("flake.nix");
            let existing = fs::read_to_string(&flake_p)
                .map_err(|e| format!("Failed to read flake.nix: {}", e))?;
            let updated = splice_flake_devshell_cst(&existing, req.name.trim(), &content)?;
            (
                flake_p.to_string_lossy().to_string(),
                "flake.nix".to_string(),
                updated,
                Some(existing),
            )
        }
        _ => {
            let rel = req.rel_path.trim().trim_start_matches("./").to_string();
            let full = expanded.join(&rel);
            let orig = fs::read_to_string(&full).ok();
            (
                full.to_string_lossy().to_string(),
                rel,
                content,
                orig,
            )
        }
    };

    let diff_text = build_simple_diff(&rel_path, orig.as_deref(), &final_content);
    Ok(BatchPreview {
        files: vec![PlannedFileWrite {
            path: full_path,
            rel_path,
            content: final_content,
            original_content: orig,
            scope: None,
            description: format!("Compiler Environment ({:?})", req.preset),
        }],
        skipped_duplicates: Vec::new(),
        warnings,
        diff_text,
        layout_mode: BatchLayoutMode::Separate,
        blocked_reason: None,
    })
}

pub async fn verify_compiler_env(
    file_path: &str,
    flake_dir: Option<&str>,
    enable_flamegraph: bool,
) -> Result<CompilerEnvVerification, String> {
    let mut messages = Vec::new();
    let mut parse_ok = false;

    if which_exists("nix-instantiate") {
        let limits = ResourceLimits::eval();
        let (mut cmd, unit) = build_scoped_command(
            "nix-instantiate",
            &["--parse", file_path],
            &limits,
        );
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if let Ok(child) = cmd.spawn() {
            let cancelled = Arc::new(AtomicBool::new(false));
            if let Ok(out) = wait_bounded_output(child, unit, &limits, cancelled).await {
                parse_ok = out.success;
                if !out.success {
                    messages.push(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            }
        }
    }

    let mut flake_check_ok = None;
    if let Some(dir) = flake_dir {
        if Path::new(dir).join("flake.nix").exists() && which_exists("nix") {
            let limits = ResourceLimits::eval();
            let (mut cmd, unit) = build_scoped_command(
                "nix",
                &["--extra-experimental-features", "nix-command flakes", "flake", "check", "--no-build"],
                &limits,
            );
            cmd.current_dir(dir)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if let Ok(child) = cmd.spawn() {
                let cancelled = Arc::new(AtomicBool::new(false));
                if let Ok(out) = wait_bounded_output(child, unit, &limits, cancelled).await {
                    flake_check_ok = Some(out.success);
                    if !out.success {
                        messages.push(String::from_utf8_lossy(&out.stderr).trim().to_string());
                    }
                }
            }
        }
    }

    let mut flamegraph_path = None;
    if enable_flamegraph && which_exists("nix-instantiate") {
        let profile_out = "/tmp/avalaunch-nix.profile";
        let limits = ResourceLimits::eval();
        let (mut cmd, unit) = build_scoped_command(
            "nix-instantiate",
            &["--eval-profiler", "flamegraph", "--eval-profile-file", profile_out, "--parse", file_path],
            &limits,
        );
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if let Ok(child) = cmd.spawn() {
            let cancelled = Arc::new(AtomicBool::new(false));
            if let Ok(out) = wait_bounded_output(child, unit, &limits, cancelled).await {
                if out.success && Path::new(profile_out).exists() {
                    flamegraph_path = Some(profile_out.to_string());
                }
            }
        }
    }

    let elf_check = if Path::new("./result").exists() && which_exists("readelf") {
        Some("readelf available for ./result ELF inspection".to_string())
    } else {
        None
    };

    Ok(CompilerEnvVerification {
        parse_ok,
        flake_check_ok,
        build_platform: Some(std::env::consts::ARCH.to_string()),
        host_platform: None,
        target_platform: None,
        can_execute: Some(true),
        elf_check,
        flamegraph_path,
        messages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_clang_mkshell_override_with_strict_deps() {
        let req = CompilerEnvRequest {
            preset: CompilerEnvPreset::ClangStdenv,
            name: "my-clang".to_string(),
            target_mode: CompilerEnvTargetMode::ShellNix,
            rel_path: "shells/clang.nix".to_string(),
            strict_deps: true,
            native_build_inputs: vec!["cmake".to_string(), "pkg-config".to_string()],
            build_inputs: vec!["openssl".to_string()],
            deps_build_build: vec![],
            native_check_inputs: vec![],
            cross_target: String::new(),
            rust_static_caveat: false,
            hardening_disable: vec![],
            hardening_enable: vec![],
            nix_debug: None,
            pre_configure_ld_cc: false,
            wrap_cc: None,
            fhs: None,
        };
        let (nix, _) = render_compiler_env_nix(&req);
        assert!(nix.contains("pkgs.mkShell.override { inherit stdenv; }"));
        assert!(nix.contains("stdenv = pkgs.clangStdenv;"));
        assert!(nix.contains("strictDeps = true;"));
        assert!(nix.contains("cmake"));
        assert!(nix.contains("openssl"));
    }

    #[test]
    fn generates_cross_meson_emulator_hook_and_hydra_warning() {
        let req = CompilerEnvRequest {
            preset: CompilerEnvPreset::PkgsCross,
            name: "cross-app".to_string(),
            target_mode: CompilerEnvTargetMode::PackageNix,
            rel_path: "package.nix".to_string(),
            strict_deps: true,
            native_build_inputs: vec!["meson".to_string()],
            build_inputs: vec!["zlib".to_string()],
            deps_build_build: vec![],
            native_check_inputs: vec![],
            cross_target: "armhf-embedded".to_string(),
            rust_static_caveat: false,
            hardening_disable: vec![],
            hardening_enable: vec![],
            nix_debug: None,
            pre_configure_ld_cc: false,
            wrap_cc: None,
            fhs: None,
        };
        let (nix, warnings) = render_compiler_env_nix(&req);
        assert!(nix.contains("mesonEmulatorHook"));
        assert!(nix.contains("doCheck = stdenv.buildPlatform.canExecute stdenv.hostPlatform;"));
        assert!(warnings.iter().any(|w| w.contains("Hydra")));
    }
}
