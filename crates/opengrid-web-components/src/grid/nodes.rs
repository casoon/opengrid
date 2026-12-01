//! The ids of the nodes the skeleton builder creates, and what it is built from.
//! No DOM here, so all of it runs (and is tested) on the host.

use opengrid_types::Schema;
use opengrid_web_core::patch::NodeId;

use crate::texts::GridTexts;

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
    /// Whether the column's text filters take the capitals as written (issue
    /// #625): which operator leads its list. Known when the skeleton is built —
    /// the page's `caseSensitive` for the column, else `filter-case-sensitive`.
    pub case_sensitive: bool,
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
    /// The grid's `filter-case-sensitive` (issue #625): whether a text column's
    /// filters take the capitals as written, where the page's `caseSensitive`
    /// for the column does not say.
    pub case_sensitive: bool,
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
