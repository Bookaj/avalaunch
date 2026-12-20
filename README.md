# Avalaunch (NixDock)

**Avalaunch** is a desktop GUI for managing **NixOS**, **Home Manager**, and **Nix Flakes** without having to memorize CLI flags or maintain dozens of separate `flake.lock` files.

It wraps your existing Nix tools (`nix`, `nixos-rebuild`, `nh`, `nvd`, `nixfmt`, `fh`, `git`) in a fast, familiar desktop interface built with **Tauri 2 (Rust)**, **React**, **TypeScript**, and **Monaco Editor**.

---

## How It Works (For Everyday Users)

### 1. Automatic Discovery — Zero Setup Required
When you open Avalaunch, it automatically scans standard Nix locations on your computer (`/etc/nixos`, `~/.config/nixos`, `~/.config/home-manager`, `~/nixos-config`, `~/dotfiles`, and your home folder projects) and sorts every `.nix` file into four clear groups in the left sidebar:
- **System (NixOS):** Your machine-wide OS settings (boot, networking, system services, `/etc/nixos`).
- **Home Manager:** Your personal user apps, shell, and dotfiles.
- **Projects & Flakes:** Standalone coding projects with `devShells`, `packages`, or `apps`.
- **Other Modules:** Reusable helper `.nix` files.

You can also add any extra folder via **File → Open Custom Directory...** or browse discovered repos in the **Discovered Flakes** tab.

### 2. Try Apps Without Installing (`nix run`)
Want to test a program without changing your system?
- Press **`Ctrl+K`** (or use **Package Search**, **FlakeHub**, or **Run from URI...**) and click **`Run (Temporary)`**.
- Avalaunch runs `nix run` in an isolated environment without touching your `flake.nix`, `flake.lock`, or user profile.
- For FlakeHub entries, click **`Check`** to see whether a flake is a **Runnable App**, a **DevShell**, a **NixOS/HM Module**, or a **Config — Not directly runnable** before trying to run it.
- Need a proprietary app (like Chrome, Steam, or VS Code)? Check **`Allow Unfree (--impure)`** in the Run modal.

### 3. Safe Editing & Single Root `flake.lock`
- Click any `.nix` file to view or edit it in the right-hand Monaco editor (with Nix syntax highlighting and **`Format`** via `nixfmt`/`nixpkgs-fmt`).
- System files you don't own (such as `/etc/nixos` without root) open safely with a **`Read-only`** badge so you can inspect them without accidental errors.
- Enabling/disabling modules or clicking **`Install`** updates a single deterministic `generated-imports.nix` in your active flake repo — **never duplicating or mutating `flake.lock`**.
- You can set your preferred default target (**System** vs **Home Manager**) under **View → Default Install Target**.

### 4. Mandatory Dry-Build, Diffs & Bisect (Never Break Your System)
Avalaunch enforces a safe workflow before applying any system change:
1. **Parse:** Every generated file and module is syntax-checked with `nix-instantiate --parse`.
2. **Dry-Build:** Tests building your configuration without switching your running system. **`Switch` stays disabled until `Dry-Build` passes.**
3. **Changes Diff:** Shows exactly which packages will be added, upgraded, or removed (via `nvd` or `nix store diff-closures`).
4. **Find Error (Bisect):** If a dry-build fails, click **`Find Error (Bisect)`** to automatically pinpoint which `.nix` file caused the error and jump straight to the exact line in the editor.
5. **Switch & Rollback:** Applies the passing build (using `nh` or `pkexec nixos-rebuild switch`), with one-click **`Rollback`** if you ever want to return to the previous generation.

### 5. Resizable Workspace
Drag any divider between the sidebar, center table, code editor, or bottom output panel to customize your layout. Sizes are saved automatically and can be reset anytime via **View → Reset Layout**.

### 6. Recent Improvements
- **Browser URL Auto-Conversion in `Run from URI...`:** Paste regular repository links (`https://github.com/owner/repo`, GitLab, or Codeberg) and Avalaunch automatically converts them into valid Nix flake refs (`github:owner/repo`, etc.) with a live **`Flake ref:`** preview.
- **Attribute-Aware `Check` (`#attr`):** Clicking **`Check`** on references with attributes (such as `nixpkgs#hello`) evaluates whether the target is a **Runnable App**, **DevShell**, or **Config** instead of failing on fragment parsing.
- **FlakeHub Search, Local Caching & Pagination:** FlakeHub queries now filter by search term, cache results locally (`~/.cache/avalaunch/flakehub_search_cache.json`, 15-minute TTL with offline stale fallback), remove the 50-item cap, and provide **Prev / Next** pagination.
- **Live Progress Bar & Clean Logs:** `Dry-Build` and `Switch` stream Nix `internal-json` progress into the docked progress bar and format clean single-line status entries in **Dry-Build / Run Log** (with a **Raw JSON** toggle when you want the raw stream).
- **Modules List Layout:** Fixed horizontal clipping on the **Actions** column so **Disable** and other buttons remain visible.

---

## Wiring `generated-imports.nix` into Your Root `flake.nix`

In your NixOS configuration's root `flake.nix`:

```nix
{
  outputs = { self, nixpkgs, home-manager, ... }:
    let
      generated = import ./generated-imports.nix;
    in {
      nixosConfigurations.default = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        modules = [
          ./configuration.nix
        ] ++ generated.system;
      };
    };
}
```

And for Home Manager:

```nix
home-manager.users.youruser = {
  imports = [ ./home.nix ] ++ generated.home;
};
```

### Optional Module Comment Headers
Add optional metadata comments at the top of any `.nix` file without breaking Nix syntax:

```nix
# @name: Neovim
# @category: Editors
# @desc: Neovim with LSP and Treesitter
# @scope: home
```

---

## Running & Testing Locally

```bash
# Enter the Nix devShell and launch the desktop app
nix develop -c npm run tauri dev

# Run frontend build + Rust IPC end-to-end tests
./tests/e2e/run_e2e.sh

# Run real disposable-flake smoke tests (flake check, nix run, install guard)
nix develop -c bash -c "cd src-tauri && cargo test --test smoke_flake -- --nocapture"
```
