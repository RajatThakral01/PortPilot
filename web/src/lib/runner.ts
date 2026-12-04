import { useSyncExternalStore } from "react";
import type { QueryClient } from "@tanstack/react-query";
import { actions, invalidateRuntime } from "../api/queries";
import { askRunCommand, runFolder } from "./run";
import type { HostListener, Project, Service } from "../api/types";
import { toast } from "../components/Toasts";

/** Runner panel state (per browser, survives reloads). */
export interface RunnerState {
  open: boolean;
  /** Services kept as tabs after they stop (e.g. to read a crash). */
  pinned: string[];
  selected: string | null;
}

const KEY = "lpm.runner";
const ACTIVE = ["starting", "running", "unhealthy", "stopping"];

function load(): RunnerState {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { open: false, pinned: [], selected: null, ...JSON.parse(raw) };
  } catch {
    /* storage unavailable */
  }
  return { open: false, pinned: [], selected: null };
}

let state: RunnerState = load();
const subs = new Set<() => void>();

function set(next: Partial<RunnerState>) {
  state = { ...state, ...next };
  try {
    localStorage.setItem(KEY, JSON.stringify(state));
  } catch {
    /* storage unavailable */
  }
  subs.forEach((f) => f());
}

/** Runner panel store. */
export const runner = {
  get: (): RunnerState => state,
  subscribe(fn: () => void) {
    subs.add(fn);
    return () => subs.delete(fn);
  },
  open: (select?: string) => set({ open: true, ...(select ? { selected: select } : {}) }),
  close: () => set({ open: false }),
  toggle: () => set({ open: !state.open }),
  select: (id: string) => set({ selected: id }),
  pin: (ids: string[]) => {
    const add = ids.filter((i) => !state.pinned.includes(i));
    if (add.length) set({ pinned: [...state.pinned, ...add] });
  },
  unpin: (id: string) => set({ pinned: state.pinned.filter((p) => p !== id), selected: state.selected === id ? null : state.selected }),
};

/** React hook for the runner store. */
export function useRunner(): RunnerState {
  return useSyncExternalStore(runner.subscribe, runner.get);
}

/** True while a service process exists. */
export const isActive = (s: Pick<Service, "state">) => ACTIVE.includes(s.state);

/** One runner tab. */
export interface RunnerTab {
  service: Service;
  project: Pick<Project, "id" | "name">;
  active: boolean;
}

/** Tabs: every running service plus pinned ones that have stopped. */
export function runnerTabs(projects: Project[], pinned: string[]): RunnerTab[] {
  const out: RunnerTab[] = [];
  for (const p of projects) {
    for (const s of p.services) {
      const active = isActive(s);
      if (active || pinned.includes(s.id)) out.push({ service: s, project: { id: p.id, name: p.name }, active });
    }
  }
  return out;
}

/** Registers (if needed) and starts a folder (see `run.ts`). */
export { runFolder } from "./run";

/** Starts a registered project and shows it in the runner. */
export async function runProject(p: Project, qc: QueryClient): Promise<void> {
  // Nothing detected to run: ask for the command instead of failing.
  if (p.services.length === 0) return askRunCommand(p);
  try {
    await actions.startProject(p.id);
    const ids = p.services.map((s) => s.id);
    runner.pin(ids);
    runner.open(ids[0]);
  } catch (e) {
    toast.error(`${p.name}: ${(e as Error).message}`);
  } finally {
    invalidateRuntime(qc);
  }
}

/** Confirmation for taking over a dev server that runs outside PortPilot. */
export function takeOverPrompt(l: Pick<HostListener, "port" | "pid" | "process_name" | "project_root">): string {
  const who = `${l.process_name ?? "a process"}${l.pid != null ? ` (pid ${l.pid})` : ""}`;
  return `${l.project_root} is already running outside PortPilot as ${who} on port ${l.port}.\n\nStop it and run it in PortPilot instead? PortPilot will give it a managed port and show its logs.`;
}

/** Stops an outside dev server and runs its folder in PortPilot. */
export async function takeOver(l: HostListener, qc: QueryClient): Promise<void> {
  if (!l.project_root || !window.confirm(takeOverPrompt(l))) return;
  try {
    if (l.pid != null) await actions.killPort(l.port);
  } catch (e) {
    toast.error(`Could not stop the outside process: ${(e as Error).message}`);
    return;
  }
  if (l.registered_project_id) {
    // Already an PortPilot project (its process was started outside): start the project itself.
    try {
      await actions.startProject(l.registered_project_id);
      runner.open();
      toast.success("Starting it in PortPilot");
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      invalidateRuntime(qc);
    }
    return;
  }
  await runFolder(l.project_root, qc);
}
