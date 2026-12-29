import React, { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { Loader2 } from "lucide-react";
import type { CollectorStatus, ZkBioScanEvent } from "./lib/types";
import { useAppStore } from "./stores/appStore";
import { WindowTitlebar } from "./components/layout/WindowTitlebar";
import { Sidebar } from "./components/layout/Sidebar";
import { StatusBar } from "./components/layout/StatusBar";
import { ToastContainer } from "./components/common/ToastContainer";
import { EventsView } from "./components/events/EventsView";
import { ScansView } from "./components/scans/ScansView";
import { DevicesView } from "./components/devices/DevicesView";
import { ConnectionView } from "./components/connection/ConnectionView";

export const App: React.FC = () => {
  const {
    activeTab,
    theme,
    loadingInitial,
    bootstrap,
    setStatus,
    appendLiveScans,
    refreshStats,
  } = useAppStore();

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
  }, [theme]);

  useEffect(() => {
    void bootstrap();
    const timer = window.setInterval(() => void refreshStats(), 30_000);
    return () => window.clearInterval(timer);
  }, [bootstrap, refreshStats]);

  useEffect(() => {
    let active = true;
    const unlisteners: (() => void)[] = [];

    const bind = async () => {
      try {
        const u1 = await listen<CollectorStatus>("zk:status-changed", (ev) => {
          if (active) setStatus(ev.payload);
        });
        const u2 = await listen<ZkBioScanEvent[]>("zk:scans-recorded", (ev) => {
          if (active) appendLiveScans(ev.payload);
        });
        const u3 = await listen("zk:stats-changed", () => {
          if (active) void refreshStats();
        });
        if (active) {
          unlisteners.push(u1, u2, u3);
        } else {
          u1();
          u2();
          u3();
        }
      } catch {
        // Ignore outside Tauri runtime
      }
    };

    void bind();
    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
  }, [setStatus, appendLiveScans, refreshStats]);

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-background text-foreground">
      <WindowTitlebar />

      {loadingInitial ? (
        <div className="flex flex-1 items-center justify-center gap-2 text-sm text-muted">
          <Loader2 className="size-4 animate-spin text-primary" />
          <span>Đang khởi tạo ZK Scanner Desk...</span>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 overflow-hidden">
          <Sidebar />
          <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
            <main className="min-h-0 flex-1 overflow-hidden">
              {activeTab === "events" && <EventsView />}
              {activeTab === "scans" && <ScansView />}
              {activeTab === "devices" && <DevicesView />}
              {activeTab === "connection" && <ConnectionView />}
            </main>
            <StatusBar />
          </div>
        </div>
      )}

      <ToastContainer />
    </div>
  );
};

export default App;
