//! The `<opengrid-grid>` model: query building, result parsing, the virtualized
//! window/pool arithmetic, the keyboard navigation and the `<table role="grid">`
//! as pure patch data.
//!
//! Grid mode is the interactive sibling of table mode
//! (plan/spezifikation/09-accessibility.md §Zwei Rendering-Modi): a native
//! `<table role="grid">` whose cells are focusable and whose header cells toggle
//! the sort. Everything in this module is portable data — the query JSON is
//! built from the host attributes, the engine's result JSON is parsed into the
//! [`GridState`] of point 15, a key is mapped onto the next focused cell, the
//! virtual window is derived from a scroll offset, and the markup is computed as
//! [`Patch`]es. The same functions run on the host in unit tests and in the
//! browser through the renderer (plan/spezifikation/11-crates.md §Portabilität).
//!
//! # Display schema (Phase B)
//!
//! The provider result JSON carries only column names, not types: the typed
//! schema wire form is point 23. The grid therefore builds a **display schema**
//! whose fields are all [`DataType::Utf8`] from the result's column names, purely
//! for view bookkeeping (column order, count, header text). This is deliberate
//! and temporary — point 23 replaces it with the real types, at which point the
//! values can be formatted per type. Until then every value travels as its
//! display text (the wire notation of E13, decimals already strings).
//!
//! # Virtualization (point 17)
//!
//! At 100 000 logical rows the grid keeps a **fixed pool** of DOM rows and
//! recycles them while scrolling; no new nodes appear per scroll step
//! (plan/spezifikation/08-rendering.md §Change Detection, 13-risiken.md R2).
//!
//! * The **row pool** is [`DEFAULT_POOL_SIZE`] rows by default (the host
//!   `window-size` overrides it), each row a `<tr>` with one `<td>` per column.
//!   The pool is built once; scrolling only patches text, `data-row`,
//!   `aria-rowindex` and the row's `translateY`.
//! * **Row height** is the CSS custom property `--og-row-height` (default
//!   [`DEFAULT_ROW_HEIGHT`]px). The element resolves it once per host and passes
//!   the pixel value into the portable window math, so a logical row always
//!   occupies exactly that many pixels and the math stays stable.
//! * **Window math.** A logical row `r` sits at `r * row_height` inside the
//!   `<tbody>`, which acts as the sizer (`height = total_count * row_height`)
//!   and is `position: relative`; the rows are `position: absolute` and moved by
//!   `transform: translateY(...)`. The first visible row is therefore
//!   `scrollTop / row_height` ([`visible_start`]) and the fetched window starts
//!   [`OVERSCAN`] rows above it ([`window_offset`]), clamped so the last window
//!   ends at the last row. The `<thead>` is `position: sticky`.
//! * **Very long results** (issue #284). The sizer is never taller than
//!   [`MAX_SIZER_PX`], because a browser caps the height of an element. Above
//!   that the rows sit at `row * row_height - shift` and the first visible row
//!   comes from `scrollTop + shift`; [`ScrollScale`] decides the shift. Below
//!   it the shift is 0 and nothing above applies differently.
//! * **Range fetching.** The provider is asked for exactly the window
//!   (`limit` = pool, `offset` = window start), never the whole result.
//! * **Focus pinning.** [`assign_pool`] keeps the slot that already holds the
//!   focused logical row, so scrolling never rewrites (and thus never blurs) the
//!   focused cell; the other slots are filled with the new window rows. A pinned
//!   row outside the window is left untouched and stays rendered (its content may
//!   be stale, which is invisible while it is scrolled out of view).
//!
//! # Counting rules (09)
//!
//! `aria-rowcount` is `total_count + 1` because the header row counts;
//! `aria-colcount` is the number of columns. Every row carries `aria-rowindex`,
//! 1-based including the header: the header row is 1, the first data row is 2,
//! so logical row `r` is `r + 2`.
//!
//! With column bands (issue #319) the header has **two** rows — the bands
//! above, the columns below — and everything counts one more: the first data
//! row is 3 ([`GridNodes::header_rows`]). A header cell then says its
//! `aria-colindex`, since the cells of the two rows are not the columns in
//! DOM order.
//!
//! # Focus
//!
//! Exactly one cell carries `tabindex="0"`, every other cell `tabindex="-1"`
//! (roving tabindex). The active cell is an [`ActiveCell`] — a header cell or a
//! logical data cell. The element tracks it and mirrors a data cell into
//! [`GridState::set_focus`], so the state machine stays the owner of the logical
//! data focus; a header cell is element-level because the logical data model has
//! no header row. The DOM glue focuses the matching node and scrolls it into
//! view.
//!
//! # Status area (point 41)
//!
//! One line between the filter row and the viewport shows what the grid is
//! doing — loading, the result count, "no matches" or the reason a query
//! failed. It is a single `role="status"`/`aria-live="polite"` region, so every
//! state is announced without stealing the focus and never announced twice
//! (plan/spezifikation/09-accessibility.md §Statusmeldungen). The text comes
//! from the portable [`status_text`]; the [`GridStatus`] behind it is state, not
//! a renderer flag.
//!
//! # Theming (point 20)
//!
//! The shadow stylesheet is the grid's whole appearance, and a page reshapes it
//! from outside in two ways (plan/spezifikation/08-rendering.md §CSS-Architektur,
//! E8): the custom properties declared on `:host` — [`ROW_HEIGHT_PROPERTY`],
//! [`HEADER_HEIGHT_PROPERTY`], [`FILTER_HEIGHT_PROPERTY`],
//! [`STATUS_HEIGHT_PROPERTY`], [`BORDER_COLOR_PROPERTY`],
//! [`FOCUS_WIDTH_PROPERTY`] — and the exported parts `layout`, `filter`,
//! `filter-operator`, `filter-value`, `filter-clear`, `status`, `viewport`,
//! `header`, `sort-direction`, `sort-index`, `row` and `cell`. Neither requires
//! rebuilding the DOM structure.
//!
//! Three rules the theme cannot turn off, because they are accessibility, not
//! decoration:
//!
//! * **The focus ring** is an `outline` drawn *inside* the cell
//!   (`outline-offset: -width`). Drawn outside, the scroll container clips it
//!   exactly where a focused cell usually is — at the edge of the viewport.
//! * **`forced-colors`** needs no special case for text and background (they are
//!   `Canvas`/`CanvasText` and `Highlight`); only the rule colour is switched to
//!   a system colour, because a fixed grey would be forced to the same value as
//!   the background.
//! * **`prefers-reduced-motion`** neutralises animation and transition in the
//!   whole shadow tree with `!important`. That is deliberate: between shadow
//!   trees an important declaration from the **inner** tree beats the outer
//!   page, so the guarantee survives a theme that animates `::part(row)`.
//!
//! # Truncated values (point 47)
//!
//! A cell is one line with an ellipsis, because the virtualization needs a fixed
//! row height. The full value is nevertheless in the DOM — only CSS shortens it,
//! so a screen reader reads it whole — but a sighted user would lose it,
//! especially at 200%/400% zoom (WCAG 1.4.4, 1.4.10).
//!
//! The **focused cell therefore unfolds**: it wraps (`white-space: normal`, plus
//! `overflow-wrap: anywhere` for values without spaces) and, since a table
//! cell's `height` is a *minimum*, grows until the whole value fits. Its row is
//! absolutely positioned, so it grows **over** the rows below instead of moving
//! them: the sizer (`total_count * row_height`) and with it the whole window
//! arithmetic are untouched. The rows are opaque and the focused one is raised
//! by `z-index: 1` — above the other pool rows, below the sticky header
//! (`z-index: 2`), which must stay readable. Every cell is reachable through the
//! roving tabindex, so every value is.
//!
//! Two consequences worth knowing, both measured rather than assumed:
//!
//! * **At the end of the data the scroll area grows.** An absolutely positioned
//!   row still contributes to the scrollable overflow of the viewport, so a cell
//!   unfolding past the *last* row extends the scroll range by that overshoot
//!   (elsewhere it grows over rows that are inside the sizer anyway, and nothing
//!   changes). That is what keeps the end of an over-tall value reachable; it
//!   goes away when the cell folds back, and the sizer never moves, so the
//!   window arithmetic never sees it.
//! * **A cell taller than the viewport is read from the top.** `scrollIntoView`
//!   with `nearest` aligns its first line, and the cells' `scroll-margin-top`
//!   (the header height) keeps that line out from under the sticky header —
//!   which also improves plain vertical navigation, where a focused cell used to
//!   be able to land behind the header.
//!
//! Header cells deliberately do **not** unfold: the header row is in flow, so
//! growing it would shift the whole grid under it.

#[cfg(test)]
use opengrid_datasource::QueryResult;
#[cfg(test)]
use opengrid_grid::{CellRef, GridState, GridStatus, RowKind, Window};
#[cfg(test)]
use opengrid_types::{DataType, Field, FieldName, Schema};
use opengrid_web_core::element::LABEL_ATTRIBUTE;
#[cfg(test)]
use opengrid_web_core::element::mirror_label;
#[cfg(test)]
use opengrid_web_core::patch::{NodeAllocator, NodeId, Patch, PatchBuffer};

#[cfg(test)]
use crate::formats::CellFormat;
#[cfg(test)]
use crate::shared::FILTER_OPERATORS;
#[cfg(test)]
use crate::shared::marker;
#[cfg(test)]
use crate::shared::{ASCENDING_GLYPH, DESCENDING_GLYPH, element};
#[cfg(test)]
use crate::texts::GridTexts;

/// The custom element name (E1).
pub const GRID_TAG: &str = "opengrid-grid";

/// The host attribute naming the source in the query's `source` field.
pub const DATASOURCE_ATTRIBUTE: &str = "datasource";

/// The host attribute listing the selected fields, comma-separated.
pub const COLUMNS_ATTRIBUTE: &str = "columns";

/// The host attribute choosing where the query runs (plan point 28).
///
/// `local`, `remote`, `hybrid` or `auto`. The element does not interpret it —
/// it hands it to the provider, which is the only thing that knows whether
/// there is more than one place to run a query. Absent means the provider's own
/// default.
pub const MODE_ATTRIBUTE: &str = "mode";

/// The host attribute that switches the grid from scrolling to **paging**
/// (plan point 38).
///
/// With it the grid shows exactly one page and offers controls; without it it
/// virtualizes as before. The two are exclusive: a window inside a window would
/// mean two truths about `aria-rowcount` and two places that compute `offset`.
pub const PAGE_SIZE_ATTRIBUTE: &str = "page-size";

/// The host attribute for the recycled row pool (the query's `limit`).
///
/// Point 16 paged with this attribute; point 17 reinterprets it as the
/// **window/pool size** — how many rows are rendered and fetched at once while
/// scrolling. Review renamed the attribute from its old paging name to
/// `window-size` to match that meaning.
pub const WINDOW_SIZE_ATTRIBUTE: &str = "window-size";

/// The pool size used when the `window-size` attribute is absent or invalid.
pub const DEFAULT_POOL_SIZE: u64 = 40;

/// The default pixel height of one logical row (the virtualization contract).
///
/// The host can override it with the CSS custom property
/// [`ROW_HEIGHT_PROPERTY`]; the element resolves the computed value once per
/// host and feeds it into the portable window math.
pub const DEFAULT_ROW_HEIGHT: u64 = 42;

/// The CSS custom property a host can set to override the row height.
///
/// A shadow-root stylesheet seeds it with [`DEFAULT_ROW_HEIGHT`]; a document
/// rule on the host (or an inline style) overrides it and the value inherits
/// into the shadow tree.
pub const ROW_HEIGHT_PROPERTY: &str = "--og-row-height";

/// The least width of the table, which its columns need together (written with
/// the column widths, `apply_widths`).
///
/// A body row is absolutely positioned and `display: table`, and is as wide as
/// the table: `100%` of its containing block. That is the `<tbody>` where the
/// browser honours `position: relative` on it (Chromium) and the viewport where
/// it does not (WebKit) — and the viewport is narrower than a table that
/// scrolls sideways, which left the rows narrower than their header and a
/// pinned cell with no room to stand in (#379). The row's width is therefore
/// the larger of the two: what the table is.
pub const TABLE_LEAST_PROPERTY: &str = "--og-table-least";

/// Rows kept above the first visible row so scrolling stays smooth.
pub const OVERSCAN: u64 = 6;

/// Fallback viewport height in rows for `PageUp`/`PageDown` when the browser
/// cannot report a laid-out height.
pub const DEFAULT_VIEWPORT_ROWS: u64 = 12;

/// The fixed pixel height of the filter row (`part="filter"`).
///
/// The row is a single horizontal line of controls, so its height is constant
/// regardless of the column count; the viewport below it takes the rest of the
/// host. A host can override it with [`FILTER_HEIGHT_PROPERTY`], but the default
/// keeps the virtualization math and the fixtures deterministic.
pub const FILTER_HEIGHT: u64 = 40;

/// The CSS custom property overriding [`FILTER_HEIGHT`].
pub const FILTER_HEIGHT_PROPERTY: &str = "--og-filter-height";

/// The pixel height of the status line (`part="status"`, point 41).
///
/// A **minimum**, not a fixed height: one line of status text is exactly this
/// tall, which keeps the viewport below it — and with it the `PageUp`/`PageDown`
/// step — deterministic, while a long error message is allowed to wrap instead
/// of being cut off. The window math reads the viewport's live height, so a
/// grown status line simply leaves fewer rows visible.
pub const STATUS_HEIGHT: u64 = 24;

/// The CSS custom property overriding [`STATUS_HEIGHT`].
pub const STATUS_HEIGHT_PROPERTY: &str = "--og-status-height";

/// The CSS custom property for the header row's height (point 20).
///
/// Defaults to [`ROW_HEIGHT_PROPERTY`] so a grid looks even out of the box. The
/// header is sticky inside the viewport and sits outside the `<tbody>` sizer, so
/// its height is independent of the virtualization math — unlike the row height,
/// which the element has to resolve in Rust.
pub const HEADER_HEIGHT_PROPERTY: &str = "--og-header-height";

/// The CSS custom property for the width of the focus ring (point 20).
pub const FOCUS_WIDTH_PROPERTY: &str = "--og-focus-width";

// ---------------------------------------------------------------------------
// The appearance tokens (point 57)
// ---------------------------------------------------------------------------
//
// Eleven properties a page sets, five the stylesheet computes from them. The
// split is the whole idea: a page picks an accent and the grid works out what a
// soft accent, a hover tint and a selected row look like against *its* surface,
// instead of asking for eleven more colours it would have to keep consistent.
//
// **The defaults are the system colours.** Two reasons, and both are
// accessibility rather than taste: a grid with no page CSS stays legible and in
// the right light/dark, and `forced-colors` keeps winning. `color-mix` with a
// system colour is valid CSS but resolves unpredictably once a forced palette is
// active, so the whole computed set is reset to system colours there — that is
// the one rule this layer has, and it is one line per token.
//
// Two tokens the prototype shows are deliberately **not** here, both for the
// same reason: a property the element declares and then ignores is a promise it
// does not keep, and the test below enforces exactly that.
//
// * `--og-canvas` is the page's own background. The grid is the card that sits
//   on it and uses [`SURFACE_PROPERTY`].
// * `--og-font-mono` has nothing to apply to until a column can ask for it
//   (point 60, `mono: true`). It arrives with the thing that uses it.
//
// Three more of the prototype's tokens wait for their feature for the same
// reason: `--og-on-accent` and `--og-accent-soft` until something is drawn *on*
// the accent (points 61 and 65), `--og-faint` until a cell has a placeholder to
// draw faintly (point 60).

/// The font family of everything the grid draws. Defaults to `inherit`.
pub const FONT_PROPERTY: &str = "--og-font";

/// The face of a column a page marked `mono` (point 60) — values that line up
/// character by character, such as ids and codes.
pub const FONT_MONO_PROPERTY: &str = "--og-font-mono";

/// The font size of everything the grid draws. Density drives it (point 58).
pub const FONT_SIZE_PROPERTY: &str = "--og-font-size";

/// The grid's own surface: rows, the body of the card.
pub const SURFACE_PROPERTY: &str = "--og-surface";

/// The surface one step away from the data: header, filter row, status line.
pub const SURFACE_2_PROPERTY: &str = "--og-surface-2";

/// The colour of the text.
pub const INK_PROPERTY: &str = "--og-ink";

/// The colour of text that is there but not the point.
pub const INK_MUTED_PROPERTY: &str = "--og-ink-muted";

/// Text drawn **on** the accent — the tick of a checked selection box
/// (point 61).
pub const ON_ACCENT_PROPERTY: &str = "--og-on-accent";

/// The rules between rows and cells.
pub const LINE_PROPERTY: &str = "--og-line";

/// The rules that separate regions — the filter row from the data, the status
/// line from the viewport.
pub const LINE_STRONG_PROPERTY: &str = "--og-line-strong";

/// The one colour a page picks. Everything accented is computed from it.
pub const ACCENT_PROPERTY: &str = "--og-accent";

/// The corner radius of the grid's boxes.
pub const RADIUS_PROPERTY: &str = "--og-radius";

/// The horizontal padding inside a cell. Density drives it (point 58).
pub const PAD_PROPERTY: &str = "--og-pad";

// ---------------------------------------------------------------------------
// Density (point 58)
// ---------------------------------------------------------------------------

/// The attribute that picks a density.
pub const DENSITY_ATTRIBUTE: &str = "density";

/// The columns a grid groups by, outermost first (point 62).
///
/// At most three. Setting it turns the `grid` into a `treegrid` for as long as it
/// is set (F2, 2026-09-23): an expandable hierarchy is what `treegrid` exists
/// for, and a `grid` with buttons in it would describe the structure worse.
pub const GROUP_BY_ATTRIBUTE: &str = "group-by";

/// The parent field of a tree (plan point 123, E38): `tree="parent_id"` shows
/// the rows as a tree, a level at a time.
pub const TREE_ATTRIBUTE: &str = "tree";

/// The key a tree's parent field refers to; `id` when absent.
pub const TREE_KEY_ATTRIBUTE: &str = "tree-key";

/// The field that names a record (issue #153): `opengrid-cell-change` carries
/// its value as `key`, and `set_cell_state` and `set_values` name rows by it.
pub const ROW_KEY_ATTRIBUTE: &str = "row-key";

/// The boolean field that mutes a row (issue #534): a row whose value is `true`
/// is drawn in the muted ink, says so with the text `rowMuted`, and carries the
/// part `row-muted`. Presentation only: the row stays selectable and editable.
pub const ROW_MUTED_ATTRIBUTE: &str = "row-muted";

/// The boolean attribute that puts a toolbar above the grid (point 65): the
/// active filters as chips, a switch for the filter row, the column list and
/// the density.
///
/// Opt-in, and not `filter-row`: the filter row has always been there, and a
/// boolean attribute is *off* by default in HTML — an attribute named for the
/// row would have taken it away from every grid that does not say it. Whether
/// the row shows is part of the view instead (`filterRow`), on by default.
pub const TOOLBAR_ATTRIBUTE: &str = "toolbar";

/// The slot at the end of the toolbar's row (issue #531): the page's own
/// controls, outside `role="grid"`. Shown with `toolbar`, like the toolbar.
pub const TOOLBAR_SLOT: &str = "toolbar-end";

/// Below this width (CSS px) of the grid, the toolbar's buttons stop wrapping
/// and scroll sideways in one row (issue #77) — and the narrow pins hold
/// (issue #525): one breakpoint for what a narrow grid is.
pub const NARROW_TOOLBAR: u32 = 560;

/// The boolean attribute that puts a search field above the grid (point 67):
/// free text, or a filter written out (`country = DE and amount ≥ 10`).
pub const SEARCH_ATTRIBUTE: &str = "search";
/// The parts of the paste preview, which the element builds when a block is
/// pasted (issue #184) and not with the skeleton: the freeze lists them here.
pub const PASTE_PARTS: [&str; 5] = [
    "paste-preview",
    "paste-summary",
    "paste-apply",
    "paste-discard",
    "paste-titles",
];
/// The sentence under an editor a validator spoke about (issue #188), built by
/// the element while a cell is edited.
pub const VALIDATION_PART: &str = "validation";
/// The parts of a list column (issue #185): the chips in a cell and in its
/// editor, a chip's remove button, and the combobox's list of choices.
pub const LIST_PARTS: [&str; 4] = ["list", "list-item", "list-item-remove", "listbox"];
/// The parts of the bulk panel (issue #187), built by the element when it opens.
pub const BULK_PARTS: [&str; 3] = ["bulk", "bulk-apply", "bulk-cancel"];
/// The empty row at the end that a new record is typed into (issue #183).
pub const ADD_ROW_ATTRIBUTE: &str = "add-row";
/// The grid-wide lock on editing (issue #494): present means no edit gets in.
pub const EDIT_LOCKED_ATTRIBUTE: &str = "edit-locked";
/// `edit-toggle`: the toolbar offers a switch that sets and removes
/// `edit-locked` (issue #527). It needs `toolbar`.
pub const EDIT_TOGGLE_ATTRIBUTE: &str = "edit-toggle";
/// `enter-moves="down"`: an `Enter` that commits an editor moves the focus to
/// the same column of the next data row, `Shift`+`Enter` of the previous one
/// (issue #536). A page setting, read when the key is pressed — not the view's.
pub const ENTER_MOVES_ATTRIBUTE: &str = "enter-moves";
/// `filter-delay`: how long typing in a filter-row field rests before the
/// filter runs, in ms (issue #571). A page setting, read when the typing stops.
pub const FILTER_DELAY_ATTRIBUTE: &str = "filter-delay";
/// `filter-min-chars`: how many characters a text field of the filter row needs
/// before it filters while typing (issue #571).
pub const FILTER_MIN_CHARS_ATTRIBUTE: &str = "filter-min-chars";
/// `filter-case-sensitive`: text filters take the capitals as they are written
/// (issue #625). Without it they ignore case. A column's `caseSensitive`
/// leads over it.
pub const FILTER_CASE_SENSITIVE_ATTRIBUTE: &str = "filter-case-sensitive";

/// The boolean attribute that shows the facet sidebar (point 66).
///
/// The facets themselves are what a page configured with `set_columns`
/// (`facet: "list" | "pills" | "range" | "period"`) — there is no facet per
/// column by default, for the reason there is no aggregate by default: a range
/// over the ids would be a control nobody asked for.
pub const FACETS_ATTRIBUTE: &str = "facets";

/// The boolean attribute that gives every column header a menu (point 64).
///
/// Opt-in like the selection column: a grid that is read rather than worked
/// with has no use for a menu in every header.
pub const COLUMN_MENU_ATTRIBUTE: &str = "column-menu";

/// The boolean attribute that puts *Advanced filter* into the toolbar: the
/// button that opens the builder of the nested filter (issue #324).
///
/// Opt-in, like the column menu. Without it the nested filter is still there
/// — the search expression writes it, the view carries it — and its chip
/// still opens the builder: what a reader can see, a reader can edit.
pub const FILTER_BUILDER_ATTRIBUTE: &str = "filter-builder";

/// The boolean attribute that shows the selection column (point 61).
///
/// **Opt-in, like every other piece of chrome in this phase** (`filter-row`,
/// `facets`, `column-menu`). Selecting rows has worked from the keyboard since
/// point 35 whether or not this is set; what the attribute adds is the column
/// that *shows* it and the pointer path to it. A grid that is read rather than
/// worked with should not pay for a column in its `aria-colcount`, and a reader
/// should not be told there is a control where there is nothing to do.
pub const SELECTION_ATTRIBUTE: &str = "selection";

/// The three steps, as `(attribute value, row height px, padding px, font size)`.
///
/// `normal` is the default and is declared on `:host` itself, so a grid without
/// the attribute is a normal one — there is no fourth, nameless density.
///
/// **The row height is pixels and the font size is `rem`**, and that is not an
/// oversight. The row height is the virtualization contract: the element reads
/// the *specified* value of the custom property and parses `<number>px` from it,
/// because an unregistered custom property is not resolved for
/// `getComputedStyle`. The font size has no such reader, so it can be relative —
/// and it should be, or a reader who raised their browser's font size would be
/// overruled by ours (1.4.4). The consequence a page has to know: raising the
/// font size means raising [`ROW_HEIGHT_PROPERTY`] with it.
/// The least row height under a coarse pointer — a finger (issue #524): the
/// 44 px target of WCAG 2.5.5 and both platforms' guidelines. `normal` and
/// `compact` rise to it; `comfortable` is taller already.
pub const COARSE_ROW_HEIGHT: u64 = 44;

pub const DENSITIES: &[(&str, u64, u64, &str)] = &[
    ("compact", 34, 10, "0.8125rem"),
    ("normal", DEFAULT_ROW_HEIGHT, 12, "0.875rem"),
    ("comfortable", 50, 16, "0.875rem"),
];

/// Computed: the accent as a background behind accented text — a pressed
/// toolbar switch, a filter chip (point 65).
pub const ACCENT_SOFT_PROPERTY: &str = "--og-accent-soft";

/// Computed: the accent as readable text on the surface.
pub const ACCENT_INK_PROPERTY: &str = "--og-accent-ink";

/// Computed: the background of a selected row.
///
/// Never the only sign of selection — the row also carries an inset accent bar,
/// because colour alone is 1.4.1.
pub const SELECTED_PROPERTY: &str = "--og-selected";

/// Computed: the background of a column the page means to be edited
/// (`editable` in `set_columns`, issue #523). Translucent, so a selected or
/// hovered row still shows through it; `transparent` turns the tint off.
pub const EDITABLE_PROPERTY: &str = "--og-editable";

/// Computed: the background of a hovered row.
pub const HOVER_PROPERTY: &str = "--og-hover";

/// Every token the page sets, in the order the documentation lists them.
#[cfg(test)]
pub const SET_TOKENS: &[&str] = &[
    FONT_PROPERTY,
    FONT_MONO_PROPERTY,
    FONT_SIZE_PROPERTY,
    SURFACE_PROPERTY,
    SURFACE_2_PROPERTY,
    INK_PROPERTY,
    INK_MUTED_PROPERTY,
    LINE_PROPERTY,
    LINE_STRONG_PROPERTY,
    ACCENT_PROPERTY,
    ON_ACCENT_PROPERTY,
    RADIUS_PROPERTY,
    PAD_PROPERTY,
    FOCUS_WIDTH_PROPERTY,
    ROW_HEIGHT_PROPERTY,
    HEADER_HEIGHT_PROPERTY,
    FILTER_HEIGHT_PROPERTY,
    STATUS_HEIGHT_PROPERTY,
];

/// Every token the stylesheet computes from [`SET_TOKENS`].
///
/// A page may override one, but it does not have to — and under a forced palette
/// every one of them is reset to a system colour.
#[cfg(test)]
pub const COMPUTED_TOKENS: &[&str] = &[
    ACCENT_SOFT_PROPERTY,
    ACCENT_INK_PROPERTY,
    SELECTED_PROPERTY,
    HOVER_PROPERTY,
    EDITABLE_PROPERTY,
];

/// The default focus ring width. Drawn **inside** the cell
/// (`outline-offset: -width`), so the scroll container cannot clip it at the
/// edges of the viewport — which is where a focused cell usually is.
pub const DEFAULT_FOCUS_WIDTH: &str = "2px";

/// The minimum size of a pointer target in the filter row (WCAG 2.2 §2.5.8).
///
/// The browser's default `<input>`/`<select>` is a little under this at the
/// inherited font size, so the grid raises it; the 40px filter row has the room.
pub const MIN_TARGET_SIZE: u64 = 24;

/// The narrowest a column is drawn while the filter row is shown (issue #62):
/// its group holds an operator and a value, and below this the operator is a
/// bare arrow and the value a sliver. A grid narrower than its columns
/// scrolls sideways instead — for a data table, two-way scrolling is what
/// reflow allows (WCAG 1.4.10).
pub const FILTER_MIN_WIDTH: u32 = 128;

/// The host attributes the element reacts to.
/// The host attribute carrying the page's filter (issue #330): the wire's own
/// filter JSON, and-ed onto every query the grid sends. Not the reader's — it
/// is not in the filter row, the chips or the view.
pub const FILTER_ATTRIBUTE: &str = "filter";

/// The host attribute naming the locale text columns sort by (rule S4a, issue
/// #391): `collation="de"`. Every sort key of the grid on a text column then
/// carries it; without the attribute the order is by code point, as before.
pub const COLLATION_ATTRIBUTE: &str = "collation";

pub const OBSERVED: &[&str] = &[
    LABEL_ATTRIBUTE,
    DATASOURCE_ATTRIBUTE,
    COLUMNS_ATTRIBUTE,
    FILTER_ATTRIBUTE,
    COLLATION_ATTRIBUTE,
    WINDOW_SIZE_ATTRIBUTE,
    MODE_ATTRIBUTE,
    PAGE_SIZE_ATTRIBUTE,
    DENSITY_ATTRIBUTE,
    SELECTION_ATTRIBUTE,
    GROUP_BY_ATTRIBUTE,
    TREE_ATTRIBUTE,
    TREE_KEY_ATTRIBUTE,
    ROW_KEY_ATTRIBUTE,
    ROW_MUTED_ATTRIBUTE,
    COLUMN_MENU_ATTRIBUTE,
    FILTER_BUILDER_ATTRIBUTE,
    TOOLBAR_ATTRIBUTE,
    FACETS_ATTRIBUTE,
    SEARCH_ATTRIBUTE,
    ADD_ROW_ATTRIBUTE,
    EDIT_LOCKED_ATTRIBUTE,
    EDIT_TOGGLE_ATTRIBUTE,
    // Read when `Enter` commits; no arm of `on_attribute_changed` needs it.
    ENTER_MOVES_ATTRIBUTE,
    // Read when the typing in a filter field rests.
    FILTER_DELAY_ATTRIBUTE,
    FILTER_MIN_CHARS_ATTRIBUTE,
    // Read when a filter is made: which of the two forms of a text operator is
    // the first, and what the search and its expression use.
    FILTER_CASE_SENSITIVE_ATTRIBUTE,
    // CSS alone: the look is `:host([theme=…])` rules (issue #32).
    crate::theme::THEME_ATTRIBUTE,
];

mod meta;
mod nodes;
#[cfg(test)]
pub use meta::initial_schema;
#[cfg(test)]
pub use meta::operators_for;
pub use meta::{
    density_of, header_min_width, input_step, input_type, known_schema, operator_glyph,
    operators_of, parse_columns, parse_result, parse_result_bytes, parse_row_height,
    parse_window_size, status_line, status_line_counting, status_state, status_text, takes_value,
    typed_character,
};
pub use nodes::{
    Action, BandNodes, ColumnsNodes, FilterColumnNodes, FilterNodes, GridHeaderNodes, GridNodes,
    GridRowNodes, GridSkeleton, PagerNodes,
};

mod navigation;
#[cfg(test)]
pub use navigation::move_active;
pub use navigation::{ActiveCell, GridKey, Paging, move_banded, parse_page_size, requested_window};

pub use opengrid_grid::filter_row::{FilterEntry, FilterOp, filter_expr, literal};

pub use opengrid_grid::view_query::{query_json, tree_query_json, view_query_json};

mod virtualization;
#[cfg(test)]
pub use virtualization::{MAX_SIZER_PX, visible_start};
pub use virtualization::{
    Panels, Placement, ScrollScale, assign_pool, clamp_window_offset, is_capped, panel_px_before,
    panels_before, row_at, row_top, sizer_height, squeezed_px, window_offset,
    window_offset_for_row, window_rows,
};

mod css;
pub use css::grid_css;

mod build;
pub use build::build_grid;
pub(crate) use build::{build_suggestion_list, combobox_attributes};

mod patch;
mod patch_rows;
pub(crate) use patch::label_by;
#[cfg(test)]
pub use patch::{CheckState, check_glyph, select_all_state};
#[cfg(test)]
use patch::{
    aria_sort, direction_glyph, patch_pager, patch_row_muted, selection_attributes, sort_position,
    tabindex_for,
};
pub use patch::{patch_grid, selection_ranges};
use patch::{set_lang, set_style};
pub use patch_rows::group_value_text;
#[cfg(test)]
use patch_rows::{
    RowPlace, aggregate_text, patch_actions, patch_added_row, patch_group_row, patch_tree_row,
    row_style, subtree_cell,
};

/// The id of the hidden node that says "context", which the first cell of a
/// tree row shown only for the match below it is described by.
pub const TREE_CONTEXT_ID: &str = "og-tree-context";

/// The id of the hidden node that says a row is muted (issue #534): the text
/// `rowMuted`, which a muted row is described by.
pub const ROW_MUTED_ID: &str = "og-row-muted";

/// The id prefix of the hidden nodes that say a header's place among several
/// sort keys; the 1-based position follows.
pub const SORT_KEY_ID_PREFIX: &str = "og-sort-key-";

/// The id prefix of a band's header cell (issue #319); the index of its first
/// column follows. With [`COLUMN_ID_PREFIX`] it is what a data cell under a
/// band names in `headers`.
pub const BAND_ID_PREFIX: &str = "og-band-";

/// The id prefix of the header cell of a column under a band; the column's
/// index follows.
pub const COLUMN_ID_PREFIX: &str = "og-col-";

/// On a band's header cell: the indexes of the columns it spans, separated by
/// spaces, so the cell is found by any of them (`[data-band~="2"]`).
pub const BAND_ATTRIBUTE: &str = "data-band";

/// On the `<table>` of a grid with column bands: its header has two rows.
pub const BANDS_ATTRIBUTE: &str = "data-bands";

/// The id prefix of the hidden nodes that hold a cell's validation sentence.
pub const FINDING_ID_PREFIX: &str = "og-finding-";

/// Hides a pool slot that holds no logical row in the current window.
const ROW_HIDDEN_STYLE: &str = "display: none;";

#[cfg(test)]
mod tests;
