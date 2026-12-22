import React, { useEffect, useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  FileCode2,
  Folder,
  FolderOpen,
  AlertTriangle,
  Package,
} from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";
import type { NixModule } from "../types";

interface FlakeLockEntry {
  name: string;
  source: string;
}

function parseFlakeLockInputs(raw: string): FlakeLockEntry[] {
  try {
    const parsed = JSON.parse(raw);
    const rootInputs = parsed?.nodes?.root?.inputs ?? {};
    return Object.entries(rootInputs)
      .map(([name, nodeKey]) => {
        const key = typeof nodeKey === "string" ? nodeKey : name;
        const locked = parsed?.nodes?.[key]?.locked;
        const source = locked
          ? locked.owner && locked.repo
            ? `${locked.owner}/${locked.repo}`
            : locked.type || "locked"
          : "input";
        return { name, source };
      })
      .sort((a, b) => a.name.localeCompare(b.name));
  } catch {
    return [];
  }
}

interface TreeNode {
  name: string;
  path: string;
  dirs: Map<string, TreeNode>;
  files: NixModule[];
}

function buildFileTree(modules: NixModule[], repoPath: string): TreeNode {
  const root: TreeNode = { name: "", path: "", dirs: new Map(), files: [] };
  const prefix = repoPath.endsWith("/") ? repoPath : `${repoPath}/`;
  for (const m of modules) {
    if (!m.path.startsWith(prefix)) continue;
    const rel = m.path.slice(prefix.length);
    const parts = rel.split("/").filter(Boolean);
    if (parts.length === 0) continue;
    let cur = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const seg = parts[i];
      let next = cur.dirs.get(seg);
      if (!next) {
        next = {
          name: seg,
          path: cur.path ? `${cur.path}/${seg}` : seg,
          dirs: new Map(),
          files: [],
        };
        cur.dirs.set(seg, next);
      }
      cur = next;
    }
    cur.files.push(m);
  }
  return root;
}

export const Sidebar: React.FC<{ width?: number }> = ({ width = 224 }) => {
  const {
    repoStatus,
    modules,
    selectedModuleId,
    selectModule,
    experimentalEnabled,
    previewExperimentalAtomize,
    previewExperimentalMerge,
  } = useNixDockStore();

  const [ctxMenu, setCtxMenu] = useState<{
    x: number;
    y: number;
    path: string;
    name: string;
  } | null>(null);
  const [openInputs, setOpenInputs] = useState(true);
  const [lockInputs, setLockInputs] = useState<FlakeLockEntry[]>([]);
  const [openDirs, setOpenDirs] = useState<Record<string, boolean>>({});

  useEffect(() => {
    const close = () => setCtxMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  useEffect(() => {
    if (!repoStatus?.path) {
      setLockInputs([]);
      return;
    }
    api
      .readFile(`${repoStatus.path}/flake.lock`)
      .then((raw) => setLockInputs(parseFlakeLockInputs(raw)))
      .catch(() => setLockInputs([]));
  }, [repoStatus?.path, repoStatus?.lock_status]);

  const tree = useMemo(
    () => (repoStatus ? buildFileTree(modules, repoStatus.path) : null),
    [modules, repoStatus]
  );

  const toggleDir = (dirPath: string) =>
    setOpenDirs((prev) => ({ ...prev, [dirPath]: !prev[dirPath] }));

  const renderFile = (m: NixModule, depth: number) => {
    const isSelected = m.id === selectedModuleId;
    const isError = m.status.startsWith("Error");
    const fileName = m.path.split("/").pop() || m.rel_path;
    return (
      <button
        key={m.id}
        onClick={() => selectModule(m.id)}
        onContextMenu={(e) => {
          if (!experimentalEnabled) return;
          e.preventDefault();
          setCtxMenu({ x: e.clientX, y: e.clientY, path: m.path, name: fileName });
        }}
        style={{ paddingLeft: 10 + depth * 12 }}
        className={`w-full text-left pr-2 py-0.5 text-xs flex items-center gap-1.5 rounded-[4px] ${
          isSelected
            ? "bg-[#0067c0]/15 text-[#0067c0] dark:text-blue-300 font-medium"
            : "hover:bg-gray-200/70 dark:hover:bg-neutral-800"
        }`}
      >
        {isError ? (
          <AlertTriangle className="w-3.5 h-3.5 text-red-500 shrink-0" />
        ) : (
          <FileCode2 className="w-3.5 h-3.5 text-gray-500 shrink-0" />
        )}
        <span className={`truncate ${!m.enabled ? "opacity-50 line-through" : ""}`}>
          {fileName}
        </span>
      </button>
    );
  };

  const renderNode = (node: TreeNode, depth: number): React.ReactNode => {
    const sortedDirs = [...node.dirs.values()].sort((a, b) =>
      a.name.localeCompare(b.name)
    );
    const sortedFiles = [...node.files].sort((a, b) =>
      (a.path.split("/").pop() || "").localeCompare(b.path.split("/").pop() || "")
    );
    return (
      <>
        {sortedDirs.map((dir) => {
          const isOpen = openDirs[dir.path] ?? depth === 0;
          return (
            <div key={dir.path}>
              <button
                onClick={() => toggleDir(dir.path)}
                style={{ paddingLeft: 6 + depth * 12 }}
                className="w-full text-left pr-2 py-0.5 text-xs flex items-center gap-1.5 rounded-[4px] hover:bg-gray-200/70 dark:hover:bg-neutral-800 text-gray-700 dark:text-neutral-300"
              >
                {isOpen ? (
                  <ChevronDown className="w-3 h-3 text-gray-400 shrink-0" />
                ) : (
                  <ChevronRight className="w-3 h-3 text-gray-400 shrink-0" />
                )}
                {isOpen ? (
                  <FolderOpen className="w-3.5 h-3.5 text-amber-500 shrink-0" />
                ) : (
                  <Folder className="w-3.5 h-3.5 text-amber-500 shrink-0" />
                )}
                <span className="truncate font-medium">{dir.name}</span>
              </button>
              {isOpen && renderNode(dir, depth + 1)}
            </div>
          );
        })}
        {sortedFiles.map((f) => renderFile(f, depth))}
      </>
    );
  };

  return (
    <aside
      style={{ width }}
      className="shrink-0 bg-[#f7f7f7] dark:bg-[#1e1e1e] border-r border-gray-300 dark:border-neutral-700 overflow-y-auto p-1.5 select-none"
    >
      {/* Active flake tree */}
      {!repoStatus ? (
        <div className="px-2 py-3 text-xs text-gray-400">
          Select a flake from the top dropdown.
        </div>
      ) : (
        <>
          {/* Flake Inputs (from flake.lock) */}
          <button
            onClick={() => setOpenInputs(!openInputs)}
            className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wide text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
          >
            {openInputs ? (
              <ChevronDown className="w-3.5 h-3.5" />
            ) : (
              <ChevronRight className="w-3.5 h-3.5" />
            )}
            <Package className="w-3.5 h-3.5 text-[#0067c0]" />
            Inputs ({lockInputs.length})
          </button>
          {openInputs && (
            <div className="space-y-0.5 mb-2">
              {lockInputs.length === 0 ? (
                <div className="px-3 py-1 text-[11px] text-gray-400">
                  No flake.lock inputs
                </div>
              ) : (
                lockInputs.map((inp) => (
                  <div
                    key={inp.name}
                    title={inp.source}
                    className="w-full text-left px-3 py-0.5 text-xs flex items-center justify-between gap-2 rounded-[4px] hover:bg-gray-200/70 dark:hover:bg-neutral-800"
                  >
                    <span className="truncate">{inp.name}</span>
                    <span className="text-[10px] text-gray-400 truncate max-w-[85px]">
                      {inp.source}
                    </span>
                  </div>
                ))
              )}
            </div>
          )}

          {/* Active repo file tree */}
          <div className="px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wide text-gray-600 dark:text-neutral-400 truncate">
            {repoStatus.name}
          </div>
          <div className="space-y-0.5">
            {tree ? renderNode(tree, 0) : null}
          </div>
        </>
      )}

      {ctxMenu && (
        <div
          style={{ left: ctxMenu.x, top: ctxMenu.y }}
          className="fixed z-50 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg py-1 text-xs min-w-[180px]"
        >
          <button
            onClick={() => previewExperimentalAtomize(ctxMenu.path)}
            className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700"
          >
            Atomize (snowpiercer)
          </button>
          <button
            onClick={() => previewExperimentalMerge([ctxMenu.path])}
            className="w-full text-left px-3 py-1.5 hover:bg-gray-100 dark:hover:bg-neutral-700"
          >
            Merge (snowman)
          </button>
        </div>
      )}
    </aside>
  );
};
