import React from "react";
import { ChevronDown, ChevronUp, Square } from "lucide-react";
import { useNixDockStore } from "../store";

export const BottomPanel: React.FC<{ height?: number }> = ({ height = 192 }) => {
  const {
    bottomOpen,
    toggleBottomPanel,
    bottomTab,
    setBottomTab,
    errors,
    logs,
    gitInfo,
    goToErrorLine,
    nixRunActive,
    stopTemporaryRun,
  } = useNixDockStore();

  const tabClass = (active: boolean) =>
    `px-3 py-1 text-xs font-medium border-b-2 transition-colors flex items-center gap-1.5 ${
      active
        ? "border-[#0067c0] text-[#0067c0] dark:text-blue-400"
        : "border-transparent text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
    }`;

  return (
    <div
      style={bottomOpen ? { height } : undefined}
      className={`border-t border-gray-300 dark:border-neutral-700 bg-white dark:bg-[#1e1e1e] flex flex-col shrink-0 ${
        bottomOpen ? "" : "h-7"
      }`}
    >
      {/* Header */}
      <div className="h-7 bg-[#f3f3f3] dark:bg-[#252526] border-b border-gray-200 dark:border-neutral-800 px-2 flex items-center justify-between select-none shrink-0">
        <div className="flex items-center gap-1">
          <button
            onClick={() => setBottomTab("errors")}
            className={tabClass(bottomTab === "errors")}
          >
            <span>Errors</span>
            {errors.length > 0 && (
              <span className="px-1.5 py-0.2 rounded-full bg-red-600 text-white text-[10px]">
                {errors.length}
              </span>
            )}
          </button>
          <button
            onClick={() => setBottomTab("log")}
            className={tabClass(bottomTab === "log")}
          >
            Dry-Build / Run Log
          </button>
          <button
            onClick={() => setBottomTab("git")}
            className={tabClass(bottomTab === "git")}
          >
            Git Diff
          </button>
        </div>

        <div className="flex items-center gap-2">
          {nixRunActive && (
            <button
              onClick={stopTemporaryRun}
              className="px-2 py-0.5 rounded-[4px] bg-red-600 hover:bg-red-700 text-white text-[11px] flex items-center gap-1"
            >
              <Square className="w-2.5 h-2.5 fill-current" />
              Stop
            </button>
          )}
          <button
            onClick={toggleBottomPanel}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
            title={bottomOpen ? "Collapse panel" : "Expand panel"}
          >
            {bottomOpen ? (
              <ChevronDown className="w-3.5 h-3.5" />
            ) : (
              <ChevronUp className="w-3.5 h-3.5" />
            )}
          </button>
        </div>
      </div>

      {/* Body */}
      {bottomOpen && (
        <div className="flex-1 overflow-auto text-xs">
          {bottomTab === "errors" && (
            <table className="w-full text-left border-collapse">
              <thead className="sticky top-0 bg-[#f8f8f8] dark:bg-[#252526] border-b border-gray-200 dark:border-neutral-700 text-[11px] text-gray-500">
                <tr>
                  <th className="py-1 px-2">Item</th>
                  <th className="py-1 px-2">Phase</th>
                  <th className="py-1 px-2">Message</th>
                  <th className="py-1 px-2 w-14">Line</th>
                  <th className="py-1 px-2 w-24 text-right">Action</th>
                </tr>
              </thead>
              <tbody>
                {errors.length === 0 ? (
                  <tr>
                    <td colSpan={5} className="p-4 text-center text-gray-500">
                      No errors detected.
                    </td>
                  </tr>
                ) : (
                  errors.map((err, i) => (
                    <tr
                      key={i}
                      className="border-b border-gray-200 dark:border-neutral-800 hover:bg-red-50/50 dark:hover:bg-red-950/20"
                    >
                      <td className="py-1 px-2 font-mono font-medium text-red-600 dark:text-red-400">
                        {err.item}
                      </td>
                      <td className="py-1 px-2">{err.phase}</td>
                      <td className="py-1 px-2">{err.message}</td>
                      <td className="py-1 px-2 font-mono">{err.line}</td>
                      <td className="py-1 px-2 text-right">
                        <button
                          onClick={() => goToErrorLine(err.file, err.line)}
                          className="px-2 py-0.5 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px]"
                        >
                          Go to Line
                        </button>
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          )}

          {bottomTab === "log" && (
            <pre className="p-2 font-mono text-[11px] leading-relaxed whitespace-pre-wrap text-gray-800 dark:text-neutral-200">
              {logs.join("\n")}
            </pre>
          )}

          {bottomTab === "git" && (
            <div className="p-2 font-mono text-[11px] leading-relaxed space-y-3 text-gray-800 dark:text-neutral-200">
              {gitInfo.status_porcelain && (
                <div>
                  <div className="font-semibold text-gray-500 mb-1">git status --porcelain</div>
                  <pre className="whitespace-pre-wrap">{gitInfo.status_porcelain}</pre>
                </div>
              )}
              <div>
                <div className="font-semibold text-gray-500 mb-1">git diff</div>
                <pre className="whitespace-pre-wrap">
                  {gitInfo.diff || (gitInfo.status_porcelain ? "(no unstaged diff)" : "Clean working tree.")}
                </pre>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
