import { useEffect, useRef, useState, type ReactNode } from "react";

/** Height of the app header (kept in `--app-header-h` by the Layout). */
const headerHeight = () => {
  const v = getComputedStyle(document.documentElement).getPropertyValue("--app-header-h");
  return Number.parseFloat(v) || 0;
};

/**
 * Title bar of a home-page section (Projects, Ports, Scan). It sticks under the
 * app header while its section scrolls past, and casts a shadow once content
 * is scrolling underneath it.
 */
export function SectionHeader({ children, className = "" }: { children: ReactNode; className?: string }) {
  const sentinel = useRef<HTMLDivElement>(null);
  const [stuck, setStuck] = useState(false);
  useEffect(() => {
    const el = sentinel.current;
    if (!el) return;
    // The sentinel sits right above the bar: once it scrolls above the app
    // header the bar is stuck.
    const update = () => setStuck(el.getBoundingClientRect().top < headerHeight());
    update();
    window.addEventListener("scroll", update, { passive: true });
    window.addEventListener("resize", update);
    return () => {
      window.removeEventListener("scroll", update);
      window.removeEventListener("resize", update);
    };
  }, []);
  return (
    <>
      <div ref={sentinel} aria-hidden className="h-0" />
      <div
        data-stuck={stuck}
        className={`sticky top-[var(--app-header-h,0px)] z-30 -mx-4 -my-2 bg-bg px-4 py-2 transition-shadow duration-200 ${
          stuck ? "border-b border-line shadow-[0_6px_12px_-6px_rgba(0,0,0,0.35)]" : "border-b border-transparent"
        } ${className}`}
      >
        {children}
      </div>
    </>
  );
}
