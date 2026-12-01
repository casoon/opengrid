/** The provider that plans between the tab and the server. Internal. */

import { withCollator } from "../wasm.js";

/**
 * A provider that splits each query between a remote source and the engine in
 * this tab.
 *
 * Three steps, all of them JSON:
 *
 * 1. the `Planner` splits the query into the half the source can answer and the
 *    half that is left,
 * 2. the remote provider answers its half,
 * 3. the engine finishes the rest over that answer.
 *
 * When the source can answer everything, step 3 does not happen and the remote
 * answer is passed through untouched — so a capable server costs nothing.
 *
 * The plan is handed to `onPlan` before anything is sent: that is how it becomes
 * "offengelegt für Debugging, Performance-Analyse und Developer-Tools", and it
 * is a plain object (`{ mode, describe, steps, source, client }`).
 *
 * @param {object} options
 * @param {{execute: Function}} options.remote the source-side provider, usually
 *   `createRestProvider(...)`.
 * @param {{plan: Function, finish: Function}} options.planner a `Planner` from
 *   the WASM module, built with the source's schema and capabilities.
 * @param {string} [options.mode] `local`, `remote`, `hybrid` or `auto`; the
 *   element's `mode` attribute overrides it per query.
 * @param {Function} [options.onPlan] called with each plan.
 * @returns {{execute: Function}}
 */
export function createHybridProvider({ remote, planner, mode = "auto", onPlan } = {}) {
  return {
    /** Where the queries run; the grid names it in its footer (issue #33). */
    kind: "hybrid",
    // What the source is, where the remote half can say (issue #528).
    ...(typeof remote?.describe === "function" ? { describe: (source) => remote.describe(source) } : {}),
    async execute(queryJson, elementMode, { signal } = {}) {
      // The element's attribute wins when it has one: the page sets the default,
      // the markup can override it per grid.
      const plan = JSON.parse(planner.plan(queryJson, elementMode || mode));
      if (onPlan) {
        onPlan(plan);
      }
      // The remote half is the one that can be stopped; the engine's half runs
      // after it and is synchronous. The source half has no element mode of
      // its own: the plan already decided where it runs.
      const partial = await remote.execute(JSON.stringify(plan.source), "", { signal });
      if (!plan.client) {
        return partial;
      }
      // The engine finishes in the form the source answered in — with its
      // collator, when the client's half sorts by a locale (S4a).
      const client = JSON.stringify(plan.client);
      return withCollator(planner, client, () =>
        typeof partial === "string"
          ? planner.finish(client, partial)
          : planner.finish_columns(client, partial),
      );
    },
  };
}
