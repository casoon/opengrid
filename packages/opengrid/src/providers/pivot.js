/** The provider that asks an `opengrid-server` for a whole pivot. Internal. */

import { ACCEPT_ANSWER, answerOf, pivotWorkbook } from "./rest.js";

/**
 * A provider that asks an `opengrid-server` for a whole **pivot**.
 *
 * The same shape as every other provider — `execute(json)` in, JSON out — so
 * `set_provider` is unchanged; only the endpoint and the body differ. What comes
 * back is the pivot wire form: the ordinary result under `result`, plus the
 * level of each row and what each generated column stands for.
 *
 * @param {object} options
 * @param {string} options.url base URL of the server.
 * @param {string} options.source the configured data source name.
 * @param {string} [options.token] bearer token.
 * @returns {{execute: Function, pivot: Function, exportPivot: Function}}
 */
export function createPivotProvider({ url, source, token } = {}) {
  const endpoint = `${String(url).replace(/\/$/, "")}/pivot/${encodeURIComponent(source)}`;
  const headers = { "Content-Type": "application/json", Accept: ACCEPT_ANSWER };
  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }

  async function pivot(pivotJson, _mode, { signal } = {}) {
    const response = await fetch(endpoint, {
      method: "POST",
      headers,
      body: pivotJson,
      signal,
      redirect: "error",
    });
    return answerOf(response);
  }

  // The export answers a file, whatever a pivot would.
  const { Accept: _answer, ...exportHeaders } = headers;

  return {
    /** Where the queries run; the grid names it in its footer (issue #33). */
    kind: "remote",
    // `pivot` is what `<opengrid-pivot>` calls (issue #28); `execute` stays for
    // a page that called it before.
    execute: pivot,
    pivot,
    /** `POST /pivot/{source}?format=xlsx`: see {@link pivotWorkbook}. */
    exportPivot(pivotQuery, options) {
      return pivotWorkbook(endpoint, exportHeaders, pivotQuery, options);
    },
  };
}
