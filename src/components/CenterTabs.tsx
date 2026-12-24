import React, { useEffect, useState } from "react";
import {
  CheckCircle2,
  AlertTriangle,
  CircleSlash,
  ArrowUpDown,
  FolderOpen,
} from "lucide-react";
import { resolveInstallTarget, useNixDockStore } from "../store";
import { api } from "../api";
import type { FlakeCapability, LaunchProfile, Scope } from "../types";
import { InstallModuleModal } from "./InstallModuleModal";
import { UnifiedSearchHub } from "./UnifiedSearchHub";
import { WorkflowCanvas } from "./WorkflowCanvas";

type SortKey = "rel_path" | "scope" | "category" | "status" | "size_bytes" | "modified_at";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export const CenterTabs: React.FC = () => {
  const {
    repoStatus,
    pickAndOpenRepo,
    modules,
    selectedModuleId,
    selectModule,
    toggleModuleEnabled,
    centerTab,
    setCenterTab,
    searchQuery,
    flakeHubQuery,
    flakeHubResults,
    flakeHubSearching,
    searchFlakeHub,
    inspectFlakeHub,
    previewAddFlakeHubInput,
    runTemporary,
    discoveredFlakes,
    discoveringFlakes,
    discoverFlakes,
    cancelDiscoverFlakes,
    selectDiscoveredFlake,
    defaultInstallTarget,
    diffs,
    goToErrorLine,
  } = useNixDockStore();

  const [followsNixpkgs, setFollowsNixpkgs] = useState(true);
  const [fhPage, setFhPage] = useState(1);
  const FH_PAGE_SIZE = 50;
  const fhTotalPages = Math.max(1, Math.ceil(flakeHubResults.length / FH_PAGE_SIZE));
  const fhCurrentPage = Math.min(fhPage, fhTotalPages);
  const pagedFlakeHubResults = flakeHubResults.slice(
    (fhCurrentPage - 1) * FH_PAGE_SIZE,
    fhCurrentPage * FH_PAGE_SIZE
  );
  const [capCache, setCapCache] = useState<Record<string, FlakeCapability>>({});
  const [installTarget, setInstallTarget] = useState<{
    path: string;
    scope: Scope;
    isRemote: boolean;
  } | null>(null);
  const [launchProfiles, setLaunchProfiles] = useState<LaunchProfile[]>([]);
  const [installedApps, setInstalledApps] = useState<
    Array<{ name: string; exec: string; desktop_file: string }>
  >([]);
  const [gcLaunchers, setGcLaunchers] = useState<Array<{ store_path: string; name: string; hash: string }>>([]);
  const [gcRoots, setGcRoots] = useState<string[]>([]);
  const [gcLaunchersLoading, setGcLaunchersLoading] = useState(false);

  useEffect(() => {
    if (centerTab === "launchers") {
      api.listLaunchProfiles().then(setLaunchProfiles).catch(() => { });
      api.listInstalledDesktopApps().then(setInstalledApps).catch(() => { });
      api.listAvalaunchGcroots().then(setGcRoots).catch(() => { });
    }
  }, [centerTab]);

  const [sortKey, setSortKey] = useState<SortKey>("rel_path");
  const [sortAsc, setSortAsc] = useState(true);

  const normalizedQuery = searchQuery.trim().toLowerCase();
  const filteredModules = normalizedQuery
    ? modules.filter(
      (m) =>
        m.name.toLowerCase().includes(normalizedQuery) ||
        m.rel_path.toLowerCase().includes(normalizedQuery) ||
        m.path.toLowerCase().includes(normalizedQuery) ||
        m.description.toLowerCase().includes(normalizedQuery)
    )
    : modules;

  const sortedModules = [...filteredModules].sort((a, b) => {
    if (sortKey === "size_bytes") {
      return sortAsc ? a.size_bytes - b.size_bytes : b.size_bytes - a.size_bytes;
    }
    const va = String(a[sortKey]).toLowerCase();
    const vb = String(b[sortKey]).toLowerCase();
    return sortAsc ? va.localeCompare(vb) : vb.localeCompare(va);
  });

  const handleSort = (key: SortKey) => {
    if (sortKey === key) setSortAsc(!sortAsc);
    else {
      setSortKey(key);
      setSortAsc(true);
    }
  };

  const tabClass = (active: boolean) =>
    `px-3 py-1.5 text-xs font-medium border-b-2 transition-colors ${active
      ? "border-[#0067c0] text-[#0067c0] dark:text-blue-400 bg-white dark:bg-[#1e1e1e]"
      : "border-transparent text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
    }`;

  return (
    <div className="flex-1 min-w-0 flex flex-col bg-white dark:bg-[#1e1e1e] border-r border-gray-300 dark:border-neutral-700 overflow-hidden">
      {/* Tab Header */}
      <div className="flex items-center bg-[#f3f3f3] dark:bg-[#252526] border-b border-gray-300 dark:border-neutral-700 px-2 select-none">
        <button
          onClick={() => setCenterTab("main")}
          className={tabClass(centerTab === "main")}
        >
          Main
        </button>
        <button
          onClick={() => setCenterTab("modules")}
          className={tabClass(centerTab === "modules")}
        >
          Modules ({normalizedQuery ? `${filteredModules.length}/${modules.length}` : modules.length})
        </button>
        <button
          onClick={() => setCenterTab("workflow")}
          className={tabClass(centerTab === "workflow")}
        >
          Workflow
        </button>
        <button
          onClick={() => setCenterTab("diff")}
          className={tabClass(centerTab === "diff")}
        >
          Changes Diff ({diffs.length})
        </button>
        <button
          onClick={() => setCenterTab("launchers")}
          className={tabClass(centerTab === "launchers")}
        >
          Launchers ({launchProfiles.length})
        </button>
      </div>

      {/* Tab Content */}
      <div className="flex-1 overflow-auto flex flex-col">
        {centerTab === "main" && (
          <div className="p-6 max-w-4xl mx-auto w-full space-y-5">
            <div>
              <h2 className="text-base font-semibold">
                {repoStatus ? `${repoStatus.name} (${repoStatus.branch})` : "Avalaunch"}
              </h2>
              <p className="text-xs text-gray-500 font-mono mt-0.5">
                {repoStatus ? repoStatus.path : "No flake selected — pick one from the top dropdown."}
              </p>
            </div>
            <div className="grid grid-cols-2 md:grid-cols-3 gap-3 text-xs">
              {(
                [
                  ["modules", "Modules", `${modules.length} .nix files in workspace`],
                  ["workflow", "Workflow", "Config (Yellow) ↔ Disk (Blue) graph"],
                  ["diff", "Changes Diff", `${diffs.length} store / closure changes`],
                  ["launchers", "Launchers", `${launchProfiles.length} pinned apps & GC roots`],
                  ["discovered", "Discovered Flakes", `${discoveredFlakes.length} flakes found on disk`],
                  ["search", "Search & Discovery", "Unified packages, options & snippets"],
                  ["flakehub", "FlakeHub", "Browse public flake catalog"],
                ] as const
              ).map(([tab, title, desc]) => (
                <button
                  key={tab}
                  onClick={() => setCenterTab(tab)}
                  className="text-left p-3.5 rounded-[6px] border border-gray-300 dark:border-neutral-700 bg-[#fafafa] dark:bg-[#252526] hover:border-[#0067c0] hover:bg-white dark:hover:bg-[#2d2d2d] transition-colors"
                >
                  <div className="font-semibold text-[#0067c0] dark:text-blue-400">{title}</div>
                  <div className="text-[11px] text-gray-500 mt-1">{desc}</div>
                </button>
              ))}
              <button
                onClick={() => useNixDockStore.getState().setTemplateModalOpen(true)}
                className="text-left p-3.5 rounded-[6px] border border-gray-300 dark:border-neutral-700 bg-[#fafafa] dark:bg-[#252526] hover:border-[#0067c0] hover:bg-white dark:hover:bg-[#2d2d2d] transition-colors"
              >
                <div className="font-semibold">New Flake / Module</div>
                <div className="text-[11px] text-gray-500 mt-1">Create module or compiler env</div>
              </button>
              <button
                onClick={() => useNixDockStore.getState().setRunUriModalOpen(true)}
                className="text-left p-3.5 rounded-[6px] border border-gray-300 dark:border-neutral-700 bg-[#fafafa] dark:bg-[#252526] hover:border-[#0067c0] hover:bg-white dark:hover:bg-[#2d2d2d] transition-colors"
              >
                <div className="font-semibold">Run from URI...</div>
                <div className="text-[11px] text-gray-500 mt-1">Try a flake temporarily in /tmp</div>
              </button>
            </div>
          </div>
        )}
        {centerTab === "workflow" && <WorkflowCanvas />}
        {centerTab === "modules" && !repoStatus && (
          <div className="h-full flex flex-col items-center justify-center p-8 text-center gap-3">
            <FolderOpen className="w-10 h-10 text-gray-400" />
            <div className="text-sm font-medium">No NixOS Flake Repository Open</div>
            <p className="text-xs text-gray-500 max-w-md">
              Select a directory containing a root <code className="font-mono">flake.nix</code> to scan its <code className="font-mono">.nix</code> modules.
            </p>
            <button
              onClick={pickAndOpenRepo}
              className="px-3 py-1.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-xs font-medium"
            >
              Open Flake Repository...
            </button>
          </div>
        )}

        {centerTab === "modules" && repoStatus && (
          <table className="w-full text-left border-collapse text-xs">
            <thead className="sticky top-0 bg-[#f8f8f8] dark:bg-[#252526] border-b border-gray-300 dark:border-neutral-700 text-[11px] text-gray-600 dark:text-neutral-400 select-none">
              <tr>
                <th className="py-1.5 px-2 w-10">State</th>
                <th
                  className="py-1.5 px-2 cursor-pointer hover:text-black dark:hover:text-white"
                  onClick={() => handleSort("rel_path")}
                >
                  <span className="inline-flex items-center gap-1">
                    Path <ArrowUpDown className="w-3 h-3" />
                  </span>
                </th>
                <th
                  className="py-1.5 px-2 cursor-pointer"
                  onClick={() => handleSort("scope")}
                >
                  Scope
                </th>
                <th
                  className="py-1.5 px-2 cursor-pointer"
                  onClick={() => handleSort("size_bytes")}
                >
                  Size
                </th>
                <th
                  className="py-1.5 px-2 cursor-pointer"
                  onClick={() => handleSort("modified_at")}
                >
                  Modified
                </th>
                <th
                  className="py-1.5 px-2 cursor-pointer"
                  onClick={() => handleSort("status")}
                >
                  Status
                </th>
                <th className="py-1.5 px-2 text-right">Actions</th>
              </tr>
            </thead>
            <tbody>
              {sortedModules.map((m) => {
                const isSelected = m.id === selectedModuleId;
                const isError = m.status.startsWith("Error");

                let rowBg = "hover:bg-gray-50 dark:hover:bg-neutral-800/60";
                if (isError) {
                  rowBg = isSelected
                    ? "bg-red-100 dark:bg-red-950/50"
                    : "bg-red-50/70 dark:bg-red-950/25 hover:bg-red-100/70";
                } else if (isSelected) {
                  rowBg = "bg-[#eff6fc] dark:bg-[#1a3a5c]/50";
                }

                return (
                  <tr
                    key={m.id}
                    onClick={() => selectModule(m.id)}
                    className={`border-b border-gray-200 dark:border-neutral-800 cursor-pointer ${rowBg}`}
                  >
                    <td
                      className="py-1.5 px-2"
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleModuleEnabled(m.id);
                      }}
                    >
                      <input
                        type="checkbox"
                        checked={m.enabled}
                        onChange={() => { }}
                        className="rounded-[2px] accent-[#0067c0] cursor-pointer"
                      />
                    </td>
                    <td className="py-1.5 px-2 font-mono font-medium">
                      <div className="flex items-center gap-1.5">
                        {isError ? (
                          <AlertTriangle className="w-3.5 h-3.5 text-red-500 shrink-0" />
                        ) : m.enabled ? (
                          <CheckCircle2 className="w-3.5 h-3.5 text-emerald-600 shrink-0" />
                        ) : (
                          <CircleSlash className="w-3.5 h-3.5 text-gray-400 shrink-0" />
                        )}
                        <span className="truncate max-w-[165px] xl:max-w-[230px]" title={m.rel_path}>
                          {m.rel_path}
                        </span>
                      </div>
                    </td>
                    <td className="py-1.5 px-2 capitalize">{m.scope}</td>
                    <td className="py-1.5 px-2 font-mono text-gray-600 dark:text-neutral-400 whitespace-nowrap">
                      {formatBytes(m.size_bytes)}
                    </td>
                    <td className="py-1.5 px-2 font-mono text-[11px] text-gray-600 dark:text-neutral-400 whitespace-nowrap">
                      {m.modified_at}
                    </td>
                    <td className="py-1.5 px-2">
                      <span
                        className={`px-1.5 py-0.5 rounded-[4px] text-[11px] font-medium ${isError
                          ? "bg-red-100 text-red-700 dark:bg-red-900/50 dark:text-red-300"
                          : m.enabled
                            ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300"
                            : "bg-gray-100 text-gray-600 dark:bg-neutral-800 dark:text-neutral-400"
                          }`}
                      >
                        {m.status}
                      </span>
                    </td>
                    <td
                      className="py-1.5 px-1.5 text-right space-x-1 whitespace-nowrap"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        onClick={() => selectModule(m.id)}
                        className="px-1.5 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px]"
                      >
                        {m.writable ? "Edit" : "View Source"}
                      </button>
                      {!m.is_flake && (
                        <button
                          onClick={() =>
                            setInstallTarget({
                              path: m.path,
                              scope: resolveInstallTarget({
                                kind: m.kind,
                                defaultTarget: defaultInstallTarget,
                              }),
                              isRemote: false,
                            })
                          }
                          className="px-1.5 py-0.5 rounded-[4px] bg-[#0067c0]/10 text-[#0067c0] dark:text-blue-300 hover:bg-[#0067c0]/20 text-[11px]"
                        >
                          Install
                        </button>
                      )}
                      {m.kind === "project" && (
                        <button
                          onClick={() =>
                            api.openDevShell(m.path.replace(/\/[^/]+$/, ""))
                          }
                          className="px-1.5 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px]"
                        >
                          Open DevShell
                        </button>
                      )}
                      <button
                        onClick={() => toggleModuleEnabled(m.id)}
                        className="px-1.5 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px]"
                      >
                        {m.enabled ? "Disable" : "Enable"}
                      </button>
                      {isError && (
                        <button
                          onClick={() =>
                            goToErrorLine(m.rel_path, m.error_line || 1)
                          }
                          className="px-1.5 py-0.5 rounded-[4px] bg-red-600 text-white hover:bg-red-700 text-[11px]"
                        >
                          Show Error
                        </button>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}

        {centerTab === "discovered" && (
          <div className="p-2 space-y-2">
            <div className="flex items-center justify-between gap-2">
              <div className="text-xs text-gray-600 dark:text-neutral-400">
                {discoveringFlakes
                  ? "Scanning directories for flake.nix..."
                  : `Found ${discoveredFlakes.length} flake.nix repository(s)`}
              </div>
              <div className="flex items-center gap-1.5">
                {discoveringFlakes ? (
                  <button
                    onClick={cancelDiscoverFlakes}
                    className="h-7 px-3 rounded-[4px] bg-red-600 hover:bg-red-700 text-white text-xs font-medium"
                  >
                    Cancel Scan
                  </button>
                ) : (
                  <button
                    onClick={() =>
                      discoverFlakes(
                        repoStatus ? [repoStatus.path] : ["~"],
                        4
                      )
                    }
                    className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-xs font-medium"
                  >
                    Scan for Flakes
                  </button>
                )}
              </div>
            </div>

            {discoveredFlakes.length === 0 ? (
              <div className="p-6 text-center text-gray-500 text-xs">
                {discoveringFlakes
                  ? "Walking directories..."
                  : "No flake.nix files discovered yet. Click 'Scan for Flakes' or open a directory."}
              </div>
            ) : (
              <table className="w-full text-left border-collapse text-xs">
                <thead className="border-b border-gray-300 dark:border-neutral-700 text-[11px] text-gray-500">
                  <tr>
                    <th className="py-1.5 px-2">Name</th>
                    <th className="py-1.5 px-2">Directory</th>
                    <th className="py-1.5 px-2">flake.lock</th>
                    <th className="py-1.5 px-2">Git</th>
                    <th className="py-1.5 px-2">Modified</th>
                    <th className="py-1.5 px-2 text-right">Action</th>
                  </tr>
                </thead>
                <tbody>
                  {discoveredFlakes.map((f) => (
                    <tr
                      key={f.flake_path}
                      onClick={() => selectDiscoveredFlake(f)}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-[#eff6fc] dark:hover:bg-[#1a3a5c]/40 cursor-pointer"
                    >
                      <td className="py-1.5 px-2 font-mono font-medium">
                        {f.name}
                      </td>
                      <td className="py-1.5 px-2 font-mono text-gray-600 dark:text-neutral-400 truncate max-w-[260px]">
                        {f.dir_path}
                      </td>
                      <td className="py-1.5 px-2">
                        {f.has_lock ? (
                          <span className="px-1.5 py-0.5 rounded-[4px] bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300 text-[11px]">
                            Yes
                          </span>
                        ) : (
                          <span className="text-gray-400 text-[11px]">No</span>
                        )}
                      </td>
                      <td className="py-1.5 px-2">
                        {f.has_git ? "Yes" : "No"}
                      </td>
                      <td className="py-1.5 px-2 font-mono text-[11px] text-gray-500">
                        {f.modified_at}
                      </td>
                      <td className="py-1.5 px-2 text-right">
                        <button
                          onClick={(e) => {
                            e.stopPropagation();
                            selectDiscoveredFlake(f);
                          }}
                          className="px-2 py-0.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px]"
                        >
                          Open
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {flakeHubResults.length > FH_PAGE_SIZE && (
              <div className="flex items-center justify-between pt-2 border-t border-gray-200 dark:border-neutral-800 text-[11px] text-gray-600 dark:text-neutral-400">
                <span>
                  Showing {(fhCurrentPage - 1) * FH_PAGE_SIZE + 1}–
                  {Math.min(fhCurrentPage * FH_PAGE_SIZE, flakeHubResults.length)} of{" "}
                  {flakeHubResults.length}
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={fhCurrentPage <= 1}
                    onClick={() => setFhPage((p) => Math.max(1, p - 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Prev
                  </button>
                  <span className="font-mono">
                    Page {fhCurrentPage} / {fhTotalPages}
                  </span>
                  <button
                    type="button"
                    disabled={fhCurrentPage >= fhTotalPages}
                    onClick={() => setFhPage((p) => Math.min(fhTotalPages, p + 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Next
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {centerTab === "search" && <UnifiedSearchHub />}

        {centerTab === "flakehub" && (
          <div className="p-2 space-y-2">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                setFhPage(1);
                searchFlakeHub(flakeHubQuery);
              }}
              className="flex items-center gap-2"
            >
              <input
                type="text"
                value={flakeHubQuery}
                onChange={(e) =>
                  useNixDockStore.setState({ flakeHubQuery: e.target.value })
                }
                placeholder="Search FlakeHub (e.g. DeterminateSystems, rust, neovim)..."
                className="flex-1 h-7 px-2.5 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-xs focus:outline-none focus:border-[#0067c0]"
              />
              <label className="flex items-center gap-1 text-[11px] text-gray-600 dark:text-neutral-400 select-none">
                <input
                  type="checkbox"
                  checked={followsNixpkgs}
                  onChange={(e) => setFollowsNixpkgs(e.target.checked)}
                  className="accent-[#0067c0]"
                />
                follows nixpkgs
              </label>
              <button
                type="submit"
                disabled={flakeHubSearching}
                className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-xs font-medium disabled:opacity-50"
              >
                {flakeHubSearching ? "Searching..." : "Search FlakeHub"}
              </button>
            </form>

            {flakeHubResults.length === 0 ? (
              <div className="p-6 text-center text-gray-500 text-xs">
                Query FlakeHub via <code className="font-mono">fh search --json</code> or FlakeHub API.
              </div>
            ) : (
              <table className="w-full text-left border-collapse text-xs">
                <thead className="border-b border-gray-300 dark:border-neutral-700 text-[11px] text-gray-500">
                  <tr>
                    <th className="py-1.5 px-2">Flake Name</th>
                    <th className="py-1.5 px-2">Latest Version</th>
                    <th className="py-1.5 px-2">Description</th>
                    <th className="py-1.5 px-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {pagedFlakeHubResults.map((fh) => (
                    <tr
                      key={fh.full_name}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-gray-50 dark:hover:bg-neutral-800/50"
                    >
                      <td className="py-1.5 px-2 font-mono font-medium">
                        {fh.full_name}
                      </td>
                      <td className="py-1.5 px-2 font-mono text-gray-500">
                        {fh.latest_version}
                      </td>
                      <td className="py-1.5 px-2 text-gray-600 dark:text-neutral-400">
                        {fh.description}
                      </td>
                      <td className="py-1.5 px-2 text-right space-x-1 whitespace-nowrap">
                        {capCache[fh.url] ? (
                          <span
                            className={`px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium ${capCache[fh.url].runnable
                              ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300"
                              : "bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300"
                              }`}
                          >
                            {capCache[fh.url].label}
                          </span>
                        ) : (
                          <button
                            onClick={async () => {
                              try {
                                const cap = await api.inspectFlakeCapabilities(fh.url);
                                setCapCache((prev) => ({ ...prev, [fh.url]: cap }));
                              } catch {
                                // ignore
                              }
                            }}
                            className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                          >
                            Check
                          </button>
                        )}
                        <button
                          disabled={capCache[fh.url] ? !capCache[fh.url].runnable : false}
                          title={
                            capCache[fh.url] && !capCache[fh.url].runnable
                              ? capCache[fh.url].label
                              : "Run temporary"
                          }
                          onClick={() => runTemporary(fh.url)}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px] disabled:opacity-40 disabled:cursor-not-allowed"
                        >
                          Run (Temporary)
                        </button>
                        <button
                          onClick={() => inspectFlakeHub(fh.org, fh.repo)}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                        >
                          Inspect
                        </button>
                        {capCache[fh.url]?.has_devshell && (
                          <button
                            onClick={() => api.openDevShell(fh.url)}
                            className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                          >
                            Open DevShell
                          </button>
                        )}
                        <button
                          onClick={() =>
                            previewAddFlakeHubInput(
                              fh.org,
                              fh.repo,
                              followsNixpkgs
                            )
                          }
                          className="px-2 py-0.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px]"
                        >
                          Add to Root flake.nix
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {flakeHubResults.length > FH_PAGE_SIZE && (
              <div className="flex items-center justify-between pt-2 border-t border-gray-200 dark:border-neutral-800 text-[11px] text-gray-600 dark:text-neutral-400">
                <span>
                  Showing {(fhCurrentPage - 1) * FH_PAGE_SIZE + 1}–
                  {Math.min(fhCurrentPage * FH_PAGE_SIZE, flakeHubResults.length)} of{" "}
                  {flakeHubResults.length}
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={fhCurrentPage <= 1}
                    onClick={() => setFhPage((p) => Math.max(1, p - 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Prev
                  </button>
                  <span className="font-mono">
                    Page {fhCurrentPage} / {fhTotalPages}
                  </span>
                  <button
                    type="button"
                    disabled={fhCurrentPage >= fhTotalPages}
                    onClick={() => setFhPage((p) => Math.min(fhTotalPages, p + 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Next
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {centerTab === "launchers" && (
          <div className="p-2 space-y-2">
            {/* Color Legend + GC Scan */}
            <div className="flex items-center justify-between gap-2 px-1 py-1 text-[11px] flex-wrap">
              <div className="flex items-center gap-2 flex-wrap">
                <span className="px-1.5 py-0.5 rounded bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300 font-medium">
                  Green: Local / Runnable
                </span>
                <span className="px-1.5 py-0.5 rounded bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300 font-medium">
                  Blue: Garbage Collected
                </span>
                <span className="px-1.5 py-0.5 rounded bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300 font-medium">
                  Amber: Internet Cached
                </span>
                <span className="px-1.5 py-0.5 rounded bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-300 font-medium">
                  Red: Last Run Broken
                </span>
              </div>
              <button
                disabled={gcLaunchersLoading}
                onClick={async () => {
                  setGcLaunchersLoading(true);
                  try {
                    const list = await api.listDeadStoreCandidates();
                    setGcLaunchers(list);
                  } catch {
                    // ignore
                  } finally {
                    setGcLaunchersLoading(false);
                  }
                }}
                className="px-2 py-0.5 rounded-[4px] border border-blue-400 text-blue-700 dark:text-blue-300 hover:bg-blue-500/10 text-[11px] disabled:opacity-50 shrink-0 whitespace-nowrap"
              >
                {gcLaunchersLoading ? "Scanning GC..." : "Scan Garbage Collector"}
              </button>
            </div>

            {launchProfiles.length === 0 && installedApps.length === 0 && gcRoots.length === 0 && gcLaunchers.length === 0 ? (
              <div className="p-6 text-center text-gray-500 text-xs">
                No pinned launchers yet. Use <strong>Run from URI... → Pin as Launcher</strong> or click <strong>Scan Garbage Collector</strong>.
              </div>
            ) : (
              <table className="w-full text-left border-collapse text-xs">
                <thead className="border-b border-gray-300 dark:border-neutral-700 text-[11px] text-gray-500">
                  <tr>
                    <th className="py-1.5 px-2">Name</th>
                    <th className="py-1.5 px-2">Source / URI</th>
                    <th className="py-1.5 px-2">Status</th>
                    <th className="py-1.5 px-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {launchProfiles.map((p) => (
                    <tr
                      key={p.id}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-gray-50 dark:hover:bg-neutral-800/50"
                    >
                      <td className="py-1.5 px-2 font-medium">{p.name}</td>
                      <td className="py-1.5 px-2 font-mono text-gray-500 truncate max-w-[220px]">
                        {p.uri}
                      </td>
                      <td className="py-1.5 px-2">
                        <span
                          title={p.last_error || undefined}
                          className={`px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium ${p.status.includes("Failed")
                            ? "bg-red-100 text-red-700 dark:bg-red-900/40 dark:text-red-300"
                            : p.status.startsWith("Cached")
                              ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300"
                              : "bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300"
                            }`}
                        >
                          {p.status}
                        </span>
                      </td>
                      <td className="py-1.5 px-2 text-right space-x-1 whitespace-nowrap">
                        <button
                          onClick={async () => {
                            try {
                              const updated = await api.runLaunchProfile(p.id);
                              setLaunchProfiles((prev) =>
                                prev.map((x) => (x.id === p.id ? updated : x))
                              );
                            } catch {
                              const list = await api.listLaunchProfiles();
                              setLaunchProfiles(list);
                            }
                          }}
                          className="px-2 py-0.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px]"
                        >
                          Run
                        </button>
                        <button
                          onClick={async () => {
                            const updated = await api.clearProfileCache(p.id);
                            setLaunchProfiles((prev) =>
                              prev.map((x) => (x.id === p.id ? updated : x))
                            );
                          }}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 text-[11px]"
                        >
                          Clear Cache
                        </button>
                        {p.desktop_entry_path ? (
                          <button
                            onClick={async () => {
                              const updated = await api.removeDesktopShortcut(p.id);
                              setLaunchProfiles((prev) =>
                                prev.map((x) => (x.id === p.id ? updated : x))
                              );
                            }}
                            className="px-2 py-0.5 rounded-[4px] border border-amber-400 text-amber-700 dark:text-amber-300 text-[11px]"
                          >
                            Remove Shortcut
                          </button>
                        ) : (
                          <button
                            onClick={async () => {
                              const updated = await api.exportDesktopShortcut(p.id, false);
                              setLaunchProfiles((prev) =>
                                prev.map((x) => (x.id === p.id ? updated : x))
                              );
                            }}
                            className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 text-[11px]"
                          >
                            Add to System Menu
                          </button>
                        )}
                        <button
                          onClick={async () => {
                            await api.deleteLaunchProfile(p.id);
                            setLaunchProfiles((prev) => prev.filter((x) => x.id !== p.id));
                          }}
                          className="px-2 py-0.5 rounded-[4px] text-red-600 hover:bg-red-50 dark:hover:bg-red-950/30 text-[11px]"
                        >
                          Delete
                        </button>
                      </td>
                    </tr>
                  ))}
                  {gcRoots.map((name) => (
                    <tr
                      key={`root:${name}`}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-emerald-50/40 dark:hover:bg-emerald-950/20"
                    >
                      <td className="py-1.5 px-2 font-medium">{name}</td>
                      <td className="py-1.5 px-2 font-mono text-gray-500 truncate max-w-[220px]">
                        ~/.local/share/avalaunch/gcroots/{name}
                      </td>
                      <td className="py-1.5 px-2">
                        <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300">
                          GC Root
                        </span>
                      </td>
                      <td className="py-1.5 px-2 text-right space-x-1 whitespace-nowrap">
                        <button
                          onClick={() =>
                            api.runStorePath(`~/.local/share/avalaunch/gcroots/${name}`).catch(() => { })
                          }
                          className="px-2 py-0.5 rounded-[4px] bg-emerald-600 hover:bg-emerald-700 text-white text-[11px]"
                        >
                          Run
                        </button>
                        <button
                          onClick={async () => {
                            await api.removeAvalaunchGcroot(name);
                            setGcRoots((prev) => prev.filter((x) => x !== name));
                          }}
                          className="px-2 py-0.5 rounded-[4px] border border-red-400 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-950/30 text-[11px]"
                        >
                          Unpin / Remove
                        </button>
                      </td>
                    </tr>
                  ))}
                  {installedApps.map((app) => (
                    <tr
                      key={app.desktop_file}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-emerald-50/40 dark:hover:bg-emerald-950/20"
                    >
                      <td className="py-1.5 px-2 font-medium">{app.name}</td>
                      <td className="py-1.5 px-2 font-mono text-gray-500 truncate max-w-[220px]" title={app.exec}>
                        {app.exec}
                      </td>
                      <td className="py-1.5 px-2">
                        <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300">
                          Installed
                        </span>
                      </td>
                      <td className="py-1.5 px-2 text-right whitespace-nowrap">
                        <button
                          onClick={() => api.launchDesktopApp(app.exec).catch(() => { })}
                          className="px-2 py-0.5 rounded-[4px] bg-emerald-600 hover:bg-emerald-700 text-white text-[11px]"
                        >
                          Run
                        </button>
                      </td>
                    </tr>
                  ))}
                  {discoveredFlakes
                    .filter((f) => {
                      const nameKey = f.name.toLowerCase();
                      const pathKey = f.dir_path.toLowerCase();
                      const inProfiles = launchProfiles.some(
                        (p) =>
                          p.name.toLowerCase() === nameKey ||
                          p.uri.toLowerCase().includes(pathKey)
                      );
                      const inInstalled = installedApps.some(
                        (a) => a.name.toLowerCase() === nameKey
                      );
                      return !inProfiles && !inInstalled;
                    })
                    .map((f) => (
                      <tr
                        key={f.flake_path}
                        className="border-b border-gray-200 dark:border-neutral-800 hover:bg-amber-50/40 dark:hover:bg-amber-950/20"
                      >
                        <td className="py-1.5 px-2 font-medium">{f.name}</td>
                        <td className="py-1.5 px-2 font-mono text-gray-500 truncate max-w-[220px]" title={f.flake_path}>
                          {f.dir_path}
                        </td>
                        <td className="py-1.5 px-2">
                          <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300">
                            Flake
                          </span>
                        </td>
                        <td className="py-1.5 px-2 text-right whitespace-nowrap">
                          <button
                            onClick={() => runTemporary(f.dir_path)}
                            className="px-2 py-0.5 rounded-[4px] bg-amber-600 hover:bg-amber-700 text-white text-[11px]"
                          >
                            Run
                          </button>
                        </td>
                      </tr>
                    ))}
                  {gcLaunchers
                    .filter(
                      (g) =>
                        !normalizedQuery ||
                        g.name.toLowerCase().includes(normalizedQuery) ||
                        g.store_path.toLowerCase().includes(normalizedQuery)
                    )
                    .map((g) => (
                      <tr
                        key={g.store_path}
                        className="border-b border-gray-200 dark:border-neutral-800 hover:bg-blue-50/40 dark:hover:bg-blue-950/20"
                      >
                        <td className="py-1.5 px-2 font-medium">{g.name}</td>
                        <td className="py-1.5 px-2 font-mono text-gray-500 truncate max-w-[220px]" title={g.store_path}>
                          {g.store_path}
                        </td>
                        <td className="py-1.5 px-2">
                          <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300">
                            Garbage Collected
                          </span>
                        </td>
                        <td className="py-1.5 px-2 text-right space-x-1 whitespace-nowrap">
                          <button
                            onClick={() => api.runStorePath(g.store_path).catch(() => { })}
                            className="px-2 py-0.5 rounded-[4px] border border-blue-400 text-blue-700 dark:text-blue-300 hover:bg-blue-500/10 text-[11px]"
                          >
                            Run
                          </button>
                          <button
                            onClick={async () => {
                              try {
                                await api.rescueDeadStoreItem(g.store_path, g.name, true);
                                setGcLaunchers((prev) => prev.filter((x) => x.store_path !== g.store_path));
                                api.listAvalaunchGcroots().then(setGcRoots).catch(() => { });
                              } catch {
                                // ignore
                              }
                            }}
                            className="px-2 py-0.5 rounded-[4px] bg-blue-600 hover:bg-blue-700 text-white text-[11px]"
                          >
                            Rescue → GC Root + .nix
                          </button>
                        </td>
                      </tr>
                    ))}
                </tbody>
              </table>
            )}
            {flakeHubResults.length > FH_PAGE_SIZE && (
              <div className="flex items-center justify-between pt-2 border-t border-gray-200 dark:border-neutral-800 text-[11px] text-gray-600 dark:text-neutral-400">
                <span>
                  Showing {(fhCurrentPage - 1) * FH_PAGE_SIZE + 1}–
                  {Math.min(fhCurrentPage * FH_PAGE_SIZE, flakeHubResults.length)} of{" "}
                  {flakeHubResults.length}
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={fhCurrentPage <= 1}
                    onClick={() => setFhPage((p) => Math.max(1, p - 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Prev
                  </button>
                  <span className="font-mono">
                    Page {fhCurrentPage} / {fhTotalPages}
                  </span>
                  <button
                    type="button"
                    disabled={fhCurrentPage >= fhTotalPages}
                    onClick={() => setFhPage((p) => Math.min(fhTotalPages, p + 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Next
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {centerTab === "diff" && (
          <div className="p-2">
            {diffs.length === 0 ? (
              <div className="p-6 text-center text-gray-500 text-xs">
                Run Dry-Build to see package &amp; service closure diffs (nvd / nix store diff-closures).
              </div>
            ) : (
              <table className="w-full text-left border-collapse text-xs">
                <thead className="border-b border-gray-300 dark:border-neutral-700 text-[11px] text-gray-500">
                  <tr>
                    <th className="py-1.5 px-2">Action</th>
                    <th className="py-1.5 px-2">Package</th>
                    <th className="py-1.5 px-2">Old Version</th>
                    <th className="py-1.5 px-2">New Version</th>
                  </tr>
                </thead>
                <tbody>
                  {diffs.map((d, i) => (
                    <tr
                      key={i}
                      className="border-b border-gray-200 dark:border-neutral-800"
                    >
                      <td className="py-1.5 px-2 font-medium">{d.action}</td>
                      <td className="py-1.5 px-2 font-mono">{d.name}</td>
                      <td className="py-1.5 px-2 font-mono text-gray-500">
                        {d.old_version}
                      </td>
                      <td className="py-1.5 px-2 font-mono text-emerald-600 dark:text-emerald-400">
                        {d.new_version}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {flakeHubResults.length > FH_PAGE_SIZE && (
              <div className="flex items-center justify-between pt-2 border-t border-gray-200 dark:border-neutral-800 text-[11px] text-gray-600 dark:text-neutral-400">
                <span>
                  Showing {(fhCurrentPage - 1) * FH_PAGE_SIZE + 1}–
                  {Math.min(fhCurrentPage * FH_PAGE_SIZE, flakeHubResults.length)} of{" "}
                  {flakeHubResults.length}
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={fhCurrentPage <= 1}
                    onClick={() => setFhPage((p) => Math.max(1, p - 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Prev
                  </button>
                  <span className="font-mono">
                    Page {fhCurrentPage} / {fhTotalPages}
                  </span>
                  <button
                    type="button"
                    disabled={fhCurrentPage >= fhTotalPages}
                    onClick={() => setFhPage((p) => Math.min(fhTotalPages, p + 1))}
                    className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
                  >
                    Next
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
      <InstallModuleModal
        modulePath={installTarget?.path ?? null}
        initialScope={installTarget?.scope}
        isRemoteFlake={installTarget?.isRemote}
        onClose={() => setInstallTarget(null)}
      />
    </div>
  );
};
