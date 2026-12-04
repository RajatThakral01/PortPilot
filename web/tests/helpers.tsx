import type { ReactNode } from "react";
import { render } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import { EventsClient, setEventsClient } from "../src/api/events";

/** A recorded API call. */
export interface Call {
  method: string;
  path: string;
  body: unknown;
}

/** Routes `fetch` by "METHOD /path" (path without /api/v1 and query) and records calls. */
export function mockApi(routes: Record<string, unknown | ((body: unknown, url: string) => unknown)>): Call[] {
  const calls: Call[] = [];
  vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
    const url = String(input);
    const path = url.replace(/^.*\/api\/v1/, "").split("?")[0];
    const method = (init?.method ?? "GET").toUpperCase();
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({ method, path, body });
    const key = `${method} ${path}`;
    const r = key in routes ? routes[key] : { items: [] };
    const value = typeof r === "function" ? (r as (b: unknown, u: string) => unknown)(body, url) : r;
    // `{ __status: 409, error: {...} }` answers with that HTTP status.
    const status = (value as { __status?: number } | null)?.__status ?? 200;
    return new Response(JSON.stringify(value), { status, headers: { "content-type": "application/json" } });
  });
  return calls;
}

/** API error body for {@link mockApi}. */
export function apiError(status: number, code: string, message: string, details: Record<string, unknown> = {}) {
  return { __status: status, error: { code, message, details } };
}

/** Renders with React Query, a router and a stub event stream. */
export function renderApp(ui: ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  setEventsClient(new EventsClient(qc, () => ({}) as WebSocket));
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );
}

/** Minimal service for UI tests. */
export function svc(id: string, name: string, state: string, extra: Record<string, unknown> = {}) {
  return { id, name, kind: "backend", framework: "express", state, port: 3100, url: "http://localhost:3100", missing: false, protected: false, ...extra };
}

/** Minimal project for UI tests. */
export function proj(id: string, name: string, services: unknown[]) {
  return {
    id,
    name,
    root_path: `/ws/${name}`,
    workspace_root_id: null,
    tags: [],
    auto_detected: true,
    missing: false,
    status: "running",
    created_at: "",
    updated_at: "",
    last_scanned_at: null,
    services,
  };
}
