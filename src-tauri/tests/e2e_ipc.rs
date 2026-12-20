use nixdock_lib::{flakehub, generator, nixcli, scanner, search};
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[test]
fn e2e_auto_scan_and_classification() {
    let cancel = AtomicBool::new(false);
    let modules = scanner::auto_scan_default_roots(vec![], &cancel);
    assert!(
        !modules.is_empty(),
        "Expected auto_scan_default_roots to discover at least one .nix file"
    );

    // Verify /etc/nixos read-only handling if present
    if let Some(etc_mod) = modules.iter().find(|m| m.path.starts_with("/etc/nixos/")) {
        let content = std::fs::read_to_string(&etc_mod.path).expect("Should read /etc/nixos file");
        assert!(!content.is_empty());
        // On non-root, /etc/nixos is read-only
        assert_eq!(etc_mod.kind, "system");
    }

    // Verify at least one project flake.nix is discovered
    let has_flake = modules.iter().any(|m| m.is_flake);
    assert!(has_flake, "Expected at least one flake.nix to be discovered");
}

#[tokio::test]
async fn e2e_search_packages_real_nix_cli() {
    let res = nixcli::search_nixpkgs("hello").await;
    let items = res.expect("nix search nixpkgs hello --json should succeed");
    assert!(
        !items.is_empty(),
        "Expected nix search nixpkgs hello to return real packages"
    );
    assert!(items.iter().any(|i| !i.pname.is_empty()));
}

#[tokio::test]
async fn e2e_flakehub_catalog_query() {
    // Either succeeds with real results or returns a real network/API error (never panics)
    match (
        flakehub::search_flakehub("").await,
        flakehub::search_flakehub("neovim").await,
    ) {
        (Ok(all_items), Ok(neovim_items)) => {
            println!(
                "FlakeHub returned {} default item(s), {} neovim item(s)",
                all_items.len(),
                neovim_items.len()
            );
            assert!(
                !neovim_items.is_empty(),
                "Expected FlakeHub search for 'neovim' to return results"
            );
            assert_ne!(
                all_items.first().map(|i| &i.full_name),
                neovim_items.first().map(|i| &i.full_name),
                "Expected FlakeHub search for 'neovim' to differ from unfiltered list"
            );
        }
        (Err(err), _) | (_, Err(err)) => {
            println!("FlakeHub returned real error (offline/rate-limit): {}", err);
        }
    }
}

#[test]
fn e2e_generated_imports_valid_nix_syntax() {
    let cancel = AtomicBool::new(false);
    let modules = scanner::auto_scan_default_roots(vec![], &cancel);
    let repo = env!("CARGO_MANIFEST_DIR")
        .strip_suffix("/src-tauri")
        .unwrap_or(env!("CARGO_MANIFEST_DIR"));

    let content = generator::build_generated_imports_content_for_repo(repo, &modules);
    assert!(!content.contains("./~"), "Invalid ./~ path in generated-imports.nix");
    assert!(!content.contains(".//"), "Invalid .// path in generated-imports.nix");

    let tmp = Path::new("/tmp/avalaunch_e2e_generated_imports.nix");
    std::fs::write(tmp, &content).unwrap();
    let out = std::process::Command::new("nix-instantiate")
        .args(["--parse", tmp.to_str().unwrap()])
        .output()
        .expect("nix-instantiate should run");
    let _ = std::fs::remove_file(tmp);
    assert!(
        out.status.success(),
        "nix-instantiate --parse failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[tokio::test]
async fn e2e_unified_search_obs_studio_and_options() {
    let res = search::unified_search("", "obs studio", &[], &[])
        .await
        .expect("unified_search should succeed");
    assert_eq!(res.normalized_slug, "obs-studio");

    let pkgs: Vec<_> = res
        .items
        .iter()
        .filter(|i| i.kind == "package")
        .collect();
    assert!(!pkgs.is_empty(), "Expected obs-studio package results");
    assert_eq!(
        pkgs[0].title, "obs-studio",
        "Expected obs-studio to rank #1 above plugins, got: {:?}",
        pkgs.iter().take(5).map(|p| &p.title).collect::<Vec<_>>()
    );

    let hm_opt = res
        .items
        .iter()
        .find(|i| i.kind == "hm_option" && i.title == "programs.obs-studio")
        .expect("Expected programs.obs-studio HM option");
    assert_eq!(hm_opt.run_ref.as_deref(), Some("nixpkgs#obs-studio"));

    let nixos_opt = res
        .items
        .iter()
        .find(|i| i.kind == "nixos_option" && i.title == "programs.obs-studio")
        .expect("Expected programs.obs-studio NixOS option");
    assert_eq!(nixos_opt.run_ref.as_deref(), Some("nixpkgs#obs-studio"));
}
