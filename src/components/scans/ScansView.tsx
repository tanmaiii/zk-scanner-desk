import React, { useCallback, useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Activity,
  AlertTriangle,
  ChevronLeft,
  ChevronRight,
  Download,
  FlaskConical,
  History,
  Radio,
  RefreshCw,
  Search,
  Server,
  Trash2,
} from "lucide-react";
import { api } from "../../lib/api";
import {
  extractErrorMessage,
  formatEventName,
  formatVerifyMode,
  formatVnDateTime,
} from "../../lib/format";
import type { PaginatedScans } from "../../lib/types";
import { useAppStore } from "../../stores/appStore";

export const ScansView: React.FC = () => {
  const {
    devices,
    stats,
    status,
    liveFeed,
    scansVersion,
    syncingHistory,
    setActiveTab,
    syncHistoryNow,
    simulateDemoScan,
    refreshStats,
    pushToast,
  } = useAppStore();

  const [page, setPage] = useState(1);
  const [search, setSearch] = useState("");
  const [deviceId, setDeviceId] = useState("");
  const [source, setSource] = useState("");
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<PaginatedScans>({
    data: [],
    totalItems: 0,
    totalPages: 1,
    currentPage: 1,
    pageSize: 50,
  });

  const loadScans = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.listScans({
        page,
        limit: 50,
        search: search.trim() || undefined,
        deviceId: deviceId || undefined,
        source: source || undefined,
      });
      setResult(res);
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    } finally {
      setLoading(false);
    }
  }, [page, search, deviceId, source, pushToast]);

  useEffect(() => {
    const timer = window.setTimeout(() => void loadScans(), 200);
    return () => window.clearTimeout(timer);
  }, [loadScans, scansVersion]);

  const onExportCsv = async () => {
    try {
      const filePath = await save({
        title: "Xuất danh sách lượt quét (CSV)",
        defaultPath: `luot-quet-zkbio-${new Date().toISOString().slice(0, 10)}.csv`,
        filters: [{ name: "CSV (Excel)", extensions: ["csv"] }],
      });
      if (!filePath) return;
      const count = await api.exportScansCsv(
        {
          search: search.trim() || undefined,
          deviceId: deviceId || undefined,
          source: source || undefined,
        },
        filePath,
      );
      pushToast("success", `Đã xuất ${count} lượt quét ra tệp CSV`);
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const onClearDemoScans = async () => {
    try {
      const deleted = await api.clearDemoScans();
      pushToast(
        deleted > 0 ? "success" : "info",
        deleted > 0
          ? `Đã xóa ${deleted} lượt quét thử (Demo), giữ nguyên lượt quét thật`
          : "Không có lượt quét thử (Demo) nào",
      );
      void loadScans();
      void refreshStats();
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const onClearScans = async () => {
    if (!window.confirm("Xóa toàn bộ lịch sử lượt quét đã lưu trong SQLite cục bộ?")) return;
    try {
      const deleted = await api.clearScans();
      pushToast("info", `Đã xóa ${deleted} bản ghi lượt quét`);
      void loadScans();
      void refreshStats();
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const selectedDeviceList = devices.filter((d) => d.isSelected);
  const photoById = new Map(
    liveFeed.filter((e) => e.photoDataUrl).map((e) => [e.id, e.photoDataUrl!]),
  );

  return (
    <div className="flex h-full flex-col overflow-hidden p-5">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            Luồng quét theo thiết bị đã chọn
          </h1>
          <p className="mt-0.5 text-xs text-muted">
            Nhận trực tiếp qua Realtime socket và đồng bộ bù lịch sử từ ZKBio, lưu SQLite chống
            trùng lặp.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void simulateDemoScan()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
            title="Phát 1 lượt quét mẫu cho toàn bộ máy để kiểm tra bộ lọc theo thiết bị đã chọn"
          >
            <FlaskConical className="size-3.5 text-primary" />
            Quét thử (Demo)
          </button>
          <button
            type="button"
            onClick={() => void onClearDemoScans()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-danger transition hover:bg-danger-bg"
            title="Chỉ xóa các lượt quét tạo bởi Quét thử (Demo), không ảnh hưởng dữ liệu thật"
          >
            <Trash2 className="size-3.5" />
            Xóa quét thử
          </button>
          <button
            type="button"
            onClick={() => void onExportCsv()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
          >
            <Download className="size-3.5" />
            Xuất CSV
          </button>
          <button
            type="button"
            onClick={() => void syncHistoryNow(true)}
            disabled={syncingHistory}
            className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-3.5 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover disabled:opacity-60"
          >
            <RefreshCw className={`size-3.5 ${syncingHistory ? "animate-spin" : ""}`} />
            {syncingHistory ? "Đang đồng bộ..." : "Đồng bộ lịch sử"}
          </button>
        </div>
      </div>

      {/* Warning if no device is selected */}
      {stats.selectedDevices === 0 && (
        <div className="mt-3 flex items-center justify-between gap-3 rounded-xl border border-warning/30 bg-warning-bg px-4 py-2.5 text-xs text-warning">
          <div className="flex items-center gap-2">
            <AlertTriangle className="size-4 shrink-0" />
            <span>
              Chưa chọn thiết bị quét nào — hiện tại mọi lượt quét đến sẽ bị bỏ qua cho đến khi bạn
              chọn ít nhất 1 máy.
            </span>
          </div>
          <button
            type="button"
            onClick={() => setActiveTab("devices")}
            className="shrink-0 rounded-lg bg-warning px-3 py-1 font-medium text-white transition hover:opacity-90"
          >
            Chọn thiết bị ngay
          </button>
        </div>
      )}

      {/* KPI cards */}
      <div className="mt-4 grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="rounded-xl border border-border bg-surface p-3.5">
          <div className="flex items-center justify-between text-[11px] text-muted">
            <span>Thiết bị đang chọn</span>
            <Server className="size-3.5 text-primary" />
          </div>
          <div className="mt-1.5 font-mono text-xl font-semibold text-foreground">
            {stats.selectedDevices}
            <span className="text-xs font-normal text-muted"> / {stats.totalDevices}</span>
          </div>
        </div>
        <div className="rounded-xl border border-border bg-surface p-3.5">
          <div className="flex items-center justify-between text-[11px] text-muted">
            <span>Lượt quét hôm nay</span>
            <Activity className="size-3.5 text-success" />
          </div>
          <div className="mt-1.5 font-mono text-xl font-semibold text-foreground">
            {stats.todayScans.toLocaleString("vi-VN")}
          </div>
        </div>
        <div className="rounded-xl border border-border bg-surface p-3.5">
          <div className="flex items-center justify-between text-[11px] text-muted">
            <span>Realtime / Lịch sử</span>
            <Radio className="size-3.5 text-primary" />
          </div>
          <div className="mt-1.5 font-mono text-xl font-semibold text-foreground">
            {stats.realtimeScans}
            <span className="text-xs font-normal text-muted"> / {stats.historyScans}</span>
          </div>
        </div>
        <div className="rounded-xl border border-border bg-surface p-3.5">
          <div className="flex items-center justify-between text-[11px] text-muted">
            <span>Đã lọc bỏ (máy chưa chọn)</span>
            <History className="size-3.5 text-muted" />
          </div>
          <div className="mt-1.5 font-mono text-xl font-semibold text-muted">
            {status.ignoredUnselectedCount.toLocaleString("vi-VN")}
          </div>
        </div>
      </div>

      {/* Filters */}
      <div className="mt-4 flex flex-wrap items-center gap-2">
        <div className="relative min-w-[220px] flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted" />
          <input
            type="text"
            value={search}
            onChange={(e) => {
              setSearch(e.target.value);
              setPage(1);
            }}
            placeholder="Tìm mã PIN, họ tên, số thẻ, tên máy..."
            className="w-full rounded-lg border border-border bg-surface py-1.5 pr-3 pl-8 text-xs text-foreground placeholder:text-muted focus:border-primary focus:outline-none"
          />
        </div>

        <select
          value={deviceId}
          onChange={(e) => {
            setDeviceId(e.target.value);
            setPage(1);
          }}
          className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs text-foreground focus:border-primary focus:outline-none"
        >
          <option value="">Tất cả thiết bị đã ghi nhận</option>
          {selectedDeviceList.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name} ({d.serialNumber || d.ipAddress})
            </option>
          ))}
        </select>

        <select
          value={source}
          onChange={(e) => {
            setSource(e.target.value);
            setPage(1);
          }}
          className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs text-foreground focus:border-primary focus:outline-none"
        >
          <option value="">Mọi nguồn</option>
          <option value="realtime">Realtime</option>
          <option value="history">Lịch sử (Backfill)</option>
        </select>

        {stats.totalScans > 0 && (
          <button
            type="button"
            onClick={() => void onClearScans()}
            title="Xóa toàn bộ lịch sử cục bộ"
            className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs text-danger transition hover:bg-danger-bg"
          >
            <Trash2 className="size-3.5" />
            Xóa log
          </button>
        )}
      </div>

      {/* Scans table */}
      <div className="mt-3 flex-1 overflow-auto rounded-xl border border-border bg-surface">
        {result.data.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-8 text-center">
            <Activity className="size-8 text-muted/60" />
            <p className="text-sm font-medium text-foreground">
              {loading ? "Đang tải dữ liệu..." : "Chưa có lượt quét nào được ghi nhận"}
            </p>
            <p className="max-w-md text-xs text-muted">
              Khi kết nối ZKBio và chọn thiết bị ở tab Thiết bị quét, các lượt quét mới sẽ tự động
              xuất hiện tại đây theo thời gian thực.
            </p>
          </div>
        ) : (
          <table className="w-full border-collapse text-left text-xs">
            <thead className="sticky top-0 z-10 border-b border-border bg-surface text-[11px] font-semibold uppercase tracking-wide text-muted">
              <tr>
                <th className="px-3 py-2.5">Thời gian</th>
                <th className="px-3 py-2.5">Mã PIN / Họ tên</th>
                <th className="px-3 py-2.5">Số thẻ</th>
                <th className="px-3 py-2.5">Thiết bị quét</th>
                <th className="px-3 py-2.5">Phương thức</th>
                <th className="px-3 py-2.5">Sự kiện</th>
                <th className="px-3 py-2.5">Nguồn</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {result.data.map((row) => {
                const photo = photoById.get(row.id) || row.photoDataUrl;
                const isRt = row.source === "realtime";
                return (
                  <tr key={row.id} className="transition hover:bg-surface-hover">
                    <td className="whitespace-nowrap px-3 py-2.5 font-mono text-[11px] text-foreground">
                      {formatVnDateTime(row.eventTime)}
                    </td>
                    <td className="px-3 py-2.5">
                      <div className="flex items-center gap-2">
                        {photo && (
                          <img
                            src={photo}
                            alt=""
                            className="size-7 rounded-md border border-border object-cover"
                          />
                        )}
                        <div>
                          <div className="font-medium text-foreground">
                            {row.personName || "—"}
                          </div>
                          <div className="font-mono text-[11px] text-muted">
                            PIN: {row.personPin || "—"}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td className="px-3 py-2.5 font-mono text-muted">
                      {row.cardNo || "—"}
                    </td>
                    <td className="px-3 py-2.5">
                      <div className="font-medium text-foreground">{row.deviceName || "—"}</div>
                      <div className="font-mono text-[10px] text-muted">
                        {row.deviceSerial || row.areaName || "—"}
                      </div>
                    </td>
                    <td className="px-3 py-2.5 text-muted">
                      {formatVerifyMode(row.verifyMode)}
                    </td>
                    <td className="px-3 py-2.5 text-muted">
                      {formatEventName(row.eventName)}
                    </td>
                    <td className="px-3 py-2.5">
                      <span
                        className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                          isRt
                            ? "bg-success-bg text-success"
                            : "bg-primary-soft text-primary"
                        }`}
                      >
                        {isRt ? "Realtime" : "Lịch sử"}
                      </span>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      {/* Pagination */}
      <div className="mt-2.5 flex items-center justify-between text-xs text-muted">
        <span>
          Tổng <strong className="font-mono text-foreground">{result.totalItems}</strong> lượt quét
          {" · "}Trang {result.currentPage} / {result.totalPages}
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={page <= 1}
            onClick={() => setPage((p) => Math.max(1, p - 1))}
            className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1 text-foreground transition hover:bg-surface-hover disabled:opacity-40"
          >
            <ChevronLeft className="size-3.5" />
            Trước
          </button>
          <button
            type="button"
            disabled={page >= result.totalPages}
            onClick={() => setPage((p) => Math.min(result.totalPages, p + 1))}
            className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1 text-foreground transition hover:bg-surface-hover disabled:opacity-40"
          >
            Sau
            <ChevronRight className="size-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};
