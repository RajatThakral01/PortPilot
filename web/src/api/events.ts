import { useSyncExternalStore } from "react";
import type { QueryClient } from "@tanstack/react-query";
import { eventsUrl, getToken } from "./client";
import { invalidateRuntime } from "./queries";
import type { LogLine, ServerEvent } from "./types";
import { toast } from "../components/Toasts";

/** Connection status of the event stream. */
export type ConnState = "connecting" | "open" | "closed";

/** Latest resource sample per service. */
export interface Metrics { cpu_percent: number; memory_bytes: number }

type LogListener = (lines: LogLine[]) => void;

/**
 * Single WebSocket client: authenticates with the first message, reconnects
 * with exponential backoff, keeps React Query in sync and fans out logs.
 */
export class EventsClient {
  private ws: WebSocket | null = null;
  private state: ConnState = "closed";
  private stateListeners = new Set<() => void>();
  private logListeners = new Map<string, Set<LogListener>>();
  private metrics = new Map<string, Metrics>();
  private metricsVersion = 0;
  private metricsListeners = new Set<() => void>();
  private retry = 0;
  private stopped = false;
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private qc: QueryClient, private makeSocket: (url: string) => WebSocket = (u) => new WebSocket(u)) {}

  /** Opens the connection. */
  start(): void {
    this.stopped = false;
    this.connect();
  }

  /** Reconnects now, resetting the backoff. */
  restart(): void {
    this.retry = 0;
    if (this.timer) clearTimeout(this.timer);
    const old = this.ws;
    this.ws = null;
    if (old) {
      old.onclose = null;
      old.close();
    }
    this.stopped = false;
    this.connect();
  }

  /** Closes the connection permanently. */
  stop(): void {
    this.stopped = true;
    if (this.timer) clearTimeout(this.timer);
    this.ws?.close();
  }

  private setState(s: ConnState): void {
    this.state = s;
    this.stateListeners.forEach((l) => l());
  }

  private connect(): void {
    this.setState("connecting");
    const ws = this.makeSocket(eventsUrl());
    this.ws = ws;
    ws.onopen = () => ws.send(JSON.stringify({ type: "auth", token: getToken() }));
    ws.onmessage = (m) => this.handle(JSON.parse(String(m.data)) as ServerEvent);
    ws.onclose = () => {
      this.ws = null;
      this.setState("closed");
      if (this.stopped) return;
      const delay = Math.min(10_000, 500 * 2 ** this.retry++);
      this.timer = setTimeout(() => this.connect(), delay);
    };
  }

  /** Handles one server event (public for tests). */
  handle(ev: ServerEvent): void {
    const d = ev.data as Record<string, unknown>;
    switch (ev.type) {
      case "hello":
        this.retry = 0;
        this.setState("open");
        this.resubscribe();
        invalidateRuntime(this.qc);
        break;
      case "service.state_changed":
        invalidateRuntime(this.qc, d.project_id as string);
        if (d.to === "crashed") toast.error(`Service crashed${d.exit_code != null ? ` (exit ${d.exit_code})` : ""}`);
        break;
      case "port.allocated":
      case "port.released":
      case "project.updated":
        invalidateRuntime(this.qc, d.project_id as string | undefined);
        break;
      case "project.operation_failed":
        toast.error(String(d.message));
        invalidateRuntime(this.qc, d.project_id as string);
        break;
      case "scan.completed":
        this.qc.invalidateQueries({ queryKey: ["scan"] });
        invalidateRuntime(this.qc);
        break;
      case "service.metrics":
        this.metrics.set(d.service_id as string, { cpu_percent: d.cpu_percent as number, memory_bytes: d.memory_bytes as number });
        this.metricsVersion++;
        this.metricsListeners.forEach((l) => l());
        break;
      case "service.log":
        this.logListeners.get(d.service_id as string)?.forEach((l) => l(d.lines as LogLine[]));
        break;
      case "resync":
        invalidateRuntime(this.qc);
        break;
    }
  }

  private send(msg: unknown): void {
    if (this.ws && this.ws.readyState === 1 && this.state === "open") this.ws.send(JSON.stringify(msg));
  }

  private resubscribe(): void {
    const ids = [...this.logListeners.keys()];
    if (ids.length) this.send({ type: "subscribe_logs", service_ids: ids });
  }

  /** Subscribes to live logs of a service; returns an unsubscribe function. */
  onLogs(serviceId: string, l: LogListener): () => void {
    let set = this.logListeners.get(serviceId);
    if (!set) {
      set = new Set();
      this.logListeners.set(serviceId, set);
      this.send({ type: "subscribe_logs", service_ids: [serviceId] });
    }
    set.add(l);
    return () => {
      set!.delete(l);
      if (set!.size === 0) {
        this.logListeners.delete(serviceId);
        this.send({ type: "unsubscribe_logs", service_ids: [serviceId] });
      }
    };
  }

  /** Connection state store (for useSyncExternalStore). */
  subscribeState = (l: () => void) => {
    this.stateListeners.add(l);
    return () => this.stateListeners.delete(l);
  };
  getState = () => this.state;

  /** Metrics store. */
  subscribeMetrics = (l: () => void) => {
    this.metricsListeners.add(l);
    return () => this.metricsListeners.delete(l);
  };
  getMetricsVersion = () => this.metricsVersion;
  metricsFor(serviceId: string): Metrics | undefined {
    return this.metrics.get(serviceId);
  }
}

let client: EventsClient | null = null;

/** Installs the global client. */
export function setEventsClient(c: EventsClient): void {
  client = c;
}

/** Global client (throws if not started). */
export function events(): EventsClient {
  if (!client) throw new Error("events client not started");
  return client;
}

/** React hook: connection state. */
export function useConnState(): ConnState {
  const c = client;
  return useSyncExternalStore(c ? c.subscribeState : () => () => {}, c ? c.getState : () => "closed" as ConnState);
}

/** React hook: latest metrics of a service. */
export function useMetrics(serviceId: string): Metrics | undefined {
  const c = client;
  useSyncExternalStore(c ? c.subscribeMetrics : () => () => {}, c ? c.getMetricsVersion : () => 0);
  return c?.metricsFor(serviceId);
}
