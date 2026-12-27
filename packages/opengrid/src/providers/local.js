/** The provider that runs the engine on the main thread. Internal. */

import { columnLoader, createQueue, piecesOf, rowsJson, sizeOf } from "../pack.js";
import { createWatchers } from "./worker.js";
import { withCollator } from "../wasm.js";

/**
 * A provider over an engine that is already initialised on the main thread.
 *
 * The fallback path of the elements: no worker, the same shape as
 * `createWorkerProvider`, so a page can swap the two without changing the grid.
 *
 * @param {object} engine the loaded `Engine` from the engine module.
 * @returns {{load: Function, execute: Function, terminate: Function}}
 */
export function createLocalProvider(engine) {
  const watchers = createWatchers();
  const streamInTurn = createQueue();
  // Rows as packs of columns (issue #445); an engine module without the calls takes the JSON route.
  const loadRowsAsColumns = columnLoader({
    all: async (name, schema, rows, pack) => {
      engine.begin_columns(name, schema, rows);
      engine.push_columns(new Uint8Array(pack));
      engine.end_columns();
    },
    begin: async (name, schema, rows) => engine.begin_columns(name, schema, rows),
    push: async (pack) => engine.push_columns(new Uint8Array(pack)),
    end: async () => engine.end_columns(),
    abort: async () => engine.abort_columns(),
  });
  return {
    /** Where the queries run; the grid names it in its footer (issue #33). */
    kind: "local",
    async load(name, bytes, schema) {
      engine.load_csv(
        name,
        bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes),
        schema,
      );
      watchers.loaded(name);
    },
    async loadStream(name, source, schema, options = {}) {
      await streamInTurn(async () => {
        engine.begin_csv(name, schema, sizeOf(source));
        try {
          for await (const buffer of piecesOf(source, options.chunkSize)) {
            engine.push_csv(new Uint8Array(buffer));
          }
          engine.end_csv();
        } catch (error) {
          engine.abort_csv();
          throw error;
        }
      });
      watchers.loaded(name);
    },
    async loadRows(name, rows, schema) {
      if (!(await loadRowsAsColumns(name, rows, schema))) {
        engine.load_rows(name, rowsJson(rows), schema);
      }
      watchers.loaded(name);
    },
    watch(host) {
      watchers.watch(host);
    },
    /** The answer itself, or a promise of it while the collator loads (S4a). */
    execute(queryJson) {
      return withCollator(engine, queryJson, () => engine.execute_columns(queryJson));
    },
    /** Frees the source `name` (issue #459), as the worker provider does. */
    async unload(name) {
      return engine.unload(name);
    },
    /** What the source `name` is (issue #528), as the worker provider says it. */
    async describe(name) {
      return { name, schema: JSON.parse(engine.describe(name)) };
    },
    /** What the engine holds (issue #70), as the worker provider says it. */
    async stats() {
      return { kind: "local", ...JSON.parse(engine.stats()) };
    },
    /** A pivot over the engine's sources, in the binary form (issue #28). */
    pivot(pivotJson) {
      return engine.pivot_columns(pivotJson);
    },
    terminate() {},
  };
}
