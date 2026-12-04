import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { killPrompt } from "../pages/ListenersView";
import { portValue, runDialog, runFolder, submitCommand, useRunDialog, type CommandTarget } from "../lib/run";
import { FolderPickerButton } from "./FolderPicker";
import { toast } from "./Toasts";
import { Button, Field, Modal, inputCls } from "./ui";

/** Both run dialogs; mounted once in the app shell. */
export function RunDialogs() {
  const d = useRunDialog();
  if (!d) return null;
  return d.kind === "command" ? <CommandDialog key={`${d.target?.folder ?? ""}|${d.reason}`} /> : <ConflictDialog />;
}

/** "How do I run this?": command (+ optional port) for a folder or a service. */
export function CommandDialog() {
  const d = useRunDialog();
  const qc = useQueryClient();
  const [folder, setFolder] = useState(d?.kind === "command" ? (d.target?.folder ?? "") : "");
  const [command, setCommand] = useState(d?.kind === "command" ? d.command : "");
  const [port, setPort] = useState(d?.kind === "command" ? d.port : "");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  if (d?.kind !== "command") return null;
  const target: CommandTarget | null = d.target ?? (folder.trim() ? { kind: "folder", folder: folder.trim() } : null);
  const badPort = port.trim() !== "" && portValue(port) === undefined;
  const submit = async () => {
    if (!target) return setError("Choose the project folder first.");
    if (badPort) return setError("Port must be a number from 1 to 65535.");
    setBusy(true);
    setError(null);
    const err = await submitCommand(target, command, portValue(port), qc).catch((e: Error) => e.message);
    setBusy(false);
    if (err) setError(err);
  };
  return (
    <Modal
      open
      title={d.target?.kind === "service" ? `How do I run ${d.target.projectName}?` : "Run with your own command"}
      onClose={() => runDialog.close()}
      footer={
        <>
          <Button onClick={() => runDialog.close()}>Cancel</Button>
          <Button variant="primary" disabled={busy || !command.trim() || !target} onClick={submit}>
            {busy ? "Starting…" : d.target?.kind === "service" ? "Save and run" : "▶ Run"}
          </Button>
        </>
      }
    >
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        {d.reason && <p className="rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-900 [overflow-wrap:anywhere] dark:bg-amber-950 dark:text-amber-200">{d.reason}</p>}
        {d.target ? (
          <p className="text-xs text-muted">
            Runs in <span className="font-mono [overflow-wrap:anywhere]">{d.target.folder}</span>
          </p>
        ) : (
          <Field label="Project folder">
            <div className="flex gap-2">
              <input className={`${inputCls} flex-1 font-mono text-xs`} value={folder} onChange={(e) => setFolder(e.target.value)} placeholder="C:\code\my-app" aria-label="Project folder" />
              <FolderPickerButton size="sm" label="Choose…" onPick={setFolder} />
            </div>
          </Field>
        )}
        <Field label="Command" hint="e.g. npm run dev · python -m http.server {port} · go run . ({port} becomes PortPilot's port; no shell: put && or pipes in a script)">
          <input className={`${inputCls} font-mono`} autoFocus value={command} onChange={(e) => setCommand(e.target.value)} placeholder="npm run dev" aria-label="Command" />
        </Field>
        <Field label="Port (optional)" hint="Leave empty and PortPilot picks a free port and passes it as PORT. Fill it in if your app always uses one port." error={badPort ? "1–65535" : undefined}>
          <input className={`${inputCls} w-32 font-mono`} value={port} onChange={(e) => setPort(e.target.value.replace(/[^\d]/g, ""))} placeholder="3000" aria-label="Port" inputMode="numeric" />
        </Field>
        {error && <p className="text-sm text-red-600 [overflow-wrap:anywhere] dark:text-red-400" role="alert">{error}</p>}
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

/** Port conflict: who holds the port, kill it and start, or use a free port. */
export function ConflictDialog() {
  const d = useRunDialog();
  const [busy, setBusy] = useState<"kill" | "free" | null>(null);
  useEffect(() => setBusy(null), [d]);
  if (d?.kind !== "conflict") return null;
  const h = d.check?.holder ?? null;
  const owner = d.check?.allocation ?? null;
  const who = h ? `${h.container ?? h.process_name ?? "a program"}${h.pid != null ? ` (pid ${h.pid})` : ""}` : owner ? `PortPilot service ${owner.project_name} / ${owner.service_name}` : "another program";
  const killable = !h || !h.system;
  const act = async (kind: "kill" | "free", fn: () => Promise<void>) => {
    setBusy(kind);
    try {
      await fn();
    } catch (e) {
      toast.error((e as Error).message);
      setBusy(null);
    }
  };
  return (
    <Modal
      open
      title={`Port ${d.port} is busy`}
      onClose={() => runDialog.close()}
      footer={
        <>
          <Button onClick={() => runDialog.close()}>Cancel</Button>
          {d.freePort && (
            <Button disabled={busy != null} onClick={() => act("free", d.freePort!)}>
              {busy === "free" ? "Starting…" : "Use a free port instead"}
            </Button>
          )}
          {killable && (
            <Button
              variant="danger"
              disabled={busy != null}
              onClick={() => (!h || window.confirm(killPrompt(h))) && act("kill", d.killAndRetry)}
            >
              {busy === "kill" ? "Killing…" : "Kill it and start"}
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm" role="alert">
        <p>
          <strong>{d.what}</strong> needs port <span className="font-mono">{d.port}</span>, but it is used by <strong>{who}</strong>.
        </p>
        {!d.check ? (
          <p className="text-xs text-muted">Looking up who uses it…</p>
        ) : (
          h && (
            <dl className="grid grid-cols-[5.5rem_1fr] gap-x-2 gap-y-1 rounded-md border border-line p-3 text-xs">
              <dt className="text-muted">Program</dt>
              <dd>{who}</dd>
              {(h.project_root ?? h.cwd) && (
                <>
                  <dt className="text-muted">Folder</dt>
                  <dd className="font-mono [overflow-wrap:anywhere]">{h.project_root ?? h.cwd}</dd>
                </>
              )}
              {h.command && (
                <>
                  <dt className="text-muted">Command</dt>
                  <dd className="font-mono [overflow-wrap:anywhere]">{h.command}</dd>
                </>
              )}
              {h.managed_by && (
                <>
                  <dt className="text-muted">In PortPilot</dt>
                  <dd>{h.managed_by.project_name} / {h.managed_by.service_name}</dd>
                </>
              )}
            </dl>
          )
        )}
        {d.hardcoded && d.freePort && (
          <div className="rounded-md bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:bg-amber-950 dark:text-amber-200" data-testid="hardcoded-port">
            <p>
              The command has <span className="font-mono">{d.port}</span> written in it, so a free port alone wouldn't help. <strong>Use a free port instead</strong> runs:
            </p>
            <p className="mt-1 font-mono [overflow-wrap:anywhere]">{d.hardcoded.after}</p>
            <p className="mt-1 text-amber-800/80 dark:text-amber-300/80">PortPilot puts the free port where <span className="font-mono">{"{port}"}</span> is.</p>
          </div>
        )}
        {h?.system && <p className="text-xs text-muted">That is an operating-system process, so PortPilot won't kill it. Use a free port instead.</p>}
      </div>
    </Modal>
  );
}

/** "▶ Run a folder…" plus "Run with a command…". */
export function RunFolderButtons({ variant = "primary", size = "md" }: { variant?: "primary" | "default"; size?: "sm" | "md" }) {
  const qc = useQueryClient();
  return (
    <div className="flex flex-wrap items-center gap-2">
      <FolderPickerButton variant={variant} size={size} label="▶ Run a folder…" onPick={(p) => runFolder(p, qc)} />
      <Button size={size} variant="ghost" onClick={() => runDialog.set({ kind: "command", target: null, reason: "", command: "", port: "" })}>
        Run with a command…
      </Button>
    </div>
  );
}
