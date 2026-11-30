export type ToastKind = "info" | "error";

export interface ConfirmOptions {
  title?: string;
  message?: string;
  confirmLabel: string;
  destructive?: boolean;
}

interface PendingConfirm extends ConfirmOptions {
  resolve: (ok: boolean) => void;
}

class UiState {
  toast = $state<{ id: number; text: string; kind: ToastKind } | null>(null);
  confirm = $state<PendingConfirm | null>(null);
}

export const ui = new UiState();

let toastTimer: ReturnType<typeof setTimeout> | null = null;

export function showToast(text: string, kind: ToastKind = "info") {
  ui.toast = { id: Date.now(), text, kind };
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (ui.toast = null), kind === "error" ? 5000 : 2600);
}

export function dismissToast() {
  ui.toast = null;
}

/** Turns a Tauri/Rust error into a short, human sentence. */
export function errorText(err: unknown): string {
  let msg = typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
  msg = msg.replace(/^(invalid input|database error|io error|serialization error|not found):\s*/i, "");
  return msg.charAt(0).toUpperCase() + msg.slice(1);
}

export function showError(err: unknown) {
  showToast(errorText(err), "error");
}

/** iOS-style action sheet confirmation. Resolves true when confirmed. */
export function confirmAction(opts: ConfirmOptions): Promise<boolean> {
  ui.confirm?.resolve(false);
  return new Promise((resolve) => {
    ui.confirm = { ...opts, resolve };
  });
}

export function resolveConfirm(ok: boolean) {
  const pending = ui.confirm;
  ui.confirm = null;
  pending?.resolve(ok);
}

/** Light haptic tick where the platform supports it (Android WebView). */
export function haptic() {
  try {
    navigator.vibrate?.(8);
  } catch {
    /* not supported */
  }
}
