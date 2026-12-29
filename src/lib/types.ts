export type ActiveTab = "events" | "scans" | "devices" | "connection";

export interface AppSettings {
  zkbioUrl: string;
  username: string;
  hasPassword: boolean;
  autoLogin: boolean;
  backfillIntervalSecs: number;
  minimizeToTray: boolean;
}

export interface SaveSettingsInput {
  zkbioUrl: string;
  username: string;
  password?: string | null;
  autoLogin: boolean;
  backfillIntervalSecs: number;
  minimizeToTray: boolean;
}

export interface ZkBioDevice {
  id: string;
  sourceId: string;
  name: string;
  serialNumber: string;
  ipAddress: string;
  port: string;
  areaName: string;
  status: string;
  deviceType: string;
  firmwareVersion: string;
  isSelected: boolean;
  rawData: Record<string, unknown>;
  syncedAt: string;
}

export interface ZkBioScanEvent {
  id: string;
  dedupKey: string;
  logId: string | null;
  eventTime: string;
  personPin: string;
  personName: string;
  cardNo: string;
  departmentCode: string;
  departmentName: string;
  areaName: string;
  deviceId: string;
  deviceName: string;
  deviceSerial: string;
  eventPointName: string;
  eventName: string;
  eventLevel: string;
  readerName: string;
  verifyMode: string;
  source: "realtime" | "history" | string;
  photoDataUrl?: string | null;
  rawData: Record<string, unknown>;
  receivedAt: string;
}

export interface ScanQuery {
  page?: number;
  limit?: number;
  search?: string;
  deviceId?: string;
  source?: string;
  from?: string;
  to?: string;
}

export interface PaginatedScans {
  data: ZkBioScanEvent[];
  totalItems: number;
  totalPages: number;
  currentPage: number;
  pageSize: number;
}

export type CollectorState =
  | "idle"
  | "connecting"
  | "auth-required"
  | "connected"
  | "syncing"
  | "error"
  | "offline";

export interface CollectorStatus {
  state: CollectorState;
  message: string;
  zkbioUrl: string;
  lastEventAt: string | null;
  lastBackfillAt: string | null;
  lastDeviceSyncAt: string | null;
  checkpointAt: string | null;
  recordedSessionCount: number;
  ignoredUnselectedCount: number;
}

export interface IngestSummary {
  totalReceived: number;
  matchedSelected: number;
  inserted: number;
  duplicates: number;
  ignoredUnselected: number;
  recordedEvents: ZkBioScanEvent[];
}

export interface DashboardStats {
  totalDevices: number;
  onlineDevices: number;
  selectedDevices: number;
  totalScans: number;
  todayScans: number;
  realtimeScans: number;
  historyScans: number;
  totalSessions: number;
  activeSessions: number;
}

export interface AttendanceSession {
  id: string;
  name: string;
  location: string;
  startTime: string;
  endTime: string;
  expectedCount: number | null;
  status: "active" | "upcoming" | "ended" | string;
  deviceIds: string[];
  deviceNames: string[];
  uniqueAttendees: number;
  totalRawScans: number;
  duplicateScans: number;
  createdAt: string;
  updatedAt: string;
}

export interface UpsertSessionInput {
  id?: string | null;
  name: string;
  location?: string | null;
  startTime: string;
  endTime: string;
  expectedCount?: number | null;
  status?: "active" | "ended";
  deviceIds: string[];
}

export interface SessionDeviceBreakdown {
  deviceId: string;
  deviceName: string;
  deviceSerial: string;
  uniqueAttendees: number;
  totalRawScans: number;
}

export interface SessionAttendeeRecord {
  identityKey: string;
  personPin: string;
  personName: string;
  cardNo: string;
  departmentName: string;
  firstScanTime: string;
  lastScanTime: string;
  scanCount: number;
  firstDeviceId: string;
  firstDeviceName: string;
  firstDeviceSerial: string;
  lastDeviceName: string;
  verifyMode: string;
  firstSource: string;
  latestScanId: string;
}

export interface SessionAttendanceQuery {
  search?: string;
  deviceId?: string;
  sortBy?: "first" | "last";
}

export interface SessionAttendanceReport {
  session: AttendanceSession;
  uniqueAttendees: number;
  totalRawScans: number;
  duplicateScans: number;
  deviceBreakdown: SessionDeviceBreakdown[];
  attendees: SessionAttendeeRecord[];
  rawScans: ZkBioScanEvent[];
}
