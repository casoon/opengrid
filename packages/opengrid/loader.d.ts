/// <reference lib="dom" />
/**
 * Types for `@casoon/opengrid`.
 *
 * Written by hand after `docs/api.md`, which is the source: everything a page
 * can rely on is typed here, and nothing else. The freeze test in
 * `crates/opengrid-web-components/src/api.rs` fails when a frozen name is
 * missing from this file, so the two cannot drift apart silently.
 *
 * The module functions (`set_provider`, `set_view`, …) are reached through
 * `loadOpengrid()`: `(await loadOpengrid()).module`.
 */

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

export interface LoadOptions {
  /** The wasm-bindgen glue of the element module; defaults to the packaged one. */
  moduleUrl?: URL | string;
  /** An explicit `.wasm` URL, if it is not next to the glue. */
  wasmUrl?: URL | string;
}

/**
 * What `loadOpengrid()` answers. `fallback` is `true` when the WebAssembly
 * module could not be loaded and a plain-DOM stand-in was installed instead —
 * then there is no module to call.
 */
export type LoadResult =
  | { fallback: false; module: OpengridModule }
  | { fallback: true; module?: undefined };

/** Loads the WASM module and registers the three elements; runs once. */
export function loadOpengrid(options?: LoadOptions): Promise<LoadResult>;

/** The functions of the element module. */
export interface OpengridModule {
  /** Attaches the data source. Call {@link OpengridModule.set_texts} first. */
  set_provider(host: HTMLElement, provider: Provider): void;
  /** Overrides any subset of the texts; call it before `set_provider`. */
  set_texts(host: HTMLElement, texts: Texts | null): void;
  /** Per-column display formatting. Never reaches a query. */
  set_formats(host: HTMLElement, formats: Formats): void;
  /** Per-column editor choices: `{ customer: ["Alpha", "Beta"] }`. */
  set_choices(host: HTMLElement, choices: Choices): void;
  /** The whole view as one value; `null` before the element is connected. */
  get_view(host: HTMLElement): View | null;
  /**
   * A pivot's view: `get_view<PivotView>(pivot)`. An overload of its own, so
   * a grid's view is never widened to either kind.
   */
  get_view<V extends PivotView>(host: HTMLElement): V | null;
  /**
   * Applies a view in one step and one query. Parts left out keep their default.
   * `options.notice` is said once, with the result (issue #146).
   */
  set_view(host: HTMLElement, view: ViewInput, options?: SetViewOptions): void;
  /** A pivot's view: `rows`, `columns` and `values` at once, one query. */
  set_view(host: HTMLElement, view: PivotViewInput, options?: SetViewOptions): void;
  /** Per-column presentation; narrows what the schema allows, never widens it. */
  set_columns(host: HTMLElement, columns: Columns): void;
  /**
   * The query of the current view without a window — what an export sends.
   * `null` without a query, with a filter that does not hold, and for the
   * table and the pivot.
   */
  get_query(host: HTMLElement): ViewQuery | null;
  /**
   * The header texts of the columns shown that stand under a band, by field name:
   * `{ city: "Address · City" }` (issue #353). Pass it to `exportRows` as
   * `headers`; the print table uses the same texts. Columns without a band are
   * not in it.
   */
  get_export_headers(host: HTMLElement): Record<string, string>;
  /**
   * The pivot as it is shown, as CSV text: one header line (`2025 · total`),
   * every row including subtotals and the grand total, the element's labels.
   * `null` while nothing is shown, and for the grid and the table. Throws on an
   * unknown or mistyped option, and on a shown answer it cannot read (cells
   * that do not match its row dimensions and columns — a custom provider's).
   * Values are in the canonical wire notation: a float `2` reads `2.0`.
   */
  get_pivot(host: HTMLElement, options?: CsvOptions): string | null;
  /**
   * Builds the grid's print table (issue #334): every match of the view as a
   * native table that only `@media print` shows, in place of the grid, until
   * `afterprint`. Await it, then call `window.print()`. Resolves with the
   * number of rows; with `null` where `get_query` answers `null`, and for the
   * table and the pivot, which print as they are. Rejects with the provider's
   * error, and with the code `too_many_rows` for more than 10 000 matches.
   */
  prepare_print(host: HTMLElement): Promise<number | null>;
  /**
   * What became of an edit the page saves (issue #153). `key` is the record's
   * `row-key` value as `opengrid-cell-change` gave it. `saved` clears the
   * unsaved mark; `error` keeps the value and says `message` in the live
   * region. The cell's part is then `cell cell-<state>` (`::part(cell-error)`);
   * the focus never moves.
   * Requires `row-key`.
   */
  set_cell_state(
    host: HTMLElement,
    key: WireValue,
    column: string,
    state: CellState,
    message?: string,
  ): void;
  /**
   * Values the page computes, shown in place of the source's — not edits: no
   * unsaved mark, no event. The column is `readonly` in `set_columns`.
   * Requires `row-key`.
   */
  set_values(host: HTMLElement, values: CellValue[]): void;
  /**
   * Gives every row actions (issue #189): one trailing column each, a button per
   * row. Click, or `Enter`/`Space` on the cell, fires `opengrid-row-action`.
   * The label is the accessible name; group headers and the total have no button.
   */
  set_actions(host: HTMLElement, actions: RowAction[]): void;
  /**
   * The page's own items in the cell menu (issue #524), after the grid's:
   * a long-press, a right click, `Shift`+`F10` or the context-menu key opens
   * it. `column` offers an item on that one column only. Choosing one fires
   * `opengrid-cell-action`. The grid only.
   */
  set_cell_actions(host: HTMLElement, actions: CellAction[]): void;
  /**
   * The page's own items in the toolbar (issue #531), after the grid's own
   * controls and before the `toolbar-end` slot: a button, a menu button (with
   * `items`) or an item that cannot act (`disabled` with its `reason`). Choosing
   * one fires `opengrid-toolbar-action`. Checked like `set_columns`: a problem
   * is said in the status line and none of the call is applied. Shown with the
   * `toolbar` attribute. The grid only.
   */
  set_toolbar(host: HTMLElement, items: ToolbarItem[]): void;
  /**
   * What became of a row the reader added (issue #183), by the `provisionalKey`
   * `opengrid-row-add` gave. `saved` takes the record's `row-key` as `detail`
   * when it has one now; `error` takes the message, said in the live region.
   */
  set_row_state(
    host: HTMLElement,
    provisionalKey: string,
    state: "saving" | "saved" | "error",
    detail?: WireValue | string,
  ): void;
  /**
   * Validators that run while the reader types (issue #188). A function never
   * blocks the commit; `{ validate, block: true }` blocks on an `error`.
   */
  set_validators(host: HTMLElement, validators: Record<string, Validator | ValidatorRule>): void;
  /**
   * The DOM node a cell shows instead of its text (issue #317). A function per
   * column; never an HTML string. The source's value stays what search, export
   * and events read. The grid only.
   */
  set_cell_templates(host: HTMLElement, templates: Record<string, CellTemplate>): void;
  /**
   * The function that builds the panel under an open row (issue #318); `null`
   * takes the panels away. Needs a `row-key`; not offered grouped or as a tree.
   */
  set_detail_renderer(host: HTMLElement, renderer: DetailRenderer | null): void;
  /**
   * The page's presets (issue #532): named views the reader switches between in
   * a segmented control in the toolbar — a `radiogroup`, one tab stop, the
   * arrows choose. The first is the default; a preset without a `filter` shows
   * every row. The chosen one is and-ed onto the page's `filter` and the
   * reader's in every query, is the view's `preset`, and is not a chip. A list
   * that is refused is applied not at all, and said in the status line.
   * `{ counts: true }` puts each preset's rows in its label, one query per
   * preset. The grid only.
   */
  set_presets(host: HTMLElement, presets: Preset[], options?: PresetOptions): void;
  /**
   * Runs the grid's query again over a source that changed, keeping the view,
   * the focus by record, the selection by key and the history (issue #328).
   */
  refresh(host: HTMLElement): void;
  /** Defines the three elements. `loadOpengrid()` calls it. */
  register(): void;
}

// ---------------------------------------------------------------------------
// Connecting
// ---------------------------------------------------------------------------

/**
 * What `connect` supplies an element with. Each is one module function —
 * `presentation` is `set_columns`, named apart from the `columns` attribute —
 * and the callbacks receive the event's `detail`.
 */
export interface ConnectOptions {
  provider?: Provider;
  texts?: Texts;
  formats?: Formats;
  /** Per-column presentation, as `set_columns` takes it (type {@link Columns}). */
  presentation?: Columns;
  choices?: Choices;
  /**
   * The view, controlled: written whenever it differs from what the grid shows
   * — after the reader sorted, passing the same view again puts it back. Writing
   * back what the grid just reported costs nothing. `undefined` or `null`: the
   * grid leads.
   */
  view?: ViewInput | null;
  /** The view, uncontrolled: applied once, then the grid leads. */
  defaultView?: ViewInput;
  /** The reader changed the view. Not called for views `connect` wrote. */
  onViewChange?: (view: View) => void;
  onSelectionChange?: (detail: SelectionChangeDetail) => void;
  onCellChange?: (detail: CellChangeDetail) => void;
  /** `set_actions`: compared by value. The grid only. */
  actions?: RowAction[];
  /** `set_cell_actions`: compared by value. The grid only. */
  cellActions?: CellAction[];
  /** `set_toolbar`: compared by value. The grid only. */
  toolbarItems?: ToolbarItem[];
  /** `set_presets`: compared by value. The grid only. */
  presets?: Preset[];
  /** The second argument of `set_presets`, with `presets`. The grid only. */
  presetOptions?: PresetOptions;
  /** `set_cell_templates`: functions compare by identity, as in `formats`. The grid only. */
  cellTemplates?: Record<string, CellTemplate>;
  /** `set_detail_renderer`: compared by identity. The grid only. */
  detailRenderer?: DetailRenderer | null;
  /** `set_validators`: functions compare by identity, as in `formats`. The grid only. */
  validators?: Record<string, Validator | ValidatorRule>;
  /**
   * The reader added a row (`add-row`). The answer is the row's state
   * (`set_row_state`): a promise shows `saving` until it settles — resolved
   * with nothing, the row is saved — a rejection is an `error` with its
   * message, and no answer at all leaves the row to the page. Not answered
   * for an undone add.
   */
  onRowAdd?: (detail: RowAddDetail) => RowAnswer | Promise<RowAnswer | void> | void;
  onPaste?: (detail: PasteDetail) => void;
  onBulkChange?: (detail: BulkChangeDetail) => void;
  onRowAction?: (detail: RowActionDetail) => void;
  onCellAction?: (detail: CellActionDetail) => void;
  onToolbarAction?: (detail: ToolbarActionDetail) => void;
  /** A value of a pivot with `drill-down` was pressed. The pivot only. */
  onDrillDown?: (detail: DrillDownDetail) => void;
  /** The provider loaded the grid's source again (`loadRows`); the grid asks anew. */
  onSourceReplaced?: (detail: SourceReplacedDetail) => void;
}

/** What `onRowAdd` says became of the row; `key` is its `row-key` now. */
export type RowAnswer =
  | { state: "saving" }
  | { state: "saved"; key?: WireValue }
  | { state: "error"; message: string };

/**
 * What a page writes into the grid's cells, on a {@link Connection} and on each
 * component's ref. Both wait for the module. The grid only; both need `row-key`.
 */
export interface CellWrites {
  /** `set_cell_state`: what became of an edit the page saves. */
  setCellState(key: WireValue, column: string, state: CellState, message?: string): void;
  /** `set_values`: values the page computes, in a `readonly` column. */
  setValues(values: CellValue[]): void;
}

/** `connect`'s options for `<opengrid-pivot>`: its view is a {@link PivotView}. */
export type PivotConnectOptions = Omit<ConnectOptions, "view" | "defaultView" | "onViewChange"> & {
  view?: PivotViewInput | null;
  defaultView?: PivotViewInput;
  onViewChange?: (view: PivotView) => void;
};

export interface Connection<O = ConnectOptions> extends CellWrites {
  /** Settles once the module is loaded and the options are applied. */
  ready: Promise<LoadResult>;
  /**
   * Applies what changed. A key left out keeps its value; a key given as
   * `undefined` resets it — except `provider`, and `view`, where it means the
   * grid leads.
   */
  update(options?: O): void;
  /** Removes the listeners. The element keeps its state. */
  disconnect(): void;
}

/**
 * Supplies an element from one options object — in the right order, once the
 * module is loaded, asking once — and keeps it supplied. The view needs the
 * element in the document: on one that is not, the view and the provider wait
 * together for the next `update`. The module is loaded with `loadOpengrid()`;
 * a page that needs its own URLs calls `loadOpengrid(options)` first.
 */
export function connect(host: HTMLElement, options?: ConnectOptions): Connection;
export function connect(
  host: HTMLElement,
  options: PivotConnectOptions,
): Connection<PivotConnectOptions>;

// ---------------------------------------------------------------------------
// From plain rows (issue #460)
// ---------------------------------------------------------------------------

/**
 * The schema JSON of `rows`, read from every row, as `loadRows` takes it: a
 * boolean is `bool`; a number `int64` when every value of the field is an
 * integer, else `float64` (with a warning: money wants a `decimal`); a string
 * `date` when every value is a `YYYY-MM-DD` day, else `utf8`; a field `null` or
 * missing in a row is nullable. Throws a {@link CodedError} with code `"cannot_infer"`,
 * naming row and field, for values of two kinds in one field, an integer
 * beyond 2^53, a number that is not finite, a bigint, an object, a list, or a
 * field with no value in any row.
 */
export function inferSchema(rows: readonly Record<string, unknown>[]): string;

export interface SuggestColumnsOptions {
  /** The field that names a row. It is read-only, monospaced, muted and narrow. */
  rowKey?: string;
  /**
   * How many distinct values each field has, where the caller knows. The function never counts: a
   * field with at most 12 values and a count here gets a `list` facet.
   */
  distinct?: Record<string, number>;
}

/** What {@link suggestColumns} suggests: what `set_columns` and `set_formats` take. */
export interface ColumnSuggestions {
  columns: Columns;
  formats: Formats;
}

/**
 * What the schema suggests for how the columns look, in the two objects a page hands to
 * `set_columns` and `set_formats` — to log, change and pass on. The key field: read-only, mono,
 * muted, narrow. An integer or a decimal: `align: "end"` and `aggregate: "sum"`; a float: `align:
 * "end"`. A date: a `date` format. A text or an integer with at most 12 distinct values (`distinct`
 * says how many, it is never counted): `facet: "list"`. A field no rule fits is left out. Throws
 * an `Error` for a schema that is not the JSON text of `{ fields }`, a `rowKey` or `distinct` name
 * the schema does not have, and a count that is not a whole number.
 */
export function suggestColumns(schema: string, options?: SuggestColumnsOptions): ColumnSuggestions;

export interface FromRowsOptions {
  /** The schema JSON; wins over inference. */
  schema?: string;
  /** Where the rows go; a new `createWorkerProvider()` by default. */
  provider?: EngineProvider;
}

export interface FromRowsResult {
  /** The schema the rows were loaded with — given or inferred. */
  schema: string;
  provider: EngineProvider;
  connection: Connection;
}

/**
 * Rows to a table in one call: the schema (given, or {@link inferSchema}), a
 * provider, the rows loaded into it and the element connected. `datasource`
 * becomes `rows` and `columns` every field where the element has none. For
 * `<opengrid-grid>` and `<opengrid-table>`.
 */
export function fromRows(
  host: HTMLElement,
  rows: readonly Record<string, unknown>[],
  options?: FromRowsOptions,
): Promise<FromRowsResult>;

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

/**
 * What a provider's `execute` answers: the result as JSON, or the binary result
 * form (`application/vnd.opengrid.columns`) as bytes. The elements and
 * `exportRows` read both.
 */
export type Answer = string | Uint8Array | ArrayBuffer;

/**
 * Where the data comes from. A seam, not a class: anything with an `execute`
 * method fits. `queryJson` is the query as JSON; the answer is the result as
 * JSON or in the binary form, or a Promise of it. `mode` is the element's
 * `mode` attribute, `""` without one. `options` is optional and new: a
 * provider written for two arguments still fits.
 */
export interface Provider {
  execute(queryJson: string, mode: string, options?: ExecuteOptions): Answer | Promise<Answer>;
  /**
   * Optional: a pivot JSON in, the pivot's answer out (issue #28).
   * `<opengrid-pivot>` calls it when it is there, `execute` otherwise. The
   * tab, worker and pivot providers have it.
   */
  pivot?(pivotJson: string, mode: string, options?: ExecuteOptions): Answer | Promise<Answer>;
  /**
   * Optional: where the queries run. The grid names it in its footer, beside
   * the number of queries asked for what is shown; the built-in providers set
   * it. A provider without it is shown with the count alone.
   */
  kind?: ProviderKind;
  /**
   * Optional: what the source `source` is (issue #528) — `{ name, schema }`, the
   * schema being the source's own, with the `from` of a derived field. The grid
   * asks it once per `datasource` (again when the source is replaced) to learn
   * which fields are derived; they are read-only. Every built-in provider has
   * it — the REST one for its one source — and a provider without it keeps every
   * field as the result's schema says.
   */
  describe?(source: string): Promise<SourceDescription>;
  /**
   * Optional: the whole export of `query` in one go. `exportRows` uses it when
   * it is there instead of fetching pieces over `execute` —
   * `createRestProvider` has it, as `POST /export/{source}`.
   */
  export?(query: ViewQuery, options?: ProviderExportOptions): Promise<Blob>;
}

/**
 * The third argument of `execute`. `signal` aborts the request: the REST,
 * pivot and hybrid providers hand it to `fetch`; the tab and the worker cannot
 * stop a query that has started and ignore it — their answer is dropped.
 */
export interface ExecuteOptions {
  signal?: AbortSignal;
}

/** A provider over an engine that holds data: the tab or a worker. */
export interface EngineProvider extends Provider {
  /** Loads CSV bytes as the source `name`, against a schema (JSON). */
  load(name: string, bytes: ArrayBuffer | Uint8Array, schema: string): Promise<void>;
  /**
   * Loads a CSV file piece by piece as the source `name` (issue #427): a `File` or
   * `Blob` (read a slice at a time), a `ReadableStream` of bytes or an async
   * iterable of them. Only a piece and the columns are in the engine's memory, not
   * the whole file as well. The pieces may end anywhere. A name that is already
   * loaded is replaced, all or nothing; a piece that cannot be read rejects with
   * the line, and the old source stays.
   */
  loadStream(
    name: string,
    source: Blob | ReadableStream<Uint8Array> | AsyncIterable<Uint8Array>,
    schema: string,
    options?: { chunkSize?: number },
  ): Promise<void>;
  /**
   * Loads rows the page already holds as the source `name` (issue #182): an
   * array of objects keyed by field name — or that array as JSON text — with
   * values in the wire notation of the result (decimals as strings, dates as
   * `YYYY-MM-DD`). The schema stays required. A name that is already loaded is
   * replaced, all or nothing; a grid on it re-runs its query and keeps its view.
   * A value that does not fit its field rejects with the row and field named.
   */
  loadRows(name: string, rows: readonly Record<string, unknown>[] | string, schema: string): Promise<void>;
  /** Called by `set_provider`; the grid is told when a source it shows is replaced. */
  watch(host: HTMLElement): void;
  /**
   * Frees the source `name` (issue #459) and resolves with whether there was one.
   * The engine's memory does not shrink — WebAssembly memory only grows — but the
   * next load takes the room the table had: unloading before loading again needs
   * one table's room instead of two, at the price of no data while the load runs.
   * A grid on the name answers its next query with an unknown source.
   */
  unload(name: string): Promise<boolean>;
  /**
   * What the source `name` is (issue #528): `{ name, schema }`, the schema as the
   * source was loaded with it, with the `from` of a derived field. Rejects for a
   * source that is not loaded.
   */
  describe(name: string): Promise<SourceDescription>;
  /** What the engine holds: its memory and each source's size (issue #70). */
  stats(): Promise<EngineStats>;
  /** Stops a worker; a no-op in the tab. */
  terminate(): void;
}

/** What an engine holds, from `stats()` of an engine provider. */
export interface EngineStats {
  kind: "local" | "worker";
  /** The engine module's WASM linear memory in bytes — it only grows. */
  memory: number;
  /** Every loaded source, by name. */
  sources: { name: string; rows: number; columns: number; bytes: number }[];
}

/** The engine of the engine module, as `createLocalProvider` uses it. */
export interface Engine {
  load_csv(name: string, bytes: Uint8Array, schema: string): void;
  /** Reads a CSV file in pieces (issue #427): `begin_csv`, `push_csv` for each piece, `end_csv`. */
  begin_csv(name: string, schema: string, sizeHint: number): void;
  push_csv(bytes: Uint8Array): void;
  end_csv(): void;
  /** Drops a file `begin_csv` started. */
  abort_csv(): void;
  /** Rows as JSON text (an array of objects); replaces a source of that name (issue #182). */
  load_rows(name: string, rowsJson: string, schema: string): void;
  /** The result as JSON. */
  execute(queryJson: string): string;
  /** The result in the binary form — what the tab and worker providers answer. */
  execute_columns(queryJson: string): Uint8Array;
  /**
   * Gives the engine its collator: `sort_keys` of the collation module
   * (`collation/opengrid_collation.js`). A sort key that names a locale needs
   * it; the providers of the package load the module and call this when a
   * query first sorts by one.
   */
  set_collator(sortKeys: (locale: string, texts: Uint8Array, ends: Uint32Array) => Uint8Array): void;
  /** Frees the source `name`; whether there was one (issue #459). */
  unload(name: string): boolean;
  /** The schema of the source `name`, as JSON, with the `from` of a derived field (issue #528). */
  describe(name: string): string;
  /** What it holds, as JSON (see `EngineStats`). */
  stats(): string;
  /** A pivot over the engine's sources, as JSON (issue #28). */
  pivot(pivotJson: string): string;
  /** The same pivot in the binary form — what the tab and worker providers answer. */
  pivot_columns(pivotJson: string): Uint8Array;
  /**
   * The query of a view on a grid with these `columns` (a JSON array), as
   * JSON — what `get_query()` answers once the view is applied (issue #144).
   * Throws for a view naming an unknown column or a value its column cannot hold.
   */
  view_query(source: string, columnsJson: string, viewJson: string): string;
}

/** What a server says a source is. */
export interface SourceDescription {
  name: string;
  /** The source's schema, `{ fields: [{ name, type, nullable, from? }] }`. */
  schema: unknown;
  /** Only a server says it. */
  capabilities?: unknown;
  /** Only a server says it. */
  pivot_limits?: unknown;
}

export interface RestProvider extends Provider {
  /** `GET /source/{name}`: what a `Planner` needs to split queries. */
  describe(): Promise<SourceDescription>;
  /**
   * `POST /export/{source}`: every row of `query` in one streamed request, in
   * the notation `exportRows` writes. The server's rules are `/query`'s; its
   * bound is `max_export_rows`. `maxRows` refuses before the body is read,
   * `onProgress` hears the end, `signal` aborts the download too.
   */
  export(query: ViewQuery, options?: ProviderExportOptions): Promise<Blob>;
  /** `POST /pivot/{source}?format=xlsx`: see {@link PivotProvider.exportPivot}. */
  exportPivot(pivotQuery: PivotQuery, options: ProviderPivotExportOptions): Promise<Blob>;
}

/** What `createPivotProvider` answers. */
export interface PivotProvider extends Provider {
  /**
   * `POST /pivot/{source}?format=xlsx`: the pivot of `pivotQuery` as an XLSX
   * file — one flat sheet, the table a pivot's CSV is, with numbers and dates
   * as cells of their type. The server's rules are `/pivot`'s; its bounds are
   * the pivot's limits and `max_xlsx_rows`. `exportPivot` builds the query
   * from an element, and takes its words from it.
   */
  exportPivot(pivotQuery: PivotQuery, options: ProviderPivotExportOptions): Promise<Blob>;
}

/** The `Planner` of the engine module, as `createHybridProvider` uses it. */
export interface PlannerLike {
  /** The plan as JSON: `{ mode, describe, steps, source, client }`. */
  plan(queryJson: string, mode: string): string;
  /** Finishes the client half over the source's answer; the result as JSON. */
  finish(clientQueryJson: string, resultJson: string): string;
  /** The collator for the client half, as `Engine.set_collator`. */
  set_collator(sortKeys: (locale: string, texts: Uint8Array, ends: Uint32Array) => Uint8Array): void;
  /** The same over an answer in the binary form; the result as bytes. */
  finish_columns(clientQueryJson: string, result: Uint8Array): Uint8Array;
}

/** The plan `createHybridProvider` hands to `onPlan` before anything is sent. */
export interface ExecutionPlan {
  mode: Mode;
  /** One line for tools: `source: filter · sort | client: group · aggregate`. */
  describe: string;
  steps: string[];
  source: unknown;
  /** The half the tab finishes; `null` when the source answers everything. */
  client: unknown;
}

export interface ServerOptions {
  /** The server's base URL. */
  url: string;
  /** The configured data source name. */
  source: string;
  /** Bearer token; the server refuses without one. */
  token?: string;
  /**
   * Opens `GET /watch/{source}` and tells the grids on this provider with
   * `opengrid-source-changed` when the server says the source changed (issue #328).
   * Off by default; a server may not offer it.
   */
  watch?: boolean;
}

/** The engine on the main thread. */
export function createLocalProvider(engine: Engine): EngineProvider;

/**
 * The engine in a module worker, started lazily and once. Without `moduleUrl`
 * it is the engine the package ships, `engine/opengrid_wasm.js` next to the
 * loader. `moduleUrl` and `wasmUrl` travel to the worker by `postMessage`, so
 * they are strings — a `URL` object cannot be copied there; pass `url.href`.
 */
export function createWorkerProvider(options?: {
  moduleUrl?: string;
  wasmUrl?: string;
  workerUrl?: URL | string;
}): EngineProvider & { readonly worker: Worker | undefined };

/** `POST /query/{source}` of an `opengrid-server`. */
export function createRestProvider(options: ServerOptions): RestProvider;

/** `POST /pivot/{source}` — a whole pivot in one request. */
export function createPivotProvider(options: ServerOptions): PivotProvider;

/** Splits each query between a remote source and the engine in the tab. */
export function createHybridProvider(options: {
  remote: Provider;
  planner: PlannerLike;
  mode?: Mode;
  onPlan?: (plan: ExecutionPlan) => void;
}): Provider;

// ---------------------------------------------------------------------------
// Exporting
// ---------------------------------------------------------------------------

/** What `onProgress` hears after each piece. */
export interface ExportProgress {
  /** Rows written so far. */
  rows: number;
  /** Every match, from the first piece's `total_count`. */
  total: number;
}

/**
 * How `exportRows` fetches and writes: its own keys, plus the
 * {@link CsvOptions} `get_pivot` takes too. Any other key is an error, and so
 * is a CSV option on a JSON or XLSX export.
 */
export interface ExportOptions extends CsvOptions {
  /**
   * `"csv"` (the default), `"json"` — an array of row objects — or `"xlsx"`, a
   * workbook: written by the server where the provider exports there
   * (`createRestProvider`), and in the tab for any other provider by a module
   * of its own that `exportRows` loads the first time (`@casoon/opengrid/xlsx/`,
   * about 250 KB brotli). The tab holds the whole workbook in memory, so
   * `maxRows` bounds it — 250 000 by default there — and more rows than an Excel
   * sheet holds (1 048 575) is an error.
   */
  format?: "csv" | "json" | "xlsx";
  /** Rows per request; 10 000 by default, the server's `max_limit`. */
  chunkSize?: number;
  /**
   * More matches than this is an error, never a truncated file; 1 000 000 by
   * default, and 250 000 for an XLSX written in the tab.
   */
  maxRows?: number;
  /**
   * Header texts by field name for CSV and XLSX, `{ city: "Address · City" }`
   * (issue #353); `get_export_headers(grid)` answers them for a grid with bands.
   * A column without one keeps its field name. A JSON export has no header row
   * and refuses the option. The server takes each as a parameter,
   * `header.<column>`.
   */
  headers?: Record<string, string>;
  /** Called after each piece. */
  onProgress?: (progress: ExportProgress) => void;
  /** Aborts the export: it rejects with an `AbortError` and gives no `Blob`. */
  signal?: AbortSignal;
}

/**
 * What a provider's `export` takes: {@link ExportOptions} without
 * `chunkSize` — there are no pieces to size. Any other key is an error.
 */
export type ProviderExportOptions = Omit<ExportOptions, "chunkSize">;

/**
 * Every match of `query` — as `get_query(host)` gives it — through `provider`,
 * in pieces, as a `Blob` of `text/csv;charset=utf-8` or `application/json`.
 * Raw values in the wire notation, a header of field names. The sort is made
 * total by appending every selected column not yet in it, ascending; within a
 * tie the export follows the columns, not the grid. A source whose count
 * changes between two pieces is refused with an error, not exported. A
 * provider with an `export` method gets the same query in one request instead.
 */
export function exportRows(provider: Provider, query: ViewQuery, options?: ExportOptions): Promise<Blob>;

/** A pivot query, as `POST /pivot/{source}` takes it. */
export interface PivotQuery {
  source: string;
  rows: string[];
  columns: string[];
  values: PivotMeasure[];
  sort?: PivotSort[];
  filter?: Record<string, unknown>;
}

/** How a pivot is exported as a workbook. Any other key is an error. */
export interface PivotExportOptions {
  /** `"xlsx"`, the one format the server writes a pivot in; its CSV is `get_pivot`. */
  format: "xlsx";
  /** Aborts the request: it rejects with an `AbortError` and gives no `Blob`. */
  signal?: AbortSignal;
}

/**
 * What a provider's `exportPivot` takes: {@link PivotExportOptions}, and the
 * words the server writes where the data has none. The method has a query and
 * no element, so they are handed to it; the function `exportPivot` reads them
 * from the element.
 */
export interface ProviderPivotExportOptions extends PivotExportOptions {
  /**
   * `total`, `subtotal` (with `{value}`), `noValue` and `emptyValue`, and what
   * a calculated measure is shown as — `shareOfRow`, `shareOfColumn`,
   * `shareOfTotal`, `runningTotal`; any other key is ignored. Without them
   * the server's English defaults.
   */
  texts?: Pick<
    Texts,
    | "total"
    | "subtotal"
    | "noValue"
    | "emptyValue"
    | "shareOfRow"
    | "shareOfColumn"
    | "shareOfTotal"
    | "runningTotal"
  >;
}

/**
 * The pivot `host` shows as an XLSX file, written by the server: the
 * element's view asked again through the provider's `exportPivot`, as one flat
 * sheet — the header row and the rows of `get_pivot`'s CSV, numbers and dates
 * typed, the totals and the NULL and empty groups in the element's own texts.
 * A provider without `exportPivot` (the engine in the tab or a worker) is a
 * `TypeError`.
 */
export function exportPivot(
  provider: Pick<PivotProvider, "exportPivot">,
  host: HTMLElement,
  options: PivotExportOptions,
): Promise<Blob>;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/**
 * What went wrong, as a closed list a page can switch on. The first eight are
 * the server's, from its error form; the last three are `exportRows`' own.
 */
export type ErrorCode =
  | "validation"
  | "unknown_source"
  | "limit_exceeded"
  | "busy"
  | "unauthorized"
  | "backend"
  | "malformed"
  | "data"
  | "too_many_rows"
  | "source_changed"
  | "module_not_loaded"
  | "cannot_infer";

/**
 * What the REST and pivot providers and `exportRows` reject with: a plain
 * `Error` with these fields — not a class of its own, so test `error.code`,
 * not `instanceof`. The message is a sentence for the developer, the same as
 * without the fields. A wrong option is a `TypeError`, an abort a
 * `DOMException` named `"AbortError"` — test its `name`: its `code` is the
 * DOM's legacy number, never one of these strings.
 *
 * ```ts
 * try {
 *   await exportRows(provider, query);
 * } catch (error) {
 *   if ((error as Error).name === "AbortError") return;
 *   switch ((error as CodedError).code) {
 *     case "busy": // try again in a moment
 *     case "too_many_rows": // narrow the view
 *     default: // the export failed
 *   }
 * }
 * ```
 */
export interface CodedError extends Error {
  /** The HTTP status, when a server refused the request. */
  status?: number;
  /**
   * Absent when neither the server nor the loader named one. A newer server
   * may send a code this list does not have yet: keep a `default:` branch.
   */
  code?: ErrorCode;
  /** Where in the query, when the server says: `filter.and[1].value`. */
  path?: string;
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/** Where a query may run; handed to the provider unchanged. */
export type Mode = "local" | "remote" | "hybrid" | "auto";

/** What a provider's `kind` says: where its queries run. */
export type ProviderKind = "local" | "worker" | "remote" | "hybrid";

export type Density = "compact" | "normal" | "comfortable";

/**
 * The built-in looks of the `theme` attribute; `base` is the default. The
 * `--og-*` custom properties a page sets on the element win over them.
 */
export type Theme = "base" | "paper" | "violet" | "orange" | "dark";

/** The filter operators, by wire token. */
export type FilterOperator =
  | "eq"
  | "ne"
  | "gt"
  | "gte"
  | "lt"
  | "lte"
  | "contains"
  | "starts_with"
  /** The same two, ignoring case (rule S5a); what a new text filter starts with. */
  | "icontains"
  | "istarts_with"
  | "is_null"
  | "is_not_null"
  /** A list column holds the value / every value / nothing (issue #185). */
  | "has"
  | "has_all"
  | "is_empty";

/** An aggregate in group rows and the grand total. */
export type Aggregate = "sum" | "avg" | "count" | "min" | "max" | "range";

/** How a column is offered as a facet. */
export type FacetKind = "list" | "pills" | "range" | "period";

/** A value as the wire format writes it: decimals and dates are strings. */
export type WireValue = string | number | boolean | null;

/**
 * Where a column is kept in place while the others scroll sideways: at the
 * start of the row or at its end, by reading direction.
 */
export type Pin = "start" | "end";

/** Per-column presentation for `set_columns` — `presentation` in `connect`. */
export interface ColumnConfig {
  /**
   * What the column is called where a reader reads it — header, column list,
   * filter labels, menus, chips, announcements. The field name stays the
   * identifier: query, view, search expressions, export.
   */
  title?: string;
  /** The starting width in pixels; a reader's resize leads after that. */
  width?: number;
  /**
   * Where the column starts pinned; the reader's own pin leads after that
   * (`Alt`+`Shift`+`←`/`→` on the header, the column menu). The grid only.
   */
  pin?: Pin;
  /**
   * Pins the column only while the grid is narrower than 560 px; `none` keeps
   * the `row-key` column from being pinned there by default. `pin` leads: it
   * pins at every width. The grid only.
   */
  pinNarrow?: Pin | "none";
  /**
   * The band the column stands under: a header it shares with the other
   * columns that name the same one. A band is always in one piece — its
   * columns stand together, move inside it, and are pinned with it. The grid
   * only.
   */
  band?: string;
  align?: "start" | "end" | "center";
  mono?: boolean;
  emphasis?: boolean;
  muted?: boolean;
  aggregate?: Aggregate;
  facet?: FacetKind;
  /**
   * `true`: the page fills this column (`set_values`): it never opens an
   * editor and its cells are announced as read-only. `false`: opens the
   * `row-key` column, read-only by default, for editing. The grid only.
   */
  readonly?: boolean;
  /**
   * The page means this column to be edited: its cells are tinted
   * (`--og-editable`) and, on a touch screen, its header shows a pencil. As
   * soon as one column is marked, **only the marked columns edit** — a column
   * opened with `readonly: false` counts as marked; where none is marked,
   * every column not read-only can be edited. Contradicts `readonly: true`
   * and a derived field. The grid only.
   */
  editable?: boolean;
  /**
   * The labels of the keys the column stores, key → label: the cell, the
   * editor, the filter row and the facets show and choose by label. The value
   * stays the key — in the query, the view, events and exports — and **the
   * column sorts and groups by the key, not by the label**. For a `utf8` or
   * `int64` column. The grid only.
   */
  lookup?: Record<string | number, string>;
  /**
   * The places of an `int64` column that stores its value × 10^scale — money as
   * cents, `2`: a reader reads and types `6,12` where the column stores `612`.
   * What the page and the wire see — the query, events, the view, exports — is
   * the stored integer. A whole number from 0 to 18; for an `int64` column. A
   * table shows it scaled too; the pivot ignores it.
   */
  scale?: number;
  /**
   * Whether this text column's filters take the capitals as written: `contains` leads its
   * operator list, the search is exact, `~` and `^` are exact. It leads over the grid's
   * `filter-case-sensitive`, in either direction. For a `utf8` column; not for a lookup column.
   * The grid only.
   */
  caseSensitive?: boolean;
  /**
   * What the new row (`add-row`) starts with in this column, as the column
   * stores it — `true` for a boolean, `10` for an integer (a scaled column: the
   * stored integer), the key of a lookup column. The new row shows it, its
   * editor starts from it, the record added carries it unless the reader
   * changed it, and the next new row starts from it again; a paste into the
   * new row overrides it only for the cells it covers. A value that is not one
   * of the column's type is reported in the status line. The grid only.
   */
  newValue?: unknown;
}

/** What `set_cell_state` says became of an edit. */
/** `invalid`: a finding the page computed elsewhere; `message` is its sentence. */
export type CellState = "saving" | "saved" | "error" | "invalid";

/** One value for `set_values`: the record by its `row-key`, the column, the value. */
export interface CellValue {
  key: WireValue;
  column: string;
  value: WireValue;
}

export type Columns = Record<string, ColumnConfig>;

/** A display format: a function, or `Intl` options with a `kind`. */
export type Format =
  | ((text: string, value: WireValue) => string)
  | ({ kind?: "number"; locale?: string } & Intl.NumberFormatOptions)
  | ({ kind: "date"; locale?: string } & Intl.DateTimeFormatOptions);

export type Formats = Record<string, Format>;

/** One choice: a value, or a `{ value, label }` pair — the label is shown, the value is stored. */
export type Choice = string | number | { value: string | number; label?: string };

/**
 * The choices of a column that depend on the row: called with the record being
 * edited (field name to value) and its `row-key` value. `null` or `undefined`
 * (or a throw) means this row has no choices (issue #636).
 */
export type RowChoices = (
  row: Record<string, unknown>,
  key: unknown,
) => Choice[] | null | undefined;

/**
 * The choices of each column — one list, or a function of the row; a list column
 * is edited only with them (issues #185, #636).
 */
export type Choices = Record<string, Choice[] | RowChoices>;

// ---------------------------------------------------------------------------
// The view
// ---------------------------------------------------------------------------

export interface SortKey {
  field: string;
  direction: "asc" | "desc";
}

/** A sort key of a query, which may also say where NULLs land. */
export interface QuerySortKey extends SortKey {
  /**
   * `"last"` when left out, whatever the direction. `get_query` writes it for
   * the group keys.
   */
  nulls?: "first" | "last";
}

export interface FilterEntry {
  column: string;
  op: FilterOperator;
  /** The value as typed, in the notation of the column's type. */
  value: string;
}

/**
 * The nested filter of a view (`where`): conditions joined by `and` and `or`,
 * in the wire form of a query's `filter` — values typed, so a number is a
 * number and a decimal or a date a string. What the search expression and the
 * builder dialog can write; `not` and the operator `in` are not part of it.
 */
export type ViewFilter =
  | { and: ViewFilter[] }
  | { or: ViewFilter[] }
  | {
      field: string;
      op: Exclude<FilterOperator, "is_null" | "is_not_null" | "is_empty" | "has_all">;
      value: string | number | boolean;
    }
  | { field: string; op: "has_all"; value: Array<string | number> }
  | { field: string; op: "is_null" | "is_not_null" | "is_empty" };

/** A facet selection: values for `list`/`pills`, bounds for `range`/`period`. */
export type FacetSelection =
  | { values: WireValue[] }
  | { min: string; max: string }
  | { from: string; to: string };

/**
 * Sort, filters, the nested filter, column layout, density, grouping,
 * aggregates and facets as one value — as `get_view` writes it, every field present. `set_view` reads
 * some fields more leniently (a missing direction is `asc`, a missing operator
 * `eq`); the types ask for the full form on purpose, so a saved view says what
 * it means. A saved view is this value with a name on it. A selection by key
 * is part of it (`selected`); a selection by position and the free-text
 * search are deliberately not.
 */
export interface View {
  sort: SortKey[];
  filters: FilterEntry[];
  columns: {
    order: string[];
    hidden: string[];
    widths: Record<string, number>;
    /**
     * The pins the reader changed: `none` is a pin of `set_columns` taken
     * away. Leads over `set_columns`.
     */
    pinned: Record<string, Pin | "none">;
    /**
     * The reader's pins for narrow grids (the column menu's *Only on narrow
     * screens*): `none` keeps a column from being pinned there.
     */
    pinnedNarrow: Record<string, Pin | "none">;
  };
  density: Density;
  group: string[];
  /** The open groups, each as its path of keys. */
  expanded: WireValue[][];
  /** The reader's aggregate per column; leads over `set_columns`. */
  aggregates: Record<string, Aggregate>;
  /** Whether the filter row shows. */
  filterRow: boolean;
  /** The columns the reader locked against editing; never beyond what the page allows. */
  locked: string[];
  facets: Record<string, FacetSelection>;
  /**
   * The keys of the selected records, where the grid selects by key (`row-key`,
   * or a tree's `tree-key`). Left out while nothing is selected, and always for
   * a selection by position. `set_view` asks the source which of them name a
   * record before it selects; a view without the field selects nothing.
   */
  selected?: Array<string | number | boolean>;
  /**
   * The keys of the records whose detail panel is open (issue #318). Left out
   * while none is. A restored view opens them as their rows load.
   */
  detail?: Array<string | number | boolean>;
  /**
   * The nested filter: the one filter with `or` across columns, and-ed onto
   * the filter row's (`filters`), the facets' and the page's. Left out while
   * there is none; a view without the field has none.
   */
  where?: ViewFilter;
  /**
   * The id of the page's preset (`set_presets`) the reader chose. Left out
   * where the page has none; a view without the field has the first, the
   * default. `set_view` refuses an id the page has no preset of.
   */
  preset?: string;
}

/**
 * What a calculated measure shows in place of its aggregate: the cell as a
 * fraction of its row's total, of its column's total or of the grand total —
 * a number between 0 and 1, NULL where that total is NULL or zero — or the
 * running total along the columns, which starts again in every row.
 */
export type PivotCalc = "share_of_row" | "share_of_column" | "share_of_total" | "running_total";

/** A pivot measure, as the contract writes it: `{ field: "qty", fn: "sum", as: "total" }`. */
export interface PivotMeasure {
  /** Absent for `count`. */
  field?: string;
  fn: string;
  as: string;
  /**
   * Shows the measure as a calculation over the pivot's cells. A share is for
   * `sum` and `count`; a running total also for `avg`, `min` and `max` over a
   * number. The source refuses anything else.
   */
  calc?: PivotCalc;
}

/**
 * The view of `<opengrid-pivot>`: what it pivots by and what it measures — its
 * `rows`, `columns`, `values`, `sort`, `collapsed` and `filter` attributes as
 * one value.
 */
export interface PivotView {
  rows: string[];
  columns: string[];
  values: PivotMeasure[];
  /** How each level is ordered; empty is every level ascending by its values. */
  sort: PivotSort[];
  /** The folded groups, each as its path of keys; a NULL key is `null`. */
  collapsed: WireValue[][];
  /** The filter on the raw rows, as the wire writes it; `null` for none. */
  filter: Record<string, unknown> | null;
}

/**
 * One level's order (rule P9): `field` names the row dimension; without `by`
 * the level is ordered by its own values, with it by that measure over the
 * whole row. A subtotal stays after its group.
 */
export interface PivotSort {
  field: string;
  by?: string;
  direction: "asc" | "desc";
}

/** The second argument of `set_view` (issue #146). */
export interface SetViewOptions {
  /**
   * A sentence of the page — "Saved view Q3 applied", "Filtered by the
   * assistant" — said once in the status line together with the result that
   * follows. A view the element already has says nothing, notice or not.
   */
  notice?: string;
}

/** What `set_view` takes for a pivot: a part left out is empty. */
export type PivotViewInput = Partial<PivotView>;

/** The query of a view, as `get_query` gives it: every match, no window. */
export interface ViewQuery {
  source: string;
  select: string[];
  /** The filter expression of the query model, when anything restricts. */
  filter?: unknown;
  /** Never empty: a grid without a sort pages under its first column. */
  sort: QuerySortKey[];
}

/** How a CSV is written. Every key is optional; no other key is accepted. */
export interface CsvOptions {
  /** One character: `,` by default, `;` for a German Excel. */
  delimiter?: string;
  /** Start with a UTF-8 byte order mark. `true` by default (Excel). */
  bom?: boolean;
  /** Prefix a text cell that a spreadsheet would run as a formula. `true` by default. */
  protectFormulas?: boolean;
  /** How NULL is written. Empty by default; `"\\N"` reads back into opengrid. */
  null?: string;
}

/**
 * What `set_view` takes: any part of a view. A part left out is not "unchanged"
 * but its default — no sort falls back to the first column, no filters is none.
 */
export type ViewInput = Partial<Omit<View, "columns">> & {
  columns?: Partial<View["columns"]>;
};

// ---------------------------------------------------------------------------
// Texts
// ---------------------------------------------------------------------------

/** Every text key, `lang` and `operators` aside. */
export type TextKey =
  | "loading"
  | "matchesOne"
  | "matchesOther"
  | "empty"
  | "error"
  | "errorUnknown"
  | "filterGroup"
  | "operatorLabel"
  | "valueLabel"
  | "clear"
  | "selectAll"
  | "selectedAll"
  | "groupRow"
  | "rowsOne"
  | "rowsOther"
  | "groupExpanded"
  | "groupCollapsed"
  | "groupInvalid"
  | "totalRow"
  | "aggregateCell"
  | "aggregateSum"
  | "aggregateAvg"
  | "aggregateCount"
  | "aggregateMin"
  | "aggregateMax"
  | "aggregateRange"
  | "columnMenu"
  | "cellMenu"
  | "cellEdit"
  | "cellCopy"
  | "cellCopied"
  | "cellSelectRow"
  | "cellDeselectRow"
  | "cellOpenRecord"
  | "cellColumnMenu"
  | "sortAscending"
  | "sortDescending"
  | "sortKey"
  | "filterColumn"
  | "aggregateGroup"
  | "aggregateNone"
  | "groupByColumn"
  | "groupSecondLevel"
  | "ungroupColumn"
  | "hideColumn"
  | "sortClear"
  | "autosizeColumn"
  | "hideBand"
  | "bandKeep"
  | "pinGroup"
  | "pinNone"
  | "pinStart"
  | "pinEnd"
  | "pinNarrow"
  | "toolbarGroup"
  | "toolbarRefused"
  | "filterRowToggle"
  | "densityGroup"
  | "densityCompact"
  | "densityNormal"
  | "densityComfortable"
  | "chipsGroup"
  | "chipsClear"
  | "chipRemove"
  | "filterRemoved"
  | "filtersCleared"
  | "groupChip"
  | "facetsGroup"
  | "facetsToggle"
  | "facetsReset"
  | "facetFrom"
  | "facetTo"
  | "facetQueries"
  | "facetChipValues"
  | "addFilter"
  | "addFilterTitle"
  | "filterColumnLabel"
  | "filterConditionLabel"
  | "filterValueLabel"
  | "cancel"
  | "apply"
  | "addGrouping"
  | "groupingFull"
  | "pivotToolbar"
  | "pivotRows"
  | "pivotColumns"
  | "pivotMeasures"
  | "addRow"
  | "addColumn"
  | "addMeasure"
  | "columnFull"
  | "nothingToAdd"
  | "fieldRemove"
  | "fieldEarlier"
  | "fieldLater"
  | "pivotFilters"
  | "pivotFilterLabel"
  | "pivotFilterHint"
  | "pivotDrillDown"
  | "pivotShowAs"
  | "calcValue"
  | "shareOfRow"
  | "shareOfColumn"
  | "shareOfTotal"
  | "runningTotal"
  | "treeContext"
  | "rowMuted"
  | "subtreeCell"
  | "subtreeOnly"
  | "treeOrphans"
  | "treeLevelTooLarge"
  | "tooManyValues"
  | "treeRefused"
  | "treeGroupIgnored"
  | "filterAny"
  | "booleanTrue"
  | "booleanFalse"
  | "sourceLocal"
  | "sourceWorker"
  | "sourceRemote"
  | "sourceHybrid"
  | "queriesOne"
  | "queriesOther"
  | "searchLabel"
  | "searchPlaceholder"
  | "queryAnd"
  | "searchHint"
  | "searchSuggestions"
  | "typeText"
  | "typeBool"
  | "typeInteger"
  | "typeNumber"
  | "typeDate"
  | "typeTime"
  | "searchChip"
  | "queryUnknownColumn"
  | "queryMissingValue"
  | "queryWrongOperator"
  | "queryOr"
  | "queryOperatorEq"
  | "queryOperatorNe"
  | "queryOperatorGt"
  | "queryOperatorGte"
  | "queryOperatorLt"
  | "queryOperatorLte"
  | "queryOperatorContains"
  | "queryOperatorStartsWith"
  | "queryDateHint"
  | "queryUnclosed"
  | "queryUnopened"
  | "queryMissingCondition"
  | "queryMissingJoin"
  | "filterBuilder"
  | "filterBuilderJoin"
  | "filterBuilderAll"
  | "filterBuilderAny"
  | "filterBuilderCondition"
  | "filterBuilderGroup"
  | "filterBuilderAddCondition"
  | "filterBuilderAddGroup"
  | "filterBuilderEdit"
  | "filterApplied"
  | "presetsGroup"
  | "presetChosen"
  | "presetCount"
  | "emptyFiltered"
  | "emptyPreset"
  | "emptySource"
  | "emptyReset"
  | "filterInvalid"
  | "cellRequired"
  | "numberInvalid"
  | "integerInvalid"
  | "numberDecimals"
  | "numberTooLarge"
  | "selectionCleared"
  | "selectionMissing"
  | "columnWidth"
  | "columnMoved"
  | "columnAtEdge"
  | "columnPinnedStart"
  | "columnPinnedEnd"
  | "columnUnpinned"
  | "columnPinnedNarrow"
  | "pinsReleased"
  | "columnHidden"
  | "columnShown"
  | "columnsGroup"
  | "pageFirst"
  | "pagePrevious"
  | "pageNext"
  | "pageLast"
  | "pageOf"
  | "total"
  | "subtotal"
  | "noValue"
  | "emptyValue"
  | "newRow"
  | "rowAdded"
  | "pastePreview"
  | "pasteApply"
  | "pasteDiscard"
  | "pasteUnreadable"
  | "pasteBadOne"
  | "pasteBadOther"
  | "pasteCutOff"
  | "pasteTitles"
  | "pasteTitlesAsData"
  | "pasteApplied"
  | "pasteDiscarded"
  | "pasteBlocked"
  | "bulkCaption"
  | "bulkApply"
  | "bulkMenu"
  | "bulkReadonly"
  | "editLocked"
  | "editUnlocked"
  | "editToggle"
  | "lockColumn"
  | "unlockColumn"
  | "columnLocked"
  | "columnUnlocked"
  | "editHint"
  | "editLockedHint"
  | "bulkDone"
  | "validationWarning"
  | "validationError"
  | "typeList"
  | "choicesOne"
  | "choicesOther"
  | "choiceRefused"
  | "listItemAdded"
  | "listItemRemoved"
  | "listItemRemove"
  | "undoCell"
  | "redoCell"
  | "undoAdded"
  | "redoAdded"
  | "undoPaste"
  | "undoRecord"
  | "redoRecord"
  | "recordTitle"
  | "recordSave"
  | "recordDone"
  | "recordNothing"
  | "rangeSize"
  | "positionCell"
  | "rangeCopied"
  | "rangeUnloaded"
  | "sourceChanged"
  | "sourceRefresh"
  | "detailShow"
  | "detailHide"
  | "detailPanel"
  | "detailShown"
  | "detailHidden"
  | "redoPaste"
  | "undoNothing"
  | "redoNothing";

/**
 * Any subset of the texts; what is left out keeps its English default. `lang`
 * goes onto the elements that carry these texts, never onto the data.
 */
export type Texts = Partial<Record<TextKey, string>> & {
  lang?: string;
  operators?: Partial<Record<FilterOperator, string>>;
};

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/**
 * `opengrid-selection-change` of a grid that selects **by position** — no
 * `row-key`, no tree: logical row numbers, ascending.
 */
export interface SelectionByPosition {
  rows: number[];
  /**
   * The same rows as runs of adjacent ones, ascending, both ends inclusive:
   * select-all over 100 000 rows is `[{ from: 0, to: 99999 }]`.
   */
  ranges: Array<{ from: number; to: number }>;
  count: number;
  keys?: undefined;
}

/**
 * `opengrid-selection-change` of a grid that selects **by key** — with
 * `row-key` (grouped or not), or a tree: the keys of the selected records, in
 * no particular order (a tree's: the nodes shown first), and their number.
 * There are no positions: a key names a record wherever it sits, loaded or not.
 */
export interface SelectionByKey {
  count: number;
  keys: unknown[];
  rows?: undefined;
  ranges?: undefined;
}

/**
 * `opengrid-selection-change`: one of the two, by what the grid's selection
 * names. `detail.keys` (or `"keys" in detail`) narrows it.
 */
export type SelectionChangeDetail = SelectionByPosition | SelectionByKey;

/** `opengrid-cell-change`: everything a page needs to persist an edit. */
export interface CellChangeDetail {
  row: number;
  /**
   * With `row-key` only: the edited row's value of that field — `null` when
   * the result does not carry it. The record, where `row` is a position.
   */
  key?: WireValue;
  column: string;
  value: string;
  previous: string;
  /** Set when this change is an undo or a redo (issue #186). */
  undo?: true;
  redo?: true;
}

/** What a validator says about a value, or `null` for nothing. */
export type Finding = { level: "warning" | "error"; message: string } | null | undefined;
/** `value` is the text in the editor, `row` the record as loaded, by field name. */
/** What `set_cell_templates` gives a function (issue #317). */
export interface CellTemplateArgument {
  /** The cell's value as it is on the wire. */
  value: WireValue;
  /** The text the column's format makes of it. */
  text: string;
  /** The record as loaded, by field name. */
  row: Record<string, WireValue>;
  /** The record's `row-key` value; `undefined` without one. */
  key: WireValue | undefined;
}

/**
 * The panel under an open row (issue #318): the record as the grid holds it and
 * its `row-key` value. A node, or a string shown as text; `null` or
 * `undefined`: this record has no panel.
 */
export type DetailRenderer = (
  record: Record<string, WireValue>,
  key: WireValue,
) => Node | string | null | undefined;

/** A node, or a string shown as text; `null` or `undefined` leaves the cell's text. */
export type CellTemplate = (cell: CellTemplateArgument) => Node | string | null | undefined;

export type Validator = (value: string, row: Record<string, WireValue>) => Finding;
/** A validator that may block the commit on an `error`. */
export interface ValidatorRule {
  validate: Validator;
  block?: boolean;
}

/** One action of `set_actions`. */
export interface RowAction {
  id: string;
  label: string;
}

/** `opengrid-row-action`: an action was activated on a row (issue #189). */
export interface RowActionDetail {
  id: string;
  /** The row's position — in a grouped grid a display position; use `key`. */
  row: number;
  /** With `row-key` only: the record's value of that field. */
  key?: WireValue;
}

/** One preset of `set_presets`: a named view the page defines. */
export interface Preset {
  /** What the view's `preset` names it by; unique in the list. */
  id: string;
  /** What the reader sees, and a screen reader says. */
  label: string;
  /** In the wire's notation, as the `filter` attribute; none shows every row. */
  filter?: Record<string, unknown> | null;
}

/** The second argument of `set_presets`. */
export interface PresetOptions {
  /** Count the rows of every preset into its label: one query per preset. */
  counts?: boolean;
}

/** One of the page's items in the cell menu (`set_cell_actions`). */
export interface CellAction {
  id: string;
  label: string;
  /** Offered on this column only; on every column without. */
  column?: string;
}

/** `opengrid-cell-action`: one of the page's items in the cell menu was chosen (issue #524). */
export interface CellActionDetail {
  id: string;
  /** The row's position — in a grouped grid a display position; use `key`. */
  row: number;
  /** The cell's column, by field name. */
  column: string;
  /** With `row-key` only: the record's value of that field. */
  key?: WireValue;
}

/** One entry of a toolbar menu (`set_toolbar`). */
export interface ToolbarEntry {
  id: string;
  label: string;
}

/** One of the page's items in the toolbar (`set_toolbar`). */
export interface ToolbarItem {
  /** Unique within the call, entries included: it is what `opengrid-toolbar-action` names. */
  id: string;
  /** The visible text and the accessible name. */
  label: string;
  /** With entries it is a menu button; choosing an entry fires the event with the entry's `id`. */
  items?: ToolbarEntry[];
  /** The item cannot act; `reason` says why, on focus and on activation. */
  disabled?: boolean;
  /** Needed with `disabled: true`, and only then. */
  reason?: string;
}

/** `opengrid-toolbar-action`: one of the page's items in the toolbar was chosen (issue #531). */
export interface ToolbarActionDetail {
  id: string;
  /**
   * The selection as `opengrid-selection-change` carries it now — by key
   * (`{ count, keys }`) in a grid with a `row-key` and in a tree, else by
   * position — so *Bulk change for the selected rows* needs no second call.
   */
  selection: SelectionChangeDetail;
}

/**
 * `opengrid-drill-down`: a value of an `<opengrid-pivot>` with `drill-down`
 * was pressed (issue #330). The page shows the rows.
 */
export interface DrillDownDetail {
  /**
   * The rows behind the cell, as the wire writes a query. `filter` is the
   * pivot's own filter and-ed with one clause per dimension the cell lies in
   * — a NULL group as `is_null`, the empty string as `eq ""` — and absent
   * when nothing restricts the rows.
   */
  query: { source: string; filter?: Record<string, unknown> };
  /** The row group's keys, down to the row's level; `[]` for the grand total. */
  row: WireValue[];
  /** The column group's keys, one per column dimension. */
  column: WireValue[];
  /** The measure's alias. */
  measure: string;
  /** The cell's value, as the answer carried it. */
  value: WireValue;
}

/** `opengrid-row-add`: a record was typed into the new row (issue #183). */
export interface RowAddDetail {
  /** The values by field name, in the wire notation of a result. */
  values: Record<string, WireValue>;
  /** What `set_row_state` names the row by until it has a key of its own. */
  provisionalKey: string;
  /** Set when this add is undone — delete the row — or redone (issue #186). */
  undo?: true;
  redo?: true;
}

/**
 * `opengrid-source-replaced`: the grid's source was loaded again (issue #182).
 * Fired on the grid only; it does not bubble.
 */
export interface SourceReplacedDetail {
  name: string;
}

/**
 * `opengrid-source-changed`: the source behind the grid changed (issue #328).
 * **Cancelable**: `preventDefault()` keeps the grid's notice and "Refresh" button
 * from showing; call `refresh(grid)` when it suits. Fired on the grid only; it
 * does not bubble.
 */
export interface SourceChangedDetail {
  name: string | undefined;
}

/**
 * `opengrid-detail-toggle`: a row's detail panel opened or closed (issue #318).
 */
export interface DetailToggleDetail {
  /** The record's `row-key` value. */
  key: WireValue;
  /** The row in the result. */
  row: number;
  open: boolean;
}

/** `opengrid-bulk-change`: one value for the selected rows (issue #187). */
export interface BulkChangeDetail {
  /** The `row-key` values of the selected records. */
  keys: WireValue[];
  column: string;
  value: string;
}

/** `opengrid-record-open`: the reader asked for a record as a form (issue #325). Cancelable. */
export interface RecordOpenDetail {
  /** The record's `row-key` value. */
  key: WireValue;
  row: number;
}

/** `opengrid-paste`: a pasted block was applied (issue #184). */
export interface PasteDetail {
  /** One per cell of an existing row. */
  changes: {
    /** With `row-key` only: the record's value of that field. */
    key?: WireValue;
    row: number;
    column: string;
    value: string;
    previous: string;
  }[];
  /** The rows past the end, with `add-row`. */
  added: RowAddDetail[];
  /** Set when this paste is undone or redone (issue #186). */
  undo?: true;
  redo?: true;
}

/** `opengrid-query`: one answer of the grid's provider (issue #70). */
export interface QueryDetail {
  /** The provider's `kind`, or `null` when it names none. */
  kind: ProviderKind | null;
  /** The round trip in milliseconds, measured in the tab. */
  ms: number;
  /** Rows answered, and matches before paging. */
  rows: number;
  total: number;
  /** The answer's size as it arrived, and its form. */
  bytes: number;
  form: "binary" | "json";
  /** The element module's WASM linear memory in bytes. */
  memory: number;
}

/** `opengrid-view-change`: the whole view after the change. */
export interface ViewChangeDetail<V = View> {
  /** A pivot's is a {@link PivotView}. */
  view: V;
}

/**
 * The events, by name. All bubble, all are composed, none is cancelable —
 * except `opengrid-source-replaced`, which `loader.js` dispatches on the grid
 * without bubbling.
 */
export interface OpengridEventMap {
  "opengrid-selection-change": CustomEvent<SelectionChangeDetail>;
  "opengrid-cell-change": CustomEvent<CellChangeDetail>;
  "opengrid-view-change": CustomEvent<ViewChangeDetail>;
  "opengrid-query": CustomEvent<QueryDetail>;
  "opengrid-row-action": CustomEvent<RowActionDetail>;
  "opengrid-cell-action": CustomEvent<CellActionDetail>;
  "opengrid-toolbar-action": CustomEvent<ToolbarActionDetail>;
  "opengrid-row-add": CustomEvent<RowAddDetail>;
  "opengrid-paste": CustomEvent<PasteDetail>;
  "opengrid-bulk-change": CustomEvent<BulkChangeDetail>;
  /** Cancelable: `preventDefault()` keeps the grid from opening its record form. */
  "opengrid-record-open": CustomEvent<RecordOpenDetail>;
  /** On `<opengrid-pivot>` with `drill-down`. */
  "opengrid-drill-down": CustomEvent<DrillDownDetail>;
  /** Dispatched by `loader.js` on the grid; it does not bubble. */
  "opengrid-source-replaced": CustomEvent<SourceReplacedDetail>;
  "opengrid-source-changed": CustomEvent<SourceChangedDetail>;
  "opengrid-detail-toggle": CustomEvent<DetailToggleDetail>;
}

// ---------------------------------------------------------------------------
// Elements and their attributes
// ---------------------------------------------------------------------------

/**
 * The attributes of `<opengrid-grid>`, as strings the way HTML has them — for
 * adapters and JSX typings to build on. For
 * the boolean ones — `selection`, `toolbar`, `search`, `facets`,
 * `column-menu`, `filter-builder`, `filter-case-sensitive`, `add-row`, `edit-locked` — presence is what counts, whatever the value.
 */
export interface OpengridGridAttributes {
  label?: string;
  datasource?: string;
  columns?: string;
  "window-size"?: string;
  "page-size"?: string;
  mode?: Mode;
  /**
   * The page's filter, as the wire's JSON — `{"field":"country","op":"eq","value":"DE"}` —
   * and-ed onto every query the grid sends. Not the reader's and not in the view.
   */
  filter?: string;
  /**
   * The locale text columns sort by — `de`, `sv`, `sr-Latn`, `und` for the root
   * collation. Every sort key of the grid on a text column carries it; without
   * it text sorts by code point. Not in the view.
   */
  collation?: string;
  "group-by"?: string;
  /** The field holding a row's parent key: the rows show as a tree. */
  tree?: string;
  /** The field the parent key refers to; `id` when absent. */
  "tree-key"?: string;
  /** The field that names a record: `key` in `opengrid-cell-change`. */
  "row-key"?: string;
  /** The boolean field that mutes a row: a row whose value is `true` is drawn in the muted ink, has the part `row-muted` and is described with the text `rowMuted`. */
  "row-muted"?: string;
  search?: string;
  facets?: string;
  toolbar?: string;
  "column-menu"?: string;
  /** *Advanced filter* in the toolbar: the builder of the nested filter (`where` in the view). */
  "filter-builder"?: string;
  /** An empty row after the last one to type a new record into (`opengrid-row-add`). */
  "add-row"?: string;
  /** Locks editing for the whole grid: no editor, paste, bulk set, record form, new row or undo. Remove it to unlock. */
  "edit-locked"?: string;
  /** An *Edit* switch in the toolbar that sets and removes `edit-locked`. Needs `toolbar`. */
  "edit-toggle"?: string;
  /** `down`: `Enter` that commits an editor moves the focus to the next data row (`Shift`+`Enter`: the previous one). A page setting, not part of the view. */
  "enter-moves"?: string;
  /** Present: text filters take the capitals as written (`contains` is the first operator, the search is exact). Without it they ignore case. A column's `caseSensitive` leads over it. A page setting, not part of the view. */
  "filter-case-sensitive"?: string;
  /** Milliseconds the typing in a filter-row field rests before the filter runs; default 250, 0 = every keystroke. A page setting, not part of the view. */
  "filter-delay"?: string;
  /** Characters a text field of the filter row needs before it filters while typing; default 3. `Enter` applies at any length. A page setting, not part of the view. */
  "filter-min-chars"?: string;
  selection?: string;
  density?: Density;
  /** One of the built-in looks; Base when absent. */
  theme?: Theme;
}

export interface OpengridTableAttributes {
  label?: string;
  datasource?: string;
  columns?: string;
  theme?: Theme;
}

export interface OpengridPivotAttributes {
  label?: string;
  datasource?: string;
  /** Comma-separated row dimensions, outermost first. */
  rows?: string;
  /** Comma-separated column dimensions, outermost first; V1 allows two. */
  columns?: string;
  /** The measures as the contract's JSON: `[{"field":"qty","fn":"sum","as":"total"}]`. */
  values?: string;
  /** How each level is ordered, as the wire's JSON: `[{"field":"country","by":"total","direction":"desc"}]`. */
  sort?: string;
  /** The folded groups, as a JSON list of group paths: `[["DE"],[null]]`. */
  collapsed?: string;
  /** Shows the field toolbar; presence is what counts. */
  toolbar?: string;
  /** The fields a reader may pivot by, comma-separated. */
  fields?: string;
  /** The measures a reader may add, as the contract's JSON. */
  measures?: string;
  /** The filter on the raw rows, as the wire's JSON: `{"field":"country","op":"eq","value":"DE"}`. */
  filter?: string;
  /** Makes every value a button that fires `opengrid-drill-down`; presence is what counts. */
  "drill-down"?: string;
  theme?: Theme;
}

/** `<opengrid-grid>`; it fires the events of {@link OpengridEventMap}. */
export interface OpengridGridElement extends HTMLElement {}
/** `<opengrid-table>`. */
export interface OpengridTableElement extends HTMLElement {}
/** `<opengrid-pivot>`. */
export interface OpengridPivotElement extends HTMLElement {}

declare global {
  interface HTMLElementTagNameMap {
    "opengrid-grid": OpengridGridElement;
    "opengrid-table": OpengridTableElement;
    "opengrid-pivot": OpengridPivotElement;
  }
  /**
   * The events bubble and are composed, so a listener on an ancestor, the
   * document or the window hears them too — hence the global handler map.
   */
  interface GlobalEventHandlersEventMap extends OpengridEventMap {}
}
