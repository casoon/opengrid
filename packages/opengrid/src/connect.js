/** `connect()`, the bridge between an element and a provider, and `fromRows`, which builds one from plain rows. Internal. */

import { coded } from "./errors.js";
import { createWorkerProvider } from "./providers/worker.js";
import { inferSchema } from "./schema.js";
import { loadOpengrid } from "./wasm.js";

/**
 * What an export rejects with when the source changed under it: the pieces no
 * longer add up to one result, and a file of them would be wrong without
 * saying so.
 */
export function changed(detail) {
  return coded(
    "source_changed",
    `exportRows: the source changed during the export (${detail}); export again`,
  );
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
      write("choices", choices, identityKey(choices), (value) => module.set_choices(host, value));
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
export function stableKey(value, each = (inner) => inner) {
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

export function identityKey(value) {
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
