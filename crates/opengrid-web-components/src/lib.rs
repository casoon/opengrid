//! `opengrid-web-components` — the custom elements `<opengrid-table>` and
//! `<opengrid-grid>`.
//!
//! `<opengrid-table>` renders a native-`<table>` skeleton into an open shadow
//! root (E8) and fills it with columns and rows over the provider seam, sorting
//! through the query AST. `<opengrid-grid>` is a `<table role="grid">` driven by
//! the portable [`opengrid_grid::GridState`], with roving tabindex and the
//! WAI-ARIA grid keyboard matrix, virtualized as a fixed pool of recycled DOM
//! rows over a scrollable `<tbody>` sizer, range fetching over the provider and
//! focus pinning. On the host only the patch computation compiles and is
//! unit-tested; the DOM glue and the registration are `wasm32`-only, so
//! `cargo test` stays green without a browser and `just wasm-test` is the gate
//! that runs it.
//!
//! `<opengrid-pivot>` is a **native** `<table>` with a two-level column header,
//! row headers and marked subtotals — Table Mode, not a virtual grid, because an
//! accessible virtual pivot is the highest risk in the project and the limits
//! are what make rendering the whole thing safe. It lives here rather than in
//! its own `opengrid-pivot-grid` crate: that split exists for bundle size, which
//! is decided after measuring, and doing it now would duplicate the
//! registration, the provider seam and the text registry for no measured gain.
//!
//! Both elements speak one language: everything they write themselves is
//! English and lives in `texts`, and a page overrides any of it — with the
//! language it is in — through the exported `set_texts`.

// **On the host this crate is only its tests.** Every entry point — the
// registered elements, the exported functions, the DOM glue — is `wasm32`-only,
// so the plain library target that `just check` also builds reaches none of the
// code below. The closed module surface makes that visible; the alternative
// was to leave the modules `pub` and call unreachable code an API, a promise
// this crate does not make.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, unused_imports))]

// Nothing here is public API: the surface of this crate is the **DOM** — the
// elements, their attributes, their events and their parts — plus the
// exported functions below. A module left `pub` would be a promise nobody meant
// to make.
#[cfg(test)]
mod api;
#[cfg(feature = "grid")]
pub(crate) mod choices;
#[cfg(feature = "grid")]
pub(crate) mod column_menu;
#[cfg(feature = "grid")]
pub(crate) mod columns;
pub(crate) mod dom;
#[cfg(feature = "grid")]
pub(crate) mod facets;
// The table shows values through the page's formats too (issue #29).
pub(crate) mod formats;
#[cfg(feature = "grid")]
pub(crate) mod grid;
#[cfg(feature = "grid")]
pub(crate) mod grouping;
#[cfg(feature = "grid")]
pub(crate) mod pins;
#[cfg(feature = "pivot")]
pub(crate) mod pivot;
#[cfg(any(feature = "grid", feature = "pivot"))]
pub(crate) mod presentation;
#[cfg(feature = "grid")]
pub(crate) mod search;
pub(crate) mod shared;
pub(crate) mod table;
pub(crate) mod texts;
pub(crate) mod theme;
#[cfg(feature = "grid")]
pub(crate) mod toolbar;
#[cfg(feature = "grid")]
pub(crate) mod tree;
#[cfg(feature = "grid")]
pub(crate) mod view;

#[cfg(target_arch = "wasm32")]
mod element;
#[cfg(target_arch = "wasm32")]
mod export;
#[cfg(all(target_arch = "wasm32", feature = "grid"))]
mod grid_element;
#[cfg(all(target_arch = "wasm32", feature = "pivot"))]
mod pivot_element;
#[cfg(all(target_arch = "wasm32", feature = "grid"))]
mod suggest_field;

/// The event names, readable on the host so the API freeze can check them.
///
/// They are defined once, here, and used by the element — a second spelling in
/// the browser code is exactly the kind of drift the API freeze exists to prevent.
pub(crate) mod grid_element_events {
    /// Fired when the selection changed.
    pub const SELECTION_EVENT: &str = "opengrid-selection-change";
    /// Fired when a cell was edited.
    pub const CELL_EVENT: &str = "opengrid-cell-change";
    /// Fired when the view changed — sort, filters, columns or density. Scrolling
    /// and selecting are not view changes.
    pub const VIEW_EVENT: &str = "opengrid-view-change";
    /// Fired after every answer of the grid's provider: where it ran, how
    /// long it took, how much came back (issue #70).
    pub const QUERY_EVENT: &str = "opengrid-query";
    /// Fired when a row's action was activated (issue #189).
    pub const ROW_ACTION_EVENT: &str = "opengrid-row-action";
    /// Fired when one of the page's items in the cell menu was chosen
    /// (issue #524).
    pub const CELL_ACTION_EVENT: &str = "opengrid-cell-action";
    /// Fired when one of the page's items in the toolbar was chosen
    /// (issue #531).
    pub const TOOLBAR_ACTION_EVENT: &str = "opengrid-toolbar-action";
    /// Fired when a new row was entered (issue #183).
    pub const ROW_ADD_EVENT: &str = "opengrid-row-add";
    /// Fired when a block of cells was pasted (issue #184).
    pub const PASTE_EVENT: &str = "opengrid-paste";
    /// Fired when one value was set for the selected rows (issue #187).
    pub const BULK_EVENT: &str = "opengrid-bulk-change";
    /// Fired, cancelable, when the reader asks for a record as a form
    /// (issue #325).
    pub const RECORD_OPEN_EVENT: &str = "opengrid-record-open";
    /// Fired when a row's detail panel opened or closed (issue #318).
    pub const DETAIL_TOGGLE_EVENT: &str = "opengrid-detail-toggle";
    /// Said by a provider, cancelable: the source behind the grid changed
    /// (issue #328). Dispatched on the element, not bubbling.
    pub const SOURCE_CHANGED_EVENT: &str = "opengrid-source-changed";
    /// Fired when a pivot's value was pressed for the rows behind it
    /// (issue #330).
    pub const DRILL_DOWN_EVENT: &str = "opengrid-drill-down";
    /// Dispatched by `loader.js` on the grids of a source an engine provider
    /// replaced (issue #182); the grid listens for it. It does not bubble.
    pub const SOURCE_REPLACED_EVENT: &str = "opengrid-source-replaced";
}
#[cfg(target_arch = "wasm32")]
pub use element::register;
