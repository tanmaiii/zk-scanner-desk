import React from "react";
import {
  Activity,
  CalendarCheck2,
  ExternalLink,
  Plug,
  PlugZap,
  Radio,
  Server,
} from "lucide-react";
import type { ActiveTab } from "../../lib/types";
import { useAppStore } from "../../stores/appStore";

export const Sidebar: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    status,
    stats,
    connectZkbio,
    openZkbioLogin,
  } = useAppStore();

  const navItems: {
    id: ActiveTab;
    label: string;
    icon: React.ReactNode;
    badge?: string;
  }[] = [
    {
      id: "events",
      label: "Sự kiện",
      icon: <CalendarCheck2 className="size-4 shrink-0" />,
      badge: stats.activeSessions > 0 ? `${stats.activeSessions} Live` : undefined,
    },
    {
      id: "scans",
      label: "Luồng quét",
      icon: <Activity className="size-4 shrink-0" />,
      badge: stats.todayScans > 0 ? String(stats.todayScans) : undefined,
    },
    {
      id: "devices",
      label: "Thiết bị quét",
      icon: <Server className="size-4 shrink-0" />,
      badge:
        stats.totalDevices > 0
          ? `${stats.selectedDevices}/${stats.totalDevices}`
          : undefined,
    },
    {
      id: "connection",
      label: "Kết nối ZKBio",
      icon: <Plug className="size-4 shrink-0" />,
    },
  ];

  const isConnected = status.state === "connected" || status.state === "syncing";

  return (
    <aside className="flex h-full w-60 shrink-0 flex-col border-r border-border bg-surface">
      <div className="p-3">
        <div className="rounded-xl border border-border bg-background p-3">
          <div className="flex items-center justify-between">
            <span className="text-[11px] font-medium uppercase tracking-wider text-muted">
              Phiên ZKBio
            </span>
            <span
              className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                isConnected
                  ? "bg-success-bg text-success"
                  : status.state === "auth-required"
                    ? "bg-warning-bg text-warning"
                    : status.state === "error"
                      ? "bg-danger-bg text-danger"
                      : "bg-surface text-muted"
              }`}
            >
              <Radio className="size-2.5" />
              {status.state === "connected"
                ? "Đang nhận"
                : status.state === "syncing"
                  ? "Đang đồng bộ"
                  : status.state === "connecting"
                    ? "Đang nối..."
                    : status.state === "auth-required"
                      ? "Cần đăng nhập"
                      : status.state === "error"
                        ? "Lỗi"
                        : "Ngoại tuyến"}
            </span>
          </div>
          <p className="mt-1.5 truncate font-mono text-[11px] text-muted" title={status.zkbioUrl}>
            {status.zkbioUrl}
          </p>
          <div className="mt-2.5 flex gap-1.5">
            {!isConnected ? (
              <button
                type="button"
                onClick={() => void connectZkbio(false)}
                className="flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-primary px-2.5 py-1.5 text-xs font-medium text-primary-foreground transition hover:bg-primary-hover"
              >
                <PlugZap className="size-3.5" />
                Kết nối
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void openZkbioLogin()}
                className="flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-foreground transition hover:bg-surface-hover"
              >
                <ExternalLink className="size-3.5" />
                Xem ZKBio
              </button>
            )}
          </div>
        </div>
      </div>

      <nav className="flex-1 space-y-1 px-3">
        {navItems.map((item) => {
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setActiveTab(item.id)}
              className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-sm font-medium transition ${
                active
                  ? "bg-primary-soft text-primary"
                  : "text-muted hover:bg-surface-hover hover:text-foreground"
              }`}
            >
              <span className="flex min-w-0 items-center gap-2.5 whitespace-nowrap">
                {item.icon}
                <span className="truncate">{item.label}</span>
              </span>
              {item.badge && (
                <span
                  className={`shrink-0 rounded-full px-2 py-0.5 font-mono text-[10px] whitespace-nowrap ${
                    active
                      ? "bg-primary text-primary-foreground"
                      : "bg-background text-muted"
                  }`}
                >
                  {item.badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="border-t border-border p-3 text-[11px] text-muted">
        <div className="flex items-center justify-between">
          <span>Sự kiện đang mở</span>
          <span className="font-mono font-semibold text-foreground">
            {stats.activeSessions} / {stats.totalSessions}
          </span>
        </div>
        <div className="mt-1 flex items-center justify-between">
          <span>Tổng lượt đã lưu</span>
          <span className="font-mono font-semibold text-foreground">
            {stats.totalScans.toLocaleString("vi-VN")}
          </span>
        </div>
      </div>
    </aside>
  );
};
