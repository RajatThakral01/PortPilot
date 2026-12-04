import { fireEvent, screen } from "@testing-library/react";
import { SettingsMenu, setCommand, settingRows } from "../../src/components/SettingsMenu";
import type { Settings } from "../../src/api/types";
import { mockApi, renderApp } from "../helpers";

const settings = {
  port_range: { start: 3200, end: 3299 },
  scan_depth: 4,
  stop_on_exit: false,
  max_running_services: 20,
  default_health_check: { interval_secs: 5, startup_timeout_secs: 60 },
  log_buffer_lines: 2000,
  theme: "dark",
  workspace_roots: [],
  runtime: "native",
} as unknown as Settings;

afterEach(() => vi.restoreAllMocks());

describe("SettingsMenu", () => {
  it("formats values the way lpm config takes them", () => {
    const rows = settingRows(settings);
    expect(rows.map((r) => r.key)).toEqual(["port-range", "scan-depth", "stop-on-exit", "max-running", "startup-timeout", "health-interval", "log-lines", "theme"]);
    expect(setCommand(rows[0])).toBe("lpm config set port-range 3200-3299");
    expect(rows.find((r) => r.key === "stop-on-exit")?.value).toBe("off");
  });

  it("opens from the gear and shows the configured values read-only", async () => {
    mockApi({ "GET /settings": settings });
    renderApp(<SettingsMenu />);
    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(await screen.findByText("3200-3299")).toBeInTheDocument();
    expect(screen.getByText("native")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByText("lpm config")).toBeInTheDocument();
    expect(screen.getByRole("dialog")).not.toHaveTextContent(/sign-in|users|audit/i);
  });

  it("copies a setting's command", async () => {
    mockApi({ "GET /settings": settings });
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    renderApp(<SettingsMenu />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(await screen.findByRole("button", { name: "scan-depth" }));
    expect(writeText).toHaveBeenCalledWith("lpm config set scan-depth 4");
  });

  it("closes on Escape", async () => {
    mockApi({ "GET /settings": settings });
    renderApp(<SettingsMenu />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByRole("dialog");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
