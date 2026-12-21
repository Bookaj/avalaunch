import React from "react";
import { Layers, X, Undo2 } from "lucide-react";
import { useNixDockStore } from "../store";
import type { BatchLayoutMode } from "../types";

export const BatchStagingBar: React.FC = () => {
  const {
    batchQueue,
    batchLayoutMode,
    setBatchLayoutMode,
    previewBatchInstall,
    clearBatch,
    rollbackLastBatch,
    defaultInstallTarget,
    setDefaultInstallTarget,
  } = useNixDockStore();

  const items = Object.values(batchQueue);
  if (items.length === 0) return null;

  const pkgCount = items.filter((i) => i.kind === "package").length;
  const optCount = items.filter(
    (i) => i.kind === "hm_option" || i.kind === "nixos_option" || i.kind === "snippet"
  ).length;
  const flakeCount = items.filter((i) => i.kind === "flake").length;

  return (
    <div className="h-8 px-3 bg-[#eff6fc] dark:bg-[#1a2c3e] border-t border-[#0067c0]/30 flex items-center justify-between gap-2 text-[11px] select-none shrink-0">
      <div className="flex items-center gap-2 min-w-0">
        <Layers className="w-3.5 h-3.5 text-[#0067c0] shrink-0" />
        <span className="font-semibold text-[#0067c0] dark:text-blue-300 whitespace-nowrap">
          Selected: {items.length}
        </span>
        <span className="text-gray-600 dark:text-neutral-300 truncate">
          ({pkgCount} pkg, {optCount} opt, {flakeCount} flake)
        </span>
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        <select
          value={defaultInstallTarget}
          onChange={(e) => setDefaultInstallTarget(e.target.value as "home" | "system")}
          title="Default target scope for selected packages"
          className="h-6 px-1.5 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-600 text-[11px]"
        >
          <option value="home">Target: Home</option>
          <option value="system">Target: System</option>
        </select>

        <select
          value={batchLayoutMode}
          onChange={(e) => setBatchLayoutMode(e.target.value as BatchLayoutMode)}
          title="Batch file layout mode"
          className="h-6 px-1.5 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-600 text-[11px]"
        >
          <option value="separate">Separate .nix per item</option>
          <option value="combined">Combined bundle</option>
          <option value="append_active">Append to active module</option>
        </select>

        <button
          type="button"
          onClick={previewBatchInstall}
          className="h-6 px-2.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium"
        >
          Preview Diff &amp; Apply
        </button>

        <button
          type="button"
          onClick={rollbackLastBatch}
          title="Undo last applied batch transaction"
          className="h-6 px-2 rounded-[4px] border border-gray-300 dark:border-neutral-600 bg-white dark:bg-[#1e1e1e] hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-1"
        >
          <Undo2 className="w-3 h-3" />
          Undo
        </button>

        <button
          type="button"
          onClick={clearBatch}
          title="Clear batch selection"
          className="h-6 px-1.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 bg-white dark:bg-[#1e1e1e] hover:bg-gray-100 dark:hover:bg-neutral-700"
        >
          <X className="w-3 h-3" />
        </button>
      </div>
    </div>
  );
};
