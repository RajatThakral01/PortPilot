import { Link } from "react-router-dom";
import { actions, useAction } from "../api/queries";
import type { Project } from "../api/types";
import { ServiceRow } from "./ServiceRow";
import { runner } from "../lib/runner";
import { askRunCommand, openProject, openTarget, primaryService } from "../lib/run";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { StatusBadge } from "./StatusBadge";
import { Button } from "./ui";

/** Dashboard card: status, services and project-level actions. */
export function ProjectCard({ project, focused = false }: { project: Project; focused?: boolean }) {
  const start = useAction(actions.startProject, { projectId: project.id, success: `Starting ${project.name}` });
  const stop = useAction(actions.stopProject, { projectId: project.id, success: `Stopping ${project.name}` });
  const restart = useAction(actions.restartProject, { projectId: project.id, success: `Restarting ${project.name}` });
  const anyActive = project.status !== "stopped";
  const qc = useQueryClient();
  const [opening, setOpening] = useState(false);
  const main = primaryService(project);
  const open = () => {
    const target = openTarget();
    setOpening(true);
    openProject(project, qc, target).finally(() => setOpening(false));
  };
  return (
    <article className={`card flex flex-col gap-3 p-4 ${focused ? "ring-2 ring-emerald-500" : ""}`} data-project-id={project.id}>
      <header className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <Link to={`/projects/${project.id}`} className="block truncate text-base font-semibold hover:underline">
            {project.name}
          </Link>
          <p className="truncate font-mono text-xs text-muted" title={project.root_path}>{project.root_path}</p>
        </div>
        <StatusBadge state={project.status} />
      </header>
      {project.missing && <p className="text-xs text-amber-600">Folder not found on last scan.</p>}
      {project.tags.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {project.tags.map((t) => (
            <span key={t} className="rounded bg-hover px-1.5 py-0.5 text-xs">{t}</span>
          ))}
        </div>
      )}
      <div className="divide-y divide-line">
        {project.services.length === 0 ? (
          <div className="flex flex-wrap items-center gap-2 py-2">
            <p className="flex-1 text-sm text-muted">PortPilot couldn't find how to run this project.</p>
            <Button size="sm" variant="primary" onClick={() => askRunCommand(project)}>
              Add run command…
            </Button>
          </div>
        ) : (
          project.services.map((s) => <ServiceRow key={s.id} service={s} projectId={project.id} />)
        )}
      </div>
      <footer className="mt-auto flex flex-wrap gap-2">
        <Button
          variant="primary"
          size="sm"
          onClick={open}
          disabled={opening}
          title={main?.state === "running" && main.url ? `Open ${main.url}` : "Start it, then open it in the browser"}
        >
          {opening ? "Opening…" : "Open ↗"}
        </Button>
        <Button
          size="sm"
          onClick={() => {
            runner.pin(project.services.map((s) => s.id));
            runner.open(project.services[0]?.id);
            start.mutate(project.id);
          }}
          disabled={start.isPending || project.services.length === 0}
        >
          ▶ Run
        </Button>
        <Button size="sm" onClick={() => stop.mutate(project.id)} disabled={stop.isPending || !anyActive}>Stop</Button>
        <Button size="sm" onClick={() => restart.mutate(project.id)} disabled={restart.isPending || project.services.length === 0}>Restart</Button>
        {project.services.length > 0 && (
          <Button size="sm" variant="ghost" onClick={() => askRunCommand(project)} title="Type your own command to run this project">
            Command…
          </Button>
        )}
        <span className="flex-1" />
        <Link to={`/projects/${project.id}?tab=logs`} className="self-center text-xs text-muted hover:text-fg">Logs →</Link>
      </footer>
    </article>
  );
}
