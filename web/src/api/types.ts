/** API types — mirror docs/API_CONTRACTS.md §3 (hand-maintained). */

export type RuntimeState = "stopped" | "starting" | "running" | "unhealthy" | "stopping" | "crashed";
export type ServiceKind = "frontend" | "backend" | "worker" | "other";
export type Framework =
  | "vite" | "nextjs" | "cra" | "angular" | "express" | "nestjs" | "node_generic"
  | "django" | "fastapi" | "flask" | "rust" | "go" | "spring_boot" | "rails" | "laravel" | "custom";
export type PackageManager =
  | "npm" | "pnpm" | "yarn" | "bun" | "pip" | "poetry" | "uv" | "cargo" | "go" | "maven" | "gradle" | "bundler" | "composer";

export interface CommandSpec { program: string; args: string[] }

export type PortStrategy =
  | { type: "env"; var: string }
  | { type: "flag"; template: string[] }
  | { type: "env_and_flag"; var: string; template: string[] }
  | { type: "none" };

export interface HealthCheck {
  type: "tcp" | "http" | "none";
  path?: string;
  interval_secs: number;
  timeout_secs: number;
  startup_timeout_secs: number;
}

export type RestartPolicy = { type: "never" } | { type: "on_failure"; max_retries: number; backoff_ms: number };
export interface EnvOverride { key: string; value: string; force: boolean }

export interface Service {
  id: string;
  project_id: string;
  name: string;
  kind: ServiceKind;
  framework: Framework;
  working_dir: string;
  command: CommandSpec;
  install_command: CommandSpec | null;
  package_manager: PackageManager | null;
  port_strategy: PortStrategy;
  default_port: number | null;
  preferred_port: number | null;
  health_check: HealthCheck;
  restart_policy: RestartPolicy;
  env: EnvOverride[];
  depends_on: string[];
  env_file_sync: { file: string } | null;
  docker_image: string | null;
  auto_start: boolean;
  /** "Stop all" leaves it running unless explicitly included. */
  protected: boolean;
  user_modified: boolean;
  missing: boolean;
  confidence: number;
  sort_order: number;
  created_at: string;
  updated_at: string;
  state: RuntimeState;
  port: number | null;
  url: string | null;
  pid: number | null;
  container_id: string | null;
  started_at: string | null;
  last_exit_code: number | null;
  adopted: boolean;
  restarts: number;
  message: string | null;
  manual_url_hint: boolean;
}

export type ProjectStatus = "stopped" | "partial" | "running" | "degraded";

export interface Project {
  id: string;
  name: string;
  root_path: string;
  workspace_root_id: string | null;
  tags: string[];
  auto_detected: boolean;
  missing: boolean;
  status: ProjectStatus;
  services: Service[];
  created_at: string;
  updated_at: string;
  last_scanned_at: string | null;
}

export type LinkStatus = "proposed" | "active" | "ignored";
export interface ServiceLink {
  id: string;
  project_id: string;
  consumer_service_id: string;
  provider_service_id: string;
  env_var: string;
  url_template: string;
  status: LinkStatus;
  created_at: string;
  resolved_value: string | null;
}

export interface PortAllocation {
  port: number;
  service_id: string;
  service_name: string;
  project_id: string;
  project_name: string;
  pinned: boolean;
  state: RuntimeState;
  allocated_at: string;
  last_used_at: string | null;
}
export interface BlockedPort { port: number; reason: string; expires_at: string | null }
export interface PortsOverview { items: PortAllocation[]; blocklist: BlockedPort[]; range: { start: number; end: number } }
export interface PortOwner { project_id: string; project_name: string; service_id: string; service_name: string; pinned: boolean }
export interface PortCheck {
  port: number;
  allocated_to: string | null;
  blocked: boolean;
  probe: "free" | "in_use" | "forbidden";
  allocation: PortOwner | null;
  holder: HostListener | null;
  summary: string;
}
export interface StopAllResult { stopped: number; skipped_protected: string[]; still_running: string[] }
export interface FolderEntry { name: string; path: string; is_project: boolean }
export interface Place { label: string; path: string }
export interface FolderListing { path: string | null; parent: string | null; entries: FolderEntry[]; places: Place[]; restricted: boolean }

export interface WorkspaceRoot { id: string; path: string }
export interface Settings {
  port_range: { start: number; end: number };
  scan_depth: number;
  stop_on_exit: boolean;
  max_running_services: number;
  default_health_check: HealthCheck;
  log_buffer_lines: number;
  theme: "system" | "light" | "dark";
  workspace_roots: WorkspaceRoot[];
  runtime: "native" | "docker";
}

export interface LogLine { seq: number; ts: string; stream: "stdout" | "stderr" | "system"; text: string }
export interface Run {
  id: string;
  service_id: string;
  runtime: string;
  port: number;
  pid: number | null;
  container_id: string | null;
  command: CommandSpec;
  started_at: string;
  ended_at: string | null;
  exit_code: number | null;
  end_reason: "stopped" | "crashed" | "lpm_restart" | "start_failed" | null;
}

export interface EnvEntry { key: string; value: string; source: "lpm" | "link" | "override" }
export interface ConfigPreview { file: string; diff: string; changed: boolean }
export interface ConfigChange { id: string; service_id: string; file_path: string; diff: string; applied_at: string; reverted_at: string | null }

export interface ScanResult {
  scan_id: string;
  status: "running" | "completed" | "failed";
  started_at: string;
  finished_at: string | null;
  new_projects: string[];
  updated_projects: { project_id: string; added_services: string[]; changed_services: string[] }[];
  missing_projects: string[];
  proposed_links: string[];
  errors: { path: string; message: string }[];
}

/** Server → client WebSocket envelope. */
export interface ServerEvent<T = Record<string, unknown>> { type: string; ts: string; data: T }

/** A TCP port something listens on (host-wide discovery). */
export interface HostListener {
  port: number;
  addresses: string[];
  pid: number | null;
  process_name: string | null;
  command: string | null;
  cwd: string | null;
  project_root: string | null;
  container: string | null;
  managed_by: { project_id: string; project_name: string; service_id: string; service_name: string } | null;
  registered_project_id: string | null;
  in_range: boolean;
  system: boolean;
}
export interface ListenersOverview { items: HostListener[]; scanned_at: string; range: { start: number; end: number } }

export interface KillResult { port: number; method: "lpm_service" | "process"; pid: number | null; process_name: string | null; killed_pids: number[]; freed: boolean }
