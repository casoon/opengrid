import { test, expect } from "@playwright/test";
import { shadow, status } from "./helpers.js";

// Start values of the new row (issue #654): the column property `newValue`.

const draft = (page) =>
  shadow(page, (root) =>
    [...root.querySelectorAll('tr[data-new-row] td[part~="cell"]')].map((td) => td.textContent.replace(/\s*\*$/, "")));

async function open(page, query = "") {
  await page.goto(`/tests/e2e/fixtures/grid-new-value.html${query}`);
  await page.waitForFunction(() => window.__ready === true);
  await expect.poll(async () => (await draft(page)).length).toBe(4);
}

const focusDraft = (page, col) =>
  shadow(page, (root, col) => root.querySelector(`tr[data-new-row] td[data-col="${col}"]`).focus(), col);

test("the new row shows its start values and the boolean editor opens from them", async ({ page }) => {
  await open(page);
  expect(await draft(page)).toEqual(["", "", "true", "10"]);

  // The checkbox opens checked, and Enter commits true, not false.
  await focusDraft(page, 2);
  await page.keyboard.press("Enter");
  expect(await shadow(page, (root) => root.querySelector('[part="editor"]').checked)).toBe(true);
  await page.keyboard.press("Enter");
  expect(await draft(page)).toEqual(["", "", "true", "10"]);
});

test("a record added from the start values carries them, and the next new row starts from them again", async ({ page }) => {
  await open(page);
  await focusDraft(page, 0);
  await page.keyboard.press("Enter");
  await page.keyboard.type("3");
  await page.keyboard.press("Control+Enter");
  let added = await page.evaluate(() => window.__added);
  expect(added.map((detail) => detail.values)).toEqual([{ id: 3, name: null, active: true, seats: 10 }]);
  expect(await draft(page)).toEqual(["", "", "true", "10"]);

  // A reader's change wins for that record only.
  await focusDraft(page, 2);
  await page.keyboard.press("Enter");
  await page.keyboard.press("Space");
  await page.keyboard.press("Enter");
  await focusDraft(page, 0);
  await page.keyboard.press("Enter");
  await page.keyboard.type("4");
  await page.keyboard.press("Control+Enter");
  added = await page.evaluate(() => window.__added);
  expect(added.map((detail) => detail.values.active)).toEqual([true, false]);
  expect(await draft(page)).toEqual(["", "", "true", "10"]);
});

test("a paste into the new row overrides the start values of the cells it covers only", async ({ page }) => {
  await open(page);
  await focusDraft(page, 0);
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.setData("text/plain", "7\tNew\n");
    document.querySelector("opengrid-grid").shadowRoot.activeElement.dispatchEvent(
      new ClipboardEvent("paste", { clipboardData: data, dataType: "text/plain", data: "7\tNew\n", bubbles: true, cancelable: true, composed: true }),
    );
  });
  await expect.poll(() => shadow(page, (root) => root.querySelector('[part="paste-summary"]')?.textContent ?? null)).toBe("1 row");
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.added).toHaveLength(1);
  expect(pasted.added[0].values).toEqual({ id: 7, name: "New", active: true, seats: 10 });
});

test("a start value that does not fit its column is reported", async ({ page }) => {
  await page.goto("/tests/e2e/fixtures/grid-new-value.html?bad");
  await page.waitForFunction(() => window.__ready === true);
  await expect.poll(() => status(page)).toContain("active: newValue: \"yes\" is not a value of this column");
});
