import { readonly, ref } from 'vue';

/** Semantic tone supported by Switchback toast notifications. */
export type ToastTone = 'success' | 'info' | 'warning' | 'error';

/** Single notification item displayed by `ToastContainer`. */
export interface ToastItem {
  readonly id: string;
  readonly tone: ToastTone;
  readonly title: string;
  readonly detail?: string | undefined;
  readonly actionLabel?: string | undefined;
  readonly onAction?: (() => void) | undefined;
  readonly durationMs: number;
}

/** Input payload when pushing a new toast notification. */
export interface PushToastOptions {
  readonly tone: ToastTone;
  readonly title: string;
  readonly detail?: string | undefined;
  readonly actionLabel?: string | undefined;
  readonly onAction?: (() => void) | undefined;
  readonly durationMs?: number | undefined;
}

const MAX_VISIBLE_TOASTS = 3;
const DEFAULT_DURATION_MS = 5000;

const toasts = ref<ToastItem[]>([]);
const timers = new Map<string, ReturnType<typeof setTimeout>>();
let sequence = 0;

function clearToastTimer(id: string): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    clearTimeout(timer);
    timers.delete(id);
  }
}

function scheduleDismiss(item: ToastItem): void {
  clearToastTimer(item.id);
  if (item.durationMs <= 0) {
    return;
  }
  const timer = setTimeout(() => {
    dismissToast(item.id);
  }, item.durationMs);
  timers.set(item.id, timer);
}

/** Dismisses a toast by ID and clears its pending auto-dismiss timer. */
export function dismissToast(id: string): void {
  clearToastTimer(id);
  toasts.value = toasts.value.filter((item) => item.id !== id);
}

/** Global reactive toast notification queue composable. */
export function useToast() {
  function push(options: PushToastOptions): string {
    sequence += 1;
    const id = `toast-${sequence}`;
    const defaultDuration = options.tone === 'error' ? 0 : DEFAULT_DURATION_MS;
    const item: ToastItem = {
      id,
      tone: options.tone,
      title: options.title,
      detail: options.detail,
      actionLabel: options.actionLabel,
      onAction: options.onAction,
      durationMs: options.durationMs ?? defaultDuration,
    };

    const next = [...toasts.value, item];
    while (next.length > MAX_VISIBLE_TOASTS) {
      const removed = next.shift();
      if (removed) {
        clearToastTimer(removed.id);
      }
    }
    toasts.value = next;
    scheduleDismiss(item);
    return id;
  }

  function pause(id: string): void {
    clearToastTimer(id);
  }

  function resume(id: string): void {
    const item = toasts.value.find((entry) => entry.id === id);
    if (item && item.durationMs > 0) {
      scheduleDismiss(item);
    }
  }

  function clearAll(): void {
    for (const id of timers.keys()) {
      clearToastTimer(id);
    }
    toasts.value = [];
  }

  return {
    toasts: readonly(toasts),
    push,
    success: (title: string, detail?: string) => push({ tone: 'success', title, detail }),
    info: (title: string, detail?: string) => push({ tone: 'info', title, detail }),
    warning: (title: string, detail?: string) => push({ tone: 'warning', title, detail }),
    error: (title: string, detail?: string) => push({ tone: 'error', title, detail }),
    dismiss: dismissToast,
    pause,
    resume,
    clearAll,
  };
}
