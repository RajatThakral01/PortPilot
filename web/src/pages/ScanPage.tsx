import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { FolderPickerButton } from "../components/FolderPicker";
import { runFolder, runProject } from "../lib/runner";
import { actions, qk, useAction, useProjects, useScan, useSettings } from "../api/queries";
import { toast } from "../components/Toasts";
import { Button, inputCls } from "../components/ui";
import { SectionHeader } from "../components/SectionHeader";
import { addProject, askRunCommand } from "../lib/run";

/** Scan section: workspace folders, scanning and adding one project. */
export function ScanSection() {
  const { data: settings } = useSettings();
  const { data: projects } = useProjects();
  const [root, setRoot] = useState("");
  const [path, setPath] = useState("");
  const [scanId, setScanId] = useState<string | null>(null);
  const { data: scan } = useScan(scanId);
  const navigate = useNavigate();
  // Workspace folders live in the settings.
  const addRoot = useAction(actions.addRoot, { success: "Workspace folder added", refresh: [qk.settings] });
  const removeRoot = useAction(actions.removeRoot, { success: "Workspace folder removed", refresh: [qk.settings] });
  const [adding, setAdding] = useState(false);
  const nameOf = (id: string) => projects?.find((p) => p.id === id)?.name ?? id.slice(0, 8);
  const isDocker = settings?.runtime === "docker";
  const qc = useQueryClient();
  const projectOf = (id: string) => projects?.find((p) => p.id === id);

  return (
    <div className="flex flex-col gap-4">
      <SectionHeader>
        <h2 className="text-xl font-semibold">Scan</h2>
        <p className="text-sm text-muted">
          PortPilot looks for projects in your workspace folders (up to {settings?.scan_depth ?? 3} levels deep) and never overwrites services you edited.
        </p>
      </SectionHeader>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <section className="card flex flex-col gap-3 p-4">
        <h3 className="font-semibold">Workspace folders</h3>
        {settings?.workspace_roots.length ? (
          <ul className="divide-y divide-line text-sm">
            {settings.workspace_roots.map((r) => (
              <li key={r.id} className="flex items-center gap-2 py-1.5">
                <span className="flex-1 truncate font-mono">{r.path}</span>
                <Button size="sm" variant="danger" onClick={() => removeRoot.mutate(r.id)}>Remove</Button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-sm text-muted">No folders yet.</p>
        )}
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            addRoot.mutate(root.trim(), { onSuccess: () => setRoot("") });
          }}
        >
          <input
            className={`${inputCls} flex-1 font-mono`}
            value={root}
            onChange={(e) => setRoot(e.target.value)}
            placeholder={isDocker ? "/workspace" : "C:\\Users\\you\\code  or  /Users/you/code"}
            aria-label="Folder path"
          />
          <Button type="submit" disabled={!root.trim()}>Add folder</Button>
          <FolderPickerButton variant="primary" onPick={(p) => addRoot.mutate(p)} />
        </form>
        <p className="text-xs text-muted">“Choose folder…” opens your computer's folder dialog; PortPilot then finds that folder on disk.</p>
        {isDocker && <p className="text-xs text-muted">Docker mode: folders must be inside the mounted /workspace.</p>}
        <div>
          <Button
            variant="primary"
            disabled={!settings?.workspace_roots.length || scan?.status === "running"}
            onClick={() => actions.scan().then((r) => setScanId(r.scan_id)).catch((e: Error) => toast.error(e.message))}
          >
            {scan?.status === "running" ? "Scanning…" : "Scan now"}
          </Button>
        </div>
      </section>

      {scan && scan.status !== "running" && (
        <section className="card flex flex-col gap-2 p-4 text-sm">
          <h3 className="font-semibold">Scan result</h3>
          {scan.new_projects.length + scan.updated_projects.length + scan.missing_projects.length === 0 && <p className="text-muted">Nothing changed.</p>}
          {scan.new_projects.length > 0 && (
            <p>
              New projects ({scan.new_projects.length}):
            </p>
          )}
          {scan.new_projects.length > 0 && (
            <ul className="divide-y divide-line rounded-md border border-line">
              {scan.new_projects.map((id) => {
                const p = projectOf(id);
                return (
                  <li key={id} className="flex items-center gap-2 px-3 py-1.5">
                    <Link className="flex-1 font-medium hover:underline" to={`/projects/${id}`}>{nameOf(id)}</Link>
                    {p && p.services.length === 0 ? (
                      <>
                        <span className="text-xs text-amber-600">no run command found</span>
                        <Button size="sm" variant="primary" onClick={() => askRunCommand(p)}>Add run command…</Button>
                      </>
                    ) : (
                      p && (
                        <>
                          <span className="text-xs text-muted">{p.services.length} service{p.services.length === 1 ? "" : "s"}</span>
                          <Button size="sm" variant="primary" onClick={() => runProject(p, qc)}>▶ Run</Button>
                        </>
                      )
                    )}
                  </li>
                );
              })}
            </ul>
          )}
          {scan.updated_projects.length > 0 && <p>Updated: {scan.updated_projects.map((u) => nameOf(u.project_id)).join(", ")}</p>}
          {scan.missing_projects.length > 0 && <p className="text-amber-600">Missing: {scan.missing_projects.map(nameOf).join(", ")}</p>}
          {scan.proposed_links.length > 0 && (
            <p>{scan.proposed_links.length} link(s) proposed — review them in each project's “Config &amp; links” tab.</p>
          )}
          {scan.errors.map((e) => <p key={e.path} className="text-red-600">{e.path}: {e.message}</p>)}
        </section>
      )}

      <section className="card flex flex-col gap-3 p-4">
        <h3 className="font-semibold">Add or run a single project</h3>
        <p className="text-sm text-muted">Choose a project folder, then add it to PortPilot, or run it right away (it is added automatically).</p>
        <form
          className="flex flex-wrap gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            setAdding(true);
            addProject(path.trim(), qc)
              .then((p) => p && navigate(`/projects/${p.id}`))
              .finally(() => setAdding(false));
          }}
        >
          <input className={`${inputCls} flex-1 font-mono`} value={path} onChange={(e) => setPath(e.target.value)} placeholder="absolute path of the project folder" aria-label="Project path" />
          <FolderPickerButton onPick={setPath} />
          <Button type="submit" disabled={!path.trim() || adding}>Add project</Button>
          <Button type="button" variant="primary" disabled={!path.trim()} onClick={() => runFolder(path.trim(), qc)}>
            ▶ Run
          </Button>
        </form>
      </section>
      </div>
    </div>
  );
}
