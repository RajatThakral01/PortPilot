import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { RunDialogs } from "../../src/components/RunDialogs";
import { runDialog } from "../../src/lib/run";
import { apiError, mockApi, proj, renderApp, svc } from "../helpers";

afterEach(() => {
  act(() => runDialog.close());
  vi.restoreAllMocks();
});

describe("CommandDialog", () => {
  it("runs a folder with the typed command and port", async () => {
    const calls = mockApi({ "POST /runner/folder": proj("p", "plain", [svc("a", "app", "starting")]) });
    renderApp(<RunDialogs />);
    act(() => runDialog.set({ kind: "command", target: { kind: "folder", folder: "C:\\code\\plain" }, reason: "LPM can't tell how to start it.", command: "", port: "" }));
    expect(screen.getByText("LPM can't tell how to start it.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Command"), { target: { value: "python serve.py" } });
    fireEvent.change(screen.getByLabelText("Port"), { target: { value: "80a00" } });
    fireEvent.click(screen.getByRole("button", { name: "▶ Run" }));
    await waitFor(() => expect(calls.some((c) => c.path === "/runner/folder")).toBe(true));
    expect(calls.find((c) => c.path === "/runner/folder")?.body).toEqual({ path: "C:\\code\\plain", command: "python serve.py", port: 8000 });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("asks for the folder when started from 'Run with a command'", () => {
    mockApi({});
    renderApp(<RunDialogs />);
    act(() => runDialog.set({ kind: "command", target: null, reason: "", command: "", port: "" }));
    expect(screen.getByLabelText("Project folder")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Command"), { target: { value: "npm start" } });
    expect(screen.getByRole("button", { name: "▶ Run" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Project folder"), { target: { value: "C:\\code\\x" } });
    expect(screen.getByRole("button", { name: "▶ Run" })).toBeEnabled();
  });

  it("shows the server's error and stays open", async () => {
    mockApi({ "PATCH /services/a": apiError(422, "VALIDATION_ERROR", "command too long") });
    renderApp(<RunDialogs />);
    act(() =>
      runDialog.set({
        kind: "command",
        target: { kind: "service", folder: "/ws/shop", service: { id: "a", name: "api", preferred_port: null }, projectName: "shop", open: false },
        reason: "",
        command: "node x.js",
        port: "",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Save and run" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("command too long");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});

describe("ConflictDialog", () => {
  it("names the holder and kills it before retrying", async () => {
    mockApi({});
    const killAndRetry = vi.fn().mockResolvedValue(undefined);
    const freePort = vi.fn().mockResolvedValue(undefined);
    vi.spyOn(window, "confirm").mockReturnValue(true);
    renderApp(<RunDialogs />);
    act(() =>
      runDialog.set({
        kind: "conflict",
        port: 8000,
        what: "plain / app",
        check: {
          port: 8000,
          allocated_to: null,
          blocked: false,
          probe: "in_use",
          allocation: null,
          summary: "busy",
          holder: { port: 8000, addresses: ["127.0.0.1"], pid: 42, process_name: "python.exe", command: "python -m http.server 8000", cwd: null, project_root: "C:\\other", container: null, managed_by: null, registered_project_id: null, in_range: false, system: false },
        },
        killAndRetry,
        freePort,
      }),
    );
    expect(screen.getByRole("dialog", { name: "Port 8000 is busy" })).toBeInTheDocument();
    expect(screen.getAllByText("python.exe (pid 42)").length).toBeGreaterThan(0);
    expect(screen.getByText("C:\\other")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Kill it and start" }));
    await waitFor(() => expect(killAndRetry).toHaveBeenCalled());
    // While it works, the other choices are disabled; a fresh dialog enables them.
    expect(screen.getByRole("button", { name: "Use a free port instead" })).toBeDisabled();
    const d = runDialog.get();
    act(() => runDialog.set(d && { ...d }));
    fireEvent.click(screen.getByRole("button", { name: "Use a free port instead" }));
    await waitFor(() => expect(freePort).toHaveBeenCalled());
  });

  it("explains when the command has the busy port written in it", () => {
    mockApi({});
    renderApp(<RunDialogs />);
    act(() =>
      runDialog.set({
        kind: "conflict",
        port: 3150,
        what: "static-site-2",
        check: null,
        killAndRetry: vi.fn(),
        freePort: vi.fn(),
        hardcoded: { before: "python -m http.server 3150", after: "python -m http.server {port}" },
      }),
    );
    const note = screen.getByTestId("hardcoded-port");
    expect(note).toHaveTextContent("has 3150 written in it");
    expect(note).toHaveTextContent("python -m http.server {port}");
  });

  it("won't offer to kill an OS process", () => {
    mockApi({});
    renderApp(<RunDialogs />);
    act(() =>
      runDialog.set({
        kind: "conflict",
        port: 445,
        what: "x",
        check: { port: 445, allocated_to: null, blocked: false, probe: "in_use", allocation: null, summary: "", holder: { port: 445, addresses: [], pid: 4, process_name: "System", command: null, cwd: null, project_root: null, container: null, managed_by: null, registered_project_id: null, in_range: false, system: true } },
        killAndRetry: vi.fn(),
        freePort: vi.fn(),
      }),
    );
    expect(screen.queryByRole("button", { name: "Kill it and start" })).toBeNull();
  });
});
