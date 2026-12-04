import { fireEvent, screen, waitFor } from "@testing-library/react";
import { StopAllButton, stopAllMessage, stopAllPlan } from "../../src/components/StopAllDialog";
import type { Project } from "../../src/api/types";
import { mockApi, proj, renderApp, svc } from "../helpers";

const projects = [
  proj("p1", "shop", [svc("a", "api", "running", { protected: true, port: 3101 }), svc("w", "web", "running", { port: 3102 }), svc("x", "worker", "stopped")]),
  proj("p2", "blog", [svc("b", "site", "starting", { port: 3200 })]),
];

describe("stopAllPlan", () => {
  it("separates protected services and ignores stopped ones", () => {
    const plan = stopAllPlan(projects as unknown as Project[]);
    expect(plan.stop.map((i) => i.label)).toEqual(["shop/web", "blog/site"]);
    expect(plan.protectedRunning.map((i) => i.label)).toEqual(["shop/api"]);
  });
  it("summarises the result", () => {
    expect(stopAllMessage({ stopped: 2, skipped_protected: ["shop/api"], still_running: [] })).toBe("Stopped 2 services · kept 1 protected running");
    expect(stopAllMessage({ stopped: 1, skipped_protected: [], still_running: ["blog/site"] })).toBe("Stopped 1 service · still running: blog/site");
  });
});

describe("StopAllButton", () => {
  afterEach(() => vi.restoreAllMocks());

  it("asks for STOP, lists what stops and keeps protected services unless ticked", async () => {
    const calls = mockApi({
      "GET /projects": { items: projects },
      "POST /system/emergency-stop": { stopped: 3, skipped_protected: [], still_running: [] },
    });
    renderApp(<StopAllButton />);
    fireEvent.click(await screen.findByRole("button", { name: "⏻ Stop all" }));
    const dialog = await screen.findByRole("dialog", { name: "Stop all running services?" });
    expect(dialog).toHaveTextContent("shop/web");
    expect(dialog).toHaveTextContent("Protected — keep running (1)");
    const go = screen.getByRole("button", { name: "Stop 2 services" });
    expect(go).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Type STOP to confirm"), { target: { value: "stop" } });
    expect(go).toBeDisabled();
    fireEvent.click(screen.getByLabelText(/Also stop shop\/api/));
    fireEvent.change(screen.getByLabelText("Type STOP to confirm"), { target: { value: "STOP" } });
    const go3 = screen.getByRole("button", { name: "Stop 3 services" });
    expect(go3).toBeEnabled();
    fireEvent.click(go3);
    await waitFor(() => expect(calls.some((c) => c.method === "POST")).toBe(true));
    expect(calls.find((c) => c.method === "POST")).toEqual({
      method: "POST",
      path: "/system/emergency-stop",
      body: { confirm: "STOP", include_protected: ["a"] },
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});
