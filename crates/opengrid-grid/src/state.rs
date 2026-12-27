//! The portable grid state machine.
//!
//! [`GridState`] holds what the grid shows — schema, sort, filter, focus, the
//! virtual window and the currently loaded page of values — and every transition
//! returns the [`Patch`] list that turns the previous view into the new one.
//!
//! Design points:
//!
//! * **No DOM knowledge.** A patch names a logical [`CellRef`], a [`Window`] or a
//!   column index. Attribute names, recycled row slots and `aria-rowindex` are the
//!   renderer's concern, so this crate builds for `wasm32` and for the host alike.
//! * **Minimal and deterministic.** A transition with a value equal to the current
//!   state returns an empty list; a transition that changes one cell returns only
//!   that cell's patch. Patch order follows schema order, so tests and snapshots
//!   are stable.
//! * **The page is the window's data.** [`GridState::apply_result`] places the
//!   result's rows at the current window offset, so a cell can be read by logical
//!   row across a scroll. Changing the window alone emits only a [`Patch::Window`];
//!   the new values arrive with the next result.
//! * **Arrow-free input.** The result is the column-oriented [`QueryResult`] of
//!   decision E14; the grid never sees Arrow.
//! * **The status is state.** Loading, empty and error are not renderer
//!   accidents but a [`GridStatus`] the state machine owns, so the visible
//!   status line and its announcement have a single source.

use opengrid_datasource::QueryResult;
use opengrid_query::{FilterExpr, Sort, SortDirection};
use opengrid_types::{Field, FieldName, Schema, Value};

use crate::added::{AddedRows, RowKind};
use crate::history::History;
use crate::saving::{CellState, Finding, Level, Saves};
use crate::{CellRef, Patch, Window};

/// What the reader did that the source does not know: the rows added and the
/// edit history, with the columns they were made under (issue #226). A rebuild
/// of the grid hands them to the state that replaces this one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits {
    added: AddedRows,
    history: History,
    columns: Vec<FieldName>,
}

/// What the grid is currently showing.
///
/// The four states are mutually exclusive and cover every moment of a query's
/// life: one is running ([`Loading`](Self::Loading)), it answered with rows
/// ([`Ready`](Self::Ready)), it answered with none ([`Empty`](Self::Empty)) or
/// it failed ([`Error`](Self::Error)). The renderer turns the status into the
/// visible status line and its `aria-live` announcement; the state machine
/// only owns which one holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GridStatus {
    /// Rows are loaded and shown.
    Ready,
    /// A query is running. Whatever is rendered may be stale — the default,
    /// because a fresh grid has not been answered yet.
    #[default]
    Loading,
    /// The query succeeded and matched no row.
    Empty,
    /// The last query failed. The message is the one shown to the user, so the
    /// caller phrases it before it gets here — never a raw debug string.
    Error(String),
}

/// The grid state and its change detection.
#[derive(Clone, Debug, PartialEq)]
pub struct GridState {
    schema: Schema,
    total_count: u64,
    sort: Vec<Sort>,
    filter: Option<FilterExpr>,
    focus: Option<CellRef>,
    window: Window,
    /// Logical row the first row of `page` belongs to.
    page_offset: u64,
    /// Column-oriented values of the loaded page, in schema order.
    page: Vec<Vec<Value>>,
    /// What the grid announces: loading, ready, empty or an error.
    status: GridStatus,
    /// Selected **logical** rows, ascending and without duplicates.
    ///
    /// Logical, not DOM slots: a slot is recycled while scrolling, so a
    /// selection kept per slot would move to whatever row landed there.
    selection: Vec<u64>,
    /// Where a range selection starts. Set by every plain toggle, used by
    /// `Shift`.
    anchor: Option<u64>,
    /// A sort or a filter has dropped a selection and the next result has not
    /// said so yet.
    selection_dropped: bool,
    /// Whether **this** result is the one that announces it. Exactly one does:
    /// `apply_result` moves the flag here, the next result overwrites it.
    announce_selection_cleared: bool,
    /// A one-off sentence the renderer appends to the status line.
    ///
    /// Column operations change something only the sighted see, and
    /// the query that follows would otherwise overwrite the announcement with
    /// its own result line before anyone heard it.
    notice: Option<String>,
    /// The same sentence, kept for the **one** result that follows.
    pending_notice: Option<String>,
    /// The cell whose `error`/`invalid` put `notice` there, and the sentence
    /// it said (issue #635), so that cell can take it back.
    cell_notice: Option<(Value, FieldName, String)>,
    /// The cell currently being edited.
    editing: Option<CellRef>,
    /// Cells the reader changed since the last result, so the renderer can mark
    /// them. **Optimistic, not saved**: the component edits, the page persists.
    changed: Vec<CellRef>,
    /// What the page that saves said about cells, by record (issue #153).
    saves: Saves,
    /// The `row-key` field is not a shown column (issue #495): the query asks
    /// for it after the shown ones and [`apply`](Self::apply) takes it off the
    /// result, so the schema and the page stay what is drawn.
    key_hidden: bool,
    /// The values and the type of that hidden key column, for the loaded page.
    key_held: Option<(Vec<Value>, opengrid_types::DataType)>,
    /// The field of `row-muted` (issue #534): a row whose value is `true` is
    /// drawn muted. Shown or not, like the key.
    muted: Option<FieldName>,
    /// The `row-muted` field is not a shown column: the query asks for it last
    /// and [`apply`](Self::apply) takes it off the result, as it does the key.
    muted_hidden: bool,
    /// The values of that hidden column, for the loaded page.
    muted_held: Option<Vec<Value>>,
    /// Rows the reader added, after the result (issue #183).
    added: AddedRows,
    /// What the page's validators said about cells the reader committed
    /// (issue #188). Like `changed`, gone with the next result.
    validations: Vec<(CellRef, Finding)>,
    /// What the reader did, to undo and redo (issue #186).
    history: History,
}

impl GridState {
    /// A state with an empty window and no data.
    ///
    /// The schema is known before the first result arrives (the grid draws its
    /// header from it); [`apply_result`](Self::apply_result) may replace it.
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            total_count: 0,
            sort: Vec::new(),
            filter: None,
            focus: None,
            window: Window::default(),
            page_offset: 0,
            page: Vec::new(),
            status: GridStatus::Loading,
            selection: Vec::new(),
            anchor: None,
            selection_dropped: false,
            announce_selection_cleared: false,
            notice: None,
            pending_notice: None,
            cell_notice: None,
            editing: None,
            changed: Vec::new(),
            saves: Saves::default(),
            key_hidden: false,
            key_held: None,
            muted: None,
            muted_hidden: false,
            muted_held: None,
            added: AddedRows::default(),
            validations: Vec::new(),
            history: History::default(),
        }
    }

    /// The output columns, in schema order.
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// Rows that matched the filter, before paging (`aria-rowcount` source).
    pub fn total_count(&self) -> u64 {
        self.total_count
    }

    /// What the grid is currently showing.
    pub fn status(&self) -> &GridStatus {
        &self.status
    }

    /// Replaces the status. Emits a [`Patch::Status`] when it changed, so a
    /// repeated `Loading` (one scroll query after another) announces once.
    pub fn set_status(&mut self, status: GridStatus) -> Vec<Patch> {
        if self.status == status {
            return Vec::new();
        }
        self.status = status.clone();
        vec![Patch::Status(status)]
    }

    /// The current sort keys, in order.
    pub fn sort(&self) -> &[Sort] {
        &self.sort
    }

    /// The active filter, if any.
    pub fn filter(&self) -> Option<&FilterExpr> {
        self.filter.as_ref()
    }

    /// The selected logical rows, ascending.
    pub fn selection(&self) -> &[u64] {
        &self.selection
    }

    /// Whether a logical row is selected.
    pub fn is_selected(&self, row: u64) -> bool {
        self.selection.binary_search(&row).is_ok()
    }

    /// Toggles one row and makes it the anchor for a later range.
    pub fn toggle_selection(&mut self, row: u64) -> Vec<Patch> {
        match self.selection.binary_search(&row) {
            Ok(index) => {
                self.selection.remove(index);
            }
            Err(index) => self.selection.insert(index, row),
        }
        // The anchor follows the last plain toggle even when it deselected:
        // `Shift` afterwards should extend from where the user just was.
        self.anchor = Some(row);
        vec![Patch::Selection(self.selection.clone())]
    }

    /// Selects the range from the anchor to `row`, keeping what is already
    /// selected.
    ///
    /// Without an anchor this is an ordinary toggle — `Shift` before anything
    /// else has no range to extend.
    pub fn extend_selection(&mut self, row: u64) -> Vec<Patch> {
        let Some(anchor) = self.anchor else {
            return self.toggle_selection(row);
        };
        let (low, high) = if anchor <= row {
            (anchor, row)
        } else {
            (row, anchor)
        };
        // The rows of the range that are selected already sit side by side in
        // the sorted list; the whole range takes their place in one move of the
        // tail, not one insert (and one move) per row.
        let first = self.selection.partition_point(|selected| *selected < low);
        let last = self.selection.partition_point(|selected| *selected <= high);
        if (last - first) as u64 == high - low + 1 {
            return Vec::new();
        }
        self.selection.splice(first..last, low..=high);
        vec![Patch::Selection(self.selection.clone())]
    }

    /// Selects every matching row, loaded or not.
    ///
    /// The selection is logical, so it can name rows the window has never
    /// shown — which is the only honest meaning of "select all" in a grid that
    /// holds one page at a time.
    pub fn select_all(&mut self) -> Vec<Patch> {
        let all: Vec<u64> = (0..self.total_count).collect();
        if self.selection == all {
            return Vec::new();
        }
        self.selection = all;
        vec![Patch::Selection(self.selection.clone())]
    }

    /// Drops the selection because the rows behind it changed.
    ///
    /// **A selection names positions, not records.** The grid identifies a row
    /// by its number in the result; it has no key column, and the query model
    /// gives it none. Sorting therefore does not reorder the selection — it
    /// leaves it pointing at whoever now sits in those positions, which is a
    /// different set of records and no longer what anybody picked. Filtering is
    /// the same. So every operation that changes which rows exist, or in what
    /// order, clears it.
    ///
    /// Silently would be a trap, so the caller announces it in the status line.
    ///
    /// Public because a facet restricts the rows on top of the filter, and the
    /// state does not see it — the element calls this for the same reason
    /// `set_filter` does.
    pub fn invalidate_selection(&mut self) -> Vec<Patch> {
        // The history names positions too, unless the records have keys
        // (issue #186): a different order puts different records in them.
        if self.saves.key.is_none() {
            self.history.clear();
        }
        let patches = self.clear_selection();
        if !patches.is_empty() {
            self.selection_dropped = true;
        }
        patches
    }

    /// Records that a selection was dropped **before** this state existed, so
    /// the next result says so like any other drop.
    ///
    /// Applying a view builds a fresh state: the old selection goes
    /// with the old state, and without this the drop would be silent — the
    /// trap [`invalidate_selection`](Self::invalidate_selection) exists to avoid.
    pub fn note_selection_dropped(&mut self) {
        self.selection_dropped = true;
    }

    /// The cell being edited, if any.
    pub fn editing(&self) -> Option<CellRef> {
        self.editing
    }

    /// Whether a cell holds a value the reader changed and nobody saved yet.
    pub fn is_changed(&self, cell: CellRef) -> bool {
        self.changed.contains(&cell)
    }

    /// Opens the editor on a cell, if the cell holds a loaded value.
    ///
    /// A cell outside the loaded page has nothing to edit — there is no value
    /// to start from, and inventing one would be a lie.
    pub fn begin_edit(&mut self, cell: CellRef) -> Vec<Patch> {
        if self.editing == Some(cell)
            || self.cell(cell).is_none()
            || matches!(
                self.added.kind(cell.row, self.total_count),
                RowKind::Added(_)
            )
        {
            return Vec::new();
        }
        self.editing = Some(cell);
        vec![Patch::Editing(Some(cell))]
    }

    /// Closes the editor without changing anything.
    pub fn end_edit(&mut self) -> Vec<Patch> {
        if self.editing.take().is_none() {
            return Vec::new();
        }
        vec![Patch::Editing(None)]
    }

    /// Writes a value into a loaded cell and marks it as changed.
    ///
    /// **Optimistic and honest about it:** the grid shows what the reader typed
    /// and marks it; whether anyone stored it is the page's business (E23).
    pub fn set_cell(&mut self, cell: CellRef, value: Value) -> Vec<Patch> {
        // The draft row takes what is typed; it is not the source's, so
        // nothing is "changed" in it — the page hears of it when it is added.
        if self.added.kind(cell.row, self.total_count) == RowKind::Draft {
            return if self.added.set_draft(cell.col, value.clone()) {
                vec![Patch::Cell { cell, value }]
            } else {
                Vec::new()
            };
        }
        let Some(row) = cell.row.checked_sub(self.page_offset) else {
            return Vec::new();
        };
        let Some(column) = self.page.get_mut(cell.col) else {
            return Vec::new();
        };
        let Some(slot) = column.get_mut(row as usize) else {
            return Vec::new();
        };
        if *slot == value {
            return Vec::new();
        }
        *slot = value.clone();
        if !self.changed.contains(&cell) {
            self.changed.push(cell);
        }
        vec![Patch::Cell { cell, value }]
    }

    /// Names the field whose value identifies a record (`row-key`).
    ///
    /// A different field makes every key the page gave meaningless, so what
    /// was said about cells goes with it — and so do the values held of a
    /// hidden key, which are the old field's (issue #750).
    pub fn set_row_key(&mut self, key: Option<FieldName>) {
        if self.saves.key != key {
            self.saves = Saves {
                key,
                ..Saves::default()
            };
            self.key_hidden = false;
            self.key_held = None;
            // Undo names its records by the old key too.
            self.history = Default::default();
        }
    }

    /// Says whether the `row-key` field is left out of the shown columns. Its
    /// column then comes last in a result and is kept apart (issue #495).
    pub fn set_row_key_hidden(&mut self, hidden: bool) {
        self.key_hidden = hidden;
        if !hidden {
            self.key_held = None;
        }
    }

    /// Names the field whose `true` mutes a row (`row-muted`, issue #534), and
    /// says whether it is left out of the shown columns. Its column then comes
    /// last in a result, after a hidden key, and is kept apart.
    pub fn set_row_muted(&mut self, field: Option<FieldName>, hidden: bool) {
        self.muted_hidden = field.is_some() && hidden;
        if !self.muted_hidden {
            self.muted_held = None;
        }
        self.muted = field;
    }

    /// Whether a loaded row is muted: the `row-muted` field is `true` in the
    /// record that stands at `row` now. A row the reader has not added yet has
    /// no hidden value and is not muted.
    pub fn row_muted(&self, row: u64) -> bool {
        let Some(name) = &self.muted else {
            return false;
        };
        let value = match self.column_of(name) {
            Some(col) => self.value_at(col, row),
            None => {
                if !matches!(self.added.kind(row, self.total_count), RowKind::Source) {
                    return false;
                }
                let held = match &self.muted_held {
                    Some(values) => Some(values),
                    // The hidden key is that field, and already held.
                    None if self.saves.key.as_ref() == Some(name) => {
                        self.key_held.as_ref().map(|(values, _)| values)
                    }
                    None => None,
                };
                row.checked_sub(self.page_offset)
                    .and_then(|slot| usize::try_from(slot).ok())
                    .and_then(|slot| held?.get(slot))
            }
        };
        matches!(value, Some(Value::Bool(true)))
    }

    /// Keeps the type of a hidden `row-key` field that an earlier result told,
    /// for a state that has no result yet: a rebuild still selects by key
    /// before its first result (issue #529). The values come with the result.
    pub fn hold_row_key_type(&mut self, data_type: opengrid_types::DataType) {
        self.key_hidden = true;
        self.key_held = Some((Vec::new(), data_type));
    }

    /// The loaded values of the `row-key` field, shown or not.
    fn key_values(&self) -> Option<&Vec<Value>> {
        let name = self.saves.key.as_ref()?;
        match &self.key_held {
            Some((values, _)) if self.key_hidden => Some(values),
            _ => self.page.get(self.column_of(name)?),
        }
    }

    /// The key of a loaded row: the `row-key` field's value in it.
    pub fn row_key(&self, row: u64) -> Option<&Value> {
        if let RowKind::Added(place) = self.added.kind(row, self.total_count) {
            return Some(&self.added.rows()[place].key);
        }
        if let Some((values, _)) = self.key_held.as_ref().filter(|_| self.key_hidden) {
            if !matches!(self.added.kind(row, self.total_count), RowKind::Source) {
                return None;
            }
            let slot = usize::try_from(row.checked_sub(self.page_offset)?).ok()?;
            return values.get(slot);
        }
        let col = self.column_of(self.saves.key.as_ref()?)?;
        self.value_at(col, row)
    }

    /// The loaded row whose `row-key` is `key`, if it is in the loaded page.
    pub fn row_of_key(&self, key: &Value) -> Option<u64> {
        let slot = self.key_values()?.iter().position(|value| value == key)?;
        Some(self.page_offset + slot as u64)
    }

    /// The type of the `row-key` field, once a result has told it.
    pub fn row_key_type(&self) -> Option<opengrid_types::DataType> {
        if let Some((_, data_type)) = self.key_held.as_ref().filter(|_| self.key_hidden) {
            return Some(*data_type);
        }
        let col = self.column_of(self.saves.key.as_ref()?)?;
        Some(self.schema.fields()[col].data_type)
    }

    /// Says what became of the edit of one cell (issue #153).
    ///
    /// `Saved` takes the unsaved mark off; `Error` keeps the value and the
    /// mark — what the reader typed is still not stored. Answers the cell the
    /// record shows at now, if it is loaded, so the caller can redraw it.
    pub fn set_cell_state(
        &mut self,
        key: Value,
        column: FieldName,
        state: CellState,
    ) -> Option<CellRef> {
        self.saves.key.as_ref()?;
        let cell = self.cell_of(&key, &column);
        if let (Some(cell), CellState::Saved) = (cell, state) {
            self.changed.retain(|changed| *changed != cell);
        }
        self.saves.set_state(key, column, state);
        cell
    }

    /// What the page said became of the edit in this cell, if anything.
    pub fn cell_state(&self, cell: CellRef) -> Option<CellState> {
        let key = self.row_key(cell.row)?;
        let field = self.schema.fields().get(cell.col)?;
        self.saves.state(key, &field.name)
    }

    /// The sentence the page gave an `invalid` cell (issue #188).
    pub fn set_cell_message(&mut self, key: Value, column: FieldName, message: Option<String>) {
        self.saves.set_message(key, column, message);
    }

    /// Remembers what a validator said about a committed cell; `None` clears it.
    pub fn set_validation(&mut self, cell: CellRef, finding: Option<Finding>) {
        self.validations.retain(|(at, _)| *at != cell);
        if let Some(finding) = finding {
            self.validations.push((cell, finding));
        }
    }

    /// What is said about a cell: a validator's word on what the reader
    /// committed, or the page's `invalid` (issue #188).
    pub fn finding(&self, cell: CellRef) -> Option<Finding> {
        if let Some((_, finding)) = self.validations.iter().find(|(at, _)| *at == cell) {
            return Some(finding.clone());
        }
        if self.cell_state(cell) != Some(CellState::Invalid) {
            return None;
        }
        let key = self.row_key(cell.row)?;
        let field = self.schema.fields().get(cell.col)?;
        Some(Finding {
            level: Level::Error,
            message: self.saves.message(key, &field.name)?.to_owned(),
        })
    }

    /// Sets values the page computes (issue #153). They are shown, not
    /// edited: no unsaved mark, and they stand over the source's value in
    /// every result that follows. Answers the loaded cells that changed.
    pub fn set_values(&mut self, entries: Vec<(Value, FieldName, Value)>) -> Vec<CellRef> {
        if self.saves.key.is_none() {
            return Vec::new();
        }
        let mut cells = Vec::new();
        for (key, column, value) in entries {
            // What the page says now is not the grid's to take back or give
            // again (issue #225).
            if let Some(col) = self.column_of(&column) {
                self.history.forget_cell(&key, col, &value);
            }
            if let Some(cell) = self.cell_of(&key, &column)
                && let Some(slot) = cell
                    .row
                    .checked_sub(self.page_offset)
                    .and_then(|row| self.page.get_mut(cell.col)?.get_mut(row as usize))
                && *slot != value
            {
                *slot = value.clone();
                cells.push(cell);
            }
            self.saves.set_value(key, column, value);
        }
        cells
    }

    /// Hands what the page said about cells to the state that replaces this
    /// one — a rebuild of the grid is not a reason to forget it.
    pub fn take_saves(&mut self) -> Saves {
        std::mem::take(&mut self.saves)
    }

    /// Takes over what an earlier state was told (see [`take_saves`](Self::take_saves)).
    pub fn restore_saves(&mut self, saves: Saves) {
        self.saves = saves;
    }

    /// Hands the added rows and the history to the state that replaces this
    /// one (see [`take_saves`](Self::take_saves)).
    pub fn take_edits(&mut self) -> Edits {
        Edits {
            added: std::mem::take(&mut self.added),
            history: std::mem::take(&mut self.history),
            columns: self
                .schema
                .fields()
                .iter()
                .map(|f| f.name.clone())
                .collect(),
        }
    }

    /// Takes over what an earlier state held. The columns may have been moved,
    /// hidden or shown since: values and edits follow their column by name.
    pub fn restore_edits(&mut self, mut edits: Edits) {
        let from: Vec<Option<usize>> = self
            .schema
            .fields()
            .iter()
            .map(|field| edits.columns.iter().position(|name| *name == field.name))
            .collect();
        let same = edits.columns.len() == from.len()
            && from.iter().enumerate().all(|(new, old)| *old == Some(new));
        if !same {
            edits.added.remap(&from);
            edits.history.remap(&from);
        }
        self.added = edits.added;
        self.history = edits.history;
    }

    fn column_of(&self, name: &FieldName) -> Option<usize> {
        self.schema
            .fields()
            .iter()
            .position(|field| field.name == *name)
    }

    /// Where a record's cell is in the loaded page.
    fn cell_of(&self, key: &Value, column: &FieldName) -> Option<CellRef> {
        let col = self.column_of(column)?;
        let slot = self.key_values()?.iter().position(|value| value == key)?;
        Some(CellRef::new(self.page_offset + slot as u64, col))
    }

    /// Writes the page's values into a result's columns.
    fn overlay(&self, schema: &Schema, columns: &mut [Vec<Value>]) {
        let Some(key) = &self.saves.key else {
            return;
        };
        if self.saves.values.is_empty() {
            return;
        }
        let position =
            |name: &FieldName| schema.fields().iter().position(|field| field.name == *name);
        let Some(key_col) = position(key) else {
            return;
        };
        let keys = columns.get(key_col).cloned().unwrap_or_default();
        for (key, column, value) in &self.saves.values {
            let Some(col) = position(column) else {
                continue;
            };
            for (slot, row_key) in keys.iter().enumerate() {
                if row_key == key
                    && let Some(cell) = columns.get_mut(col).and_then(|c| c.get_mut(slot))
                {
                    *cell = value.clone();
                }
            }
        }
    }

    /// The one-off sentence the status line should carry, if any.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Says something once — now, and again with the result that follows.
    ///
    /// Two moments, because the announcement happens before the query and the
    /// query's own result line would otherwise wipe it out before it was read.
    pub fn set_notice(&mut self, text: String) -> Vec<Patch> {
        self.cell_notice = None;
        self.notice = Some(text.clone());
        self.pending_notice = Some(text);
        vec![Patch::Status(self.status.clone())]
    }

    /// [`set_notice`](Self::set_notice) for a sentence one cell's `error` or
    /// `invalid` state says; the cell can take it back with
    /// [`withdraw_cell_notice`](Self::withdraw_cell_notice) (issue #635).
    pub fn set_cell_notice(&mut self, key: Value, column: FieldName, text: String) -> Vec<Patch> {
        let patches = self.set_notice(text.clone());
        self.cell_notice = Some((key, column, text));
        patches
    }

    /// Takes back the sentence this cell's `error`/`invalid` put in the line —
    /// only if it is still the one the line carries (or waits to carry): a
    /// sentence another cell or anything else said since stays (issue #635).
    pub fn withdraw_cell_notice(&mut self, key: &Value, column: &FieldName) -> Vec<Patch> {
        let Some((owner, field, text)) = self.cell_notice.take() else {
            return Vec::new();
        };
        if owner != *key || field != *column {
            self.cell_notice = Some((owner, field, text));
            return Vec::new();
        }
        let mut changed = false;
        if self.notice.as_deref() == Some(text.as_str()) {
            self.notice = None;
            changed = true;
        }
        if self.pending_notice.as_deref() == Some(text.as_str()) {
            self.pending_notice = None;
            changed = true;
        }
        if changed {
            vec![Patch::Status(self.status.clone())]
        } else {
            Vec::new()
        }
    }

    /// Says this too — now, and with the result that follows — after the
    /// sentence the line carries or is waiting to carry (issue #316: a pin
    /// that lets go right after a column was pinned must not take that
    /// column's announcement out of the line, whether its result has come
    /// yet or not). A sentence that is there already is not said twice.
    pub fn add_notice(&mut self, text: String) -> Vec<Patch> {
        let said = self.pending_notice.take().or_else(|| self.notice.take());
        let text = match said {
            Some(said) if said.ends_with(&text) => said,
            Some(said) => format!("{said} · {text}"),
            None => text,
        };
        self.set_notice(text)
    }

    /// Says this too with the result just applied, after what that result
    /// already carries — and not again with the next one (issue #322: what a
    /// restored view's selection lost belongs to the view's result).
    pub fn append_notice(&mut self, text: String) {
        self.notice = Some(match self.notice.take() {
            Some(notice) => format!("{notice} · {text}"),
            None => text,
        });
    }

    /// Says something once, with the result that follows — not before it: the
    /// page's reason for a new view (issue #146) belongs to the result it
    /// explains, and a loading line carrying it would say it twice.
    pub fn notice_with_result(&mut self, text: String) {
        self.pending_notice = Some(text);
    }

    /// Whether the status line should say that the selection is gone.
    ///
    /// True for exactly one result — the one that followed the sort or the
    /// filter that dropped it.
    pub fn announce_selection_cleared(&self) -> bool {
        self.announce_selection_cleared
    }

    /// Sets the selected rows from outside — a tree names its selection by
    /// key and shows it at the positions the keys sit at now (issue #135).
    /// Such a selection survives a sort or a filter, so the drop a sort
    /// recorded is not said.
    pub fn set_selection(&mut self, mut rows: Vec<u64>) {
        rows.sort_unstable();
        rows.dedup();
        self.selection = rows;
        self.anchor = None;
        self.selection_dropped = false;
    }

    /// Clears the selection.
    pub fn clear_selection(&mut self) -> Vec<Patch> {
        if self.selection.is_empty() {
            return Vec::new();
        }
        self.selection.clear();
        self.anchor = None;
        vec![Patch::Selection(Vec::new())]
    }

    /// The focused logical cell, if any.
    pub fn focus(&self) -> Option<CellRef> {
        self.focus
    }

    /// The virtual window.
    pub fn window(&self) -> Window {
        self.window
    }

    /// The rows the grid shows: the result's and the ones the reader added
    /// after it (issue #183). [`total_count`](Self::total_count) stays the
    /// result's — it is what a query and the status line are about.
    pub fn row_count(&self) -> u64 {
        self.total_count + self.added.len()
    }

    /// Rows the reader added, and the draft.
    pub fn added(&self) -> &AddedRows {
        &self.added
    }

    /// What display row `row` is.
    pub fn row_kind(&self, row: u64) -> RowKind {
        self.added.kind(row, self.total_count)
    }

    /// Turns the draft row on or off (the `add-row` attribute).
    pub fn set_add_row(&mut self, on: bool) {
        self.added.set_enabled(on, self.schema.len());
    }

    /// The edit history (issue #186).
    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    /// Mutable access for the transitions of added rows.
    pub fn added_mut(&mut self) -> &mut AddedRows {
        &mut self.added
    }

    /// Number of rows currently loaded into the page.
    pub fn loaded_rows(&self) -> usize {
        self.page.first().map_or(0, Vec::len)
    }

    /// The value of a logical cell, if its row is in the loaded page.
    pub fn cell(&self, cell: CellRef) -> Option<&Value> {
        self.value_at(cell.col, cell.row)
    }

    /// Loads a page of rows for the current window.
    ///
    /// The result must belong to the current [`Window`]: its rows are placed at
    /// `window.offset`. Emits a [`Patch::Columns`] when the schema changed, a
    /// [`Patch::RowCount`] when `total_count` changed, a [`Patch::Status`] when
    /// the status changed and a [`Patch::Cell`] for every cell that differs from
    /// the previously loaded value — so re-applying the same result produces
    /// nothing. A result is by definition a success, so it always leaves the
    /// status at [`GridStatus::Ready`] or, with no matching row,
    /// [`GridStatus::Empty`].
    pub fn apply_result(&mut self, result: QueryResult) -> Vec<Patch> {
        self.apply(result, false)
    }

    /// Like [`apply_result`](Self::apply_result), for rows of the *same* result
    /// — a scroll moved the window, nothing was sorted, filtered or replaced.
    /// The cell editor stays open, with the finding under it: the reader is in
    /// the middle of typing, and the editor sits in a slot the renderer keeps
    /// (issue #224). The unsaved marks still go, because the page holds the
    /// edited values and this result replaces them with the source's.
    pub fn apply_window_result(&mut self, result: QueryResult) -> Vec<Patch> {
        self.apply(result, true)
    }

    fn apply(&mut self, result: QueryResult, keep_edits: bool) -> Vec<Patch> {
        let mut patches = Vec::new();
        // Exactly one result carries the "selection cleared" notice: the one
        // that arrived because of the sort or filter that dropped it.
        self.announce_selection_cleared = std::mem::take(&mut self.selection_dropped);
        self.notice = self.pending_notice.take();
        // A fresh result is the source's word on every value, so the reader's
        // unsaved marks no longer mean anything.
        self.changed.clear();
        if keep_edits {
            let editing = self.editing;
            self.validations.retain(|(cell, _)| Some(*cell) == editing);
        } else {
            self.validations.clear();
            self.editing = None;
        }

        // The page's values stand over the source's, whatever order the rows
        // arrive in (issue #153).
        let mut result = result;
        self.overlay(&result.schema, &mut result.columns);
        // The hidden `row-muted` field rides after it, and is taken off first
        // (issue #534). A hidden key that is the same field stays the key's.
        let mut muted_held = None;
        if self.muted_hidden
            && let Some(name) = &self.muted
            && self.saves.key.as_ref() != Some(name)
            && result
                .schema
                .fields()
                .last()
                .is_some_and(|f| f.name == *name)
            && result.columns.len() == result.schema.len()
        {
            let mut fields = result.schema.fields().to_vec();
            fields.pop();
            muted_held = result.columns.pop();
            result.schema = Schema::new(fields);
        }
        // The hidden key rides last and is not drawn (issue #495).
        let mut held = None;
        if self.key_hidden
            && let Some(name) = &self.saves.key
            && result
                .schema
                .fields()
                .last()
                .is_some_and(|f| f.name == *name)
            && result.columns.len() == result.schema.len()
        {
            let mut fields = result.schema.fields().to_vec();
            let field = fields.pop().expect("checked above");
            let values = result.columns.pop().unwrap_or_default();
            result.schema = Schema::new(fields);
            held = Some((values, field.data_type));
        }

        if result.schema != self.schema {
            patches.push(Patch::Columns(result.schema.clone()));
        }
        if result.total_count != self.total_count {
            patches.push(Patch::RowCount(result.total_count));
        }
        let status = if result.total_count == 0 {
            GridStatus::Empty
        } else {
            GridStatus::Ready
        };
        if self.status != status {
            patches.push(Patch::Status(status.clone()));
        }

        let first = self.window.offset;
        for (col, column) in result.columns.iter().enumerate() {
            for (slot, value) in column.iter().enumerate() {
                let row = first.saturating_add(slot as u64);
                if self.value_at(col, row) != Some(value) {
                    patches.push(Patch::Cell {
                        cell: CellRef::new(row, col),
                        value: value.clone(),
                    });
                }
            }
        }

        self.schema = result.schema;
        self.added.fit(self.schema.len());
        self.total_count = result.total_count;
        self.page_offset = first;
        self.page = result.columns;
        self.key_held = held;
        self.muted_held = muted_held;
        self.status = status;
        // A result with fewer rows leaves no selection behind on rows that are
        // not there (issue #226).
        let rows = self.row_count();
        let kept = self.selection.partition_point(|row| *row < rows);
        if kept < self.selection.len() {
            self.selection.truncate(kept);
            patches.push(Patch::Selection(self.selection.clone()));
        }
        if self.anchor.is_some_and(|anchor| anchor >= rows) {
            self.anchor = None;
        }
        patches
    }

    /// Takes the typed schema of the columns without a result.
    ///
    /// A probe — the query with `limit 0` — tells the types before the first
    /// rows arrive; a filter written as text has to meet them before it is sent.
    /// Only the schema changes: rows, count and status wait for the result.
    pub fn adopt_schema(&mut self, schema: Schema) -> Vec<Patch> {
        if schema == self.schema {
            return Vec::new();
        }
        self.schema = schema.clone();
        vec![Patch::Columns(schema)]
    }

    /// Replaces the sort keys. Emits one [`Patch::Sort`] per column whose
    /// indicator changed, in schema order.
    pub fn set_sort(&mut self, sort: Vec<Sort>) -> Vec<Patch> {
        if self.sort == sort {
            return Vec::new();
        }
        let mut patches = Vec::new();
        for (column, field) in self.schema.fields().iter().enumerate() {
            let before = sort_key(&self.sort, field);
            let after = sort_key(&sort, field);
            if before != after {
                patches.push(Patch::Sort {
                    column,
                    sort: after.cloned(),
                });
            }
        }
        self.sort = sort;
        // A selection names positions; a different order puts different records
        // in them (see `invalidate_selection`).
        patches.extend(self.invalidate_selection());
        patches
    }

    /// The single active sort key as `(field, direction)`, the direction being
    /// the query wire token `"asc"`/`"desc"`.
    ///
    /// The grid mode sorted by at most one column; this accessor
    /// answers only the first key. [`sort_keys`](Self::sort_keys) gives the
    /// whole (multi-column) sort of the query.
    pub fn single_sort(&self) -> Option<(&str, &'static str)> {
        self.sort.first().map(|key| {
            let direction = match key.direction {
                SortDirection::Asc => "asc",
                SortDirection::Desc => "desc",
            };
            (key.field.as_str(), direction)
        })
    }

    /// All sort keys as `(field, direction)` wire tokens, in order.
    ///
    /// The query carries the whole list; the order is the user's — the first key
    /// is the primary sort. Owned because the caller builds the query while the
    /// state stays borrowed.
    pub fn sort_keys(&self) -> Vec<(String, &'static str)> {
        self.sort
            .iter()
            .map(|key| {
                let direction = match key.direction {
                    SortDirection::Asc => "asc",
                    SortDirection::Desc => "desc",
                };
                (key.field.as_str().to_owned(), direction)
            })
            .collect()
    }

    /// Toggles the single-column sort of `column`: none → ascending → descending
    /// → none, replacing any other key. An unknown column name is a no-op.
    ///
    /// This is the state half of the header-cell activation; the
    /// caller re-runs its query with the new [`single_sort`](Self::single_sort).
    pub fn toggle_sort(&mut self, column: &str) -> Vec<Patch> {
        if self.schema.index_of(column).is_none() {
            return Vec::new();
        }
        let Ok(field) = FieldName::new(column) else {
            return Vec::new();
        };
        let next = match self.sort.first() {
            Some(key) if key.field == field && key.direction == SortDirection::Asc => {
                Some(SortDirection::Desc)
            }
            Some(key) if key.field == field && key.direction == SortDirection::Desc => None,
            _ => Some(SortDirection::Asc),
        };
        let sort = next
            .map(|direction| {
                vec![Sort {
                    field,
                    direction,
                    nulls: Default::default(),
                    collation: Default::default(),
                }]
            })
            .unwrap_or_default();
        self.set_sort(sort)
    }

    /// Toggles `column` as an **additional** sort key, preserving the order of
    /// the existing keys.
    ///
    /// * A column not in the sort is appended ascending (the primary key stays
    ///   first).
    /// * An appended ascending key becomes descending.
    /// * A descending key is removed.
    ///
    /// An unknown column name is a no-op. The caller falls back to
    /// [`ensure_sorted`](Self::ensure_sorted) after a removal so a total order
    /// remains (rule S6).
    pub fn toggle_sort_multi(&mut self, column: &str) -> Vec<Patch> {
        if self.schema.index_of(column).is_none() {
            return Vec::new();
        }
        let Ok(field) = FieldName::new(column) else {
            return Vec::new();
        };
        let mut sort = self.sort.clone();
        match sort.iter().position(|key| key.field == field) {
            None => sort.push(Sort {
                field,
                direction: SortDirection::Asc,
                nulls: Default::default(),
                collation: Default::default(),
            }),
            Some(index) => {
                if sort[index].direction == SortDirection::Asc {
                    sort[index].direction = SortDirection::Desc;
                } else {
                    sort.remove(index);
                }
            }
        }
        self.set_sort(sort)
    }

    /// Ensures at least one sort key, defaulting to the first schema field
    /// ascending. Emits the sort patch when it had to set one.
    ///
    /// Grid mode pages with `offset`/`limit`, and rule S6 makes `offset` without
    /// a `sort` a validation error, so the grid keeps a sort at all times: when
    /// the user clears the sort, the grid falls back to this default instead of
    /// querying with an empty `sort`.
    pub fn ensure_sorted(&mut self) -> Vec<Patch> {
        if !self.sort.is_empty() {
            return Vec::new();
        }
        let Some(field) = self.schema.fields().first().map(|field| field.name.clone()) else {
            return Vec::new();
        };
        self.set_sort(vec![Sort {
            field,
            direction: SortDirection::Asc,
            nulls: Default::default(),
            collation: Default::default(),
        }])
    }

    /// Replaces the filter. Emits the new filter, or `None` to clear it.
    ///
    /// Drops the selection with it — see [`invalidate_selection`](Self::invalidate_selection).
    pub fn set_filter(&mut self, filter: Option<FilterExpr>) -> Vec<Patch> {
        if self.filter == filter {
            return Vec::new();
        }
        self.filter = filter.clone();
        let mut patches = vec![Patch::Filter(filter)];
        patches.extend(self.invalidate_selection());
        patches
    }

    /// Moves focus. Emits the old and new cell; either may be `None`.
    pub fn set_focus(&mut self, focus: Option<CellRef>) -> Vec<Patch> {
        if self.focus == focus {
            return Vec::new();
        }
        let from = self.focus;
        self.focus = focus;
        vec![Patch::Focus { from, to: focus }]
    }

    /// Moves or resizes the virtual window. The loaded page is left untouched;
    /// the renderer maps the change onto recycled rows, the next result fills
    /// them.
    pub fn set_window(&mut self, window: Window) -> Vec<Patch> {
        if self.window == window {
            return Vec::new();
        }
        self.window = window;
        vec![Patch::Window(window)]
    }

    fn value_at(&self, col: usize, row: u64) -> Option<&Value> {
        match self.added.kind(row, self.total_count) {
            RowKind::Source => {}
            kind => return self.added.value(kind, col),
        }
        let slot = row.checked_sub(self.page_offset)?;
        let slot = usize::try_from(slot).ok()?;
        self.page.get(col)?.get(slot)
    }
}

/// The sort key of a column, if the sort list names it.
fn sort_key<'a>(sort: &'a [Sort], field: &Field) -> Option<&'a Sort> {
    sort.iter().find(|key| key.field == field.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    use opengrid_query::{Collation, NullsOrder, SortDirection};
    use opengrid_types::{DataType, FieldName};

    /// A probe's schema is taken without touching rows or status.
    #[test]
    fn a_probe_schema_is_adopted_alone() {
        let text = Schema::new(vec![Field::new(
            FieldName::new("qty").unwrap(),
            DataType::Utf8,
        )]);
        let typed = Schema::new(vec![Field::new(
            FieldName::new("qty").unwrap(),
            DataType::Int64,
        )]);
        let mut state = GridState::new(text);
        let status = state.status().clone();
        assert_eq!(
            state.adopt_schema(typed.clone()),
            vec![Patch::Columns(typed.clone())]
        );
        assert_eq!(state.schema(), &typed);
        assert_eq!(state.status(), &status);
        assert_eq!(state.total_count(), 0);
        assert!(
            state.adopt_schema(typed).is_empty(),
            "the same schema is no change"
        );
    }

    pub(super) fn schema() -> Schema {
        Schema::new(vec![
            Field::required(FieldName::new("id").unwrap(), DataType::Int64),
            Field::new(FieldName::new("country").unwrap(), DataType::Utf8),
            Field::new(FieldName::new("amount").unwrap(), DataType::Int64),
        ])
    }

    /// A three-column result (`id`, `country`, `amount`) in schema order.
    pub(super) fn result(rows: &[(i64, &str, i64)], total_count: u64) -> QueryResult {
        let ids = rows.iter().map(|(id, _, _)| Value::Int64(*id)).collect();
        let countries = rows
            .iter()
            .map(|(_, country, _)| Value::Utf8((*country).to_owned()))
            .collect();
        let amounts = rows
            .iter()
            .map(|(_, _, amount)| Value::Int64(*amount))
            .collect();
        QueryResult::new(schema(), vec![ids, countries, amounts], total_count)
    }

    fn sort(field: &str, direction: SortDirection) -> Sort {
        Sort {
            field: FieldName::new(field).unwrap(),
            direction,
            nulls: NullsOrder::default(),
            collation: Collation::default(),
        }
    }

    /// Issue #224: a scroll brings rows of the same result, and must not take
    /// the editor away from a reader who is typing. A new query still does.
    #[test]
    fn a_window_result_keeps_the_editor_and_a_data_result_closes_it() {
        let rows = [(1, "DE", 10), (2, "FR", 20)];
        let cell = CellRef::new(1, 2);

        let mut state = GridState::new(schema());
        state.apply_result(result(&rows, 2));
        state.begin_edit(cell);
        assert_eq!(state.editing(), Some(cell));
        state.set_cell(cell, Value::Int64(99));
        assert!(state.is_changed(cell));

        state.apply_window_result(result(&rows, 2));
        assert_eq!(state.editing(), Some(cell), "the editor stays");
        assert!(
            !state.is_changed(cell),
            "the marks go: the source's value is shown again"
        );

        state.apply_result(result(&rows, 2));
        assert_eq!(state.editing(), None, "a new query closes it");
    }

    #[test]
    fn identical_result_produces_no_patches() {
        let mut state = GridState::new(schema());
        let first = state.apply_result(result(&[(1, "DE", 10)], 1));
        assert!(!first.is_empty());

        assert_eq!(state.apply_result(result(&[(1, "DE", 10)], 1)), Vec::new());
    }

    #[test]
    fn single_cell_change_yields_only_that_patch() {
        let mut state = GridState::new(schema());
        state.set_window(Window::new(0, 3));
        state.apply_result(result(&[(1, "DE", 10), (2, "FR", 20), (3, "US", 30)], 3));

        let patches = state.apply_result(result(&[(1, "DE", 10), (2, "FR", 99), (3, "US", 30)], 3));

        assert_eq!(
            patches,
            vec![Patch::Cell {
                cell: CellRef::new(1, 2),
                value: Value::Int64(99),
            }]
        );
    }

    #[test]
    fn total_count_change_yields_only_row_count() {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10)], 1));

        assert_eq!(
            state.apply_result(result(&[(1, "DE", 10)], 7)),
            vec![Patch::RowCount(7)]
        );
    }

    #[test]
    fn column_change_yields_only_columns() {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10)], 1));

        let narrowed = Schema::new(vec![
            Field::required(FieldName::new("id").unwrap(), DataType::Int64),
            Field::new(FieldName::new("country").unwrap(), DataType::Utf8),
        ]);
        let narrowed_result = QueryResult::new(
            narrowed.clone(),
            vec![vec![Value::Int64(1)], vec![Value::Utf8("DE".to_owned())]],
            1,
        );

        assert_eq!(
            state.apply_result(narrowed_result),
            vec![Patch::Columns(narrowed)]
        );
    }

    #[test]
    fn result_after_a_window_move_fills_the_new_rows() {
        let mut state = GridState::new(schema());
        state.set_window(Window::new(0, 2));
        state.apply_result(result(&[(1, "DE", 10), (2, "FR", 20)], 4));

        assert_eq!(
            state.set_window(Window::new(2, 2)),
            vec![Patch::Window(Window::new(2, 2))]
        );
        let patches = state.apply_result(result(&[(3, "US", 30), (4, "ES", 40)], 4));

        // Rows 2 and 3 were not loaded before, so all six cells are new.
        assert_eq!(patches.len(), 6);
        assert!(patches.contains(&Patch::Cell {
            cell: CellRef::new(2, 0),
            value: Value::Int64(3),
        }));
        assert!(patches.contains(&Patch::Cell {
            cell: CellRef::new(3, 2),
            value: Value::Int64(40),
        }));
    }

    #[test]
    fn focus_transition_is_minimal() {
        let mut state = GridState::new(schema());
        let cell = CellRef::new(2, 1);
        let other = CellRef::new(5, 0);

        assert_eq!(
            state.set_focus(Some(cell)),
            vec![Patch::Focus {
                from: None,
                to: Some(cell),
            }]
        );
        assert_eq!(state.set_focus(Some(cell)), Vec::new());
        assert_eq!(
            state.set_focus(Some(other)),
            vec![Patch::Focus {
                from: Some(cell),
                to: Some(other),
            }]
        );
        assert_eq!(
            state.set_focus(None),
            vec![Patch::Focus {
                from: Some(other),
                to: None,
            }]
        );
        assert_eq!(state.set_focus(None), Vec::new());
    }

    #[test]
    fn sort_transition_reports_changed_columns() {
        let mut state = GridState::new(schema());
        let amount_desc = sort("amount", SortDirection::Desc);

        assert_eq!(
            state.set_sort(vec![amount_desc.clone()]),
            vec![Patch::Sort {
                column: 2,
                sort: Some(amount_desc.clone()),
            }]
        );
        assert_eq!(state.set_sort(vec![amount_desc.clone()]), Vec::new());

        let amount_asc = sort("amount", SortDirection::Asc);
        assert_eq!(
            state.set_sort(vec![amount_asc.clone()]),
            vec![Patch::Sort {
                column: 2,
                sort: Some(amount_asc),
            }]
        );
        assert_eq!(
            state.set_sort(Vec::new()),
            vec![Patch::Sort {
                column: 2,
                sort: None,
            }]
        );
    }

    #[test]
    fn single_sort_reads_the_first_key_as_a_wire_token() {
        let mut state = GridState::new(schema());
        assert_eq!(state.single_sort(), None);

        state.set_sort(vec![sort("country", SortDirection::Desc)]);
        assert_eq!(state.single_sort(), Some(("country", "desc")));

        state.set_sort(vec![sort("id", SortDirection::Asc)]);
        assert_eq!(state.single_sort(), Some(("id", "asc")));
    }

    #[test]
    fn toggle_sort_cycles_none_asc_desc_none() {
        let mut state = GridState::new(schema());

        state.toggle_sort("country");
        assert_eq!(state.single_sort(), Some(("country", "asc")));
        state.toggle_sort("country");
        assert_eq!(state.single_sort(), Some(("country", "desc")));
        state.toggle_sort("country");
        assert_eq!(state.single_sort(), None);

        // A different column starts a fresh ascending sort.
        state.toggle_sort("country");
        state.toggle_sort("amount");
        assert_eq!(state.single_sort(), Some(("amount", "asc")));

        // An unknown column is a no-op.
        assert_eq!(state.toggle_sort("missing"), Vec::new());
        assert_eq!(state.single_sort(), Some(("amount", "asc")));
    }

    /// Multi-sort appends additional keys, keeps their order and toggles a key
    /// asc → desc → removed.
    #[test]
    fn multi_sort_appends_and_preserves_order() {
        let mut state = GridState::new(schema());

        state.toggle_sort_multi("country");
        state.toggle_sort_multi("amount");
        assert_eq!(
            state.sort_keys(),
            [("country".to_owned(), "asc"), ("amount".to_owned(), "asc"),]
        );

        // The first key keeps its position while the second toggles.
        state.toggle_sort_multi("amount");
        assert_eq!(
            state.sort_keys(),
            [("country".to_owned(), "asc"), ("amount".to_owned(), "desc"),]
        );

        // The next activation removes it, leaving the primary key.
        state.toggle_sort_multi("amount");
        assert_eq!(state.sort_keys(), [("country".to_owned(), "asc")]);

        // An unknown column is a no-op.
        let before = state.sort_keys();
        assert_eq!(state.toggle_sort_multi("missing"), Vec::new());
        assert_eq!(state.sort_keys(), before);
    }

    /// The grid keeps a sort at all times (S6): clearing falls back to the first
    /// schema field ascending.
    #[test]
    fn ensure_sorted_defaults_to_the_first_field() {
        let mut state = GridState::new(schema());
        assert_eq!(state.single_sort(), None);

        assert_eq!(
            state.ensure_sorted(),
            vec![Patch::Sort {
                column: 0,
                sort: Some(sort("id", SortDirection::Asc)),
            }]
        );
        assert_eq!(state.single_sort(), Some(("id", "asc")));
        assert_eq!(state.ensure_sorted(), Vec::new());
    }

    #[test]
    fn sort_reports_every_changed_column_in_schema_order() {
        let mut state = GridState::new(schema());

        let patches = state.set_sort(vec![
            sort("country", SortDirection::Asc),
            sort("id", SortDirection::Desc),
        ]);

        assert_eq!(
            patches,
            vec![
                Patch::Sort {
                    column: 0,
                    sort: Some(sort("id", SortDirection::Desc)),
                },
                Patch::Sort {
                    column: 1,
                    sort: Some(sort("country", SortDirection::Asc)),
                },
            ]
        );
    }

    #[test]
    fn filter_transition_reports_the_new_filter() {
        let mut state = GridState::new(schema());
        let filter = FilterExpr::IsNull {
            field: FieldName::new("country").unwrap(),
        };

        assert_eq!(
            state.set_filter(Some(filter.clone())),
            vec![Patch::Filter(Some(filter.clone()))]
        );
        assert_eq!(state.set_filter(Some(filter)), Vec::new());
        assert_eq!(state.set_filter(None), vec![Patch::Filter(None)]);
        assert_eq!(state.set_filter(None), Vec::new());
    }

    #[test]
    fn window_transition_reports_the_window() {
        let mut state = GridState::new(schema());
        let window = Window::new(40, 20);

        assert_eq!(state.set_window(window), vec![Patch::Window(window)]);
        assert_eq!(state.set_window(window), Vec::new());
    }

    /// A fresh grid has not been answered yet, and the first result flips the
    /// status to `Ready` — once, not on every later result.
    /// A second sentence joins the one that waits for the next result, and
    /// the same sentence does not join itself.
    #[test]
    fn a_notice_is_added_to_the_one_that_waits() {
        let mut state = GridState::new(schema());
        state.add_notice("alone".to_owned());
        assert_eq!(state.notice(), Some("alone"));

        let mut state = GridState::new(schema());
        state.notice_with_result("pinned".to_owned());
        assert_eq!(state.notice(), None, "with the result, not before");
        state.add_notice("let go".to_owned());
        assert_eq!(state.notice(), Some("pinned · let go"));
        state.add_notice("let go".to_owned());
        assert_eq!(state.notice(), Some("pinned · let go"));

        // The result came first and put the sentence into the line: it stays
        // there when the second one is added, and both wait for the next
        // result as an announcement does.
        let mut state = GridState::new(schema());
        state.notice_with_result("pinned".to_owned());
        state.apply_result(result(&[], 0));
        assert_eq!(state.notice(), Some("pinned"));
        state.add_notice("let go".to_owned());
        assert_eq!(state.notice(), Some("pinned · let go"));
        state.apply_result(result(&[], 0));
        assert_eq!(state.notice(), Some("pinned · let go"));
        state.apply_result(result(&[], 0));
        assert_eq!(state.notice(), None);
    }

    #[test]
    fn the_first_result_reports_ready_once() {
        let mut state = GridState::new(schema());
        assert_eq!(state.status(), &GridStatus::Loading);

        let patches = state.apply_result(result(&[(1, "DE", 10)], 1));
        assert!(patches.contains(&Patch::Status(GridStatus::Ready)));
        assert_eq!(state.status(), &GridStatus::Ready);

        // A second, different result is still `Ready`: no status patch.
        let patches = state.apply_result(result(&[(1, "DE", 10)], 7));
        assert_eq!(patches, vec![Patch::RowCount(7)]);
    }

    /// A result with no matching row is `Empty`, not a silent zero-row `Ready`.
    #[test]
    fn a_result_without_rows_reports_empty() {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10)], 1));

        let patches = state.apply_result(result(&[], 0));
        assert!(patches.contains(&Patch::Status(GridStatus::Empty)));
        assert_eq!(state.status(), &GridStatus::Empty);

        // And back to `Ready` with the next non-empty result.
        let patches = state.apply_result(result(&[(1, "DE", 10)], 1));
        assert!(patches.contains(&Patch::Status(GridStatus::Ready)));
    }

    /// The error status is a transition like any other: minimal, and cleared by
    /// the next successful result.
    #[test]
    fn the_error_status_is_a_minimal_transition() {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10)], 1));

        let failed = GridStatus::Error("Die Daten konnten nicht geladen werden".to_owned());
        assert_eq!(
            state.set_status(failed.clone()),
            vec![Patch::Status(failed.clone())]
        );
        assert_eq!(state.set_status(failed), Vec::new());

        let patches = state.apply_result(result(&[(1, "DE", 10)], 1));
        assert_eq!(patches, vec![Patch::Status(GridStatus::Ready)]);
    }

    #[test]
    fn cells_are_read_by_logical_row() {
        let mut state = GridState::new(schema());
        state.set_window(Window::new(10, 2));
        state.apply_result(result(&[(10, "DE", 10), (11, "FR", 20)], 100));

        assert_eq!(state.total_count(), 100);
        assert_eq!(state.loaded_rows(), 2);
        assert_eq!(
            state.cell(CellRef::new(10, 1)),
            Some(&Value::Utf8("DE".to_owned()))
        );
        assert_eq!(state.cell(CellRef::new(11, 2)), Some(&Value::Int64(20)));
        // Rows outside the loaded page, and columns outside the schema.
        assert_eq!(state.cell(CellRef::new(9, 1)), None);
        assert_eq!(state.cell(CellRef::new(12, 0)), None);
        assert_eq!(state.cell(CellRef::new(10, 9)), None);
    }
}

#[cfg(test)]
mod selection_tests {
    use super::tests::{result, schema};
    use super::*;
    use opengrid_types::FieldName;

    fn grid() -> GridState {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10)], 100));
        state
    }

    /// A selection is a set of logical rows, and toggling it is symmetric.
    #[test]
    fn a_row_toggles_in_and_out() {
        let mut state = grid();
        assert_eq!(state.toggle_selection(3), vec![Patch::Selection(vec![3])]);
        assert!(state.is_selected(3));
        assert_eq!(state.toggle_selection(3), vec![Patch::Selection(vec![])]);
        assert!(!state.is_selected(3));
    }

    /// The rows come out ascending whatever order they went in — the renderer
    /// and the page both read this list, and neither should have to sort it.
    #[test]
    fn the_selection_is_ordered() {
        let mut state = grid();
        state.toggle_selection(7);
        state.toggle_selection(2);
        state.toggle_selection(5);
        assert_eq!(state.selection(), [2, 5, 7]);
    }

    /// `Shift` extends from the last plain toggle, in either direction, and
    /// keeps what was already there.
    #[test]
    fn a_range_extends_from_the_anchor() {
        let mut state = grid();
        state.toggle_selection(4);
        state.extend_selection(7);
        assert_eq!(state.selection(), [4, 5, 6, 7]);

        // Backwards from the same anchor, and the earlier rows stay.
        state.toggle_selection(20);
        state.extend_selection(18);
        assert_eq!(state.selection(), [4, 5, 6, 7, 18, 19, 20]);
    }

    /// `Shift` before anything else has no range to extend, so it is a toggle.
    #[test]
    fn a_range_without_an_anchor_is_a_toggle() {
        let mut state = grid();
        assert_eq!(state.extend_selection(9), vec![Patch::Selection(vec![9])]);
    }

    /// Extending a range keeps what was selected, adds the rest of the range,
    /// and says nothing when there was nothing to add — whatever lies inside,
    /// below or above the range already.
    #[test]
    fn extending_a_range_adds_what_is_missing() {
        // `toggle` selects the rows in order, the last one becomes the anchor.
        let extended = |toggle: &[u64], to: u64| {
            let mut state = grid();
            for row in toggle {
                state.toggle_selection(*row);
            }
            let patches = state.extend_selection(to);
            (state.selection().to_vec(), patches)
        };
        // Holes inside the range are filled, rows outside it stay.
        assert_eq!(extended(&[2, 5, 9, 4], 7).0, [2, 4, 5, 6, 7, 9]);
        // Downwards, with the selection above the range.
        assert_eq!(extended(&[50, 60, 40], 37).0, [37, 38, 39, 40, 50, 60]);
        // Upwards, with the selection below the range.
        assert_eq!(extended(&[1, 2, 10], 12).0, [1, 2, 10, 11, 12]);
        // Everything of the range is selected already: nothing to say.
        let (rows, patches) = extended(&[4, 5, 3], 5);
        assert_eq!(rows, [3, 4, 5]);
        assert!(patches.is_empty());
        // Otherwise the patch carries the whole selection.
        let (rows, patches) = extended(&[3], 5);
        assert_eq!(patches, vec![Patch::Selection(rows)]);
    }

    /// "Select all" means every matching row, not every loaded one — the grid
    /// holds one page, the selection is logical.
    #[test]
    fn select_all_reaches_rows_the_window_never_showed() {
        let mut state = grid();
        assert_eq!(state.loaded_rows(), 1);
        state.select_all();
        assert_eq!(state.selection().len(), 100);
        assert!(state.is_selected(99), "far outside the loaded page");
    }

    /// **The constraint that decides the behaviour.** A selection names
    /// positions, and sorting puts different records in them.
    #[test]
    fn sorting_and_filtering_drop_the_selection() {
        let mut state = grid();
        state.toggle_selection(3);
        let patches = state.toggle_sort("id");
        assert!(
            patches.contains(&Patch::Selection(Vec::new())),
            "sorting must say that the selection is gone: {patches:?}"
        );
        assert!(state.selection().is_empty());

        state.toggle_selection(3);
        let patches = state.set_filter(Some(FilterExpr::IsNull {
            field: FieldName::new("name").unwrap(),
        }));
        assert!(patches.contains(&Patch::Selection(Vec::new())));
        assert!(state.selection().is_empty());
    }

    /// Scrolling is not a change of the rows, so it leaves the selection alone.
    #[test]
    fn scrolling_keeps_the_selection() {
        let mut state = grid();
        state.toggle_selection(3);
        state.set_window(Window::new(40, 20));
        state.apply_result(result(&[(41, "FR", 20)], 100));
        assert_eq!(
            state.selection(),
            [3],
            "the row is off-screen, not unselected"
        );
    }

    /// Nothing to change means no patch — the same rule the rest of the state
    /// follows, so a repeated key does not announce twice.
    #[test]
    fn an_unchanged_selection_is_silent() {
        let mut state = grid();
        assert!(state.clear_selection().is_empty());
        state.select_all();
        assert!(state.select_all().is_empty());
    }
}

#[cfg(test)]
mod edit_tests {
    use super::tests::{result, schema};
    use super::*;
    use opengrid_types::DataType;

    fn grid() -> GridState {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10), (2, "FR", 20)], 2));
        state
    }

    /// The editor opens on a loaded cell and closes again.
    #[test]
    fn the_editor_opens_and_closes() {
        let mut state = grid();
        let cell = CellRef::new(0, 1);
        assert_eq!(state.begin_edit(cell), vec![Patch::Editing(Some(cell))]);
        assert_eq!(state.editing(), Some(cell));
        assert!(state.begin_edit(cell).is_empty(), "already open");
        assert_eq!(state.end_edit(), vec![Patch::Editing(None)]);
        assert!(state.end_edit().is_empty());
    }

    /// A cell outside the loaded page has no value to start from.
    #[test]
    fn a_cell_without_a_value_cannot_be_edited() {
        let mut state = grid();
        assert!(state.begin_edit(CellRef::new(500, 0)).is_empty());
        assert_eq!(state.editing(), None);
    }

    /// A committed value shows at once and is marked as unsaved.
    #[test]
    fn a_changed_cell_shows_and_is_marked() {
        let mut state = grid();
        let cell = CellRef::new(1, 1);
        let value = Value::Utf8("NL".to_owned());
        assert_eq!(
            state.set_cell(cell, value.clone()),
            vec![Patch::Cell {
                cell,
                value: value.clone()
            }]
        );
        assert_eq!(state.cell(cell), Some(&value));
        assert!(state.is_changed(cell));
        assert!(!state.is_changed(CellRef::new(0, 1)));
        // The same value again is not a change.
        assert!(state.set_cell(cell, value).is_empty());
    }

    /// A fresh result is the source's word: the marks and the editor go.
    #[test]
    fn a_new_result_clears_the_marks() {
        let mut state = grid();
        let cell = CellRef::new(0, 1);
        state.set_cell(cell, Value::Utf8("NL".to_owned()));
        state.begin_edit(cell);

        state.apply_result(result(&[(1, "DE", 10), (2, "FR", 20)], 2));
        assert!(!state.is_changed(cell), "the source has spoken");
        assert_eq!(state.editing(), None);
    }

    fn keyed() -> GridState {
        let mut state = grid();
        state.set_row_key(Some(FieldName::new("id").unwrap()));
        state
    }

    fn name(text: &str) -> FieldName {
        FieldName::new(text).unwrap()
    }

    /// A row is named by its key field's value (issue #153).
    #[test]
    fn a_row_is_named_by_its_key() {
        let state = keyed();
        assert_eq!(state.row_key(1), Some(&Value::Int64(2)));
        assert_eq!(grid().row_key(1), None, "no key without `row-key`");
    }

    /// A key the layout hides rides last in the result and is not a column of
    /// the state, yet it still names the rows (issue #495).
    #[test]
    fn a_hidden_key_still_names_the_rows() {
        let mut state = GridState::new(Schema::new(schema().fields()[1..].to_vec()));
        state.set_row_key(Some(FieldName::new("id").unwrap()));
        state.set_row_key_hidden(true);
        state.set_window(Window::new(0, 10));
        let full = result(&[(1, "DE", 10), (2, "FR", 20)], 2);
        let columns = vec![
            full.columns[1].clone(),
            full.columns[2].clone(),
            full.columns[0].clone(),
        ];
        let fields = vec![
            schema().fields()[1].clone(),
            schema().fields()[2].clone(),
            schema().fields()[0].clone(),
        ];
        state.apply_result(QueryResult::new(Schema::new(fields), columns, 2));
        assert_eq!(state.schema().len(), 2, "the key is not a shown column");
        assert_eq!(state.row_key(1), Some(&Value::Int64(2)));
        assert_eq!(state.row_of_key(&Value::Int64(2)), Some(1));
        assert_eq!(state.row_key_type(), Some(opengrid_types::DataType::Int64));
    }

    /// A fresh state keeps the type of a hidden key a result told before, so
    /// it selects by key ahead of its own first result; it names no row until
    /// the rows come (issue #529).
    #[test]
    fn a_held_key_type_types_the_key_before_a_result() {
        let mut state = GridState::new(Schema::new(schema().fields()[1..].to_vec()));
        state.set_row_key(Some(FieldName::new("id").unwrap()));
        assert_eq!(state.row_key_type(), None, "nothing told the type yet");
        state.hold_row_key_type(opengrid_types::DataType::Int64);
        assert_eq!(state.row_key_type(), Some(opengrid_types::DataType::Int64));
        assert_eq!(state.row_key(0), None);
    }

    /// A result of `id`, `country` and a boolean `off`, in that order, with
    /// `off` last — the way the query asks for a field the grid does not show.
    fn with_off(rows: &[(i64, &str, bool)]) -> QueryResult {
        let fields = vec![
            schema().fields()[0].clone(),
            schema().fields()[1].clone(),
            Field::new(FieldName::new("off").unwrap(), DataType::Bool),
        ];
        QueryResult::new(
            Schema::new(fields),
            vec![
                rows.iter().map(|(id, _, _)| Value::Int64(*id)).collect(),
                rows.iter()
                    .map(|(_, country, _)| Value::Utf8((*country).to_owned()))
                    .collect(),
                rows.iter().map(|(_, _, off)| Value::Bool(*off)).collect(),
            ],
            rows.len() as u64,
        )
    }

    /// A row is muted when the `row-muted` field is `true` in its record: the
    /// field's own column, or — left out of the columns — the one the query
    /// asked for last and the state took off the result (issue #534).
    #[test]
    fn a_row_is_muted_by_its_field_shown_or_hidden() {
        let rows = [(1, "DE", false), (2, "FR", true), (3, "NL", false)];
        // Shown: the column is in the schema.
        let mut shown = GridState::new(with_off(&rows).schema);
        shown.set_row_muted(Some(name("off")), false);
        shown.set_window(Window::new(0, 10));
        shown.apply_result(with_off(&rows));
        assert_eq!(shown.schema().len(), 3);
        assert_eq!(
            [0, 1, 2].map(|row| shown.row_muted(row)),
            [false, true, false]
        );
        // Hidden: apart from the schema, and still read by row.
        let mut hidden = GridState::new(Schema::new(schema().fields()[..2].to_vec()));
        hidden.set_row_muted(Some(name("off")), true);
        hidden.set_window(Window::new(0, 10));
        hidden.apply_result(with_off(&rows));
        assert_eq!(hidden.schema().len(), 2, "the field is not a shown column");
        assert_eq!(
            [0, 1, 2].map(|row| hidden.row_muted(row)),
            [false, true, false]
        );
        assert!(!hidden.row_muted(3), "no row there");
        // No field named: nothing is muted.
        hidden.set_row_muted(None, false);
        assert!(!hidden.row_muted(1));
    }

    /// The muted value follows the record: a window further down answers for
    /// its own rows, and an edit of a shown field takes effect at once.
    #[test]
    fn a_muted_row_follows_its_record() {
        let mut state = GridState::new(Schema::new(schema().fields()[..2].to_vec()));
        state.set_row_muted(Some(name("off")), true);
        state.set_window(Window::new(0, 2));
        state.apply_result(with_off(&[(1, "DE", true), (2, "FR", false)]));
        assert!(state.row_muted(0));
        state.set_window(Window::new(2, 2));
        state.apply_window_result(with_off(&[(3, "NL", false), (4, "IT", true)]));
        assert_eq!(
            [2, 3].map(|row| state.row_muted(row)),
            [false, true],
            "the rows of the new window, not the old ones"
        );
        assert!(!state.row_muted(0), "rows of the old window are not held");

        let mut shown = GridState::new(with_off(&[]).schema);
        shown.set_row_muted(Some(name("off")), false);
        shown.set_window(Window::new(0, 2));
        shown.apply_result(with_off(&[(1, "DE", false), (2, "FR", false)]));
        shown.set_cell(CellRef::new(1, 2), Value::Bool(true));
        assert!(shown.row_muted(1) && !shown.row_muted(0));
    }

    /// A field that is `row-key` too is held once, by the key, and mutes by it.
    #[test]
    fn a_muted_field_that_is_the_hidden_key_still_mutes() {
        let mut state = GridState::new(Schema::new(schema().fields()[1..2].to_vec()));
        state.set_row_key(Some(name("off")));
        state.set_row_key_hidden(true);
        state.set_row_muted(Some(name("off")), true);
        state.set_window(Window::new(0, 2));
        let full = with_off(&[(1, "DE", true), (2, "FR", false)]);
        let result = QueryResult::new(
            Schema::new(vec![
                full.schema.fields()[1].clone(),
                full.schema.fields()[2].clone(),
            ]),
            vec![full.columns[1].clone(), full.columns[2].clone()],
            2,
        );
        state.apply_result(result);
        assert_eq!(state.schema().len(), 1);
        assert_eq!([0, 1].map(|row| state.row_muted(row)), [true, false]);
        assert_eq!(state.row_key(1), Some(&Value::Bool(false)), "still the key");
    }

    /// A validator's word stays on the cell until the next result; the page's
    /// `invalid` stays with the record, with its sentence (issue #188).
    #[test]
    fn a_cell_carries_what_was_said_about_it() {
        let mut state = keyed();
        let cell = CellRef::new(1, 1);
        assert_eq!(state.finding(cell), None);

        let finding = Finding {
            level: Level::Warning,
            message: "Is that right?".to_owned(),
        };
        state.set_validation(cell, Some(finding.clone()));
        assert_eq!(state.finding(cell), Some(finding));
        state.apply_result(result(&[(1, "DE", 10), (2, "FR", 20)], 2));
        assert_eq!(state.finding(cell), None, "the source has spoken");

        state.set_cell_state(Value::Int64(2), name("country"), CellState::Invalid);
        state.set_cell_message(Value::Int64(2), name("country"), Some("Taken.".to_owned()));
        assert_eq!(
            state.finding(cell),
            Some(Finding {
                level: Level::Error,
                message: "Taken.".to_owned()
            })
        );
        // It survives a result: the page said it of the record.
        state.apply_result(result(&[(1, "DE", 10), (2, "FR", 20)], 2));
        assert_eq!(
            state.finding(cell).map(|finding| finding.message),
            Some("Taken.".to_owned())
        );
    }

    fn notice_cell(state: &mut GridState, key: i64, text: &str) {
        state.set_cell_notice(Value::Int64(key), name("country"), text.to_owned());
    }

    fn withdraw(state: &mut GridState, key: i64) {
        state.withdraw_cell_notice(&Value::Int64(key), &name("country"));
    }

    /// A cell takes back its own sentence, and only while it is the line's.
    #[test]
    fn a_cell_takes_back_its_own_notice() {
        let mut state = keyed();
        notice_cell(&mut state, 1, "X");
        assert_eq!(state.notice(), Some("X"));
        withdraw(&mut state, 1);
        assert_eq!(state.notice(), None);

        // The one that waits for the next result goes too.
        notice_cell(&mut state, 1, "X");
        state.apply_result(result(&[], 0));
        withdraw(&mut state, 1);
        state.apply_result(result(&[], 0));
        assert_eq!(state.notice(), None);
    }

    #[test]
    fn another_cells_notice_stays() {
        let mut state = keyed();
        notice_cell(&mut state, 1, "X");
        notice_cell(&mut state, 2, "Y");
        withdraw(&mut state, 1);
        assert_eq!(state.notice(), Some("Y"));
        withdraw(&mut state, 2);
        assert_eq!(state.notice(), None);
    }

    #[test]
    fn a_notice_something_else_replaced_stays() {
        let mut state = keyed();
        notice_cell(&mut state, 1, "X");
        state.set_notice("Filter".to_owned());
        withdraw(&mut state, 1);
        assert_eq!(state.notice(), Some("Filter"));

        // Even the same words, said by something else, are not the cell's.
        notice_cell(&mut state, 1, "X");
        state.set_notice("X".to_owned());
        withdraw(&mut state, 1);
        assert_eq!(state.notice(), Some("X"));

        // Joined to by another sentence, the line is no longer the cell's.
        notice_cell(&mut state, 1, "X");
        state.append_notice("more".to_owned());
        withdraw(&mut state, 1);
        assert_eq!(state.notice(), Some("X · more"));
    }

    #[test]
    fn the_same_words_from_two_cells_belong_to_the_last() {
        let mut state = keyed();
        notice_cell(&mut state, 1, "Same");
        notice_cell(&mut state, 2, "Same");
        withdraw(&mut state, 1);
        assert_eq!(state.notice(), Some("Same"));
        withdraw(&mut state, 2);
        assert_eq!(state.notice(), None);
    }

    /// `saved` takes the unsaved mark off; `error` keeps value and mark.
    #[test]
    fn the_page_says_what_became_of_an_edit() {
        let mut state = keyed();
        let cell = CellRef::new(1, 1);
        state.set_cell(cell, Value::Utf8("NL".to_owned()));

        let at = state.set_cell_state(Value::Int64(2), name("country"), CellState::Saving);
        assert_eq!(at, Some(cell));
        assert_eq!(state.cell_state(cell), Some(CellState::Saving));
        assert!(state.is_changed(cell), "saving is not saved");

        state.set_cell_state(Value::Int64(2), name("country"), CellState::Error);
        assert_eq!(state.cell_state(cell), Some(CellState::Error));
        assert!(state.is_changed(cell));
        assert_eq!(state.cell(cell), Some(&Value::Utf8("NL".to_owned())));

        state.set_cell_state(Value::Int64(2), name("country"), CellState::Saved);
        assert_eq!(state.cell_state(cell), Some(CellState::Saved));
        assert!(!state.is_changed(cell));
        assert_eq!(state.cell_state(CellRef::new(0, 1)), None, "another record");
    }

    /// Without `row-key` there is no record to name.
    #[test]
    fn a_state_needs_a_row_key() {
        let mut state = grid();
        assert_eq!(
            state.set_cell_state(Value::Int64(2), name("country"), CellState::Saved),
            None
        );
        assert_eq!(state.cell_state(CellRef::new(1, 1)), None);
    }

    /// The state stays with the record when a sort moves it.
    #[test]
    fn a_state_follows_its_record() {
        let mut state = keyed();
        state.set_cell_state(Value::Int64(2), name("country"), CellState::Error);
        state.apply_result(result(&[(2, "FR", 20), (1, "DE", 10)], 2));
        assert_eq!(state.cell_state(CellRef::new(0, 1)), Some(CellState::Error));
        assert_eq!(state.cell_state(CellRef::new(1, 1)), None);
    }

    /// The page's values show without a mark and outlive a result.
    #[test]
    fn the_page_sets_values_that_are_not_edits() {
        let mut state = keyed();
        let cells = state.set_values(vec![(Value::Int64(1), name("amount"), Value::Int64(99))]);
        assert_eq!(cells, vec![CellRef::new(0, 2)]);
        assert_eq!(state.cell(CellRef::new(0, 2)), Some(&Value::Int64(99)));
        assert!(!state.is_changed(CellRef::new(0, 2)));
        assert!(
            state
                .set_values(vec![(Value::Int64(1), name("amount"), Value::Int64(99))])
                .is_empty(),
            "the same value again changes nothing"
        );

        // Sorted the other way round: the value is still the record's.
        state.apply_result(result(&[(2, "FR", 20), (1, "DE", 10)], 2));
        assert_eq!(state.cell(CellRef::new(1, 2)), Some(&Value::Int64(99)));
        assert_eq!(state.cell(CellRef::new(0, 2)), Some(&Value::Int64(20)));
    }

    /// Another key field makes the old keys meaningless.
    #[test]
    fn a_new_row_key_forgets_what_was_said() {
        let mut state = keyed();
        state.set_cell_state(Value::Int64(2), name("country"), CellState::Error);
        state.set_row_key(Some(name("id")));
        assert_eq!(state.cell_state(CellRef::new(1, 1)), Some(CellState::Error));
        state.set_row_key(Some(name("amount")));
        state.set_row_key(Some(name("id")));
        assert_eq!(state.cell_state(CellRef::new(1, 1)), None);
    }

    /// The values held of a hidden key are the old field's: under another key
    /// they would name every record wrongly (issue #750).
    #[test]
    fn a_new_row_key_forgets_the_hidden_ones_values() {
        let mut state = GridState::new(Schema::new(schema().fields()[1..].to_vec()));
        state.set_row_key(Some(name("id")));
        state.set_row_key_hidden(true);
        state.set_window(Window::new(0, 10));
        let full = result(&[(1, "DE", 10), (2, "FR", 20)], 2);
        let [id, country, amount] =
            [0, 1, 2].map(|col| (full.schema.fields()[col].clone(), full.columns[col].clone()));
        let (fields, columns) = [country, amount, id].into_iter().unzip();
        state.apply_result(QueryResult::new(Schema::new(fields), columns, 2));
        assert_eq!(state.row_key(1), Some(&Value::Int64(2)));

        state.set_row_key(Some(name("amount")));
        assert_eq!(state.row_key(1), Some(&Value::Int64(20)), "a shown field");
        assert_eq!(state.row_of_key(&Value::Int64(2)), None);
        state.set_row_key(Some(name("elsewhere")));
        assert_eq!(state.row_key(1), None, "not known before a result");
    }

    /// A selection dropped before this state existed (a view applied)
    /// is said by the next result — once — like one dropped by a sort.
    #[test]
    fn a_selection_dropped_elsewhere_is_said_once() {
        let mut state = grid();
        state.apply_result(result(&[(1, "DE", 10)], 1));
        assert!(!state.announce_selection_cleared(), "nothing was dropped");

        state.note_selection_dropped();
        state.apply_result(result(&[(1, "DE", 10)], 1));
        assert!(state.announce_selection_cleared());

        state.apply_result(result(&[(1, "DE", 10)], 1));
        assert!(
            !state.announce_selection_cleared(),
            "said once, not on every result"
        );
    }

    /// Issue #226: a result with fewer rows leaves no selection on rows that
    /// are not there, and no anchor to extend from.
    #[test]
    fn a_smaller_result_clamps_the_selection() {
        let mut state = GridState::new(schema());
        state.apply_result(result(&[(1, "DE", 10)], 100));
        state.toggle_selection(3);
        state.toggle_selection(90);
        let patches = state.apply_result(result(&[(1, "DE", 10)], 10));
        assert_eq!(state.selection(), [3]);
        assert!(patches.contains(&Patch::Selection(vec![3])));
        // The anchor (90) is gone: `Shift` is a plain toggle.
        state.extend_selection(5);
        assert_eq!(state.selection(), [3, 5]);
        assert!(
            state
                .apply_result(result(&[(1, "DE", 10)], 10))
                .iter()
                .all(|patch| !matches!(patch, Patch::Selection(_))),
            "nothing to drop, nothing said"
        );
    }

    /// Issue #226: a rebuild hands the added rows and the history on, and they
    /// follow their column when columns move or go.
    #[test]
    fn edits_survive_a_rebuild_by_column_name() {
        let mut old = grid();
        old.set_add_row(true);
        old.added_mut().set_draft(0, Value::Int64(7));
        old.added_mut().set_draft(1, Value::Utf8("FR".into()));
        old.added_mut().set_draft(2, Value::Int64(9));
        let provisional = old.added_mut().fire().unwrap().provisional.clone();
        old.history_mut().record(crate::Step::Cell(crate::CellEdit {
            row: 0,
            col: 2,
            key: None,
            before: Value::Int64(1),
            after: Value::Int64(2),
        }));
        old.history_mut().record(crate::Step::Cell(crate::CellEdit {
            row: 0,
            col: 1,
            key: None,
            before: Value::Utf8("a".into()),
            after: Value::Utf8("b".into()),
        }));
        let edits = old.take_edits();
        assert!(old.added().rows().is_empty() && !old.history().can_undo());

        // `country` is hidden, `amount` now comes first.
        let mut fresh = GridState::new(Schema::new(vec![
            Field::new(FieldName::new("amount").unwrap(), DataType::Int64),
            Field::required(FieldName::new("id").unwrap(), DataType::Int64),
        ]));
        fresh.restore_edits(edits);
        let row = &fresh.added().rows()[0];
        assert_eq!(row.provisional, provisional);
        assert_eq!(row.values, [Value::Int64(9), Value::Int64(7)]);
        assert_eq!(fresh.added().draft().len(), 2);
        // The edit in `amount` moved with it; the one in `country` is gone.
        match fresh.history_mut().take_undo() {
            Some(crate::Step::Cell(edit)) => assert_eq!(edit.col, 0),
            other => panic!("expected the amount edit, got {other:?}"),
        }
        assert!(!fresh.history().can_undo());
    }
}
