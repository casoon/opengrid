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
pub const PASTE_PARTS: [&str; 4] = [
    "paste-preview",
    "paste-summary",
    "paste-apply",
    "paste-discard",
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
mod tests {
    #[test]
    fn a_selection_is_named_as_runs_of_adjacent_rows() {
        use super::selection_ranges;
        assert_eq!(selection_ranges(&[]), []);
        assert_eq!(selection_ranges(&[7]), [(7, 7)]);
        assert_eq!(
            selection_ranges(&[0, 1, 2, 4, 6, 7]),
            [(0, 2), (4, 4), (6, 7)]
        );
        let all: Vec<u64> = (0..100_000).collect();
        assert_eq!(selection_ranges(&all), [(0, 99_999)]);
    }

    use super::*;

    /// A tree's node with children shows its own value and its subtree's
    /// summary, and says both; a leaf shows its own (T7, #165).
    #[test]
    fn a_node_with_children_shows_its_subtree_summary() {
        use crate::presentation::Summary;
        use crate::tree::{Level, Tree};
        use opengrid_query::AggregateFn;
        let fields = vec![
            opengrid_types::Field::new(
                opengrid_types::FieldName::new("name").unwrap(),
                opengrid_types::DataType::Utf8,
            ),
            opengrid_types::Field::new(
                opengrid_types::FieldName::new("revenue").unwrap(),
                opengrid_types::DataType::Int64,
            ),
        ];
        let mut tree = Tree::new("id", "parent_id");
        tree.set_aggregates(vec![("revenue".to_owned(), Summary::Fn(AggregateFn::Sum))]);
        tree.set_level(
            None,
            Level {
                rows: vec![vec![opengrid_types::Value::Utf8("Sales".to_owned())]; 3],
                keys: vec![1.into(), 7.into(), 9.into()],
                children: vec![2, 1, 0],
                matched: vec![true; 3],
                aggregates: vec![
                    vec![opengrid_types::Value::Int64(1450)],
                    vec![opengrid_types::Value::Null],
                    vec![opengrid_types::Value::Int64(7)],
                ],
            },
            10,
            1,
        );
        let texts = GridTexts::default();
        let plain = crate::formats::Plain;
        assert_eq!(
            subtree_cell(&tree, 0, 1, &fields, "120", &texts, &plain),
            Some((
                "120 \u{00B7} \u{03A3} 1450".to_owned(),
                "120 \u{00B7} \u{03A3} 1450, Sum of the subtree".to_owned()
            ))
        );
        // NULL over the subtree (S11): the own value, and the word for none.
        assert_eq!(
            subtree_cell(&tree, 1, 1, &fields, "10", &texts, &plain),
            Some((
                "10".to_owned(),
                "10 \u{00B7} \u{03A3} (no value), Sum of the subtree".to_owned()
            ))
        );
        // No value of its own: only the summary is said.
        assert_eq!(
            subtree_cell(&tree, 0, 1, &fields, "", &texts, &plain),
            Some((
                "\u{03A3} 1450".to_owned(),
                "\u{03A3} 1450, Sum of the subtree".to_owned()
            ))
        );
        assert_eq!(
            subtree_cell(&tree, 2, 1, &fields, "7", &texts, &plain),
            None,
            "a leaf"
        );
        assert_eq!(
            subtree_cell(&tree, 0, 0, &fields, "Sales", &texts, &plain),
            None,
            "no summary"
        );
    }
    use opengrid_grid::Window;
    use opengrid_types::Value;

    #[test]
    fn a_printable_character_opens_the_editor_and_other_keys_do_not() {
        assert_eq!(typed_character("3", false, false), Some("3"));
        assert_eq!(typed_character("a", false, false), Some("a"));
        assert_eq!(typed_character("ä", false, false), Some("ä"));
        assert_eq!(typed_character("€", false, false), Some("€"));
        // Space selects the row; a named key is not a character.
        assert_eq!(typed_character(" ", false, false), None);
        for key in [
            "Enter",
            "F2",
            "Tab",
            "ArrowDown",
            "Delete",
            "Backspace",
            "Dead",
            "",
        ] {
            assert_eq!(typed_character(key, false, false), None, "{key}");
        }
        // A shortcut is not typing.
        assert_eq!(typed_character("a", true, false), None);
        assert_eq!(typed_character("c", false, true), None);
    }

    fn state_with(rows: &[&str], total: u64, offset: u64, pool: u64) -> GridState {
        let schema = Schema::new(vec![
            Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
            Field::new(FieldName::new("qty").unwrap(), DataType::Utf8),
        ]);
        let mut state = GridState::new(schema);
        state.set_window(Window::new(offset, pool));
        let customers = rows
            .iter()
            .map(|row| Value::Utf8((*row).to_owned()))
            .collect();
        let qtys = (0..rows.len())
            .map(|index| Value::Utf8(index.to_string()))
            .collect();
        state.apply_result(QueryResult::new(
            Schema::new(vec![
                Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
                Field::new(FieldName::new("qty").unwrap(), DataType::Utf8),
            ]),
            vec![customers, qtys],
            total,
        ));
        state
    }

    /// The columns attribute is the table's trimmed list.
    #[test]
    fn columns_attribute_is_a_trimmed_list() {
        assert_eq!(
            parse_columns(Some(" a , b ,,")),
            ["a".to_owned(), "b".to_owned()]
        );
    }

    /// The pool size falls back to the default on a missing, broken or zero value.
    #[test]
    fn pool_size_falls_back_to_the_default() {
        assert_eq!(parse_window_size(None), 40);
        assert_eq!(parse_window_size(Some(" 25 ")), 25);
        assert_eq!(parse_window_size(Some("0")), 40);
        assert_eq!(parse_window_size(Some("nope")), 40);
    }

    /// The row height accepts `<number>px` and falls back on anything else.
    #[test]
    fn row_height_parses_pixels_and_falls_back() {
        assert_eq!(parse_row_height("48px"), 48);
        assert_eq!(parse_row_height(" 20px "), 20);
        assert_eq!(parse_row_height("48"), DEFAULT_ROW_HEIGHT);
        assert_eq!(parse_row_height("48em"), DEFAULT_ROW_HEIGHT);
        assert_eq!(parse_row_height("0px"), DEFAULT_ROW_HEIGHT);
        assert_eq!(parse_row_height("-4px"), DEFAULT_ROW_HEIGHT);
        assert_eq!(parse_row_height("NaNpx"), DEFAULT_ROW_HEIGHT);
        assert_eq!(parse_row_height("40.5px"), 41);
        assert_eq!(parse_row_height("40.0px"), 40);
        assert_eq!(parse_row_height(""), DEFAULT_ROW_HEIGHT);
    }

    /// The query carries select, limit and offset, and omits sort when unsorted.
    #[test]
    fn an_unsorted_query_has_limit_and_offset() {
        use opengrid_json::{Json, json};
        let query = query_json("orders", &["a".to_owned()], &[], None, 100, 40);
        let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
        assert_eq!(value["source"], "orders");
        assert_eq!(value["select"], json!(["a"]));
        assert_eq!(value["limit"], json!(40));
        assert_eq!(value["offset"], json!(100));
        assert!(value.get("sort").is_none());
        assert!(value.get("filter").is_none());
    }

    /// A sorted query carries one sort object per key, in order.
    #[test]
    fn a_sorted_query_names_one_direction() {
        use opengrid_json::{Json, json};
        let query = query_json(
            "orders",
            &["customer".to_owned()],
            &[("customer".to_owned(), "desc")],
            None,
            0,
            40,
        );
        let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
        assert_eq!(
            value["sort"],
            json!([{ "field": "customer", "direction": "desc" }])
        );
    }

    /// A view's query: the group keys first, NULL last said explicitly as the
    /// group query says it, then the sort without the keys already there —
    /// and no window.
    #[test]
    fn a_view_query_leads_with_the_group_keys_null_last() {
        use opengrid_json::{Json, json};
        let query = view_query_json(
            "orders",
            &["country".to_owned(), "amount".to_owned()],
            &["country".to_owned(), "customer".to_owned()],
            &[
                ("amount".to_owned(), "desc"),
                ("country".to_owned(), "desc"),
            ],
            None,
        );
        let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
        assert_eq!(
            value["sort"],
            json!([
                { "field": "country", "direction": "asc", "nulls": "last" },
                { "field": "customer", "direction": "asc", "nulls": "last" },
                { "field": "amount", "direction": "desc" }
            ])
        );
        assert!(value.get("limit").is_none());
        assert!(value.get("offset").is_none());
        // Ungrouped, the sort is the sort as it is.
        let plain = view_query_json(
            "orders",
            &["amount".to_owned()],
            &[],
            &[("amount".to_owned(), "desc")],
            None,
        );
        let value: Json = opengrid_json::from_str(&plain).expect("valid JSON");
        assert_eq!(
            value["sort"],
            json!([{ "field": "amount", "direction": "desc" }])
        );
    }

    /// A multi-sort query keeps the keys in the user's order.
    #[test]
    fn a_multi_sort_query_keeps_the_key_order() {
        use opengrid_json::{Json, json};
        let query = query_json(
            "orders",
            &["customer".to_owned()],
            &[
                ("customer".to_owned(), "asc"),
                ("amount".to_owned(), "desc"),
            ],
            None,
            0,
            40,
        );
        let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
        assert_eq!(
            value["sort"],
            json!([
                { "field": "customer", "direction": "asc" },
                { "field": "amount", "direction": "desc" }
            ])
        );
    }

    /// A schema with one column of each interesting type.
    fn typed_schema() -> Schema {
        Schema::new(vec![
            Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
            Field::new(FieldName::new("qty").unwrap(), DataType::Int64),
            Field::new(
                FieldName::new("amount").unwrap(),
                DataType::decimal(12, 2).unwrap(),
            ),
            Field::new(FieldName::new("ordered_on").unwrap(), DataType::Date),
            Field::new(FieldName::new("flag").unwrap(), DataType::Bool),
            Field::required(FieldName::new("id").unwrap(), DataType::Int64),
        ])
    }

    fn entry(column: &str, op: &str, value: &str) -> FilterEntry {
        FilterEntry {
            column: column.to_owned(),
            op: FilterOp::parse(op).expect("a known operator"),
            value: value.to_owned(),
        }
    }

    /// The filter expression is the `and` of the non-empty entries, each literal
    /// written the way its column expects (point 51).
    #[test]
    fn the_filter_query_types_every_literal() {
        use opengrid_json::{Json, json};
        let entries = [
            entry("customer", "contains", "Al"),
            entry("qty", "gt", "2"),
            entry("amount", "lte", "10.50"),
            entry("ordered_on", "eq", "2026-01-01"),
            entry("flag", "eq", "true"),
        ];
        let filter = filter_expr(&entries, &typed_schema())
            .expect("no problems")
            .expect("a filter");
        let query = query_json(
            "orders",
            &["customer".to_owned()],
            &[],
            Some(&filter),
            0,
            40,
        );
        let value: Json = opengrid_json::from_str(&query).expect("valid JSON");

        assert_eq!(
            value["filter"],
            json!({ "and": [
                { "field": "customer", "op": "contains", "value": "Al" },
                // A number, not the string "2" — which is what made numeric
                // filters a type error before this point.
                { "field": "qty", "op": "gt", "value": 2 },
                // A decimal stays a string so no precision is lost.
                { "field": "amount", "op": "lte", "value": "10.50" },
                { "field": "ordered_on", "op": "eq", "value": "2026-01-01" },
                { "field": "flag", "op": "eq", "value": true }
            ]})
        );
    }

    /// The two operators that take no value become their own filter nodes.
    #[test]
    fn the_null_operators_need_no_value() {
        use opengrid_json::{Json, json};
        let entries = [
            entry("customer", "is_null", ""),
            entry("qty", "is_not_null", ""),
        ];
        let filter = filter_expr(&entries, &typed_schema())
            .expect("no problems")
            .expect("a filter");
        let query = query_json(
            "orders",
            &["customer".to_owned()],
            &[],
            Some(&filter),
            0,
            40,
        );
        let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
        assert_eq!(
            value["filter"],
            json!({ "and": [
                { "field": "customer", "op": "is_null" },
                { "field": "qty", "op": "is_not_null" }
            ]})
        );
    }

    /// An input the column cannot hold never becomes a query — the user hears
    /// about it instead of the engine.
    #[test]
    fn an_impossible_value_is_a_problem_not_a_query() {
        let schema = typed_schema();
        for (column, text) in [
            ("qty", "zwei"),
            ("qty", "2.5"),
            ("amount", "10,50"),
            ("ordered_on", "01.01.2026"),
            ("flag", "vielleicht"),
        ] {
            let problems = filter_expr(&[entry(column, "eq", text)], &schema)
                .expect_err(&format!("{column} = {text:?} must be refused"));
            assert_eq!(problems.len(), 1);
            assert_eq!(problems[0].column, column);
            assert_eq!(problems[0].value, text);
        }
    }

    /// Blank entries are skipped; an all-blank input clears the filter.
    #[test]
    fn blank_filter_entries_do_not_build_a_filter() {
        let schema = typed_schema();
        assert_eq!(filter_expr(&[], &schema), Ok(None));
        assert_eq!(
            filter_expr(&[entry("customer", "eq", "  ")], &schema),
            Ok(None)
        );
        assert!(
            filter_expr(&[entry("customer", "eq", "DE")], &schema)
                .unwrap()
                .is_some()
        );
    }

    /// Which operators a column offers, and which value input it gets.
    #[test]
    fn a_column_offers_the_operators_that_fit_it() {
        // Substring tests belong to text alone.
        assert!(operators_for(DataType::Utf8, true).contains(&"contains"));
        assert!(!operators_for(DataType::Int64, true).contains(&"contains"));

        // A boolean has two values and no useful order.
        let flags = operators_for(DataType::Bool, true);
        assert!(flags.contains(&"eq") && !flags.contains(&"gt"));

        // The null tests need a column that can be null.
        assert!(operators_for(DataType::Int64, true).contains(&"is_null"));
        assert!(!operators_for(DataType::Int64, false).contains(&"is_null"));

        // Every operator offered is one the filter row knows.
        for data_type in [
            DataType::Utf8,
            DataType::Int64,
            DataType::Bool,
            DataType::Date,
        ] {
            for op in operators_for(data_type, true) {
                assert!(FILTER_OPERATORS.contains(&op), "{op}");
                assert!(FilterOp::parse(op).is_some(), "{op}");
            }
        }

        assert_eq!(input_type(DataType::Date), "date");
        assert_eq!(input_type(DataType::Bool), "checkbox");
        assert_eq!(input_type(DataType::Int64), "number");
        assert_eq!(input_type(DataType::Utf8), "text");
        // A decimal input must accept its own scale, or the browser rounds it
        // away before anyone sees it.
        assert_eq!(
            input_step(DataType::decimal(12, 2).unwrap()).as_deref(),
            Some("0.01")
        );
        assert_eq!(input_step(DataType::Int64).as_deref(), Some("1"));
        assert_eq!(input_step(DataType::Utf8), None);
    }

    /// A lookup column is one of its labels or it is not (issue #326): no
    /// order, no substring — whatever the type of its keys.
    #[test]
    fn a_lookup_column_offers_is_and_is_not() {
        assert_eq!(operators_of(DataType::Utf8, false, true), ["eq", "ne"]);
        assert_eq!(
            operators_of(DataType::Int64, true, true),
            ["eq", "ne", "is_null", "is_not_null"]
        );
        assert_eq!(
            operators_of(DataType::Int64, true, false),
            operators_for(DataType::Int64, true)
        );
    }

    /// The filter value of a lookup column is a choice among the page's
    /// labels, with the key as each option's value (issue #326) — shown from
    /// the skeleton on, and kept shown by every frame, whatever type the
    /// result gives the column.
    #[test]
    fn a_lookup_column_filters_by_a_choice_among_its_labels() {
        use crate::presentation::{ColumnStyles, RawColumn, validate};
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let styles = ColumnStyles::new(
            validate(
                &[(
                    "qty".to_owned(),
                    RawColumn {
                        lookup: Some(Some(vec![
                            ("2".to_owned(), "Two".to_owned()),
                            ("1".to_owned(), "One".to_owned()),
                        ])),
                        ..RawColumn::default()
                    },
                )],
                &schema,
                &[],
            )
            .expect("is accepted"),
        );
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &styles,
                selection: false,
                column_menu: false,
                toolbar: false,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
                filter_builder: false,
                edit_toggle: None,
            },
        );
        let (plain, lookup) = (&view.filter.columns[0], &view.filter.columns[1]);
        assert!(!plain.lookup && lookup.lookup);

        // The options of a node, as `(value, text)`, and who is hidden.
        let options = |buffer: &PatchBuffer, select: NodeId| -> Vec<(String, String)> {
            let children: Vec<NodeId> = buffer
                .patches()
                .iter()
                .filter_map(|patch| match patch {
                    Patch::AppendChild { parent, child } if *parent == select => Some(*child),
                    _ => None,
                })
                .collect();
            children
                .iter()
                .map(|option| {
                    let mut pair = (String::new(), String::new());
                    for patch in buffer.patches() {
                        match patch {
                            Patch::SetAttribute { node, name, value }
                                if node == option && name == "value" =>
                            {
                                pair.0 = value.clone()
                            }
                            Patch::SetText { node, text } if node == option => {
                                pair.1 = text.clone()
                            }
                            _ => {}
                        }
                    }
                    pair
                })
                .collect()
        };
        let hidden = |buffer: &PatchBuffer| -> Vec<NodeId> {
            buffer
                .patches()
                .iter()
                .filter_map(|patch| match patch {
                    Patch::SetAttribute { node, name, .. } if name == "hidden" => Some(*node),
                    _ => None,
                })
                .collect()
        };
        let texts = GridTexts::default();
        assert_eq!(
            options(&buffer, lookup.choice),
            [
                (String::new(), texts.filter_any.clone()),
                ("2".to_owned(), "Two".to_owned()),
                ("1".to_owned(), "One".to_owned()),
            ],
            "any, then the labels in the page's order, each with its key"
        );
        assert_eq!(options(&buffer, plain.choice).len(), 3, "any, yes, no");
        let built = hidden(&buffer);
        assert!(built.contains(&lookup.input) && !built.contains(&lookup.choice));
        assert!(built.contains(&plain.choice) && !built.contains(&plain.input));
        // The labels are the page's words: the choice carries no `lang` of ours.
        assert!(!buffer.patches().iter().any(|patch| matches!(
            patch,
            Patch::SetAttribute { node, name, .. } if *node == lookup.choice && name == "lang"
        )));

        // A frame: the result types the column, and the choice stays.
        let state = state_with(&["Gamma", "Alpha"], 2, 0, 2);
        let slots = assign_pool(&[None; 2], None, &window_rows(0, 2, 2), 2, 2);
        let mut frame = PatchBuffer::new();
        patch_grid(
            &mut frame,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            DEFAULT_ROW_HEIGHT,
            &texts,
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );
        let shown = hidden(&frame);
        assert!(shown.contains(&lookup.input) && !shown.contains(&lookup.choice));
        assert!(shown.contains(&plain.choice) && !shown.contains(&plain.input));
        let ops: Vec<&str> = frame
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { node, name, value }
                    if *node == lookup.operator && name == "data-ops" =>
                {
                    Some(value.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(ops.len(), 1);
        assert!(ops[0].starts_with("eq ne"), "{ops:?}");
        assert!(!ops[0].contains("contains") && !ops[0].contains("gt"));
    }

    /// The filter field of a scaled integer column is typed as the scaled
    /// number (issue #537): a decimal text field that says its places, from the
    /// skeleton on and in every frame — where an integer column's is a number
    /// spinner with a whole-number step.
    #[test]
    fn a_scaled_column_has_a_decimal_filter_field() {
        use crate::presentation::{ColumnStyles, RawColumn, validate};
        let schema = typed_schema();
        let styles = ColumnStyles::new(
            validate(
                &[(
                    "qty".to_owned(),
                    RawColumn {
                        scale: Some(Some(2)),
                        ..RawColumn::default()
                    },
                )],
                &schema,
                &[],
            )
            .expect("is accepted"),
        );
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &styles,
                selection: false,
                column_menu: false,
                toolbar: false,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
                filter_builder: false,
                edit_toggle: None,
            },
        );
        let (customer, qty, id) = (
            &view.filter.columns[0],
            &view.filter.columns[1],
            &view.filter.columns[5],
        );
        assert_eq!((customer.scale, qty.scale, id.scale), (None, Some(2), None));
        let attribute = |buffer: &PatchBuffer, node: NodeId, name: &str| -> Vec<String> {
            buffer
                .patches()
                .iter()
                .filter_map(|patch| match patch {
                    Patch::SetAttribute {
                        node: at,
                        name: attribute,
                        value,
                    } if *at == node && attribute == name => Some(value.clone()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(attribute(&buffer, qty.input, "data-scale"), ["2"]);
        assert!(attribute(&buffer, id.input, "data-scale").is_empty());

        // A frame types the columns; the scaled one is still a decimal text,
        // and the other integer column keeps its spinner and its whole step.
        let mut state = GridState::new(schema.clone());
        state.set_window(Window::new(0, 2));
        state.apply_result(QueryResult::new(
            schema.clone(),
            vec![vec![Value::Null; 2]; schema.len()],
            2,
        ));
        let slots = assign_pool(&[None; 2], None, &window_rows(0, 2, 2), 2, 2);
        let mut frame = PatchBuffer::new();
        patch_grid(
            &mut frame,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );
        assert_eq!(attribute(&frame, qty.input, "type"), ["text"]);
        assert_eq!(attribute(&frame, qty.input, "inputmode"), ["decimal"]);
        assert!(attribute(&frame, qty.input, "step").is_empty());
        assert_eq!(attribute(&frame, id.input, "type"), ["number"]);
        assert_eq!(attribute(&frame, id.input, "step"), ["1"]);
        assert!(attribute(&frame, id.input, "inputmode").is_empty());
    }

    /// Every status has its own sentence; only `Ready` shows the count. The
    /// wording comes from the texts, so the same state reads differently once a
    /// page overrides them (point 48).
    #[test]
    fn the_status_line_has_one_sentence_per_state() {
        let texts = GridTexts::default();
        assert_eq!(status_text(&texts, &GridStatus::Ready, 1), "1 match");
        assert_eq!(
            status_text(&texts, &GridStatus::Ready, 1_234),
            "1234 matches"
        );
        assert_eq!(status_text(&texts, &GridStatus::Loading, 7), "Loading …");
        assert_eq!(status_text(&texts, &GridStatus::Empty, 0), "No matches");

        let failed = GridStatus::Error(texts.error("unknown source \"orders\""));
        assert_eq!(
            status_text(&texts, &failed, 5),
            "The data could not be loaded: unknown source \"orders\""
        );
        assert_eq!(status_state(&failed), "error");

        let german = GridTexts {
            empty: "Keine Treffer".to_owned(),
            ..GridTexts::default()
        };
        assert_eq!(status_text(&german, &GridStatus::Empty, 0), "Keine Treffer");
    }

    /// The result arrives **typed** (point 23): a decimal is a decimal, and a
    /// null is a null — not both of them text.
    #[test]
    fn a_result_keeps_the_types_of_its_columns() {
        let result = r#"{
            "total_count": 7,
            "row_count": 2,
            "columns": [
                { "name": "customer", "type": "utf8", "nullable": true, "values": ["Alpha", null] },
                { "name": "amount", "type": { "decimal": { "precision": 12, "scale": 2 } },
                  "nullable": true, "values": ["10.00", "20.00"] }
            ]
        }"#;
        let parsed = parse_result(result).expect("parses");
        assert_eq!(parsed.total_count, 7);
        assert_eq!(parsed.row_count(), 2);
        assert_eq!(
            parsed
                .schema
                .fields()
                .iter()
                .map(|field| field.data_type)
                .collect::<Vec<_>>(),
            [
                DataType::Utf8,
                DataType::Decimal {
                    precision: 12,
                    scale: 2
                }
            ]
        );
        assert_eq!(
            parsed.columns[0],
            [Value::Utf8("Alpha".to_owned()), Value::Null]
        );
        // And the renderer still turns them into the same text as before.
        assert_eq!(crate::formats::plain_text(&parsed.columns[1][0]), "10.00");
        assert_eq!(crate::formats::plain_text(&parsed.columns[0][1]), "");
    }

    /// A malformed result is an error, not a panic.
    #[test]
    fn a_result_without_columns_is_an_error() {
        assert!(parse_result("{}").is_err());
        assert!(parse_result("not json").is_err());
    }

    /// The skeleton builds role, counts, header and exactly `pool` hidden rows.
    #[test]
    fn the_skeleton_counts_rows_and_columns() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: Some("Bestellungen"),
                schema: &schema,
                pool: 3,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );

        assert_eq!(view.pool(), 3);
        assert_eq!(view.header_cells.len(), 2);
        assert_eq!(view.rows[0].cells.len(), 2);
        assert_eq!(view.filter.columns.len(), 2);

        let attributes = |name: &str| -> Vec<String> {
            buffer
                .patches()
                .iter()
                .filter_map(|patch| match patch {
                    Patch::SetAttribute {
                        name: attr, value, ..
                    } if attr == name => Some(value.clone()),
                    _ => None,
                })
                .collect()
        };

        // The filter group, the column list, the status line and the pager —
        // both in the footer (issues #33, #75), below the rows in the DOM —
        // and the grid itself carry roles; the status line stays the single
        // polite live region (point 41), and the three groups all sit outside
        // `role="grid"` so the roving tabindex and the keyboard matrix are
        // untouched.
        assert_eq!(
            attributes("role"),
            ["group", "group", "status", "group", "grid"]
        );
        assert_eq!(attributes("aria-live"), ["polite"]);
        // Three accessible names, and each names a different thing: the filter
        // group, the selection column's header (point 61) and the grid itself.
        // Asserted as a set, not by position — the order is where they happen
        // to be built, which is not a promise to anybody.
        // (The filter row adds an operator and a value name per column, so the
        // list is longer than these two.) Asserted as a set, not by position —
        // the order is where they happen to be built, which is not a promise.
        let labels = attributes("aria-label");
        assert!(
            labels.iter().any(|label| label == "Bestellungen"),
            "the grid is not named"
        );
        // The filter group and the column list are named by reference (F9):
        // the name sits in a hidden element that can carry our language.
        assert_eq!(
            attributes("aria-labelledby"),
            ["og-label-filter", "og-label-columns"]
        );
        // Two columns, and no selection column: it is opt-in (point 61).
        assert_eq!(attributes("aria-colcount"), ["2"]);
        // Only the header row carries an index in the skeleton; the pool rows
        // get theirs from `patch_grid`.
        assert_eq!(attributes("aria-rowindex"), ["1"]);
        let parts = attributes("part");
        assert_eq!(&parts[..2], ["layout", "filter"]);
        assert!(parts.iter().any(|part| part == "viewport"));
        assert_eq!(
            parts
                .iter()
                .filter(|part| part.as_str() == "filter-operator")
                .count(),
            2
        );
        // Every header carries both sort marks, not just one somewhere.
        for mark in ["sort-direction", "sort-index"] {
            assert_eq!(
                parts.iter().filter(|part| part.as_str() == mark).count(),
                2,
                "every column needs its own {mark}"
            );
        }
    }

    /// Patching the pool recycles the existing rows: counts, rowindexes and
    /// exactly one `tabindex=0`.
    #[test]
    fn patching_recycles_the_pool() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: Some("Bestellungen"),
                schema: &schema,
                pool: 4,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma", "Alpha"], 5, 0, 4);
        let slots = assign_pool(&[None; 4], None, &window_rows(0, 5, 4), 4, 5);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );

        let attributes = |name: &str| -> Vec<String> {
            buffer
                .patches()
                .iter()
                .filter_map(|patch| match patch {
                    Patch::SetAttribute {
                        name: attr, value, ..
                    } if attr == name => Some(value.clone()),
                    _ => None,
                })
                .collect()
        };

        assert_eq!(attributes("aria-rowcount"), ["6"]);
        // The header row (1) is set in the skeleton; this frame patches the four
        // data rows 0..4 → 2..5.
        assert_eq!(attributes("aria-rowindex"), ["2", "3", "4", "5"]);
        // Exactly one tabindex 0: the active header cell.
        let tabindexes = attributes("tabindex");
        assert_eq!(
            tabindexes
                .iter()
                .filter(|value| value.as_str() == "0")
                .count(),
            1
        );
    }

    /// The sorted column is the only one with a non-`none` `aria-sort`.
    #[test]
    fn only_the_sorted_header_carries_aria_sort() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma"], 1, 0, 1);
        let slots = assign_pool(&[None], None, &window_rows(0, 1, 1), 1, 1);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Data(CellRef::new(0, 1)),
            &[("qty".to_owned(), "asc")],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );
        let sorts: Vec<&str> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { name, value, .. } if name == "aria-sort" => {
                    Some(value.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(sorts, ["none", "ascending"]);
    }

    /// Multi-sort marks each key with its direction and shows its order index.
    #[test]
    fn a_multi_sort_shows_each_key_with_its_order() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma"], 1, 0, 1);
        let slots = assign_pool(&[None], None, &window_rows(0, 1, 1), 1, 1);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[("customer".to_owned(), "asc"), ("qty".to_owned(), "desc")],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );

        let aria: Vec<&str> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { name, value, .. } if name == "aria-sort" => {
                    Some(value.as_str())
                }
                _ => None,
            })
            .collect();
        // One header at a time (ARIA 1.2): the second key shows in the marks.
        assert_eq!(aria, ["ascending", "none"]);

        let text_of = |node: NodeId| -> String {
            buffer
                .patches()
                .iter()
                .find_map(|patch| match patch {
                    Patch::SetText {
                        node: current,
                        text,
                    } if *current == node => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        assert_eq!(text_of(view.header_cells[0].index), "1");
        assert_eq!(text_of(view.header_cells[1].index), "2");
        assert_eq!(text_of(view.status), "1 match");
    }

    /// Only the component's own texts claim a language — the data must keep the
    /// page's (point 48).
    #[test]
    fn only_the_texts_carry_a_language() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );

        let tagged: Vec<NodeId> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { node, name, .. } if name == "lang" => Some(*node),
                _ => None,
            })
            .collect();
        // Tagged: every node whose whole subtree is our own wording — the
        // status line, the pager (it writes words too, point 38), the
        // disclosure's toggle, each operator button (its name says our word
        // for the comparison, issue #96) and each boolean choice (its options
        // are our words) and the clear button.
        // And the empty state of point 68: its sentence and its button are
        // ours, and it holds no data of the page's.
        let mut expected = vec![
            view.status,
            view.source,
            view.edit_hint,
            view.position,
            view.columns.toggle,
            view.pager.container,
            view.empty,
        ];
        expected.push(view.filter.clear);
        for column in &view.filter.columns {
            expected.push(column.operator);
            // A boolean's choice — any, yes, no — is our words too (#60).
            expected.push(column.choice);
        }
        // And the hidden names of the two containers below (F9): the name is
        // ours even where the container's contents are not.
        for id in ["og-label-filter", "og-label-columns"] {
            let label = buffer
                .patches()
                .iter()
                .find_map(|patch| match patch {
                    Patch::SetAttribute { node, name, value } if name == "id" && value == id => {
                        Some(*node)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{id} names its container"));
            expected.push(label);
        }
        for node in &expected {
            assert!(tagged.contains(node), "{node:?} should carry the language");
        }

        // Never tagged: the two containers that hold column names. `lang` is
        // inherited, so tagging either would declare the page's own words
        // English — `part="filter"` counts because the disclosure sits inside
        // it (point 37).
        for node in [
            view.filter.container,
            view.columns.container,
            view.table,
            view.tbody,
        ] {
            assert!(
                !tagged.contains(&node),
                "{node:?} holds the page's data and must not claim a language"
            );
        }
        assert_eq!(tagged.len(), expected.len());

        // No language at all when the texts do not claim one.
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let silent = GridTexts {
            lang: String::new(),
            ..GridTexts::default()
        };
        build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &silent,
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        assert!(
            !buffer
                .patches()
                .iter()
                .any(|patch| matches!(patch, Patch::SetAttribute { name, .. } if name == "lang"))
        );
    }

    /// The direction is visible, not only in `aria-sort` (point 49) — and both
    /// come from the same key, so they cannot disagree.
    #[test]
    fn the_header_shows_its_sort_direction() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma"], 1, 0, 1);

        let glyphs = |sorts: &[(String, &str)]| -> Vec<String> {
            let mut buffer = PatchBuffer::new();
            patch_grid(
                &mut buffer,
                &view,
                &state,
                &[Some(0)],
                ActiveCell::Header { col: 0 },
                sorts,
                None,
                DEFAULT_ROW_HEIGHT,
                &GridTexts::default(),
                &crate::formats::Plain,
                Paging::whole(state.total_count()),
                None,
                None,
                None,
                &[],
            );
            view.header_cells
                .iter()
                .map(|header| {
                    buffer
                        .patches()
                        .iter()
                        .find_map(|patch| match patch {
                            Patch::SetText { node, text } if *node == header.direction => {
                                Some(text.clone())
                            }
                            _ => None,
                        })
                        .expect("every header's direction is written on every frame")
                })
                .collect()
        };

        assert_eq!(glyphs(&[]), ["", ""]);
        assert_eq!(
            glyphs(&[("customer".to_owned(), "asc")]),
            [ASCENDING_GLYPH, ""]
        );
        assert_eq!(
            glyphs(&[("qty".to_owned(), "desc")]),
            ["", DESCENDING_GLYPH]
        );
        // Multi-sort: every key shows its own direction.
        assert_eq!(
            glyphs(&[("customer".to_owned(), "desc"), ("qty".to_owned(), "asc")]),
            [DESCENDING_GLYPH, ASCENDING_GLYPH]
        );
    }

    /// The exported parts are the theming contract (point 20): a page styles the
    /// grid through them, so the skeleton must name every one of them.
    #[test]
    fn the_skeleton_exports_the_documented_parts() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );

        let mut parts: Vec<&str> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { name, value, .. } if name == "part" => Some(value.as_str()),
                _ => None,
            })
            .collect();
        parts.sort_unstable();
        parts.dedup();
        assert_eq!(
            parts,
            [
                "cell",
                "columns",
                "columns-toggle",
                "edge-end",
                "edge-start",
                "edit-hint",
                "edit-mark",
                "empty",
                "empty-reset",
                "empty-text",
                "filter",
                "filter-clear",
                "filter-operator",
                "filter-value",
                "footer",
                "header",
                "layout",
                "page-first",
                "page-label",
                "page-last",
                "page-next",
                "page-previous",
                "pager",
                "position",
                "row",
                "scroll-position",
                "sort-direction",
                "sort-index",
                "source",
                "status",
                "viewport",
            ]
        );
    }

    /// A range reads "from – to" in the column's format, once when both ends
    /// are the same, and not at all over nothing (F7, S11).
    #[test]
    fn a_range_reads_from_to() {
        use crate::presentation::Summary;
        use opengrid_types::Value;
        let range =
            |values: &[Value]| aggregate_text(Summary::Range, 0, values, &crate::formats::Plain);
        assert_eq!(range(&[Value::Int64(1), Value::Int64(9)]), "1 \u{2013} 9");
        assert_eq!(range(&[Value::Int64(4), Value::Int64(4)]), "4");
        assert_eq!(range(&[Value::Null, Value::Null]), "");
        assert_eq!(
            aggregate_text(
                Summary::Fn(opengrid_query::AggregateFn::Count),
                0,
                &[Value::Int64(3)],
                &crate::formats::Plain
            ),
            "3"
        );
    }

    /// Every scroller is out of the tab sequence. Firefox makes a scroll
    /// container a tab stop of its own even with focusable children, and CI
    /// runs Chromium, which does not — so this is where it has to hold.
    #[test]
    fn no_scroller_is_a_tab_stop() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: true,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let attribute = |node: NodeId, wanted: &str| {
            buffer.patches().iter().find_map(|patch| match patch {
                Patch::SetAttribute {
                    node: at,
                    name,
                    value,
                } if *at == node && name == wanted => Some(value.clone()),
                _ => None,
            })
        };
        for part in ["filter", "facets", "viewport"] {
            let node = buffer
                .patches()
                .iter()
                .find_map(|patch| match patch {
                    Patch::SetAttribute { node, name, value }
                        if name == "part" && value == part =>
                    {
                        Some(*node)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("the skeleton has part={part}"));
            assert_eq!(attribute(node, "tabindex").as_deref(), Some("-1"), "{part}");
        }
    }

    /// No `<style>` element in the skeleton: a page whose `style-src` lacks
    /// 'unsafe-inline' refuses it, and the grid would draw without its look.
    /// The sheet is [`grid_css`], adopted by the element.
    #[test]
    fn the_skeleton_writes_no_style_element() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: true,
                column_menu: true,
                toolbar: true,
                filter_builder: false,
                edit_toggle: None,
                facets: true,
                search: true,
                actions: &[],
                bands: &[],
            },
        );
        assert!(!buffer.patches().iter().any(|patch| matches!(
            patch,
            Patch::CreateElement { tag, .. } if tag == "style"
        )));
        assert!(grid_css().contains(":host"));
    }

    /// A control that takes its text colour from the theme takes its background
    /// from it too. Otherwise the background is the system's `ButtonFace` or
    /// `Field`, which follows the page's `color-scheme` and not the theme: the
    /// light ink of a dark theme on a mid-grey button read at 4.34:1 (point 69).
    #[test]
    fn a_themed_control_colour_comes_with_its_background() {
        let styles = grid_css();

        let mut checked = 0;
        for rule in styles.split('}') {
            let Some((selector, body)) = rule.split_once('{') else {
                continue;
            };
            let control = ["button", "input", "select"]
                .iter()
                .any(|tag| selector.split([' ', ',', '>']).any(|part| part == *tag));
            if control && body.contains("color:") && !body.contains("accent-color") {
                checked += 1;
                assert!(
                    body.contains("background"),
                    "{} sets a colour but leaves the background to the system",
                    selector.trim()
                );
            }
        }
        assert!(checked >= 4, "the check found the control rules");
    }

    /// Every themeable property is declared on `:host` with a default, so a page
    /// can override one without knowing the others.
    #[test]
    fn the_stylesheet_declares_every_custom_property() {
        let styles = grid_css();

        for property in SET_TOKENS.iter().chain(COMPUTED_TOKENS) {
            assert!(
                styles.contains(&format!("{property}:")),
                "{property} has no default"
            );
            assert!(
                styles.contains(&format!("var({property})")),
                "{property} is declared but never used"
            );
        }

        // Every computed colour is reset under a forced palette. A `color-mix`
        // of two system colours resolves unpredictably, and the user's palette
        // is the one that has to win.
        let forced = styles
            .split("forced-colors: active")
            .nth(1)
            .expect("the stylesheet has a forced-colors block");
        let forced = &forced[..forced
            .find("prefers-reduced-motion")
            .unwrap_or(forced.len())];
        for property in COMPUTED_TOKENS {
            assert!(
                forced.contains(&format!("{property}:")),
                "{property} survives a forced palette"
            );
        }
        assert!(
            !forced.contains("color-mix"),
            "a forced palette must resolve to system colours, not to a mix"
        );
        // A forced palette drops `box-shadow`: a selected row keeps a border.
        assert!(
            forced.contains("tr[data-selected=\"true\"] > :first-child")
                && forced.contains("border-inline-start"),
            "a selected row must stay visible under a forced palette"
        );

        // The focus ring does not hang off the accent: a pale accent would make
        // it invisible, and the ring is not decoration.
        let ring = styles
            .split("th:focus, td:focus")
            .nth(1)
            .expect("the stylesheet draws a focus ring");
        let ring = &ring[..ring.find('}').unwrap_or(ring.len())];
        assert!(
            ring.contains("Highlight") && !ring.contains(ACCENT_PROPERTY),
            "the focus ring must not be themable away"
        );

        // The two guarantees a theme must not be able to switch off.
        assert!(styles.contains("forced-colors: active"));
        assert!(styles.contains("prefers-reduced-motion: reduce"));
    }

    /// The unfolding of a truncated value (point 47) is three rules that only
    /// work together: wrapping, breaking a word without spaces, and a raised,
    /// opaque row to grow over the ones below.
    #[test]
    fn the_stylesheet_unfolds_the_focused_cell() {
        let styles = grid_css();

        for rule in [
            "tbody td:focus",
            "white-space: normal",
            "overflow-wrap: anywhere",
            "tbody tr:has(:focus)",
            "z-index: 1",
            "scroll-margin-top",
        ] {
            assert!(styles.contains(rule), "the unfold rules lost {rule:?}");
        }
    }

    /// A group's label is wider than its cell on purpose; unfolding it on
    /// focus would wrap it inside the narrow first column.
    #[test]
    fn a_focused_group_label_stays_on_one_line() {
        let styles = grid_css();
        let rule = styles
            .split("tr[data-kind=\"group\"] td[data-col=\"0\"] {")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("the group label rule");
        assert!(rule.contains("white-space: nowrap"), "{rule}");
    }

    /// A single sort leaves the header's order index empty.
    #[test]
    fn a_single_sort_hides_the_order_index() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma"], 1, 0, 1);
        let slots = assign_pool(&[None], None, &window_rows(0, 1, 1), 1, 1);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[("customer".to_owned(), "asc")],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );
        let indexes: Vec<&str> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetText { node, text } if *node == view.header_cells[0].index => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(indexes, [""]);
    }

    /// The sizer height is `total_count * row_height`.
    #[test]
    fn the_sizer_reflects_the_total_count() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma", "Alpha"], 5, 0, 2);
        let slots = assign_pool(&[None, None], None, &window_rows(0, 5, 2), 2, 5);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );
        assert!(buffer.patches().iter().any(|patch| matches!(
            patch,
            Patch::SetAttribute { node, name, value }
                if *node == view.tbody && name == "style"
                    && *value == format!("position: relative; height: {}px;", 5 * DEFAULT_ROW_HEIGHT)
        )));
    }

    /// Issue #318: with a panel open under row 0, the sizer and `aria-rowcount`
    /// count it, and the row below sits lower and one `aria-rowindex` later.
    #[test]
    fn an_open_panel_is_counted_by_the_sizer_the_places_and_the_indexes() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma", "Alpha"], 2, 0, 2);
        let slots = assign_pool(&[None, None], None, &window_rows(0, 2, 2), 2, 2);
        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[(0, 100)],
        );
        let attribute = |node: NodeId, wanted: &str| {
            buffer.patches().iter().rev().find_map(|patch| match patch {
                Patch::SetAttribute {
                    node: n,
                    name,
                    value,
                } if *n == node && name == wanted => Some(value.clone()),
                _ => None,
            })
        };
        assert_eq!(
            attribute(view.tbody, "style").as_deref(),
            Some(
                format!(
                    "position: relative; height: {}px;",
                    2 * DEFAULT_ROW_HEIGHT + 100
                )
                .as_str()
            )
        );
        assert_eq!(attribute(view.table, "aria-rowcount").as_deref(), Some("4"));
        // Row 0 stays; row 1 is one row and the panel lower, one index later.
        assert_eq!(
            attribute(view.rows[0].row, "aria-rowindex").as_deref(),
            Some("2")
        );
        assert_eq!(
            attribute(view.rows[1].row, "aria-rowindex").as_deref(),
            Some("4")
        );
        assert_eq!(
            attribute(view.rows[1].row, "style"),
            Some(format!(
                "transform: translateY({}px);",
                DEFAULT_ROW_HEIGHT + 100
            ))
        );
    }

    /// Past the limit the sizer stops at it and the rows sit by the shift, while
    /// `aria-rowindex` and `aria-rowcount` stay logical (issue #284).
    #[test]
    fn a_capped_sizer_keeps_logical_row_indexes() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let total = 3_000_000;
        let state = state_with(&["Gamma", "Alpha"], total, total - 2, 2);
        let slots = assign_pool(
            &[None, None],
            None,
            &window_rows(total - 2, total, 2),
            2,
            total,
        );
        let shift = squeezed_px(total, 32);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            32,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()).shifted(shift),
            None,
            None,
            None,
            &[],
        );
        let attribute = |node: NodeId, wanted: &str| {
            buffer.patches().iter().find_map(|patch| match patch {
                Patch::SetAttribute {
                    node: at,
                    name,
                    value,
                } if *at == node && name == wanted => Some(value.clone()),
                _ => None,
            })
        };
        assert_eq!(
            attribute(view.tbody, "style").as_deref(),
            Some("position: relative; height: 10000000px;")
        );
        assert_eq!(
            attribute(view.table, "aria-rowcount").as_deref(),
            Some("3000001")
        );
        assert_eq!(
            attribute(view.rows[0].row, "aria-rowindex").as_deref(),
            Some("3000000")
        );
        assert_eq!(
            attribute(view.rows[1].row, "aria-rowindex").as_deref(),
            Some("3000001")
        );
        // The last row sits in the last slot of the sizer.
        assert_eq!(
            attribute(view.rows[1].row, "style").as_deref(),
            Some("transform: translateY(9999968px);")
        );
        assert_eq!(
            attribute(view.rows[0].row, "style").as_deref(),
            Some("transform: translateY(9999936px);")
        );
    }

    /// A non-default row height drives both the sizer and the row offsets.
    #[test]
    fn a_custom_row_height_rescales_the_sizer_and_the_rows() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 3,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        let state = state_with(&["Gamma", "Alpha"], 5, 0, 3);
        let slots = assign_pool(&[None, None, None], None, &window_rows(0, 5, 3), 3, 5);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            ActiveCell::Header { col: 0 },
            &[],
            None,
            48,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );

        // The sizer is `total * 48`, not `total * 32`.
        assert!(buffer.patches().iter().any(|patch| matches!(
            patch,
            Patch::SetAttribute { node, name, value }
                if *node == view.tbody && name == "style" && value == "position: relative; height: 240px;"
        )));
        // Row 2 sits at `2 * 48`.
        assert!(buffer.patches().iter().any(|patch| matches!(
            patch,
            Patch::SetAttribute { node, name, value }
                if *node == view.rows[2].row && name == "style" && value == "transform: translateY(96px);"
        )));
    }

    /// The pinned slot is not patched, so the focused node keeps its `data-row`.
    #[test]
    fn the_pinned_slot_is_left_untouched() {
        let schema = initial_schema(&["customer".to_owned()]);
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 4,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &crate::presentation::ColumnStyles::default(),
                selection: false,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        // Slot 3 holds the focused row 6; the window scrolled to rows 20..24.
        let old = [Some(20), Some(21), Some(22), Some(6)];
        let focus = Some(6);
        let rows = window_rows(20, 100, 4);
        let slots = assign_pool(&old, focus, &rows, 4, 100);
        let pinned = old.iter().position(|slot| *slot == focus);

        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state_with(&[], 100, 20, 4),
            &slots,
            ActiveCell::Data(CellRef::new(6, 0)),
            &[],
            pinned,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(100),
            None,
            None,
            None,
            &[],
        );

        let pinned_row = view.rows[3].row;
        // Its identity and position must not move — that is what keeps the
        // browser's focus where it is. Since point 35 its **selection** does
        // follow: `aria-selected` touches neither, and without it, selecting
        // the row you are standing on would show nothing. So does whether it is
        // muted (issue #534): a marker, a part and a description, no identity.
        let touched: Vec<&str> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { node, name, .. } if *node == pinned_row => {
                    Some(name.as_str())
                }
                Patch::RemoveAttribute { node, name } if *node == pinned_row => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            touched,
            [
                "aria-selected",
                "data-selected",
                "part",
                "data-muted",
                "aria-describedby"
            ],
            "only the selection and the muted state may be written to the pinned row"
        );
        assert!(
            !buffer.patches().iter().any(|patch| matches!(
                patch,
                Patch::SetText { node, .. } if *node == pinned_row
            )),
            "the pinned row keeps its text"
        );
        assert!(slots.contains(&focus));
    }

    /// Arrow keys move by one and clamp to the whole result, not the window.
    #[test]
    fn arrows_move_and_clamp() {
        let active = ActiveCell::Data(CellRef::new(0, 0));
        let down = move_active(active, GridKey::ArrowDown, 2, 5, 3, true);
        assert_eq!(down, ActiveCell::Data(CellRef::new(1, 0)));
        // At the last row the move is clamped.
        assert_eq!(
            move_active(
                ActiveCell::Data(CellRef::new(4, 0)),
                GridKey::ArrowDown,
                2,
                5,
                3,
                true,
            ),
            ActiveCell::Data(CellRef::new(4, 0))
        );
        // Up from the first row enters the header.
        assert_eq!(
            move_active(active, GridKey::ArrowUp, 2, 5, 3, true),
            ActiveCell::Header { col: 0 }
        );
        // Down from the header enters the first row.
        assert_eq!(
            move_active(
                ActiveCell::Header { col: 0 },
                GridKey::ArrowDown,
                2,
                5,
                3,
                true
            ),
            ActiveCell::Data(CellRef::new(0, 0))
        );
        // Right/left clamp at the last/first column.
        assert_eq!(
            move_active(active, GridKey::ArrowRight, 2, 5, 3, true),
            ActiveCell::Data(CellRef::new(0, 1))
        );
        assert_eq!(
            move_active(
                ActiveCell::Data(CellRef::new(0, 1)),
                GridKey::ArrowRight,
                2,
                5,
                3,
                true,
            ),
            ActiveCell::Data(CellRef::new(0, 1))
        );
        // Left from the first schema column is the selection cell — since
        // point 61 that is the start of the row, not column 0.
        assert_eq!(
            move_active(active, GridKey::ArrowLeft, 2, 5, 3, true),
            ActiveCell::Select { row: 0 }
        );
        assert_eq!(
            move_active(
                ActiveCell::Select { row: 0 },
                GridKey::ArrowLeft,
                2,
                5,
                3,
                true
            ),
            ActiveCell::Select { row: 0 }
        );
        assert_eq!(
            move_active(
                ActiveCell::Select { row: 0 },
                GridKey::ArrowRight,
                2,
                5,
                3,
                true
            ),
            ActiveCell::Data(CellRef::new(0, 0))
        );
        // The selection column has a header of its own, and the vertical moves
        // treat it like any other column.
        assert_eq!(
            move_active(
                ActiveCell::Select { row: 0 },
                GridKey::ArrowUp,
                2,
                5,
                3,
                true
            ),
            ActiveCell::SelectAll
        );
        assert_eq!(
            move_active(ActiveCell::SelectAll, GridKey::ArrowDown, 2, 5, 3, true),
            ActiveCell::Select { row: 0 }
        );
        assert_eq!(
            move_active(ActiveCell::SelectAll, GridKey::ArrowRight, 2, 5, 3, true),
            ActiveCell::Header { col: 0 }
        );
        assert_eq!(
            move_active(
                ActiveCell::Header { col: 0 },
                GridKey::ArrowLeft,
                2,
                5,
                3,
                true
            ),
            ActiveCell::SelectAll
        );
    }

    /// Home/End move within the row; Ctrl+Home/End jump to the grid's corners.
    #[test]
    fn home_end_and_ctrl_jump() {
        let active = ActiveCell::Data(CellRef::new(1, 1));
        // `Home` is the start of the row, and since point 61 that is the
        // selection cell — the same place the eye starts.
        assert_eq!(
            move_active(active, GridKey::Home, 2, 5, 3, true),
            ActiveCell::Select { row: 1 }
        );
        assert_eq!(
            move_active(active, GridKey::End, 2, 5, 3, true),
            ActiveCell::Data(CellRef::new(1, 1))
        );
        assert_eq!(
            move_active(active, GridKey::CtrlHome, 2, 5, 3, true),
            ActiveCell::SelectAll
        );
        assert_eq!(
            move_active(active, GridKey::CtrlEnd, 2, 5, 3, true),
            ActiveCell::Data(CellRef::new(4, 1))
        );
    }

    /// Page keys move by a viewport and clamp to the whole result.
    #[test]
    fn page_keys_move_by_a_viewport() {
        let active = ActiveCell::Data(CellRef::new(0, 0));
        let next = move_active(active, GridKey::PageDown, 2, 100, 10, true);
        assert_eq!(next, ActiveCell::Data(CellRef::new(10, 0)));
        let up = move_active(
            ActiveCell::Data(CellRef::new(30, 0)),
            GridKey::PageUp,
            2,
            100,
            10,
            true,
        );
        assert_eq!(up, ActiveCell::Data(CellRef::new(20, 0)));
        // At the last row the move clamps.
        assert_eq!(
            move_active(
                ActiveCell::Data(CellRef::new(99, 0)),
                GridKey::PageDown,
                2,
                100,
                10,
                true,
            ),
            ActiveCell::Data(CellRef::new(99, 0))
        );
    }

    /// A move inside the window asks for no reload; a move outside does.
    #[test]
    fn a_move_outside_the_window_requests_it() {
        let window = Window::new(0, 10);
        assert_eq!(
            requested_window(
                GridKey::ArrowDown,
                ActiveCell::Data(CellRef::new(5, 0)),
                window,
                100,
                10
            ),
            None
        );
        assert_eq!(
            requested_window(
                GridKey::ArrowDown,
                ActiveCell::Data(CellRef::new(10, 0)),
                window,
                100,
                10
            ),
            Some(4)
        );
        assert_eq!(
            requested_window(
                GridKey::CtrlEnd,
                ActiveCell::Data(CellRef::new(99, 1)),
                window,
                100,
                10
            ),
            Some(90)
        );
        assert_eq!(
            requested_window(
                GridKey::CtrlHome,
                ActiveCell::Header { col: 0 },
                Window::new(40, 10),
                100,
                10
            ),
            Some(0)
        );
    }

    /// The visible row is derived from the scroll offset and the row height.
    #[test]
    fn scroll_offset_maps_to_the_visible_row() {
        assert_eq!(visible_start(0, DEFAULT_ROW_HEIGHT), 0);
        assert_eq!(visible_start(DEFAULT_ROW_HEIGHT - 1, DEFAULT_ROW_HEIGHT), 0);
        assert_eq!(visible_start(DEFAULT_ROW_HEIGHT, DEFAULT_ROW_HEIGHT), 1);
        assert_eq!(
            visible_start(1_000_000, DEFAULT_ROW_HEIGHT),
            1_000_000 / DEFAULT_ROW_HEIGHT
        );
        // A configured row height scales the same math.
        assert_eq!(visible_start(95, 48), 1);
        assert_eq!(visible_start(96, 48), 2);
        assert_eq!(visible_start(480, 48), 10);
    }

    /// The window keeps the overscan above the visible row and clamps at the end.
    #[test]
    fn window_offset_clamps_to_the_result() {
        assert_eq!(window_offset(0, 100, 10), 0);
        assert_eq!(window_offset(50, 100, 10), 44);
        assert_eq!(window_offset(99, 100, 10), 90);
        assert_eq!(window_offset_for_row(0, 100, 10), 0);
        assert_eq!(window_offset_for_row(99, 100, 10), 90);
        assert_eq!(window_rows(90, 100, 10), (90..100).collect::<Vec<_>>());
        // A pool shorter than the overscan still contains its row.
        assert_eq!(window_offset_for_row(2, 5, 2), 1);
    }

    #[test]
    fn clamping_a_window_offset_takes_no_lead_off() {
        // A start that fits is kept: running it through the row math again would
        // take the overscan off a second time (#342).
        assert_eq!(clamp_window_offset(40, 58, 12), 40);
        assert_eq!(clamp_window_offset(46, 58, 12), 46);
        // The list got shorter under the window: the last window that fits.
        assert_eq!(clamp_window_offset(46, 30, 12), 18);
        assert_eq!(clamp_window_offset(5, 3, 12), 0);
    }

    /// A result that fits the sizer is not scaled at all (issue #284).
    /// Issue #318: a panel is that many pixels more between the rows, and the
    /// position maps back to the row.
    #[test]
    fn panels_push_the_rows_below_and_scroll_back_to_their_row() {
        let panels: &Panels = &[(2, 100), (5, 50)];
        assert_eq!(panel_px_before(panels, 2), 0);
        assert_eq!(panel_px_before(panels, 3), 100);
        assert_eq!(panel_px_before(panels, 6), 150);
        assert_eq!(panels_before(panels, 3), 1);
        assert_eq!(panels_before(panels, 6), 2);
        // 32 px rows: row 2 is at 64, its panel at 96..196, row 3 at 196.
        assert_eq!(row_at(panels, 32, 95), 2);
        assert_eq!(
            row_at(panels, 32, 96),
            2,
            "inside the panel it is the master"
        );
        assert_eq!(row_at(panels, 32, 195), 2);
        assert_eq!(row_at(panels, 32, 196), 3);
        assert_eq!(row_at(&[], 32, 196), 6);
        // The inverse of the places the rows are given.
        for row in 0..12 {
            let top = row * 32 + panel_px_before(panels, row);
            assert_eq!(row_at(panels, 32, top), row, "row {row}");
        }
    }

    #[test]
    fn a_result_that_fits_the_sizer_has_no_scale() {
        // 312 500 rows of 32px are exactly the limit.
        assert_eq!(sizer_height(312_500, 32), MAX_SIZER_PX);
        assert!(!is_capped(312_500, 32));
        assert!(ScrollScale::new(312_500, 32, 9_999_000, 800).is_none());
        assert!(is_capped(312_501, 32));
        assert_eq!(squeezed_px(312_501, 32), 32);
        assert_eq!(sizer_height(312_501, 32), MAX_SIZER_PX);
        assert_eq!(sizer_height(3_000_000, 32), MAX_SIZER_PX);
        assert_eq!(sizer_height(10, 32), 320);
        // Unscaled, a row sits at the product, as it always did.
        assert_eq!(row_top(7, 32, 0, false), 224);
        // An unlaid-out viewport has no scroll range to scale.
        assert!(ScrollScale::new(3_000_000, 32, 0, 0).is_none());
    }

    /// The proportional map is monotone, exact at both ends and invertible.
    #[test]
    fn the_coarse_map_is_monotone_and_exact_at_the_ends() {
        let scale = ScrollScale::new(3_000_000, 32, 9_999_700, 300).unwrap();
        let range = 9_999_700 + (96_000_000 - MAX_SIZER_PX);
        assert_eq!(scale.virtual_range(), range);
        assert_eq!(scale.coarse(0), 0);
        assert_eq!(scale.coarse(9_999_700), range);
        assert_eq!(scale.scroll_top_of(0), 0);
        assert_eq!(scale.scroll_top_of(range), 9_999_700);
        // Past the ends the map stays on them.
        assert_eq!(scale.coarse(u64::MAX), range);
        assert_eq!(scale.scroll_top_of(u64::MAX), 9_999_700);
        let mut last = 0;
        for scroll_top in (0..=9_999_700).step_by(99_997) {
            let virtual_top = scale.coarse(scroll_top);
            assert!(virtual_top >= last, "monotone at {scroll_top}");
            assert!(virtual_top >= scroll_top);
            // There and back is the same place.
            assert_eq!(scale.scroll_top_of(virtual_top), scroll_top);
            last = virtual_top;
        }
        // The other way round never leaves the range and is monotone too.
        let mut last = 0;
        for virtual_top in (0..=range).step_by(1_234_567) {
            let scroll_top = scale.scroll_top_of(virtual_top);
            assert!(scroll_top >= last && scroll_top <= 9_999_700);
            assert!(scroll_top <= virtual_top);
            last = scroll_top;
        }
        // The last scroll position shows the end of the result.
        let at_end = scale.place_virtual(scale.virtual_range());
        assert_eq!(at_end.scroll_top, 9_999_700);
        assert_eq!(at_end.virtual_top(), range);
    }

    /// A drag of the thumb maps proportionally; a wheel notch moves a few rows.
    #[test]
    fn a_jump_is_proportional_and_a_small_move_is_fine() {
        let scale = ScrollScale::new(3_000_000, 32, 9_999_700, 300).unwrap();
        let start = Placement::default();
        // Dragging the thumb to the middle lands in the middle of the result.
        let middle = scale.place(start, 4_999_850);
        assert_eq!(middle.scroll_top, 4_999_850);
        let row = visible_start(middle.virtual_top(), 32);
        assert!((1_499_000..=1_501_000).contains(&row), "row {row}");
        // A wheel notch from there is 100 virtual pixels, three rows.
        let after = scale.place(middle, 4_999_950);
        assert_eq!(after.shift, middle.shift);
        assert_eq!(after.virtual_top() - middle.virtual_top(), 100);
        // The very ends are the ends.
        assert_eq!(scale.place(middle, 0), Placement::default());
        let end = scale.place(middle, 9_999_700);
        assert_eq!(end.virtual_top(), scale.virtual_range());
        assert_eq!(end.shift, 96_000_000 - MAX_SIZER_PX);
    }

    /// Near an end the scroll position follows the virtual one, so the wheel can
    /// run into row 0 and into the last row from anywhere.
    #[test]
    fn the_wheel_reaches_both_ends_after_a_jump() {
        let scale = ScrollScale::new(3_000_000, 32, 9_999_700, 300).unwrap();
        // Dragged to a spot near the top, then the wheel up: row 0 is reachable.
        let mut at = scale.place(Placement::default(), 70_000);
        let mut steps = 0;
        while at.virtual_top() > 0 {
            let moved = scale.place(at, at.scroll_top.saturating_sub(100));
            assert!(moved.virtual_top() <= at.virtual_top(), "never turns back");
            steps += 1;
            assert!(steps < 2_000_000, "the wheel gets there");
            at = moved;
        }
        assert_eq!(at, Placement::default());
        // And down to the last row from the middle.
        let mut at = scale.place(Placement::default(), 5_000_000);
        let mut steps = 0;
        while at.virtual_top() < scale.virtual_range() {
            let moved = scale.place(at, (at.scroll_top + 100).min(9_999_700));
            assert!(moved.virtual_top() >= at.virtual_top(), "never turns back");
            steps += 1;
            assert!(steps < 5_000_000, "the wheel gets there");
            at = moved;
        }
        assert_eq!(at.virtual_top(), scale.virtual_range());
        assert!(at.scroll_top <= 9_999_700);
    }

    /// A row's place is the product minus the shift; far away it is parked.
    #[test]
    fn a_far_row_is_parked_outside_the_sizer() {
        assert_eq!(row_top(1_000, 32, 31_000, true), 1_000);
        // Above the viewport by millions of pixels: above the sizer, not scrollable.
        assert_eq!(row_top(5, 32, 80_000_000, true), -64);
        // Below it: the last slot inside the sizer, never past its end.
        assert_eq!(row_top(2_999_999, 32, 0, true), (MAX_SIZER_PX - 32) as i64);
        // The last row at the last scroll position sits in the last slot exactly.
        let squeezed = squeezed_px(3_000_000, 32);
        assert_eq!(
            row_top(2_999_999, 32, squeezed, true),
            (MAX_SIZER_PX - 32) as i64
        );
    }

    /// A fresh assignment fills the free slots in order.
    #[test]
    fn assignment_fills_free_slots() {
        let slots = assign_pool(&[None; 3], None, &[0, 1, 2], 3, 3);
        assert_eq!(slots, [Some(0), Some(1), Some(2)]);
    }

    /// Existing assignments are kept when the row is still in the window.
    #[test]
    fn assignment_keeps_existing_rows() {
        let old = [Some(0), Some(1), Some(2)];
        let slots = assign_pool(&old, None, &[0, 1, 2, 3], 3, 4);
        assert_eq!(slots, [Some(0), Some(1), Some(2)]);
    }

    /// **No frame ever patches the shadow root itself.**
    ///
    /// [`NodeId::ROOT`] is a legal node, so a `SetText` aimed at it replaces
    /// every child the skeleton built — the whole grid disappears, in silence,
    /// and every DOM test times out waiting for a row. That is what an
    /// `Option`-shaped node was used as a sentinel for, once. This test is the
    /// wall that keeps it from happening again: the portable patch tests cannot
    /// see the consequence, because destroying a subtree is a DOM semantic and
    /// they hold no DOM.
    #[test]
    fn no_frame_writes_to_the_shadow_root() {
        for selection in [false, true] {
            let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
            let mut nodes = NodeAllocator::new();
            let mut buffer = PatchBuffer::new();
            let view = build_grid(
                &mut buffer,
                &mut nodes,
                &GridSkeleton {
                    label: None,
                    schema: &schema,
                    pool: 2,
                    texts: &GridTexts::default(),
                    declared: &[],
                    presentation: &Default::default(),
                    selection,
                    column_menu: false,
                    toolbar: false,
                    filter_builder: false,
                    edit_toggle: None,
                    facets: false,
                    search: false,
                    actions: &[],
                    bands: &[],
                },
            );

            let mut state = GridState::new(schema);
            state.set_window(Window::new(0, 2));
            let mut frame = PatchBuffer::new();
            patch_grid(
                &mut frame,
                &view,
                &state,
                &[Some(0), Some(1)],
                ActiveCell::Header { col: 0 },
                &[],
                None,
                DEFAULT_ROW_HEIGHT,
                &GridTexts::default(),
                &crate::formats::Plain,
                Paging::whole(state.total_count()),
                None,
                None,
                None,
                &[],
            );

            for patch in frame.patches() {
                let node = match patch {
                    Patch::SetAttribute { node, .. }
                    | Patch::RemoveAttribute { node, .. }
                    | Patch::SetText { node, .. } => Some(*node),
                    _ => None,
                };
                assert_ne!(
                    node,
                    Some(NodeId::ROOT),
                    "selection={selection}: a frame patched the shadow root ({patch:?})"
                );
            }
        }
    }

    /// Without the attribute nothing of the selection column exists — no cell,
    /// no header, and no place on the keyboard axis. It is opt-in for the same
    /// reason the filter row and the column menu are: a grid that is read
    /// rather than worked with should not carry a control that does nothing
    /// for it, and a reader should not be told there is a column there.
    #[test]
    fn the_selection_column_is_opt_in() {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
        let build = |selection: bool| {
            let mut nodes = NodeAllocator::new();
            let mut buffer = PatchBuffer::new();
            build_grid(
                &mut buffer,
                &mut nodes,
                &GridSkeleton {
                    label: None,
                    schema: &schema,
                    pool: 1,
                    texts: &GridTexts::default(),
                    declared: &[],
                    presentation: &Default::default(),
                    selection,
                    column_menu: false,
                    toolbar: false,
                    filter_builder: false,
                    edit_toggle: None,
                    facets: false,
                    search: false,
                    actions: &[],
                    bands: &[],
                },
            );
            buffer
        };

        let value_of = |buffer: &PatchBuffer, wanted: &str| -> Vec<String> {
            buffer
                .patches()
                .iter()
                .filter_map(|patch| match patch {
                    Patch::SetAttribute { name, value, .. } if name == wanted => {
                        Some(value.clone())
                    }
                    _ => None,
                })
                .collect()
        };

        let without = build(false);
        assert_eq!(value_of(&without, "aria-colcount"), ["2"]);
        assert!(value_of(&without, "data-select").is_empty());
        assert!(!value_of(&without, "role").iter().any(|r| r == "checkbox"));

        let with = build(true);
        assert_eq!(value_of(&with, "aria-colcount"), ["3"]);
        assert_eq!(value_of(&with, "data-select"), ["all", "row"]);
        assert!(value_of(&with, "role").iter().any(|r| r == "checkbox"));
    }

    /// The keyboard axis has the column only when the column is there.
    #[test]
    fn home_stops_at_the_first_schema_column_without_the_selection_column() {
        let at = ActiveCell::Data(CellRef::new(1, 1));
        assert_eq!(
            move_active(at, GridKey::Home, 2, 5, 3, false),
            ActiveCell::Data(CellRef::new(1, 0))
        );
        assert_eq!(
            move_active(at, GridKey::CtrlHome, 2, 5, 3, false),
            ActiveCell::Header { col: 0 }
        );
        // And left from the first column stays put rather than falling off.
        assert_eq!(
            move_active(
                ActiveCell::Data(CellRef::new(1, 0)),
                GridKey::ArrowLeft,
                2,
                5,
                3,
                false,
            ),
            ActiveCell::Data(CellRef::new(1, 0))
        );
    }

    /// The focused row is pinned even when it left the window.
    #[test]
    fn assignment_pins_the_focused_row() {
        let old = [Some(6), Some(20), Some(21), Some(22)];
        let slots = assign_pool(&old, Some(6), &[20, 21, 22, 23], 4, 100);
        assert_eq!(slots[0], Some(6));
        assert!(!slots.contains(&Some(23)));
    }

    /// A far pin does not cost the last row of the result (#309): the window
    /// ends at it, so the row dropped is the one at the top.
    #[test]
    fn a_far_pin_keeps_the_last_row_of_the_result() {
        let old = [Some(3), None, None, None];
        let rows = window_rows(96, 100, 4);
        let slots = assign_pool(&old, Some(3), &rows, 4, 100);
        assert_eq!(slots, [Some(3), Some(97), Some(98), Some(99)]);
    }

    /// Nor the first row, when the pin is far below a window at the start.
    #[test]
    fn a_far_pin_keeps_the_first_row_of_the_result() {
        let old = [Some(50), None, None, None];
        let rows = window_rows(0, 100, 4);
        let slots = assign_pool(&old, Some(50), &rows, 4, 100);
        assert_eq!(slots, [Some(50), Some(0), Some(1), Some(2)]);
    }

    /// A pin inside the window at the end costs nothing.
    #[test]
    fn a_pin_inside_the_window_at_the_end_loses_no_row() {
        let old = [Some(96), Some(97), Some(98), Some(99)];
        let rows = window_rows(96, 100, 4);
        let slots = assign_pool(&old, Some(97), &rows, 4, 100);
        assert_eq!(slots, [Some(96), Some(97), Some(98), Some(99)]);
    }

    /// When nothing is pinned the window fills the pool, dropping the far edge.
    #[test]
    fn assignment_scrolls_without_focus() {
        let old = [Some(0), Some(1), Some(2), Some(3)];
        let slots = assign_pool(&old, None, &[10, 11, 12, 13], 4, 100);
        assert_eq!(slots, [Some(10), Some(11), Some(12), Some(13)]);
    }

    /// `id`, the band `Address` over `street` and `city`, `amount` — with the
    /// selection column and one action column, or bare.
    fn banded_skeleton(bands: &[(String, usize, usize)]) -> (GridNodes, PatchBuffer) {
        let schema = initial_schema(&["id", "street", "city", "amount"].map(str::to_owned));
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        let view = build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 2,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection: true,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[Action {
                    id: "open".to_owned(),
                    label: "Open".to_owned(),
                }],
                bands,
            },
        );
        (view, buffer)
    }

    fn attribute_of(buffer: &PatchBuffer, node: NodeId, wanted: &str) -> Option<String> {
        buffer.patches().iter().rev().find_map(|patch| match patch {
            Patch::SetAttribute {
                node: at,
                name,
                value,
            } if *at == node && name == wanted => Some(value.clone()),
            _ => None,
        })
    }

    fn children_of(buffer: &PatchBuffer, node: NodeId) -> Vec<NodeId> {
        buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::AppendChild { parent, child } if *parent == node => Some(*child),
                _ => None,
            })
            .collect()
    }

    /// Column bands (issue #319): the bands in a first header row, each across
    /// its columns as the header of that group; the columns of a band in the
    /// second row, every other header across both. Each header cell says its
    /// column, and a data cell under a band names its band and its column.
    #[test]
    fn a_banded_header_has_two_rows() {
        let (view, buffer) = banded_skeleton(&[("Address".to_owned(), 1, 2)]);
        let attribute = |node: NodeId, wanted: &str| attribute_of(&buffer, node, wanted);
        let tags = |wanted: &str| {
            buffer
                .patches()
                .iter()
                .filter(|patch| matches!(patch, Patch::CreateElement { tag, .. } if tag == wanted))
                .count()
        };

        assert_eq!(attribute(view.table, "data-bands").as_deref(), Some(""));
        // One `<col>` per column of the table: selection, four, one action.
        assert_eq!((tags("colgroup"), tags("col")), (1, 6));
        assert_eq!(attribute(view.table, "aria-colcount").as_deref(), Some("6"));

        assert_eq!(view.bands.len(), 1);
        let band = &view.bands[0];
        assert_eq!((band.first, band.count), (1, 2));
        for (name, value) in [
            ("part", "band"),
            ("scope", "colgroup"),
            ("colspan", "2"),
            ("id", "og-band-1"),
            ("data-band", "1 2"),
            ("aria-colindex", "3"),
            ("tabindex", "-1"),
        ] {
            assert_eq!(attribute(band.cell, name).as_deref(), Some(value), "{name}");
        }
        assert_eq!(attribute(band.cell, "data-col"), None);

        // The two rows, in the order they are read.
        let header = |col: usize| view.header_cells[col].cell;
        let select_all = view.select_all.expect("the selection header");
        let upper = children_parent(&buffer, select_all).expect("the upper row");
        let lower = children_parent(&buffer, header(1)).expect("the lower row");
        assert_eq!(attribute(upper, "aria-rowindex").as_deref(), Some("1"));
        assert_eq!(attribute(lower, "aria-rowindex").as_deref(), Some("2"));
        assert_eq!(
            children_of(&buffer, upper),
            [
                select_all,
                header(0),
                band.cell,
                header(3),
                view.action_headers[0]
            ]
        );
        assert_eq!(children_of(&buffer, lower), [header(1), header(2)]);

        // A header that is not under a band spans both rows.
        for (cell, colindex) in [
            (select_all, "1"),
            (header(0), "2"),
            (header(3), "5"),
            (view.action_headers[0], "6"),
        ] {
            assert_eq!(attribute(cell, "rowspan").as_deref(), Some("2"));
            assert_eq!(attribute(cell, "aria-colindex").as_deref(), Some(colindex));
        }
        for (col, id, colindex) in [(1, "og-col-1", "3"), (2, "og-col-2", "4")] {
            assert_eq!(attribute(header(col), "rowspan"), None);
            assert_eq!(attribute(header(col), "scope").as_deref(), Some("col"));
            assert_eq!(attribute(header(col), "id").as_deref(), Some(id));
            assert_eq!(
                attribute(header(col), "aria-colindex").as_deref(),
                Some(colindex)
            );
        }

        // The band is part of what a cell's header says.
        for row in &view.rows {
            assert_eq!(attribute(row.cells[0], "headers"), None);
            assert_eq!(
                attribute(row.cells[1], "headers").as_deref(),
                Some("og-band-1 og-col-1")
            );
            assert_eq!(
                attribute(row.cells[2], "headers").as_deref(),
                Some("og-band-1 og-col-2")
            );
            assert_eq!(attribute(row.cells[3], "headers"), None);
        }
    }

    /// The row a header cell was put into.
    fn children_parent(buffer: &PatchBuffer, node: NodeId) -> Option<NodeId> {
        buffer.patches().iter().find_map(|patch| match patch {
            Patch::AppendChild { parent, child } if *child == node => Some(*parent),
            _ => None,
        })
    }

    /// Without a band the header is the one row it always was: no `<col>`, no
    /// span, no `aria-colindex`, no `headers`.
    #[test]
    fn a_header_without_bands_is_one_row() {
        let (view, buffer) = banded_skeleton(&[]);
        assert!(view.bands.is_empty());
        assert_eq!(view.header_rows(), 1);
        for patch in buffer.patches() {
            match patch {
                Patch::CreateElement { tag, .. } => {
                    assert!(tag != "col" && tag != "colgroup", "{tag}");
                }
                Patch::SetAttribute { name, .. } => assert!(
                    ![
                        "rowspan",
                        "colspan",
                        "aria-colindex",
                        "headers",
                        "data-bands",
                        "data-band"
                    ]
                    .contains(&name.as_str()),
                    "{name}"
                ),
                _ => {}
            }
        }
    }

    /// Two header rows count: `aria-rowcount` and every `aria-rowindex` are
    /// one more than under a one-row header, and the band's cell takes the
    /// roving tabindex from any of its columns.
    #[test]
    fn the_rows_count_both_header_rows() {
        let state = {
            let schema = initial_schema(&["id", "street", "city", "amount"].map(str::to_owned));
            let mut state = GridState::new(schema.clone());
            state.set_window(Window::new(0, 2));
            state.apply_result(QueryResult::new(
                schema,
                vec![
                    vec![Value::Utf8("1".to_owned())],
                    vec![Value::Utf8("Main St".to_owned())],
                    vec![Value::Utf8("Bonn".to_owned())],
                    vec![Value::Utf8("5".to_owned())],
                ],
                1,
            ));
            state
        };
        let frame = |bands: &[(String, usize, usize)], active: ActiveCell| {
            let (view, _) = banded_skeleton(bands);
            let slots = assign_pool(&[None, None], None, &window_rows(0, 1, 2), 2, 1);
            let mut buffer = PatchBuffer::new();
            patch_grid(
                &mut buffer,
                &view,
                &state,
                &slots,
                active,
                &[],
                None,
                DEFAULT_ROW_HEIGHT,
                &GridTexts::default(),
                &crate::formats::Plain,
                Paging::whole(state.total_count()),
                None,
                None,
                None,
                &[],
            );
            (view, buffer)
        };
        let banded = [("Address".to_owned(), 1, 2)];

        let (view, buffer) = frame(&banded, ActiveCell::Band { col: 2 });
        assert_eq!(view.header_rows(), 2);
        assert_eq!(
            attribute_of(&buffer, view.table, "aria-rowcount").as_deref(),
            Some("3")
        );
        assert_eq!(
            attribute_of(&buffer, view.rows[0].row, "aria-rowindex").as_deref(),
            Some("3")
        );
        assert_eq!(
            attribute_of(&buffer, view.bands[0].cell, "tabindex").as_deref(),
            Some("0")
        );
        for header in &view.header_cells {
            assert_eq!(
                attribute_of(&buffer, header.cell, "tabindex").as_deref(),
                Some("-1")
            );
        }

        let (view, buffer) = frame(&banded, ActiveCell::Header { col: 2 });
        assert_eq!(
            attribute_of(&buffer, view.bands[0].cell, "tabindex").as_deref(),
            Some("-1")
        );
        assert_eq!(
            attribute_of(&buffer, view.header_cells[2].cell, "tabindex").as_deref(),
            Some("0")
        );

        let (view, buffer) = frame(&[], ActiveCell::Header { col: 0 });
        assert_eq!(
            attribute_of(&buffer, view.table, "aria-rowcount").as_deref(),
            Some("2")
        );
        assert_eq!(
            attribute_of(&buffer, view.rows[0].row, "aria-rowindex").as_deref(),
            Some("2")
        );
    }

    /// The keyboard matrix of a banded header (issue #319). Five columns:
    /// `0` alone, the band A over `1` and `2`, the band B over `3`, `4` alone.
    ///
    /// ```text
    /// | 0 |   A   | B | 4 |
    /// |   | 1 | 2 | 3 |   |
    /// ```
    #[test]
    fn the_keys_cross_a_banded_header() {
        const BANDS: &[(usize, usize)] = &[(1, 2), (3, 1)];
        let go = |from: ActiveCell, key: GridKey, selection: bool| {
            move_banded(from, key, 5, 9, 4, selection, BANDS)
        };
        let header = |col: usize| ActiveCell::Header { col };
        let band = |col: usize| ActiveCell::Band { col };
        let data = |row: u64, col: usize| ActiveCell::Data(CellRef::new(row, col));

        // Up and down: a data cell, its column's header, the band — and back
        // to the column the reader came from.
        assert_eq!(go(data(0, 2), GridKey::ArrowUp, false), header(2));
        assert_eq!(go(header(2), GridKey::ArrowUp, false), band(2));
        assert_eq!(go(band(2), GridKey::ArrowUp, false), band(2));
        assert_eq!(go(band(2), GridKey::ArrowDown, false), header(2));
        assert_eq!(go(header(2), GridKey::ArrowDown, false), data(0, 2));
        // A header across both rows has nothing above it.
        assert_eq!(go(header(0), GridKey::ArrowUp, false), header(0));
        assert_eq!(go(header(0), GridKey::ArrowDown, false), data(0, 0));

        // Sideways in the upper row: band to band, and to the tall headers.
        assert_eq!(go(band(2), GridKey::ArrowRight, false), band(3));
        assert_eq!(go(band(1), GridKey::ArrowRight, false), band(3));
        assert_eq!(go(band(3), GridKey::ArrowRight, false), header(4));
        // Reached sideways, a band leads down to its first column.
        assert_eq!(go(band(3), GridKey::ArrowLeft, false), band(1));
        assert_eq!(go(band(1), GridKey::ArrowDown, false), header(1));
        assert_eq!(go(band(2), GridKey::ArrowLeft, false), header(0));
        assert_eq!(go(band(1), GridKey::Home, false), header(0));
        assert_eq!(go(band(1), GridKey::End, false), header(4));
        assert_eq!(go(band(1), GridKey::Home, true), ActiveCell::SelectAll);

        // Sideways in the lower row: the columns' headers, one by one.
        assert_eq!(go(header(0), GridKey::ArrowRight, false), header(1));
        assert_eq!(go(header(1), GridKey::ArrowRight, false), header(2));
        assert_eq!(go(header(2), GridKey::ArrowRight, false), header(3));
        assert_eq!(go(header(3), GridKey::ArrowRight, false), header(4));
        assert_eq!(go(header(4), GridKey::ArrowRight, false), header(4));
        assert_eq!(go(header(3), GridKey::ArrowLeft, false), header(2));
        assert_eq!(go(header(2), GridKey::Home, false), header(0));
        assert_eq!(go(header(2), GridKey::End, false), header(4));

        // The first cell of the grid is the first of the upper row.
        assert_eq!(go(data(3, 2), GridKey::CtrlHome, false), header(0));
        assert_eq!(
            go(data(3, 2), GridKey::CtrlHome, true),
            ActiveCell::SelectAll
        );
        assert_eq!(
            move_banded(data(3, 2), GridKey::CtrlHome, 5, 9, 4, false, &[(0, 2)]),
            band(0)
        );
        // A band at either end of the row.
        assert_eq!(
            move_banded(band(4), GridKey::ArrowRight, 5, 9, 4, false, &[(3, 2)]),
            band(4)
        );
        assert_eq!(
            move_banded(band(1), GridKey::ArrowLeft, 5, 9, 4, false, &[(0, 2)]),
            band(0)
        );
        assert_eq!(
            move_banded(band(1), GridKey::ArrowLeft, 5, 9, 4, true, &[(0, 2)]),
            ActiveCell::SelectAll
        );

        // The rest is the one-row header's: the last cell, and a viewport down
        // from the column the reader came from.
        assert_eq!(go(band(2), GridKey::CtrlEnd, false), data(8, 4));
        assert_eq!(go(band(2), GridKey::PageDown, false), data(3, 2));
        assert_eq!(go(band(2), GridKey::PageUp, false), band(2));

        // Without a band it is `move_active`, key by key.
        for key in [
            GridKey::ArrowUp,
            GridKey::ArrowDown,
            GridKey::ArrowLeft,
            GridKey::ArrowRight,
            GridKey::Home,
            GridKey::End,
            GridKey::CtrlHome,
            GridKey::CtrlEnd,
            GridKey::PageUp,
            GridKey::PageDown,
        ] {
            for from in [header(0), header(2), data(0, 1), ActiveCell::SelectAll] {
                assert_eq!(
                    move_banded(from, key, 5, 9, 4, true, &[]),
                    move_active(from, key, 5, 9, 4, true),
                    "{from:?} {key:?}"
                );
            }
        }
    }
}
