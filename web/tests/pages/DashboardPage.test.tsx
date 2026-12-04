import { render, screen } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import { ProjectsSection } from "../../src/pages/DashboardPage";
import { EventsClient, setEventsClient } from "../../src/api/events";

const project = {
  id: "p1",
  name: "shop",
  root_path: "/ws/shop",
  workspace_root_id: null,
  tags: ["client"],
  auto_detected: true,
  missing: false,
  status: "partial",
  created_at: "",
  updated_at: "",
  last_scanned_at: null,
  services: [
    { id: "s1", name: "api", kind: "backend", framework: "fastapi", state: "running", port: 3101, url: "http://localhost:3101", missing: false },
    { id: "s2", name: "web", kind: "frontend", framework: "vite", state: "stopped", port: 3102, url: "http://localhost:3102", missing: false },
  ],
};

describe("ProjectsSection", () => {
  afterEach(() => vi.restoreAllMocks());

  it("renders project cards from the API", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation(async () => new Response(JSON.stringify({ items: [project] }), { status: 200 }));
    const qc = new QueryClient();
    setEventsClient(new EventsClient(qc, () => ({}) as WebSocket));
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <ProjectsSection />
        </MemoryRouter>
      </QueryClientProvider>,
    );
    expect(await screen.findByText("shop")).toBeInTheDocument();
    expect(screen.getByText("1/2 services running", { exact: false })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: ":3101 ↗" })).toHaveAttribute("href", "http://localhost:3101");
    expect(screen.getByLabelText("Start web")).toBeInTheDocument();
    expect(screen.getByLabelText("Stop api")).toBeInTheDocument();
  });
});

describe("empty dashboard", () => {
  afterEach(() => vi.restoreAllMocks());

  it("guides the first steps and offers to run dev servers found on the machine", async () => {
    const { mockApi, renderApp } = await import("../helpers");
    mockApi({
      "GET /projects": { items: [] },
      "GET /ports/listeners": {
        scanned_at: "2026-01-01T00:00:00Z",
        range: { start: 3100, end: 3999 },
        items: [
          { port: 5173, addresses: ["::1"], pid: 42, process_name: "node.exe", command: null, cwd: "C:\code\shop", project_root: "C:\code\shop", container: null, managed_by: null, registered_project_id: null, in_range: false, system: false },
          { port: 135, addresses: ["0.0.0.0"], pid: 900, process_name: "svchost.exe", command: null, cwd: null, project_root: null, container: null, managed_by: null, registered_project_id: null, in_range: false, system: true },
        ],
      },
    });
    renderApp(<ProjectsSection />);
    expect(await screen.findByText("Get started")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "▶ Run a folder…" }).length).toBeGreaterThan(0);
    expect(await screen.findByText(":5173")).toBeInTheDocument();
    expect(screen.queryByText(":135")).toBeNull();
    expect(screen.getByRole("button", { name: "▶ Run in PortPilot" })).toBeInTheDocument();
  });
});
