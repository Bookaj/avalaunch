import React, { useEffect, useRef, useState } from "react";
import {
  Search,
  RefreshCw,
  Play,
  GitBranch,
  CheckCircle2,
  RotateCcw,
  Lock,
  FilePlus2,
  Terminal,
  Square,
  ChevronDown,
  FolderOpen,
  MoreHorizontal,
  Globe,
  ArchiveRestore,
} from "lucide-react";
import { api } from "../api";
import { useNixDockStore } from "../store";
import {
  SearchScopePills,
  UnifiedResultRow,
  filterItemsByScope,
} from "./UnifiedSearchHub";

export const Toolbar: React.FC = () => {
  const {
    repoStatus,
    pickAndOpenRepo,
    discoveredFlakes,
    selectDiscoveredFlake,
    discoverFlakes,
    searchQuery,
    searchScope,
    unifiedResults,
    searching,
    runUnifiedSearch,
    rescan,
    runDryBuild,
    runBisect,
    runSwitch,
    runRollback,
    dryBuildPassed,
    busy,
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
    workflowGraph,
  } = useNixDockStore();

  const hasWorkflowConflict = Boolean(workflowGraph?.has_conflict);

  const selectedMod = modules.find((m) => m.id === selectedModuleId);
  const isProject = selectedMod?.kind === "project";

  const [dropdownOpen, setDropdownOpen] = useState(false);
  const [internetMode, setInternetMode] = useState(false);
  const [gcMode, setGcMode] = useState(false);
  const [gcItems, setGcItems] = useState<Array<{ store_path: string; name: string; hash: string }>>([]);
  const [gcLoading, setGcLoading] = useState(false);
  const [gcError, setGcError] = useState<string | null>(null);
  const [repoMenuOpen, setRepoMenuOpen] = useState(false);
  const [hostMenuOpen, setHostMenuOpen] = useState(false);
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const repoMenuRef = useRef<HTMLDivElement>(null);
  const hostMenuRef = useRef<HTMLDivElement>(null);
  const moreMenuRef = useRef<HTMLDivElement>(null);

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
      if (repoMenuRef.current && !repoMenuRef.current.contains(e.target as Node)) {
        setRepoMenuOpen(false);
      }
      if (hostMenuRef.current && !hostMenuRef.current.contains(e.target as Node)) {
        setHostMenuOpen(false);
      }
      if (moreMenuRef.current && !moreMenuRef.current.contains(e.target as Node)) {
        setMoreMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", onClick);
    return () => window.removeEventListener("mousedown", onClick);
  }, []);

  useEffect(() => {
    const t = setTimeout(() => {
      if (searchQuery.trim().length >= 2) {
        runUnifiedSearch(searchQuery);
      }
    }, 300);
    return () => clearTimeout(t);
  }, [searchQuery, runUnifiedSearch]);

  const localMatches = searchQuery.trim()
    ? modules.filter((m) => {
        const q = searchQuery.trim().toLowerCase();
        return (
          m.name.toLowerCase().includes(q) ||
          m.rel_path.toLowerCase().includes(q) ||
          m.path.toLowerCase().includes(q)
        );
      })
    : [];

  const loadGcCandidates = async () => {
    setGcMode(true);
    setInternetMode(false);
    setDropdownOpen(true);
    if (gcItems.length > 0) return;
    setGcLoading(true);
    setGcError(null);
    try {
      const list = await api.listDeadStoreCandidates();
      setGcItems(list);
    } catch (err) {
      setGcError(String(err));
    } finally {
      setGcLoading(false);
    }
  };

  const filteredGcItems = searchQuery.trim()
    ? gcItems.filter((i) =>
        i.name.toLowerCase().includes(searchQuery.trim().toLowerCase())
      )
    : gcItems;

  const filteredDropdownResults = filterItemsByScope(unifiedResults, searchScope);

  const filteredHosts = availableHosts.filter((h) =>
    h.toLowerCase().includes(flakeAttr.trim().toLowerCase())
  );

  const btnBase =
    "h-7 px-2.5 rounded-[4px] text-xs font-medium flex items-center gap-1.5 border transition-colors disabled:opacity-45 disabled:cursor-not-allowed";

  return (
    <div className="h-11 bg-[#fafafa] dark:bg-[#252526] border-b border-gray-300 dark:border-neutral-700 px-3 flex items-center gap-3 select-none">
      {/* Left: Repo dropdown, manual folder icon, #host autocomplete & lockfile pill */}
      <div className="flex items-center gap-1.5 shrink-0">
        <div ref={repoMenuRef} className="relative flex items-center gap-1">
          <button
            onClick={() => {
              const next = !repoMenuOpen;
              setRepoMenuOpen(next);
              if (next && discoveredFlakes.length === 0) {
                discoverFlakes(["/etc/nixos", "~"], 4);
              }
            }}
            title={repoStatus ? repoStatus.path : "Select discovered Flake repository"}
            className="flex items-center gap-1.5 px-2 py-1 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 hover:border-[#0067c0] text-xs font-medium"
          >
            <GitBranch className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>
              {repoStatus
                ? `${repoStatus.name} (${repoStatus.branch})`
                : "Select Flake..."}
            </span>
            <ChevronDown className="w-3 h-3 text-gray-400" />
          </button>

          <button
            onClick={pickAndOpenRepo}
            title="Browse manually for a flake.nix directory"
            className="p-1.5 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 hover:border-[#0067c0] text-gray-600 dark:text-gray-300"
          >
            <FolderOpen className="w-3.5 h-3.5" />
          </button>

          {repoMenuOpen && (
            <div className="absolute left-0 top-full mt-1 w-72 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg max-h-72 overflow-y-auto z-50">
              <div className="px-2.5 py-1.5 border-b border-gray-200 dark:border-neutral-700 flex items-center justify-between text-[10px] font-semibold uppercase tracking-wide text-gray-500">
                <span>Discovered flake.nix ({discoveredFlakes.length})</span>
                <button
                  onClick={() => discoverFlakes(["/etc/nixos", "~"], 4)}
                  className="text-[#0067c0] hover:underline normal-case font-medium"
                >
                  Refresh
                </button>
              </div>
              {discoveredFlakes.length === 0 ? (
                <div className="px-2.5 py-2 text-xs text-gray-500">
                  No flakes scanned yet. Click Refresh or use the folder icon.
                </div>
              ) : (
                discoveredFlakes.map((f) => {
                  const active = repoStatus?.path === f.dir_path;
                  return (
                    <button
                      key={f.flake_path}
                      onClick={() => {
                        selectDiscoveredFlake(f);
                        setRepoMenuOpen(false);
                      }}
                      className={`w-full text-left px-2.5 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700 border-b border-gray-100 dark:border-neutral-700/50 last:border-b-0 ${
                        active ? "bg-sky-50 dark:bg-sky-950/40" : ""
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2 text-xs font-medium">
                        <span className="truncate">{f.name}</span>
                        {f.has_lock && (
                          <span className="text-[9px] px-1 rounded bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 shrink-0">
                            locked
                          </span>
                        )}
                      </div>
                      <div className="text-[10px] text-gray-500 font-mono truncate">
                        {f.flake_path}
                      </div>
                    </button>
                  );
                })
              )}
            </div>
          )}
        </div>
        {repoStatus && (
          <>
            <div ref={hostMenuRef} className="relative">
              <div className="flex items-center gap-1 px-2 py-1 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 focus-within:border-[#0067c0] text-xs">
                <span className="text-gray-400 font-mono">#</span>
                <input
                  value={flakeAttr}
                  onFocus={() => setHostMenuOpen(true)}
                  onChange={(e) => {
                    setFlakeAttr(e.target.value);
                    setHostMenuOpen(true);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") setHostMenuOpen(false);
                  }}
                  placeholder="host"
                  title="Flake host attribute (e.g. laptop)"
                  className="w-24 bg-transparent font-mono text-xs focus:outline-none"
                />
              </div>
              {hostMenuOpen && filteredHosts.length > 0 && (
                <div className="absolute left-0 top-full mt-1 w-44 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg max-h-56 overflow-y-auto z-50">
                  <div className="px-2 py-1 border-b border-gray-200 dark:border-neutral-700 text-[10px] font-semibold uppercase tracking-wide text-gray-500">
                    Configurations
                  </div>
                  {filteredHosts.map((h) => (
                    <button
                      key={h}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        setFlakeAttr(h);
                        setHostMenuOpen(false);
                      }}
                      className={`w-full text-left px-2.5 py-1.5 text-xs font-mono hover:bg-gray-100 dark:hover:bg-neutral-700 ${
                        h === flakeAttr ? "bg-sky-50 dark:bg-sky-950/40 font-semibold" : ""
                      }`}
                    >
                      #{h}
                    </button>
                  ))}
                </div>
              )}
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
              if (!gcMode) setInternetMode(false);
              setDropdownOpen(true);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                setDropdownOpen(false);
                setInternetMode(false);
                setGcMode(false);
              }
              if (e.key === "Enter") {
                setGcMode(false);
                setInternetMode(true);
                runUnifiedSearch(searchQuery);
                setDropdownOpen(true);
              }
            }}
            placeholder="Filter local .nix modules... (Ctrl+K)"
            className="w-full h-7 pl-8 pr-14 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-xs focus:outline-none focus:border-[#0067c0]"
          />
          <div className="absolute right-1.5 flex items-center gap-0.5">
            <button
              onClick={loadGcCandidates}
              title="Search Garbage Collector (/nix/store dead paths)"
              className="p-1 rounded hover:bg-gray-200 dark:hover:bg-neutral-700 text-gray-500 hover:text-amber-600"
            >
              <ArchiveRestore className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => {
                setGcMode(false);
                setInternetMode(true);
                setDropdownOpen(true);
                if (searchQuery.trim().length >= 2) {
                  runUnifiedSearch(searchQuery);
                }
              }}
              title="Search internet (nixpkgs / FlakeHub / options)"
              className="p-1 rounded hover:bg-gray-200 dark:hover:bg-neutral-700 text-gray-500 hover:text-[#0067c0]"
            >
              <Globe className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {dropdownOpen && (searchQuery.trim().length > 0 || internetMode || gcMode) && (
          <div className="absolute left-0 right-0 top-full mt-1 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg max-h-96 overflow-y-auto z-50">
            {gcMode ? (
              <>
                <div className="px-2.5 py-1.5 border-b border-gray-200 dark:border-neutral-700 flex items-center justify-between text-[11px]">
                  <span className="flex items-center gap-1 font-medium text-amber-600 dark:text-amber-400">
                    <ArchiveRestore className="w-3 h-3" />
                    Garbage Collector ({filteredGcItems.length})
                  </span>
                  <div className="flex items-center gap-2">
                    <button
                      onClick={() => {
                        setGcItems([]);
                        loadGcCandidates();
                      }}
                      className="text-gray-500 hover:text-gray-700 dark:hover:text-gray-200"
                    >
                      Refresh
                    </button>
                    <button
                      onClick={() => setGcMode(false)}
                      className="text-gray-500 hover:text-gray-700 dark:hover:text-gray-200"
                    >
                      Back
                    </button>
                  </div>
                </div>
                {gcLoading ? (
                  <div className="p-3 text-xs text-gray-500">Scanning dead /nix/store paths...</div>
                ) : gcError ? (
                  <div className="p-3 text-xs text-red-500">{gcError}</div>
                ) : filteredGcItems.length === 0 ? (
                  <div className="p-3 text-xs text-gray-500">No dead store paths match.</div>
                ) : (
                  filteredGcItems.slice(0, 20).map((item) => (
                    <div
                      key={item.store_path}
                      className="px-2.5 py-1.5 text-xs flex items-center justify-between gap-2 hover:bg-gray-100 dark:hover:bg-neutral-700 border-b border-gray-100 dark:border-neutral-700/50 last:border-b-0"
                    >
                      <div className="min-w-0">
                        <div className="font-medium truncate">{item.name}</div>
                        <div className="text-[10px] text-gray-500 font-mono truncate">
                          {item.hash.slice(0, 12)}…
                        </div>
                      </div>
                      <button
                        onClick={() => {
                          useNixDockStore.getState().toggleBatchItem({
                            id: `gc:${item.hash}`,
                            cache_key: `gc:${item.hash}`,
                            kind: "package",
                            title: item.name,
                            subtitle: `GC rescue: ${item.store_path}`,
                            version: null,
                            description: `Rescued from /nix/store (${item.store_path})`,
                            score: 100,
                            source: "garbage",
                            unfree_hint: false,
                            cached_hint: true,
                            cache_status: "fresh",
                            fetched_at: null,
                            last_seen_at: null,
                            flake_lock_hash: null,
                            missing_reason: null,
                            flake_ref: null,
                            run_ref: null,
                            option_name: null,
                            sub_options: [],
                            snippet: null,
                            target_scope: "system",
                            module_id: null,
                            dir_path: null,
                            launcher_id: null,
                          });
                        }}
                        className="px-2 py-0.5 rounded border border-amber-500/60 text-amber-700 dark:text-amber-300 text-[11px] hover:bg-amber-500/15 shrink-0"
                      >
                        + Batch
                      </button>
                    </div>
                  ))
                )}
              </>
            ) : !internetMode ? (
              <>
                <div className="px-2.5 py-1.5 border-b border-gray-200 dark:border-neutral-700 flex items-center justify-between text-[11px]">
                  <span className="text-gray-500">
                    Local .nix matches ({localMatches.length})
                  </span>
                  <button
                    onClick={() => {
                      setInternetMode(true);
                      runUnifiedSearch(searchQuery);
                    }}
                    className="flex items-center gap-1 text-[#0067c0] hover:underline font-medium"
                  >
                    <Globe className="w-3 h-3" />
                    Search internet?
                  </button>
                </div>
                {localMatches.length === 0 ? (
                  <div className="p-3 text-xs text-gray-500 flex items-center justify-between gap-2">
                    <span>No local .nix modules match &ldquo;{searchQuery}&rdquo;.</span>
                    <button
                      onClick={() => {
                        setInternetMode(true);
                        runUnifiedSearch(searchQuery);
                      }}
                      className="text-[#0067c0] hover:underline font-medium shrink-0"
                    >
                      Search internet?
                    </button>
                  </div>
                ) : (
                  localMatches.slice(0, 10).map((m) => (
                    <button
                      key={m.id}
                      onClick={() => {
                        useNixDockStore.getState().selectModule(m.id);
                        setCenterTab("modules");
                        setDropdownOpen(false);
                      }}
                      className="w-full text-left px-2.5 py-1.5 text-xs hover:bg-gray-100 dark:hover:bg-neutral-700 border-b border-gray-100 dark:border-neutral-700/50 last:border-b-0"
                    >
                      <div className="font-medium truncate">{m.name}</div>
                      <div className="text-[10px] text-gray-500 font-mono truncate">
                        {m.rel_path}
                      </div>
                    </button>
                  ))
                )}
              </>
            ) : (
              <>
                <div className="px-2.5 py-1 border-b border-gray-200 dark:border-neutral-700 flex items-center justify-between text-[11px]">
                  <span className="flex items-center gap-1 font-medium text-[#0067c0]">
                    <Globe className="w-3 h-3" />
                    Internet Search
                  </span>
                  <button
                    onClick={() => setInternetMode(false)}
                    className="text-gray-500 hover:text-gray-700 dark:hover:text-gray-200"
                  >
                    Back to local
                  </button>
                </div>
                <SearchScopePills compact />
                {searching ? (
                  <div className="p-3 text-xs text-gray-500">
                    Searching packages, options, and flakes...
                  </div>
                ) : filteredDropdownResults.length === 0 ? (
                  <div className="p-3 text-xs text-gray-500">
                    No results in this scope.
                  </div>
                ) : (
                  filteredDropdownResults.slice(0, 8).map((item) => (
                    <UnifiedResultRow
                      key={item.id}
                      item={item}
                      compact
                      onActionDone={() => setDropdownOpen(false)}
                    />
                  ))
                )}
              </>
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
              onClick={() => {
                if (hasWorkflowConflict) {
                  setCenterTab("workflow");
                  return;
                }
                runSwitch();
              }}
              disabled={busy || !dryBuildPassed || hasWorkflowConflict}
              title={
                hasWorkflowConflict
                  ? "Blocked: resolve SyncState::Conflict nodes in Workflow tab first"
                  : dryBuildPassed
                    ? "Apply configuration"
                    : "Run a passing Dry-Build first"
              }
              className={`${btnBase} bg-emerald-600 hover:bg-emerald-700 text-white border-emerald-600`}
            >
              <CheckCircle2 className="w-3.5 h-3.5" />
              {hasWorkflowConflict ? "Switch (Conflict)" : "Switch"}
            </button>
            {hasWorkflowConflict && (
              <button
                onClick={() => setCenterTab("workflow")}
                className="text-[11px] text-red-600 dark:text-red-400 hover:underline px-1"
                title="Jump to conflicting nodes in Workflow canvas"
              >
                View Conflict
              </button>
            )}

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

        <div ref={moreMenuRef} className="relative">
          <button
            onClick={() => setMoreMenuOpen((v) => !v)}
            title="More actions (New, Rescan, Run from URI, Bisect)"
            className={`${btnBase} bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 px-2`}
          >
            <MoreHorizontal className="w-3.5 h-3.5" />
          </button>
          {moreMenuOpen && (
            <div className="absolute right-0 top-full mt-1 w-48 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg z-50 py-1 text-xs">
              <button
                onClick={() => {
                  setTemplateModalOpen(true);
                  setMoreMenuOpen(false);
                }}
                disabled={busy || !repoStatus}
                className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-2 disabled:opacity-45"
              >
                <FilePlus2 className="w-3.5 h-3.5 text-[#0067c0]" />
                New Flake / Module
              </button>
              <button
                onClick={() => {
                  setRunUriModalOpen(true);
                  setMoreMenuOpen(false);
                }}
                disabled={busy}
                className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-2 disabled:opacity-45"
              >
                <Terminal className="w-3.5 h-3.5 text-[#0067c0]" />
                Run from URI...
              </button>
              <button
                onClick={() => {
                  rescan();
                  setMoreMenuOpen(false);
                }}
                disabled={busy}
                className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-2 disabled:opacity-45"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                Rescan
              </button>
              {!isProject && (
                <button
                  onClick={() => {
                    runBisect();
                    setMoreMenuOpen(false);
                  }}
                  disabled={busy}
                  className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-2 disabled:opacity-45"
                >
                  Find Error (Bisect)
                </button>
              )}
              <div className="my-1 border-t border-gray-200 dark:border-neutral-700" />
              <button
                onClick={() => {
                  window.dispatchEvent(new Event("avalaunch-open-settings"));
                  setMoreMenuOpen(false);
                }}
                className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-2"
              >
                Settings...
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
