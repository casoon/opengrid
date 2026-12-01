"use client";

/**
 * React components for `@casoon/opengrid`.
 *
 * A thin shell around `connect`: the component renders the custom element with
 * its attributes, and hands everything else — provider, texts, formats,
 * presentation, choices, actions, validators, the view and the event
 * callbacks — to one connection. The rules of the module functions live in `connect`, not here.
 *
 * Three things only a React shell has to know:
 *
 * - **Attributes are rendered, not set later.** So they are in the server
 *   HTML too. A boolean attribute (`selection`, `toolbar`, …) is present or
 *   absent: React 18 would write `selection="false"` for `false`, and for a
 *   boolean attribute presence is what counts, so `true` becomes `""` and
 *   `false` leaves it out — the same in React 18 and 19. (`""` is safe only
 *   because the element has no JS property of those names: React 19 sets a
 *   property where one exists, and `""` is falsy.) The HTML booleans a page
 *   passes through — `hidden`, `inert`, `autoFocus` — *are* properties of
 *   every element, so they go on as `true`, which React 19 sets as the
 *   property and React 18 writes as a present attribute; `false` leaves them
 *   out, where React 18 would write `hidden="false"` and hide the grid.
 * - **`"use client"`:** hooks and refs, so a Server Component imports it as a
 *   client boundary.
 * - **StrictMode mounts twice in development**, and that costs nothing:
 *   `connect` applies only once the module has loaded, a microtask later at
 *   the earliest, so the first connection is disconnected before it has
 *   written anything, and only the second one asks the source.
 * - **An option is passed when it is set, or was set last time** — so a prop
 *   that goes away is reset (`connect`'s `undefined`), and one that was never
 *   there is not reset on every render.
 * - **The ref is the element,** and the element behind it carries the
 *   connection's `setCellState` and `setValues` — there is no other object a
 *   React ref could be without ceasing to be the element.
 */

import { createElement, forwardRef, useEffect, useImperativeHandle, useRef } from "react";
import { connect } from "../loader.js";

/** The HTML boolean attributes a page may pass through, by prop name. */
const HTML_BOOLEANS = { hidden: "hidden", inert: "inert", autoFocus: "autofocus" };

/** What `connect` takes, by prop name. */
const OPTIONS = [
  "provider",
  "texts",
  "formats",
  "presentation",
  "choices",
  "view",
  "defaultView",
  "onViewChange",
  "onSelectionChange",
  "onCellChange",
  "actions",
  "cellActions",
  "toolbarItems",
  "presets",
  "presetOptions",
  "validators",
  "cellTemplates",
  "detailRenderer",
  "onRowAdd",
  "onPaste",
  "onBulkChange",
  "onRowAction",
  "onCellAction",
  "onToolbarAction",
  "onDrillDown",
  "onSourceReplaced",
];

/**
 * Builds one component.
 *
 * @param {string} tag the custom element.
 * @param {string} displayName the component's name in the React tools.
 * @param {Record<string, string>} attributes prop name → attribute name.
 * @param {string[]} booleans the props that are boolean attributes.
 */
function component(tag, displayName, attributes, booleans) {
  const Component = forwardRef(function OpengridComponent(props, ref) {
    const element = useRef(null);
    const connection = useRef(null);
    /** The options of the last render, to tell a removed prop from an absent one. */
    const previous = useRef({});
    useImperativeHandle(
      ref,
      () =>
        Object.assign(element.current, {
          setCellState: (...args) => connection.current?.setCellState(...args),
          setValues: (values) => connection.current?.setValues(values),
        }),
      [],
    );

    const rendered = { ref: element };
    const options = {};
    for (const [name, value] of Object.entries(props)) {
      if (OPTIONS.includes(name)) {
        options[name] = value;
      } else if (name in HTML_BOOLEANS) {
        rendered[HTML_BOOLEANS[name]] = value ? true : undefined;
      } else if (name in attributes) {
        if (booleans.includes(name)) {
          rendered[attributes[name]] = value ? "" : undefined;
        } else {
          rendered[attributes[name]] = value == null ? undefined : String(value);
        }
      } else if (name === "className") {
        // `class` on a custom element: React 18 would write `classname`.
        rendered.class = value;
      } else {
        rendered[name] = value;
      }
    }

    // Unmount: the listeners go; the element keeps its state for as long as
    // it lives (docs/api.md §Connecting).
    useEffect(
      () => () => {
        connection.current?.disconnect();
        connection.current = null;
      },
      [],
    );

    // Every render: connect once, then update — `connect` writes only what
    // changed, so passing everything each time costs nothing.
    useEffect(() => {
      const last = previous.current;
      previous.current = options;
      if (connection.current) {
        const changed = {};
        for (const name of OPTIONS) {
          if (options[name] !== undefined || last[name] !== undefined) {
            changed[name] = options[name];
          }
        }
        connection.current.update(changed);
      } else {
        if (props.view != null && props.defaultView != null) {
          console.warn(
            `[opengrid] <${displayName}> has both view and defaultView; the view is controlled and leads`,
          );
        }
        // Only what is set: `texts={undefined}` is no texts, not a reset.
        connection.current = connect(
          element.current,
          Object.fromEntries(Object.entries(options).filter(([, value]) => value !== undefined)),
        );
      }
    });

    return createElement(tag, rendered);
  });
  Component.displayName = displayName;
  return Component;
}

export const OpengridGrid = component(
  "opengrid-grid",
  "OpengridGrid",
  {
    label: "label",
    datasource: "datasource",
    columns: "columns",
    windowSize: "window-size",
    pageSize: "page-size",
    mode: "mode",
    groupBy: "group-by",
    tree: "tree",
    treeKey: "tree-key",
    rowKey: "row-key",
    rowMuted: "row-muted",
    filter: "filter",
    collation: "collation",
    addRow: "add-row",
    editLocked: "edit-locked",
    editToggle: "edit-toggle",
    enterMoves: "enter-moves",
    filterDelay: "filter-delay",
    filterMinChars: "filter-min-chars",
    search: "search",
    facets: "facets",
    toolbar: "toolbar",
    columnMenu: "column-menu",
    filterBuilder: "filter-builder",
    filterCaseSensitive: "filter-case-sensitive",
    selection: "selection",
    density: "density",
    theme: "theme",
  },
  ["search", "facets", "toolbar", "columnMenu", "filterBuilder", "filterCaseSensitive", "selection", "addRow", "editLocked", "editToggle"],
);

export const OpengridTable = component(
  "opengrid-table",
  "OpengridTable",
  { label: "label", datasource: "datasource", columns: "columns", theme: "theme" },
  [],
);

export const OpengridPivot = component(
  "opengrid-pivot",
  "OpengridPivot",
  {
    label: "label",
    datasource: "datasource",
    rows: "rows",
    columns: "columns",
    values: "values",
    sort: "sort",
    collapsed: "collapsed",
    toolbar: "toolbar",
    fields: "fields",
    measures: "measures",
    filter: "filter",
    drillDown: "drill-down",
    theme: "theme",
  },
  ["toolbar", "drillDown"],
);
