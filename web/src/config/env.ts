/**
 * The only module that reads `import.meta.env` (AGENTS.md convention).
 */

/** Base URL of the PortPilot server ("" = same origin, the production case). */
export const API_BASE: string = (import.meta.env.VITE_LPM_API_URL as string | undefined)?.replace(/\/$/, "") ?? "";

/** Token used by the Vite dev server (the meta tag is only injected by lpm). */
export const DEV_TOKEN: string = (import.meta.env.VITE_LPM_DEV_TOKEN as string | undefined) ?? "";
