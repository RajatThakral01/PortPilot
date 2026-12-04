import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { actions, invalidateRuntime, useListeners } from "../api/queries";
import type { HostListener } from "../api/types";
import { toast } from "../components/Toasts";
import { PortInput } from "../components/PortInput";
import { Button, Empty, inputCls } from "../components/ui";
import { takeOver } from "../lib/runner";
import { timeAgo } from "../lib/format";

type Filter = "dev" | "lpm" | "all";

/** Pins a column to the right edge while the table scrolls sideways. */
export const STICKY = "sticky right-0 z-10 bg-surface shadow-[-10px_0_10px_-10px_rgba(0,0,0,0.35)]";

/** True for listeners that look like development servers. */
export function isDevListener(l: HostListener): boolean {
  return !!l.managed_by || (!l.system && (!!l.project_root || !!l.container || l.in_range));
}

/** Filters + text search over listeners. */
export function filterListeners(items: HostListener[], filter: Filter, q: string): HostListener[] {
  const n = q.trim().toLowerCase();
  return items
    .filter((l) => (filter === "all" ? true : filter === "lpm" ? !!l.managed_by : isDevListener(l)))
    .filter(
      (l) =>
        !n ||
        String(l.port).includes(n) ||
        (l.process_name ?? "").toLowerCase().includes(n) ||
        (l.project_root ?? l.cwd ?? "").toLowerCase().includes(n) ||
        (l.command ?? "").toLowerCase().includes(n),
    );
}

/** Number of listeners per filter (shown on the filter buttons). */
export function filterCounts(items: HostListener[]): Record<Filter, number> {
  return { all: items.length, dev: items.filter(isDevListener).length, lpm: items.filter((l) => !!l.managed_by).length };
}

/** Explanation shown when a filter has no rows. */
export function emptyFilterText(filter: Filter, total: number, range?: { start: number; end: number }): string {
  if (filter === "dev")
    return `No dev servers are running right now. A port counts as a dev server when its process runs from a project folder, in a container, or on PortPilot's port range${range ? ` (${range.start}–${range.end})` : ""}. ${total} other port${total === 1 ? " is" : "s are"} listening — see “All”.`;
  if (filter === "lpm") return "PortPilot isn't running any services yet. Start a project on the Dashboard, or use “Run a folder” in the runner.";
  return "Nothing is listening that matches.";
}

/** Unregistered project folders found behind listeners (deduplicated). */
export function addableRoots(items: HostListener[]): string[] {
  return [...new Set(items.filter((l) => l.project_root && !l.system && !l.registered_project_id && !l.managed_by).map((l) => l.project_root!))];
}

const folderName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

/** Confirmation text for killing a listener. */
export function killPrompt(l: Pick<HostListener, "port" | "pid" | "process_name" | "managed_by">): string {
  if (l.managed_by) return `Force-stop PortPilot service ${l.managed_by.project_name}/${l.managed_by.service_name} on port ${l.port}?`;
  return `Kill ${l.process_name ?? "the process"}${l.pid != null ? ` (pid ${l.pid})` : ""} and all its child processes to free port ${l.port}?`;
}

/** Host-wide port discovery: every listening TCP port, its process and folder. */
export function ListenersView() {
  const { data, isFetching, refetch, error } = useListeners();
  const qc = useQueryClient();
  const [filter, setFilter] = useState<Filter>("all");
  const [q, setQ] = useState("");
  const [adding, setAdding] = useState<string | null>(null);
  const [freePort, setFreePort] = useState("");
  const [killing, setKilling] = useState<number | null>(null);

  const kill = async (port: number, prompt: string) => {
    if (!window.confirm(prompt)) return;
    setKilling(port);
    try {
      const r = await actions.killPort(port);
      const what = r.method === "lpm_service" ? "PortPilot service stopped" : `killed ${r.process_name ?? "process"} (${r.killed_pids.length} process${r.killed_pids.length === 1 ? "" : "es"})`;
      (r.freed ? toast.success : toast.info)(`Port ${port}: ${what}${r.freed ? " — port is free" : " — port still busy"}`);
    } catch (e) {
      toast.error(`Port ${port}: ${(e as Error).message}`);
    } finally {
      setKilling(null);
      invalidateRuntime(qc);
      refetch();
    }
  };

  const items = useMemo(() => filterListeners(data?.items ?? [], filter, q), [data, filter, q]);
  const roots = useMemo(() => addableRoots(data?.items ?? []), [data]);
  const counts = useMemo(() => filterCounts(data?.items ?? []), [data]);

  const add = async (root: string) => {
    setAdding(root);
    try {
      await actions.registerProject(root);
      toast.success(`Added ${folderName(root)}`);
    } catch (e) {
      toast.error(`${folderName(root)}: ${(e as Error).message}`);
    } finally {
      setAdding(null);
      invalidateRuntime(qc);
      refetch();
    }
  };

  const addAll = async () => {
    for (const r of roots) await add(r);
  };

  if (error) return <Empty title="Port scan failed">{(error as Error).message}</Empty>;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="primary" onClick={() => refetch()} disabled={isFetching}>
          {isFetching ? "Scanning…" : "Scan ports"}
        </Button>
        {roots.length > 0 && (
          <Button onClick={addAll} disabled={!!adding}>
            Add {roots.length} detected project{roots.length > 1 ? "s" : ""}
          </Button>
        )}
        <span className="text-xs text-muted">
          {data ? `${data.items.length} listening ports · scanned ${timeAgo(data.scanned_at)}` : ""}
        </span>
        <form
          className="flex items-center gap-1"
          onSubmit={(e) => {
            e.preventDefault();
            const port = Number(freePort);
            const l = data?.items.find((x) => x.port === port);
            kill(port, l ? killPrompt(l) : `Kill whatever is listening on port ${port}?`).then(() => setFreePort(""));
          }}
        >
          <PortInput value={freePort} onChange={setFreePort} listeners={data?.items.filter((l) => !l.system)} label="Port to free" className="w-28" />
          <Button type="submit" variant="danger" disabled={!freePort || killing != null}>Free port</Button>
        </form>
        <span className="flex-1" />
        <input className={`${inputCls} w-56`} placeholder="Filter port, process, folder…" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Filter listeners" />
        <div className="flex rounded-md border border-line p-0.5">
          {([
            ["all", "All"],
            ["dev", "Dev servers"],
            ["lpm", "PortPilot"],
          ] as const).map(([id, label]) => (
            <button key={id} onClick={() => setFilter(id)} aria-pressed={filter === id} className={`rounded px-2 py-1 text-xs ${filter === id ? "bg-hover font-medium" : "text-muted"}`}>
              {label} ({counts[id]})
            </button>
          ))}
        </div>
      </div>

      {!data && isFetching ? (
        <p className="text-sm text-muted">Scanning ports…</p>
      ) : items.length === 0 ? (
        <Empty title={filter === "dev" ? "No dev servers running" : filter === "lpm" ? "No PortPilot services running" : "No matching listening ports"}>
          {q.trim() ? "Nothing matches the text filter." : emptyFilterText(filter, data?.items.length ?? 0, data?.range)}
        </Empty>
      ) : (
        <div className="card overflow-x-auto" data-testid="ports-scroll">
          <table className="w-full min-w-[52rem] text-sm">
            <thead className="border-b border-line text-left text-xs uppercase tracking-wide text-muted">
              <tr>
                <th className="px-3 py-2">Port</th>
                <th className="px-3 py-2">Process</th>
                <th className="px-3 py-2">Folder</th>
                <th className="px-3 py-2">PortPilot</th>
                <th className={`${STICKY} px-3 py-2 text-right`}>Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {items.map((l) => (
                <tr key={l.port} className="align-top">
                  <td className="px-3 py-2 whitespace-nowrap">
                    <span className="font-mono font-medium">{l.port}</span>
                    <div className="text-xs text-muted">{l.addresses.join(", ")}</div>
                  </td>
                  <td className="max-w-xs px-3 py-2">
                    <div className="font-medium">{l.container ?? l.process_name ?? "unknown"}</div>
                    <div className="text-xs text-muted">{l.pid != null ? `pid ${l.pid}` : l.container ? "container" : "pid hidden (run PortPilot elevated to see it)"}</div>
                    {l.command && <div className="truncate font-mono text-xs text-muted" title={l.command}>{l.command}</div>}
                  </td>
                  <td className="max-w-sm px-3 py-2">
                    {l.project_root ? (
                      <>
                        <div className="font-medium">{folderName(l.project_root)}</div>
                        <div className="truncate font-mono text-xs text-muted" title={l.project_root}>{l.project_root}</div>
                      </>
                    ) : l.cwd ? (
                      <div className="truncate font-mono text-xs text-muted" title={l.cwd}>{l.cwd}</div>
                    ) : (
                      <span className="text-xs text-muted">—</span>
                    )}
                  </td>
                  <td className="px-3 py-2 whitespace-nowrap">
                    {l.managed_by ? (
                      <Link to={`/projects/${l.managed_by.project_id}`} className="text-emerald-600 hover:underline dark:text-emerald-400">
                        {l.managed_by.project_name} / {l.managed_by.service_name}
                      </Link>
                    ) : l.registered_project_id ? (
                      <Link to={`/projects/${l.registered_project_id}`} className="text-sky-600 hover:underline dark:text-sky-400">
                        in PortPilot (started outside)
                      </Link>
                    ) : l.project_root && !l.system ? (
                      <Button size="sm" onClick={() => add(l.project_root!)} disabled={adding === l.project_root}>
                        {adding === l.project_root ? "Adding…" : "Add project"}
                      </Button>
                    ) : (
                      <span className="text-xs text-muted">{l.system ? "system" : "—"}</span>
                    )}
                  </td>
                  <td className={`${STICKY} px-3 py-2`} data-testid="port-actions">
                    <div className="flex justify-end gap-1 whitespace-nowrap">
                      <a
                        href={`http://localhost:${l.port}`}
                        target="_blank"
                        rel="noreferrer"
                        className="rounded-md border border-line px-2 py-1 text-xs font-medium hover:bg-hover"
                        title={`Open http://localhost:${l.port} in a new tab`}
                      >
                        Open ↗
                      </a>
                      {!l.managed_by && l.project_root && !l.system && (
                        <Button size="sm" variant="primary" onClick={() => takeOver(l, qc).then(() => refetch())} title="Stop the outside process and run this folder in PortPilot">
                          ▶ Run in PortPilot
                        </Button>
                      )}
                      {((l.pid != null && !l.system && !l.container) || l.managed_by) && (
                        <Button size="sm" variant="danger" disabled={killing === l.port} onClick={() => kill(l.port, killPrompt(l))} aria-label={`Kill port ${l.port}`}>
                          {killing === l.port ? "Killing…" : "Kill"}
                        </Button>
                      )}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
