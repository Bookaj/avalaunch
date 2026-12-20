import React, { useEffect, useRef, useState } from "react";
import {
  Search,
  RefreshCw,
  Play,
  GitBranch,
  CheckCircle2,
  RotateCcw,
  Lock,
  Plus,
  ExternalLink,
  FilePlus2,
  Terminal,
  Square,
} from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";

export const Toolbar: React.FC = () => {
  const {
    repoStatus,
    pickAndOpenRepo,
    searchQuery,
    searchResults,
    searching,
    runSearch,
    addPackageAsModule,
    rescan,
    runDryBuild,
    runBisect,
    runSwitch,
    runRollback,
    dryBuildPassed,
    busy,
    tools,
    setCenterTab,
    setTemplateModalOpen,
    setRunUriModalOpen,
    runTemporary,
    stopTemporaryRun,
    nixRunActive,
    modules,
    selectedModuleId,
    runFlakeCheckForSelected,
    updateSelectedFlakeLock,
    openSelectedDevShell,
    flakeAttr,
    availableHosts,
    setFlakeAttr,
  } = useNixDockStore();

  const selectedMod = modules.find((m) => m.id === selectedModuleId);
  const isProject = selectedMod?.kind === "project";

  const [dropdownOpen, setDropdownOpen] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        inputRef.current?.focus();
        setDropdownOpen(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setDropdownOpen(false);
      }
    };
    window.addEventListener("mousedown", onClick);
    return () => window.removeEventListener("mousedown", onClick);
  }, []);

  useEffect(() => {
    const t = setTimeout(() => {
      if (searchQuery.trim().length > 0) {
        runSearch(searchQuery);
      }
    }, 250);
    return () => clearTimeout(t);
  }, [searchQuery, runSearch]);

  const btnBase =
    "h-7 px-2.5 rounded-[4px] text-xs font-medium flex items-center gap-1.5 border transition-colors disabled:opacity-45 disabled:cursor-not-allowed";

  return (
    <div className="h-11 bg-[#fafafa] dark:bg-[#252526] border-b border-gray-300 dark:border-neutral-700 px-3 flex items-center gap-3 select-none">
      {/* Left: Repo badge & lockfile pill */}
      <div className="flex items-center gap-2 shrink-0">
        <button
          onClick={pickAndOpenRepo}
          title={repoStatus ? repoStatus.path : "Click to open Flake repository"}
          className="flex items-center gap-1.5 px-2 py-1 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 hover:border-[#0067c0] text-xs font-medium"
        >
          <GitBranch className="w-3.5 h-3.5 text-[#0067c0]" />
          <span>
            {repoStatus
              ? `${repoStatus.name} (${repoStatus.branch})`
              : "Open Flake Repo..."}
          </span>
        </button>
        {repoStatus && (
          <>
            <div className="flex items-center items-center gap-1 px-2 py-1 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-xs">
              <span className="text-gray-400 font-mono">#</span>
              <input
                list="nixos-hosts-list"
                value={flakeAttr}
                onChange={(e) => setFlakeAttr(e.target.value)}
                placeholder="host"
                title="Flake host attribute (e.g. laptop)"
                className="w-20 bg-transparent font-mono text-xs focus:outline-none"
              />
              <datalist id="nixos-hosts-list">
                {availableHosts.map((h) => (
                  <option key={h} value={h} />
                ))}
              </datalist>
            </div>
            <div className="flex items-center gap-1 px-2 py-1 rounded-[4px] bg-emerald-50 dark:bg-emerald-950/40 border border-emerald-200 dark:border-emerald-800 text-emerald-700 dark:text-emerald-300 text-[11px] font-medium">
              <Lock className="w-3 h-3" />
              <span>flake.lock: {repoStatus.lock_status}</span>
            </div>
          </>
        )}
      </div>

      {/* Center: Global Package & Module Search */}
      <div ref={containerRef} className="relative flex-1 max-w-xl mx-auto">
        <div className="relative flex items-center">
          <Search className="w-3.5 h-3.5 text-gray-400 absolute left-2.5 pointer-events-none" />
          <input
            ref={inputRef}
            type="text"
            value={searchQuery}
            onFocus={() => setDropdownOpen(true)}
            onChange={(e) => {
              useNixDockStore.setState({ searchQuery: e.target.value });
              setDropdownOpen(true);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                runSearch(searchQuery);
                setCenterTab("search");
                setDropdownOpen(false);
              }
            }}
            placeholder="Search Nix packages, apps, or local .nix modules... (Ctrl+K)"
            className="w-full h-7 pl-8 pr-3 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-xs focus:outline-none focus:border-[#0067c0]"
          />
        </div>

        {dropdownOpen && searchQuery.trim().length > 0 && (
          <div className="absolute left-0 right-0 top-full mt-1 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg max-h-80 overflow-y-auto z-50">
            {searching ? (
              <div className="p-3 text-xs text-gray-500">Searching nixpkgs...</div>
            ) : searchResults.length === 0 ? (
              <div className="p-3 text-xs text-gray-500">No packages found.</div>
            ) : (
              searchResults.slice(0, 8).map((pkg) => (
                <div
                  key={pkg.attr_path}
                  className="px-3 py-2 border-b last:border-b-0 border-gray-200 dark:border-neutral-700 hover:bg-gray-50 dark:hover:bg-neutral-800 flex items-center justify-between gap-2"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-semibold text-xs">{pkg.pname}</span>
                      <span className="text-[11px] text-gray-500 font-mono">
                        {pkg.version}
                      </span>
                    </div>
                    <div className="text-[11px] text-gray-600 dark:text-neutral-400 truncate">
                      {pkg.description}
                    </div>
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      onClick={() => {
                        setDropdownOpen(false);
                        runTemporary(`nixpkgs#${pkg.pname}`);
                      }}
                      className="px-2 py-1 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px] flex items-center gap-1"
                    >
                      <Play className="w-3 h-3" />
                      Run (Temporary)
                    </button>
                    <button
                      onClick={() => {
                        addPackageAsModule(pkg, "home");
                        setDropdownOpen(false);
                      }}
                      className="px-2 py-1 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] flex items-center gap-1"
                    >
                      <Plus className="w-3 h-3" />
                      Add as .nix module
                    </button>
                    {tools?.nix_software_center && (
                      <button
                        onClick={() => api.launchExternalTool("nix-software-center")}
                        title="Open in Nix Software Center"
                        className="p-1 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700"
                      >
                        <ExternalLink className="w-3 h-3" />
                      </button>
                    )}
                  </div>
                </div>
              ))
            )}
          </div>
        )}
      </div>

      {/* Right: Primary Action Buttons */}
      <div className="flex items-center gap-1.5 shrink-0">
        {nixRunActive && (
          <button
            onClick={stopTemporaryRun}
            className={`${btnBase} bg-red-600 hover:bg-red-700 text-white border-red-600`}
          >
            <Square className="w-3 h-3 fill-current" />
            Stop
          </button>
        )}

        <button
          onClick={() => setRunUriModalOpen(true)}
          disabled={busy}
          className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
        >
          <Terminal className="w-3.5 h-3.5 text-[#0067c0]" />
          Run from URI...
        </button>

        <button
          onClick={() => setTemplateModalOpen(true)}
          disabled={busy || !repoStatus}
          className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
        >
          <FilePlus2 className="w-3.5 h-3.5 text-[#0067c0]" />
          New Flake / Module
        </button>

        <button
          onClick={rescan}
          disabled={busy}
          className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
        >
          <RefreshCw className="w-3.5 h-3.5" />
          Rescan
        </button>

        {isProject ? (
          <>
            <button
              onClick={runFlakeCheckForSelected}
              disabled={busy}
              className={`${btnBase} bg-[#0067c0] hover:bg-[#005a9e] text-white border-[#0067c0]`}
            >
              <Play className="w-3.5 h-3.5" />
              Flake Check
            </button>
            <button
              onClick={() =>
                selectedMod &&
                runTemporary(selectedMod.path.replace(/\/flake\.nix$/, ""))
              }
              disabled={busy}
              className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
            >
              Run (nix run)
            </button>
            <button
              onClick={openSelectedDevShell}
              disabled={busy}
              className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
            >
              Open DevShell
            </button>
            <button
              onClick={updateSelectedFlakeLock}
              disabled={busy}
              className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
            >
              Update Lock
            </button>
          </>
        ) : (
          <>
            <button
              onClick={() => runDryBuild()}
              disabled={busy}
              className={`${btnBase} bg-[#0067c0] hover:bg-[#005a9e] text-white border-[#0067c0]`}
            >
              <Play className="w-3.5 h-3.5" />
              Dry-Build
            </button>

            <button
              onClick={runBisect}
              disabled={busy}
              className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700`}
            >
              Find Error (Bisect)
            </button>

            <button
              onClick={() => runSwitch()}
              disabled={busy || !dryBuildPassed}
              title={
                dryBuildPassed
                  ? "Apply configuration"
                  : "Run a passing Dry-Build first"
              }
              className={`${btnBase} bg-emerald-600 hover:bg-emerald-700 text-white border-emerald-600`}
            >
              <CheckCircle2 className="w-3.5 h-3.5" />
              Switch
            </button>

            <button
              onClick={() => {
                if (window.confirm("Rollback to previous NixOS generation?")) {
                  runRollback();
                }
              }}
              disabled={busy}
              className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-red-50 dark:hover:bg-red-950/30 text-red-600 dark:text-red-400`}
            >
              <RotateCcw className="w-3.5 h-3.5" />
              Rollback
            </button>
          </>
        )}
      </div>
    </div>
  );
};
