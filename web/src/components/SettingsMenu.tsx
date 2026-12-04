import { useEffect, useRef, useState } from "react";
import { useSettings } from "../api/queries";
import type { Settings } from "../api/types";
import { toast } from "./Toasts";

/** One configured value, with the terminal command that changes it. */
export interface SettingRow {
  key: string;
  label: string;
  value: string;
}

/** The values `lpm config` shows, in the same order and format. */
export function settingRows(s: Settings): SettingRow[] {
  const hc = s.default_health_check;
  return [
    { key: "port-range", label: "Ports for services", value: `${s.port_range.start}-${s.port_range.end}` },
    { key: "scan-depth", label: "Scan depth", value: String(s.scan_depth) },
    { key: "stop-on-exit", label: "Stop services when PortPilot stops", value: s.stop_on_exit ? "on" : "off" },
    { key: "max-running", label: "Max running services", value: String(s.max_running_services) },
    { key: "startup-timeout", label: "Startup timeout (s)", value: String(hc?.startup_timeout_secs ?? "?") },
    { key: "health-interval", label: "Health check every (s)", value: String(hc?.interval_secs ?? "?") },
    { key: "log-lines", label: "Log lines kept", value: String(s.log_buffer_lines) },
    { key: "theme", label: "Theme", value: s.theme },
  ];
}

/** `lpm config set <key> <value>`. */
export const setCommand = (r: Pick<SettingRow, "key" | "value">) => `lpm config set ${r.key} ${r.value}`;

/** Copies `text` to the clipboard and confirms with a toast (shows it if copying fails). */
function copy(text: string) {
  navigator.clipboard?.writeText(text).then(
    () => toast.success(`Copied: ${text}`),
    () => toast.info(text),
  );
}

/** Gear in the header corner: read-only view of the settings and how to change them. */
export function SettingsMenu() {
  const [open, setOpen] = useState(false);
  const { data } = useSettings();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", away);
    window.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div className="relative" ref={box}>
      <button
        className="grid h-8 w-8 place-items-center rounded-md text-lg text-muted hover:bg-hover hover:text-fg"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-label="Settings"
        title="Settings"
      >
        ⚙
      </button>
      {open && (
        <div role="dialog" aria-label="Settings" className="absolute right-0 top-10 z-40 max-h-[calc(100vh-4rem)] w-[min(26rem,calc(100vw-2rem))] overflow-y-auto rounded-lg border border-line bg-surface p-4 text-sm shadow-2xl">
          <div className="mb-2 flex items-baseline gap-2">
            <h2 className="font-semibold">Settings</h2>
            <span className="text-xs text-muted">change them in a terminal</span>
          </div>
          {!data ? (
            <p className="text-muted">Loading…</p>
          ) : (
            <table className="w-full text-xs">
              <tbody className="divide-y divide-line">
                {settingRows(data).map((r) => (
                  <tr key={r.key}>
                    <td className="py-1.5 pr-2 text-muted">{r.label}</td>
                    <td className="py-1.5 pr-2 font-mono font-medium">{r.value}</td>
                    <td className="py-1.5 text-right">
                      <button className="rounded px-1.5 py-0.5 font-mono text-[11px] text-muted hover:bg-hover hover:text-fg" onClick={() => copy(setCommand(r))} title={`Copy: ${setCommand(r)}`}>
                        {r.key}
                      </button>
                    </td>
                  </tr>
                ))}
                <tr>
                  <td className="py-1.5 pr-2 text-muted">Runtime</td>
                  <td className="py-1.5 font-mono font-medium" colSpan={2}>{data.runtime}</td>
                </tr>
              </tbody>
            </table>
          )}
          <div className="mt-3 rounded-md bg-hover px-3 py-2 font-mono text-xs">
            <p>lpm config</p>
            <p>lpm config set &lt;setting&gt; &lt;value&gt;</p>
          </div>
          <p className="mt-2 text-xs text-muted">
            Click a setting name to copy its command. All settings are in the README, under “Settings”. Workspace folders are in the Scan section.
          </p>
        </div>
      )}
    </div>
  );
}
