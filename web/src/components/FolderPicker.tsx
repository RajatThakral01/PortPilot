import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { actions } from "../api/queries";
import { isDesktop, pickFolderNative } from "../lib/desktop";
import { toast } from "./Toasts";
import { Button, Modal, inputCls } from "./ui";

/** The bits of a File System Access directory handle we use. */
export interface DirHandle {
  name: string;
  keys(): AsyncIterable<string>;
}

type PickerWindow = Window & { showDirectoryPicker?: (o?: { id?: string; mode?: "read" }) => Promise<DirHandle> };

/** True when the browser has its own folder dialog (Chrome, Edge, Opera…). */
export function hasNativePicker(w: Window = window): boolean {
  return typeof (w as PickerWindow).showDirectoryPicker === "function";
}

/** First `max` child names of a picked folder (used to find it on disk). */
export async function childNames(dir: DirHandle, max = 60): Promise<string[]> {
  const out: string[] = [];
  for await (const name of dir.keys()) {
    out.push(name);
    if (out.length >= max) break;
  }
  return out;
}

/**
 * Opens the browser's folder dialog, then asks PortPilot where that folder is on
 * disk (browsers never reveal full paths). Returns the matches, or `null` if
 * the user cancelled.
 */
export async function pickWithBrowserDialog(w: Window = window): Promise<{ name: string; matches: string[] } | null> {
  const fn = (w as PickerWindow).showDirectoryPicker;
  if (!fn) throw new Error("no folder dialog");
  let dir: DirHandle;
  try {
    dir = await fn.call(w, { id: "lpm-folder", mode: "read" });
  } catch (e) {
    if ((e as DOMException).name === "AbortError") return null;
    throw e;
  }
  const r = await actions.resolveFolder(dir.name, await childNames(dir));
  return { name: dir.name, matches: r.matches };
}

/** "Browse this computer": folder browser served by PortPilot. */
export function FolderBrowser({ open, note, onClose, onPick, onSystemDialog }: {
  open: boolean;
  note?: string;
  onClose: () => void;
  onPick: (path: string) => void;
  onSystemDialog?: () => void;
}) {
  const [path, setPath] = useState<string | undefined>();
  const [typed, setTyped] = useState("");
  const q = useQuery({ queryKey: ["folders", path ?? ""], queryFn: () => actions.browseFolders(path), enabled: open, retry: false });
  const go = (p?: string) => {
    setPath(p);
    setTyped(p ?? "");
  };
  const data = q.data;
  return (
    <Modal
      open={open}
      wide
      title="Choose a folder"
      onClose={onClose}
      footer={
        <>
          {onSystemDialog && (
            <Button variant="ghost" className="mr-auto" onClick={onSystemDialog}>
              Use my system's folder dialog
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!data?.path} onClick={() => data?.path && onPick(data.path)}>
            Select this folder
          </Button>
        </>
      }
    >
      {note && <p className="mb-3 rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-900 dark:bg-amber-950 dark:text-amber-200">{note}</p>}
      <form
        className="mb-3 flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          go(typed.trim() || undefined);
        }}
      >
        <Button type="button" size="sm" disabled={!data?.parent} onClick={() => go(data?.parent ?? undefined)} aria-label="Up one folder">
          ↑ Up
        </Button>
        <input className={`${inputCls} flex-1 font-mono text-xs`} value={typed} onChange={(e) => setTyped(e.target.value)} placeholder="Type or paste a path, or pick below" aria-label="Folder path" />
        <Button type="submit" size="sm">Go</Button>
      </form>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-[11rem_minmax(0,1fr)]">
        <nav className="flex flex-col gap-0.5 text-sm" aria-label="Places">
          {(data?.places ?? []).map((p) => (
            <button key={p.path} onClick={() => go(p.path)} className={`truncate rounded px-2 py-1 text-left hover:bg-hover ${path === p.path ? "bg-hover font-medium" : ""}`} title={p.path}>
              {p.label}
            </button>
          ))}
          {data?.restricted && <p className="px-2 pt-2 text-xs text-muted">You can browse inside the workspace folders only.</p>}
        </nav>
        <div className="min-h-[16rem] rounded-md border border-line">
          {q.isLoading ? (
            <p className="p-3 text-sm text-muted">Loading…</p>
          ) : q.error ? (
            <p className="p-3 text-sm text-red-600 dark:text-red-400">{(q.error as Error).message}</p>
          ) : !data?.path ? (
            <p className="p-3 text-sm text-muted">Pick a place on the left to start.</p>
          ) : data.entries.length === 0 ? (
            <p className="p-3 text-sm text-muted">No sub-folders here. Press <strong>Select this folder</strong> to use it.</p>
          ) : (
            <ul className="max-h-80 divide-y divide-line overflow-y-auto text-sm">
              {data.entries.map((e) => (
                <li key={e.path}>
                  <button className="flex w-full items-center gap-2 px-3 py-1.5 text-left hover:bg-hover" onClick={() => go(e.path)}>
                    <span aria-hidden>📁</span>
                    <span className="flex-1 truncate">{e.name}</span>
                    {e.is_project && <span className="rounded bg-emerald-100 px-1.5 text-xs text-emerald-800 dark:bg-emerald-900 dark:text-emerald-200">project</span>}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </Modal>
  );
}

/**
 * "Choose folder…" button. Uses the browser's own folder dialog (like Drive or
 * OneDrive uploads) and lets PortPilot find that folder on disk. Falls back to
 * PortPilot's folder browser when the browser has no dialog or the folder can't be
 * found automatically.
 */
export function FolderPickerButton({ onPick, label = "Choose folder…", variant = "default", size = "md", disabled }: {
  onPick: (path: string) => void;
  label?: string;
  variant?: "default" | "primary" | "danger" | "ghost";
  size?: "sm" | "md";
  disabled?: boolean;
}) {
  const [browse, setBrowse] = useState<{ open: boolean; note?: string }>({ open: false });
  const [choices, setChoices] = useState<string[] | null>(null);
  const [choice, setChoice] = useState("");
  const [busy, setBusy] = useState(false);

  const done = (p: string) => {
    setBrowse({ open: false });
    setChoices(null);
    onPick(p);
  };

  const pick = async () => {
    if (isDesktop()) {
      // Desktop app: the system dialog gives the real path directly.
      try {
        const p = await pickFolderNative();
        if (p) done(p);
      } catch (e) {
        toast.error((e as Error).message);
        setBrowse({ open: true });
      }
      return;
    }
    if (!hasNativePicker()) {
      setBrowse({ open: true });
      return;
    }
    setBusy(true);
    try {
      const r = await pickWithBrowserDialog();
      if (!r) return;
      if (r.matches.length === 1) done(r.matches[0]);
      else if (r.matches.length > 1) {
        setChoice(r.matches[0]);
        setChoices(r.matches);
      } else setBrowse({ open: true, note: `PortPilot couldn't find “${r.name}” on this computer automatically. Find it below, or type its path.` });
    } catch (e) {
      const msg = (e as Error).message;
      if (msg === "no folder dialog" || (e as DOMException).name === "SecurityError") setBrowse({ open: true });
      else toast.error(msg);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Button type="button" variant={variant} size={size} disabled={disabled || busy} onClick={pick}>
        {busy ? "Locating folder…" : label}
      </Button>
      <FolderBrowser
        open={browse.open}
        note={browse.note}
        onClose={() => setBrowse({ open: false })}
        onPick={done}
        onSystemDialog={
          hasNativePicker()
            ? () => {
                setBrowse({ open: false });
                pick();
              }
            : undefined
        }
      />
      <Modal
        open={!!choices}
        title="Which folder did you pick?"
        onClose={() => setChoices(null)}
        footer={
          <>
            <Button onClick={() => setChoices(null)}>Cancel</Button>
            <Button variant="primary" onClick={() => done(choice)}>Use this folder</Button>
          </>
        }
      >
        <p className="mb-2 text-sm text-muted">Several folders on this computer match. Choose one:</p>
        <div className="flex flex-col gap-1">
          {(choices ?? []).map((m) => (
            <label key={m} className="flex items-center gap-2 rounded px-2 py-1 font-mono text-xs hover:bg-hover">
              <input type="radio" name="folder-choice" checked={choice === m} onChange={() => setChoice(m)} />
              {m}
            </label>
          ))}
        </div>
      </Modal>
    </>
  );
}
