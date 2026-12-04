import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test, expect } from "@playwright/test";
import { api, eventually, projects, raw, server } from "./helpers/api";

/**
 * Hardening checks against the real server: the API must refuse requests
 * without the install token, from foreign hosts or origins, and oversized
 * bodies; removed multi-user endpoints must not exist.
 */
test.describe("API security", () => {
  test("health check is public and minimal", async () => {
    const r = await raw("GET", "/healthz");
    expect(r.status).toBe(200);
    expect(r.body).not.toContain(server.token);
  });

  test("API refuses requests without a token", async () => {
    const r = await raw("GET", "/api/v1/projects");
    expect(r.status).toBe(401);
  });

  test("API refuses a wrong token", async () => {
    const r = await raw("GET", "/api/v1/projects", { "X-LPM-Token": "x".repeat(40) });
    expect(r.status).toBe(401);
  });

  test("API accepts the install token", async () => {
    const r = await api("GET", "/projects");
    expect(r.status).toBe(200);
  });

  test("token is not accepted in the query string", async () => {
    const r = await raw("GET", `/api/v1/projects?token=${server.token}`);
    expect(r.status).toBe(401);
  });

  test("foreign Host header is refused (DNS rebinding)", async () => {
    const page = await raw("GET", "/", { Host: "evil.example:80" });
    expect(page.status).toBeGreaterThanOrEqual(400);
    expect(page.body).not.toContain(server.token);
    const apiCall = await raw("GET", "/api/v1/projects", { Host: "evil.example", "X-LPM-Token": server.token });
    expect(apiCall.status).toBeGreaterThanOrEqual(400);
  });

  test("cross-site Origin cannot change anything (CSRF)", async () => {
    const body = JSON.stringify({ path: server.work });
    const r = await raw(
      "POST",
      "/api/v1/projects",
      { "X-LPM-Token": server.token, Origin: "http://evil.example", "Content-Type": "application/json", "Content-Length": String(body.length) },
      body,
    );
    expect(r.status).toBe(403);
  });

  test("same-origin requests are allowed", async () => {
    const r = await raw("GET", "/api/v1/settings", { "X-LPM-Token": server.token, Origin: server.url });
    expect(r.status).toBe(200);
  });

  test("request bodies over 1 MB are refused", async () => {
    const big = JSON.stringify({ path: "a".repeat(1_100_000) });
    const r = await raw(
      "POST",
      "/api/v1/projects",
      { "X-LPM-Token": server.token, "Content-Type": "application/json", "Content-Length": String(big.length) },
      big,
    ).catch(() => ({ status: 413 }) as { status: number });
    expect(r.status).toBe(413);
  });

  test("malformed JSON is a 400, not a crash", async () => {
    const r = await raw("POST", "/api/v1/projects", { "X-LPM-Token": server.token, "Content-Type": "application/json", "Content-Length": "5" }, "{oops");
    expect(r.status).toBe(400);
    expect((await raw("GET", "/healthz")).status).toBe(200);
  });

  test("WebSocket event stream closes on a wrong token", async () => {
    const result = await new Promise<{ closed: boolean; messages: number }>((resolve) => {
      const ws = new WebSocket(`${server.url.replace("http", "ws")}/api/v1/events`);
      let messages = 0;
      ws.onopen = () => ws.send(JSON.stringify({ type: "auth", token: "y".repeat(40) }));
      ws.onmessage = () => messages++;
      ws.onclose = () => resolve({ closed: true, messages });
      ws.onerror = () => undefined;
      setTimeout(() => resolve({ closed: false, messages }), 5000);
    });
    expect(result.closed).toBe(true);
    expect(result.messages).toBe(0);
  });

  test("WebSocket from a foreign site is refused", async () => {
    const r = await raw("GET", "/api/v1/events", {
      Connection: "Upgrade",
      Upgrade: "websocket",
      "Sec-WebSocket-Version": "13",
      "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
      Origin: "http://evil.example",
    });
    expect(r.status).toBe(403);
  });

  test("multi-user endpoints are gone", async () => {
    for (const path of ["/auth/status", "/users", "/audit"]) {
      const r = await raw("GET", `/api/v1${path}`, { "X-LPM-Token": server.token });
      expect(r.status, path).toBe(404);
    }
  });

  test("emergency stop requires typing STOP", async () => {
    const r = await api("POST", "/system/emergency-stop", { confirm: "stop please" });
    expect(r.status).toBeGreaterThanOrEqual(400);
    expect(r.status).toBeLessThan(500);
  });

  test("PortPilot refuses to kill itself", async () => {
    const r = await api("POST", `/ports/${server.port}/kill`, {});
    expect(r.status).toBeGreaterThanOrEqual(400);
    expect((await raw("GET", "/healthz")).status).toBe(200);
  });

  test("PortPilot refuses to kill operating-system processes", async () => {
    test.skip(process.platform !== "win32", "ports 135/445 belong to Windows services");
    for (const port of [135, 445]) {
      const r = await api("POST", `/ports/${port}/kill`, {});
      expect(r.status, `port ${port}`).toBe(403);
    }
  });

  test("UI page has a strict Content Security Policy", async () => {
    const r = await raw("GET", "/");
    const csp = String(r.headers["content-security-policy"] ?? "");
    expect(csp).toContain("script-src 'self'");
    expect(csp).toContain("frame-ancestors 'none'");
    expect(csp).toContain("object-src 'none'");
    expect(String(r.headers["cache-control"] ?? "")).toContain("no-store");
  });

  test("UI page sets protective headers", async () => {
    const r = await raw("GET", "/");
    expect(r.status).toBe(200);
    expect(String(r.headers["x-content-type-options"] ?? "")).toBe("nosniff");
    const framing = String(r.headers["x-frame-options"] ?? "") + String(r.headers["content-security-policy"] ?? "");
    expect(framing).toMatch(/DENY|frame-ancestors/i);
  });

  test("unknown API paths answer JSON 404 without internals", async () => {
    const r = await raw("GET", "/api/v1/does-not-exist", { "X-LPM-Token": server.token });
    expect(r.status).toBe(404);
    expect(r.body).not.toMatch(/panicked|backtrace|src[\/]/i);
  });

  test("path traversal in static files is refused", async () => {
    for (const path of [
      "/..%2f..%2fCargo.toml",
      "/assets/..%5c..%5c..%5cCargo.toml",
      "/assets/%2e%2e/%2e%2e/%2e%2e/Cargo.toml",
      "/assets/%252e%252e/%252e%252e/Cargo.toml",
      "/assets/....//....//Cargo.toml",
      "/assets/C:%5cWindows%5cwin.ini",
    ]) {
      const r = await raw("GET", path);
      expect(r.body, path).not.toMatch(/\[workspace\]|\[package\]|\[fonts\]/);
    }
  });

  test("look-alike Host headers are refused (DNS rebinding)", async () => {
    const p = server.port;
    for (const host of [`127.0.0.1.evil.example:${p}`, `localhost.evil.example:${p}`, `attacker@127.0.0.1:${p}`, `127.0.0.1:${p}.evil.example`]) {
      const r = await raw("GET", "/api/v1/projects", { Host: host, "X-LPM-Token": server.token });
      expect(r.status, host).toBeGreaterThanOrEqual(400);
    }
    expect((await raw("GET", "/healthz", { Host: `localhost:${p}` })).status).toBe(200);
  });

  test("other local apps and sandboxed pages cannot change anything", async () => {
    // A page on one of your dev servers is a different origin, even on 127.0.0.1.
    for (const origin of [`http://127.0.0.1:${server.port + 1}`, "http://localhost:3000", "null"]) {
      const body = JSON.stringify({ confirm: "STOP" });
      const r = await raw(
        "POST",
        "/api/v1/system/emergency-stop",
        { "X-LPM-Token": server.token, Origin: origin, "Content-Type": "application/json", "Content-Length": String(body.length) },
        body,
      );
      expect(r.status, origin).toBe(403);
      const ws = await raw("GET", "/api/v1/events", {
        Connection: "Upgrade",
        Upgrade: "websocket",
        "Sec-WebSocket-Version": "13",
        "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
        Origin: origin,
      });
      expect(ws.status, `WebSocket from ${origin}`).toBe(403);
    }
  });

  test("no CORS access for foreign origins", async () => {
    const pre = await raw("OPTIONS", "/api/v1/projects", {
      Origin: "http://evil.example",
      "Access-Control-Request-Method": "POST",
      "Access-Control-Request-Headers": "x-lpm-token",
    });
    expect(pre.headers["access-control-allow-origin"]).toBeUndefined();
    const read = await raw("GET", "/api/v1/projects", { "X-LPM-Token": server.token, Origin: "http://evil.example" });
    expect(read.headers["access-control-allow-origin"]).toBeUndefined();
  });

  test("only the exact token in X-LPM-Token is accepted", async () => {
    const cases: Record<string, Record<string, string>> = {
      prefix: { "X-LPM-Token": server.token.slice(0, 16) },
      "other case": { "X-LPM-Token": server.token.toUpperCase() === server.token ? server.token.toLowerCase() : server.token.toUpperCase() },
      bearer: { Authorization: `Bearer ${server.token}` },
      cookie: { Cookie: `lpm_token=${server.token}; token=${server.token}` },
    };
    for (const [name, headers] of Object.entries(cases)) {
      const r = await raw("GET", "/api/v1/projects", headers);
      expect(r.status, name).toBe(401);
      expect(r.body, name).not.toContain(server.token);
    }
  });

  test("WebSocket sends nothing before the auth message", async () => {
    const messages = await new Promise<number>((resolve) => {
      const ws = new WebSocket(`${server.url.replace("http", "ws")}/api/v1/events`);
      let n = 0;
      ws.onmessage = () => n++;
      ws.onerror = () => undefined;
      setTimeout(() => {
        ws.close();
        resolve(n);
      }, 2500);
    });
    expect(messages).toBe(0);
  });

  test("bad input is a 4xx without internals, and the server stays up", async () => {
    const cases: [string, string, string | undefined][] = [
      ["GET", "/api/v1/ports/check?port=70000", undefined],
      ["POST", "/api/v1/ports/0/kill", "{}"],
      ["POST", "/api/v1/ports/99999/kill", "{}"],
      ["POST", "/api/v1/projects", '{"root_path":"relative/path"}'],
      ["POST", "/api/v1/projects", '{"root_path":123}'],
      ["POST", "/api/v1/projects", "[".repeat(5000) + "]".repeat(5000)],
    ];
    for (const [method, path, body] of cases) {
      const headers: Record<string, string> = { "X-LPM-Token": server.token };
      if (body !== undefined) Object.assign(headers, { "Content-Type": "application/json", "Content-Length": String(body.length) });
      const r = await raw(method, path, headers, body);
      expect(r.status, `${method} ${path}`).toBeGreaterThanOrEqual(400);
      expect(r.status, `${method} ${path}`).toBeLessThan(500);
      expect(r.body).not.toMatch(/panicked|backtrace|src[\\/]/i);
    }
    expect((await raw("GET", "/healthz")).status).toBe(200);
  });
});

test.describe("UI escapes untrusted text", () => {
  test("HTML in a command and in log output is shown as text, never run", async ({ page }) => {
    const dir = join(server.work, "loose", "html-output");
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "app.js"), "console.log('<script>alert(1)</script><img src=x onerror=alert(2)>'); setInterval(() => {}, 1e6);");
    const run = await api<{ id: string }>("POST", "/runner/folder", { path: dir, command: 'node app.js "<img src=x onerror=alert(3)>"' });
    expect(run.status).toBeLessThan(300);
    const dialogs: string[] = [];
    page.on("dialog", (d) => {
      dialogs.push(d.message());
      void d.dismiss();
    });
    try {
      await page.goto(`/projects/${run.data.id}?tab=logs`);
      await expect(page.getByText("<script>alert(1)</script><img src=x onerror=alert(2)>")).toBeVisible({ timeout: 15_000 });
      await page.goto(`/projects/${run.data.id}`);
      await expect(page.getByText(/onerror=alert\(3\)/).first()).toBeVisible();
      expect(await page.locator('img[src="x"]').count()).toBe(0);
      expect(dialogs).toEqual([]);
    } finally {
      await api("POST", `/projects/${run.data.id}/stop`);
      await eventually(async () => (await projects()).find((p) => p.id === run.data.id)?.services.every((s) => s.state !== "running" && s.state !== "starting"), 20_000, "test app stopped");
      await api("DELETE", `/projects/${run.data.id}`);
    }
  });
});
