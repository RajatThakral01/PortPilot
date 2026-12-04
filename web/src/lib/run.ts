/**
 * Running things, with the two dialogs that keep it from dead-ending:
 * - Command: PortPilot can't tell how to start a folder, or the start failed →
 *   ask for the command (and optional port), save it, try again.
 * - Port conflict: the port the app needs is held by another program →
 *   show who, then kill it and start, or use a free port instead.
 */
import { useSyncExternalStore } from "react";
import type { QueryClient } from "@tanstack/react-query";
import { ApiError, api } from "../api/client";
import { actions, checkPort, invalidateRuntime } from "../api/queries";
import type { PortCheck, Project, Service } from "../api/types";
import { toast } from "../components/Toasts";
import { openExternal, isDesktop } from "./desktop";
import { runner } from "./runner";

/** What the command dialog will do with the command. */
export type CommandTarget =
  | { kind: "folder"; folder: string }
  | { kind: "service"; folder: string; service: Pick<Service, "id" | "name" | "preferred_port">; projectName: string; open: boolean };

/** Dialog currently shown. */
export type RunDialog =
  | null
  | { kind: "command"; target: CommandTarget | null; reason: string; command: string; port: string }
  | {
      kind: "conflict";
      port: number;
      check: PortCheck | null;
      /** What PortPilot was trying to start. */
      what: string;
      killAndRetry: () => Promise<void>;
      freePort: (() => Promise<void>) | null;
      /** The command has the busy port written in it; "free port" puts `{port}` there instead. */
      hardcoded?: { before: string; after: string };
    };

let dialog: RunDialog = null;
const subs = new Set<() => void>();

/** Dialog store (one dialog at a time). */
export const runDialog = {
  get: (): RunDialog => dialog,
  set(next: RunDialog) {
    dialog = next;
    subs.forEach((f) => f());
  },
  close() {
    runDialog.set(null);
  },
  subscribe(fn: () => void) {
    subs.add(fn);
    return () => subs.delete(fn);
  },
};

/** React hook for the dialog store. */
export function useRunDialog(): RunDialog {
  return useSyncExternalStore(runDialog.subscribe, runDialog.get);
}

/**
 * Splits a typed command line like the server does: whitespace separates,
 * quotes group. Throws on an empty line or an unclosed quote.
 */
export function parseCommandLine(line: string): { program: string; args: string[] } {
  const words: string[] = [];
  let cur = "";
  let inWord = false;
  let quote: string | null = null;
  for (const c of line.trim()) {
    if (quote) {
      if (c === quote) quote = null;
      else cur += c;
    } else if (c === '"' || c === "'") {
      quote = c;
      inWord = true;
    } else if (/\s/.test(c)) {
      if (inWord) {
        words.push(cur);
        cur = "";
        inWord = false;
      }
    } else {
      cur += c;
      inWord = true;
    }
  }
  if (quote) throw new Error("unclosed quote");
  if (inWord) words.push(cur);
  if (words.length === 0) throw new Error("type the command that starts the app");
  return { program: words[0], args: words.slice(1) };
}

/** Command line shown back to the user (quotes words with spaces). */
export function commandLine(c: { program: string; args: string[] }): string {
  return [c.program, ...c.args].map((w) => (/\s/.test(w) || w === "" ? `"${w}"` : w)).join(" ");
}

/** Port number from a text field, or undefined when empty / invalid. */
export function portValue(text: string): number | undefined {
  const n = Number(text.trim());
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? n : undefined;
}

/** Matches `port` written as its own number in a command (not inside 31500 or 13150). */
const portPattern = (port: number) => new RegExp(`(?<!\\d)${port}(?!\\d)`, "g");

/** Whether a command line has `port` written in it, e.g. `http.server 3150` or `--port=3150`. */
export function hardcodesPort(command: string | undefined, port: number): boolean {
  return !!command && portPattern(port).test(command);
}

/** The command with every `port` replaced by PortPilot's `{port}` placeholder. */
export function withPortPlaceholder(command: string, port: number): string {
  return command.replace(portPattern(port), "{port}");
}

const isNoCommand = (e: unknown) => e instanceof ApiError && e.details?.no_run_command === true;
const portInUse = (e: unknown): number | null =>
  e instanceof ApiError && e.code === "PORT_IN_USE" && typeof e.details?.port === "number" ? (e.details.port as number) : null;
const folderName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

/** Opens the port conflict dialog (loads who holds the port). */
export async function showConflict(
  port: number,
  what: string,
  retry: () => Promise<unknown>,
  freePort: (() => Promise<unknown>) | null,
  command?: string,
): Promise<void> {
  const base = {
    kind: "conflict" as const,
    port,
    what,
    hardcoded: command && hardcodesPort(command, port) ? { before: command, after: withPortPlaceholder(command, port) } : undefined,
    killAndRetry: async () => {
      await actions.killPort(port);
      runDialog.close();
      await retry();
    },
    freePort: freePort
      ? async () => {
          runDialog.close();
          await freePort();
        }
      : null,
  };
  runDialog.set({ ...base, check: null });
  try {
    const check = await checkPort(port);
    if (runDialog.get()?.kind === "conflict") runDialog.set({ ...base, check });
  } catch {
    /* holder unknown: the dialog still offers the actions */
  }
}

/**
 * "Run a folder": registers it if needed and starts it. Asks for a command
 * when PortPilot can't tell how to run it, and shows a conflict when its port is busy.
 */
export async function runFolder(
  path: string,
  qc: QueryClient,
  opts: { command?: string; port?: number } = {},
): Promise<Project | null> {
  try {
    const p = await actions.runFolder(path, opts.command, opts.port);
    const ids = p.services.map((s) => s.id);
    runner.pin(ids);
    runner.open(ids[0]);
    toast.success(`Starting ${p.name}`);
    return p;
  } catch (e) {
    const port = portInUse(e);
    if (isNoCommand(e)) {
      askCommand({ kind: "folder", folder: path }, `PortPilot can't tell how to start “${folderName(path)}”. Type the command you use to run it.`);
    } else if (port != null) {
      await showConflict(
        port,
        folderName(path),
        () => runFolder(path, qc, opts),
        // A free port only helps if the command uses it: swap a written-in port for {port}.
        () => runFolder(path, qc, { command: opts.command && withPortPlaceholder(opts.command, port) }),
        opts.command,
      );
    } else if (opts.command) {
      askCommand({ kind: "folder", folder: path }, `That didn't start: ${(e as Error).message}`, opts.command, opts.port);
    } else {
      toast.error(`${folderName(path)}: ${(e as Error).message}`);
    }
    return null;
  } finally {
    invalidateRuntime(qc);
  }
}

/**
 * "Add project": registers a folder. When PortPilot can't tell how to run it,
 * asks for the command instead of failing (the dialog then adds and runs it).
 */
export async function addProject(path: string, qc: QueryClient): Promise<Project | null> {
  try {
    const p = (await actions.registerProject(path)) as Project;
    toast.success("Project added");
    return p;
  } catch (e) {
    if (isNoCommand(e)) {
      askCommand({ kind: "folder", folder: path }, `PortPilot couldn't find how to run “${folderName(path)}”. Type the command you use to start it.`);
    } else {
      toast.error((e as Error).message);
    }
    return null;
  } finally {
    invalidateRuntime(qc);
  }
}

/**
 * "Set run command…": lets the user type the command that starts a project.
 * Nothing detected → the command becomes the project's service (run in its
 * folder). Otherwise it replaces the main service's command.
 */
export function askRunCommand(p: Project): void {
  const main = primaryService(p);
  if (!main) {
    askCommand({ kind: "folder", folder: p.root_path }, `PortPilot couldn't find how to run ${p.name}. Type the command you use to start it.`);
    return;
  }
  askCommand(
    { kind: "service", folder: p.root_path, service: main, projectName: p.name, open: false },
    `The command that starts ${p.name} / ${main.name}. Use {port} where the port goes, or let the app read PORT.`,
    commandLine(main.command),
    main.preferred_port,
  );
}

/** Shows the command dialog. */
export function askCommand(target: CommandTarget | null, reason: string, command = "", port?: number | null): void {
  runDialog.set({ kind: "command", target, reason, command, port: port != null ? String(port) : "" });
}

/** The service Open shows in the browser: the first one with a port. */
export function primaryService(p: Project): Service | undefined {
  const live = p.services.filter((s) => !s.missing);
  return live.find((s) => s.port_strategy?.type !== "none") ?? live[0];
}

const ACTIVE = ["starting", "running", "unhealthy", "stopping"];
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * Where a page gets opened once it is ready. Browsers block windows opened
 * after an `await`, so in a browser a tab is opened right away (at the click)
 * and pointed at the URL later.
 */
export function openTarget(w: Window = window): { go: (url: string) => void; cancel: () => void } {
  if (isDesktop()) return { go: (url) => openExternal(url), cancel: () => {} };
  const tab = w.open("about:blank", "_blank");
  return {
    go: (url) => {
      if (tab && !tab.closed) tab.location.href = url;
      else if (!w.open(url, "_blank", "noopener")) toast.info(`Ready at ${url}`);
    },
    cancel: () => tab?.close(),
  };
}

/** Polls a project until `serviceId` is running (true) or has stopped (false). */
export async function waitRunning(projectId: string, serviceId: string, timeoutMs: number, pollMs = 500): Promise<Service | null> {
  const end = Date.now() + timeoutMs;
  for (;;) {
    const p = await api<Project>("GET", `/projects/${projectId}`);
    const s = p.services.find((x) => x.id === serviceId);
    if (!s) return null;
    if (s.state === "running" || (s.state === "unhealthy" && s.url)) return s;
    if (!ACTIVE.includes(s.state)) return s;
    if (Date.now() > end) return s;
    await sleep(pollMs);
  }
}

/**
 * "Open": shows the project in the browser, starting it first when needed.
 * No services → asks for a command. A start that fails or stops at once →
 * asks for the command of that service. Port busy → conflict dialog.
 */
export async function openProject(p: Project, qc: QueryClient, target = openTarget()): Promise<void> {
  const main = primaryService(p);
  if (!main) {
    target.cancel();
    askCommand({ kind: "folder", folder: p.root_path }, `${p.name} has nothing to run yet. Type the command you use to start it.`);
    return;
  }
  if (main.state === "running" && main.url) {
    target.go(main.url);
    return;
  }
  const svcTarget: CommandTarget = { kind: "service", folder: p.root_path, service: main, projectName: p.name, open: true };
  try {
    if (!ACTIVE.includes(main.state)) {
      runner.pin([main.id]);
      await actions.startService(main.id);
      toast.info(`Starting ${p.name}…`);
    }
    const s = await waitRunning(p.id, main.id, main.health_check.startup_timeout_secs * 1000 + 5000);
    invalidateRuntime(qc);
    if (s && (s.state === "running" || s.state === "unhealthy") && s.url) {
      target.go(s.url);
      return;
    }
    target.cancel();
    if (s && ACTIVE.includes(s.state)) {
      toast.info(`${p.name} is still starting; its output is in the runner.`);
      runner.open(main.id);
      return;
    }
    const why = s?.message ?? (s?.last_exit_code != null ? `it exited with code ${s.last_exit_code}` : "it stopped right after starting");
    askCommand(svcTarget, `${p.name} didn't start (${why}). Check the command that runs it.`, commandLine(main.command), main.preferred_port);
  } catch (e) {
    target.cancel();
    const port = portInUse(e);
    if (port != null) {
      const line = commandLine(main.command);
      await showConflict(
        port,
        `${p.name} / ${main.name}`,
        () => openProject(p, qc, openTarget()),
        async () => {
          const patch: Partial<Service> = { preferred_port: null };
          if (hardcodesPort(line, port)) patch.command = parseCommandLine(withPortPlaceholder(line, port));
          await actions.updateService(main.id, patch);
          await openProject(p, qc, openTarget());
        },
        line,
      );
    } else {
      askCommand(svcTarget, `${p.name} didn't start: ${(e as Error).message}`, commandLine(main.command), main.preferred_port);
    }
  } finally {
    invalidateRuntime(qc);
  }
}

/**
 * Saves the command from the dialog and runs it. Returns an error message for
 * the dialog, or null when it went through.
 */
export async function submitCommand(target: CommandTarget, command: string, port: number | undefined, qc: QueryClient): Promise<string | null> {
  let parsed: { program: string; args: string[] };
  try {
    parsed = parseCommandLine(command);
  } catch (e) {
    return (e as Error).message;
  }
  if (target.kind === "folder") {
    runDialog.close();
    await runFolder(target.folder, qc, { command, port });
    return null;
  }
  try {
    await actions.updateService(target.service.id, { command: parsed, preferred_port: port ?? null } as Partial<Service>, true);
  } catch (e) {
    const busy = portInUse(e);
    if (busy == null) return (e as Error).message;
    runDialog.close();
    await showConflict(
      busy,
      `${target.projectName} / ${target.service.name}`,
      () => submitCommand(target, command, port, qc),
      () => submitCommand(target, withPortPlaceholder(command, busy), undefined, qc),
      command,
    );
    return null;
  } finally {
    invalidateRuntime(qc);
  }
  runDialog.close();
  const p = await api<Project>("GET", `/projects/${(await api<Service>("GET", `/services/${target.service.id}`)).project_id}`);
  await openProject(p, qc, target.open ? openTarget() : { go: () => {}, cancel: () => {} });
  return null;
}
