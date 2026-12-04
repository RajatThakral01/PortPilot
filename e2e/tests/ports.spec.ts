import { test, expect } from "@playwright/test";
import { ChildProcess } from "node:child_process";
import { freePort, isListening, spawnListener } from "./helpers/net";
import { eventually } from "./helpers/api";

/** The Ports section and the widget show real listeners and can end them. */
test.describe("ports and kill switch", () => {
  let outside: ChildProcess | undefined;
  let port = 0;

  test.beforeEach(async () => {
    port = await freePort();
    outside = await spawnListener(port);
  });
  test.afterEach(() => {
    outside?.kill();
  });

  test("lists an outside listener with its process", async ({ page }) => {
    await page.goto("/#ports");
    await page.getByRole("button", { name: "Scan ports" }).click();
    await page.getByLabel("Filter listeners").fill(String(port));
    const row = page.getByRole("row").filter({ hasText: String(port) });
    await expect(row.first()).toBeVisible();
    await expect(row.first()).toContainText(/node/i);
  });

  test("Kill ends the process after confirming", async ({ page }) => {
    await page.goto("/#ports");
    await page.getByLabel("Filter listeners").fill(String(port));
    page.once("dialog", (d) => d.accept());
    await page.getByRole("button", { name: `Kill port ${port}` }).click();
    await eventually(async () => !(await isListening(port)), 15_000, "port freed");
  });

  test("Kill does nothing when the confirmation is dismissed", async ({ page }) => {
    await page.goto("/#ports");
    await page.getByLabel("Filter listeners").fill(String(port));
    page.once("dialog", (d) => d.dismiss());
    await page.getByRole("button", { name: `Kill port ${port}` }).click();
    await page.waitForTimeout(1500);
    expect(await isListening(port)).toBe(true);
  });

  test("Free port by number", async ({ page }) => {
    await page.goto("/#ports");
    await page.getByLabel("Port to free").fill(String(port));
    page.once("dialog", (d) => d.accept());
    await page.getByRole("button", { name: "Free port" }).click();
    await eventually(async () => !(await isListening(port)), 15_000, "port freed");
  });

  test("widget lists the port and kills it", async ({ page }) => {
    await page.setViewportSize({ width: 400, height: 520 });
    await page.goto("/widget");
    await expect(page.getByText("PortPilot").first()).toBeVisible();
    await expect(page.getByText(String(port), { exact: true })).toBeVisible();
    await page.getByRole("button", { name: `Kill process on port ${port}` }).click();
    // The widget asks inline: "Kill" / "No".
    await page.getByRole("button", { name: "No", exact: true }).click();
    await expect(page.getByRole("button", { name: `Kill process on port ${port}` })).toBeVisible();
    expect(await isListening(port)).toBe(true);
    await page.getByRole("button", { name: `Kill process on port ${port}` }).click();
    await page.getByRole("button", { name: "Kill", exact: true }).click();
    await expect(page.getByText(new RegExp(`:${port} killed .*port is free`))).toBeVisible();
    await eventually(async () => !(await isListening(port)), 15_000, "port freed");
  });
});
