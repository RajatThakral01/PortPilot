import { QueryClient } from "@tanstack/react-query";
import {
  commandLine,
  hardcodesPort,
  openProject,
  parseCommandLine,
  portValue,
  primaryService,
  runDialog,
  runFolder,
  submitCommand,
  withPortPlaceholder,
} from "../../src/lib/run";
import { addProject, askRunCommand } from "../../src/lib/run";
import { runProject } from "../../src/lib/runner";
import type { Project } from "../../src/api/types";
import { apiError, mockApi, proj, svc } from "../helpers";

const qc = () => new QueryClient();
const flush = () => new Promise((r) => setTimeout(r, 0));
const target = () => ({ go: vi.fn(), cancel: vi.fn() });

afterEach(() => {
  runDialog.close();
  vi.restoreAllMocks();
});

describe("command line", () => {
  it("splits like the server and quotes back", () => {
    expect(parseCommandLine('  python "my server.py" --port 8000 ')).toEqual({ program: "python", args: ["my server.py", "--port", "8000"] });
    expect(parseCommandLine("node -e 'console.log(1)'")).toEqual({ program: "node", args: ["-e", "console.log(1)"] });
    expect(() => parseCommandLine("   ")).toThrow();
    expect(() => parseCommandLine('python "oops')).toThrow("unclosed quote");
    expect(commandLine({ program: "python", args: ["my server.py", "x"] })).toBe('python "my server.py" x');
  });

  it("finds a port written into a command and swaps it for {port}", () => {
    expect(hardcodesPort("python -m http.server 3150 --bind 127.0.0.1", 3150)).toBe(true);
    expect(hardcodesPort("node server.js --port=3150", 3150)).toBe(true);
    expect(hardcodesPort("python manage.py runserver 127.0.0.1:3150", 3150)).toBe(true);
    expect(hardcodesPort("serve --port 31500", 3150)).toBe(false);
    expect(hardcodesPort("serve --port 13150", 3150)).toBe(false);
    expect(hardcodesPort("npm run dev", 3150)).toBe(false);
    expect(hardcodesPort(undefined, 3150)).toBe(false);
    expect(withPortPlaceholder("python -m http.server 3150 --bind 127.0.0.1", 3150)).toBe("python -m http.server {port} --bind 127.0.0.1");
    expect(withPortPlaceholder("x --port=3150 --hmr 3150", 3150)).toBe("x --port={port} --hmr {port}");
  });

  it("reads a port field", () => {
    expect(portValue("8000")).toBe(8000);
    expect(portValue(" ")).toBeUndefined();
    expect(portValue("70000")).toBeUndefined();
  });
});

describe("runFolder", () => {
  it("asks for a command when LPM can't tell how to run the folder", async () => {
    mockApi({
      "POST /runner/folder": apiError(422, "VALIDATION_ERROR", "nothing", { no_run_command: true }),
    });
    expect(await runFolder("C:\\code\\plain", qc())).toBeNull();
    expect(runDialog.get()).toMatchObject({ kind: "command", target: { kind: "folder", folder: "C:\\code\\plain" } });
  });

  it("sends the command and port", async () => {
    const calls = mockApi({ "POST /runner/folder": proj("p", "plain", [svc("a", "app", "starting")]) });
    const p = await runFolder("C:\\code\\plain", qc(), { command: "python serve.py", port: 8000 });
    expect(p?.name).toBe("plain");
    expect(calls.find((c) => c.path === "/runner/folder")?.body).toEqual({ path: "C:\\code\\plain", command: "python serve.py", port: 8000 });
  });

  it("shows a port conflict with the holder, and kill-then-retry runs again", async () => {
    let attempts = 0;
    const calls = mockApi({
      "POST /runner/folder": () => (++attempts === 1 ? apiError(409, "PORT_IN_USE", "port 8000 busy", { port: 8000, service_id: "a" }) : proj("p", "plain", [svc("a", "app", "starting")])),
      "GET /ports/check": { port: 8000, probe: "in_use", holder: { port: 8000, pid: 42, process_name: "python.exe", project_root: "C:\\other", addresses: [], system: false }, allocation: null, summary: "busy" },
      "POST /ports/8000/kill": { port: 8000, freed: true, killed_pids: [42], method: "process" },
    });
    await runFolder("C:\\code\\plain", qc(), { command: "python serve.py", port: 8000 });
    const d = runDialog.get();
    expect(d).toMatchObject({ kind: "conflict", port: 8000, what: "plain" });
    expect(d?.kind === "conflict" && d.check?.holder?.process_name).toBe("python.exe");
    if (d?.kind !== "conflict") throw new Error("no conflict");
    await d.killAndRetry();
    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual(
      expect.arrayContaining(["POST /ports/8000/kill"]),
    );
    expect(attempts).toBe(2);
    expect(runDialog.get()).toBeNull();
  });

  it("use a free port retries without the port", async () => {
    const bodies: unknown[] = [];
    mockApi({
      "POST /runner/folder": (b: unknown) => {
        bodies.push(b);
        return bodies.length === 1 ? apiError(409, "PORT_IN_USE", "busy", { port: 8000 }) : proj("p", "plain", []);
      },
      "GET /ports/check": { port: 8000, probe: "in_use", holder: null, allocation: null, summary: "busy" },
    });
    await runFolder("C:\\x", qc(), { command: "python s.py", port: 8000 });
    const d = runDialog.get();
    if (d?.kind !== "conflict" || !d.freePort) throw new Error("no conflict");
    await d.freePort();
    expect(bodies[1]).toEqual({ path: "C:\\x", command: "python s.py" });
    expect(d.hardcoded).toBeUndefined();
  });

  it("use a free port puts {port} where the command had the busy port", async () => {
    const bodies: unknown[] = [];
    mockApi({
      "POST /runner/folder": (b: unknown) => {
        bodies.push(b);
        return bodies.length === 1 ? apiError(409, "PORT_IN_USE", "busy", { port: 3150 }) : proj("p", "site", []);
      },
      "GET /ports/check": { port: 3150, probe: "in_use", holder: null, allocation: null, summary: "busy" },
    });
    await runFolder("C:\\site", qc(), { command: "python -m http.server 3150 --bind 127.0.0.1", port: 3150 });
    const d = runDialog.get();
    if (d?.kind !== "conflict" || !d.freePort) throw new Error("no conflict");
    expect(d.hardcoded).toEqual({ before: "python -m http.server 3150 --bind 127.0.0.1", after: "python -m http.server {port} --bind 127.0.0.1" });
    await d.freePort();
    expect(bodies[1]).toEqual({ path: "C:\\site", command: "python -m http.server {port} --bind 127.0.0.1" });
  });
});

describe("openProject", () => {
  const running = proj("p", "shop", [svc("a", "api", "running", { port_strategy: { type: "env", var: "PORT" }, health_check: { startup_timeout_secs: 1 } })]) as unknown as Project;

  it("opens a running project right away", async () => {
    mockApi({});
    const t = target();
    await openProject(running, qc(), t);
    expect(t.go).toHaveBeenCalledWith("http://localhost:3100");
  });

  it("starts a stopped project, waits, then opens it", async () => {
    let state = "stopped";
    const p = () => proj("p", "shop", [svc("a", "api", state, { command: { program: "npm", args: ["run", "dev"] }, health_check: { startup_timeout_secs: 5 }, port_strategy: { type: "env", var: "PORT" } })]);
    mockApi({
      "POST /services/a/start": () => {
        state = "running";
        return svc("a", "api", "starting");
      },
      "GET /projects/p": () => p(),
    });
    const t = target();
    await openProject(p() as unknown as Project, qc(), t);
    expect(t.go).toHaveBeenCalledWith("http://localhost:3100");
  });

  it("asks for the command when the start fails", async () => {
    mockApi({
      "POST /services/a/start": apiError(500, "RUNTIME_ERROR", "program not found: nodee"),
    });
    const p = proj("p", "shop", [svc("a", "api", "stopped", { command: { program: "nodee", args: ["server.js"] }, health_check: { startup_timeout_secs: 5 } })]) as unknown as Project;
    const t = target();
    await openProject(p, qc(), t);
    expect(t.cancel).toHaveBeenCalled();
    expect(runDialog.get()).toMatchObject({ kind: "command", command: "nodee server.js", target: { kind: "service", service: { id: "a" } } });
  });

  it("asks for the command when the app exits right after starting", async () => {
    mockApi({
      "POST /services/a/start": svc("a", "api", "starting"),
      "GET /projects/p": proj("p", "shop", [svc("a", "api", "crashed", { last_exit_code: 1, message: null })]),
    });
    const p = proj("p", "shop", [svc("a", "api", "stopped", { command: { program: "node", args: ["x.js"] }, health_check: { startup_timeout_secs: 5 } })]) as unknown as Project;
    await openProject(p, qc(), target());
    const d = runDialog.get();
    expect(d?.kind === "command" && d.reason).toContain("exited with code 1");
  });

  it("shows a conflict when the pinned port is busy", async () => {
    mockApi({
      "POST /services/a/start": apiError(409, "PORT_IN_USE", "port 8000 is in use by another process", { port: 8000, service_id: "a" }),
      "GET /ports/check": { port: 8000, probe: "in_use", holder: null, allocation: null, summary: "busy" },
    });
    const p = proj("p", "shop", [svc("a", "api", "stopped", { preferred_port: 8000, command: { program: "node", args: [] }, health_check: { startup_timeout_secs: 5 } })]) as unknown as Project;
    await openProject(p, qc(), target());
    await flush();
    expect(runDialog.get()).toMatchObject({ kind: "conflict", port: 8000, what: "shop / api" });
  });

  it("use a free port also fixes a saved command that has the port written in it", async () => {
    const calls = mockApi({
      "POST /services/a/start": apiError(409, "PORT_IN_USE", "busy", { port: 8000, service_id: "a" }),
      "GET /ports/check": { port: 8000, probe: "in_use", holder: null, allocation: null, summary: "busy" },
      "PATCH /services/a": svc("a", "api", "stopped"),
    });
    const p = proj("p", "shop", [svc("a", "api", "stopped", { preferred_port: 8000, command: { program: "python", args: ["-m", "http.server", "8000"] }, health_check: { startup_timeout_secs: 5 } })]) as unknown as Project;
    await openProject(p, qc(), target());
    await flush();
    const d = runDialog.get();
    if (d?.kind !== "conflict" || !d.freePort) throw new Error("no conflict");
    vi.spyOn(window, "open").mockReturnValue(null); // the retry reopens the page
    await d.freePort().catch(() => {});
    expect(calls.find((c) => c.method === "PATCH")?.body).toEqual({ preferred_port: null, command: { program: "python", args: ["-m", "http.server", "{port}"] } });
  });

  it("asks for a command when the project has no services", async () => {
    mockApi({});
    await openProject(proj("p", "empty", []) as unknown as Project, qc(), target());
    expect(runDialog.get()).toMatchObject({ kind: "command", target: { kind: "folder", folder: "/ws/empty" } });
  });

  it("primary service is the first with a port", () => {
    const p = proj("p", "x", [svc("w", "worker", "stopped", { port_strategy: { type: "none" } }), svc("a", "api", "stopped")]) as unknown as Project;
    expect(primaryService(p)?.id).toBe("a");
  });
});

describe("askRunCommand", () => {
  it("asks for the folder's command when nothing was detected", () => {
    askRunCommand(proj("p", "plain", []) as unknown as Project);
    const d = runDialog.get();
    expect(d).toMatchObject({ kind: "command", target: { kind: "folder", folder: "/ws/plain" }, command: "" });
    expect(d?.kind === "command" && d.reason).toContain("couldn't find how to run plain");
  });

  it("edits the main service's command otherwise", () => {
    const p = proj("p", "shop", [svc("a", "api", "stopped", { command: { program: "npm", args: ["run", "dev"] }, preferred_port: 8000 })]) as unknown as Project;
    askRunCommand(p);
    expect(runDialog.get()).toMatchObject({ kind: "command", command: "npm run dev", port: "8000", target: { kind: "service", service: { id: "a" }, open: false } });
  });

  it("adding a folder PortPilot can't run asks for the command instead of failing", async () => {
    mockApi({
      "POST /projects": apiError(422, "VALIDATION_ERROR", "no runnable services detected at this path", { no_run_command: true }),
    });
    expect(await addProject("C:\\code\\plain-app", qc())).toBeNull();
    const d = runDialog.get();
    expect(d).toMatchObject({ kind: "command", target: { kind: "folder", folder: "C:\\code\\plain-app" } });
    expect(d?.kind === "command" && d.reason).toContain("couldn't find how to run “plain-app”");
  });

  it("running a project with nothing detected asks for the command", async () => {
    const calls = mockApi({});
    await runProject(proj("p", "plain", []) as unknown as Project, qc());
    expect(runDialog.get()).toMatchObject({ kind: "command", target: { kind: "folder" } });
    expect(calls.some((c) => c.path.includes("/start"))).toBe(false);
  });
});

describe("submitCommand", () => {
  it("rejects a bad command line without calling the API", async () => {
    const calls = mockApi({});
    expect(await submitCommand({ kind: "folder", folder: "C:\\x" }, 'python "oops', undefined, qc())).toBe("unclosed quote");
    expect(calls).toHaveLength(0);
  });

  it("saves a service's command and port", async () => {
    const calls = mockApi({
      "PATCH /services/a": svc("a", "api", "stopped"),
      "GET /services/a": { ...svc("a", "api", "stopped"), project_id: "p" },
      "GET /projects/p": proj("p", "shop", [svc("a", "api", "running", { port_strategy: { type: "env", var: "PORT" } })]),
    });
    const err = await submitCommand(
      { kind: "service", folder: "/ws/shop", service: { id: "a", name: "api", preferred_port: null }, projectName: "shop", open: false },
      "node server.js",
      8000,
      qc(),
    );
    expect(err).toBeNull();
    expect(calls.find((c) => c.method === "PATCH")?.body).toEqual({ command: { program: "node", args: ["server.js"] }, preferred_port: 8000 });
  });
});
