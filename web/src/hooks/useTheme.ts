import { useEffect } from "react";

/** Applies the theme setting to <html> (class `dark`). */
export function useTheme(theme: "system" | "light" | "dark" | undefined): void {
  useEffect(() => {
    const root = document.documentElement;
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = theme === "dark" || ((theme ?? "system") === "system" && !!mq?.matches);
      root.classList.toggle("dark", dark);
    };
    apply();
    mq?.addEventListener?.("change", apply);
    return () => mq?.removeEventListener?.("change", apply);
  }, [theme]);
}
