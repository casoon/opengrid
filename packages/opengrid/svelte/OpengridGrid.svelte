<!-- `<opengrid-grid>` for Svelte 5. See Opengrid.svelte. -->
<script>
  import Opengrid from "./Opengrid.svelte";

  let {
    label,
    datasource,
    columns,
    windowSize,
    pageSize,
    mode,
    groupBy,
    tree,
    treeKey,
    rowKey,
    rowMuted,
    filter,
    collation,
    addRow = false,
    editLocked = false,
    editToggle = false,
    enterMoves,
    filterDelay,
    filterMinChars,
    search = false,
    facets = false,
    toolbar = false,
    columnMenu = false,
    filterBuilder = false,
    filterCaseSensitive = false,
    selection = false,
    density,
    theme,
    view = $bindable(),
    element = $bindable(),
    ...rest
  } = $props();

  /** A boolean attribute is present or absent; `false` is absent. */
  const flag = (on) => (on ? "" : undefined);
  const text = (value) => (value == null ? undefined : String(value));

  let inner;

  export function setCellState(key, column, state, message) {
    inner.setCellState(key, column, state, message);
  }

  export function setValues(values) {
    inner.setValues(values);
  }
</script>

<Opengrid
  bind:this={inner}
  tag="opengrid-grid"
  attributes={{
    label,
    datasource,
    columns,
    "window-size": text(windowSize),
    "page-size": text(pageSize),
    mode,
    "group-by": groupBy,
    tree,
    "tree-key": treeKey,
    "row-key": rowKey,
    "row-muted": rowMuted,
    filter,
    collation,
    "add-row": flag(addRow),
    "edit-locked": flag(editLocked),
    "edit-toggle": flag(editToggle),
    "enter-moves": enterMoves,
    "filter-delay": text(filterDelay),
    "filter-min-chars": text(filterMinChars),
    search: flag(search),
    facets: flag(facets),
    toolbar: flag(toolbar),
    "column-menu": flag(columnMenu),
    "filter-builder": flag(filterBuilder),
    "filter-case-sensitive": flag(filterCaseSensitive),
    selection: flag(selection),
    density,
    theme,
  }}
  bind:view
  bind:element
  {...rest}
/>
