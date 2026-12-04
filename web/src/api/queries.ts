import { useMutation, useQuery, useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { api } from "./client";
import type { ConfigChange, ConfigPreview, EnvEntry, KillResult, ListenersOverview, LogLine, PortCheck, PortsOverview, Project, Run, ScanResult, Service, ServiceLink, Settings, WorkspaceRoot, StopAllResult, FolderListing } from "./types";
import { toast } from "../components/Toasts";

/** Query keys. */
export const qk = {
  projects: ["projects"] as const,
  project: (id: string) => ["project", id] as const,
  settings: ["settings"] as const,
  ports: ["ports"] as const,
  links: (pid: string) => ["links", pid] as const,
  runs: (sid: string) => ["runs", sid] as const,
  env: (sid: string) => ["env", sid] as const,
  changes: (sid: string) => ["changes", sid] as const,
  scan: (id: string) => ["scan", id] as const,
  listeners: ["listeners"] as const,
};

/** Invalidates everything that shows runtime state. */
export function invalidateRuntime(qc: QueryClient, projectId?: string): void {
  qc.invalidateQueries({ queryKey: qk.projects });
  qc.invalidateQueries({ queryKey: qk.ports });
  qc.invalidateQueries({ queryKey: qk.listeners });
  if (projectId) {
    qc.invalidateQueries({ queryKey: qk.project(projectId) });
    qc.invalidateQueries({ queryKey: qk.links(projectId) });
  } else {
    qc.invalidateQueries({ queryKey: ["project"] });
  }
}

/** All projects. */
export function useProjects() {
  return useQuery({ queryKey: qk.projects, queryFn: () => api<{ items: Project[] }>("GET", "/projects").then((r) => r.items) });
}

/** One project. */
export function useProject(id: string) {
  return useQuery({ queryKey: qk.project(id), queryFn: () => api<Project>("GET", `/projects/${id}`) });
}

/** Settings. */
export function useSettings() {
  return useQuery({ queryKey: qk.settings, queryFn: () => api<Settings>("GET", "/settings") });
}

/** Ports overview. */
export function usePorts() {
  return useQuery({ queryKey: qk.ports, queryFn: () => api<PortsOverview>("GET", "/ports") });
}

/** Every listening TCP port on the host (re-scanned every 5 s, on runtime changes and on demand). */
export function useListeners() {
  return useQuery({
    queryKey: qk.listeners,
    queryFn: () => api<ListenersOverview>("GET", "/ports/listeners"),
    staleTime: 0,
    // Programs started outside PortPilot show up without a manual rescan.
    refetchInterval: 5000,
  });
}

/** Links of a project. */
export function useLinks(projectId: string) {
  return useQuery({
    queryKey: qk.links(projectId),
    queryFn: () => api<{ items: ServiceLink[] }>("GET", `/projects/${projectId}/links`).then((r) => r.items),
  });
}

/** Runs of a service. */
export function useRuns(serviceId: string | undefined) {
  return useQuery({
    queryKey: qk.runs(serviceId ?? ""),
    enabled: !!serviceId,
    queryFn: () => api<{ items: Run[] }>("GET", `/services/${serviceId}/runs?limit=20`).then((r) => r.items),
  });
}

/** Computed env of a service. */
export function useServiceEnv(serviceId: string | undefined) {
  return useQuery({
    queryKey: qk.env(serviceId ?? ""),
    enabled: !!serviceId,
    queryFn: () => api<{ computed: EnvEntry[] }>("GET", `/services/${serviceId}/env`).then((r) => r.computed),
  });
}

/** Applied env-file changes of a service. */
export function useConfigChanges(serviceId: string | undefined) {
  return useQuery({
    queryKey: qk.changes(serviceId ?? ""),
    enabled: !!serviceId,
    queryFn: () => api<{ items: ConfigChange[] }>("GET", `/services/${serviceId}/config/changes`).then((r) => r.items),
  });
}

/** Polls a scan until it completes. */
export function useScan(scanId: string | null) {
  return useQuery({
    queryKey: qk.scan(scanId ?? ""),
    enabled: !!scanId,
    queryFn: () => api<ScanResult>("GET", `/workspace/scans/${scanId}`),
    refetchInterval: (q) => (q.state.data?.status === "running" ? 500 : false),
  });
}

/** Fetches recent log lines. */
export function fetchLogs(serviceId: string, tail = 500): Promise<LogLine[]> {
  return api<{ lines: LogLine[] }>("GET", `/services/${serviceId}/logs?tail=${tail}`).then((r) => r.lines);
}

/** Checks a port. */
export function checkPort(port: number): Promise<PortCheck> {
  return api<PortCheck>("GET", `/ports/check?port=${port}`);
}

/** Generic mutation that toasts errors and invalidates runtime queries. */
export function useAction<V>(fn: (v: V) => Promise<unknown>, opts: { success?: string; projectId?: string; refresh?: QueryKey[] } = {}) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: () => {
      if (opts.success) toast.success(opts.success);
      invalidateRuntime(qc, opts.projectId);
      opts.refresh?.forEach((queryKey) => qc.invalidateQueries({ queryKey }));
    },
    onError: (e: Error) => toast.error(e.message),
  });
}

/** Lifecycle actions. */
export const actions = {
  startProject: (id: string) => api("POST", `/projects/${id}/start`),
  stopProject: (id: string) => api("POST", `/projects/${id}/stop`),
  restartProject: (id: string) => api("POST", `/projects/${id}/restart`),
  startService: (id: string) => api<Service>("POST", `/services/${id}/start`),
  stopService: (id: string) => api<Service>("POST", `/services/${id}/stop`),
  restartService: (id: string) => api<Service>("POST", `/services/${id}/restart`),
  deleteProject: (id: string) => api("DELETE", `/projects/${id}`),
  deleteService: (id: string) => api("DELETE", `/services/${id}`),
  updateService: (id: string, patch: Partial<Service>, restart = false) =>
    api<Service>("PATCH", `/services/${id}${restart ? "?apply=restart" : ""}`, patch),
  updateProject: (id: string, patch: { name?: string; tags?: string[] }) => api<Project>("PATCH", `/projects/${id}`, patch),
  registerProject: (root_path: string, allow_empty = false) => api<Project>("POST", "/projects", { root_path, allow_empty }),
  pinPort: (id: string, port: number) => api("PUT", `/services/${id}/port`, { port }),
  reassignPort: (id: string) => api("POST", `/services/${id}/port/reassign`),
  releasePort: (id: string) => api("DELETE", `/services/${id}/port`),
  blockPort: (port: number, reason: string) => api("POST", "/ports/blocklist", { port, reason }),
  unblockPort: (port: number) => api("DELETE", `/ports/blocklist/${port}`),
  createLink: (pid: string, body: { consumer_service_id: string; provider_service_id: string; env_var: string; url_template?: string }) =>
    api<ServiceLink>("POST", `/projects/${pid}/links`, body),
  updateLink: (id: string, patch: Partial<Pick<ServiceLink, "status" | "env_var" | "url_template">>) =>
    api<ServiceLink>("PATCH", `/links/${id}`, patch),
  deleteLink: (id: string) => api("DELETE", `/links/${id}`),
  previewConfig: (sid: string, file?: string) => api<ConfigPreview>("POST", `/services/${sid}/config/preview`, file ? { file } : {}),
  applyConfig: (sid: string, file?: string) => api<ConfigChange>("POST", `/services/${sid}/config/apply`, file ? { file } : {}),
  revertConfig: (id: string, force = false) => api<ConfigChange>("POST", `/config/changes/${id}/revert${force ? "?force=true" : ""}`),
  updateSettings: (patch: Record<string, unknown>) => api<Settings>("PATCH", "/settings", patch),
  killPort: (port: number, force = false) => api<KillResult>("POST", `/ports/${port}/kill`, force ? { force } : {}),
  stopAll: (include_protected: string[] = []) =>
    api<StopAllResult>("POST", "/system/emergency-stop", { confirm: "STOP", include_protected }),
  setProtected: (id: string, value: boolean) => api<Service>("PATCH", `/services/${id}`, { protected: value }),
  browseFolders: (path?: string) => api<FolderListing>("GET", `/fs/folders${path ? `?path=${encodeURIComponent(path)}` : ""}`),
  resolveFolder: (name: string, entries: string[]) => api<{ matches: string[] }>("POST", "/fs/resolve", { name, entries }),
  runFolder: (path: string, command?: string, port?: number) =>
    api<Project>("POST", "/runner/folder", { path, ...(command ? { command } : {}), ...(port ? { port } : {}) }),
  addRoot: (path: string) => api<WorkspaceRoot>("POST", "/settings/workspace-roots", { path }),
  removeRoot: (id: string) => api("DELETE", `/settings/workspace-roots/${id}`),
  scan: () => api<{ scan_id: string }>("POST", "/workspace/scan"),
};
