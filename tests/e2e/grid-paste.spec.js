import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { shadow, status } from "./helpers.js";

// Pasting a block from a spreadsheet (issue #184): anchored at the focused
// cell, shown before it happens, applied with Enter, dropped with Escape.

const summary = (page) =>
  shadow(page, (root) => root.querySelector('[part="paste-summary"]')?.textContent ?? null);
const cell = (page, row, col) =>
  shadow(page, (root, { row, col }) => root.querySelector(`td[data-row="${row}"][data-col="${col}"]`)?.textContent, { row, col });

async function open(page, query = "") {
  await page.goto(`/tests/e2e/fixtures/grid-paste.html${query}`);
  await page.waitForFunction(() => window.__ready === true);
  await expect(page.locator("opengrid-grid tbody tr").first()).toBeVisible();
}

async function focusCell(page, row, col) {
  await shadow(page, (root, { row, col }) => root.querySelector(`td[data-row="${row}"][data-col="${col}"]`).focus(), { row, col });
}

/** What a spreadsheet puts on the clipboard, pasted into the focused cell. */
async function paste(page, text) {
  await page.evaluate((text) => {
    const data = new DataTransfer();
    data.setData("text/plain", text);
    // Firefox ignores `clipboardData` here and builds the event's own from its
    // `dataType` and `data` instead; the other engines ignore those two.
    const event = new ClipboardEvent("paste", {
      clipboardData: data, dataType: "text/plain", data: text, bubbles: true, cancelable: true, composed: true,
    });
    document.querySelector("opengrid-grid").shadowRoot.activeElement.dispatchEvent(event);
  }, text);
}

const block = (rows, make) =>
  Array.from({ length: rows }, (_, index) => make(index).join("\t")).join("\r\n") + "\r\n";

test("30 rows of 4 cells are shown first, applied by Enter as one event of 120 changes", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, 1);
  await paste(page, block(30, (i) => [`New ${i + 1}`, "1.234,50", String(100 + i), `note ${i + 1}`]));

  // Nothing has changed yet; the preview says what would.
  await expect.poll(() => summary(page)).toBe("30 rows");
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
  expect(await cell(page, 0, 1)).toBe("Item 1");
  expect(await status(page)).toContain("30 rows");
  const results = await new AxeBuilder({ page }).analyze();
  expect(results.violations).toEqual([]);

  await page.keyboard.press("Enter");
  const pasted = await page.evaluate(() => window.__pasted);
  expect(pasted).toHaveLength(1);
  expect(pasted[0].changes).toHaveLength(120);
  expect(pasted[0].added).toEqual([]);
  // Records by key, a German decimal as the exact decimal it is.
  expect(pasted[0].changes[0]).toMatchObject({ key: 1, row: 0, column: "name", value: "New 1", previous: "Item 1" });
  expect(pasted[0].changes[1]).toMatchObject({ key: 1, column: "price", value: "1234.50", previous: "1.00" });
  expect(pasted[0].changes[119]).toMatchObject({ key: 30, column: "note", value: "note 30" });
  // The loaded rows show it, marked unsaved, and the preview is gone.
  expect(await cell(page, 0, 1)).toContain("New 1");
  expect(await shadow(page, (root) => root.querySelector('[part="paste-preview"]'))).toBeNull();
  expect(await status(page)).toContain("120 values pasted");
});

test("a value that cannot be read is marked with its reason, and the paste is not applied", async ({ page }) => {
  await open(page);
  await focusCell(page, 2, 1);
  await paste(page, "A\tabc\nB\t5\n");
  await expect.poll(() => summary(page)).toBe("2 rows, 1 value not readable");
  const mark = await shadow(page, (root) => {
    const bad = root.querySelector('[part="paste-preview"] td[aria-invalid="true"]');
    return bad?.textContent;
  });
  // The price column is a number; "abc" is not one.
  expect(mark).toContain("“abc” cannot be read as number");

  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
  expect(await status(page)).toContain("Not pasted");
  expect(await summary(page)).not.toBeNull();

  await page.keyboard.press("Escape");
  expect(await summary(page)).toBeNull();
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
  expect(await status(page)).toContain("Paste discarded");
  // The focus is back on the cell the paste started from.
  expect(
    await shadow(page, (root) => {
      const active = root.activeElement;
      return `${active?.getAttribute("data-row")}:${active?.getAttribute("data-col")}`;
    }),
  ).toBe("2:1");
  expect(await cell(page, 2, 1)).toBe("Item 3");
});

const activeAt = (page) =>
  shadow(page, (root) => {
    const active = root.activeElement;
    return active?.getAttribute("data-row") ? `${active.getAttribute("data-row")}:${active.getAttribute("data-col")}` : null;
  });

/** Goes to the name column of the row `up` above the last one, by the keyboard (the pool holds only a window). */
async function goToRow(page, last, up) {
  await focusCell(page, 0, 1);
  await page.keyboard.press("Control+End");
  // The window follows; the key after it needs the cell in place.
  await expect.poll(() => activeAt(page)).toBe(`${last}:4`);
  await page.keyboard.press("Home");
  await expect.poll(() => activeAt(page)).toBe(`${last}:0`);
  for (let i = 0; i < up; i++) {
    await page.keyboard.press("ArrowUp");
  }
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => activeAt(page)).toBe(`${last - up}:1`);
}

test("rows past the end are cut off without add-row", async ({ page }) => {
  await open(page);
  // The last row is 39; the block starts one above it.
  await goToRow(page, 39, 1);
  await paste(page, block(4, (i) => [`Late ${i}`, "2,00"]));
  await expect.poll(() => summary(page)).toBe("2 rows, 4 values beyond the end are not pasted");
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes).toHaveLength(4);
  expect(pasted.added).toEqual([]);
});

test("with add-row the rows past the end become added rows, and a required column the block misses refuses them", async ({ page }) => {
  await open(page, "?add");
  // The new row is the last; the last source row is above it.
  await goToRow(page, 40, 1);
  // Without the id (required) the new row cannot be added.
  await paste(page, "Late 1\t2,00\t7\nLate 2\t3,00\t8\n");
  await expect.poll(() => summary(page)).toBe("2 rows, 1 value not readable");
  await page.keyboard.press("Escape");

  await page.keyboard.press("ArrowLeft");
  await paste(page, "40\tLate 1\t2,00\t7\n41\tLate 2\t3,00\t8\n");
  await expect.poll(() => summary(page)).toBe("2 rows");
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes).toHaveLength(4);
  expect(pasted.added).toHaveLength(1);
  expect(pasted.added[0].values).toMatchObject({ id: 41, name: "Late 2", price: "3.00", seats: 8 });
  expect(pasted.added[0].provisionalKey).toMatch(/^new-/);
});

test("a new row is pasted beside a read-only required column, which nobody can fill (issue #751)", async ({ page }) => {
  await open(page, "?add");
  // The key is read-only again, as it is without a word of the page (issue #523).
  await page.evaluate(() => window.__module.set_columns(document.querySelector("opengrid-grid"), { id: {} }));
  await goToRow(page, 40, 0);
  await paste(page, "Late 1\t2,00\t7\n");
  await expect.poll(() => summary(page)).toBe("1 row");
  await page.keyboard.press("Escape");

  // A required column the reader can fill is missing all the same.
  await page.keyboard.press("ArrowRight");
  await paste(page, "2,00\t7\n");
  await expect.poll(() => summary(page)).toBe("1 row, 1 value not readable");
  await page.keyboard.press("Escape");

  await page.keyboard.press("ArrowLeft");
  await paste(page, "Late 1\t2,00\t7\n");
  await expect.poll(() => summary(page)).toBe("1 row");
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes).toEqual([]);
  expect(pasted.added).toHaveLength(1);
  expect(pasted.added[0].values).toMatchObject({ name: "Late 1", price: "2.00", seats: 7 });
});

// Issue #228: what a paste may not write into, and what it must not outlive.

test("a read-only column is left out of the paste, with its reason in the preview", async ({ page }) => {
  await open(page, "?readonly");
  await focusCell(page, 0, 1);
  await paste(page, "N1\t5,00\t7\n");
  await expect.poll(() => summary(page)).toBe("1 row, price is read-only");
  const left = await shadow(page, (root) => {
    const cell = root.querySelector('[part="paste-preview"] td[aria-readonly="true"]');
    return { text: cell?.textContent, invalid: cell?.hasAttribute("aria-invalid") };
  });
  expect(left.text).toContain("price is read-only");
  expect(left.invalid).toBe(false);

  // It does not block: the other cells are pasted, the read-only one never reaches the page.
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes.map((change) => change.column)).toEqual(["name", "seats"]);
  expect(await cell(page, 0, 2)).toContain("1.00");
});

test("a paste of read-only cells only has nothing to tell the page", async ({ page }) => {
  await open(page, "?readonly");
  await focusCell(page, 0, 2);
  await paste(page, "500\n600\n");
  await expect.poll(() => summary(page)).toBe("0 rows, price is read-only");
  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
  expect(await summary(page)).toBeNull();
});

// A list is picked from the page's choices, not read from text: the paste says so and waits.
test("a list column is not written from the clipboard", async ({ page }) => {
  await open(page, "?list");
  await focusCell(page, 0, 5);
  await paste(page, "a\n");
  await expect.poll(() => summary(page)).toBe("0 rows, 1 value not readable");
  await page.keyboard.press("Enter");
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
});

test("a paste while filtered lands on the filtered rows", async ({ page }) => {
  await open(page);
  await shadow(page, (root) => {
    const input = root.querySelector('input[data-col="1"]');
    input.value = "Item 3";
    input.focus();
  });
  await page.keyboard.press("Enter");
  await expect.poll(() => cell(page, 1, 1)).toBe("Item 30");
  await focusCell(page, 0, 1);
  await paste(page, "Only\n");
  await expect.poll(() => summary(page)).toBe("1 row");
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes).toEqual([expect.objectContaining({ key: 3, row: 0, column: "name", value: "Only", previous: "Item 3" })]);
});

test("a grouped grid leaves the paste to the browser", async ({ page }) => {
  await open(page, "?group");
  // Open the group and stand on a record in it: a cell a paste could land on.
  await focusCell(page, 0, 0);
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowDown");
  expect(await shadow(page, (root) => root.activeElement?.closest("tr")?.getAttribute("aria-expanded"))).toBeNull();
  expect(await shadow(page, (root) => root.activeElement?.tagName)).toBe("TD");
  const prevented = await page.evaluate(() => {
    const data = new DataTransfer();
    data.setData("text/plain", "x\ty\n");
    const event = new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true, composed: true });
    document.querySelector("opengrid-grid").shadowRoot.activeElement.dispatchEvent(event);
    return event.defaultPrevented;
  });
  expect(prevented).toBe(false);
  expect(await summary(page)).toBeNull();
});

test("a preview does not add to the queries the footer counts", async ({ page }) => {
  await open(page);
  const footer = () => shadow(page, (root) => root.querySelector('[part="source"]').textContent);
  const before = await footer();
  expect(before).not.toBe("");
  await focusCell(page, 0, 1);
  await paste(page, "A\nB\n");
  await expect.poll(() => summary(page)).toBe("2 rows");
  expect(await footer()).toBe(before);
});

test("a result for another sort drops the preview, and an answer that comes too late shows none", async ({ page }) => {
  await open(page);
  await focusCell(page, 0, 1);
  await paste(page, "A\nB\n");
  await expect.poll(() => summary(page)).toBe("2 rows");

  // The reader sorts: the positions the preview names hold other records.
  await shadow(page, (root) => root.querySelector('th[data-col="1"]').focus());
  await page.keyboard.press("Enter");
  await expect.poll(() => summary(page)).toBeNull();
  expect(await status(page)).toContain("Paste discarded");

  // An answer for the rows of the old order lands after the sort's.
  await page.evaluate(() => (window.__hold = true));
  await focusCell(page, 0, 1);
  await paste(page, "C\nD\n");
  await expect.poll(() => page.evaluate(() => window.__held.length)).toBe(1);
  await shadow(page, (root) => root.querySelector('th[data-col="1"]').focus());
  await page.keyboard.press("Enter");
  await expect.poll(() => page.evaluate(() => window.__held.length)).toBe(2);
  await page.evaluate(() => window.__release(1));
  await expect.poll(() => status(page)).not.toContain("Loading");
  await page.evaluate(() => window.__release(0));
  await expect.poll(() => status(page)).toContain("Paste discarded");
  expect(await summary(page)).toBeNull();
  expect(await page.evaluate(() => window.__pasted)).toHaveLength(0);
});

// Issue #653: in a grid of fixed height the preview must not take the room of the
// data rows, nor leave the status line over the last one.

test("a preview in a fixed-height grid leaves the rows and the status line uncovered", async ({ page }) => {
  await open(page);
  const geometry = () =>
    shadow(page, (root) => {
      const box = (part) => root.querySelector(`[part="${part}"]`)?.getBoundingClientRect();
      const host = root.host.getBoundingClientRect();
      const viewport = box("viewport");
      const rows = [...root.querySelectorAll("tbody tr")].map((tr) => tr.getBoundingClientRect());
      const visible = rows.filter((row) => row.bottom > viewport.top && row.top < viewport.bottom);
      return {
        hostHeight: host.height,
        viewportHeight: viewport.height,
        status: box("status")?.top,
        viewportBottom: viewport.bottom,
        panel: box("paste-preview") ? { top: box("paste-preview").top, bottom: box("paste-preview").bottom } : null,
        hostBottom: host.bottom,
        lastVisible: Math.min(Math.max(...visible.map((row) => row.bottom)), viewport.bottom),
      };
    });
  const before = await geometry();
  await focusCell(page, 0, 1);
  await paste(page, block(30, (i) => [`New ${i + 1}`, "1,00", String(i), "n"]));
  await expect.poll(() => summary(page)).toBe("30 rows");
  const open_ = await geometry();
  // The data rows keep their room, the status line sits under them, and the
  // preview is inside the grid, which has grown by it.
  expect(open_.viewportHeight).toBeGreaterThanOrEqual(before.viewportHeight);
  expect(open_.status).toBeGreaterThanOrEqual(open_.viewportBottom);
  expect(open_.panel.bottom).toBeLessThanOrEqual(open_.hostBottom + 0.5);
  expect(open_.hostHeight).toBeGreaterThan(before.hostHeight);

  // Closed again, the grid is as high as the page made it.
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await geometry()).hostHeight).toBe(before.hostHeight);
  expect((await geometry()).viewportHeight).toBe(before.viewportHeight);
});

// Issue #652: a page that refuses several pasted rows marks each of them; every
// one stays in the grid, in the error state.

const addedRows = (page) =>
  shadow(page, (root) =>
    [...root.querySelectorAll("tbody tr[data-added]")]
      // The pool is not in the order of the rows.
      .sort((a, b) => a.getAttribute("aria-rowindex") - b.getAttribute("aria-rowindex"))
      .map((tr) => ({
        added: tr.getAttribute("data-added"),
        name: tr.querySelector('td[data-col="1"]')?.textContent ?? null,
      })));

for (const count of [2, 3]) {
  test(`${count} pasted rows the page refuses all stay, marked as errors`, async ({ page }) => {
    await open(page, "?add");
    await page.evaluate(() => {
      document.addEventListener("opengrid-paste", (event) => {
        for (const row of event.detail.added) {
          window.__module.set_row_state(document.querySelector("opengrid-grid"), row.provisionalKey, "error", `Refused ${row.values.name}.`);
        }
      });
    });
    // The block starts in the new row: every row of it is added.
    await focusCell(page, 0, 1);
    await page.keyboard.press("Control+End");
    await expect.poll(() => activeAt(page)).toBe("40:4");
    await page.keyboard.press("Home");
    await expect.poll(() => activeAt(page)).toBe("40:0");
    await paste(page, block(count, (i) => [String(40 + i), `Late ${i}`, "2,00", "7"]));
    await expect.poll(() => summary(page)).toBe(`${count} rows`);
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await addedRows(page)).length).toBe(count);
    expect((await addedRows(page)).map((row) => row.added)).toEqual(Array(count).fill("error"));
    expect((await addedRows(page)).map((row) => row.name)).toEqual(Array.from({ length: count }, (_, i) => `Late ${i}`));
    // The focus has moved on to the fresh new row below them.
    expect(await activeAt(page)).toBe(`${40 + count}:0`);
  });
}

// Issue #651: the header a spreadsheet copies along is not data.

test("a first row of column titles is read as titles, left out, and the rest lands at the focused cell", async ({ page }) => {
  await open(page, "?titled");
  await focusCell(page, 2, 1);
  // A title and a field name, in any case and with spaces around them.
  await paste(page, "teacher\t PRICE \nA\t1,5\nB\t2,5\n");
  await expect.poll(() => summary(page)).toBe("2 rows, first row read as titles, not pasted");
  expect(await status(page)).toContain("first row read as titles");
  const results = await new AxeBuilder({ page }).analyze();
  expect(results.violations).toEqual([]);

  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes).toHaveLength(4);
  // The data starts where the focus was, not one row below it.
  expect(pasted.changes[0]).toMatchObject({ row: 2, column: "name", value: "A" });
  expect(pasted.changes[3]).toMatchObject({ row: 3, column: "price", value: "2.50" });
});

test("the preview offers the first row as data after all, by keyboard, and says so", async ({ page }) => {
  await open(page);
  await focusCell(page, 2, 1);
  await paste(page, "name\nA\n");
  await expect.poll(() => summary(page)).toBe("1 row, first row read as titles, not pasted");
  const button = '[part="paste-preview"] [part="paste-titles"]';
  expect(await shadow(page, (root, sel) => root.querySelector(sel)?.textContent, button)).toBe("Paste first row as data");

  // Reachable by Tab: the preview has the focus, then its scroller, Paste, Discard, this button.
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  expect(await shadow(page, (root) => root.activeElement?.getAttribute("part"))).toBe("paste-titles");
  await page.keyboard.press("Enter");
  await expect.poll(() => summary(page)).toBe("2 rows");
  expect(await status(page)).toContain("2 rows");
  expect(await shadow(page, (root, sel) => root.querySelector(sel), button)).toBeNull();

  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes).toHaveLength(2);
  expect(pasted.changes[0]).toMatchObject({ row: 2, column: "name", value: "name" });
  expect(pasted.changes[1]).toMatchObject({ row: 3, column: "name", value: "A" });
});

test("a first row that is data keeps the block whole, and one cell off the titles makes it data", async ({ page }) => {
  await open(page);
  await focusCell(page, 2, 1);
  await paste(page, "name\t5\nA\t6\n");
  await expect.poll(() => summary(page)).toBe("2 rows");
  expect(await shadow(page, (root) => root.querySelector('[part="paste-titles"]'))).toBeNull();
  await page.keyboard.press("Escape");

  // A single row is data too: nothing would be left to paste.
  await focusCell(page, 2, 1);
  await paste(page, "name\n");
  await expect.poll(() => summary(page)).toBe("1 row");
  await page.keyboard.press("Enter");
  const [pasted] = await page.evaluate(() => window.__pasted);
  expect(pasted.changes[0]).toMatchObject({ row: 2, column: "name", value: "name" });
});
