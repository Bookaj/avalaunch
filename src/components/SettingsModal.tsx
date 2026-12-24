import React, { useEffect, useState } from "react";
import { X, Settings, CheckCircle2 } from "lucide-react";
import { api } from "../api";
import { useNixDockStore } from "../store";
import type { Scope } from "../types";

export const SettingsModal: React.FC<{
  open: boolean;
  onClose: () => void;
}> = ({ open, onClose }) => {
  const {
    darkMode,
    toggleDarkMode,
    allowUnfree,
    setAllowUnfree,
    defaultInstallTarget,
    setDefaultInstallTarget,
    experimentalEnabled,
    setExperimentalEnabled,
  } = useNixDockStore();

  const [memHigh, setMemHigh] = useState("4G");
  const [memMax, setMemMax] = useState("6G");
  const [cpuQuota, setCpuQuota] = useState("200%");
  const [saved, setSaved] = useState(false);
  const [cacheMsg, setCacheMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setSaved(false);
    api
      .getLocalLimits()
      .then((l) => {
        if (l.memory_high) setMemHigh(l.memory_high);
        if (l.memory_max) setMemMax(l.memory_max);
        if (l.cpu_quota) setCpuQuota(l.cpu_quota);
      })
      .catch(() => {});

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleSave = async () => {
    await api.saveLocalLimits(memHigh, memMax, cpuQuota);
    setSaved(true);
    setTimeout(() => setSaved(false), 2000);
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-md bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden text-xs">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between">
          <div className="flex items-center gap-1.5 font-semibold">
            <Settings className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>Local Settings (no restart required)</span>
          </div>
          <button
            onClick={onClose}
            className="p-1 rounded hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="p-4 space-y-4">
          <div className="space-y-2">
            <div className="font-semibold text-[11px] uppercase tracking-wide text-gray-500">
              Defaults
            </div>
            <label className="flex items-center justify-between">
              <span>Dark Mode</span>
              <input
                type="checkbox"
                checked={darkMode}
                onChange={toggleDarkMode}
                className="accent-[#0067c0]"
              />
            </label>
            <label className="flex items-center justify-between">
              <span>Allow Unfree (<code className="font-mono">--impure</code>)</span>
              <input
                type="checkbox"
                checked={allowUnfree}
                onChange={(e) => setAllowUnfree(e.target.checked)}
                className="accent-[#0067c0]"
              />
            </label>
            <label className="flex items-center justify-between">
              <span>Experimental Refactor (snowman / snowpiercer)</span>
              <input
                type="checkbox"
                checked={experimentalEnabled}
                onChange={(e) => setExperimentalEnabled(e.target.checked)}
                className="accent-[#0067c0]"
              />
            </label>
            <label className="flex items-center justify-between gap-2">
              <span>Default Install Target</span>
              <select
                value={defaultInstallTarget}
                onChange={(e) => setDefaultInstallTarget(e.target.value as Scope)}
                className="h-7 px-2 rounded border border-gray-300 dark:border-neutral-600 bg-white dark:bg-[#1e1e1e]"
              >
                <option value="system">System</option>
                <option value="home">Home Manager</option>
              </select>
            </label>
          </div>

          <div className="space-y-2 border-t border-gray-200 dark:border-neutral-700 pt-3">
            <div className="font-semibold text-[11px] uppercase tracking-wide text-gray-500">
              Cgroup Resource Limits (<code className="font-mono normal-case">~/.config/avalaunch/limits.json</code>)
            </div>
            <div className="grid grid-cols-3 gap-2">
              <label className="space-y-1">
                <span className="text-[11px] text-gray-500">MemoryHigh</span>
                <input
                  value={memHigh}
                  onChange={(e) => setMemHigh(e.target.value)}
                  className="w-full h-7 px-2 font-mono rounded border border-gray-300 dark:border-neutral-600 bg-white dark:bg-[#1e1e1e]"
                />
              </label>
              <label className="space-y-1">
                <span className="text-[11px] text-gray-500">MemoryMax</span>
                <input
                  value={memMax}
                  onChange={(e) => setMemMax(e.target.value)}
                  className="w-full h-7 px-2 font-mono rounded border border-gray-300 dark:border-neutral-600 bg-white dark:bg-[#1e1e1e]"
                />
              </label>
              <label className="space-y-1">
                <span className="text-[11px] text-gray-500">CPUQuota</span>
                <input
                  value={cpuQuota}
                  onChange={(e) => setCpuQuota(e.target.value)}
                  className="w-full h-7 px-2 font-mono rounded border border-gray-300 dark:border-neutral-600 bg-white dark:bg-[#1e1e1e]"
                />
              </label>
            </div>
            <div className="flex items-center justify-between pt-1">
              <span className="text-[10px] text-gray-400">
                Applies immediately to the next nix command.
              </span>
              <button
                onClick={handleSave}
                className="h-7 px-3 rounded bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium flex items-center gap-1"
              >
                {saved && <CheckCircle2 className="w-3.5 h-3.5" />}
                {saved ? "Saved" : "Save Limits"}
              </button>
            </div>
          </div>

          <div className="space-y-2 border-t border-gray-200 dark:border-neutral-700 pt-3">
            <div className="flex items-center justify-between gap-2">
              <div>
                <div className="font-semibold text-[11px] uppercase tracking-wide text-gray-500">
                  Persistent Cache (<code className="font-mono normal-case">~/.cache/avalaunch</code>)
                </div>
                <div className="text-[10px] text-gray-400">
                  {cacheMsg || "Clears search, FlakeHub, and layout caches."}
                </div>
              </div>
              <button
                onClick={async () => {
                  const n = await api.clearAvalaunchCache();
                  setCacheMsg(`Cleared ${n} cache file(s).`);
                }}
                className="h-7 px-3 rounded border border-red-400 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-950/30 font-medium shrink-0"
              >
                Clear Cache
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
