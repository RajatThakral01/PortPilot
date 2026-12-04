import { useId } from "react";

/** Product name shown in the UI (the CLI, env vars and data folder keep `lpm`). */
export const APP_NAME = "PortPilot";

/**
 * PortPilot mark: a port (dial ring) with a pilot's navigation arrow.
 * Same drawing as apps/desktop/app-icon.svg.
 */
export function Logo({ size = 28, className = "" }: { size?: number; className?: string }) {
  const id = `pp-bg-${useId().replace(/:/g, "")}`;
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" className={className} role="img" aria-label={`${APP_NAME} logo`}>
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#10b981" />
          <stop offset="1" stopColor="#0f766e" />
        </linearGradient>
      </defs>
      <rect width="64" height="64" rx="14" fill={`url(#${id})`} />
      <circle cx="32" cy="32" r="18" fill="none" stroke="#fff" strokeWidth="4" />
      <path d="M32 6.5v4M32 53.5v4M6.5 32h4M53.5 32h4" stroke="#fff" strokeWidth="4" strokeLinecap="round" />
      <path d="M43 21 L35.5 44 L31.5 32.5 L20 28.5 Z" fill="#fff" stroke="#fff" strokeWidth="1.5" strokeLinejoin="round" />
    </svg>
  );
}
