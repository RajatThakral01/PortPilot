import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "../../api/client";
import { invalidateRuntime } from "../../api/queries";
import type { Framework, HealthCheck, PortStrategy, Project, RestartPolicy, Service, ServiceKind } from "../../api/types";
import { toast } from "../../components/Toasts";
import { Button, Drawer, Field, inputCls } from "../../components/ui";
import { frameworkLabel } from "../../lib/format";

/** Parses `KEY=value` lines; a leading `!` marks a forced override. */
export function parseEnvLines(text: string): { key: string; value: string; force: boolean }[] {
  return text
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("#") && l.includes("="))
    .map((l) => {
      const force = l.startsWith("!");
      const body = force ? l.slice(1) : l;
      const i = body.indexOf("=");
      return { key: body.slice(0, i).trim(), value: body.slice(i + 1), force };
    });
}

/** Inverse of {@link parseEnvLines}. */
export function envToLines(env: Service["env"]): string {
  return env.map((e) => `${e.force ? "!" : ""}${e.key}=${e.value}`).join("\n");
}

const kinds: ServiceKind[] = ["frontend", "backend", "worker", "other"];

/** Create/edit form for a service. */
export function ServiceEditDrawer({ project, service, onClose }: { project: Project; service: Service | null; onClose: () => void }) {
  const qc = useQueryClient();
  const s = service;
  const [name, setName] = useState(s?.name ?? "");
  const [kind, setKind] = useState<ServiceKind>(s?.kind ?? "backend");
  const [framework, setFramework] = useState<Framework>(s?.framework ?? "custom");
  const [workingDir, setWorkingDir] = useState(s?.working_dir ?? "");
  const [program, setProgram] = useState(s?.command.program ?? "");
  const [args, setArgs] = useState((s?.command.args ?? []).join("\n"));
  const [strategy, setStrategy] = useState<PortStrategy["type"]>(s?.port_strategy.type ?? "env");
  const [portVar, setPortVar] = useState(s && "var" in s.port_strategy ? s.port_strategy.var : "PORT");
  const [template, setTemplate] = useState(s && "template" in s.port_strategy ? s.port_strategy.template.join("\n") : "--port\n{port}");
  const [preferred, setPreferred] = useState(s?.preferred_port?.toString() ?? "");
  const [health, setHealth] = useState<HealthCheck>(s?.health_check ?? { type: "tcp", interval_secs: 5, timeout_secs: 2, startup_timeout_secs: 60 });
  const [restart, setRestart] = useState<RestartPolicy>(s?.restart_policy ?? { type: "never" });
  const [env, setEnv] = useState(envToLines(s?.env ?? []));
  const [deps, setDeps] = useState<string[]>(s?.depends_on ?? []);
  const [syncFile, setSyncFile] = useState(s?.env_file_sync?.file ?? "");
  const [image, setImage] = useState(s?.docker_image ?? "");
  const [autoStart, setAutoStart] = useState(s?.auto_start ?? false);
  const [isProtected, setProtected] = useState(s?.protected ?? false);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);

  const portStrategy = (): PortStrategy => {
    const t = template.split("\n").map((x) => x.trim()).filter(Boolean);
    switch (strategy) {
      case "env": return { type: "env", var: portVar };
      case "flag": return { type: "flag", template: t };
      case "env_and_flag": return { type: "env_and_flag", var: portVar, template: t };
      default: return { type: "none" };
    }
  };

  const body = () => ({
    name: name.trim(),
    kind,
    framework,
    working_dir: workingDir.trim(),
    command: { program: program.trim(), args: args.split("\n").map((a) => a.trim()).filter(Boolean) },
    port_strategy: portStrategy(),
    preferred_port: preferred.trim() ? Number(preferred) : null,
    health_check: health.type === "http" ? health : { ...health, path: undefined },
    restart_policy: restart,
    env: parseEnvLines(env),
    depends_on: deps,
    env_file_sync: syncFile.trim() ? { file: syncFile.trim() } : null,
    docker_image: image.trim() || null,
    auto_start: autoStart,
    protected: isProtected,
  });

  const save = async (applyRestart = false) => {
    setSaving(true);
    setErrors({});
    try {
      if (s) {
        await api("PATCH", `/services/${s.id}${applyRestart ? "?apply=restart" : ""}`, body());
      } else {
        const b = body();
        await api("POST", `/projects/${project.id}/services`, { ...b, preferred_port: b.preferred_port ?? undefined, docker_image: b.docker_image ?? undefined, env_file_sync: b.env_file_sync ?? undefined });
      }
      toast.success(s ? "Service saved" : "Service added");
      invalidateRuntime(qc, project.id);
      onClose();
    } catch (e) {
      if (e instanceof ApiError && e.details.requires_restart) {
        if (window.confirm("The service is running. Apply the change and restart it?")) return save(true);
      } else if (e instanceof ApiError && e.status === 422) {
        setErrors(e.fieldErrors);
        toast.error(e.message);
      } else {
        toast.error((e as Error).message);
      }
    } finally {
      setSaving(false);
    }
  };

  const others = project.services.filter((x) => x.id !== s?.id);
  return (
    <Drawer
      open
      title={s ? `Edit ${s.name}` : "Add service"}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => save()} disabled={saving}>{saving ? "Saving…" : "Save"}</Button>
        </>
      }
    >
      <div className="grid grid-cols-2 gap-3">
        <Field label="Name" error={errors.name} hint="a-z, 0-9 and -">
          <input className={inputCls} value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label="Kind">
          <select className={inputCls} value={kind} onChange={(e) => setKind(e.target.value as ServiceKind)}>
            {kinds.map((k) => <option key={k}>{k}</option>)}
          </select>
        </Field>
        <Field label="Framework">
          <select className={inputCls} value={framework} onChange={(e) => setFramework(e.target.value as Framework)}>
            {Object.entries(frameworkLabel).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        </Field>
        <Field label="Working directory" error={errors.working_dir} hint="relative to the project root">
          <input className={`${inputCls} font-mono`} value={workingDir} onChange={(e) => setWorkingDir(e.target.value)} placeholder="(project root)" />
        </Field>
        <Field label="Program" error={errors.command}>
          <input className={`${inputCls} font-mono`} value={program} onChange={(e) => setProgram(e.target.value)} placeholder="npm" />
        </Field>
        <Field label="Arguments" hint="one per line; {port} and {host} are replaced">
          <textarea className={`${inputCls} h-20 font-mono`} value={args} onChange={(e) => setArgs(e.target.value)} />
        </Field>
        <Field label="Port strategy">
          <select className={inputCls} value={strategy} onChange={(e) => setStrategy(e.target.value as PortStrategy["type"])}>
            <option value="env">Environment variable</option>
            <option value="flag">CLI flags</option>
            <option value="env_and_flag">Both</option>
            <option value="none">No port</option>
          </select>
        </Field>
        {(strategy === "env" || strategy === "env_and_flag") && (
          <Field label="Port variable" error={errors["port_strategy.var"]}>
            <input className={`${inputCls} font-mono`} value={portVar} onChange={(e) => setPortVar(e.target.value)} />
          </Field>
        )}
        {(strategy === "flag" || strategy === "env_and_flag") && (
          <Field label="Flag template" hint="one per line">
            <textarea className={`${inputCls} h-20 font-mono`} value={template} onChange={(e) => setTemplate(e.target.value)} />
          </Field>
        )}
        <Field label="Pinned port" error={errors.preferred_port ?? errors.port} hint="empty = automatic">
          <input className={inputCls} inputMode="numeric" value={preferred} onChange={(e) => setPreferred(e.target.value.replace(/\D/g, ""))} />
        </Field>
        <Field label="Health check">
          <select className={inputCls} value={health.type} onChange={(e) => setHealth({ ...health, type: e.target.value as HealthCheck["type"] })}>
            <option value="tcp">TCP connect</option>
            <option value="http">HTTP GET</option>
            <option value="none">None</option>
          </select>
        </Field>
        {health.type === "http" && (
          <Field label="Health path" error={errors["health_check.path"]}>
            <input className={`${inputCls} font-mono`} value={health.path ?? "/"} onChange={(e) => setHealth({ ...health, path: e.target.value })} />
          </Field>
        )}
        <Field label="Startup timeout (s)">
          <input className={inputCls} type="number" min={1} value={health.startup_timeout_secs} onChange={(e) => setHealth({ ...health, startup_timeout_secs: Number(e.target.value) })} />
        </Field>
        <Field label="Restart on failure">
          <select
            className={inputCls}
            value={restart.type}
            onChange={(e) => setRestart(e.target.value === "never" ? { type: "never" } : { type: "on_failure", max_retries: 3, backoff_ms: 1000 })}
          >
            <option value="never">Never</option>
            <option value="on_failure">On failure (3 retries)</option>
          </select>
        </Field>
        <div className="col-span-2">
          <Field label="Environment overrides" error={errors.env} hint="KEY=value per line; prefix ! to override PortPilot's computed values">
            <textarea className={`${inputCls} h-24 font-mono`} value={env} onChange={(e) => setEnv(e.target.value)} />
          </Field>
        </div>
        {others.length > 0 && (
          <div className="col-span-2">
            <Field label="Depends on" error={errors.depends_on}>
              <div className="flex flex-wrap gap-3">
                {others.map((o) => (
                  <label key={o.id} className="flex items-center gap-1.5">
                    <input
                      type="checkbox"
                      checked={deps.includes(o.id)}
                      onChange={(e) => setDeps(e.target.checked ? [...deps, o.id] : deps.filter((d) => d !== o.id))}
                    />
                    {o.name}
                  </label>
                ))}
              </div>
            </Field>
          </div>
        )}
        <Field label="Sync env file" error={errors.file} hint="optional, e.g. .env.local (written on start)">
          <input className={`${inputCls} font-mono`} value={syncFile} onChange={(e) => setSyncFile(e.target.value)} />
        </Field>
        <Field label="Docker image" error={errors.docker_image} hint="Docker mode only">
          <input className={`${inputCls} font-mono`} value={image} onChange={(e) => setImage(e.target.value)} placeholder="default for ecosystem" />
        </Field>
        <label className="col-span-2 flex items-center gap-2 text-sm">
          <input type="checkbox" checked={autoStart} onChange={(e) => setAutoStart(e.target.checked)} />
          Start automatically when PortPilot starts
        </label>
        <label className="col-span-2 flex items-center gap-2 text-sm">
          <input type="checkbox" checked={isProtected} onChange={(e) => setProtected(e.target.checked)} />
          🛡 Protected — “Stop all” keeps this service running unless you tick it in the confirmation
        </label>
      </div>
    </Drawer>
  );
}
