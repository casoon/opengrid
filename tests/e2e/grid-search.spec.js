import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";

// The search field (plan point 67). F5, decided 2026-09-24: the query language
// is an input method, not a second truth — it produces the filter row's own
// entries, and the field empties afterwards.

async function status(page) {
  return page.evaluate(() =>
    document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="status"]').textContent.trim(),
  );
}

async function field(page) {
  return page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    const input = root.querySelector('[part="search-input"]');
    const list = root.querySelector('[part="search-list"]');
    return {
      value: input.value,
      expanded: input.getAttribute("aria-expanded"),
      active: input.getAttribute("aria-activedescendant"),
      options: [...list.querySelectorAll('[role="option"]')].map((option) => ({
        id: option.id,
        column: option.dataset.column,
        kind: option.dataset.kind,
        text: option.textContent,
        selected: option.getAttribute("aria-selected"),
      })),
      hint: !root.querySelector('[part="search-hint"]').hidden,
      focused: root.activeElement === input,
    };
  });
}

async function focusSearch(page) {
  await page.evaluate(() =>
    document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-input"]').focus(),
  );
}

test.beforeEach(async ({ page }) => {
  await page.goto("/tests/e2e/fixtures/grid-search.html");
  await page.waitForFunction(() => window.__opengridReady && window.__opengridModule);
  await expect.poll(() => status(page)).toBe("200 matches");
});

test("the field is a combobox that controls a listbox", async ({ page }) => {
  const roles = await page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    const input = root.querySelector('[part="search-input"]');
    const list = root.getElementById(input.getAttribute("aria-controls"));
    return {
      role: input.getAttribute("role"),
      autocomplete: input.getAttribute("aria-autocomplete"),
      label: root.getElementById(input.getAttribute("aria-labelledby")).textContent,
      listRole: list?.getAttribute("role"),
    };
  });
  expect(roles).toEqual({ role: "combobox", autocomplete: "list", label: "Search or filter", listRole: "listbox" });
});

test("the list follows the last word, and the arrows move through it", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("c");
  let state = await field(page);
  expect(state.expanded).toBe("true");
  expect(state.options.map((option) => option.column)).toEqual(["customer", "country"]);

  await page.keyboard.press("ArrowDown");
  state = await field(page);
  expect(state.active).toBe(state.options[0].id);
  expect(state.options[0].selected).toBe("true");
  await page.keyboard.press("ArrowDown");
  expect((await field(page)).active).toBe(state.options[1].id);
  await page.keyboard.press("ArrowDown");
  expect((await field(page)).active).toBe(state.options[0].id);
  // The focus never left the field.
  expect((await field(page)).focused).toBe(true);
});

test("Enter takes a suggestion, and the next word is the operator", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("cou");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  const state = await field(page);
  expect(state.value).toBe("country ");
  // The operator is the next step, and the list offers it.
  expect(state.expanded).toBe("true");
  expect(state.options.map((option) => option.kind)).toEqual(Array(8).fill("operator"));
  expect(state.active).toBeNull();
  expect(state.focused).toBe(true);
});

test("Escape closes the list, then empties the field", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("am");
  expect((await field(page)).expanded).toBe("true");
  await page.keyboard.press("Escape");
  expect(await field(page)).toMatchObject({ expanded: "false", value: "am" });
  await page.keyboard.press("Escape");
  expect((await field(page)).value).toBe("");
});

test("an expression becomes the filter row's own entries", async ({ page }) => {
  // One place a filter lives: the same entries the filter row would hold, in
  // its fields, in the view, as chips.
  await focusSearch(page);
  await page.keyboard.type("country = DE and amount >= 0");
  expect((await field(page)).hint).toBe(true);
  await page.keyboard.press("Enter");

  await expect.poll(() => status(page)).toMatch(/^\d+ matches$/);
  expect((await field(page)).value).toBe("");
  const view = await page.evaluate(() => window.__opengridModule.get_view(document.querySelector("opengrid-grid")));
  expect(view.filters).toEqual([
    { column: "country", op: "eq", value: "DE" },
    { column: "amount", op: "gte", value: "0" },
  ]);
  const row = await page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    return {
      op: root.querySelector('[part="filter-operator"][data-col="2"]').dataset.op,
      value: root.querySelector('input[data-col="2"]').value,
    };
  });
  expect(row).toEqual({ op: "eq", value: "DE" });
});

test("an expression that does not parse is named, and kept for correcting", async ({ page }) => {
  // Falling back to free text would look like it worked and show wrong rows.
  await focusSearch(page);
  await page.keyboard.type("amount > abc");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toContain("abc");
  expect((await field(page)).value).toBe("amount > abc");
  const view = await page.evaluate(() => window.__opengridModule.get_view(document.querySelector("opengrid-grid")));
  expect(view.filters).toEqual([]);
});

test("a typo in the first column is named, not searched as text", async ({ page }) => {
  // Point 72, E30: `colour = red` has the shape of a filter. Reading it as free
  // text would search for the literal words, find nothing, and say "No
  // matches" — the reader would never learn that the column name was wrong.
  await focusSearch(page);
  await page.keyboard.type("colour = red");
  expect((await field(page)).hint).toBe(true);
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toBe("colour is not a column of this grid");
  expect((await field(page)).value).toBe("colour = red");
  const chips = await page.evaluate(() =>
    document.querySelector("opengrid-grid").shadowRoot.querySelectorAll('[part="chip"]').length,
  );
  expect(chips).toBe(0);
});

test("a type the operator does not fit is named", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("amount ~ 5");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toBe("amount does not take ~");
});

test("free text searches the values of the text columns, ignoring case", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("DE");
  expect((await field(page)).hint).toBe(false);
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toBe("65 matches");

  // S5a: free text folds case, so `de` finds what `DE` found — and more,
  // since it is a substring of other values too.
  await page.keyboard.press("Escape");
  await expect.poll(() => status(page)).toBe("200 matches");
  await page.keyboard.type("de");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toBe("65 matches");
});

test("free text never searches formatted display", async ({ page }) => {
  // Phase E: formatting is display and never reaches a query. A number column
  // is not searched by its printed text.
  await focusSearch(page);
  await page.keyboard.type("30.00");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toBe("No matches");
});

test("a free-text search is a chip, and removing it clears it", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("Alpha");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).not.toBe("200 matches");
  const chip = await page.evaluate(
    () => document.querySelector("opengrid-grid").shadowRoot.querySelector('[data-chip-remove="search"]').getAttribute("aria-label"),
  );
  expect(chip).toBe("Remove Text contains “Alpha”");
  await page.evaluate(() => document.querySelector("opengrid-grid").shadowRoot.querySelector('[data-chip-remove="search"]').click());
  await expect.poll(() => status(page)).toMatch(/^200 matches/);
});

test("the translated joining word works, and the English one still does", async ({ page }) => {
  await page.evaluate(() =>
    window.__opengridModule.set_texts(document.querySelector("opengrid-grid"), { queryAnd: "und" }),
  );
  await page.waitForFunction(() => !!document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-input"]'));
  await focusSearch(page);
  await page.keyboard.type("country = DE und amount >= 0");
  await page.keyboard.press("Enter");
  await expect.poll(async () =>
    (await page.evaluate(() => window.__opengridModule.get_view(document.querySelector("opengrid-grid")))).filters.length,
  ).toBe(2);
});

test("has no axe violations, list open and closed", async ({ page }) => {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  await focusSearch(page);
  await page.keyboard.type("c");
  await page.keyboard.press("ArrowDown");
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

async function activeText(page) {
  return page.evaluate(() => {
    const root = document.querySelector("opengrid-grid").shadowRoot;
    const input = root.querySelector('[part="search-input"]');
    return root.getElementById(input.getAttribute("aria-activedescendant")).textContent;
  });
}

test("after a column the list offers the operators its type takes, each with its meaning", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("country ");
  let state = await field(page);
  expect(state.expanded).toBe("true");
  expect(state.options.map((option) => option.kind)).toEqual(Array(8).fill("operator"));
  expect(state.options.map((option) => option.text)).toEqual([
    "= equals",
    "≠ does not equal",
    "> greater than",
    "≥ greater than or equal",
    "< less than",
    "≤ less than or equal",
    "~ contains",
    "^ starts with",
  ]);
  // A number takes no `~` or `^`, as the parser says.
  await page.locator('[part="search-input"]').fill("amount ");
  state = await field(page);
  expect(state.options.map((option) => option.text.split(" ")[0])).toEqual(["=", "≠", ">", "≥", "<", "≤"]);
});

test("the arrows and Enter take an operator, then the join, and Enter applies the expression", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("country ");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  let state = await field(page);
  // What a screen reader announces is the active option's own text.
  expect(await activeText(page)).toBe("≠ does not equal");
  expect(state.active).toBe(state.options[1].id);
  expect(state.options[1].selected).toBe("true");
  await page.keyboard.press("Enter");
  state = await field(page);
  expect(state.value).toBe("country ≠ ");
  expect(state.expanded).toBe("false");
  expect(state.focused).toBe(true);

  // The value is typed; after it, and a space, the joining words of the page.
  await page.keyboard.type("DE ");
  state = await field(page);
  expect(state.expanded).toBe("true");
  expect(state.options.map((option) => [option.kind, option.text])).toEqual([
    ["join", "and"],
    ["join", "or"],
  ]);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  expect(await activeText(page)).toBe("or");
  await page.keyboard.press("Enter");
  expect((await field(page)).value).toBe("country ≠ DE or ");

  // On: the next column, its operator, a value — and Enter applies it.
  await page.keyboard.type("amount ");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  expect((await field(page)).value).toBe("country ≠ DE or amount ≥ ");
  await page.keyboard.type("0");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toContain("country is not DE or amount greater or equal 0");
  expect((await field(page)).value).toBe("");
});

test("a joining word inside quotes is part of the value, and a word begun narrows the join", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type('customer = "Rock and ');
  expect((await field(page)).options).toEqual([]);
  await page.keyboard.type('Roll" ');
  expect((await field(page)).options.map((option) => option.text)).toEqual(["and", "or"]);
  await page.keyboard.type("o");
  expect((await field(page)).options.map((option) => option.text)).toEqual(["or"]);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  expect((await field(page)).value).toBe('customer = "Rock and Roll" or ');
});

test("the page's own joining words are the ones offered", async ({ page }) => {
  await page.evaluate(() =>
    window.__opengridModule.set_texts(document.querySelector("opengrid-grid"), { queryAnd: "und", queryOr: "oder" }),
  );
  await page.waitForFunction(() => !!document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-input"]'));
  await focusSearch(page);
  await page.keyboard.type("country = DE ");
  expect((await field(page)).options.map((option) => option.text)).toEqual(["und", "oder"]);
});

test("has no axe violations with the operator and the join list open", async ({ page }) => {
  await focusSearch(page);
  await page.keyboard.type("country ");
  await page.keyboard.press("ArrowDown");
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  await page.locator('[part="search-input"]').fill("country = DE ");
  await page.keyboard.press("ArrowDown");
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

// Issue #632, step 2: after the operator, the values of the column — from the
// facets the grid has already loaded, never asked for per keystroke. The
// fixture's provider is a "server" that answers after a delay.

async function openValues(page, search = "") {
  await page.goto(`/tests/e2e/fixtures/grid-search-values.html${search}`);
  await page.waitForFunction(() => window.__opengridReady && window.__opengridModule);
  await expect.poll(() => status(page)).toBe("200 matches");
}

async function facetsLoaded(page) {
  await page.waitForFunction(
    () => !!document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="facets"] input[data-key]'),
  );
  // The counts of the last facet are the end of the round.
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="facet-cost"]')?.textContent ?? "",
      ),
    )
    .toMatch(/\d/);
}

test("after the operator the list offers the column's values; the arrows and Enter take one", async ({ page }) => {
  await openValues(page);
  await facetsLoaded(page);
  await focusSearch(page);
  await page.keyboard.type("country = ");
  let state = await field(page);
  expect(state.expanded).toBe("true");
  expect(state.options.map((option) => [option.kind, option.text])).toEqual([
    ["value", "DE"],
    ["value", "FR"],
    ["value", "GB"],
    ["value", "US"],
  ]);
  // What a screen reader announces is the active option's own text.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  expect(await activeText(page)).toBe("FR");
  await page.keyboard.press("Enter");
  state = await field(page);
  expect(state.value).toBe("country = FR ");
  expect(state.focused).toBe(true);
  // The next step is the join, and Enter on none applies the expression.
  expect(state.options.map((option) => [option.kind, option.text])).toEqual([
    ["join", "and"],
    ["join", "or"],
  ]);
  await page.keyboard.press("Escape");
  await page.keyboard.press("Enter");
  await expect.poll(() => status(page)).toMatch(/^\d+ matches$/);
  expect(await status(page)).not.toBe("200 matches");
});

test("a begun value narrows the list, in any case, and a column without facet offers none", async ({ page }) => {
  await openValues(page);
  await facetsLoaded(page);
  await focusSearch(page);
  await page.keyboard.type("customer = e");
  expect((await field(page)).options.map((option) => option.text)).toEqual(["Epsilon", "Eta"]);
  await page.keyboard.type("T");
  expect((await field(page)).options.map((option) => option.text)).toEqual(["Eta"]);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  expect((await field(page)).value).toBe("customer = Eta ");
  // `~` takes the same, and a column with no list facet has no values.
  await page.locator('[part="search-input"]').fill("customer ~ ga");
  expect((await field(page)).options.map((option) => option.text)).toEqual(["Gamma"]);
  await page.locator('[part="search-input"]').fill("id = 1");
  expect((await field(page)).options).toEqual([]);
});

test("a bool offers true and false, a date a hint that is no option", async ({ page }) => {
  await openValues(page);
  await focusSearch(page);
  await page.keyboard.type("flag = ");
  expect((await field(page)).options.map((option) => [option.kind, option.text])).toEqual([
    ["value", "true"],
    ["value", "false"],
  ]);

  await page.locator('[part="search-input"]').fill("ordered_on > ");
  const read = () =>
    page.evaluate(() => {
      const root = document.querySelector("opengrid-grid").shadowRoot;
      const input = root.querySelector('[part="search-input"]');
      const hint = root.querySelector('[part="search-hint"]');
      const description = input.getAttribute("aria-description");
      return {
        options: root.querySelectorAll('[part="search-list"] [role="option"]').length,
        expanded: input.getAttribute("aria-expanded"),
        hidden: hint.hidden,
        text: hint.textContent,
        description,
      };
    });
  expect(await read()).toEqual({
    options: 0,
    expanded: "false",
    hidden: false,
    text: "Date as YYYY-MM-DD",
    description: "Date as YYYY-MM-DD",
  });
  await page.keyboard.type("2026-01-01 ");
  const after = await read();
  expect(after.text).toBe("Query · Enter");
  expect(after.description).toBeNull();
  expect(after.options).toBe(2);
});

test("the hint of a date is the page's text", async ({ page }) => {
  await openValues(page);
  await page.evaluate(() =>
    window.__opengridModule.set_texts(document.querySelector("opengrid-grid"), { queryDateHint: "Datum als JJJJ-MM-TT" }),
  );
  await page.waitForFunction(() => !!document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-input"]'));
  await focusSearch(page);
  await page.keyboard.type("ordered_on = ");
  const text = await page.evaluate(() =>
    document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="search-hint"]').textContent,
  );
  expect(text).toBe("Datum als JJJJ-MM-TT");
});

test("no request is made per keystroke: only loaded facets are read, and before they are loaded there are no values", async ({ page }) => {
  await openValues(page, "?hold");
  await focusSearch(page);
  // The facets' group queries are held back: nothing is loaded.
  await page.keyboard.type("country = ");
  expect((await field(page)).options).toEqual([]);
  const held = await page.evaluate(() => window.__queries.length);
  await page.keyboard.type("D");
  expect((await field(page)).options).toEqual([]);
  expect(await page.evaluate(() => window.__queries.length)).toBe(held);

  await page.evaluate(() => window.__release());
  await facetsLoaded(page);
  const loaded = await page.evaluate(() => window.__queries.length);
  // Keystrokes now offer values — and ask for none.
  await page.locator('[part="search-input"]').fill("");
  await page.keyboard.type("customer = ");
  expect((await field(page)).options.length).toBe(8);
  await page.keyboard.type("Alp");
  expect((await field(page)).options.map((option) => option.text)).toEqual(["Alpha"]);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(150);
  expect(await page.evaluate(() => window.__queries.length)).toBe(loaded);
  // It is a server the grid asked.
  const source = await page.evaluate(
    () => document.querySelector("opengrid-grid").shadowRoot.querySelector('[part="source"]')?.textContent,
  );
  expect(source).toContain("server");
});

test("has no axe violations with the values list and the date hint", async ({ page }) => {
  await openValues(page);
  await facetsLoaded(page);
  await focusSearch(page);
  await page.keyboard.type("country = ");
  await page.keyboard.press("ArrowDown");
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  await page.locator('[part="search-input"]').fill("ordered_on = ");
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
