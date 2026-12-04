import { useState } from "react";
import { Link } from "react-router-dom";
import { actions, checkPort, useAction, useListeners, usePorts } from "../api/queries";
import type { PortCheck } from "../api/types";
import { StatusBadge } from "../components/StatusBadge";
import { toast } from "../components/Toasts";
import { PortInput } from "../components/PortInput";
import { Button, Empty, inputCls } from "../components/ui";
import { killPrompt } from "./ListenersView";
import { ListenersView } from "./ListenersView";
import { timeAgo } from "../lib/format";
import { SectionHeader } from "../components/SectionHeader";

/** Ports section: every listening port, plus PortPilot's allocations (collapsed). */
export function PortsSection() {
  return (
    <div className="flex flex-col gap-4">
      <SectionHeader>
        <h2 className="text-xl font-semibold">Ports</h2>
        <p className="text-sm text-muted">Everything listening on this computer. Open and Kill stay at the right edge when you scroll sideways.</p>
      </SectionHeader>
      <ListenersView />
      <details className="card p-4">
        <summary className="cursor-pointer text-sm font-semibold">PortPilot port allocations, blocklist and port check</summary>
        <div className="mt-4">
          <AllocationsView />
        </div>
      </details>
    </div>
  );
}

/** Port allocations, blocklist and a port checker. */
function AllocationsView() {
  const { data } = usePorts();
  const reassign = useAction(actions.reassignPort, { success: "Port reassigned" });
  const release = useAction(actions.releasePort, { success: "Port released" });
  const block = useAction((v: { port: number; reason: string }) => actions.blockPort(v.port, v.reason), { success: "Port blocked" });
  const unblock = useAction(actions.unblockPort);
  const [pin, setPin] = useState<{ id: string; port: string } | null>(null);
  const pinAction = useAction((v: { id: string; port: number }) => actions.pinPort(v.id, v.port), { success: "Port pinned" });
  const [checkValue, setCheckValue] = useState("");
  const [check, setCheck] = useState<PortCheck | null>(null);
  const [blockPort, setBlockPort] = useState("");
  const [reason, setReason] = useState("");
  const [checking, setChecking] = useState(false);
  const listeners = useListeners();
  const runCheck = (port: number) => {
    setChecking(true);
    checkPort(port)
      .then(setCheck)
      .catch((x: Error) => toast.error(x.message))
      .finally(() => setChecking(false));
  };

  return (
    <div className="flex flex-col gap-6">
      {data && <p className="text-sm text-muted">Allocation range {data.range.start}–{data.range.end}. Ports stay with a service after it stops.</p>}
      {!data || data.items.length === 0 ? (
        <Empty title="No ports allocated yet">Ports are assigned the first time a service starts.</Empty>
      ) : (
        <div className="card overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="border-b border-line text-left text-xs uppercase tracking-wide text-muted">
              <tr>
                <th className="px-3 py-2">Port</th>
                <th className="px-3 py-2">Service</th>
                <th className="px-3 py-2">State</th>
                <th className="px-3 py-2">Last used</th>
                <th className="px-3 py-2 text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {data.items.map((a) => {
                const active = ["starting", "running", "unhealthy", "stopping"].includes(a.state);
                return (
                  <tr key={a.port}>
                    <td className="px-3 py-2 font-mono">
                      {a.port} {a.pinned && <span className="ml-1 rounded bg-hover px-1 text-xs font-sans">pinned</span>}
                    </td>
                    <td className="px-3 py-2">
                      <Link to={`/projects/${a.project_id}`} className="hover:underline">{a.project_name}</Link> / {a.service_name}
                    </td>
                    <td className="px-3 py-2"><StatusBadge state={a.state} /></td>
                    <td className="px-3 py-2 text-muted">{timeAgo(a.last_used_at)}</td>
                    <td className="px-3 py-2">
                      {pin?.id === a.service_id ? (
                        <form
                          className="flex justify-end gap-1"
                          onSubmit={(e) => {
                            e.preventDefault();
                            pinAction.mutate({ id: a.service_id, port: Number(pin.port) }, { onSuccess: () => setPin(null) });
                          }}
                        >
                          <input className={`${inputCls} w-24`} autoFocus value={pin.port} onChange={(e) => setPin({ ...pin, port: e.target.value.replace(/\D/g, "") })} aria-label="Port" />
                          <Button size="sm" type="submit" variant="primary">Pin</Button>
                          <Button size="sm" type="button" onClick={() => setPin(null)}>Cancel</Button>
                        </form>
                      ) : (
                        <div className="flex justify-end gap-1">
                          <Button size="sm" disabled={active} onClick={() => setPin({ id: a.service_id, port: String(a.port) })}>Pin…</Button>
                          <Button size="sm" disabled={active} onClick={() => reassign.mutate(a.service_id)}>Reassign</Button>
                          <Button size="sm" variant="danger" disabled={active} onClick={() => release.mutate(a.service_id)}>Release</Button>
                        </div>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      <div className="grid grid-cols-1 gap-6 md:grid-cols-2">
        <section className="card flex flex-col gap-3 p-4">
          <h2 className="font-semibold">Check a port</h2>
          <p className="text-xs text-muted">See whether a port is free and, if not, which program is using it.</p>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              runCheck(Number(checkValue));
            }}
          >
            <PortInput value={checkValue} onChange={setCheckValue} listeners={listeners.data?.items} label="Port to check" placeholder="e.g. 3000" />
            <Button type="submit" disabled={!checkValue || checking}>{checking ? "Checking…" : "Check"}</Button>
          </form>
          {check && <PortCheckResult check={check} onChanged={() => runCheck(check.port)} />}
        </section>
        <section className="card flex flex-col gap-3 p-4">
          <h2 className="font-semibold">Blocklist</h2>
          <p className="text-xs text-muted">PortPilot never gives these ports to a service (for example, ports another tool needs).</p>
          <form
            className="flex flex-wrap gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              block.mutate({ port: Number(blockPort), reason }, { onSuccess: () => { setBlockPort(""); setReason(""); } });
            }}
          >
            <PortInput value={blockPort} onChange={setBlockPort} listeners={listeners.data?.items} label="Port to block" className="w-28" />
            <input className={`${inputCls} flex-1`} value={reason} onChange={(e) => setReason(e.target.value)} placeholder="reason (optional)" aria-label="Reason" />
            <Button type="submit" disabled={!blockPort}>Block</Button>
          </form>
          {data?.blocklist.length ? (
            <ul className="divide-y divide-line text-sm">
              {data.blocklist.map((b) => (
                <li key={b.port} className="flex items-center gap-2 py-1.5">
                  <span className="w-16 font-mono">{b.port}</span>
                  <span className="flex-1 text-muted">{b.reason}{b.expires_at && ` · until ${new Date(b.expires_at).toLocaleTimeString()}`}</span>
                  <Button size="sm" onClick={() => unblock.mutate(b.port)}>Remove</Button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-sm text-muted">No blocked ports.</p>
          )}
        </section>
      </div>
    </div>
  );
}

/** Answer of "Check a port": who uses it, plus Open/Kill shortcuts. */
function PortCheckResult({ check, onChanged }: { check: PortCheck; onChanged: () => void }) {
  const h = check.holder;
  const free = check.probe === "free";
  return (
    <div className="flex flex-col gap-2 rounded-md border border-line p-3 text-sm" role="status">
      <p className={free ? "font-medium text-emerald-700 dark:text-emerald-400" : "font-medium text-red-700 dark:text-red-400"}>{check.summary}</p>
      {h && (
        <dl className="grid grid-cols-[6rem_1fr] gap-x-2 gap-y-0.5 text-xs">
          <dt className="text-muted">Program</dt>
          <dd>{h.container ?? h.process_name ?? "unknown"}{h.pid != null && ` (pid ${h.pid})`}</dd>
          {(h.project_root ?? h.cwd) && (
            <>
              <dt className="text-muted">Folder</dt>
              <dd className="break-all font-mono">{h.project_root ?? h.cwd}</dd>
            </>
          )}
          {h.command && (
            <>
              <dt className="text-muted">Command</dt>
              <dd className="break-all font-mono">{h.command}</dd>
            </>
          )}
          <dt className="text-muted">Address</dt>
          <dd className="font-mono">{h.addresses.join(", ")}</dd>
        </dl>
      )}
      {check.allocation && (
        <p className="text-xs">
          Reserved for{" "}
          <Link className="underline" to={`/projects/${check.allocation.project_id}`}>
            {check.allocation.project_name} / {check.allocation.service_name}
          </Link>
          {check.allocation.pinned && " (pinned)"}
        </p>
      )}
      {!free && (
        <div className="flex gap-2">
          <a className="rounded-md border border-line px-2 py-1 text-xs font-medium hover:bg-hover" href={`http://localhost:${check.port}`} target="_blank" rel="noreferrer">
            Open ↗
          </a>
          {h && !h.system && (h.pid != null || h.managed_by) && (
            <Button
              size="sm"
              variant="danger"
              onClick={() => {
                if (!window.confirm(killPrompt(h))) return;
                actions
                  .killPort(check.port)
                  .then((r) => (r.freed ? toast.success : toast.info)(`Port ${check.port}${r.freed ? " is free now" : " is still busy"}`))
                  .catch((x: Error) => toast.error(x.message))
                  .finally(onChanged);
              }}
            >
              Kill
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
