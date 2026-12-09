/**
 * What the framework adapters (React, Vue, Solid, Svelte) pass to the elements,
 * named once (#677).
 *
 * An adapter prop is either an attribute of the element, rendered with the
 * element, or an option of `connect`, handed to the connection. The Svelte
 * components write their attributes out by hand, because Svelte 5 reads props
 * by name; `tests/e2e/adapter-tables.spec.js` holds them, and every adapter's
 * `index.d.ts`, to these tables.
 */

/** The options of `connect` that are values, by prop name. */
export const OPTION_VALUES = [
  "provider",
  "texts",
  "formats",
  "presentation",
  "choices",
  "view",
  "defaultView",
  "actions",
  "cellActions",
  "toolbarItems",
  "presets",
  "presetOptions",
  "validators",
  "cellTemplates",
  "detailRenderer",
];

/** The options of `connect` that are callbacks, by prop name. */
export const OPTION_CALLBACKS = [
  "onViewChange",
  "onSelectionChange",
  "onCellChange",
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
 * Per element: its tag, its attributes (prop name → attribute name) and the
 * props that are boolean attributes — present or absent, never `"false"`.
 */
export const ELEMENTS = {
  grid: {
    tag: "opengrid-grid",
    attributes: {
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
    booleans: [
      "search",
      "facets",
      "toolbar",
      "columnMenu",
      "filterBuilder",
      "filterCaseSensitive",
      "selection",
      "addRow",
      "editLocked",
      "editToggle",
    ],
  },
  table: {
    tag: "opengrid-table",
    attributes: { label: "label", datasource: "datasource", columns: "columns", theme: "theme" },
    booleans: [],
  },
  pivot: {
    tag: "opengrid-pivot",
    attributes: {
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
    booleans: ["toolbar", "drillDown"],
  },
};
