import { addableRoots, filterListeners, isDevListener, filterCounts, emptyFilterText } from "../../src/pages/ListenersView";
import type { HostListener } from "../../src/api/types";

const l = (p: Partial<HostListener>): HostListener => ({
  port: 1, addresses: ["127.0.0.1"], pid: 1, process_name: "x", command: null, cwd: null, project_root: null,
  container: null, managed_by: null, registered_project_id: null, in_range: false, system: false, ...p,
});

describe("listener filtering", () => {
  const items = [
    l({ port: 135, system: true, process_name: "svchost" }),
    l({ port: 3000, project_root: "C:/code/shop", process_name: "node" }),
    l({ port: 3100, in_range: true, managed_by: { project_id: "p", project_name: "shop", service_id: "s", service_name: "api" } }),
    l({ port: 8000, project_root: "C:/code/shop", registered_project_id: "p" }),
    l({ port: 9000, project_root: "C:/code/blog" }),
  ];
  it("dev filter hides system listeners", () => {
    expect(isDevListener(items[0])).toBe(false);
    expect(filterListeners(items, "dev", "").map((x) => x.port)).toEqual([3000, 3100, 8000, 9000]);
  });
  it("lpm filter and search", () => {
    expect(filterListeners(items, "lpm", "").map((x) => x.port)).toEqual([3100]);
    expect(filterListeners(items, "all", "svc").map((x) => x.port)).toEqual([135]);
    expect(filterListeners(items, "all", "blog").map((x) => x.port)).toEqual([9000]);
  });
  it("addable roots are unique and unregistered", () => {
    expect(addableRoots(items)).toEqual(["C:/code/shop", "C:/code/blog"]);
  });
});

describe("filter counts and empty explanations", () => {
  const base = { addresses: ["0.0.0.0"], command: null, cwd: null, container: null, registered_project_id: null, in_range: false, system: false, managed_by: null, project_root: null, pid: 1, process_name: "x" };
  const items = [
    { ...base, port: 135, system: true },
    { ...base, port: 5173, project_root: "/code/shop" },
    { ...base, port: 3101, in_range: true, managed_by: { project_id: "p", project_name: "shop", service_id: "s", service_name: "api" } },
  ];
  it("counts every filter", () => {
    expect(filterCounts(items)).toEqual({ all: 3, dev: 2, lpm: 1 });
  });
  it("explains why a filter is empty", () => {
    expect(emptyFilterText("dev", 23, { start: 3100, end: 3999 })).toContain("No dev servers are running right now");
    expect(emptyFilterText("dev", 23, { start: 3100, end: 3999 })).toContain("23 other ports are listening");
    expect(emptyFilterText("lpm", 0)).toContain("isn't running any services");
  });
});
