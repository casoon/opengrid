import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { shadow, status } from "./helpers.js";

// Choices that depend on the row (issue #636): `set_choices` takes a function
// `(row, key) => choices` for a column. The editor, a paste and the "set for
// selected rows" panel use the list of the row they are for.
//
// The fixture: four classes (5a, 5b in building A; 6a, 6b in B). `parent`
// offers every class but the row's own, `room` the rooms of the row's building,
// `tags` is offered for building A only.

const NAME = 1;
const PARENT = 2;
const ROOM = 4;
const TAGS = 5;

const cell = (page, row, col) =>
  shadow(page, (root, { row, col }) => root.querySelector(`td[data-row="${row}"][data-col="${col}"]`)?.textContent, { row, col });

async function open(page) {
  await page.goto("/tests/e2e/fixtures/grid-row-choices.html");
  await page.waitForFunction(() => window.__ready === true);
  await expect(page.locator("opengrid-grid tbody tr").first()).toBeVisible();
}

async function focusCell(page, row, col) {
  await shadow(page, (root, { row, col }) => root.querySelector(`td[data-row="${row}"][data-col="${col}"]`).focus(), { row, col });
}

/** The options of the open editor, and its combobox. */
const editor = (page) =>
  shadow(page, (root) => {
    const input = root.querySelector('[part="editor"] input');
    return {
      role: input?.getAttribute("role"),
      options: [...root.querySelectorAll('[part="editor"] [role="option"]')].map((option) => [option.dataset.value, option.textContent]),
      active: input?.getAttribute("aria-activedescendant"),
      count: root.querySelector('[part="status"]')?.textContent,
    };
  });

const values = async (page) => (await editor(page)).options.map(([value]) => value);

async function selectRows(page, ...rows) {
  await shadow(page, (root) => root.querySelector('tr[aria-rowindex="2"] td[data-select="row"]').focus());
  let at = 0;
  for (const row of rows) {
    for (; at < row; at++) {
      await page.keyboard.press("ArrowDown");
    }
    await page.keyboard.press(" ");
  }
}

/** What a spreadsheet puts on the clipboard, pasted into the focused cell. */
async function paste(page, text) {
  await page.evaluate((text) => {
    const data = new DataTransfer();
    data.setData("text/plain", text);
    const event = new ClipboardEvent("paste", {
      clipboardData: data, dataType: "text/plain", data: text, bubbles: true, cancelable: true, composed: true,
    });
    document.querySelector("opengrid-grid").shadowRoot.activeElement.dispatchEvent(event);
  }, text);
}

test("a plain column offers the row's own list: every class but the row itself", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, PARENT);
  await page.keyboard.press("Enter");
  expect(await values(page)).toEqual(["5b", "6a", "6b"]);
  await page.keyboard.press("Escape");

  await focusCell(page, 2, PARENT);
  await page.keyboard.press("Enter");
  expect(await values(page)).toEqual(["5a", "5b", "6b"]);
  await page.keyboard.press("Escape");

  // The function got the record by field name and the `row-key` value.
  const asked = await page.evaluate(() => window.__asked);
  expect(asked).toContainEqual({ key: 1, name: "5a" });
  expect(asked).toContainEqual({ key: 3, name: "6a" });
});

test("the combobox is the same over the row's list: ARIA, arrows, Enter", async ({ page }) => {
  await open(page);
  await focusCell(page, 1, PARENT);
  await page.keyboard.press("Enter");
  const before = await editor(page);
  expect(before.role).toBe("combobox");
  expect(before.options.map(([value]) => value)).toEqual(["5a", "6a", "6b"]);

  // One letter that is in two of the three options: the count is said.
  await page.keyboard.type("6");
  expect(await status(page)).toContain("2 choices");
  await page.keyboard.press("Backspace");
  expect(await status(page)).toContain("3 choices");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  expect((await editor(page)).active).toBe("og-option-1");
  const results = await new AxeBuilder({ page }).analyze();
  expect(results.violations).toEqual([]);

  await page.keyboard.press("Enter");
  expect(await cell(page, 1, PARENT)).toBe("6a");
  expect(await page.evaluate(() => window.__changes)).toMatchObject([{ column: "parent", value: "6a", key: 2 }]);
});

test("a typed value outside the row's list is refused under the editor", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, PARENT);
  await page.keyboard.press("Enter");
  // "5a" is this row's own class: other rows have it in their list, this one not.
  await page.keyboard.type("5a");
  await page.keyboard.press("Enter");
  await expect.poll(() => shadow(page, (root) => root.textContent)).toContain("“5a” is not one of the choices");
  expect(await page.evaluate(() => window.__changes)).toHaveLength(0);
  expect(await shadow(page, (root) => root.querySelector('td[data-row="0"] [part="editor"]') !== null)).toBe(true);

  // The same text, typed in the row it belongs to the list of, is taken.
  await page.keyboard.press("Escape");
  await focusCell(page, 1, PARENT);
  await page.keyboard.press("Enter");
  await page.keyboard.type("5a");
  await page.keyboard.press("Enter");
  expect(await cell(page, 1, PARENT)).toBe("5a");
});

test("each row offers the rooms of its building, named as the page names them", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, ROOM);
  await page.keyboard.press("Enter");
  expect((await editor(page)).options).toEqual([["A1", "A1"], ["A2", "A2"]]);
  await page.keyboard.press("Escape");

  await focusCell(page, 3, ROOM);
  await page.keyboard.press("Enter");
  expect((await editor(page)).options).toEqual([["B1", "Room B1"], ["B2", "B2"]]);
});

test("a list column with a function: the row's list, and no editor where the function says none", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, TAGS);
  await page.keyboard.press("Enter");
  expect(await values(page)).toEqual(["x", "y", "z"]);
  await page.keyboard.press("Escape");

  // Building B: `null` — no choices, so no editor, as a list column without any.
  await focusCell(page, 2, TAGS);
  await page.keyboard.press("Enter");
  expect(await shadow(page, (root) => root.querySelector('[part="editor"]'))).toBeNull();
});

test("a pasted value outside the row's list marks the cell invalid and is not applied", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, PARENT);
  await paste(page, "5a\n5a\n");
  // Row 0 is 5a itself, row 1 is 5b: the second is in its list.
  await expect
    .poll(() => shadow(page, (root) => root.querySelector('[part="paste-summary"]')?.textContent))
    .toBe("2 rows, 1 value not readable");
  const invalid = await shadow(page, (root) =>
    [...root.querySelectorAll('[part="paste-preview"] td[aria-invalid="true"]')].map((td) => td.textContent));
  expect(invalid).toHaveLength(1);
  expect(invalid[0]).toContain("“5a” is not one of the choices");

  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
  await page.keyboard.press("Escape");

  // Every value inside its own row's list: applied.
  await focusCell(page, 0, PARENT);
  await paste(page, "5b\n5a\n");
  await expect.poll(() => shadow(page, (root) => root.querySelector('[part="paste-summary"]')?.textContent)).toBe("2 rows");
  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(1);
  expect([await cell(page, 0, PARENT), await cell(page, 1, PARENT)]).toEqual(["5b", "5a"]);
});

test("set for selected rows offers what the lists of every selected row share", async ({ page }) => {
  await open(page);
  // 5a and 5b: their lists are [5b 6a 6b] and [5a 6a 6b].
  await selectRows(page, 0, 1);
  await focusCell(page, 0, PARENT);
  await page.keyboard.press("F2");
  await expect
    .poll(() => shadow(page, (root) => root.querySelector('[part="bulk"]')?.getAttribute("aria-label")))
    .toBe("Set parent for 2 rows selected");
  expect(await shadow(page, (root) =>
    [...root.querySelectorAll('[part="bulk"] [role="option"]')].map((option) => option.dataset.value))).toEqual(["6a", "6b"]);
  await page.keyboard.type("6a");
  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__bulk)).toEqual([{ keys: [1, 2], column: "parent", value: "6a" }]);
  expect([await cell(page, 0, PARENT), await cell(page, 1, PARENT)]).toEqual(["6a", "6a"]);
});

test("set for rows whose lists share nothing offers nothing and refuses a typed value", async ({ page }) => {
  await open(page);
  // 5a (rooms A1, A2) and 6a (rooms B1, B2).
  await selectRows(page, 0, 2);
  await focusCell(page, 0, ROOM);
  await page.keyboard.press("F2");
  await expect
    .poll(() => shadow(page, (root) => root.querySelector('[part="bulk"]')?.getAttribute("aria-label")))
    .toBe("Set room for 2 rows selected");
  expect(await shadow(page, (root) => root.querySelectorAll('[part="bulk"] [role="option"]').length)).toBe(0);
  await page.keyboard.type("A1");
  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__bulk)).toHaveLength(0);
  await expect.poll(() => shadow(page, (root) => root.textContent)).toContain("“A1” is not one of the choices");
});
