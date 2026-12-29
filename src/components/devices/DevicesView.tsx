import React, { useMemo, useState } from "react";
import {
  CheckSquare,
  FlaskConical,
  RefreshCw,
  Search,
  Server,
  Square,
  Trash2,
  Wifi,
  WifiOff,
} from "lucide-react";
import { api } from "../../lib/api";
import { extractErrorMessage, formatVnDateTime } from "../../lib/format";
import { useAppStore } from "../../stores/appStore";

type DeviceFilter = "all" | "selected" | "unselected" | "online" | "offline";

export const DevicesView: React.FC = () => {
  const {
    devices,
    stats,
    syncingDevices,
    syncDevices,
    toggleDeviceSelected,
    setAllDevicesSelected,
    seedDemoDevices,
    refreshDevices,
    refreshSessions,
    pushToast,
  } = useAppStore();

  const hasDemoDevices = devices.some((d) => d.sourceId.startsWith("demo-dev-"));

  const onClearDemoDevices = async () => {
    try {
      const deleted = await api.clearDemoDevices();
      await Promise.all([refreshDevices(), refreshSessions()]);
      pushToast("info", `Đã xóa ${deleted} thiết bị mẫu (Demo)`);
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<DeviceFilter>("all");

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return devices.filter((d) => {
      if (filter === "selected" && !d.isSelected) return false;
      if (filter === "unselected" && d.isSelected) return false;
      if (filter === "online" && d.status !== "1") return false;
      if (filter === "offline" && d.status === "1") return false;
      if (!q) return true;
      return (
        d.name.toLowerCase().includes(q) ||
        d.serialNumber.toLowerCase().includes(q) ||
        d.ipAddress.toLowerCase().includes(q) ||
        d.areaName.toLowerCase().includes(q)
      );
    });
  }, [devices, search, filter]);

  const filterTabs: { id: DeviceFilter; label: string }[] = [
    { id: "all", label: `Tất cả (${stats.totalDevices})` },
    { id: "selected", label: `Đang chọn (${stats.selectedDevices})` },
    { id: "unselected", label: `Chưa chọn (${stats.totalDevices - stats.selectedDevices})` },
    { id: "online", label: `Online (${stats.onlineDevices})` },
    { id: "offline", label: `Offline (${stats.totalDevices - stats.onlineDevices})` },
  ];

  return (
    <div className="flex h-full flex-col overflow-hidden p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold text-foreground">
            Quản lý thiết bị quét
          </h1>
          <p className="mt-0.5 text-xs text-muted">
            Tích chọn các máy quét muốn lấy luồng dữ liệu. Mọi lượt quét (Realtime &amp; Lịch sử) từ
            máy không được chọn sẽ tự động bị bỏ qua.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void seedDemoDevices()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
            title="Tạo 4 máy quét mẫu để thử nghiệm lọc thiết bị không cần kết nối mạng ZKBio"
          >
            <FlaskConical className="size-3.5 text-primary" />
            Tạo máy mẫu
          </button>
          {hasDemoDevices && (
            <button
              type="button"
              onClick={() => void onClearDemoDevices()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-danger transition hover:bg-danger-bg"
              title="Chỉ xóa các máy mẫu Demo"
            >
              <Trash2 className="size-3.5" />
              Xóa máy mẫu
            </button>
          )}
          <button
            type="button"
            onClick={() => void setAllDevicesSelected(true)}
            disabled={!devices.length}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover disabled:opacity-40"
          >
            <CheckSquare className="size-3.5 text-success" />
            Chọn tất cả
          </button>
          <button
            type="button"
            onClick={() => void setAllDevicesSelected(false)}
            disabled={!devices.length}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover disabled:opacity-40"
          >
            <Square className="size-3.5 text-muted" />
            Bỏ chọn tất cả
          </button>
          <button
            type="button"
            onClick={() => void syncDevices()}
            disabled={syncingDevices}
            className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-3.5 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover disabled:opacity-60"
          >
            <RefreshCw className={`size-3.5 ${syncingDevices ? "animate-spin" : ""}`} />
            {syncingDevices ? "Đang đồng bộ..." : "Đồng bộ từ ZKBio"}
          </button>
        </div>
      </div>

      {/* Filter bar */}
      <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1 rounded-xl border border-border bg-surface p-1">
          {filterTabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              onClick={() => setFilter(tab.id)}
              className={`rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                filter === tab.id
                  ? "bg-primary text-primary-foreground"
                  : "text-muted hover:text-foreground"
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>

        <div className="relative w-72 max-w-full">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Tìm tên máy, serial, IP, khu vực..."
            className="w-full rounded-lg border border-border bg-surface py-1.5 pr-3 pl-8 text-xs text-foreground placeholder:text-muted focus:border-primary focus:outline-none"
          />
        </div>
      </div>

      {/* Table */}
      <div className="mt-4 flex-1 overflow-auto rounded-xl border border-border bg-surface">
        {filtered.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-8 text-center">
            <Server className="size-8 text-muted/60" />
            <p className="text-sm font-medium text-foreground">
              {devices.length === 0
                ? "Chưa có thiết bị nào được đồng bộ"
                : "Không tìm thấy thiết bị khớp bộ lọc"}
            </p>
            <p className="max-w-md text-xs text-muted">
              {devices.length === 0
                ? "Hãy kết nối tới ZKBio CVAccess rồi bấm \"Đồng bộ từ ZKBio\", hoặc bấm \"Tạo máy mẫu\" để thử nghiệm luồng lọc theo thiết bị."
                : "Thử thay đổi từ khóa tìm kiếm hoặc tab lọc trạng thái."}
            </p>
          </div>
        ) : (
          <table className="w-full border-collapse text-left text-xs">
            <thead className="sticky top-0 z-10 border-b border-border bg-surface text-[11px] font-semibold uppercase tracking-wide text-muted">
              <tr>
                <th className="w-28 px-3 py-2.5 text-center">Ghi nhận</th>
                <th className="px-3 py-2.5">Tên thiết bị</th>
                <th className="px-3 py-2.5">Số Serial</th>
                <th className="px-3 py-2.5">IP / Cổng</th>
                <th className="px-3 py-2.5">Khu vực</th>
                <th className="px-3 py-2.5">Trạng thái ZKBio</th>
                <th className="px-3 py-2.5">Loại / Firmware</th>
                <th className="px-3 py-2.5">Đồng bộ lúc</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {filtered.map((dev) => {
                const online = dev.status === "1";
                return (
                  <tr
                    key={dev.id}
                    onClick={() => void toggleDeviceSelected(dev.id, !dev.isSelected)}
                    className={`cursor-pointer transition hover:bg-surface-hover ${
                      dev.isSelected ? "bg-primary-soft/40" : ""
                    }`}
                  >
                    <td className="px-3 py-2.5 text-center">
                      <button
                        type="button"
                        role="switch"
                        aria-checked={dev.isSelected}
                        onClick={(e) => {
                          e.stopPropagation();
                          void toggleDeviceSelected(dev.id, !dev.isSelected);
                        }}
                        className={`relative inline-flex h-5 w-9 items-center rounded-full transition ${
                          dev.isSelected ? "bg-primary" : "bg-border-strong"
                        }`}
                      >
                        <span
                          className={`inline-block size-3.5 transform rounded-full bg-white shadow transition ${
                            dev.isSelected ? "translate-x-4.5" : "translate-x-1"
                          }`}
                        />
                      </button>
                    </td>
                    <td className="px-3 py-2.5 font-medium text-foreground">
                      {dev.name || "—"}
                    </td>
                    <td className="px-3 py-2.5 font-mono text-foreground">
                      {dev.serialNumber || "—"}
                    </td>
                    <td className="px-3 py-2.5 font-mono text-muted">
                      {dev.ipAddress ? `${dev.ipAddress}${dev.port ? `:${dev.port}` : ""}` : "—"}
                    </td>
                    <td className="px-3 py-2.5 text-muted">{dev.areaName || "—"}</td>
                    <td className="px-3 py-2.5">
                      <span
                        className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                          online
                            ? "bg-success-bg text-success"
                            : "bg-danger-bg text-danger"
                        }`}
                      >
                        {online ? <Wifi className="size-3" /> : <WifiOff className="size-3" />}
                        {online ? "Online" : "Offline"}
                      </span>
                    </td>
                    <td className="px-3 py-2.5 text-muted">
                      <div>{dev.deviceType || "—"}</div>
                      {dev.firmwareVersion && (
                        <div className="font-mono text-[10px] opacity-80">
                          {dev.firmwareVersion}
                        </div>
                      )}
                    </td>
                    <td className="px-3 py-2.5 font-mono text-[11px] text-muted">
                      {formatVnDateTime(dev.syncedAt)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
};
