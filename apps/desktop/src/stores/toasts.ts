import { create } from 'zustand';

export interface Toast {
  id: number;
  kind: 'error' | 'info';
  /** Translation key. */
  key: string;
  params?: Record<string, string>;
  /** Untranslated technical detail, shown small. */
  detail?: string;
}

interface ToastState {
  toasts: Toast[];
  dismiss(id: number): void;
}

let nextId = 1;

export const useToasts = create<ToastState>()((set) => ({
  toasts: [],
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

export function pushToast(t: Omit<Toast, 'id'>, timeoutMs = 6000): number {
  const id = nextId++;
  useToasts.setState((s) => ({ toasts: [...s.toasts, { ...t, id }] }));
  if (timeoutMs > 0) setTimeout(() => useToasts.getState().dismiss(id), timeoutMs);
  return id;
}
