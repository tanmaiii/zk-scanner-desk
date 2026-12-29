import React from "react";
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-react";
import { useAppStore } from "../../stores/appStore";

export const ToastContainer: React.FC = () => {
  const { toasts, dismissToast } = useAppStore();
  if (!toasts.length) return null;

  return (
    <div className="pointer-events-none fixed right-4 bottom-10 z-50 flex w-96 max-w-[calc(100vw-2rem)] flex-col gap-2">
      {toasts.map((t) => {
        const icon =
          t.kind === "success" ? (
            <CheckCircle2 className="size-4 shrink-0 text-success" />
          ) : t.kind === "error" ? (
            <XCircle className="size-4 shrink-0 text-danger" />
          ) : t.kind === "warning" ? (
            <AlertTriangle className="size-4 shrink-0 text-warning" />
          ) : (
            <Info className="size-4 shrink-0 text-primary" />
          );
        return (
          <div
            key={t.id}
            className="pointer-events-auto flex items-start gap-2.5 rounded-xl border border-border-strong bg-surface p-3 text-xs text-foreground shadow-lg"
          >
            {icon}
            <p className="flex-1 leading-relaxed">{t.message}</p>
            <button
              type="button"
              onClick={() => dismissToast(t.id)}
              className="text-muted hover:text-foreground"
            >
              <X className="size-3.5" />
            </button>
          </div>
        );
      })}
    </div>
  );
};
