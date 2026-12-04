import { fireEvent, screen, waitFor } from "@testing-library/react";
import { folderOf, isOsListener, placeOf, widgetRows, WidgetPage } from "../../src/pages/WidgetPage";
import type { HostListener } from "../../src/api/types";
import { mockApi, renderApp } from "../helpers";

const l = (p: Partial<HostListener>): HostListener => ({
  port: 1, addresses: ["127.0.0.1"], pid: 1, process_name: "x", command: null, cwd: null, project_root: null,
  container: null, managed_by: null, registered_project_id: null, in_range: false, system: false, ...p,
});

const items = [
  l({ port: 5040, process_name: "svchost.exe", cwd: "C:\\WINDOWS\\system32" }),
  l({ port: 135, system: true, process_name: "svchost" }),
  l({ port: 11434, process_name: "ollama.exe", cwd: "C:\\Windows\\System32" }),
  l({ port: 3000, pid: 42, process_name: "node.exe", project_root: "C:\\code\\shop\\" }),
  l({ port: 3100, managed_by: { project_id: "p", project_name: "shop", service_id: "s", service_name: "api" } }),
];

describe("widget rows", () => {
  it("hides OS services, sorts by port", () => {
    expect(widgetRows(items).map((x) => x.port)).toEqual([3000, 3100, 11434]);
  });
  it("labels", () => {
    expect(isOsListener(items[0])).toBe(true);
    expect(isOsListener(items[4])).toBe(false);
    expect(placeOf(items[2])).toBe("");
    expect(placeOf(items[3])).toBe("shop");
    expect(placeOf(items[4])).toBe("shop › api");
    expect(folderOf(items[3])).toBe("C:\\code\\shop");
    expect(folderOf(items[2])).toBe("");
  });
});

describe("WidgetPage", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    delete (window as unknown as { __TAURI__?: unknown }).__TAURI__;
  });

  it("is only the port list: no filters or search", async () => {
    mockApi({ "GET /ports/listeners": { items, scanned_at: "", range: { start: 3100, end: 3999 } } });
    renderApp(<WidgetPage />);
    expect(await screen.findByText("node.exe")).toBeInTheDocument();
    expect(screen.queryByText("svchost.exe")).not.toBeInTheDocument();
    expect(screen.getByText("3 ports")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
    for (const f of ["Apps", "Dev", "PortPilot", "All"]) expect(screen.queryByRole("button", { name: f })).toBeNull();
  });

  it("pins Open and Kill on every row", async () => {
    mockApi({ "GET /ports/listeners": { items, scanned_at: "", range: { start: 3100, end: 3999 } } });
    renderApp(<WidgetPage />);
    await screen.findByText("node.exe");
    const cells = screen.getAllByTestId("widget-actions");
    expect(cells).toHaveLength(3);
    for (const c of cells) expect(c.className).toContain("sticky right-0");
    expect(screen.getByRole("button", { name: "Open port 3000" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Kill process on port 3000" })).toBeInTheDocument();
  });

  it("Open opens the port in the desktop app's browser", async () => {
    mockApi({ "GET /ports/listeners": { items, scanned_at: "", range: { start: 3100, end: 3999 } } });
    const invoke = vi.fn().mockResolvedValue(undefined);
    (window as unknown as { __TAURI__: unknown }).__TAURI__ = { core: { invoke } };
    renderApp(<WidgetPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Open port 3000" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("open_url", { url: "http://localhost:3000" }));
  });

  it("kills after confirming", async () => {
    const calls = mockApi({
      "GET /ports/listeners": { items, scanned_at: "", range: { start: 3100, end: 3999 } },
      "POST /ports/3000/kill": { port: 3000, method: "process", pid: 42, process_name: "node.exe", killed_pids: [42], freed: true },
    });
    renderApp(<WidgetPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Kill process on port 3000" }));
    expect(calls.some((c) => c.method === "POST")).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Kill" }));
    await waitFor(() => expect(calls.some((c) => c.method === "POST" && c.path === "/ports/3000/kill")).toBe(true));
    expect(await screen.findByRole("status")).toHaveTextContent(":3000 killed node.exe — port is free");
  });

  it("Open PortPilot calls the desktop app when present", async () => {
    mockApi({ "GET /ports/listeners": { items: [], scanned_at: "", range: { start: 1, end: 2 } } });
    const invoke = vi.fn().mockResolvedValue(undefined);
    (window as unknown as { __TAURI__: unknown }).__TAURI__ = { core: { invoke } };
    renderApp(<WidgetPage />);
    fireEvent.click(await screen.findByRole("button", { name: /Open PortPilot/ }));
    expect(invoke).toHaveBeenCalledWith("open_main");
    expect(await screen.findByText("Nothing listening here.")).toBeInTheDocument();
  });
});
