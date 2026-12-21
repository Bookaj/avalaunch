import React, { useState } from "react";
import { Lock, X } from "lucide-react";
import { useNixDockStore } from "../store";

export const PasswordModal: React.FC = () => {
  const {
    sudoPromptAction,
    setSudoPromptAction,
    pendingSudoRetry,
    runDryBuild,
    runSwitch,
    repoStatus,
    flakeAttr,
  } = useNixDockStore();
  const [password, setPassword] = useState("");

  if (!sudoPromptAction) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const pw = password;
    const action = sudoPromptAction;
    const retry = pendingSudoRetry;
    setPassword("");
    setSudoPromptAction(null);
    useNixDockStore.setState({ pendingSudoRetry: null });
    if (action === "write_retry" && retry) {
      await retry(pw);
    } else if (action === "dry_build") {
      await runDryBuild(pw);
    } else if (action === "switch") {
      await runSwitch(pw);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-sm bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <Lock className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>Administrator Password Required</span>
          </div>
          <button
            onClick={() => {
              setPassword("");
              setSudoPromptAction(null);
            }}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="p-3 space-y-3 text-xs">
          <p className="text-gray-600 dark:text-neutral-300">
            Enter your <code className="font-mono">sudo</code> password to run{" "}
            <strong>
              {sudoPromptAction === "dry_build" ? "Dry-Build" : "Switch"}
            </strong>{" "}
            on <code className="font-mono">{repoStatus?.path || "/etc/nixos"}#{flakeAttr}</code>. It is passed once
            and never stored.
          </p>
          <div className="p-1.5 rounded-[4px] bg-[#fafafa] dark:bg-[#1e1e1e] border border-gray-200 dark:border-neutral-700 font-mono text-[10px] text-gray-600 dark:text-neutral-400 truncate">
            nixos-rebuild {sudoPromptAction === "dry_build" ? "dry-build" : "switch"} --flake {repoStatus?.path || "/etc/nixos"}#{flakeAttr}
          </div>
          <input
            type="password"
            autoFocus
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder="Password..."
            className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
          />
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => {
                setPassword("");
                setSudoPromptAction(null);
              }}
              className="h-7 px-3 rounded-[4px] border border-gray-300 dark:border-neutral-600"
            >
              Cancel
            </button>
            <button
              type="submit"
              className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium"
            >
              Authenticate &amp; Run
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
