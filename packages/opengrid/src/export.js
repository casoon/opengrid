/** The export pipeline: `exportRows` and `exportPivot`, the workbook module, pieces and abort handling. Internal. */

import { changed } from "./connect.js";
import { coded } from "./errors.js";
import {
  CSV_OPTIONS,
  EXPORT_OPTIONS,
  EXPORT_TYPES,
  NO_ROWS,
  PIVOT_EXPORT_OPTIONS,
} from "./export-options.js";
import { PIVOT_CALC_TEXTS, PIVOT_TEXTS } from "./providers/rest.js";
import { loadOpengrid } from "./wasm.js";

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
 * grid happened to show. A list column has no order and stays out, where the
 * provider's `describe` says which columns are lists.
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

  const lists = await listColumns(provider, query.source, signal);
  const sort = [...(query.sort ?? [])];
  for (const field of query.select) {
    if (!lists.has(field) && !sort.some((key) => key.field === field)) {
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
export const XLSX_MAX_ROWS = 1_048_575;

/** `maxRows` of a workbook written in the tab, unless the page says otherwise. */
export const XLSX_TAB_MAX_ROWS = 250_000;

/** The name of the workbook's sheet: the source, which the writer may refuse. */
export function sheetNameOf(query) {
  return typeof query.source === "string" && query.source !== "" ? query.source : "export";
}

/**
 * The XLSX writer of the tab, loaded the first time a workbook is asked for and
 * kept: a module of its own (`xlsx/`, built by `just wasm-build-xlsx`), so a
 * page that never exports to Excel does not fetch it. A failed load is not
 * kept, so a later call tries again.
 */
let xlsxModule;

export async function loadXlsx() {
  xlsxModule ??= import("../xlsx/opengrid_xlsx.js").then(async (glue) => {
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
export function countsOf(answer) {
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

/**
 * The list columns of `source`. A query that sorts by one is refused (issue #701).
 *
 * None where the provider cannot say what its source is. A `describe` that fails
 * is not the export's error: the source answers the export itself with its own.
 */
async function listColumns(provider, source, signal) {
  if (typeof provider.describe !== "function") {
    return new Set();
  }
  try {
    const { schema } = await unlessAborted(provider.describe(source), signal);
    return new Set(
      schema.fields.filter((field) => field.type.startsWith("list<")).map((field) => field.name),
    );
  } catch {
    if (signal?.aborted) {
      throw aborted();
    }
    return new Set();
  }
}

/** One piece from the provider; a synchronous throw becomes a rejection. */
export async function ask(provider, queryJson, signal) {
  return provider.execute(queryJson, "", { signal });
}

/**
 * `promise`, unless `signal` aborts first — then an `AbortError` at once. The
 * tab and the worker cannot stop a query that has started; their answer is not
 * waited for.
 */
export function unlessAborted(promise, signal) {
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
export function aborted() {
  return new DOMException("The export was aborted.", "AbortError");
}
