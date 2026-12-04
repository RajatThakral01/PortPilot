import { fireEvent, screen, waitFor } from "@testing-library/react";
import { childNames, FolderBrowser, hasNativePicker, pickWithBrowserDialog, type DirHandle } from "../../src/components/FolderPicker";
import { mockApi, renderApp } from "../helpers";

function dir(name: string, children: string[]): DirHandle {
  return {
    name,
    async *keys() {
      for (const c of children) yield c;
    },
  };
}

describe("browser folder dialog", () => {
  afterEach(() => vi.restoreAllMocks());

  it("detects support", () => {
    expect(hasNativePicker({} as Window)).toBe(false);
    expect(hasNativePicker({ showDirectoryPicker: () => null } as unknown as Window)).toBe(true);
  });

  it("reads a bounded list of child names", async () => {
    const names = Array.from({ length: 100 }, (_, i) => `f${i}`);
    expect(await childNames(dir("x", names), 5)).toEqual(["f0", "f1", "f2", "f3", "f4"]);
  });

  it("asks LPM where the picked folder is", async () => {
    const calls = mockApi({ "POST /fs/resolve": { matches: ["C:\\code\\shop"] } });
    const w = { showDirectoryPicker: async () => dir("shop", ["package.json", "src"]) } as unknown as Window;
    expect(await pickWithBrowserDialog(w)).toEqual({ name: "shop", matches: ["C:\\code\\shop"] });
    expect(calls[0]).toEqual({ method: "POST", path: "/fs/resolve", body: { name: "shop", entries: ["package.json", "src"] } });
  });

  it("returns null when the user cancels", async () => {
    const w = {
      showDirectoryPicker: async () => {
        throw new DOMException("cancelled", "AbortError");
      },
    } as unknown as Window;
    expect(await pickWithBrowserDialog(w)).toBeNull();
  });
});

describe("FolderBrowser", () => {
  afterEach(() => vi.restoreAllMocks());

  it("navigates from a place into a folder and selects it", async () => {
    mockApi({
      "GET /fs/folders": (_b: unknown, url: string) => {
        const path = new URL(url, "http://x").searchParams.get("path");
        if (!path) return { path: null, parent: null, entries: [], places: [{ label: "Home", path: "/home/me" }], restricted: false };
        if (path === "/home/me")
          return { path, parent: "/home", entries: [{ name: "shop", path: "/home/me/shop", is_project: true }], places: [{ label: "Home", path: "/home/me" }], restricted: false };
        return { path, parent: "/home/me", entries: [], places: [{ label: "Home", path: "/home/me" }], restricted: false };
      },
    });
    const onPick = vi.fn();
    renderApp(<FolderBrowser open onClose={() => {}} onPick={onPick} />);
    expect(screen.getByRole("button", { name: "Select this folder" })).toBeDisabled();
    fireEvent.click(await screen.findByRole("button", { name: "Home" }));
    fireEvent.click(await screen.findByRole("button", { name: /shop/ }));
    await screen.findByText(/No sub-folders here/);
    fireEvent.click(screen.getByRole("button", { name: "Select this folder" }));
    await waitFor(() => expect(onPick).toHaveBeenCalledWith("/home/me/shop"));
  });
});
