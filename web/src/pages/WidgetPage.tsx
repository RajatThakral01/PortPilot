import { useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";
import { actions, invalidateRuntime, qk, useSettings } from "../api/queries";
import type { HostListener, ListenersOverview } from "../api/types";
import { useTheme } from "../hooks/useTheme";
import { openExternal, openFullWindow } from "../lib/desktop";
import { APP_NAME, Logo } from "../components/Logo";

const OS_PROCESSES = new Set([
  "system", "svchost", "lsass", "wininit", "services", "spoolsv", "jhi_service", "smss", "csrss",
  "winlogon", "searchindexer", "msmpeng", "lsm", "launchd", "rapportd", "controlce", "controlcenter",
  "sharingd", "mdnsresponder", "remoted", "systemd", "systemd-resolve", "systemd-resolved",
  "avahi-daemon", "cupsd", "rpcbind", "chronyd", "sshd",
]);

/** An operating-system service (never a PortPilot service). */
export function isOsListener(l: HostListener): boolean {
  if (l.managed_by) return false;
  if (l.system) return true;
  const name = (l.process_name ?? "").toLowerCase().replace(/\.exe$/, "");
  return OS_PROCESSES.has(name);
}

/** Drive roots and OS folders are not a useful "where". */
function isOsDir(dir: string): boolean {
  const d = dir.replace(/[\\/]+$/, "").toLowerCase().replace(/\\/g, "/");
  return d === "" || /^[a-z]:$/.test(d) || d.includes(":/windows") || d.startsWith("/system") || d === "/usr/sbin";
}

/** Short label: PortPilot project › service, container, or folder name. */
export function placeOf(l: HostListener): string {
  if (l.managed_by) return `${l.managed_by.project_name} › ${l.managed_by.service_name}`;
  if (l.container) return `container ${l.container}`;
  const dir = l.project_root ?? l.cwd ?? "";
  if (isOsDir(dir)) return "";
  return dir.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? "";
}

/** Folder a listener runs in, unless it's an OS folder. */
export function folderOf(l: HostListener): string {
  const dir = l.project_root ?? l.cwd ?? "";
  return isOsDir(dir) ? "" : dir.replace(/[\\/]+$/, "");
}

/** Ports the widget lists: everything but OS services, by port. */
export function widgetRows(items: HostListener[]): HostListener[] {
  return items.filter((l) => !isOsListener(l)).sort((a, b) => a.port - b.port);
}

/** Actions column: stays at the right edge while the row scrolls sideways. */
const PINNED = "sticky right-0 z-10 bg-bg shadow-[-10px_0_10px_-10px_rgba(0,0,0,0.35)] group-hover:bg-hover";

/** Compact, always-open ports widget (desktop app window, or /widget in a browser). */
export function WidgetPage() {
  const qc = useQueryClient();
  const { data: settings } = useSettings();
  useTheme(settings?.theme);
  const { data, error, isLoading } = useQuery({
    queryKey: qk.listeners,
    queryFn: () => api<ListenersOverview>("GET", "/ports/listeners"),
    refetchInterval: 2000,
    refetchIntervalInBackground: true,
    staleTime: 0,
  });
  const [confirming, setConfirming] = useState<number | null>(null);
  const [busy, setBusy] = useState<number | null>(null);
  const [notice, setNotice] = useState<{ text: string; ok: boolean } | null>(null);
  useEffect(() => {
    if (!notice) return;
    const t = window.setTimeout(() => setNotice(null), 4000);
    return () => window.clearTimeout(t);
  }, [notice]);

  const rows = useMemo(() => widgetRows(data?.items ?? []), [data]);

  const kill = async (l: HostListener) => {
    setConfirming(null);
    setBusy(l.port);
    try {
      const r = await actions.killPort(l.port);
      const what = r.method === "lpm_service" ? "stopped the PortPilot service" : `killed ${r.process_name ?? "process"}`;
      setNotice({ text: `:${l.port} ${what}${r.freed ? " — port is free" : " — port still busy"}`, ok: r.freed });
    } catch (e) {
      setNotice({ text: `:${l.port} ${(e as Error).message}`, ok: false });
    } finally {
      setBusy(null);
      invalidateRuntime(qc);
    }
  };

  return (
    <div className="flex h-screen flex-col bg-bg text-sm text-fg">
      <header className="flex items-center gap-2 border-b border-line px-3 py-2">
        <Logo size={20} className="shrink-0" />
        <span className="font-semibold">{APP_NAME}</span>
        <span className="text-muted">·</span>
        <span className="font-medium">{rows.length} ports</span>
        <span className={`ml-auto h-2 w-2 rounded-full ${error ? "bg-red-500" : "bg-emerald-500"}`} title={error ? "PortPilot not reachable" : "live"} />
        <button
          className="rounded-md bg-emerald-600 px-2.5 py-1 text-xs font-medium text-white hover:bg-emerald-700"
          onClick={openFullWindow}
          title="Open the full PortPilot window"
        >
          Open PortPilot ↗
        </button>
      </header>

      <main className="relative min-h-0 flex-1 overflow-auto">
        {isLoading && <p className="p-4 text-center text-muted">Scanning ports…</p>}
        {error && !data && <p className="p-4 text-center text-red-600 dark:text-red-400">Can't reach PortPilot: {(error as Error).message}</p>}
        {data && rows.length === 0 && <p className="p-4 text-center text-muted">Nothing listening here.</p>}
        {rows.length > 0 && (
          <table className="min-w-full whitespace-nowrap">
            <tbody>
              {rows.map((l) => {
                const place = placeOf(l);
                const folder = folderOf(l);
                return (
                  <tr key={`${l.port}-${l.pid ?? ""}`} className="group border-b border-line/60 hover:bg-hover">
                    <td className={`py-1.5 pl-3 pr-2 font-mono font-semibold ${l.managed_by ? "text-emerald-600 dark:text-emerald-400" : "text-sky-600 dark:text-sky-400"}`}>{l.port}</td>
                    <td className="py-1.5 pr-3">
                      <div>{l.process_name ?? "unknown"}{l.pid ? <span className="text-xs text-muted"> · pid {l.pid}</span> : null}</div>
                      <div className="text-xs text-muted" title={l.command ?? undefined}>
                        {[place, folder && folder !== place ? folder : ""].filter(Boolean).join(" · ") || "—"}
                      </div>
                    </td>
                    <td className="w-full" />
                    <td className={`${PINNED} py-1.5 pl-2 pr-3`} data-testid="widget-actions">
                      <span className="flex items-center justify-end gap-1">
                        <button
                          className="rounded border border-line px-2 py-0.5 text-xs hover:bg-surface"
                          aria-label={`Open port ${l.port}`}
                          title={`Open http://localhost:${l.port}`}
                          onClick={() => openExternal(`http://localhost:${l.port}`)}
                        >
                          Open
                        </button>
                        {l.system ? (
                          <span className="px-1 text-xs text-muted" title="System process: PortPilot won't kill it">system</span>
                        ) : confirming === l.port ? (
                          <>
                            <button className="rounded bg-red-600 px-2 py-0.5 text-xs text-white hover:bg-red-700" onClick={() => kill(l)}>
                              Kill
                            </button>
                            <button className="rounded border border-line px-2 py-0.5 text-xs hover:bg-surface" onClick={() => setConfirming(null)}>
                              No
                            </button>
                          </>
                        ) : (
                          <button
                            disabled={busy === l.port}
                            aria-label={`Kill process on port ${l.port}`}
                            className="rounded border border-red-300 px-2 py-0.5 text-xs text-red-700 hover:bg-red-50 disabled:opacity-40 dark:border-red-800 dark:text-red-400 dark:hover:bg-red-950"
                            onClick={() => setConfirming(l.port)}
                          >
                            {busy === l.port ? "…" : "Kill"}
                          </button>
                        )}
                      </span>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </main>

      {notice && (
        <div
          role="status"
          className={`pointer-events-auto fixed inset-x-3 bottom-3 z-20 rounded-md border border-line bg-surface px-3 py-1.5 text-xs shadow-lg ${notice.ok ? "text-emerald-700 dark:text-emerald-400" : "text-red-700 dark:text-red-400"}`}
          onClick={() => setNotice(null)}
        >
          {notice.text}
        </div>
      )}
    </div>
  );
}
