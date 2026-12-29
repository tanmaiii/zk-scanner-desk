import { create } from "zustand";
import { api } from "../lib/api";
import { extractErrorMessage } from "../lib/format";
import type {
  ActiveTab,
  AppSettings,
  AttendanceSession,
  CollectorStatus,
  DashboardStats,
  ZkBioDevice,
  ZkBioScanEvent,
} from "../lib/types";

export interface ToastItem {
  id: string;
  kind: "success" | "error" | "info" | "warning";
  message: string;
}

export type ThemeMode = "light" | "dark";

function loadInitialTheme(): ThemeMode {
  try {
    return window.localStorage.getItem("zk_scanner_theme") === "dark" ? "dark" : "light";
  } catch {
    return "light";
  }
}

interface AppStore {
  activeTab: ActiveTab;
  theme: ThemeMode;
  settings: AppSettings;
  status: CollectorStatus;
  stats: DashboardStats;
  devices: ZkBioDevice[];
  sessions: AttendanceSession[];
  selectedSessionId: string | null;
  liveFeed: ZkBioScanEvent[];
  scansVersion: number;
  loadingInitial: boolean;
  syncingDevices: boolean;
  syncingHistory: boolean;
  toasts: ToastItem[];

  setActiveTab: (tab: ActiveTab) => void;
  setSelectedSessionId: (id: string | null) => void;
  toggleTheme: () => void;
  pushToast: (kind: ToastItem["kind"], message: string) => void;
  dismissToast: (id: string) => void;

  bootstrap: () => Promise<void>;
  refreshDevices: () => Promise<void>;
  refreshSessions: () => Promise<void>;
  refreshStats: () => Promise<void>;
  setStatus: (status: CollectorStatus) => void;
  appendLiveScans: (events: ZkBioScanEvent[]) => void;

  connectZkbio: (showWindow?: boolean) => Promise<void>;
  openZkbioLogin: () => Promise<void>;
  disconnectZkbio: () => Promise<void>;
  syncDevices: () => Promise<void>;
  toggleDeviceSelected: (deviceId: string, isSelected: boolean) => Promise<void>;
  setAllDevicesSelected: (isSelected: boolean) => Promise<void>;
  syncHistoryNow: (fullToday?: boolean) => Promise<void>;
  seedDemoDevices: () => Promise<void>;
  simulateDemoScan: () => Promise<void>;
}

const DEFAULT_SETTINGS: AppSettings = {
  zkbioUrl: "http://172.255.0.90:8098",
  username: "",
  hasPassword: false,
  autoLogin: true,
  backfillIntervalSecs: 300,
  minimizeToTray: true,
};

const DEFAULT_STATUS: CollectorStatus = {
  state: "idle",
  message: "Chưa kết nối ZKBio",
  zkbioUrl: "http://172.255.0.90:8098",
  lastEventAt: null,
  lastBackfillAt: null,
  lastDeviceSyncAt: null,
  checkpointAt: null,
  recordedSessionCount: 0,
  ignoredUnselectedCount: 0,
};

const DEFAULT_STATS: DashboardStats = {
  totalDevices: 0,
  onlineDevices: 0,
  selectedDevices: 0,
  totalScans: 0,
  todayScans: 0,
  realtimeScans: 0,
  historyScans: 0,
  totalSessions: 0,
  activeSessions: 0,
};

export const useAppStore = create<AppStore>((set, get) => ({
  activeTab: "events",
  theme: loadInitialTheme(),
  settings: DEFAULT_SETTINGS,
  status: DEFAULT_STATUS,
  stats: DEFAULT_STATS,
  devices: [],
  sessions: [],
  selectedSessionId: null,
  liveFeed: [],
  scansVersion: 0,
  loadingInitial: true,
  syncingDevices: false,
  syncingHistory: false,
  toasts: [],

  setActiveTab: (activeTab) => set({ activeTab }),
  setSelectedSessionId: (selectedSessionId) => set({ selectedSessionId }),

  toggleTheme: () => {
    const next: ThemeMode = get().theme === "dark" ? "light" : "dark";
    try {
      document.documentElement.classList.toggle("dark", next === "dark");
      window.localStorage.setItem("zk_scanner_theme", next);
    } catch {}
    set({ theme: next });
  },

  pushToast: (kind, message) => {
    const id = `${Date.now()}-${Math.random().toString(16).slice(2, 8)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-4), { id, kind, message }] }));
    window.setTimeout(() => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    }, 4500);
  },

  dismissToast: (id) =>
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  bootstrap: async () => {
    set({ loadingInitial: true });
    try {
      const [settings, status, devices, sessions, stats] = await Promise.all([
        api.getSettings(),
        api.collectorStatus(),
        api.listDevices(),
        api.listSessions(),
        api.getDashboardStats(),
      ]);
      const currentSelected = get().selectedSessionId;
      const validSelected =
        currentSelected && sessions.some((s) => s.id === currentSelected)
          ? currentSelected
          : sessions[0]?.id ?? null;
      set({
        settings,
        status,
        devices,
        sessions,
        selectedSessionId: validSelected,
        stats,
      });
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    } finally {
      set({ loadingInitial: false });
    }
  },

  refreshDevices: async () => {
    try {
      const [devices, stats] = await Promise.all([
        api.listDevices(),
        api.getDashboardStats(),
      ]);
      set({ devices, stats });
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  refreshSessions: async () => {
    try {
      const [sessions, stats] = await Promise.all([
        api.listSessions(),
        api.getDashboardStats(),
      ]);
      const currentSelected = get().selectedSessionId;
      const validSelected =
        currentSelected && sessions.some((s) => s.id === currentSelected)
          ? currentSelected
          : sessions[0]?.id ?? null;
      set({ sessions, selectedSessionId: validSelected, stats });
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  refreshStats: async () => {
    try {
      const [stats, sessions] = await Promise.all([
        api.getDashboardStats(),
        api.listSessions(),
      ]);
      set({ stats, sessions });
    } catch {}
  },

  setStatus: (status) => set({ status }),

  appendLiveScans: (events) => {
    if (!events.length) return;
    set((s) => {
      const existingIds = new Set(s.liveFeed.map((e) => e.id));
      const fresh = events.filter((e) => !existingIds.has(e.id));
      return {
        liveFeed: [...fresh, ...s.liveFeed].slice(0, 60),
        scansVersion: s.scansVersion + 1,
      };
    });
  },

  connectZkbio: async (showWindow = false) => {
    try {
      const status = await api.collectorConnect(showWindow);
      set({ status });
      get().pushToast("info", "Đang kết nối tới ZKBio CVAccess...");
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  openZkbioLogin: async () => {
    try {
      const status = await api.collectorOpenLogin();
      set({ status });
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  disconnectZkbio: async () => {
    try {
      const status = await api.collectorDisconnect();
      set({ status });
      get().pushToast("info", "Đã ngắt kết nối ZKBio");
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  syncDevices: async () => {
    set({ syncingDevices: true });
    try {
      const devices = await api.syncDevices();
      const stats = await api.getDashboardStats();
      set({ devices, stats });
      get().pushToast("success", `Đã đồng bộ ${devices.length} thiết bị từ ZKBio`);
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    } finally {
      set({ syncingDevices: false });
    }
  },

  toggleDeviceSelected: async (deviceId, isSelected) => {
    try {
      const updated = await api.setDeviceSelected(deviceId, isSelected);
      set((s) => ({
        devices: s.devices.map((d) => (d.id === updated.id ? updated : d)),
      }));
      void get().refreshStats();
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  setAllDevicesSelected: async (isSelected) => {
    try {
      const devices = await api.setAllDevicesSelected(isSelected);
      const stats = await api.getDashboardStats();
      set({ devices, stats });
      get().pushToast(
        "success",
        isSelected
          ? `Đã chọn tất cả ${devices.length} thiết bị để ghi nhận`
          : "Đã bỏ chọn toàn bộ thiết bị",
      );
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  syncHistoryNow: async (fullToday = true) => {
    set({ syncingHistory: true });
    try {
      const summary = await api.syncHistoryNow(fullToday);
      set((s) => ({ scansVersion: s.scansVersion + 1 }));
      void get().refreshStats();
      get().pushToast(
        "success",
        `Đồng bộ xong: +${summary.inserted} lượt mới (trùng ${summary.duplicates}, bỏ qua ${summary.ignoredUnselected} từ máy chưa chọn)`,
      );
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    } finally {
      set({ syncingHistory: false });
    }
  },

  seedDemoDevices: async () => {
    try {
      const devices = await api.seedDemoDevices();
      const stats = await api.getDashboardStats();
      set({ devices, stats });
      get().pushToast(
        "success",
        `Đã tạo ${devices.length} thiết bị mẫu — bạn có thể gắn vào sự kiện điểm danh ngay`,
      );
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },

  simulateDemoScan: async () => {
    try {
      const summary = await api.simulateDemoScan();
      set((s) => ({ scansVersion: s.scansVersion + 1 }));
      void get().refreshStats();
      get().pushToast(
        summary.inserted > 0 ? "success" : "warning",
        summary.inserted > 0
          ? `Giả lập ${summary.totalReceived} lượt quét → đã ghi nhận ${summary.inserted} (bỏ qua ${summary.ignoredUnselected})`
          : `Giả lập ${summary.totalReceived} lượt quét nhưng 0 lượt được ghi nhận (chưa chọn máy hoặc sự kiện nào!)`,
      );
    } catch (e) {
      get().pushToast("error", extractErrorMessage(e));
    }
  },
}));
