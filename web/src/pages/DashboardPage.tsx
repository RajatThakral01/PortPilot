import { useMemo, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { actions, useAction, useListeners, useProjects } from "../api/queries";
import type { ProjectStatus } from "../api/types";
import { ProjectCard } from "../components/ProjectCard";
import { Button, Empty, inputCls } from "../components/ui";
import { takeOver } from "../lib/runner";
import { RunFolderButtons } from "../components/RunDialogs";
import { isDevListener } from "./ListenersView";
import { useKeyboardShortcuts } from "../hooks/useKeyboardShortcuts";
import { SectionHeader } from "../components/SectionHeader";

const filters: { id: ProjectStatus | "all"; label: string }[] = [
  { id: "all", label: "All" },
  { id: "running", label: "Running" },
  { id: "partial", label: "Partial" },
  { id: "degraded", label: "Degraded" },
  { id: "stopped", label: "Stopped" },
];

/** Projects section: grid with search, status filter and keyboard shortcuts. */
export function ProjectsSection() {
  const { data, isLoading, error } = useProjects();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState<ProjectStatus | "all">("all");
  const [focus, setFocus] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  const start = useAction(actions.startProject);
  const stop = useAction(actions.stopProject);
  const restart = useAction(actions.restartProject);

  const projects = useMemo(() => {
    const n = q.toLowerCase();
    return (data ?? [])
      .filter((p) => status === "all" || p.status === status)
      .filter((p) => !n || p.name.toLowerCase().includes(n) || p.root_path.toLowerCase().includes(n) || p.tags.some((t) => t.includes(n)));
  }, [data, q, status]);

  const focused = projects[Math.min(focus, projects.length - 1)];
  useKeyboardShortcuts({
    "/": () => search.current?.focus(),
    j: () => setFocus((f) => Math.min(f + 1, projects.length - 1)),
    k: () => setFocus((f) => Math.max(f - 1, 0)),
    s: () => focused && start.mutate(focused.id),
    x: () => focused && stop.mutate(focused.id),
    r: () => focused && restart.mutate(focused.id),
  });

  const counts = useMemo(() => {
    const all = data ?? [];
    const services = all.flatMap((p) => p.services);
    return { projects: all.length, running: services.filter((s) => s.state === "running").length, services: services.length };
  }, [data]);

  if (error) return <Empty title="Cannot reach PortPilot">{(error as Error).message}</Empty>;

  return (
    <div className="flex flex-col gap-5">
      <SectionHeader className="flex flex-wrap items-end gap-4">
        <div>
          <h2 className="text-xl font-semibold">Projects</h2>
          <p className="text-sm text-muted">
            {counts.projects} projects · {counts.running}/{counts.services} services running
          </p>
        </div>
        <span className="flex-1" />
        <RunFolderButtons />
        <input
          ref={search}
          className={`${inputCls} w-64`}
          placeholder="Search projects  ( / )"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          aria-label="Search projects"
        />
        <div className="flex rounded-md border border-line p-0.5">
          {filters.map((f) => (
            <button
              key={f.id}
              onClick={() => setStatus(f.id)}
              className={`rounded px-2 py-1 text-xs ${status === f.id ? "bg-hover font-medium" : "text-muted"}`}
            >
              {f.label}
            </button>
          ))}
        </div>
      </SectionHeader>
      {isLoading ? (
        <p className="text-sm text-muted">Loading…</p>
      ) : (data ?? []).length === 0 ? (
        <GetStarted />
      ) : projects.length === 0 ? (
        <Empty title="Nothing matches the filter" />
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
          {projects.map((p) => (
            <ProjectCard key={p.id} project={p} focused={focused?.id === p.id && projects.length > 1} />
          ))}
        </div>
      )}
      <p className="text-xs text-muted">
        Shortcuts: <kbd>/</kbd> search · <kbd>j</kbd>/<kbd>k</kbd> select · <kbd>s</kbd> start · <kbd>x</kbd> stop · <kbd>r</kbd> restart
      </p>
    </div>
  );
}

/** Empty dashboard: how to get the first projects in, plus dev servers already running. */
export function GetStarted() {
  const qc = useQueryClient();
  const { data } = useListeners();
  const dev = (data?.items ?? []).filter((l) => isDevListener(l) && !l.managed_by);
  return (
    <div className="flex flex-col gap-4">
      <section className="card p-5">
        <h2 className="text-base font-semibold">Get started</h2>
        <p className="mt-1 text-sm text-muted">PortPilot doesn't know any of your projects yet. Pick one of these:</p>
        <div className="mt-4 grid grid-cols-1 gap-3 md:grid-cols-3">
          <div className="flex flex-col gap-2 rounded-md border border-line p-4">
            <h3 className="font-medium">1 · Run one project now</h3>
            <p className="flex-1 text-sm text-muted">Choose a project folder. PortPilot detects its services, gives them free ports and starts them. Output appears in the runner below.</p>
            <RunFolderButtons />
          </div>
          <div className="flex flex-col gap-2 rounded-md border border-line p-4">
            <h3 className="font-medium">2 · Find all your projects</h3>
            <p className="flex-1 text-sm text-muted">Point PortPilot at the folder that holds your code (e.g. <span className="font-mono">C:\code</span>) and scan it. Every project inside shows up here.</p>
            <a href="#scan" className="self-start rounded-md border border-line px-3 py-1.5 text-sm font-medium hover:bg-hover">Go to Scan ↓</a>
          </div>
          <div className="flex flex-col gap-2 rounded-md border border-line p-4">
            <h3 className="font-medium">3 · See what's using ports</h3>
            <p className="flex-1 text-sm text-muted">Every listening port on this computer, which program holds it, and buttons to open, run in PortPilot or kill it.</p>
            <a href="#ports" className="self-start rounded-md border border-line px-3 py-1.5 text-sm font-medium hover:bg-hover">Go to Ports ↓</a>
          </div>
        </div>
      </section>
      <section className="card p-5">
        <h2 className="text-base font-semibold">Dev servers already running on this computer</h2>
        {dev.length === 0 ? (
          <p className="mt-1 text-sm text-muted">
            None right now. When you start a dev server yourself (for example <span className="font-mono">npm run dev</span>), it shows up here so you can move it into PortPilot.
          </p>
        ) : (
          <ul className="mt-2 divide-y divide-line text-sm">
            {dev.map((l) => (
              <li key={l.port} className="flex flex-wrap items-center gap-2 py-2">
                <span className="w-16 font-mono font-medium">:{l.port}</span>
                <span className="flex-1 truncate" title={l.project_root ?? l.cwd ?? ""}>
                  {l.process_name ?? l.container ?? "unknown"} <span className="text-muted">{l.project_root ?? l.cwd ?? ""}</span>
                </span>
                <a className="rounded-md border border-line px-2 py-1 text-xs font-medium hover:bg-hover" href={`http://localhost:${l.port}`} target="_blank" rel="noreferrer">
                  Open ↗
                </a>
                {l.project_root && !l.system && (
                  <Button size="sm" variant="primary" onClick={() => takeOver(l, qc)}>▶ Run in PortPilot</Button>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
