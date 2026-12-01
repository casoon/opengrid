/**
 * Types for `@casoon/opengrid/svelte`.
 *
 * The props are the element's attributes in camelCase plus the options of
 * `connect` from `@casoon/opengrid`, with the callbacks in Svelte's own
 * spelling — `onviewchange`, `onselectionchange`, `oncellchange`, `onrowadd`,
 * `onpaste`, `onbulkchange`, `onrowaction`, `oncellaction`, `ontoolbaraction`, `onsourcereplaced` — `view`
 * bindable (`bind:view`), the element itself through `bind:element`, and the
 * grid's `setCellState` and `setValues` through `bind:this`.
 * Everything else (`id`, `class`, `style`, `aria-*`) goes to the element.
 *
 * `view` is controlled through `bind:view`: a binding whose setter refuses the
 * reader's change gets its view written back. A `view={…}` without `bind:`
 * follows Svelte's rule for bindable props — the reader's change becomes the
 * component's own value, as on an `<input>` without `bind:`.
 */

import type { Component } from "svelte";
import type { HTMLAttributes } from "svelte/elements";
import type {
  BulkChangeDetail,
  CellChangeDetail,
  CellWrites,
  ConnectOptions,
  Density,
  Theme,
  Mode,
  PivotConnectOptions,
  PasteDetail,
  PivotView,
  DrillDownDetail,
  RowActionDetail,
  CellActionDetail,
  ToolbarActionDetail,
  SelectionChangeDetail,
  SourceReplacedDetail,
  View,
} from "../loader.js";

/** The callbacks of `connect`, which take Svelte's spelling here. */
type Callbacks =
  | "onViewChange"
  | "onSelectionChange"
  | "onCellChange"
  | "onRowAdd"
  | "onPaste"
  | "onBulkChange"
  | "onRowAction"
  | "onCellAction"
  | "onToolbarAction"
  | "onDrillDown"
  | "onSourceReplaced";

/** The callbacks every component has, in Svelte's spelling. */
type SvelteCallbacks = {
  /** The element, for `bind:element`. */
  element?: HTMLElement;
  onselectionchange?: (detail: SelectionChangeDetail) => void;
  oncellchange?: (detail: CellChangeDetail) => void;
  /** Answers with the new row's state, as `onRowAdd` does in `connect`. */
  onrowadd?: ConnectOptions["onRowAdd"];
  onpaste?: (detail: PasteDetail) => void;
  onbulkchange?: (detail: BulkChangeDetail) => void;
  onrowaction?: (detail: RowActionDetail) => void;
  oncellaction?: (detail: CellActionDetail) => void;
  ontoolbaraction?: (detail: ToolbarActionDetail) => void;
  /** The pivot only: a value was pressed, with `drillDown`. */
  ondrilldown?: (detail: DrillDownDetail) => void;
  onsourcereplaced?: (detail: SourceReplacedDetail) => void;
};

/** `connect`'s options, the callbacks in Svelte's spelling. */
type Options = Omit<ConnectOptions, Callbacks> &
  SvelteCallbacks & {
    /** The reader changed the view; `bind:view` has it already. */
    onviewchange?: (view: View) => void;
  };

/** What the element itself takes, minus what the component owns. */
type ElementProps = Omit<HTMLAttributes<HTMLElement>, "children" | keyof Options>;

export interface OpengridGridProps extends Options, ElementProps {
  /** The accessible name of the table. */
  label?: string;
  /** The source; becomes the query's `source`. */
  datasource?: string;
  /** Comma-separated output fields, in order. */
  columns?: string;
  /** Rows rendered and fetched at once while scrolling. Default 40. */
  windowSize?: number;
  /** Switches from scrolling to paging. */
  pageSize?: number;
  mode?: Mode;
  /** Up to three columns, outermost first: `"country,customer"`. */
  groupBy?: string;
  /** The field holding a row's parent key: the rows show as a tree. */
  tree?: string;
  /** The field the parent key refers to; `id` when absent. */
  treeKey?: string;
  /** The field that names a record: `key` in the editing events. */
  rowKey?: string;
  /** The boolean field that mutes a row: drawn in the muted ink, described with the text `rowMuted`. */
  rowMuted?: string;
  /** The page's filter, as the wire's JSON; and-ed onto every query, not in the view. */
  filter?: string;
  /** The locale text columns sort by (`de`, `sr-Latn`); by code point without it. */
  collation?: string;
  /** An empty row after the last one to type a new record into (`onrowadd`). */
  addRow?: boolean;
  /** Locks editing for the whole grid; the page unlocks it at run time. */
  editLocked?: boolean;
  /** An *Edit* switch in the toolbar that locks and unlocks editing (needs `toolbar`). */
  editToggle?: boolean;
  /** `"down"`: `Enter` that commits an editor moves the focus to the next data row (`Shift`+`Enter`: the previous one). */
  enterMoves?: "down";
  /** Milliseconds the typing in a filter-row field rests before the filter runs (default 250; 0 filters on every keystroke). */
  filterDelay?: number;
  /** Characters a text field of the filter row needs before it filters while typing (default 3). `Enter` applies at any length. */
  filterMinChars?: number;
  search?: boolean;
  facets?: boolean;
  toolbar?: boolean;
  columnMenu?: boolean;
  /** *Advanced filter* in the toolbar: the builder of the nested filter. */
  filterBuilder?: boolean;
  /** Text filters take the capitals as written; without it they ignore case (`filter-case-sensitive`). A column's `caseSensitive` leads over it. */
  filterCaseSensitive?: boolean;
  selection?: boolean;
  density?: Density;
  /** One of the built-in looks; Base when absent. */
  theme?: Theme;
}

export interface OpengridTableProps extends Options, ElementProps {
  label?: string;
  datasource?: string;
  columns?: string;
  theme?: Theme;
}

/** The pivot's options: its view is a `PivotView`. */
type PivotOptions = Omit<PivotConnectOptions, Callbacks> &
  SvelteCallbacks & {
    onviewchange?: (view: PivotView) => void;
  };

export interface OpengridPivotProps extends PivotOptions, ElementProps {
  label?: string;
  datasource?: string;
  /** Comma-separated row dimensions, outermost first. */
  rows?: string;
  /** Comma-separated column dimensions, outermost first; V1 allows two. */
  columns?: string;
  /** The measures as the contract's JSON. */
  values?: string;
  /** How each level is ordered, as the wire's JSON; part of the view. */
  sort?: string;
  /** The folded groups, as a JSON list of group paths; part of the view. */
  collapsed?: string;
  /** Shows the field toolbar. */
  toolbar?: boolean;
  /** The fields a reader may pivot by, comma-separated. */
  fields?: string;
  /** The measures a reader may add, as the contract's JSON. */
  measures?: string;
  /** The filter on the raw rows, as the wire's JSON; part of the view. */
  filter?: string;
  /** Makes every value a button that calls `ondrilldown`. */
  drillDown?: boolean;
  theme?: Theme;
}

/** What `bind:this` on `OpengridGrid` gives: the connection's cell writes. */
export const OpengridGrid: Component<OpengridGridProps, CellWrites, "view" | "element">;
export const OpengridTable: Component<OpengridTableProps, {}, "view" | "element">;
export const OpengridPivot: Component<OpengridPivotProps, {}, "view" | "element">;
