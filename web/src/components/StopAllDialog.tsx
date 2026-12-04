import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { actions, invalidateRuntime, useProjects } from "../api/queries";
import type { Project } from "../api/types";
import { isActive } from "../lib/runner";
import { toast } from "./Toasts";
import { Button, Modal, inputCls } from "./ui";

/** A running service in the Stop all plan. */
export interface PlanItem {
  id: string;
  label: string;
  port: number | null;
}

/** What Stop all would do: normal services stop, protected ones keep running. */
export function stopAllPlan(projects: Project[]): { stop: PlanItem[]; protectedRunning: PlanItem[] } {
  const stop: PlanItem[] = [];
  const protectedRunning: PlanItem[] = [];
  for (const p of projects) {
    for (const s of p.services) {
      if (!isActive(s)) continue;
      const item = { id: s.id, label: `${p.name}/${s.name}`, port: s.port };
      (s.protected ? protectedRunning : stop).push(item);
    }
  }
  return { stop, protectedRunning };
}

/** Plain-language result of Stop all. */
export function stopAllMessage(r: { stopped: number; skipped_protected: string[]; still_running: string[] }): string {
  const parts = [`Stopped ${r.stopped} service${r.stopped === 1 ? "" : "s"}`];
  if (r.skipped_protected.length) parts.push(`kept ${r.skipped_protected.length} protected running`);
  if (r.still_running.length) parts.push(`still running: ${r.still_running.join(", ")}`);
  return parts.join(" · ");
}

/** Header button + confirmation dialog for a safe "Stop all". */
export function StopAllButton() {
  const qc = useQueryClient();
  const { data: projects } = useProjects();
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState("");
  const [include, setInclude] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);

  const plan = stopAllPlan(projects ?? []);
  const total = plan.stop.length + include.length;
  const close = () => {
    setOpen(false);
    setTyped("");
    setInclude([]);
  };

  const run = async () => {
    setBusy(true);
    try {
      const r = await actions.stopAll(include);
      (r.still_running.length ? toast.info : toast.success)(stopAllMessage(r));
      close();
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setBusy(false);
      invalidateRuntime(qc);
    }
  };

  return (
    <>
      <Button size="sm" variant="danger" onClick={() => setOpen(true)} title="Stop all running PortPilot services">
        ⏻ Stop all
      </Button>
      <Modal
        open={open}
        title="Stop all running services?"
        onClose={close}
        footer={
          <>
            <Button onClick={close}>Cancel</Button>
            <Button variant="danger" disabled={busy || typed !== "STOP" || total === 0} onClick={run}>
              {busy ? "Stopping…" : `Stop ${total} service${total === 1 ? "" : "s"}`}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-4 text-sm">
          <p className="text-muted">
            Each service gets a normal shutdown (in reverse dependency order) and is only forced if it doesn't exit in time.
            Programs PortPilot didn't start are never touched.
          </p>
          <div>
            <h3 className="mb-1 font-medium">Will stop ({plan.stop.length})</h3>
            {plan.stop.length ? (
              <ul className="max-h-40 overflow-y-auto rounded-md border border-line text-xs">
                {plan.stop.map((i) => (
                  <li key={i.id} className="flex justify-between border-b border-line px-2 py-1 last:border-0">
                    <span>{i.label}</span>
                    {i.port && <span className="font-mono text-muted">:{i.port}</span>}
                  </li>
                ))}
              </ul>
            ) : (
              <p className="text-xs text-muted">No unprotected services are running.</p>
            )}
          </div>
          {plan.protectedRunning.length > 0 && (
            <div>
              <h3 className="mb-1 font-medium">🛡 Protected — keep running ({plan.protectedRunning.length})</h3>
              <p className="mb-1 text-xs text-muted">Tick one only if you really want to stop it too.</p>
              <ul className="rounded-md border border-line text-xs">
                {plan.protectedRunning.map((i) => (
                  <li key={i.id} className="border-b border-line px-2 py-1 last:border-0">
                    <label className="flex items-center gap-2">
                      <input
                        type="checkbox"
                        checked={include.includes(i.id)}
                        onChange={(e) => setInclude((x) => (e.target.checked ? [...x, i.id] : x.filter((y) => y !== i.id)))}
                      />
                      Also stop {i.label}
                      {i.port && <span className="font-mono text-muted">:{i.port}</span>}
                    </label>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <label className="flex flex-col gap-1">
            <span>
              Type <strong className="font-mono">STOP</strong> to confirm
            </span>
            <input className={`${inputCls} font-mono`} value={typed} onChange={(e) => setTyped(e.target.value)} autoFocus aria-label="Type STOP to confirm" autoComplete="off" />
          </label>
        </div>
      </Modal>
    </>
  );
}
