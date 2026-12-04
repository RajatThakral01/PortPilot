import { createServer, Server } from "node:net";
import { spawn, ChildProcess } from "node:child_process";

/** Returns a TCP port that is free right now on 127.0.0.1. */
export function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const s = createServer();
    s.once("error", reject);
    s.listen(0, "127.0.0.1", () => {
      const port = (s.address() as { port: number }).port;
      s.close(() => resolve(port));
    });
  });
}

/** Polls `url` until it answers with any HTTP status, or throws after `timeoutMs`. */
export async function waitForHttp(url: string, timeoutMs: number): Promise<void> {
  const end = Date.now() + timeoutMs;
  let last = "";
  while (Date.now() < end) {
    try {
      await fetch(url);
      return;
    } catch (e) {
      last = (e as Error).message;
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`timed out waiting for ${url}: ${last}`);
}

/** Fetches `url` and returns its body, or null if nothing answers. */
export async function bodyOf(url: string): Promise<string | null> {
  try {
    const r = await fetch(url);
    return await r.text();
  } catch {
    return null;
  }
}

/** Holds `port` open in this test process (a plain TCP listener). */
export function holdPort(port: number): Promise<Server> {
  return new Promise((resolve, reject) => {
    const s = createServer((c) => c.end());
    s.once("error", reject);
    s.listen(port, "127.0.0.1", () => resolve(s));
  });
}

/**
 * Starts a separate node process that listens on `port`, like a dev server
 * started outside PortPilot. Resolves once it is listening.
 */
export async function spawnListener(port: number): Promise<ChildProcess> {
  const code = `require("http").createServer((q,r)=>r.end("outside")).listen(${port},"127.0.0.1")`;
  const child = spawn(process.execPath, ["-e", code], { stdio: "ignore" });
  await waitForHttp(`http://127.0.0.1:${port}/`, 10_000);
  return child;
}

/** True if something accepts TCP connections on `port`. */
export async function isListening(port: number): Promise<boolean> {
  return (await bodyOf(`http://127.0.0.1:${port}/`)) !== null;
}
