import React from "react";
import {
  Play,
  Plus,
  FileCode2,
  RefreshCw,
  AlertTriangle,
  Clock,
  XCircle,
  ExternalLink,
  Search,
} from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";
import type { SearchScope, UnifiedSearchItem } from "../types";

export function filterItemsByScope(
  items: UnifiedSearchItem[],
  scope: SearchScope
): UnifiedSearchItem[] {
  if (scope === "all") return items;
  return items.filter((it) => {
    if (scope === "packages") return it.kind === "package";
    if (scope === "hm_options")
      return it.kind === "hm_option" || (it.kind === "snippet" && it.target_scope === "home");
    if (scope === "nixos_options")
      return it.kind === "nixos_option" || (it.kind === "snippet" && it.target_scope === "system");
    if (scope === "flakes") return it.kind === "flake" || it.kind === "launcher";
    return true;
  });
}

export const SearchScopePills: React.FC<{ compact?: boolean }> = ({ compact = false }) => {
  const { searchScope, setSearchScope, scopeCounts } = useNixDockStore();

  const pills: { id: SearchScope; label: string; count: number }[] = [
    { id: "all", label: "All", count: scopeCounts.all },
    { id: "packages", label: "Packages", count: scopeCounts.packages },
    { id: "hm_options", label: "HM Options", count: scopeCounts.hm_options },
    { id: "nixos_options", label: "NixOS Options", count: scopeCounts.nixos_options },
    { id: "flakes", label: "Flakes", count: scopeCounts.flakes },
  ];

  return (
    <div className={`flex items-center gap-1 flex-wrap ${compact ? "px-2 py-1.5 border-b border-gray-200 dark:border-neutral-700 bg-[#f8f8f8] dark:bg-[#232324]" : ""}`}>
      {pills.map((p) => {
        const active = searchScope === p.id;
        return (
          <button
            key={p.id}
            type="button"
            onClick={() => setSearchScope(p.id)}
            className={`px-2 py-0.5 rounded-[4px] text-[11px] font-medium transition-colors border ${active
              ? "bg-[#0067c0] text-white border-[#0067c0]"
              : "bg-white dark:bg-[#1e1e1e] text-gray-700 dark:text-neutral-300 border-gray-300 dark:border-neutral-700 hover:border-[#0067c0]"
              }`}
          >
            {p.label} ({p.count})
          </button>
        );
      })}
    </div>
  );
};

const kindBadge = (kind: string) => {
  switch (kind) {
    case "package":
      return {
        label: "Package",
        cls: "bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300",
      };
    case "hm_option":
      return {
        label: "HM Option",
        cls: "bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300",
      };
    case "nixos_option":
      return {
        label: "NixOS Option",
        cls: "bg-teal-100 text-teal-800 dark:bg-teal-900/40 dark:text-teal-300",
      };
    case "snippet":
      return {
        label: "Snippet",
        cls: "bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300",
      };
    case "launcher":
      return {
        label: "Launcher",
        cls: "bg-indigo-100 text-indigo-800 dark:bg-indigo-900/40 dark:text-indigo-300",
      };
    default:
      return {
        label: "Flake",
        cls: "bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300",
      };
  }
};

export const UnifiedResultRow: React.FC<{
  item: UnifiedSearchItem;
  compact?: boolean;
  onActionDone?: () => void;
}> = ({ item, compact = false, onActionDone }) => {
  const {
    runTemporary,
    addPackageAsModule,
    insertOptionSnippet,
    selectModule,
    runUnifiedSearch,
    defaultInstallTarget,
    tools,
    batchQueue,
    toggleBatchItem,
    previewAddFlakeHubInput,
    setCenterTab,
  } = useNixDockStore();

  const badge = kindBadge(item.kind);
  const isStale = item.cache_status === "stale_ttl" || item.cache_status === "lock_mismatch";
  const isMissing = item.cache_status === "missing";
  const isChecked = Boolean(batchQueue[item.id]);
  const [detailsOpen, setDetailsOpen] = React.useState(false);

  const manualRunCmd = item.run_ref ? `nix run ${item.run_ref}` : null;
  const manualSnippet =
    item.snippet ||
    (item.kind === "package"
      ? `environment.systemPackages = with pkgs; [ ${item.title} ];`
      : item.flake_ref
        ? `# Add to flake.nix inputs:\n# ${item.title}.url = "${item.flake_ref}";`
        : null);

  return (
    <div
      className={`border-b last:border-b-0 border-gray-200 dark:border-neutral-800 ${isMissing ? "opacity-80 bg-red-50/40 dark:bg-red-950/15" : ""}`}
    >
      <div className="px-3 py-2 hover:bg-gray-50 dark:hover:bg-neutral-800/50 flex items-center justify-between gap-2">
      <input
        type="checkbox"
        checked={isChecked}
        disabled={isMissing}
        onChange={() => toggleBatchItem(item)}
        title={isMissing ? "Missing tombstone cannot be batch-installed" : "Select for batch install"}
        className="w-3.5 h-3.5 accent-[#0067c0] shrink-0 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
      />
      <div
        onClick={() => setDetailsOpen((v) => !v)}
        title="Click to show/hide details & manual install instructions"
        className="min-w-0 flex-1 cursor-pointer"
      >
        <div className="flex items-center gap-1.5 flex-wrap">
          <span className={`px-1.5 py-0.5 rounded-[4px] text-[10px] font-semibold ${badge.cls}`}>
            {badge.label}
          </span>
          <span className="font-mono font-semibold text-xs truncate">{item.title}</span>
          {item.version && (
            <span className="text-[11px] font-mono text-gray-500">{item.version}</span>
          )}
          <span className="text-[10px] px-1.5 py-0.2 rounded bg-gray-100 dark:bg-neutral-800 text-gray-500">
            {item.source}
          </span>
          {item.cached_hint && item.cache_status === "fresh" && (
            <span
              title="Detected in local /nix/store — instant run"
              className="px-1.5 py-0.5 rounded-[4px] bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300 text-[10px] font-medium"
            >
              In /nix/store
            </span>
          )}
          {isStale && (
            <span
              title={`Cached at ${item.fetched_at || "unknown"} — verify in background`}
              className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[4px] bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300 text-[10px] font-medium"
            >
              <Clock className="w-2.5 h-2.5" />
              {item.cache_status === "lock_mismatch" ? "Lock changed — verify" : "Stale cache"}
            </span>
          )}
          {isMissing && (
            <span
              title={item.missing_reason || "No longer present in current lock"}
              className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[4px] bg-red-100 text-red-700 dark:bg-red-900/50 dark:text-red-300 text-[10px] font-medium"
            >
              <XCircle className="w-2.5 h-2.5" />
              Missing ({item.last_seen_at ? "archived" : "removed"})
            </span>
          )}
        </div>
        <div className="text-[11px] text-gray-600 dark:text-neutral-400 truncate mt-0.5">
          {item.description || item.subtitle}
        </div>
        {(item.run_ref || item.flake_ref) && (
          <div className="text-[10px] font-mono text-[#0067c0] dark:text-blue-400 truncate mt-0.5">
            {item.run_ref || item.flake_ref}
          </div>
        )}
        {!compact && item.sub_options.length > 0 && (
          <div className="text-[10px] font-mono text-gray-500 mt-0.5 truncate">
            Sub-options: {item.sub_options.join(", ")}
          </div>
        )}
        {isMissing && item.missing_reason && (
          <div className="text-[10px] text-red-600 dark:text-red-400 mt-0.5 flex items-center gap-1">
            <AlertTriangle className="w-3 h-3 shrink-0" />
            <span>{item.missing_reason}</span>
          </div>
        )}
      </div>

      <div className="flex items-center gap-1 shrink-0">
        {item.run_ref && !isMissing && (
          <button
            type="button"
            onClick={() => {
              onActionDone?.();
              runTemporary(item.run_ref!);
            }}
            className="px-2 py-1 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px] flex items-center gap-1"
            title={`nix run ${item.run_ref}`}
          >
            <Play className="w-3 h-3" />
            Run
          </button>
        )}

        {item.kind === "launcher" && !isMissing && (item.run_ref || item.flake_ref) && (
          <button
            type="button"
            title="Install launcher as a declarative flake module"
            onClick={() => {
              toggleBatchItem({
                ...item,
                kind: "package",
                source: "launcher",
              });
              onActionDone?.();
            }}
            className="px-2 py-1 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] flex items-center gap-1"
          >
            <Plus className="w-3 h-3" />
            Install
          </button>
        )}

        {(item.kind === "hm_option" || item.kind === "nixos_option" || item.kind === "snippet") && (
          <button
            type="button"
            disabled={isMissing}
            title={
              isMissing
                ? item.missing_reason || "Option missing"
                : `Install as ${item.target_scope === "home" ? "Home Manager" : "NixOS"} module`
            }
            onClick={async () => {
              await insertOptionSnippet(item, "new_module");
              onActionDone?.();
            }}
            className="px-2 py-1 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] flex items-center gap-1 disabled:opacity-40 disabled:cursor-not-allowed"
          >
            <FileCode2 className="w-3 h-3" />
            Install
          </button>
        )}

        {item.kind === "flake" && item.source === "FlakeHub" && (
          <button
            type="button"
            title="Preview adding FlakeHub input to root flake.nix"
            onClick={async () => {
              const [org, repo] = item.title.split("/");
              if (org && repo) {
                await previewAddFlakeHubInput(org, repo, true);
                onActionDone?.();
              }
            }}
            className="px-2 py-1 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] flex items-center gap-1"
          >
            <Plus className="w-3 h-3" />
            Install
          </button>
        )}

        {item.kind === "flake" && item.source === "local-module" && item.module_id && (
          <button
            type="button"
            title="Open Modules List to install or enable this local module"
            onClick={() => {
              selectModule(item.module_id!);
              setCenterTab("modules");
              onActionDone?.();
            }}
            className="px-2 py-1 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] flex items-center gap-1"
          >
            <Plus className="w-3 h-3" />
            Install
          </button>
        )}

        {item.kind === "package" && (
          <button
            type="button"
            disabled={isMissing}
            title={isMissing ? item.missing_reason || "Package missing" : `Add to ${defaultInstallTarget} .nix`}
            onClick={async () => {
              await addPackageAsModule(
                {
                  attr_path: item.subtitle,
                  pname: item.title,
                  version: item.version || "",
                  description: item.description,
                },
                defaultInstallTarget
              );
              onActionDone?.();
            }}
            className="px-2 py-1 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] flex items-center gap-1 disabled:opacity-40 disabled:cursor-not-allowed"
          >
            <Plus className="w-3 h-3" />
            Add to Flake
          </button>
        )}

        {item.module_id && (
          <button
            type="button"
            onClick={() => {
              selectModule(item.module_id!);
              onActionDone?.();
            }}
            className="px-2 py-1 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px]"
          >
            Open
          </button>
        )}

        {isStale && (
          <button
            type="button"
            onClick={() => runUnifiedSearch()}
            className="px-2 py-1 rounded-[4px] border border-amber-400 text-amber-700 dark:text-amber-300 text-[11px] flex items-center gap-1"
            title="Re-verify against current flake.lock"
          >
            <RefreshCw className="w-3 h-3" />
            Re-check
          </button>
        )}

        {tools?.nix_software_center && item.kind === "package" && (
          <button
            type="button"
            onClick={() => api.launchExternalTool("nix-software-center")}
            title="Open in Nix Software Center"
            className="p-1 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <ExternalLink className="w-3 h-3" />
          </button>
        )}
      </div>
      </div>

      {detailsOpen && (
        <div className="px-3 pb-2.5 pt-1.5 bg-[#fafafa] dark:bg-[#1e1e1e] border-t border-gray-200 dark:border-neutral-800 text-[11px] space-y-1.5">
          {item.description && (
            <div className="text-gray-700 dark:text-neutral-300 whitespace-pre-wrap">
              {item.description}
            </div>
          )}
          <div className="flex flex-wrap gap-x-3 gap-y-0.5 text-[10px] text-gray-500">
            <span><strong>Source:</strong> {item.source}</span>
            <span><strong>Kind:</strong> {item.kind}</span>
            {item.version && <span><strong>Version:</strong> {item.version}</span>}
            <span><strong>Cache:</strong> {item.cache_status}</span>
            {item.unfree_hint && <span className="text-amber-600">unfree</span>}
          </div>
          {manualRunCmd && (
            <div className="flex items-center justify-between gap-2 px-2 py-1 rounded bg-white dark:bg-[#252526] border border-gray-200 dark:border-neutral-700 font-mono text-[10px]">
              <span className="truncate">{manualRunCmd}</span>
              <button
                type="button"
                onClick={() => navigator.clipboard?.writeText(manualRunCmd)}
                className="text-[#0067c0] hover:underline shrink-0"
              >
                Copy
              </button>
            </div>
          )}
          {manualSnippet && (
            <div className="space-y-1">
              <div className="flex items-center justify-between text-[10px] text-gray-500">
                <span>Manual Nix snippet</span>
                <button
                  type="button"
                  onClick={() => navigator.clipboard?.writeText(manualSnippet)}
                  className="text-[#0067c0] hover:underline"
                >
                  Copy
                </button>
              </div>
              <pre className="p-2 rounded bg-white dark:bg-[#252526] border border-gray-200 dark:border-neutral-700 font-mono text-[10px] overflow-x-auto">
                {manualSnippet}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export const UnifiedSearchHub: React.FC = () => {
  const {
    searchQuery,
    setSearchQuery,
    searchScope,
    unifiedResults,
    searching,
    optionsSource,
    searchPage,
    setSearchPage,
    runUnifiedSearch,
    refreshOptionsIndex,
  } = useNixDockStore();

  const filtered = filterItemsByScope(unifiedResults, searchScope);
  const PAGE_SIZE = 50;
  const totalPages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const currentPage = Math.min(searchPage, totalPages);
  const paged = filtered.slice(
    (currentPage - 1) * PAGE_SIZE,
    currentPage * PAGE_SIZE
  );

  return (
    <div className="p-2 space-y-2">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          runUnifiedSearch(searchQuery);
        }}
        className="flex items-center gap-2"
      >
        <div className="relative flex-1 flex items-center">
          <Search className="w-3.5 h-3.5 text-gray-400 absolute left-2.5 pointer-events-none" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search packages, HM/NixOS options (e.g. obs studio), flakes..."
            className="w-full h-7 pl-8 pr-2.5 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-xs focus:outline-none focus:border-[#0067c0]"
          />
        </div>
        <button
          type="submit"
          disabled={searching}
          className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-xs font-medium disabled:opacity-50"
        >
          {searching ? "Searching..." : "Search"}
        </button>
        <button
          type="button"
          onClick={refreshOptionsIndex}
          title={`Options index source: ${optionsSource}`}
          className="h-7 px-2.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-xs flex items-center gap-1"
        >
          <RefreshCw className="w-3 h-3" />
          Re-index Options ({optionsSource})
        </button>
      </form>

      <SearchScopePills />

      {filtered.length === 0 ? (
        <div className="p-6 text-center text-gray-500 text-xs">
          {searchQuery.trim()
            ? searching
              ? "Searching packages, options, and flakes..."
              : "No matching items in this scope."
            : "Type a query above or in the top search bar (Ctrl+K) to search Packages, Home Manager Options, NixOS Options, and Flakes."}
        </div>
      ) : (
        <div className="border border-gray-200 dark:border-neutral-800 rounded-[4px] bg-white dark:bg-[#1e1e1e]">
          {paged.map((item) => (
            <UnifiedResultRow key={item.id} item={item} />
          ))}
        </div>
      )}

      {filtered.length > PAGE_SIZE && (
        <div className="flex items-center justify-between pt-2 border-t border-gray-200 dark:border-neutral-800 text-[11px] text-gray-600 dark:text-neutral-400">
          <span>
            Showing {(currentPage - 1) * PAGE_SIZE + 1}–
            {Math.min(currentPage * PAGE_SIZE, filtered.length)} of {filtered.length}
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={currentPage <= 1}
              onClick={() => setSearchPage(currentPage - 1)}
              className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
            >
              Prev
            </button>
            <span className="font-mono">
              Page {currentPage} / {totalPages}
            </span>
            <button
              type="button"
              disabled={currentPage >= totalPages}
              onClick={() => setSearchPage(currentPage + 1)}
              className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 disabled:opacity-40"
            >
              Next
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
