import { test, expect } from "@playwright/test";

// Where the focus is after a pivot has drawn itself anew (issue #752), what it
// says about options it does not take (issue #754), and an answer that does not
// add up (issue #753). Over the local engine: no server.

const inside = (page, fn, arg) =>
  page.evaluate(
    ([source, arg]) => {
      const root = document.querySelector("opengrid-pivot").shadowRoot;
      return new Function("root", "arg", `return (${source})(root, arg)`)(root, arg);
    },
    [fn.toString(), arg],
  );

const state = (page) => inside(page, (root) => root.querySelector('[part="status"]').getAttribute("data-state"));
const said = (page) => inside(page, (root) => root.querySelector('[part="status"]').textContent);

/** The attribute the focused control of the pivot is known by, or null. */
const focused = (page, key) => inside(page, (root, key) => root.activeElement?.getAttribute(key) ?? null, key);

/**
 * The pivot of the calculated measures, with an input beside it, over a
 * provider whose answers wait while `__hold` is set, until `__release()`.
 */
async function open(page) {
  await page.goto("/tests/e2e/fixtures/pivot-calculated.html");
  await page.waitForFunction(() => window.__ready === true);
  await page.evaluate(async () => {
    const { createLocalProvider } = await import("/packages/opengrid/loader.js");
    const { Engine } = await import("/examples/engine-demo/pkg/opengrid_wasm.js");
    const real = createLocalProvider(new Engine());
    await real.loadRows(
      "sales",
      [
        { zone: '19" Monitor', region: "N", year: 2024, units: 1 },
        { zone: '19" Monitor', region: "S", year: 2024, units: 2 },
        { zone: "C:\\Data", region: "N", year: 2024, units: 3 },
        { zone: "C:\\Data", region: "S", year: 2024, units: 4 },
      ],
      JSON.stringify({
        fields: [
          { name: "zone", type: "utf8", nullable: false },
          { name: "region", type: "utf8", nullable: false },
          { name: "year", type: "int64", nullable: false },
          { name: "units", type: "int64", nullable: true },
        ],
      }),
    );
    const waiting = [];
    window.__hold = false;
    window.__release = () => {
      window.__hold = false;
      for (const go of waiting.splice(0)) go();
    };
    const held = (ask) =>
      new Promise((resolve, reject) => {
        const go = () => Promise.resolve().then(ask).then(resolve, reject);
        if (window.__hold) waiting.push(go);
        else go();
      });
    window.__provider = {
      execute: (query, mode) => held(() => real.execute(query, mode)),
      pivot: (query, mode) => held(() => real.pivot(query, mode)),
    };
    window.__opengridModule.set_provider(document.querySelector("opengrid-pivot"), window.__provider);
    const input = document.createElement("input");
    input.id = "beside";
    input.setAttribute("aria-label", "Beside");
    document.querySelector("main").append(input);
  });
  await expect.poll(() => inside(page, (root) => root.querySelector("tbody")?.textContent ?? "")).toContain("Monitor");
}

const ready = (page) => expect.poll(() => state(page)).toBe("ready");
const reload = (page) =>
  page.evaluate(() => window.__opengridModule.set_formats(document.querySelector("opengrid-pivot"), {}));

test("the focus stays on a fold button whose group holds a quote or a backslash", async ({ page }) => {
  await open(page);
  for (const name of ['19" Monitor', "C:\\Data"]) {
    const path = JSON.stringify([name]);
    await inside(
      page,
      (root, path) =>
        [...root.querySelectorAll('button[part="group-toggle"]')]
          .find((button) => button.getAttribute("data-path") === path)
          .focus(),
      path,
    );
    await page.keyboard.press("Enter");
    await expect.poll(() => inside(page, (root) => root.activeElement?.getAttribute("aria-expanded") ?? null)).toBe("false");
    expect(await focused(page, "data-path")).toBe(path);
  }
});

test("a reload the reader did not ask for gives a control of the table its focus back", async ({ page }) => {
  await open(page);
  await inside(page, (root) => root.querySelector('button[data-sort-field="zone"]').focus());
  await page.evaluate(() => (window.__hold = true));
  await reload(page);
  expect(await state(page)).toBe("loading");
  expect(await focused(page, "data-sort-field")).toBeNull();
  await page.evaluate(() => window.__release());
  await ready(page);
  await expect.poll(() => focused(page, "data-sort-field")).toBe("zone");
});

test("a reader who went on while the answer was on its way is not fetched back", async ({ page }) => {
  await open(page);
  await inside(page, (root) => root.querySelector('button[data-sort-field="zone"]').focus());
  await page.evaluate(() => (window.__hold = true));
  await page.keyboard.press("Enter");
  expect(await state(page)).toBe("loading");
  await page.locator("#beside").focus();
  await page.evaluate(() => window.__release());
  await ready(page);
  await page.waitForTimeout(100);
  await expect(page.locator("#beside")).toBeFocused();

  // Nor inside the pivot, to a control the redraw keeps.
  await inside(page, (root) => root.querySelector('button[data-sort-field="zone"]').focus());
  await page.evaluate(() => (window.__hold = true));
  await page.keyboard.press("Enter");
  await inside(page, (root) => root.querySelector('button[data-add="rows"]').focus());
  await page.evaluate(() => window.__release());
  await ready(page);
  await page.waitForTimeout(100);
  expect(await focused(page, "data-add")).toBe("rows");
});

test("picking what is set already leaves nothing behind that takes the focus later", async ({ page }) => {
  await open(page);
  await inside(page, (root) => root.querySelector('button[data-calc="sold"]').focus());
  await page.keyboard.press("Enter");
  await inside(page, (root) => root.querySelector('[part="field-menu"] [aria-checked="true"]').focus());
  await page.keyboard.press("Enter");
  expect(await focused(page, "data-calc")).toBe("sold");
  await inside(page, (root) => root.activeElement.blur());
  await reload(page);
  await ready(page);
  await page.waitForTimeout(100);
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
});

test("every option a pivot does not take is named", async ({ page }) => {
  await open(page);
  const options = {
    width: 120,
    align: "end",
    mono: true,
    emphasis: true,
    muted: true,
    aggregate: "sum",
    facet: "list",
    readonly: true,
    editable: true,
    pin: "start",
    pinNarrow: "none",
    lookup: { N: "North" },
    band: "Place",
    caseSensitive: true,
    newValue: "N",
  };
  for (const [option, value] of Object.entries(options)) {
    await page.evaluate(
      ([option, value]) =>
        window.__opengridModule.set_columns(document.querySelector("opengrid-pivot"), { region: { [option]: value } }),
      [option, value],
    );
    await expect.poll(() => said(page), option).toContain(`region: a pivot takes a title, not ${option}`);
  }
  // A title is taken, and `scale` is ignored, as documented.
  await page.evaluate(() =>
    window.__opengridModule.set_columns(document.querySelector("opengrid-pivot"), { region: { title: "Area", scale: 2 } }),
  );
  await ready(page);
});

test("an answer that does not add up is said, and the elements go on working", async ({ page }) => {
  await open(page);
  const header = { path: [2024], measure: "sold" };
  const cells = (count) => ({ columns: Array.from({ length: count }, () => ({ values: ["A"] })) });
  const answers = {
    "columns of cells": { row_dimensions: ["zone"], columns: [header], levels: [1], result: cells(1) },
    "row of level 2": { row_dimensions: ["zone"], columns: [header], levels: [2], result: cells(2) },
    "different lengths": {
      row_dimensions: ["zone"],
      columns: [header, { path: [], measure: "sold" }],
      levels: [1],
      result: cells(3),
    },
  };
  for (const [sentence, answer] of Object.entries(answers)) {
    await page.evaluate((answer) => {
      window.__opengridModule.set_provider(document.querySelector("opengrid-pivot"), {
        execute: async () => JSON.stringify(answer),
        pivot: async () => JSON.stringify(answer),
      });
    }, answer);
    await expect.poll(() => said(page), sentence).toContain(sentence);
    expect(await state(page)).toBe("error");
  }
  await page.evaluate(() =>
    window.__opengridModule.set_provider(document.querySelector("opengrid-pivot"), window.__provider),
  );
  await ready(page);
  expect(await inside(page, (root) => root.querySelector("tbody").textContent)).toContain("Monitor");
});
