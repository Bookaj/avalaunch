import React, { useState } from "react";
import {
  CheckCircle2,
  AlertTriangle,
  CircleSlash,
  ArrowUpDown,
  Plus,
  FolderOpen,
} from "lucide-react";
import { useNixDockStore } from "../store";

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
    searchResults,
    addPackageAsModule,
    flakeHubQuery,
    flakeHubResults,
    flakeHubSearching,
    searchFlakeHub,
    inspectFlakeHub,
    previewAddFlakeHubInput,
    runTemporary,
    diffs,
    goToErrorLine,
  } = useNixDockStore();

  const [followsNixpkgs, setFollowsNixpkgs] = useState(true);

  const [sortKey, setSortKey] = useState<SortKey>("rel_path");
  const [sortAsc, setSortAsc] = useState(true);

  const sortedModules = [...modules].sort((a, b) => {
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
    `px-3 py-1.5 text-xs font-medium border-b-2 transition-colors ${
      active
        ? "border-[#0067c0] text-[#0067c0] dark:text-blue-400 bg-white dark:bg-[#1e1e1e]"
        : "border-transparent text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
    }`;

  return (
    <div className="flex-1 min-w-0 flex flex-col bg-white dark:bg-[#1e1e1e] border-r border-gray-300 dark:border-neutral-700 overflow-hidden">
      {/* Tab Header */}
      <div className="flex items-center bg-[#f3f3f3] dark:bg-[#252526] border-b border-gray-300 dark:border-neutral-700 px-2 select-none">
        <button
          onClick={() => setCenterTab("modules")}
          className={tabClass(centerTab === "modules")}
        >
          Modules List ({modules.length})
        </button>
        <button
          onClick={() => setCenterTab("search")}
          className={tabClass(centerTab === "search")}
        >
          Package Search ({searchResults.length})
        </button>
        <button
          onClick={() => setCenterTab("flakehub")}
          className={tabClass(centerTab === "flakehub")}
        >
          FlakeHub ({flakeHubResults.length})
        </button>
        <button
          onClick={() => setCenterTab("diff")}
          className={tabClass(centerTab === "diff")}
        >
          Changes Diff ({diffs.length})
        </button>
      </div>

      {/* Tab Content */}
      <div className="flex-1 overflow-auto">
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
                        onChange={() => {}}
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
                        <span className="truncate max-w-[240px]" title={m.rel_path}>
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
                        className={`px-1.5 py-0.5 rounded-[4px] text-[11px] font-medium ${
                          isError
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
                      className="py-1.5 px-2 text-right space-x-1 whitespace-nowrap"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        onClick={() => selectModule(m.id)}
                        className="px-1.5 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px]"
                      >
                        Edit
                      </button>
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

        {centerTab === "search" && (
          <div className="p-2">
            {searchResults.length === 0 ? (
              <div className="p-6 text-center text-gray-500 text-xs">
                Use the top search bar (Ctrl+K) to search Nix packages.
              </div>
            ) : (
              <table className="w-full text-left border-collapse text-xs">
                <thead className="border-b border-gray-300 dark:border-neutral-700 text-[11px] text-gray-500">
                  <tr>
                    <th className="py-1.5 px-2">Package</th>
                    <th className="py-1.5 px-2">Version</th>
                    <th className="py-1.5 px-2">Description</th>
                    <th className="py-1.5 px-2 text-right">Action</th>
                  </tr>
                </thead>
                <tbody>
                  {searchResults.map((pkg) => (
                    <tr
                      key={pkg.attr_path}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-gray-50 dark:hover:bg-neutral-800/50"
                    >
                      <td className="py-1.5 px-2 font-mono font-medium">
                        {pkg.pname}
                      </td>
                      <td className="py-1.5 px-2 font-mono text-gray-500">
                        {pkg.version}
                      </td>
                      <td className="py-1.5 px-2 text-gray-600 dark:text-neutral-400">
                        {pkg.description}
                      </td>
                      <td className="py-1.5 px-2 text-right space-x-1 whitespace-nowrap">
                        <button
                          onClick={() => runTemporary(`nixpkgs#${pkg.pname}`)}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                        >
                          Run (Temporary)
                        </button>
                        <button
                          onClick={() => addPackageAsModule(pkg, "home")}
                          className="px-2 py-0.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] inline-flex items-center gap-1"
                        >
                          <Plus className="w-3 h-3" />
                          Home .nix
                        </button>
                        <button
                          onClick={() => addPackageAsModule(pkg, "system")}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                        >
                          System .nix
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}

        {centerTab === "flakehub" && (
          <div className="p-2 space-y-2">
            <form
              onSubmit={(e) => {
                e.preventDefault();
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
                  {flakeHubResults.map((fh) => (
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
                        <button
                          onClick={() => runTemporary(fh.url)}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                        >
                          Run (Temporary)
                        </button>
                        <button
                          onClick={() => inspectFlakeHub(fh.org, fh.repo)}
                          className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px]"
                        >
                          Inspect
                        </button>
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
          </div>
        )}
      </div>
    </div>
  );
};
