use nixdock_lib::migrate;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use walkdir::WalkDir;

fn hash_dir(dir: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .to_string();
            let bytes = fs::read(entry.path()).unwrap();
            let mut h = Sha256::new();
            h.update(&bytes);
            map.insert(rel, hex::encode(h.finalize()));
        }
    }
    map
}

#[test]
fn e2e_multi_flake_migration_preserves_comments_and_originals() {
    let base = Path::new("/tmp/avalaunch-migration-test");
    let _ = fs::remove_dir_all(base);

    let sys_dir = base.join("sources/sys-flake");
    let home_dir = base.join("sources/home-flake");
    let app_dir = base.join("sources/app-flake");
    let target_ws = base.join("unified-workspace");

    fs::create_dir_all(sys_dir.join("modules")).unwrap();
    fs::create_dir_all(home_dir.join("modules")).unwrap();
    fs::create_dir_all(&app_dir).unwrap();

    let sys_flake = r#"# System flake block comment
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    utils.url = "github:numtide/flake-utils"; # inline utils comment
  };
  outputs = { self, nixpkgs, ... }: {
    nixosConfigurations.host = {};
  };
}
"#;
    let sys_net = r#"# Network module comment
{ pkgs, ... }: {
  networking.hostName = "avalaunch-box"; # inline host comment
}
"#;

    let home_flake = r#"# Home Manager flake block comment
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    utils.url = "github:hercules-ci/flake-parts"; # colliding utils
  };
  outputs = { self, nixpkgs, ... }: {
    homeConfigurations.user = {};
  };
}
"#;
    let home_shell = r#"# Zsh module comment
{ pkgs, ... }: {
  programs.zsh.enable = true; # inline zsh comment
}
"#;

    let app_flake = r#"# Standalone app flake block comment
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }: {
    apps.x86_64-linux.default = {}; # inline app comment
    devShells.x86_64-linux.default = {};
  };
}
"#;

    fs::write(sys_dir.join("flake.nix"), sys_flake).unwrap();
    fs::write(sys_dir.join("modules/net.nix"), sys_net).unwrap();
    fs::write(home_dir.join("flake.nix"), home_flake).unwrap();
    fs::write(home_dir.join("modules/shell.nix"), home_shell).unwrap();
    fs::write(app_dir.join("flake.nix"), app_flake).unwrap();

    // Snapshot original hashes
    let snap_sys = hash_dir(&sys_dir);
    let snap_home = hash_dir(&home_dir);
    let snap_app = hash_dir(&app_dir);

    let manifest = migrate::migrate_flakes_to_workspace(
        vec![
            sys_dir.to_string_lossy().to_string(),
            home_dir.to_string_lossy().to_string(),
            app_dir.to_string_lossy().to_string(),
        ],
        target_ws.to_string_lossy().to_string(),
    )
    .expect("migration should succeed");

    // 1. Originals are byte-for-byte unchanged
    assert_eq!(snap_sys, hash_dir(&sys_dir), "sys-flake must be untouched");
    assert_eq!(snap_home, hash_dir(&home_dir), "home-flake must be untouched");
    assert_eq!(snap_app, hash_dir(&app_dir), "app-flake must be untouched");

    // 2. Comments preserved verbatim
    let mig_net = fs::read_to_string(target_ws.join("modules/system/sys-flake/modules/net.nix")).unwrap();
    assert!(mig_net.contains("# Network module comment"));
    assert!(mig_net.contains("# inline host comment"));

    let mig_shell = fs::read_to_string(target_ws.join("modules/home/home-flake/modules/shell.nix")).unwrap();
    assert!(mig_shell.contains("# Zsh module comment"));
    assert!(mig_shell.contains("# inline zsh comment"));

    let mig_app = fs::read_to_string(target_ws.join("projects/app-flake/flake.nix")).unwrap();
    assert!(mig_app.contains("# Standalone app flake block comment"));
    assert!(mig_app.contains("# inline app comment"));

    // 3. generated-imports.nix excludes all flake.nix and passes nix-instantiate --parse
    let gen_imports = fs::read_to_string(target_ws.join("generated-imports.nix")).unwrap();
    assert!(!gen_imports.contains("flake.nix"));
    assert!(gen_imports.contains("./modules/system/sys-flake/modules/net.nix"));
    assert!(gen_imports.contains("./modules/home/home-flake/modules/shell.nix"));
    assert!(manifest.parse_ok, "unified workspace must pass nix-instantiate --parse");

    let parse_root = Command::new("nix-instantiate")
        .args(["--parse"])
        .arg(target_ws.join("flake.nix"))
        .output()
        .unwrap();
    assert!(parse_root.status.success());

    // 4. Input collision flagged and resolved
    assert!(
        manifest.collisions.iter().any(|c| c.input_name == "utils"),
        "expected 'utils' input collision to be recorded"
    );

    // 5. MIGRATION_MANIFEST.json exists
    assert!(target_ws.join("MIGRATION_MANIFEST.json").exists());

    let _ = fs::remove_dir_all(base);
}
