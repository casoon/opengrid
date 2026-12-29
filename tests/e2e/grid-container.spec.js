import { test, expect } from "@playwright/test";

// The grid in a container that sizes to its content (issue #764). The filter row
// takes its fields' widths from the columns; when those counted towards the
// grid's own width, a CSS grid or a flex row made the grid wider, the columns
// followed, and it never stopped.

/** Opens the grid under `css`, inside a `div` when `wrapped`, with columns `width` px wide. */
async function open(page, css, { wrapped = false, width } = {}) {
  await page.goto("/tests/e2e/fixtures/grid.html");
  await page.waitForFunction(() => window.__opengridReady);
  await page.evaluate(
    async ({ css, wrapped, width }) => {
      const host = document.querySelector("opengrid-grid");
      if (width) {
        const { loadOpengrid } = await import("/packages/opengrid/loader.js");
        const { module } = await loadOpengrid();
        module.set_columns(
          host,
          Object.fromEntries(["id", "customer", "amount", "qty"].map((name) => [name, { width }])),
        );
      }
      const sheet = document.createElement("style");
      sheet.textContent = css;
      document.head.append(sheet);
      if (wrapped) {
        const wrapper = document.createElement("div");
        host.before(wrapper);
        wrapper.append(host);
      }
    },
    { css, wrapped, width },
  );
  await expect(page.locator("opengrid-grid tbody td[data-row]").first()).toBeVisible();
}

/** The widths after ten frames and after ten more, and how far a filter field is from its column. */
const measure = (page) =>
  page.evaluate(async () => {
    const frames = async (count) => {
      for (let at = 0; at < count; at++) await new Promise(requestAnimationFrame);
    };
    const host = document.querySelector("opengrid-grid");
    const width = () => Math.round(host.getBoundingClientRect().width);
    const find = (selector) => host.shadowRoot.querySelector(selector);
    await frames(10);
    const early = width();
    await frames(10);
    const field = find('[part="filter-operator"][data-col="1"]').parentElement;
    const header = find('thead th[data-col="1"]');
    return {
      early,
      late: width(),
      room: document.querySelector("main").clientWidth,
      apart: Math.abs(field.getBoundingClientRect().left - header.getBoundingClientRect().left),
    };
  });

for (const [name, css, wrapped] of [
  ["a CSS grid", "main { display: grid; }", false],
  ["a flex row", "main { display: flex; }", false],
  ["a wrapper in a CSS grid", "main { display: grid; }", true],
  ["a wrapper in a flex row", "main { display: flex; }", true],
]) {
  test(`in ${name} the grid keeps its width, the filter fields above their columns`, async ({ page }) => {
    await open(page, css, { wrapped });
    const { early, late, apart } = await measure(page);
    expect(early).toBeGreaterThan(0);
    expect(late).toBe(early);
    expect(apart).toBeLessThanOrEqual(1);
  });
}

for (const display of ["grid", "flex"]) {
  test(`columns wider than a ${display} container scroll inside the grid`, async ({ page }) => {
    await open(page, `main { display: ${display}; }`, { width: 600 });
    const { late, room } = await measure(page);
    expect(late).toBeLessThanOrEqual(room);
    const scrolls = await page.evaluate(() => {
      const viewport = document
        .querySelector("opengrid-grid")
        .shadowRoot.querySelector('[part~="viewport"]');
      return viewport.scrollWidth > viewport.clientWidth;
    });
    expect(scrolls).toBe(true);
  });
}
