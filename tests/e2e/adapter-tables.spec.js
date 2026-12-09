import { test, expect } from "@playwright/test";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { ELEMENTS, OPTION_CALLBACKS, OPTION_VALUES } from "../../packages/opengrid/src/elements.js";

// The framework adapters name an element's attributes once, in
// packages/opengrid/src/elements.js (#677). React, Vue and Solid read that table;
// the Svelte components and every adapter's `index.d.ts` write the names out
// by hand. These tests hold all of them to the table, and the table to the
// attributes the elements observe.

const PACKAGE = new URL("../../packages/opengrid/", import.meta.url);
const source = (path) => readFileSync(fileURLToPath(new URL(path, PACKAGE)), "utf8");

const ADAPTERS = ["react", "vue", "solid", "svelte"];
const SVELTE = { grid: "OpengridGrid.svelte", table: "OpengridTable.svelte", pivot: "OpengridPivot.svelte" };

test("the table names every attribute an element observes, and no other", async ({ page }) => {
  await page.goto("/tests/e2e/fixtures/grid.html");
  const observed = await page.evaluate(async (tags) => {
    const out = {};
    for (const tag of tags) {
      await customElements.whenDefined(tag);
      out[tag] = [...customElements.get(tag).observedAttributes].sort();
    }
    return out;
  }, Object.values(ELEMENTS).map(({ tag }) => tag));

  for (const { tag, attributes } of Object.values(ELEMENTS)) {
    expect(Object.values(attributes).sort(), tag).toEqual(observed[tag]);
  }
});

test("a boolean prop is one of the element's attributes", () => {
  for (const [element, { attributes, booleans }] of Object.entries(ELEMENTS)) {
    for (const prop of booleans) {
      expect(Object.keys(attributes), `${element}: ${prop}`).toContain(prop);
    }
  }
});

test("each Svelte component passes every attribute of the table", () => {
  for (const [element, file] of Object.entries(SVELTE)) {
    const svelte = source(`svelte/${file}`);
    const passed = svelte.slice(svelte.indexOf("attributes={{"));
    const { attributes, booleans } = ELEMENTS[element];
    for (const [prop, attribute] of Object.entries(attributes)) {
      const value = booleans.includes(prop) ? `flag(${prop})` : prop;
      // `prop` shorthand, `prop: value` or `"attribute": value`.
      const written =
        prop === attribute
          ? new RegExp(`(^|[{,\\s])${prop}(\\s*[,}]|\\s*:\\s*[^,}]*\\b${prop}\\b)`)
          : new RegExp(`"${attribute}"\\s*:\\s*[^,}]*\\b${prop}\\b`);
      expect(passed, `${file}: ${attribute}`).toMatch(written);
      if (booleans.includes(prop)) {
        expect(passed, `${file}: ${attribute} is a flag`).toContain(value);
      }
    }
    // No attribute the table does not know.
    const keys = [...passed.slice(0, passed.indexOf("}}")).matchAll(/"([a-z-]+)"\s*:/g)].map(
      ([, name]) => name,
    );
    for (const key of keys) {
      expect(Object.values(attributes), `${file}: ${key}`).toContain(key);
    }
  }
});

test("each adapter's types name every attribute prop", () => {
  const props = Object.values(ELEMENTS).flatMap(({ attributes }) => Object.keys(attributes));
  for (const adapter of ADAPTERS) {
    const types = source(`${adapter}/index.d.ts`);
    for (const prop of new Set(props)) {
      expect(types, `${adapter}/index.d.ts: ${prop}`).toMatch(new RegExp(`\\b${prop}\\??:`));
    }
  }
});

// The options are typed once, in `loader.d.ts`, and every adapter's props
// extend those types.
test("the loader's types name every option", () => {
  const types = source("loader.d.ts");
  for (const option of [...OPTION_VALUES, ...OPTION_CALLBACKS]) {
    expect(types, `loader.d.ts: ${option}`).toMatch(new RegExp(`\\b${option}\\??:`));
  }
});
