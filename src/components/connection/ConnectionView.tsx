import React, { useEffect, useState } from "react";
import {
  ExternalLink,
  KeyRound,
  PlugZap,
  PowerOff,
  Save,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { api } from "../../lib/api";
import { extractErrorMessage, formatVnDateTime } from "../../lib/format";
import { useAppStore } from "../../stores/appStore";

export const ConnectionView: React.FC = () => {
  const {
    settings,
    status,
    bootstrap,
    connectZkbio,
    openZkbioLogin,
    disconnectZkbio,
    pushToast,
  } = useAppStore();

  const [zkbioUrl, setZkbioUrl] = useState(settings.zkbioUrl);
  const [username, setUsername] = useState(settings.username);
  const [password, setPassword] = useState("");
  const [autoLogin, setAutoLogin] = useState(settings.autoLogin);
  const [backfillIntervalSecs, setBackfillIntervalSecs] = useState(
    settings.backfillIntervalSecs,
  );
  const [minimizeToTray, setMinimizeToTray] = useState(settings.minimizeToTray);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setZkbioUrl(settings.zkbioUrl);
    setUsername(settings.username);
    setAutoLogin(settings.autoLogin);
    setBackfillIntervalSecs(settings.backfillIntervalSecs);
    setMinimizeToTray(settings.minimizeToTray);
  }, [settings]);

  const onSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await api.saveSettings({
        zkbioUrl,
        username,
        password: password.trim() ? password : null,
        autoLogin,
        backfillIntervalSecs: Number(backfillIntervalSecs) || 300,
        minimizeToTray,
      });
      setPassword("");
      await bootstrap();
      pushToast("success", "Đã lưu cấu hình kết nối ZKBio (mật khẩu được mã hóa AES-256-GCM)");
    } catch (err) {
      pushToast("error", extractErrorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  const onClearCreds = async () => {
    try {
      await api.clearCredentials();
      setUsername("");
      setPassword("");
      setAutoLogin(false);
      await bootstrap();
      pushToast("info", "Đã xóa tài khoản đăng nhập đã lưu");
    } catch (err) {
      pushToast("error", extractErrorMessage(err));
    }
  };

  return (
    <div className="h-full overflow-auto p-5">
      <div className="mx-auto max-w-3xl space-y-5">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            Kết nối &amp; Giả lập đăng nhập ZKBio CVAccess
          </h1>
          <p className="mt-0.5 text-xs text-muted">
            Ứng dụng mở WebView riêng cô lập để đăng nhập vào trang web ZKBio, tự lắng nghe socket
            realtime (<code className="font-mono">accRTMonitor/getEventData</code>) và đồng bộ danh
            sách máy (<code className="font-mono">accDevice.do</code>) + lịch sử (
            <code className="font-mono">accTransaction.do</code>).
          </p>
        </div>

        {/* Session Control Card */}
        <section className="rounded-xl border border-border bg-surface p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="text-sm font-semibold text-foreground">Trạng thái phiên hiện tại</h2>
              <p className="mt-1 text-xs text-muted">{status.message}</p>
            </div>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={() => void connectZkbio(false)}
                className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover"
              >
                <PlugZap className="size-3.5" />
                Kết nối nền
              </button>
              <button
                type="button"
                onClick={() => void openZkbioLogin()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
              >
                <ExternalLink className="size-3.5" />
                Mở cửa sổ đăng nhập
              </button>
              <button
                type="button"
                onClick={() => void disconnectZkbio()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-background px-3 py-1.5 text-xs font-medium text-danger transition hover:bg-danger-bg"
              >
                <PowerOff className="size-3.5" />
                Ngắt kết nối
              </button>
            </div>
          </div>

          <div className="mt-3 grid grid-cols-1 gap-2 border-t border-border pt-3 text-xs text-muted sm:grid-cols-3">
            <div>
              <span className="block text-[11px]">Lượt quét gần nhất</span>
              <span className="font-mono text-foreground">
                {formatVnDateTime(status.lastEventAt)}
              </span>
            </div>
            <div>
              <span className="block text-[11px]">Đồng bộ máy gần nhất</span>
              <span className="font-mono text-foreground">
                {formatVnDateTime(status.lastDeviceSyncAt)}
              </span>
            </div>
            <div>
              <span className="block text-[11px]">Checkpoint lịch sử</span>
              <span className="font-mono text-foreground">
                {formatVnDateTime(status.checkpointAt)}
              </span>
            </div>
          </div>
        </section>

        {/* Settings Form */}
        <form
          onSubmit={(e) => void onSave(e)}
          className="space-y-4 rounded-xl border border-border bg-surface p-5"
        >
          <div className="flex items-center justify-between">
            <h2 className="flex items-center gap-2 text-sm font-semibold text-foreground">
              <KeyRound className="size-4 text-primary" />
              Cấu hình trang web &amp; tự động đăng nhập
            </h2>
            {settings.hasPassword && (
              <span className="inline-flex items-center gap-1 rounded-full bg-success-bg px-2.5 py-0.5 text-[11px] font-medium text-success">
                <ShieldCheck className="size-3" />
                Đã lưu mật khẩu mã hóa
              </span>
            )}
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div className="sm:col-span-2">
              <label className="mb-1 block text-xs font-medium text-foreground">
                Địa chỉ gốc ZKBio CVAccess
              </label>
              <input
                type="url"
                required
                value={zkbioUrl}
                onChange={(e) => setZkbioUrl(e.target.value)}
                placeholder="http://172.255.0.90:8098"
                className="w-full rounded-lg border border-border bg-background px-3 py-2 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-medium text-foreground">
                Tên đăng nhập ZKBio
              </label>
              <input
                type="text"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                placeholder="admin"
                className="w-full rounded-lg border border-border bg-background px-3 py-2 text-xs text-foreground focus:border-primary focus:outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-medium text-foreground">
                Mật khẩu {settings.hasPassword ? "(để trống nếu giữ nguyên)" : ""}
              </label>
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder={settings.hasPassword ? "••••••••••••" : "Nhập mật khẩu"}
                className="w-full rounded-lg border border-border bg-background px-3 py-2 text-xs text-foreground focus:border-primary focus:outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-medium text-foreground">
                Chu kỳ đồng bộ bù lịch sử (giây)
              </label>
              <input
                type="number"
                min={30}
                max={3600}
                value={backfillIntervalSecs}
                onChange={(e) => setBackfillIntervalSecs(Number(e.target.value))}
                className="w-full rounded-lg border border-border bg-background px-3 py-2 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
              />
            </div>
          </div>

          <div className="space-y-2.5 border-t border-border pt-3">
            <label className="flex cursor-pointer items-center gap-2.5 text-xs text-foreground">
              <input
                type="checkbox"
                checked={autoLogin}
                onChange={(e) => setAutoLogin(e.target.checked)}
                className="size-4 accent-primary"
              />
              <span>
                Tự động điền tài khoản và đăng nhập khi phiên ZKBio hết hạn (nếu có Captcha sẽ tự mở
                cửa sổ để nhập tay)
              </span>
            </label>

            <label className="flex cursor-pointer items-center gap-2.5 text-xs text-foreground">
              <input
                type="checkbox"
                checked={minimizeToTray}
                onChange={(e) => setMinimizeToTray(e.target.checked)}
                className="size-4 accent-primary"
              />
              <span>
                Thu gọn xuống khay hệ thống (System Tray) khi bấm đóng cửa sổ để giữ luồng quét chạy
                nền
              </span>
            </label>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-4">
            <button
              type="button"
              onClick={() => void onClearCreds()}
              disabled={!settings.username && !settings.hasPassword}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border px-3 py-1.5 text-xs font-medium text-danger transition hover:bg-danger-bg disabled:opacity-40"
            >
              <Trash2 className="size-3.5" />
              Xóa tài khoản đã lưu
            </button>

            <button
              type="submit"
              disabled={saving}
              className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-4 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover disabled:opacity-60"
            >
              <Save className="size-3.5" />
              {saving ? "Đang lưu..." : "Lưu cấu hình"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
