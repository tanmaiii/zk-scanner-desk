import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  AttendanceSession,
  CollectorStatus,
  DashboardStats,
  IngestSummary,
  PaginatedScans,
  SaveSettingsInput,
  ScanQuery,
  SessionAttendanceQuery,
  SessionAttendanceReport,
  UpsertSessionInput,
  ZkBioDevice,
} from "./types";

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (input: SaveSettingsInput) =>
    invoke<AppSettings>("save_settings", { input }),
  clearCredentials: () => invoke<AppSettings>("clear_credentials"),

  collectorStatus: () => invoke<CollectorStatus>("collector_status"),
  collectorConnect: (showWindow = false) =>
    invoke<CollectorStatus>("collector_connect", { showWindow }),
  collectorOpenLogin: () => invoke<CollectorStatus>("collector_open_login"),
  collectorDisconnect: () => invoke<CollectorStatus>("collector_disconnect"),

  listDevices: () => invoke<ZkBioDevice[]>("list_devices"),
  syncDevices: () => invoke<ZkBioDevice[]>("sync_devices"),
  setDeviceSelected: (deviceId: string, isSelected: boolean) =>
    invoke<ZkBioDevice>("set_device_selected", { deviceId, isSelected }),
  setAllDevicesSelected: (isSelected: boolean) =>
    invoke<ZkBioDevice[]>("set_all_devices_selected", { isSelected }),

  listScans: (query: ScanQuery) => invoke<PaginatedScans>("list_scans", { query }),
  syncHistoryNow: (fullToday = true) =>
    invoke<IngestSummary>("sync_history_now", { fullToday }),
  clearScans: () => invoke<number>("clear_scans"),
  clearDemoScans: () => invoke<number>("clear_demo_scans"),
  clearDemoDevices: () => invoke<number>("clear_demo_devices"),
  exportScansCsv: (query: ScanQuery, filePath: string) =>
    invoke<number>("export_scans_csv", { query, filePath }),

  getDashboardStats: () => invoke<DashboardStats>("get_dashboard_stats"),

  // Event Attendance Sessions
  listSessions: () => invoke<AttendanceSession[]>("list_sessions"),
  upsertSession: (input: UpsertSessionInput) =>
    invoke<AttendanceSession>("upsert_session", { input }),
  setSessionStatus: (sessionId: string, status: "active" | "ended") =>
    invoke<AttendanceSession>("set_session_status", { sessionId, status }),
  deleteSession: (sessionId: string) =>
    invoke<void>("delete_session", { sessionId }),
  getSessionReport: (sessionId: string, query?: SessionAttendanceQuery) =>
    invoke<SessionAttendanceReport>("get_session_report", { sessionId, query }),
  syncSessionHistory: (sessionId: string) =>
    invoke<IngestSummary>("sync_session_history", { sessionId }),
  exportSessionCsv: (sessionId: string, mode: "dedup" | "raw", filePath: string) =>
    invoke<number>("export_session_csv", { sessionId, mode, filePath }),

  // Demo helpers
  seedDemoDevices: () => invoke<ZkBioDevice[]>("seed_demo_devices"),
  simulateDemoScan: () => invoke<IngestSummary>("simulate_demo_scan"),
  simulateSessionDemoScans: (sessionId: string) =>
    invoke<IngestSummary>("simulate_session_demo_scans", { sessionId }),
};
