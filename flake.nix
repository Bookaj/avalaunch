{
  description = "NixDock - Desktop GUI wrapper for NixOS Flakes";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; };
        nativeBuildInputs = with pkgs; [
          pkg-config
          wrapGAppsHook3
          cargo
          rustc
          nodejs_22
        ];
        buildInputs = with pkgs; [
          webkitgtk_4_1
          gtk3
          gsettings-desktop-schemas
          libsoup_3
          openssl
          glib-networking
          librsvg
          gdk-pixbuf
          cairo
          pango
          harfbuzz
          atk
          xz
        ];
        runtimeTools = with pkgs; [
          nixpkgs-fmt
          nixfmt
          nvd
          nh
          nix-output-monitor
          git
        ];
      in
      {
        devShells.default = pkgs.mkShell {
          inherit nativeBuildInputs buildInputs;
          packages = runtimeTools;

          shellHook = ''
            export LD_LIBRARY_PATH=${pkgs.lib.makeLibraryPath buildInputs}:$LD_LIBRARY_PATH
            export GIO_MODULE_DIR="${pkgs.glib-networking}/lib/gio/modules/"
            export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:${pkgs.gtk3}/share/gsettings-schemas/${pkgs.gtk3.name}''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
            export LIBRARY_PATH="${pkgs.glibc}/lib''${LIBRARY_PATH:+:$LIBRARY_PATH}"
            export RUSTFLAGS="-C link-arg=-L${pkgs.glibc}/lib -C link-arg=-Wl,-rpath-link,${pkgs.glibc}/lib"
            export CARGO_TARGET_DIR="/tmp/nixdock-target"
          '';
        };

        packages.default = pkgs.rustPlatform.buildRustPackage {
          pname = "nixdock";
          version = "0.1.0";
          src = ./.;

          # Update cargoHash after generating Cargo.lock:
          # nix build 2>&1 | grep "got:"
          cargoLock = {
            lockFile = ./src-tauri/Cargo.lock;
          };

          cargoRoot = "src-tauri";
          buildAndTestSubdir = "src-tauri";

          inherit nativeBuildInputs buildInputs;

          # Build frontend before cargo build if needed; or pass pre-built dist
          preBuild = ''
            export HOME=$(mktemp -d)
          '';

          meta = with pkgs.lib; {
            description = "Desktop GUI wrapper for modular NixOS Flakes";
            license = licenses.mit;
            platforms = platforms.linux;
          };
        };
      });
}
