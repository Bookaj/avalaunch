import React, { useState, useRef, useEffect } from "react";
import { useNixDockStore } from "../store";
import { api } from "../api";

export const MenuStrip: React.FC<{ onOpenMigrate?: () => void }> = ({
  onOpenMigrate,
}) => {
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const {
    darkMode,
    toggleDarkMode,
    mockMode,
    toggleMockMode,
    toggleBottomPanel,
    defaultInstallTarget,
    setDefaultInstallTarget,
    rescan,
    viewGeneratedImports,
    setTemplateModalOpen,
    setRunUriModalOpen,
    tools,
  } = useNixDockStore();

  useEffect(() => {
    const handler = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpenMenu(null);
      }
    };
    window.addEventListener("mousedown", handler);
    return () => window.removeEventListener("mousedown", handler);
  }, []);

  const menuItemClass =
    "w-full text-left px-3 py-1.5 text-xs hover:bg-[#0067c0] hover:text-white flex items-center justify-between gap-4";

  return (
    <div
      ref={ref}
      className="h-7 bg-[#f3f3f3] dark:bg-[#202020] border-b border-gray-300 dark:border-neutral-700 flex items-center px-2 select-none text-xs relative z-50"
    >
      <span className="font-semibold text-[#0067c0] mr-3 tracking-tight">
        NixDock
      </span>

      {/* File */}
      <div className="relative">
        <button
          onClick={() => setOpenMenu(openMenu === "file" ? null : "file")}
          className="px-2 py-0.5 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
        >
          File
        </button>
        {openMenu === "file" && (
          <div className="absolute left-0 top-full mt-0.5 w-52 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-md py-1">
            <button
              className={menuItemClass}
              onClick={async () => {
                setOpenMenu(null);
                const dir = await api.pickRepoDirectory();
                if (dir) {
                  await useNixDockStore.getState().autoScan(dir);
                }
              }}
            >
              <span>Open Custom Directory...</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                setOpenMenu(null);
                onOpenMigrate?.();
              }}
            >
              <span>Migrate All Flakes to Unified Workspace...</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                setOpenMenu(null);
                setTemplateModalOpen(true);
              }}
            >
              <span>New from Template...</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                const cur = useNixDockStore.getState().repoStatus?.path;
                const host = useNixDockStore.getState().flakeAttr;
                if (cur) {
                  try {
                    localStorage.setItem("nixdock_repo_path", cur);
                    const mapRaw = localStorage.getItem("avalaunch_repo_hosts_v1");
                    const map = mapRaw ? JSON.parse(mapRaw) : {};
                    if (host) map[cur.trim()] = host.trim();
                    localStorage.setItem("avalaunch_repo_hosts_v1", JSON.stringify(map));
                  } catch {
                    // ignore
                  }
                  useNixDockStore.setState((s) => ({
                    statusNote: `Default repo saved: ${cur}${host ? `#${host}` : ""}`,
                    logs: [
                      ...s.logs,
                      `[NixDock] Default config saved: ${cur}${host ? `#${host}` : ""}`,
                    ],
                  }));
                }
                setOpenMenu(null);
              }}
            >
              <span>Set Current Repo as Default</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                rescan();
                setOpenMenu(null);
              }}
            >
              <span>Rescan *.nix</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                viewGeneratedImports();
                setOpenMenu(null);
              }}
            >
              <span>Save / View generated-imports.nix</span>
            </button>
          </div>
        )}
      </div>

      {/* View */}
      <div className="relative">
        <button
          onClick={() => setOpenMenu(openMenu === "view" ? null : "view")}
          className="px-2 py-0.5 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
        >
          View
        </button>
        {openMenu === "view" && (
          <div className="absolute left-0 top-full mt-0.5 w-52 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-md py-1">
            <button
              className={menuItemClass}
              onClick={() => {
                toggleDarkMode();
                setOpenMenu(null);
              }}
            >
              <span>Dark Mode</span>
              <span>{darkMode ? "✓" : ""}</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                toggleBottomPanel();
                setOpenMenu(null);
              }}
            >
              <span>Toggle Output Panel</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                window.dispatchEvent(new CustomEvent("nixdock-reset-layout"));
                setOpenMenu(null);
              }}
            >
              <span>Reset Layout</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                setDefaultInstallTarget(
                  defaultInstallTarget === "system" ? "home" : "system"
                );
                setOpenMenu(null);
              }}
            >
              <span>
                Default Install Target:{" "}
                {defaultInstallTarget === "system" ? "System" : "Home Manager"}
              </span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                toggleMockMode();
                setOpenMenu(null);
              }}
            >
              <span>Demo / Mock Mode</span>
              <span>{mockMode ? "✓" : ""}</span>
            </button>
          </div>
        )}
      </div>

      {/* Tools */}
      <div className="relative">
        <button
          onClick={() => setOpenMenu(openMenu === "tools" ? null : "tools")}
          className="px-2 py-0.5 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
        >
          Tools
        </button>
        {openMenu === "tools" && (
          <div className="absolute left-0 top-full mt-0.5 w-56 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-md py-1">
            <button
              disabled={!tools?.nix_software_center}
              className={`${menuItemClass} disabled:opacity-40`}
              onClick={() => {
                api.launchExternalTool("nix-software-center");
                setOpenMenu(null);
              }}
            >
              <span>Nix Software Center</span>
              {!tools?.nix_software_center && <span className="text-[10px]">N/A</span>}
            </button>
            <button
              disabled={!tools?.nixos_conf_editor}
              className={`${menuItemClass} disabled:opacity-40`}
              onClick={() => {
                api.launchExternalTool("nixos-conf-editor");
                setOpenMenu(null);
              }}
            >
              <span>NixOS Conf Editor</span>
              {!tools?.nixos_conf_editor && <span className="text-[10px]">N/A</span>}
            </button>
            <button
              disabled={!tools?.nix_gui}
              className={`${menuItemClass} disabled:opacity-40`}
              onClick={() => {
                api.launchExternalTool("nix-gui");
                setOpenMenu(null);
              }}
            >
              <span>nix-gui</span>
              {!tools?.nix_gui && <span className="text-[10px]">N/A</span>}
            </button>
            <div className="my-1 border-t border-gray-200 dark:border-neutral-700" />
            <button
              className={menuItemClass}
              onClick={() => {
                const dir = useNixDockStore.getState().repoStatus?.path || "~";
                api.openInFileManager(dir);
                setOpenMenu(null);
              }}
            >
              <span>Open Repo in File Manager</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                const dir = useNixDockStore.getState().repoStatus?.path || "~";
                api.openDevShell(dir);
                setOpenMenu(null);
              }}
            >
              <span>Open Terminal in Repo</span>
            </button>
            <button
              className={menuItemClass}
              onClick={() => {
                setOpenMenu(null);
                setRunUriModalOpen(true);
              }}
            >
              <span>Run from GitHub / URI...</span>
            </button>
            <div className="my-1 border-t border-gray-200 dark:border-neutral-700" />
            <button
              className={menuItemClass}
              onClick={() => {
                const cur = useNixDockStore.getState().experimentalEnabled;
                useNixDockStore.getState().setExperimentalEnabled(!cur);
                setOpenMenu(null);
              }}
            >
              <span>Experimental: Snowman &amp; Snowpiercer</span>
              <span>
                {useNixDockStore.getState().experimentalEnabled ? "✓" : ""}
              </span>
            </button>
            <button
              className={menuItemClass}
              onClick={async () => {
                const cur = localStorage.getItem("avalaunch_auto_add_to_menu") !== "false";
                localStorage.setItem("avalaunch_auto_add_to_menu", cur ? "false" : "true");
                const wired = await api.checkGeneratedImportsWired();
                useNixDockStore.setState((s) => ({
                  statusNote: cur
                    ? "Auto-add to Start Menu disabled"
                    : wired
                    ? "Auto-add to Start Menu enabled (flake.nix wired)"
                    : "Auto-add enabled — note: flake.nix does not import generated-imports.nix yet",
                  logs: [
                    ...s.logs,
                    `[NixDock] Auto-add to Start Menu: ${!cur ? "ON" : "OFF"} (generated-imports.nix wired: ${wired})`,
                  ],
                }));
                setOpenMenu(null);
              }}
            >
              <span>Auto-add Programs to Start Menu</span>
              <span>
                {localStorage.getItem("avalaunch_auto_add_to_menu") !== "false" ? "✓" : ""}
              </span>
            </button>
          </div>
        )}
      </div>

      {/* Help */}
      <div className="relative">
        <button
          onClick={() => setOpenMenu(openMenu === "help" ? null : "help")}
          className="px-2 py-0.5 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
        >
          Help
        </button>
        {openMenu === "help" && (
          <div className="absolute left-0 top-full mt-0.5 w-60 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-md p-2 text-xs">
            <div className="font-semibold mb-1">NixDock v0.1.0</div>
            <p className="text-gray-600 dark:text-neutral-400 leading-relaxed">
              Modular NixOS Flake manager on top of a single root{" "}
              <code>flake.nix</code> &amp; <code>flake.lock</code>.
            </p>
          </div>
        )}
      </div>

      {mockMode && (
        <span className="ml-auto px-2 py-0.5 rounded-[4px] bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300 text-[11px] font-medium">
          Mock Mode
        </span>
      )}
    </div>
  );
};
