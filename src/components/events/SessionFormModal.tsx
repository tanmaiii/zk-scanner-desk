import React, { useMemo, useState } from "react";
import { Check, FlaskConical, Save, Search, Server, X } from "lucide-react";
import { api } from "../../lib/api";
import { extractErrorMessage } from "../../lib/format";
import type { AttendanceSession } from "../../lib/types";
import { useAppStore } from "../../stores/appStore";

function toLocalDatetimeInput(iso?: string): string {
  const date = iso ? new Date(iso) : new Date();
  const valid = Number.isNaN(date.getTime()) ? new Date() : date;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${valid.getFullYear()}-${pad(valid.getMonth() + 1)}-${pad(valid.getDate())}T${pad(
    valid.getHours(),
  )}:${pad(valid.getMinutes())}`;
}

function localInputToIso(value: string): string {
  // Append Vietnam +07:00 offset explicitly if user enters naive datetime-local
  const clean = value.trim();
  if (!clean) return "";
  const withSeconds = clean.length === 16 ? `${clean}:00` : clean;
  return `${withSeconds}+07:00`;
}

interface Props {
  initial?: AttendanceSession | null;
  onClose: () => void;
  onSaved: (session: AttendanceSession) => void;
}

export const SessionFormModal: React.FC<Props> = ({ initial, onClose, onSaved }) => {
  const { devices, seedDemoDevices, pushToast } = useAppStore();

  const defaultStart = useMemo(() => {
    if (initial?.startTime) return toLocalDatetimeInput(initial.startTime);
    const d = new Date();
    d.setMinutes(0, 0, 0);
    return toLocalDatetimeInput(d.toISOString());
  }, [initial]);

  const defaultEnd = useMemo(() => {
    if (initial?.endTime) return toLocalDatetimeInput(initial.endTime);
    const d = new Date();
    d.setMinutes(0, 0, 0);
    d.setHours(d.getHours() + 3);
    return toLocalDatetimeInput(d.toISOString());
  }, [initial]);

  const [name, setName] = useState(initial?.name ?? "");
  const [location, setLocation] = useState(initial?.location ?? "");
  const [startTime, setStartTime] = useState(defaultStart);
  const [endTime, setEndTime] = useState(defaultEnd);
  const [expectedCount, setExpectedCount] = useState(
    initial?.expectedCount ? String(initial.expectedCount) : "",
  );
  const [selectedIds, setSelectedIds] = useState<string[]>(initial?.deviceIds ?? []);
  const [deviceSearch, setDeviceSearch] = useState("");
  const [saving, setSaving] = useState(false);

  const filteredDevices = useMemo(() => {
    const q = deviceSearch.trim().toLowerCase();
    if (!q) return devices;
    return devices.filter(
      (d) =>
        d.name.toLowerCase().includes(q) ||
        d.serialNumber.toLowerCase().includes(q) ||
        d.areaName.toLowerCase().includes(q) ||
        d.ipAddress.toLowerCase().includes(q),
    );
  }, [devices, deviceSearch]);

  const toggleDevice = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  };

  const applyPresetRange = (preset: "morning" | "afternoon" | "plus2" | "plus4") => {
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    const todayPrefix = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
    if (preset === "morning") {
      setStartTime(`${todayPrefix}T07:00`);
      setEndTime(`${todayPrefix}T11:30`);
    } else if (preset === "afternoon") {
      setStartTime(`${todayPrefix}T13:00`);
      setEndTime(`${todayPrefix}T17:30`);
    } else {
      const hours = preset === "plus2" ? 2 : 4;
      const end = new Date(now.getTime() + hours * 3600_000);
      setStartTime(toLocalDatetimeInput(now.toISOString()));
      setEndTime(toLocalDatetimeInput(end.toISOString()));
    }
  };

  const onSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      pushToast("warning", "Vui lòng nhập tên sự kiện");
      return;
    }
    if (!selectedIds.length) {
      pushToast("warning", "Hãy chọn ít nhất 1 thiết bị quét cho sự kiện");
      return;
    }
    const startIso = localInputToIso(startTime);
    const endIso = localInputToIso(endTime);
    const isEndInFuture = new Date(endIso).getTime() > Date.now();
    setSaving(true);
    try {
      const saved = await api.upsertSession({
        id: initial?.id ?? null,
        name: name.trim(),
        location: location.trim(),
        startTime: startIso,
        endTime: endIso,
        expectedCount: expectedCount.trim() ? Number(expectedCount) : null,
        // If user extends endTime into the future, automatically re-activate the session
        status: initial?.status === "ended" && !isEndInFuture ? "ended" : "active",
        deviceIds: selectedIds,
      });
      pushToast(
        "success",
        initial ? "Đã cập nhật sự kiện điểm danh" : `Đã tạo sự kiện "${saved.name}"`,
      );
      onSaved(saved);
    } catch (err) {
      pushToast("error", extractErrorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-[1px]">
      <div className="flex max-h-[90vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-border-strong bg-surface shadow-2xl">
        <div className="flex items-center justify-between border-b border-border px-5 py-3.5">
          <div>
            <h2 className="text-sm font-semibold text-foreground">
              {initial ? "Chỉnh sửa sự kiện điểm danh" : "Tạo sự kiện điểm danh mới"}
            </h2>
            <p className="text-[11px] text-muted">
              Chọn khung giờ và đúng các máy quét phục vụ sự kiện này để đếm &amp; lọc trùng tự động.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-muted hover:bg-surface-hover hover:text-foreground"
          >
            <X className="size-4" />
          </button>
        </div>

        <form onSubmit={(e) => void onSubmit(e)} className="flex min-h-0 flex-1 flex-col">
          <div className="flex-1 space-y-4 overflow-y-auto p-5">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="sm:col-span-2">
                <label className="mb-1 block text-xs font-medium text-foreground">
                  Tên sự kiện <span className="text-danger">*</span>
                </label>
                <input
                  type="text"
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="VD: Hội nghị Tổng kết năm 2026 / Sinh hoạt công dân K25"
                  className="w-full rounded-lg border border-border bg-background px-3 py-2 text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>

              <div>
                <label className="mb-1 block text-xs font-medium text-foreground">
                  Địa điểm / Hội trường
                </label>
                <input
                  type="text"
                  value={location}
                  onChange={(e) => setLocation(e.target.value)}
                  placeholder="VD: Hội trường D5"
                  className="w-full rounded-lg border border-border bg-background px-3 py-2 text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>

              <div>
                <label className="mb-1 block text-xs font-medium text-foreground">
                  Số lượng dự kiến (tùy chọn)
                </label>
                <input
                  type="number"
                  min={1}
                  value={expectedCount}
                  onChange={(e) => setExpectedCount(e.target.value)}
                  placeholder="VD: 200"
                  className="w-full rounded-lg border border-border bg-background px-3 py-2 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>
            </div>

            {/* Time window */}
            <div className="rounded-xl border border-border bg-background p-3.5">
              <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-semibold text-foreground">
                  Khung giờ điểm danh
                </span>
                <div className="flex flex-wrap gap-1">
                  {(
                    [
                      ["plus2", "Từ giờ (+2h)"],
                      ["plus4", "Từ giờ (+4h)"],
                      ["morning", "Sáng (07:00–11:30)"],
                      ["afternoon", "Chiều (13:00–17:30)"],
                    ] as const
                  ).map(([key, label]) => (
                    <button
                      key={key}
                      type="button"
                      onClick={() => applyPresetRange(key)}
                      className="rounded-md border border-border bg-surface px-2 py-0.5 text-[11px] text-muted transition hover:border-primary hover:text-primary"
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label className="mb-1 block text-[11px] text-muted">Bắt đầu từ</label>
                  <input
                    type="datetime-local"
                    required
                    value={startTime}
                    onChange={(e) => setStartTime(e.target.value)}
                    className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-[11px] text-muted">Kết thúc lúc</label>
                  <input
                    type="datetime-local"
                    required
                    value={endTime}
                    onChange={(e) => setEndTime(e.target.value)}
                    className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                  />
                </div>
              </div>
            </div>

            {/* Device Picker */}
            <div className="rounded-xl border border-border bg-background p-3.5">
              <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-semibold text-foreground">
                  Thiết bị quét áp dụng ({selectedIds.length} đã chọn)
                </span>
                <div className="flex items-center gap-1.5">
                  {devices.length === 0 && (
                    <button
                      type="button"
                      onClick={() => void seedDemoDevices()}
                      className="inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2 py-0.5 text-[11px] text-primary hover:bg-surface-hover"
                    >
                      <FlaskConical className="size-3" />
                      Tạo 4 máy mẫu
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setSelectedIds(devices.map((d) => d.id))}
                    disabled={!devices.length}
                    className="rounded-md border border-border bg-surface px-2 py-0.5 text-[11px] text-foreground hover:bg-surface-hover disabled:opacity-40"
                  >
                    Chọn tất cả
                  </button>
                  <button
                    type="button"
                    onClick={() => setSelectedIds([])}
                    disabled={!selectedIds.length}
                    className="rounded-md border border-border bg-surface px-2 py-0.5 text-[11px] text-muted hover:bg-surface-hover disabled:opacity-40"
                  >
                    Bỏ chọn
                  </button>
                </div>
              </div>

              {devices.length > 0 && (
                <div className="relative mb-2">
                  <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted" />
                  <input
                    type="text"
                    value={deviceSearch}
                    onChange={(e) => setDeviceSearch(e.target.value)}
                    placeholder="Lọc nhanh tên máy, serial, khu vực..."
                    className="w-full rounded-lg border border-border bg-surface py-1.5 pr-3 pl-8 text-xs text-foreground placeholder:text-muted focus:border-primary focus:outline-none"
                  />
                </div>
              )}

              {devices.length === 0 ? (
                <div className="flex flex-col items-center justify-center gap-1.5 rounded-lg border border-dashed border-border-strong py-6 text-center text-xs text-muted">
                  <Server className="size-6 opacity-60" />
                  <span>Chưa có thiết bị nào. Hãy đồng bộ từ ZKBio hoặc tạo máy mẫu trước.</span>
                </div>
              ) : (
                <div className="grid max-h-48 grid-cols-1 gap-1.5 overflow-y-auto sm:grid-cols-2">
                  {filteredDevices.map((dev) => {
                    const checked = selectedIds.includes(dev.id);
                    return (
                      <button
                        key={dev.id}
                        type="button"
                        onClick={() => toggleDevice(dev.id)}
                        className={`flex items-start gap-2.5 rounded-lg border p-2.5 text-left transition ${
                          checked
                            ? "border-primary bg-primary-soft"
                            : "border-border bg-surface hover:bg-surface-hover"
                        }`}
                      >
                        <span
                          className={`mt-0.5 flex size-4 shrink-0 items-center justify-center rounded border ${
                            checked
                              ? "border-primary bg-primary text-primary-foreground"
                              : "border-border-strong bg-background"
                          }`}
                        >
                          {checked && <Check className="size-3" />}
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-xs font-medium text-foreground">
                            {dev.name}
                          </span>
                          <span className="block truncate font-mono text-[10px] text-muted">
                            {dev.serialNumber || dev.ipAddress}
                            {dev.areaName ? ` · ${dev.areaName}` : ""}
                          </span>
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>

          <div className="flex items-center justify-end gap-2 border-t border-border px-5 py-3">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-border px-3.5 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
            >
              Hủy
            </button>
            <button
              type="submit"
              disabled={saving}
              className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-4 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover disabled:opacity-60"
            >
              <Save className="size-3.5" />
              {saving ? "Đang lưu..." : initial ? "Lưu thay đổi" : "Bắt đầu sự kiện"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
