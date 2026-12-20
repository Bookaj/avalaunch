import React, { useState } from "react";
import { X, FolderSync, CheckCircle2, AlertTriangle, ArrowRight } from "lucide-react";
import { api } from "../api";
import { useNixDockStore } from "../store";
import type { MigrationManifest } from "../types";

export const MigrateWorkspaceModal: React.FC<{
  open: boolean;
  onClose: () => void;
}> = ({ open, onClose }) => {
  const { openRepoPath, autoScan } = useNixDockStore();
  const [targetWorkspace, setTargetWorkspace] = useState("~/avalaunch-workspace");
  const [manifest, setManifest] = useState<MigrationManifest | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!open) return null;

  const handleRunMigration = async () => {
    setBusy(true);
    setError(null);
    try {
      const res = await api.runWorkspaceMigration(targetWorkspace);
      setManifest(res);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSwitch = async () => {
    if (!manifest || !manifest.parse_ok) return;
    await openRepoPath(manifest.workspace_dir);
    await autoScan(manifest.workspace_dir);
    onClose();
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-3xl bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden flex flex-col max-h-[85vh]">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between shrink-0">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <FolderSync className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>Migrate All Flakes to Unified Workspace (Non-Destructive)</span>
          </div>
          <button
            onClick={onClose}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="p-3 space-y-3 text-xs overflow-y-auto flex-1">
          <div className="flex items-end gap-2">
            <div className="flex-1">
              <label className="block font-medium mb-1">
                New Isolated Workspace Directory (originals on disk are never modified)
              </label>
              <input
                type="text"
                value={targetWorkspace}
                onChange={(e) => setTargetWorkspace(e.target.value)}
                className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
              />
            </div>
            <button
              type="button"
              disabled={busy}
              onClick={handleRunMigration}
              className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium disabled:opacity-50"
            >
              {busy ? "Migrating..." : "Run Non-Destructive Migration"}
            </button>
          </div>

          {error && (
            <div className="p-2 rounded-[4px] bg-red-50 dark:bg-red-950/30 border border-red-200 dark:border-red-800 text-red-700 dark:text-red-300">
              {error}
            </div>
          )}

          {manifest && (
            <div className="space-y-3">
              <div className="flex items-center gap-3 p-2 rounded-[4px] bg-[#fafafa] dark:bg-[#1e1e1e] border border-gray-200 dark:border-neutral-700">
                <span className="font-medium">{manifest.summary}</span>
                <span
                  className={`px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium inline-flex items-center gap-1 ${
                    manifest.parse_ok
                      ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300"
                      : "bg-red-100 text-red-700 dark:bg-red-900/40 dark:text-red-300"
                  }`}
                >
                  <CheckCircle2 className="w-3 h-3" />
                  Parse: {manifest.parse_ok ? "OK" : "Failed"}
                </span>
                <span
                  className={`px-1.5 py-0.5 rounded-[4px] text-[10px] font-medium ${
                    manifest.flake_check_ok
                      ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300"
                      : "bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300"
                  }`}
                >
                  Flake Check: {manifest.flake_check_ok ? "Passed" : "Needs Review"}
                </span>
              </div>

              {manifest.collisions.length > 0 && (
                <div className="p-2 rounded-[4px] bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800 space-y-1">
                  <div className="font-semibold flex items-center gap-1 text-amber-800 dark:text-amber-300">
                    <AlertTriangle className="w-3.5 h-3.5" />
                    Input Collisions Resolved ({manifest.collisions.length})
                  </div>
                  {manifest.collisions.map((c, i) => (
                    <div key={i} className="font-mono text-[11px]">
                      <code>{c.input_name}</code> ({c.source_a} vs {c.source_b}) → renamed to{" "}
                      <code>{c.resolved_name}</code>
                    </div>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-2 gap-2">
                <div className="border border-gray-200 dark:border-neutral-700 rounded-[4px] p-2 max-h-40 overflow-y-auto">
                  <div className="font-semibold mb-1">Original Disk Flakes</div>
                  {manifest.sources.map((s) => (
                    <div key={s.flake_path} className="py-0.5 font-mono text-[11px] truncate">
                      [{s.kind}] {s.source_dir} ({s.comments_preserved} comments)
                    </div>
                  ))}
                </div>
                <div className="border border-gray-200 dark:border-neutral-700 rounded-[4px] p-2 max-h-40 overflow-y-auto">
                  <div className="font-semibold mb-1">Unified Workspace Preview</div>
                  <pre className="font-mono text-[10px] whitespace-pre-wrap">
                    {manifest.diff_preview}
                  </pre>
                </div>
              </div>
            </div>
          )}
        </div>

        <div className="p-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-t border-gray-300 dark:border-neutral-700 flex justify-end gap-2 shrink-0 text-xs">
          <button
            type="button"
            onClick={onClose}
            className="h-7 px-3 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            Close
          </button>
          <button
            type="button"
            disabled={!manifest || !manifest.parse_ok}
            onClick={handleSwitch}
            className="h-7 px-3 rounded-[4px] bg-emerald-600 hover:bg-emerald-700 text-white font-medium inline-flex items-center gap-1 disabled:opacity-40"
          >
            Switch to New Schema
            <ArrowRight className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};
