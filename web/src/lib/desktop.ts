/**
 * Bridge to the PortPilot desktop app (Tauri). In a normal browser every function
 * falls back to plain web behaviour.
 */

interface TauriGlobal {
  core: { invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> };
}

function tauri(): TauriGlobal | null {
  return (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__ ?? null;
}

/** Running inside the desktop app. */
export function isDesktop(): boolean {
  return tauri() !== null;
}

/** Opens the full PortPilot window (desktop) or the dashboard in a new tab (browser). */
export function openFullWindow(): void {
  const t = tauri();
  if (t) void t.core.invoke("open_main");
  else window.open("/", "_blank", "noopener");
}

/** Opens a URL in the system browser (desktop) or a new tab (browser). */
export function openExternal(url: string): void {
  const t = tauri();
  if (t) void t.core.invoke("open_url", { url });
  else window.open(url, "_blank", "noopener");
}

/**
 * Native folder dialog of the desktop app: the real absolute path, or null if
 * cancelled. Returns undefined outside the desktop app.
 */
export async function pickFolderNative(): Promise<string | null | undefined> {
  const t = tauri();
  if (!t) return undefined;
  const p = await t.core.invoke("pick_folder");
  return typeof p === "string" && p ? p : null;
}
