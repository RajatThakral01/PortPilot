import type { RuntimeState } from "../api/types";

/** Port label; links to the service URL while it is running. */
export function PortPill({ port, url, state }: { port: number | null; url: string | null; state: RuntimeState }) {
  if (port == null) return <span className="text-xs text-muted">no port</span>;
  const live = state === "running" || state === "unhealthy";
  const cls = "rounded-md px-1.5 py-0.5 font-mono text-xs";
  if (live && url) {
    return (
      <a
        href={url}
        target="_blank"
        rel="noreferrer"
        className={`${cls} bg-emerald-500/10 text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-300`}
        title={`Open ${url}`}
      >
        :{port} ↗
      </a>
    );
  }
  return <span className={`${cls} bg-zinc-500/10 text-muted`} title="Allocated (sticky) port">:{port}</span>;
}
