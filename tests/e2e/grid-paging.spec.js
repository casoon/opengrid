import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";

// Pagination (plan point 38): the *other* mode, not an addition to
// virtualization. With `page-size` the grid shows exactly one page, nothing
// scrolls, and `aria-rowcount` counts what is there — a screen reader reads the
// page, not a promise about the rest.

async function facts(page) {
  return page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    const pager = root.querySelector('[part="pager"]');
    const viewport = root.querySelector('[part="viewport"]');
    return {
      rows: root.querySelectorAll("tbody tr[aria-rowindex]").length,
      rowcount: root.querySelector("table").getAttribute("aria-rowcount"),
      rowindexes: [...root.querySelectorAll("tbody tr[aria-rowindex]")].map((tr) =>
        tr.getAttribute("aria-rowindex"),
      ),
      ids: [...root.querySelectorAll('tbody td[data-col="0"]')].map((td) => td.textContent),
      pagerHidden: pager.hasAttribute("hidden"),
      label: root.querySelector('[part="page-label"]')?.textContent ?? null,
      disabled: ["page-first", "page-previous", "page-next", "page-last"].map((part) =>
        root.querySelector(`[part="${part}"]`).hasAttribute("disabled"),
      ),
      status: root.querySelector('[part="status"]').textContent,
      // The sizer is what virtualization inflates to the whole result; while
      // paging it is the page.
      sizer: root.querySelector("tbody").getBoundingClientRect().height,
      viewportHeight: viewport.clientHeight,
    };
  });
}

async function click(page, part) {
  await page.evaluate((part) => {
    document.querySelector("opengrid-grid").shadowRoot.querySelector(`[part="${part}"]`).click();
  }, part);
}

async function open(page, url = "/tests/e2e/fixtures/grid-paged.html") {
  await page.goto(url);
  // The fixtures signal readiness differently; the rows are the honest signal.
  await page.waitForFunction(() => document.querySelector("opengrid-grid")?.shadowRoot);
  await expect(page.locator("opengrid-grid tbody tr").first()).toBeVisible();
}

test("a page is the whole table, and it says so", async ({ page }) => {
  await open(page);
  const seen = await facts(page);

  expect(seen.rows).toBe(5);
  // `aria-rowcount` counts the page plus the header — what is in the DOM.
  expect(seen.rowcount).toBe("6");
  expect(seen.rowindexes).toEqual(["2", "3", "4", "5", "6"]);
  expect(seen.pagerHidden).toBe(false);
  expect(seen.label).toBe("Page 1 of 12");
  // The total belongs in the status line, where the whole result is reported.
  expect(seen.status).toContain("60 matches");
  // The sizer is the **page**, not the result: 5 rows at 32px, not 60.
  expect(seen.sizer).toBeLessThan(200);
  // On the first page there is no way back, and the button says so.
  expect(seen.disabled).toEqual([true, true, false, false]);
});

test("paging moves through the result and back", async ({ page }) => {
  await open(page);
  const first = (await facts(page)).ids;

  await click(page, "page-next");
  await expect.poll(async () => (await facts(page)).label).toBe("Page 2 of 12");
  const second = (await facts(page)).ids;
  expect(second).not.toEqual(first);
  expect((await facts(page)).rowindexes).toEqual(["2", "3", "4", "5", "6"]);

  await click(page, "page-last");
  await expect.poll(async () => (await facts(page)).label).toBe("Page 12 of 12");
  expect((await facts(page)).disabled).toEqual([false, false, true, true]);

  await click(page, "page-first");
  await expect.poll(async () => (await facts(page)).ids).toEqual(first);
});

test("the focus lands on the new page, not in the void", async ({ page }) => {
  await open(page);
  await click(page, "page-next");
  await expect.poll(async () => (await facts(page)).label).toBe("Page 2 of 12");

  const focused = await page.evaluate(() => {
    const active = document.querySelector("opengrid-grid").shadowRoot.activeElement;
    return active ? { tag: active.tagName, row: active.getAttribute("data-row") } : null;
  });
  expect(focused).toEqual({ tag: "TD", row: "5" });
});

test("paging is reachable with the keyboard alone", async ({ page }) => {
  await open(page);
  await page.evaluate(() =>
    document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="page-next"]').focus(),
  );
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await facts(page)).label).toBe("Page 2 of 12");
});

test("without page-size nothing is paged", async ({ page }) => {
  await open(page, "/tests/e2e/fixtures/grid-long.html");
  const seen = await page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    return {
      pagerHidden: root.querySelector('[part="pager"]').hasAttribute("hidden"),
      rowcount: root.querySelector("table").getAttribute("aria-rowcount"),
    };
  });
  expect(seen.pagerHidden).toBe(true);
  // Virtualizing: the count is the whole result, because the window promises
  // to reach all of it.
  expect(Number(seen.rowcount)).toBeGreaterThan(11);
});

test("has no axe violations", async ({ page }) => {
  await open(page);
  const results = await new AxeBuilder({ page }).analyze();
  expect(results.violations).toEqual([]);
});

test("the pager sits in the footer, below the rows it pages, and its buttons say what they do", async ({ page }) => {
  // Issue #75: it stood between the filter row and the header, in the
  // browser's own buttons.
  await open(page);
  const pager = await page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    const pager = root.querySelector('[part="pager"]');
    const footer = root.querySelector('[part="footer"]');
    const viewport = root.querySelector('[part="viewport"]');
    return {
      inFooter: pager.parentElement === footer,
      belowRows: pager.getBoundingClientRect().top >= viewport.getBoundingClientRect().bottom - 1,
      between: [...footer.children].map((child) => child.getAttribute("part")),
      buttons: ["page-first", "page-previous", "page-next", "page-last"].map((part) => {
        const button = root.querySelector(`[part="${part}"]`);
        return [button.textContent, button.getAttribute("aria-label"), getComputedStyle(button).borderTopWidth];
      }),
      size: root.querySelector('[part="page-next"]').getBoundingClientRect().height,
    };
  });
  expect(pager.inFooter).toBe(true);
  expect(pager.belowRows).toBe(true);
  expect(pager.between).toEqual(["status", "position", "edit-hint", "pager", "source"]);
  expect(pager.buttons).toEqual([
    ["«", "First page", "0px"],
    ["‹", "Previous page", "0px"],
    ["›", "Next page", "0px"],
    ["»", "Last page", "0px"],
  ]);
  expect(pager.size).toBeGreaterThanOrEqual(24);
});

// Issue #539: the row pool is part of the skeleton, and a `page-size` that
// comes after it was built changes how many rows the pool holds. Without a new
// skeleton the page drew in the old pool: empty rows that still carried an
// `aria-rowindex`, or a page cut to the old size.
test("a page-size set after the element is defined draws exactly the page", async ({ page }) => {
  await open(page, "/tests/e2e/fixtures/grid-paged-late.html");
  await expect.poll(async () => (await facts(page)).label).toBe("Page 1 of 12");
  const seen = await facts(page);
  expect(seen.rows).toBe(5);
  expect(seen.rowcount).toBe("6");
  expect(seen.rowindexes).toEqual(["2", "3", "4", "5", "6"]);
});

test("a page-size changed after the rows came draws the new page whole", async ({ page }) => {
  await open(page);
  await page.evaluate(() => document.querySelector("opengrid-grid").setAttribute("page-size", "8"));
  await expect.poll(async () => (await facts(page)).label).toBe("Page 1 of 8");
  const seen = await facts(page);
  expect(seen.rows).toBe(8);
  expect(seen.ids.length).toBe(8);
  expect(seen.rowindexes).toEqual(["2", "3", "4", "5", "6", "7", "8", "9"]);
});

// Page 3 of another result has nothing to do with the page 3 the reader was on
// (issue #720): it was an empty page under "17 matches".
test.describe("a page follows what it is a page of", () => {
  const toPage = async (page, number) => {
    for (let at = 1; at < number; at += 1) {
      await click(page, "page-next");
      await expect.poll(async () => (await facts(page)).label).toBe(`Page ${at + 1} of 12`);
    }
  };

  test("a filter starts at the first page", async ({ page }) => {
    await open(page);
    await toPage(page, 3);
    await page.evaluate(async () => {
      const { loadOpengrid } = await import("/packages/opengrid/loader.js");
      const { module } = await loadOpengrid();
      const grid = document.querySelector("opengrid-grid");
      module.set_view(grid, { ...module.get_view(grid), filters: [{ column: "id", op: "lte", value: "7" }] });
    });
    await expect.poll(async () => (await facts(page)).label).toBe("Page 1 of 2");
    expect((await facts(page)).ids).toEqual(["1", "2", "3", "4", "5"]);
  });

  test("a sort starts at the first page", async ({ page }) => {
    await open(page);
    await toPage(page, 3);
    await page.locator('opengrid-grid th[data-col="0"]').focus();
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await facts(page)).label).toBe("Page 1 of 12");
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await facts(page)).ids[0]).toMatch(/^(1|60)$/);
  });

  test("a source with fewer rows shows its last page", async ({ page }) => {
    await open(page);
    await click(page, "page-last");
    await expect.poll(async () => (await facts(page)).label).toBe("Page 12 of 12");
    await page.evaluate(async () => {
      const text = async (url) => (await fetch(url)).text();
      const lines = (await text("/tests/e2e/fixtures/grid-long.csv")).split("\n").slice(0, 13);
      await document
        .querySelector("opengrid-grid")
        [Symbol.for("opengrid.provider")].load(
          "orders",
          new TextEncoder().encode(`${lines.join("\n")}\n`),
          await text("/tests/e2e/fixtures/grid-long.schema.json"),
        );
    });
    await expect.poll(async () => (await facts(page)).label).toBe("Page 3 of 3");
    expect((await facts(page)).rows).toBe(2);
  });

  test("the keys stay on the page", async ({ page }) => {
    await open(page);
    await click(page, "page-next");
    await expect.poll(async () => (await facts(page)).label).toBe("Page 2 of 12");
    const at = () =>
      page.evaluate(() => {
        const root = document.querySelector("opengrid-grid").shadowRoot;
        const cell = root.activeElement;
        return {
          at: cell && (cell.dataset.row ?? cell.tagName),
          stops: root.querySelectorAll('table [tabindex="0"]').length,
        };
      });
    await expect.poll(at).toEqual({ at: "5", stops: 1 });
    for (const [key, row] of [
      ["ArrowDown", "6"],
      ["PageDown", "9"],
      ["ArrowDown", "9"],
      ["PageUp", "5"],
      ["Control+End", "9"],
      ["Control+Home", "TH"],
      ["ArrowDown", "5"],
      ["ArrowUp", "TH"],
    ]) {
      await page.keyboard.press(key);
      expect(await at(), key).toEqual({ at: row, stops: 1 });
    }
    expect((await facts(page)).label).toBe("Page 2 of 12");
  });
});
