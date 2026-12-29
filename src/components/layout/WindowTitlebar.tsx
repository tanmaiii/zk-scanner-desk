import React from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Moon, ScanLine, Square, Sun, X } from "lucide-react";
import { useAppStore } from "../../stores/appStore";

export const WindowTitlebar: React.FC = () => {
  const { theme, toggleTheme, status } = useAppStore();

  const onMinimize = () => void getCurrentWindow().minimize();
  const onMaximize = () => void getCurrentWindow().toggleMaximize();
  const onClose = () => void getCurrentWindow().close();

  const dotColor =
    status.state === "connected"
      ? "bg-emerald-500"
      : status.state === "connecting" || status.state === "syncing"
        ? "bg-blue-500 animate-pulse"
        : status.state === "auth-required"
          ? "bg-amber-500 animate-pulse"
          : status.state === "error"
            ? "bg-red-500"
            : "bg-zinc-400";

  return (
    <header
      data-tauri-drag-region
      className="flex h-10 shrink-0 select-none items-center justify-between border-b border-border bg-surface px-3"
    >
      <div data-tauri-drag-region className="flex items-center gap-2.5">
        <div className="flex size-6 items-center justify-center rounded-md bg-primary text-primary-foreground">
          <ScanLine className="size-3.5" />
        </div>
        <span className="text-xs font-semibold tracking-tight text-foreground">
          ZK Scanner Desk
        </span>
        <span className="hidden items-center gap-1.5 rounded-full border border-border bg-background px-2.5 py-0.5 text-[11px] text-muted sm:inline-flex">
          <span className={`size-2 rounded-full ${dotColor}`} />
          <span className="max-w-[260px] truncate">{status.message}</span>
        </span>
      </div>

      <div className="flex items-center gap-1">
        <button
          type="button"
          onClick={toggleTheme}
          title={theme === "dark" ? "Chế độ sáng" : "Chế độ tối"}
          className="flex size-7 items-center justify-center rounded-md text-muted transition hover:bg-surface-hover hover:text-foreground"
        >
          {theme === "dark" ? <Sun className="size-3.5" /> : <Moon className="size-3.5" />}
        </button>
        <button
          type="button"
          onClick={onMinimize}
          aria-label="Thu nhỏ"
          className="flex size-7 items-center justify-center rounded-md text-muted transition hover:bg-surface-hover hover:text-foreground"
        >
          <Minus className="size-3.5" />
        </button>
        <button
          type="button"
          onClick={onMaximize}
          aria-label="Phóng to"
          className="flex size-7 items-center justify-center rounded-md text-muted transition hover:bg-surface-hover hover:text-foreground"
        >
          <Square className="size-3" />
        </button>
        <button
          type="button"
          onClick={onClose}
          aria-label="Đóng"
          className="flex size-7 items-center justify-center rounded-md text-muted transition hover:bg-danger hover:text-white"
        >
          <X className="size-3.5" />
        </button>
      </div>
    </header>
  );
};
