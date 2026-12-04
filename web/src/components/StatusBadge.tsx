import type { ProjectStatus, RuntimeState } from "../api/types";

const styles: Record<RuntimeState | ProjectStatus, { dot: string; text: string; label: string }> = {
  running: { dot: "bg-emerald-500", text: "text-emerald-700 dark:text-emerald-400", label: "Running" },
  starting: { dot: "bg-amber-400 animate-pulse", text: "text-amber-700 dark:text-amber-400", label: "Starting" },
  stopping: { dot: "bg-amber-400 animate-pulse", text: "text-amber-700 dark:text-amber-400", label: "Stopping" },
  unhealthy: { dot: "bg-orange-500", text: "text-orange-700 dark:text-orange-400", label: "Unhealthy" },
  crashed: { dot: "bg-red-500", text: "text-red-700 dark:text-red-400", label: "Crashed" },
  stopped: { dot: "bg-zinc-400", text: "text-muted", label: "Stopped" },
  partial: { dot: "bg-sky-500", text: "text-sky-700 dark:text-sky-400", label: "Partial" },
  degraded: { dot: "bg-red-500", text: "text-red-700 dark:text-red-400", label: "Degraded" },
};

/** Colored dot + label for a service state or project status. */
export function StatusBadge({ state, compact = false }: { state: RuntimeState | ProjectStatus; compact?: boolean }) {
  const s = styles[state] ?? styles.stopped;
  return (
    <span className={`inline-flex items-center gap-1.5 text-xs font-medium ${s.text}`} title={s.label}>
      <span className={`h-2 w-2 shrink-0 rounded-full ${s.dot}`} aria-hidden />
      {compact ? <span className="sr-only">{s.label}</span> : s.label}
    </span>
  );
}
