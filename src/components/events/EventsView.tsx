import React, { useCallback, useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  CalendarCheck2,
  CheckCircle2,
  Clock,
  CopyCheck,
  Download,
  Edit3,
  FlaskConical,
  ListFilter,
  MapPin,
  Play,
  Plus,
  Radio,
  RefreshCw,
  Search,
  Server,
  Square,
  Trash2,
  Users,
} from "lucide-react";
import { api } from "../../lib/api";
import {
  extractErrorMessage,
  formatVerifyMode,
  formatVnDateTime,
} from "../../lib/format";
import type { AttendanceSession, SessionAttendanceReport } from "../../lib/types";
import { useAppStore } from "../../stores/appStore";
import { SessionFormModal } from "./SessionFormModal";

export const EventsView: React.FC = () => {
  const {
    sessions,
    selectedSessionId,
    liveFeed,
    scansVersion,
    setSelectedSessionId,
    refreshSessions,
    pushToast,
  } = useAppStore();

  const [modalOpen, setModalOpen] = useState(false);
  const [editingSession, setEditingSession] = useState<AttendanceSession | null>(null);
  const [report, setReport] = useState<SessionAttendanceReport | null>(null);
  const [loadingReport, setLoadingReport] = useState(false);
  const [syncingSession, setSyncingSession] = useState(false);

  const [viewMode, setViewMode] = useState<"dedup" | "raw">("dedup");
  const [search, setSearch] = useState("");
  const [filterDeviceId, setFilterDeviceId] = useState("");
  const [sortBy, setSortBy] = useState<"last" | "first">("last");

  const loadReport = useCallback(async () => {
    if (!selectedSessionId) {
      setReport(null);
      return;
    }
    setLoadingReport(true);
    try {
      const data = await api.getSessionReport(selectedSessionId, {
        search: search.trim() || undefined,
        deviceId: filterDeviceId || undefined,
        sortBy,
      });
      setReport(data);
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    } finally {
      setLoadingReport(false);
    }
  }, [selectedSessionId, search, filterDeviceId, sortBy, pushToast]);

  useEffect(() => {
    const timer = window.setTimeout(() => void loadReport(), 180);
    return () => window.clearTimeout(timer);
  }, [loadReport, scansVersion]);

  // Periodically refresh active/upcoming/ended status when clock crosses startTime or endTime
  useEffect(() => {
    const timer = window.setInterval(() => {
      void refreshSessions();
      void loadReport();
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [refreshSessions, loadReport]);

  const onSyncSessionHistory = async () => {
    if (!selectedSessionId) return;
    setSyncingSession(true);
    try {
      const summary = await api.syncSessionHistory(selectedSessionId);
      await Promise.all([loadReport(), refreshSessions()]);
      pushToast(
        "success",
        `Đã đồng bộ bù cho sự kiện: +${summary.inserted} lượt mới (trùng ${summary.duplicates})`,
      );
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    } finally {
      setSyncingSession(false);
    }
  };

  const onSimulateSession = async () => {
    if (!selectedSessionId) return;
    try {
      const summary = await api.simulateSessionDemoScans(selectedSessionId);
      await Promise.all([loadReport(), refreshSessions()]);
      pushToast(
        "success",
        `Đã giả lập ${summary.inserted} lượt quét (3 người duy nhất + 1 lượt quét trùng) để kiểm tra bộ lọc`,
      );
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const onClearDemoScans = async () => {
    try {
      const deleted = await api.clearDemoScans();
      await Promise.all([loadReport(), refreshSessions()]);
      pushToast(
        deleted > 0 ? "success" : "info",
        deleted > 0
          ? `Đã xóa ${deleted} lượt quét thử (Demo), giữ nguyên toàn bộ dữ liệu ZKBio thật`
          : "Không có lượt quét thử (Demo) nào cần xóa",
      );
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const onToggleStatus = async (session: AttendanceSession) => {
    const isExpired = new Date(session.endTime).getTime() < Date.now();
    if (session.status === "ended" && isExpired) {
      setEditingSession(session);
      setModalOpen(true);
      pushToast("info", "Sự kiện đã qua giờ kết thúc — hãy điều chỉnh giờ kết thúc để mở lại");
      return;
    }
    const next = session.status === "ended" ? "active" : "ended";
    try {
      await api.setSessionStatus(session.id, next);
      await Promise.all([refreshSessions(), loadReport()]);
      pushToast(
        "info",
        next === "ended"
          ? `Đã kết thúc sự kiện "${session.name}"`
          : `Đã mở lại điểm danh cho "${session.name}"`,
      );
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const onDeleteSession = async (session: AttendanceSession) => {
    if (!window.confirm(`Xóa sự kiện "${session.name}"? (Lịch sử quét gốc trong SQLite vẫn được giữ)`)) {
      return;
    }
    try {
      await api.deleteSession(session.id);
      await refreshSessions();
      pushToast("info", `Đã xóa sự kiện "${session.name}"`);
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const onExport = async (mode: "dedup" | "raw") => {
    if (!report) return;
    const slug = report.session.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/gi, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 40) || "su-kien";
    const suffix = mode === "dedup" ? "ds-tham-du-loc-trung" : "toan-bo-luot-quet";
    try {
      const filePath = await save({
        title:
          mode === "dedup"
            ? "Xuất danh sách tham dự đã lọc trùng (CSV / Excel)"
            : "Xuất toàn bộ lượt quét thô của sự kiện (CSV / Excel)",
        defaultPath: `${slug}-${suffix}.csv`,
        filters: [{ name: "CSV (Excel)", extensions: ["csv"] }],
      });
      if (!filePath) return;
      const count = await api.exportSessionCsv(report.session.id, mode, filePath);
      pushToast(
        "success",
        mode === "dedup"
          ? `Đã xuất danh sách ${count} người tham dự (đã lọc trùng) ra tệp CSV`
          : `Đã xuất ${count} lượt quét thô ra tệp CSV`,
      );
    } catch (e) {
      pushToast("error", extractErrorMessage(e));
    }
  };

  const photoByScanId = new Map(
    liveFeed.filter((e) => e.photoDataUrl).map((e) => [e.id, e.photoDataUrl!]),
  );

  const progressPct =
    report?.session.expectedCount && report.session.expectedCount > 0
      ? Math.min(100, Math.round((report.uniqueAttendees / report.session.expectedCount) * 100))
      : null;

  return (
    <div className="flex h-full overflow-hidden">
      {/* Left column: Event Sessions List */}
      <section className="flex w-72 shrink-0 flex-col border-r border-border bg-surface/60">
        <div className="flex items-center justify-between border-b border-border px-3.5 py-3">
          <div>
            <h2 className="text-xs font-semibold uppercase tracking-wider text-foreground">
              Sự kiện điểm danh
            </h2>
            <p className="text-[11px] text-muted">{sessions.length} phiên đã tạo</p>
          </div>
          <button
            type="button"
            onClick={() => {
              setEditingSession(null);
              setModalOpen(true);
            }}
            className="inline-flex items-center gap-1 rounded-lg bg-primary px-2.5 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover"
          >
            <Plus className="size-3.5" />
            Tạo mới
          </button>
        </div>

        <div className="flex-1 space-y-1.5 overflow-y-auto p-2.5">
          {sessions.length === 0 ? (
            <div className="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-border-strong p-6 text-center">
              <CalendarCheck2 className="size-7 text-muted/60" />
              <p className="text-xs font-medium text-foreground">Chưa có sự kiện nào</p>
              <p className="text-[11px] text-muted">
                Bấm <strong>Tạo mới</strong> để chọn khung giờ &amp; danh sách máy quét cho buổi
                điểm danh.
              </p>
            </div>
          ) : (
            sessions.map((s) => {
              const selected = s.id === selectedSessionId;
              const isLive = s.status === "active";
              const isUpcoming = s.status === "upcoming";
              return (
                <button
                  key={s.id}
                  type="button"
                  onClick={() => {
                    setSelectedSessionId(s.id);
                    setFilterDeviceId("");
                  }}
                  className={`w-full rounded-xl border p-3 text-left transition ${
                    selected
                      ? "border-primary bg-primary-soft/60 shadow-xs"
                      : "border-border bg-surface hover:bg-surface-hover"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <span className="line-clamp-2 text-xs font-semibold text-foreground">
                      {s.name}
                    </span>
                    <span
                      className={`mt-0.5 inline-flex shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-[10px] font-medium ${
                        isLive
                          ? "bg-success-bg text-success"
                          : isUpcoming
                            ? "bg-warning-bg text-warning"
                            : "bg-background text-muted"
                      }`}
                    >
                      {isLive && (
                        <span className="size-1.5 animate-pulse rounded-full bg-emerald-500" />
                      )}
                      {isLive ? "Live" : isUpcoming ? "Sắp tới" : "Hết giờ"}
                    </span>
                  </div>

                  <div className="mt-1.5 flex items-center gap-1 text-[10px] text-muted">
                    <Clock className="size-3 shrink-0" />
                    <span className="truncate font-mono">
                      {formatVnDateTime(s.startTime).slice(0, 16)}
                    </span>
                  </div>

                  <div className="mt-2 flex items-center justify-between border-t border-border pt-2 text-[11px]">
                    <span className="inline-flex items-center gap-1 text-muted">
                      <Server className="size-3" />
                      {s.deviceIds.length} máy
                    </span>
                    <span className="font-mono font-semibold text-primary">
                      {s.uniqueAttendees}
                      {s.expectedCount ? `/${s.expectedCount}` : ""} người
                    </span>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </section>

      {/* Right pane: Active Event Live Attendance */}
      <section className="flex min-w-0 flex-1 flex-col overflow-hidden p-5">
        {!report ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
            <CalendarCheck2 className="size-10 text-primary/70" />
            <h2 className="text-base font-semibold text-foreground">
              Điểm danh sự kiện trực tiếp theo thiết bị &amp; khung giờ
            </h2>
            <p className="max-w-md text-xs leading-relaxed text-muted">
              Tạo một sự kiện mới, chọn khung giờ và các máy quét dùng cho sự kiện đó. Ứng dụng sẽ
              đếm số lượng tham dự trực tiếp theo thời gian thực, tự động lọc trùng người quét nhiều
              lần và cho xuất danh sách cuối giờ ra Excel/CSV.
            </p>
            <button
              type="button"
              onClick={() => {
                setEditingSession(null);
                setModalOpen(true);
              }}
              className="mt-1 inline-flex items-center gap-1.5 rounded-lg bg-primary px-4 py-2 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover"
            >
              <Plus className="size-4" />
              Tạo sự kiện điểm danh đầu tiên
            </button>
          </div>
        ) : (
          <>
            {/* Event Header */}
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <h1 className="truncate text-lg font-semibold text-foreground">
                    {report.session.name}
                  </h1>
                  <span
                    className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                      report.session.status === "active"
                        ? "bg-success-bg text-success"
                        : report.session.status === "upcoming"
                          ? "bg-warning-bg text-warning"
                          : "border border-border bg-surface text-muted"
                    }`}
                  >
                    <Radio className="size-3" />
                    {report.session.status === "active"
                      ? "Đang điểm danh"
                      : report.session.status === "upcoming"
                        ? "Chưa đến giờ"
                        : "Đã kết thúc"}
                  </span>
                </div>

                <div className="mt-1 flex flex-wrap items-center gap-3 text-xs text-muted">
                  <span className="inline-flex items-center gap-1 font-mono">
                    <Clock className="size-3.5 text-primary" />
                    {formatVnDateTime(report.session.startTime)} →{" "}
                    {formatVnDateTime(report.session.endTime)}
                  </span>
                  {report.session.location && (
                    <span className="inline-flex items-center gap-1">
                      <MapPin className="size-3.5" />
                      {report.session.location}
                    </span>
                  )}
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void onSimulateSession()}
                  title="Giả lập 3 người quét mới + 1 lượt quét trùng trong khung giờ sự kiện"
                  className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
                >
                  <FlaskConical className="size-3.5 text-primary" />
                  Quét thử
                </button>
                <button
                  type="button"
                  onClick={() => void onClearDemoScans()}
                  title="Chỉ xóa các lượt quét tạo bởi nút Quét thử (Demo), giữ nguyên lượt quét thật"
                  className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-danger transition hover:bg-danger-bg"
                >
                  <Trash2 className="size-3.5" />
                  Xóa quét thử
                </button>
                <button
                  type="button"
                  onClick={() => void onSyncSessionHistory()}
                  disabled={syncingSession}
                  className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover disabled:opacity-50"
                >
                  <RefreshCw className={`size-3.5 ${syncingSession ? "animate-spin" : ""}`} />
                  Đồng bộ bù
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setEditingSession(report.session);
                    setModalOpen(true);
                  }}
                  className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
                >
                  <Edit3 className="size-3.5" />
                  Sửa
                </button>
                <button
                  type="button"
                  onClick={() => void onToggleStatus(report.session)}
                  className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
                >
                  {report.session.status === "ended" ? (
                    <>
                      <Play className="size-3 text-success" />
                      {new Date(report.session.endTime).getTime() < Date.now()
                        ? "Gia hạn"
                        : "Mở lại"}
                    </>
                  ) : (
                    <>
                      <Square className="size-3 text-warning" />
                      Kết thúc
                    </>
                  )}
                </button>
                <button
                  type="button"
                  onClick={() => void onExport("dedup")}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover"
                >
                  <Download className="size-3.5" />
                  Xuất DS lọc trùng
                </button>
                <button
                  type="button"
                  onClick={() => void onExport("raw")}
                  title="Xuất toàn bộ lượt quét thô (bao gồm quét trùng)"
                  className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs text-muted transition hover:bg-surface-hover hover:text-foreground"
                >
                  Raw CSV
                </button>
                <button
                  type="button"
                  onClick={() => void onDeleteSession(report.session)}
                  title="Xóa sự kiện"
                  className="rounded-lg border border-border bg-surface p-1.5 text-danger transition hover:bg-danger-bg"
                >
                  <Trash2 className="size-3.5" />
                </button>
              </div>
            </div>

            {/* Live Attendance Metrics */}
            <div className="mt-4 grid grid-cols-2 gap-3 lg:grid-cols-4">
              <div className="rounded-xl border border-primary/30 bg-primary-soft/50 p-3.5">
                <div className="flex items-center justify-between text-[11px] font-medium text-primary">
                  <span>Tham dự (Đã lọc trùng)</span>
                  <Users className="size-4" />
                </div>
                <div className="mt-1 flex items-baseline gap-2">
                  <span className="font-mono text-2xl font-bold text-foreground">
                    {report.uniqueAttendees.toLocaleString("vi-VN")}
                  </span>
                  {report.session.expectedCount && (
                    <span className="font-mono text-xs text-muted">
                      / {report.session.expectedCount} ({progressPct}%)
                    </span>
                  )}
                </div>
                {progressPct !== null && (
                  <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-border">
                    <div
                      className="h-full rounded-full bg-primary transition-all"
                      style={{ width: `${progressPct}%` }}
                    />
                  </div>
                )}
              </div>

              <div className="rounded-xl border border-border bg-surface p-3.5">
                <div className="flex items-center justify-between text-[11px] text-muted">
                  <span>Tổng lượt quét thô</span>
                  <CheckCircle2 className="size-4 text-success" />
                </div>
                <div className="mt-1 font-mono text-2xl font-semibold text-foreground">
                  {report.totalRawScans.toLocaleString("vi-VN")}
                </div>
              </div>

              <div className="rounded-xl border border-border bg-surface p-3.5">
                <div className="flex items-center justify-between text-[11px] text-muted">
                  <span>Lượt trùng đã lọc</span>
                  <CopyCheck className="size-4 text-warning" />
                </div>
                <div className="mt-1 font-mono text-2xl font-semibold text-warning">
                  {report.duplicateScans.toLocaleString("vi-VN")}
                </div>
              </div>

              <div className="rounded-xl border border-border bg-surface p-3.5">
                <div className="flex items-center justify-between text-[11px] text-muted">
                  <span>Thiết bị áp dụng</span>
                  <Server className="size-4 text-primary" />
                </div>
                <div className="mt-1 font-mono text-2xl font-semibold text-foreground">
                  {report.session.deviceIds.length}
                </div>
              </div>
            </div>

            {/* Per-device breakdown chips */}
            {report.deviceBreakdown.length > 0 && (
              <div className="mt-3 flex flex-wrap items-center gap-1.5">
                <span className="inline-flex items-center gap-1 text-[11px] font-medium text-muted">
                  <ListFilter className="size-3.5" />
                  Theo máy:
                </span>
                <button
                  type="button"
                  onClick={() => setFilterDeviceId("")}
                  className={`rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition ${
                    !filterDeviceId
                      ? "border-primary bg-primary text-primary-foreground"
                      : "border-border bg-surface text-muted hover:text-foreground"
                  }`}
                >
                  Tất cả ({report.uniqueAttendees})
                </button>
                {report.deviceBreakdown.map((dev) => {
                  const active = filterDeviceId === dev.deviceId;
                  return (
                    <button
                      key={dev.deviceId}
                      type="button"
                      onClick={() =>
                        setFilterDeviceId(active ? "" : dev.deviceId)
                      }
                      className={`rounded-full border px-2.5 py-0.5 text-[11px] transition ${
                        active
                          ? "border-primary bg-primary text-primary-foreground"
                          : "border-border bg-surface text-foreground hover:bg-surface-hover"
                      }`}
                    >
                      <span className="font-medium">{dev.deviceName}</span>
                      <span className="ml-1.5 font-mono opacity-80">
                        {dev.uniqueAttendees} người · {dev.totalRawScans} lượt
                      </span>
                    </button>
                  );
                })}
              </div>
            )}

            {/* Mode tabs + Search + Sort */}
            <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-1 rounded-xl border border-border bg-surface p-1">
                <button
                  type="button"
                  onClick={() => setViewMode("dedup")}
                  className={`rounded-lg px-3 py-1 text-xs font-medium transition ${
                    viewMode === "dedup"
                      ? "bg-primary text-primary-foreground"
                      : "text-muted hover:text-foreground"
                  }`}
                >
                  Danh sách tham dự (Lọc trùng · {report.attendees.length})
                </button>
                <button
                  type="button"
                  onClick={() => setViewMode("raw")}
                  className={`rounded-lg px-3 py-1 text-xs font-medium transition ${
                    viewMode === "raw"
                      ? "bg-primary text-primary-foreground"
                      : "text-muted hover:text-foreground"
                  }`}
                >
                  Tất cả lượt quét thô ({report.rawScans.length})
                </button>
              </div>

              <div className="flex items-center gap-2">
                <div className="relative w-60">
                  <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted" />
                  <input
                    type="text"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder="Tìm PIN, họ tên, thẻ, đơn vị..."
                    className="w-full rounded-lg border border-border bg-surface py-1.5 pr-3 pl-8 text-xs text-foreground placeholder:text-muted focus:border-primary focus:outline-none"
                  />
                </div>
                {viewMode === "dedup" && (
                  <select
                    value={sortBy}
                    onChange={(e) => setSortBy(e.target.value as "last" | "first")}
                    className="rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs text-foreground focus:border-primary focus:outline-none"
                  >
                    <option value="last">Mới quét lên trên</option>
                    <option value="first">Thứ tự vào đầu tiên</option>
                  </select>
                )}
              </div>
            </div>

            {/* Table */}
            <div className="mt-3 flex-1 overflow-auto rounded-xl border border-border bg-surface">
              {viewMode === "dedup" ? (
                report.attendees.length === 0 ? (
                  <div className="flex h-full flex-col items-center justify-center gap-2 p-8 text-center">
                    <Users className="size-8 text-muted/60" />
                    <p className="text-sm font-medium text-foreground">
                      {loadingReport
                        ? "Đang tổng hợp danh sách..."
                        : "Chưa có ai điểm danh trong khung giờ sự kiện"}
                    </p>
                    <p className="max-w-md text-xs text-muted">
                      Khi có người quét trên các máy thuộc sự kiện trong khung giờ đã chọn, danh
                      sách sẽ tự cập nhật trực tiếp tại đây. Hoặc bấm{" "}
                      <strong>Quét thử</strong> / <strong>Đồng bộ bù</strong>.
                    </p>
                  </div>
                ) : (
                  <table className="w-full border-collapse text-left text-xs">
                    <thead className="sticky top-0 z-10 border-b border-border bg-surface text-[11px] font-semibold uppercase tracking-wide text-muted">
                      <tr>
                        <th className="w-12 px-3 py-2.5 text-center">STT</th>
                        <th className="px-3 py-2.5">Mã PIN / Họ tên</th>
                        <th className="px-3 py-2.5">Số thẻ / Đơn vị</th>
                        <th className="px-3 py-2.5">Giờ vào đầu tiên</th>
                        <th className="px-3 py-2.5">Giờ quét cuối</th>
                        <th className="px-3 py-2.5 text-center">Số lần quét</th>
                        <th className="px-3 py-2.5">Thiết bị</th>
                        <th className="px-3 py-2.5">Phương thức</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border">
                      {report.attendees.map((att, idx) => {
                        const photo = photoByScanId.get(att.latestScanId);
                        return (
                          <tr key={att.identityKey} className="transition hover:bg-surface-hover">
                            <td className="px-3 py-2.5 text-center font-mono text-muted">
                              {idx + 1}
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
                                    {att.personName || "—"}
                                  </div>
                                  <div className="font-mono text-[11px] text-muted">
                                    PIN: {att.personPin || "—"}
                                  </div>
                                </div>
                              </div>
                            </td>
                            <td className="px-3 py-2.5">
                              <div className="font-mono text-muted">{att.cardNo || "—"}</div>
                              {att.departmentName && (
                                <div className="text-[11px] text-muted">{att.departmentName}</div>
                              )}
                            </td>
                            <td className="whitespace-nowrap px-3 py-2.5 font-mono text-[11px] text-foreground">
                              {formatVnDateTime(att.firstScanTime)}
                            </td>
                            <td className="whitespace-nowrap px-3 py-2.5 font-mono text-[11px] text-muted">
                              {att.scanCount > 1 ? formatVnDateTime(att.lastScanTime) : "—"}
                            </td>
                            <td className="px-3 py-2.5 text-center">
                              <span
                                className={`inline-flex items-center rounded-full px-2 py-0.5 font-mono text-[11px] font-semibold ${
                                  att.scanCount > 1
                                    ? "bg-warning-bg text-warning"
                                    : "bg-success-bg text-success"
                                }`}
                              >
                                {att.scanCount}
                                {att.scanCount > 1 ? " (trùng)" : ""}
                              </span>
                            </td>
                            <td className="px-3 py-2.5">
                              <div className="font-medium text-foreground">
                                {att.firstDeviceName || "—"}
                              </div>
                              <div className="font-mono text-[10px] text-muted">
                                {att.firstDeviceSerial || "—"}
                              </div>
                            </td>
                            <td className="px-3 py-2.5 text-muted">
                              {formatVerifyMode(att.verifyMode)}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                )
              ) : report.rawScans.length === 0 ? (
                <div className="flex h-full items-center justify-center p-8 text-xs text-muted">
                  Chưa có lượt quét thô nào trong sự kiện này.
                </div>
              ) : (
                <table className="w-full border-collapse text-left text-xs">
                  <thead className="sticky top-0 z-10 border-b border-border bg-surface text-[11px] font-semibold uppercase tracking-wide text-muted">
                    <tr>
                      <th className="w-12 px-3 py-2.5 text-center">STT</th>
                      <th className="px-3 py-2.5">Thời gian</th>
                      <th className="px-3 py-2.5">Mã PIN / Họ tên</th>
                      <th className="px-3 py-2.5">Thiết bị</th>
                      <th className="px-3 py-2.5">Phương thức</th>
                      <th className="px-3 py-2.5">Nguồn</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border">
                    {report.rawScans.map((row, idx) => (
                      <tr key={row.id} className="transition hover:bg-surface-hover">
                        <td className="px-3 py-2.5 text-center font-mono text-muted">
                          {idx + 1}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2.5 font-mono text-[11px] text-foreground">
                          {formatVnDateTime(row.eventTime)}
                        </td>
                        <td className="px-3 py-2.5">
                          <div className="font-medium text-foreground">
                            {row.personName || "—"}
                          </div>
                          <div className="font-mono text-[11px] text-muted">
                            PIN: {row.personPin || "—"}
                            {row.cardNo ? ` · ${row.cardNo}` : ""}
                          </div>
                        </td>
                        <td className="px-3 py-2.5">
                          <div className="font-medium text-foreground">{row.deviceName}</div>
                          <div className="font-mono text-[10px] text-muted">
                            {row.deviceSerial}
                          </div>
                        </td>
                        <td className="px-3 py-2.5 text-muted">
                          {formatVerifyMode(row.verifyMode)}
                        </td>
                        <td className="px-3 py-2.5">
                          <span
                            className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                              row.source === "realtime"
                                ? "bg-success-bg text-success"
                                : "bg-primary-soft text-primary"
                            }`}
                          >
                            {row.source === "realtime" ? "Realtime" : "Lịch sử"}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          </>
        )}
      </section>

      {modalOpen && (
        <SessionFormModal
          initial={editingSession}
          onClose={() => setModalOpen(false)}
          onSaved={(saved) => {
            setModalOpen(false);
            setSelectedSessionId(saved.id);
            void refreshSessions();
          }}
        />
      )}
    </div>
  );
};
