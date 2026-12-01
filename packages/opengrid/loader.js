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

export { connect, fromRows } from "./src/connect.js";
export { exportPivot, exportRows } from "./src/export.js";
export { createHybridProvider } from "./src/providers/hybrid.js";
export { createLocalProvider } from "./src/providers/local.js";
export { createPivotProvider } from "./src/providers/pivot.js";
export { createRestProvider } from "./src/providers/rest.js";
export { createWorkerProvider } from "./src/providers/worker.js";
export { inferSchema, suggestColumns } from "./src/schema.js";
export { loadOpengrid } from "./src/wasm.js";
