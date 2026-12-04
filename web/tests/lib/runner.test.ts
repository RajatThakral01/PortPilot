import { runner, runnerTabs, takeOverPrompt } from "../../src/lib/runner";
import { portOptionLabel } from "../../src/components/PortInput";
import type { Project } from "../../src/api/types";
import { proj, svc } from "../helpers";

describe("runner tabs", () => {
  const projects = [proj("p", "shop", [svc("a", "api", "running"), svc("w", "web", "stopped"), svc("c", "cron", "crashed")])] as unknown as Project[];

  it("shows running services plus pinned ones that stopped", () => {
    expect(runnerTabs(projects, []).map((t) => t.service.name)).toEqual(["api"]);
    expect(runnerTabs(projects, ["c"]).map((t) => [t.service.name, t.active])).toEqual([
      ["api", true],
      ["cron", false],
    ]);
  });

  it("pins, selects and unpins", () => {
    runner.pin(["a", "c"]);
    runner.pin(["a"]);
    expect(runner.get().pinned.filter((p) => p === "a")).toHaveLength(1);
    runner.open("c");
    expect(runner.get()).toMatchObject({ open: true, selected: "c" });
    runner.unpin("c");
    expect(runner.get().selected).toBeNull();
    runner.close();
    expect(runner.get().open).toBe(false);
  });

  it("explains a take-over before stopping an outside process", () => {
    expect(takeOverPrompt({ port: 5173, pid: 9, process_name: "node.exe", project_root: "C:\\code\\shop" })).toContain(
      "C:\\code\\shop is already running outside PortPilot as node.exe (pid 9) on port 5173.",
    );
  });
});

describe("labels", () => {
  it("labels port dropdown options", () => {
    const base = { container: null, cwd: null, managed_by: null };
    expect(portOptionLabel({ ...base, process_name: "node.exe", project_root: "C:\\code\\shop" })).toBe("node.exe · shop");
    expect(portOptionLabel({ ...base, process_name: "svchost.exe", project_root: null })).toBe("svchost.exe");
    expect(
      portOptionLabel({ ...base, process_name: "node", project_root: "/x", managed_by: { project_id: "p", project_name: "shop", service_id: "s", service_name: "api" } }),
    ).toBe("PortPilot shop/api");
  });
});
