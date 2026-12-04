import { test, expect } from "@playwright/test";

/** The main window loads cleanly and the navigation works. */
test.describe("app shell", () => {
  test("loads with name, logo and sections, without errors", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
    });
    await page.goto("/");
    await expect(page).toHaveTitle(/PortPilot/);
    await expect(page.getByRole("banner").getByText("PortPilot")).toBeVisible();
    for (const s of ["Projects", "Ports", "Scan"]) {
      await expect(page.getByRole("heading", { name: s, exact: true })).toBeVisible();
    }
    await expect(page.getByTitle("Live event stream")).toBeVisible();
    expect(errors).toEqual([]);
  });

  test("has no sign-in, users or single-user mode leftovers", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByText(/single-user mode|sign in|lpm users|audit log/i)).toHaveCount(0);
    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByText(/lpm config/).first()).toBeVisible();
    await expect(page.getByText(/sign-in|users add|audit/i)).toHaveCount(0);
  });

  test("navigation links jump to each section", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("navigation", { name: "Sections" }).getByRole("link", { name: "Scan" }).click();
    await expect(page).toHaveURL(/#scan$/);
    await expect(page.getByRole("heading", { name: "Scan", exact: true })).toBeInViewport();
  });

  test("section header gets a shadow once it sticks", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("navigation", { name: "Sections" }).getByRole("link", { name: "Ports" }).click();
    await page.mouse.wheel(0, 300);
    await expect(page.locator("[data-stuck='true']").first()).toBeAttached();
  });

  test("unknown project page shows a friendly message, not a server error", async ({ page }) => {
    const r = await page.goto("/projects/00000000-0000-0000-0000-000000000000");
    expect(r?.status()).toBe(200);
    await expect(page.getByText(/project not found/i)).toBeVisible();
  });
});
