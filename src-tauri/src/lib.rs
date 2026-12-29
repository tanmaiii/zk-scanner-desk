pub mod collector;
pub mod commands;
pub mod crypto;
pub mod db;
pub mod error;
pub mod models;

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;

use crate::collector::{ZkBioCollector, ZKBIO_WINDOW_LABEL};
use crate::crypto::LocalCipher;
use crate::db::Database;

pub struct AppState {
    pub db: Arc<Database>,
    pub cipher: Arc<LocalCipher>,
    pub collector: Arc<ZkBioCollector>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("Không xác định được thư mục dữ liệu ứng dụng");
            let db_path = data_dir.join("zk_scanner_desk.db");
            let key_path = data_dir.join("secret.key");

            let db = Arc::new(Database::open(&db_path).expect("Không khởi tạo được SQLite DB"));
            let cipher = Arc::new(
                LocalCipher::load_or_create(&key_path).expect("Không khởi tạo được khóa mã hóa"),
            );
            let collector = Arc::new(ZkBioCollector::new(Arc::clone(&db), Arc::clone(&cipher)));
            collector.init(app.handle().clone());

            app.manage(AppState {
                db,
                cipher,
                collector,
            });

            // Native System Tray so background scan collection continues smoothly
            if let (Ok(show_item), Ok(zkbio_item), Ok(quit_item)) = (
                MenuItem::with_id(app, "tray_show", "Mở ZK Scanner Desk", true, None::<&str>),
                MenuItem::with_id(app, "tray_zkbio", "Mở cửa sổ ZKBio", true, None::<&str>),
                MenuItem::with_id(app, "tray_quit", "Thoát ứng dụng", true, None::<&str>),
            ) {
                if let Ok(menu) = Menu::with_items(app, &[&show_item, &zkbio_item, &quit_item]) {
                    let mut builder = TrayIconBuilder::with_id("zk-scanner-tray")
                        .tooltip("ZK Scanner Desk — Thu thập lượt quét ZKBio")
                        .menu(&menu)
                        .show_menu_on_left_click(false)
                        .on_menu_event(|app_handle, event| match event.id.as_ref() {
                            "tray_show" => {
                                if let Some(win) = app_handle.get_webview_window("main") {
                                    let _ = win.unminimize();
                                    let _ = win.show();
                                    let _ = win.set_focus();
                                }
                            }
                            "tray_zkbio" => {
                                if let Some(win) = app_handle.get_webview_window(ZKBIO_WINDOW_LABEL) {
                                    let _ = win.unminimize();
                                    let _ = win.show();
                                    let _ = win.set_focus();
                                }
                            }
                            "tray_quit" => {
                                app_handle.exit(0);
                            }
                            _ => {}
                        })
                        .on_tray_icon_event(|tray, event| {
                            if let TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            } = event
                            {
                                let app_handle = tray.app_handle();
                                if let Some(win) = app_handle.get_webview_window("main") {
                                    let _ = win.unminimize();
                                    let _ = win.show();
                                    let _ = win.set_focus();
                                }
                            }
                        });
                    if let Some(icon) = app.default_window_icon() {
                        builder = builder.icon(icon.clone());
                    }
                    let _ = builder.build(app);
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Closing the ZKBio collector window hides it so realtime capture keeps running.
                if window.label() == ZKBIO_WINDOW_LABEL {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
                if window.label() == "main" {
                    let minimize = window
                        .try_state::<AppState>()
                        .and_then(|st| st.db.get_settings().ok())
                        .map(|s| s.minimize_to_tray)
                        .unwrap_or(false);
                    if minimize {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::clear_credentials,
            commands::collector_status,
            commands::collector_connect,
            commands::collector_open_login,
            commands::collector_disconnect,
            commands::list_devices,
            commands::sync_devices,
            commands::set_device_selected,
            commands::set_all_devices_selected,
            commands::list_scans,
            commands::sync_history_now,
            commands::clear_scans,
            commands::clear_demo_scans,
            commands::clear_demo_devices,
            commands::get_dashboard_stats,
            commands::export_scans_csv,
            commands::list_sessions,
            commands::upsert_session,
            commands::set_session_status,
            commands::delete_session,
            commands::get_session_report,
            commands::sync_session_history,
            commands::export_session_csv,
            commands::seed_demo_devices,
            commands::simulate_demo_scan,
            commands::simulate_session_demo_scans,
        ])
        .run(tauri::generate_context!())
        .expect("Lỗi khi chạy ứng dụng ZK Scanner Desk");
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::collector::normalizer::{normalize_device_pages, normalize_scan_event};
    use crate::models::{SaveSettingsInput, ScanQuery};
    use serde_json::json;

    #[test]
    fn records_only_selected_devices_and_preserves_selection_across_resync() {
        let tmp_db = std::env::temp_dir().join(format!(
            "zk_scanner_desk_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp_db).expect("open temp db");
        let cipher = LocalCipher::ephemeral();

        // 1. Encrypt & retrieve ZKBio credentials
        db.save_settings(
            &SaveSettingsInput {
                zkbio_url: "http://172.255.0.90:8098/".into(),
                username: "admin".into(),
                password: Some("super-secret-pass".into()),
                auto_login: true,
                backfill_interval_secs: 180,
                minimize_to_tray: true,
            },
            &cipher,
        )
        .unwrap();
        let creds = db.get_stored_credentials(&cipher).unwrap().unwrap();
        assert_eq!(creds.zkbio_url, "http://172.255.0.90:8098");
        assert_eq!(creds.password, "super-secret-pass");

        // 2. Sync devices snapshot (new devices start unselected)
        let pages = json!([
            {
                "total_count": 2,
                "rows": [
                    { "id": "d1", "data": ["", "Máy Cổng 1", "SN-A1", "Khu A", "", "", "10.0.0.1", "4370", "1", "Face", "", "8.0"] },
                    { "id": "d2", "data": ["", "Máy Cổng 2", "SN-B2", "Khu B", "", "", "10.0.0.2", "4370", "1", "Face", "", "8.0"] }
                ]
            }
        ]);
        let norm_devs = normalize_device_pages(&pages).unwrap();
        let devs = db.replace_devices_snapshot(&norm_devs, false).unwrap();
        assert_eq!(devs.len(), 2);
        assert!(devs.iter().all(|d| !d.is_selected));

        // 3. Select only "Máy Cổng 1"
        let dev1 = devs.iter().find(|d| d.source_id == "d1").unwrap();
        db.set_device_selected(&dev1.id, true).unwrap();

        // 4. Re-sync snapshot: selection on d1 must be preserved!
        let devs_after_resync = db.replace_devices_snapshot(&norm_devs, false).unwrap();
        assert!(devs_after_resync.iter().find(|d| d.source_id == "d1").unwrap().is_selected);
        assert!(!devs_after_resync.iter().find(|d| d.source_id == "d2").unwrap().is_selected);

        // 5. Ingest scans from both devices -> only d1 is recorded, d2 is ignored
        let ev_selected = normalize_scan_event(
            &json!({
                "logId": "1001",
                "eventTime": "2026-12-28 08:00:00",
                "devAlias": "Máy Cổng 1 (SN-A1)",
                "pin": "5001",
                "personName": "Nguyễn A"
            }),
            "realtime",
        )
        .unwrap();
        let ev_unselected = normalize_scan_event(
            &json!({
                "logId": "1002",
                "eventTime": "2026-12-28 08:01:00",
                "devAlias": "Máy Cổng 2 (SN-B2)",
                "pin": "5002",
                "personName": "Trần B"
            }),
            "realtime",
        )
        .unwrap();

        let summary = db
            .ingest_scans_for_selected_devices(vec![ev_selected.clone(), ev_unselected])
            .unwrap();
        assert_eq!(summary.total_received, 2);
        assert_eq!(summary.matched_selected, 1);
        assert_eq!(summary.inserted, 1);
        assert_eq!(summary.ignored_unselected, 1);

        // 6. Re-ingesting the same scan deduplicates cleanly
        let dup_summary = db
            .ingest_scans_for_selected_devices(vec![ev_selected])
            .unwrap();
        assert_eq!(dup_summary.inserted, 0);
        assert_eq!(dup_summary.duplicates, 1);

        let list = db.list_scans(&ScanQuery::default()).unwrap();
        assert_eq!(list.total_items, 1);
        assert_eq!(list.data[0].device_serial, "SN-A1");

        let _ = std::fs::remove_file(&tmp_db);
    }

    #[test]
    fn event_session_filters_by_devices_time_window_and_deduplicates_attendees() {
        use crate::models::{SessionAttendanceQuery, UpsertSessionInput};

        let tmp_db = std::env::temp_dir().join(format!(
            "zk_scanner_session_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp_db).expect("open temp db");

        let pages = json!([
            {
                "total_count": 3,
                "rows": [
                    { "id": "d1", "data": ["", "Máy Hội trường 1", "SN-H1", "Hội trường", "", "", "10.0.0.1", "4370", "1", "Face", "", "8.0"] },
                    { "id": "d2", "data": ["", "Máy Hội trường 2", "SN-H2", "Hội trường", "", "", "10.0.0.2", "4370", "1", "Face", "", "8.0"] },
                    { "id": "d3", "data": ["", "Máy Cổng ngoài", "SN-OUT", "Cổng", "", "", "10.0.0.3", "4370", "1", "Face", "", "8.0"] }
                ]
            }
        ]);
        let norm_devs = normalize_device_pages(&pages).unwrap();
        let devs = db.replace_devices_snapshot(&norm_devs, false).unwrap();
        let h1 = devs.iter().find(|d| d.source_id == "d1").unwrap();
        let h2 = devs.iter().find(|d| d.source_id == "d2").unwrap();

        // Create an active event session on H1 + H2 spanning [now - 1h, now + 1h]
        let tz = chrono::FixedOffset::east_opt(7 * 3600).unwrap();
        let now_utc = chrono::Utc::now();
        let start_dt = now_utc - chrono::Duration::hours(1);
        let end_dt = now_utc + chrono::Duration::hours(1);
        let fmt_vn = |dt: chrono::DateTime<chrono::Utc>| {
            dt.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string()
        };

        let session = db
            .upsert_session(&UpsertSessionInput {
                id: None,
                name: "Hội nghị tổng kết 2026".into(),
                location: Some("Hội trường D5".into()),
                start_time: start_dt.to_rfc3339(),
                end_time: end_dt.to_rfc3339(),
                expected_count: Some(100),
                status: Some("active".into()),
                device_ids: vec![h1.id.clone(), h2.id.clone()],
            })
            .unwrap();
        assert_eq!(session.status, "active");

        // An expired session (end_time in the past) must automatically report status = "ended"
        let expired = db
            .upsert_session(&UpsertSessionInput {
                id: None,
                name: "Sự kiện đã hết giờ".into(),
                location: None,
                start_time: (now_utc - chrono::Duration::hours(4)).to_rfc3339(),
                end_time: (now_utc - chrono::Duration::hours(2)).to_rfc3339(),
                expected_count: None,
                status: Some("active".into()),
                device_ids: vec![h1.id.clone()],
            })
            .unwrap();
        assert_eq!(expired.status, "ended");

        // A future session (start_time in the future) must report status = "upcoming"
        let upcoming = db
            .upsert_session(&UpsertSessionInput {
                id: None,
                name: "Sự kiện sắp diễn ra".into(),
                location: None,
                start_time: (now_utc + chrono::Duration::hours(2)).to_rfc3339(),
                end_time: (now_utc + chrono::Duration::hours(4)).to_rfc3339(),
                expected_count: None,
                status: Some("active".into()),
                device_ids: vec![h1.id.clone()],
            })
            .unwrap();
        assert_eq!(upcoming.status, "upcoming");

        // Ingest 5 scans:
        // 1. PIN 101 on H1 at now-30m (valid, first scan)
        // 2. PIN 101 on H2 at now-25m (valid, DUPLICATE person -> scan_count = 2)
        // 3. PIN 102 on H2 at now-20m (valid, unique #2)
        // 4. PIN 103 on H1 at now+2h (OUTSIDE time window -> excluded from session report)
        // 5. PIN 104 on d3 (NOT in session devices -> ignored by ingest)
        let make_ev = |log_id: &str, time: &str, dev: &str, pin: &str, name: &str| {
            normalize_scan_event(
                &json!({
                    "logId": log_id,
                    "eventTime": time,
                    "devAlias": dev,
                    "pin": pin,
                    "personName": name,
                    "verifyModeName": "Face"
                }),
                "realtime",
            )
            .unwrap()
        };

        let t1 = fmt_vn(now_utc - chrono::Duration::minutes(30));
        let t2 = fmt_vn(now_utc - chrono::Duration::minutes(25));
        let t3 = fmt_vn(now_utc - chrono::Duration::minutes(20));
        let t_out = fmt_vn(now_utc + chrono::Duration::hours(2));
        let t5 = fmt_vn(now_utc - chrono::Duration::minutes(15));
        let t6 = fmt_vn(now_utc - chrono::Duration::minutes(14));

        let ingest = db
            .ingest_scans_for_selected_devices(vec![
                make_ev("1", &t1, "Máy Hội trường 1 (SN-H1)", "101", "Nguyễn A"),
                make_ev("2", &t2, "Máy Hội trường 2 (SN-H2)", "101", "Nguyễn A"),
                make_ev("3", &t3, "Máy Hội trường 2 (SN-H2)", "102", "Trần B"),
                make_ev("4", &t_out, "Máy Hội trường 1 (SN-H1)", "103", "Lê C"),
                make_ev("5", &t5, "Máy Cổng ngoài (SN-OUT)", "104", "Phạm D"),
                // Unregistered scan (empty pin/card) must be ignored completely
                normalize_scan_event(
                    &json!({
                        "logId": "6",
                        "eventTime": t6,
                        "devAlias": "Máy Hội trường 1 (SN-H1)",
                        "eventName": "Unregistered Personnel",
                        "pin": "",
                        "personName": ""
                    }),
                    "realtime",
                )
                .unwrap(),
                // Same scan as #1 arriving later via history backfill -> must dedup & enrich
                normalize_scan_event(
                    &json!({
                        "id": "history-other-id",
                        "eventTime": t1,
                        "devAlias": "Máy Hội trường 1 (SN-H1)",
                        "pin": "101",
                        "personName": "Nguyễn Văn A",
                        "deptName": "Khoa CNTT",
                        "verifyModeName": "Face"
                    }),
                    "history",
                )
                .unwrap(),
            ])
            .unwrap();
        // d3 + unregistered are ignored (2); history duplicate of #1 is deduped (1)
        assert_eq!(ingest.inserted, 4);
        assert_eq!(ingest.ignored_unselected, 2);
        assert_eq!(ingest.duplicates, 1);

        let report = db
            .get_session_attendance_report(&session.id, &SessionAttendanceQuery::default())
            .unwrap();
        // Inside [07:30, 11:30] on H1+H2: 3 raw scans -> 2 unique attendees, 1 duplicate!
        assert_eq!(report.total_raw_scans, 3);
        assert_eq!(report.unique_attendees, 2);
        assert_eq!(report.duplicate_scans, 1);
        assert_eq!(report.attendees.len(), 2);

        let pin101 = report
            .attendees
            .iter()
            .find(|a| a.person_pin == "101")
            .unwrap();
        assert_eq!(pin101.scan_count, 2);
        assert_eq!(pin101.person_name, "Nguyễn Văn A");
        assert_eq!(pin101.first_device_serial, "SN-H1");
        assert_eq!(pin101.last_device_name, "Máy Hội trường 2");

        let _ = std::fs::remove_file(&tmp_db);
    }
}
