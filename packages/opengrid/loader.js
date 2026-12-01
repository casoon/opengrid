/**
 * @casoon/opengrid loader: the small amount of JavaScript the elements need.
 *
 * The browser loads exactly this file plus the WASM module. `loader.js` does
 * three small things and no domain logic:
 *
 *   1. load the WASM module (`wasm-bindgen --target web` glue),
 *   2. register the custom elements (the Rust side does the rendering),
 *   3. offer a DOM fallback when WASM is unavailable, so a page never breaks
 *      because of a missing `.wasm`.
 *
 * The fallback is intentionally the same empty skeleton the Rust element
 * renders; the Rust element replaces it once the table carries data.
 *
 * Point 19 adds the two providers. Both expose the same tiny shape the elements
 * consume (`load`, `execute`, `terminate`), so a page switches between the
 * Worker and the main thread without touching the grid:
 *
 *   createWorkerProvider()                        engine in a module worker
 *   createLocalProvider(engine)                   engine on the main thread
 *   createRestProvider({ url, source, token })    opengrid-server over HTTP
 *
 * A provider's `execute` answers the result JSON **or** the binary result form
 * (decision E35, a `Uint8Array`): the elements and `exportRows` read both. The
 * tab and worker providers answer bytes — the worker hands them over without a
 * copy — and the REST providers ask the server for them and fall back to JSON
 * when it answers JSON.
 *
 * Every provider's `execute(queryJson, mode, { signal })` may take an
 * `AbortSignal` as its third argument. The providers that talk HTTP
 * hand it to `fetch`, so an aborted export leaves no request running; the tab
 * and the worker cannot stop a query that has started and ignore it — the
 * caller drops their answer.
 *
 * The Worker provider starts lazily on the first `load`/`execute` and stays the
 * single worker of V1 (no pool, no SharedArrayBuffer).
 */

import { coded } from "./src/errors.js";
import { CSV_OPTIONS, EXPORT_OPTIONS, EXPORT_TYPES, NO_ROWS, PIVOT_EXPORT_OPTIONS } from "./src/export-options.js";
import { createHybridProvider } from "./src/providers/hybrid.js";
import { createLocalProvider } from "./src/providers/local.js";
import { createPivotProvider } from "./src/providers/pivot.js";
import { PIVOT_CALC_TEXTS, PIVOT_TEXTS, createRestProvider } from "./src/providers/rest.js";
import { createWorkerProvider } from "./src/providers/worker.js";
import { inferSchema, suggestColumns } from "./src/schema.js";
import { loadOpengrid } from "./src/wasm.js";

export {
  createHybridProvider,
  createLocalProvider,
  createPivotProvider,
  createRestProvider,
  createWorkerProvider,
  inferSchema,
  loadOpengrid,
  suggestColumns,
};

/**
 * Every match of `query`, fetched through `provider` in pieces, as a `Blob` of
 * CSV or JSON.
 *
 * The browser half of exporting the view: `get_query(host)` says what the
 * reader sees, this fetches all of it and writes it in the notation the server
 * uses too (`opengrid-export`, through the element module's `export_csv` and
 * `export_json`). The grid has no export button; the button, the file name and
 * what to say afterwards are the page's.
 *
 * **Stable pieces.** The pieces are `offset`/`limit` windows, and a window is
 * only stable under a total order: the grid's sort has at least one key but may
 * tie, and against PostgreSQL a row can then repeat or go missing across two
 * `OFFSET`s. So every selected column not yet in the sort is appended to it,
 * ascending. Rows equal in every selected column look the same whichever copy
 * comes — and within a tie the export follows the columns, not the order the
 * grid happened to show.
 *
 * **A source that changes is refused, not exported.** The tie-breaker fixes
 * ties; it cannot fix rows that come or go between two pieces — they would
 * shift the windows, and a row would repeat or go missing. So every piece has
 * to report the first piece's `total_count`, and a piece that ends before
 * `total` is an error too. A change that keeps the count and moves a row is not
 * visible from here.
 *
 * **Bounded.** `total` is the first piece's `total_count`; a total above
 * `maxRows` is an error before anything else is fetched, never a truncated
 * file.
 *
 * **Errors a page can tell apart** (issue #16): its own carry a `code` —
 * `too_many_rows`, `source_changed`, `module_not_loaded` — and a provider's
 * rejection passes through as it came, the server's `status` and `code`
 * included. A wrong option is a `TypeError`, an abort an `AbortError`.
 *
 * **Cancellable.** `signal` reaches the provider as `execute(json, mode,
 * { signal })`; an abort rejects with an `AbortError` at once, leaves no request
 * running where the provider can stop one, and produces no `Blob`.
 *
 * **One request where the provider can.** A provider with an `export(query,
 * options)` method — `createRestProvider` — gets the whole export in one
 * streamed request (issue #2): the same query, the same options checked here
 * first, `signal`, `maxRows` and `onProgress` handed on. `chunkSize` does not
 * apply, and `onProgress` hears the end.
 *
 * @param {{execute: Function}} provider any provider — the one the grid uses.
 * @param {object} query a query without a window, as `get_query(host)` gives it.
 * @param {object} [options] see `ExportOptions` in `loader.d.ts`.
 * @returns {Promise<Blob>} `text/csv;charset=utf-8` or `application/json`.
 */
export async function exportRows(provider, query, options = {}) {
  for (const key of Object.keys(options)) {
    if (!EXPORT_OPTIONS.includes(key) && !CSV_OPTIONS.includes(key)) {
      throw new TypeError(`exportRows: unknown option "${key}"`);
    }
  }
  const {
    format = "csv",
    chunkSize = 10_000,
    maxRows: askedMaxRows,
    onProgress,
    signal,
    headers,
    delimiter,
    bom,
    protectFormulas,
    null: nullText,
  } = options;
  if (format !== "csv" && format !== "json" && format !== "xlsx") {
    throw new TypeError(
      `exportRows: format is "csv", "json" or "xlsx", not ${JSON.stringify(format)}`,
    );
  }
  // A workbook built in the tab is held whole in memory — about a kilobyte a row
  // of five columns, a gigabyte at a million — so its default is lower than the
  // server's, which streams to a file; asked for, it is the page's to raise.
  const maxRows =
    askedMaxRows ?? (format === "xlsx" && typeof provider?.export !== "function" ? XLSX_TAB_MAX_ROWS : 1_000_000);
  if (format !== "csv") {
    // A CSV option on another export would do nothing, and do it silently.
    const stray = CSV_OPTIONS.find((key) => options[key] !== undefined);
    if (stray) {
      throw new TypeError(
        `exportRows: "${stray}" is a CSV option, and this export is ${format.toUpperCase()}`,
      );
    }
  }
  if (headers !== undefined) {
    if (format === "json") {
      throw new TypeError("exportRows: headers name the header row, and a JSON export has none");
    }
    if (
      headers === null ||
      typeof headers !== "object" ||
      Object.values(headers).some((text) => typeof text !== "string")
    ) {
      throw new TypeError("exportRows: headers is an object of texts, by column");
    }
  }
  if (!Number.isSafeInteger(chunkSize) || chunkSize < 1) {
    throw new TypeError("exportRows: chunkSize is a whole number of rows, at least 1");
  }
  if (!Number.isSafeInteger(maxRows) || maxRows < 0) {
    throw new TypeError("exportRows: maxRows is a whole number of rows");
  }
  if (!query || typeof query !== "object") {
    throw new TypeError("exportRows: no query — get_query answers null when there is nothing to export");
  }
  if (!Array.isArray(query.select) || query.select.length === 0) {
    // The tie-breaker sorts by the selected columns, so it has to know them.
    throw new TypeError("exportRows: the query names no columns in `select`");
  }
  if ("offset" in query || "limit" in query) {
    throw new TypeError("exportRows: the query has a window; exportRows fetches every match itself");
  }
  if ("group" in query || "aggregate" in query) {
    // Its output columns are aliases `select` does not name, so the
    // tie-breaker could not make its order total. A view's query has neither.
    throw new TypeError("exportRows: the query groups or aggregates; an export is of a view's rows");
  }
  if (signal?.aborted) {
    throw aborted();
  }

  // The export notation of CSV and JSON is in the element module; a workbook
  // is written by a module of its own, loaded below when the pieces come.
  let module;
  if (format !== "xlsx") {
    const loaded = await loadOpengrid();
    if (loaded.fallback) {
      throw coded(
        "module_not_loaded",
        "exportRows: the WebAssembly module did not load, and the export notation is in it",
      );
    }
    module = loaded.module;
  }
  const csvOptions = { delimiter, bom, protectFormulas, null: nullText };
  if (format === "csv") {
    // Read the options now: a wrong one should cost no request.
    module.export_csv(NO_ROWS, csvOptions, false, headers);
  }

  const sort = [...(query.sort ?? [])];
  for (const field of query.select) {
    if (!sort.some((key) => key.field === field)) {
      sort.push({ field, direction: "asc" });
    }
  }

  if (typeof provider.export === "function") {
    // A provider that exports by itself — `createRestProvider` — does it in
    // one request. The query is the same, tie-breaker included, so the file
    // is the one the pieces would have made; one cursor needs no tie-breaker,
    // but the order within a tie is then the same whichever way was taken.
    const blob = await unlessAborted(
      provider.export(
        { ...query, sort },
        { format, signal, maxRows, onProgress, headers, ...(format === "csv" ? csvOptions : {}) },
      ),
      signal,
    );
    // An abort during `onProgress` still means no file.
    if (signal?.aborted) {
      throw aborted();
    }
    return blob;
  }

  // A workbook is built in the tab's memory by the XLSX module, piece by piece,
  // and is the file at the end: there is no temporary file to stream to (#332).
  let book;
  try {
    return await fetchPieces();
  } finally {
    book?.free();
  }

  async function fetchPieces() {
    // Each piece becomes a Blob of its own as soon as it is written, so its text
    // can leave the JS heap; the browser may keep a Blob's bytes elsewhere.
    const parts = format === "json" ? [new Blob(["["])] : [];
    let rows = 0;
    let total;
    for (;;) {
      if (signal?.aborted) {
        throw aborted();
      }
      // After the first piece nothing past `total` is asked for.
      const limit = total === undefined ? chunkSize : Math.min(chunkSize, total - rows);
      const piece = JSON.stringify({ ...query, sort, offset: rows, limit });
      const answer = await unlessAborted(ask(provider, piece, signal), signal);
      const result = countsOf(answer);
      const count = result.rows;
      const first = total === undefined;
      if (first) {
        total = result.total_count;
        if (total > maxRows) {
          throw coded(
            "too_many_rows",
            `exportRows: ${total} rows match, more than the ${maxRows} an export may have (maxRows)`,
          );
        }
        if (format === "xlsx" && total > XLSX_MAX_ROWS) {
          // Excel's limit is an error, never a shortened file — as on the server.
          throw coded(
            "too_many_rows",
            `exportRows: ${total} rows match, more than the ${XLSX_MAX_ROWS} an Excel sheet holds`,
          );
        }
      } else if (result.total_count !== total) {
        throw changed(`${total} rows matched at first, ${result.total_count} at row ${rows + 1}`);
      }
      if (count < limit && rows + count < total) {
        throw changed(`the rows ended at ${rows + count} of ${total}`);
      }
      if (format === "xlsx") {
        // After the checks above: a refused export does not load the module.
        if (!book) {
          book = new (await loadXlsx()).XlsxBook(sheetNameOf(query));
          if (headers) {
            book.headers(headers);
          }
        }
        book.add(answer);
      } else {
        parts.push(
          new Blob([
            format === "csv"
              ? module.export_csv(answer, csvOptions, first, headers)
              : // `first` here is "no row written yet", not "first piece": after an
                // empty first piece the next one still leads without a comma.
                module.export_json(answer, rows === 0),
          ]),
        );
      }
      rows += count;
      onProgress?.({ rows, total });
      if (rows >= total) {
        break;
      }
    }
    // An abort during the last `onProgress` still means no file.
    if (signal?.aborted) {
      throw aborted();
    }
    if (format === "xlsx") {
      return new Blob([book.finish()], { type: EXPORT_TYPES.xlsx });
    }
    if (format === "json") {
      parts.push(new Blob(["]"]));
    }
    return new Blob(parts, { type: EXPORT_TYPES[format] });
  }
}

/** The most rows an Excel sheet holds, as `XLSX_MAX_ROWS` in `opengrid-export`. */
const XLSX_MAX_ROWS = 1_048_575;

/** `maxRows` of a workbook written in the tab, unless the page says otherwise. */
const XLSX_TAB_MAX_ROWS = 250_000;

/** The name of the workbook's sheet: the source, which the writer may refuse. */
function sheetNameOf(query) {
  return typeof query.source === "string" && query.source !== "" ? query.source : "export";
}

/**
 * The XLSX writer of the tab, loaded the first time a workbook is asked for and
 * kept: a module of its own (`xlsx/`, built by `just wasm-build-xlsx`), so a
 * page that never exports to Excel does not fetch it. A failed load is not
 * kept, so a later call tries again.
 */
let xlsxModule;
async function loadXlsx() {
  xlsxModule ??= import("./xlsx/opengrid_xlsx.js").then(async (glue) => {
    await glue.default();
    return glue;
  });
  try {
    return await xlsxModule;
  } catch (error) {
    xlsxModule = undefined;
    throw coded(
      "module_not_loaded",
      `exportRows: the XLSX module did not load (${error?.message ?? error})`,
    );
  }
}

/**
 * `total_count` and the rows of an answer, whichever form it came in: from the
 * JSON, or from the header of the binary form (E35) — `total_count` at byte 8,
 * the row count at byte 16, both little-endian `u64`.
 */
function countsOf(answer) {
  if (typeof answer === "string") {
    const result = JSON.parse(answer);
    return { total_count: result.total_count, rows: result.columns[0]?.values.length ?? 0 };
  }
  const bytes = answer instanceof ArrayBuffer ? new Uint8Array(answer) : answer;
  if (bytes.byteLength < 24) {
    throw new TypeError("exportRows: the provider answered neither JSON nor the binary form");
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const columns = view.getUint32(24, true);
  return {
    total_count: Number(view.getBigUint64(8, true)),
    rows: columns === 0 ? 0 : Number(view.getBigUint64(16, true)),
  };
}

/** One piece from the provider; a synchronous throw becomes a rejection. */
async function ask(provider, queryJson, signal) {
  return provider.execute(queryJson, "", { signal });
}

/**
 * `promise`, unless `signal` aborts first — then an `AbortError` at once. The
 * tab and the worker cannot stop a query that has started; their answer is not
 * waited for.
 */
function unlessAborted(promise, signal) {
  if (!signal) {
    return promise;
  }
  return new Promise((resolve, reject) => {
    const onAbort = () => reject(aborted());
    signal.addEventListener("abort", onAbort, { once: true });
    promise.then(resolve, reject).finally(() => signal.removeEventListener("abort", onAbort));
  });
}

/**
 * What an export rejects with when the source changed under it: the pieces no
 * longer add up to one result, and a file of them would be wrong without
 * saying so.
 */
function changed(detail) {
  return coded(
    "source_changed",
    `exportRows: the source changed during the export (${detail}); export again`,
  );
}

/**
 * The pivot `host` shows, as an XLSX file from the server (issue #331).
 *
 * `get_pivot` writes a pivot's CSV in the element, from the answer it holds.
 * A workbook is written by `opengrid-server`, so this asks the server for the
 * pivot again — the element's view as a pivot query, through the provider's
 * `exportPivot` — and gets the same table as one flat sheet: one header row,
 * every row with its subtotals and the grand total in the table's order,
 * numbers and dates as cells of their type. Folded groups are exported, as
 * in the CSV. If the data moved since the table was drawn, the file is the
 * newer answer.
 *
 * **Only a provider that exports on the server**: `createPivotProvider` and
 * `createRestProvider` have `exportPivot`. With any other provider — the
 * engine in the tab or in a worker — it is a `TypeError`, as an XLSX of
 * `exportRows` is there.
 *
 * **The words are the element's.** The totals and the NULL and empty groups
 * read as in the table: the element's texts as they are now — its defaults,
 * or what `set_texts` made of them — are read from it and sent along. The
 * page hands over nothing.
 *
 * @param {{exportPivot: Function}} provider the server-backed provider.
 * @param {HTMLElement} host an `<opengrid-pivot>`.
 * @param {object} options `format` (`"xlsx"`), `signal`.
 * @returns {Promise<Blob>} the workbook.
 */
export async function exportPivot(provider, host, options = {}) {
  for (const key of Object.keys(options)) {
    // `texts` is the provider method's: here they are the element's.
    if (key === "texts" || !PIVOT_EXPORT_OPTIONS.includes(key)) {
      throw new TypeError(`exportPivot: unknown option "${key}"`);
    }
  }
  if (options.format !== "xlsx") {
    throw new TypeError(
      `exportPivot: format is "xlsx", not ${JSON.stringify(options.format)} — a pivot's CSV is get_pivot(host)`,
    );
  }
  if (typeof provider?.exportPivot !== "function") {
    // An XLSX file is written on the server; the pivot the element holds
    // cannot become one here.
    throw new TypeError(
      "exportPivot: an XLSX export needs a provider that exports on the server (createPivotProvider, createRestProvider)",
    );
  }
  if (options.signal?.aborted) {
    throw aborted();
  }
  const loaded = await loadOpengrid();
  if (loaded.fallback) {
    throw coded(
      "module_not_loaded",
      "exportPivot: the WebAssembly module did not load, and the pivot's view is read through it",
    );
  }
  const source = host?.getAttribute?.("datasource");
  const view = host?.localName === "opengrid-pivot" ? loaded.module.get_view(host) : null;
  if (!view || !source) {
    throw new TypeError("exportPivot: no pivot to export — an <opengrid-pivot> in the document, with a datasource");
  }
  // The request the element sends: `sort` and `filter` only when there is one.
  const query = { source, rows: view.rows, columns: view.columns, values: view.values };
  if (view.sort.length > 0) {
    query.sort = view.sort;
  }
  if (view.filter) {
    query.filter = view.filter;
  }
  // The element's words, in the order of `PIVOT_TEXTS` and `PIVOT_CALC_TEXTS`.
  const words = loaded.module.pivot_words(host);
  const texts = Object.fromEntries([...PIVOT_TEXTS, ...PIVOT_CALC_TEXTS].map((key, index) => [key, words[index]]));
  return provider.exportPivot(query, { ...options, texts });
}

/** What an aborted export rejects with, whatever reason `abort()` was given. */
function aborted() {
  return new DOMException("The export was aborted.", "AbortError");
}

/**
 * Supplies an element from one options object, and keeps it supplied.
 *
 * Every page — and every framework adapter — would otherwise have to know the
 * rules of the module functions itself: wait for the module; set the texts
 * before the provider, or the first paint is in English and the grid rebuilds;
 * set the view before the provider, or the grid asks twice and announces
 * twice; and write a controlled view back without looping. They live here,
 * once.
 *
 * `update` applies only what changed. A key left out of an update keeps its
 * value; a key given as `undefined` resets it (texts to English, no formats, no
 * presentation, no choices, no actions, no presets, no validators) — except `provider`,
 * which has no "none", and `view`, where `undefined` (or `null`) means the grid leads. Attributes
 * (`label`, `columns`, `group-by`, …) are not options: the page or the
 * framework sets them on the element as usual.
 *
 * **The view is controlled.** It is written whenever it differs from what the
 * grid shows: after the reader sorted, passing the same saved view again puts
 * it back. Writing back what the grid just reported costs nothing. `defaultView`
 * is the uncontrolled form: applied once, then the grid leads.
 *
 * The view needs the element in the document (before that it has no view to
 * set). On an element that is not, the view **and the provider** wait for the
 * next `update` — together, so the first query still asks for the view.
 *
 * **Editing** (issue #206): `onRowAdd` answers with the new row's state — or a
 * promise of it — which is `set_row_state`; `setCellState` and `setValues` on
 * the connection are `set_cell_state` and `set_values`, and wait for the
 * module like every option does.
 *
 * `connect` loads the module with `loadOpengrid()`, whose first call decides
 * the URLs: a page that needs its own calls `loadOpengrid(options)` first.
 *
 * @param {HTMLElement} host an `<opengrid-grid>`, `-table` or `-pivot`.
 * @param {object} options see `ConnectOptions` in `loader.d.ts`.
 * @returns {{ready: Promise<{fallback: boolean, module?: object}>, update: Function, setCellState: Function, setValues: Function, disconnect: Function}}
 */
export function connect(host, options = {}) {
  let current = { ...options };
  let module;
  let connected = true;
  /** What was last written to the element, per option, as a comparable key. */
  const applied = new Map();
  /** The whole view the element last reported, as a key. */
  let reported;
  /** The view this connection last wrote, and what the grid reported for it. */
  let written;
  let writtenResult;
  /** True while this connection's own `set_view` runs. */
  let writing = false;
  let defaultApplied = false;
  let deferred = false;

  const listeners = [
    [
      "opengrid-view-change",
      (event) => {
        reported = stableKey(event.detail.view);
        if (writing) {
          // The report of our own write: the grid took the view.
          writtenResult = reported;
          return;
        }
        current.onViewChange?.(event.detail.view);
      },
    ],
    ["opengrid-selection-change", (event) => current.onSelectionChange?.(event.detail)],
    ["opengrid-cell-change", (event) => current.onCellChange?.(event.detail)],
    ["opengrid-row-add", (event) => answerRowAdd(event.detail)],
    ["opengrid-paste", (event) => current.onPaste?.(event.detail)],
    ["opengrid-bulk-change", (event) => current.onBulkChange?.(event.detail)],
    ["opengrid-row-action", (event) => current.onRowAction?.(event.detail)],
    ["opengrid-cell-action", (event) => current.onCellAction?.(event.detail)],
    ["opengrid-toolbar-action", (event) => current.onToolbarAction?.(event.detail)],
    ["opengrid-drill-down", (event) => current.onDrillDown?.(event.detail)],
    ["opengrid-source-replaced", (event) => current.onSourceReplaced?.(event.detail)],
  ];
  for (const [type, listener] of listeners) {
    host.addEventListener(type, listener);
  }

  /**
   * `onRowAdd`'s answer becomes the row's state: a promise shows `saving` until
   * it settles — resolved with nothing, the row is saved — and a rejection is
   * an `error` with its message. An undone add has no row left to answer for.
   */
  function answerRowAdd(detail) {
    const answer = current.onRowAdd?.(detail);
    if (answer == null || detail.undo) {
      return;
    }
    const key = detail.provisionalKey;
    if (typeof answer.then !== "function") {
      setRowState(key, answer);
      return;
    }
    setRowState(key, { state: "saving" });
    answer.then(
      (state) => setRowState(key, state ?? { state: "saved" }),
      (error) => setRowState(key, { state: "error", message: String(error?.message ?? error) }),
    );
  }

  function setRowState(key, { state, key: saved, message }) {
    if (module && connected) {
      module.set_row_state(host, key, state, state === "saved" ? saved : message);
    }
  }

  /** Runs `call` with the module — now, or once it has loaded. */
  function withModule(call) {
    if (module) {
      call(module);
    } else {
      ready.then(() => module && connected && call(module));
    }
  }

  /** Writes one option if it differs from what the element has. */
  function write(name, value, key, apply) {
    if (applied.has(name) && applied.get(name) === key) {
      return;
    }
    applied.set(name, key);
    apply(value);
  }

  /**
   * Writes `view` unless the grid shows it already: it just reported exactly
   * this, or this connection wrote it and the grid has not moved since. Only a
   * view the grid took counts as written — one it refused (a column it does
   * not have yet) is tried again on the next update.
   */
  function writeView(view) {
    const key = stableKey(view);
    if (key === reported || (key === written && writtenResult === reported)) {
      return;
    }
    writing = true;
    writtenResult = undefined;
    try {
      module.set_view(host, view);
    } finally {
      writing = false;
    }
    if (writtenResult !== undefined) {
      written = key;
    } else {
      written = undefined;
    }
    // The view the element now has, whether or not it changed.
    reported = stableKey(module.get_view(host));
    if (written !== undefined) {
      writtenResult = reported;
    }
  }

  function apply(changed) {
    if (!module || !connected) {
      return;
    }
    // The order is the point: texts first (they are in the skeleton), then
    // what the rows are drawn with, then the view, then the provider — so the
    // first query is the only one and asks for the right thing.
    if ("texts" in changed) {
      const texts = changed.texts ?? {};
      write("texts", texts, stableKey(texts), (value) => {
        // `set_texts` adds to the texts the element has; this option is all of
        // them, so what an earlier value set and this one leaves out goes first.
        module.set_texts(host, null);
        if (Object.keys(value).length > 0) {
          module.set_texts(host, value);
        }
      });
    }
    if ("formats" in changed) {
      const formats = changed.formats ?? {};
      write("formats", formats, identityKey(formats), (value) => module.set_formats(host, value));
    }
    if ("presentation" in changed) {
      const presentation = changed.presentation ?? {};
      write("presentation", presentation, stableKey(presentation), (value) =>
        module.set_columns(host, value),
      );
    }
    if ("choices" in changed) {
      const choices = changed.choices ?? {};
      write("choices", choices, stableKey(choices), (value) => module.set_choices(host, value));
    }
    if ("actions" in changed) {
      const actions = changed.actions ?? [];
      write("actions", actions, stableKey(actions), (value) => module.set_actions(host, value));
    }
    if ("cellActions" in changed) {
      const cellActions = changed.cellActions ?? [];
      write("cellActions", cellActions, stableKey(cellActions), (value) =>
        module.set_cell_actions(host, value),
      );
    }
    if ("toolbarItems" in changed) {
      const toolbarItems = changed.toolbarItems ?? [];
      write("toolbarItems", toolbarItems, stableKey(toolbarItems), (value) =>
        module.set_toolbar(host, value),
      );
    }
    if ("presets" in changed || "presetOptions" in changed) {
      const presets = current.presets ?? [];
      const presetOptions = current.presetOptions ?? {};
      write("presets", presets, stableKey({ presets, presetOptions }), (value) =>
        module.set_presets(host, value, presetOptions),
      );
    }
    if ("cellTemplates" in changed) {
      const cellTemplates = changed.cellTemplates ?? {};
      write("cellTemplates", cellTemplates, identityKey(cellTemplates), (value) =>
        module.set_cell_templates(host, value),
      );
    }
    if ("detailRenderer" in changed) {
      const detailRenderer = changed.detailRenderer ?? null;
      write("detailRenderer", detailRenderer, identityKey({ detailRenderer }), (value) =>
        module.set_detail_renderer(host, value),
      );
    }
    if ("validators" in changed) {
      const validators = changed.validators ?? {};
      write("validators", validators, identityKey(validators), (value) =>
        module.set_validators(host, value),
      );
    }

    const wantsView =
      current.view != null ? "view" in changed || deferred : !defaultApplied && current.defaultView != null;
    if (wantsView && !host.isConnected) {
      // Nothing to set a view on yet; the provider waits with it, or the grid
      // would ask for its default order first.
      if (!deferred) {
        console.warn("[opengrid] connect: the element is not in the document; call update() once it is");
      }
      deferred = true;
      return;
    }
    if (wantsView) {
      deferred = false;
      if (reported === undefined) {
        reported = stableKey(module.get_view(host));
      }
      if (current.view != null) {
        writeView(current.view);
      } else {
        defaultApplied = true;
        writeView(current.defaultView);
      }
    }
    if (("provider" in changed || "provider" in current) && current.provider) {
      write("provider", current.provider, current.provider, (value) =>
        module.set_provider(host, value),
      );
    }
  }

  const ready = loadOpengrid().then((loaded) => {
    if (!loaded.fallback) {
      module = loaded.module;
      apply(current);
    }
    return loaded;
  });

  return {
    ready,
    update(next = {}) {
      if (!connected) {
        return;
      }
      current = { ...current, ...next };
      apply(next);
    },
    setCellState(key, column, state, message) {
      withModule((loaded) => loaded.set_cell_state(host, key, column, state, message));
    },
    setValues(values) {
      withModule((loaded) => loaded.set_values(host, values));
    },
    disconnect() {
      connected = false;
      for (const [type, listener] of listeners) {
        host.removeEventListener(type, listener);
      }
    },
  };
}

/**
 * Rows to a table in one call: the schema (`schema`, or `inferSchema(rows)`), a provider (the
 * worker, unless `provider` is given), the rows loaded into it, and the element connected.
 * `datasource` becomes `rows` and `columns` every field, where the element has none. For
 * `<opengrid-grid>` and `<opengrid-table>`; a pivot's `columns` are its own.
 *
 * @param {HTMLElement} host
 * @param {Record<string, unknown>[]} rows
 * @param {{schema?: string, provider?: object}} [options]
 * @returns {Promise<{schema: string, provider: object, connection: object}>}
 */
export async function fromRows(host, rows, { schema, provider } = {}) {
  const used = schema ?? inferSchema(rows);
  const target = provider ?? createWorkerProvider();
  if (!host.getAttribute("datasource")) {
    host.setAttribute("datasource", "rows");
  }
  if (!host.getAttribute("columns")) {
    const names = JSON.parse(used).fields.filter((field) => field.from == null).map((field) => field.name);
    host.setAttribute("columns", names.join(","));
  }
  // The module loads while the rows go in; the provider is set once they are there.
  await Promise.all([target.loadRows(host.getAttribute("datasource"), rows, used), loadOpengrid()]);
  const connection = connect(host, { provider: target });
  await connection.ready;
  return { schema: used, provider: target, connection };
}

/**
 * A JSON key that does not depend on the order an object's keys were written
 * in; `each` may stand in for a value first.
 */
function stableKey(value, each = (inner) => inner) {
  return JSON.stringify(value, (_, raw) => {
    const inner = each(raw);
    return inner && typeof inner === "object" && !Array.isArray(inner)
      ? Object.fromEntries(Object.entries(inner).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
      : inner;
  });
}

/**
 * Formats and validators compare by identity where they are functions and by
 * value elsewhere (`Intl` options, `block`). Function identities are numbered
 * per call site so two different functions never compare equal.
 */
const functionIds = new WeakMap();
let nextFunctionId = 1;
function identityKey(value) {
  return stableKey(value, (inner) => {
    if (typeof inner !== "function") {
      return inner;
    }
    if (!functionIds.has(inner)) {
      functionIds.set(inner, nextFunctionId++);
    }
    return { function: functionIds.get(inner) };
  });
}
