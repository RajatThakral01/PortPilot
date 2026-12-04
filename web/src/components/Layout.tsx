import { useEffect, useRef, type ReactNode } from "react";
import { Link, NavLink } from "react-router-dom";
import { SECTIONS } from "../pages/HomePage";
import { useConnState } from "../api/events";
import { useRunner } from "../lib/runner";
import { APP_NAME, Logo } from "./Logo";
import { RunDialogs } from "./RunDialogs";
import { SettingsMenu } from "./SettingsMenu";
import { RunnerPanel } from "./RunnerPanel";
import { StopAllButton } from "./StopAllDialog";
import { Toasts } from "./Toasts";

/** Jump links to the sections of the one page. */
const jumps = SECTIONS.map((s) => ({ to: `/#${s.id}`, label: s.label }));

/** App shell: header, connection banner, content, toasts. */
export function Layout({ children }: { children: ReactNode }) {
  const conn = useConnState();
  const runner = useRunner();
  const header = useRef<HTMLElement>(null);
  // Section headers stick right under this bar: publish its height.
  useEffect(() => {
    const el = header.current;
    if (!el) return;
    const set = () => document.documentElement.style.setProperty("--app-header-h", `${el.offsetHeight}px`);
    set();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(set);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return (
    <div className="min-h-screen bg-bg text-fg">
      <header ref={header} className="sticky top-0 z-40 border-b border-line bg-surface/90 backdrop-blur">
        <div className="mx-auto flex max-w-7xl items-center gap-6 px-4 py-2.5">
          <NavLink to="/" className="flex items-center gap-2 font-semibold">
            <Logo size={28} className="shrink-0" />
            <span className="hidden sm:inline">{APP_NAME}</span>
          </NavLink>
          <nav className="flex gap-1" aria-label="Sections">
            {jumps.map((n) => (
              <Link key={n.to} to={n.to} className="rounded-md px-2.5 py-1.5 text-sm text-muted hover:bg-hover hover:text-fg">
                {n.label}
              </Link>
            ))}
          </nav>
          <span className="flex-1" />
          <StopAllButton />
          <SettingsMenu />
          <span className="flex items-center gap-1.5 text-xs text-muted" title="Live event stream">
            <span
              className={`h-2 w-2 rounded-full ${conn === "open" ? "bg-emerald-500" : conn === "connecting" ? "bg-amber-400 animate-pulse" : "bg-red-500"}`}
            />
            {conn === "open" ? "live" : conn}
          </span>
        </div>
      </header>
      {conn === "closed" && (
        <div className="bg-red-600 px-4 py-1.5 text-center text-sm text-white" role="alert">
          Disconnected from PortPilot — reconnecting…
        </div>
      )}
      <main className={`mx-auto max-w-7xl px-4 py-6 ${runner.open ? "pb-[44vh]" : "pb-16"}`}>{children}</main>
      <RunnerPanel />
      <RunDialogs />
      <Toasts />
    </div>
  );
}
