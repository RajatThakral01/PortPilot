import { execFileSync } from "node:child_process";
import { rmSync } from "node:fs";

/** Stops the PortPilot server (and the services it started) and removes the temp folder. */
export default async function globalTeardown(): Promise<void> {
  const pid = Number(process.env.PORTPILOT_PID);
  const url = process.env.PORTPILOT_URL;
  if (url) {
    // Graceful shutdown stops every running service (LPM_STOP_ON_EXIT=true).
    await fetch(`${url}/api/v1/system/shutdown`, {
      method: "POST",
      headers: { "X-LPM-Token": process.env.PORTPILOT_TOKEN ?? "" },
    }).catch(() => undefined);
    await new Promise((r) => setTimeout(r, 3000));
  }
  if (pid) {
    try {
      if (process.platform === "win32") execFileSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });
      else process.kill(pid, "SIGKILL");
    } catch {
      // already stopped
    }
  }
  if (process.env.PORTPILOT_ROOT) rmSync(process.env.PORTPILOT_ROOT, { recursive: true, force: true, maxRetries: 5 });
}
