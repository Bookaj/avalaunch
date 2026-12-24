import React, { useEffect, useState } from "react";
import { useNixDockStore } from "./store";
import { MenuStrip } from "./components/MenuStrip";
import { Toolbar } from "./components/Toolbar";
import { Sidebar } from "./components/Sidebar";
import { CenterTabs } from "./components/CenterTabs";
import { EditorPane } from "./components/EditorPane";
import { BottomPanel } from "./components/BottomPanel";
import { StatusBar } from "./components/StatusBar";
import { NewTemplateModal } from "./components/NewTemplateModal";
import { RunUriModal } from "./components/RunUriModal";
import { MigrateWorkspaceModal } from "./components/MigrateWorkspaceModal";
import { SettingsModal } from "./components/SettingsModal";
import { PasswordModal } from "./components/PasswordModal";
import { BuildProgressBar } from "./components/BuildProgressBar";
import { BatchStagingBar } from "./components/BatchStagingBar";

const LAYOUT_KEY = "nixdock_layout_v1";
const DEFAULT_LAYOUT = {
  sidebarWidth: 224,
  editorWidth: 480,
  bottomHeight: 192,
};

function loadLayout() {
  try {
    const raw = localStorage.getItem(LAYOUT_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      return {
        sidebarWidth: Math.max(150, Math.min(420, Number(parsed.sidebarWidth) || 224)),
        editorWidth: Math.max(280, Math.min(820, Number(parsed.editorWidth) || 480)),
        bottomHeight: Math.max(100, Math.min(500, Number(parsed.bottomHeight) || 192)),
      };
    }
  } catch {
    // ignore
  }
  return DEFAULT_LAYOUT;
}

export const App: React.FC = () => {
  const init = useNixDockStore((s) => s.init);
  const bottomOpen = useNixDockStore((s) => s.bottomOpen);
  const centerTab = useNixDockStore((s) => s.centerTab);
  const showEditor = centerTab !== "main" && centerTab !== "workflow" && centerTab !== "diff";
  const editorDirty = useNixDockStore((s) => s.editorDirty);
  const [layout, setLayout] = useState(loadLayout);
  const [migrateOpen, setMigrateOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);

  useEffect(() => {
    const open = () => setSettingsOpen(true);
    window.addEventListener("avalaunch-open-settings", open);
    return () => window.removeEventListener("avalaunch-open-settings", open);
  }, []);

  useEffect(() => {
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      if (editorDirty) {
        e.preventDefault();
        e.returnValue = "";
      }
    };
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => window.removeEventListener("beforeunload", onBeforeUnload);
  }, [editorDirty]);

  useEffect(() => {
    init();
  }, [init]);

  useEffect(() => {
    try {
      localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout));
    } catch {
      // ignore
    }
  }, [layout]);

  useEffect(() => {
    const onReset = () => setLayout(DEFAULT_LAYOUT);
    window.addEventListener("nixdock-reset-layout", onReset);
    return () => window.removeEventListener("nixdock-reset-layout", onReset);
  }, []);

  const startDrag = (
    axis: "x" | "y",
    onMove: (delta: number) => void
  ) => (e: React.MouseEvent) => {
    e.preventDefault();
    const startPos = axis === "x" ? e.clientX : e.clientY;
    const handleMove = (ev: MouseEvent) => {
      const cur = axis === "x" ? ev.clientX : ev.clientY;
      onMove(cur - startPos);
    };
    const handleUp = () => {
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
    };
    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
  };

  return (
    <div className="h-screen w-screen flex flex-col bg-[#f3f3f3] dark:bg-[#1e1e1e] text-[#1a1a1a] dark:text-[#e5e5e5] overflow-hidden">
      <MenuStrip onOpenMigrate={() => setMigrateOpen(true)} />
      <Toolbar />
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <Sidebar width={layout.sidebarWidth} />
        <div
          onMouseDown={startDrag("x", (d) =>
            setLayout((l) => ({
              ...l,
              sidebarWidth: Math.max(150, Math.min(420, layout.sidebarWidth + d)),
            }))
          )}
          className="w-1 cursor-col-resize hover:bg-[#0067c0]/60 transition-colors shrink-0"
          title="Drag to resize sidebar"
        />
        <CenterTabs />
        {showEditor && (
          <>
            <div
              onMouseDown={startDrag("x", (d) =>
                setLayout((l) => ({
                  ...l,
                  editorWidth: Math.max(280, Math.min(820, layout.editorWidth - d)),
                }))
              )}
              className="w-1 cursor-col-resize hover:bg-[#0067c0]/60 transition-colors shrink-0"
              title="Drag to resize editor"
            />
            <EditorPane width={layout.editorWidth} />
          </>
        )}
      </div>
      {bottomOpen && (
        <div
          onMouseDown={startDrag("y", (d) =>
            setLayout((l) => ({
              ...l,
              bottomHeight: Math.max(100, Math.min(500, layout.bottomHeight - d)),
            }))
          )}
          className="h-1 cursor-row-resize hover:bg-[#0067c0]/60 transition-colors shrink-0"
          title="Drag to resize output panel"
        />
      )}
      <BottomPanel height={layout.bottomHeight} />
      <BatchStagingBar />
      <BuildProgressBar />
      <StatusBar />
      <NewTemplateModal />
      <RunUriModal />
      <MigrateWorkspaceModal open={migrateOpen} onClose={() => setMigrateOpen(false)} />
      <SettingsModal open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      <PasswordModal />
    </div>
  );
};

export default App;
