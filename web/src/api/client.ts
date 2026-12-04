import { API_BASE, DEV_TOKEN } from "../config/env";

/** Error returned by the PortPilot API (`{ error: { code, message, details } }`). */
export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
    public details: Record<string, unknown> = {},
  ) {
    super(message);
  }

  /** Field errors from a 422 response. */
  get fieldErrors(): Record<string, string> {
    return (this.details.fields as Record<string, string>) ?? {};
  }
}

/** Reads the install token injected into index.html by the server. */
export function readToken(doc: Document = document): string {
  const meta = doc.querySelector('meta[name="lpm-token"]')?.getAttribute("content") ?? "";
  if (meta && meta !== "__LPM_TOKEN__") return meta;
  return DEV_TOKEN;
}

let token = typeof document !== "undefined" ? readToken() : "";

/** Overrides the token (tests). */
export function setToken(t: string): void {
  token = t;
}

/** Current token. */
export function getToken(): string {
  return token;
}

/** Performs a JSON request with the install token; throws {@link ApiError} on non-2xx. */
export async function api<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(`${API_BASE}/api/v1${path}`, {
    method,
    headers: {
      "X-LPM-Token": token,
      ...(body !== undefined ? { "Content-Type": "application/json" } : {}),
    },
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  if (res.status === 204) return undefined as T;
  const text = await res.text();
  const json = text ? JSON.parse(text) : undefined;
  if (!res.ok) {
    const e = json?.error ?? {};
    throw new ApiError(res.status, e.code ?? "HTTP_ERROR", e.message ?? res.statusText, e.details ?? {});
  }
  return json as T;
}

/** Downloads a text resource with the token and saves it as a file. */
export async function downloadFile(path: string, fallbackName: string): Promise<void> {
  const res = await fetch(`${API_BASE}/api/v1${path}`, { headers: { "X-LPM-Token": token } });
  if (!res.ok) throw new ApiError(res.status, "DOWNLOAD_FAILED", "download failed");
  const blob = await res.blob();
  const cd = res.headers.get("content-disposition") ?? "";
  const name = /filename="([^"]+)"/.exec(cd)?.[1] ?? fallbackName;
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
}

/** WebSocket URL of the event stream. */
export function eventsUrl(): string {
  const base = API_BASE || window.location.origin;
  return `${base.replace(/^http/, "ws")}/api/v1/events`;
}
