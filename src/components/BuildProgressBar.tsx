import React, { useEffect, useState } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Circle,
  Loader2,
  Square,
  X,
  AlertTriangle,
  ArrowRight,
} from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";

const STAGES = [
  { key: "evaluating", label: "1. Evaluate" },
  { key: "downloading", label: "2. Download" },
  { key: "building", label: "3. Build" },
  { key: "activating", label: "4. Activate" },
];

function stageIndex(phase: string): number {
  const idx = STAGES.findIndex((s) => s.key === phase.toLowerCase());
  return idx >= 0 ? idx : 0;
}

export const BuildProgressBar: React.FC = () => {
  const {
    buildProgress,
    buildOp,
    buildTerminal,
    busy,
    diffs,
    dryBuildPassed,
    setCenterTab,
    setBottomTab,
    runSwitch,
    runBisect,
    dismissBuildTerminal,
  } = useNixDockStore();

  const [elapsed, setElapsed] = useState(0);
  const [lastElapsed, setLastElapsed] = useState(0);
  const [showSteps, setShowSteps] = useState(false);

  const active = Boolean(busy && buildProgress);

  useEffect(() => {
    if (!active) {
      if (elapsed > 0) setLastElapsed(elapsed);
      setElapsed(0);
      return;
    }
    const id = setInterval(() => setElapsed((e) => e + 1), 1000);
    return () => clearInterval(id);
  }, [active, elapsed]);

  const fmtTime = (secsTotal: number) => {
    const mins = String(Math.floor(secsTotal / 60)).padStart(2, "0");
    const secs = String(secsTotal % 60).padStart(2, "0");
    return `${mins}:${secs}`;
  };

  if (!active && !buildTerminal) return null;

  // Terminal State Strip
  if (!active && buildTerminal) {
    const added = diffs.filter((d) => d.action === "Added" || d.action === "Upgraded").length;
    const removed = diffs.filter((d) => d.action === "Removed" || d.action === "Downgraded").length;

    if (buildTerminal.success) {
      return (
        <div className="h-8 bg-emerald-50 dark:bg-emerald-950/30 border-t border-emerald-300 dark:border-emerald-800 px-3 flex items-center justify-between gap-3 text-xs select-none shrink-0">
          <div className="flex items-center gap-2.5">
            <CheckCircle2 className="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400 shrink-0" />
            <span className="font-semibold text-emerald-800 dark:text-emerald-200">
              {buildTerminal.op} Passed
            </span>
            {buildTerminal.expected > 0 && (
              <span className="font-mono text-[11px] text-emerald-700 dark:text-emerald-300">
                {buildTerminal.done}/{buildTerminal.expected}
              </span>
            )}
            <span className="font-mono text-[11px] text-gray-500">
              {fmtTime(lastElapsed)}
            </span>
            <span className="px-1.5 py-0.5 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-emerald-200 dark:border-emerald-800 font-mono text-[10px]">
              +{added} / -{removed}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              onClick={() => setCenterTab("diff")}
              className="h-6 px-2 rounded-[4px] border border-emerald-300 dark:border-emerald-700 hover:bg-emerald-100 dark:hover:bg-emerald-900/40 text-[11px]"
            >
              Show Changes Diff
            </button>
            {buildTerminal.op === "Dry-Build" && dryBuildPassed && (
              <button
                onClick={() => runSwitch()}
                className="h-6 px-2.5 rounded-[4px] bg-emerald-600 hover:bg-emerald-700 text-white text-[11px] font-medium inline-flex items-center gap-1"
              >
                Switch
                <ArrowRight className="w-3 h-3" />
              </button>
            )}
            <button
              onClick={dismissBuildTerminal}
              className="p-1 rounded-[4px] hover:bg-emerald-200/60 dark:hover:bg-emerald-900/40"
              title="Dismiss"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      );
    }

    // Failure Strip
    return (
      <div className="h-8 bg-red-50 dark:bg-red-950/30 border-t border-red-300 dark:border-red-800 px-3 flex items-center justify-between gap-3 text-xs select-none shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <AlertTriangle className="w-3.5 h-3.5 text-red-600 dark:text-red-400 shrink-0" />
          <span className="font-semibold text-red-800 dark:text-red-200 shrink-0">
            {buildTerminal.op} Failed ({buildTerminal.phase})
          </span>
          <span className="font-mono text-[11px] text-red-700 dark:text-red-300 truncate">
            {buildTerminal.currentItem}
          </span>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            onClick={() => setBottomTab("errors")}
            className="h-6 px-2 rounded-[4px] border border-red-300 dark:border-red-700 hover:bg-red-100 dark:hover:bg-red-900/40 text-[11px]"
          >
            View in Errors
          </button>
          <button
            onClick={() => runBisect()}
            className="h-6 px-2 rounded-[4px] bg-red-600 hover:bg-red-700 text-white text-[11px] font-medium"
          >
            Find Error (Bisect)
          </button>
          <button
            onClick={dismissBuildTerminal}
            className="h-6 px-2 rounded-[4px] border border-gray-300 dark:border-neutral-600 text-[11px]"
          >
            Dismiss
          </button>
        </div>
      </div>
    );
  }

  // Active 3-Row Progress Bar
  if (!buildProgress) return null;
  const { phase, done, expected, running, current_item } = buildProgress;
  const pct = expected > 0 ? Math.min(100, Math.round((done / expected) * 100)) : 0;
  const curStageIdx = stageIndex(phase);

  return (
    <div className="bg-[#eff6fc] dark:bg-[#1a2634] border-t border-[#0067c0]/30 px-3 py-1.5 space-y-1 text-xs select-none shrink-0">
      {/* Top Row */}
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <span className="px-1.5 py-0.5 rounded-[4px] bg-[#0067c0] text-white text-[10px] font-semibold">
            {buildOp || "Dry-Build"}
          </span>
          <span className="w-2 h-2 rounded-full bg-[#0067c0] animate-ping" />
          <span className="font-semibold capitalize text-[#0067c0] dark:text-blue-300">
            {phase}
          </span>
          <span className="font-mono text-[11px] text-gray-700 dark:text-neutral-300">
            {expected > 0 ? `${done} / ${expected} (${pct}%)` : "Evaluating..."}
          </span>
        </div>

        <div className="flex items-center gap-2">
          <span className="font-mono text-[11px] text-gray-600 dark:text-neutral-400">
            {fmtTime(elapsed)}
          </span>
          <button
            onClick={() => api.stopNixRun()}
            className="h-5 px-2 rounded-[4px] bg-red-600 hover:bg-red-700 text-white text-[11px] inline-flex items-center gap-1"
          >
            <Square className="w-2.5 h-2.5 fill-current" />
            Cancel
          </button>
        </div>
      </div>

      {/* Middle Row: Progress Bar */}
      <div className="w-full h-1.5 bg-gray-200 dark:bg-neutral-700 rounded-full overflow-hidden">
        {expected > 0 ? (
          <div
            className="h-full bg-[#0067c0] transition-all duration-200"
            style={{ width: `${pct}%` }}
          />
        ) : (
          <div className="h-full w-1/3 bg-[#0067c0] animate-pulse" />
        )}
      </div>

      {/* Bottom Row */}
      <div className="flex items-center justify-between gap-3 text-[11px]">
        <span className="font-mono text-gray-700 dark:text-neutral-300 truncate">
          {current_item}
        </span>
        <div className="flex items-center gap-3 shrink-0">
          <span className="text-gray-500">
            {phase} ({running})
          </span>
          <button
            onClick={() => setShowSteps(!showSteps)}
            className="inline-flex items-center gap-0.5 text-[#0067c0] dark:text-blue-300 hover:underline"
          >
            {showSteps ? (
              <>
                Hide steps <ChevronUp className="w-3 h-3" />
              </>
            ) : (
              <>
                Show steps <ChevronDown className="w-3 h-3" />
              </>
            )}
          </button>
        </div>
      </div>

      {/* Collapsible 4-Stage Stepper */}
      {showSteps && (
        <div className="pt-1 mt-1 border-t border-[#0067c0]/20 grid grid-cols-4 gap-2 text-[11px]">
          {STAGES.map((st, idx) => {
            const isDone = idx < curStageIdx;
            const isCurrent = idx === curStageIdx;
            return (
              <div
                key={st.key}
                className={`flex items-center gap-1.5 px-2 py-1 rounded-[4px] ${
                  isCurrent
                    ? "bg-[#0067c0]/15 text-[#0067c0] dark:text-blue-300 font-medium"
                    : isDone
                    ? "text-emerald-700 dark:text-emerald-400"
                    : "text-gray-400"
                }`}
              >
                {isDone ? (
                  <CheckCircle2 className="w-3 h-3 shrink-0" />
                ) : isCurrent ? (
                  <Loader2 className="w-3 h-3 animate-spin shrink-0" />
                ) : (
                  <Circle className="w-3 h-3 shrink-0" />
                )}
                <span>{st.label}</span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
