import React, { useEffect, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  FileCode2,
  AlertTriangle,
  Search,
  History,
} from "lucide-react";
import { useNixDockStore } from "../store";

export const Sidebar: React.FC<{ width?: number }> = ({ width = 224 }) => {
  const {
    modules,
    selectedModuleId,
    selectModule,
    searchResults,
    discoveredFlakes,
    selectDiscoveredFlake,
    generations,
    setCenterTab,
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

  useEffect(() => {
    const close = () => setCtxMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  const [openSys, setOpenSys] = useState(true);
  const [openHome, setOpenHome] = useState(true);
  const [openProjects, setOpenProjects] = useState(true);
  const [openOther, setOpenOther] = useState(false);
  const [openDiscovered, setOpenDiscovered] = useState(false);
  const [openSearch, setOpenSearch] = useState(false);
  const [openGens, setOpenGens] = useState(false);

  const systemMods = modules.filter((m) => m.kind === "system");
  const homeMods = modules.filter((m) => m.kind === "home");
  const projectMods = modules.filter((m) => m.kind === "project");
  const otherMods = modules.filter((m) => m.kind === "module");

  const renderModItem = (m: (typeof modules)[0]) => {
    const isSelected = m.id === selectedModuleId;
    const isError = m.status.startsWith("Error");
    const fileName = m.rel_path.split("/").pop() || m.rel_path;

    return (
      <button
        key={m.id}
        onClick={() => selectModule(m.id)}
        onContextMenu={(e) => {
          if (!experimentalEnabled) return;
          e.preventDefault();
          setCtxMenu({ x: e.clientX, y: e.clientY, path: m.path, name: fileName });
        }}
        className={`w-full text-left px-3 py-1 text-xs flex items-center gap-2 rounded-[4px] ${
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

  return (
    <aside
      style={{ width }}
      className="shrink-0 bg-[#f7f7f7] dark:bg-[#1e1e1e] border-r border-gray-300 dark:border-neutral-700 overflow-y-auto p-1.5 select-none"
    >
      {/* System (NixOS) */}
      <button
        onClick={() => setOpenSys(!openSys)}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openSys ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        System (NixOS) ({systemMods.length})
      </button>
      {openSys && <div className="mb-2 space-y-0.5">{systemMods.map(renderModItem)}</div>}

      {/* Home Manager */}
      <button
        onClick={() => setOpenHome(!openHome)}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openHome ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        Home Manager ({homeMods.length})
      </button>
      {openHome && <div className="mb-2 space-y-0.5">{homeMods.map(renderModItem)}</div>}

      {/* Projects & Standalone Flakes */}
      <button
        onClick={() => setOpenProjects(!openProjects)}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openProjects ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        Projects &amp; Flakes ({projectMods.length})
      </button>
      {openProjects && <div className="mb-2 space-y-0.5">{projectMods.map(renderModItem)}</div>}

      {/* Other Modules */}
      <button
        onClick={() => setOpenOther(!openOther)}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openOther ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        Other Modules ({otherMods.length})
      </button>
      {openOther && <div className="mb-2 space-y-0.5">{otherMods.map(renderModItem)}</div>}

      {/* Discovered Flakes */}
      <button
        onClick={() => {
          setOpenDiscovered(!openDiscovered);
          setCenterTab("discovered");
        }}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openDiscovered ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        Discovered Flakes ({discoveredFlakes.length})
      </button>
      {openDiscovered && discoveredFlakes.length > 0 && (
        <div className="mb-2 space-y-0.5">
          {discoveredFlakes.map((f) => (
            <button
              key={f.flake_path}
              onClick={() => selectDiscoveredFlake(f)}
              title={f.dir_path}
              className="w-full text-left px-3 py-1 text-xs flex items-center gap-2 rounded-[4px] hover:bg-gray-200/70 dark:hover:bg-neutral-800"
            >
              <FileCode2 className="w-3.5 h-3.5 text-[#0067c0] shrink-0" />
              <span className="truncate">{f.name}</span>
            </button>
          ))}
        </div>
      )}

      {/* Search Results */}
      <button
        onClick={() => {
          setOpenSearch(!openSearch);
          setCenterTab("search");
        }}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openSearch ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        <Search className="w-3 h-3 mr-0.5" />
        Search Results ({searchResults.length})
      </button>
      {openSearch && (
        <div className="mb-2 pl-4 pr-1 space-y-0.5 text-xs text-gray-600 dark:text-neutral-400">
          {searchResults.length === 0 ? (
            <div className="py-1 italic text-[11px]">No active search</div>
          ) : (
            searchResults.slice(0, 6).map((r) => (
              <div key={r.attr_path} className="truncate py-0.5">
                {r.pname}
              </div>
            ))
          )}
        </div>
      )}

      {/* Generations & Rollbacks */}
      <button
        onClick={() => setOpenGens(!openGens)}
        className="w-full flex items-center gap-1 px-1.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-gray-600 dark:text-neutral-400 hover:text-black dark:hover:text-white"
      >
        {openGens ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        <History className="w-3 h-3 mr-0.5" />
        Generations ({generations.length})
      </button>
      {openGens && (
        <div className="pl-3 pr-1 space-y-1 text-[11px]">
          {generations.map((g) => (
            <div
              key={g.id}
              className="px-2 py-1 rounded-[4px] bg-white dark:bg-[#252526] border border-gray-200 dark:border-neutral-700"
            >
              <div className="font-medium flex items-center justify-between">
                <span>Gen {g.id}</span>
                {g.current && (
                  <span className="text-[10px] px-1 bg-[#0067c0]/15 text-[#0067c0] rounded">
                    current
                  </span>
                )}
              </div>
              <div className="text-gray-500 text-[10px]">{g.date}</div>
            </div>
          ))}
        </div>
      )}

      {ctxMenu && experimentalEnabled && (
        <div
          style={{ left: ctxMenu.x, top: ctxMenu.y }}
          className="fixed z-50 w-52 bg-white dark:bg-[#2b2b2b] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-lg py-1 text-xs"
          onClick={(e) => e.stopPropagation()}
        >
          <div className="px-2.5 py-1 text-[10px] text-gray-500 border-b border-gray-200 dark:border-neutral-700 truncate font-mono">
            {ctxMenu.name}
          </div>
          <button
            className="w-full text-left px-2.5 py-1.5 hover:bg-[#0067c0] hover:text-white"
            onClick={() => {
              previewExperimentalAtomize(ctxMenu.path);
              setCtxMenu(null);
            }}
          >
            Atomize (Snowpiercer 🧪)
          </button>
          <button
            className="w-full text-left px-2.5 py-1.5 hover:bg-[#0067c0] hover:text-white"
            onClick={() => {
              const selectedMod = modules.find((m) => m.id === selectedModuleId);
              const sources =
                selectedMod && selectedMod.path !== ctxMenu.path
                  ? [selectedMod.path, ctxMenu.path]
                  : [ctxMenu.path];
              previewExperimentalMerge(sources);
              setCtxMenu(null);
            }}
          >
            Merge (Snowman 🧪)
          </button>
        </div>
      )}
    </aside>
  );
};
