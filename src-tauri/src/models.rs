use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub zkbio_url: String,
    pub username: String,
    pub has_password: bool,
    pub auto_login: bool,
    pub backfill_interval_secs: i64,
    pub minimize_to_tray: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            zkbio_url: "http://172.255.0.90:8098".to_string(),
            username: String::new(),
            has_password: false,
            auto_login: true,
            backfill_interval_secs: 300,
            minimize_to_tray: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSettingsInput {
    pub zkbio_url: String,
    pub username: String,
    pub password: Option<String>,
    pub auto_login: bool,
    pub backfill_interval_secs: i64,
    pub minimize_to_tray: bool,
}

#[derive(Debug, Clone)]
pub struct StoredCredentials {
    pub zkbio_url: String,
    pub username: String,
    pub password: String,
    pub auto_login: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkBioDevice {
    pub id: String,
    pub source_id: String,
    pub name: String,
    pub serial_number: String,
    pub ip_address: String,
    pub port: String,
    pub area_name: String,
    pub status: String,
    pub device_type: String,
    pub firmware_version: String,
    pub is_selected: bool,
    pub raw_data: Value,
    pub synced_at: String,
}

#[derive(Debug, Clone)]
pub struct NormalizedDevice {
    pub source_id: String,
    pub name: String,
    pub serial_number: String,
    pub ip_address: String,
    pub port: String,
    pub area_name: String,
    pub status: String,
    pub device_type: String,
    pub firmware_version: String,
    pub raw_data: Value,
    pub synced_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkBioScanEvent {
    pub id: String,
    pub dedup_key: String,
    pub log_id: Option<String>,
    pub event_time: String,
    pub person_pin: String,
    pub person_name: String,
    pub card_no: String,
    pub department_code: String,
    pub department_name: String,
    pub area_name: String,
    pub device_id: String,
    pub device_name: String,
    pub device_serial: String,
    pub event_point_name: String,
    pub event_name: String,
    pub event_level: String,
    pub reader_name: String,
    pub verify_mode: String,
    pub source: String,
    pub photo_data_url: Option<String>,
    pub raw_data: Value,
    pub received_at: String,
}

#[derive(Debug, Clone)]
pub struct NormalizedScanEvent {
    pub dedup_key: String,
    pub log_id: Option<String>,
    pub event_time: String,
    pub person_pin: String,
    pub person_name: String,
    pub card_no: String,
    pub department_code: String,
    pub department_name: String,
    pub area_name: String,
    pub device_name: String,
    pub event_point_name: String,
    pub event_name: String,
    pub event_level: String,
    pub reader_name: String,
    pub verify_mode: String,
    pub source: String,
    pub photo_data_url: Option<String>,
    pub raw_data: Value,
    pub received_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
    pub search: Option<String>,
    pub device_id: Option<String>,
    pub source: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginatedScans {
    pub data: Vec<ZkBioScanEvent>,
    pub total_items: i64,
    pub total_pages: i64,
    pub current_page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectorStatus {
    /// "idle" | "connecting" | "auth-required" | "connected" | "syncing" | "error" | "offline"
    pub state: String,
    pub message: String,
    pub zkbio_url: String,
    pub last_event_at: Option<String>,
    pub last_backfill_at: Option<String>,
    pub last_device_sync_at: Option<String>,
    pub checkpoint_at: Option<String>,
    pub recorded_session_count: u64,
    pub ignored_unselected_count: u64,
}

impl Default for CollectorStatus {
    fn default() -> Self {
        Self {
            state: "idle".to_string(),
            message: "Chưa kết nối ZKBio".to_string(),
            zkbio_url: "http://172.255.0.90:8098".to_string(),
            last_event_at: None,
            last_backfill_at: None,
            last_device_sync_at: None,
            checkpoint_at: None,
            recorded_session_count: 0,
            ignored_unselected_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestSummary {
    pub total_received: usize,
    pub matched_selected: usize,
    pub inserted: usize,
    pub duplicates: usize,
    pub ignored_unselected: usize,
    pub recorded_events: Vec<ZkBioScanEvent>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardStats {
    pub total_devices: i64,
    pub online_devices: i64,
    pub selected_devices: i64,
    pub total_scans: i64,
    pub today_scans: i64,
    pub realtime_scans: i64,
    pub history_scans: i64,
    pub total_sessions: i64,
    pub active_sessions: i64,
}

// ---------- Event Attendance Sessions (Phiên điểm danh sự kiện) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceSession {
    pub id: String,
    pub name: String,
    pub location: String,
    pub start_time: String,
    pub end_time: String,
    pub expected_count: Option<i64>,
    /// "active" | "ended"
    pub status: String,
    pub device_ids: Vec<String>,
    pub device_names: Vec<String>,
    pub unique_attendees: i64,
    pub total_raw_scans: i64,
    pub duplicate_scans: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertSessionInput {
    pub id: Option<String>,
    pub name: String,
    pub location: Option<String>,
    pub start_time: String,
    pub end_time: String,
    pub expected_count: Option<i64>,
    pub status: Option<String>,
    pub device_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDeviceBreakdown {
    pub device_id: String,
    pub device_name: String,
    pub device_serial: String,
    pub unique_attendees: i64,
    pub total_raw_scans: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionAttendeeRecord {
    pub identity_key: String,
    pub person_pin: String,
    pub person_name: String,
    pub card_no: String,
    pub department_name: String,
    pub first_scan_time: String,
    pub last_scan_time: String,
    pub scan_count: i64,
    pub first_device_id: String,
    pub first_device_name: String,
    pub first_device_serial: String,
    pub last_device_name: String,
    pub verify_mode: String,
    pub first_source: String,
    pub latest_scan_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionAttendanceQuery {
    pub search: Option<String>,
    pub device_id: Option<String>,
    /// "first" | "last"
    pub sort_by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionAttendanceReport {
    pub session: AttendanceSession,
    pub unique_attendees: i64,
    pub total_raw_scans: i64,
    pub duplicate_scans: i64,
    pub device_breakdown: Vec<SessionDeviceBreakdown>,
    pub attendees: Vec<SessionAttendeeRecord>,
    pub raw_scans: Vec<ZkBioScanEvent>,
}
