import React, { useEffect, useState } from "react";
import { X, PackagePlus, ShieldAlert, CheckCircle2, Copy } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";
import type { InstallModuleResult, Scope } from "../types";

export const InstallModuleModal: React.FC<{
  modulePath: string | null;
  initialScope?: Scope;
  isRemoteFlake?: boolean;
  onClose: () => void;
}> = ({ modulePath, initialScope, isRemoteFlake = false, onClose }) => {
  const { repoStatus, rescan, defaultInstallTarget } = useNixDockStore();
  const [scope, setScope] = useState<Scope>(initialScope ?? defaultInstallTarget);
  const [installMode, setInstallMode] = useState<"flake_system" | "flake_hm" | "standalone_hm">(
    (initialScope ?? defaultInstallTarget) === "home" ? "flake_hm" : "flake_system"
  );
  const [targetDir, setTargetDir] = useState(
    repoStatus?.path || (scope === "system" ? "/etc/nixos" : "~/nixos-config")
  );
  const isReadOnlyTarget = targetDir.trim().startsWith("/etc/nixos");
  const [result, setResult] = useState<InstallModuleResult | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const resolved = initialScope ?? defaultInstallTarget;
    setScope(resolved);
    setTargetDir(
      repoStatus?.path || (resolved === "system" ? "/etc/nixos" : "~/nixos-config")
    );
    setResult(null);
  }, [modulePath, initialScope, defaultInstallTarget, repoStatus?.path]);

  if (!modulePath) return null;

  const handleInstall = async () => {
    setBusy(true);
    try {
      const res = await api.stageInstallModule(targetDir, modulePath, scope);
      setResult(res);
      if (res.success) {
        await rescan();
      }
    } catch (e) {
      setResult({
        success: false,
        generated_content: "",
        errors: [
          {
            item: modulePath,
            file: modulePath,
            phase: "CLI",
            message: String(e),
            line: 1,
          },
        ],
        read_only_command: null,
        message: String(e),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-lg bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <PackagePlus className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>Install Module</span>
          </div>
          <button
            onClick={onClose}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="p-3 space-y-3 text-xs">
          <div>
            <div className="font-medium mb-1">Module</div>
            <div className="px-2 py-1 rounded-[4px] bg-[#fafafa] dark:bg-[#1e1e1e] border border-gray-200 dark:border-neutral-700 font-mono truncate">
              {modulePath}
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="font-medium">Install Destination</div>
            <div className="grid grid-cols-3 gap-1.5">
              {(
                [
                  ["flake_system", "This Flake (System)", "system", repoStatus?.path || "/etc/nixos"],
                  ["flake_hm", "Internal HM", "home", repoStatus?.path || "/etc/nixos"],
                  ["standalone_hm", "Standalone HM (~)", "home", "~/.config/home-manager"],
                ] as const
              ).map(([mode, label, targetScope, dir]) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => {
                    setInstallMode(mode);
                    setScope(targetScope);
                    setTargetDir(dir);
                  }}
                  className={`px-2 py-1.5 rounded-[4px] border text-[11px] font-medium transition-colors ${
                    installMode === mode
                      ? "border-[#0067c0] bg-[#0067c0]/10 text-[#0067c0] dark:text-blue-300"
                      : "border-gray-300 dark:border-neutral-700 hover:border-[#0067c0]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
            {isReadOnlyTarget && (
              <div className="p-2 rounded-[4px] bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800 text-amber-800 dark:text-amber-300 text-[11px] flex items-center justify-between gap-2">
                <span>
                  <code className="font-mono">{targetDir}</code> is read-only (requires <code className="font-mono">sudo</code>).
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setInstallMode("standalone_hm");
                    setScope("home");
                    setTargetDir("~/.config/home-manager");
                  }}
                  className="text-[#0067c0] hover:underline font-medium shrink-0"
                >
                  Use Standalone HM
                </button>
              </div>
            )}
          </div>

          <div className="flex items-center gap-2">
            <div className="flex-1">
              <label className="block font-medium mb-1">Target Flake Directory</label>
              <input
                type="text"
                value={targetDir}
                onChange={(e) => setTargetDir(e.target.value)}
                className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
              />
            </div>
            <div className="w-40">
              <label className="block font-medium mb-1">Target Override</label>
              <select
                value={scope}
                onChange={(e) => setScope(e.target.value as Scope)}
                className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-xs"
              >
                <option value="system">Target: System</option>
                <option value="home">Target: Home</option>
              </select>
            </div>
          </div>

          {isRemoteFlake && (
            <div className="p-2 rounded-[4px] bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800 text-amber-800 dark:text-amber-300 text-[11px]">
              <strong>Remote Flake Module:</strong> Make sure your root{" "}
              <code className="font-mono">flake.nix</code> passes{" "}
              <code className="font-mono">specialArgs</code> /{" "}
              <code className="font-mono">inputs</code> if this module requires them.
            </div>
          )}

          {result && (
            <div
              className={`p-2 rounded-[4px] border text-[11px] space-y-1.5 ${
                result.success
                  ? "bg-emerald-50 dark:bg-emerald-950/30 border-emerald-200 dark:border-emerald-800 text-emerald-700 dark:text-emerald-300"
                  : "bg-red-50 dark:bg-red-950/30 border-red-200 dark:border-red-800 text-red-700 dark:text-red-300"
              }`}
            >
              <div className="flex items-center gap-1.5 font-medium">
                {result.success ? (
                  <CheckCircle2 className="w-3.5 h-3.5" />
                ) : (
                  <ShieldAlert className="w-3.5 h-3.5" />
                )}
                <span>{result.message}</span>
              </div>
              {result.read_only_command && (
                <div className="space-y-1">
                  <div className="text-[10px] opacity-90">
                    Read-only target (e.g. /etc/nixos). Note: <code>nh</code> elevates via{" "}
                    <code>sudo</code>/<code>doas</code>/<code>pkexec</code> (<code>--elevation-strategy</code>). Copyable command:
                  </div>
                  <div className="flex items-center gap-1">
                    <code className="flex-1 p-1 bg-black/10 rounded font-mono text-[10px] truncate">
                      {result.read_only_command}
                    </code>
                    <button
                      type="button"
                      onClick={() => navigator.clipboard?.writeText(result.read_only_command!)}
                      className="p-1 rounded border border-current"
                      title="Copy command"
                    >
                      <Copy className="w-3 h-3" />
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}

          <div className="pt-2 flex justify-end gap-2 border-t border-gray-200 dark:border-neutral-700">
            <button
              type="button"
              onClick={onClose}
              className="h-7 px-3 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700"
            >
              Close
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={handleInstall}
              className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium disabled:opacity-50"
            >
              {busy
                ? "Checking..."
                : `Install (${scope === "system" ? "System" : "Home"})`}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
