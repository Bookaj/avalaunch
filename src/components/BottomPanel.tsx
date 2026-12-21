import React, { useEffect, useState } from "react";
import { ChevronDown, ChevronUp, Square, Terminal, Trash2, Copy } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";

export const BottomPanel: React.FC<{ height?: number }> = ({ height = 192 }) => {
  const {
    bottomOpen,
    toggleBottomPanel,
    bottomTab,
    setBottomTab,
    errors,
    logs,
    rawLogs,
    appLogs,
    gitInfo,
    goToErrorLine,
    nixRunActive,
    stopTemporaryRun,
    repoStatus,
    flakeAttr,
    buildOp,
  } = useNixDockStore();

  const [shellInput, setShellInput] = useState("");
  const [shellOutput, setShellOutput] = useState<string[]>([]);
  const [shellBusy, setShellBusy] = useState(false);
  const [showRawJson, setShowRawJson] = useState(false);
  const [logLevelFilter, setLogLevelFilter] = useState<"ALL" | "INFO" | "WARN" | "ERROR">("ALL");
  const [logSearch, setLogSearch] = useState("");

  useEffect(() => {
    api.getAppLogs().then((entries) => {
      if (entries.length > 0) {
        useNixDockStore.setState({ appLogs: entries });
      }
    });
    let unsub: (() => void) | undefined;
    api.subscribeAppLogs((entry) => {
      useNixDockStore.setState((s) => ({
        appLogs: [...s.appLogs.slice(-999), entry],
      }));
    }).then((u) => {
      unsub = u;
    });
    return () => {
      unsub?.();
    };
  }, []);

  const filteredAppLogs = appLogs.filter((entry) => {
    if (logLevelFilter !== "ALL" && entry.level !== logLevelFilter) return false;
    if (logSearch.trim()) {
      const q = logSearch.trim().toLowerCase();
      return (
        entry.message.toLowerCase().includes(q) ||
        entry.source.toLowerCase().includes(q)
      );
    }
    return true;
  });

  const lastGuiCmd = `nixos-rebuild ${
    buildOp === "Switch" ? "switch" : "dry-build"
  } --flake ${repoStatus?.path || "/etc/nixos"}#${flakeAttr}`;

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
          <button
            onClick={() => setBottomTab("shell")}
            className={tabClass(bottomTab === "shell")}
          >
            <Terminal className="w-3 h-3" />
            Shell
          </button>
          <button
            onClick={() => setBottomTab("app_logs")}
            className={tabClass(bottomTab === "app_logs")}
          >
            <span>Logs</span>
            {appLogs.length > 0 && (
              <span className="px-1.5 py-0.2 rounded-full bg-gray-200 dark:bg-neutral-700 text-[10px]">
                {appLogs.length}
              </span>
            )}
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
                      <td className="py-1 px-2">
                        {err.phase === "Resource Guard" ||
                        err.message.includes("MemoryMax") ||
                        err.message.includes("timed out") ||
                        err.message.includes("safety cap") ? (
                          <span className="px-1.5 py-0.5 rounded-[4px] bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300 text-[10px] font-medium">
                            {err.phase}
                          </span>
                        ) : (
                          err.phase
                        )}
                      </td>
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
            <div className="p-2 space-y-1">
              <div className="flex justify-end">
                <label className="inline-flex items-center gap-1.5 text-[10px] text-gray-500 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={showRawJson}
                    onChange={(e) => setShowRawJson(e.target.checked)}
                    className="accent-[#0067c0]"
                  />
                  Raw JSON
                </label>
              </div>
              <pre className="font-mono text-[11px] leading-relaxed whitespace-pre-wrap text-gray-800 dark:text-neutral-200">
                {(showRawJson ? rawLogs : logs).join("\n")}
              </pre>
            </div>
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

          {bottomTab === "shell" && (
            <div className="h-full flex flex-col p-2 gap-1.5 font-mono text-[11px]">
              <div className="flex items-center justify-between gap-2 shrink-0">
                <span className="text-gray-500 truncate">
                  cwd: {repoStatus?.path || "/tmp"}
                </span>
                <button
                  type="button"
                  onClick={() => setShellInput(lastGuiCmd)}
                  className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[10px]"
                >
                  Paste last GUI command
                </button>
              </div>
              <pre className="flex-1 overflow-auto p-1.5 rounded-[4px] bg-[#fafafa] dark:bg-[#181818] border border-gray-200 dark:border-neutral-800 whitespace-pre-wrap">
                {shellOutput.length === 0
                  ? "Interactive repo shell ready. Type a command below."
                  : shellOutput.join("\n")}
              </pre>
              <form
                onSubmit={async (e) => {
                  e.preventDefault();
                  if (!shellInput.trim() || shellBusy) return;
                  const cmd = shellInput.trim();
                  setShellInput("");
                  setShellBusy(true);
                  setShellOutput((prev) => [...prev, `$ ${cmd}`]);
                  try {
                    const out = await api.runShellCommand(cmd, repoStatus?.path);
                    if (out) setShellOutput((prev) => [...prev, out]);
                  } catch (err) {
                    setShellOutput((prev) => [...prev, `[error] ${String(err)}`]);
                  } finally {
                    setShellBusy(false);
                  }
                }}
                className="flex items-center gap-1.5 shrink-0"
              >
                <span className="text-[#0067c0] font-bold">$</span>
                <input
                  type="text"
                  value={shellInput}
                  onChange={(e) => setShellInput(e.target.value)}
                  placeholder="Enter shell command..."
                  className="flex-1 h-6 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 focus:outline-none focus:border-[#0067c0]"
                />
                <button
                  type="submit"
                  disabled={shellBusy}
                  className="h-6 px-2.5 rounded-[4px] bg-[#0067c0] text-white text-[11px] disabled:opacity-50"
                >
                  Run
                </button>
              </form>
            </div>
          )}

          {bottomTab === "app_logs" && (
            <div className="h-full flex flex-col p-2 gap-1.5 text-[11px]">
              <div className="flex items-center justify-between gap-2 shrink-0 flex-wrap">
                <div className="flex items-center gap-1">
                  {(["ALL", "INFO", "WARN", "ERROR"] as const).map((lvl) => (
                    <button
                      key={lvl}
                      type="button"
                      onClick={() => setLogLevelFilter(lvl)}
                      className={`px-2 py-0.5 rounded-[4px] text-[10px] font-medium border ${
                        logLevelFilter === lvl
                          ? "bg-[#0067c0] text-white border-[#0067c0]"
                          : "bg-white dark:bg-[#1e1e1e] border-gray-300 dark:border-neutral-700"
                      }`}
                    >
                      {lvl}
                    </button>
                  ))}
                </div>
                <div className="flex items-center gap-1.5 flex-1 max-w-xs">
                  <input
                    type="text"
                    value={logSearch}
                    onChange={(e) => setLogSearch(e.target.value)}
                    placeholder="Filter logs..."
                    className="flex-1 h-6 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700 text-[11px]"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      const text = filteredAppLogs
                        .map((e) => `[${e.ts}] [${e.level}] [${e.source}] ${e.message}`)
                        .join("\n");
                      navigator.clipboard?.writeText(text);
                    }}
                    title="Copy filtered logs"
                    className="h-6 px-2 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-1"
                  >
                    <Copy className="w-3 h-3" />
                    Copy
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.clearAppLogs();
                      useNixDockStore.setState({ appLogs: [] });
                    }}
                    title="Clear app logs"
                    className="h-6 px-2 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 flex items-center gap-1"
                  >
                    <Trash2 className="w-3 h-3" />
                    Clear
                  </button>
                </div>
              </div>
              <div className="flex-1 overflow-auto font-mono rounded-[4px] bg-[#fafafa] dark:bg-[#181818] border border-gray-200 dark:border-neutral-800 p-1.5 space-y-0.5">
                {filteredAppLogs.length === 0 ? (
                  <div className="text-gray-500 p-2 text-center">No log entries yet.</div>
                ) : (
                  filteredAppLogs.map((e, idx) => (
                    <div key={idx} className="flex items-start gap-2 leading-snug">
                      <span className="text-gray-400 shrink-0">{e.ts}</span>
                      <span
                        className={`shrink-0 font-semibold ${
                          e.level === "ERROR"
                            ? "text-red-600 dark:text-red-400"
                            : e.level === "WARN"
                            ? "text-amber-600 dark:text-amber-400"
                            : "text-[#0067c0] dark:text-blue-400"
                        }`}
                      >
                        [{e.level}]
                      </span>
                      <span className="text-gray-500 shrink-0">[{e.source}]</span>
                      <span className="break-all text-gray-800 dark:text-neutral-200">
                        {e.message}
                      </span>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
