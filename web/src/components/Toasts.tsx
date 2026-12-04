import { useSyncExternalStore } from "react";

/** One toast notification. */
export interface Toast { id: number; kind: "success" | "error" | "info"; text: string }

let toasts: Toast[] = [];
let nextId = 1;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());

function push(kind: Toast["kind"], text: string): void {
  const t = { id: nextId++, kind, text };
  toasts = [...toasts.slice(-4), t];
  emit();
  setTimeout(() => dismiss(t.id), kind === "error" ? 7000 : 3500);
}

/** Removes a toast. */
export function dismiss(id: number): void {
  toasts = toasts.filter((t) => t.id !== id);
  emit();
}

/** Toast API. */
export const toast = {
  success: (text: string) => push("success", text),
  error: (text: string) => push("error", text),
  info: (text: string) => push("info", text),
};

/** Renders active toasts (bottom-right). */
export function Toasts() {
  const list = useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => toasts,
  );
  const color = { success: "border-emerald-500", error: "border-red-500", info: "border-sky-500" };
  return (
    <div className="fixed bottom-4 right-4 z-50 flex w-[min(20rem,calc(100vw-2rem))] flex-col gap-2" role="status" aria-live="polite">
      {list.map((t) => (
        <div key={t.id} className={`card flex items-start gap-2 border-l-4 p-3 text-sm shadow-lg ${color[t.kind]}`}>
          <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">{t.text}</span>
          <button className="text-muted hover:text-fg" onClick={() => dismiss(t.id)} aria-label="Dismiss">×</button>
        </div>
      ))}
    </div>
  );
}
