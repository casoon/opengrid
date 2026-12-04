// The public API, used once each the way docs/api.md shows it (plan point 75).
//
// A type test: `tsc` compiles it and nothing runs. The lines marked
// `@ts-expect-error` are the other half — forms the API does not take. If one
// of them compiles, the directive itself is the error, so a type that went
// loose fails here as surely as one that went wrong.

import {
  connect,
  createHybridProvider,
  createLocalProvider,
  createPivotProvider,
  createRestProvider,
  createWorkerProvider,
  exportPivot,
  exportRows,
  fromRows,
  inferSchema,
  loadOpengrid,
  suggestColumns,
  type CellChangeDetail,
  type CodedError,
  type Engine,
  type ErrorCode,
  type FilterEntry,
  type OpengridGridAttributes,
  type OpengridPivotAttributes,
  type PivotView,
  type PlannerLike,
  type Provider,
  type SelectionChangeDetail,
  type View,
  type ViewFilter,
  type ViewInput,
} from "@casoon/opengrid";
import de from "@casoon/opengrid/texts/de";

declare const engine: Engine;
declare const planner: PlannerLike;

export async function page(): Promise<void> {
  const loader = await loadOpengrid();
  if (loader.fallback) {
    // @ts-expect-error — no module without WASM
    loader.module.set_view(document.body, {});
    return;
  }
  const { module } = loader;

  const grid = document.querySelector("opengrid-grid");
  const table = document.createElement("opengrid-table");
  const pivot = document.createElement("opengrid-pivot");
  if (!grid) return;

  // Providers: every one fits `set_provider`.
  const local = createLocalProvider(engine);
  await local.load("orders", new Uint8Array(), "{}");
  const orders = await local.describe("orders");
  const fields: unknown = orders.schema;
  void fields;
  const worker = createWorkerProvider({ moduleUrl: new URL("./pkg/opengrid_wasm.js", location.href).href });
  worker.terminate();
  // @ts-expect-error — a URL object cannot cross postMessage; the href can
  createWorkerProvider({ moduleUrl: new URL("./pkg/opengrid_wasm.js", location.href) });
  // Without a URL: the engine the package ships.
  createWorkerProvider().terminate();
  createWorkerProvider({}).terminate();
  // @ts-expect-error — the tab's provider reads a view other than bytes wrongly
  await local.load("orders", new DataView(new ArrayBuffer(0)), "{}");
  const rest = createRestProvider({ url: "https://example.test", source: "orders", token: "t" });
  const described = await rest.describe();
  described.name satisfies string;
  const hybrid = createHybridProvider({
    remote: rest,
    planner,
    mode: "auto",
    onPlan: (plan) => plan.describe satisfies string,
  });
  const custom: Provider = { execute: async (query) => query };
  for (const provider of [local, worker, rest, hybrid, custom, createPivotProvider({ url: "/", source: "o" })]) {
    module.set_provider(grid, provider);
  }
  module.set_provider(table, local);
  module.set_provider(pivot, local);
  // @ts-expect-error — a provider has an `execute`
  module.set_provider(grid, { run: () => "" });
  // @ts-expect-error — `mode` is one of four
  createHybridProvider({ remote: rest, planner, mode: "server" });

  // Texts: any subset, `lang`, and the operators by wire token.
  module.set_texts(grid, { lang: "de", loading: "Wird geladen …", operators: { gte: "größer gleich" } });
  // A shipped translation is texts like any other, whole or with the page's own on top.
  module.set_texts(grid, de);
  module.set_texts(grid, { ...de, searchPlaceholder: "Suchen oder filtern: kunde = Krause" });
  // @ts-expect-error — not a text key
  module.set_texts(grid, { loadnig: "typo" });
  // The case-insensitive text operators a new filter starts with, as labels and as `op` (#640).
  module.set_texts(grid, { operators: { icontains: "enthält", istarts_with: "beginnt mit" } });
  const icaseFilter: FilterEntry = { column: "name", op: "icontains", value: "al" };
  const icaseWhere: ViewFilter = { field: "name", op: "istarts_with", value: "al" };
  void icaseFilter;
  void icaseWhere;
  // @ts-expect-error — not an operator
  module.set_texts(grid, { operators: { between: "zwischen" } });

  // Formats: a function or `Intl` options with a kind.
  module.set_formats(grid, {
    amount: { kind: "number", locale: "de-DE", style: "currency", currency: "EUR" },
    ordered_on: { kind: "date", locale: "de-DE", dateStyle: "medium" },
    qty: (text, value) => `${value ?? text} pcs`,
  });
  // @ts-expect-error — a format answers text
  module.set_formats(grid, { qty: (text: string) => text.length });

  module.set_choices(grid, { customer: ["Alpha", "Beta"] });
  module.set_choices(grid, { subjects: [{ value: "m", label: "Maths" }], rooms: [101, 102] });
  // A function of the row: the record by field name and the `row-key` value.
  module.set_choices(grid, {
    parent: (row, key) => (row.id === key ? null : ["5a", { value: "5b", label: "Class 5b" }, 6]),
    room: (row) => (row.building === "A" ? ["A1", "A2"] : undefined),
  });
  // @ts-expect-error — a row function answers a list, not a text
  module.set_choices(grid, { parent: (row: Record<string, unknown>) => String(row.id) });

  // Presentation.
  module.set_columns(grid, {
    id: { width: 96, mono: true, muted: true },
    amount: { align: "end", aggregate: "sum", facet: "range" },
    ordered_on: { aggregate: "range", facet: "period" },
  });
  // @ts-expect-error — not an alignment
  module.set_columns(grid, { amount: { align: "right" } });
  // @ts-expect-error — not an aggregate
  module.set_columns(grid, { amount: { aggregate: "median" } });

  // Saving edits from the page (issue #153).
  module.set_columns(grid, { average: { readonly: true } });
  module.set_cell_state(grid, 7, "amount", "saving");
  module.set_cell_state(grid, "s-1", "amount", "error", "Not saved.");
  // @ts-expect-error — not a state
  module.set_cell_state(grid, 7, "amount", "failed");
  module.set_values(grid, [{ key: 7, column: "average", value: 2.5 }]);
  grid.addEventListener("opengrid-cell-change", (event) => {
    event.detail.key satisfies string | number | boolean | null | undefined;
  });

  grid.addEventListener("opengrid-cell-change", (event) => {
    event.detail.undo satisfies true | undefined;
  });

  // Validation while typing (issue #188).
  module.set_validators(grid, {
    seats: (value, row) => (Number(value) > 60 && row.name ? { level: "warning", message: "Hall." } : null),
    name: { validate: () => ({ level: "error", message: "Taken." }), block: true },
  });
  // @ts-expect-error — not a level
  module.set_validators(grid, { seats: () => ({ level: "info", message: "x" }) });
  module.set_cell_state(grid, 7, "amount", "invalid", "Taken.");

  // Cell templates (issue #317): a node, a string or nothing — never HTML.
  module.set_cell_templates(grid, {
    status: ({ value, text, row, key }) => {
      key satisfies string | number | boolean | null | undefined;
      row.id satisfies string | number | boolean | null | undefined;
      const badge = document.createElement("span");
      badge.textContent = value === "open" ? text : String(value);
      return badge;
    },
    name: ({ text }) => text,
    seats: () => null,
  });
  // @ts-expect-error — a template returns a node or a string, not a number
  module.set_cell_templates(grid, { seats: () => 1 });
  // A source that changes (issue #328).
  module.refresh(grid);
  grid.addEventListener("opengrid-source-changed", (event) => {
    event.detail.name satisfies string | undefined;
    event.preventDefault();
  });
  createRestProvider({ url: "https://example.org", source: "orders", token: "t", watch: true });

  // An action column (issue #189).
  module.set_actions(grid, [{ id: "open", label: "Open" }]);
  grid.addEventListener("opengrid-row-action", (event) => {
    event.detail.id satisfies string;
    event.detail.key satisfies string | number | boolean | null | undefined;
  });

  // The page's own items in the toolbar (issue #531).
  module.set_toolbar(grid, [
    { id: "prepare", label: "Prepare price change" },
    { id: "export", label: "Export", items: [{ id: "pdf", label: "PDF" }] },
    { id: "bulk", label: "Bulk change", disabled: true, reason: "Nothing selected" },
  ]);
  grid.addEventListener("opengrid-toolbar-action", (event) => {
    event.detail.id satisfies string;
    event.detail.selection.count satisfies number;
    if (event.detail.selection.keys) event.detail.selection.keys satisfies unknown[];
  });
  // @ts-expect-error — the items stand after the grid's own: there is no position
  module.set_toolbar(grid, [{ id: "a", label: "A", position: "end" }]);
  // Presets (issue #532): named views, the chosen one is the view's `preset`.
  module.set_presets(grid, [
    { id: "all", label: "All active" },
    { id: "deviating", label: "Deviating", filter: { field: "price", op: "ne", value: 0 } },
  ]);
  module.set_presets(grid, [], { counts: true });
  module.set_view(grid, { preset: "deviating" });
  module.get_view(grid)?.preset satisfies string | undefined;
  connect(grid, { presets: [{ id: "all", label: "All" }], presetOptions: { counts: true } });
  // @ts-expect-error — a preset has a label
  module.set_presets(grid, [{ id: "all" }]);
  // @ts-expect-error — counts is a switch
  module.set_presets(grid, [], { counts: "yes" });

  // Adding rows (issue #183).
  module.set_row_state(grid, "new-1", "saved", 7);
  module.set_row_state(grid, "new-2", "error", "Not saved.");
  // @ts-expect-error — not a state
  module.set_row_state(grid, "new-3", "failed");
  grid.addEventListener("opengrid-row-add", (event) => {
    event.detail.provisionalKey satisfies string;
    event.detail.values satisfies Record<string, unknown>;
  });

  grid.addEventListener("opengrid-bulk-change", (event) => {
    event.detail.keys satisfies unknown[];
    event.detail.value satisfies string;
  });
  grid.addEventListener("opengrid-paste", (event) => {
    event.detail.changes[0].column satisfies string;
    event.detail.added[0].provisionalKey satisfies string;
  });

  // The view: read whole, written in parts.
  // @ts-expect-error — a grid that was never connected has no view
  void module.get_view(grid).sort;
  const view = module.get_view(grid);
  if (view) {
    view.sort[0]?.direction satisfies "asc" | "desc" | undefined;
    // @ts-expect-error — where NULLs land is a query's word, not a view's
    void view.sort[0]?.nulls;
    view.columns.widths["amount"] satisfies number | undefined;
    view.columns.pinned["amount"] satisfies "start" | "end" | "none" | undefined;
    view.filterRow satisfies boolean;
    module.set_view(grid, view);
  }
  module.set_view(grid, {
    sort: [{ field: "amount", direction: "desc" }],
    filters: [{ column: "country", op: "eq", value: "DE" }],
    columns: { hidden: ["qty"] },
    density: "compact",
    group: ["country"],
    expanded: [["DE"], [null]],
    aggregates: { amount: "sum" },
    facets: { customer: { values: ["Alpha", null] }, amount: { min: "5", max: "" } },
    where: {
      or: [
        { field: "country", op: "eq", value: "DE" },
        { and: [{ field: "amount", op: "gte", value: 1000 }, { field: "note", op: "is_null" }] },
        { field: "tags", op: "has_all", value: ["a", "b"] },
      ],
    },
  });
  // @ts-expect-error — a view's filter has no `not`: that is the `filter` attribute's
  module.set_view(grid, { where: { not: { field: "country", op: "eq", value: "DE" } } });
  // @ts-expect-error — a null test takes no value
  module.set_view(grid, { where: { field: "country", op: "is_null", value: "" } });
  // @ts-expect-error — a condition names its field, not its column: this is the wire's form
  module.set_view(grid, { where: { column: "country", op: "eq", value: "DE" } });
  // @ts-expect-error — a direction is `asc` or `desc`
  module.set_view(grid, { sort: [{ field: "amount", direction: "down" }] });
  // @ts-expect-error — a filter names its column, not its field
  module.set_view(grid, { filters: [{ field: "country", op: "eq", value: "DE" }] });
  // @ts-expect-error — not a density
  module.set_view(grid, { density: "tight" });
  const wrongShape: Partial<View> = {
    // @ts-expect-error — the widths are a map, not a list
    columns: { order: [], hidden: [], widths: [120], pinned: {} },
  };
  void wrongShape;
  // Pinned columns (issue #316): the page pins in `set_columns`, the view
  // holds what the reader changed.
  module.set_columns(grid, { id: { pin: "start" }, amount: { pin: "end", width: 120 } });
  // @ts-expect-error — a pin names an end of the row, not a side
  module.set_columns(grid, { id: { pin: "left" } });
  // Lookup columns (issue #326): a label per stored key, by text or by number.
  module.set_columns(grid, {
    country: { lookup: { DE: "Germany", FR: "France" }, facet: "list" },
    customer_id: { title: "Customer", lookup: { 1: "Alpha GmbH", 2: "Beta AG" } },
  });
  // @ts-expect-error — a label is text
  module.set_columns(grid, { customer_id: { lookup: { 1: 10 } } });
  // @ts-expect-error — a map of keys to labels, not a list of pairs
  module.set_columns(grid, { customer_id: { lookup: [{ value: 1, label: "Alpha" }] } });
  // Scaled integer columns (issue #537): the places of the stored integer.
  module.set_columns(grid, { price_cent: { title: "Price", scale: 2, aggregate: "sum" } });
  // @ts-expect-error — a number of places, not text
  module.set_columns(grid, { price_cent: { scale: "2" } });
  module.set_view(grid, { columns: { pinned: { id: "none", customer: "start" } } });
  // @ts-expect-error — `none`, `start` or `end`
  module.set_view(grid, { columns: { pinned: { id: true } } });
  // Column bands (issue #319): a column names the band it stands under.
  module.set_columns(grid, { street: { band: "Address" }, city: { band: "Address", pin: "start" } });
  // @ts-expect-error — a band is its name, one level
  module.set_columns(grid, { street: { band: ["Contact", "Address"] } });

  // A grid's view flows into a place that takes a view, unwidened: the
  // pivot's overload must not turn it into `View | PivotView` (0.8.0 did).
  let current: ViewInput | undefined;
  current ??= module.get_view(grid) ?? undefined;
  void current;

  // The pivot's view (issue #106): what it pivots by and measures.
  const pivotView = module.get_view<PivotView>(pivot);
  if (pivotView) {
    pivotView.rows satisfies string[];
    pivotView.values[0]?.fn satisfies string | undefined;
    module.set_view(pivot, pivotView);
  }
  module.set_view(pivot, { rows: ["country"], values: [{ fn: "count", as: "n" }] });
  // @ts-expect-error — a measure has a name
  module.set_view(pivot, { values: [{ fn: "count" }] });
  // @ts-expect-error — the rows are a list, not the attribute's text
  module.set_view(pivot, { rows: "country" });
  // A calculated measure (issue #329): one of the four calculations.
  module.set_view(pivot, { values: [{ field: "qty", fn: "sum", as: "share", calc: "share_of_row" }] });
  pivotView?.values[0]?.calc satisfies "share_of_row" | "share_of_column" | "share_of_total" | "running_total" | undefined;
  // @ts-expect-error — there is no share of the parent group
  module.set_view(pivot, { values: [{ fn: "count", as: "n", calc: "share_of_parent" }] });
  connect(pivot, {
    view: { rows: ["country"], columns: [], values: [{ field: "qty", fn: "sum", as: "total" }] },
    onViewChange: (next) => next.columns satisfies string[],
  }).update({ view: null });

  // The rows behind a pivot's cell (issue #330).
  pivot.addEventListener("opengrid-drill-down", (event) => {
    event.detail.query.source satisfies string;
    event.detail.query.filter satisfies Record<string, unknown> | undefined;
    event.detail.row satisfies (string | number | boolean | null)[];
    event.detail.measure satisfies string;
  });
  connect(pivot, { onDrillDown: (detail) => detail.column satisfies unknown[] });
  const drilled: OpengridPivotAttributes = { "drill-down": "" };
  void drilled;
  // … which is what the grid's `filter` attribute takes.
  const behind: OpengridGridAttributes = { filter: JSON.stringify({ field: "country", op: "is_null" }) };
  void behind;
  // A row the page mutes by a boolean field, and the word it is described with.
  const muted: OpengridGridAttributes = { "row-muted": "inactive" };
  void muted;
  module.set_texts(grid, { rowMuted: "archived" });

  // Events: the detail is typed on the element and on the document.
  grid.addEventListener("opengrid-selection-change", (event) => {
    event.detail satisfies SelectionChangeDetail;
    event.detail.count satisfies number;
    // The two shapes narrow on `keys`: by key there are no positions.
    if (event.detail.keys) {
      event.detail.keys satisfies unknown[];
      event.detail.rows satisfies undefined;
      // @ts-expect-error a selection by key has no ranges
      event.detail.ranges[0];
    } else {
      event.detail.rows satisfies number[];
      event.detail.ranges[0]?.from satisfies number | undefined;
    }
  });
  grid.addEventListener("opengrid-cell-change", (event) => {
    event.detail satisfies CellChangeDetail;
    event.detail.previous satisfies string;
  });
  document.addEventListener("opengrid-view-change", (event) => {
    event.detail.view.density satisfies View["density"];
  });
  grid.addEventListener("opengrid-selection-change", (event) => {
    // @ts-expect-error — a selection has rows, not cells
    void event.detail.cells;
  });

  module.register();

  // The print table of the view (issue #334): its row count, or null.
  (await module.prepare_print(grid)) satisfies number | null;

  // The query of the view, for an export.
  const query = module.get_query(grid);
  if (query) {
    query.select satisfies string[];
    query.sort[0]?.direction satisfies "asc" | "desc" | undefined;
    query.sort[0]?.nulls satisfies "first" | "last" | undefined;
    // @ts-expect-error — the view's query has no window
    void query.limit;

    // `exportRows`: any provider, a `Blob` back.
    const controller = new AbortController();
    const blob: Blob = await exportRows(rest, query, {
      format: "csv",
      delimiter: ";",
      null: "\\N",
      signal: controller.signal,
      onProgress: ({ rows, total }) => rows satisfies number,
    });
    void blob;
    await exportRows(local, query, { format: "json", chunkSize: 1_000, maxRows: 50_000 });
    // XLSX is a format (issue #72); only a server writes it, which the types
    // cannot tell from the provider — `exportRows` refuses it at run time.
    await exportRows(local, query, { format: "xlsx" });
    // @ts-expect-error — CSV, JSON or XLSX, nothing else
    await exportRows(local, query, { format: "xls" });
    // @ts-expect-error — not an option
    await exportRows(local, query, { filename: "orders.csv" });
    // @ts-expect-error — an export is of a view's rows, not of groups
    await exportRows(local, { ...query, group: ["country"] });

    // The server's export: one request, the same options without pieces.
    const file: Blob = await rest.export(query, {
      format: "json",
      signal: controller.signal,
      maxRows: 50_000,
      onProgress: ({ total }) => total satisfies number,
    });
    void file;
    await rest.export(query, { delimiter: ";", bom: false, protectFormulas: false });
    // @ts-expect-error — there are no pieces to size
    await rest.export(query, { chunkSize: 1_000 });
    // @ts-expect-error — optional on a provider, and the tab has none: `exportRows` pieces it
    await local.export(query);

    // A rejection is an `Error` with fields: a page switches on the code.
    try {
      await exportRows(rest, query);
    } catch (error) {
      if ((error as Error).name === "AbortError") return;
      const refused = error as CodedError;
      refused.message satisfies string;
      refused.status satisfies number | undefined;
      refused.path satisfies string | undefined;
      refused.code satisfies ErrorCode | undefined;
      switch (refused.code) {
        case "busy":
        case "limit_exceeded":
        case "data":
        case "too_many_rows":
        case "source_changed":
          break;
        // @ts-expect-error — 503 is `busy`; there is no such code
        case "unavailable":
          break;
        default:
          break;
      }
    }
  }
  // A provider hears the signal as its third argument; one written for two still fits.
  const cancellable: Provider = {
    execute: async (json, _mode, options) => (options?.signal?.aborted ? "" : json),
  };
  module.set_provider(grid, cancellable);

  // The pivot as it is shown, as CSV.
  const csv = module.get_pivot(pivot, { delimiter: ";", bom: false, null: "\\N" });
  csv satisfies string | null;
  module.get_pivot(pivot);
  // @ts-expect-error — a misspelt option is not an option
  module.get_pivot(pivot, { delimeter: ";" });
  // @ts-expect-error — `bom` is a boolean, not the text of one
  module.get_pivot(pivot, { bom: "false" });

  // The pivot as a workbook, from the server (issue #331).
  const pivots = createPivotProvider({ url: "/", source: "o" });
  const workbook: Blob = await exportPivot(pivots, pivot, {
    format: "xlsx",
    signal: new AbortController().signal,
  });
  void workbook;
  await exportPivot(rest, pivot, { format: "xlsx" });
  // @ts-expect-error — the words are the element's, not an option
  await exportPivot(pivots, pivot, { format: "xlsx", texts: { total: "Summe" } });
  // The provider's method has a query and no element: there they are handed over.
  await rest.exportPivot(
    { source: "o", rows: ["country"], columns: [], values: [{ fn: "count", as: "n" }] },
    { format: "xlsx", texts: { total: "Summe", subtotal: "Summe {value}" } },
  );
  // @ts-expect-error — the engine in the tab writes no workbook
  await exportPivot(local, pivot, { format: "xlsx" });
  // @ts-expect-error — a pivot's CSV is `get_pivot`
  await exportPivot(pivots, pivot, { format: "csv" });
  // @ts-expect-error — the format is not optional
  await exportPivot(pivots, pivot, {});

  // `connect`: the same shapes, from one object.
  const connection = connect(grid, {
    provider: local,
    texts: { lang: "de" },
    presentation: { amount: { aggregate: "sum" } },
    view: { sort: [{ field: "amount", direction: "desc" }] },
    onViewChange: (next) => connection.update({ view: next }),
    onSelectionChange: (detail) => detail.rows satisfies number[] | undefined,
    onCellChange: (detail) => detail.column satisfies string,
  });
  (await connection.ready).fallback satisfies boolean;
  connection.update({ texts: undefined, view: null });
  connection.update();
  connect(table, { provider: local, defaultView: { density: "compact" } }).disconnect();
  // @ts-expect-error — `presentation`, not `columns`: that is the attribute
  connection.update({ columns: { amount: { aggregate: "sum" } } });
  // @ts-expect-error — the callback gets the view, not the event
  connect(grid, { onViewChange: (event: CustomEvent) => event.detail });

  // Editing through `connect` (issue #206).
  const editing = connect(grid, {
    actions: [{ id: "remove", label: "Remove" }],
    cellTemplates: { name: ({ text }) => text },
    detailRenderer: (record, key) => `${String(record["name"])} (${String(key)})`,
    validators: { seats: (value) => (value ? null : { level: "error", message: "Required." }), name: { validate: () => null, block: true } },
    onRowAdd: async (detail) => ({ state: "saved", key: detail.values["id"] ?? null }),
    onPaste: (detail) => detail.changes.length satisfies number,
    onBulkChange: (detail) => detail.keys,
    onRowAction: (detail) => detail.id satisfies string,
    toolbarItems: [{ id: "export", label: "Export", items: [{ id: "pdf", label: "PDF" }] }],
    onToolbarAction: (detail) => detail.id satisfies string,
    onSourceReplaced: (detail) => detail.name satisfies string,
  });
  connect(grid, { onRowAdd: () => ({ state: "error", message: "Exists already." }) });
  connect(grid, { onRowAdd: () => undefined });
  editing.setCellState(1, "seats", "saved");
  editing.setValues([{ key: 1, column: "total", value: 3 }]);
  // @ts-expect-error — an error says why
  connect(grid, { onRowAdd: () => ({ state: "error" }) });
  // @ts-expect-error — a cell is saving, saved, an error or invalid
  editing.setCellState(1, "seats", "done");
  // @ts-expect-error — an action has a label
  connect(grid, { actions: [{ id: "remove" }] });
  connection.disconnect();
}

// Plain rows to a table (issue #460).
export async function plainRows(grid: HTMLElement): Promise<void> {
  const rows = [{ id: 1, name: "Ada" }];
  const schema: string = inferSchema(rows);
  const shown = await fromRows(grid, rows);
  await fromRows(grid, rows, { schema: shown.schema, provider: createWorkerProvider() });
  shown.connection.disconnect();
  await shown.provider.loadRows("rows", rows, schema);
  // @ts-expect-error — the schema is the JSON text `loadRows` takes
  await fromRows(grid, rows, { schema: { fields: [] } });
  // @ts-expect-error — rows are objects keyed by field name
  inferSchema([1, 2]);
  const { columns, formats } = suggestColumns(schema, { rowKey: "id", distinct: { name: 3 } });
  const loaded = await loadOpengrid();
  if (!loaded.fallback) {
    loaded.module.set_columns(grid, columns);
    loaded.module.set_formats(grid, formats);
  }
  // @ts-expect-error — the schema is the JSON text, not the parsed object
  suggestColumns({ fields: [] });
}
