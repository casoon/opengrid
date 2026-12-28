import { test, expect } from "@playwright/test";
import { shadow, status } from "./helpers.js";

// A click on a column header sorts (issue #561): the pointer path to what
// Enter does, `Shift` adds a key. Real mouse clicks, not `element.click()`.

async function open(page) {
  await page.goto("/tests/e2e/fixtures/grid-actions.html");
  await page.waitForFunction(() => window.__ready === true);
  await expect(page.locator("opengrid-grid tbody tr").first()).toBeVisible();
}

const header = (page, name) => page.locator("opengrid-grid").getByRole("columnheader", { name, exact: false });

const sorts = (page) =>
  shadow(page, (root) =>
    Object.fromEntries(
      [...root.querySelectorAll('thead th[part="header"]')].map((th) => [
        th.querySelector("span").textContent.trim(),
        th.getAttribute("aria-sort"),
      ]),
    ));

test("a click sorts ascending, then descending, then back to the first column", async ({ page }) => {
  await open(page);
  await header(page, "Customer").click();
  expect(await sorts(page)).toMatchObject({ customer: "ascending", id: "none" });
  await header(page, "Customer").click();
  expect(await sorts(page)).toMatchObject({ customer: "descending" });
  await header(page, "Customer").click();
  expect(await sorts(page)).toMatchObject({ customer: "none", id: "ascending" });
});

test("Shift+click adds a second key", async ({ page }) => {
  await open(page);
  await header(page, "Customer").click();
  await header(page, "Amount").click({ modifiers: ["Shift"] });
  // The second key shows its rank; `aria-sort` names the primary one.
  const ranks = await shadow(page, (root) =>
    [...root.querySelectorAll('thead th[part="header"] [part="sort-index"]')].map((mark) => mark.textContent));
  expect(ranks.filter((rank) => rank !== "")).toEqual(["1", "2"]);
});

test("a click on an action's header sorts nothing", async ({ page }) => {
  await open(page);
  await header(page, "Open").click();
  expect(await sorts(page)).toMatchObject({ id: "ascending" });
});

// Header affordances (issue #570).

test("a header shows the pointer cursor, and a cut-off label gets its title on hover", async ({ page }) => {
  await open(page);
  const cursor = await shadow(page, (root) => getComputedStyle(root.querySelector('thead th[part="header"]')).cursor);
  expect(cursor).toBe("pointer");

  const label = (page) => shadow(page, (root) => root.querySelector('thead th[data-col="1"] > span').getAttribute("title"));
  await shadow(page, (root) => (root.querySelector('thead th[data-col="1"] > span').style.maxWidth = "14px"));
  await header(page, "customer").hover();
  expect(await label(page)).toBe("customer");

  await shadow(page, (root) => (root.querySelector('thead th[data-col="1"] > span').style.maxWidth = "none"));
  await header(page, "amount").hover();
  await header(page, "customer").hover();
  expect(await label(page)).toBeNull();
});

// Resize by dragging the edge of a header (issue #563).

const widthOf = (page, col) =>
  shadow(page, (root, col) => Math.round(root.querySelector(`thead th[data-col="${col}"]`).getBoundingClientRect().width), col);

// The edge of a header: a few pixels in from its end, where a mouse finds it.
async function edgePoint(page, col) {
  const box = await page.locator(`opengrid-grid thead th[data-col="${col}"]`).boundingBox();
  return { x: box.x + box.width - 3, y: box.y + box.height / 2 };
}

async function dragEdge(page, col, by) {
  const { x, y } = await edgePoint(page, col);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + by / 2, y, { steps: 3 });
  await page.mouse.move(x + by, y, { steps: 3 });
  await page.mouse.up();
}

test("dragging the edge of a header changes the column's width and does not sort", async ({ page }, testInfo) => {
  // On the 480 px page the columns share what the table leaves them, so a
  // width does not grow by what the pointer moved; the drag is checked wide.
  test.skip(testInfo.project.name === "narrow", "the columns share the width there");
  await open(page);
  const before = await widthOf(page, 1);
  await dragEdge(page, 1, 60);
  // The measured width is a fraction of a pixel, the drag whole ones.
  expect(Math.abs((await widthOf(page, 1)) - (before + 60))).toBeLessThanOrEqual(1);
  expect(await sorts(page)).toMatchObject({ id: "ascending", customer: "none" });
  expect(await status(page)).toContain("customer");

  await dragEdge(page, 1, -40);
  expect(Math.abs((await widthOf(page, 1)) - (before + 20))).toBeLessThanOrEqual(2);
});

test("a column cannot be dragged narrower than the least it is allowed", async ({ page }, testInfo) => {
  test.skip(testInfo.project.name === "narrow", "the columns share the width there");
  await open(page);
  const before = await widthOf(page, 1);
  await dragEdge(page, 1, -2000);
  const after = await widthOf(page, 1);
  expect(after).toBeLessThan(before);
  expect(after).toBeGreaterThanOrEqual(24);
});

test("the cursor says the edge drags, and a click on the edge does not sort", async ({ page }) => {
  await open(page);
  const { x, y } = await edgePoint(page, 1);
  await page.mouse.move(x, y);
  expect(await shadow(page, (root) => getComputedStyle(root.querySelector('thead th[data-col="1"]')).cursor)).toBe("col-resize");
  await page.mouse.click(x, y);
  expect(await sorts(page)).toMatchObject({ id: "ascending", customer: "none" });
  // Off the edge it is the plain header again.
  await page.mouse.move(x - 40, y);
  expect(await shadow(page, (root) => getComputedStyle(root.querySelector('thead th[data-col="1"]')).cursor)).not.toBe("col-resize");
});

// Autosize by a double-click on the edge (issue #564).

test("a double-click on the edge fits the column to what it shows", async ({ page }, testInfo) => {
  test.skip(testInfo.project.name === "narrow", "the columns share the width there");
  await open(page);
  await dragEdge(page, 1, 200);
  const wide = await widthOf(page, 1);
  const { x, y } = await edgePoint(page, 1);
  await page.mouse.dblclick(x, y);
  const fitted = await widthOf(page, 1);
  // Back from the wide to what the values need — never under the least a
  // header keeps (its name, its marks and its menu button).
  expect(fitted).toBeLessThan(wide - 60);
  const need = await shadow(page, (root) => {
    const range = document.createRange();
    return Math.max(...[...root.querySelectorAll('td[data-col="1"]')].map((td) => {
      range.selectNodeContents(td);
      return range.getBoundingClientRect().width;
    }));
  });
  expect(fitted).toBeGreaterThanOrEqual(Math.floor(need));
  // Neither of the two clicks sorted.
  expect(await sorts(page)).toMatchObject({ id: "ascending", customer: "none" });
});

// Reorder by dragging a header (issue #565).

const order = (page) =>
  shadow(page, (root) => [...root.querySelectorAll('thead th[part="header"]')].map((th) => th.querySelector("span").textContent.trim()));

async function dragHeader(page, from, to) {
  const a = await page.locator(`opengrid-grid thead th[data-col="${from}"]`).boundingBox();
  const b = await page.locator(`opengrid-grid thead th[data-col="${to}"]`).boundingBox();
  const y = a.y + a.height / 2;
  await page.mouse.move(a.x + a.width / 2 - 10, y);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2, y, { steps: 6 });
  await page.mouse.up();
}

test("dragging a header onto another moves the column and does not sort", async ({ page }, testInfo) => {
  await open(page);
  expect(await order(page)).toEqual(["id", "customer", "amount", "qty"]);
  await dragHeader(page, 1, 3);
  await expect.poll(() => order(page)).toEqual(["id", "amount", "qty", "customer"]);
  expect(await status(page)).toContain("customer");
  expect(await sorts(page)).toMatchObject({ id: "ascending", customer: "none" });
  // Back past the others to the first place — on the 480 px page the first
  // column is pinned, and a column stops at the end of its run, as for the keys.
  await dragHeader(page, 3, 0);
  await expect
    .poll(() => order(page))
    .toEqual(testInfo.project.name === "narrow" ? ["id", "customer", "amount", "qty"] : ["customer", "id", "amount", "qty"]);
});

test("a drag the browser cancels leaves the column where it was (issue #749)", async ({ page }) => {
  await open(page);
  const a = await page.locator('opengrid-grid thead th[data-col="1"]').boundingBox();
  const b = await page.locator('opengrid-grid thead th[data-col="3"]').boundingBox();
  const y = a.y + a.height / 2;
  await page.mouse.move(a.x + a.width / 2 - 10, y);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2, y, { steps: 6 });
  const marks = () => shadow(page, (root) => root.querySelectorAll("[data-drop], [data-moving]").length);
  expect(await marks()).toBe(2);
  await shadow(page, (root) => {
    const pointer = { pointerId: 1, pointerType: "mouse", isPrimary: true, bubbles: true, composed: true };
    root.querySelector('th[data-col="1"]').dispatchEvent(new PointerEvent("pointercancel", pointer));
  });
  expect(await marks()).toBe(0);
  await page.mouse.up();
  await page.waitForTimeout(100);
  expect(await order(page)).toEqual(["id", "customer", "amount", "qty"]);
  // Nothing is left of it: the next drag is one of its own.
  await dragHeader(page, 1, 3);
  await expect.poll(() => order(page)).toEqual(["id", "amount", "qty", "customer"]);
});

test("a press on a header that goes nowhere still sorts", async ({ page }) => {
  await open(page);
  await header(page, "amount").click();
  expect(await order(page)).toEqual(["id", "customer", "amount", "qty"]);
  expect(await sorts(page)).toMatchObject({ amount: "ascending" });
});
