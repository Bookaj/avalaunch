use crate::models::{
    AppState, BisectResult, DetectedTools, DiffEntry, DryBuildResult, Generation, GitInfo, NixError,
    NixModule, RepoStatus, SearchResult,
};
use tauri::{AppHandle, Emitter};

pub fn init_mock_data(state: &AppState) {
    let mut files = state.mock_files.lock().unwrap();
    if !files.is_empty() {
        return;
    }

    let entries: Vec<(&str, &str, bool)> = vec![
        (
            "apps/system/docker.nix",
            "# @name: Docker\n# @category: Containers\n# @desc: Docker container runtime & rootless daemon\n# @scope: system\n{ config, pkgs, ... }:\n{\n  virtualisation.docker.enable = true;\n  virtualisation.docker.rootless = {\n    enable = true;\n    setSocketVariable = true;\n  };\n}\n",
            true,
        ),
        (
            "apps/system/virtualization.nix",
            "# @name: Virtualization\n# @category: System\n# @desc: Libvirtd and QEMU/KVM support\n# @scope: system\n{ config, pkgs, ... }:\n{\n  virtualisation.libvirtd.enable = true;\n  programs.virt-manager.enable = true;\n}\n",
            true,
        ),
        (
            "apps/home/neovim.nix",
            "# @name: Neovim\n# @category: Editors\n# @desc: Neovim with LSP and Treesitter\n# @scope: home\n{ pkgs, ... }:\n{\n  programs.neovim = {\n    enable = true;\n    defaultEditor = true;\n    viAlias = true;\n    vimAlias = true;\n  };\n}\n",
            true,
        ),
        (
            "apps/home/obs-studio.nix",
            "# @name: OBS Studio\n# @category: Multimedia\n# @desc: Screen recording and streaming studio\n# @scope: home\n{ pkgs, ... }:\n{\n  programs.obs-studio = {\n    enable = true;\n    plugins = with pkgs.obs-studio-plugins; [\n      wlrobs\n      obs-pipewire-audio-capture\n    ];\n  };\n}\n",
            false,
        ),
        (
            "apps/home/broken-tool.nix",
            "# @name: Broken Tool\n# @category: Utilities\n# @desc: Example module with an evaluation error\n# @scope: home\n{ pkgs, ... }:\n{\n  home.packages = with pkgs; [\n    ripgrep\n    fd\n  ];\n  # Intentional error on line 12:\n  programs.nonExistentOption.enable = true;\n}\n",
            true,
        ),
        (
            "apps/home/git.nix",
            "# @name: Git\n# @category: Development\n# @desc: Git configuration with delta diff\n# @scope: home\n{ pkgs, ... }:\n{\n  programs.git = {\n    enable = true;\n    delta.enable = true;\n  };\n}\n",
            true,
        ),
        (
            "apps/home/zsh.nix",
            "# @name: Zsh\n# @category: Shell\n# @desc: Zsh shell with starship prompt\n# @scope: home\n{ pkgs, ... }:\n{\n  programs.zsh.enable = true;\n  programs.starship.enable = true;\n}\n",
            true,
        ),
    ];

    let mut enabled_map = state.mock_enabled.lock().unwrap();
    for (path, content, en) in entries {
        files.insert(path.to_string(), content.to_string());
        enabled_map.insert(path.to_string(), en);
    }
}

pub fn mock_scan_modules(state: &AppState) -> Vec<NixModule> {
    init_mock_data(state);
    let files = state.mock_files.lock().unwrap();
    let enabled_map = state.mock_enabled.lock().unwrap();

    let mut modules: Vec<NixModule> = files
        .iter()
        .map(|(rel_path, content)| {
            let (name, category, description, scope) =
                crate::scanner::parse_header_metadata(content, rel_path);
            let enabled = *enabled_map.get(rel_path).unwrap_or(&false);
            let is_broken = rel_path.contains("broken-tool") && enabled;

            NixModule {
                id: rel_path.clone(),
                path: format!("~/nixos-config/{}", rel_path),
                rel_path: rel_path.clone(),
                name,
                category,
                description,
                scope,
                enabled,
                status: if is_broken {
                    "Error (Eval)".to_string()
                } else if enabled {
                    "OK".to_string()
                } else {
                    "Disabled".to_string()
                },
                last_dry_build: if is_broken {
                    "Failed".to_string()
                } else {
                    "Passed".to_string()
                },
                error_line: if is_broken { Some(12) } else { None },
                error_message: if is_broken {
                    Some("option `programs.nonExistentOption.enable' does not exist".to_string())
                } else {
                    None
                },
                size_bytes: content.len() as u64,
                modified_at: "2026-12-19 18:00:00".to_string(),
                kind: if scope == crate::models::Scope::Home {
                    "home".to_string()
                } else {
                    "system".to_string()
                },
                has_flake_lock: true,
                has_git: true,
                is_flake: rel_path.ends_with("flake.nix"),
                writable: true,
            }
        })
        .collect();

    modules.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    modules
}

pub fn mock_repo_status() -> RepoStatus {
    RepoStatus {
        path: "~/nixos-config".to_string(),
        name: "nixos-config".to_string(),
        branch: "main".to_string(),
        lock_status: "synced".to_string(),
        lock_modified_at: Some("2026-12-19 17:45:00".to_string()),
        git_dirty_count: 1,
        has_flake: true,
        has_lock: true,
    }
}

pub fn mock_git_info() -> GitInfo {
    GitInfo {
        status_porcelain: " M generated-imports.nix\n".to_string(),
        diff: "diff --git a/generated-imports.nix b/generated-imports.nix\n--- a/generated-imports.nix\n+++ b/generated-imports.nix\n@@ -1,5 +1,6 @@\n {\n   system = [\n     ./apps/system/docker.nix\n+    ./apps/system/virtualization.nix\n   ];\n }\n".to_string(),
        dirty_count: 1,
    }
}

pub fn mock_search(query: &str) -> Vec<SearchResult> {
    let q = query.to_lowercase();
    let catalog = vec![
        ("nixpkgs#firefox", "firefox", "132.0.2", "A web browser built from Firefox source tree"),
        ("nixpkgs#ripgrep", "ripgrep", "14.1.1", "A utility that combines the usability of The Silver Searcher with the raw speed of grep"),
        ("nixpkgs#vscode", "vscode", "1.95.2", "Open source source code editor developed by Microsoft"),
        ("nixpkgs#htop", "htop", "3.3.0", "An interactive process viewer"),
        ("nixpkgs#bat", "bat", "0.24.0", "A cat(1) clone with wings"),
        ("nixpkgs#alacritty", "alacritty", "0.14.0", "A cross-platform, GPU-accelerated terminal emulator"),
        ("nixpkgs#btop", "btop", "1.4.0", "A monitor of resources"),
        ("nixpkgs#tmux", "tmux", "3.5a", "Terminal multiplexer"),
    ];

    catalog
        .into_iter()
        .filter(|(attr, name, _, desc)| {
            q.is_empty()
                || attr.to_lowercase().contains(&q)
                || name.to_lowercase().contains(&q)
                || desc.to_lowercase().contains(&q)
        })
        .map(|(attr_path, pname, version, description)| SearchResult {
            attr_path: attr_path.to_string(),
            pname: pname.to_string(),
            version: version.to_string(),
            description: description.to_string(),
        })
        .collect()
}

pub async fn mock_dry_build(app: &AppHandle, state: &AppState) -> DryBuildResult {
    let modules = mock_scan_modules(state);
    let broken = modules.iter().find(|m| m.enabled && m.rel_path.contains("broken-tool"));

    let lines = vec![
        "[NixDock] Generating generated-imports.nix (single root flake.lock preserved)...",
        "[NixDock] Running: nh os build --dry ~/nixos-config",
        "building the system configuration...",
        "evaluating derivation 'nixos-system-workstation-24.11'...",
    ];
    for line in lines {
        let _ = app.emit("log-line", line.to_string());
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    }

    if let Some(b) = broken {
        let _ = app.emit(
            "log-line",
            format!("error: The option `programs.nonExistentOption' does not exist. Definition values: at {}:{}:3", b.rel_path, 12),
        );
        return DryBuildResult {
            success: false,
            module_hash: "mock-hash-fail".to_string(),
            errors: vec![NixError {
                item: "broken-tool.nix".to_string(),
                file: b.rel_path.clone(),
                phase: "Eval".to_string(),
                message: "The option `programs.nonExistentOption.enable' does not exist.".to_string(),
                line: 12,
            }],
            diffs: Vec::new(),
            summary: "Dry-build failed (1 error)".to_string(),
        };
    }

    let _ = app.emit("log-line", "[NixDock] Dry-build succeeded! 3 packages changed.");
    DryBuildResult {
        success: true,
        module_hash: "mock-hash-ok".to_string(),
        errors: Vec::new(),
        diffs: vec![
            DiffEntry {
                name: "neovim".to_string(),
                action: "Upgraded".to_string(),
                old_version: "0.10.1".to_string(),
                new_version: "0.10.2".to_string(),
            },
            DiffEntry {
                name: "docker".to_string(),
                action: "Added".to_string(),
                old_version: "-".to_string(),
                new_version: "27.3.1".to_string(),
            },
            DiffEntry {
                name: "starship".to_string(),
                action: "Upgraded".to_string(),
                old_version: "1.20.1".to_string(),
                new_version: "1.21.1".to_string(),
            },
        ],
        summary: "Dry-build passed".to_string(),
    }
}

pub async fn mock_bisect(app: &AppHandle, state: &AppState) -> BisectResult {
    let _ = app.emit("log-line", "[Bisect] Phase 1: Syntax-checking enabled modules...");
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    let _ = app.emit("log-line", "[Bisect] Phase 2: Binary-searching evaluation...");
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;

    let modules = mock_scan_modules(state);
    if let Some(b) = modules.iter().find(|m| m.enabled && m.rel_path.contains("broken-tool")) {
        let _ = app.emit("log-line", format!("[Bisect] Isolated culprit: {}", b.rel_path));
        BisectResult {
            culprits: vec![b.rel_path.clone()],
            errors: vec![NixError {
                item: "broken-tool.nix".to_string(),
                file: b.rel_path.clone(),
                phase: "Eval".to_string(),
                message: "The option `programs.nonExistentOption.enable' does not exist.".to_string(),
                line: 12,
            }],
            steps_taken: 3,
            summary: format!("Bisect isolated 1 culprit: {}", b.rel_path),
        }
    } else {
        BisectResult {
            culprits: Vec::new(),
            errors: Vec::new(),
            steps_taken: 3,
            summary: "Bisect completed: all enabled modules evaluate cleanly.".to_string(),
        }
    }
}

pub fn mock_generations() -> Vec<Generation> {
    vec![
        Generation {
            id: 142,
            date: "2026-12-19 18:10".to_string(),
            nixos_version: "24.11.20261218".to_string(),
            kernel: "6.12.4".to_string(),
            current: true,
        },
        Generation {
            id: 141,
            date: "2026-12-17 09:42".to_string(),
            nixos_version: "24.11.20261216".to_string(),
            kernel: "6.12.3".to_string(),
            current: false,
        },
        Generation {
            id: 140,
            date: "2026-12-14 21:05".to_string(),
            nixos_version: "24.11.20261213".to_string(),
            kernel: "6.12.1".to_string(),
            current: false,
        },
    ]
}

pub fn mock_tools() -> DetectedTools {
    DetectedTools {
        nix_software_center: true,
        nixos_conf_editor: true,
        nix_gui: false,
        vscode: true,
        nh: true,
        nvd: true,
        nom: true,
        nixfmt: true,
        nixpkgs_fmt: false,
    }
}
