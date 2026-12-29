# ZK Scanner Desk

Ứng dụng desktop (Tauri v2 + Rust + React 19 + SQLite) giả lập đăng nhập vào **ZKBio CVAccess** để đồng bộ danh sách thiết bị quét và thu thập **luồng quét (Realtime + Đồng bộ lịch sử)** chỉ cho các thiết bị đã được chọn.

## Tính năng chính

- **Giả lập đăng nhập ZKBio CVAccess**: mở WebView riêng cô lập (hỗ trợ tự động điền tài khoản, tự hiển thị cửa sổ nếu gặp Captcha hoặc hết phiên), mật khẩu mã hóa **AES-256-GCM** cục bộ.
- **Quản lý & Chọn thiết bị quét**: đồng bộ snapshot từ `/accDevice.do`, giữ nguyên trạng thái đã chọn (`isSelected`) mỗi lần đồng bộ lại, lọc theo trạng thái Online/Offline/Đã chọn.
- **Thu thập luồng quét theo thiết bị đã chọn**:
  - Nhận **Realtime** qua socket `accRTMonitor/getEventData`.
  - **Đồng bộ bù lịch sử (Backfill)** định kỳ từ `/accTransaction.do` dựa trên checkpoint bền vững trong SQLite (`sync_states`).
  - Đối chiếu thiết bị 4 tầng (serial trong ngoặc, serial trong `rawData`, tên máy, tên trong `rawData`) và **chỉ lưu lượt quét của máy đang chọn**, tự động khử trùng lặp bằng `dedup_key`.
- **Xuất CSV (UTF-8 BOM)** mở trực tiếp trên Excel, **System Tray** chạy nền, và chế độ **Tạo máy mẫu / Quét thử (Demo)** để kiểm thử bộ lọc ngay cả khi chưa kết nối mạng LAN ZKBio.

## Cách chạy

```powershell
# 1. Cài dependencies frontend
npm install

# 2. Chạy chế độ dev (Vite + Tauri desktop)
npm run tauri:dev

# 3. Chạy kiểm thử Rust (normalizer, device matcher, SQLite, lọc theo máy đã chọn)
cd src-tauri
cargo test

# 4. Build bản phát hành
cd ..
npm run tauri:build
```
