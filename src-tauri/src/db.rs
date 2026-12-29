use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Duration, FixedOffset, Utc};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde_json::Value;
use uuid::Uuid;

use crate::crypto::LocalCipher;
use crate::error::{AppError, AppResult};
use crate::models::{
    AppSettings, AttendanceSession, DashboardStats, IngestSummary, NormalizedDevice,
    NormalizedScanEvent, PaginatedScans, SaveSettingsInput, ScanQuery, SessionAttendanceQuery,
    SessionAttendanceReport, SessionAttendeeRecord, SessionDeviceBreakdown, StoredCredentials,
    UpsertSessionInput, ZkBioDevice, ZkBioScanEvent,
};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    fn lock_conn(&self) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::InvalidInput("Khóa kết nối SQLite bị lỗi".into()))
    }

    fn migrate(&self) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS app_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                zkbio_url TEXT NOT NULL DEFAULT 'http://172.255.0.90:8098',
                username TEXT NOT NULL DEFAULT '',
                password_ct TEXT NOT NULL DEFAULT '',
                password_nonce TEXT NOT NULL DEFAULT '',
                auto_login INTEGER NOT NULL DEFAULT 1,
                backfill_interval_secs INTEGER NOT NULL DEFAULT 300,
                minimize_to_tray INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS zkbio_devices (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL DEFAULT '',
                serial_number TEXT NOT NULL DEFAULT '',
                ip_address TEXT NOT NULL DEFAULT '',
                port TEXT NOT NULL DEFAULT '',
                area_name TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT '',
                device_type TEXT NOT NULL DEFAULT '',
                firmware_version TEXT NOT NULL DEFAULT '',
                is_selected INTEGER NOT NULL DEFAULT 0,
                raw_data TEXT NOT NULL DEFAULT '{}',
                synced_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_zkbio_devices_selected ON zkbio_devices(is_selected);
            CREATE INDEX IF NOT EXISTS idx_zkbio_devices_serial ON zkbio_devices(serial_number);

            CREATE TABLE IF NOT EXISTS zkbio_scan_events (
                id TEXT PRIMARY KEY,
                dedup_key TEXT NOT NULL UNIQUE,
                log_id TEXT,
                event_time TEXT NOT NULL,
                person_pin TEXT NOT NULL DEFAULT '',
                person_name TEXT NOT NULL DEFAULT '',
                card_no TEXT NOT NULL DEFAULT '',
                department_code TEXT NOT NULL DEFAULT '',
                department_name TEXT NOT NULL DEFAULT '',
                area_name TEXT NOT NULL DEFAULT '',
                device_id TEXT NOT NULL DEFAULT '',
                device_name TEXT NOT NULL DEFAULT '',
                device_serial TEXT NOT NULL DEFAULT '',
                event_point_name TEXT NOT NULL DEFAULT '',
                event_name TEXT NOT NULL DEFAULT '',
                event_level TEXT NOT NULL DEFAULT '',
                reader_name TEXT NOT NULL DEFAULT '',
                verify_mode TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT 'realtime',
                raw_data TEXT NOT NULL DEFAULT '{}',
                received_at TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_scans_event_time ON zkbio_scan_events(event_time DESC);
            CREATE INDEX IF NOT EXISTS idx_scans_device_id ON zkbio_scan_events(device_id);
            CREATE INDEX IF NOT EXISTS idx_scans_pin ON zkbio_scan_events(person_pin);
            CREATE INDEX IF NOT EXISTS idx_scans_source ON zkbio_scan_events(source);

            CREATE TABLE IF NOT EXISTS sync_states (
                key TEXT PRIMARY KEY,
                covered_through TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS attendance_sessions (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                location TEXT NOT NULL DEFAULT '',
                start_time TEXT NOT NULL,
                end_time TEXT NOT NULL,
                expected_count INTEGER,
                status TEXT NOT NULL DEFAULT 'active',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_sessions_status ON attendance_sessions(status);
            CREATE INDEX IF NOT EXISTS idx_sessions_time ON attendance_sessions(start_time DESC);

            CREATE TABLE IF NOT EXISTS session_devices (
                session_id TEXT NOT NULL,
                device_id TEXT NOT NULL,
                PRIMARY KEY (session_id, device_id),
                FOREIGN KEY (session_id) REFERENCES attendance_sessions(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_session_devices_device ON session_devices(device_id);
            ",
        )?;

        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR IGNORE INTO app_settings (id, updated_at) VALUES (1, ?1)",
            params![now],
        )?;

        // Cleanup any legacy unidentified/unregistered scans (e.g. acc_newEventNo_27)
        // that have neither PIN nor card number.
        conn.execute(
            "DELETE FROM zkbio_scan_events
             WHERE (trim(person_pin) = '' AND trim(card_no) = '')
                OR lower(event_name) IN ('acc_neweventno_27', 'unregistered personnel', 'acc_eventno_206', 'device started')",
            [],
        )?;

        // Migrate legacy `log:...` dedup keys (excluding demo scans) to canonical `event:<sha256>`
        // and collapse realtime/history duplicates created before canonical dedup.
        let legacy_rows: Vec<(String, String, String, String, String, String, String, String, String, String)> = {
            let mut stmt = conn.prepare(
                "SELECT id, dedup_key, device_name, device_serial, event_point_name,
                        person_pin, card_no, event_name, event_time, source
                 FROM zkbio_scan_events
                 WHERE dedup_key NOT LIKE 'event:%'
                   AND dedup_key NOT LIKE 'log:demo-%'
                   AND dedup_key NOT LIKE 'log:evdemo-%'
                 ORDER BY CASE WHEN source = 'history' THEN 0 ELSE 1 END, created_at ASC",
            )?;
            let mapped = stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                ))
            })?;
            mapped.collect::<Result<Vec<_>, _>>()?
        };

        if !legacy_rows.is_empty() {
            let mut canonical_seen: HashSet<String> = {
                let mut stmt = conn.prepare(
                    "SELECT dedup_key FROM zkbio_scan_events WHERE dedup_key LIKE 'event:%'",
                )?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
                rows.collect::<Result<HashSet<_>, _>>()?
            };

            for (id, _old_key, dev_name, dev_serial, point, pin, card, ev_name, ev_time, _src) in
                legacy_rows
            {
                let identity = if !pin.trim().is_empty() {
                    pin.as_str()
                } else {
                    card.as_str()
                };
                // Normalize device name consistent with resolved serial/name
                let dev_key = if !dev_serial.trim().is_empty() {
                    format!("{dev_name}({dev_serial})")
                } else {
                    dev_name
                };
                let canonical = crate::collector::normalizer::compute_canonical_dedup_key(
                    &dev_key, &point, identity, &ev_name, &ev_time,
                );
                if canonical_seen.contains(&canonical) {
                    let _ = conn.execute("DELETE FROM zkbio_scan_events WHERE id = ?1", params![id]);
                } else {
                    let _ = conn.execute(
                        "UPDATE zkbio_scan_events SET dedup_key = ?1 WHERE id = ?2",
                        params![canonical, id],
                    );
                    canonical_seen.insert(canonical);
                }
            }
        }
        Ok(())
    }

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT zkbio_url, username, password_ct, auto_login, backfill_interval_secs, minimize_to_tray
                 FROM app_settings WHERE id = 1",
                [],
                |r| {
                    let password_ct: String = r.get(2)?;
                    Ok(AppSettings {
                        zkbio_url: r.get(0)?,
                        username: r.get(1)?,
                        has_password: !password_ct.is_empty(),
                        auto_login: r.get::<_, i64>(3)? != 0,
                        backfill_interval_secs: r.get(4)?,
                        minimize_to_tray: r.get::<_, i64>(5)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    pub fn save_settings(
        &self,
        input: &SaveSettingsInput,
        cipher: &LocalCipher,
    ) -> AppResult<AppSettings> {
        let clean_url = input.zkbio_url.trim().trim_end_matches('/').to_string();
        if !clean_url.starts_with("http://") && !clean_url.starts_with("https://") {
            return Err(AppError::InvalidInput(
                "Địa chỉ ZKBio phải bắt đầu bằng http:// hoặc https://".into(),
            ));
        }
        let interval = input.backfill_interval_secs.clamp(30, 3600);
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;

        let (existing_ct, existing_nonce): (String, String) = conn
            .query_row(
                "SELECT password_ct, password_nonce FROM app_settings WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_default();

        let (ct, nonce) = match input.password.as_deref().map(str::trim) {
            Some(pw) if !pw.is_empty() => cipher.encrypt(pw)?,
            _ => (existing_ct, existing_nonce),
        };

        conn.execute(
            "UPDATE app_settings
             SET zkbio_url = ?1,
                 username = ?2,
                 password_ct = ?3,
                 password_nonce = ?4,
                 auto_login = ?5,
                 backfill_interval_secs = ?6,
                 minimize_to_tray = ?7,
                 updated_at = ?8
             WHERE id = 1",
            params![
                clean_url,
                input.username.trim(),
                ct,
                nonce,
                if input.auto_login { 1 } else { 0 },
                interval,
                if input.minimize_to_tray { 1 } else { 0 },
                now
            ],
        )?;
        drop(conn);
        self.get_settings()
    }

    pub fn clear_credentials(&self) -> AppResult<AppSettings> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE app_settings
             SET username = '', password_ct = '', password_nonce = '', auto_login = 0, updated_at = ?1
             WHERE id = 1",
            params![Utc::now().to_rfc3339()],
        )?;
        drop(conn);
        self.get_settings()
    }

    pub fn get_stored_credentials(&self, cipher: &LocalCipher) -> AppResult<Option<StoredCredentials>> {
        let conn = self.lock_conn()?;
        let row: Option<(String, String, String, String, i64)> = conn
            .query_row(
                "SELECT zkbio_url, username, password_ct, password_nonce, auto_login
                 FROM app_settings WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((zkbio_url, username, ct, nonce, auto_login)) = row else {
            return Ok(None);
        };
        if username.trim().is_empty() || ct.is_empty() || nonce.is_empty() {
            return Ok(None);
        }
        let password = cipher.decrypt(&ct, &nonce)?;
        Ok(Some(StoredCredentials {
            zkbio_url,
            username,
            password,
            auto_login: auto_login != 0,
        }))
    }

    pub fn list_devices(&self) -> AppResult<Vec<ZkBioDevice>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, source_id, name, serial_number, ip_address, port, area_name,
                    status, device_type, firmware_version, is_selected, raw_data, synced_at
             FROM zkbio_devices
             ORDER BY is_selected DESC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let raw_str: String = r.get(11)?;
            let raw_data: Value =
                serde_json::from_str(&raw_str).unwrap_or(Value::Object(Default::default()));
            Ok(ZkBioDevice {
                id: r.get(0)?,
                source_id: r.get(1)?,
                name: r.get(2)?,
                serial_number: r.get(3)?,
                ip_address: r.get(4)?,
                port: r.get(5)?,
                area_name: r.get(6)?,
                status: r.get(7)?,
                device_type: r.get(8)?,
                firmware_version: r.get(9)?,
                is_selected: r.get::<_, i64>(10)? != 0,
                raw_data,
                synced_at: r.get(12)?,
            })
        })?;
        let mut result = Vec::new();
        for item in rows {
            result.push(item?);
        }
        Ok(result)
    }

    /// Replaces the device list with a fresh ZKBio snapshot while preserving
    /// each device's `is_selected` flag and stable UUID by `source_id`.
    pub fn replace_devices_snapshot(
        &self,
        devices: &[NormalizedDevice],
        default_selected_for_new: bool,
    ) -> AppResult<Vec<ZkBioDevice>> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        let mut existing: HashMap<String, (String, bool)> = HashMap::new();
        {
            let mut stmt = tx.prepare("SELECT source_id, id, is_selected FROM zkbio_devices")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                ))
            })?;
            for row in rows {
                let (source_id, id, is_selected) = row?;
                existing.insert(source_id, (id, is_selected));
            }
        }

        tx.execute("DELETE FROM zkbio_devices", [])?;
        {
            let mut insert = tx.prepare(
                "INSERT INTO zkbio_devices (
                    id, source_id, name, serial_number, ip_address, port,
                    area_name, status, device_type, firmware_version,
                    is_selected, raw_data, synced_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )?;
            for dev in devices {
                let (id, is_selected) = existing
                    .get(&dev.source_id)
                    .cloned()
                    .unwrap_or_else(|| (Uuid::new_v4().to_string(), default_selected_for_new));
                let raw_str = serde_json::to_string(&dev.raw_data).unwrap_or_else(|_| "{}".into());
                insert.execute(params![
                    id,
                    dev.source_id,
                    dev.name,
                    dev.serial_number,
                    dev.ip_address,
                    dev.port,
                    dev.area_name,
                    dev.status,
                    dev.device_type,
                    dev.firmware_version,
                    if is_selected { 1 } else { 0 },
                    raw_str,
                    dev.synced_at
                ])?;
            }
        }

        tx.commit()?;
        drop(conn);
        self.list_devices()
    }

    pub fn set_device_selected(&self, device_id: &str, is_selected: bool) -> AppResult<ZkBioDevice> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE zkbio_devices SET is_selected = ?1 WHERE id = ?2",
            params![if is_selected { 1 } else { 0 }, device_id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound("Không tìm thấy thiết bị".into()));
        }
        drop(conn);
        self.list_devices()?
            .into_iter()
            .find(|d| d.id == device_id)
            .ok_or_else(|| AppError::NotFound("Không tìm thấy thiết bị".into()))
    }

    pub fn set_all_devices_selected(&self, is_selected: bool) -> AppResult<Vec<ZkBioDevice>> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE zkbio_devices SET is_selected = ?1",
            params![if is_selected { 1 } else { 0 }],
        )?;
        drop(conn);
        self.list_devices()
    }

    /// Returns the union of device IDs eligible to be recorded:
    /// - globally selected devices (`zkbio_devices.is_selected = 1`), PLUS
    /// - devices assigned to any active attendance session (`attendance_sessions.status = 'active'`), PLUS
    /// - optional explicit `extra_device_ids` (used when manually backfilling a specific ended session).
    fn resolve_eligible_device_ids(
        &self,
        extra_device_ids: Option<&HashSet<String>>,
    ) -> AppResult<HashSet<String>> {
        let conn = self.lock_conn()?;
        let mut eligible = HashSet::new();
        {
            let mut stmt = conn.prepare("SELECT id FROM zkbio_devices WHERE is_selected = 1")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for row in rows {
                eligible.insert(row?);
            }
        }
        {
            let now = Utc::now();
            let grace = Duration::minutes(10);
            let mut stmt = conn.prepare(
                "SELECT sd.device_id, s.start_time, s.end_time
                 FROM session_devices sd
                 INNER JOIN attendance_sessions s ON s.id = sd.session_id
                 WHERE s.status = 'active'",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (device_id, start_str, end_str) = row?;
                let within_window = parse_utc(&start_str)
                    .zip(parse_utc(&end_str))
                    .map(|(s, e)| now >= s - grace && now <= e + grace)
                    .unwrap_or(false);
                if within_window {
                    eligible.insert(device_id);
                }
            }
        }
        if let Some(extra) = extra_device_ids {
            for id in extra {
                eligible.insert(id.clone());
            }
        }
        Ok(eligible)
    }

    /// Inserts normalized events matching eligible devices (globally selected or assigned to an
    /// active attendance session), skipping others and deduplicating via `dedup_key`.
    pub fn ingest_scans_for_selected_devices(
        &self,
        events: Vec<NormalizedScanEvent>,
    ) -> AppResult<IngestSummary> {
        self.ingest_scans_with_extra_devices(events, None)
    }

    pub fn ingest_scans_with_extra_devices(
        &self,
        events: Vec<NormalizedScanEvent>,
        extra_device_ids: Option<&HashSet<String>>,
    ) -> AppResult<IngestSummary> {
        let total_received = events.len();
        if events.is_empty() {
            return Ok(IngestSummary {
                total_received: 0,
                matched_selected: 0,
                inserted: 0,
                duplicates: 0,
                ignored_unselected: 0,
                recorded_events: Vec::new(),
            });
        }

        let devices = self.list_devices()?;
        let eligible_ids = self.resolve_eligible_device_ids(extra_device_ids)?;
        let mut matched_selected = 0usize;
        let mut ignored_unselected = 0usize;
        let mut duplicates = 0usize;
        let mut recorded_events = Vec::new();

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        {
            let mut check_existing =
                tx.prepare("SELECT id FROM zkbio_scan_events WHERE dedup_key = ?1")?;
            let mut enrich_existing = tx.prepare(
                "UPDATE zkbio_scan_events
                 SET person_name = CASE WHEN ?1 != '' AND (?2 = 'history' OR trim(person_name) = '') THEN ?1 ELSE person_name END,
                     department_name = CASE WHEN ?3 != '' AND trim(department_name) = '' THEN ?3 ELSE department_name END,
                     card_no = CASE WHEN ?4 != '' AND trim(card_no) = '' THEN ?4 ELSE card_no END
                 WHERE id = ?5",
            )?;
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO zkbio_scan_events (
                    id, dedup_key, log_id, event_time, person_pin, person_name,
                    card_no, department_code, department_name, area_name,
                    device_id, device_name, device_serial, event_point_name,
                    event_name, event_level, reader_name, verify_mode,
                    source, raw_data, received_at, created_at
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21, ?22
                )",
            )?;

            let now = Utc::now().to_rfc3339();
            for ev in events {
                if !crate::collector::normalizer::is_valid_person_scan(&ev) {
                    ignored_unselected += 1;
                    continue;
                }
                let Some(device) =
                    crate::collector::normalizer::resolve_attendance_device(&ev, &devices)
                else {
                    ignored_unselected += 1;
                    continue;
                };
                if !eligible_ids.contains(&device.id) {
                    ignored_unselected += 1;
                    continue;
                }
                matched_selected += 1;

                let is_demo = ev
                    .log_id
                    .as_deref()
                    .is_some_and(|l| l.starts_with("demo-") || l.starts_with("evdemo-"));
                let resolved_device_name = if device.name.is_empty() {
                    ev.device_name.clone()
                } else {
                    device.name.clone()
                };
                let canonical_dev_key = if !device.serial_number.trim().is_empty() {
                    format!("{}({})", resolved_device_name, device.serial_number)
                } else {
                    resolved_device_name.clone()
                };
                let identity = if !ev.person_pin.trim().is_empty() {
                    ev.person_pin.as_str()
                } else {
                    ev.card_no.as_str()
                };
                let dedup_key = if is_demo {
                    format!("log:{}", ev.log_id.as_deref().unwrap_or(""))
                } else {
                    crate::collector::normalizer::compute_canonical_dedup_key(
                        &canonical_dev_key,
                        &ev.event_point_name,
                        identity,
                        &ev.event_name,
                        &ev.event_time,
                    )
                };

                if let Some(existing_id) = check_existing
                    .query_row(params![dedup_key], |r| r.get::<_, String>(0))
                    .optional()?
                {
                    let _ = enrich_existing.execute(params![
                        ev.person_name,
                        ev.source,
                        ev.department_name,
                        ev.card_no,
                        existing_id
                    ]);
                    duplicates += 1;
                    continue;
                }

                let id = Uuid::new_v4().to_string();
                let raw_str = serde_json::to_string(&ev.raw_data).unwrap_or_else(|_| "{}".into());
                let resolved_area = if ev.area_name.is_empty() {
                    device.area_name.clone()
                } else {
                    ev.area_name.clone()
                };

                let affected = stmt.execute(params![
                    id,
                    dedup_key,
                    ev.log_id,
                    ev.event_time,
                    ev.person_pin,
                    ev.person_name,
                    ev.card_no,
                    ev.department_code,
                    ev.department_name,
                    resolved_area,
                    device.id,
                    resolved_device_name,
                    device.serial_number,
                    ev.event_point_name,
                    ev.event_name,
                    ev.event_level,
                    ev.reader_name,
                    ev.verify_mode,
                    ev.source,
                    raw_str,
                    ev.received_at,
                    now
                ])?;

                if affected == 0 {
                    duplicates += 1;
                } else {
                    recorded_events.push(ZkBioScanEvent {
                        id,
                        dedup_key,
                        log_id: ev.log_id,
                        event_time: ev.event_time,
                        person_pin: ev.person_pin,
                        person_name: ev.person_name,
                        card_no: ev.card_no,
                        department_code: ev.department_code,
                        department_name: ev.department_name,
                        area_name: resolved_area,
                        device_id: device.id.clone(),
                        device_name: resolved_device_name,
                        device_serial: device.serial_number.clone(),
                        event_point_name: ev.event_point_name,
                        event_name: ev.event_name,
                        event_level: ev.event_level,
                        reader_name: ev.reader_name,
                        verify_mode: ev.verify_mode,
                        source: ev.source,
                        photo_data_url: ev.photo_data_url,
                        raw_data: ev.raw_data,
                        received_at: ev.received_at,
                    });
                }
            }
        }
        tx.commit()?;

        Ok(IngestSummary {
            total_received,
            matched_selected,
            inserted: recorded_events.len(),
            duplicates,
            ignored_unselected,
            recorded_events,
        })
    }

    pub fn list_scans(&self, query: &ScanQuery) -> AppResult<PaginatedScans> {
        let page = query.page.unwrap_or(1).max(1);
        let limit = query.limit.unwrap_or(50).clamp(1, 500);
        let offset = (page - 1) * limit;

        let (where_sql, bind_values) = build_scan_where(query);
        let conn = self.lock_conn()?;

        let count_sql = format!("SELECT COUNT(*) FROM zkbio_scan_events {where_sql}");
        let total_items: i64 =
            conn.query_row(&count_sql, params_from_iter(bind_values.iter()), |r| {
                r.get(0)
            })?;

        let mut list_params = bind_values;
        list_params.push(limit.to_string());
        list_params.push(offset.to_string());

        let select_sql = format!(
            "SELECT id, dedup_key, log_id, event_time, person_pin, person_name,
                    card_no, department_code, department_name, area_name,
                    device_id, device_name, device_serial, event_point_name,
                    event_name, event_level, reader_name, verify_mode,
                    source, raw_data, received_at
             FROM zkbio_scan_events
             {where_sql}
             ORDER BY event_time DESC, created_at DESC
             LIMIT CAST(? AS INTEGER) OFFSET CAST(? AS INTEGER)"
        );

        let mut stmt = conn.prepare(&select_sql)?;
        let rows = stmt.query_map(params_from_iter(list_params.iter()), map_scan_row)?;
        let mut data = Vec::new();
        for item in rows {
            data.push(item?);
        }

        let total_pages = ((total_items as f64) / (limit as f64)).ceil().max(1.0) as i64;
        Ok(PaginatedScans {
            data,
            total_items,
            total_pages,
            current_page: page,
            page_size: limit,
        })
    }

    pub fn list_scans_for_export(&self, query: &ScanQuery) -> AppResult<Vec<ZkBioScanEvent>> {
        let (where_sql, bind_values) = build_scan_where(query);
        let conn = self.lock_conn()?;
        let select_sql = format!(
            "SELECT id, dedup_key, log_id, event_time, person_pin, person_name,
                    card_no, department_code, department_name, area_name,
                    device_id, device_name, device_serial, event_point_name,
                    event_name, event_level, reader_name, verify_mode,
                    source, raw_data, received_at
             FROM zkbio_scan_events
             {where_sql}
             ORDER BY event_time DESC, created_at DESC
             LIMIT 50000"
        );
        let mut stmt = conn.prepare(&select_sql)?;
        let rows = stmt.query_map(params_from_iter(bind_values.iter()), map_scan_row)?;
        let mut data = Vec::new();
        for item in rows {
            data.push(item?);
        }
        Ok(data)
    }

    pub fn clear_scans(&self) -> AppResult<u64> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute("DELETE FROM zkbio_scan_events", [])?;
        Ok(deleted as u64)
    }

    /// Removes only simulated demo scans (`log:demo-*` and `log:evdemo-*`),
    /// leaving all real ZKBio scan records untouched.
    pub fn clear_demo_scans(&self) -> AppResult<u64> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute(
            "DELETE FROM zkbio_scan_events
             WHERE dedup_key LIKE 'log:demo-%'
                OR dedup_key LIKE 'log:evdemo-%'",
            [],
        )?;
        Ok(deleted as u64)
    }

    /// Removes only seeded demo devices (`source_id LIKE 'demo-dev-%'`) and their
    /// links in `session_devices` plus demo scans.
    pub fn clear_demo_devices(&self) -> AppResult<u64> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM session_devices
             WHERE device_id IN (SELECT id FROM zkbio_devices WHERE source_id LIKE 'demo-dev-%')",
            [],
        )?;
        let deleted = tx.execute(
            "DELETE FROM zkbio_devices WHERE source_id LIKE 'demo-dev-%'",
            [],
        )?;
        tx.commit()?;
        Ok(deleted as u64)
    }

    pub fn get_sync_checkpoint(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT covered_through FROM sync_states WHERE key = ?1",
                params![key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(row)
    }

    pub fn update_sync_checkpoint(&self, key: &str, covered_through: &str) -> AppResult<String> {
        let conn = self.lock_conn()?;
        let current = conn
            .query_row(
                "SELECT covered_through FROM sync_states WHERE key = ?1",
                params![key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        let next = match current {
            Some(ref cur) if cur.as_str() > covered_through => cur.clone(),
            _ => covered_through.to_string(),
        };
        conn.execute(
            "INSERT INTO sync_states (key, covered_through, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET covered_through = excluded.covered_through, updated_at = excluded.updated_at",
            params![key, next, Utc::now().to_rfc3339()],
        )?;
        Ok(next)
    }

    // ---------- Event Attendance Sessions ----------

    pub fn upsert_session(&self, input: &UpsertSessionInput) -> AppResult<AttendanceSession> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::InvalidInput("Tên sự kiện không được để trống".into()));
        }
        if input.device_ids.is_empty() {
            return Err(AppError::InvalidInput(
                "Cần chọn ít nhất 1 thiết bị quét cho sự kiện".into(),
            ));
        }
        let start_iso = normalize_utc_rfc3339_input(&input.start_time)?;
        let end_iso = normalize_utc_rfc3339_input(&input.end_time)?;
        if start_iso >= end_iso {
            return Err(AppError::InvalidInput(
                "Thời gian bắt đầu phải trước thời gian kết thúc".into(),
            ));
        }

        let status = match input.status.as_deref() {
            Some("ended") => "ended".to_string(),
            _ => "active".to_string(),
        };
        let location = input.location.as_deref().unwrap_or("").trim().to_string();
        let expected_count = input.expected_count.filter(|v| *v > 0);
        let now = Utc::now().to_rfc3339();
        let session_id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let unique_device_ids: Vec<String> = {
            let mut seen = HashSet::new();
            input
                .device_ids
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && seen.insert(s.clone()))
                .collect()
        };

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO attendance_sessions (
                id, name, location, start_time, end_time, expected_count, status, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                location = excluded.location,
                start_time = excluded.start_time,
                end_time = excluded.end_time,
                expected_count = excluded.expected_count,
                status = excluded.status,
                updated_at = excluded.updated_at",
            params![
                session_id,
                name,
                location,
                start_iso,
                end_iso,
                expected_count,
                status,
                now
            ],
        )?;

        tx.execute(
            "DELETE FROM session_devices WHERE session_id = ?1",
            params![session_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO session_devices (session_id, device_id) VALUES (?1, ?2)",
            )?;
            for dev_id in &unique_device_ids {
                stmt.execute(params![session_id, dev_id])?;
            }
        }
        tx.commit()?;
        drop(conn);

        self.get_session(&session_id)
    }

    pub fn set_session_status(&self, session_id: &str, status: &str) -> AppResult<AttendanceSession> {
        let normalized = if status == "ended" { "ended" } else { "active" };
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE attendance_sessions SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![normalized, Utc::now().to_rfc3339(), session_id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound("Không tìm thấy sự kiện".into()));
        }
        drop(conn);
        self.get_session(session_id)
    }

    pub fn delete_session(&self, session_id: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "DELETE FROM attendance_sessions WHERE id = ?1",
            params![session_id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound("Không tìm thấy sự kiện".into()));
        }
        Ok(())
    }

    pub fn list_sessions(&self) -> AppResult<Vec<AttendanceSession>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, location, start_time, end_time, expected_count, status, created_at, updated_at
             FROM attendance_sessions
             ORDER BY CASE WHEN status = 'active' THEN 0 ELSE 1 END, start_time DESC",
        )?;
        let raw_sessions: Vec<(String, String, String, String, String, Option<i64>, String, String, String)> =
            stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        drop(conn);

        let mut sessions = Vec::with_capacity(raw_sessions.len());
        for (id, name, location, start_time, end_time, expected_count, status, created_at, updated_at) in
            raw_sessions
        {
            sessions.push(self.hydrate_session(
                id,
                name,
                location,
                start_time,
                end_time,
                expected_count,
                status,
                created_at,
                updated_at,
            )?);
        }
        // Sort by effective live state: active (Live) -> upcoming -> ended, then newest start_time
        sessions.sort_by(|a, b| {
            let rank = |s: &str| match s {
                "active" => 0,
                "upcoming" => 1,
                _ => 2,
            };
            rank(&a.status)
                .cmp(&rank(&b.status))
                .then_with(|| b.start_time.cmp(&a.start_time))
        });
        Ok(sessions)
    }

    pub fn get_session(&self, session_id: &str) -> AppResult<AttendanceSession> {
        let conn = self.lock_conn()?;
        let row: Option<(String, String, String, String, String, Option<i64>, String, String, String)> =
            conn.query_row(
                "SELECT id, name, location, start_time, end_time, expected_count, status, created_at, updated_at
                 FROM attendance_sessions WHERE id = ?1",
                params![session_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ))
                },
            )
            .optional()?;
        drop(conn);

        let Some((id, name, location, start_time, end_time, expected_count, status, created_at, updated_at)) = row else {
            return Err(AppError::NotFound("Không tìm thấy sự kiện điểm danh".into()));
        };

        self.hydrate_session(
            id,
            name,
            location,
            start_time,
            end_time,
            expected_count,
            status,
            created_at,
            updated_at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn hydrate_session(
        &self,
        id: String,
        name: String,
        location: String,
        start_time: String,
        end_time: String,
        expected_count: Option<i64>,
        status: String,
        created_at: String,
        updated_at: String,
    ) -> AppResult<AttendanceSession> {
        let (device_ids, device_names) = self.get_session_device_meta(&id)?;
        let raw_scans = self.query_session_raw_scans(&device_ids, &start_time, &end_time)?;
        let total_raw_scans = raw_scans.len() as i64;
        let unique_keys: HashSet<String> = raw_scans.iter().map(scan_identity_key).collect();
        let unique_attendees = unique_keys.len() as i64;
        let duplicate_scans = (total_raw_scans - unique_attendees).max(0);

        let effective_status = effective_session_status(&status, &start_time, &end_time).to_string();

        Ok(AttendanceSession {
            id,
            name,
            location,
            start_time,
            end_time,
            expected_count,
            status: effective_status,
            device_ids,
            device_names,
            unique_attendees,
            total_raw_scans,
            duplicate_scans,
            created_at,
            updated_at,
        })
    }

    fn get_session_device_meta(&self, session_id: &str) -> AppResult<(Vec<String>, Vec<String>)> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT sd.device_id, COALESCE(d.name, sd.device_id)
             FROM session_devices sd
             LEFT JOIN zkbio_devices d ON d.id = sd.device_id
             WHERE sd.session_id = ?1
             ORDER BY d.name COLLATE NOCASE ASC",
        )?;
        let pairs: Vec<(String, String)> = stmt
            .query_map(params![session_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        let ids = pairs.iter().map(|(id, _)| id.clone()).collect();
        let names = pairs.iter().map(|(_, n)| n.clone()).collect();
        Ok((ids, names))
    }

    fn query_session_raw_scans(
        &self,
        device_ids: &[String],
        start_time: &str,
        end_time: &str,
    ) -> AppResult<Vec<ZkBioScanEvent>> {
        if device_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; device_ids.len()].join(", ");
        let sql = format!(
            "SELECT id, dedup_key, log_id, event_time, person_pin, person_name,
                    card_no, department_code, department_name, area_name,
                    device_id, device_name, device_serial, event_point_name,
                    event_name, event_level, reader_name, verify_mode,
                    source, raw_data, received_at
             FROM zkbio_scan_events
             WHERE device_id IN ({placeholders})
               AND event_time >= ?
               AND event_time <= ?
               AND (trim(person_pin) != '' OR trim(card_no) != '')
             ORDER BY event_time ASC, created_at ASC"
        );
        let mut values: Vec<String> = device_ids.to_vec();
        values.push(start_time.to_string());
        values.push(end_time.to_string());

        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values.iter()), map_scan_row)?;
        let mut scans = Vec::new();
        for item in rows {
            scans.push(item?);
        }
        Ok(scans)
    }

    /// Computes live deduplicated attendance report for a specific event session:
    /// - Filters scans strictly to `session.device_ids` AND `[session.start_time, session.end_time]`
    /// - Deduplicates by person identity (PIN -> Card -> Name -> Scan ID)
    /// - Tracks first scan time, last scan time, total scan count per attendee, and per-device counts.
    pub fn get_session_attendance_report(
        &self,
        session_id: &str,
        query: &SessionAttendanceQuery,
    ) -> AppResult<SessionAttendanceReport> {
        let session = self.get_session(session_id)?;
        let all_raw = self.query_session_raw_scans(
            &session.device_ids,
            &session.start_time,
            &session.end_time,
        )?;
        let devices = self.list_devices()?;
        let device_map: HashMap<String, &ZkBioDevice> =
            devices.iter().map(|d| (d.id.clone(), d)).collect();

        // Build per-device breakdown across the entire session (unfiltered by search)
        let mut breakdown_map: BTreeMap<String, (String, String, HashSet<String>, i64)> =
            BTreeMap::new();
        for dev_id in &session.device_ids {
            let (name, serial) = device_map
                .get(dev_id)
                .map(|d| (d.name.clone(), d.serial_number.clone()))
                .unwrap_or_else(|| (dev_id.clone(), String::new()));
            breakdown_map.insert(dev_id.clone(), (name, serial, HashSet::new(), 0));
        }

        // Deduplicate attendees (raw scans are already ordered ASC by event_time)
        let mut grouped: HashMap<String, SessionAttendeeRecord> = HashMap::new();
        for scan in &all_raw {
            let id_key = scan_identity_key(scan);

            if let Some(entry) = breakdown_map.get_mut(&scan.device_id) {
                entry.2.insert(id_key.clone());
                entry.3 += 1;
            }

            grouped
                .entry(id_key.clone())
                .and_modify(|att| {
                    att.scan_count += 1;
                    att.last_scan_time = scan.event_time.clone();
                    att.last_device_name = scan.device_name.clone();
                    att.latest_scan_id = scan.id.clone();
                    if att.person_name.is_empty() && !scan.person_name.is_empty() {
                        att.person_name = scan.person_name.clone();
                    }
                    if att.card_no.is_empty() && !scan.card_no.is_empty() {
                        att.card_no = scan.card_no.clone();
                    }
                    if att.department_name.is_empty() && !scan.department_name.is_empty() {
                        att.department_name = scan.department_name.clone();
                    }
                })
                .or_insert_with(|| SessionAttendeeRecord {
                    identity_key: id_key,
                    person_pin: scan.person_pin.clone(),
                    person_name: scan.person_name.clone(),
                    card_no: scan.card_no.clone(),
                    department_name: scan.department_name.clone(),
                    first_scan_time: scan.event_time.clone(),
                    last_scan_time: scan.event_time.clone(),
                    scan_count: 1,
                    first_device_id: scan.device_id.clone(),
                    first_device_name: scan.device_name.clone(),
                    first_device_serial: scan.device_serial.clone(),
                    last_device_name: scan.device_name.clone(),
                    verify_mode: scan.verify_mode.clone(),
                    first_source: scan.source.clone(),
                    latest_scan_id: scan.id.clone(),
                });
        }

        let device_breakdown: Vec<SessionDeviceBreakdown> = breakdown_map
            .into_iter()
            .map(|(device_id, (device_name, device_serial, set, raw_cnt))| {
                SessionDeviceBreakdown {
                    device_id,
                    device_name,
                    device_serial,
                    unique_attendees: set.len() as i64,
                    total_raw_scans: raw_cnt,
                }
            })
            .collect();

        let total_raw_scans = all_raw.len() as i64;
        let unique_attendees = grouped.len() as i64;
        let duplicate_scans = (total_raw_scans - unique_attendees).max(0);

        let search_needle = query
            .search
            .as_deref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        let dev_filter = query
            .device_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut attendees: Vec<SessionAttendeeRecord> = grouped
            .into_values()
            .filter(|a| {
                if let Some(dev_id) = dev_filter {
                    if a.first_device_id != dev_id {
                        return false;
                    }
                }
                if let Some(ref q) = search_needle {
                    return a.person_pin.to_lowercase().contains(q)
                        || a.person_name.to_lowercase().contains(q)
                        || a.card_no.to_lowercase().contains(q)
                        || a.department_name.to_lowercase().contains(q)
                        || a.first_device_name.to_lowercase().contains(q);
                }
                true
            })
            .collect();

        if query.sort_by.as_deref() == Some("first") {
            attendees.sort_by(|a, b| a.first_scan_time.cmp(&b.first_scan_time));
        } else {
            // Default: newest scan on top so live check-ins appear immediately at row 1
            attendees.sort_by(|a, b| b.last_scan_time.cmp(&a.last_scan_time));
        }

        let mut raw_scans: Vec<ZkBioScanEvent> = all_raw
            .into_iter()
            .filter(|s| {
                if let Some(dev_id) = dev_filter {
                    if s.device_id != dev_id {
                        return false;
                    }
                }
                if let Some(ref q) = search_needle {
                    return s.person_pin.to_lowercase().contains(q)
                        || s.person_name.to_lowercase().contains(q)
                        || s.card_no.to_lowercase().contains(q)
                        || s.device_name.to_lowercase().contains(q);
                }
                true
            })
            .collect();
        raw_scans.reverse();

        Ok(SessionAttendanceReport {
            session,
            unique_attendees,
            total_raw_scans,
            duplicate_scans,
            device_breakdown,
            attendees,
            raw_scans,
        })
    }

    pub fn get_dashboard_stats(&self) -> AppResult<DashboardStats> {
        let conn = self.lock_conn()?;
        let total_devices: i64 =
            conn.query_row("SELECT COUNT(*) FROM zkbio_devices", [], |r| r.get(0))?;
        let online_devices: i64 = conn.query_row(
            "SELECT COUNT(*) FROM zkbio_devices WHERE status = '1'",
            [],
            |r| r.get(0),
        )?;
        let selected_devices: i64 = conn.query_row(
            "SELECT COUNT(*) FROM zkbio_devices WHERE is_selected = 1",
            [],
            |r| r.get(0),
        )?;
        let total_scans: i64 =
            conn.query_row("SELECT COUNT(*) FROM zkbio_scan_events", [], |r| r.get(0))?;

        let today_start = start_of_today_bangkok_utc();
        let today_scans: i64 = conn.query_row(
            "SELECT COUNT(*) FROM zkbio_scan_events WHERE event_time >= ?1",
            params![today_start],
            |r| r.get(0),
        )?;
        let realtime_scans: i64 = conn.query_row(
            "SELECT COUNT(*) FROM zkbio_scan_events WHERE source = 'realtime'",
            [],
            |r| r.get(0),
        )?;
        let history_scans: i64 = conn.query_row(
            "SELECT COUNT(*) FROM zkbio_scan_events WHERE source = 'history'",
            [],
            |r| r.get(0),
        )?;
        let total_sessions: i64 =
            conn.query_row("SELECT COUNT(*) FROM attendance_sessions", [], |r| r.get(0))?;
        let active_sessions: i64 = {
            let mut stmt = conn.prepare(
                "SELECT status, start_time, end_time FROM attendance_sessions WHERE status = 'active'",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            let mut count = 0i64;
            for row in rows {
                let (st, s, e) = row?;
                if effective_session_status(&st, &s, &e) == "active" {
                    count += 1;
                }
            }
            count
        };

        Ok(DashboardStats {
            total_devices,
            online_devices,
            selected_devices,
            total_scans,
            today_scans,
            realtime_scans,
            history_scans,
            total_sessions,
            active_sessions,
        })
    }
}

fn parse_utc(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// Computes the real-time effective status of a session based on stored status and clock window:
/// - "ended" if manually stopped OR current time is past `end_time`
/// - "upcoming" if `status == "active"` and current time is before `start_time`
/// - "active" (Live) only when `status == "active"` AND `start_time <= now <= end_time`
pub fn effective_session_status(stored_status: &str, start_time: &str, end_time: &str) -> &'static str {
    if stored_status == "ended" {
        return "ended";
    }
    let now = Utc::now();
    if let Some(end_dt) = parse_utc(end_time) {
        if now > end_dt {
            return "ended";
        }
    }
    if let Some(start_dt) = parse_utc(start_time) {
        if now < start_dt {
            return "upcoming";
        }
    }
    "active"
}

fn scan_identity_key(scan: &ZkBioScanEvent) -> String {
    let pin = scan.person_pin.trim();
    if !pin.is_empty() {
        return format!("pin:{}", pin.to_lowercase());
    }
    let card = scan.card_no.trim();
    if !card.is_empty() {
        return format!("card:{}", card.to_lowercase());
    }
    let name = scan.person_name.trim();
    if !name.is_empty() {
        return format!("name:{}", name.to_lowercase());
    }
    format!("scan:{}", scan.id)
}

fn normalize_utc_rfc3339_input(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("Thời gian không được để trống".into()));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.with_timezone(&Utc).to_rfc3339());
    }
    let converted = crate::collector::normalizer::normalize_time_to_utc_rfc3339(trimmed);
    DateTime::parse_from_rfc3339(&converted)
        .map(|dt| dt.with_timezone(&Utc).to_rfc3339())
        .map_err(|_| AppError::InvalidInput(format!("Định dạng thời gian không hợp lệ: {trimmed}")))
}

pub fn start_of_today_bangkok_utc() -> String {
    let tz = FixedOffset::east_opt(7 * 3600).unwrap();
    let now_vn = Utc::now().with_timezone(&tz);
    let midnight_vn = now_vn
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_local_timezone(tz)
        .unwrap();
    midnight_vn.with_timezone(&Utc).to_rfc3339()
}

pub fn default_lookback_utc(days: i64) -> String {
    (Utc::now() - Duration::days(days)).to_rfc3339()
}

fn build_scan_where(query: &ScanQuery) -> (String, Vec<String>) {
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<String> = Vec::new();

    if let Some(search) = query.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let like = format!("%{search}%");
        clauses.push(
            "(person_pin LIKE ? OR person_name LIKE ? OR card_no LIKE ? OR device_name LIKE ? OR device_serial LIKE ?)"
                .to_string(),
        );
        for _ in 0..5 {
            values.push(like.clone());
        }
    }
    if let Some(device_id) = query
        .device_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        clauses.push("device_id = ?".to_string());
        values.push(device_id.to_string());
    }
    if let Some(source) = query.source.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("source = ?".to_string());
        values.push(source.to_string());
    }
    if let Some(from) = query.from.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("event_time >= ?".to_string());
        values.push(from.to_string());
    }
    if let Some(to) = query.to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("event_time <= ?".to_string());
        values.push(to.to_string());
    }

    if clauses.is_empty() {
        (String::new(), values)
    } else {
        (format!("WHERE {}", clauses.join(" AND ")), values)
    }
}

fn map_scan_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ZkBioScanEvent> {
    let raw_str: String = r.get(19)?;
    let raw_data: Value =
        serde_json::from_str(&raw_str).unwrap_or_else(|_| Value::Object(Default::default()));
    Ok(ZkBioScanEvent {
        id: r.get(0)?,
        dedup_key: r.get(1)?,
        log_id: r.get(2)?,
        event_time: r.get(3)?,
        person_pin: r.get(4)?,
        person_name: r.get(5)?,
        card_no: r.get(6)?,
        department_code: r.get(7)?,
        department_name: r.get(8)?,
        area_name: r.get(9)?,
        device_id: r.get(10)?,
        device_name: r.get(11)?,
        device_serial: r.get(12)?,
        event_point_name: r.get(13)?,
        event_name: r.get(14)?,
        event_level: r.get(15)?,
        reader_name: r.get(16)?,
        verify_mode: r.get(17)?,
        source: r.get(18)?,
        photo_data_url: None,
        raw_data,
        received_at: r.get(20)?,
    })
}
