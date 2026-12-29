import React from "react";
import { formatVnDateTime } from "../../lib/format";
import { useAppStore } from "../../stores/appStore";

export const StatusBar: React.FC = () => {
  const { status, stats } = useAppStore();

  return (
    <footer className="flex h-7 shrink-0 items-center justify-between border-t border-border bg-surface px-3 text-[11px] text-muted">
      <div className="flex items-center gap-4 truncate">
        <span>
          Đang ghi nhận:{" "}
          <strong className="font-mono text-foreground">{stats.selectedDevices}</strong> thiết bị
        </span>
        <span>
          Phiên này:{" "}
          <strong className="font-mono text-success">+{status.recordedSessionCount}</strong> ghi nhận
          {" · "}
          <strong className="font-mono text-muted">{status.ignoredUnselectedCount}</strong> bỏ qua
          (máy chưa chọn)
        </span>
      </div>
      <div className="hidden items-center gap-4 md:flex">
        <span>Đồng bộ gần nhất: {formatVnDateTime(status.lastBackfillAt)}</span>
        <span className="font-mono">SQLite cục bộ</span>
      </div>
    </footer>
  );
};
