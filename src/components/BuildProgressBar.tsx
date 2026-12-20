import React, { useEffect, useState } from "react";
import { Loader2, Square } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";

export const BuildProgressBar: React.FC = () => {
  const { buildProgress, busy } = useNixDockStore();
  const [elapsed, setElapsed] = useState(0);

  const active = Boolean(busy && buildProgress);

  useEffect(() => {
    if (!active) {
      setElapsed(0);
      return;
    }
    const id = setInterval(() => setElapsed((e) => e + 1), 1000);
    return () => clearInterval(id);
  }, [active]);

  if (!active || !buildProgress) return null;

  const { phase, done, expected, running, current_item } = buildProgress;
  const pct = expected > 0 ? Math.min(100, Math.round((done / expected) * 100)) : 0;
  const mins = String(Math.floor(elapsed / 60)).padStart(2, "0");
  const secs = String(elapsed % 60).padStart(2, "0");

  return (
    <div className="h-7 bg-[#eff6fc] dark:bg-[#1a2634] border-t border-[#0067c0]/30 px-3 flex items-center gap-3 text-xs select-none shrink-0">
      <Loader2 className="w-3.5 h-3.5 text-[#0067c0] animate-spin shrink-0" />
      <span className="font-semibold capitalize text-[#0067c0] dark:text-blue-300 shrink-0">
        {phase}
      </span>

      <div className="w-40 h-2 bg-gray-200 dark:bg-neutral-700 rounded-full overflow-hidden shrink-0">
        {expected > 0 ? (
          <div
            className="h-full bg-[#0067c0] transition-all duration-200"
            style={{ width: `${pct}%` }}
          />
        ) : (
          <div className="h-full w-1/3 bg-[#0067c0] animate-pulse" />
        )}
      </div>

      <span className="font-mono text-[11px] text-gray-700 dark:text-neutral-300 shrink-0">
        {expected > 0 ? `${done}/${expected}` : `${running} active`}
      </span>

      <span className="truncate font-mono text-[11px] text-gray-600 dark:text-neutral-400 flex-1">
        {current_item}
      </span>

      <span className="font-mono text-[11px] text-gray-500 shrink-0">
        {mins}:{secs}
      </span>

      <button
        onClick={() => api.stopNixRun()}
        className="h-5 px-2 rounded-[4px] bg-red-600 hover:bg-red-700 text-white text-[11px] inline-flex items-center gap-1 shrink-0"
      >
        <Square className="w-2.5 h-2.5 fill-current" />
        Cancel
      </button>
    </div>
  );
};
