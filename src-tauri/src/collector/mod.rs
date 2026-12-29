pub mod normalizer;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::crypto::LocalCipher;
use crate::db::{default_lookback_utc, start_of_today_bangkok_utc, Database};
use crate::error::{AppError, AppResult};
use crate::models::{CollectorStatus, IngestSummary, ZkBioDevice};
use crate::collector::normalizer::{
    normalize_device_pages, normalize_scan_event, unwrap_event_payload,
};

pub const ZKBIO_WINDOW_LABEL: &str = "zkbio";
pub const HISTORY_CHECKPOINT_KEY: &str = "attendance-history";
const MAX_BRIDGE_BODY_BYTES: usize = 32 * 1024 * 1024;
const INCREMENTAL_OVERLAP_SECS: i64 = 10 * 60;
const INITIAL_LOOKBACK_DAYS: i64 = 3;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeStatusPayload {
    state: String,
    message: String,
    #[serde(default)]
    show_window: bool,
    #[serde(default)]
    hide_window: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeRpcPayload {
    ok: bool,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    error: Option<String>,
}

pub struct ZkBioCollector {
    db: Arc<Database>,
    cipher: Arc<LocalCipher>,
    app_handle: Mutex<Option<AppHandle>>,
    status: Mutex<CollectorStatus>,
    bridge_port: Mutex<Option<u16>>,
    bridge_token: String,
    pending_rpcs: Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>,
    backfill_running: Mutex<bool>,
}

impl ZkBioCollector {
    pub fn new(db: Arc<Database>, cipher: Arc<LocalCipher>) -> Self {
        let mut token_bytes = [0u8; 24];
        rand::rngs::OsRng.fill_bytes(&mut token_bytes);
        let initial_url = db
            .get_settings()
            .map(|s| s.zkbio_url)
            .unwrap_or_else(|_| "http://172.255.0.90:8098".into());
        let checkpoint = db.get_sync_checkpoint(HISTORY_CHECKPOINT_KEY).ok().flatten();

        let mut status = CollectorStatus::default();
        status.zkbio_url = initial_url;
        status.checkpoint_at = checkpoint;

        Self {
            db,
            cipher,
            app_handle: Mutex::new(None),
            status: Mutex::new(status),
            bridge_port: Mutex::new(None),
            bridge_token: hex::encode(token_bytes),
            pending_rpcs: Mutex::new(HashMap::new()),
            backfill_running: Mutex::new(false),
        }
    }

    pub fn init(self: &Arc<Self>, app_handle: AppHandle) {
        if let Ok(mut guard) = self.app_handle.lock() {
            *guard = Some(app_handle);
        }
        let collector = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            if let Err(e) = Arc::clone(&collector).run_bridge_server().await {
                collector.set_status("error", &format!("Không khởi động được cầu nối cục bộ: {e}"));
            }
        });

        // Periodic heartbeat + backfill loop
        let bg = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            let mut ticks: i64 = 0;
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                ticks += 30;
                let st = bg.get_status();
                if st.state != "connected" {
                    continue;
                }
                // Heartbeat every 60 seconds
                if ticks % 60 == 0 {
                    if let Err(err) = bg.run_heartbeat().await {
                        let msg = err.to_string();
                        if msg.contains("hết hạn") || msg.contains("đăng nhập") {
                            bg.set_status("auth-required", "Phiên ZKBio đã hết hạn, cần đăng nhập lại");
                            bg.show_zkbio_window();
                        } else {
                            bg.set_status("error", &format!("Heartbeat ZKBio lỗi: {msg}"));
                        }
                        continue;
                    }
                }
                let interval = bg
                    .db
                    .get_settings()
                    .map(|s| s.backfill_interval_secs.max(30))
                    .unwrap_or(300);
                if ticks % interval < 30 {
                    let _ = bg.sync_history(false).await;
                }
            }
        });
    }

    pub fn get_status(&self) -> CollectorStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn set_status(&self, state: &str, message: &str) {
        let snapshot = {
            let Ok(mut guard) = self.status.lock() else {
                return;
            };
            guard.state = state.to_string();
            guard.message = message.to_string();
            guard.clone()
        };
        self.emit_status(&snapshot);
    }

    fn emit_status(&self, status: &CollectorStatus) {
        if let Ok(guard) = self.app_handle.lock() {
            if let Some(app) = guard.as_ref() {
                let _ = app.emit("zk:status-changed", status);
            }
        }
    }

    fn emit_stats_changed(&self) {
        if let Ok(guard) = self.app_handle.lock() {
            if let Some(app) = guard.as_ref() {
                let _ = app.emit("zk:stats-changed", ());
            }
        }
    }

    fn emit_recorded_scans(&self, summary: &IngestSummary) {
        if let Ok(guard) = self.app_handle.lock() {
            if let Some(app) = guard.as_ref() {
                if !summary.recorded_events.is_empty() {
                    let _ = app.emit("zk:scans-recorded", &summary.recorded_events);
                }
                let _ = app.emit("zk:stats-changed", ());
            }
        }
    }

    pub fn record_ingest_metrics(&self, summary: &IngestSummary, latest_event_time: Option<String>) {
        let snapshot = {
            let Ok(mut guard) = self.status.lock() else {
                return;
            };
            guard.recorded_session_count += summary.inserted as u64;
            guard.ignored_unselected_count += summary.ignored_unselected as u64;
            if let Some(ts) = latest_event_time {
                guard.last_event_at = Some(ts);
            }
            guard.clone()
        };
        self.emit_status(&snapshot);
        self.emit_recorded_scans(summary);
    }

    fn get_app_handle(&self) -> AppResult<AppHandle> {
        self.app_handle
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| AppError::Tauri("AppHandle chưa sẵn sàng".into()))
    }

    fn bridge_base_url(&self) -> AppResult<String> {
        let port = self
            .bridge_port
            .lock()
            .ok()
            .and_then(|g| *g)
            .ok_or_else(|| AppError::Collector("Cầu nối cục bộ chưa khởi động xong".into()))?;
        Ok(format!("http://127.0.0.1:{port}"))
    }

    pub fn show_zkbio_window(&self) {
        if let Ok(app) = self.get_app_handle() {
            if let Some(win) = app.get_webview_window(ZKBIO_WINDOW_LABEL) {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    }

    pub fn hide_zkbio_window(&self) {
        if let Ok(app) = self.get_app_handle() {
            if let Some(win) = app.get_webview_window(ZKBIO_WINDOW_LABEL) {
                let _ = win.hide();
            }
        }
    }

    pub async fn connect(self: &Arc<Self>, show_window: bool) -> AppResult<CollectorStatus> {
        let app = self.get_app_handle()?;
        let settings = self.db.get_settings()?;
        let creds = self.db.get_stored_credentials(&self.cipher)?;
        let bridge_url = self.bridge_base_url()?;

        let dashboard_url = format!("{}/dashboard.do?dashboard", settings.zkbio_url.trim_end_matches('/'));
        let parsed_url = tauri::Url::parse(&dashboard_url)
            .map_err(|e| AppError::InvalidInput(format!("URL ZKBio không hợp lệ: {e}")))?;

        {
            if let Ok(mut guard) = self.status.lock() {
                guard.zkbio_url = settings.zkbio_url.clone();
            }
        }
        self.set_status("connecting", "Đang kết nối tới ZKBio CVAccess...");

        // Destroy any existing ZKBio window so the fresh initialization_script
        // carries the latest credentials and bridge token.
        if let Some(existing) = app.get_webview_window(ZKBIO_WINDOW_LABEL) {
            let _ = existing.destroy();
            tokio::time::sleep(Duration::from_millis(150)).await;
        }

        let (auto_login, username, password) = match creds {
            Some(c) if c.auto_login => (true, c.username, c.password),
            _ => (false, String::new(), String::new()),
        };

        let init_script = build_zkbio_init_script(
            &bridge_url,
            &self.bridge_token,
            auto_login,
            &username,
            &password,
        );

        let win = WebviewWindowBuilder::new(&app, ZKBIO_WINDOW_LABEL, WebviewUrl::External(parsed_url))
            .title("ZKBio CVAccess — Đăng nhập & Thu thập")
            .inner_size(1140.0, 760.0)
            .visible(show_window)
            .initialization_script(&init_script)
            .build()
            .map_err(|e| AppError::Tauri(format!("Không mở được cửa sổ ZKBio: {e}")))?;

        if show_window {
            let _ = win.set_focus();
        }

        Ok(self.get_status())
    }

    pub async fn open_login_window(self: &Arc<Self>) -> AppResult<CollectorStatus> {
        let app = self.get_app_handle()?;
        if let Some(win) = app.get_webview_window(ZKBIO_WINDOW_LABEL) {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
            return Ok(self.get_status());
        }
        self.connect(true).await
    }

    pub fn disconnect(&self) -> AppResult<CollectorStatus> {
        if let Ok(app) = self.get_app_handle() {
            if let Some(win) = app.get_webview_window(ZKBIO_WINDOW_LABEL) {
                let _ = win.destroy();
            }
        }
        self.set_status("offline", "Đã ngắt kết nối ZKBio");
        Ok(self.get_status())
    }

    async fn call_webview_rpc(&self, js_fn_call: &str, timeout_secs: u64) -> AppResult<Value> {
        let app = self.get_app_handle()?;
        let win = app
            .get_webview_window(ZKBIO_WINDOW_LABEL)
            .ok_or_else(|| AppError::Collector("Chưa kết nối ZKBio. Hãy bấm Kết nối trước.".into()))?;

        let req_id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        {
            let mut guard = self
                .pending_rpcs
                .lock()
                .map_err(|_| AppError::Collector("Khóa RPC bị lỗi".into()))?;
            guard.insert(req_id.clone(), tx);
        }

        let script = js_fn_call.replace("__REQ_ID__", &serde_json::to_string(&req_id)?);
        if let Err(e) = win.eval(&script) {
            if let Ok(mut guard) = self.pending_rpcs.lock() {
                guard.remove(&req_id);
            }
            return Err(AppError::Collector(format!("Không gọi được lệnh trên ZKBio: {e}")));
        }

        match tokio::time::timeout(Duration::from_secs(timeout_secs), rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(err_msg))) => Err(AppError::Collector(err_msg)),
            Ok(Err(_)) => Err(AppError::Collector("Yêu cầu ZKBio đã bị hủy".into())),
            Err(_) => {
                if let Ok(mut guard) = self.pending_rpcs.lock() {
                    guard.remove(&req_id);
                }
                Err(AppError::Collector(format!(
                    "Quá thời gian phản hồi từ ZKBio ({timeout_secs}s)"
                )))
            }
        }
    }

    pub async fn sync_devices(&self) -> AppResult<Vec<ZkBioDevice>> {
        let raw_pages = self
            .call_webview_rpc("window.__zkDeskRpc && window.__zkDeskRpc.fetchDevices(__REQ_ID__);", 60)
            .await?;
        let normalized = normalize_device_pages(&raw_pages)?;
        let devices = self.db.replace_devices_snapshot(&normalized, false)?;

        let snapshot = {
            let Ok(mut guard) = self.status.lock() else {
                return Ok(devices);
            };
            guard.last_device_sync_at = Some(Utc::now().to_rfc3339());
            guard.clone()
        };
        self.emit_status(&snapshot);
        self.emit_stats_changed();
        Ok(devices)
    }

    pub async fn run_heartbeat(&self) -> AppResult<()> {
        let _ = self
            .call_webview_rpc("window.__zkDeskRpc && window.__zkDeskRpc.heartbeat(__REQ_ID__);", 20)
            .await?;
        Ok(())
    }

    pub async fn sync_history(&self, full_today: bool) -> AppResult<IngestSummary> {
        {
            let mut running = self
                .backfill_running
                .lock()
                .map_err(|_| AppError::Collector("Khóa đồng bộ bị lỗi".into()))?;
            if *running {
                return Err(AppError::Collector("Đang có một lượt đồng bộ lịch sử đang chạy".into()));
            }
            *running = true;
        }

        let prev_state = self.get_status().state;
        self.set_status("syncing", "Đang đồng bộ lịch sử lượt quét ZKBio...");

        let result = self.run_history_sync_inner(full_today).await;

        if let Ok(mut running) = self.backfill_running.lock() {
            *running = false;
        }

        match result {
            Ok(summary) => {
                let now = Utc::now().to_rfc3339();
                let snapshot = {
                    let Ok(mut guard) = self.status.lock() else {
                        return Ok(summary);
                    };
                    guard.state = if prev_state == "offline" {
                        "offline".into()
                    } else {
                        "connected".into()
                    };
                    guard.message = format!(
                        "Đã đồng bộ {} mới / {} lượt quét (bỏ qua {} máy chưa chọn)",
                        summary.inserted, summary.total_received, summary.ignored_unselected
                    );
                    guard.last_backfill_at = Some(now);
                    guard.checkpoint_at = self
                        .db
                        .get_sync_checkpoint(HISTORY_CHECKPOINT_KEY)
                        .ok()
                        .flatten();
                    guard.recorded_session_count += summary.inserted as u64;
                    guard.ignored_unselected_count += summary.ignored_unselected as u64;
                    guard.clone()
                };
                self.emit_status(&snapshot);
                self.emit_recorded_scans(&summary);
                Ok(summary)
            }
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("hết hạn") || msg.contains("đăng nhập") {
                    self.set_status("auth-required", &msg);
                    self.show_zkbio_window();
                } else {
                    self.set_status("error", &format!("Đồng bộ lịch sử thất bại: {msg}"));
                }
                Err(err)
            }
        }
    }

    async fn run_history_sync_inner(&self, full_today: bool) -> AppResult<IngestSummary> {
        let sync_started_at = Utc::now().to_rfc3339();
        let checkpoint = self.db.get_sync_checkpoint(HISTORY_CHECKPOINT_KEY)?;
        let today_start = start_of_today_bangkok_utc();

        let durable_boundary = checkpoint.unwrap_or_else(|| default_lookback_utc(INITIAL_LOOKBACK_DAYS));
        let boundary_dt = DateTime::parse_from_rfc3339(&durable_boundary)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now() - chrono::Duration::days(INITIAL_LOOKBACK_DAYS));
        let overlap_dt = boundary_dt - chrono::Duration::seconds(INCREMENTAL_OVERLAP_SECS);
        let today_dt = DateTime::parse_from_rfc3339(&today_start)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(overlap_dt);

        let since_dt = if full_today {
            overlap_dt.min(today_dt)
        } else {
            overlap_dt
        };
        let since_iso = since_dt.to_rfc3339();

        let js_call = format!(
            "window.__zkDeskRpc && window.__zkDeskRpc.fetchTransactions(__REQ_ID__, {});",
            serde_json::to_string(&since_iso)?
        );
        let raw_events_val = self.call_webview_rpc(&js_call, 120).await?;
        let raw_items = raw_events_val
            .as_array()
            .ok_or_else(|| AppError::Collector("Phản hồi lịch sử giao dịch không hợp lệ".into()))?;

        let mut normalized = Vec::with_capacity(raw_items.len());
        for item in raw_items {
            if let Ok(ev) = normalize_scan_event(item, "history") {
                if ev.event_time >= since_iso {
                    normalized.push(ev);
                }
            }
        }

        let summary = self.db.ingest_scans_for_selected_devices(normalized)?;
        self.db
            .update_sync_checkpoint(HISTORY_CHECKPOINT_KEY, &sync_started_at)?;
        Ok(summary)
    }

    /// Backfills ZKBio history specifically for an event session's time window and devices.
    pub async fn sync_session_history(&self, session_id: &str) -> AppResult<IngestSummary> {
        let session = self.db.get_session(session_id)?;
        let js_call = format!(
            "window.__zkDeskRpc && window.__zkDeskRpc.fetchTransactions(__REQ_ID__, {});",
            serde_json::to_string(&session.start_time)?
        );
        let raw_events_val = self.call_webview_rpc(&js_call, 120).await?;
        let raw_items = raw_events_val
            .as_array()
            .ok_or_else(|| AppError::Collector("Phản hồi lịch sử giao dịch không hợp lệ".into()))?;

        let mut normalized = Vec::with_capacity(raw_items.len());
        for item in raw_items {
            if let Ok(ev) = normalize_scan_event(item, "history") {
                if ev.event_time >= session.start_time && ev.event_time <= session.end_time {
                    normalized.push(ev);
                }
            }
        }

        let extra_devices: std::collections::HashSet<String> =
            session.device_ids.iter().cloned().collect();
        let latest_time = normalized.last().map(|e| e.event_time.clone());
        let summary = self
            .db
            .ingest_scans_with_extra_devices(normalized, Some(&extra_devices))?;
        self.record_ingest_metrics(&summary, latest_time);
        Ok(summary)
    }

    async fn run_bridge_server(self: Arc<Self>) -> AppResult<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        if let Ok(mut guard) = self.bridge_port.lock() {
            *guard = Some(port);
        }

        loop {
            let (stream, _) = listener.accept().await?;
            let collector = Arc::clone(&self);
            tokio::spawn(async move {
                let _ = collector.handle_bridge_connection(stream).await;
            });
        }
    }

    async fn handle_bridge_connection(self: Arc<Self>, mut stream: TcpStream) -> AppResult<()> {
        let Some((method, path, headers, body)) = read_http_request(&mut stream).await? else {
            return Ok(());
        };

        let origin = headers
            .get("origin")
            .cloned()
            .unwrap_or_else(|| "*".to_string());

        if method == "OPTIONS" {
            write_http_response(&mut stream, 204, &origin, "").await?;
            return Ok(());
        }

        let token = headers
            .get("x-bridge-token")
            .map(String::as_str)
            .unwrap_or("");
        if token != self.bridge_token {
            write_http_response(&mut stream, 403, &origin, r#"{"error":"forbidden"}"#).await?;
            return Ok(());
        }

        if method == "POST" && path == "/status" {
            if let Ok(payload) = serde_json::from_slice::<BridgeStatusPayload>(&body) {
                let was_connected = self.get_status().state == "connected";
                self.set_status(&payload.state, &payload.message);
                if payload.show_window {
                    self.show_zkbio_window();
                } else if payload.hide_window {
                    self.hide_zkbio_window();
                }
                if payload.state == "connected" && !was_connected {
                    let bg = Arc::clone(&self);
                    tokio::spawn(async move {
                        let _ = bg.sync_history(false).await;
                    });
                }
            }
            write_http_response(&mut stream, 200, &origin, r#"{"ok":true}"#).await?;
            return Ok(());
        }

        if method == "POST" && path == "/realtime" {
            if let Ok(payload) = serde_json::from_slice::<Value>(&body) {
                let items = unwrap_event_payload(&payload);
                let mut normalized = Vec::with_capacity(items.len());
                for item in &items {
                    if let Ok(ev) = normalize_scan_event(item, "realtime") {
                        normalized.push(ev);
                    }
                }
                let latest_time = normalized.last().map(|e| e.event_time.clone());
                if let Ok(summary) = self.db.ingest_scans_for_selected_devices(normalized) {
                    self.record_ingest_metrics(&summary, latest_time);
                }
            }
            write_http_response(&mut stream, 200, &origin, r#"{"ok":true}"#).await?;
            return Ok(());
        }

        if method == "POST" && path.starts_with("/rpc/") {
            let req_id = path.trim_start_matches("/rpc/");
            let parsed = serde_json::from_slice::<BridgeRpcPayload>(&body);
            let tx = self
                .pending_rpcs
                .lock()
                .ok()
                .and_then(|mut map| map.remove(req_id));
            if let Some(sender) = tx {
                match parsed {
                    Ok(rpc) if rpc.ok => {
                        let _ = sender.send(Ok(rpc.data));
                    }
                    Ok(rpc) => {
                        let _ = sender.send(Err(
                            rpc.error.unwrap_or_else(|| "Lỗi không xác định từ ZKBio".into())
                        ));
                    }
                    Err(e) => {
                        let _ = sender.send(Err(format!("Phản hồi RPC không hợp lệ: {e}")));
                    }
                }
            }
            write_http_response(&mut stream, 200, &origin, r#"{"ok":true}"#).await?;
            return Ok(());
        }

        write_http_response(&mut stream, 404, &origin, r#"{"error":"not_found"}"#).await?;
        Ok(())
    }
}

async fn read_http_request(
    stream: &mut TcpStream,
) -> AppResult<Option<(String, String, HashMap<String, String>, Vec<u8>)>> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 8192];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err(AppError::Collector("HTTP header quá lớn".into()));
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = header_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts
        .next()
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if content_length > MAX_BRIDGE_BODY_BYTES {
        return Err(AppError::Collector("Payload vượt giới hạn 32MB".into()));
    }

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let to_read = remaining.min(chunk.len());
        let n = stream.read(&mut chunk[..to_read]).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    Ok(Some((method, path, headers, body)))
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    origin: &str,
    body: &str,
) -> AppResult<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Access-Control-Allow-Origin: {origin}\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, X-Bridge-Token\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

/// Builds the JS injected into the ZKBio CVAccess WebviewWindow.
/// Handles auto-login (with captcha detection), realtime `accRTMonitor/getEventData`
/// socket subscription, and RPC helpers for `/accDevice.do` & `/accTransaction.do`.
fn build_zkbio_init_script(
    bridge_url: &str,
    bridge_token: &str,
    auto_login: bool,
    username: &str,
    password: &str,
) -> String {
    let bridge_url_js = serde_json::to_string(bridge_url).unwrap_or_else(|_| "\"\"".into());
    let token_js = serde_json::to_string(bridge_token).unwrap_or_else(|_| "\"\"".into());
    let auto_login_js = if auto_login { "true" } else { "false" };
    let user_js = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".into());
    let pass_js = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into());

    format!(
        r#"(function() {{
  if (window.__zkDeskInstalled) return;
  window.__zkDeskInstalled = true;

  const BRIDGE_URL = {bridge_url_js};
  const BRIDGE_TOKEN = {token_js};
  const AUTO_LOGIN = {auto_login_js};
  const CRED_USER = {user_js};
  const CRED_PASS = {pass_js};

  async function postBridge(path, payload) {{
    try {{
      await fetch(BRIDGE_URL + path, {{
        method: 'POST',
        headers: {{
          'Content-Type': 'application/json',
          'X-Bridge-Token': BRIDGE_TOKEN,
        }},
        body: JSON.stringify(payload),
      }});
    }} catch (_) {{}}
  }}

  function postStatus(state, message, extra) {{
    return postBridge('/status', Object.assign({{ state, message }}, extra || {{}}));
  }}

  async function postFormJson(endpoint, params, timeoutMs) {{
    const body = new URLSearchParams(params);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs || 25000);
    try {{
      const res = await fetch(endpoint, {{
        method: 'POST',
        credentials: 'include',
        headers: {{
          'Content-Type': 'application/x-www-form-urlencoded',
          'X-Requested-With': 'XMLHttpRequest',
        }},
        body: body.toString(),
        signal: controller.signal,
      }});
      if (!res.ok) throw new Error(endpoint + ' HTTP ' + res.status);
      const raw = await res.text();
      try {{
        return JSON.parse(raw);
      }} catch (_) {{
        if (/<html|login\.do|username|password/i.test(raw)) {{
          throw new Error('Phiên ZKBio đã hết hạn, cần đăng nhập lại');
        }}
        throw new Error(endpoint + ' không trả JSON hợp lệ');
      }}
    }} finally {{
      clearTimeout(timer);
    }}
  }}

  function extractRowTimeMs(item) {{
    if (!item || typeof item !== 'object') return NaN;
    const row = Array.isArray(item.data) ? item.data : null;
    const candidate = (row && typeof row[1] === 'string' && /\d{{4}}-\d{{2}}-\d{{2}}[ T]\d{{2}}:\d{{2}}:\d{{2}}/.test(row[1]))
      ? row[1]
      : (item.eventTime || (row && row[0]));
    if (typeof candidate !== 'string') return NaN;
    const iso = candidate.includes('T') ? candidate : candidate.replace(' ', 'T');
    const withTz = /(?:Z|[+-]\d{{2}}:?\d{{2}})$/.test(iso) ? iso : iso + '+07:00';
    return new Date(withTz).getTime();
  }}

  window.__zkDeskRpc = {{
    async fetchDevices(reqId) {{
      try {{
        const pages = [];
        let posStart = 0;
        const count = 200;
        for (let page = 0; page < 100; page++) {{
          const data = await postFormJson('/accDevice.do', {{
            list: '',
            pageSize: String(count),
            limitCount: '',
            pageList: 'false',
            connector: 'true',
            dhx_no_header: '1',
            posStart: String(posStart),
            count: String(count),
          }}, 25000);
          pages.push(data);
          const rows = Array.isArray(data.rows) ? data.rows : [];
          posStart += rows.length;
          const total = Number(data.total_count ?? data.total ?? 0);
          if (!rows.length || (total > 0 && posStart >= total) || rows.length < count) break;
        }}
        await postBridge('/rpc/' + reqId, {{ ok: true, data: pages }});
      }} catch (err) {{
        await postBridge('/rpc/' + reqId, {{ ok: false, error: err && err.message ? err.message : String(err) }});
      }}
    }},

    async fetchTransactions(reqId, sinceIso) {{
      try {{
        const count = 200;
        const boundary = new Date(sinceIso).getTime();
        const fetchPage = (posStart) => postFormJson('/accTransaction.do', {{
          list: '',
          pageSize: String(count),
          limitCount: '',
          pageList: 'false',
          connector: 'true',
          dhx_no_header: '1',
          posStart: String(posStart),
          count: String(count),
        }}, 25000);

        const first = await fetchPage(0);
        const firstRows = Array.isArray(first.rows) ? first.rows : [];
        if (!firstRows.length) {{
          await postBridge('/rpc/' + reqId, {{ ok: true, data: [] }});
          return;
        }}

        const total = Number(first.total_count ?? first.total ?? firstRows.length);
        const firstTimes = firstRows.map(extractRowTimeMs).filter(Number.isFinite);
        const oldestFirst = firstTimes.length > 1 && firstTimes[0] < firstTimes[firstTimes.length - 1];
        const collected = [];

        const collectPage = (page) => {{
          const rows = Array.isArray(page.rows) ? page.rows : [];
          const times = [];
          for (const row of rows) {{
            const t = extractRowTimeMs(row);
            if (Number.isFinite(t)) times.push(t);
            if (!Number.isFinite(boundary) || !Number.isFinite(t) || t >= boundary) {{
              collected.push(row);
            }}
          }}
          return {{ rowCount: rows.length, minTime: times.length ? Math.min(...times) : Infinity }};
        }};

        if (oldestFirst && total > firstRows.length) {{
          let posStart = Math.max(0, total - count);
          for (let i = 0; i < 300; i++) {{
            const page = posStart === 0 ? first : await fetchPage(posStart);
            const info = collectPage(page);
            if (!info.rowCount || info.minTime < boundary || posStart === 0) break;
            posStart = Math.max(0, posStart - count);
          }}
        }} else {{
          let page = first;
          let posStart = 0;
          for (let i = 0; i < 300; i++) {{
            const info = collectPage(page);
            if (!info.rowCount || info.minTime < boundary) break;
            posStart += info.rowCount;
            if (posStart >= total || info.rowCount < count) break;
            page = await fetchPage(posStart);
          }}
        }}

        await postBridge('/rpc/' + reqId, {{ ok: true, data: collected }});
      }} catch (err) {{
        await postBridge('/rpc/' + reqId, {{ ok: false, error: err && err.message ? err.message : String(err) }});
      }}
    }},

    async heartbeat(reqId) {{
      try {{
        await postFormJson('/accTransaction.do', {{
          list: '',
          pageSize: '1',
          limitCount: '',
          pageList: 'false',
          connector: 'true',
          dhx_no_header: '1',
          posStart: '0',
          count: '1',
        }}, 15000);
        await postBridge('/rpc/' + reqId, {{ ok: true, data: true }});
      }} catch (err) {{
        await postBridge('/rpc/' + reqId, {{ ok: false, error: err && err.message ? err.message : String(err) }});
      }}
    }},
  }};

  async function installRealtimeSocket() {{
    await postStatus('connecting', 'Đang đăng ký luồng realtime ZKBio...', {{ hideWindow: true }});
    for (let attempt = 0; attempt < 120; attempt++) {{
      if (window.Web && typeof window.Web.getSocket === 'function') {{
        try {{
          if (window.__zkDesktopClient && window.Web.closeClient) {{
            window.Web.closeClient('zkDesktopClient');
          }}
        }} catch (_) {{}}
        const clientId = 'zkdesk-' + Date.now() + '-' + Math.random().toString(16).slice(2);
        window.__zkDesktopClient = window.Web.getSocket({{
          id: 'zkDesktopClient',
          url: 'accRTMonitor/getEventData',
          param: JSON.stringify({{ clientId }}),
          onMessage: function(response) {{
            try {{
              const parsed = JSON.parse(response.body);
              void postBridge('/realtime', parsed);
            }} catch (_) {{}}
          }},
        }});
        await postStatus('connected', 'Đã kết nối ZKBio, đang lắng nghe luồng quét realtime', {{ hideWindow: true }});
        return;
      }}
      await new Promise((r) => setTimeout(r, 250));
    }}
    await postStatus('connected', 'Đã đăng nhập ZKBio (chế độ đồng bộ lịch sử, không thấy socket realtime)', {{ hideWindow: true }});
  }}

  async function onPageReady() {{
    const href = location.href || '';
    const isLogin = /(?:^|\/)login\.do|portalSystemLogin|\/login(?:\/|$)/i.test(href)
      || Boolean(document.querySelector('#username, input[name=username]'));

    if (isLogin) {{
      const attemptedKey = '__zkDeskAutoLoginTried';
      const alreadyTried = sessionStorage.getItem(attemptedKey) === '1';
      const captcha = document.querySelector('#inputVerCode');
      const hasCaptcha = captcha && getComputedStyle(captcha).display !== 'none';

      if (hasCaptcha) {{
        await postStatus('auth-required', 'ZKBio yêu cầu nhập mã Captcha trên cửa sổ đăng nhập', {{ showWindow: true }});
        return;
      }}

      if (!AUTO_LOGIN || !CRED_USER || !CRED_PASS) {{
        await postStatus('auth-required', 'Vui lòng đăng nhập ZKBio (hoặc cấu hình tài khoản tự động)', {{ showWindow: true }});
        return;
      }}

      if (alreadyTried) {{
        sessionStorage.removeItem(attemptedKey);
        await postStatus('auth-required', 'Tự động đăng nhập thất bại — hãy kiểm tra tài khoản trong cửa sổ ZKBio', {{ showWindow: true }});
        return;
      }}

      const u = document.querySelector('#username') || document.querySelector('input[name=username]');
      const p = document.querySelector('#password') || document.querySelector('input[name=password]');
      const btn = document.querySelector('#test') || document.querySelector('button[type=submit], input[type=submit]');

      if (u && p && btn) {{
        sessionStorage.setItem(attemptedKey, '1');
        u.value = CRED_USER;
        p.value = CRED_PASS;
        u.dispatchEvent(new Event('input', {{ bubbles: true }}));
        p.dispatchEvent(new Event('input', {{ bubbles: true }}));
        await postStatus('connecting', 'Đang tự động đăng nhập vào ZKBio...');
        btn.click();
      }} else {{
        await postStatus('auth-required', 'Không tìm thấy biểu mẫu đăng nhập ZKBio', {{ showWindow: true }});
      }}
      return;
    }}

    sessionStorage.removeItem('__zkDeskAutoLoginTried');
    await installRealtimeSocket();
  }}

  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', () => void onPageReady());
  }} else {{
    void onPageReady();
  }}
}})();"#
    )
}
