use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};
use crate::models::{NormalizedDevice, NormalizedScanEvent, ZkBioDevice};

fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(_) => String::new(),
    }
}

fn named(map: &Map<String, Value>, keys: &[&str]) -> String {
    for key in keys {
        let val = text(map.get(*key));
        if !val.is_empty() {
            return val;
        }
    }
    String::new()
}

fn col(columns: &[Value], idx: usize) -> String {
    text(columns.get(idx))
}

fn looks_like_timestamp(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 19 {
        return false;
    }
    bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
        && (bytes[10] == b' ' || bytes[10] == b'T')
        && bytes[11..13].iter().all(|b| b.is_ascii_digit())
        && bytes[13] == b':'
        && bytes[14..16].iter().all(|b| b.is_ascii_digit())
        && bytes[16] == b':'
        && bytes[17..19].iter().all(|b| b.is_ascii_digit())
}

pub fn normalize_event_name(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_lowercase().as_str() {
        "normal verify open" => "acc_newEventNo_0".to_string(),
        "unregistered personnel" => "acc_newEventNo_27".to_string(),
        "device started" => "acc_eventNo_206".to_string(),
        "disconnected" => {
            "common_commStatus_disconnected,auth_security_strengthLevel0".to_string()
        }
        _ => trimmed.to_string(),
    }
}

pub fn normalize_verify_mode(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_lowercase().as_str() {
        "face" => "acc_verify_mode_onlyface".to_string(),
        "only fingerprint" => "common_verifyMode_onlyFp".to_string(),
        "only card" => "common_verifyMode_onlyCard".to_string(),
        "other" => "common_verifyMode_other".to_string(),
        _ => trimmed.to_string(),
    }
}

pub fn normalize_time_to_utc_rfc3339(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Utc::now().to_rfc3339();
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return dt.with_timezone(&Utc).to_rfc3339();
    }
    let normalized = trimmed.replace(' ', "T");
    if let Ok(dt) = DateTime::parse_from_rfc3339(&normalized) {
        return dt.with_timezone(&Utc).to_rfc3339();
    }
    // ZKBio servers in Vietnam emit naive local timestamps (+07:00)
    let tz = FixedOffset::east_opt(7 * 3600).unwrap();
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&normalized, fmt) {
            if let Some(dt) = naive.and_local_timezone(tz).single() {
                return dt.with_timezone(&Utc).to_rfc3339();
            }
        }
    }
    trimmed.to_string()
}

fn normalize_photo(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1_500_000 {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if lower.starts_with("data:image/jpeg;base64,")
        || lower.starts_with("data:image/jpg;base64,")
        || lower.starts_with("data:image/png;base64,")
        || lower.starts_with("data:image/webp;base64,")
    {
        return Some(trimmed.to_string());
    }
    if trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
    {
        return Some(format!("data:image/jpeg;base64,{trimmed}"));
    }
    None
}

fn strip_photos(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let lower = k.to_lowercase();
                if lower.contains("photo") || lower.contains("image") || lower.contains("picture") {
                    continue;
                }
                out.insert(k.clone(), strip_photos(v));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Normalizes pages returned by ZKBio `POST /accDevice.do`.
/// Follows the same userdata-first / dhtmlx-column fallback layout as tvu-zk.
pub fn normalize_device_pages(input: &Value) -> AppResult<Vec<NormalizedDevice>> {
    let pages = input
        .as_array()
        .ok_or_else(|| AppError::Collector("Phản hồi danh sách thiết bị không hợp lệ".into()))?;

    let synced_at = Utc::now().to_rfc3339();
    let mut devices = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for page in pages {
        let Some(rows) = page.get("rows").and_then(|r| r.as_array()) else {
            continue;
        };
        for item in rows {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let columns = obj
                .get("data")
                .and_then(|d| d.as_array())
                .map(|a| a.as_slice())
                .unwrap_or(&[]);
            let empty_map = Map::new();
            let userdata = obj
                .get("userdata")
                .and_then(|u| u.as_object())
                .unwrap_or(&empty_map);

            let source_id = {
                let id = text(obj.get("id"));
                if !id.is_empty() {
                    id
                } else {
                    named(userdata, &["id", "deviceId", "devId", "device_id"])
                }
            };
            if source_id.is_empty() || !seen_ids.insert(source_id.clone()) {
                continue;
            }

            let pick = |keys: &[&str], idx: usize| -> String {
                let v = named(userdata, keys);
                if !v.is_empty() {
                    v
                } else {
                    col(columns, idx)
                }
            };

            devices.push(NormalizedDevice {
                source_id,
                name: pick(&["deviceName", "devAlias", "name", "device_name"], 1),
                serial_number: pick(&["serialNumber", "serialNum", "sn", "deviceSn"], 2),
                area_name: pick(&["areaName", "area", "area_name"], 3),
                ip_address: pick(&["ipAddress", "ip", "deviceIp", "ip_address"], 6),
                port: pick(&["port", "devicePort", "commPort"], 7),
                status: pick(&["status", "deviceStatus", "state"], 8),
                device_type: pick(&["deviceType", "type", "productName", "device_type"], 9),
                firmware_version: pick(&["firmwareVersion", "firmware", "fwVersion"], 11),
                raw_data: serde_json::json!({
                    "id": obj.get("id").cloned().unwrap_or(Value::Null),
                    "data": columns,
                    "userdata": userdata,
                }),
                synced_at: synced_at.clone(),
            });
        }
    }

    Ok(devices)
}

/// Unwraps a realtime socket envelope or history page into individual raw event objects.
pub fn unwrap_event_payload(payload: &Value) -> Vec<Value> {
    if let Some(arr) = payload.as_array() {
        return arr.clone();
    }
    if let Some(rows) = payload.get("rows").and_then(|r| r.as_array()) {
        return rows.clone();
    }
    if payload.is_object() {
        return vec![payload.clone()];
    }
    Vec::new()
}

/// Normalizes a single raw ZKBio scan event from either realtime (`accRTMonitor/getEventData`)
/// or history (`accTransaction.do`).
pub fn normalize_scan_event(input: &Value, source: &str) -> AppResult<NormalizedScanEvent> {
    let raw = input
        .as_object()
        .ok_or_else(|| AppError::Collector("Sự kiện quét ZKBio không phải JSON object".into()))?;
    let row = raw.get("data").and_then(|v| v.as_array());
    let empty_map = Map::new();
    let user = raw
        .get("userdata")
        .and_then(|v| v.as_object())
        .unwrap_or(&empty_map);

    let is_history_row = row
        .map(|r| r.len() >= 13 && r.get(1).and_then(|v| v.as_str()).is_some_and(looks_like_timestamp))
        .unwrap_or(false);

    // Resolve event timestamp
    let raw_event_time = {
        let fallback = text(raw.get("eventTime"));
        if looks_like_timestamp(&fallback) {
            fallback
        } else if let Some(r) = row {
            r.iter()
                .filter_map(|v| v.as_str())
                .find(|s| looks_like_timestamp(s))
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    if !fallback.is_empty() {
                        fallback
                    } else {
                        col(r, 0)
                    }
                })
        } else {
            fallback
        }
    };
    let event_time = normalize_time_to_utc_rfc3339(&raw_event_time);

    let log_id_str = {
        let mut candidate = named(raw, &["logId", "id"]);
        if candidate.is_empty() {
            candidate = named(user, &["logId"]);
        }
        if candidate.is_empty() && is_history_row {
            candidate = row.map(|r| col(r, 0)).unwrap_or_default();
        }
        candidate
    };
    let log_id = if log_id_str.is_empty() {
        None
    } else {
        Some(log_id_str)
    };

    let row_slice = row.map(|r| r.as_slice()).unwrap_or(&[]);
    let pick_row = |hist_idx: usize, rt_idx: Option<usize>, fallback_keys: &[&str]| -> String {
        let from_row = if is_history_row {
            col(row_slice, hist_idx)
        } else if let Some(idx) = rt_idx {
            col(row_slice, idx)
        } else {
            String::new()
        };
        if !from_row.is_empty() {
            from_row
        } else {
            named(raw, fallback_keys)
        }
    };

    let area_name = pick_row(2, Some(1), &["areaName"]);
    let device_name = pick_row(3, Some(2), &["devAlias", "deviceName"]);
    let event_point_name = pick_row(4, Some(3), &["eventPointName"]);
    let event_name = normalize_event_name(&pick_row(5, Some(4), &["eventName"]));
    let event_level = {
        let from_row = if is_history_row {
            col(row_slice, 6)
        } else {
            String::new()
        };
        if !from_row.is_empty() {
            from_row
        } else {
            let v = named(raw, &["levelAndEventPriority", "eventLevel"]);
            if !v.is_empty() {
                v
            } else {
                named(user, &["eventLevel"])
            }
        }
    };

    // Important: in accTransaction.do data[8] is person PIN while data[12] is department code.
    let person_pin = if is_history_row {
        col(row_slice, 8)
    } else {
        let named_pin = named(raw, &["pin", "personPin"]);
        if !named_pin.is_empty() {
            named_pin
        } else {
            col(row_slice, 12)
        }
    };

    let person_name = if is_history_row {
        let parts: Vec<String> = [col(row_slice, 10), col(row_slice, 9)]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        parts.join(" ")
    } else {
        let from_row = col(row_slice, 6);
        if !from_row.is_empty() {
            from_row
        } else {
            named(raw, &["pinName", "personName", "lastName"])
        }
    };

    let card_no = pick_row(11, Some(5), &["cardNo"]);
    let department_code = named(raw, &["deptCode"]);
    let department_name = if is_history_row {
        col(row_slice, 13)
    } else {
        named(raw, &["deptName"])
    };
    let reader_name = pick_row(14, Some(7), &["readerName"]);
    let verify_mode = normalize_verify_mode(&pick_row(15, Some(8), &["verifyModeName", "verifyMode"]));

    let photo_raw = {
        let u = named(user, &["photoBase64"]);
        if !u.is_empty() {
            u
        } else {
            named(raw, &["photoBase64"])
        }
    };
    let photo_data_url = normalize_photo(&photo_raw);

    let identity = if !person_pin.is_empty() {
        person_pin.as_str()
    } else if !card_no.is_empty() {
        card_no.as_str()
    } else {
        person_name.as_str()
    };

    let dedup_key = compute_canonical_dedup_key(
        &device_name,
        &event_point_name,
        identity,
        &event_name,
        &event_time,
    );

    Ok(NormalizedScanEvent {
        dedup_key,
        log_id,
        event_time,
        person_pin,
        person_name,
        card_no,
        department_code,
        department_name,
        area_name,
        device_name,
        event_point_name,
        event_name,
        event_level,
        reader_name,
        verify_mode,
        source: source.to_string(),
        photo_data_url,
        raw_data: strip_photos(input),
        received_at: Utc::now().to_rfc3339(),
    })
}

/// Canonical content-based dedup key matching `tvu-zk`'s `createZkBioAttendanceDedupKey`.
/// Ensures the exact same scan arriving via realtime socket (`accRTMonitor/getEventData`)
/// and later via history backfill (`accTransaction.do`) always collapses to a single row,
/// even though ZKBio assigns different `id` strings to the two endpoints.
pub fn compute_canonical_dedup_key(
    device_name: &str,
    event_point_name: &str,
    identity: &str,
    event_name: &str,
    event_time_utc: &str,
) -> String {
    let signature = format!(
        "{}|{}|{}|{}|{}",
        device_name.trim().to_lowercase(),
        event_point_name.trim().to_lowercase(),
        identity.trim(),
        event_name.trim().to_lowercase(),
        event_time_utc.trim()
    );
    let mut hasher = Sha256::new();
    hasher.update(signature.as_bytes());
    format!("event:{}", hex::encode(hasher.finalize()))
}

/// Returns true only for identified person attendance scans.
/// Rejects unregistered/failed scans (`acc_newEventNo_27` / empty PIN & card) and
/// device system events (`acc_eventNo_206`, disconnected).
pub fn is_valid_person_scan(event: &NormalizedScanEvent) -> bool {
    let has_identity = !event.person_pin.trim().is_empty() || !event.card_no.trim().is_empty();
    if !has_identity {
        return false;
    }
    let ev = event.event_name.trim().to_lowercase();
    if ev == "acc_neweventno_27"
        || ev == "unregistered personnel"
        || ev == "acc_eventno_206"
        || ev == "device started"
        || ev.contains("disconnected")
    {
        return false;
    }
    true
}

fn collect_text_values(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_lowercase());
            }
        }
        Value::Number(n) => out.push(n.to_string().to_lowercase()),
        Value::Array(arr) => {
            for item in arr {
                collect_text_values(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_text_values(item, out);
            }
        }
        _ => {}
    }
}

fn extract_trailing_parens(s: &str) -> Option<&str> {
    let trimmed = s.trim();
    if !trimmed.ends_with(')') {
        return None;
    }
    let open = trimmed.rfind('(')?;
    let inner = trimmed[open + 1..trimmed.len() - 1].trim();
    if inner.is_empty() || inner.contains('(') || inner.contains(')') {
        return None;
    }
    Some(inner)
}

fn strip_trailing_parens(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.ends_with(')') {
        if let Some(open) = trimmed.rfind('(') {
            return trimmed[..open].trim();
        }
    }
    trimmed
}

/// 4-tier device matching algorithm matching tvu-zk's `resolveAttendanceDevice`:
/// 1. Trailing `(SERIAL)` in `event.device_name` -> `device.serial_number`
/// 2. Any text in `event.raw_data` equal to / containing `device.serial_number`
/// 3. Bare `event.device_name` (without trailing parens) -> `device.name`
/// 4. Any text in `event.raw_data` matching `device.name` or `device.serial_number`
pub fn resolve_attendance_device<'a>(
    event: &NormalizedScanEvent,
    devices: &'a [ZkBioDevice],
) -> Option<&'a ZkBioDevice> {
    let device_name = event.device_name.trim();

    if let Some(serial_in_name) = extract_trailing_parens(device_name) {
        let needle = serial_in_name.to_lowercase();
        if let Some(found) = devices
            .iter()
            .find(|d| !d.serial_number.is_empty() && d.serial_number.trim().to_lowercase() == needle)
        {
            return Some(found);
        }
    }

    let mut raw_values = Vec::new();
    collect_text_values(&event.raw_data, &mut raw_values);

    if let Some(found) = devices.iter().find(|d| {
        let serial = d.serial_number.trim().to_lowercase();
        !serial.is_empty() && raw_values.iter().any(|v| v == &serial || v.contains(&serial))
    }) {
        return Some(found);
    }

    let bare_name = strip_trailing_parens(device_name).to_lowercase();
    if !bare_name.is_empty() {
        if let Some(found) = devices
            .iter()
            .find(|d| !d.name.is_empty() && d.name.trim().to_lowercase() == bare_name)
        {
            return Some(found);
        }
    }

    devices.iter().find(|d| {
        let name = d.name.trim().to_lowercase();
        let serial = d.serial_number.trim().to_lowercase();
        (!name.is_empty()
            && raw_values
                .iter()
                .any(|v| v == &name || v.starts_with(&format!("{name}("))))
            || (!serial.is_empty() && raw_values.iter().any(|v| v.contains(&serial)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_zkbio_device_pages_from_userdata_and_columns() {
        let pages = json!([
            {
                "total_count": 2,
                "rows": [
                    {
                        "id": "dev-1",
                        "data": ["", "Cổng A", "SN001", "Khu A", "", "", "192.168.1.10", "4370", "1", "SpeedFace-V5L", "", "Ver 8.0"],
                        "userdata": {}
                    },
                    {
                        "id": "dev-2",
                        "data": [],
                        "userdata": {
                            "deviceName": "Cổng B",
                            "serialNumber": "SN002",
                            "areaName": "Khu B",
                            "ipAddress": "192.168.1.11",
                            "port": "4370",
                            "status": "0",
                            "deviceType": "ProFace X",
                            "firmwareVersion": "Ver 9.1"
                        }
                    }
                ]
            }
        ]);

        let devices = normalize_device_pages(&pages).unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].source_id, "dev-1");
        assert_eq!(devices[0].name, "Cổng A");
        assert_eq!(devices[0].serial_number, "SN001");
        assert_eq!(devices[0].ip_address, "192.168.1.10");
        assert_eq!(devices[0].status, "1");
        assert_eq!(devices[1].name, "Cổng B");
        assert_eq!(devices[1].serial_number, "SN002");
        assert_eq!(devices[1].status, "0");
    }

    #[test]
    fn normalizes_history_row_and_keeps_pin_separate_from_dept_code() {
        let row = json!({
            "data": [
                998877,
                "2026-12-28 08:15:00",
                "Khu A",
                "Cổng A (SN001)",
                "Cổng A-1",
                "Normal Verify Open",
                "Normal",
                "",
                "10234",
                "Văn A",
                "Nguyễn",
                "CARD8899",
                "DEPT_01",
                "Phòng Đào tạo",
                "Cổng A-1-In",
                "Face"
            ]
        });

        let ev = normalize_scan_event(&row, "history").unwrap();
        assert_eq!(ev.log_id.as_deref(), Some("998877"));
        assert!(ev.dedup_key.starts_with("event:"));
        assert!(is_valid_person_scan(&ev));
        assert_eq!(ev.person_pin, "10234");
        assert_eq!(ev.person_name, "Nguyễn Văn A");
        assert_eq!(ev.department_name, "Phòng Đào tạo");
        assert_eq!(ev.event_name, "acc_newEventNo_0");
        assert_eq!(ev.verify_mode, "acc_verify_mode_onlyface");
        assert_eq!(ev.event_time, "2026-12-28T01:15:00+00:00");
    }

    #[test]
    fn realtime_and_history_of_same_scan_share_canonical_dedup_key() {
        let rt = normalize_scan_event(
            &json!({
                "id": "8116242500063_167673_2026-12-29 07:15:51",
                "data": [
                    "2026-12-29 07:15:51",
                    "Area Name",
                    "NhaXeA1-I(8116242500063)",
                    "172.255.0.98-1",
                    "acc_newEventNo_0",
                    "",
                    "Duyên Nguyễn Thị",
                    "172.255.0.98-1-In",
                    "common_verifyMode_onlyFp",
                    "NhaXeA1-I##8116242500063##172.255.0.98-1##0",
                    "abc",
                    true,
                    "129"
                ]
            }),
            "realtime",
        )
        .unwrap();

        let hist = normalize_scan_event(
            &json!({
                "id": "40288196a2a92ee001a2bf2478024edd",
                "data": [
                    167673,
                    "2026-12-29 07:15:51",
                    "Area Name",
                    "NhaXeA1-I(8116242500063)",
                    "172.255.0.98-1",
                    "Normal Verify Open",
                    "0",
                    "{}",
                    "129",
                    "Duyên",
                    "Nguyễn Thị",
                    "",
                    "3871",
                    "Ban CNTT",
                    "172.255.0.98-1-In",
                    "Only Fingerprint"
                ]
            }),
            "history",
        )
        .unwrap();

        assert_eq!(rt.dedup_key, hist.dedup_key);
        assert!(is_valid_person_scan(&rt));
        assert!(is_valid_person_scan(&hist));
    }

    #[test]
    fn rejects_unregistered_personnel_scans_without_pin_or_card() {
        let unreg = normalize_scan_event(
            &json!({
                "id": "40288196a2a92ee001a2bf2155b74e7a",
                "data": [
                    167654,
                    "2026-12-29 07:09:10",
                    "Area Name",
                    "NhaXeA1-I(8116242500063)",
                    "172.255.0.98-1",
                    "Unregistered Personnel",
                    "1",
                    "{}",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "172.255.0.98-1-In",
                    "Only Fingerprint"
                ]
            }),
            "history",
        )
        .unwrap();

        assert!(!is_valid_person_scan(&unreg));
    }

    #[test]
    fn resolves_device_by_serial_in_parens_and_bare_name() {
        let devices = vec![
            ZkBioDevice {
                id: "uuid-1".into(),
                source_id: "dev-1".into(),
                name: "Cổng A".into(),
                serial_number: "SN001".into(),
                ip_address: "10.0.0.1".into(),
                port: "4370".into(),
                area_name: "Khu A".into(),
                status: "1".into(),
                device_type: "Face".into(),
                firmware_version: "1.0".into(),
                is_selected: true,
                raw_data: json!({}),
                synced_at: String::new(),
            },
            ZkBioDevice {
                id: "uuid-2".into(),
                source_id: "dev-2".into(),
                name: "Cổng B".into(),
                serial_number: "SN002".into(),
                ip_address: "10.0.0.2".into(),
                port: "4370".into(),
                area_name: "Khu B".into(),
                status: "1".into(),
                device_type: "Face".into(),
                firmware_version: "1.0".into(),
                is_selected: false,
                raw_data: json!({}),
                synced_at: String::new(),
            },
        ];

        let ev1 = normalize_scan_event(
            &json!({
                "eventTime": "2026-12-28 08:20:00",
                "devAlias": "Máy phụ (SN001)",
                "pin": "1001"
            }),
            "realtime",
        )
        .unwrap();
        let matched = resolve_attendance_device(&ev1, &devices).unwrap();
        assert_eq!(matched.id, "uuid-1");

        let ev2 = normalize_scan_event(
            &json!({
                "eventTime": "2026-12-28 08:21:00",
                "devAlias": "Cổng B",
                "pin": "1002"
            }),
            "realtime",
        )
        .unwrap();
        let matched2 = resolve_attendance_device(&ev2, &devices).unwrap();
        assert_eq!(matched2.id, "uuid-2");
        assert!(!matched2.is_selected);
    }
}
