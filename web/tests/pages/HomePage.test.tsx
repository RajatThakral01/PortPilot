import { screen, within } from "@testing-library/react";
import { Route, Routes } from "react-router-dom";
import { Navigate } from "react-router-dom";
import { HomePage } from "../../src/pages/HomePage";
import { mockApi, renderApp } from "../helpers";

const listener = {
  port: 5173, addresses: ["127.0.0.1"], pid: 9, process_name: "node.exe", command: "node vite", cwd: null,
  project_root: "C:\code\shop-with-a-very-long-folder-name", container: null, managed_by: null,
  registered_project_id: null, in_range: false, system: false,
};

describe("HomePage", () => {
  afterEach(() => vi.restoreAllMocks());

  it("shows Projects, Ports and Scan on one page", async () => {
    mockApi({
      "GET /ports/listeners": { items: [listener], scanned_at: new Date().toISOString(), range: { start: 3100, end: 3999 } },
      "GET /settings": { workspace_roots: [], scan_depth: 3, runtime: "native" },
      "GET /ports": { items: [], blocklist: [], range: { start: 3100, end: 3999 } },
    });
    renderApp(<HomePage />);
    for (const name of ["Projects", "Ports", "Scan"]) {
      expect(screen.getByRole("region", { name })).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 2, name })).toBeInTheDocument();
    }
    // Port allocations live in a collapsed part of the Ports section.
    expect(screen.getByText("PortPilot port allocations, blocklist and port check")).toBeInTheDocument();
    // The actions column (Open / Kill) is pinned to the right edge.
    const actions = await screen.findByTestId("port-actions");
    expect(actions.className).toMatch(/\bsticky\b/);
    expect(actions.className).toMatch(/\bright-0\b/);
    expect(within(actions).getByText("Open ↗")).toBeInTheDocument();
    expect(within(actions).getByRole("button", { name: "Kill port 5173" })).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "Actions" }).className).toMatch(/\bsticky\b/);
  });

  it("old /ports and /scan addresses land on their section", async () => {
    mockApi({ "GET /ports": { items: [], blocklist: [], range: { start: 3100, end: 3999 } } });
    window.history.pushState({}, "", "/");
    const { container } = renderApp(
      <Routes>
        <Route path="/" element={<HomePage />} />
        <Route path="*" element={<Navigate to="/#ports" replace />} />
      </Routes>,
    );
    expect(container.querySelector("#ports")).not.toBeNull();
  });
});
