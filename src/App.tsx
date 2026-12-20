import React, { useEffect } from "react";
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

export const App: React.FC = () => {
  const init = useNixDockStore((s) => s.init);

  useEffect(() => {
    init();
  }, [init]);

  return (
    <div className="h-screen w-screen flex flex-col bg-[#f3f3f3] dark:bg-[#1e1e1e] text-[#1a1a1a] dark:text-[#e5e5e5] overflow-hidden">
      <MenuStrip />
      <Toolbar />
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <Sidebar />
        <CenterTabs />
        <EditorPane />
      </div>
      <BottomPanel />
      <StatusBar />
      <NewTemplateModal />
      <RunUriModal />
    </div>
  );
};

export default App;
