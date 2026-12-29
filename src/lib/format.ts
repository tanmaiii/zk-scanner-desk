export function extractErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message: unknown }).message);
  }
  return "Đã xảy ra lỗi không xác định";
}

export function formatVnDateTime(iso: string | null | undefined): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat("vi-VN", {
    timeZone: "Asia/Ho_Chi_Minh",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(d);
}

export function formatVerifyMode(raw: string): string {
  const v = raw.toLowerCase();
  if (v.includes("face")) return "Khuôn mặt";
  if (v.includes("fp") || v.includes("finger")) return "Vân tay";
  if (v.includes("card")) return "Thẻ từ";
  if (!raw.trim()) return "Khác";
  return raw;
}

export function formatEventName(raw: string): string {
  const v = raw.toLowerCase();
  if (v === "acc_neweventno_0" || v === "normal verify open") return "Xác thực hợp lệ";
  if (v === "acc_neweventno_27" || v === "unregistered personnel") return "Chưa đăng ký";
  if (v === "acc_eventno_206" || v === "device started") return "Khởi động máy";
  if (v.includes("disconnected")) return "Mất kết nối";
  return raw || "—";
}
