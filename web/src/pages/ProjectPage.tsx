import { useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { actions, useAction, useProject } from "../api/queries";
import { StatusBadge } from "../components/StatusBadge";
import { Button, Empty, Tabs, inputCls } from "../components/ui";
import { ConfigTab } from "./project/ConfigTab";
import { LogsTab } from "./project/LogsTab";
import { RunsTab } from "./project/RunsTab";
import { ServicesTab } from "./project/ServicesTab";

type Tab = "services" | "logs" | "config" | "runs";

/** Project detail with tabs. */
export function ProjectPage() {
  const { id = "" } = useParams();
  const [params, setParams] = useSearchParams();
  const tab = (params.get("tab") as Tab) || "services";
  const { data: p, isLoading, error } = useProject(id);
  const navigate = useNavigate();
  const start = useAction(actions.startProject, { projectId: id, success: "Starting project" });
  const stop = useAction(actions.stopProject, { projectId: id, success: "Stopping project" });
  const restart = useAction(actions.restartProject, { projectId: id, success: "Restarting project" });
  const del = useAction(actions.deleteProject, { success: "Project removed" });
  const rename = useAction((v: { name: string; tags: string[] }) => actions.updateProject(id, v), { projectId: id, success: "Saved" });
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState("");
  const [tags, setTags] = useState("");

  if (isLoading) return <p className="text-sm text-muted">Loading…</p>;
  if (error || !p) return <Empty title="Project not found"><Link to="/" className="underline">Back to dashboard</Link></Empty>;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-start gap-3">
        <div className="min-w-0 flex-1">
          <Link to="/" className="text-xs text-muted hover:text-fg">← Projects</Link>
          {editing ? (
            <form
              className="mt-1 flex flex-wrap gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                rename.mutate({ name, tags: tags.split(",").map((t) => t.trim()).filter(Boolean) }, { onSuccess: () => setEditing(false) });
              }}
            >
              <input className={inputCls} value={name} onChange={(e) => setName(e.target.value)} aria-label="Project name" />
              <input className={inputCls} value={tags} onChange={(e) => setTags(e.target.value)} placeholder="tags, comma separated" aria-label="Tags" />
              <Button type="submit" size="sm" variant="primary">Save</Button>
              <Button type="button" size="sm" onClick={() => setEditing(false)}>Cancel</Button>
            </form>
          ) : (
            <h1 className="mt-1 flex items-center gap-3 text-xl font-semibold">
              {p.name}
              <StatusBadge state={p.status} />
              <button
                className="text-xs font-normal text-muted hover:text-fg"
                onClick={() => {
                  setName(p.name);
                  setTags(p.tags.join(", "));
                  setEditing(true);
                }}
              >
                edit
              </button>
            </h1>
          )}
          <p className="truncate font-mono text-xs text-muted">{p.root_path}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="primary" onClick={() => start.mutate(p.id)} disabled={start.isPending}>Start all</Button>
          <Button onClick={() => stop.mutate(p.id)} disabled={stop.isPending || p.status === "stopped"}>Stop all</Button>
          <Button onClick={() => restart.mutate(p.id)} disabled={restart.isPending}>Restart</Button>
          <Button
            variant="danger"
            disabled={p.status !== "stopped"}
            title={p.status !== "stopped" ? "Stop all services first" : "Remove from PortPilot (files are not touched)"}
            onClick={() => {
              if (window.confirm(`Remove "${p.name}" from PortPilot? Files on disk are not touched.`)) {
                del.mutate(p.id, { onSuccess: () => navigate("/") });
              }
            }}
          >
            Remove
          </Button>
        </div>
      </div>
      <Tabs<Tab>
        tabs={[
          { id: "services", label: `Services (${p.services.length})` },
          { id: "logs", label: "Logs" },
          { id: "config", label: "Config & links" },
          { id: "runs", label: "Runs" },
        ]}
        value={tab}
        onChange={(t) => setParams({ tab: t })}
      />
      {tab === "services" && <ServicesTab project={p} />}
      {tab === "logs" && <LogsTab project={p} />}
      {tab === "config" && <ConfigTab project={p} />}
      {tab === "runs" && <RunsTab project={p} />}
    </div>
  );
}
