import { request as httpRequest } from "node:http";

/** Base URL and token of the server started by global-setup.ts. */
export const server = {
  get url(): string {
    return process.env.PORTPILOT_URL as string;
  },
  get port(): number {
    return Number(new URL(process.env.PORTPILOT_URL as string).port);
  },
  get token(): string {
    return process.env.PORTPILOT_TOKEN as string;
  },
  get work(): string {
    return process.env.PORTPILOT_WORK as string;
  },
};

/** A raw HTTP response. */
export interface RawResponse {
  status: number;
  headers: Record<string, string | string[] | undefined>;
  body: string;
}

/**
 * Sends a raw HTTP request to the server, with full control over headers
 * (including `Host` and `Origin`, which `fetch` does not allow to change).
 */
export function raw(
  method: string,
  path: string,
  headers: Record<string, string> = {},
  body?: string | Buffer,
): Promise<RawResponse> {
  return new Promise((resolve, reject) => {
    const req = httpRequest(
      { host: "127.0.0.1", port: server.port, method, path, headers: { Host: `127.0.0.1:${server.port}`, ...headers } },
      (res) => {
        const chunks: Buffer[] = [];
        res.on("data", (c: Buffer) => chunks.push(c));
        res.on("end", () => resolve({ status: res.statusCode ?? 0, headers: res.headers, body: Buffer.concat(chunks).toString("utf8") }));
      },
    );
    req.on("error", reject);
    if (body !== undefined) req.write(body);
    req.end();
  });
}

/** Calls the JSON API with the install token and returns the parsed body. */
export async function api<T = unknown>(method: string, path: string, json?: unknown): Promise<{ status: number; data: T }> {
  const headers: Record<string, string> = { "X-LPM-Token": server.token };
  let body: string | undefined;
  if (json !== undefined) {
    headers["Content-Type"] = "application/json";
    body = JSON.stringify(json);
    headers["Content-Length"] = String(Buffer.byteLength(body));
  }
  const r = await raw(method, `/api/v1${path}`, headers, body);
  return { status: r.status, data: (r.body ? JSON.parse(r.body) : null) as T };
}

/** The subset of a service that tests read. */
export interface ServiceInfo {
  id: string;
  name: string;
  state: string;
  port: number | null;
  pid: number | null;
  url: string | null;
  protected: boolean;
  message: string | null;
}

/** The subset of a project returned by `GET /projects` that tests read. */
export interface ProjectInfo {
  id: string;
  name: string;
  root_path: string;
  status: string;
  services: ServiceInfo[];
}

/** Lists projects through the API. */
export async function projects(): Promise<ProjectInfo[]> {
  const r = await api<{ items: ProjectInfo[] }>("GET", "/projects");
  return r.data.items;
}

/** Finds a project by name, or undefined. */
export async function projectNamed(name: string): Promise<ProjectInfo | undefined> {
  return (await projects()).find((p) => p.name === name);
}

/** Polls until `check` returns a truthy value, or throws after `timeoutMs`. */
export async function eventually<T>(
  check: () => Promise<T | undefined | null | false>,
  timeoutMs = 20_000,
  what = "condition",
): Promise<T> {
  const end = Date.now() + timeoutMs;
  while (Date.now() < end) {
    const v = await check();
    if (v) return v;
    await new Promise((r) => setTimeout(r, 300));
  }
  throw new Error(`timed out waiting for ${what}`);
}

/** Stops every service and deletes every project, so a test group starts clean. */
export async function resetProjects(): Promise<void> {
  for (const p of await projects()) await api("POST", `/projects/${p.id}/stop`);
  await eventually(
    async () => (await projects()).every((p) => p.services.every((s) => s.state === "stopped" || s.state === "crashed")),
    30_000,
    "all services stopped",
  );
  for (const p of await projects()) await api("DELETE", `/projects/${p.id}`);
}
