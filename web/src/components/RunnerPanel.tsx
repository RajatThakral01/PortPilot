import { useEffect, useMemo } from "react";
import { Link } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { actions, invalidateRuntime, useProjects } from "../api/queries";
import { runner, runnerTabs, useRunner } from "../lib/runner";
import { RunFolderButtons } from "./RunDialogs";
import { LogViewer } from "./LogViewer";
import { StatusBadge } from "./StatusBadge";
import { toast } from "./Toasts";
import { Button } from "./ui";

/** Bottom "terminal" panel: live output of every running service. */
export function RunnerPanel() {
  const st = useRunner();
  const qc = useQueryClient();
  const { data: projects } = useProjects();
  const tabs = useMemo(() => runnerTabs(projects ?? [], st.pinned), [projects, st.pinned]);
  const running = tabs.filter((t) => t.active).length;

  // Keep services that were running as tabs after they stop (to read crash output).
  useEffect(() => {
    const active = tabs.filter((t) => t.active).map((t) => t.service.id);
    if (active.some((id) => !st.pinned.includes(id))) runner.pin(active);
  }, [tabs, st.pinned]);

  const current = tabs.find((t) => t.service.id === st.selected) ?? tabs[0];

  if (!st.open) {
    return (
      <button
        onClick={() => runner.open()}
        className="fixed bottom-3 right-3 z-30 flex items-center gap-2 rounded-full border border-line bg-surface px-3 py-1.5 text-sm shadow-lg hover:bg-hover"
        title="Show the runner (live output of running services)"
      >
        <span className={`h-2 w-2 rounded-full ${running ? "bg-emerald-500" : "bg-zinc-400"}`} />
        Runner · {running} running
      </button>
    );
  }

  const op = (fn: () => Promise<unknown>, ok: string) =>
    fn()
      .then(() => toast.success(ok))
      .catch((e: Error) => toast.error(e.message))
      .finally(() => invalidateRuntime(qc));

  return (
    <section className="fixed inset-x-0 bottom-0 z-30 flex h-[40vh] flex-col border-t border-line bg-surface shadow-2xl" aria-label="Runner">
      <div className="flex items-center gap-2 border-b border-line px-3 py-1.5">
        <strong className="text-sm">Runner</strong>
        <span className="text-xs text-muted">{running} running</span>
        <div className="flex flex-1 gap-1 overflow-x-auto" role="tablist">
          {tabs.map((t) => (
            <div
              key={t.service.id}
              className={`flex shrink-0 items-center gap-1 rounded-md border px-2 py-0.5 text-xs ${
                current?.service.id === t.service.id ? "border-emerald-500 bg-hover" : "border-line"
              }`}
            >
              <button role="tab" aria-selected={current?.service.id === t.service.id} className="flex items-center gap-1.5" onClick={() => runner.select(t.service.id)}>
                <StatusBadge state={t.service.state} compact />
                {t.project.name}/{t.service.name}
                {t.service.protected && <span title="Protected from Stop all">🛡</span>}
              </button>
              {!t.active && (
                <button className="text-muted hover:text-fg" onClick={() => runner.unpin(t.service.id)} aria-label={`Close ${t.service.name}`}>
                  ×
                </button>
              )}
            </div>
          ))}
        </div>
        <RunFolderButtons size="sm" variant="default" />
        <Button size="sm" variant="ghost" onClick={() => runner.close()} aria-label="Hide runner">
          ▾ Hide
        </Button>
      </div>
      {current ? (
        <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
          <div className="flex flex-wrap items-center gap-2 text-sm">
            <Link to={`/projects/${current.project.id}`} className="font-medium hover:underline">
              {current.project.name} / {current.service.name}
            </Link>
            <StatusBadge state={current.service.state} />
            {current.service.port && <span className="font-mono text-xs text-muted">:{current.service.port}</span>}
            {current.service.message && <span className="truncate text-xs text-muted">{current.service.message}</span>}
            <span className="flex-1" />
            {current.service.url && current.active && (
              <a className="rounded-md border border-line px-2 py-1 text-xs hover:bg-hover" href={current.service.url} target="_blank" rel="noreferrer">
                Open ↗
              </a>
            )}
            {current.active ? (
              <>
                <Button size="sm" onClick={() => op(() => actions.restartService(current.service.id), "Restarting")}>Restart</Button>
                <Button size="sm" variant="danger" onClick={() => op(() => actions.stopService(current.service.id), "Stopping")}>Stop</Button>
              </>
            ) : (
              <Button size="sm" variant="primary" onClick={() => op(() => actions.startService(current.service.id), "Starting")}>▶ Start</Button>
            )}
          </div>
          <div className="min-h-0 flex-1">
            <LogViewer key={current.service.id} serviceId={current.service.id} serviceName={current.service.name} compact />
          </div>
        </div>
      ) : (
        <div className="grid flex-1 place-items-center p-6 text-center text-sm text-muted">
          <div className="flex flex-col items-center gap-2">
            <p>Nothing is running. Run a folder, or press Start on a project — its live output appears here.</p>
            <RunFolderButtons />
          </div>
        </div>
      )}
    </section>
  );
}
