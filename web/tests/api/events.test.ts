import { QueryClient } from "@tanstack/react-query";
import { EventsClient } from "../../src/api/events";
import { setToken } from "../../src/api/client";

class FakeSocket {
  sent: string[] = [];
  readyState = 1;
  onopen: (() => void) | null = null;
  onmessage: ((m: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  send(s: string) {
    this.sent.push(s);
  }
  close() {
    this.onclose?.();
  }
}

describe("EventsClient", () => {
  it("authenticates, subscribes logs and fans out events", () => {
    setToken("tok");
    const qc = new QueryClient();
    const inval = vi.spyOn(qc, "invalidateQueries");
    let sock: FakeSocket | null = null;
    const c = new EventsClient(qc, () => {
      sock = new FakeSocket();
      return sock as unknown as WebSocket;
    });
    c.start();
    sock!.onopen!();
    expect(JSON.parse(sock!.sent[0])).toEqual({ type: "auth", token: "tok" });

    const got: string[] = [];
    const off = c.onLogs("s1", (lines) => got.push(...lines.map((l) => l.text)));
    c.handle({ type: "hello", ts: "", data: {} });
    expect(c.getState()).toBe("open");
    expect(sock!.sent.some((s) => s.includes("subscribe_logs") && s.includes("s1"))).toBe(true);

    c.handle({ type: "service.log", ts: "", data: { service_id: "s1", lines: [{ seq: 1, ts: "", stream: "stdout", text: "hi" }] } });
    expect(got).toEqual(["hi"]);
    c.handle({ type: "service.metrics", ts: "", data: { service_id: "s1", cpu_percent: 5, memory_bytes: 10 } });
    expect(c.metricsFor("s1")).toEqual({ cpu_percent: 5, memory_bytes: 10 });
    inval.mockClear();
    c.handle({ type: "service.state_changed", ts: "", data: { project_id: "p1", to: "running" } });
    expect(inval).toHaveBeenCalledWith({ queryKey: ["project", "p1"] });

    off();
    expect(sock!.sent.some((s) => s.includes("unsubscribe_logs"))).toBe(true);
    c.stop();
    expect(c.getState()).toBe("closed");
  });
});
