/** The provider that asks an `opengrid-server` over HTTP, and what the other HTTP provider shares with it. Internal. */

import { coded } from "../errors.js";
import { createChangeStream } from "./worker.js";
import { CSV_OPTIONS, EXPORT_TYPES, PIVOT_EXPORT_OPTIONS } from "../export-options.js";

/**
 * A provider that talks to an `opengrid-server` over HTTP.
 *
 * The same shape as `createLocalProvider` and `createWorkerProvider`, so a page
 * swaps local for remote without touching the grid: `set_provider` sees one
 * `execute(queryJson)` either way. The difference is only where the work
 * happens — and that the answer can fail for reasons a local engine never has.
 *
 * The server's error form (docs/protocol.md, Errors) is unwrapped here: a failed request
 * rejects with the server's own sentence, so the grid's status line shows
 * "unknown source …" rather than "HTTP 404". The `Error` also carries the
 * HTTP `status` and the form's `code` and `path` (issue #16), so a page can
 * tell a `busy` server from a request that is too big without reading the
 * sentence.
 *
 * No request follows a redirect (`redirect: "error"`): the bearer token goes
 * to the URL the page configured, and nowhere a response points to.
 *
 * @param {object} options
 * @param {string} options.url base URL of the server, e.g. `http://127.0.0.1:8081`.
 * @param {string} options.source the configured data source name.
 * @param {string} [options.token] bearer token; the server refuses without one.
 * @returns {{execute: Function, describe: Function, export: Function, exportPivot: Function}}
 */
export function createRestProvider({ url, source, token, watch = false } = {}) {
  const base = String(url).replace(/\/$/, "");
  const endpoint = `${base}/query/${encodeURIComponent(source)}`;
  const headers = { "Content-Type": "application/json", Accept: ACCEPT_ANSWER };
  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }
  // The export answers a file, CSV or JSON, whatever a query would.
  const { Accept: _answer, ...exportHeaders } = headers;
  const changes = watch
    ? createChangeStream(`${base}/watch/${encodeURIComponent(source)}`, token)
    : null;

  return {
    /**
     * With `watch: true`, `set_provider` calls this: the grid hears
     * `opengrid-source-changed` when the server says the source changed
     * (issue #328). A page does not call it.
     */
    watch(host) {
      changes?.watch(host);
    },

    /** Closes the change stream, if there is one. */
    terminate() {
      changes?.close();
    },

    /** Where the queries run; the grid names it in its footer (issue #33). */
    kind: "remote",
    /**
     * What the server says this source is: `{ name, schema, capabilities }`. A
     * grid asks it for the derived fields of its source (issue #528); the
     * provider is for one source, so an argument is ignored.
     *
     * A planner needs both halves before it can split anything — the
     * schema to validate against, the capabilities to know what may be pushed.
     * The schema is the one this token is allowed to see.
     */
    async describe() {
      const response = await fetch(`${base}/source/${encodeURIComponent(source)}`, {
        headers: token ? { Authorization: headers.Authorization } : {},
        redirect: "error",
      });
      const text = await response.text();
      if (!response.ok) {
        throw refusal(text, response.status);
      }
      return JSON.parse(text);
    },

    async execute(queryJson, _mode, { signal } = {}) {
      const response = await fetch(endpoint, {
        method: "POST",
        headers,
        body: queryJson,
        signal,
        redirect: "error",
      });
      return answerOf(response);
    },

    /**
     * `POST /export/{source}`: every row of `query` in **one** streamed request,
     * as a `Blob` (issue #2). The server reads its source through a cursor
     * and writes the rows in the notation `exportRows` writes in the tab, so
     * the file is the same byte for byte — one request instead of pieces, and
     * against PostgreSQL no `OFFSET` that gets dearer with every piece.
     *
     * The server's rules are `/query`'s: the token, `allowed_fields`, the
     * mandatory row filter. Its own bound is `max_export_rows`; more is an
     * error with the server's sentence before the first byte. The row count
     * arrives before the rows (`X-Total-Count`), so `maxRows` refuses without
     * reading the body, and `onProgress` hears `{ rows, total }` once, at the
     * end. `signal` aborts the request, the download included; the server
     * notices at its next piece and ends the query.
     *
     * @param {object} query the query, as an object — as `exportRows` takes it.
     * @param {object} [options] `format`, `signal`, `maxRows`, `onProgress`
     *   and the CSV options (`delimiter`, `bom`, `protectFormulas`, `null`).
     * @returns {Promise<Blob>} `text/csv;charset=utf-8` or `application/json`.
     */
    async export(query, { format = "csv", signal, maxRows, onProgress, headers, ...csv } = {}) {
      for (const key of Object.keys(csv)) {
        if (!CSV_OPTIONS.includes(key)) {
          throw new TypeError(`export: unknown option "${key}"`);
        }
      }
      // The server checks the options (a wrong one is its 400, with a
      // sentence); here they only become parameters, under their own names.
      const parameters = new URLSearchParams({ format });
      for (const key of CSV_OPTIONS) {
        if (csv[key] !== undefined) {
          parameters.set(key, String(csv[key]));
        }
      }
      // The header texts of CSV and XLSX, one parameter each (issue #353).
      for (const [column, text] of Object.entries(headers ?? {})) {
        parameters.set(`header.${column}`, text);
      }
      const response = await fetch(`${base}/export/${encodeURIComponent(source)}?${parameters}`, {
        method: "POST",
        headers: exportHeaders,
        body: JSON.stringify(query),
        signal,
        redirect: "error",
      });
      if (!response.ok) {
        throw refusal(await response.text(), response.status);
      }
      // The count is the server's promise about the rows that follow; without
      // it there is nothing to hold `maxRows` or the progress against, and a
      // missing one read as 0 would pass any bound.
      const counted = response.headers.get("X-Total-Count");
      if (counted === null || !/^\d+$/.test(counted.trim())) {
        await response.body?.cancel();
        throw new Error("export: the server did not say how many rows follow (X-Total-Count)");
      }
      const total = Number(counted);
      if (maxRows !== undefined && total > maxRows) {
        // Not one row more than needed: the body is dropped unread.
        await response.body?.cancel();
        throw coded(
          "too_many_rows",
          `export: ${total} rows match, more than the ${maxRows} an export may have (maxRows)`,
        );
      }
      const blob = await response.blob();
      onProgress?.({ rows: total, total });
      // The type `exportRows` gives its Blob, whatever the header's spelling.
      return new Blob([blob], { type: EXPORT_TYPES[format] ?? EXPORT_TYPES.csv });
    },

    /** `POST /pivot/{source}?format=xlsx`: see {@link pivotWorkbook}. */
    exportPivot(pivotQuery, options) {
      return pivotWorkbook(`${base}/pivot/${encodeURIComponent(source)}`, exportHeaders, pivotQuery, options);
    },
  };
}

/**
 * The texts a pivot's workbook is written in: the keys `set_texts` gives
 * them, and the parameters `POST /pivot/{source}?format=xlsx` reads.
 */
export const PIVOT_TEXTS = ["noValue", "emptyValue", "total", "subtotal"];

/**
 * What a calculated measure is shown as (issue #329), after `PIVOT_TEXTS` in
 * the order `pivot_words` gives them. Sent only with a query that has one: a
 * server from before calculated measures refuses a parameter it does not know.
 */
export const PIVOT_CALC_TEXTS = ["shareOfRow", "shareOfColumn", "shareOfTotal", "runningTotal"];

/**
 * `POST /pivot/{source}?format=xlsx`: a pivot as an XLSX file, a `Blob`
 * (issue #331) — what `exportPivot` of the REST and the pivot provider does.
 *
 * The server answers the pivot of `pivotQuery` as one flat sheet, the table a
 * pivot's CSV is: one header row, every row with its subtotals and the grand
 * total, numbers and dates as cells of their type. Its rules are `/pivot`'s —
 * the token, `allowed_fields`, the mandatory row filter, the pivot's limits —
 * and an export's: `max_xlsx_rows`, and a place among the running exports.
 *
 * `texts` are the words for a total and for a NULL or empty group, under the
 * keys of {@link PIVOT_TEXTS}, and — for a query with a calculated measure —
 * the words of {@link PIVOT_CALC_TEXTS}; any other key is ignored. `exportPivot` reads
 * them from the element; a page that calls this method with a query of its
 * own hands them over, or gets the server's English defaults.
 *
 * @param {string} endpoint `/pivot/{source}` of the server.
 * @param {object} headers the provider's, without `Accept`.
 * @param {object} pivotQuery the pivot query, as an object.
 * @param {object} [options] `format` (`"xlsx"`), `texts`, `signal`.
 * @returns {Promise<Blob>} the workbook.
 */
export async function pivotWorkbook(endpoint, headers, pivotQuery, options = {}) {
  for (const key of Object.keys(options)) {
    if (!PIVOT_EXPORT_OPTIONS.includes(key)) {
      throw new TypeError(`exportPivot: unknown option "${key}"`);
    }
  }
  const { format, texts, signal } = options;
  if (format !== "xlsx") {
    throw new TypeError(
      `exportPivot: format is "xlsx", not ${JSON.stringify(format)} — a pivot's CSV is get_pivot(host)`,
    );
  }
  const parameters = new URLSearchParams({ format });
  const calculated = Array.isArray(pivotQuery?.values) && pivotQuery.values.some((value) => value?.calc);
  for (const key of calculated ? [...PIVOT_TEXTS, ...PIVOT_CALC_TEXTS] : PIVOT_TEXTS) {
    if (typeof texts?.[key] === "string") {
      parameters.set(key, texts[key]);
    }
  }
  const response = await fetch(`${endpoint}?${parameters}`, {
    method: "POST",
    headers,
    body: JSON.stringify(pivotQuery),
    signal,
    redirect: "error",
  });
  if (!response.ok) {
    throw refusal(await response.text(), response.status);
  }
  // A server from before this export ignores the parameter and answers the
  // pivot itself: that is not a file to hand out under a workbook's name.
  const type = (response.headers.get("Content-Type") ?? "").split(";")[0].trim().toLowerCase();
  if (type !== EXPORT_TYPES.xlsx) {
    await response.body?.cancel();
    throw new Error("exportPivot: the server answered the pivot, not a workbook — it does not write a pivot as XLSX");
  }
  return new Blob([await response.blob()], { type: EXPORT_TYPES.xlsx });
}

/**
 * What a provider asks the server for: the binary result form (E35), JSON as
 * the fallback — a server that does not know the form answers JSON, and
 * `answerOf` takes that too.
 */
export const COLUMNS_TYPE = "application/vnd.opengrid.columns";

export const ACCEPT_ANSWER = `${COLUMNS_TYPE}, application/json;q=0.9`;

/**
 * A response as a provider's answer: the bytes of the binary form, the result
 * JSON otherwise, the server's refusal as an `Error`.
 */
export async function answerOf(response) {
  if (!response.ok) {
    throw refusal(await response.text(), response.status);
  }
  const type = response.headers.get("Content-Type") ?? "";
  if (type.split(";")[0].trim().toLowerCase() === COLUMNS_TYPE) {
    return new Uint8Array(await response.arrayBuffer());
  }
  return response.text();
}

/**
 * A failed request as the `Error` it rejects with (issue #16). The message is
 * the server's own sentence, or the status when the body is not the error
 * form of docs/protocol.md (Errors). The fields are what a page branches on without reading
 * the sentence: `status` always, `code` and `path` when the error form has
 * them.
 */
export function refusal(body, status) {
  let form;
  try {
    form = JSON.parse(body)?.error;
  } catch {
    // A body that is not the error form: the status is all there is.
  }
  let message = `HTTP ${status}`;
  if (form?.message) {
    message = form.path ? `${form.message} (${form.path})` : form.message;
  }
  const error = new Error(message);
  error.status = status;
  if (typeof form?.code === "string") {
    error.code = form.code;
  }
  if (typeof form?.path === "string") {
    error.path = form.path;
  }
  return error;
}
