use nixdock_lib::{flakehub, generator, nixcli, scanner};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

const SMOKE_DIR: &str = "/tmp/avalaunch-smoke-flake";

fn setup_smoke_flake() {
    let _ = fs::remove_dir_all(SMOKE_DIR);
    fs::create_dir_all(SMOKE_DIR).expect("create smoke dir");

    let flake_nix = r#"{
  description = "Avalaunch disposable smoke test flake";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      helloScript = pkgs.writeShellScriptBin "avalaunch-smoke" ''
        echo "AVALAUNCH_RUN_OK"
      '';
    in {
      packages.${system}.default = helloScript;
      apps.${system}.default = {
        type = "app";
        program = "${helloScript}/bin/avalaunch-smoke";
      };
      devShells.${system}.default = pkgs.mkShell {
        packages = [ pkgs.hello ];
      };
    };
}
"#;
    fs::write(Path::new(SMOKE_DIR).join("flake.nix"), flake_nix).expect("write flake.nix");

    let git_init = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(SMOKE_DIR)
        .output()
        .expect("git init");
    assert!(git_init.status.success(), "git init failed");

    let git_add = Command::new("git")
        .args(["add", "flake.nix"])
        .current_dir(SMOKE_DIR)
        .output()
        .expect("git add");
    assert!(git_add.status.success(), "git add failed");
}

#[tokio::test]
async fn smoke_test_real_flake_end_to_end() {
    setup_smoke_flake();

    // 1. Discovery & Classification
    let cancel = AtomicBool::new(false);
    let modules = scanner::auto_scan_default_roots(vec![SMOKE_DIR.to_string()], &cancel);
    let flake_mod = modules
        .iter()
        .find(|m| m.path == format!("{}/flake.nix", SMOKE_DIR))
        .expect("smoke flake.nix should be discovered");
    assert_eq!(flake_mod.kind, "project");
    assert!(flake_mod.has_git, "has_git should be true");
    assert!(flake_mod.writable, "writable should be true");
    println!(
        "[1] Discovery & Classification: PASS (kind={}, has_git={}, writable={})",
        flake_mod.kind, flake_mod.has_git, flake_mod.writable
    );

    // 2. Flake Check (--no-build)
    let check_out = Command::new("nix")
        .args(["flake", "check", "--no-build"])
        .current_dir(SMOKE_DIR)
        .output()
        .expect("nix flake check");
    assert!(
        check_out.status.success(),
        "nix flake check failed: {}",
        String::from_utf8_lossy(&check_out.stderr)
    );
    println!("[2] Flake Check: PASS (exit 0)");

    // 3. Run (Real Execution: local path & path: URI)
    for target in [SMOKE_DIR, &format!("path:{}", SMOKE_DIR)] {
        let run_out = Command::new("nix")
            .args(["run", target])
            .output()
            .expect("nix run");
        let stdout = String::from_utf8_lossy(&run_out.stdout);
        assert!(
            run_out.status.success() && stdout.contains("AVALAUNCH_RUN_OK"),
            "nix run {} failed: stdout={}, stderr={}",
            target,
            stdout,
            String::from_utf8_lossy(&run_out.stderr)
        );
    }
    println!("[3] Run (nix run): PASS (captured AVALAUNCH_RUN_OK for both path and path: URI)");

    // 4. generated-imports.nix Scoping & Parse
    let gen_content = generator::write_generated_imports(SMOKE_DIR, &modules)
        .expect("write_generated_imports should succeed");
    assert!(!gen_content.contains("flake.nix"));
    assert!(!gen_content.contains("./~"));
    assert!(!gen_content.contains(".//"));
    println!("[4] generated-imports.nix Scoping & Parse: PASS");

    // 5. Failure Path Verification (broken.nix)
    let broken_path = Path::new(SMOKE_DIR).join("broken.nix");
    fs::write(&broken_path, "{\n  broken = ;\n}\n").expect("write broken.nix");
    let parse_errs = nixcli::parse_check(broken_path.to_str().unwrap())
        .await
        .expect("parse_check should return structured errors");
    assert!(
        !parse_errs.is_empty(),
        "Expected structured syntax error for broken.nix"
    );
    println!(
        "[5] Failure Path (broken.nix): PASS (phase={}, msg={})",
        parse_errs[0].phase, parse_errs[0].message
    );

    // 6. Search Packages & FlakeHub Catalog
    let pkgs = nixcli::search_nixpkgs("hello")
        .await
        .expect("search_nixpkgs should succeed");
    assert!(!pkgs.is_empty());
    println!(
        "[6a] search_nixpkgs('hello'): PASS (first 3: {:?})",
        pkgs.iter().take(3).map(|p| &p.pname).collect::<Vec<_>>()
    );

    let fh = flakehub::search_flakehub("nix")
        .await
        .expect("search_flakehub should succeed");
    assert!(!fh.is_empty());
    println!(
        "[6b] search_flakehub('nix'): PASS (first 3: {:?})",
        fh.iter().take(3).map(|f| &f.full_name).collect::<Vec<_>>()
    );

    // Cleanup
    let _ = fs::remove_dir_all(SMOKE_DIR);
}

#[tokio::test]
async fn smoke_test_config_only_flake_capability() {
    let cfg_dir = "/tmp/avalaunch-config-only-flake";
    let _ = fs::remove_dir_all(cfg_dir);
    fs::create_dir_all(cfg_dir).unwrap();
    fs::write(
        Path::new(cfg_dir).join("flake.nix"),
        r#"{
  outputs = { self }: {
    nixosConfigurations.myhost = {
      config = {};
    };
  };
}
"#,
    )
    .unwrap();

    let cap = flakehub::inspect_flake_capabilities(&format!("path:{}", cfg_dir))
        .await
        .expect("inspect_flake_capabilities should succeed");
    assert!(!cap.runnable, "config-only flake must not be runnable");
    assert!(cap.is_config_only, "config-only flake must be flagged");
    assert_eq!(cap.label, "Config — Not directly runnable");
    println!("[Capability] Config-only flake: PASS ({})", cap.label);

    let _ = fs::remove_dir_all(cfg_dir);
}

#[test]
fn smoke_test_install_module_valid_and_broken() {
    let target_dir = "/tmp/avalaunch-install-target";
    let _ = fs::remove_dir_all(target_dir);
    fs::create_dir_all(Path::new(target_dir).join("apps/home")).unwrap();
    fs::write(
        Path::new(target_dir).join("flake.nix"),
        "{ outputs = { self }: {}; }\n",
    )
    .unwrap();

    let valid_mod = Path::new(target_dir).join("apps/home/ripgrep.nix");
    fs::write(&valid_mod, "{ pkgs, ... }: { home.packages = [ pkgs.ripgrep ]; }\n").unwrap();

    let res_ok = generator::stage_install_module(
        target_dir,
        valid_mod.to_str().unwrap(),
        nixdock_lib::models::Scope::Home,
    )
    .expect("stage_install_module should succeed");
    assert!(res_ok.success, "valid module should stage cleanly");
    assert!(res_ok.generated_content.contains("./apps/home/ripgrep.nix"));

    let before_broken = fs::read_to_string(Path::new(target_dir).join("generated-imports.nix")).unwrap();

    let broken_mod = Path::new(target_dir).join("apps/home/broken.nix");
    fs::write(&broken_mod, "{\n  broken = ;\n}\n").unwrap();

    let res_fail = generator::stage_install_module(
        target_dir,
        broken_mod.to_str().unwrap(),
        nixdock_lib::models::Scope::Home,
    )
    .expect("stage_install_module should return structured failure");
    assert!(!res_fail.success, "broken module must not succeed");
    assert!(!res_fail.errors.is_empty(), "broken module must report syntax error");
    assert_eq!(res_fail.errors[0].item, "broken.nix");

    let after_broken = fs::read_to_string(Path::new(target_dir).join("generated-imports.nix")).unwrap();
    assert_eq!(before_broken, after_broken, "generated-imports.nix must remain untouched on failure");

    println!("[Install Module] Valid + Broken guard: PASS (flagged {}, target intact)", res_fail.errors[0].item);
    let _ = fs::remove_dir_all(target_dir);
}

#[test]
fn smoke_test_launcher_profile_gc_root_and_desktop() {
    use nixdock_lib::launcher;
    use nixdock_lib::models::LaunchProfile;
    use std::collections::BTreeMap;

    let flake_dir = "/tmp/avalaunch-launcher-flake";
    let state_dir = Path::new("/tmp/avalaunch-launcher-state");
    let apps_dir = Path::new("/tmp/avalaunch-launcher-apps");
    let _ = fs::remove_dir_all(flake_dir);
    let _ = fs::remove_dir_all(state_dir);
    let _ = fs::remove_dir_all(apps_dir);

    fs::create_dir_all(flake_dir).unwrap();
    fs::write(
        Path::new(flake_dir).join("flake.nix"),
        r#"{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      app = pkgs.writeShellScriptBin "avalaunch-smoke" ''
        echo "AVALAUNCH_RUN_OK"
      '';
    in {
      packages.${system}.default = app;
      apps.${system}.default = {
        type = "app";
        program = "${app}/bin/avalaunch-smoke";
      };
    };
}
"#,
    )
    .unwrap();

    // 1. Save profile in state_dir (never inside flake_dir)
    let saved = launcher::save_launch_profile(
        state_dir,
        LaunchProfile {
            id: "smoke-app".to_string(),
            name: "Smoke App".to_string(),
            uri: format!("path:{}", flake_dir),
            attr: "default".to_string(),
            cwd: "/tmp".to_string(),
            args: vec![],
            env: BTreeMap::new(),
            allow_unfree: false,
            impure: false,
            status: "Cold (needs eval/download)".to_string(),
            last_error: None,
            gc_root_path: None,
            desktop_entry_path: None,
        },
    )
    .expect("save_launch_profile should succeed");
    assert!(state_dir.join("launch_profiles.json").exists());

    // 2. Run from /tmp -> AVALAUNCH_RUN_OK + GC root created
    let (ran, stdout) =
        launcher::run_launch_profile(state_dir, &saved.id).expect("run_launch_profile should succeed");
    assert!(stdout.contains("AVALAUNCH_RUN_OK"));
    assert_eq!(ran.status, "Cached / Ready");
    let gc_path = ran.gc_root_path.expect("gc_root_path should be set");
    assert!(Path::new(&gc_path).exists(), "GC root symlink must exist");

    // 3. Export .desktop shortcut and then remove it
    let exported = launcher::export_desktop_shortcut(state_dir, apps_dir, &saved.id, false)
        .expect("export_desktop_shortcut should succeed");
    let desktop_path = exported.desktop_entry_path.expect("desktop_entry_path should be set");
    let desktop_content = fs::read_to_string(&desktop_path).unwrap();
    assert!(desktop_content.contains("Type=Application"));
    assert!(desktop_content.contains("Name=Smoke App"));
    assert!(desktop_content.contains("Exec="));

    let removed = launcher::remove_desktop_shortcut(state_dir, &saved.id)
        .expect("remove_desktop_shortcut should succeed");
    assert!(removed.desktop_entry_path.is_none());
    assert!(!Path::new(&desktop_path).exists());

    println!("[Launcher] Profile + GC root + .desktop export/remove: PASS");

    let _ = fs::remove_dir_all(flake_dir);
    let _ = fs::remove_dir_all(state_dir);
    let _ = fs::remove_dir_all(apps_dir);
}
