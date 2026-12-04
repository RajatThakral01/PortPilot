import { useEffect, useMemo, useRef, useState } from "react";
import { downloadFile } from "../api/client";
import { events } from "../api/events";
import { fetchLogs } from "../api/queries";
import type { LogLine } from "../api/types";
import { Button, inputCls } from "./ui";
import { toast } from "./Toasts";

/** Max lines kept in the browser. */
export const MAX_LINES = 5000;

/** Merges new lines (dedup by seq, keep order, cap length). */
export function mergeLines(existing: LogLine[], incoming: LogLine[], max = MAX_LINES): LogLine[] {
  const last = existing.length ? existing[existing.length - 1].seq : 0;
  const fresh = incoming.filter((l) => l.seq > last);
  if (fresh.length === 0) return existing;
  const all = existing.concat(fresh);
  return all.length > max ? all.slice(all.length - max) : all;
}

/** Case-insensitive filter. */
export function filterLines(lines: LogLine[], q: string): LogLine[] {
  if (!q) return lines;
  const n = q.toLowerCase();
  return lines.filter((l) => l.text.toLowerCase().includes(n));
}

const streamCls = { stdout: "", stderr: "text-red-600 dark:text-red-400", system: "text-sky-700 dark:text-sky-400 italic" };

/** Live log viewer for one service: initial tail + WebSocket stream. */
export function LogViewer({ serviceId, serviceName, compact = false }: { serviceId: string; serviceName: string; compact?: boolean }) {
  const [lines, setLines] = useState<LogLine[]>([]);
  const [q, setQ] = useState("");
  const [paused, setPaused] = useState(false);
  const [clearedAt, setClearedAt] = useState(0);
  const pausedRef = useRef(paused);
  const buffer = useRef<LogLine[]>([]);
  const box = useRef<HTMLDivElement>(null);
  pausedRef.current = paused;

  useEffect(() => {
    let alive = true;
    setLines([]);
    buffer.current = [];
    fetchLogs(serviceId)
      .then((l) => alive && setLines((cur) => mergeLines(l, cur)))
      .catch((e: Error) => toast.error(e.message));
    const off = events().onLogs(serviceId, (incoming) => {
      if (pausedRef.current) {
        buffer.current = mergeLines(buffer.current, incoming);
        return;
      }
      setLines((cur) => mergeLines(cur, incoming));
    });
    return () => {
      alive = false;
      off();
    };
  }, [serviceId]);

  useEffect(() => {
    if (!paused && buffer.current.length) {
      const b = buffer.current;
      buffer.current = [];
      setLines((cur) => mergeLines(cur, b));
    }
  }, [paused]);

  const visible = useMemo(() => filterLines(lines.filter((l) => l.seq > clearedAt), q), [lines, q, clearedAt]);

  useEffect(() => {
    if (!paused && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [visible, paused]);

  return (
    <div className={`flex h-full flex-col gap-2 ${compact ? "min-h-0" : "min-h-[420px]"}`}>
      <div className="flex flex-wrap items-center gap-2">
        <input
          className={`${inputCls} ${compact ? "w-48 py-1 text-xs" : "w-64"}`}
          placeholder="Filter lines…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          aria-label="Filter log lines"
        />
        <Button size="sm" onClick={() => setPaused((p) => !p)}>{paused ? "Resume" : "Pause"}</Button>
        <Button size="sm" onClick={() => setClearedAt(lines.length ? lines[lines.length - 1].seq : 0)}>Clear view</Button>
        <Button size="sm" onClick={() => downloadFile(`/services/${serviceId}/logs/download`, `${serviceName}.log`).catch((e: Error) => toast.error(e.message))}>
          Download
        </Button>
        <span className="text-xs text-muted">{visible.length} lines{paused ? " · paused" : ""}</span>
      </div>
      <div
        ref={box}
        className="min-h-0 flex-1 overflow-auto rounded-md border border-line bg-zinc-950 p-3 font-mono text-xs leading-5 text-zinc-100"
        data-testid="log-box"
      >
        {visible.length === 0 ? (
          <p className="text-zinc-500">No output yet.</p>
        ) : (
          visible.map((l) => (
            <div key={l.seq} className={`whitespace-pre-wrap break-all ${streamCls[l.stream]}`}>
              <span className="mr-2 select-none text-zinc-500">{l.ts.slice(11, 19)}</span>
              {l.text}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
