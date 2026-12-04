import { useState } from "react";
import { actions, useAction } from "../../api/queries";
import type { Project, Service } from "../../api/types";
import { PortPill } from "../../components/PortPill";
import { StatusBadge } from "../../components/StatusBadge";
import { Button } from "../../components/ui";
import { commandLine, frameworkLabel, timeAgo } from "../../lib/format";
import { ServiceEditDrawer } from "./ServiceEditDrawer";
import { askRunCommand } from "../../lib/run";

/** Services table with lifecycle actions and the edit drawer. */
export function ServicesTab({ project }: { project: Project }) {
  const [editing, setEditing] = useState<Service | "new" | null>(null);
  const start = useAction(actions.startService, { projectId: project.id });
  const stop = useAction(actions.stopService, { projectId: project.id });
  const restart = useAction(actions.restartService, { projectId: project.id });
  const del = useAction(actions.deleteService, { projectId: project.id, success: "Service deleted" });
  const nameOf = (id: string) => project.services.find((s) => s.id === id)?.name ?? "?";

  return (
    <div className="flex flex-col gap-3">
      <div className="card overflow-x-auto">
        <table className="w-full text-sm">
          <thead className="border-b border-line text-left text-xs uppercase tracking-wide text-muted">
            <tr>
              <th className="px-3 py-2">Service</th>
              <th className="px-3 py-2">State</th>
              <th className="px-3 py-2">Port</th>
              <th className="px-3 py-2">Command</th>
              <th className="px-3 py-2">Depends on</th>
              <th className="px-3 py-2 text-right">Actions</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-line">
            {project.services.length === 0 && (
              <tr>
                <td colSpan={6} className="px-3 py-4">
                  <div className="flex flex-wrap items-center gap-3">
                    <p className="flex-1 text-sm text-muted">PortPilot couldn't find how to run this project. Type the command you use, and it runs in the project folder.</p>
                    <Button variant="primary" onClick={() => askRunCommand(project)}>Add run command…</Button>
                  </div>
                </td>
              </tr>
            )}
            {project.services.map((s) => {
              const active = ["starting", "running", "unhealthy", "stopping"].includes(s.state);
              return (
                <tr key={s.id} className="align-top">
                  <td className="px-3 py-2">
                    <div className="font-medium">{s.name}</div>
                    <div className="text-xs text-muted">
                      {frameworkLabel[s.framework]} · {s.kind}
                      {s.working_dir && <> · <span className="font-mono">{s.working_dir}/</span></>}
                    </div>
                    {s.missing && <div className="text-xs text-amber-600">not found on last scan</div>}
                    {s.manual_url_hint && <div className="text-xs text-amber-600">set the API URL in environment.ts manually</div>}
                  </td>
                  <td className="px-3 py-2">
                    <StatusBadge state={s.state} />
                    {s.message && <div className="mt-0.5 max-w-48 text-xs text-muted">{s.message}</div>}
                    {s.started_at && <div className="text-xs text-muted">since {timeAgo(s.started_at)}</div>}
                    {s.adopted && <div className="text-xs text-muted">adopted (no logs until restart)</div>}
                  </td>
                  <td className="px-3 py-2">
                    <PortPill port={s.port} url={s.url} state={s.state} />
                    {s.preferred_port != null && <div className="text-xs text-muted">pinned</div>}
                  </td>
                  <td className="max-w-xs px-3 py-2 font-mono text-xs break-all">{commandLine(s.command)}</td>
                  <td className="px-3 py-2 text-xs">{s.depends_on.map(nameOf).join(", ") || "—"}</td>
                  <td className="px-3 py-2">
                    <div className="flex justify-end gap-1">
                      {active ? (
                        <Button size="sm" onClick={() => stop.mutate(s.id)} disabled={s.state === "stopping"}>Stop</Button>
                      ) : (
                        <Button size="sm" variant="primary" onClick={() => start.mutate(s.id)} disabled={s.missing}>Start</Button>
                      )}
                      <Button size="sm" onClick={() => restart.mutate(s.id)} disabled={s.missing}>Restart</Button>
                      <Button size="sm" onClick={() => setEditing(s)}>Edit</Button>
                      <Button
                        size="sm"
                        variant="danger"
                        disabled={active}
                        onClick={() => window.confirm(`Delete service "${s.name}"?`) && del.mutate(s.id)}
                        aria-label={`Delete ${s.name}`}
                      >
                        ✕
                      </Button>
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div>
        <Button onClick={() => setEditing("new")}>+ Add service</Button>
      </div>
      {editing && (
        <ServiceEditDrawer project={project} service={editing === "new" ? null : editing} onClose={() => setEditing(null)} />
      )}
    </div>
  );
}
