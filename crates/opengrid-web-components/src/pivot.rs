//! The `<opengrid-pivot>` model: query building, result parsing and the native
//! `<table>` as pure patch data (plan point 32).
//!
//! # Why Table Mode
//!
//! 09-accessibility.md says it outright: not every table is forced into a
//! complex ARIA grid. A two-level column header made of `colspan` and
//! `scope="colgroup"` is solved HTML that every screen reader knows, while a
//! **virtual** pivot with spanning headers is, by 06-pivot.md's own reckoning,
//! the riskiest thing in the project (R5). V1 therefore renders the whole pivot
//! — no virtualization, no paging — and the limits of point 30 are what make
//! that safe: 256 columns, 2000 rows, and an error beyond them.
//!
//! Everything here is portable data, so the same functions run in unit tests on
//! the host and in the browser through the renderer.

use opengrid_json::{Json as Value, json};
use opengrid_pivot::Calc;

use opengrid_web_core::element::{LABEL_ATTRIBUTE, mirror_label};
use opengrid_web_core::patch::{NodeAllocator, NodeId, Patch, PatchBuffer};

use crate::shared::element;

use crate::texts::{GridTexts, reasoned};

/// The custom element name (E1).
pub const PIVOT_TAG: &str = "opengrid-pivot";

/// The host attribute naming the source.
pub const DATASOURCE_ATTRIBUTE: &str = "datasource";

/// The host attribute listing the row dimensions, comma-separated.
pub const ROWS_ATTRIBUTE: &str = "rows";

/// The host attribute listing the column dimensions, comma-separated.
pub const COLUMNS_ATTRIBUTE: &str = "columns";

/// The host attribute carrying the measures, as the JSON of the wire form.
///
/// `values='[{"field":"qty","fn":"sum","as":"total"}]'`. Deliberately the
/// contract's own shape rather than an invented mini-syntax: one notation to
/// learn, and nothing to keep in step with the query model.
pub const VALUES_ATTRIBUTE: &str = "values";

/// The host attribute ordering the rows (rule P9, issue #108): the wire's own
/// JSON, `[{ "field", "by"?, "direction" }]`. The reader's clicks write it, so
/// the view stays "the attributes".
pub const SORT_ATTRIBUTE: &str = "sort";

/// The host attribute listing the folded groups (issue #110), as JSON: a list
/// of group paths, `[["DE"], ["FR", "Beta"]]`, NULL as `null`. Display only.
pub const COLLAPSED_ATTRIBUTE: &str = "collapsed";

/// The host attribute filtering the raw rows (issue #114): the wire's own
/// filter JSON, as the pivot request takes it.
pub const FILTER_ATTRIBUTE: &str = "filter";

/// The boolean host attribute that shows the field toolbar (issue #112).
pub const TOOLBAR_ATTRIBUTE: &str = "toolbar";

/// The fields a reader may pivot by, comma-separated (issue #112).
pub const FIELDS_ATTRIBUTE: &str = "fields";

/// The measures a reader may add, as the contract's JSON (issue #112).
pub const MEASURES_ATTRIBUTE: &str = "measures";

/// The boolean host attribute that makes every value a button to the rows
/// behind it (issue #330): pressed, the pivot fires `opengrid-drill-down`.
pub const DRILL_DOWN_ATTRIBUTE: &str = "drill-down";

/// How many column dimensions the toolbar lets a reader choose — the engine's
/// limit (E20, raised to two by #120).
pub const MAX_COLUMN_DIMENSIONS: usize = 2;

/// The marks of a group's fold button, beside its name and out of it.
const EXPANDED_MARK: &str = "▾";
const COLLAPSED_MARK: &str = "▸";

/// The host attributes the element reacts to.
pub const OBSERVED: &[&str] = &[
    LABEL_ATTRIBUTE,
    DATASOURCE_ATTRIBUTE,
    ROWS_ATTRIBUTE,
    COLUMNS_ATTRIBUTE,
    VALUES_ATTRIBUTE,
    SORT_ATTRIBUTE,
    COLLAPSED_ATTRIBUTE,
    TOOLBAR_ATTRIBUTE,
    FIELDS_ATTRIBUTE,
    MEASURES_ATTRIBUTE,
    FILTER_ATTRIBUTE,
    DRILL_DOWN_ATTRIBUTE,
    // CSS alone: the look is `:host([theme=…])` rules (issue #32).
    crate::theme::THEME_ATTRIBUTE,
];

mod build;
mod model;
#[cfg(feature = "grid")]
pub(crate) use build::FILTER_LIST;
#[cfg(test)]
pub use build::build_pivot;
#[cfg(test)]
pub use build::build_toolbar;
pub use build::{STATUS_ATTRIBUTES, build_pivot_redraw};
#[cfg(test)]
use build::{attribute, build_pivot_table, chip_button, sort_button};
#[cfg(test)]
use model::is_measure;
pub use model::{
    Axis, FieldAction, Offer, PivotLook, PivotModel, PivotView, PlainLook, SortTarget,
    VIEW_ATTRIBUTES, apply_field, calc_of, calcs, clause_text, clauses, collapsed_attribute,
    drill_down, group_label, join_clauses, names, next_sort, offered, parse_collapsed,
    parse_dimensions, parse_filter, parse_result, parse_sort, pivot_json, plain, toggle_collapsed,
};
#[cfg(test)]
pub use model::{ColumnHeader, PivotOrder};
use model::{cell, dimension_aria_sort, header, measure_order};

#[cfg(test)]
mod tests;
