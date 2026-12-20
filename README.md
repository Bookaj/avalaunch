# NixDock

**NixDock** is a desktop GUI wrapper for modular **NixOS Flakes**, built with **Tauri 2 (Rust)**, **React**, **TypeScript**, **Tailwind CSS**, and **Monaco Editor**.

It lets you manage individual `.nix` modules (one per app or feature) on top of **a single root `flake.nix` and `flake.lock`** — without per-app lockfiles.

## Features

- **Single Root Lockfile:** Scans `./apps/**/*.nix` and generates a deterministic `generated-imports.nix` without mutating `flake.lock`.
- **Optional Metadata Headers:** Add `# @name:`, `# @category:`, `# @desc:`, and `# @scope: system|home` at the top of any `.nix` file without breaking Nix syntax.
- **Global Package Search (`Ctrl+K`):** Queries `nix search nixpkgs <query> --json` and lets you add any package as a new `.nix` module with one click.
- **Mandatory Dry-Build:** `Switch` stays disabled until `Dry-Build` (`nh os build --dry` or `nixos-rebuild dry-build`) passes and no modules have changed since.
- **Automatic Fault Attribution (Bisect):** If `Dry-Build` fails, click **Find Error (Bisect)** to run syntax checks (`nix-instantiate --parse`) and binary-search evaluation (`nix eval`) to isolate the exact culprit `.nix` file(s).
- **Embedded Nix Code Editor:** Monaco Editor with Nix syntax highlighting, line numbers, `nixfmt`/`nixpkgs-fmt` formatting, and **Go to Line** from the `Errors` panel.
- **Demo / Mock Mode:** Automatically enabled on non-NixOS systems (or toggleable via `View -> Demo / Mock Mode`) so you can preview and interact with the UI anywhere.

## Wiring `generated-imports.nix` into `flake.nix`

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

## Development

### With Nix (Recommended)

```bash
nix develop
npm install
npm run tauri dev
```

### Frontend-only Preview (with JS Mock Fallback)

```bash
npm install
npm run dev
```
