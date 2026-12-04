import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { freePort, waitForHttp } from "./tests/helpers/net";

const REPO = resolve(__dirname, "..");

/** Path of the `lpm` binary under test: $LPM_BIN, else the release or debug build. */
function serverBinary(): string {
  const exe = process.platform === "win32" ? "lpm.exe" : "lpm";
  const candidates = [process.env.LPM_BIN, join(REPO, "target", "release", exe), join(REPO, "target", "debug", exe)];
  const found = candidates.find((c): c is string => !!c && existsSync(c));
  if (!found) throw new Error("lpm binary not found: build it with `cargo build -p lpm-server` or set LPM_BIN");
  return found;
}

/**
 * Starts PortPilot on a free port with a fresh data folder and copies the
 * fixture projects into a temporary workspace.
 */
export default async function globalSetup(): Promise<void> {
  // Canonical path: Windows runners have 8.3 temp names (RUNNER~1) and macOS a
  // /var -> /private/var link; PortPilot shows canonical paths.
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), "portpilot-e2e-")));
  const work = join(root, "work");
  cpSync(join(__dirname, "fixtures"), work, { recursive: true });
  const port = await freePort();
  const token = "e2e-token-0123456789abcdef0123456789abcdef";
  const webDir = join(REPO, "web", "dist");
  if (!existsSync(join(webDir, "index.html"))) throw new Error("web/dist missing: run `npm run build` in web/");

  const child = spawn(serverBinary(), ["serve"], {
    cwd: REPO,
    env: {
      ...process.env,
      LPM_PORT: String(port),
      LPM_DATA_DIR: join(root, "data"),
      LPM_WEB_DIR: webDir,
      LPM_API_TOKEN: token,
      LPM_PORT_RANGE_START: "4100",
      LPM_PORT_RANGE_END: "4199",
      LPM_STOP_ON_EXIT: "true",
      LPM_STARTUP_TIMEOUT_SECS: "20",
      LPM_LOG_LEVEL: "info",
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const log: string[] = [];
  child.stdout?.on("data", (d) => log.push(String(d)));
  child.stderr?.on("data", (d) => log.push(String(d)));

  const url = `http://127.0.0.1:${port}`;
  try {
    await waitForHttp(`${url}/healthz`, 30_000);
  } catch (e) {
    child.kill();
    throw new Error(`PortPilot did not start: ${(e as Error).message}\n${log.join("")}`);
  }
  process.env.PORTPILOT_URL = url;
  process.env.PORTPILOT_TOKEN = token;
  process.env.PORTPILOT_WORK = work;
  process.env.PORTPILOT_ROOT = root;
  writeFileSync(join(root, "server.pid"), String(child.pid));
  process.env.PORTPILOT_PID = String(child.pid);
}
