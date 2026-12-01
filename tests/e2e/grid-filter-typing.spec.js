import { test, expect } from "@playwright/test";
import { shadow, status } from "./helpers.js";

// The filter row follows the typing (issue #571): after a pause, and for text
// from a number of characters on. Five orders; the customers are Gamma, Alpha,
// Beta, Alpha, Beta.

const field = (page) => page.locator('opengrid-grid input[data-col="1"]');

test.beforeEach(async ({ page }) => {
  await page.goto("/tests/e2e/fixtures/grid.html");
  await page.waitForFunction(() => window.__opengridReady);
  await page.waitForFunction(() => !!document.querySelector("opengrid-grid")?.shadowRoot?.querySelector("td[data-row]"));
});

test("text filters from three characters on, after a pause, and lets go below them", async ({ page }) => {
  expect(await status(page)).toBe("5 matches");
  await field(page).click();
  await page.keyboard.type("Al");
  await page.waitForTimeout(700);
  expect(await status(page)).toBe("5 matches");

  await page.keyboard.type("p");
  await expect.poll(() => status(page)).toBe("2 matches");

  await page.keyboard.press("Backspace");
  await expect.poll(() => status(page)).toBe("5 matches");
});

test("the pause is the page's: filter-delay, and 0 filters on every keystroke", async ({ page }) => {
  await page.evaluate(() => {
    const grid = document.querySelector("opengrid-grid");
    grid.setAttribute("filter-min-chars", "1");
    grid.setAttribute("filter-delay", "0");
  });
  await field(page).click();
  await page.keyboard.type("B");
  await expect.poll(() => status(page), { timeout: 1500 }).toBe("2 matches");
  await page.keyboard.press("Backspace");
  await expect.poll(() => status(page)).toBe("5 matches");

  await page.evaluate(() => document.querySelector("opengrid-grid").setAttribute("filter-delay", "1500"));
  await page.keyboard.type("B");
  await page.waitForTimeout(400);
  expect(await status(page)).toBe("5 matches");
  await expect.poll(() => status(page), { timeout: 3000 }).toBe("2 matches");
});

test("Enter applies at once, whatever the length", async ({ page }) => {
  await field(page).click();
  await page.keyboard.type("Ga");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toBe("1 match");
});

test("a number field has no floor", async ({ page }) => {
  await page.locator('opengrid-grid input[data-col="0"]').click();
  await page.keyboard.type("3");
  await expect.poll(() => status(page)).toBe("1 match");
  expect(await shadow(page, (root) => root.querySelector('input[data-col="0"]').value)).toBe("3");
});
