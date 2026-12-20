import React, { useState } from "react";
import { X, Terminal } from "lucide-react";
import { useNixDockStore } from "../store";

export const RunUriModal: React.FC = () => {
  const {
    runUriModalOpen,
    setRunUriModalOpen,
    allowUnfree,
    setAllowUnfree,
    runTemporary,
  } = useNixDockStore();

  const [flakeRef, setFlakeRef] = useState("nixpkgs#hello");
  const [argsText, setArgsText] = useState("");

  if (!runUriModalOpen) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const args = argsText
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    setRunUriModalOpen(false);
    await runTemporary(flakeRef, args, allowUnfree);
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-md bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <Terminal className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>Try Without Installing (nix run)</span>
          </div>
          <button
            onClick={() => setRunUriModalOpen(false)}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="p-3 space-y-2.5 text-xs">
          <div>
            <label className="block font-medium mb-1">
              Flake Reference (GitHub / nixpkgs / FlakeHub URL)
            </label>
            <input
              type="text"
              required
              value={flakeRef}
              onChange={(e) => setFlakeRef(e.target.value)}
              placeholder="github:owner/repo, nixpkgs#pkg, or https://flakehub.com/..."
              className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            />
          </div>

          <div>
            <label className="block font-medium mb-1">
              Arguments (passed after <code className="font-mono">--</code>)
            </label>
            <input
              type="text"
              value={argsText}
              onChange={(e) => setArgsText(e.target.value)}
              placeholder="--help --verbose"
              className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            />
          </div>

          <label className="flex items-center gap-2 pt-1 cursor-pointer">
            <input
              type="checkbox"
              checked={allowUnfree}
              onChange={(e) => setAllowUnfree(e.target.checked)}
              className="accent-[#0067c0]"
            />
            <span>
              Allow Unfree (<code className="font-mono">--impure</code> +{" "}
              <code className="font-mono">NIXPKGS_ALLOW_UNFREE=1</code>)
            </span>
          </label>

          <div className="pt-2 flex justify-end gap-2 border-t border-gray-200 dark:border-neutral-700">
            <button
              type="button"
              onClick={() => setRunUriModalOpen(false)}
              className="h-7 px-3 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700"
            >
              Cancel
            </button>
            <button
              type="submit"
              className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium"
            >
              Run (Temporary)
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
