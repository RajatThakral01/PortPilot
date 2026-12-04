import { test, expect, Page } from "@playwright/test";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { api, eventually, projectNamed, resetProjects, server } from "./helpers/api";
import { bodyOf, freePort, holdPort, isListening } from "./helpers/net";

/** Opens the Scan section and types a folder into "Add or run a single project". */
async function typeProjectPath(page: Page, path: string): Promise<void> {
  await page.goto("/#scan");
  await page.getByLabel("Project path").fill(path);
}

/** Fills and submits the open "Run with your own command" dialog. */
async function runWithCommand(page: Page, folder: string | null, command: string, port?: number): Promise<void> {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  if (folder !== null) await dialog.getByLabel("Project folder").fill(folder);
  await dialog.getByLabel("Command").fill(command);
  if (port !== undefined) await dialog.getByLabel("Port").fill(String(port));
  await dialog.getByRole("button", { name: /Run/ }).last().click();
}

/** Waits until the named project's first service is running and returns it. */
function runningService(name: string, notPort?: number) {
  return eventually(
    async () => (await projectNamed(name))?.services.find((s) => s.state === "running" && s.port !== notPort),
    30_000,
    `${name} running`,
  );
}

test.describe.serial("projects: detect, run, stop, conflicts", () => {
  test.beforeAll(async () => resetProjects());
  test.afterAll(async () => resetProjects());

  test("workspace scan finds the fixture projects", async ({ page }) => {
    const root = join(server.work, "workspace");
    await page.goto("/#scan");
    await page.getByLabel("Folder path").fill(root);
    await page.getByRole("button", { name: "Add folder" }).click();
    await expect(page.getByText(root, { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Scan now" }).click();
    await expect(page.getByRole("heading", { name: "Scan result" })).toBeVisible();
    const scan = page.getByRole("region", { name: "Scan" });
    await expect(scan.getByRole("link", { name: "shop-web" })).toBeVisible();
    await expect(scan.getByRole("link", { name: "shop-api" })).toBeVisible();
    expect((await projectNamed("shop-web"))?.services.length).toBe(1);
  });

  test("scanning again changes nothing", async ({ page }) => {
    await page.goto("/#scan");
    await page.getByRole("button", { name: "Scan now" }).click();
    await expect(page.getByText("Nothing changed.")).toBeVisible();
  });

  test("start a detected project, open it, see its output", async ({ page }) => {
    await page.goto("/#projects");
    const card = page.locator("article", { hasText: "shop-web" });
    await card.getByRole("button", { name: "▶ Run" }).click();
    const svc = await runningService("shop-web");
    expect(svc.port).toBeGreaterThanOrEqual(4100);
    expect(svc.port).toBeLessThanOrEqual(4199);
    expect(await bodyOf(`http://127.0.0.1:${svc.port}/`)).toBe("hello from shop-web");
    await expect(card.getByText(String(svc.port))).toBeVisible();
    await expect(page.getByRole("region", { name: "Runner" }).getByText(`shop-web listening on ${svc.port}`)).toBeVisible();
  });

  test("a second project never gets the same port", async ({ page }) => {
    await page.goto("/#projects");
    await page.locator("article", { hasText: "shop-api" }).getByRole("button", { name: "▶ Run" }).click();
    const apiSvc = await runningService("shop-api");
    const web = (await projectNamed("shop-web"))!.services[0];
    expect(apiSvc.port).not.toBe(web.port);
    expect(await bodyOf(`http://127.0.0.1:${apiSvc.port}/`)).toBe("hello from shop-api");
  });

  test("stop frees the port; starting again keeps the same port", async ({ page }) => {
    const before = (await projectNamed("shop-web"))!.services[0];
    await page.goto("/#projects");
    const card = page.locator("article", { hasText: "shop-web" });
    await card.getByRole("button", { name: "Stop", exact: true }).click();
    await eventually(async () => (await projectNamed("shop-web"))?.services[0].state === "stopped", 20_000, "stopped");
    expect(await isListening(before.port!)).toBe(false);
    await card.getByRole("button", { name: "▶ Run" }).click();
    const after = await runningService("shop-web");
    expect(after.port).toBe(before.port);
  });

  test("restart runs a new process on the same port", async ({ page }) => {
    const before = (await projectNamed("shop-api"))!.services[0];
    await page.goto("/#projects");
    await page.locator("article", { hasText: "shop-api" }).getByRole("button", { name: "Restart" }).click();
    const after = await eventually(
      async () => {
        const s = (await projectNamed("shop-api"))!.services[0];
        return s.state === "running" && s.pid !== before.pid ? s : undefined;
      },
      30_000,
      "restarted",
    );
    expect(after.port).toBe(before.port);
    expect(await bodyOf(`http://127.0.0.1:${after.port}/`)).toBe("hello from shop-api");
  });

  test("a project with no run command asks for one, and {port} works", async ({ page }) => {
    await typeProjectPath(page, join(server.work, "loose", "plain-script"));
    await page.getByRole("button", { name: "Add project" }).click();
    await runWithCommand(page, null, "node app.js {port}");
    const svc = await runningService("plain-script");
    expect(await bodyOf(`http://127.0.0.1:${svc.port}/`)).toBe("hello from plain-script");
  });

  test("port conflict: names who holds the port and runs on a free one", async ({ page }) => {
    const busy = await freePort();
    const blocker = await holdPort(busy);
    try {
      await page.goto("/");
      await page.getByRole("button", { name: "Run with a command…" }).first().click();
      await runWithCommand(page, join(server.work, "loose", "plain-script"), `node app.js ${busy}`, busy);
      const dialog = page.getByRole("dialog", { name: `Port ${busy} is busy` });
      await expect(dialog).toBeVisible();
      await expect(dialog.getByText(/node/i).first()).toBeVisible();
      await expect(dialog.getByTestId("hardcoded-port")).toContainText("{port}");
      await dialog.getByRole("button", { name: "Use a free port instead" }).click();
      const svc = await runningService("plain-script", busy);
      expect(await bodyOf(`http://127.0.0.1:${svc.port}/`)).toBe("hello from plain-script");
    } finally {
      blocker.close();
    }
  });

  test("an app that ignores its port gets a clear hint", async ({ page }) => {
    await typeProjectPath(page, join(server.work, "loose", "fixed-port"));
    await page.getByRole("button", { name: "Add project" }).click();
    await runWithCommand(page, null, "node app.js");
    const svc = await eventually(async () => (await projectNamed("fixed-port"))?.services[0], 10_000, "service");
    await expect(page.getByText(/listens on 4290/).first()).toBeVisible({ timeout: 25_000 });
    await api("POST", `/services/${svc.id}/stop`);
    await eventually(async () => !(await isListening(4290)), 15_000, "4290 freed");
  });

  test("logs tab shows output and can be filtered", async ({ page }) => {
    const p = (await projectNamed("shop-web"))!;
    await page.goto(`/projects/${p.id}?tab=logs`);
    const box = page.getByTestId("log-box");
    await expect(box).toContainText("shop-web listening on");
    await page.getByLabel("Filter log lines").fill("no-such-text-xyz");
    await expect(box).not.toContainText("listening");
  });

  test("Stop all needs STOP typed and keeps protected services", async ({ page }) => {
    await page.goto("/#projects");
    await page.locator("article", { hasText: "shop-web" }).getByRole("button", { name: /Protect .* from Stop all/ }).click();
    await eventually(async () => (await projectNamed("shop-web"))?.services[0].protected, 10_000, "protected");
    await page.getByRole("banner").getByRole("button", { name: /Stop all/ }).click();
    const dialog = page.getByRole("dialog");
    const go = dialog.getByRole("button", { name: /Stop/ }).last();
    await expect(go).toBeDisabled();
    await dialog.getByLabel("Type STOP to confirm").fill("stop");
    await expect(go).toBeDisabled();
    await dialog.getByLabel("Type STOP to confirm").fill("STOP");
    await go.click();
    await eventually(async () => (await projectNamed("shop-api"))?.services[0].state === "stopped", 30_000, "shop-api stopped");
    expect((await projectNamed("shop-web"))!.services[0].state).toBe("running");
  });

  test("removing a project keeps its files on disk", async ({ page }) => {
    const p = (await projectNamed("fixed-port"))!;
    await page.goto(`/projects/${p.id}`);
    page.once("dialog", (d) => d.accept());
    await page.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(page).toHaveURL(/\/$/);
    await eventually(async () => !(await projectNamed("fixed-port")), 10_000, "removed");
    expect(existsSync(join(p.root_path, "app.js"))).toBe(true);
  });
});
