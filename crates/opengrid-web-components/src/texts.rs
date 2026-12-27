//! The texts the components write themselves.
//!
//! Everything a user reads that does not come from the data lives here: the
//! status line, the labels of the filter row, the operator names. Two rules
//! shape the module.
//!
//! * **One language, English.** The rest of the public API is English
//!   (`window-size`, `datasource`, the part names, the events), so the built-in
//!   texts are too. Texts half in one language and half in another would be
//!   announced in whatever voice the document's `lang` selected (WCAG 3.1.2).
//! * **The page has the last word.** `set_texts(host, texts)` overrides any
//!   subset of them — the same seam as `set_provider`, so a page wires texts and
//!   data the same way. A `lang` given with them is written onto the component's
//!   content, so the announcement is spoken in the language of the text and not
//!   of the page.
//!
//! What is deliberately *not* here: the diagnoses of engine and provider
//! ("result has no total_count"). They are developer-facing and travel behind a
//! translated sentence, as the `{cause}` of [`GridTexts::error`].
//!
//! The struct and its substitution are portable — they are unit-tested on the
//! host; only the per-host registry and the JS conversion are `wasm32`-only.

/// The texts one component instance renders.
///
/// Every field is a template; `{count}`, `{column}` and `{cause}` are the only
/// placeholders, and each field documents which of them it may use. A field the
/// page does not override keeps the English default of [`Default`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridTexts {
    /// BCP 47 language tag written onto the elements that carry **these** texts
    /// — the filter row and the status line — or empty to leave the document's
    /// language in place.
    ///
    /// Deliberately not on a wrapper around the table: the cells and the column
    /// headers are the page's data, in the page's language, and declaring them
    /// English would be the very WCAG 3.1.2 failure this module avoids.
    pub lang: String,
    /// The pages' titles for columns, by field name (`set_columns`'
    /// `title`). Not a text key: they come with the presentation, and every
    /// sentence that names a column names it by its title (issue #66).
    pub titles: Vec<(String, String)>,
    /// While a query runs.
    pub loading: String,
    /// Exactly one matching row. May use `{count}`.
    pub matches_one: String,
    /// More than one matching row. May use `{count}`.
    pub matches_other: String,
    /// No matching row. The zero case has its own state, so no placeholder.
    pub empty: String,
    /// A failed query. Should use `{cause}` — the untranslated diagnosis.
    pub error: String,
    /// A failed query whose cause is empty.
    pub error_unknown: String,
    /// Accessible name of the filter row.
    pub filter_group: String,
    /// Accessible name of a column's operator control. May use `{column}`.
    pub operator_label: String,
    /// Accessible name of a column's value input. May use `{column}`.
    pub value_label: String,
    /// The button that empties the filter row.
    pub clear: String,
    /// Accessible name of the selection column's header.
    ///
    /// A word, not the glyph: "✓" read aloud is not a promise anybody can act
    /// on, and the cell it names selects **every matching row**, not the page.
    pub select_all: String,
    /// Said after the header cell selected or cleared everything. May use
    /// `{count}`.
    pub selected_all: String,
    /// A group row. May use `{column}`, `{value}` and `{rows}`.
    ///
    /// One sentence, not three cells: a group header is read as one thing, and
    /// "country: DE (52 rows)" is what a reader needs before deciding to open it.
    pub group_row: String,
    /// The size of a group, singular.
    pub rows_one: String,
    /// The size of a group. May use `{count}`.
    pub rows_other: String,
    /// Said when a group opens. May use `{group}` and `{rows}`.
    pub group_expanded: String,
    /// Said when a group closes. May use `{group}`.
    pub group_collapsed: String,
    /// A `group-by` the grid refuses. May use `{column}`.
    pub group_invalid: String,
    /// The grand total row. May use `{rows}`.
    pub total_row: String,
    /// What an aggregate cell is called, for a screen reader. May use
    /// `{aggregate}` and `{value}`.
    ///
    /// The cell *shows* "Σ 1,234.00" — the glyph drawn by the stylesheet with an
    /// empty alternative — and *says* "Sum: 1,234.00". A glyph read aloud is
    /// "sigma", which is not what anybody meant.
    pub aggregate_cell: String,
    /// The names of the five aggregates.
    pub aggregate_sum: String,
    pub aggregate_avg: String,
    pub aggregate_count: String,
    pub aggregate_min: String,
    pub aggregate_max: String,
    /// The range of a column in a group row, "from – to" (F7).
    pub aggregate_range: String,
    /// The column menu. May use `{column}`.
    pub column_menu: String,
    /// The cell menu (issue #524): its accessible name, which may use
    /// `{column}`, and the grid's own entries.
    pub cell_menu: String,
    pub cell_edit: String,
    pub cell_copy: String,
    /// Said after the cell menu copied one cell.
    pub cell_copied: String,
    pub cell_select_row: String,
    pub cell_deselect_row: String,
    pub cell_open_record: String,
    pub cell_column_menu: String,
    pub sort_ascending: String,
    pub sort_descending: String,
    /// A further sort key's place, said by its column header (issue #229). May
    /// use `{position}`, 1-based: the primary key is key 1 and carries
    /// `aria-sort` instead.
    pub sort_key: String,
    /// The entry that jumps to the column's filter field.
    pub filter_column: String,
    /// The group of aggregate choices in the menu.
    pub aggregate_group: String,
    pub aggregate_none: String,
    pub group_by_column: String,
    pub group_second_level: String,
    pub ungroup_column: String,
    pub hide_column: String,
    pub sort_clear: String,
    pub autosize_column: String,
    /// The band cell's menu entry that hides the whole band (issue #352).
    pub hide_band: String,
    /// Said when hiding a band would leave no column. May use `{band}`.
    pub band_keep: String,
    /// The menu's group of pin choices and its three entries (issue #316).
    pub pin_group: String,
    pub pin_none: String,
    pub pin_start: String,
    pub pin_end: String,
    /// The menu's fourth pin choice: pinned while the grid is narrow (#525).
    pub pin_narrow: String,
    /// The toolbar above the grid.
    pub toolbar_group: String,
    /// Said when `set_toolbar` was refused (issue #531): none of its items is
    /// drawn. May use `{problems}`.
    pub toolbar_refused: String,
    pub filter_row_toggle: String,
    pub density_group: String,
    pub density_compact: String,
    pub density_normal: String,
    pub density_comfortable: String,
    /// The group of active-filter chips.
    pub chips_group: String,
    /// A chip's remove button. May use `{filter}`.
    pub chip_remove: String,
    pub chips_clear: String,
    /// Said when one chip was removed. May use `{filter}`.
    pub filter_removed: String,
    /// Said when "Remove all" was used.
    pub filters_cleared: String,
    /// The grouping chip. May use `{columns}`.
    pub group_chip: String,
    /// The facet sidebar and its switch.
    pub facets_group: String,
    pub facets_toggle: String,
    pub facets_reset: String,
    /// The two bounds of a range or a period.
    pub facet_from: String,
    pub facet_to: String,
    /// What the counts cost. May use `{count}`.
    pub facet_queries: String,
    /// A facet chip with more than one value. May use `{column}` and `{values}`.
    pub facet_chip_values: String,
    /// The toolbar's button that opens the *Add filter* dialog (issue #34).
    pub add_filter: String,
    /// The dialog's title and name.
    pub add_filter_title: String,
    /// The dialog's field labels.
    pub filter_column_label: String,
    pub filter_condition_label: String,
    pub filter_value_label: String,
    /// The dialog's two buttons.
    pub cancel: String,
    pub apply: String,
    /// The toolbar's button that opens the grouping menu (issue #34).
    pub add_grouping: String,
    /// Its name while no further level can be added.
    pub grouping_full: String,
    /// The pivot's field toolbar (issue #112): its name, its three groups,
    /// their add buttons, and the names of an add button with nothing to add.
    pub pivot_toolbar: String,
    pub pivot_rows: String,
    pub pivot_columns: String,
    pub pivot_measures: String,
    pub add_row: String,
    pub add_column: String,
    pub add_measure: String,
    pub column_full: String,
    pub nothing_to_add: String,
    /// A field chip's buttons, `{field}` its title.
    pub field_remove: String,
    pub field_earlier: String,
    pub field_later: String,
    /// The pivot's filter group, its expression field and the field's hint
    /// (issue #114).
    pub pivot_filters: String,
    pub pivot_filter_label: String,
    pub pivot_filter_hint: String,
    /// The name of a value that opens the rows behind it (issue #330):
    /// `{value}` is the cell's visible text, so the name contains it.
    pub pivot_drill_down: String,
    /// A calculated measure (issue #329): the name of a measure chip's
    /// button, `{field}` its title and `{calc}` what it is shown as — the
    /// button's visible text, so the name contains it; the word for a measure
    /// shown as it is; and the four calculations, which a header and an
    /// export name a calculated measure by.
    pub pivot_show_as: String,
    pub calc_value: String,
    pub share_of_row: String,
    pub share_of_column: String,
    pub share_of_total: String,
    pub running_total: String,
    /// The tree mode of the grid (issue #135): how a context row (T5) is
    /// described, the orphans (T2), a level too large to load, and why a
    /// tree is not shown beside `page-size` or grouped.
    pub tree_context: String,
    /// What a muted row (`row-muted`, issue #534) is described by, in the
    /// words of the page: "inactive", "archived". Not live.
    pub row_muted: String,
    /// A node's cell that also shows its subtree's summary (T7, issue #165):
    /// `{shown}` is the cell's visible text — "120 · Σ 1,450" — so that the
    /// name contains it (WCAG 2.5.3); `{value}` is the node's own,
    /// `{aggregate}` the summary's name, `{total}` the summary. The default
    /// says "120 · Σ 1,450, Sum of the subtree". A text without `{shown}`
    /// stays as the page wrote it.
    pub subtree_cell: String,
    /// The same for a node without a value of its own: `{shown}`,
    /// `{aggregate}`, `{total}`.
    pub subtree_only: String,
    pub tree_orphans: String,
    pub tree_level_too_large: String,
    /// More groups or facet values than the source sends (issue #708):
    /// `{count}`, `{max}`.
    pub too_many_values: String,
    pub tree_refused: String,
    pub tree_group_ignored: String,
    /// A boolean column's filter choice (issue #60): no filter, `true`,
    /// `false`.
    pub filter_any: String,
    pub boolean_true: String,
    pub boolean_false: String,
    /// The footer's source (issue #33): where the provider runs the queries,
    /// by its `kind`.
    pub source_local: String,
    pub source_worker: String,
    pub source_remote: String,
    pub source_hybrid: String,
    /// The footer's query count for what is shown. May use `{count}`.
    pub queries_one: String,
    pub queries_other: String,
    /// The search field.
    pub search_label: String,
    pub search_placeholder: String,
    /// The word that joins two clauses, in the page's language.
    pub query_and: String,
    /// The hint shown when the input reads as a filter.
    pub search_hint: String,
    /// The list of suggestions: columns, operators, joining words.
    pub search_suggestions: String,
    /// The type shown beside a suggested column (F8, decided 2026-09-24): one
    /// word per kind of column, so a German page does not show "integer".
    pub type_text: String,
    pub type_bool: String,
    pub type_integer: String,
    pub type_number: String,
    pub type_date: String,
    pub type_time: String,
    /// The free-text chip. May use `{text}`.
    pub search_chip: String,
    /// Why an expression did not parse. May use `{column}`, `{operator}`, `{value}`.
    pub query_unknown_column: String,
    pub query_missing_value: String,
    pub query_wrong_operator: String,
    /// The word that joins two clauses with `or` (issue #324), and what a
    /// parenthesis can be wrong about. `query_missing_join` may use `{and}`,
    /// `{or}` and `{text}`.
    pub query_or: String,
    /// What each operator of the expression means, beside its sign in the
    /// suggestions that follow a column.
    pub query_operator_eq: String,
    pub query_operator_ne: String,
    pub query_operator_gt: String,
    pub query_operator_gte: String,
    pub query_operator_lt: String,
    pub query_operator_lte: String,
    pub query_operator_contains: String,
    pub query_operator_starts_with: String,
    pub query_date_hint: String,
    pub query_unclosed: String,
    pub query_unopened: String,
    pub query_missing_condition: String,
    pub query_missing_join: String,
    /// The builder of the nested filter (issue #324): the toolbar's button
    /// and the dialog's title, a group's choice with its two options, the
    /// names of a condition and of an inner group (`{number}`), the two add
    /// buttons, the chip's button (`{filter}`), and what is said when the
    /// filter was set (`{filter}`).
    pub filter_builder: String,
    pub filter_builder_join: String,
    pub filter_builder_all: String,
    pub filter_builder_any: String,
    pub filter_builder_condition: String,
    pub filter_builder_group: String,
    pub filter_builder_add_condition: String,
    pub filter_builder_add_group: String,
    pub filter_builder_edit: String,
    pub filter_applied: String,
    /// The page's presets, a segmented control in the toolbar (issue #532).
    pub presets_group: String,
    /// Said once with the result when the reader chose a preset. May use `{preset}`.
    pub preset_chosen: String,
    /// A preset's name with its count. May use `{label}` and `{count}`.
    pub preset_count: String,
    /// The empty state: no rows because of the filters …
    pub empty_filtered: String,
    /// … or because of the preset the page's filter is in. May use `{preset}`.
    pub empty_preset: String,
    /// … and no rows at all.
    pub empty_source: String,
    /// The button that clears every filter, facet and search.
    pub empty_reset: String,
    /// A filter input the column cannot hold. May use `{column}` and
    /// `{value}`.
    pub filter_invalid: String,
    /// A required cell was cleared. May use `{column}`.
    pub cell_required: String,
    /// What a number editor refuses, with the reason (issue #535): text that is
    /// not a number, not a whole number, with more decimal places than the column
    /// holds, or too large for it. Each may use `{value}`; the third `{scale}`.
    pub number_invalid: String,
    pub integer_invalid: String,
    pub number_decimals: String,
    pub number_too_large: String,
    /// The label of the empty row the reader types a new record into (issue #183).
    pub new_row: String,
    /// A row was added; the page has not saved it yet. May use `{count}`, the
    /// rows waiting.
    pub row_added: String,
    /// The name of the panel that shows what a paste would do (issue #184).
    pub paste_preview: String,
    /// The button that applies a previewed paste.
    pub paste_apply: String,
    /// The button that drops a previewed paste.
    pub paste_discard: String,
    /// A pasted value its column cannot hold, with the reason. May use `{value}` and `{type}`.
    pub paste_unreadable: String,
    /// The summary of a paste: one value cannot be read.
    pub paste_bad_one: String,
    /// The summary of a paste. May use `{count}`.
    pub paste_bad_other: String,
    /// Values that fall outside the grid. May use `{count}`.
    pub paste_cut_off: String,
    /// The summary of a paste whose first row was read as column titles and left out.
    pub paste_titles: String,
    /// The button that pastes that first row as data after all.
    pub paste_titles_as_data: String,
    /// Said when a paste was applied. May use `{count}`.
    pub paste_applied: String,
    /// Said when a paste was dropped.
    pub paste_discarded: String,
    /// A paste with values that cannot be read is not applied. May use `{problems}`.
    pub paste_blocked: String,
    /// The title of the panel that sets one value for the selected rows (issue #187). May use `{column}` and `{rows}`.
    pub bulk_caption: String,
    /// The button that sets the value for the selected rows.
    pub bulk_apply: String,
    /// The column menu entry that opens it.
    pub bulk_menu: String,
    /// Said when a read-only column is asked to be set. May use `{column}`.
    pub bulk_readonly: String,
    /// Said when an edit is refused because the grid has `edit-locked`, and when
    /// the toolbar's switch locks editing (issue #527).
    pub edit_locked: String,
    /// Said when the toolbar's switch unlocks editing (issue #527).
    pub edit_unlocked: String,
    /// The toolbar's switch for editing (issue #527).
    pub edit_toggle: String,
    /// The column menu's entries to lock and unlock a column (issue #527).
    pub lock_column: String,
    pub unlock_column: String,
    /// Said when the reader locks or unlocks a column (issue #527). May use
    /// `{column}`.
    pub column_locked: String,
    pub column_unlocked: String,
    /// The footer's hint on a focused cell of an `editable` column (issue #523):
    /// how its editor opens. Not live.
    pub edit_hint: String,
    /// The footer's hint while the grid has `edit-locked` (issue #523). Not live.
    pub edit_locked_hint: String,
    /// Said when the value was set. May use `{column}` and `{rows}`.
    pub bulk_done: String,
    /// What the live region says when a validator warns (issue #188). May use `{message}`.
    pub validation_warning: String,
    /// What the live region says when a validator finds an error. May use `{message}`.
    pub validation_error: String,
    /// What undo says for a cell edit (issue #186). May use `{column}` and `{row}`.
    pub undo_cell: String,
    /// What redo says for a cell edit. May use `{column}` and `{row}`.
    pub redo_cell: String,
    /// What undo says for an added row.
    pub undo_added: String,
    /// What redo says for an added row.
    pub redo_added: String,
    /// What undo says for a paste. May use `{count}`.
    pub undo_paste: String,
    /// What redo says for a paste. May use `{count}`.
    pub redo_paste: String,
    /// What undo says for a record saved as a form. May use `{row}` and `{count}`.
    pub undo_record: String,
    /// What redo says for it.
    pub redo_record: String,
    /// The record form's title. May use `{row}`.
    pub record_title: String,
    /// The record form's save button.
    pub record_save: String,
    /// Said after saving. May use `{row}` and `{count}`.
    pub record_done: String,
    /// Said when saving changed no field. May use `{row}`.
    pub record_nothing: String,
    /// What a marked block of cells is called. May use `{rows}` and `{cols}`.
    pub range_size: String,
    /// Where the focused cell is, in the footer (issue #525). May use `{row}`,
    /// `{rows}` and `{column}`.
    pub position_cell: String,
    /// Said after a block was copied. May use `{rows}` and `{cols}`.
    pub range_copied: String,
    /// Said when the block reaches rows that are not loaded.
    pub range_unloaded: String,
    /// Said when the source behind the grid changed (issue #328).
    pub source_changed: String,
    /// The button that reads the change in.
    pub source_refresh: String,
    /// A row's panel button when it is closed (issue #318).
    pub detail_show: String,
    /// The same button when it is open.
    pub detail_hide: String,
    /// The name of a panel, before the row's first cell.
    pub detail_panel: String,
    /// Said when a panel opened.
    pub detail_shown: String,
    /// Said when a panel closed.
    pub detail_hidden: String,
    /// Said when there is no step to undo.
    pub undo_nothing: String,
    /// Said when there is no step to redo.
    pub redo_nothing: String,
    /// The name of a list column's type, beside a suggested column (issue #185).
    pub type_list: String,
    /// How many choices a typed text leaves (issue #185): one.
    pub choices_one: String,
    /// How many choices a typed text leaves. May use `{count}`.
    pub choices_other: String,
    /// A text that is none of the choices is not taken (issue #185). May use `{value}`.
    pub choice_refused: String,
    /// Said when a choice is added to a list. May use `{value}`.
    pub list_item_added: String,
    /// Said when a choice is taken out of a list. May use `{value}`.
    pub list_item_removed: String,
    /// The name of a chip's remove button. May use `{value}`.
    pub list_item_remove: String,
    /// A column was resized. May use `{column}` and `{width}`.
    pub column_width: String,
    /// A column was moved. May use `{column}`, `{position}` and `{count}`.
    pub column_moved: String,
    /// A column is already at the first or last place. May use `{column}`.
    pub column_at_edge: String,
    /// A column is pinned at the start, at the end, or no longer (issue #316).
    /// Each may use `{column}`.
    pub column_pinned_start: String,
    pub column_pinned_end: String,
    pub column_unpinned: String,
    /// Said when the reader pins a column for narrow grids only (issue #525).
    /// May use `{column}`.
    pub column_pinned_narrow: String,
    /// The pinned columns take too much of the grid's width and scroll with
    /// the others.
    pub pins_released: String,
    /// A column was hidden. May use `{column}`, `{visible}` and `{count}`.
    pub column_hidden: String,
    /// A column was shown again. Same placeholders.
    pub column_shown: String,
    /// Accessible name of the column-visibility group.
    pub columns_group: String,
    /// The four paging buttons.
    pub page_first: String,
    pub page_previous: String,
    pub page_next: String,
    pub page_last: String,
    /// Where the reader is. May use `{page}` and `{pages}`, both 1-based.
    pub page_of: String,
    /// Appended to the status line when sorting or filtering dropped a
    /// selection.
    ///
    /// A selection that vanishes without a word is a trap: the next action
    /// would apply to nothing, or to something else.
    pub selection_cleared: String,
    /// A view's selection named records the source does not have (issue
    /// #322): `{count}` of them.
    pub selection_missing: String,
    /// The header of a pivot group whose dimension value is NULL.
    ///
    /// A header cell must not be empty: a sighted reader sees a blank and
    /// understands "no country", a screen reader announces nothing at all.
    pub no_value: String,
    /// The header of a pivot group whose dimension value is the **empty
    /// string** — a different group from NULL (rule S14), and it has to look
    /// and sound different too.
    pub empty_value: String,
    /// The row header of a pivot's grand total.
    pub total: String,
    /// The row header of a pivot's subtotal. May use `{value}` — the value of
    /// the dimension the subtotal closes.
    pub subtotal: String,
    /// The readable names of the filter operators, in the order of
    /// [`FILTER_OPERATORS`](crate::shared::FILTER_OPERATORS). The `value` of each
    /// option stays the wire token, so the query is unaffected.
    pub operators: Vec<String>,
}

/// Every key `set_texts` accepts.
///
/// Written down once so the API freeze can check it: a key added to the struct
/// without one here is a key nobody outside this repository can discover.
#[cfg(test)]
pub(crate) const KEYS: &[&str] = &[
    "lang",
    "loading",
    "matchesOne",
    "matchesOther",
    "empty",
    "error",
    "errorUnknown",
    "filterGroup",
    "operatorLabel",
    "valueLabel",
    "clear",
    "selectAll",
    "selectedAll",
    "groupRow",
    "rowsOne",
    "rowsOther",
    "groupExpanded",
    "groupCollapsed",
    "groupInvalid",
    "totalRow",
    "aggregateCell",
    "aggregateSum",
    "aggregateAvg",
    "aggregateCount",
    "aggregateMin",
    "aggregateMax",
    "aggregateRange",
    "columnMenu",
    "cellMenu",
    "cellEdit",
    "cellCopy",
    "cellCopied",
    "cellSelectRow",
    "cellDeselectRow",
    "cellOpenRecord",
    "cellColumnMenu",
    "sortAscending",
    "sortDescending",
    "sortKey",
    "filterColumn",
    "aggregateGroup",
    "aggregateNone",
    "groupByColumn",
    "groupSecondLevel",
    "ungroupColumn",
    "hideColumn",
    "sortClear",
    "autosizeColumn",
    "hideBand",
    "bandKeep",
    "pinGroup",
    "pinNone",
    "pinStart",
    "pinEnd",
    "pinNarrow",
    "toolbarGroup",
    "toolbarRefused",
    "filterRowToggle",
    "densityGroup",
    "densityCompact",
    "densityNormal",
    "densityComfortable",
    "chipsGroup",
    "chipRemove",
    "chipsClear",
    "filterRemoved",
    "filtersCleared",
    "groupChip",
    "facetsGroup",
    "facetsToggle",
    "facetsReset",
    "facetFrom",
    "facetTo",
    "facetQueries",
    "facetChipValues",
    "addFilter",
    "addFilterTitle",
    "filterColumnLabel",
    "filterConditionLabel",
    "filterValueLabel",
    "cancel",
    "apply",
    "addGrouping",
    "groupingFull",
    "pivotToolbar",
    "pivotRows",
    "pivotColumns",
    "pivotMeasures",
    "addRow",
    "addColumn",
    "addMeasure",
    "columnFull",
    "nothingToAdd",
    "fieldRemove",
    "fieldEarlier",
    "fieldLater",
    "pivotFilters",
    "pivotFilterLabel",
    "pivotFilterHint",
    "pivotDrillDown",
    "pivotShowAs",
    "calcValue",
    "shareOfRow",
    "shareOfColumn",
    "shareOfTotal",
    "runningTotal",
    "treeContext",
    "rowMuted",
    "subtreeCell",
    "subtreeOnly",
    "treeOrphans",
    "treeLevelTooLarge",
    "tooManyValues",
    "treeRefused",
    "treeGroupIgnored",
    "filterAny",
    "booleanTrue",
    "booleanFalse",
    "sourceLocal",
    "sourceWorker",
    "sourceRemote",
    "sourceHybrid",
    "queriesOne",
    "queriesOther",
    "searchLabel",
    "searchPlaceholder",
    "queryAnd",
    "searchHint",
    "searchSuggestions",
    "typeText",
    "typeBool",
    "typeInteger",
    "typeNumber",
    "typeDate",
    "typeTime",
    "searchChip",
    "queryUnknownColumn",
    "queryMissingValue",
    "queryWrongOperator",
    "queryOr",
    "queryOperatorEq",
    "queryOperatorNe",
    "queryOperatorGt",
    "queryOperatorGte",
    "queryOperatorLt",
    "queryOperatorLte",
    "queryOperatorContains",
    "queryOperatorStartsWith",
    "queryDateHint",
    "queryUnclosed",
    "queryUnopened",
    "queryMissingCondition",
    "queryMissingJoin",
    "filterBuilder",
    "filterBuilderJoin",
    "filterBuilderAll",
    "filterBuilderAny",
    "filterBuilderCondition",
    "filterBuilderGroup",
    "filterBuilderAddCondition",
    "filterBuilderAddGroup",
    "filterBuilderEdit",
    "filterApplied",
    "presetsGroup",
    "presetChosen",
    "presetCount",
    "emptyFiltered",
    "emptyPreset",
    "emptySource",
    "emptyReset",
    "filterInvalid",
    "cellRequired",
    "numberInvalid",
    "integerInvalid",
    "numberDecimals",
    "numberTooLarge",
    "newRow",
    "choicesOne",
    "choicesOther",
    "choiceRefused",
    "listItemAdded",
    "listItemRemoved",
    "listItemRemove",
    "typeList",
    "undoCell",
    "redoCell",
    "undoAdded",
    "redoAdded",
    "undoPaste",
    "redoPaste",
    "undoRecord",
    "redoRecord",
    "recordTitle",
    "recordSave",
    "recordDone",
    "recordNothing",
    "rangeSize",
    "positionCell",
    "rangeCopied",
    "rangeUnloaded",
    "sourceChanged",
    "sourceRefresh",
    "detailShow",
    "detailHide",
    "detailPanel",
    "detailShown",
    "detailHidden",
    "undoNothing",
    "redoNothing",
    "validationWarning",
    "validationError",
    "bulkCaption",
    "bulkApply",
    "bulkMenu",
    "bulkReadonly",
    "editLocked",
    "editUnlocked",
    "editToggle",
    "lockColumn",
    "unlockColumn",
    "columnLocked",
    "columnUnlocked",
    "editHint",
    "editLockedHint",
    "bulkDone",
    "pastePreview",
    "pasteApply",
    "pasteDiscard",
    "pasteUnreadable",
    "pasteBadOne",
    "pasteBadOther",
    "pasteCutOff",
    "pasteTitles",
    "pasteTitlesAsData",
    "pasteApplied",
    "pasteDiscarded",
    "pasteBlocked",
    "rowAdded",
    "columnWidth",
    "columnMoved",
    "columnAtEdge",
    "columnPinnedStart",
    "columnPinnedEnd",
    "columnUnpinned",
    "columnPinnedNarrow",
    "pinsReleased",
    "columnHidden",
    "columnShown",
    "columnsGroup",
    "pageFirst",
    "pagePrevious",
    "pageNext",
    "pageLast",
    "pageOf",
    "selectionCleared",
    "selectionMissing",
    "noValue",
    "emptyValue",
    "total",
    "subtotal",
    "operators",
];

/// The readable operator names, in the order of
/// [`FILTER_OPERATORS`](crate::shared::FILTER_OPERATORS).
///
/// `gte` is not a word. The wire token stays the option's `value`; only what the
/// user reads changes.
pub const DEFAULT_OPERATORS: &[&str] = &[
    // The exact forms are named for what they add; the ones that ignore case are
    // the default of a grid and read as plain words (issue #625).
    "contains (match case)",
    "starts with (match case)",
    "contains",
    "starts with",
    "is",
    "is not",
    "greater than",
    "greater or equal",
    "less than",
    "less or equal",
    // Deliberately not "is empty": an empty string **is** a value (rule S14),
    // and calling the absence of a value "empty" would merge the two.
    "has no value",
    "has a value",
    // A list has an empty state of its own, unlike a text (issue #185).
    "contains",
    "contains all",
    "is empty",
];

/// The labels are indexed by the wire tokens' position, so the two lists must
/// have the same length — otherwise an added operator would silently render its
/// raw token.
const _: () = assert!(DEFAULT_OPERATORS.len() == crate::shared::FILTER_OPERATORS.len());

impl Default for GridTexts {
    fn default() -> Self {
        Self {
            titles: Vec::new(),
            lang: "en".to_owned(),
            loading: "Loading …".to_owned(),
            matches_one: "{count} match".to_owned(),
            matches_other: "{count} matches".to_owned(),
            empty: "No matches".to_owned(),
            error: "The data could not be loaded: {cause}".to_owned(),
            error_unknown: "The data could not be loaded.".to_owned(),
            filter_group: "Filter".to_owned(),
            operator_label: "{column} operator".to_owned(),
            value_label: "{column} value".to_owned(),
            clear: "Clear".to_owned(),
            select_all: "Select all matching rows".to_owned(),
            selected_all: "{count} rows selected".to_owned(),
            group_row: "{column}: {value} ({rows})".to_owned(),
            rows_one: "1 row".to_owned(),
            rows_other: "{count} rows".to_owned(),
            group_expanded: "{group} expanded, {rows}".to_owned(),
            group_collapsed: "{group} collapsed".to_owned(),
            group_invalid: "Cannot group by {column}".to_owned(),
            total_row: "Total ({rows})".to_owned(),
            aggregate_cell: "{aggregate}: {value}".to_owned(),
            aggregate_sum: "Sum".to_owned(),
            aggregate_avg: "Average".to_owned(),
            aggregate_count: "Count".to_owned(),
            aggregate_min: "Minimum".to_owned(),
            aggregate_max: "Maximum".to_owned(),
            aggregate_range: "Range".to_owned(),
            column_menu: "{column} column menu".to_owned(),
            cell_menu: "{column} cell menu".to_owned(),
            cell_edit: "Edit".to_owned(),
            cell_copy: "Copy".to_owned(),
            cell_copied: "Copied".to_owned(),
            cell_select_row: "Select row".to_owned(),
            cell_deselect_row: "Deselect row".to_owned(),
            cell_open_record: "Open record".to_owned(),
            cell_column_menu: "Column menu".to_owned(),
            sort_ascending: "Sort ascending".to_owned(),
            sort_descending: "Sort descending".to_owned(),
            sort_key: "Sort key {position}".to_owned(),
            filter_column: "Filter …".to_owned(),
            aggregate_group: "Aggregate in groups".to_owned(),
            aggregate_none: "No aggregate".to_owned(),
            group_by_column: "Group by this column".to_owned(),
            group_second_level: "Group as second level".to_owned(),
            ungroup_column: "Remove this grouping".to_owned(),
            hide_column: "Hide column".to_owned(),
            sort_clear: "Clear sort".to_owned(),
            autosize_column: "Autosize column".to_owned(),
            hide_band: "Hide band".to_owned(),
            band_keep: "{band} is all that is shown and stays".to_owned(),
            pin_group: "Pin".to_owned(),
            pin_none: "Not pinned".to_owned(),
            pin_start: "At the start".to_owned(),
            pin_end: "At the end".to_owned(),
            pin_narrow: "Only on narrow screens".to_owned(),
            toolbar_group: "Grid tools".to_owned(),
            toolbar_refused: "Toolbar items not applied. {problems}".to_owned(),
            filter_row_toggle: "Filter row".to_owned(),
            density_group: "Density".to_owned(),
            density_compact: "Compact".to_owned(),
            density_normal: "Normal".to_owned(),
            density_comfortable: "Comfortable".to_owned(),
            chips_group: "Active filters".to_owned(),
            chip_remove: "Remove {filter}".to_owned(),
            chips_clear: "Remove all".to_owned(),
            filter_removed: "{filter} removed".to_owned(),
            filters_cleared: "All filters removed".to_owned(),
            group_chip: "Grouped by {columns}".to_owned(),
            facets_group: "Facets".to_owned(),
            facets_toggle: "Facets".to_owned(),
            facets_reset: "Reset facets".to_owned(),
            facet_from: "From".to_owned(),
            facet_to: "To".to_owned(),
            facet_queries: "Counted with {count} queries".to_owned(),
            facet_chip_values: "{column} is one of {values}".to_owned(),
            add_filter: "+ Filter".to_owned(),
            add_filter_title: "Add filter".to_owned(),
            filter_column_label: "Column".to_owned(),
            filter_condition_label: "Condition".to_owned(),
            filter_value_label: "Value".to_owned(),
            cancel: "Cancel".to_owned(),
            apply: "Apply".to_owned(),
            add_grouping: "+ Group".to_owned(),
            grouping_full: "Grouped by three columns already".to_owned(),
            pivot_toolbar: "Pivot fields".to_owned(),
            pivot_rows: "Rows".to_owned(),
            pivot_columns: "Columns".to_owned(),
            pivot_measures: "Measures".to_owned(),
            add_row: "+ Row".to_owned(),
            add_column: "+ Column".to_owned(),
            add_measure: "+ Measure".to_owned(),
            column_full: "Two column fields already".to_owned(),
            nothing_to_add: "Nothing left to add".to_owned(),
            field_remove: "Remove {field}".to_owned(),
            field_earlier: "Move {field} earlier".to_owned(),
            field_later: "Move {field} later".to_owned(),
            pivot_filters: "Filters".to_owned(),
            pivot_filter_label: "Add a filter".to_owned(),
            pivot_filter_hint: "field = value \u{00B7} Enter".to_owned(),
            pivot_drill_down: "{value}, show rows".to_owned(),
            pivot_show_as: "Show {field} as: {calc}".to_owned(),
            calc_value: "value".to_owned(),
            share_of_row: "share of row".to_owned(),
            share_of_column: "share of column".to_owned(),
            share_of_total: "share of total".to_owned(),
            running_total: "running total".to_owned(),
            tree_context: "context".to_owned(),
            row_muted: "inactive".to_owned(),
            subtree_cell: "{shown}, {aggregate} of the subtree".to_owned(),
            subtree_only: "{shown}, {aggregate} of the subtree".to_owned(),
            tree_orphans: "Without a parent, shown at the top: {count}".to_owned(),
            tree_level_too_large:
                "{count} rows at one level; a level holds at most {max} \u{2014} choose a filter"
                    .to_owned(),
            too_many_values:
                "{count} different values; the source sends at most {max} \u{2014} choose a filter"
                    .to_owned(),
            tree_refused: "no tree with page-size: a tree scrolls".to_owned(),
            tree_group_ignored: "group-by is not used in a tree".to_owned(),
            filter_any: "any".to_owned(),
            boolean_true: "yes".to_owned(),
            boolean_false: "no".to_owned(),
            source_local: "local \u{b7} wasm".to_owned(),
            source_worker: "worker \u{b7} wasm".to_owned(),
            source_remote: "server".to_owned(),
            source_hybrid: "hybrid".to_owned(),
            queries_one: "{count} query".to_owned(),
            queries_other: "{count} queries".to_owned(),
            search_label: "Search or filter".to_owned(),
            search_placeholder: "Search, or filter: country = DE and amount \u{2265} 10".to_owned(),
            query_and: "and".to_owned(),
            search_hint: "Query \u{00B7} Enter".to_owned(),
            search_suggestions: "Suggestions".to_owned(),
            type_text: "text".to_owned(),
            type_bool: "yes/no".to_owned(),
            type_integer: "integer".to_owned(),
            type_number: "number".to_owned(),
            type_date: "date".to_owned(),
            type_time: "time".to_owned(),
            search_chip: "Text contains \u{201C}{text}\u{201D}".to_owned(),
            query_unknown_column: "{column} is not a column of this grid".to_owned(),
            query_missing_value: "{column}: the value is missing".to_owned(),
            query_wrong_operator: "{column} does not take {operator}".to_owned(),
            query_or: "or".to_owned(),
            query_operator_eq: "equals".to_owned(),
            query_operator_ne: "does not equal".to_owned(),
            query_operator_gt: "greater than".to_owned(),
            query_operator_gte: "greater than or equal".to_owned(),
            query_operator_lt: "less than".to_owned(),
            query_operator_lte: "less than or equal".to_owned(),
            query_operator_contains: "contains".to_owned(),
            query_operator_starts_with: "starts with".to_owned(),
            query_date_hint: "Date as YYYY-MM-DD".to_owned(),
            query_unclosed: "A parenthesis is not closed".to_owned(),
            query_unopened: "A closing parenthesis has no opening one".to_owned(),
            query_missing_condition: "A condition is missing".to_owned(),
            query_missing_join: "\u{201C}{and}\u{201D} or \u{201C}{or}\u{201D} is missing before \u{201C}{text}\u{201D}".to_owned(),
            filter_builder: "Advanced filter".to_owned(),
            filter_builder_join: "Rows match".to_owned(),
            filter_builder_all: "all conditions".to_owned(),
            filter_builder_any: "any condition".to_owned(),
            filter_builder_condition: "Condition {number}".to_owned(),
            filter_builder_group: "Group {number}".to_owned(),
            filter_builder_add_condition: "+ Condition".to_owned(),
            filter_builder_add_group: "+ Group".to_owned(),
            filter_builder_edit: "Edit {filter}".to_owned(),
            filter_applied: "Filter set: {filter}".to_owned(),
            presets_group: "Views".to_owned(),
            preset_chosen: "{preset}".to_owned(),
            preset_count: "{label} ({count})".to_owned(),
            empty_filtered: "No row matches these filters.".to_owned(),
            empty_preset: "No row matches these filters in \u{201c}{preset}\u{201d}.".to_owned(),
            empty_source: "There are no rows.".to_owned(),
            empty_reset: "Reset filters".to_owned(),
            filter_invalid: "{column}: {value} is not a value for this column".to_owned(),
            cell_required: "{column} needs a value".to_owned(),
            number_invalid: "“{value}” is not a number".to_owned(),
            integer_invalid: "“{value}” is not a whole number".to_owned(),
            number_decimals: "“{value}” has more than {scale} decimal places".to_owned(),
            number_too_large: "“{value}” is too large for this column".to_owned(),
            new_row: "New row".to_owned(),
            choices_one: "1 choice".to_owned(),
            choices_other: "{count} choices".to_owned(),
            choice_refused: "“{value}” is not one of the choices".to_owned(),
            list_item_added: "{value} added".to_owned(),
            list_item_removed: "{value} removed".to_owned(),
            list_item_remove: "Remove {value}".to_owned(),
            type_list: "list".to_owned(),
            undo_cell: "Undone: {column} in row {row}".to_owned(),
            redo_cell: "Redone: {column} in row {row}".to_owned(),
            undo_added: "Undone: row added".to_owned(),
            redo_added: "Redone: row added".to_owned(),
            undo_paste: "Undone: paste, {count} values".to_owned(),
            redo_paste: "Redone: paste, {count} values".to_owned(),
            undo_record: "Undone: record {row}, {count} fields".to_owned(),
            redo_record: "Redone: record {row}, {count} fields".to_owned(),
            record_title: "Edit record {row}".to_owned(),
            record_save: "Save".to_owned(),
            record_done: "Record {row} saved, {count} fields changed".to_owned(),
            record_nothing: "Record {row}: no field changed".to_owned(),
            range_size: "{rows} by {cols} cells".to_owned(),
            position_cell: "Row {row} of {rows} · {column}".to_owned(),
            range_copied: "Copied {rows} by {cols} cells".to_owned(),
            range_unloaded: "Not copied: the range reaches rows that are not loaded".to_owned(),
            source_changed: "The data changed. Refresh to see it.".to_owned(),
            source_refresh: "Refresh".to_owned(),
            detail_show: "Show details".to_owned(),
            detail_hide: "Hide details".to_owned(),
            detail_panel: "Details".to_owned(),
            detail_shown: "Details shown".to_owned(),
            detail_hidden: "Details hidden".to_owned(),
            undo_nothing: "Nothing to undo".to_owned(),
            redo_nothing: "Nothing to redo".to_owned(),
            validation_warning: "Warning: {message}".to_owned(),
            validation_error: "Error: {message}".to_owned(),
            bulk_caption: "Set {column} for {rows} selected".to_owned(),
            bulk_apply: "Set".to_owned(),
            bulk_menu: "Set for selected rows".to_owned(),
            bulk_readonly: "{column} is read-only".to_owned(),
            edit_locked: "Editing is locked".to_owned(),
            edit_unlocked: "Editing is unlocked".to_owned(),
            edit_toggle: "Edit".to_owned(),
            lock_column: "Lock column".to_owned(),
            unlock_column: "Unlock column".to_owned(),
            column_locked: "{column} locked against editing".to_owned(),
            column_unlocked: "{column} unlocked for editing".to_owned(),
            edit_hint: "Enter to edit".to_owned(),
            edit_locked_hint: "Editing locked".to_owned(),
            bulk_done: "{column} set for {rows}".to_owned(),
            paste_preview: "Paste preview".to_owned(),
            paste_apply: "Paste".to_owned(),
            paste_discard: "Discard".to_owned(),
            paste_unreadable: "“{value}” cannot be read as {type}".to_owned(),
            paste_bad_one: "1 value not readable".to_owned(),
            paste_bad_other: "{count} values not readable".to_owned(),
            paste_cut_off: "{count} values beyond the end are not pasted".to_owned(),
            paste_titles: "first row read as titles, not pasted".to_owned(),
            paste_titles_as_data: "Paste first row as data".to_owned(),
            paste_applied: "{count} values pasted".to_owned(),
            paste_discarded: "Paste discarded".to_owned(),
            paste_blocked: "Not pasted: {problems}. Discard it and paste again.".to_owned(),
            row_added: "Row added, {count} not saved yet".to_owned(),
            column_width: "{column} is {width} pixels wide".to_owned(),
            column_moved: "{column} moved to position {position} of {count}".to_owned(),
            column_at_edge: "{column} is already at the end".to_owned(),
            column_pinned_start: "{column} pinned at the start".to_owned(),
            column_pinned_end: "{column} pinned at the end".to_owned(),
            column_unpinned: "{column} no longer pinned".to_owned(),
            column_pinned_narrow: "{column} pinned at the start on narrow screens".to_owned(),
            pins_released: "Too narrow for the pinned columns: they scroll with the others"
                .to_owned(),
            column_hidden: "{column} hidden, {visible} of {count} columns shown".to_owned(),
            column_shown: "{column} shown, {visible} of {count} columns shown".to_owned(),
            columns_group: "Columns".to_owned(),
            page_first: "First page".to_owned(),
            page_previous: "Previous page".to_owned(),
            page_next: "Next page".to_owned(),
            page_last: "Last page".to_owned(),
            page_of: "Page {page} of {pages}".to_owned(),
            selection_cleared: "Selection cleared".to_owned(),
            selection_missing: "{count} selected rows no longer exist".to_owned(),
            no_value: "(no value)".to_owned(),
            empty_value: "(empty)".to_owned(),
            total: "Total".to_owned(),
            subtotal: "Total {value}".to_owned(),
            operators: DEFAULT_OPERATORS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        }
    }
}

impl GridTexts {
    /// The result count line for `count` matching rows (`count >= 1`).
    pub fn matches(&self, count: u64) -> String {
        let template = if count == 1 {
            &self.matches_one
        } else {
            &self.matches_other
        };
        fill(template, "count", &count.to_string())
    }

    /// The sentence for a failed query. An empty cause takes
    /// [`error_unknown`](Self::error_unknown), so no template ever renders a
    /// dangling separator.
    pub fn error(&self, cause: &str) -> String {
        let cause = cause.trim();
        if cause.is_empty() {
            self.error_unknown.clone()
        } else {
            fill(&self.error, "cause", cause)
        }
    }

    /// How `column` is named where the grid names it: its title from
    /// `set_columns`, or the field name when the page gave none.
    pub fn column<'a>(&'a self, column: &'a str) -> &'a str {
        self.titles
            .iter()
            .find(|(name, _)| name == column)
            .map_or(column, |(_, title)| title.as_str())
    }

    /// The accessible name of `column`'s operator control.
    pub fn operator_label(&self, column: &str) -> String {
        fill(&self.operator_label, "column", self.column(column))
    }

    /// The accessible name of `column`'s value input.
    pub fn value_label(&self, column: &str) -> String {
        fill(&self.value_label, "column", self.column(column))
    }

    /// The sentence for a filter input the column cannot hold.
    pub fn filter_invalid(&self, column: &str, value: &str) -> String {
        fill(
            &fill(&self.filter_invalid, "column", self.column(column)),
            "value",
            value,
        )
    }

    /// A cell that may not be empty.
    pub fn cell_required(&self, column: &str) -> String {
        fill(&self.cell_required, "column", self.column(column))
    }

    /// The sentences of a number the editor refuses (issue #535).
    pub fn number_invalid(&self, value: &str) -> String {
        fill(&self.number_invalid, "value", value)
    }

    pub fn integer_invalid(&self, value: &str) -> String {
        fill(&self.integer_invalid, "value", value)
    }

    pub fn number_decimals(&self, value: &str, scale: u8) -> String {
        fill(
            &fill(&self.number_decimals, "value", value),
            "scale",
            &scale.to_string(),
        )
    }

    pub fn number_too_large(&self, value: &str) -> String {
        fill(&self.number_too_large, "value", value)
    }

    /// A pasted value its column cannot hold (issue #184).
    pub fn paste_unreadable(&self, value: &str, kind: &str) -> String {
        fill(&fill(&self.paste_unreadable, "value", value), "type", kind)
    }

    /// "1 value not readable" or "{count} values not readable".
    pub fn paste_bad(&self, count: usize) -> String {
        if count == 1 {
            self.paste_bad_one.clone()
        } else {
            fill(&self.paste_bad_other, "count", &count.to_string())
        }
    }

    /// Values that fall outside the grid.
    pub fn paste_cut_off(&self, count: usize) -> String {
        fill(&self.paste_cut_off, "count", &count.to_string())
    }

    /// A paste was applied.
    pub fn paste_applied(&self, count: usize) -> String {
        fill(&self.paste_applied, "count", &count.to_string())
    }

    /// A paste that cannot be applied, and why.
    pub fn paste_blocked(&self, problems: &str) -> String {
        fill(&self.paste_blocked, "problems", problems)
    }

    /// The title of the bulk panel.
    pub fn bulk_caption(&self, column: &str, rows: u64) -> String {
        fill(
            &fill(&self.bulk_caption, "column", self.column(column)),
            "rows",
            &self.rows(rows),
        )
    }

    /// A read-only column refuses the bulk panel.
    pub fn bulk_readonly(&self, column: &str) -> String {
        fill(&self.bulk_readonly, "column", self.column(column))
    }

    /// The bulk value was set.
    pub fn bulk_done(&self, column: &str, rows: u64) -> String {
        fill(
            &fill(&self.bulk_done, "column", self.column(column)),
            "rows",
            &self.rows(rows),
        )
    }

    /// A validator's sentence as the live region says it.
    pub fn validation_said(&self, error: bool, message: &str) -> String {
        let template = if error {
            &self.validation_error
        } else {
            &self.validation_warning
        };
        fill(template, "message", message)
    }

    /// What undo or redo says for a cell edit: `row` is the 1-based position.
    pub fn history_cell(&self, undoing: bool, column: &str, row: u64) -> String {
        let template = if undoing {
            &self.undo_cell
        } else {
            &self.redo_cell
        };
        fill(
            &fill(template, "column", self.column(column)),
            "row",
            &row.to_string(),
        )
    }

    /// What undo or redo says for an added row.
    pub fn history_added(&self, undoing: bool) -> String {
        if undoing {
            self.undo_added.clone()
        } else {
            self.redo_added.clone()
        }
    }

    /// What undo or redo says for a paste of `count` cells.
    pub fn history_paste(&self, undoing: bool, count: usize) -> String {
        let template = if undoing {
            &self.undo_paste
        } else {
            &self.redo_paste
        };
        fill(template, "count", &count.to_string())
    }

    /// What undo or redo says for a record saved as a form; `row` is 1-based.
    pub fn history_record(&self, undoing: bool, row: u64, count: usize) -> String {
        let template = if undoing {
            &self.undo_record
        } else {
            &self.redo_record
        };
        fill(
            &fill(template, "row", &row.to_string()),
            "count",
            &count.to_string(),
        )
    }

    /// The record form's title.
    pub fn record_title(&self, row: u64) -> String {
        fill(&self.record_title, "row", &row.to_string())
    }

    /// Said after a record was saved with `count` changed fields.
    pub fn record_done(&self, row: u64, count: usize) -> String {
        fill(
            &fill(&self.record_done, "row", &row.to_string()),
            "count",
            &count.to_string(),
        )
    }

    /// Said when saving changed no field.
    pub fn record_nothing(&self, row: u64) -> String {
        fill(&self.record_nothing, "row", &row.to_string())
    }

    /// A marked block: "3 by 4 cells".
    pub fn range_size(&self, rows: u64, cols: u64) -> String {
        fill(
            &fill(&self.range_size, "rows", &rows.to_string()),
            "cols",
            &cols.to_string(),
        )
    }

    /// Where the focused cell is: "Row 1,234 of 5,000 · Customer". The numbers
    /// come written as the page reads them.
    pub fn position_cell(&self, row: &str, rows: &str, column: &str) -> String {
        fill(
            &fill(&fill(&self.position_cell, "row", row), "rows", rows),
            "column",
            self.column(column),
        )
    }

    /// Said after a block was copied.
    pub fn range_copied(&self, rows: u64, cols: u64) -> String {
        fill(
            &fill(&self.range_copied, "rows", &rows.to_string()),
            "cols",
            &cols.to_string(),
        )
    }

    /// "1 choice" or "{count} choices".
    pub fn choices_count(&self, count: usize) -> String {
        if count == 1 {
            self.choices_one.clone()
        } else {
            fill(&self.choices_other, "count", &count.to_string())
        }
    }

    /// A text that is none of the choices.
    pub fn choice_refused(&self, value: &str) -> String {
        fill(&self.choice_refused, "value", value)
    }

    /// A choice was added to a list.
    pub fn list_item_added(&self, value: &str) -> String {
        fill(&self.list_item_added, "value", value)
    }

    /// A choice was taken out of a list.
    pub fn list_item_removed(&self, value: &str) -> String {
        fill(&self.list_item_removed, "value", value)
    }

    /// The name of a chip's remove button.
    pub fn list_item_remove(&self, value: &str) -> String {
        fill(&self.list_item_remove, "value", value)
    }

    /// A row was added and `waiting` rows are not saved yet.
    pub fn row_added(&self, waiting: usize) -> String {
        fill(&self.row_added, "count", &waiting.to_string())
    }

    /// What a column operation did, for the status line.
    ///
    /// A width, a move or a hidden column is a change only the sighted see, so
    /// each one gets a sentence.
    /// "1 row" or "{count} rows".
    pub fn rows(&self, count: u64) -> String {
        if count == 1 {
            self.rows_one.clone()
        } else {
            fill(&self.rows_other, "count", &count.to_string())
        }
    }

    /// The text of a group row.
    pub fn group_row(&self, column: &str, value: &str, count: u64) -> String {
        fill(
            &fill(
                &fill(&self.group_row, "column", self.column(column)),
                "value",
                value,
            ),
            "rows",
            &self.rows(count),
        )
    }

    /// What is said when a group opens or closes.
    pub fn group_toggled(&self, group: &str, count: u64, open: bool) -> String {
        if open {
            fill(
                &fill(&self.group_expanded, "group", group),
                "rows",
                &self.rows(count),
            )
        } else {
            fill(&self.group_collapsed, "group", group)
        }
    }

    /// A chip's remove button.
    pub fn chip_remove(&self, filter: &str) -> String {
        fill(&self.chip_remove, "filter", filter)
    }

    /// A pivot field chip's buttons (issue #112).
    pub fn field_remove(&self, field: &str) -> String {
        fill(&self.field_remove, "field", field)
    }

    pub fn field_earlier(&self, field: &str) -> String {
        fill(&self.field_earlier, "field", field)
    }

    pub fn field_later(&self, field: &str) -> String {
        fill(&self.field_later, "field", field)
    }

    /// The orphans of a tree (T2), said once.
    pub fn tree_orphans(&self, count: u64) -> String {
        fill(&self.tree_orphans, "count", &count.to_string())
    }

    /// A level of a tree larger than one load (issue #135).
    pub fn tree_level_too_large(&self, count: u64, max: u64) -> String {
        fill(
            &fill(&self.tree_level_too_large, "count", &count.to_string()),
            "max",
            &max.to_string(),
        )
    }

    /// More groups or facet values than the source sends (issue #708).
    pub fn too_many_values(&self, count: u64, max: u64) -> String {
        fill(
            &fill(&self.too_many_values, "count", &count.to_string()),
            "max",
            &max.to_string(),
        )
    }

    /// What is said when a chip was removed.
    pub fn filter_removed(&self, filter: &str) -> String {
        fill(&self.filter_removed, "filter", filter)
    }

    /// What an operator of the expression means, by its sign.
    #[cfg(feature = "grid")]
    pub fn query_operator(&self, symbol: &str) -> &str {
        match symbol {
            "\u{2260}" => &self.query_operator_ne,
            ">" => &self.query_operator_gt,
            "\u{2265}" => &self.query_operator_gte,
            "<" => &self.query_operator_lt,
            "\u{2264}" => &self.query_operator_lte,
            "~" => &self.query_operator_contains,
            "^" => &self.query_operator_starts_with,
            _ => &self.query_operator_eq,
        }
    }

    /// Why an expression in the search field did not parse.
    #[cfg(feature = "grid")]
    pub fn query_problem(&self, problem: &crate::search::Problem) -> String {
        use crate::search::Problem;
        match problem {
            Problem::UnknownColumn(column) => {
                fill(&self.query_unknown_column, "column", self.column(column))
            }
            Problem::MissingValue(column) => {
                fill(&self.query_missing_value, "column", self.column(column))
            }
            Problem::WrongOperator { column, operator } => fill(
                &fill(&self.query_wrong_operator, "column", self.column(column)),
                "operator",
                operator,
            ),
            Problem::WrongValue { column, value } => self.filter_invalid(column, value),
            Problem::Unclosed => self.query_unclosed.clone(),
            Problem::Unopened => self.query_unopened.clone(),
            Problem::MissingCondition => self.query_missing_condition.clone(),
            Problem::MissingJoin(text) => fill(
                &fill(
                    &fill(&self.query_missing_join, "and", &self.query_and),
                    "or",
                    &self.query_or,
                ),
                "text",
                text,
            ),
        }
    }

    /// The name of the builder's `number`-th condition (issue #324).
    pub fn filter_builder_condition(&self, number: usize) -> String {
        fill(
            &self.filter_builder_condition,
            "number",
            &number.to_string(),
        )
    }

    /// The name of the builder's `number`-th inner group.
    pub fn filter_builder_group(&self, number: usize) -> String {
        fill(&self.filter_builder_group, "number", &number.to_string())
    }

    /// The name of the nested filter's chip button.
    pub fn filter_builder_edit(&self, filter: &str) -> String {
        fill(&self.filter_builder_edit, "filter", filter)
    }

    /// What is said when the nested filter was set.
    pub fn filter_applied(&self, filter: &str) -> String {
        fill(&self.filter_applied, "filter", filter)
    }

    /// The free-text chip.
    pub fn search_chip(&self, text: &str) -> String {
        fill(&self.search_chip, "text", text)
    }

    /// What is said when the reader chose a preset (issue #532).
    pub fn preset_chosen(&self, preset: &str) -> String {
        fill(&self.preset_chosen, "preset", preset)
    }

    /// A preset's name with the rows it holds (issue #532).
    pub fn preset_count(&self, label: &str, count: u64) -> String {
        // The page's label last: what it contains is not a placeholder.
        fill(
            &fill(&self.preset_count, "count", &count.to_string()),
            "label",
            label,
        )
    }

    /// The empty state under a preset (issue #532).
    pub fn empty_preset(&self, preset: &str) -> String {
        fill(&self.empty_preset, "preset", preset)
    }

    /// What the facet counts cost.
    pub fn facet_queries(&self, count: usize) -> String {
        fill(&self.facet_queries, "count", &count.to_string())
    }

    /// The footer's source line (issue #33): the provider's `kind` in words, if
    /// it has a known one, and the queries asked for what is shown.
    pub fn source(&self, kind: Option<&str>, queries: usize) -> String {
        let count = if queries == 1 {
            &self.queries_one
        } else {
            &self.queries_other
        };
        let count = fill(count, "count", &queries.to_string());
        let place = match kind {
            Some("local") => &self.source_local,
            Some("worker") => &self.source_worker,
            Some("remote") => &self.source_remote,
            Some("hybrid") => &self.source_hybrid,
            _ => return count,
        };
        format!("{place} \u{b7} {count}")
    }

    /// A chip for a facet with several values.
    pub fn facet_chip_values(&self, column: &str, values: &str) -> String {
        fill(
            &fill(&self.facet_chip_values, "column", self.column(column)),
            "values",
            values,
        )
    }

    /// The grouping chip.
    pub fn group_chip(&self, columns: &str) -> String {
        fill(&self.group_chip, "columns", columns)
    }

    /// The name of one density.
    pub fn density(&self, name: &str) -> &str {
        match name {
            "compact" => &self.density_compact,
            "comfortable" => &self.density_comfortable,
            _ => &self.density_normal,
        }
    }

    /// The column menu's accessible name.
    pub fn column_menu(&self, column: &str) -> String {
        fill(&self.column_menu, "column", self.column(column))
    }

    /// The sentence for a refused `set_toolbar` (issue #531).
    #[cfg(feature = "grid")]
    pub fn toolbar_refused(&self, problems: &str) -> String {
        fill(&self.toolbar_refused, "problems", problems)
    }

    /// The cell menu's accessible name (issue #524).
    pub fn cell_menu(&self, column: &str) -> String {
        fill(&self.cell_menu, "column", self.column(column))
    }

    /// The name of one aggregate, as a menu entry and a cell say it.
    #[cfg(feature = "grid")]
    pub fn aggregate_name(&self, summary: crate::presentation::Summary) -> &str {
        use crate::presentation::Summary;
        use opengrid_query::AggregateFn;
        match summary {
            Summary::Fn(AggregateFn::Sum) => &self.aggregate_sum,
            Summary::Fn(AggregateFn::Avg) => &self.aggregate_avg,
            Summary::Fn(AggregateFn::Count) => &self.aggregate_count,
            Summary::Fn(AggregateFn::Min) => &self.aggregate_min,
            Summary::Fn(AggregateFn::Max) => &self.aggregate_max,
            Summary::Range => &self.aggregate_range,
        }
    }

    /// The grand total row's label.
    pub fn total_row(&self, count: u64) -> String {
        fill(&self.total_row, "rows", &self.rows(count))
    }

    /// What an aggregate cell says.
    #[cfg(feature = "grid")]
    pub fn aggregate_cell(&self, summary: crate::presentation::Summary, value: &str) -> String {
        let name = self.aggregate_name(summary);
        fill(
            &fill(&self.aggregate_cell, "aggregate", name),
            "value",
            value,
        )
    }

    /// A tree node's cell with its subtree's summary (T7): what it says.
    /// `shown` is the text the cell shows, or what stands for it.
    #[cfg(feature = "grid")]
    pub fn subtree_cell(
        &self,
        shown: &str,
        value: &str,
        summary: crate::presentation::Summary,
        total: &str,
    ) -> String {
        fill(
            &fill(
                &fill(
                    &fill(&self.subtree_cell, "value", value),
                    "aggregate",
                    self.aggregate_name(summary),
                ),
                "total",
                total,
            ),
            "shown",
            shown,
        )
    }

    /// A tree node's cell without a value of its own: only its subtree's summary.
    #[cfg(feature = "grid")]
    pub fn subtree_only(
        &self,
        shown: &str,
        summary: crate::presentation::Summary,
        total: &str,
    ) -> String {
        fill(
            &fill(
                &fill(
                    &self.subtree_only,
                    "aggregate",
                    self.aggregate_name(summary),
                ),
                "total",
                total,
            ),
            "shown",
            shown,
        )
    }

    /// A `group-by` the grid refuses.
    pub fn group_invalid(&self, column: &str) -> String {
        fill(&self.group_invalid, "column", self.column(column))
    }

    /// What the selection column's header says after it acted.
    pub fn selected_all(&self, count: u64) -> String {
        fill(&self.selected_all, "count", &count.to_string())
    }

    /// What a restored view says of the keys that name no record.
    pub fn selection_missing(&self, count: u64) -> String {
        fill(&self.selection_missing, "count", &count.to_string())
    }

    pub fn column_width(&self, column: &str, width: u32) -> String {
        fill(
            &fill(&self.column_width, "column", self.column(column)),
            "width",
            &width.to_string(),
        )
    }

    /// A column that reached its new place.
    pub fn column_moved(&self, column: &str, position: u64, count: u64) -> String {
        self.band_moved(self.column(column), position, count)
    }

    /// A band that reached its new place (issue #319): the sentence of a
    /// column, with the band's own name and the place of its first column.
    pub fn band_moved(&self, band: &str, position: u64, count: u64) -> String {
        fill(
            &fill(
                &fill(&self.column_moved, "column", band),
                "position",
                &position.to_string(),
            ),
            "count",
            &count.to_string(),
        )
    }

    /// What a header says of its place among several sort keys.
    pub fn sort_key(&self, position: u64) -> String {
        fill(&self.sort_key, "position", &position.to_string())
    }

    /// A column that cannot move any further.
    pub fn column_at_edge(&self, column: &str) -> String {
        self.band_at_edge(self.column(column))
    }

    /// A band that cannot move any further (issue #319).
    pub fn band_at_edge(&self, band: &str) -> String {
        fill(&self.column_at_edge, "column", band)
    }

    /// Where a column is pinned now (issue #316).
    pub fn column_pinned(&self, column: &str, pin: Option<opengrid_grid::layout::Pin>) -> String {
        self.band_pinned(self.column(column), pin)
    }

    /// A column the reader locked or unlocked (issue #527).
    pub fn column_locked(&self, column: &str) -> String {
        fill(&self.column_locked, "column", self.column(column))
    }

    pub fn column_unlocked(&self, column: &str) -> String {
        fill(&self.column_unlocked, "column", self.column(column))
    }

    /// A column or band pinned for narrow grids only (issue #525).
    pub fn column_pinned_narrow(&self, column: &str) -> String {
        fill(&self.column_pinned_narrow, "column", self.column(column))
    }

    /// Where a band is pinned now (issue #319): the sentence of a column, with
    /// the band's own name.
    pub fn band_pinned(&self, band: &str, pin: Option<opengrid_grid::layout::Pin>) -> String {
        use opengrid_grid::layout::Pin;
        let template = match pin {
            Some(Pin::Start) => &self.column_pinned_start,
            Some(Pin::End) => &self.column_pinned_end,
            None => &self.column_unpinned,
        };
        fill(template, "column", band)
    }

    /// A column that was hidden or shown again.
    /// Said when hiding a band would leave no column.
    pub fn band_keep(&self, band: &str) -> String {
        fill(&self.band_keep, "band", band)
    }

    pub fn column_visibility(
        &self,
        column: &str,
        hidden: bool,
        visible: u64,
        count: u64,
    ) -> String {
        let template = if hidden {
            &self.column_hidden
        } else {
            &self.column_shown
        };
        fill(
            &fill(
                &fill(template, "column", self.column(column)),
                "visible",
                &visible.to_string(),
            ),
            "count",
            &count.to_string(),
        )
    }

    /// Where the reader is, both numbers 1-based.
    pub fn page_of(&self, page: u64, pages: u64) -> String {
        fill(
            &fill(&self.page_of, "page", &page.to_string()),
            "pages",
            &pages.to_string(),
        )
    }

    /// A dimension value as a **header** reads it.
    ///
    /// NULL and the empty string are two different groups (S10, S14) and two
    /// different words; neither may render as an empty header cell.
    pub fn dimension(&self, value: Option<&str>) -> String {
        match value {
            None => self.no_value.clone(),
            Some("") => self.empty_value.clone(),
            Some(text) => text.to_owned(),
        }
    }

    /// The row header of the subtotal that closes `value`.
    ///
    /// A subtotal has to be **readable** as one, not only shaded: colour alone
    /// is not information (WCAG 1.4.1), and a screen reader announces this text
    /// where a sighted reader sees the shading.
    pub fn subtotal(&self, value: &str) -> String {
        fill(&self.subtotal, "value", value)
    }

    /// The name of a pivot value's drill-down button (issue #330).
    pub fn pivot_drill_down(&self, value: &str) -> String {
        fill(&self.pivot_drill_down, "value", value)
    }

    /// What a measure is shown as (issue #329): the calculation's word, or
    /// the word for the aggregate itself.
    #[cfg(feature = "pivot")]
    pub fn calc(&self, calc: Option<opengrid_pivot::Calc>) -> &str {
        use opengrid_pivot::Calc;
        match calc {
            None => &self.calc_value,
            Some(Calc::ShareOfRow) => &self.share_of_row,
            Some(Calc::ShareOfColumn) => &self.share_of_column,
            Some(Calc::ShareOfTotal) => &self.share_of_total,
            Some(Calc::RunningTotal) => &self.running_total,
        }
    }

    /// The name of a measure chip's "show as" button.
    #[cfg(feature = "pivot")]
    pub fn pivot_show_as(&self, field: &str, calc: Option<opengrid_pivot::Calc>) -> String {
        fill(
            &fill(&self.pivot_show_as, "field", field),
            "calc",
            self.calc(calc),
        )
    }

    /// The readable name of the operator at `index`, falling back to the wire
    /// token when there is none.
    ///
    /// The list is indexed like
    /// [`FILTER_OPERATORS`](crate::shared::FILTER_OPERATORS) — a compile-time
    /// assertion keeps the two the same length — and an empty entry means "no
    /// label", so a page can translate one operator without restating the rest.
    pub fn operator(&self, index: usize, token: &str) -> String {
        match self.operators.get(index) {
            Some(name) if !name.is_empty() => name.clone(),
            _ => token.to_owned(),
        }
    }
}

/// The name of a button that cannot act: its visible text first (WCAG 2.5.3,
/// Label in Name), then the reason it cannot.
pub(crate) fn reasoned(visible: &str, reason: &str) -> String {
    format!("{visible}. {reason}")
}

/// Replaces every `{name}` in `template`.
fn fill(template: &str, name: &str, value: &str) -> String {
    template.replace(&format!("{{{name}}}"), value)
}

#[cfg(target_arch = "wasm32")]
pub use host::texts;
#[cfg(target_arch = "wasm32")]
pub(crate) use host::{from_js, store};

/// Per-host storage of the texts, keyed by the host id and released when the
/// host is collected (`crate::dom::host`).
#[cfg(target_arch = "wasm32")]
mod host {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    use crate::dom::host::{existing_id, id as host_id, on_release};
    use wasm_bindgen::JsValue;
    use web_sys::HtmlElement;

    use super::GridTexts;

    thread_local! {
        static TEXTS: RefCell<HashMap<u32, Rc<GridTexts>>> = RefCell::new(HashMap::new());
    }

    fn release(id: u32) {
        TEXTS.with(|map| map.borrow_mut().remove(&id));
    }

    /// Attaches `texts` to `host`, replacing any previous ones.
    pub(crate) fn store(host: &HtmlElement, texts: Rc<GridTexts>) {
        on_release(release);
        let id = host_id(host);
        TEXTS.with(|map| map.borrow_mut().insert(id, texts));
    }

    /// The texts of `host` — the page's, or the English defaults.
    ///
    /// The default is built once per thread: this is read on every rendered
    /// frame, and a grid that never sets texts is the common case.
    pub fn texts(host: &HtmlElement) -> Rc<GridTexts> {
        thread_local! {
            static DEFAULT: Rc<GridTexts> = Rc::new(GridTexts::default());
        }
        let stored =
            existing_id(host).and_then(|id| TEXTS.with(|map| map.borrow().get(&id).cloned()));
        stored.unwrap_or_else(|| DEFAULT.with(Rc::clone))
    }

    /// Reads a JS object over `base`, keeping the text `base` has for every key
    /// the object does not carry.
    ///
    /// A partial object is the normal case: a page that only wants a German
    /// "Clear" should not have to restate the other ten texts, and a second
    /// call adds to the first. Keys are camelCase, as JavaScript writes them.
    pub(crate) fn from_js(base: GridTexts, value: &JsValue) -> GridTexts {
        let mut texts = base;
        let string = |key: &str| -> Option<String> {
            js_sys::Reflect::get(value, &JsValue::from_str(key))
                .ok()
                .and_then(|value| value.as_string())
        };
        let overwrite = |field: &mut String, value: Option<String>| {
            if let Some(value) = value {
                *field = value;
            }
        };
        overwrite(&mut texts.lang, string("lang"));
        overwrite(&mut texts.loading, string("loading"));
        overwrite(&mut texts.matches_one, string("matchesOne"));
        overwrite(&mut texts.matches_other, string("matchesOther"));
        overwrite(&mut texts.empty, string("empty"));
        overwrite(&mut texts.error, string("error"));
        overwrite(&mut texts.error_unknown, string("errorUnknown"));
        overwrite(&mut texts.filter_group, string("filterGroup"));
        overwrite(&mut texts.operator_label, string("operatorLabel"));
        overwrite(&mut texts.value_label, string("valueLabel"));
        overwrite(&mut texts.clear, string("clear"));
        overwrite(&mut texts.select_all, string("selectAll"));
        overwrite(&mut texts.selected_all, string("selectedAll"));
        overwrite(&mut texts.group_row, string("groupRow"));
        overwrite(&mut texts.rows_one, string("rowsOne"));
        overwrite(&mut texts.rows_other, string("rowsOther"));
        overwrite(&mut texts.group_expanded, string("groupExpanded"));
        overwrite(&mut texts.group_collapsed, string("groupCollapsed"));
        overwrite(&mut texts.group_invalid, string("groupInvalid"));
        overwrite(&mut texts.total_row, string("totalRow"));
        overwrite(&mut texts.aggregate_cell, string("aggregateCell"));
        overwrite(&mut texts.aggregate_sum, string("aggregateSum"));
        overwrite(&mut texts.aggregate_avg, string("aggregateAvg"));
        overwrite(&mut texts.aggregate_count, string("aggregateCount"));
        overwrite(&mut texts.aggregate_min, string("aggregateMin"));
        overwrite(&mut texts.aggregate_max, string("aggregateMax"));
        overwrite(&mut texts.aggregate_range, string("aggregateRange"));
        overwrite(&mut texts.column_menu, string("columnMenu"));
        overwrite(&mut texts.cell_menu, string("cellMenu"));
        overwrite(&mut texts.cell_edit, string("cellEdit"));
        overwrite(&mut texts.cell_copy, string("cellCopy"));
        overwrite(&mut texts.cell_copied, string("cellCopied"));
        overwrite(&mut texts.cell_select_row, string("cellSelectRow"));
        overwrite(&mut texts.cell_deselect_row, string("cellDeselectRow"));
        overwrite(&mut texts.cell_open_record, string("cellOpenRecord"));
        overwrite(&mut texts.cell_column_menu, string("cellColumnMenu"));
        overwrite(&mut texts.sort_ascending, string("sortAscending"));
        overwrite(&mut texts.sort_descending, string("sortDescending"));
        overwrite(&mut texts.sort_key, string("sortKey"));
        overwrite(&mut texts.filter_column, string("filterColumn"));
        overwrite(&mut texts.aggregate_group, string("aggregateGroup"));
        overwrite(&mut texts.aggregate_none, string("aggregateNone"));
        overwrite(&mut texts.group_by_column, string("groupByColumn"));
        overwrite(&mut texts.group_second_level, string("groupSecondLevel"));
        overwrite(&mut texts.ungroup_column, string("ungroupColumn"));
        overwrite(&mut texts.hide_column, string("hideColumn"));
        overwrite(&mut texts.sort_clear, string("sortClear"));
        overwrite(&mut texts.autosize_column, string("autosizeColumn"));
        overwrite(&mut texts.hide_band, string("hideBand"));
        overwrite(&mut texts.band_keep, string("bandKeep"));
        overwrite(&mut texts.pin_group, string("pinGroup"));
        overwrite(&mut texts.pin_none, string("pinNone"));
        overwrite(&mut texts.pin_start, string("pinStart"));
        overwrite(&mut texts.pin_end, string("pinEnd"));
        overwrite(&mut texts.pin_narrow, string("pinNarrow"));
        overwrite(&mut texts.toolbar_group, string("toolbarGroup"));
        overwrite(&mut texts.toolbar_refused, string("toolbarRefused"));
        overwrite(&mut texts.filter_row_toggle, string("filterRowToggle"));
        overwrite(&mut texts.density_group, string("densityGroup"));
        overwrite(&mut texts.density_compact, string("densityCompact"));
        overwrite(&mut texts.density_normal, string("densityNormal"));
        overwrite(&mut texts.density_comfortable, string("densityComfortable"));
        overwrite(&mut texts.chips_group, string("chipsGroup"));
        overwrite(&mut texts.chip_remove, string("chipRemove"));
        overwrite(&mut texts.chips_clear, string("chipsClear"));
        overwrite(&mut texts.filter_removed, string("filterRemoved"));
        overwrite(&mut texts.filters_cleared, string("filtersCleared"));
        overwrite(&mut texts.group_chip, string("groupChip"));
        overwrite(&mut texts.facets_group, string("facetsGroup"));
        overwrite(&mut texts.facets_toggle, string("facetsToggle"));
        overwrite(&mut texts.facets_reset, string("facetsReset"));
        overwrite(&mut texts.facet_from, string("facetFrom"));
        overwrite(&mut texts.facet_to, string("facetTo"));
        overwrite(&mut texts.facet_queries, string("facetQueries"));
        overwrite(&mut texts.facet_chip_values, string("facetChipValues"));
        overwrite(&mut texts.add_filter, string("addFilter"));
        overwrite(&mut texts.add_filter_title, string("addFilterTitle"));
        overwrite(&mut texts.filter_column_label, string("filterColumnLabel"));
        overwrite(
            &mut texts.filter_condition_label,
            string("filterConditionLabel"),
        );
        overwrite(&mut texts.filter_value_label, string("filterValueLabel"));
        overwrite(&mut texts.cancel, string("cancel"));
        overwrite(&mut texts.apply, string("apply"));
        overwrite(&mut texts.add_grouping, string("addGrouping"));
        overwrite(&mut texts.grouping_full, string("groupingFull"));
        overwrite(&mut texts.pivot_toolbar, string("pivotToolbar"));
        overwrite(&mut texts.pivot_rows, string("pivotRows"));
        overwrite(&mut texts.pivot_columns, string("pivotColumns"));
        overwrite(&mut texts.pivot_measures, string("pivotMeasures"));
        overwrite(&mut texts.add_row, string("addRow"));
        overwrite(&mut texts.add_column, string("addColumn"));
        overwrite(&mut texts.add_measure, string("addMeasure"));
        overwrite(&mut texts.column_full, string("columnFull"));
        overwrite(&mut texts.nothing_to_add, string("nothingToAdd"));
        overwrite(&mut texts.field_remove, string("fieldRemove"));
        overwrite(&mut texts.field_earlier, string("fieldEarlier"));
        overwrite(&mut texts.field_later, string("fieldLater"));
        overwrite(&mut texts.pivot_filters, string("pivotFilters"));
        overwrite(&mut texts.pivot_filter_label, string("pivotFilterLabel"));
        overwrite(&mut texts.pivot_filter_hint, string("pivotFilterHint"));
        overwrite(&mut texts.pivot_drill_down, string("pivotDrillDown"));
        overwrite(&mut texts.pivot_show_as, string("pivotShowAs"));
        overwrite(&mut texts.calc_value, string("calcValue"));
        overwrite(&mut texts.share_of_row, string("shareOfRow"));
        overwrite(&mut texts.share_of_column, string("shareOfColumn"));
        overwrite(&mut texts.share_of_total, string("shareOfTotal"));
        overwrite(&mut texts.running_total, string("runningTotal"));
        overwrite(&mut texts.tree_context, string("treeContext"));
        overwrite(&mut texts.row_muted, string("rowMuted"));
        overwrite(&mut texts.subtree_cell, string("subtreeCell"));
        overwrite(&mut texts.subtree_only, string("subtreeOnly"));
        overwrite(&mut texts.tree_orphans, string("treeOrphans"));
        overwrite(&mut texts.tree_level_too_large, string("treeLevelTooLarge"));
        overwrite(&mut texts.too_many_values, string("tooManyValues"));
        overwrite(&mut texts.tree_refused, string("treeRefused"));
        overwrite(&mut texts.tree_group_ignored, string("treeGroupIgnored"));
        overwrite(&mut texts.filter_any, string("filterAny"));
        overwrite(&mut texts.boolean_true, string("booleanTrue"));
        overwrite(&mut texts.boolean_false, string("booleanFalse"));
        overwrite(&mut texts.source_local, string("sourceLocal"));
        overwrite(&mut texts.source_worker, string("sourceWorker"));
        overwrite(&mut texts.source_remote, string("sourceRemote"));
        overwrite(&mut texts.source_hybrid, string("sourceHybrid"));
        overwrite(&mut texts.queries_one, string("queriesOne"));
        overwrite(&mut texts.queries_other, string("queriesOther"));
        overwrite(&mut texts.search_label, string("searchLabel"));
        overwrite(&mut texts.search_placeholder, string("searchPlaceholder"));
        overwrite(&mut texts.query_and, string("queryAnd"));
        overwrite(&mut texts.search_hint, string("searchHint"));
        overwrite(&mut texts.search_suggestions, string("searchSuggestions"));
        overwrite(&mut texts.type_text, string("typeText"));
        overwrite(&mut texts.type_bool, string("typeBool"));
        overwrite(&mut texts.type_integer, string("typeInteger"));
        overwrite(&mut texts.type_number, string("typeNumber"));
        overwrite(&mut texts.type_date, string("typeDate"));
        overwrite(&mut texts.type_time, string("typeTime"));
        overwrite(&mut texts.search_chip, string("searchChip"));
        overwrite(
            &mut texts.query_unknown_column,
            string("queryUnknownColumn"),
        );
        overwrite(&mut texts.query_missing_value, string("queryMissingValue"));
        overwrite(
            &mut texts.query_wrong_operator,
            string("queryWrongOperator"),
        );
        overwrite(&mut texts.query_or, string("queryOr"));
        overwrite(&mut texts.query_operator_eq, string("queryOperatorEq"));
        overwrite(&mut texts.query_operator_ne, string("queryOperatorNe"));
        overwrite(&mut texts.query_operator_gt, string("queryOperatorGt"));
        overwrite(&mut texts.query_operator_gte, string("queryOperatorGte"));
        overwrite(&mut texts.query_operator_lt, string("queryOperatorLt"));
        overwrite(&mut texts.query_operator_lte, string("queryOperatorLte"));
        overwrite(
            &mut texts.query_operator_contains,
            string("queryOperatorContains"),
        );
        overwrite(
            &mut texts.query_operator_starts_with,
            string("queryOperatorStartsWith"),
        );
        overwrite(&mut texts.query_date_hint, string("queryDateHint"));
        overwrite(&mut texts.query_unclosed, string("queryUnclosed"));
        overwrite(&mut texts.query_unopened, string("queryUnopened"));
        overwrite(
            &mut texts.query_missing_condition,
            string("queryMissingCondition"),
        );
        overwrite(&mut texts.query_missing_join, string("queryMissingJoin"));
        overwrite(&mut texts.filter_builder, string("filterBuilder"));
        overwrite(&mut texts.filter_builder_join, string("filterBuilderJoin"));
        overwrite(&mut texts.filter_builder_all, string("filterBuilderAll"));
        overwrite(&mut texts.filter_builder_any, string("filterBuilderAny"));
        overwrite(
            &mut texts.filter_builder_condition,
            string("filterBuilderCondition"),
        );
        overwrite(
            &mut texts.filter_builder_group,
            string("filterBuilderGroup"),
        );
        overwrite(
            &mut texts.filter_builder_add_condition,
            string("filterBuilderAddCondition"),
        );
        overwrite(
            &mut texts.filter_builder_add_group,
            string("filterBuilderAddGroup"),
        );
        overwrite(&mut texts.filter_builder_edit, string("filterBuilderEdit"));
        overwrite(&mut texts.filter_applied, string("filterApplied"));
        overwrite(&mut texts.presets_group, string("presetsGroup"));
        overwrite(&mut texts.preset_chosen, string("presetChosen"));
        overwrite(&mut texts.preset_count, string("presetCount"));
        overwrite(&mut texts.empty_filtered, string("emptyFiltered"));
        overwrite(&mut texts.empty_preset, string("emptyPreset"));
        overwrite(&mut texts.empty_source, string("emptySource"));
        overwrite(&mut texts.empty_reset, string("emptyReset"));
        overwrite(&mut texts.filter_invalid, string("filterInvalid"));
        overwrite(&mut texts.cell_required, string("cellRequired"));
        overwrite(&mut texts.number_invalid, string("numberInvalid"));
        overwrite(&mut texts.integer_invalid, string("integerInvalid"));
        overwrite(&mut texts.number_decimals, string("numberDecimals"));
        overwrite(&mut texts.number_too_large, string("numberTooLarge"));
        overwrite(&mut texts.new_row, string("newRow"));
        overwrite(&mut texts.choices_one, string("choicesOne"));
        overwrite(&mut texts.choices_other, string("choicesOther"));
        overwrite(&mut texts.choice_refused, string("choiceRefused"));
        overwrite(&mut texts.list_item_added, string("listItemAdded"));
        overwrite(&mut texts.list_item_removed, string("listItemRemoved"));
        overwrite(&mut texts.list_item_remove, string("listItemRemove"));
        overwrite(&mut texts.type_list, string("typeList"));
        overwrite(&mut texts.undo_cell, string("undoCell"));
        overwrite(&mut texts.redo_cell, string("redoCell"));
        overwrite(&mut texts.undo_added, string("undoAdded"));
        overwrite(&mut texts.redo_added, string("redoAdded"));
        overwrite(&mut texts.undo_paste, string("undoPaste"));
        overwrite(&mut texts.redo_paste, string("redoPaste"));
        overwrite(&mut texts.undo_record, string("undoRecord"));
        overwrite(&mut texts.redo_record, string("redoRecord"));
        overwrite(&mut texts.record_title, string("recordTitle"));
        overwrite(&mut texts.record_save, string("recordSave"));
        overwrite(&mut texts.record_done, string("recordDone"));
        overwrite(&mut texts.record_nothing, string("recordNothing"));
        overwrite(&mut texts.range_size, string("rangeSize"));
        overwrite(&mut texts.position_cell, string("positionCell"));
        overwrite(&mut texts.range_copied, string("rangeCopied"));
        overwrite(&mut texts.range_unloaded, string("rangeUnloaded"));
        overwrite(&mut texts.source_changed, string("sourceChanged"));
        overwrite(&mut texts.source_refresh, string("sourceRefresh"));
        overwrite(&mut texts.detail_show, string("detailShow"));
        overwrite(&mut texts.detail_hide, string("detailHide"));
        overwrite(&mut texts.detail_panel, string("detailPanel"));
        overwrite(&mut texts.detail_shown, string("detailShown"));
        overwrite(&mut texts.detail_hidden, string("detailHidden"));
        overwrite(&mut texts.undo_nothing, string("undoNothing"));
        overwrite(&mut texts.redo_nothing, string("redoNothing"));
        overwrite(&mut texts.validation_warning, string("validationWarning"));
        overwrite(&mut texts.validation_error, string("validationError"));
        overwrite(&mut texts.bulk_caption, string("bulkCaption"));
        overwrite(&mut texts.bulk_apply, string("bulkApply"));
        overwrite(&mut texts.bulk_menu, string("bulkMenu"));
        overwrite(&mut texts.bulk_readonly, string("bulkReadonly"));
        overwrite(&mut texts.edit_locked, string("editLocked"));
        overwrite(&mut texts.edit_unlocked, string("editUnlocked"));
        overwrite(&mut texts.edit_toggle, string("editToggle"));
        overwrite(&mut texts.lock_column, string("lockColumn"));
        overwrite(&mut texts.unlock_column, string("unlockColumn"));
        overwrite(&mut texts.column_locked, string("columnLocked"));
        overwrite(&mut texts.column_unlocked, string("columnUnlocked"));
        overwrite(&mut texts.edit_hint, string("editHint"));
        overwrite(&mut texts.edit_locked_hint, string("editLockedHint"));
        overwrite(&mut texts.bulk_done, string("bulkDone"));
        overwrite(&mut texts.paste_preview, string("pastePreview"));
        overwrite(&mut texts.paste_apply, string("pasteApply"));
        overwrite(&mut texts.paste_discard, string("pasteDiscard"));
        overwrite(&mut texts.paste_unreadable, string("pasteUnreadable"));
        overwrite(&mut texts.paste_bad_one, string("pasteBadOne"));
        overwrite(&mut texts.paste_bad_other, string("pasteBadOther"));
        overwrite(&mut texts.paste_cut_off, string("pasteCutOff"));
        overwrite(&mut texts.paste_titles, string("pasteTitles"));
        overwrite(&mut texts.paste_titles_as_data, string("pasteTitlesAsData"));
        overwrite(&mut texts.paste_applied, string("pasteApplied"));
        overwrite(&mut texts.paste_discarded, string("pasteDiscarded"));
        overwrite(&mut texts.paste_blocked, string("pasteBlocked"));
        overwrite(&mut texts.row_added, string("rowAdded"));
        overwrite(&mut texts.column_width, string("columnWidth"));
        overwrite(&mut texts.column_moved, string("columnMoved"));
        overwrite(&mut texts.column_at_edge, string("columnAtEdge"));
        overwrite(&mut texts.column_pinned_start, string("columnPinnedStart"));
        overwrite(&mut texts.column_pinned_end, string("columnPinnedEnd"));
        overwrite(&mut texts.column_unpinned, string("columnUnpinned"));
        overwrite(
            &mut texts.column_pinned_narrow,
            string("columnPinnedNarrow"),
        );
        overwrite(&mut texts.pins_released, string("pinsReleased"));
        overwrite(&mut texts.column_hidden, string("columnHidden"));
        overwrite(&mut texts.column_shown, string("columnShown"));
        overwrite(&mut texts.columns_group, string("columnsGroup"));
        overwrite(&mut texts.page_first, string("pageFirst"));
        overwrite(&mut texts.page_previous, string("pagePrevious"));
        overwrite(&mut texts.page_next, string("pageNext"));
        overwrite(&mut texts.page_last, string("pageLast"));
        overwrite(&mut texts.page_of, string("pageOf"));
        overwrite(&mut texts.selection_cleared, string("selectionCleared"));
        overwrite(&mut texts.selection_missing, string("selectionMissing"));
        overwrite(&mut texts.no_value, string("noValue"));
        overwrite(&mut texts.empty_value, string("emptyValue"));
        overwrite(&mut texts.total, string("total"));
        overwrite(&mut texts.subtotal, string("subtotal"));

        // `operators` is keyed by the wire token — `{ gte: "greater or equal" }`.
        // A positional array would silently shift every label when one entry is
        // missing or not a string, and it would force a page that wants to
        // translate one operator to restate all eight.
        if let Ok(map) = js_sys::Reflect::get(value, &JsValue::from_str("operators"))
            && map.is_object()
        {
            for (index, token) in crate::shared::FILTER_OPERATORS.iter().enumerate() {
                if let Ok(label) = js_sys::Reflect::get(&map, &JsValue::from_str(token))
                    && let Some(label) = label.as_string()
                    && let Some(slot) = texts.operators.get_mut(index)
                {
                    *slot = label;
                }
            }
        }
        texts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The built-in texts are English.
    #[test]
    fn the_defaults_are_english() {
        let texts = GridTexts::default();
        assert_eq!(texts.lang, "en");
        assert_eq!(texts.loading, "Loading …");
        assert_eq!(texts.empty, "No matches");
        assert_eq!(texts.clear, "Clear");
    }

    /// A pivot's default words are the export's English labels, so a pivot
    /// the server exports without texts reads as the element shows it
    /// (issue #677).
    #[test]
    fn the_pivot_defaults_are_the_exports_english_labels() {
        use opengrid_export::EnglishPivotLabels;
        let texts = GridTexts::default();
        assert_eq!(texts.no_value, EnglishPivotLabels::NO_VALUE);
        assert_eq!(texts.empty_value, EnglishPivotLabels::EMPTY_VALUE);
        assert_eq!(texts.total, EnglishPivotLabels::TOTAL);
        assert_eq!(texts.subtotal, EnglishPivotLabels::SUBTOTAL);
    }

    /// A button that cannot act keeps its visible text in its name (WCAG 2.5.3).
    #[test]
    fn a_disabled_button_is_named_by_its_text_first() {
        let texts = GridTexts::default();
        let name = reasoned(&texts.add_grouping, &texts.grouping_full);
        assert_eq!(name, "+ Group. Grouped by three columns already");
        assert!(name.starts_with(&texts.add_grouping));
    }

    /// `{shown}` puts the cell's visible text into the name (WCAG 2.5.3); a
    /// page's own text without it stays as written.
    #[cfg(feature = "grid")]
    #[test]
    fn a_subtree_name_has_the_shown_text_where_the_text_puts_it() {
        use crate::presentation::Summary;
        use opengrid_query::AggregateFn;
        let sum = Summary::Fn(AggregateFn::Sum);
        let mut texts = GridTexts::default();
        assert_eq!(
            texts.subtree_cell("10 · Σ 15", "10", sum, "15"),
            "10 · Σ 15, Sum of the subtree"
        );
        assert_eq!(
            texts.subtree_only("Σ 15", sum, "15"),
            "Σ 15, Sum of the subtree"
        );
        texts.subtree_cell = "Teilbaum {aggregate}: {value} von {total} ({shown})".to_owned();
        assert_eq!(
            texts.subtree_cell("10 · Σ 15", "10", sum, "15"),
            "Teilbaum Sum: 10 von 15 (10 · Σ 15)"
        );
        // The old wording, with no `{shown}`, is kept exactly.
        texts.subtree_cell = "{value}. {aggregate} of the subtree: {total}".to_owned();
        texts.subtree_only = "{aggregate} of the subtree: {total}".to_owned();
        assert_eq!(
            texts.subtree_cell("10 · Σ 15", "10", sum, "15"),
            "10. Sum of the subtree: 15"
        );
        assert_eq!(
            texts.subtree_only("Σ 15", sum, "15"),
            "Sum of the subtree: 15"
        );
    }

    /// One match is not "1 matches".
    #[test]
    fn a_sort_key_names_its_place() {
        let mut texts = GridTexts::default();
        assert_eq!(texts.sort_key(2), "Sort key 2");
        texts.sort_key = "Sortierschlüssel {position}".to_owned();
        assert_eq!(texts.sort_key(3), "Sortierschlüssel 3");
    }

    #[test]
    fn the_count_line_has_a_singular() {
        let texts = GridTexts::default();
        assert_eq!(texts.matches(1), "1 match");
        assert_eq!(texts.matches(2), "2 matches");
        assert_eq!(texts.matches(1_234), "1234 matches");
    }

    /// The cause is untranslated, but the sentence around it is not — and an
    /// empty cause never renders a dangling colon.
    #[test]
    fn the_error_carries_its_cause() {
        let texts = GridTexts::default();
        assert_eq!(
            texts.error("unknown source \"orders\""),
            "The data could not be loaded: unknown source \"orders\""
        );
        assert_eq!(texts.error("   "), "The data could not be loaded.");
    }

    /// The refusal names both the column and what was typed — otherwise the
    /// announcement leaves the user guessing which field it means.
    #[test]
    fn an_invalid_filter_names_the_column_and_the_value() {
        let texts = GridTexts::default();
        assert_eq!(
            texts.filter_invalid("qty", "zwei"),
            "qty: zwei is not a value for this column"
        );
    }

    #[test]
    fn labels_name_their_column() {
        let texts = GridTexts::default();
        assert_eq!(texts.operator_label("customer"), "customer operator");
        assert_eq!(texts.value_label("customer"), "customer value");
    }

    /// The user reads a word, the query keeps the token.
    #[test]
    fn operators_read_as_words() {
        let texts = GridTexts::default();
        // The form that ignores case is the plain word (issue #625), the exact one
        // says so.
        assert_eq!(texts.operator(2, "icontains"), "contains");
        assert_eq!(texts.operator(0, "contains"), "contains (match case)");
        assert_eq!(texts.operator(7, "gte"), "greater or equal");

        // A missing or empty label falls back to the token rather than shifting
        // the others — a label must never name a different operator than the
        // one its `value` sends.
        let sparse = GridTexts {
            operators: vec!["enthält".to_owned(), String::new()],
            ..GridTexts::default()
        };
        assert_eq!(sparse.operator(0, "contains"), "enthält");
        assert_eq!(sparse.operator(1, "starts_with"), "starts_with");
        assert_eq!(sparse.operator(7, "gte"), "gte");
    }

    /// The `{name}` placeholders of a template. Only lowercase names count, so
    /// the `\u{00B7}` of this file's own source is not one.
    fn placeholders(template: &str) -> std::collections::BTreeSet<&str> {
        template
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}'))
            .map(|(name, _)| name)
            .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase()))
            .collect()
    }

    /// The placeholders of the English default of `key`, read from the
    /// `Default` above: the field is the key in snake_case.
    fn default_placeholders(key: &str) -> std::collections::BTreeSet<&'static str> {
        let defaults = include_str!("texts.rs")
            .split("impl Default for GridTexts {")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("texts.rs has the defaults");
        let mut field = String::new();
        for c in key.chars() {
            if c.is_ascii_uppercase() {
                field.push('_');
            }
            field.push(c.to_ascii_lowercase());
        }
        let text = defaults
            .split(&format!("\n            {field}:"))
            .nth(1)
            .and_then(|rest| rest.split(".to_owned()").next())
            .unwrap_or_else(|| panic!("a default for {key}"));
        placeholders(text)
    }

    /// A translation the package ships (`@casoon/opengrid/texts/<lang>`, issue
    /// #333) is complete: every key `set_texts` takes and no other, every
    /// operator, and in each text the placeholders of its English default — a
    /// key added to the elements fails here until every language has it.
    #[test]
    fn every_shipped_language_has_every_key() {
        use std::collections::BTreeSet;

        let package = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/opengrid");
        let manifest = include_str!("../../../packages/opengrid/package.json");
        let mut languages = Vec::new();
        for entry in std::fs::read_dir(format!("{package}/texts")).expect("the texts directory") {
            let path = entry.expect("a directory entry").path();
            if path.extension().is_none_or(|extension| extension != "js") {
                continue;
            }
            let lang = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let source = std::fs::read_to_string(&path).expect("a readable language file");
            // The object after `export default` is written as JSON.
            let object = source
                .split_once("export default ")
                .and_then(|(_, rest)| rest.trim_end().strip_suffix(';'))
                .unwrap_or_else(|| panic!("{lang}.js is `export default {{ … }};`"));
            let json = opengrid_json::Json::parse(object).unwrap_or_else(|error| {
                panic!("{lang}.js is not JSON after `export default`: {error:?}")
            });
            let texts = json.as_object().expect("an object of texts");

            let known: BTreeSet<&str> = KEYS.iter().copied().collect();
            let given: BTreeSet<&str> = texts.iter().map(|(key, _)| key.as_str()).collect();
            let missing: Vec<&&str> = known.difference(&given).collect();
            let unknown: Vec<&&str> = given.difference(&known).collect();
            assert!(missing.is_empty(), "{lang}.js lacks {missing:?}");
            assert!(unknown.is_empty(), "{lang}.js has unknown keys {unknown:?}");

            assert_eq!(
                texts.get("lang").and_then(|value| value.as_str()),
                Some(lang.as_str()),
                "{lang}.js names its language"
            );
            for (key, value) in texts.iter() {
                if key == "lang" || key == "operators" {
                    continue;
                }
                let text = value
                    .as_str()
                    .filter(|text| !text.trim().is_empty())
                    .unwrap_or_else(|| panic!("{lang}.js: {key} is a text"));
                assert_eq!(
                    placeholders(text),
                    default_placeholders(key),
                    "{lang}.js: the placeholders of {key}"
                );
            }

            let operators = texts
                .get("operators")
                .and_then(|value| value.as_object())
                .unwrap_or_else(|| panic!("{lang}.js: operators is an object"));
            let tokens: BTreeSet<&str> = crate::shared::FILTER_OPERATORS.iter().copied().collect();
            let named: BTreeSet<&str> = operators
                .iter()
                .filter(|(_, name)| name.as_str().is_some_and(|name| !name.trim().is_empty()))
                .map(|(token, _)| token.as_str())
                .collect();
            assert_eq!(named, tokens, "{lang}.js: the operators");

            // A file nobody can import is not shipped: the subpath and its types.
            assert!(
                manifest.contains(&format!(
                    "\"./texts/{lang}\": {{\n      \"types\": \"./texts/{lang}.d.ts\",\n      \"default\": \"./texts/{lang}.js\"\n    }}"
                )),
                "package.json exports ./texts/{lang}"
            );
            assert!(
                std::path::Path::new(&format!("{package}/texts/{lang}.d.ts")).exists(),
                "{lang}.d.ts is beside {lang}.js"
            );
            languages.push(lang);
        }
        assert!(
            languages.contains(&"de".to_owned()),
            "German is shipped: {languages:?}"
        );
    }

    /// A template without the placeholder is left alone rather than mangled.
    #[test]
    fn a_template_without_a_placeholder_is_kept() {
        let texts = GridTexts {
            matches_other: "Treffer".to_owned(),
            ..GridTexts::default()
        };
        assert_eq!(texts.matches(7), "Treffer");
    }
}
