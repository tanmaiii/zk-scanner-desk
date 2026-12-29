use std::fs;
use std::path::PathBuf;

use chrono::{DateTime, Duration, FixedOffset, Utc};
use serde_json::json;
use tauri::State;

use crate::collector::normalizer::{normalize_device_pages, normalize_scan_event};
use crate::error::{AppError, AppResult};
use crate::models::{
    AppSettings, AttendanceSession, CollectorStatus, DashboardStats, IngestSummary, PaginatedScans,
    SaveSettingsInput, ScanQuery, SessionAttendanceQuery, SessionAttendanceReport,
    UpsertSessionInput, ZkBioDevice,
};
use crate::AppState;

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn format_vn_time_csv(iso: &str) -> String {
    if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
        let tz = FixedOffset::east_opt(7 * 3600).unwrap();
        return dt.with_timezone(&tz).format("%d/%m/%Y %H:%M:%S").to_string();
    }
    iso.to_string()
}

fn format_verify_mode_vi(raw: &str) -> &'static str {
    let v = raw.to_lowercase();
    if v.contains("face") {
        "Khuôn mặt"
    } else if v.contains("fp") || v.contains("finger") {
        "Vân tay"
    } else if v.contains("card") {
        "Thẻ từ"
    } else {
        "Khác"
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.db.get_settings()
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    input: SaveSettingsInput,
) -> AppResult<AppSettings> {
    state.db.save_settings(&input, &state.cipher)
}

#[tauri::command]
pub fn clear_credentials(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.db.clear_credentials()
}

#[tauri::command]
pub fn collector_status(state: State<'_, AppState>) -> CollectorStatus {
    state.collector.get_status()
}

#[tauri::command]
pub async fn collector_connect(
    state: State<'_, AppState>,
    show_window: Option<bool>,
) -> AppResult<CollectorStatus> {
    state
        .collector
        .connect(show_window.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn collector_open_login(state: State<'_, AppState>) -> AppResult<CollectorStatus> {
    state.collector.open_login_window().await
}

#[tauri::command]
pub fn collector_disconnect(state: State<'_, AppState>) -> AppResult<CollectorStatus> {
    state.collector.disconnect()
}

#[tauri::command]
pub fn list_devices(state: State<'_, AppState>) -> AppResult<Vec<ZkBioDevice>> {
    state.db.list_devices()
}

#[tauri::command]
pub async fn sync_devices(state: State<'_, AppState>) -> AppResult<Vec<ZkBioDevice>> {
    state.collector.sync_devices().await
}

#[tauri::command]
pub fn set_device_selected(
    state: State<'_, AppState>,
    device_id: String,
    is_selected: bool,
) -> AppResult<ZkBioDevice> {
    state.db.set_device_selected(&device_id, is_selected)
}

#[tauri::command]
pub fn set_all_devices_selected(
    state: State<'_, AppState>,
    is_selected: bool,
) -> AppResult<Vec<ZkBioDevice>> {
    state.db.set_all_devices_selected(is_selected)
}

#[tauri::command]
pub fn list_scans(state: State<'_, AppState>, query: ScanQuery) -> AppResult<PaginatedScans> {
    state.db.list_scans(&query)
}

#[tauri::command]
pub async fn sync_history_now(
    state: State<'_, AppState>,
    full_today: Option<bool>,
) -> AppResult<IngestSummary> {
    state
        .collector
        .sync_history(full_today.unwrap_or(true))
        .await
}

#[tauri::command]
pub fn clear_scans(state: State<'_, AppState>) -> AppResult<u64> {
    state.db.clear_scans()
}

#[tauri::command]
pub fn clear_demo_scans(state: State<'_, AppState>) -> AppResult<u64> {
    state.db.clear_demo_scans()
}

#[tauri::command]
pub fn clear_demo_devices(state: State<'_, AppState>) -> AppResult<u64> {
    state.db.clear_demo_devices()
}

#[tauri::command]
pub fn get_dashboard_stats(state: State<'_, AppState>) -> AppResult<DashboardStats> {
    state.db.get_dashboard_stats()
}

#[tauri::command]
pub fn export_scans_csv(
    state: State<'_, AppState>,
    query: ScanQuery,
    file_path: String,
) -> AppResult<usize> {
    let scans = state.db.list_scans_for_export(&query)?;
    let mut csv = String::from(
        "\u{FEFF}Thời gian,Mã PIN,Họ tên,Số thẻ,Thiết bị,Số Serial,Khu vực,Cổng/Điểm quét,Phương thức,Sự kiện,Nguồn\r\n",
    );

    for s in &scans {
        let row = [
            csv_escape(&format_vn_time_csv(&s.event_time)),
            csv_escape(&s.person_pin),
            csv_escape(&s.person_name),
            csv_escape(&s.card_no),
            csv_escape(&s.device_name),
            csv_escape(&s.device_serial),
            csv_escape(&s.area_name),
            csv_escape(&s.event_point_name),
            csv_escape(format_verify_mode_vi(&s.verify_mode)),
            csv_escape(&s.event_name),
            csv_escape(&s.source),
        ]
        .join(",");
        csv.push_str(&row);
        csv.push_str("\r\n");
    }

    let path = PathBuf::from(file_path.trim());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, csv.as_bytes()).map_err(AppError::Io)?;
    Ok(scans.len())
}

// ---------- Event Attendance Sessions ----------

#[tauri::command]
pub fn list_sessions(state: State<'_, AppState>) -> AppResult<Vec<AttendanceSession>> {
    state.db.list_sessions()
}

#[tauri::command]
pub fn upsert_session(
    state: State<'_, AppState>,
    input: UpsertSessionInput,
) -> AppResult<AttendanceSession> {
    state.db.upsert_session(&input)
}

#[tauri::command]
pub fn set_session_status(
    state: State<'_, AppState>,
    session_id: String,
    status: String,
) -> AppResult<AttendanceSession> {
    state.db.set_session_status(&session_id, &status)
}

#[tauri::command]
pub fn delete_session(state: State<'_, AppState>, session_id: String) -> AppResult<()> {
    state.db.delete_session(&session_id)
}

#[tauri::command]
pub fn get_session_report(
    state: State<'_, AppState>,
    session_id: String,
    query: Option<SessionAttendanceQuery>,
) -> AppResult<SessionAttendanceReport> {
    state
        .db
        .get_session_attendance_report(&session_id, &query.unwrap_or_default())
}

#[tauri::command]
pub async fn sync_session_history(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<IngestSummary> {
    state.collector.sync_session_history(&session_id).await
}

#[tauri::command]
pub fn export_session_csv(
    state: State<'_, AppState>,
    session_id: String,
    mode: String,
    file_path: String,
) -> AppResult<usize> {
    let report = state.db.get_session_attendance_report(
        &session_id,
        &SessionAttendanceQuery {
            search: None,
            device_id: None,
            sort_by: Some("first".into()),
        },
    )?;

    let mut csv = String::from("\u{FEFF}");
    let exported_count: usize;

    if mode == "raw" {
        csv.push_str(
            "STT,Sự kiện,Thời gian quét,Mã PIN,Họ tên,Số thẻ,Đơn vị,Thiết bị,Số Serial,Phương thức,Nguồn\r\n",
        );
        for (idx, s) in report.raw_scans.iter().rev().enumerate() {
            let row = [
                (idx + 1).to_string(),
                csv_escape(&report.session.name),
                csv_escape(&format_vn_time_csv(&s.event_time)),
                csv_escape(&s.person_pin),
                csv_escape(&s.person_name),
                csv_escape(&s.card_no),
                csv_escape(&s.department_name),
                csv_escape(&s.device_name),
                csv_escape(&s.device_serial),
                csv_escape(format_verify_mode_vi(&s.verify_mode)),
                csv_escape(&s.source),
            ]
            .join(",");
            csv.push_str(&row);
            csv.push_str("\r\n");
        }
        exported_count = report.raw_scans.len();
    } else {
        // Default: deduplicated unique attendees list
        csv.push_str(
            "STT,Sự kiện,Mã PIN,Họ tên,Số thẻ,Đơn vị,Giờ quét đầu tiên,Giờ quét cuối cùng,Số lần quét,Thiết bị đầu tiên,Số Serial,Phương thức\r\n",
        );
        for (idx, a) in report.attendees.iter().enumerate() {
            let row = [
                (idx + 1).to_string(),
                csv_escape(&report.session.name),
                csv_escape(&a.person_pin),
                csv_escape(&a.person_name),
                csv_escape(&a.card_no),
                csv_escape(&a.department_name),
                csv_escape(&format_vn_time_csv(&a.first_scan_time)),
                csv_escape(&format_vn_time_csv(&a.last_scan_time)),
                a.scan_count.to_string(),
                csv_escape(&a.first_device_name),
                csv_escape(&a.first_device_serial),
                csv_escape(format_verify_mode_vi(&a.verify_mode)),
            ]
            .join(",");
            csv.push_str(&row);
            csv.push_str("\r\n");
        }
        exported_count = report.attendees.len();
    }

    let path = PathBuf::from(file_path.trim());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, csv.as_bytes()).map_err(AppError::Io)?;
    Ok(exported_count)
}

/// Seeds sample ZKBio devices locally so the user can test device selection
/// and event attendance without being connected to the ZKBio LAN.
#[tauri::command]
pub fn seed_demo_devices(state: State<'_, AppState>) -> AppResult<Vec<ZkBioDevice>> {
    let sample_pages = json!([
        {
            "total_count": 4,
            "rows": [
                {
                    "id": "demo-dev-1",
                    "data": ["", "Máy Khu A - Cổng chính", "ZK-DEMO-001", "Khu A", "", "", "192.168.10.11", "4370", "1", "SpeedFace-V5L", "", "Ver 8.0.4"],
                    "userdata": {}
                },
                {
                    "id": "demo-dev-2",
                    "data": ["", "Máy Khu B - Hội trường", "ZK-DEMO-002", "Khu B", "", "", "192.168.10.12", "4370", "1", "ProFace X", "", "Ver 9.1.2"],
                    "userdata": {}
                },
                {
                    "id": "demo-dev-3",
                    "data": ["", "Máy Khu C - Thư viện", "ZK-DEMO-003", "Khu C", "", "", "192.168.10.13", "4370", "0", "SpeedFace-V4L", "", "Ver 7.9.0"],
                    "userdata": {}
                },
                {
                    "id": "demo-dev-4",
                    "data": ["", "Máy Nhà Điều Hành", "ZK-DEMO-004", "Khu Hành chính", "", "", "192.168.10.14", "4370", "1", "SpeedFace-V5L", "", "Ver 8.0.4"],
                    "userdata": {}
                }
            ]
        }
    ]);
    let normalized = normalize_device_pages(&sample_pages)?;
    state.db.replace_devices_snapshot(&normalized, false)
}

/// Simulates a batch of realtime scans across ALL devices (selected & unselected)
/// to verify that only selected devices are recorded.
#[tauri::command]
pub fn simulate_demo_scan(state: State<'_, AppState>) -> AppResult<IngestSummary> {
    let devices = state.db.list_devices()?;
    if devices.is_empty() {
        return Err(AppError::InvalidInput(
            "Chưa có thiết bị nào. Hãy đồng bộ từ ZKBio hoặc tạo thiết bị mẫu trước.".into(),
        ));
    }

    let now_vn = (Utc::now() + Duration::hours(7))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let sample_people = [
        ("100101", "Nguyễn Minh Khôi", "CARD001", "Face"),
        ("100102", "Trần Thị Lan Anh", "CARD002", "Only Fingerprint"),
        ("100103", "Lê Hoàng Nam", "CARD003", "Only Card"),
        ("100104", "Phạm Thảo Vy", "CARD004", "Face"),
    ];

    let mut events = Vec::new();
    for (idx, dev) in devices.iter().enumerate() {
        let (pin, name, card, mode) = sample_people[idx % sample_people.len()];
        let log_id = format!("demo-{}-{}", Utc::now().timestamp_millis(), idx);
        let raw = json!({
            "logId": log_id,
            "eventTime": now_vn,
            "areaName": dev.area_name,
            "devAlias": format!("{} ({})", dev.name, dev.serial_number),
            "eventPointName": format!("{}-1", dev.name),
            "eventName": "Normal Verify Open",
            "pin": pin,
            "personName": name,
            "cardNo": card,
            "verifyModeName": mode,
            "readerName": format!("{}-In", dev.name),
        });
        events.push(normalize_scan_event(&raw, "realtime")?);
    }

    let latest_time = events.last().map(|e| e.event_time.clone());
    let summary = state.db.ingest_scans_for_selected_devices(events)?;
    state.collector.record_ingest_metrics(&summary, latest_time);
    Ok(summary)
}

/// Simulates realistic scans inside an event session's time window:
/// - New attendees across the session's devices
/// - Duplicate re-scans (same person scanning twice) to demonstrate deduplication
#[tauri::command]
pub fn simulate_session_demo_scans(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<IngestSummary> {
    let session = state.db.get_session(&session_id)?;
    let all_devices = state.db.list_devices()?;
    let session_devices: Vec<&ZkBioDevice> = all_devices
        .iter()
        .filter(|d| session.device_ids.contains(&d.id))
        .collect();
    if session_devices.is_empty() {
        return Err(AppError::InvalidInput(
            "Sự kiện chưa gắn thiết bị quét hợp lệ.".into(),
        ));
    }

    // Pick a timestamp guaranteed to sit inside [session.start_time, session.end_time]
    let start_dt = DateTime::parse_from_rfc3339(&session.start_time)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let end_dt = DateTime::parse_from_rfc3339(&session.end_time)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now() + Duration::hours(2));
    let now_utc = Utc::now();
    let base_dt = if now_utc >= start_dt && now_utc <= end_dt {
        now_utc
    } else {
        let half = (end_dt - start_dt).num_seconds().max(2) / 2;
        start_dt + Duration::seconds(half)
    };

    let tz = FixedOffset::east_opt(7 * 3600).unwrap();
    let stamp = Utc::now().timestamp_millis();

    // 3 unique people + 1 duplicate scan (person 1 scans again 15s later)
    let sample_batch = [
        ("210001", "Nguyễn Minh Khôi", "CARD-A01", "Khoa CNTT", "Face", 0i64, 0usize),
        ("210002", "Trần Thị Lan Anh", "CARD-A02", "Phòng Đào tạo", "Only Fingerprint", 5i64, 1usize),
        ("210003", "Lê Hoàng Nam", "CARD-A03", "Khoa Kinh tế", "Face", 10i64, 0usize),
        ("210001", "Nguyễn Minh Khôi", "CARD-A01", "Khoa CNTT", "Face", 15i64, 1usize),
    ];

    let mut events = Vec::new();
    for (idx, (pin, name, card, dept, mode, offset_secs, dev_idx)) in
        sample_batch.iter().enumerate()
    {
        let dev = session_devices[*dev_idx % session_devices.len()];
        let ev_dt = (base_dt + Duration::seconds(*offset_secs)).min(end_dt);
        let vn_str = ev_dt.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string();
        let raw = json!({
            "logId": format!("evdemo-{stamp}-{idx}"),
            "eventTime": vn_str,
            "areaName": dev.area_name,
            "devAlias": format!("{} ({})", dev.name, dev.serial_number),
            "eventPointName": format!("{}-1", dev.name),
            "eventName": "Normal Verify Open",
            "pin": pin,
            "personName": name,
            "cardNo": card,
            "deptName": dept,
            "verifyModeName": mode,
            "readerName": format!("{}-In", dev.name),
        });
        events.push(normalize_scan_event(&raw, "realtime")?);
    }

    let extra_devices: std::collections::HashSet<String> =
        session.device_ids.iter().cloned().collect();
    let latest_time = events.last().map(|e| e.event_time.clone());
    let summary = state
        .db
        .ingest_scans_with_extra_devices(events, Some(&extra_devices))?;
    state.collector.record_ingest_metrics(&summary, latest_time);
    Ok(summary)
}
