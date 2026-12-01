import { test, expect } from "@playwright/test";
import { shadow, status } from "./helpers.js";

// Text filters ignore case unless the page asks otherwise (issue #625): the
// attribute `filter-case-sensitive` for the grid, `caseSensitive` for a column
// (which leads, either way). The fixture has 200 orders; 52 are to `DE`, and
// free text over all its text columns finds 65 rows for `de`.

const field = (page) => page.locator('opengrid-grid input[data-col="2"]');

const operators = (page) =>
  shadow(page, (root) => {
    const button = root.querySelector('[part="filter-operator"][data-col="2"]');
    return {
      op: button.getAttribute("data-op"),
      name: button.getAttribute("aria-label"),
      first: root.querySelector('[part="filter-operator"][data-col="2"]').getAttribute("data-ops")?.split(" ").slice(0, 4),
    };
  });

const open = async (page, { attribute = false, columns } = {}) => {
  await page.goto("/tests/e2e/fixtures/grid-search.html");
  await page.waitForFunction(() => window.__opengridReady && window.__opengridModule);
  await expect.poll(() => status(page)).toBe("200 matches");
  await page.evaluate(
    ({ attribute, columns }) => {
      const grid = document.querySelector("opengrid-grid");
      if (columns) {
        window.__opengridModule.set_columns(grid, columns);
      }
      if (attribute) {
        grid.setAttribute("filter-case-sensitive", "");
      }
    },
    { attribute, columns },
  );
  await expect.poll(() => status(page)).toBe("200 matches");
};

const apply = async (page, text) => {
  await field(page).click();
  await field(page).fill(text);
  await page.keyboard.press("Enter");
};

test("without a word from the page, a text filter ignores case and leads with the plain operator", async ({ page }) => {
  await open(page);
  expect(await operators(page)).toEqual({
    op: "icontains",
    name: "country operator: contains",
    first: ["icontains", "istarts_with", "contains", "starts_with"],
  });
  await apply(page, "de");
  await expect.poll(() => status(page)).toBe("52 matches");
});

test("filter-case-sensitive: the exact operator leads, says so, and the capitals count", async ({ page }) => {
  await open(page, { attribute: true });
  expect(await operators(page)).toEqual({
    op: "contains",
    name: "country operator: contains (match case)",
    first: ["contains", "starts_with", "icontains", "istarts_with"],
  });
  await apply(page, "de");
  await expect.poll(() => status(page)).toBe("No matches");
  await apply(page, "DE");
  await expect.poll(() => status(page)).toBe("52 matches");
});

test("a column's caseSensitive leads over the grid, in both directions", async ({ page }) => {
  await open(page, { attribute: true, columns: { country: { caseSensitive: false } } });
  expect((await operators(page)).op).toBe("icontains");
  await apply(page, "de");
  await expect.poll(() => status(page)).toBe("52 matches");
});

test("a column that says caseSensitive is exact in a grid that ignores case", async ({ page }) => {
  await open(page, { columns: { country: { caseSensitive: true } } });
  expect((await operators(page)).op).toBe("contains");
  await apply(page, "de");
  await expect.poll(() => status(page)).toBe("No matches");
});

test("a filter that is already written keeps its operator", async ({ page }) => {
  // An exact grid, and a filter that says `icontains`: it still ignores case.
  await open(page, { attribute: true });
  await page.evaluate(() =>
    document
      .querySelector("opengrid-grid")
      .setAttribute("filter", JSON.stringify({ field: "country", op: "icontains", value: "de" })),
  );
  await expect.poll(() => status(page)).toBe("52 matches");
});

test.describe("the search field", () => {
  const search = async (page, attribute) => {
    await open(page, { attribute });
    await page.evaluate(() =>
      document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-input"]').focus(),
    );
  };
  const find = async (page, text) => {
    await page.keyboard.type(text);
    await page.keyboard.press("Enter");
  };
  // `Escape` in the field empties it and the search. With no rows left the focus has
  // moved on, so the field is focused again first.
  const clear = async (page) => {
    await page.evaluate(() =>
      document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-input"]').focus(),
    );
    await page.keyboard.press("Escape");
    await expect.poll(() => status(page)).toBe("200 matches");
  };

  test("free text and `~` ignore case by default", async ({ page }) => {
    await search(page, false);
    await find(page, "de");
    await expect.poll(() => status(page)).toBe("65 matches");
    await clear(page);
    await find(page, "country ~ de");
    await expect.poll(() => status(page)).toBe("52 matches");
  });

  // One search to a page: after a search that finds nothing the focus has left the field.
  const exact = (text, expected) =>
    test(`with filter-case-sensitive, \`${text}\` is exact: ${expected}`, async ({ page }) => {
      await search(page, true);
      await find(page, text);
      await expect.poll(() => status(page)).toBe(expected);
    });
  exact("de", "No matches");
  exact("DE", "52 matches");
  exact("country ~ de", "No matches");
  exact("country ~ DE", "52 matches");
});
