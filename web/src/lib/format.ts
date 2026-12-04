/** Formats bytes as KB/MB/GB. */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}

/** "3m ago" style relative time. */
export function timeAgo(iso: string | null | undefined, now: number = Date.now()): string {
  if (!iso) return "—";
  const s = Math.max(0, Math.round((now - new Date(iso).getTime()) / 1000));
  if (s < 60) return `${s}s ago`;
  if (s < 3600) return `${Math.floor(s / 60)}m ago`;
  if (s < 86400) return `${Math.floor(s / 3600)}h ago`;
  return `${Math.floor(s / 86400)}d ago`;
}

/** Duration between two instants, e.g. "2h 5m". */
export function duration(from: string, to: string | null, now: number = Date.now()): string {
  const s = Math.max(0, Math.round(((to ? new Date(to).getTime() : now) - new Date(from).getTime()) / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}

/** Human command line (quotes args with spaces). */
export function commandLine(c: { program: string; args: string[] }): string {
  return [c.program, ...c.args].map((a) => (a.includes(" ") ? `"${a}"` : a)).join(" ");
}

/** Human label for frameworks. */
export const frameworkLabel: Record<string, string> = {
  vite: "Vite", nextjs: "Next.js", cra: "Create React App", angular: "Angular", express: "Node server", nestjs: "NestJS",
  node_generic: "Node", django: "Django", fastapi: "FastAPI", flask: "Flask", rust: "Rust", go: "Go",
  spring_boot: "Spring Boot", rails: "Rails", laravel: "Laravel", custom: "Custom",
};
