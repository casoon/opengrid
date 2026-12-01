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

use opengrid_datasource::QueryResult;
use opengrid_grid::{CellRef, GridState, GridStatus, RowKind, Window};
use opengrid_types::{DataType, Field, FieldName, Schema};
use opengrid_web_core::element::{LABEL_ATTRIBUTE, mirror_label};
use opengrid_web_core::patch::{NodeAllocator, NodeId, Patch, PatchBuffer};

use crate::formats::CellFormat;
use crate::shared::{ASCENDING_GLYPH, DESCENDING_GLYPH, FILTER_OPERATORS, element, marker};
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

/// The density a value names, or `normal` for anything else — including absent.
pub fn density_of(raw: Option<&str>) -> &'static (&'static str, u64, u64, &'static str) {
    let wanted = raw.unwrap_or("").trim();
    DENSITIES
        .iter()
        .find(|(name, ..)| *name == wanted)
        .unwrap_or(&DENSITIES[1])
}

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

/// The operators that make sense for a column (plan point 51).
///
/// Until point 23 the grid had no types and offered all eight comparisons for
/// every column — against a number or a date that is a type error, which is why
/// filtering only ever worked on text. Now the column decides:
///
/// * `contains`/`starts_with` are substring tests and belong to `Utf8` alone.
/// * the ordered comparisons apply to every type but `Bool`, which has two
///   values and no order worth offering.
/// * `eq`/`ne` apply everywhere.
/// * `is_null`/`is_not_null` only where the column may actually be null — on a
///   required column they would be a question with a constant answer.
pub fn operators_for(data_type: DataType, nullable: bool) -> Vec<&'static str> {
    let mut operators = Vec::with_capacity(FILTER_OPERATORS.len());
    // A list answers whether it holds a value, holds all of them, or holds none
    // (issue #185); it is not compared as a whole.
    if data_type.is_list() {
        operators.extend(["has", "has_all", "is_empty"]);
        if nullable {
            operators.extend(["is_null", "is_not_null"]);
        }
        return operators;
    }
    if data_type == DataType::Utf8 {
        operators.push("contains");
        operators.push("starts_with");
        operators.push("icontains");
        operators.push("istarts_with");
    }
    operators.push("eq");
    operators.push("ne");
    if data_type != DataType::Bool {
        operators.extend(["gt", "gte", "lt", "lte"]);
    }
    if nullable {
        operators.extend(["is_null", "is_not_null"]);
    }
    operators
}

/// [`operators_for`], for a column that may be a lookup (issue #326): its
/// value is a choice among labels, so it is one of them or it is not — a
/// label has no order the key shares, and no part to look for in the key.
pub fn operators_of(data_type: DataType, nullable: bool, lookup: bool) -> Vec<&'static str> {
    if !lookup {
        return operators_for(data_type, nullable);
    }
    let mut operators = vec!["eq", "ne"];
    if nullable {
        operators.extend(["is_null", "is_not_null"]);
    }
    operators
}

/// Whether an operator needs a value at all.
///
/// `is_null`/`is_not_null` are the two that do not; their value input is
/// disabled rather than ignored, so the control says what it does.
pub fn takes_value(op: &str) -> bool {
    !matches!(op, "is_null" | "is_not_null" | "is_empty")
}

/// What the operator button shows for `op` (issue #96): a sign, since the
/// button is small. It is not read — the button's name says the comparison in
/// words.
pub fn operator_glyph(op: &str) -> &'static str {
    match op {
        "contains" => "\u{2217}",
        "starts_with" => "a\u{2026}",
        "icontains" => "\u{2217}\u{2248}",
        "istarts_with" => "a\u{2026}\u{2248}",
        "eq" => "=",
        "ne" => "\u{2260}",
        "gt" => ">",
        "gte" => "\u{2265}",
        "lt" => "<",
        "lte" => "\u{2264}",
        "is_null" => "\u{2205}",
        "is_not_null" => "!\u{2205}",
        "has" => "\u{220B}",
        "has_all" => "\u{2287}",
        "is_empty" => "[ ]",
        _ => "=",
    }
}

/// The narrowest a column is drawn, whatever width the page or the reader
/// gave it (issue #61): the header's padding (2 × 12 px), two characters of
/// its name, the sort direction and order (about 13 px each) and, with the
/// column menu, its 24 px button and gap. Narrower, the name was cut to
/// nothing.
pub fn header_min_width(column_menu: bool) -> u32 {
    if column_menu { 96 } else { 64 }
}

/// The narrowest a column is drawn while the filter row is shown (issue #62):
/// its group holds an operator and a value, and below this the operator is a
/// bare arrow and the value a sliver. A grid narrower than its columns
/// scrolls sideways instead — for a data table, two-way scrolling is what
/// reflow allows (WCAG 1.4.10).
pub const FILTER_MIN_WIDTH: u32 = 128;

/// The `type` of the value input for a column (plan point 51).
///
/// A date picker for a date, a number spinner for a number, a checkbox for a
/// boolean — the browser then does the parsing, the keyboard support and the
/// locale-correct presentation for free, and an impossible value is harder to
/// type in the first place.
pub fn input_type(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Bool => "checkbox",
        DataType::Int64 | DataType::Float64 | DataType::Decimal { .. } => "number",
        DataType::Date => "date",
        // A timestamp needs a time zone-free local field; the wire form is UTC
        // ISO-8601, which `datetime-local` does not produce — text for now.
        DataType::Timestamp | DataType::Utf8 => "text",
        // A list is typed one element at a time (issue #185).
        DataType::ListUtf8 | DataType::ListInt64 => "text",
    }
}

/// The character a key press types, if it is one that opens the editor on a
/// data cell — the quick entry of a marks sheet: focus a cell, type `3`.
///
/// One printable character (`KeyboardEvent.key` names every other key with a
/// word: `Enter`, `F2`, `ArrowDown`), with neither `Ctrl` nor `Cmd`, which
/// make it a shortcut. `Space` is not one: on a data cell it selects the row
/// (point 35). `Alt` is allowed — on a Mac it is how `@` or `€` are typed.
pub fn typed_character(key: &str, ctrl: bool, meta: bool) -> Option<&str> {
    let mut chars = key.chars();
    let printable = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_control());
    (printable && key != " " && !ctrl && !meta).then_some(key)
}

/// The step attribute that lets a number input accept the column's precision.
///
/// Without it a browser rounds a decimal input to whole numbers, and the value
/// the user typed is not the value that gets filtered.
pub fn input_step(data_type: DataType) -> Option<String> {
    match data_type {
        DataType::Int64 => Some("1".to_owned()),
        DataType::Float64 => Some("any".to_owned()),
        DataType::Decimal { scale, .. } if scale > 0 => {
            Some(format!("0.{}1", "0".repeat(scale as usize - 1)))
        }
        DataType::Decimal { .. } => Some("1".to_owned()),
        _ => None,
    }
}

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

/// Reads `page-size`; absent, empty or unusable means "do not page".
pub fn parse_page_size(raw: Option<&str>) -> Option<u64> {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|size| *size > 0)
}

/// What the rendered area covers.
///
/// While virtualizing it is the whole result (`base = 0`), so the sizer spans
/// every row and the window slides inside it. While paging it is **one page**:
/// the sizer is the page, `aria-rowcount` counts the page, and a row's position
/// is relative to it — a screen reader reads what is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paging {
    /// The first logical row of the rendered area.
    pub base: u64,
    /// How many rows the rendered area holds.
    pub rows: u64,
    /// The page size while paging; `None` while virtualizing.
    pub size: Option<u64>,
    /// Pixels the rows sit higher than `row * row_height` in the sizer: 0
    /// unless the result is taller than [`MAX_SIZER_PX`] (see [`ScrollScale`]).
    pub shift: u64,
}

impl Paging {
    /// The whole result, as the virtualizing grid renders it.
    pub const fn whole(total_count: u64) -> Self {
        Self {
            base: 0,
            rows: total_count,
            size: None,
            shift: 0,
        }
    }

    /// The same area with its rows lifted by `shift` pixels.
    pub const fn shifted(self, shift: u64) -> Self {
        Self { shift, ..self }
    }

    /// One page of `size` rows out of `total_count`, `page` counted from 0.
    pub fn page(page: u64, size: u64, total_count: u64) -> Self {
        let base = page.saturating_mul(size).min(total_count);
        Self {
            base,
            rows: (total_count - base).min(size),
            size: Some(size),
            shift: 0,
        }
    }

    /// The 0-based page currently rendered.
    pub fn index(&self) -> u64 {
        match self.size {
            Some(size) if size > 0 => self.base / size,
            _ => 0,
        }
    }

    /// How many pages `total_count` rows make at this size.
    pub fn count(total_count: u64, size: u64) -> u64 {
        if size == 0 {
            return 1;
        }
        total_count.div_ceil(size).max(1)
    }
}

/// Which cell owns the roving tabindex.
///
/// A header cell is addressed by its column alone; the logical data model has no
/// header row, so it cannot be a [`CellRef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveCell {
    /// The `<th>` above the selection column (point 61).
    ///
    /// Its own variant rather than `Header { col: 0 }` with everything shifted:
    /// `col` means **schema column** everywhere else in this crate — formats,
    /// presentation, filters and every `data-col` in the DOM key on it. Making
    /// it mean "position in the row" instead would have renumbered all of them
    /// to save two variants.
    SelectAll,
    /// The `<td>` of a row's selection column.
    Select {
        /// Logical row in the whole result.
        row: u64,
    },
    /// A `<th>` of the header row.
    Header {
        /// Column index into the schema.
        col: usize,
    },
    /// The `<th>` of a column band (issue #319), in the row above the
    /// columns' own headers.
    Band {
        /// A column of the band: the one the reader came up from, so `↓` goes
        /// back to it. Every column of a band names the same cell.
        col: usize,
    },
    /// A `<td>` of a data row.
    Data(CellRef),
}

impl ActiveCell {
    /// The logical data cell, or `None` for a header or selection cell.
    pub const fn data(self) -> Option<CellRef> {
        match self {
            Self::SelectAll | Self::Select { .. } | Self::Header { .. } | Self::Band { .. } => None,
            Self::Data(cell) => Some(cell),
        }
    }

    /// The logical row this cell belongs to, header rows excluded.
    pub const fn row(self) -> Option<u64> {
        match self {
            Self::SelectAll | Self::Header { .. } | Self::Band { .. } => None,
            Self::Select { row } => Some(row),
            Self::Data(cell) => Some(cell.row),
        }
    }
}

/// A key the grid handles (decoded from a `keydown` in the element).
///
/// The matrix is the one from plan/spezifikation/09-accessibility.md §Tastatur im
/// Grid Mode. `Tab`/`Shift+Tab` are deliberately absent: the roving tabindex lets
/// the browser move out of the grid on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridKey {
    /// One row up.
    ArrowUp,
    /// One row down.
    ArrowDown,
    /// One column left.
    ArrowLeft,
    /// One column right.
    ArrowRight,
    /// First column of the current row.
    Home,
    /// Last column of the current row.
    End,
    /// First cell of the grid.
    CtrlHome,
    /// Last cell of the grid.
    CtrlEnd,
    /// One viewport up.
    PageUp,
    /// One viewport down.
    PageDown,
}

/// The nodes [`build_grid`] creates and [`patch_grid`] updates.
///
/// The whole grid tree is built once; the ids stay valid because the element
/// keeps the [`Dom`](opengrid_web_core::renderer::Dom) that created them. Every
/// later frame patches these nodes instead of rebuilding the table, which is what
/// makes row recycling (and focus survival) possible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridNodes {
    /// The type-agnostic filter row above the table (`part="filter"`).
    pub filter: FilterNodes,
    /// The `role="status"` line, in the footer below the rows (`part="status"`).
    pub status: NodeId,
    /// Where the queries ran, beside the status line (issue #33); not live.
    pub source: NodeId,
    /// How the focused cell is edited, or that editing is locked (issue #523);
    /// not live (`part="edit-hint"`).
    pub edit_hint: NodeId,
    /// Where the focus is, or a range's size and sums (issue #525); not live
    /// (`part="position"`).
    pub position: NodeId,
    /// The scrollable viewport (`overflow-y: auto`) inside the shadow root.
    pub viewport: NodeId,
    /// The table's `<tbody>`, used as the sizer (`height = total * row_height`).
    pub tbody: NodeId,
    /// The `<table role="grid">`.
    pub table: NodeId,
    /// The `<th>` above the selection column, when the column is shown.
    ///
    /// `Option`, not a sentinel node: [`NodeId::ROOT`] is a **legal** node, and
    /// a patch aimed at it replaces the whole shadow tree. That is not a
    /// theoretical objection — it is what happened.
    pub select_all: Option<NodeId>,
    /// The mark inside it, whose text is the checkbox glyph.
    pub select_all_mark: Option<NodeId>,
    /// The header cells, one per column.
    pub header_cells: Vec<GridHeaderNodes>,
    /// The band cells of the row above them (issue #319); empty in a grid
    /// without bands, whose header is one row.
    pub bands: Vec<BandNodes>,
    /// The `<th>` of each action column, after the data columns (issue #189).
    pub action_headers: Vec<NodeId>,
    /// The recycled pool: one entry per slot.
    pub rows: Vec<GridRowNodes>,
    /// The paging controls below the table (`part="pager"`), hidden while the
    /// grid virtualizes (plan point 38).
    pub pager: PagerNodes,
    /// One checkbox per declared column (`part="columns"`, plan point 36).
    pub columns: ColumnsNodes,
    /// The empty state (point 68).
    pub empty: NodeId,
}

/// The column-visibility controls.
///
/// Ordinary checkboxes in a labelled group, **outside** `role="grid"`: hiding a
/// column has to be undoable, and a list of checkboxes is the way back that a
/// keyboard and a screen reader both already know. A menu would have to invent
/// one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnsNodes {
    /// The disclosure button that opens the list.
    pub toggle: NodeId,
    pub container: NodeId,
    /// `(checkbox, column name)` in the order the `columns` attribute declares.
    pub boxes: Vec<(NodeId, String)>,
}

/// The paging controls: four buttons and the label that says where you are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagerNodes {
    /// The `role="group"` holding them, **outside** `role="grid"` — like the
    /// filter row, so the grid's roving tabindex is untouched.
    pub container: NodeId,
    pub first: NodeId,
    pub previous: NodeId,
    pub next: NodeId,
    pub last: NodeId,
    /// „Page 3 of 12" — where the reader is, in words.
    pub label: NodeId,
}

/// The header cell of one column band (issue #319).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandNodes {
    /// The `<th scope="colgroup">`.
    pub cell: NodeId,
    /// The first column under it, as an index into the schema.
    pub first: usize,
    /// How many columns it spans.
    pub count: usize,
}

/// The nodes of one header cell: the `<th>` and its visible multi-sort index.
///
/// The column name lives in a static child `<span>`; the index `<span>` is
/// `aria-hidden`, so showing it never changes the header's accessible name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridHeaderNodes {
    /// The `<th scope="col">`.
    pub cell: NodeId,
    /// The `<span>` carrying the sort direction glyph (empty when unsorted).
    pub direction: NodeId,
    /// The `<span>` carrying the multi-sort order (empty for a single sort).
    pub index: NodeId,
}

/// The nodes of the filter row (plan point 18).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterNodes {
    /// The row container (`part="filter"`).
    pub container: NodeId,
    /// The "Clear" button (`part="filter-clear"`).
    pub clear: NodeId,
    /// One field per column: an operator button inside a value `input`.
    pub columns: Vec<FilterColumnNodes>,
}

/// The controls of one column's filter field (issue #96).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterColumnNodes {
    /// The operator button inside the field. It opens a menu of the
    /// comparisons the column's type allows; which those are is written onto
    /// it per frame (`data-ops`), because the type only arrives with the first
    /// result (point 23). The chosen one is its `data-op`.
    pub operator: NodeId,
    /// The value `<input>`; hidden for a boolean column.
    pub input: NodeId,
    /// The value `<select>` of a boolean column — *any*, *yes*, *no*
    /// (issue #60) — or of a lookup column: *any* and the labels
    /// (issue #326). Hidden for every other column.
    pub choice: NodeId,
    /// Whether the choice lists a lookup's labels. Known when the skeleton is
    /// built: a new presentation is a new skeleton.
    pub lookup: bool,
    /// The places of a column that stores its value × 10^scale (issue #537):
    /// its input is typed and read as the scaled number. Known when the
    /// skeleton is built, like `lookup`.
    pub scale: Option<u8>,
}

/// The nodes of one recycled pool row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridRowNodes {
    /// The `<tr>`.
    pub row: NodeId,
    /// The `<td>` of the selection column, when the column is shown.
    pub select: Option<NodeId>,
    /// The mark inside it.
    pub select_mark: Option<NodeId>,
    /// The `<td>`s, one per column.
    pub cells: Vec<NodeId>,
    /// The `<td>` of each action column and the button inside it (issue #189).
    pub actions: Vec<(NodeId, NodeId)>,
}

impl GridNodes {
    /// The pool size (number of recycled row slots).
    pub fn pool(&self) -> usize {
        self.rows.len()
    }

    /// How many rows the header has: two with column bands (issue #319), one
    /// without. `aria-rowcount` and every `aria-rowindex` count them.
    pub fn header_rows(&self) -> u64 {
        if self.bands.is_empty() { 1 } else { 2 }
    }
}

/// Splits the `columns` attribute into field names (same rule as table mode).
pub fn parse_columns(raw: Option<&str>) -> Vec<String> {
    crate::table::parse_columns(raw)
}

/// The pool size from the `window-size` attribute, or [`DEFAULT_POOL_SIZE`].
///
/// A missing, non-numeric or zero value falls back to the default, so a typo
/// never turns into a zero-row pool.
pub fn parse_window_size(raw: Option<&str>) -> u64 {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|size| *size > 0)
        .unwrap_or(DEFAULT_POOL_SIZE)
}

/// The row height from a computed CSS value, or [`DEFAULT_ROW_HEIGHT`].
///
/// Accepts a `<number>px` value (e.g. `48px`); anything else — absent, a
/// different unit, or zero — falls back to the default, so the window math
/// always has a positive, well-defined height. A fractional length (`40.5px`)
/// is rounded **up** to the next whole pixel: the window math is in whole
/// pixels, and rounding up leaves rows the page drew 40.5px high a gap of half
/// a pixel instead of an overlap.
pub fn parse_row_height(raw: &str) -> u64 {
    raw.trim()
        .strip_suffix("px")
        .and_then(|number| number.trim().parse::<f64>().ok())
        .filter(|height| height.is_finite() && *height > 0.0)
        .map(|height| height.ceil() as u64)
        .unwrap_or(DEFAULT_ROW_HEIGHT)
}

/// The display schema for the initial render, before the first result arrives.
///
/// All fields are [`DataType::Utf8`] — the display schema decision documented on
/// the module. Names that are not valid identifiers are skipped; the result
/// schema replaces this one on the first [`GridState::apply_result`].
#[cfg(test)]
pub fn initial_schema(columns: &[String]) -> Schema {
    known_schema(columns, &std::collections::BTreeMap::new())
}

/// The schema of `columns` as far as it is known (plan point 88): a column a
/// result has already typed keeps that type across a rebuild, the rest are
/// display text until a result says otherwise.
///
/// Without this a rebuild — applying a view, showing a column — fell back to
/// all text, and a view's `qty ≥ 2` went out as the string `"2"`.
pub fn known_schema(
    columns: &[String],
    known: &std::collections::BTreeMap<String, Field>,
) -> Schema {
    let fields = columns
        .iter()
        .filter_map(|name| match known.get(name) {
            Some(field) => Some(field.clone()),
            None => FieldName::new(name.as_str())
                .ok()
                .map(|name| Field::new(name, DataType::Utf8)),
        })
        .collect();
    Schema::new(fields)
}

pub use opengrid_grid::filter_row::{FilterEntry, FilterOp, filter_expr, literal};

/// The text of the status line for a status (plan point 41).
///
/// One sentence per state, from the component's [`GridTexts`] (point 48), so the
/// page decides the wording and the language. It is both what the user reads and
/// what the `aria-live` region announces, so it names a cause instead of a code:
/// the [`GridStatus::Error`] message is already the user-facing sentence
/// ([`GridTexts::error`] builds it).
pub fn status_text(texts: &GridTexts, status: &GridStatus, total_count: u64) -> String {
    match status {
        GridStatus::Loading => texts.loading.clone(),
        GridStatus::Ready => texts.matches(total_count),
        GridStatus::Empty => texts.empty.clone(),
        GridStatus::Error(message) => message.clone(),
    }
}

/// The status line, including the notice that a selection was dropped.
///
/// The notice rides along with the result that replaced the rows instead of
/// getting a live region of its own — point 41 left the grid exactly **one**,
/// and two would talk over each other.
pub fn status_line(texts: &GridTexts, state: &opengrid_grid::GridState) -> String {
    status_line_counting(texts, state, state.total_count())
}

/// [`status_line`] with the number of matches given rather than read — under
/// grouping (point 62) the state counts display positions, and those include
/// the group headers.
pub fn status_line_counting(
    texts: &GridTexts,
    state: &opengrid_grid::GridState,
    matches: u64,
) -> String {
    let mut text = status_text(texts, state.status(), matches);
    if state.announce_selection_cleared() {
        text = format!("{text} · {}", texts.selection_cleared);
    }
    // A column operation rides along with the result line, in the one live
    // region the grid has (points 36 and 41).
    if let Some(notice) = state.notice() {
        text = format!("{text} · {notice}");
    }
    text
}

/// The `data-state` token of the status line, for styling (`::part(status)`).
pub fn status_state(status: &GridStatus) -> &'static str {
    match status {
        GridStatus::Loading => "loading",
        GridStatus::Ready => "ready",
        GridStatus::Empty => "empty",
        GridStatus::Error(_) => "error",
    }
}

pub use opengrid_grid::view_query::{query_json, tree_query_json, view_query_json};

/// Parses a result in the wire form of point 23 into a [`QueryResult`].
///
/// The reading itself lives in [`opengrid_datasource::wire`], because server and
/// client must read the same bytes the same way. What this adds is the grid's
/// error type: a malformed result is a message the status line can show, not a
/// panic.
///
/// Since point 23 the values arrive **typed** — a decimal is a decimal, not its
/// display text — which is what makes typed filters (point 51) possible.
pub fn parse_result(result_json: &str) -> Result<QueryResult, String> {
    opengrid_datasource::wire::result_from_json(result_json)
        .map_err(|error| error.message().to_owned())
}

/// Reads a result in the binary form (E35) — the answer of the engine's
/// `execute_columns` or of a server asked with `Accept` — into the same
/// [`QueryResult`] as [`parse_result`]. No text per cell on the way.
pub fn parse_result_bytes(bytes: &[u8]) -> Result<QueryResult, String> {
    crate::shared::result_from_bytes(bytes)
}

/// The first logical row visible at `scroll_top`.
///
/// With rows at `r * row_height` and a sticky header, the row whose top is at or
/// below the scroll offset is `scroll_top / row_height`. Past [`MAX_SIZER_PX`]
/// the argument is the *virtual* top, `scroll_top + shift` (see [`ScrollScale`]).
pub const fn visible_start(scroll_top: u64, row_height: u64) -> u64 {
    scroll_top / row_height
}

/// The tallest sizer the grid asks a browser for, in pixels.
///
/// A browser caps the height of an element: measured, Chromium 153 and WebKit
/// 26.6 stop at 33 554 428 px, Firefox at about 17.9 million. 10 million leaves
/// 40 % headroom below the lowest, and stays under 2^24, so every pixel offset
/// written into a `translateY` is an exact `f32` in the compositor. It is
/// 312 500 rows at 32 px. A result whose rows need more is scrolled through a
/// [`ScrollScale`]; one that needs less is drawn exactly as before.
pub const MAX_SIZER_PX: u64 = 10_000_000;

/// The sizer's height: the rows' height, never more than [`MAX_SIZER_PX`].
pub fn sizer_height(rows: u64, row_height: u64) -> u64 {
    rows.saturating_mul(row_height).min(MAX_SIZER_PX)
}

/// How many pixels `rows` rows of `row_height` are taller than the sizer may be.
pub fn squeezed_px(rows: u64, row_height: u64) -> u64 {
    rows.saturating_mul(row_height).saturating_sub(MAX_SIZER_PX)
}

/// Whether `rows` rows of `row_height` need more than [`MAX_SIZER_PX`].
pub fn is_capped(rows: u64, row_height: u64) -> bool {
    squeezed_px(rows, row_height) > 0
}

/// The rows whose detail panel is open, as `(row, height in px)` sorted by row
/// (issue #318). A panel is one more `row` under its master, `height` tall, and
/// every row after it sits that much lower — and one `aria-rowindex` later.
pub type Panels = [(u64, u64)];

/// The pixels of the panels that stand above `row` (the row's own is below it).
pub fn panel_px_before(panels: &Panels, row: u64) -> u64 {
    panels
        .iter()
        .take_while(|(open, _)| *open < row)
        .map(|(_, px)| px)
        .sum()
}

/// How many panels stand above `row`.
pub fn panels_before(panels: &Panels, row: u64) -> u64 {
    panels.iter().take_while(|(open, _)| *open < row).count() as u64
}

/// The row at the pixel `y` of the sizer, panels counted: [`visible_start`] when
/// there are none. Inside a panel it is the panel's master, so the window keeps
/// the row the panel belongs to.
pub fn row_at(panels: &Panels, row_height: u64, y: u64) -> u64 {
    let mut above = 0;
    for (row, px) in panels {
        let end = (row + 1).saturating_mul(row_height).saturating_add(above);
        if y < end {
            break;
        }
        if y < end.saturating_add(*px) {
            return *row;
        }
        above = above.saturating_add(*px);
    }
    visible_start(y.saturating_sub(above), row_height)
}

/// The row `row`'s offset in the sizer: `row * row_height - shift`.
///
/// Unscaled (`capped` false, `shift` 0) it is the product, as it always was.
/// Capped, a row whose place would lie outside the sizer — the focused row,
/// pinned while the reader scrolled far away from it — is parked two rows above
/// the sizer (or at its last slot). There it is clipped or under the sticky
/// header, and it does not stretch the scroll area: a place at millions of
/// pixels would, in Firefox even upwards (measured: a row parked at -10 000 000
/// px halved the scroll height, which then ended at row 2 967 129 of 3 000 000).
pub fn row_top(row: u64, row_height: u64, shift: u64, capped: bool) -> i64 {
    let top = i128::from(row) * i128::from(row_height) - i128::from(shift);
    if !capped {
        return top as i64;
    }
    let last_slot = i128::from(MAX_SIZER_PX.saturating_sub(row_height));
    top.clamp(-2 * i128::from(row_height), last_slot) as i64
}

/// Where a scrolled viewport stands once a [`ScrollScale`] has read it: the
/// browser's `scrollTop` and the pixels the rows are shifted by. The virtual
/// position — what [`visible_start`] divides — is their sum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub scroll_top: u64,
    pub shift: u64,
}

impl Placement {
    /// The scroll position in the unsqueezed result, in pixels.
    pub const fn virtual_top(self) -> u64 {
        self.scroll_top + self.shift
    }
}

/// How a result taller than [`MAX_SIZER_PX`] is scrolled (issue #284).
///
/// The sizer is `MAX_SIZER_PX` high, the result `squeezed` pixels higher. A
/// row sits at `row * row_height - shift` in the sizer and the first visible row
/// comes from the *virtual* top, `scrollTop + shift`. Two maps keep the scroll
/// bar and the wheel both honest:
///
/// * **Coarse.** A scroll that moved by more than a scroll bar's thumb can
///   ([`Self::jump`]) maps proportionally, `virtual = scrollTop * (max + squeezed) / max`,
///   so the thumb says where in the result the reader is. `scrollTop` 0 is row 0
///   and `scrollTop` = max is the last row at the bottom edge, to the pixel.
/// * **Fine.** Anything smaller — a wheel notch, a touch drag, `PageDown`, an arrow
///   key — moves the virtual position by as many pixels as the browser moved
///   `scrollTop`: a notch is a few rows, not thousands. The shift stays.
///   Within [`Self::margin`] of either end of the scroll range the scroll position is put
///   back to the proportional place of the virtual one (the shift absorbs the
///   difference, so the rows do not move on screen), which is what lets the
///   wheel run into row 0 and the last row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollScale {
    /// `scrollHeight - clientHeight` of the viewport.
    max_scroll: u64,
    /// How many pixels the rows are taller than the sizer.
    squeezed: u64,
    client_height: u64,
}

impl ScrollScale {
    /// The scale for `rows` rows of `row_height`, or `None` while they fit the
    /// sizer or the viewport has no scroll range (not laid out).
    pub fn new(rows: u64, row_height: u64, max_scroll: u64, client_height: u64) -> Option<Self> {
        let squeezed = squeezed_px(rows, row_height);
        (squeezed > 0 && max_scroll > 0).then_some(Self {
            max_scroll,
            squeezed,
            client_height,
        })
    }

    /// The virtual scroll range: the last position the rows can be scrolled to.
    pub const fn virtual_range(&self) -> u64 {
        self.max_scroll + self.squeezed
    }

    /// A scroll that moved further than this is a drag of the thumb: the least
    /// the thumb can move is `max_scroll / client_height` pixels.
    pub fn jump(&self) -> u64 {
        (self.max_scroll / (2 * self.client_height.max(1))).max(4 * self.client_height)
    }

    /// A row this close to the virtual top, in pixels, is reached by the
    /// browser's own scrolling (`scrollIntoView`); a further one needs the
    /// position placed first.
    pub fn near(&self) -> u64 {
        4 * self.client_height
    }

    /// The distance from either end of the scroll range within which the scroll
    /// position follows the virtual one.
    pub fn margin(&self) -> u64 {
        (2 * self.client_height).max(1000)
    }

    /// The virtual position the proportional map gives `scroll_top`.
    pub fn coarse(&self, scroll_top: u64) -> u64 {
        let scroll_top = u128::from(scroll_top.min(self.max_scroll));
        (scroll_top * u128::from(self.virtual_range()) / u128::from(self.max_scroll)) as u64
    }

    /// The inverse of [`Self::coarse`]: `scroll_top_of(coarse(s)) == s`.
    pub fn scroll_top_of(&self, virtual_top: u64) -> u64 {
        let virtual_top = u128::from(virtual_top.min(self.virtual_range()));
        let range = u128::from(self.virtual_range());
        (virtual_top * u128::from(self.max_scroll)).div_ceil(range) as u64
    }

    /// The placement that shows `virtual_top` with the scroll position at its
    /// proportional place.
    pub fn place_virtual(&self, virtual_top: u64) -> Placement {
        let virtual_top = virtual_top.min(self.virtual_range());
        let scroll_top = self.scroll_top_of(virtual_top);
        Placement {
            scroll_top,
            shift: virtual_top - scroll_top,
        }
    }

    /// The placement after the viewport scrolled to `scroll_top` from
    /// `previous`. When the answer's `scroll_top` differs, the caller sets it.
    pub fn place(&self, previous: Placement, scroll_top: u64) -> Placement {
        if scroll_top == 0 {
            return Placement::default();
        }
        if scroll_top >= self.max_scroll {
            return Placement {
                scroll_top,
                shift: self.squeezed,
            };
        }
        if scroll_top.abs_diff(previous.scroll_top) > self.jump() {
            return Placement {
                scroll_top,
                shift: self.coarse(scroll_top) - scroll_top,
            };
        }
        let margin = self.margin();
        if scroll_top < margin || scroll_top + margin > self.max_scroll {
            return self.place_virtual(scroll_top + previous.shift);
        }
        Placement {
            scroll_top,
            shift: previous.shift.min(self.squeezed),
        }
    }
}

/// The window start for a visible row, keeping [`OVERSCAN`] rows above it.
///
/// Clamped to `[0, total_count - pool]` so the last window ends at the last row
/// and never runs past the result.
pub fn window_offset(visible_start: u64, total_count: u64, pool: u64) -> u64 {
    window_offset_for_row(visible_start, total_count, pool)
}

/// The window start that contains `row`, keeping [`OVERSCAN`] rows above it and
/// clamped so the window stays inside `[0, total_count)`.
///
/// `lead` shrinks with a small pool so the row is always inside the window even
/// when the pool is shorter than the overscan.
pub fn window_offset_for_row(row: u64, total_count: u64, pool: u64) -> u64 {
    let max_offset = total_count.saturating_sub(pool);
    let lead = OVERSCAN.min(pool.saturating_sub(1));
    row.saturating_sub(lead).min(max_offset)
}

/// Keeps a window offset inside `[0, total_count - pool]`.
///
/// For an offset that already is a window start, when the list under it got
/// shorter: unlike [`window_offset_for_row`] it takes no [`OVERSCAN`] lead off,
/// so a start that fits stays where it is.
pub fn clamp_window_offset(offset: u64, total_count: u64, pool: u64) -> u64 {
    offset.min(total_count.saturating_sub(pool))
}

/// The logical rows of a window, hidded by `total_count`.
pub fn window_rows(offset: u64, total_count: u64, pool: u64) -> Vec<u64> {
    let end = offset.saturating_add(pool).min(total_count);
    (offset..end).collect()
}

/// Assigns logical rows to pool slots, **pinning the focused row**.
///
/// Rules (point 17):
///
/// * A slot whose row is still inside `rows` keeps it, so scrolling reuses the
///   same node for the same logical row where possible.
/// * The slot that already holds `focus` always keeps it — even when the row
///   left the window — so the focused DOM node is never reassigned and focus
///   survives scrolling.
/// * Remaining rows fill the free slots in order. If the pinned row leaves no
///   room for the whole window, one window row is dropped from the edge farthest
///   from the focus (still invisible thanks to the overscan) — but never the first
///   or the last row of the result (`total`), which a window that reaches it must
///   draw (#309).
pub fn assign_pool(
    old: &[Option<u64>],
    focus: Option<u64>,
    rows: &[u64],
    pool: usize,
    total: u64,
) -> Vec<Option<u64>> {
    use std::collections::HashSet;

    let row_set: HashSet<u64> = rows.iter().copied().collect();
    let mut new = vec![None; pool];
    for (slot, current) in old.iter().enumerate().take(pool) {
        if let Some(row) = current
            && (row_set.contains(row) || Some(*row) == focus)
        {
            new[slot] = Some(*row);
        }
    }

    let pinned = new.iter().filter(|slot| slot.is_some()).count();
    let capacity = pool.saturating_sub(pinned);
    let mut to_place: Vec<u64> = rows
        .iter()
        .copied()
        .filter(|row| !new.contains(&Some(*row)))
        .collect();
    if to_place.len() > capacity {
        let drop = to_place.len() - capacity;
        // The focus is below the window when it scrolls down past it: drop the
        // rows at the top (smallest), otherwise drop the bottom (largest).
        // A window that ends at the last row keeps it, one that starts at row 0
        // keeps that: the edge that is not an end of the result is the one to drop.
        let at_start = rows.first() == Some(&0);
        let at_end = rows.last().is_some_and(|last| last + 1 == total);
        let focus_below = focus
            .map(|focus| rows.last().is_none_or(|last| focus > *last))
            .unwrap_or(false);
        let drop_top = match (at_start, at_end) {
            (false, true) => true,
            (true, false) => false,
            _ => focus_below,
        };
        if drop_top {
            to_place.drain(0..drop);
        } else {
            let keep = to_place.len() - drop;
            to_place.truncate(keep);
        }
    }

    let mut free: Vec<usize> = (0..pool).filter(|slot| new[*slot].is_none()).collect();
    free.reverse();
    for row in to_place {
        if let Some(slot) = free.pop() {
            new[slot] = Some(row);
        }
    }
    new
}

/// The active cell after pressing `key`, before any reload.
///
/// Movement is clamped as plan/spezifikation/09-accessibility.md §Tastatur im
/// Grid Mode asks: arrows stay inside the columns and the whole result, `Home`/
/// `End` stay on the row, the page keys move by `viewport_rows` and
/// `Ctrl+Home`/`Ctrl+End` jump to the first/last cell of the whole result. The
/// caller derives from the answer whether the window has to be reloaded and, if
/// so, to which offset.
pub fn move_active(
    active: ActiveCell,
    key: GridKey,
    ncols: usize,
    total_count: u64,
    viewport_rows: u64,
    selection: bool,
) -> ActiveCell {
    if ncols == 0 {
        return active;
    }
    let last_row = total_count.saturating_sub(1);

    // One axis for the whole row, so the selection column is a place rather
    // than a special case in every arm: `-1` is the selection cell, `0..ncols`
    // are the schema columns (point 61). Without the column the axis simply
    // starts at 0, and nothing else in here changes.
    const SELECT: isize = -1;
    let first_col = if selection { SELECT } else { 0 };
    let last_col = ncols as isize - 1;
    let clamp = |col: isize| col.clamp(first_col, last_col);

    let column_of = |cell: ActiveCell| -> isize {
        match cell {
            ActiveCell::SelectAll | ActiveCell::Select { .. } => SELECT,
            // A band counts as the header of its column here; its own moves are
            // [`move_banded`]'s.
            ActiveCell::Header { col } | ActiveCell::Band { col } => col as isize,
            ActiveCell::Data(reference) => reference.col as isize,
        }
    };
    let header = |col: isize| match clamp(col) {
        SELECT => ActiveCell::SelectAll,
        col => ActiveCell::Header { col: col as usize },
    };
    let data = |row: u64, col: isize| match clamp(col) {
        SELECT => ActiveCell::Select {
            row: row.min(last_row),
        },
        col => ActiveCell::Data(CellRef::new(row.min(last_row), col as usize)),
    };
    let is_header = matches!(
        active,
        ActiveCell::SelectAll | ActiveCell::Header { .. } | ActiveCell::Band { .. }
    );
    let row = active.row().unwrap_or(0);
    let col = column_of(active);

    match key {
        GridKey::ArrowUp => {
            if is_header {
                active
            } else if row == 0 {
                header(col)
            } else {
                data(row - 1, col)
            }
        }
        GridKey::ArrowDown => {
            if is_header {
                if total_count == 0 {
                    active
                } else {
                    data(0, col)
                }
            } else {
                data(row + 1, col)
            }
        }
        GridKey::ArrowLeft => {
            if is_header {
                header(col - 1)
            } else {
                data(row, col - 1)
            }
        }
        GridKey::ArrowRight => {
            if is_header {
                header(col + 1)
            } else {
                data(row, col + 1)
            }
        }
        // `Home` is the start of the row, and since point 61 that is the
        // selection cell — the same place the eye starts.
        GridKey::Home => {
            if is_header {
                header(first_col)
            } else {
                data(row, first_col)
            }
        }
        GridKey::End => {
            if is_header {
                header(last_col)
            } else {
                data(row, last_col)
            }
        }
        GridKey::CtrlHome => header(first_col),
        GridKey::CtrlEnd => {
            if total_count == 0 {
                header(last_col)
            } else {
                data(last_row, last_col)
            }
        }
        GridKey::PageUp => {
            if is_header {
                active
            } else {
                data(row.saturating_sub(viewport_rows), col)
            }
        }
        GridKey::PageDown => {
            if is_header {
                if total_count == 0 {
                    active
                } else {
                    data(viewport_rows.saturating_sub(1), col)
                }
            } else {
                data(row.saturating_add(viewport_rows), col)
            }
        }
    }
}

/// [`move_active`] in a grid with column bands (issue #319), whose header has
/// two rows: the bands above, the columns below. `bands` are the bands as
/// `(first column, how many)`.
///
/// A band's cell spans its columns, and the header of a column without a band
/// spans both rows. The moves that differ from the one-row header:
///
/// * `↑` on the header of a column in a band goes to the band; `↓` on a band
///   goes back to the column the reader came from — to the band's first
///   column when it was reached sideways. `↑` on a band stays.
/// * `←`/`→` on a band go to what stands beside it in the upper row — the next
///   band, or the header of a column without one — and `Home`/`End` to that
///   row's ends.
/// * `Ctrl`+`Home` is the first cell of the upper row.
///
/// Everything else is [`move_active`]: `←`/`→`/`Home`/`End` on a column's
/// header walk the columns' headers, a band's or not, and `↑` from the first
/// data row reaches the column's own header.
pub fn move_banded(
    active: ActiveCell,
    key: GridKey,
    ncols: usize,
    total_count: u64,
    viewport_rows: u64,
    selection: bool,
    bands: &[(usize, usize)],
) -> ActiveCell {
    let band_of = |col: usize| {
        bands
            .iter()
            .copied()
            .find(|(first, count)| (*first..first + count).contains(&col))
    };
    // The cell of the upper row above a column. A band reached sideways
    // leads down to its first column.
    let upper = |col: usize| match band_of(col) {
        Some((first, _)) => ActiveCell::Band { col: first },
        None => ActiveCell::Header { col },
    };
    let first = if selection {
        ActiveCell::SelectAll
    } else {
        upper(0)
    };
    let plain =
        |from: ActiveCell| move_active(from, key, ncols, total_count, viewport_rows, selection);
    if ncols == 0 {
        return active;
    }
    match (active, key) {
        (_, GridKey::CtrlHome) => first,
        (ActiveCell::Header { col }, GridKey::ArrowUp) if band_of(col).is_some() => {
            ActiveCell::Band { col }
        }
        (ActiveCell::Band { col }, _) => {
            let Some((start, count)) = band_of(col) else {
                return plain(ActiveCell::Header { col });
            };
            match key {
                GridKey::ArrowUp | GridKey::PageUp => active,
                GridKey::ArrowDown => ActiveCell::Header { col },
                GridKey::ArrowLeft if start == 0 => first,
                GridKey::ArrowLeft => upper(start - 1),
                GridKey::ArrowRight if start + count >= ncols => active,
                GridKey::ArrowRight => upper(start + count),
                GridKey::Home => first,
                GridKey::End => upper(ncols - 1),
                // The last cell of the grid, and a viewport down from the
                // column the reader came from.
                _ => plain(ActiveCell::Header { col }),
            }
        }
        _ => plain(active),
    }
}

/// The window offset a key asks for, given the cell it moved to.
///
/// A move that lands inside the current window needs no reload (`None`).
/// `Ctrl+Home`/`Ctrl+End` name the first/last window directly; any other move to
/// a data cell outside the window asks for the window that contains it.
pub fn requested_window(
    key: GridKey,
    next: ActiveCell,
    window: Window,
    total_count: u64,
    pool: u64,
) -> Option<u64> {
    let wanted = match key {
        GridKey::CtrlHome => 0,
        GridKey::CtrlEnd if total_count > 0 => {
            window_offset_for_row(total_count - 1, total_count, pool)
        }
        _ => match next {
            ActiveCell::Data(cell) if !window.contains(cell.row) => {
                window_offset_for_row(cell.row, total_count, pool)
            }
            _ => window.offset,
        },
    };
    (wanted != window.offset).then_some(wanted)
}

/// Builds the empty grid skeleton (point 17): the scrollable viewport, the
/// `<table role="grid">` with its sticky header and a fixed pool of empty data
/// rows, all hidden until the first result arrives.
///
/// This runs exactly once per data-attribute configuration. [`patch_grid`] then
/// recycles the returned nodes for every frame.
/// Everything the skeleton is built from, in one place.
///
/// A struct rather than eight parameters, and not only because clippy counts:
/// the skeleton is what every later feature of phase F adds to — a selection
/// column (61), group rows (62), a column menu (64) — and each of those would
/// otherwise be one more positional argument at every call site.
pub struct GridSkeleton<'a> {
    pub label: Option<&'a str>,
    pub schema: &'a Schema,
    /// Number of recycled DOM rows.
    pub pool: usize,
    pub texts: &'a GridTexts,
    /// Declared columns with their visibility, for the column list.
    pub declared: &'a [(String, bool)],
    pub presentation: &'a crate::presentation::ColumnStyles,
    /// Whether the selection column is shown (point 61).
    pub selection: bool,
    /// Whether every header gets a column menu (point 64).
    pub column_menu: bool,
    /// Whether the toolbar is built (point 65).
    pub toolbar: bool,
    /// Whether the toolbar has the button of the filter builder (issue #324).
    pub filter_builder: bool,
    /// Whether the toolbar has the switch for editing (issue #527), and whether
    /// editing is on now: `Some(pressed)`.
    pub edit_toggle: Option<bool>,
    /// Whether the facet sidebar is built (point 66).
    pub facets: bool,
    /// Whether the search field is built (point 67).
    pub search: bool,
    /// The page's actions, one trailing column each (issue #189).
    pub actions: &'a [Action],
    /// The column bands above the schema's columns (issue #319), each with
    /// its first column and how many it spans; empty for a one-row header.
    pub bands: &'a [(String, usize, usize)],
}

/// An action a page offers on every row (issue #189): the label is the accessible
/// name, `id` is what `opengrid-row-action` names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub id: String,
    pub label: String,
}

/// The grid's stylesheet: the `--og-*` defaults, the look, and the
/// positioning rules the virtualized rows need. The same for every grid — it
/// depends on constants only — so the element builds it once and adopts it
/// into each shadow root (`grid_element.rs`) instead of writing a
/// `<style>` element: a page whose `style-src` has no 'unsafe-inline' refuses
/// that element, and an adopted sheet is not governed by `style-src`.
pub fn grid_css() -> String {
    // One shadow-root stylesheet: the `--og-row-height` default plus the
    // positioning rules the virtualized rows need. The property is declared on
    // `:host` with the default and can be overridden from the document (or an
    // inline style) on the host; the inner elements inherit the resolved value.
    // The three densities, unpacked so the stylesheet below reads as CSS.
    let (compact_name, compact_row, compact_pad, compact_font) = DENSITIES[0];
    let (_, _, normal_pad, normal_font) = DENSITIES[1];
    let (comfy_name, comfy_row, comfy_pad, comfy_font) = DENSITIES[2];
    let themes = crate::theme::host_rules();
    let styles = format!(
        "{themes}
         :host {{ {FONT_SIZE_PROPERTY}: {normal_font};
                   /* The colours, the fonts and the radius come from the look
                      above (issue #32): Base, or the `theme` the page picked. */
                   {PAD_PROPERTY}: {normal_pad}px;
                   {FOCUS_WIDTH_PROPERTY}: {DEFAULT_FOCUS_WIDTH};
                   {ROW_HEIGHT_PROPERTY}: {DEFAULT_ROW_HEIGHT}px;
                   {HEADER_HEIGHT_PROPERTY}: var({ROW_HEIGHT_PROPERTY});
                   {FILTER_HEIGHT_PROPERTY}: {FILTER_HEIGHT}px;
                   {STATUS_HEIGHT_PROPERTY}: {STATUS_HEIGHT}px;
                   /* Computed from the eleven above; reset under forced colors. */
                   {ACCENT_SOFT_PROPERTY}: color-mix(in oklab, var({ACCENT_PROPERTY}) 13%, var({SURFACE_PROPERTY}));
                   {ACCENT_INK_PROPERTY}: color-mix(in oklab, var({ACCENT_PROPERTY}) 80%, var({INK_PROPERTY}));
                   {SELECTED_PROPERTY}: color-mix(in oklab, var({ACCENT_PROPERTY}) 9%, var({SURFACE_PROPERTY}));
                   {HOVER_PROPERTY}: color-mix(in oklab, var({INK_PROPERTY}) 4%, var({SURFACE_PROPERTY}));
                   {EDITABLE_PROPERTY}: color-mix(in oklab, var({ACCENT_PROPERTY}) 6%, transparent);
                   background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                   font-family: var({FONT_PROPERTY}); font-size: var({FONT_SIZE_PROPERTY}); }}
         /* Density (point 58). `normal` is `:host` itself, so a grid without the
            attribute is a normal one rather than a fourth, nameless density. */
         :host([{DENSITY_ATTRIBUTE}=\"{compact_name}\"]) {{ {ROW_HEIGHT_PROPERTY}: {compact_row}px;
                   {PAD_PROPERTY}: {compact_pad}px; {FONT_SIZE_PROPERTY}: {compact_font}; }}
         :host([{DENSITY_ATTRIBUTE}=\"{comfy_name}\"]) {{ {ROW_HEIGHT_PROPERTY}: {comfy_row}px;
                   {PAD_PROPERTY}: {comfy_pad}px; {FONT_SIZE_PROPERTY}: {comfy_font}; }}
         [part=\"layout\"] {{ display: flex; flex-direction: column; height: 100%; min-height: 0; }}
         [part=\"filter\"] {{ display: block; box-sizing: border-box;
                             flex: 0 0 auto;
                             height: var({FILTER_HEIGHT_PROPERTY}); padding: 0 var({PAD_PROPERTY});
                             background: var({SURFACE_2_PROPERTY});
                             border-bottom: 1px solid var({LINE_STRONG_PROPERTY});
                             overflow-x: auto; overflow-y: hidden; white-space: nowrap; }}
         /* The row is the scroller; its fields stand in this track (see
            `build_filter`). */
         [part=\"filter\"] > [data-filter-track] {{ display: flex; align-items: center; gap: 0;
                             height: 100%; width: max-content; }}
         /* Each group is as wide as its column (issue #62) and holds one field
            (issue #96): the value control takes the width, the operator button
            sits inside it, at its start. */
         [data-filter-track] > span > select, [data-filter-track] > span > input {{
                             flex: 1 1 0; min-width: 0; }}
         [data-filter-track] > span[data-filter-field] {{ position: relative; }}
         [data-filter-track] > span > [part=\"filter-operator\"] {{ position: absolute;
                             inset-inline-start: 4px; top: 50%; transform: translateY(-50%); z-index: 1;
                             min-width: {MIN_TARGET_SIZE}px; min-height: {MIN_TARGET_SIZE}px;
                             padding: 0 4px; border: 0; background: transparent;
                             color: var({INK_MUTED_PROPERTY}); font-weight: 600; line-height: 1;
                             cursor: pointer; }}
         [data-filter-track] > span > [part=\"filter-operator\"]:hover {{
                             background: var({HOVER_PROPERTY}); color: var({INK_PROPERTY}); }}
         [data-filter-track] > span > [part=\"filter-operator\"][hidden] {{ display: none; }}
         [data-filter-track] > span > [part=\"filter-operator\"]:not([hidden]) + input,
         [data-filter-track] > span > [part=\"filter-operator\"]:not([hidden]) ~ select {{
                             padding-inline-start: calc({MIN_TARGET_SIZE}px + 10px); }}
         /* The operator menu (issue #96): a popover like the grouping menu. */
         [part=\"operator-menu\"] {{ position: fixed; inset: auto; margin: 0; padding: 6px;
                             min-width: 11rem; box-sizing: border-box;
                             background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                             border: 1px solid var({LINE_STRONG_PROPERTY});
                             border-radius: min(var({RADIUS_PROPERTY}), 10px);
                             box-shadow: 0 12px 32px rgb(0 0 0 / 0.16);
                             font-family: var({FONT_PROPERTY}); font-size: var({FONT_SIZE_PROPERTY}); }}
         [part=\"operator-menu\"] [role=\"menuitemradio\"] {{ display: flex; align-items: center;
                             gap: 0.5rem; min-height: 32px; padding: 0 8px; cursor: pointer;
                             border-radius: min(var({RADIUS_PROPERTY}), 6px); }}
         [part=\"operator-menu\"] [role=\"menuitemradio\"]:hover {{ background: var({HOVER_PROPERTY}); }}
         [part=\"operator-menu\"] [role=\"menuitemradio\"]:focus {{
                             outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight;
                             outline-offset: calc(-1 * var({FOCUS_WIDTH_PROPERTY})); }}
         [part=\"operator-menu\"] [role=\"menuitemradio\"] > span:first-child {{
                             display: inline-block; min-width: 1.5em; text-align: center;
                             color: var({INK_MUTED_PROPERTY}); font-weight: 600; }}
         [part=\"operator-menu\"] [role=\"menuitemradio\"][aria-checked=\"true\"] {{
                             background: var({ACCENT_SOFT_PROPERTY}); color: var({ACCENT_INK_PROPERTY}); }}
         [part=\"filter\"] select, [part=\"filter\"] input, [part=\"filter\"] button {{
                             font: inherit; min-height: 32px; box-sizing: border-box;
                             padding: 0 8px;
                             color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                             border: 1px solid var({LINE_STRONG_PROPERTY});
                             border-radius: min(var({RADIUS_PROPERTY}), 7px); }}
         td[data-changed] {{ font-style: italic; }}
         td[data-changed]::after {{ content: \" *\"; }}
         /* The new row (issue #183): a different ground, and a star on what it needs. */
         tbody tr[data-new-row] td {{ background: var({SURFACE_2_PROPERTY}); }}
         tbody tr[data-new-row] td[aria-required]::after {{ content: \" *\";
                             color: var({INK_MUTED_PROPERTY}); }}
         td[aria-invalid=\"true\"] {{ text-decoration: underline wavy; text-underline-offset: 3px; }}
         td[data-validation=\"warning\"] {{ text-decoration: underline dotted; text-underline-offset: 3px; }}
         /* The sentence under the editor (issue #188): it overlaps the rows below, as a
            tooltip would, and the cell lets it out while it is there. */
         td[data-validating] {{ position: relative; overflow: visible; z-index: 4; }}
         [part=\"validation\"] {{ position: absolute; inset-inline-start: 0; top: 100%; z-index: 4;
                             min-width: 100%; box-sizing: border-box; padding: 2px var({PAD_PROPERTY});
                             white-space: normal; font-size: 0.9em;
                             color: var({INK_PROPERTY}); background: var({SURFACE_2_PROPERTY});
                             border: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part=\"validation\"][data-level=\"error\"] {{ border-color: var({ACCENT_PROPERTY}); }}
         /* In the bulk panel (issue #535) it is a line of the panel, not a tooltip. */
         [part=\"bulk\"] [part=\"validation\"] {{ position: static; display: block; }}
         tr[data-added=\"error\"] td {{ text-decoration: underline wavy; text-underline-offset: 3px; }}
         /* The preview of a paste (issue #184). */
         [part=\"paste-preview\"] {{ padding: 8px 12px; background: var({SURFACE_2_PROPERTY});
                             border-bottom: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part=\"paste-summary\"] {{ margin: 0 0 6px; font-weight: 600; }}
         [data-paste-scroll] {{ max-height: 12em; overflow: auto; }}
         [part=\"paste-preview\"] table {{ border-collapse: collapse; }}
         [part=\"paste-preview\"] th, [part=\"paste-preview\"] td {{ padding: 2px 10px; text-align: start;
                             border-bottom: 1px solid var({LINE_PROPERTY}); }}
         [part=\"paste-preview\"] tr[data-new] td {{ font-style: italic; }}
         [part=\"paste-preview\"] td[aria-invalid=\"true\"] {{ text-decoration: underline wavy;
                             text-underline-offset: 3px; }}
         [data-reason] {{ color: var({INK_MUTED_PROPERTY}); }}
         [part=\"paste-preview\"] button {{ font: inherit; min-height: {MIN_TARGET_SIZE}px; margin: 6px 0 0; margin-inline-end: 6px;
                             padding: 0 12px; color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                             border: 1px solid var({LINE_STRONG_PROPERTY});
                             border-radius: min(var({RADIUS_PROPERTY}), 7px); }}
         /* List columns (issue #185): chips in the cell, and in the editor. */
         [part~=\"list\"] {{ display: inline-flex; flex-wrap: nowrap; gap: 4px; align-items: center; }}
         [part~=\"list-item\"] {{ display: inline-flex; align-items: center; gap: 2px; padding: 0 8px;
                             border-radius: 999px; font-size: 0.9em; white-space: nowrap;
                             color: var({ACCENT_INK_PROPERTY}); background: var({ACCENT_SOFT_PROPERTY}); }}
         td:focus [part~=\"list\"] {{ flex-wrap: wrap; }}
         [part=\"editor\"][data-combo] {{ display: flex; flex-wrap: wrap; align-items: center; gap: 4px;
                             padding: 2px 6px; box-sizing: border-box;
                             background: var({SURFACE_PROPERTY}); border: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part=\"editor\"][data-combo] [part~=\"list\"] {{ display: contents; }}
         [part=\"editor\"][data-combo] input {{ flex: 1 1 6em; min-width: 4em; min-height: 24px; border: 0;
                             font: inherit; color: var({INK_PROPERTY}); background: transparent; }}
         [part~=\"list-item-remove\"] {{ font: inherit; min-width: 24px; min-height: 24px; border: 0;
                             background: transparent; color: inherit; cursor: pointer; }}
         [part~=\"listbox\"] {{ position: absolute; inset-inline-start: 0; top: 100%; z-index: 5;
                             min-width: 100%; max-height: 12em; overflow: auto; margin: 0; padding: 0;
                             list-style: none; box-sizing: border-box; white-space: normal;
                             color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                             border: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part~=\"listbox\"] [role=\"option\"] {{ padding: 4px 10px; min-height: 24px; cursor: pointer; }}
         [part~=\"listbox\"] [role=\"option\"][aria-selected=\"true\"] {{
                             color: var({ACCENT_INK_PROPERTY}); background: var({ACCENT_SOFT_PROPERTY}); }}
         td[data-state=\"saving\"] {{ color: var({INK_MUTED_PROPERTY}); }}
         td[data-state=\"error\"] {{ text-decoration: underline wavy; text-underline-offset: 3px; }}
         [part=\"editor\"] {{ font: inherit; width: 100%; box-sizing: border-box;
                             min-height: {MIN_TARGET_SIZE}px;
                             color: var({INK_PROPERTY});
                             border-radius: min(var({RADIUS_PROPERTY}), 8px); }}
         /* WebKit draws a native `select` at a height of its own — 20px in the
            compact density — and with a corner of its own, whatever `min-height`
            and the radius token say: under the 24px target and off the theme, in
            Safari alone. Only `appearance: none` hands the box to this sheet, and
            then the arrow is drawn here, as two gradient halves in the ink. The
            query is true in WebKit only; the other engines size their native
            select as asked, so they keep it. */
         @supports (font: -apple-system-body) {{
           [part=\"filter\"] select, select[part=\"editor\"] {{ appearance: none;
                             padding: 0; padding-inline: 0.3em 1.5em; background-repeat: no-repeat;
                             background-image: linear-gradient(45deg, transparent 50%, currentColor 50%),
                                               linear-gradient(135deg, currentColor 50%, transparent 50%);
                             background-position: calc(100% - 0.9em) 55%, calc(100% - 0.55em) 55%;
                             background-size: 0.35em 0.35em; }}
           /* Right to left the arrow stands at the other end (issue #320). */
           [part=\"filter\"] select:dir(rtl), select[part=\"editor\"]:dir(rtl) {{
                             background-position: 0.55em 55%, 0.9em 55%; }}
         }}
         /* The column list: a panel under its button (issue #101), like the
            filter dialog. */
         [part=\"columns\"] {{ position: fixed; inset: auto; margin: 0; padding: 8px;
                   min-width: 12rem; max-height: 60vh; overflow: auto; box-sizing: border-box;
                   background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 10px);
                   box-shadow: 0 12px 32px rgb(0 0 0 / 0.16);
                   font-family: var({FONT_PROPERTY}); font-size: var({FONT_SIZE_PROPERTY}); }}
         [part=\"columns\"]:popover-open {{ display: flex; flex-direction: column; gap: 2px; }}
         [part=\"columns\"] [part=\"column-toggle\"] {{ display: flex; align-items: center;
                   gap: 0.5rem; min-height: 32px; padding: 0 6px; cursor: pointer;
                   border-radius: min(var({RADIUS_PROPERTY}), 6px); }}
         [part=\"columns\"] [part=\"column-toggle\"]:hover {{ background: var({HOVER_PROPERTY}); }}
         [part=\"column-toggle\"] {{ display: inline-flex; gap: 0.25rem; align-items: center;
                             min-height: {MIN_TARGET_SIZE}px; }}
         [part=\"column-toggle\"] input {{ min-width: {MIN_TARGET_SIZE}px;
                             min-height: {MIN_TARGET_SIZE}px;
                             accent-color: var({ACCENT_PROPERTY}); }}
         /* In the footer, between the status and the source (issue #75). */
         [part=\"pager\"] {{ flex: 0 0 auto; display: flex; gap: 2px; align-items: center; }}
         [part=\"page-label\"] {{ padding: 0 0.5rem; color: var({INK_PROPERTY});
                             font-variant-numeric: tabular-nums; }}
         /* `display` beats the user agent's `[hidden] {{ display: none }}`, so
            the hidden pager has to be told again — otherwise it takes height
            and shrinks the viewport that PageUp/PageDown step by. */
         [part=\"pager\"][hidden] {{ display: none; }}
         [part=\"pager\"] button {{ font: inherit; font-size: 1rem; line-height: 1;
                             min-height: 28px; min-width: 28px; padding: 0 6px;
                             color: var({INK_PROPERTY}); background: transparent; border: 0;
                             border-radius: min(var({RADIUS_PROPERTY}), 8px); cursor: pointer; }}
         [part=\"pager\"] button:hover:not(:disabled) {{ background: var({HOVER_PROPERTY}); }}
         [part=\"pager\"] button:disabled {{ color: var({INK_MUTED_PROPERTY}); opacity: 0.5;
                             cursor: default; }}
         /* The footer (issue #33): the status line on the left, where the
            queries ran on the right. */
         /* As tall as the status line was: the viewport keeps its height, and
            the viewport is what PageUp/PageDown step by. */
         [part=\"footer\"] {{ flex: 0 0 auto; display: flex; align-items: center;
                             justify-content: space-between; gap: 1rem; box-sizing: border-box;
                             padding: 0 14px;
                             /* No rule of its own: the last row draws one. */
                             background: var({SURFACE_PROPERTY});
                             color: var({INK_MUTED_PROPERTY}); font-size: 0.8125rem; }}
         [part=\"status\"] {{ margin: 0; min-width: 0; box-sizing: border-box;
                             min-height: var({STATUS_HEIGHT_PROPERTY});
                             display: flex; align-items: center; }}
         [part=\"source\"] {{ font-family: var({FONT_MONO_PROPERTY}); font-size: 0.75rem;
                             white-space: nowrap; }}
         [part=\"source\"]:empty {{ display: none; }}
         [part=\"edit-hint\"] {{ font-size: 0.75rem; white-space: nowrap; }}
         /* Where the focus is (issue #525): the room the status line leaves,
            so it gives way first on a phone. */
         [part=\"position\"] {{ flex: 1 1 0; min-width: 0; overflow: hidden;
                             text-overflow: ellipsis; white-space: nowrap;
                             font-variant-numeric: tabular-nums; }}
         [part=\"position\"]:empty {{ display: none; }}
         /* The overlays of the viewport (issue #525), placed by the element
            over the viewport's inner box. The fade is a transition, which the
            reduced-motion rule at the end of the sheet takes away. */
         [part=\"layout\"], [part=\"body\"] {{ position: relative; }}
         [part=\"edge-start\"], [part=\"edge-end\"], [part=\"scroll-position\"] {{
                   position: absolute; top: 0; left: 0; pointer-events: none; z-index: 3;
                   opacity: 0; visibility: hidden;
                   transition: opacity 150ms, visibility 0s 150ms; }}
         [part=\"edge-start\"], [part=\"edge-end\"] {{ width: 10px; height: 0; }}
         [part=\"edge-start\"] {{ background: linear-gradient(to right, color-mix(in oklab, var({INK_PROPERTY}) 16%, transparent), transparent); }}
         [part=\"edge-end\"] {{ background: linear-gradient(to left, color-mix(in oklab, var({INK_PROPERTY}) 16%, transparent), transparent); }}
         [part=\"edge-start\"]:dir(rtl) {{ background: linear-gradient(to left, color-mix(in oklab, var({INK_PROPERTY}) 16%, transparent), transparent); }}
         [part=\"edge-end\"]:dir(rtl) {{ background: linear-gradient(to right, color-mix(in oklab, var({INK_PROPERTY}) 16%, transparent), transparent); }}
         [part=\"scroll-position\"] {{ padding: 4px 10px; border-radius: 999px; white-space: nowrap;
                   background: var({INK_PROPERTY}); color: var({SURFACE_PROPERTY});
                   font-size: 0.8125rem; font-variant-numeric: tabular-nums;
                   box-shadow: 0 2px 8px color-mix(in oklab, var({INK_PROPERTY}) 25%, transparent); }}
         [data-shown]:is([part=\"edge-start\"], [part=\"edge-end\"], [part=\"scroll-position\"]) {{
                   opacity: 1; visibility: visible; transition: opacity 150ms; }}
         [part=\"edit-hint\"]:empty {{ display: none; }}
         [part=\"status\"][data-state=\"error\"] {{ font-weight: bold; color: var({INK_PROPERTY}); }}
         /* Sideways the grid keeps a swipe past its left edge from being the
            browser's back gesture (issue #526); vertically the page scrolls on
            at the grid's end, so nobody is trapped in a grid that fills the
            screen. */
         [part=\"viewport\"] {{ flex: 1 1 0; min-height: 0; overflow-y: auto; position: relative; display: block;
                               overscroll-behavior-x: contain; }}
         [part=\"sort-direction\"], [part=\"sort-index\"] {{ margin-inline-start: 0.25rem; font-size: 0.75em;
                             color: var({ACCENT_INK_PROPERTY}); }}
         /* An empty mark must not reserve space: an unsorted header would
            otherwise truncate its name earlier than the cells below it. */
         [part=\"sort-direction\"]:empty, [part=\"sort-index\"]:empty {{ margin-inline-start: 0; }}
         /* The marks are last in the header, so a name wider than its column
            would push them out of the clipped box — and the direction would be
            invisible exactly where it is needed (point 49). Letting the *name*
            ellipsize instead keeps them: measured, a flex header would drop out
            of the table layout and break the column alignment. */
         /* What stands beside the name is reserved as it is, not as the most
            it could be: a fixed 2.75em for the marks cut a narrow sorted
            column's name to nothing (issue #61). The name keeps two characters
            at least; `header_min_width` keeps the column wide enough for them. */
         [part=\"header\"] {{ cursor: pointer; }}
         [part=\"header\"] > span:first-child {{ display: inline-block; min-width: 2ch;
                   max-width: calc(100% - var(--og-reserve-sort, 0px) - var(--og-reserve-index, 0px)
                                        - var(--og-reserve-menu, 0px) - var(--og-reserve-edit, 0px));
                   overflow: hidden; text-overflow: ellipsis; vertical-align: bottom; }}
         [part=\"header\"][aria-sort=\"ascending\"],
         [part=\"header\"][aria-sort=\"descending\"] {{ --og-reserve-sort: 1.1em; }}
         [part=\"header\"]:has([part=\"sort-index\"]:not(:empty)) {{ --og-reserve-index: 1.1em; }}
         [part=\"header\"]:has([part=\"column-menu-button\"]) {{
                   --og-reserve-menu: calc({MIN_TARGET_SIZE}px + 0.25rem); }}
         /* Where a pointer over a header's edge drags its width (issue #563): the
            element notes it as `data-edge`; nothing is added to the header. */
         [part=\"header\"][data-edge] {{ cursor: col-resize; }}
         /* A header being dragged to another place (issue #565), and the side of
            the one it would land beside. */
         :where(th[part=\"header\"]) {{ user-select: none; }}
         [part=\"header\"][data-moving] {{ opacity: 0.6; cursor: grabbing; }}
         [part=\"header\"][data-drop=\"before\"] {{ box-shadow: inset 3px 0 0 var({ACCENT_PROPERTY}); }}
         [part=\"header\"][data-drop=\"after\"] {{ box-shadow: inset -3px 0 0 var({ACCENT_PROPERTY}); }}
         table {{ width: 100%; table-layout: fixed; border-collapse: collapse; }}
         thead {{ position: sticky; top: 0; z-index: 2;
                  background: var({SURFACE_2_PROPERTY}); color: var({INK_PROPERTY}); }}
         tbody tr {{ position: absolute; inset-inline-start: 0;
                     width: max(100%, var({TABLE_LEAST_PROPERTY}, 0px)); display: table; table-layout: fixed;
                     background: var({SURFACE_PROPERTY}); }}
         tbody tr:hover {{ background: var({HOVER_PROPERTY}); }}
         /* Until now a selected row was announced and invisible. The tint alone
            would be 1.4.1, so the bar carries the information and the tint only
            helps it. Selected beats hovered, hence the order. */
         /* A block of cells (issue #327): the tint is the row selection's, so the
            outline carries it where colours are taken away. */
         /* What can be edited (issue #523). A column the page means to be
            edited is tinted — translucent, over the row's own background, so a
            selected or hovered row still shows; one that cannot be is drawn in
            the muted ink. Group and total rows edit nothing. `:where` keeps the
            rules as weak as the range's below, which follows and wins. */
         :where(tbody tr:not([data-kind])) td[data-edit=\"editable\"] {{
                   background: var({EDITABLE_PROPERTY}); }}
         :where(tbody tr:not([data-kind])) td[data-edit=\"readonly\"] {{
                   color: var({INK_MUTED_PROPERTY}); }}
         td[data-range] {{ background: var({SELECTED_PROPERTY});
                   outline: 1px solid color-mix(in oklab, var({ACCENT_PROPERTY}) 55%, transparent);
                   outline-offset: -1px; }}
         table[data-ranging] td {{ user-select: none; }}
         /* The pointer on cells (issue #524): a double-click or a double-tap
            edits instead of selecting the cell's text, and a long-press opens
            the cell menu instead of the phone's callout. The focused cell keeps
            its text selectable, for copying. */
         tbody td[data-col]:not(:focus) {{ user-select: none; -webkit-user-select: none; }}
         tbody td[data-col] {{ -webkit-touch-callout: none; -webkit-tap-highlight-color: transparent; }}
         [part=\"viewport\"] {{ touch-action: manipulation; }}
         /* A finger needs 44 px (issue #524): rows, the header with them, and
            the buttons and menu entries. A page's own row height still wins. */
         @media (pointer: coarse) {{
           :host, :host([{DENSITY_ATTRIBUTE}=\"{compact_name}\"]) {{ {ROW_HEIGHT_PROPERTY}: {COARSE_ROW_HEIGHT}px; }}
           /* `:host` first: these come before the rules they raise. */
           :host [part=\"column-menu-button\"] {{ height: {COARSE_ROW_HEIGHT}px; }}
           :host :is([part=\"toolbar\"], [part=\"pager\"]) button,
           :host :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role^=\"menuitem\"] {{
                   min-height: {COARSE_ROW_HEIGHT}px; }}
         }}
         tbody tr[data-selected=\"true\"] {{ background: var({SELECTED_PROPERTY});
                     box-shadow: inset 3px 0 0 var({ACCENT_PROPERTY}); }}
         /* The bar stands where the row starts (issue #320). */
         tbody tr[data-selected=\"true\"]:dir(rtl) {{
                     box-shadow: inset -3px 0 0 var({ACCENT_PROPERTY}); }}
         tbody tr:has(:focus) {{ z-index: 1; }}
         /* The crosshair (issue #525): the focused cell's row and its column's
            header take a light tint over their own background, so a reader
            scrolled sideways still sees which row and which column. The focus
            ring stays the mark; this only echoes it. */
         tbody tr:focus-within, table:focus-within th[data-crosshair] {{
                   background-image: linear-gradient(color-mix(in oklab, var({ACCENT_PROPERTY}) 8%, transparent), color-mix(in oklab, var({ACCENT_PROPERTY}) 8%, transparent)); }}
         table:focus-within th[data-crosshair] {{ color: var({INK_PROPERTY}); }}
         tbody td:focus {{ white-space: normal; overflow-wrap: anywhere; }}
         tbody td {{ scroll-margin-top: var({HEADER_HEIGHT_PROPERTY}); }}
         /* Column bands (issue #319): the header is two rows tall, and a cell
            scrolled to stays clear of both. */
         table[{BANDS_ATTRIBUTE}] tbody td {{
                     scroll-margin-top: calc(2 * var({HEADER_HEIGHT_PROPERTY})); }}
         /* A line at either side of a band says which columns it spans, and
            the line under it is drawn the same way — shadows, not borders. A
            collapsed border belongs to the table: it stays behind when the
            band is pinned, and the strip it leaves between the band and its
            columns shows what scrolls under them. A forced palette drops
            shadows, so there the border stays. */
         [part=\"band\"] {{ box-shadow: inset 1px 0 0 var({LINE_PROPERTY}),
                                       inset -1px 0 0 var({LINE_PROPERTY}),
                                       inset 0 -1px 0 var({LINE_PROPERTY}); }}
         @media (forced-colors: none) {{ [part=\"band\"] {{ border-bottom: 0; }} }}
         th, td {{ box-sizing: border-box; padding: 0 var({PAD_PROPERTY});
                   border-bottom: 1px solid var({LINE_PROPERTY});
                   white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
         td {{ height: var({ROW_HEIGHT_PROPERTY}); }}
         /* A detail panel (issue #318) is as tall as the page's node. */
         tbody tr[data-detail-row] {{ height: auto; }}
         tbody tr[data-detail-row]:hover {{ background: var({SURFACE_PROPERTY}); }}
         td[part=\"detail\"] {{ height: auto; padding: 0; white-space: normal; overflow: visible;
                   text-overflow: clip; }}
         /* The selection column (point 61). A fixed, narrow column: its
            content is one glyph, and letting it share the table's flexible
            width would make it move as the data changes. */
         [part=\"select\"], [part=\"select-all\"] {{ width: 44px; text-align: center;
                   padding: 0;
                   cursor: pointer; }}
         [part=\"select-mark\"] {{ position: relative; display: inline-flex;
                   align-items: center; justify-content: center;
                   width: 16px; height: 16px; box-sizing: border-box;
                   border: 1.5px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 4px);
                   font-size: 0.75em; line-height: 1; }}
         /* The drawn box stays 16px — that is the design. The **target** is the
            whole cell, which is 44px wide and a row tall: WCAG 2.2 §2.5.8
            measures what a pointer can hit, not what it can see. */
         [part=\"select-mark\"][aria-checked=\"true\"],
         [part=\"select-mark\"][aria-checked=\"mixed\"],
         tr[data-selected=\"true\"] [part=\"select-mark\"] {{
                   border-color: var({ACCENT_PROPERTY});
                   background: var({ACCENT_PROPERTY}); color: var({ON_ACCENT_PROPERTY}); }}
         /* Group rows (point 62). The label runs across the empty cells beside
            it — they have no background, so the text stays visible. The
            chevron is drawn from `aria-expanded` with an empty alternative
            text: it is seen, and not read a second time after the state. */
         tr[data-kind=\"group\"] {{ background: var({SURFACE_2_PROPERTY}); font-weight: 600; }}
         /* Left-aligned whatever the column is: the label is a sentence, and in
            a right-aligned number column it would overflow to the left, out of
            the row. */
         /* One line when focused too: the label is wider than its cell by
            design, and the unfolding of `td:focus` would wrap it inside the
            narrow first column. */
         tr[data-kind=\"group\"] td[data-col=\"0\"] {{ overflow: visible; text-align: start;
                   white-space: nowrap; }}
         /* The ring goes round the row: the label runs far past its cell, and a
            ring on the cell would sit in the middle of it. */
         tr[data-kind=\"group\"] td[data-col=\"0\"]:focus {{ outline: none; }}
         tr[data-kind=\"group\"]:has(> td[data-col=\"0\"]:focus) {{
                   outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight;
                   outline-offset: calc(-1 * var({FOCUS_WIDTH_PROPERTY})); }}
         tr[data-kind=\"group\"] td[data-col=\"0\"]::before {{ content: \"\\25B8\" / \"\";
                   display: inline-block; width: 1.25em; color: var({INK_MUTED_PROPERTY}); }}
         tr[data-kind=\"group\"][aria-expanded=\"true\"] td[data-col=\"0\"]::before {{
                   content: \"\\25BE\" / \"\"; }}
                  tr[data-kind=\"group\"][data-level=\"2\"] td[data-col=\"0\"] {{
                   padding-inline-start: calc(var({PAD_PROPERTY}) + 1.25em); }}
                  tr[data-kind=\"group\"][data-level=\"3\"] td[data-col=\"0\"] {{
                   padding-inline-start: calc(var({PAD_PROPERTY}) + 2.5em); }}
         /* A tree's node (issue #135): the first column indented by depth,
            a chevron where it opens — drawn from `aria-expanded` with an
            empty alternative, like a group's — and room for one on a leaf so
            the names line up. Context rows (T5) are muted. */
         tr[data-tree] td[data-col=\"0\"] {{
                   padding-inline-start: calc(var({PAD_PROPERTY}) + (var(--og-depth, 1) - 1) * 1.25em); }}
         tr[data-tree] td[data-col=\"0\"]::before {{ content: \"\" / \"\";
                   display: inline-block; width: 1.25em; color: var({INK_MUTED_PROPERTY}); }}
         tr[data-tree][aria-expanded=\"false\"] td[data-col=\"0\"]::before {{ content: \"\\25B8\" / \"\"; }}
         tr[data-tree][aria-expanded=\"true\"] td[data-col=\"0\"]::before {{ content: \"\\25BE\" / \"\"; }}
         /* A closed group or node points the way the row reads (issue #320);
            the open one's mark is the same both ways. */
         tr:is([data-kind=\"group\"], [data-tree]) td[data-col=\"0\"]:dir(rtl)::before {{
                   transform: scaleX(-1); text-align: left; }}
         tr[data-tree][data-context] td {{ color: var({INK_MUTED_PROPERTY}); }}
         /* Aggregates (point 63): the glyph is drawn, with an empty
            alternative — the cell's `aria-label` says the word. */
         tr[data-kind=\"total\"] {{ background: var({SURFACE_2_PROPERTY}); font-weight: 600;
                   border-top: 1px solid var({LINE_STRONG_PROPERTY}); }}
         tr[data-kind=\"total\"] td[data-col=\"0\"] {{ overflow: visible; text-align: start; }}
         td[data-aggregate]::before, th[data-aggregate]::after {{
                   color: var({ACCENT_INK_PROPERTY}); font-weight: 500; }}
         td[data-aggregate]::before {{ margin-inline-end: 0.35em; }}
         th[data-aggregate]::after {{ margin-inline-start: 0.35em; }}
         [data-aggregate=\"sum\"]::before, th[data-aggregate=\"sum\"]::after {{ content: \"\\03A3\" / \"\"; }}
         [data-aggregate=\"avg\"]::before, th[data-aggregate=\"avg\"]::after {{ content: \"\\2300\" / \"\"; }}
         [data-aggregate=\"count\"]::before, th[data-aggregate=\"count\"]::after {{ content: \"#\" / \"\"; }}
         [data-aggregate=\"min\"]::before, th[data-aggregate=\"min\"]::after {{ content: \"min\" / \"\"; }}
         [data-aggregate=\"max\"]::before, th[data-aggregate=\"max\"]::after {{ content: \"max\" / \"\"; }}
         /* A range needs no glyph in its cell — the dash between its ends says
            it — but the header says which summary the column shows (F7). */
         th[data-aggregate=\"range\"]::after {{ content: \"\\2194\" / \"\"; }}
         th[data-aggregate]::before {{ content: none; }}
         /* The column menu (point 64). The trigger is 24px square (2.5.8) and
            sits at the end of the header; the name gives way to it. */
         [part=\"column-menu-button\"] {{ display: inline-flex; align-items: center;
                   justify-content: center; width: {MIN_TARGET_SIZE}px; height: {MIN_TARGET_SIZE}px;
                   margin-inline-start: 0.25rem; vertical-align: middle; cursor: pointer;
                   border-radius: min(var({RADIUS_PROPERTY}), 5px); color: var({INK_MUTED_PROPERTY}); }}
         [part=\"column-menu-button\"]:hover {{ background: var({HOVER_PROPERTY}); }}
         /* The edit mark (issue #523): a lock on a column that cannot be
            edited, a pencil on one the page means to be — on a touch screen
            only, which has no cursor and no hover to hint at it. Drawn by
            the stylesheet alone — no image a strict policy would refuse —
            and in the flow, unpositioned, so a pinned header covers it when
            it scrolls under. `aria-hidden`; the cells say `aria-readonly`. */
         [part=\"edit-mark\"] {{ display: none; margin-inline-start: 0.3rem;
                   color: var({INK_MUTED_PROPERTY}); vertical-align: -0.05em; }}
         th[data-edit=\"readonly\"] {{ --og-reserve-edit: 1.1em; }}
         th[data-edit=\"readonly\"] [part=\"edit-mark\"] {{ display: inline-block;
                   width: 0.6em; height: 0.85em; }}
         /* The shackle, then the body. */
         th[data-edit=\"readonly\"] [part=\"edit-mark\"]::before {{ content: \"\";
                   display: block; box-sizing: border-box; width: 70%; height: 45%;
                   margin-inline: auto; border: 0.11em solid currentColor; border-bottom: 0;
                   border-radius: 0.3em 0.3em 0 0; }}
         th[data-edit=\"readonly\"] [part=\"edit-mark\"]::after {{ content: \"\";
                   display: block; height: 55%; border-radius: 0.08em; background: currentColor; }}
         @media (pointer: coarse) {{
           th[data-edit=\"editable\"] {{ --og-reserve-edit: 1.3em; }}
           th[data-edit=\"editable\"] [part=\"edit-mark\"] {{ display: inline-block; }}
           th[data-edit=\"editable\"] [part=\"edit-mark\"]::before {{ content: \"\\270E\" / \"\"; }}
         }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) {{ position: fixed; inset: auto; margin: 0; padding: 6px;
                   min-width: 14rem; box-sizing: border-box;
                   background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 10px);
                   box-shadow: 0 12px 32px rgb(0 0 0 / 0.18);
                   font-family: var({FONT_PROPERTY}); font-size: var({FONT_SIZE_PROPERTY}); }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role^=\"menuitem\"] {{ display: flex; align-items: center;
                   gap: 0.5rem; min-height: 32px; padding: 0 8px; cursor: pointer;
                   border-radius: min(var({RADIUS_PROPERTY}), 6px); }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role^=\"menuitem\"]:hover {{ background: var({HOVER_PROPERTY}); }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role^=\"menuitem\"]:focus {{
                   outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight;
                   outline-offset: calc(-1 * var({FOCUS_WIDTH_PROPERTY})); }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role=\"menuitemradio\"]::before {{ content: \"\" / \"\";
                   display: inline-block; width: 1em; }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role=\"menuitemradio\"][aria-checked=\"true\"]::before {{
                   content: \"\\2713\" / \"\"; color: var({ACCENT_INK_PROPERTY}); }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role=\"separator\"] {{ height: 1px; margin: 5px 0;
                   background: var({LINE_PROPERTY}); }}
         :is([part=\"column-menu\"], [part=\"cell-menu\"], [part=\"toolbar-menu\"]) [role=\"group\"] > [part=\"menu-label\"] {{
                   padding: 4px 8px; font-size: 0.75em; color: var({INK_MUTED_PROPERTY});
                   text-transform: uppercase; letter-spacing: 0.05em; }}
         /* The toolbar and the chips (point 65). Each hidden group says
            `display: none` again: `display` beats `[hidden]` (phase E (h)), and
            a hidden row that kept its height would shrink the viewport. */
         /* One row, as in the prototype (issue #33): the search field on the
            left, the switches and the density on the right. */
         [part=\"toolbar\"] {{ display: flex; flex-wrap: wrap; align-items: center;
                   gap: 8px; padding: 12px 14px; }}
         [part=\"toolbar\"] > [part=\"search\"] {{ flex: 1 1 17.5rem; max-width: 28.75rem;
                   padding: 0; margin-inline-end: auto; }}
         /* The buttons' row is no box on a wide grid (issue #77). On a narrow
            one it is a row of its own that scrolls sideways, under a search
            field as wide as the grid, where wrapping took four rows from the
            data. Not at a 320 px viewport, the reflow case (1.4.10): there it
            wraps as before. Its padding keeps the focus rings unclipped; the
            column list is a panel under its button (issue #101). */
         [part=\"toolbar\"] {{ container-type: inline-size; }}
         [data-toolbar-row] {{ display: contents; }}
         @media (min-width: 321px) {{ @container (max-width: {NARROW_TOOLBAR}px) {{
           [part=\"toolbar\"] > [part=\"search\"] {{ flex: 1 1 100%; max-width: none;
                   margin-inline-end: 0; }}
           [data-toolbar-row] {{ display: flex; flex: 1 1 100%; align-items: center; gap: 8px;
                   min-width: 0; overflow-x: auto; scrollbar-width: thin;
                   padding: 4px; margin: -4px; }}
           [data-toolbar-row] > *, [data-toolbar-row] > slot::slotted(*) {{ flex: 0 0 auto; }}
           [part=\"toolbar\"] > [part=\"presets\"] {{ flex: 1 1 100%; }}
         }} }}
         [part=\"toolbar\"] button, [part=\"chips\"] button {{ font: inherit; font-size: 0.8125rem;
                   font-weight: 500; min-height: 32px; min-width: {MIN_TARGET_SIZE}px;
                   padding: 0 10px; border: 0; cursor: pointer;
                   color: var({INK_PROPERTY}); background: transparent;
                   border-radius: min(var({RADIUS_PROPERTY}), 7px); }}
         [part=\"toolbar\"] button:hover {{ background: var({HOVER_PROPERTY}); }}
         [part=\"toolbar\"] button[aria-pressed=\"true\"] {{ background: var({ACCENT_SOFT_PROPERTY});
                   color: var({ACCENT_INK_PROPERTY}); }}
         /* The density as a segmented control: the pressed segment is lifted. */
         [part=\"density\"] {{ display: inline-flex; padding: 2px;
                   background: var({SURFACE_2_PROPERTY}); border: 1px solid var({LINE_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 8px); }}
         [part=\"toolbar\"] [part=\"density\"] button {{ min-height: {MIN_TARGET_SIZE}px;
                   padding: 0 9px; font-size: 0.75rem; color: var({INK_MUTED_PROPERTY});
                   background: transparent;
                   border-radius: min(var({RADIUS_PROPERTY}), 6px); }}
         [part=\"toolbar\"] [part=\"density\"] button[aria-pressed=\"true\"] {{
                   background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                   box-shadow: 0 1px 2px rgb(0 0 0 / 0.1); }}
         /* The page's presets (issue #532): a segmented control like the
            density, first in the toolbar. The chosen segment is lifted *and*
            bold — more than a colour (WCAG 1.4.1). */
         [part=\"presets\"] {{ display: inline-flex; flex-wrap: wrap; padding: 2px;
                   background: var({SURFACE_2_PROPERTY}); border: 1px solid var({LINE_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 8px); }}
         [part=\"toolbar\"] [part=\"presets\"] button {{ min-height: {MIN_TARGET_SIZE}px;
                   padding: 0 12px; color: var({INK_MUTED_PROPERTY}); background: transparent;
                   border-radius: min(var({RADIUS_PROPERTY}), 6px); }}
         [part=\"toolbar\"] [part=\"presets\"] button[aria-checked=\"true\"] {{
                   background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                   font-weight: 600; box-shadow: 0 1px 2px rgb(0 0 0 / 0.1); }}
         [part=\"presets-cost\"] {{ font-size: 0.75rem; color: var({INK_MUTED_PROPERTY}); }}
         [part=\"chips\"] {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px;
                   padding: 0 14px 12px; }}
         [part=\"chips\"][hidden], [part=\"filter\"][hidden] {{ display: none; }}
         [part=\"chip\"] {{ display: inline-flex; align-items: center; gap: 6px;
                   min-height: 30px; box-sizing: border-box; padding: 0; padding-inline: 11px 3px;
                   border-radius: 999px; font-size: 0.8125rem; font-weight: 500;
                   background: var({ACCENT_SOFT_PROPERTY}); color: var({ACCENT_INK_PROPERTY}); }}
         /* The grouping is not a filter, and looks it: ink on surface. */
         [part=\"chip\"][data-kind=\"group\"] {{ background: var({INK_PROPERTY});
                   color: var({SURFACE_PROPERTY}); }}
         [part=\"chips\"] [part=\"chip-remove\"] {{ min-width: {MIN_TARGET_SIZE}px;
                   min-height: {MIN_TARGET_SIZE}px; padding: 0; border-radius: 999px;
                   color: inherit; background: transparent; font-size: 0.875rem; }}
         [part=\"chips\"] [part=\"chip-edit\"] {{ min-height: {MIN_TARGET_SIZE}px; padding: 0;
                   color: inherit; text-align: start; text-decoration: underline dotted;
                   text-underline-offset: 3px; }}
         [part=\"chips\"] [part=\"chip-remove\"]:hover {{
                   background: color-mix(in oklab, currentColor 18%, transparent); }}
         [part=\"chips\"] [part=\"chips-clear\"] {{ font-weight: 400;
                   color: var({INK_MUTED_PROPERTY}); }}
         /* The quick doors of the prototype (issue #34): dashed pills that open
            a dialog and a menu, both popovers like the column menu. */
         [part=\"toolbar\"] [part=\"add-filter\"], [part=\"toolbar\"] [part=\"add-grouping\"],
         [part=\"toolbar\"] [part=\"filter-builder\"] {{
                   border: 1px dashed var({LINE_STRONG_PROPERTY}); border-radius: 999px;
                   padding: 0 12px; }}
         [part=\"toolbar\"] button[aria-disabled=\"true\"] {{ opacity: 0.55; cursor: not-allowed; }}
         /* The page's own buttons and menu buttons (issue #531): an outline, so
            they read as actions and not as the switches around them. */
         [part=\"toolbar\"] [part=\"toolbar-item\"] {{ border: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part=\"toolbar-item\"][aria-haspopup=\"menu\"]::after {{ content: \"\\25BE\" / \"\";
                   margin-inline-start: 0.4em; }}
         [part=\"filter-builder-dialog\"] {{ width: min(44rem, 100vw - 2rem); max-height: calc(100vh - 2rem);
                   overflow: auto; padding: 16px; }}
         [part=\"filter-builder-dialog\"]::backdrop {{ background: rgb(0 0 0 / 0.32); }}
         [part=\"filter-builder-dialog\"] form, [part=\"filter-builder-dialog\"] [data-group],
         [part=\"filter-builder-dialog\"] [data-members] {{ display: flex; flex-direction: column;
                   gap: 10px; margin: 0; min-width: 0; }}
         [part=\"filter-builder-dialog\"] h2 {{ margin: 0; font-size: 0.9375rem; font-weight: 600; }}
         [part=\"filter-builder-dialog\"] fieldset {{ padding: 10px;
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 8px); }}
         [part=\"filter-builder-dialog\"] legend {{ padding: 0 4px; font-weight: 600; }}
         [part=\"filter-builder-dialog\"] [data-cond], [part=\"filter-builder-dialog\"] [data-join],
         [part=\"filter-builder-dialog\"] [data-group-actions] {{ display: flex; flex-wrap: wrap;
                   align-items: end; gap: 8px; }}
         [part=\"filter-builder-dialog\"] [data-join] {{ align-items: center; }}
         [part=\"filter-builder-dialog\"] [data-cond] label {{ display: flex; flex-direction: column;
                   gap: 2px; flex: 1 1 9rem; min-width: 0; color: var({INK_MUTED_PROPERTY}); }}
         [part=\"filter-builder-dialog\"] [data-cond] label[hidden] {{ display: none; }}
         [part=\"filter-builder-dialog\"] input[type=\"checkbox\"] {{ align-self: start;
                   inline-size: 20px; min-height: 32px; margin: 0; }}
         [part=\"filter-builder-dialog\"] [aria-invalid=\"true\"] {{ border-width: 2px;
                   border-color: var({INK_PROPERTY}); }}
         [part=\"filter-builder-dialog\"] :disabled {{ opacity: 0.6; }}
         [part=\"filter-builder-dialog\"] [data-group-actions] button,
         [part=\"filter-builder-dialog\"] [data-cond] button {{
                   border: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part=\"filter-builder-dialog\"] :focus-visible {{
                   outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight; outline-offset: 1px; }}
         [part=\"record-dialog\"] {{ width: min(34rem, 100vw - 2rem); max-height: calc(100vh - 2rem);
                   overflow: auto; padding: 16px; }}
         [part=\"record-dialog\"]::backdrop {{ background: rgb(0 0 0 / 0.32); }}
         [part=\"record-dialog\"] form, [part=\"record-dialog\"] [data-record-fields] {{ display: flex;
                   flex-direction: column; gap: 10px; margin: 0; min-width: 0; }}
         [part=\"record-dialog\"] h2 {{ margin: 0; font-size: 0.9375rem; font-weight: 600; }}
         [part=\"record-dialog\"] [data-record-field] {{ display: flex; flex-direction: column; gap: 2px;
                   min-width: 0; }}
         [part=\"record-dialog\"] label {{ color: var({INK_MUTED_PROPERTY}); }}
         [part=\"record-dialog\"] :is(select, input:not([type=\"checkbox\"])) {{ font: inherit;
                   min-height: 32px; box-sizing: border-box; padding: 0 8px; min-width: 0; width: 100%; }}
         [part=\"record-dialog\"] input[type=\"checkbox\"] {{ align-self: start; inline-size: 20px;
                   min-height: 32px; margin: 0; }}
         [part=\"record-dialog\"] [data-record-error], [part=\"record-dialog\"] [data-dialog-problem] {{
                   color: var({INK_PROPERTY}); font-weight: 600; }}
         [part=\"record-dialog\"] [data-record-error]::before {{ content: \"\\26A0\\FE0E \" / \"\"; }}
         [part=\"record-dialog\"] [aria-invalid=\"true\"] {{ border-width: 2px;
                   border-color: var({INK_PROPERTY}); }}
         [part=\"record-dialog\"] :disabled {{ opacity: 0.6; }}
         [part=\"record-dialog\"] [data-dialog-actions] {{ display: flex; justify-content: flex-end; gap: 8px; }}
         [part=\"record-dialog\"] [data-dialog-actions] button {{ min-height: 32px; padding: 0 14px;
                   border: 1px solid var({LINE_STRONG_PROPERTY}); }}
         [part=\"record-dialog\"] :focus-visible {{
                   outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight; outline-offset: 1px; }}
         [part=\"filter-dialog\"], [part=\"grouping-menu\"], [part=\"filter-builder-dialog\"], [part=\"record-dialog\"] {{
                   box-sizing: border-box; background: var({SURFACE_PROPERTY}); color: var({INK_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 12px);
                   box-shadow: 0 12px 32px rgb(0 0 0 / 0.16);
                   font-family: var({FONT_PROPERTY}); font-size: 0.8125rem; }}
         [part=\"filter-dialog\"], [part=\"grouping-menu\"] {{ position: fixed; inset: auto; margin: 0; }}
         [part=\"filter-dialog\"] {{ width: 19.5rem; padding: 14px; }}
         [part=\"filter-dialog\"]:popover-open {{ display: flex; flex-direction: column; gap: 10px; }}
         [part=\"filter-dialog\"] [data-dialog-title] {{ font-weight: 600; font-size: 0.875rem; }}
         [part=\"filter-dialog\"] label {{ display: grid; grid-template-columns: 5rem 1fr;
                   align-items: center; gap: 8px; color: var({INK_MUTED_PROPERTY}); }}
         [part=\"filter-dialog\"] label[hidden] {{ display: none; }}
         :is([part=\"filter-dialog\"], [part=\"filter-builder-dialog\"]) :is(select, input) {{ font: inherit;
                   min-height: 32px; box-sizing: border-box; padding: 0 8px; min-width: 0;
                   color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 7px); }}
         :is([part=\"filter-dialog\"], [part=\"filter-builder-dialog\"]) [data-dialog-problem] {{
                   margin: 0; font-weight: 600; }}
         :is([part=\"filter-dialog\"], [part=\"filter-builder-dialog\"]) [data-dialog-problem][hidden] {{
                   display: none; }}
         :is([part=\"filter-dialog\"], [part=\"filter-builder-dialog\"]) [data-dialog-actions] {{
                   display: flex; justify-content: flex-end; gap: 8px; }}
         :is([part=\"filter-dialog\"], [part=\"filter-builder-dialog\"]) button {{ font: inherit; font-weight: 500; min-height: 30px;
                   min-width: {MIN_TARGET_SIZE}px; padding: 0 12px; border: 0; cursor: pointer;
                   color: var({INK_PROPERTY}); background: transparent;
                   border-radius: min(var({RADIUS_PROPERTY}), 7px); }}
         [part=\"filter-dialog\"] [data-dialog-action=\"apply\"],
         [part=\"filter-builder-dialog\"] [type=\"submit\"] {{ background: var({ACCENT_PROPERTY});
                   color: var({ON_ACCENT_PROPERTY}); }}
         [part=\"grouping-menu\"] {{ min-width: 15rem; padding: 6px; }}
         [part=\"grouping-menu\"] [role=\"menuitem\"] {{ display: flex; align-items: center;
                   min-height: 34px; padding: 0 8px; cursor: pointer;
                   font-family: var({FONT_MONO_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 6px); }}
         [part=\"grouping-menu\"] [role=\"menuitem\"]:hover {{ background: var({HOVER_PROPERTY}); }}
         [part=\"grouping-menu\"] [role=\"menuitem\"]:focus {{
                   outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight;
                   outline-offset: calc(-1 * var({FOCUS_WIDTH_PROPERTY})); }}
         /* The facet sidebar (point 66). */
         [part=\"body\"] {{ flex: 1 1 0; min-height: 0; display: flex; }}
         [part=\"body\"] > [part=\"viewport\"] {{ flex: 1 1 0; min-width: 0; }}
         [part=\"facets\"] {{ flex: 0 0 15.5rem; overflow-y: auto; box-sizing: border-box;
                   padding: 0.75rem var({PAD_PROPERTY}); display: flex; flex-direction: column;
                   gap: 1rem; background: var({SURFACE_2_PROPERTY});
                   border-inline-end: 1px solid var({LINE_PROPERTY}); }}
         [part=\"facets-head\"] {{ display: flex; justify-content: space-between;
                   align-items: center; gap: 0.5rem; }}
         [part=\"facets-head\"] {{ font-weight: 600; }}
         [part=\"facets-head\"] button {{ font: inherit; font-size: 0.8125rem; font-weight: 500;
                   min-height: {MIN_TARGET_SIZE}px; padding: 0; border: 0; cursor: pointer;
                   color: var({ACCENT_INK_PROPERTY}); background: transparent; }}
         [part=\"facet\"] button {{ font: inherit; min-height: 28px; padding: 0 10px;
                   cursor: pointer; color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 7px); font-size: 0.8125rem; }}
         [part=\"facet-cost\"] {{ color: var({INK_MUTED_PROPERTY}); font-size: 0.85em; }}
         [part=\"facet\"] {{ border: 0; margin: 0; padding: 0; display: flex;
                   flex-direction: column; gap: 0.25rem; min-width: 0; }}
         [part=\"facet\"] legend {{ padding: 0 0 0.25rem; font-size: 0.85em;
                   color: var({INK_MUTED_PROPERTY}); }}
         [part=\"facet-value\"] {{ display: flex; align-items: center; gap: 0.5rem;
                   min-height: {MIN_TARGET_SIZE}px; }}
         [part=\"facet-value\"] input {{ min-width: {MIN_TARGET_SIZE}px;
                   min-height: {MIN_TARGET_SIZE}px; margin: 0; accent-color: var({ACCENT_PROPERTY}); }}
         [part=\"facet-value\"] [part=\"facet-count\"], [part=\"facet-pill\"] [part=\"facet-count\"] {{
                   margin-inline-start: auto; font-family: var({FONT_MONO_PROPERTY}); font-size: 0.85em;
                   color: var({INK_MUTED_PROPERTY}); }}
         [part=\"facet-pills\"] {{ display: flex; flex-wrap: wrap; gap: 0.375rem; }}
         [part=\"facet-pill\"] {{ display: inline-flex; gap: 0.375rem; align-items: center;
                   border: 1px solid var({LINE_STRONG_PROPERTY}); background: var({SURFACE_PROPERTY}); }}
         [part=\"facet-pill\"][aria-pressed=\"true\"] {{ border-color: var({ACCENT_PROPERTY});
                   background: var({ACCENT_SOFT_PROPERTY}); color: var({ACCENT_INK_PROPERTY}); }}
         [part=\"facet-bounds\"] {{ display: grid; grid-template-columns: 1fr 1fr; gap: 0.375rem; }}
         [part=\"facet-bounds\"] label {{ display: flex; flex-direction: column; gap: 0.125rem;
                   font-size: 0.85em; color: var({INK_MUTED_PROPERTY}); min-width: 0; }}
         [part=\"facet-bounds\"] input {{ font: inherit; min-height: 32px; min-width: 0;
                   box-sizing: border-box; padding: 0 8px;
                   color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 7px); }}
         /* The search field (point 67). */
         [part=\"search\"] {{ position: relative; display: flex; align-items: center; gap: 0.5rem;
                   padding: 0.375rem var({PAD_PROPERTY}); }}
         [part=\"toolbar\"] > [part=\"search\"] > [part=\"search-input\"] {{ max-width: none; }}
         /* The magnifier is drawn, and not read: the field has its label. */
         [part=\"search\"]::before {{ content: \"\\2315\" / \"\"; position: absolute;
                   inset-inline-start: calc(var({PAD_PROPERTY}) + 0.75rem); pointer-events: none;
                   color: var({INK_MUTED_PROPERTY}); }}
         [part=\"toolbar\"] > [part=\"search\"]::before {{ inset-inline-start: 0.75rem; }}
         [part=\"search-input\"] {{ flex: 1 1 18rem; max-width: 32rem; font: inherit;
                   min-height: 36px; box-sizing: border-box; padding: 0; padding-inline: 2rem 0.75rem;
                   color: var({INK_PROPERTY}); background: var({SURFACE_2_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 9px); }}
         [part=\"search-input\"][data-query] {{ font-family: var({FONT_MONO_PROPERTY}); }}
         [part=\"search-hint\"] {{ font-size: 0.75em; padding: 0.2em 0.5em; border-radius: 5px;
                   background: var({ACCENT_SOFT_PROPERTY}); color: var({ACCENT_INK_PROPERTY}); }}
         [part=\"search-hint\"][hidden], [part=\"search-list\"][hidden] {{ display: none; }}
         [part=\"search-list\"] {{ position: absolute; top: 100%; inset-inline-start: var({PAD_PROPERTY}); z-index: 5;
                   margin: 0; padding: 6px; list-style: none; min-width: 16rem;
                   background: var({SURFACE_PROPERTY}); border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 10px);
                   box-shadow: 0 12px 32px rgb(0 0 0 / 0.16); }}
         [part=\"search-list\"] [role=\"option\"] {{ display: flex; justify-content: space-between;
                   gap: 1rem; min-height: 32px; align-items: center; padding: 0 8px;
                   border-radius: 6px; cursor: pointer; font-family: var({FONT_MONO_PROPERTY}); }}
         [part=\"search-list\"] [role=\"option\"][aria-selected=\"true\"] {{
                   background: var({ACCENT_SOFT_PROPERTY}); color: var({ACCENT_INK_PROPERTY}); }}
         /* The empty state (point 68). */
         [part=\"empty\"] {{ display: flex; flex-direction: column; align-items: center;
                   gap: 0.75rem; padding: 3rem 1.5rem; text-align: center; }}
         [part=\"empty\"][hidden], [part=\"empty-reset\"][hidden] {{ display: none; }}
         [part=\"empty-text\"] {{ margin: 0; color: var({INK_MUTED_PROPERTY}); }}
         [part=\"empty-reset\"] {{ font: inherit; min-height: 32px; padding: 0 0.875rem;
                   color: var({INK_PROPERTY}); background: var({SURFACE_PROPERTY});
                   border: 1px solid var({LINE_STRONG_PROPERTY});
                   border-radius: min(var({RADIUS_PROPERTY}), 8px); }}
         /* Column presentation (point 60). Markers rather than inline styles,
            so the sheet decides what \"muted\" looks like and a page can still
            reach the cell through `::part(cell)`. */
         [data-align=\"end\"] {{ text-align: right; }}
         [data-align=\"center\"] {{ text-align: center; }}
         [data-align=\"start\"] {{ text-align: left; }}
         /* Right to left, start and end change sides (issue #320). The two
            rules above keep their computed `left` and `right` for a page
            that reads them. */
         [data-align=\"end\"]:dir(rtl) {{ text-align: left; }}
         [data-align=\"start\"]:dir(rtl) {{ text-align: right; }}
         /* Tabular figures on every number, not only on the mono columns:
            digits of the same magnitude have to stand under each other or the
            column cannot be read down. */
         td[data-align=\"end\"] {{ font-variant-numeric: tabular-nums; }}
         /* Values only: a group or total row reuses the pooled cells, and its
            label in the first column is not an `id` because the column is. */
         tr:not([data-kind]) td[data-mono] {{ font-family: var({FONT_MONO_PROPERTY}); }}
         tr:not([data-kind]) td[data-emphasis] {{ font-weight: 600; }}
         tr:not([data-kind]) td[data-muted] {{ color: var({INK_MUTED_PROPERTY}); }}
         /* A muted row (issue #534) is the muted ink on every cell that sets no
            colour of its own; the background is the row's, so the selection's
            tint and bar, the hover and the focus ring still show. */
         tbody tr[data-muted] {{ color: var({INK_MUTED_PROPERTY}); }}
         th {{ height: var({HEADER_HEIGHT_PROPERTY}); background: var({SURFACE_2_PROPERTY});
               color: var({INK_MUTED_PROPERTY}); text-align: start;
               font-size: 0.75rem; font-weight: 500; text-transform: uppercase;
               letter-spacing: 0.04em; }}
         [part=\"sort-direction\"], [part=\"sort-index\"] {{ text-transform: none; }}
         /* The focus ring never uses the accent: a pale accent would make it
            invisible, and the ring is not decoration. */
         th:focus, td:focus {{ outline: var({FOCUS_WIDTH_PROPERTY}) solid Highlight;
                               outline-offset: calc(-1 * var({FOCUS_WIDTH_PROPERTY})); }}
         /* Under a forced palette every computed colour is a system colour: a
            `color-mix` of two system colours resolves unpredictably, and the
            user's palette is the one that has to win. */
         @media (forced-colors: active) {{
           td[data-range] {{ outline: 2px solid Highlight; }}
           :host {{ {SURFACE_PROPERTY}: Canvas; {SURFACE_2_PROPERTY}: Canvas;
                    {INK_PROPERTY}: CanvasText; {INK_MUTED_PROPERTY}: CanvasText;
                    {LINE_PROPERTY}: CanvasText; {LINE_STRONG_PROPERTY}: CanvasText;
                    {ACCENT_PROPERTY}: Highlight; {ON_ACCENT_PROPERTY}: HighlightText;
                    {ACCENT_SOFT_PROPERTY}: Canvas; {ACCENT_INK_PROPERTY}: CanvasText;
                    {SELECTED_PROPERTY}: Canvas; {HOVER_PROPERTY}: Canvas;
                    {EDITABLE_PROPERTY}: transparent; }}
           /* The tint is gone here; the header's mark keeps the meaning. */
           [part=\"edit-mark\"] {{ forced-color-adjust: none; color: CanvasText; }}
           /* The chosen preset is the one segment with a ground. */
           [part=\"preset\"][aria-checked=\"true\"] {{ forced-color-adjust: none;
                    background: Highlight; color: HighlightText; }}
           /* A forced palette drops background images, and with them WebKit's
              drawn select arrow (above): the native select comes back, so it
              keeps its sign. Elsewhere the select is native already. */
           [part=\"filter\"] select, select[part=\"editor\"] {{ appearance: auto;
                             background-image: none; }}
           /* A forced palette drops `box-shadow` and the tint is `Canvas`, so
              the bar of a selected row (above) would be gone and the row
              looks like any other (WCAG 1.4.1, 1.4.11). A border is kept. */
           tbody tr[data-selected=\"true\"] > :first-child {{
                    border-inline-start: 4px solid Highlight; }}
           /* The muted ink is the ink here, so a muted row says it in the
              letters: slanted, which no palette takes away (1.4.1). */
           tbody tr[data-muted] {{ font-style: italic; }}
         }}
         @media (prefers-reduced-motion: reduce) {{
           * {{ animation-duration: 0.01ms !important; animation-iteration-count: 1 !important;
                transition-duration: 0.01ms !important; scroll-behavior: auto !important; }}
         }}"
    );
    styles
}

pub fn build_grid(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    skeleton: &GridSkeleton<'_>,
) -> GridNodes {
    let GridSkeleton {
        label,
        schema,
        pool,
        texts,
        declared,
        presentation,
        selection,
        column_menu,
        toolbar,
        filter_builder,
        edit_toggle,
        facets,
        search,
        actions,
        bands,
    } = *skeleton;
    let fields = schema.fields();
    let ncols = fields.len();

    let layout = element(buffer, nodes, Some(NodeId::ROOT), "div");
    buffer.push(Patch::SetAttribute {
        node: layout,
        name: "part".to_owned(),
        value: "layout".to_owned(),
    });
    // The toolbar and the chips (point 65), above the filter row. The search
    // field (point 67) is first — it is where a reader starts — and with a
    // toolbar it opens the toolbar's row, as in the prototype (issue #33).
    let tools = toolbar.then(|| {
        build_toolbar(
            buffer,
            nodes,
            layout,
            texts,
            search,
            filter_builder,
            !presentation.facets().is_empty(),
            facets,
            edit_toggle,
        )
    });
    if search && !toolbar {
        build_search(buffer, nodes, layout, texts);
    }
    let filter = build_filter(buffer, nodes, layout, fields, texts, skeleton.presentation);

    // Inside the filter row, not above it: a new row of its own would shrink
    // the viewport, and the viewport is what `PageUp`/`PageDown` step by. With a
    // toolbar it moves there, where the prototype has it — and where it stays
    // reachable when the reader hides the filter row.
    let columns = build_columns(
        buffer,
        nodes,
        tools.map_or(filter.container, |(_, row)| row),
        tools.map_or(filter.container, |(bar, _)| bar),
        declared,
        texts,
    );
    // The density closes the toolbar's row, after the column list's toggle.
    // The page's own items (issue #531) stand after the grid's controls: its
    // buttons, which the element draws in front of the slot, and the slot.
    if let Some((_, row)) = tools {
        build_density(buffer, nodes, row, texts);
        let slot = element(buffer, nodes, Some(row), "slot");
        buffer.push(Patch::SetAttribute {
            node: slot,
            name: "name".to_owned(),
            value: TOOLBAR_SLOT.to_owned(),
        });
    }
    // With facets, the viewport shares a row with the sidebar (point 66).
    // Without, the skeleton is exactly what it was: the wrapper would be one
    // more box around the viewport, and the viewport's height is what the
    // window math and `PageDown` are made of.
    let viewport_parent = if facets {
        let body = element(buffer, nodes, Some(layout), "div");
        buffer.push(Patch::SetAttribute {
            node: body,
            name: "part".to_owned(),
            value: "body".to_owned(),
        });
        let sidebar = element(buffer, nodes, Some(body), "div");
        // A scroller: out of the tab sequence, like the viewport below.
        for (name, value) in [("part", "facets"), ("role", "group"), ("tabindex", "-1")] {
            buffer.push(Patch::SetAttribute {
                node: sidebar,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        label_by(
            buffer,
            nodes,
            body,
            sidebar,
            "og-label-facets",
            &texts.facets_group,
            texts,
        );
        body
    } else {
        layout
    };
    let viewport = element(buffer, nodes, Some(viewport_parent), "div");
    buffer.push(Patch::SetAttribute {
        node: viewport,
        name: "part".to_owned(),
        value: "viewport".to_owned(),
    });
    // Firefox makes every scroll container a tab stop of its own, focusable
    // children or not: Shift+Tab from the header landed on this unnamed div
    // before reaching the filter row. The grid is one tab stop, and its keys
    // do the scrolling; `-1` takes the div out of the sequence and nothing else.
    // The filter row and the facets scroll too, and get the same.
    buffer.push(Patch::SetAttribute {
        node: viewport,
        name: "tabindex".to_owned(),
        value: "-1".to_owned(),
    });
    // Where am I (issue #525): a shadow at each edge with columns past it, and
    // the rows in sight while a fling or a thumb drag runs. Laid over the
    // viewport, not into it — inside, they would scroll with the rows — and
    // drawn only: what they show, the scroll bar and `aria-rowindex` say too.
    for part in ["edge-start", "edge-end", "scroll-position"] {
        let node = element(buffer, nodes, Some(viewport_parent), "div");
        for (name, value) in [("part", part), ("aria-hidden", "true")] {
            buffer.push(Patch::SetAttribute {
                node,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
    }

    // The footer (issue #33): the status line, and beside it where the
    // queries ran. The status line is the same live region as before; only
    // its place moved, below the rows. The source is not live — it changes
    // with every answer and would talk over the status line.
    let footer = element(buffer, nodes, Some(layout), "div");
    buffer.push(Patch::SetAttribute {
        node: footer,
        name: "part".to_owned(),
        value: "footer".to_owned(),
    });
    let status = build_status(buffer, nodes, footer, texts);
    // Where the focus is (issue #525): "Row 1,234 of 5,000 · Customer", or a
    // range's size and sums. Not live: the grid says every move already.
    let position = element(buffer, nodes, Some(footer), "span");
    buffer.push(Patch::SetAttribute {
        node: position,
        name: "part".to_owned(),
        value: "position".to_owned(),
    });
    set_lang(buffer, position, texts);
    // How the focused cell is edited, or that editing is locked (issue #523).
    // Not live, like the source: it changes with every move of the focus, and
    // the cells already say `aria-readonly`.
    let hint = element(buffer, nodes, Some(footer), "span");
    buffer.push(Patch::SetAttribute {
        node: hint,
        name: "part".to_owned(),
        value: "edit-hint".to_owned(),
    });
    set_lang(buffer, hint, texts);
    // The pager pages the rows above it, so it sits below them (issue #75),
    // between what the rows say and where they came from.
    let pager = build_pager(buffer, nodes, footer, texts);
    let source = element(buffer, nodes, Some(footer), "span");
    buffer.push(Patch::SetAttribute {
        node: source,
        name: "part".to_owned(),
        value: "source".to_owned(),
    });
    set_lang(buffer, source, texts);

    let table = element(buffer, nodes, Some(viewport), "table");
    buffer.push(Patch::SetAttribute {
        node: table,
        name: "role".to_owned(),
        value: "grid".to_owned(),
    });
    if let Some((name, value)) = mirror_label(label) {
        buffer.push(Patch::SetAttribute {
            node: table,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    buffer.push(Patch::SetAttribute {
        node: table,
        name: "aria-rowcount".to_owned(),
        value: "1".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: table,
        name: "aria-colcount".to_owned(),
        // The selection column counts when it is there: a reader told there are
        // five would look for a sixth.
        value: (ncols + usize::from(selection) + actions.len()).to_string(),
    });

    // Column bands (issue #319): a second header row. The bands stand in the
    // first one, each across its columns; the header of a column without a
    // band spans both rows, and the columns of a band have theirs in the
    // second. A grid without a band keeps the one row it always had.
    let banded = !bands.is_empty();
    let band_at = |col: usize| {
        bands
            .iter()
            .find(|(_, first, count)| (*first..first + count).contains(&col))
    };
    // A header cell says its column where the rows are not the columns in DOM
    // order; the selection column is the first when it is there.
    let leading = usize::from(selection);
    if banded {
        buffer.push(Patch::SetAttribute {
            node: table,
            name: BANDS_ATTRIBUTE.to_owned(),
            value: String::new(),
        });
        // In a fixed table layout the first row sizes the columns, and that
        // row now holds the bands: the widths go on a `<col>` per column
        // (`apply_widths` writes them by `data-width-col`).
        let colgroup = element(buffer, nodes, Some(table), "colgroup");
        for index in 0..leading + ncols + actions.len() {
            let col = element(buffer, nodes, Some(colgroup), "col");
            if (leading..leading + ncols).contains(&index) {
                buffer.push(Patch::SetAttribute {
                    node: col,
                    name: "data-width-col".to_owned(),
                    value: (index - leading).to_string(),
                });
            }
        }
    }
    let thead = element(buffer, nodes, Some(table), "thead");
    let header_row = element(buffer, nodes, Some(thead), "tr");
    buffer.push(Patch::SetAttribute {
        node: header_row,
        name: "aria-rowindex".to_owned(),
        value: "1".to_owned(),
    });
    let column_row = banded.then(|| {
        let row = element(buffer, nodes, Some(thead), "tr");
        buffer.push(Patch::SetAttribute {
            node: row,
            name: "aria-rowindex".to_owned(),
            value: "2".to_owned(),
        });
        row
    });
    // A header cell that is not under a band spans both header rows.
    let tall = |buffer: &mut PatchBuffer, th: NodeId, position: usize| {
        if banded {
            for (name, value) in [
                ("rowspan", "2".to_owned()),
                ("aria-colindex", (position + 1).to_string()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: th,
                    name: name.to_owned(),
                    value,
                });
            }
        }
    };
    let (select_all, select_all_mark) = if selection {
        // The selection column's header (point 61). A `<th>` like any other, so
        // the arrow keys reach it and a screen reader counts it; `Enter`/`Space` on
        // it selects every matching row — the same promise `Ctrl`+`A` already made,
        // now visible.
        let select_all = element(buffer, nodes, Some(header_row), "th");
        for (name, value) in [
            ("part", "select-all"),
            ("scope", "col"),
            // On the **cell**: this is what a pointer hits (44px wide, a row tall),
            // and WCAG 2.2 §2.5.8 measures the target, not the drawn box. The
            // widget below carries the role and the state.
            ("data-select", "all"),
        ] {
            buffer.push(Patch::SetAttribute {
                node: select_all,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        // The checkbox is the **span**, not the cell. `aria-checked` on a
        // `columnheader` is not allowed (axe says so, and it is right): a cell is
        // not a widget. The grid pattern answers this directly — when a cell holds
        // a single widget, the widget is the focusable element — so the roving
        // tabindex lands here and the cell stays a plain header.
        let select_all_mark = element(buffer, nodes, Some(select_all), "span");
        for (name, value) in [
            ("role", "checkbox"),
            ("part", "select-mark"),
            ("tabindex", "-1"),
            ("aria-checked", "false"),
        ] {
            buffer.push(Patch::SetAttribute {
                node: select_all_mark,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        // A word, not the glyph: "✓" read aloud is not a promise anybody can act
        // on, and what this selects is **every matching row**, not the page.
        buffer.push(Patch::SetAttribute {
            node: select_all_mark,
            name: "aria-label".to_owned(),
            value: texts.select_all.clone(),
        });
        // The label is our sentence, so the language sits here — and not on the
        // `<th>`, whose siblings hold the page's column names (point 39, and the
        // lesson of phase E (k)).
        set_lang(buffer, select_all_mark, texts);
        tall(buffer, select_all, 0);
        (Some(select_all), Some(select_all_mark))
    } else {
        (None, None)
    };

    let mut header_cells = Vec::with_capacity(ncols);
    let mut band_cells = Vec::with_capacity(bands.len());
    for (col, field) in fields.iter().enumerate() {
        let band = band_at(col);
        // The band's cell, before the first of its columns. It is a header of
        // the group of columns under it (`scope="colgroup"`), so a data cell
        // has two headers: its band and its column.
        if let Some((name, first, count)) = band
            && *first == col
        {
            let th = element(buffer, nodes, Some(header_row), "th");
            // The columns it spans, each a word of its own: the cell is found
            // by any of them (`[data-band~="2"]`).
            let spanned = (*first..first + count)
                .map(|col| col.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            for (attribute, value) in [
                ("part", "band".to_owned()),
                ("scope", "colgroup".to_owned()),
                ("colspan", count.to_string()),
                ("id", format!("{BAND_ID_PREFIX}{first}")),
                (BAND_ATTRIBUTE, spanned),
                ("aria-colindex", (leading + first + 1).to_string()),
                ("tabindex", "-1".to_owned()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: th,
                    name: attribute.to_owned(),
                    value,
                });
            }
            let label = element(buffer, nodes, Some(th), "span");
            buffer.push(Patch::SetText {
                node: label,
                text: name.clone(),
            });
            band_cells.push(BandNodes {
                cell: th,
                first: *first,
                count: *count,
            });
        }
        let th = element(
            buffer,
            nodes,
            Some(match (band, column_row) {
                (Some(_), Some(row)) => row,
                _ => header_row,
            }),
            "th",
        );
        match band {
            Some(_) => {
                for (attribute, value) in [
                    ("id", format!("{COLUMN_ID_PREFIX}{col}")),
                    ("aria-colindex", (leading + col + 1).to_string()),
                ] {
                    buffer.push(Patch::SetAttribute {
                        node: th,
                        name: attribute.to_owned(),
                        value,
                    });
                }
            }
            None => tall(buffer, th, leading + col),
        }
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "part".to_owned(),
            value: "header".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "scope".to_owned(),
            value: "col".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "data-col".to_owned(),
            value: col.to_string(),
        });
        // The header lines up with the values under it, or the column reads
        // as two columns.
        for (marker, value) in presentation.markers(field.name.as_str(), field.data_type) {
            buffer.push(Patch::SetAttribute {
                node: th,
                name: marker.to_owned(),
                value,
            });
        }
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "aria-sort".to_owned(),
            value: "none".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "tabindex".to_owned(),
            value: "-1".to_owned(),
        });
        // The column name lives in its own span so the sort marks can be added
        // as further, `aria-hidden` spans without touching the name: the header's
        // accessible name stays the column, and the direction is announced once,
        // through `aria-sort`. Reading order is name, direction, order index —
        // "customer ▲ 2".
        let name = element(buffer, nodes, Some(th), "span");
        // The page's title for the column where it gave one (issue #66).
        buffer.push(Patch::SetText {
            node: name,
            text: texts.column(field.name.as_str()).to_owned(),
        });
        // Lock or pencil, drawn by the stylesheet from the header's
        // `data-edit` (issue #523); empty and hidden otherwise.
        marker(buffer, nodes, th, "edit-mark");
        let direction = marker(buffer, nodes, th, "sort-direction");
        let index = marker(buffer, nodes, th, "sort-index");
        // The column menu (point 64): a pointer target only. The keyboard path
        // is `Alt`+`↓` on the cell itself, said by `aria-keyshortcuts` — a
        // focusable button in here would be a second tab stop inside the grid,
        // next to the cell that already holds the roving tabindex.
        if column_menu {
            buffer.push(Patch::SetAttribute {
                node: th,
                name: "aria-keyshortcuts".to_owned(),
                value: "Alt+ArrowDown".to_owned(),
            });
            let button = element(buffer, nodes, Some(th), "span");
            // A name on hover for what the pointer finds (issue #570); the
            // button stays out of the accessibility tree and the tab order —
            // the key and the cell itself are the keyboard path.
            for (name, value) in [
                ("part", "column-menu-button"),
                ("aria-hidden", "true"),
                ("title", texts.cell_column_menu.as_str()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: button,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            buffer.push(Patch::SetText {
                node: button,
                text: "\u{22EF}".to_owned(),
            });
        }
        header_cells.push(GridHeaderNodes {
            cell: th,
            direction,
            index,
        });
    }

    // The action columns (issue #189): headers named by the label, so the
    // column says what its buttons do. Not sortable, not filterable.
    let mut action_headers = Vec::with_capacity(actions.len());
    for (index, action) in actions.iter().enumerate() {
        let th = element(buffer, nodes, Some(header_row), "th");
        for (name, value) in [
            ("part", "action-header"),
            ("scope", "col"),
            ("data-col", &(ncols + index).to_string()),
            ("tabindex", "-1"),
        ] {
            buffer.push(Patch::SetAttribute {
                node: th,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        let name = element(buffer, nodes, Some(th), "span");
        buffer.push(Patch::SetText {
            node: name,
            text: action.label.clone(),
        });
        tall(buffer, th, leading + ncols + index);
        action_headers.push(th);
    }

    let tbody = element(buffer, nodes, Some(table), "tbody");
    set_style(buffer, tbody, "position: relative; height: 0px;");

    let mut rows = Vec::with_capacity(pool);
    for _ in 0..pool {
        let tr = element(buffer, nodes, Some(tbody), "tr");
        buffer.push(Patch::SetAttribute {
            node: tr,
            name: "part".to_owned(),
            value: "row".to_owned(),
        });
        set_style(buffer, tr, ROW_HIDDEN_STYLE);
        let mut cells = Vec::with_capacity(ncols);
        let (select, select_mark) = if selection {
            let select = element(buffer, nodes, Some(tr), "td");
            for (name, value) in [
                ("part", "select"),
                ("data-select", "row"),
                ("tabindex", "-1"),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: select,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            let select_mark = element(buffer, nodes, Some(select), "span");
            // Decoration: the row already says whether it is selected
            // (`aria-selected`), and a second voice per row would double every
            // announcement.
            buffer.push(Patch::SetAttribute {
                node: select_mark,
                name: "aria-hidden".to_owned(),
                value: "true".to_owned(),
            });
            buffer.push(Patch::SetAttribute {
                node: select_mark,
                name: "part".to_owned(),
                value: "select-mark".to_owned(),
            });
            (Some(select), Some(select_mark))
        } else {
            (None, None)
        };

        for (col, field) in fields.iter().enumerate() {
            let td = element(buffer, nodes, Some(tr), "td");
            buffer.push(Patch::SetAttribute {
                node: td,
                name: "part".to_owned(),
                value: "cell".to_owned(),
            });
            buffer.push(Patch::SetAttribute {
                node: td,
                name: "data-col".to_owned(),
                value: col.to_string(),
            });
            // The presentation of point 60. It belongs in the skeleton, not in
            // the per-frame patch: a pool cell always shows the same column, so
            // writing these once is the whole cost of them.
            for (marker, value) in presentation.markers(field.name.as_str(), field.data_type) {
                buffer.push(Patch::SetAttribute {
                    node: td,
                    name: marker.to_owned(),
                    value,
                });
            }
            // Under a band a cell names both its headers, the band first —
            // "Address, City" — instead of leaving it to each browser to find
            // the cell that spans its column (issue #319).
            if let Some((_, first, _)) = band_at(col) {
                buffer.push(Patch::SetAttribute {
                    node: td,
                    name: "headers".to_owned(),
                    value: format!("{BAND_ID_PREFIX}{first} {COLUMN_ID_PREFIX}{col}"),
                });
            }
            buffer.push(Patch::SetAttribute {
                node: td,
                name: "tabindex".to_owned(),
                value: "-1".to_owned(),
            });
            cells.push(td);
        }
        // One cell per action, with the button the pointer hits. The cell is
        // what the roving tabindex lands on; `Enter` and `Space` on it press
        // the button, which is not a tab stop of its own.
        let mut action_cells = Vec::with_capacity(actions.len());
        for (index, action) in actions.iter().enumerate() {
            let td = element(buffer, nodes, Some(tr), "td");
            for (name, value) in [
                ("part", "action-cell"),
                ("data-col", &(ncols + index).to_string()),
                ("data-action", action.id.as_str()),
                ("tabindex", "-1"),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: td,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            let button = element(buffer, nodes, Some(td), "button");
            for (name, value) in [
                ("type", "button"),
                ("part", "action"),
                ("tabindex", "-1"),
                ("data-action", action.id.as_str()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: button,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            buffer.push(Patch::SetText {
                node: button,
                text: action.label.clone(),
            });
            action_cells.push((td, button));
        }
        rows.push(GridRowNodes {
            row: tr,
            select,
            select_mark,
            cells,
            actions: action_cells,
        });
    }

    // The empty state (point 68): drawn by the element when a result has no
    // rows. It sits in the viewport, under the header, where the rows would
    // be — and says nothing aloud: the status line already said "No matches",
    // and a second voice would be the doubling phase E (o) made visible.
    let empty = element(buffer, nodes, Some(viewport), "div");
    for (name, value) in [("part", "empty"), ("hidden", "")] {
        buffer.push(Patch::SetAttribute {
            node: empty,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, empty, texts);
    let sentence = element(buffer, nodes, Some(empty), "p");
    buffer.push(Patch::SetAttribute {
        node: sentence,
        name: "part".to_owned(),
        value: "empty-text".to_owned(),
    });
    let reset = element(buffer, nodes, Some(empty), "button");
    for (name, value) in [
        ("type", "button"),
        ("part", "empty-reset"),
        ("data-empty-reset", ""),
    ] {
        buffer.push(Patch::SetAttribute {
            node: reset,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    buffer.push(Patch::SetText {
        node: reset,
        text: texts.empty_reset.clone(),
    });

    GridNodes {
        filter,
        status,
        source,
        edit_hint: hint,
        position,
        viewport,
        tbody,
        table,
        select_all,
        select_all_mark,
        header_cells,
        bands: band_cells,
        action_headers,
        rows,
        pager,
        columns,
        empty,
    }
}

/// Builds the search field (point 67): an ARIA combobox — the text field, a
/// listbox of column suggestions it controls, and the hint that says an input
/// reads as a filter. The listbox is filled by the element as the reader
/// types; `aria-activedescendant` moves through it while the focus stays in the
/// field, as the combobox pattern has it.
fn build_search(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
) {
    let attribute = |buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str| {
        buffer.push(Patch::SetAttribute {
            node,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    };
    let row = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, row, "part", "search");

    let input = element(buffer, nodes, Some(row), "input");
    for (name, value) in [
        ("type", "text"),
        ("part", "search-input"),
        ("role", "combobox"),
        ("aria-autocomplete", "list"),
        ("aria-expanded", "false"),
        ("aria-controls", "og-search-list"),
        ("autocomplete", "off"),
        ("spellcheck", "false"),
    ] {
        attribute(buffer, input, name, value);
    }
    label_by(
        buffer,
        nodes,
        row,
        input,
        "og-label-search",
        &texts.search_label,
        texts,
    );
    attribute(buffer, input, "placeholder", &texts.search_placeholder);

    let hint = element(buffer, nodes, Some(row), "span");
    attribute(buffer, hint, "part", "search-hint");
    attribute(buffer, hint, "hidden", "");
    set_lang(buffer, hint, texts);
    buffer.push(Patch::SetText {
        node: hint,
        text: texts.search_hint.clone(),
    });

    let list = element(buffer, nodes, Some(row), "ul");
    for (name, value) in [
        ("part", "search-list"),
        ("role", "listbox"),
        ("id", "og-search-list"),
        ("hidden", ""),
    ] {
        attribute(buffer, list, name, value);
    }
    label_by(
        buffer,
        nodes,
        row,
        list,
        "og-label-suggestions",
        &texts.search_suggestions,
        texts,
    );
}

/// Builds the toolbar and the (empty) chip group (point 65); answers the
/// toolbar's node and its row of buttons, into which the column list's toggle
/// and the density are then put (its panel goes into the toolbar, after the
/// row).
///
/// A labelled `group` of ordinary buttons, **outside** `role="grid"`, like the
/// filter row: `role="toolbar"` would promise arrow-key movement between the
/// controls, and a promise not kept is worse than the plainer role. The chips
/// are filled by the element from the view, because the filters live in the
/// filter row's fields rather than in the grid state.
#[allow(clippy::too_many_arguments)]
fn build_toolbar(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
    search: bool,
    filter_builder: bool,
    has_facets: bool,
    facets_shown: bool,
    edit_toggle: Option<bool>,
) -> (NodeId, NodeId) {
    let attribute = |buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str| {
        buffer.push(Patch::SetAttribute {
            node,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    };
    let bar = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, bar, "part", "toolbar");
    attribute(buffer, bar, "role", "group");
    label_by(
        buffer,
        nodes,
        parent,
        bar,
        "og-label-toolbar",
        &texts.toolbar_group,
        texts,
    );

    if search {
        build_search(buffer, nodes, bar, texts);
    }

    // The buttons in a row of their own, without a part (issue #77): no box on
    // a wide grid, one row that scrolls sideways on a narrow one.
    let row = element(buffer, nodes, Some(bar), "div");
    attribute(buffer, row, "data-toolbar-row", "");
    // Not a stop of its own (issue #157): Firefox makes a scroll container
    // keyboard-focusable, which put an unnamed stop before the first button.
    // Every button is reachable by `Tab` and scrolls into view when focused,
    // so the row has nothing to offer a keyboard.
    attribute(buffer, row, "tabindex", "-1");

    // The two quick doors of the prototype (issue #34): a filter through a
    // small dialog, a grouping level through a menu. Each opens its popup,
    // built when it opens, like the column menu.
    for (key, popup, text) in [
        ("add-filter", "dialog", &texts.add_filter),
        ("add-grouping", "menu", &texts.add_grouping),
    ] {
        let button = element(buffer, nodes, Some(row), "button");
        attribute(buffer, button, "type", "button");
        attribute(buffer, button, "part", key);
        attribute(buffer, button, "data-toolbar", key);
        attribute(buffer, button, "aria-haspopup", popup);
        attribute(buffer, button, "aria-expanded", "false");
        buffer.push(Patch::SetText {
            node: button,
            text: text.clone(),
        });
        set_lang(buffer, button, texts);
    }

    // The builder of the nested filter (issue #324), with `filter-builder`.
    // A modal dialog, so the button has nothing to say about an expanded
    // state — while the dialog is open, nobody reaches the button.
    if filter_builder {
        let builder = element(buffer, nodes, Some(row), "button");
        attribute(buffer, builder, "type", "button");
        attribute(buffer, builder, "part", "filter-builder");
        attribute(buffer, builder, "data-toolbar", "filter-builder");
        attribute(buffer, builder, "aria-haspopup", "dialog");
        buffer.push(Patch::SetText {
            node: builder,
            text: texts.filter_builder.clone(),
        });
        set_lang(buffer, builder, texts);
    }

    let toggle = element(buffer, nodes, Some(row), "button");
    attribute(buffer, toggle, "type", "button");
    attribute(buffer, toggle, "part", "filter-row-toggle");
    attribute(buffer, toggle, "data-toolbar", "filter-row");
    attribute(buffer, toggle, "aria-pressed", "true");
    buffer.push(Patch::SetText {
        node: toggle,
        text: texts.filter_row_toggle.clone(),
    });
    set_lang(buffer, toggle, texts);

    // The facet switch, only where there are facets to show (point 66).
    if has_facets {
        let switch = element(buffer, nodes, Some(row), "button");
        attribute(buffer, switch, "type", "button");
        attribute(buffer, switch, "part", "facets-toggle");
        attribute(buffer, switch, "data-toolbar", "facets");
        attribute(buffer, switch, "aria-pressed", &facets_shown.to_string());
        buffer.push(Patch::SetText {
            node: switch,
            text: texts.facets_toggle.clone(),
        });
        set_lang(buffer, switch, texts);
    }

    // The switch for editing (issue #527): pressed while editing is on, so the
    // lock the page set at first is a button that unlocks.
    if let Some(pressed) = edit_toggle {
        let switch = element(buffer, nodes, Some(row), "button");
        attribute(buffer, switch, "type", "button");
        attribute(buffer, switch, "part", "edit-toggle");
        attribute(buffer, switch, "data-toolbar", "edit");
        attribute(buffer, switch, "aria-pressed", &pressed.to_string());
        buffer.push(Patch::SetText {
            node: switch,
            text: texts.edit_toggle.clone(),
        });
        set_lang(buffer, switch, texts);
    }

    let chips = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, chips, "part", "chips");
    attribute(buffer, chips, "role", "group");
    label_by(
        buffer,
        nodes,
        parent,
        chips,
        "og-label-chips",
        &texts.chips_group,
        texts,
    );
    attribute(buffer, chips, "hidden", "");
    (bar, row)
}

/// The density switch (point 58): three buttons in a labelled group, at the
/// end of the toolbar's row.
fn build_density(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    bar: NodeId,
    texts: &GridTexts,
) {
    let attribute = |buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str| {
        buffer.push(Patch::SetAttribute {
            node,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    };
    let density = element(buffer, nodes, Some(bar), "div");
    attribute(buffer, density, "part", "density");
    attribute(buffer, density, "role", "group");
    attribute(buffer, density, "aria-label", &texts.density_group);
    set_lang(buffer, density, texts);
    for (name, ..) in DENSITIES {
        let button = element(buffer, nodes, Some(density), "button");
        attribute(buffer, button, "type", "button");
        attribute(buffer, button, "data-density", name);
        attribute(
            buffer,
            button,
            "aria-pressed",
            if *name == "normal" { "true" } else { "false" },
        );
        buffer.push(Patch::SetText {
            node: button,
            text: texts.density(name).to_owned(),
        });
    }
}

/// Builds the column-visibility group (plan point 36).
///
/// One `<input type="checkbox">` with a `<label>` per **declared** column — the
/// hidden ones included, or there would be no way back. The group is empty
/// (and hidden) when the grid has no columns yet.
fn build_columns(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    panel_parent: NodeId,
    declared: &[(String, bool)],
    texts: &GridTexts,
) -> ColumnsNodes {
    // A panel under its button (issue #101), not a permanent list: a grid with
    // twenty columns would otherwise carry twenty checkboxes above its data
    // forever. It stays open while columns are ticked — the one control of the
    // toolbar that takes several choices in a row.
    let toggle = element(buffer, nodes, Some(parent), "button");
    for (name, value) in [
        ("type", "button"),
        ("part", "columns-toggle"),
        ("aria-expanded", "false"),
        ("aria-controls", "og-columns"),
    ] {
        buffer.push(Patch::SetAttribute {
            node: toggle,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    buffer.push(Patch::SetText {
        node: toggle,
        text: texts.columns_group.clone(),
    });
    // The toggle carries the word, so the toggle carries its language — not the
    // container below, whose children are column names (see `set_lang`).
    set_lang(buffer, toggle, texts);

    let container = element(buffer, nodes, Some(panel_parent), "div");
    for (name, value) in [
        ("part", "columns"),
        ("id", "og-columns"),
        ("role", "group"),
        ("popover", "auto"),
    ] {
        buffer.push(Patch::SetAttribute {
            node: container,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    label_by(
        buffer,
        nodes,
        parent,
        container,
        "og-label-columns",
        &texts.columns_group,
        texts,
    );

    let mut boxes = Vec::with_capacity(declared.len());
    for (name, visible) in declared {
        let label = element(buffer, nodes, Some(container), "label");
        buffer.push(Patch::SetAttribute {
            node: label,
            name: "part".to_owned(),
            value: "column-toggle".to_owned(),
        });
        let input = element(buffer, nodes, Some(label), "input");
        for (attribute, value) in [("type", "checkbox"), ("data-column", name.as_str())] {
            buffer.push(Patch::SetAttribute {
                node: input,
                name: attribute.to_owned(),
                value: value.to_owned(),
            });
        }
        if *visible {
            buffer.push(Patch::SetAttribute {
                node: input,
                name: "checked".to_owned(),
                value: String::new(),
            });
        }
        // The column name is the label's text, so it is the accessible name —
        // and it is the page's word, in the page's language, not ours.
        let text = element(buffer, nodes, Some(label), "span");
        buffer.push(Patch::SetText {
            node: text,
            text: texts.column(name).to_owned(),
        });
        boxes.push((input, name.clone()));
    }

    ColumnsNodes {
        toggle,
        container,
        boxes,
    }
}

/// Builds the status line (point 41): the one live region of the grid.
///
/// It is created with the skeleton and never removed, so an announcement is a
/// text change in a region assistive technology already observes — a region that
/// only appears when something goes wrong is announced unreliably. `role`
/// already implies `aria-live="polite"`; the attribute is written out because
/// the status is the contract of this point, not an implementation detail.
/// `data-state` carries the state for `::part(status)` styling.
fn build_status(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
) -> NodeId {
    let status = element(buffer, nodes, Some(parent), "p");
    for (name, value) in [
        ("part", "status"),
        ("role", "status"),
        ("aria-live", "polite"),
        ("data-state", status_state(&GridStatus::Loading)),
    ] {
        buffer.push(Patch::SetAttribute {
            node: status,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, status, texts);
    buffer.push(Patch::SetText {
        node: status,
        text: status_text(texts, &GridStatus::Loading, 0),
    });
    status
}

/// Builds the paging controls (plan point 38).
///
/// Built once and hidden while the grid virtualizes, so switching `page-size`
/// on and off does not rebuild the skeleton. Ordinary `<button>`s in a labelled
/// group **outside** the grid table: the keyboard reaches them with `Tab`, and
/// the grid's own matrix stays exactly as it was.
fn build_pager(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
) -> PagerNodes {
    let container = element(buffer, nodes, Some(parent), "div");
    for (name, value) in [("part", "pager"), ("role", "group"), ("hidden", "")] {
        buffer.push(Patch::SetAttribute {
            node: container,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, container, texts);

    // A glyph to see, the words to hear (issue #75): the buttons show « ‹ › »
    // and are named by the texts, which the container's `lang` covers.
    let button = |buffer: &mut PatchBuffer,
                  nodes: &mut NodeAllocator,
                  part: &str,
                  glyph: &str,
                  label: &str|
     -> NodeId {
        let node = element(buffer, nodes, Some(container), "button");
        for (name, value) in [("type", "button"), ("part", part), ("aria-label", label)] {
            buffer.push(Patch::SetAttribute {
                node,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        buffer.push(Patch::SetText {
            node,
            text: glyph.to_owned(),
        });
        node
    };

    let first = button(buffer, nodes, "page-first", "\u{ab}", &texts.page_first);
    let previous = button(
        buffer,
        nodes,
        "page-previous",
        "\u{2039}",
        &texts.page_previous,
    );
    let label = element(buffer, nodes, Some(container), "span");
    buffer.push(Patch::SetAttribute {
        node: label,
        name: "part".to_owned(),
        value: "page-label".to_owned(),
    });
    let next = button(buffer, nodes, "page-next", "\u{203a}", &texts.page_next);
    let last = button(buffer, nodes, "page-last", "\u{bb}", &texts.page_last);

    PagerNodes {
        container,
        first,
        previous,
        next,
        last,
        label,
    }
}

/// Builds the type-agnostic filter row: one operator `select` and one value
/// `input` per column, plus a clear button (point 18).
///
/// It sits **outside** the `role="grid"` table (`part="filter"`), so the grid's
/// roving tabindex and keyboard matrix are untouched; the controls are ordinary
/// focusable form elements. Each control is labelled with its column name via
/// `aria-label` (all references stay inside the shadow root, E8/R6).
fn build_filter(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    fields: &[Field],
    texts: &GridTexts,
    presentation: &crate::presentation::ColumnStyles,
) -> FilterNodes {
    let container = element(buffer, nodes, Some(parent), "div");
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "part".to_owned(),
        value: "filter".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "data-filter".to_owned(),
        value: String::new(),
    });
    // It scrolls sideways when narrow, so Firefox would make it a tab stop of
    // its own — out of the sequence, like the viewport (`build_grid`).
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "tabindex".to_owned(),
        value: "-1".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "role".to_owned(),
        value: "group".to_owned(),
    });
    label_by(
        buffer,
        nodes,
        parent,
        container,
        "og-label-filter",
        &texts.filter_group,
        texts,
    );
    // The fields stand in a track inside the row, which is the scroller. A
    // pinned field is `sticky` in the track: WebKit keeps it in place right to
    // left only when it is a child of a box that is wider than the scroller,
    // and not a child of the scroller itself, which is the flex row (#379).
    let track = element(buffer, nodes, Some(container), "div");
    buffer.push(Patch::SetAttribute {
        node: track,
        name: "data-filter-track".to_owned(),
        value: String::new(),
    });

    let mut columns = Vec::with_capacity(fields.len());
    for (col, field) in fields.iter().enumerate() {
        let group = element(buffer, nodes, Some(track), "span");
        buffer.push(Patch::SetAttribute {
            node: group,
            name: "data-filter-field".to_owned(),
            value: String::new(),
        });
        set_style(
            buffer,
            group,
            "display: inline-flex; align-items: center; gap: 0.25rem;",
        );

        // The comparison sits inside the field, as a button (issue #96): one
        // field per column, as wide as the column, with a sensible default
        // per type. The button opens a menu of what the type allows; its name
        // says the column and the comparison, the element keeps it current.
        let operator = element(buffer, nodes, Some(group), "button");
        for (name, value) in [
            ("type", "button".to_owned()),
            ("part", "filter-operator".to_owned()),
            ("data-col", col.to_string()),
            ("aria-haspopup", "menu".to_owned()),
            ("aria-expanded", "false".to_owned()),
            ("aria-label", texts.operator_label(field.name.as_str())),
        ] {
            buffer.push(Patch::SetAttribute {
                node: operator,
                name: name.to_owned(),
                value,
            });
        }
        // Its name is our word with the column's, the one place no `lang` can
        // be right for both (as for the `select` it replaces); ours wins, so a
        // reader hears the comparison in the language it is written in.
        set_lang(buffer, operator, texts);

        let input = element(buffer, nodes, Some(group), "input");
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "type".to_owned(),
            value: "text".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "part".to_owned(),
            value: "filter-value".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "data-col".to_owned(),
            value: col.to_string(),
        });
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "aria-label".to_owned(),
            value: texts.value_label(field.name.as_str()),
        });
        // A scaled integer column is typed as the scaled number (issue #537):
        // the element reads the field, and writes it, by this attribute.
        let scale = presentation.scale(field.name.as_str());
        if let Some(scale) = scale {
            buffer.push(Patch::SetAttribute {
                node: input,
                name: "data-scale".to_owned(),
                value: scale.to_string(),
            });
        }

        // A boolean column's value is a choice of three (issue #60): no
        // filter, yes, no. A checkbox cannot say "no filter", and its `value`
        // is `on` whether it is ticked or not. Built for every column, because
        // the type only arrives with the first answer; shown for booleans only.
        //
        // A lookup column's value is a choice as well (issue #326): no filter,
        // or one of the labels — the option's `value` is the key, which is
        // what the filter compares and the view holds. The page said so, so
        // it is known here and shown from the start.
        let lookup = presentation.lookup(field.name.as_str());
        let choice = element(buffer, nodes, Some(group), "select");
        for (name, value) in [
            ("part", "filter-value".to_owned()),
            ("data-value-col", col.to_string()),
            ("aria-label", texts.value_label(field.name.as_str())),
        ] {
            buffer.push(Patch::SetAttribute {
                node: choice,
                name: name.to_owned(),
                value,
            });
        }
        buffer.push(Patch::SetAttribute {
            node: if lookup.is_some() { input } else { choice },
            name: "hidden".to_owned(),
            value: String::new(),
        });
        let mut option = |buffer: &mut PatchBuffer, value: &str, text: &str, ours: bool| {
            let option = element(buffer, nodes, Some(choice), "option");
            buffer.push(Patch::SetAttribute {
                node: option,
                name: "value".to_owned(),
                value: value.to_owned(),
            });
            buffer.push(Patch::SetText {
                node: option,
                text: text.to_owned(),
            });
            if ours {
                set_lang(buffer, option, texts);
            }
        };
        match lookup {
            // The labels are the page's words; only *any* is ours.
            Some(lookup) => {
                option(buffer, "", &texts.filter_any, true);
                for (key, label) in lookup.entries() {
                    option(buffer, key, label, false);
                }
            }
            None => {
                set_lang(buffer, choice, texts);
                for (value, text) in [
                    ("", &texts.filter_any),
                    ("true", &texts.boolean_true),
                    ("false", &texts.boolean_false),
                ] {
                    option(buffer, value, text, false);
                }
            }
        }
        columns.push(FilterColumnNodes {
            operator,
            input,
            choice,
            lookup: lookup.is_some(),
            scale,
        });
    }

    let clear = element(buffer, nodes, Some(track), "button");
    buffer.push(Patch::SetAttribute {
        node: clear,
        name: "type".to_owned(),
        value: "button".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: clear,
        name: "part".to_owned(),
        value: "filter-clear".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: clear,
        name: "data-filter-clear".to_owned(),
        value: String::new(),
    });
    buffer.push(Patch::SetText {
        node: clear,
        text: texts.clear.clone(),
    });
    set_lang(buffer, clear, texts);

    FilterNodes {
        container,
        clear,
        columns,
    }
}

/// Updates the skeleton in one frame: sizes the sizer, refreshes the header and
/// the result count and recycles the pool rows for the current window.
///
/// `slots` is the slot → logical row assignment (computed by [`assign_pool`]).
/// `pinned_slot` is the slot holding the focused cell: it is left completely
/// untouched, so the focused DOM node keeps its `data-row` and the browser keeps
/// the focus. Every other slot gets its new `aria-rowindex`, `data-row`, text
/// and `translateY` — no node is created or removed.
///
/// `sorts` is the whole sort list in order (point 18): a column's `aria-sort`
/// reflects its key and, when more than one key is active, its 1-based position
/// is shown in the header's `aria-hidden` index span.
#[allow(clippy::too_many_arguments)]
pub fn patch_grid(
    buffer: &mut PatchBuffer,
    nodes: &GridNodes,
    state: &GridState,
    slots: &[Option<u64>],
    active: ActiveCell,
    sorts: &[(String, &str)],
    pinned_slot: Option<usize>,
    row_height: u64,
    texts: &GridTexts,
    format: &dyn CellFormat,
    paging: Paging,
    grouping: Option<&crate::grouping::Grouping>,
    tree: Option<&crate::tree::Tree>,
    picked: Option<&crate::grouping::Picked>,
    panels: &Panels,
) {
    let fields = state.schema().fields();
    // The rows shown: the result's and the ones the reader added (issue #183).
    let total_count = state.row_count();
    // The panels in the page's own rows (issue #318); none while the sizer is
    // capped, where a row's place is the scale's and not a sum.
    let capped = paging.size.is_none() && is_capped(paging.rows, row_height);
    let local_panels: Vec<(u64, u64)> = if capped || grouping.is_some() || tree.is_some() {
        Vec::new()
    } else {
        panels
            .iter()
            .filter(|(row, _)| *row >= paging.base)
            .map(|(row, px)| (row - paging.base, *px))
            .collect()
    };
    let panel_px: u64 = local_panels.iter().map(|(_, px)| px).sum();
    let place = RowPlace {
        row_height,
        shift: paging.shift,
        capped,
        panels: &local_panels,
    };

    // **The one place the role is decided** (F2): a grouped grid is a
    // `treegrid`, an ungrouped one a `grid`. Kept here, and nowhere else, so
    // that the screen-reader run of point 71 can turn it back with one line if
    // the switch at run time turns out to be louder than the lie it avoids.
    buffer.push(Patch::SetAttribute {
        node: nodes.table,
        name: "role".to_owned(),
        value: if grouping.is_some() || tree.is_some() {
            "treegrid"
        } else {
            "grid"
        }
        .to_owned(),
    });

    buffer.push(Patch::SetAttribute {
        node: nodes.tbody,
        name: "style".to_owned(),
        value: format!(
            "position: relative; height: {}px;",
            if paging.size.is_some() {
                paging.rows * row_height + panel_px
            } else {
                sizer_height(paging.rows, row_height) + panel_px
            }
        ),
    });
    buffer.push(Patch::SetAttribute {
        node: nodes.table,
        name: "aria-rowcount".to_owned(),
        value: (paging.rows + nodes.header_rows() + local_panels.len() as u64).to_string(),
    });
    // Rows can be selected, several at once (`Shift`+`Space`, `Ctrl`+`A`) —
    // except while grouped without a `row-key`, where a selection would name
    // display positions (`picked` is the selection by key, issue #322). The
    // table says so; the rows below say nothing of a selection they cannot
    // have.
    let offered = grouping.is_none() || picked.is_some();
    if offered {
        buffer.push(Patch::SetAttribute {
            node: nodes.table,
            name: "aria-multiselectable".to_owned(),
            value: "true".to_owned(),
        });
    } else {
        buffer.push(Patch::RemoveAttribute {
            node: nodes.table,
            name: "aria-multiselectable".to_owned(),
        });
    }
    patch_pager(buffer, &nodes.pager, paging, total_count, texts);

    // The select-all header, in its three states (point 61).
    if let Some(mark) = nodes.select_all_mark {
        let all = match picked {
            // By key the selection counts records, and "all" is every row
            // of the filter — grouped, open or not.
            Some(picked) => {
                let rows = grouping.map_or(state.total_count(), |grouping| grouping.row_count());
                if picked.covers(rows) {
                    CheckState::On
                } else if picked.is_empty() {
                    CheckState::Off
                } else {
                    CheckState::Mixed
                }
            }
            None => select_all_state(state.selection().len(), total_count),
        };
        buffer.push(Patch::SetAttribute {
            node: mark,
            name: "tabindex".to_owned(),
            value: tabindex_for(active == ActiveCell::SelectAll).to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: mark,
            name: "aria-checked".to_owned(),
            value: all.as_str().to_owned(),
        });
        buffer.push(Patch::SetText {
            node: mark,
            text: check_glyph(all).to_owned(),
        });
    }

    buffer.push(Patch::SetAttribute {
        node: nodes.status,
        name: "data-state".to_owned(),
        value: status_state(state.status()).to_owned(),
    });
    buffer.push(Patch::SetText {
        node: nodes.status,
        text: match (grouping, tree) {
            // "57 matches" for 52 rows and five group headers would be false:
            // under grouping the display list is longer than the result.
            (Some(grouping), _) => status_line_counting(texts, state, grouping.row_count()),
            // A tree counts its matches (T5), not the rows it shows.
            (None, Some(tree)) => status_line_counting(texts, state, tree.matches()),
            (None, None) => status_line(texts, state),
        },
    });

    // The filter row follows the schema: which operators a column offers and what
    // kind of input it takes are decided by its type, which only exists once a
    // result has arrived (point 51).
    for (col, column) in nodes.filter.columns.iter().enumerate() {
        let Some(field) = fields.get(col) else {
            continue;
        };
        // What the operator menu offers; a boolean has its choice of any /
        // yes / no instead, and no button (issue #96).
        buffer.push(Patch::SetAttribute {
            node: column.operator,
            name: "data-ops".to_owned(),
            value: operators_of(field.data_type, field.nullable, column.lookup).join(" "),
        });
        if field.data_type == DataType::Bool && !column.lookup {
            buffer.push(Patch::SetAttribute {
                node: column.operator,
                name: "hidden".to_owned(),
                value: String::new(),
            });
        } else {
            buffer.push(Patch::RemoveAttribute {
                node: column.operator,
                name: "hidden".to_owned(),
            });
        }
        // A scaled column's value is typed in the page's notation, which no
        // `type="number"` reads (issue #537): a text field for decimals.
        buffer.push(Patch::SetAttribute {
            node: column.input,
            name: "type".to_owned(),
            value: if column.scale.is_some() {
                "text".to_owned()
            } else {
                input_type(field.data_type).to_owned()
            },
        });
        if column.scale.is_some() {
            buffer.push(Patch::SetAttribute {
                node: column.input,
                name: "inputmode".to_owned(),
                value: "decimal".to_owned(),
            });
        }
        // One value control per column is shown: the choice for a boolean,
        // the input for everything else.
        let (shown, hidden) = if field.data_type == DataType::Bool || column.lookup {
            (column.choice, column.input)
        } else {
            (column.input, column.choice)
        };
        buffer.push(Patch::RemoveAttribute {
            node: shown,
            name: "hidden".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: hidden,
            name: "hidden".to_owned(),
            value: String::new(),
        });
        match input_step(field.data_type).filter(|_| column.scale.is_none()) {
            Some(step) => buffer.push(Patch::SetAttribute {
                node: column.input,
                name: "step".to_owned(),
                value: step,
            }),
            None => buffer.push(Patch::RemoveAttribute {
                node: column.input,
                name: "step".to_owned(),
            }),
        }
    }

    for band in &nodes.bands {
        let is_active = matches!(
            active,
            ActiveCell::Band { col } if (band.first..band.first + band.count).contains(&col)
        );
        buffer.push(Patch::SetAttribute {
            node: band.cell,
            name: "tabindex".to_owned(),
            value: tabindex_for(is_active).to_owned(),
        });
    }
    for (index, th) in nodes.action_headers.iter().enumerate() {
        buffer.push(Patch::SetAttribute {
            node: *th,
            name: "tabindex".to_owned(),
            value: tabindex_for(
                active
                    == ActiveCell::Header {
                        col: fields.len() + index,
                    },
            )
            .to_owned(),
        });
    }
    for (col, header) in nodes.header_cells.iter().enumerate() {
        let key = fields
            .get(col)
            .and_then(|field| sort_position(sorts, field.name.as_str()));
        buffer.push(Patch::SetAttribute {
            node: header.cell,
            name: "aria-sort".to_owned(),
            // One header at a time (ARIA 1.2): the primary key. The others show
            // their order and direction in the header's `aria-hidden` marks.
            value: key
                .filter(|position| *position == 0)
                .map_or("none", |position| aria_sort(sorts[position].1))
                .to_owned(),
        });
        // A further key says its place instead: a hidden node the element keeps
        // (`SORT_KEY_ID_PREFIX`), the header described by it.
        match key.filter(|position| *position > 0) {
            Some(position) => buffer.push(Patch::SetAttribute {
                node: header.cell,
                name: "aria-describedby".to_owned(),
                value: format!("{SORT_KEY_ID_PREFIX}{}", position + 1),
            }),
            None => buffer.push(Patch::RemoveAttribute {
                node: header.cell,
                name: "aria-describedby".to_owned(),
            }),
        }
        buffer.push(Patch::SetAttribute {
            node: header.cell,
            name: "tabindex".to_owned(),
            value: tabindex_for(active == ActiveCell::Header { col }).to_owned(),
        });
        // The aggregate a column shows in groups (point 63), drawn as a glyph
        // next to the name — the cells themselves say the word.
        let aggregate = grouping.and_then(|grouping| {
            fields.get(col).and_then(|field| {
                grouping
                    .aggregates()
                    .iter()
                    .find(|(column, _)| column == field.name.as_str())
                    .map(|(_, function)| function.as_str())
            })
        });
        match aggregate {
            Some(function) => buffer.push(Patch::SetAttribute {
                node: header.cell,
                name: "data-aggregate".to_owned(),
                value: function.to_owned(),
            }),
            None => buffer.push(Patch::RemoveAttribute {
                node: header.cell,
                name: "data-aggregate".to_owned(),
            }),
        }
        // Both marks come from the same key as `aria-sort`, so what is seen and
        // what is announced cannot drift apart.
        buffer.push(Patch::SetText {
            node: header.direction,
            text: key
                .map(|position| direction_glyph(sorts[position].1))
                .unwrap_or_default()
                .to_owned(),
        });
        let index = if sorts.len() > 1 {
            key.map(|position| (position + 1).to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        buffer.push(Patch::SetText {
            node: header.index,
            text: index,
        });
    }

    for (slot, row_nodes) in nodes.rows.iter().enumerate() {
        if Some(slot) == pinned_slot {
            // The pinned slot keeps its `data-row`, its text and its position —
            // rewriting them would move the row out from under the focus. Its
            // **selection** still has to follow, or selecting the row you are
            // standing on would show nothing: `aria-selected` touches neither
            // identity nor focus.
            if let Some(row) = slots.get(slot).copied().flatten() {
                // Past [`MAX_SIZER_PX`] the rows move with the shift, the pinned
                // one too: only its `transform` is written, which neither
                // blurs nor re-reads it.
                if place.capped {
                    set_style(buffer, row_nodes.row, &row_style(row, place));
                }
                // A panel opened or closed above the focused row moves it, and
                // its index; the same two writes, which keep the focus.
                if !place.panels.is_empty() {
                    let local = row.saturating_sub(paging.base);
                    set_style(buffer, row_nodes.row, &row_style(local, place));
                    buffer.push(Patch::SetAttribute {
                        node: row_nodes.row,
                        name: "aria-rowindex".to_owned(),
                        value: (local
                            + 1
                            + nodes.header_rows()
                            + panels_before(place.panels, local))
                        .to_string(),
                    });
                }
                // A group header is exactly what the focus stands on when it is
                // toggled — the fourth time the pin of point 17 meets a feature
                // (phase E (i)). Its own label and `aria-expanded` are rewritten;
                // its position and identity are not, so the focus stays.
                if let Some(grouping) = grouping
                    && let Some(
                        item @ (crate::grouping::Item::Group { .. }
                        | crate::grouping::Item::Total { .. }),
                    ) = grouping.item_at(row)
                {
                    patch_group_row(buffer, row_nodes, &item, grouping, fields, texts, format);
                    continue;
                }
                // A tree's node the focus stands on — the one just opened or
                // closed: its state is rewritten, its place is not.
                if let Some(entry) = tree.and_then(|tree| tree.entry_at(row)) {
                    let local = row.saturating_sub(paging.base);
                    patch_tree_row(buffer, row_nodes, entry, local, place);
                }
                let selected = state.is_selected(row);
                selection_attributes(buffer, row_nodes.row, selected, offered);
                patch_row_muted(buffer, row_nodes.row, state.row_muted(row));
                if let (Some(cell), Some(mark)) = (row_nodes.select, row_nodes.select_mark) {
                    buffer.push(Patch::SetAttribute {
                        node: cell,
                        name: "tabindex".to_owned(),
                        value: tabindex_for(active == ActiveCell::Select { row }).to_owned(),
                    });
                    // The mark is decoration: the row already carries
                    // `aria-selected`, and a second voice per row would double
                    // every announcement (point 61).
                    buffer.push(Patch::SetText {
                        node: mark,
                        text: check_glyph(if selected {
                            CheckState::On
                        } else {
                            CheckState::Off
                        })
                        .to_owned(),
                    });
                }
            }
            continue;
        }
        match slots.get(slot).copied().flatten() {
            Some(row) => {
                let local = row.saturating_sub(paging.base);
                set_style(buffer, row_nodes.row, &row_style(local, place));
                buffer.push(Patch::SetAttribute {
                    node: row_nodes.row,
                    name: "aria-rowindex".to_owned(),
                    value: (local + 1 + nodes.header_rows() + panels_before(place.panels, local))
                        .to_string(),
                });
                // Under grouping a position is a group header or a data row, and
                // the same pooled `<tr>` draws either — so scrolling still adds
                // no node, grouped or not (point 17's promise, kept).
                let item = grouping.and_then(|grouping| grouping.item_at(row));
                if let (
                    Some(grouping),
                    Some(
                        item @ (crate::grouping::Item::Group { .. }
                        | crate::grouping::Item::Total { .. }),
                    ),
                ) = (grouping, &item)
                {
                    for (col, cell) in row_nodes.cells.iter().enumerate() {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "data-row".to_owned(),
                            value: row.to_string(),
                        });
                        let is_active = active == ActiveCell::Data(CellRef::new(row, col));
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "tabindex".to_owned(),
                            value: tabindex_for(is_active).to_owned(),
                        });
                        for name in ["data-changed", "data-state", "aria-invalid"] {
                            buffer.push(Patch::RemoveAttribute {
                                node: *cell,
                                name: name.to_owned(),
                            });
                        }
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "part".to_owned(),
                            value: "cell".to_owned(),
                        });
                    }
                    if let (Some(cell), Some(mark)) = (row_nodes.select, row_nodes.select_mark) {
                        buffer.push(Patch::SetAttribute {
                            node: cell,
                            name: "tabindex".to_owned(),
                            value: tabindex_for(active == ActiveCell::Select { row }).to_owned(),
                        });
                        buffer.push(Patch::SetText {
                            node: mark,
                            text: String::new(),
                        });
                    }
                    patch_group_row(buffer, row_nodes, item, grouping, fields, texts, format);
                    patch_actions(buffer, row_nodes, row, fields.len(), active, false);
                    continue;
                }
                // A data row: one level deeper than the innermost group, or no
                // level at all when nothing is grouped.
                match grouping {
                    Some(grouping) => buffer.push(Patch::SetAttribute {
                        node: row_nodes.row,
                        name: "aria-level".to_owned(),
                        value: (grouping.levels() + 1).to_string(),
                    }),
                    None => buffer.push(Patch::RemoveAttribute {
                        node: row_nodes.row,
                        name: "aria-level".to_owned(),
                    }),
                }
                // Its place among the rows of its group: the pool holds about
                // forty rows, so assistive technology cannot count them itself.
                // A tree's node sets its own below.
                match &item {
                    Some(crate::grouping::Item::Row { offset, size, .. }) => {
                        for (name, value) in
                            [("aria-posinset", offset + 1), ("aria-setsize", *size)]
                        {
                            buffer.push(Patch::SetAttribute {
                                node: row_nodes.row,
                                name: name.to_owned(),
                                value: value.to_string(),
                            });
                        }
                    }
                    _ => {
                        for name in ["aria-posinset", "aria-setsize"] {
                            buffer.push(Patch::RemoveAttribute {
                                node: row_nodes.row,
                                name: name.to_owned(),
                            });
                        }
                    }
                }
                for name in ["aria-expanded", "data-kind", "data-level"] {
                    buffer.push(Patch::RemoveAttribute {
                        node: row_nodes.row,
                        name: name.to_owned(),
                    });
                }
                // A tree's node (issue #135): its depth, its place among its
                // siblings, whether it opens — the treegrid's own words.
                if let Some(entry) = tree.and_then(|tree| tree.entry_at(row)) {
                    patch_tree_row(buffer, row_nodes, entry, local, place);
                }
                // A slot that showed the total carried our `lang` on its label;
                // a value in it is the page's word again.
                if let Some(first) = row_nodes.cells.first() {
                    buffer.push(Patch::RemoveAttribute {
                        node: *first,
                        name: "lang".to_owned(),
                    });
                }
                // Selection is per **logical** row, so a recycled slot picks up
                // the state of whatever row it now shows — that is what makes a
                // selection survive scrolling (point 35). `data-selected` is the
                // styling hook; `aria-selected` is the announcement.
                let selected = state.is_selected(row);
                selection_attributes(buffer, row_nodes.row, selected, offered);
                patch_row_muted(buffer, row_nodes.row, state.row_muted(row));
                if let (Some(cell), Some(mark)) = (row_nodes.select, row_nodes.select_mark) {
                    buffer.push(Patch::SetAttribute {
                        node: cell,
                        name: "tabindex".to_owned(),
                        value: tabindex_for(active == ActiveCell::Select { row }).to_owned(),
                    });
                    // The mark is decoration: the row already carries
                    // `aria-selected`, and a second voice per row would double
                    // every announcement (point 61).
                    buffer.push(Patch::SetText {
                        node: mark,
                        text: check_glyph(if selected {
                            CheckState::On
                        } else {
                            CheckState::Off
                        })
                        .to_owned(),
                    });
                }
                patch_actions(buffer, row_nodes, row, fields.len(), active, true);
                let kind = state.row_kind(row);
                patch_added_row(buffer, row_nodes, state, kind, texts);
                // An added row waits for the page; its cells are marked the way
                // an edit nobody saved is (point 37).
                let waiting = matches!(kind, RowKind::Added(place)
                    if state.added().rows()[place].state != opengrid_grid::RowState::Saved);
                for (col, cell) in row_nodes.cells.iter().enumerate() {
                    buffer.push(Patch::SetAttribute {
                        node: *cell,
                        name: "data-row".to_owned(),
                        value: row.to_string(),
                    });
                    // A pooled cell that drew a group row a frame ago still
                    // carries its aggregate name; a data cell must not.
                    if grouping.is_some() {
                        for name in ["data-aggregate", "aria-label"] {
                            buffer.push(Patch::RemoveAttribute {
                                node: *cell,
                                name: name.to_owned(),
                            });
                        }
                    }
                    let reference = CellRef::new(row, col);
                    let is_active = active == ActiveCell::Data(reference);
                    buffer.push(Patch::SetAttribute {
                        node: *cell,
                        name: "tabindex".to_owned(),
                        value: tabindex_for(is_active).to_owned(),
                    });
                    // A cell the reader changed but nobody saved is marked —
                    // the grid shows what was typed and does not pretend it is
                    // stored (point 37).
                    if state.is_changed(reference) || waiting {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "data-changed".to_owned(),
                            value: "true".to_owned(),
                        });
                    } else {
                        buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "data-changed".to_owned(),
                        });
                    }
                    // What the page said became of the edit (issue #153). A
                    // failure is also said to whoever lands on the cell later.
                    let cell_state = state.cell_state(reference);
                    buffer.push(Patch::SetAttribute {
                        node: *cell,
                        name: "part".to_owned(),
                        value: cell_state
                            .map_or("cell", |cell_state| cell_state.part())
                            .to_owned(),
                    });
                    match cell_state {
                        Some(cell_state) => buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "data-state".to_owned(),
                            value: cell_state.as_str().to_owned(),
                        }),
                        None => buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "data-state".to_owned(),
                        }),
                    }
                    // The new row marks what it needs (issue #183): a required
                    // cell says so, and one a refused add lacked says why.
                    // A read-only one is filled by the page, not the reader (#523).
                    let required = kind == RowKind::Draft
                        && fields
                            .get(col)
                            .is_some_and(|field| state.added().requires(col, field));
                    if required {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "aria-required".to_owned(),
                            value: "true".to_owned(),
                        });
                    } else {
                        buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "aria-required".to_owned(),
                        });
                    }
                    let lacking = kind == RowKind::Draft && state.added().missing().contains(&col);
                    // What a validator or the page said about the value (issue #188).
                    let finding = state.finding(reference);
                    match &finding {
                        Some(finding) => {
                            buffer.push(Patch::SetAttribute {
                                node: *cell,
                                name: "data-validation".to_owned(),
                                value: finding.level.as_str().to_owned(),
                            });
                            // The sentence itself is a hidden node the cell is
                            // described by (`aria-describedby`, ARIA 1.1): the
                            // element writes it after the frame — see
                            // `sync_descriptions`.
                        }
                        None => {
                            buffer.push(Patch::RemoveAttribute {
                                node: *cell,
                                name: "data-validation".to_owned(),
                            });
                            // A tree names its context in the same attribute, on
                            // cells nobody edits (issue #135): not ours to clear.
                            if tree.is_none() {
                                buffer.push(Patch::RemoveAttribute {
                                    node: *cell,
                                    name: "aria-describedby".to_owned(),
                                });
                            }
                        }
                    }
                    let found_error = finding
                        .as_ref()
                        .is_some_and(|finding| finding.level == opengrid_grid::Level::Error);
                    if matches!(
                        cell_state,
                        Some(opengrid_grid::CellState::Error | opengrid_grid::CellState::Invalid)
                    ) || lacking
                        || found_error
                    {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "aria-invalid".to_owned(),
                            value: "true".to_owned(),
                        });
                    } else {
                        buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "aria-invalid".to_owned(),
                        });
                    }

                    // The cell being edited holds an `<input>`, not text: the
                    // element owns those nodes, and writing text here would
                    // throw the editor away mid-keystroke.
                    if state.editing() == Some(reference) {
                        continue;
                    }
                    // Display only (point 42): the value behind it is what the
                    // filter and the sort keep working on.
                    let text = state
                        .cell(reference)
                        .map(|value| format.text(col, value))
                        .unwrap_or_default();
                    // A tree's node with children shows its own value and its
                    // subtree's summary beside it (T7, #165), and says both.
                    let subtree = tree.and_then(|tree| {
                        subtree_cell(tree, row, col, fields, &text, texts, format)
                    });
                    match subtree {
                        Some((shown, said)) => {
                            buffer.push(Patch::SetAttribute {
                                node: *cell,
                                name: "aria-label".to_owned(),
                                value: said,
                            });
                            buffer.push(Patch::SetText {
                                node: *cell,
                                text: shown,
                            });
                        }
                        None => {
                            if tree.is_some() {
                                buffer.push(Patch::RemoveAttribute {
                                    node: *cell,
                                    name: "aria-label".to_owned(),
                                });
                            }
                            buffer.push(Patch::SetText { node: *cell, text });
                        }
                    }
                }
            }
            None => {
                set_style(buffer, row_nodes.row, ROW_HIDDEN_STYLE);
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: "aria-rowindex".to_owned(),
                });
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: "aria-selected".to_owned(),
                });
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: "data-selected".to_owned(),
                });
            }
        }
    }
}

/// The row-level marks of the rows the reader added (issue #183): the empty
/// row is named, an added row says what became of it. Every other row loses
/// them — a pooled `<tr>` is recycled.
fn patch_added_row(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    state: &GridState,
    kind: RowKind,
    texts: &GridTexts,
) {
    let set = |buffer: &mut PatchBuffer, name: &str, value: String| {
        buffer.push(Patch::SetAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
            value,
        });
    };
    let remove = |buffer: &mut PatchBuffer, name: &str| {
        buffer.push(Patch::RemoveAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
        });
    };
    match kind {
        RowKind::Draft => {
            set(buffer, "data-new-row", String::new());
            set(buffer, "aria-label", texts.new_row.clone());
            remove(buffer, "data-added");
        }
        RowKind::Added(place) => {
            set(
                buffer,
                "data-added",
                state.added().rows()[place].state.as_str().to_owned(),
            );
            remove(buffer, "data-new-row");
            remove(buffer, "aria-label");
        }
        RowKind::Source => {
            for name in ["data-new-row", "data-added", "aria-label"] {
                remove(buffer, name);
            }
        }
    }
}

/// The action cells of a row (issue #189): which row they are on, where the
/// roving tabindex is, and whether there is a button at all — a group header
/// or the total has no record to act on.
fn patch_actions(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    row: u64,
    first_col: usize,
    active: ActiveCell,
    is_record: bool,
) {
    for (index, (cell, button)) in row_nodes.actions.iter().enumerate() {
        buffer.push(Patch::SetAttribute {
            node: *cell,
            name: "data-row".to_owned(),
            value: row.to_string(),
        });
        let is_active = active == ActiveCell::Data(CellRef::new(row, first_col + index));
        buffer.push(Patch::SetAttribute {
            node: *cell,
            name: "tabindex".to_owned(),
            value: tabindex_for(is_active).to_owned(),
        });
        if is_record {
            buffer.push(Patch::RemoveAttribute {
                node: *button,
                name: "hidden".to_owned(),
            });
        } else {
            buffer.push(Patch::SetAttribute {
                node: *button,
                name: "hidden".to_owned(),
                value: String::new(),
            });
        }
    }
}

/// Writes a row's selection: the announcement and the styling hook.
///
/// `aria-selected` is what assistive technology reads; `data-selected` is what a
/// theme can shade. Both, because shading alone is not information
/// (WCAG 1.4.1) and an ARIA state alone is invisible.
/// Writes a group header — or the grand total — into a pooled row (points 62
/// and 63).
///
/// The label goes into the first data cell, as one sentence ("country: DE
/// (52 rows)", "Total (200 rows)"). Every column with a chosen aggregate gets
/// its value; the rest are emptied. The chevron is not text: it is drawn from
/// `aria-expanded` in the stylesheet, with an empty alternative, so it is seen
/// and not read twice — the state is already said by `aria-expanded` itself.
fn patch_group_row(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    item: &crate::grouping::Item,
    grouping: &crate::grouping::Grouping,
    fields: &[opengrid_types::Field],
    texts: &GridTexts,
    format: &dyn CellFormat,
) {
    use crate::grouping::Item;
    let (label, level, expanded, aggregates, kind, place) = match item {
        Item::Group {
            level,
            value,
            count,
            expanded,
            aggregates,
            position,
            siblings,
            ..
        } => {
            let column = grouping
                .by()
                .get(level - 1)
                .map(String::as_str)
                .unwrap_or_default();
            let value = group_value_text(value, column, fields, texts, format);
            (
                texts.group_row(column, &value, *count),
                *level,
                Some(*expanded),
                aggregates,
                "group",
                Some((*position, *siblings)),
            )
        }
        // The grand total is a row of its own, not one of the groups: counting
        // it in would make "group 3 of 7" say "of 8".
        Item::Total { count, aggregates } => {
            (texts.total_row(*count), 1, None, aggregates, "total", None)
        }
        Item::Row { .. } => return,
    };

    for (name, value) in [
        ("data-kind", kind.to_owned()),
        ("data-level", level.to_string()),
        ("aria-level", level.to_string()),
    ] {
        buffer.push(Patch::SetAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
            value,
        });
    }
    match place {
        Some((position, siblings)) => {
            for (name, value) in [("aria-posinset", position), ("aria-setsize", siblings)] {
                buffer.push(Patch::SetAttribute {
                    node: row_nodes.row,
                    name: name.to_owned(),
                    value: value.to_string(),
                });
            }
        }
        None => {
            for name in ["aria-posinset", "aria-setsize"] {
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: name.to_owned(),
                });
            }
        }
    }
    match expanded {
        Some(expanded) => buffer.push(Patch::SetAttribute {
            node: row_nodes.row,
            name: "aria-expanded".to_owned(),
            value: expanded.to_string(),
        }),
        // The total opens nothing, and `aria-expanded` on it would promise that
        // it does.
        None => buffer.push(Patch::RemoveAttribute {
            node: row_nodes.row,
            name: "aria-expanded".to_owned(),
        }),
    }
    // A group is not a record: it cannot be selected, and saying
    // `aria-selected="false"` about it would invite trying. Nor is it muted.
    for name in ["aria-selected", "data-selected"] {
        buffer.push(Patch::RemoveAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
        });
    }
    patch_row_muted(buffer, row_nodes.row, false);

    // One slice of values per chosen summary: a range answers two.
    let values = crate::grouping::split(grouping.aggregates(), aggregates);
    for (col, cell) in row_nodes.cells.iter().enumerate() {
        let chosen = fields.get(col).and_then(|field| {
            grouping
                .aggregates()
                .iter()
                .position(|(column, _)| column == field.name.as_str())
                .map(|index| (index, grouping.aggregates()[index].1))
        });
        // The first cell is the label, even when its column has an aggregate:
        // a row nobody can name is worse than one number fewer.
        let (text, aggregate) = if col == 0 {
            // The total's label is all ours ("Total (6 rows)"); a group's names
            // a column and a value, the page's words, so it claims no language.
            if kind == "total" && !texts.lang.trim().is_empty() {
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "lang".to_owned(),
                    value: texts.lang.clone(),
                });
            } else {
                buffer.push(Patch::RemoveAttribute {
                    node: *cell,
                    name: "lang".to_owned(),
                });
            }
            (label.clone(), None)
        } else if let Some((index, function)) = chosen {
            let value = values.get(index).copied().unwrap_or(&[]);
            (aggregate_text(function, col, value, format), Some(function))
        } else {
            (String::new(), None)
        };
        match aggregate {
            // An aggregate over nothing is NULL (S11): the cell stays empty and
            // draws no glyph — a "Σ" with no number beside it reads as a zero —
            // but it still *says* what it is, with the word every other missing
            // value gets. "Average: " would be half a sentence.
            Some(function) if text.is_empty() => {
                buffer.push(Patch::RemoveAttribute {
                    node: *cell,
                    name: "data-aggregate".to_owned(),
                });
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "aria-label".to_owned(),
                    value: texts.aggregate_cell(function, &texts.no_value),
                });
            }
            Some(function) => {
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "data-aggregate".to_owned(),
                    value: function.as_str().to_owned(),
                });
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "aria-label".to_owned(),
                    value: texts.aggregate_cell(function, &text),
                });
            }
            None => {
                for name in ["data-aggregate", "aria-label"] {
                    buffer.push(Patch::RemoveAttribute {
                        node: *cell,
                        name: name.to_owned(),
                    });
                }
            }
        }
        buffer.push(Patch::SetText { node: *cell, text });
    }
}

/// An aggregate as text.
///
/// `count` is a number of rows, whatever the column holds — a count of a
/// currency column printed as currency would be "€52.00" rows. Everything else
/// goes through the column's format, so a sum reads like the values it sums.
/// NULL (S11: a sum over nothing) is empty, not zero: zero would be a claim.
///
/// A range (F7) is its two ends, "from – to", each in the column's format; a
/// group whose rows all hold the same value shows it once, since "2.3.2026 –
/// 2.3.2026" says less than "2.3.2026".
/// What a tree node's cell shows and says when its column has a summary
/// and the node has children (T7, issue #165): its own value, then the
/// summary over its subtree — `120 · Σ 1,450`, said "120 · Σ 1,450, Sum of
/// the subtree". A leaf, or a column without a summary, gets `None`.
fn subtree_cell(
    tree: &crate::tree::Tree,
    row: u64,
    col: usize,
    fields: &[opengrid_types::Field],
    own: &str,
    texts: &GridTexts,
    format: &dyn CellFormat,
) -> Option<(String, String)> {
    use crate::presentation::Summary;
    use opengrid_query::AggregateFn;
    let entry = tree.entry_at(row)?;
    if entry.children == 0 {
        return None;
    }
    let name = fields.get(col)?.name.as_str();
    let index = tree
        .aggregates()
        .iter()
        .position(|(column, _)| column == name)?;
    let function = tree.aggregates()[index].1;
    let values = crate::grouping::split(tree.aggregates(), tree.aggregate_values(row)?);
    let total = aggregate_text(
        function,
        col,
        values.get(index).copied().unwrap_or(&[]),
        format,
    );
    // The glyph the group rows draw with CSS, written here: it sits between
    // two values, not before the cell. A range needs none — its dash says it.
    let glyph = match function {
        Summary::Fn(AggregateFn::Sum) => "\u{03A3} ",
        Summary::Fn(AggregateFn::Avg) => "\u{2300} ",
        Summary::Fn(AggregateFn::Count) => "# ",
        Summary::Fn(AggregateFn::Min) => "min ",
        Summary::Fn(AggregateFn::Max) => "max ",
        Summary::Range => "",
    };
    let join = |own: &str, total: &str| {
        if own.is_empty() {
            format!("{glyph}{total}")
        } else {
            format!("{own} \u{00B7} {glyph}{total}")
        }
    };
    // A node without a value of its own — a team lead who sells nothing —
    // says only its subtree's summary; "(no value)" first would be noise.
    // `shown` is what the name starts with (WCAG 2.5.3, Label in Name): the
    // cell's text.
    let said = |shown: &str, total: &str| {
        if own.is_empty() {
            texts.subtree_only(shown, function, total)
        } else {
            texts.subtree_cell(shown, own, function, total)
        }
    };
    // An aggregate over nothing is NULL (S11): the cell shows the node's own
    // value only, and says that the summary has none — in the name, which
    // starts with the cell's text and then has the word for none.
    if total.is_empty() {
        let none = &texts.no_value;
        return Some((own.to_owned(), said(&join(own, none), none)));
    }
    let shown = join(own, &total);
    let name = said(&shown, &total);
    Some((shown, name))
}

fn aggregate_text(
    summary: crate::presentation::Summary,
    col: usize,
    values: &[opengrid_types::Value],
    format: &dyn CellFormat,
) -> String {
    use crate::presentation::Summary;
    use opengrid_types::Value;
    match (summary, values) {
        (Summary::Range, [Value::Null, Value::Null]) => String::new(),
        (Summary::Range, [low, high]) if low == high => format.text(col, low),
        (Summary::Range, [low, high]) => {
            format!(
                "{} \u{2013} {}",
                format.text(col, low),
                format.text(col, high)
            )
        }
        (_, [Value::Null] | []) => String::new(),
        (Summary::Fn(opengrid_query::AggregateFn::Count), [value]) => {
            crate::formats::plain_text(value)
        }
        (_, [value, ..]) => format.text(col, value),
    }
}

/// The key of a group as a reader sees it.
///
/// NULL and the empty string are different groups (S10, S14) and get different
/// words — an empty label is silence to a screen reader, the reason
/// `noValue`/`emptyValue` exist since the pivot of point 32. Anything else goes
/// through the column's format, so a date key reads like the dates below it.
pub fn group_value_text(
    value: &opengrid_types::Value,
    column: &str,
    fields: &[opengrid_types::Field],
    texts: &GridTexts,
    format: &dyn CellFormat,
) -> String {
    match value {
        opengrid_types::Value::Null => texts.no_value.clone(),
        opengrid_types::Value::Utf8(text) if text.is_empty() => texts.empty_value.clone(),
        value => match fields
            .iter()
            .position(|field| field.name.as_str() == column)
        {
            Some(col) => format.text(col, value),
            None => crate::formats::plain_text(value),
        },
    }
}

/// The glyph of a checkbox in one of its three states.
///
/// Text, not an image or a pseudo-element: it survives forced colours, it
/// scales with the font, and it costs nothing. It is `aria-hidden` wherever it
/// appears — the state is on the cell, in words.
pub const fn check_glyph(state: CheckState) -> &'static str {
    match state {
        CheckState::On => "\u{2713}",
        CheckState::Mixed => "\u{2013}",
        CheckState::Off => "",
    }
}

/// What a checkbox says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Off,
    Mixed,
    On,
}

impl CheckState {
    /// The `aria-checked` value.
    pub const fn as_str(&self) -> &'static str {
        match self {
            CheckState::Off => "false",
            CheckState::Mixed => "mixed",
            CheckState::On => "true",
        }
    }
}

/// The selected rows as runs of adjacent rows, `(from, to)` both inclusive,
/// ascending — the `ranges` of `opengrid-selection-change` (issue #235). `rows`
/// is ascending, as the event promises; "select all" over 100 000 rows is one
/// run.
pub fn selection_ranges(rows: &[u64]) -> Vec<(u64, u64)> {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for &row in rows {
        match ranges.last_mut() {
            Some((_, to)) if *to + 1 == row => *to = row,
            _ => ranges.push((row, row)),
        }
    }
    ranges
}

/// The state of the select-all header for a selection over `total_count` rows.
///
/// **"All" means all matching rows, not the loaded page.** The grid holds one
/// window at a time; a header that said "all" about what happens to be on
/// screen would be a different promise from `Ctrl`+`A`, which has selected
/// every matching row since point 35.
pub fn select_all_state(selected: usize, total_count: u64) -> CheckState {
    if total_count == 0 || selected == 0 {
        CheckState::Off
    } else if selected as u64 >= total_count {
        CheckState::On
    } else {
        CheckState::Mixed
    }
}

fn selection_attributes(buffer: &mut PatchBuffer, row: NodeId, selected: bool, offered: bool) {
    // A grouped grid refuses `Space` and `Ctrl`+`A`: `aria-selected="false"`
    // would say "this can be selected" about rows that cannot.
    if !offered {
        for name in ["aria-selected", "data-selected"] {
            buffer.push(Patch::RemoveAttribute {
                node: row,
                name: name.to_owned(),
            });
        }
        return;
    }
    buffer.push(Patch::SetAttribute {
        node: row,
        name: "aria-selected".to_owned(),
        value: selected.to_string(),
    });
    if selected {
        buffer.push(Patch::SetAttribute {
            node: row,
            name: "data-selected".to_owned(),
            value: "true".to_owned(),
        });
    } else {
        buffer.push(Patch::RemoveAttribute {
            node: row,
            name: "data-selected".to_owned(),
        });
    }
}

/// A muted row (issue #534): the marker the sheet draws by, the part a page
/// reaches it through, and the hidden text it is described by. A pooled `<tr>`
/// is recycled, so a row that is not muted takes all three off again.
fn patch_row_muted(buffer: &mut PatchBuffer, row: NodeId, muted: bool) {
    let part = if muted { "row row-muted" } else { "row" };
    buffer.push(Patch::SetAttribute {
        node: row,
        name: "part".to_owned(),
        value: part.to_owned(),
    });
    if muted {
        for (name, value) in [("data-muted", "true"), ("aria-describedby", ROW_MUTED_ID)] {
            buffer.push(Patch::SetAttribute {
                node: row,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
    } else {
        for name in ["data-muted", "aria-describedby"] {
            buffer.push(Patch::RemoveAttribute {
                node: row,
                name: name.to_owned(),
            });
        }
    }
}

/// Updates the paging controls, or hides them while the grid virtualizes.
///
/// A button that cannot do anything is **disabled**, not missing: the row of
/// controls keeps its shape, and a screen reader is told why the first page has
/// no "previous" instead of finding one less button than last time.
fn patch_pager(
    buffer: &mut PatchBuffer,
    pager: &PagerNodes,
    paging: Paging,
    total_count: u64,
    texts: &GridTexts,
) {
    let Some(size) = paging.size else {
        buffer.push(Patch::SetAttribute {
            node: pager.container,
            name: "hidden".to_owned(),
            value: String::new(),
        });
        return;
    };
    buffer.push(Patch::RemoveAttribute {
        node: pager.container,
        name: "hidden".to_owned(),
    });

    let pages = Paging::count(total_count, size);
    let page = paging.index();
    buffer.push(Patch::SetAttribute {
        node: pager.container,
        name: "aria-label".to_owned(),
        value: texts.page_of(page + 1, pages),
    });
    buffer.push(Patch::SetText {
        node: pager.label,
        text: texts.page_of(page + 1, pages),
    });

    for (node, disabled) in [
        (pager.first, page == 0),
        (pager.previous, page == 0),
        (pager.next, page + 1 >= pages),
        (pager.last, page + 1 >= pages),
    ] {
        if disabled {
            buffer.push(Patch::SetAttribute {
                node,
                name: "disabled".to_owned(),
                value: String::new(),
            });
        } else {
            buffer.push(Patch::RemoveAttribute {
                node,
                name: "disabled".to_owned(),
            });
        }
    }
}

/// The inline style placing a visible pool row at its logical position.
///
/// The static `position: absolute` box comes from the shadow stylesheet; only
/// the logical offset is per-row.
fn row_style(row: u64, place: RowPlace<'_>) -> String {
    format!(
        "transform: translateY({}px);",
        row_top(row, place.row_height, place.shift, place.capped)
            + panel_px_before(place.panels, row) as i64
    )
}

/// What puts a row at its place: the pixel height of a row and, for a result
/// taller than [`MAX_SIZER_PX`], the shift and the clamping of [`row_top`].
#[derive(Clone, Copy)]
struct RowPlace<'a> {
    row_height: u64,
    shift: u64,
    capped: bool,
    /// The open panels above, in the page's rows (issue #318).
    panels: &'a Panels,
}

/// The attributes a tree's node carries (issue #135, plan point 123):
/// `aria-level` (its depth), `aria-posinset`/`aria-setsize` (its place among
/// its siblings), `aria-expanded` when it has children — absent on a leaf, so
/// a screen reader does not offer to open it — and `aria-busy` while its
/// children load. The depth also indents the first column, through a custom
/// property beside the row's position. A node that only leads to a match is
/// context (T5): marked for the eye and named for the ear.
fn patch_tree_row(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    entry: &crate::tree::Entry,
    local: u64,
    place: RowPlace<'_>,
) {
    let row = row_nodes.row;
    let set = |buffer: &mut PatchBuffer, name: &str, value: String| {
        buffer.push(Patch::SetAttribute {
            node: row,
            name: name.to_owned(),
            value,
        });
    };
    let unset = |buffer: &mut PatchBuffer, name: &str| {
        buffer.push(Patch::RemoveAttribute {
            node: row,
            name: name.to_owned(),
        });
    };
    set(buffer, "aria-level", entry.depth.to_string());
    set(buffer, "aria-posinset", entry.position.to_string());
    set(buffer, "aria-setsize", entry.siblings.to_string());
    set(buffer, "data-tree", String::new());
    set_style(
        buffer,
        row,
        &format!("{} --og-depth: {};", row_style(local, place), entry.depth),
    );
    if entry.children > 0 {
        set(buffer, "aria-expanded", entry.expanded.to_string());
    } else {
        unset(buffer, "aria-expanded");
    }
    if entry.loading {
        set(buffer, "aria-busy", "true".to_owned());
    } else {
        unset(buffer, "aria-busy");
    }
    if entry.matched {
        unset(buffer, "data-context");
        if let Some(first) = row_nodes.cells.first() {
            buffer.push(Patch::RemoveAttribute {
                node: *first,
                name: "aria-describedby".to_owned(),
            });
        }
    } else {
        set(buffer, "data-context", String::new());
        // The words are a hidden node the element keeps (`TREE_CONTEXT_ID`).
        if let Some(first) = row_nodes.cells.first() {
            buffer.push(Patch::SetAttribute {
                node: *first,
                name: "aria-describedby".to_owned(),
                value: TREE_CONTEXT_ID.to_owned(),
            });
        }
    }
}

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

/// Sets an element's `style` attribute.
fn set_style(buffer: &mut PatchBuffer, node: NodeId, style: &str) {
    buffer.push(Patch::SetAttribute {
        node,
        name: "style".to_owned(),
        value: style.to_owned(),
    });
}

/// The position of a column in the sort list, if it is a key.
fn sort_position(sorts: &[(String, &str)], name: &str) -> Option<usize> {
    sorts.iter().position(|(field, _)| field == name)
}

/// The visible glyph for a sort direction (point 49), empty for an unknown one.
fn direction_glyph(direction: &str) -> &'static str {
    match direction {
        "asc" => ASCENDING_GLYPH,
        "desc" => DESCENDING_GLYPH,
        _ => "",
    }
}

/// The `aria-sort` token for a wire direction.
fn aria_sort(direction: &str) -> &'static str {
    match direction {
        "asc" => "ascending",
        "desc" => "descending",
        _ => "none",
    }
}

/// The `tabindex` value of a cell: `0` for the active one, `-1` otherwise.
fn tabindex_for(is_active: bool) -> &'static str {
    if is_active { "0" } else { "-1" }
}

/// Marks `node` as being written in the texts' language (point 48).
///
/// Only the elements that carry the component's **own** texts get it — the
/// filter row, the status line, the pager and the column disclosure's toggle.
/// The cells and the column headers are the page's data, in the page's
/// language; declaring them English because the built-in texts are English
/// would be the very WCAG 3.1.2 failure this is meant to remove. An empty
/// `lang` leaves the document's language everywhere.
///
/// The rule is about the node's **subtree**, not just its own text, because
/// `lang` is inherited. Two containers used to break it:
///
/// * `part="columns"`, the disclosure, holds one checkbox per column and every
///   label there is a **column name**.
/// * `part="filter"`, the filter row, *contains* that disclosure (point 37 moved
///   it there so the list would stop taking height), so its `lang` reached the
///   column names too.
///
/// So neither container is tagged. The language sits on the nodes whose whole
/// subtree is ours: the disclosure's toggle button, each operator `select` (its
/// `option`s are our words) and the clear button. Both containers keep their
/// `aria-label` untagged — two group names in the page's language are a far
/// smaller claim than every column name in the wrong one.
///
/// The one case no `lang` can settle is the `aria-label` of the operator and
/// value controls: `operatorLabel`/`valueLabel` splice a column name into one of
/// our words (`"{column} Operator"`), so the attribute is mixed by construction.
/// Whether that is audible is a question for a real screen reader — it is in the
/// point 55 protocol (S11), not decided here.
fn set_lang(buffer: &mut PatchBuffer, node: NodeId, texts: &GridTexts) {
    if texts.lang.trim().is_empty() {
        return;
    }
    buffer.push(Patch::SetAttribute {
        node,
        name: "lang".to_owned(),
        value: texts.lang.clone(),
    });
}

/// Names `target` with our words when its subtree holds the page's (F9,
/// decided 2026-09-24).
///
/// A toolbar, the facets, the search field and the column list are named in
/// our language but contain column names or typed values — a `lang` on the
/// container would claim those, and an `aria-label` cannot carry one of its
/// own. So the name lives in a hidden `<span>` beside the target, with our
/// `lang`, and the target points at it with `aria-labelledby`. A hidden element
/// still names what refers to it, and the reference stays inside the shadow
/// root (E8).
pub(crate) fn label_by(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    target: NodeId,
    id: &str,
    text: &str,
    texts: &GridTexts,
) {
    let label = element(buffer, nodes, Some(parent), "span");
    for (name, value) in [("id", id), ("hidden", "")] {
        buffer.push(Patch::SetAttribute {
            node: label,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, label, texts);
    buffer.push(Patch::SetText {
        node: label,
        text: text.to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: target,
        name: "aria-labelledby".to_owned(),
        value: id.to_owned(),
    });
}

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
