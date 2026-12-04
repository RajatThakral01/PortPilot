import { useState } from "react";
import { ApiError } from "../../api/client";
import { actions, useAction, useConfigChanges, useLinks, useServiceEnv } from "../../api/queries";
import type { ConfigPreview, Project } from "../../api/types";
import { DiffView } from "../../components/DiffView";
import { toast } from "../../components/Toasts";
import { Button, Empty, inputCls } from "../../components/ui";
import { timeAgo } from "../../lib/format";
import { useQueryClient } from "@tanstack/react-query";

/** Links, computed env and opt-in env-file sync. */
export function ConfigTab({ project }: { project: Project }) {
  const { data: links } = useLinks(project.id);
  const name = (id: string) => project.services.find((s) => s.id === id)?.name ?? "?";
  const update = useAction((v: { id: string; status: "active" | "ignored" }) => actions.updateLink(v.id, { status: v.status }), { projectId: project.id });
  const remove = useAction(actions.deleteLink, { projectId: project.id, success: "Link removed" });
  const create = useAction(
    (b: { consumer_service_id: string; provider_service_id: string; env_var: string; url_template?: string }) => actions.createLink(project.id, b),
    { projectId: project.id, success: "Link added" },
  );
  const [consumer, setConsumer] = useState(project.services[0]?.id ?? "");
  const [provider, setProvider] = useState(project.services[1]?.id ?? project.services[0]?.id ?? "");
  const [envVar, setEnvVar] = useState("API_URL");
  const [tpl, setTpl] = useState("http://localhost:{port}");
  const [svc, setSvc] = useState(project.services[0]?.id ?? "");

  return (
    <div className="flex flex-col gap-6">
      <section className="flex flex-col gap-2">
        <h2 className="font-semibold">Service links</h2>
        <p className="text-sm text-muted">
          A link gives the consumer an environment variable with the provider's current URL. Proposed links come from scans and are not
          injected until accepted. Accepting a link also starts the provider first.
        </p>
        {!links || links.length === 0 ? (
          <Empty title="No links" />
        ) : (
          <div className="card overflow-x-auto">
            <table className="w-full text-sm">
              <thead className="border-b border-line text-left text-xs uppercase tracking-wide text-muted">
                <tr>
                  <th className="px-3 py-2">Consumer</th>
                  <th className="px-3 py-2">Variable</th>
                  <th className="px-3 py-2">Provider</th>
                  <th className="px-3 py-2">Value</th>
                  <th className="px-3 py-2">Status</th>
                  <th className="px-3 py-2" />
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {links.map((l) => (
                  <tr key={l.id}>
                    <td className="px-3 py-2">{name(l.consumer_service_id)}</td>
                    <td className="px-3 py-2 font-mono">{l.env_var}</td>
                    <td className="px-3 py-2">{name(l.provider_service_id)}</td>
                    <td className="px-3 py-2 font-mono text-xs">{l.resolved_value ?? l.url_template}</td>
                    <td className="px-3 py-2">{l.status}</td>
                    <td className="px-3 py-2">
                      <div className="flex justify-end gap-1">
                        {l.status !== "active" && <Button size="sm" variant="primary" onClick={() => update.mutate({ id: l.id, status: "active" })}>Accept</Button>}
                        {l.status !== "ignored" && <Button size="sm" onClick={() => update.mutate({ id: l.id, status: "ignored" })}>Ignore</Button>}
                        <Button size="sm" variant="danger" onClick={() => remove.mutate(l.id)} aria-label="Delete link">✕</Button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        {project.services.length > 1 && (
          <form
            className="flex flex-wrap items-end gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              create.mutate({ consumer_service_id: consumer, provider_service_id: provider, env_var: envVar.trim(), url_template: tpl.trim() });
            }}
          >
            <select className={inputCls} value={consumer} onChange={(e) => setConsumer(e.target.value)} aria-label="Consumer">
              {project.services.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
            </select>
            <span className="pb-1.5 text-sm text-muted">gets</span>
            <input className={`${inputCls} w-44 font-mono`} value={envVar} onChange={(e) => setEnvVar(e.target.value.toUpperCase())} aria-label="Variable" />
            <span className="pb-1.5 text-sm text-muted">=</span>
            <input className={`${inputCls} w-56 font-mono`} value={tpl} onChange={(e) => setTpl(e.target.value)} aria-label="URL template" />
            <span className="pb-1.5 text-sm text-muted">of</span>
            <select className={inputCls} value={provider} onChange={(e) => setProvider(e.target.value)} aria-label="Provider">
              {project.services.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
            </select>
            <Button type="submit" disabled={create.isPending}>Add link</Button>
          </form>
        )}
      </section>

      <section className="flex flex-col gap-2">
        <div className="flex items-center gap-3">
          <h2 className="font-semibold">Environment</h2>
          <select className={inputCls} value={svc} onChange={(e) => setSvc(e.target.value)} aria-label="Service">
            {project.services.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
          </select>
        </div>
        {svc && <EnvAndSync serviceId={svc} projectId={project.id} />}
      </section>
    </div>
  );
}

function EnvAndSync({ serviceId, projectId }: { serviceId: string; projectId: string }) {
  const qc = useQueryClient();
  const { data: env } = useServiceEnv(serviceId);
  const { data: changes } = useConfigChanges(serviceId);
  const [file, setFile] = useState(".env.local");
  const [preview, setPreview] = useState<ConfigPreview | null>(null);
  const refresh = () => {
    qc.invalidateQueries({ queryKey: ["changes", serviceId] });
    qc.invalidateQueries({ queryKey: ["env", serviceId] });
  };
  const doPreview = () => actions.previewConfig(serviceId, file).then(setPreview).catch((e: Error) => toast.error(e.message));
  const apply = () =>
    actions
      .applyConfig(serviceId, file)
      .then(() => {
        toast.success(`Wrote ${file}`);
        setPreview(null);
        refresh();
      })
      .catch((e: Error) => toast.error(e.message));
  const revert = async (id: string) => {
    try {
      await actions.revertConfig(id);
    } catch (e) {
      if (e instanceof ApiError && e.code === "CONFLICT" && window.confirm(`${e.message}\nRevert anyway?`)) {
        await actions.revertConfig(id, true).catch((x: Error) => toast.error(x.message));
      } else {
        toast.error((e as Error).message);
        return;
      }
    }
    toast.success("Reverted");
    refresh();
  };
  void projectId;
  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <div className="card overflow-hidden">
        <table className="w-full text-sm">
          <thead className="border-b border-line text-left text-xs uppercase tracking-wide text-muted">
            <tr><th className="px-3 py-2">Variable</th><th className="px-3 py-2">Value</th><th className="px-3 py-2">Source</th></tr>
          </thead>
          <tbody className="divide-y divide-line">
            {(env ?? []).map((e) => (
              <tr key={e.key}>
                <td className="px-3 py-1.5 font-mono text-xs">{e.key}</td>
                <td className="px-3 py-1.5 font-mono text-xs break-all">{e.value}</td>
                <td className="px-3 py-1.5 text-xs text-muted">{e.source}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="px-3 py-2 text-xs text-muted">Host variables such as PATH are passed through too (not shown).</p>
      </div>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-end gap-2">
          <label className="flex flex-col gap-1 text-sm">
            <span className="font-medium">Write to env file</span>
            <input className={`${inputCls} font-mono`} value={file} onChange={(e) => setFile(e.target.value)} />
          </label>
          <Button onClick={doPreview}>Preview</Button>
          <Button variant="primary" onClick={apply}>Apply</Button>
        </div>
        <p className="text-xs text-muted">
          Only a block between <code># &gt;&gt;&gt; lpm managed &gt;&gt;&gt;</code> markers is written; a backup is kept and every change can be reverted.
        </p>
        {preview && <DiffView diff={preview.diff} />}
        {changes && changes.length > 0 && (
          <div className="flex flex-col gap-1">
            <h3 className="text-sm font-medium">Applied changes</h3>
            {changes.map((c) => (
              <div key={c.id} className="flex items-center gap-2 text-xs">
                <span className="flex-1 truncate font-mono" title={c.file_path}>{c.file_path}</span>
                <span className="text-muted">{timeAgo(c.applied_at)}</span>
                {c.reverted_at ? <span className="text-muted">reverted</span> : <Button size="sm" onClick={() => revert(c.id)}>Revert</Button>}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
