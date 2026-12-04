import { fireEvent, screen } from "@testing-library/react";
import { ScanSection } from "../../src/pages/ScanPage";
import { mockApi, renderApp } from "../helpers";

describe("ScanSection", () => {
  it("shows a workspace folder right after adding it", async () => {
    const roots: { id: string; path: string }[] = [];
    const calls = mockApi({
      "GET /settings": () => ({ port_range: { start: 3100, end: 3999 }, scan_depth: 3, runtime: "native", workspace_roots: [...roots] }),
      "GET /projects": { items: [] },
      "POST /settings/workspace-roots": (b: unknown) => {
        const r = { id: "r1", path: (b as { path: string }).path };
        roots.push(r);
        return r;
      },
    });
    renderApp(<ScanSection />);
    expect(await screen.findByText("No folders yet.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Scan now" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Folder path"), { target: { value: "C:\\code" } });
    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(await screen.findByText("C:\\code")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Scan now" })).toBeEnabled();
    expect(calls.filter((c) => c.method === "GET" && c.path === "/settings").length).toBeGreaterThan(1);
  });
});
