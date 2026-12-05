import { useEffect } from "react";
import { AddonDetailDrawer } from "./components/AddonDetailDrawer";
import { Sidebar } from "./components/Sidebar";
import { ToastStack } from "./components/ToastStack";
import { useAppStore } from "./store/useAppStore";
import { BackupsView } from "./views/BackupsView";
import { DiscoverView } from "./views/DiscoverView";
import { MirrorView } from "./views/MirrorView";
import { MyAddonsView } from "./views/MyAddonsView";
import { NotesView } from "./views/NotesView";
import { SettingsView } from "./views/SettingsView";

export function App() {
  const activeView = useAppStore((s) => s.activeView);
  const bootstrap = useAppStore((s) => s.bootstrap);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  return (
    <div className="app-shell">
      <Sidebar />
      <main className="main-area">
        {activeView === "addons" && <MyAddonsView />}
        {activeView === "discover" && <DiscoverView />}
        {activeView === "mirror" && <MirrorView />}
        {activeView === "backups" && <BackupsView />}
        {activeView === "notes" && <NotesView />}
        {activeView === "settings" && <SettingsView />}
      </main>
      <AddonDetailDrawer />
      <ToastStack />
    </div>
  );
}

export default App;
