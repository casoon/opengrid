//! The public surface, frozen (plan point 39).
//!
//! The API of this crate is not its Rust items — every module is `pub(crate)`.
//! It is the **DOM**: three custom elements, their attributes, the events they
//! fire, the parts a page may style, the custom properties it may set, and the
//! keys it may translate. Plus the module functions and the loader's exports.
//!
//! This module writes that surface down as data and a test compares it against
//! a list that a human maintains. A name that changes shows up in the diff of
//! that list, where it can be argued about, instead of quietly in a release.
//!
//! **Adding to the list is a decision, not a formality.** Everything in it is a
//! promise to somebody who does not have this repository.

use crate::{grid, pivot, table};

/// What `packages/opengrid/loader.js` exports.
const LOADER_EXPORTS: [&str; 12] = [
    "loadOpengrid",
    "connect",
    "inferSchema",
    "suggestColumns",
    "fromRows",
    "createLocalProvider",
    "createWorkerProvider",
    "createRestProvider",
    "createPivotProvider",
    "createHybridProvider",
    "exportRows",
    "exportPivot",
];

/// The methods of the provider `createRestProvider` answers — `export` is
/// the server's export (issue #2), which `exportRows` uses when it is there.
const REST_PROVIDER_METHODS: [&str; 6] = [
    "describe",
    "execute",
    "export",
    "exportPivot",
    "terminate",
    "watch",
];

/// The methods of the two engine providers — `stats` is what the engine holds
/// (issue #70), `unload` frees one source (issue #459). The same list for both:
/// a page swaps one for the other.
const ENGINE_PROVIDER_METHODS: [&str; 10] = [
    "describe",
    "execute",
    "load",
    "loadRows",
    "loadStream",
    "pivot",
    "stats",
    "terminate",
    "unload",
    "watch",
];

/// The fields on the `Error` a server provider or `exportRows` rejects with
/// (issue #16): a plain `Error`, no class of its own, the message unchanged.
const ERROR_FIELDS: [&str; 3] = ["status", "code", "path"];

/// The `code`s of the server's error form — `ErrorCode` in
/// `opengrid_datasource::wire`, a closed list; a test below holds the two
/// together. The REST and pivot providers hand them on as they came.
const SERVER_ERROR_CODES: [&str; 8] = [
    "validation",
    "unknown_source",
    "limit_exceeded",
    "busy",
    "unauthorized",
    "backend",
    "malformed",
    "data",
];

/// The `code`s of the loader's own errors — `exportRows`', and `inferSchema`'s
/// (issue #460) — the `coded(…)` calls of loader.js; a test below reads them
/// from there.
const EXPORT_ERROR_CODES: [&str; 4] = [
    "too_many_rows",
    "source_changed",
    "module_not_loaded",
    "cannot_infer",
];

/// The module functions a page calls through `loader.module`, in the order the
/// freeze lists them.
const FUNCTIONS: [&str; 23] = [
    "register",
    "set_provider",
    "set_texts",
    "set_formats",
    "set_choices",
    "get_view",
    "set_view",
    "set_columns",
    "get_query",
    "get_pivot",
    "prepare_print",
    "get_export_headers",
    "set_cell_state",
    "set_values",
    "set_actions",
    "set_cell_actions",
    "set_toolbar",
    "set_row_state",
    "set_validators",
    "set_cell_templates",
    "refresh",
    "set_detail_renderer",
    "set_presets",
];

/// `#[wasm_bindgen]` exports that are **not** in the freeze, on purpose: the
/// loader calls them for `exportRows` and `exportPivot`, a page is meant to go
/// through those. A new export is in neither list until somebody decides
/// which it belongs to.
const INTERNAL_EXPORTS: [&str; 3] = ["export_csv", "export_json", "pivot_words"];

/// Every name a page can rely on, in one string.
fn surface() -> String {
    let mut out = String::new();

    out.push_str("elements\n");
    for tag in [table::TABLE_TAG, grid::GRID_TAG, pivot::PIVOT_TAG] {
        out.push_str(&format!("  {tag}\n"));
    }

    out.push_str("\nattributes\n");
    for (tag, observed) in [
        (table::TABLE_TAG, table::OBSERVED),
        (grid::GRID_TAG, grid::OBSERVED),
        (pivot::PIVOT_TAG, pivot::OBSERVED),
    ] {
        let mut names: Vec<&str> = observed.to_vec();
        names.sort_unstable();
        out.push_str(&format!("  {tag}: {}\n", names.join(" ")));
    }

    out.push_str("\nevents\n");
    for event in [
        crate::grid_element_events::SELECTION_EVENT,
        crate::grid_element_events::CELL_EVENT,
        crate::grid_element_events::VIEW_EVENT,
        crate::grid_element_events::QUERY_EVENT,
        crate::grid_element_events::ROW_ACTION_EVENT,
        crate::grid_element_events::CELL_ACTION_EVENT,
        crate::grid_element_events::TOOLBAR_ACTION_EVENT,
        crate::grid_element_events::ROW_ADD_EVENT,
        crate::grid_element_events::PASTE_EVENT,
        crate::grid_element_events::BULK_EVENT,
        crate::grid_element_events::RECORD_OPEN_EVENT,
        crate::grid_element_events::DRILL_DOWN_EVENT,
        crate::grid_element_events::SOURCE_REPLACED_EVENT,
        crate::grid_element_events::SOURCE_CHANGED_EVENT,
        crate::grid_element_events::DETAIL_TOGGLE_EVENT,
    ] {
        out.push_str(&format!("  {event}\n"));
    }

    // The slots a page fills (issue #531): named, so a page can rely on them.
    out.push_str("\nslots\n");
    out.push_str(&format!("  {}\n", grid::TOOLBAR_SLOT));

    out.push_str("\nfunctions\n");
    for name in FUNCTIONS {
        out.push_str(&format!("  {name}\n"));
    }

    // The loader's own exports (point 76): the page imports these by name, so
    // they are as much a promise as the module functions.
    out.push_str("\nloader exports\n");
    for name in LOADER_EXPORTS {
        out.push_str(&format!("  {name}\n"));
    }

    out.push_str("\nprovider methods\n");
    out.push_str(&format!(
        "  createRestProvider: {}\n",
        REST_PROVIDER_METHODS.join(" ")
    ));
    for provider in ["createWorkerProvider", "createLocalProvider"] {
        out.push_str(&format!(
            "  {provider}: {}\n",
            ENGINE_PROVIDER_METHODS.join(" ")
        ));
    }

    // What a page branches on when a call fails (issue #16).
    out.push_str("\nerror fields\n");
    out.push_str(&format!("  {}\n", ERROR_FIELDS.join(" ")));
    out.push_str("\nerror codes (server)\n");
    out.push_str(&format!("  {}\n", SERVER_ERROR_CODES.join(" ")));
    out.push_str("\nerror codes (loader)\n");
    out.push_str(&format!("  {}\n", EXPORT_ERROR_CODES.join(" ")));

    // Two groups, because they are two promises: a page *sets* the first and
    // may override the second, which the grid otherwise computes for it.
    out.push_str("\ncustom properties (set)\n");
    out.push_str(&format!("  {}\n", grid::SET_TOKENS.join(" ")));
    out.push_str("\ncustom properties (computed)\n");
    out.push_str(&format!("  {}\n", grid::COMPUTED_TOKENS.join(" ")));

    out.push_str("\nparts\n");
    out.push_str(&format!("  {}\n", parts().join(" ")));

    out.push_str("\ntext keys\n");
    let mut keys: Vec<&str> = crate::texts::KEYS.to_vec();
    keys.sort_unstable();
    out.push_str(&format!("  {}\n", keys.join(" ")));

    out
}

/// Every `part` the three elements write, gathered by building them.
///
/// Computed rather than listed: a part that exists only in the renderer is one
/// a page can already style, and a hand-kept list would not know about it.
fn parts() -> Vec<String> {
    use opengrid_types::{DataType, Field, FieldName, Schema};
    use opengrid_web_core::patch::{NodeAllocator, Patch, PatchBuffer};

    let schema = Schema::new(vec![
        Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
        Field::new(FieldName::new("qty").unwrap(), DataType::Int64),
    ]);
    let texts = crate::texts::GridTexts::default();
    let declared = vec![("customer".to_owned(), true), ("qty".to_owned(), false)];

    let mut buffer = PatchBuffer::new();
    let mut nodes = NodeAllocator::new();
    grid::build_grid(
        &mut buffer,
        &mut nodes,
        &grid::GridSkeleton {
            label: Some("x"),
            schema: &schema,
            pool: 2,
            texts: &texts,
            declared: &declared,
            presentation: &Default::default(),
            // Built **with** the selection column (point 61): its parts belong
            // to the public surface even though the column is opt-in, and a
            // freeze that only saw the default would not know them.
            selection: true,
            column_menu: true,
            toolbar: true,
            filter_builder: true,
            case_sensitive: false,
            edit_toggle: Some(true),
            facets: true,
            search: true,
            actions: &[grid::Action {
                id: "a".to_owned(),
                label: "A".to_owned(),
            }],
            // And with a band (issue #319), whose header cell is a part.
            bands: &[("Order".to_owned(), 0, 2)],
        },
    );
    // The table and the pivot **with** data (issue #29): their header, row
    // and cell parts only exist once there is something to show.
    let table_model = table::model(
        &table::parse_result(
            r#"{"total_count":1,"row_count":1,"columns":[
                {"name":"qty","type":"int64","nullable":false,"values":[1]}]}"#,
        )
        .expect("a result"),
        &table::PlainLook,
    );
    table::build_table(&mut buffer, &mut nodes, Some("x"), Some(&table_model), None);
    let mut pivot_model = pivot::parse_result(
        // Two row dimensions, so a group's subtotal carries its fold button.
        r#"{"row_dimensions":["country","customer"],"columns":[{"path":[2025],"measure":"n"}],
            "levels":[2,1,0],"result":{"total_count":3,"row_count":3,"columns":[
            {"name":"country","type":"utf8","nullable":true,"values":["DE","DE",null]},
            {"name":"customer","type":"utf8","nullable":true,"values":["Alpha",null,null]},
            {"name":"n_0","type":"int64","nullable":true,"values":[1,1,1]}]}}"#,
    )
    .expect("a pivot");
    // With `drill-down`, so a value carries its button (issue #330).
    pivot_model.drill_down = true;
    pivot::build_pivot(
        &mut buffer,
        &mut nodes,
        Some("x"),
        Some(&pivot_model),
        "",
        "ready",
        &texts,
        &pivot::PlainLook,
        // The field toolbar (issue #112), with two row fields so a chip has
        // its move buttons.
        Some((
            &pivot::PivotView::from_attributes(
                Some("country,customer"),
                None,
                Some(r#"[{"fn":"count","as":"n"}]"#),
                None,
                None,
                None,
            ),
            &pivot::Offer::default(),
        )),
    );

    let mut parts: Vec<String> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { name, value, .. } if name == "part" => Some(value.clone()),
            _ => None,
        })
        // The paste preview is built by the element, on demand.
        .chain(grid::PASTE_PARTS.iter().map(|part| (*part).to_owned()))
        .chain(grid::BULK_PARTS.iter().map(|part| (*part).to_owned()))
        .chain(grid::LIST_PARTS.iter().map(|part| (*part).to_owned()))
        .chain(std::iter::once(grid::VALIDATION_PART.to_owned()))
        // A part attribute may name more than one (`row total-row`).
        .flat_map(|value| {
            value
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    // Written at render time, not in the skeleton: the editor of point 37 and
    // the total row of a pivot with data.
    parts.push("editor".to_owned());
    parts.push("total-row".to_owned());
    // What became of an edit the page saves (issue #153), per frame.
    for state in ["cell-saving", "cell-saved", "cell-error"] {
        parts.push(state.to_owned());
    }
    // A row the frame mutes (issue #534).
    parts.push("row-muted".to_owned());
    // The column menu of point 64 is built when it opens, not in the skeleton.
    parts.push("column-menu".to_owned());
    parts.push("menu-label".to_owned());
    // So is the cell menu of issue #524.
    parts.push("cell-menu".to_owned());
    // The page's own items in the toolbar and their menus (issue #531).
    parts.push("toolbar-item".to_owned());
    parts.push("toolbar-menu".to_owned());
    // The chips of point 65 are drawn from the view by the element.
    parts.push("chip".to_owned());
    parts.push("chip-remove".to_owned());
    parts.push("chips-clear".to_owned());
    // The nested filter's chip is a button, and its builder a dialog built
    // when it opens (issue #324).
    parts.push("chip-edit".to_owned());
    parts.push("filter-builder-dialog".to_owned());
    parts.push("record-dialog".to_owned());
    parts.push("refresh".to_owned());
    parts.push("detail".to_owned());
    parts.push("detail-toggle".to_owned());
    // The quick doors of issue #34 open popups built when they open.
    parts.push("filter-dialog".to_owned());
    parts.push("grouping-menu".to_owned());
    // The pivot's add menus are built when they open (issue #112).
    parts.push("field-menu".to_owned());
    // The filter row's operator menu is built when it opens (issue #96).
    parts.push("operator-menu".to_owned());
    // The page's presets are drawn into the toolbar by the element (issue #532).
    for part in ["presets", "preset", "presets-cost"] {
        parts.push(part.to_owned());
    }
    // The facet sidebar's contents are drawn from the configuration (point 66),
    // and the toolbar's facet switch exists only once facets are configured.
    for part in [
        "facets-toggle",
        "facets-head",
        "facet-cost",
        "facet",
        "facet-value",
        "facet-count",
        "facet-pills",
        "facet-pill",
        "facet-bounds",
    ] {
        parts.push(part.to_owned());
    }
    parts.sort_unstable();
    parts.dedup();
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The freeze.** Every name a page outside this repository can rely on.
    ///
    /// A failure here is not a bug — it is the diff of a promise. Change the
    /// list when the change is intended, and say why in the commit.
    #[test]
    fn the_public_surface_is_what_it_says_it_is() {
        let expected = "\
elements
  opengrid-table
  opengrid-grid
  opengrid-pivot

attributes
  opengrid-table: columns datasource label theme
  opengrid-grid: add-row collation column-menu columns datasource density edit-locked edit-toggle enter-moves facets filter filter-builder filter-case-sensitive filter-delay filter-min-chars group-by label mode page-size \
row-key row-muted search selection theme toolbar tree tree-key window-size
  opengrid-pivot: collapsed columns datasource drill-down fields filter label measures rows sort theme toolbar values

events
  opengrid-selection-change
  opengrid-cell-change
  opengrid-view-change
  opengrid-query
  opengrid-row-action
  opengrid-cell-action
  opengrid-toolbar-action
  opengrid-row-add
  opengrid-paste
  opengrid-bulk-change
  opengrid-record-open
  opengrid-drill-down
  opengrid-source-replaced
  opengrid-source-changed
  opengrid-detail-toggle

slots
  toolbar-end

functions
  register
  set_provider
  set_texts
  set_formats
  set_choices
  get_view
  set_view
  set_columns
  get_query
  get_pivot
  prepare_print
  get_export_headers
  set_cell_state
  set_values
  set_actions
  set_cell_actions
  set_toolbar
  set_row_state
  set_validators
  set_cell_templates
  refresh
  set_detail_renderer
  set_presets

loader exports
  loadOpengrid
  connect
  inferSchema
  suggestColumns
  fromRows
  createLocalProvider
  createWorkerProvider
  createRestProvider
  createPivotProvider
  createHybridProvider
  exportRows
  exportPivot

provider methods
  createRestProvider: describe execute export exportPivot terminate watch
  createWorkerProvider: describe execute load loadRows loadStream pivot stats terminate unload watch
  createLocalProvider: describe execute load loadRows loadStream pivot stats terminate unload watch

error fields
  status code path

error codes (server)
  validation unknown_source limit_exceeded busy unauthorized backend malformed data

error codes (loader)
  too_many_rows source_changed module_not_loaded cannot_infer

custom properties (set)
  --og-font --og-font-mono --og-font-size --og-surface --og-surface-2 --og-ink --og-ink-muted \
--og-line --og-line-strong --og-accent --og-on-accent --og-radius --og-pad --og-focus-width \
--og-row-height --og-header-height --og-filter-height --og-status-height

custom properties (computed)
  --og-accent-soft --og-accent-ink --og-selected --og-hover --og-editable

parts
  action action-cell action-header add-field add-filter add-grouping band body bulk bulk-apply bulk-cancel caption cell cell-error cell-menu cell-saved cell-saving chip chip-calc \
chip-edit chip-move chip-remove chips chips-clear column-menu column-menu-button column-toggle columns columns-toggle density detail detail-toggle drill-down edge-end edge-start \
edit-hint edit-mark edit-toggle editor empty empty-reset empty-text facet facet-bounds facet-cost facet-count facet-pill facet-pills facet-value facets facets-head facets-toggle \
field-group field-menu filter filter-builder filter-builder-dialog filter-clear filter-dialog filter-operator filter-row-toggle filter-value footer group-mark group-toggle \
grouping-menu header layout list list-item list-item-remove listbox menu-label operator-menu page-first page-label page-last page-next page-previous pager paste-apply paste-discard \
paste-preview paste-summary paste-titles position preset presets presets-cost record-dialog refresh row row-header row-muted scroll-position search search-hint search-input search-list select select-all select-mark sort-button \
sort-direction sort-index source status table toolbar toolbar-item toolbar-menu total-row validation viewport

text keys
  addColumn addFilter addFilterTitle addGrouping addMeasure addRow aggregateAvg aggregateCell aggregateCount aggregateGroup aggregateMax aggregateMin aggregateNone aggregateRange \
aggregateSum apply autosizeColumn bandKeep booleanFalse booleanTrue bulkApply bulkCaption bulkDone bulkMenu bulkReadonly calcValue cancel cellColumnMenu cellCopied cellCopy cellDeselectRow \
cellEdit cellMenu cellOpenRecord cellRequired cellSelectRow chipRemove chipsClear chipsGroup choiceRefused choicesOne choicesOther clear columnAtEdge columnFull columnHidden \
columnLocked columnMenu columnMoved columnPinnedEnd columnPinnedNarrow columnPinnedStart columnShown columnUnlocked columnUnpinned columnWidth columnsGroup densityComfortable \
densityCompact densityGroup densityNormal detailHidden detailHide detailPanel detailShow detailShown editHint editLocked editLockedHint editToggle editUnlocked empty emptyFiltered \
emptyPreset emptyReset emptySource emptyValue error errorUnknown facetChipValues facetFrom facetQueries facetTo facetsGroup facetsReset facetsToggle fieldEarlier fieldLater fieldRemove \
filterAny filterApplied filterBuilder filterBuilderAddCondition filterBuilderAddGroup filterBuilderAll filterBuilderAny filterBuilderCondition filterBuilderEdit filterBuilderGroup \
filterBuilderJoin filterColumn filterColumnLabel filterConditionLabel filterGroup filterInvalid filterRemoved filterRowToggle filterValueLabel filtersCleared groupByColumn \
groupChip groupCollapsed groupExpanded groupInvalid groupRow groupSecondLevel groupingFull hideBand hideColumn integerInvalid lang listItemAdded listItemRemove listItemRemoved loading lockColumn \
matchesOne matchesOther newRow noValue nothingToAdd numberDecimals numberInvalid numberTooLarge operatorLabel operators pageFirst pageLast pageNext pageOf pagePrevious pasteApplied pasteApply pasteBadOne pasteBadOther \
pasteBlocked pasteCutOff pasteDiscard pasteDiscarded pastePreview pasteTitles pasteTitlesAsData pasteUnreadable pinEnd pinGroup pinNarrow pinNone pinStart pinsReleased pivotColumns pivotDrillDown \
pivotFilterHint pivotFilterLabel pivotFilters pivotMeasures pivotRows pivotShowAs pivotToolbar positionCell presetChosen presetCount presetsGroup queriesOne queriesOther queryAnd queryDateHint queryMissingCondition queryMissingJoin \
queryMissingValue queryOperatorContains queryOperatorEq queryOperatorGt queryOperatorGte queryOperatorLt queryOperatorLte queryOperatorNe queryOperatorStartsWith queryOr queryUnclosed \
queryUnknownColumn queryUnopened queryWrongOperator rangeCopied rangeSize rangeUnloaded recordDone recordNothing recordSave recordTitle \
redoAdded redoCell redoNothing redoPaste redoRecord rowAdded rowMuted rowsOne rowsOther runningTotal searchChip searchHint searchLabel searchPlaceholder searchSuggestions selectAll \
selectedAll selectionCleared selectionMissing shareOfColumn shareOfRow shareOfTotal sortAscending sortClear sortDescending sortKey sourceChanged sourceHybrid sourceLocal sourceRefresh \
sourceRemote sourceWorker subtotal subtreeCell subtreeOnly toolbarGroup toolbarRefused total totalRow treeContext treeGroupIgnored treeLevelTooLarge treeOrphans treeRefused typeBool typeDate \
typeInteger typeList typeNumber typeText typeTime undoAdded undoCell undoNothing undoPaste undoRecord ungroupColumn unlockColumn validationError validationWarning valueLabel
";
        assert_eq!(surface(), expected);
    }

    /// The names of the crate's `#[wasm_bindgen]` exports, read from the source:
    /// the attribute at the start of a line, then the next `pub fn`; the name is
    /// the `js_name` when there is one. Imports (`extern`, indented) are not
    /// exports.
    fn wasm_bindgen_exports() -> Vec<String> {
        let mut paths = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut names = Vec::new();
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                paths.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let mut pending: Option<Option<String>> = None;
            for line in source.lines() {
                if let Some(attribute) = line.strip_prefix("#[wasm_bindgen") {
                    pending =
                        Some(attribute.split_once("js_name = ").map(|(_, rest)| {
                            rest.split([')', ',']).next().unwrap().trim().to_owned()
                        }));
                } else if let Some(js_name) = &pending
                    && let Some(rest) = line.strip_prefix("pub fn ")
                {
                    let function = rest.split(['(', '<']).next().unwrap().to_owned();
                    names.push(js_name.clone().unwrap_or(function));
                    pending = None;
                }
            }
        }
        names.sort_unstable();
        names
    }

    /// The freeze cannot notice a new export by itself: it is a list. This reads
    /// the exports from the source and holds them against the frozen functions
    /// plus the explicit internal ones — a new `#[wasm_bindgen]` function fails
    /// here until it is put in one of the two lists.
    #[test]
    fn every_wasm_export_is_frozen_or_internal() {
        let mut known: Vec<String> = FUNCTIONS
            .iter()
            .chain(INTERNAL_EXPORTS.iter())
            .map(|name| (*name).to_owned())
            .collect();
        known.sort_unstable();
        assert_eq!(
            wasm_bindgen_exports(),
            known,
            "a #[wasm_bindgen] export is in neither FUNCTIONS nor INTERNAL_EXPORTS, or the other way round"
        );
    }

    /// Every frozen name, without the section headings and element prefixes.
    fn frozen_names() -> Vec<String> {
        surface()
            .lines()
            .filter(|line| line.starts_with("  "))
            .flat_map(|line| {
                let line = line.trim();
                // `opengrid-grid: columns datasource …` — the tag is its own entry.
                let names = line.split_once(": ").map_or(line, |(_, names)| names);
                names
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The freeze and the documentation are one promise (point 70). Phase E
    /// kept its documentation in the gitignored plan and shipped none; a name
    /// that is frozen but not in `docs/api.md` is that failure again, one name
    /// at a time.
    #[test]
    fn every_frozen_name_is_documented() {
        let docs = include_str!("../../../docs/api.md");
        let missing: Vec<String> = frozen_names()
            .into_iter()
            // A function is documented with its signature, an element as a tag.
            .filter(|name| {
                ![
                    format!("`{name}`"),
                    format!("`{name}("),
                    format!("`<{name}>`"),
                ]
                .iter()
                .any(|form| docs.contains(form.as_str()))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "frozen but not in docs/api.md: {missing:?}"
        );
    }

    /// The frozen names of some sections of the surface, without the headings
    /// and element prefixes.
    fn frozen_names_in(sections: &[&str]) -> Vec<String> {
        let mut section = "";
        let mut names = Vec::new();
        for line in surface().lines() {
            if !line.starts_with("  ") {
                section = line;
                continue;
            }
            if !sections.contains(&section) {
                continue;
            }
            let line = line.trim();
            if let Some((tag, rest)) = line.split_once(": ") {
                names.push(tag.to_owned());
                names.extend(rest.split_whitespace().map(str::to_owned));
            } else {
                names.extend(line.split_whitespace().map(str::to_owned));
            }
        }
        names
    }

    /// The types are the same promise again (point 75). A page in TypeScript
    /// reads `loader.d.ts`, not `docs/api.md`; a frozen name missing there is a
    /// name that page cannot use without casting. Parts and custom properties
    /// are CSS and have no type to be in.
    #[test]
    fn every_frozen_name_is_typed() {
        let types = include_str!("../../../packages/opengrid/loader.d.ts");
        // A tag, event or text key is a string literal, a function a method.
        let typed = |name: &str| {
            [
                format!("\"{name}\""),
                format!("{name}?:"),
                format!("{name}("),
                // A generic method: `get_view<V …>(`.
                format!("{name}<"),
            ]
            .iter()
            .any(|form| types.contains(form.as_str()))
        };
        let mut missing: Vec<String> = frozen_names_in(&[
            "elements",
            "events",
            "functions",
            "loader exports",
            "provider methods",
            "error fields",
            "error codes (server)",
            "error codes (loader)",
            "text keys",
        ])
        .into_iter()
        .filter(|name| !typed(name))
        .collect();

        // An attribute is a property of **its element's** interface — `mode`
        // on the grid, not somewhere in the file (the hybrid provider has a
        // `mode` too).
        for line in surface()
            .split("\nattributes\n")
            .nth(1)
            .and_then(|rest| rest.split("\n\n").next())
            .expect("the surface lists attributes")
            .lines()
        {
            let (tag, names) = line.trim().split_once(": ").expect("tag: names");
            let interface = match tag {
                "opengrid-grid" => "OpengridGridAttributes",
                "opengrid-table" => "OpengridTableAttributes",
                "opengrid-pivot" => "OpengridPivotAttributes",
                other => panic!("an element without an attributes interface: {other}"),
            };
            let block = types
                .split(&format!("export interface {interface} {{"))
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .unwrap_or_else(|| panic!("loader.d.ts declares {interface}"));
            for name in names.split_whitespace() {
                let property = [format!("\n  {name}?:"), format!("\n  \"{name}\"?:")];
                if !property.iter().any(|form| block.contains(form.as_str())) {
                    missing.push(format!("{tag}[{name}]"));
                }
            }
        }

        assert!(
            missing.is_empty(),
            "frozen but not in packages/opengrid/loader.d.ts: {missing:?}"
        );
    }

    /// `exportRows` (loader.js) splits the CSV options off its own with a list
    /// of its own; `export.rs` reads them with `CSV_OPTION_KEYS`. One key more
    /// in the loader and it would hand on a key the module refuses, one fewer
    /// and a CSV option would be an "unknown option". Compared as text: the
    /// module is wasm32-only, so no host test can name the constant.
    #[test]
    fn the_loader_and_the_module_agree_on_the_csv_options() {
        fn keys<'a>(source: &'a str, declaration: &str) -> Vec<&'a str> {
            let line = source
                .lines()
                .find(|line| line.starts_with(declaration))
                .unwrap_or_else(|| panic!("declared: {declaration}"));
            let list = line.split_once('[').map_or("", |(_, rest)| rest);
            let list = list.rsplit_once('[').map_or(list, |(_, rest)| rest);
            list.split('"').skip(1).step_by(2).collect()
        }
        let loader = keys(
            include_str!("../../../packages/opengrid/src/export-options.js"),
            "export const CSV_OPTIONS = [",
        );
        let module = keys(include_str!("export.rs"), "const CSV_OPTION_KEYS:");
        assert_eq!(loader.len(), 4, "{loader:?}");
        assert_eq!(loader, module);
    }

    /// The server takes the CSV options as parameters of `POST /export`, under
    /// the names `exportRows` takes them (issue #2): `exportRows` hands them to
    /// `createRestProvider(...).export` as they are, and a name the server does
    /// not know is its `400`. Compared as text, as above: the server is a
    /// crate this one does not depend on.
    #[test]
    fn the_loader_and_the_server_agree_on_the_csv_options() {
        let line = |source: &'static str, declaration: &str| -> Vec<&'static str> {
            let line = source
                .lines()
                .find(|line| line.starts_with(declaration))
                .unwrap_or_else(|| panic!("declared: {declaration}"));
            let list = line.rsplit_once('[').map_or("", |(_, rest)| rest);
            list.split('"').skip(1).step_by(2).collect()
        };
        let loader = line(
            include_str!("../../../packages/opengrid/src/export-options.js"),
            "export const CSV_OPTIONS = [",
        );
        let server = line(
            include_str!("../../opengrid-server/src/export.rs"),
            "const CSV_PARAMETERS:",
        );
        assert_eq!(server.len(), 4, "{server:?}");
        assert_eq!(loader, server);
    }

    /// `createRestProvider` answers the methods the freeze lists — no more,
    /// no fewer. A method is a promise like an export is.
    #[test]
    fn the_rest_provider_has_the_frozen_methods() {
        assert_eq!(
            provider_methods("createRestProvider"),
            REST_PROVIDER_METHODS
        );
        assert_eq!(
            provider_methods("createWorkerProvider"),
            ENGINE_PROVIDER_METHODS
        );
        assert_eq!(
            provider_methods("createLocalProvider"),
            ENGINE_PROVIDER_METHODS
        );
    }

    /// The methods the object a provider factory returns defines, sorted.
    fn provider_methods(factory: &str) -> Vec<&'static str> {
        // Each factory is in a module of its own under `src/providers/`.
        let providers = [
            include_str!("../../../packages/opengrid/src/providers/worker.js"),
            include_str!("../../../packages/opengrid/src/providers/local.js"),
            include_str!("../../../packages/opengrid/src/providers/rest.js"),
            include_str!("../../../packages/opengrid/src/providers/pivot.js"),
            include_str!("../../../packages/opengrid/src/providers/hybrid.js"),
        ];
        let body = providers
            .iter()
            .find_map(|source| source.split(&format!("export function {factory}(")).nth(1))
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("a module under src/providers defines the factory");
        let mut methods: Vec<&str> = body
            .lines()
            // A method is a line at the object's indent that is a name and `(`;
            // `if (`, `return fetch(` and deeper lines are not.
            .filter_map(|line| {
                let line = line.strip_prefix("    ")?;
                let line = line.strip_prefix("async ").unwrap_or(line);
                let (name, _) = line.split_once('(')?;
                (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()))
                    .then_some(name)
            })
            .collect();
        methods.sort_unstable();
        methods
    }

    /// The loader exports what the freeze lists — no more, no fewer. An export
    /// is a promise (point 39), and one added without the list is a promise
    /// nobody decided to make.
    #[test]
    fn the_loader_exports_are_the_frozen_ones() {
        let loader = include_str!("../../../packages/opengrid/loader.js");
        // `exportRows` is `async`: a function all the same.
        fn function(line: &str) -> Option<&str> {
            line.strip_prefix("export function ")
                .or_else(|| line.strip_prefix("export async function "))
        }
        // `export { a, b } from "./src/…";` re-exports what the internal modules
        // in `src/` define; it names functions all the same, and is the only
        // other form.
        let reexported: Vec<&str> = loader
            .split("\nexport {")
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(list, _)| list))
            .flat_map(|list| {
                list.split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
            })
            .collect();
        let mut exported: Vec<&str> = loader
            .lines()
            .filter_map(function)
            .filter_map(|rest| rest.split('(').next())
            .collect();
        exported.extend(reexported);
        exported.sort_unstable();
        let mut frozen = LOADER_EXPORTS.to_vec();
        frozen.sort_unstable();
        assert_eq!(exported, frozen);
        assert!(
            !loader.lines().any(|line| line.starts_with("export ")
                && function(line).is_none()
                && !line.starts_with("export {")),
            "loader.js exports something other than a function"
        );
    }

    /// The parts list of the documentation is the frozen one — no more, no
    /// fewer. A documented part the element does not write is a promise it
    /// breaks the first time a page styles it.
    #[test]
    fn the_documented_parts_are_the_frozen_parts() {
        let docs = include_str!("../../../docs/api.md");
        let list = docs
            .split("**Parts:**")
            .nth(1)
            .and_then(|rest| rest.split("\n\n").next())
            .expect("docs/api.md has a **Parts:** paragraph");
        let mut documented: Vec<String> = list
            .split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        documented.sort_unstable();
        assert_eq!(documented, parts());
    }

    /// The server's codes in the freeze are the wire's `ErrorCode`, the same
    /// set in the same order. The variants are read from the enum's source —
    /// no host code can enumerate them — so a variant added to the wire
    /// without its place in the list fails here; and every listed name has to
    /// read as a variant and serialize back to itself, so a misspelt one fails
    /// too. The list is closed, and growing it is a wire-format change
    /// (issue #16 added `busy`).
    #[test]
    fn the_server_codes_are_the_wire_codes() {
        use opengrid_datasource::wire::ErrorCode;
        let wire = include_str!("../../opengrid-datasource/src/wire.rs");
        let body = wire
            .split("pub enum ErrorCode {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("wire.rs declares ErrorCode");
        // `UnknownSource,` → `unknown_source`, as `rename_all = "snake_case"`.
        let variants: Vec<String> = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with("//") && !line.starts_with('#'))
            .filter_map(|line| line.strip_suffix(','))
            .map(|name| {
                let mut snake = String::new();
                for (at, c) in name.chars().enumerate() {
                    if c.is_ascii_uppercase() && at > 0 {
                        snake.push('_');
                    }
                    snake.push(c.to_ascii_lowercase());
                }
                snake
            })
            .collect();
        assert_eq!(
            variants, SERVER_ERROR_CODES,
            "the wire's variants, in order"
        );
        for name in SERVER_ERROR_CODES {
            let code: ErrorCode = opengrid_json::from_str(&format!("\"{name}\""))
                .unwrap_or_else(|_| panic!("not a wire code: {name}"));
            assert_eq!(opengrid_json::to_string(&code), format!("\"{name}\""));
        }
    }

    /// `exportRows`' codes in the freeze are the ones loader.js gives — no
    /// more, no fewer — and none of them is a server's, so a page can tell
    /// where a failure came from by its code alone.
    #[test]
    fn the_export_codes_are_the_loaders() {
        // The loader and the modules it is made of: the codes are given where
        // the error is made, not only in `loader.js`.
        let sources = [
            include_str!("../../../packages/opengrid/loader.js"),
            include_str!("../../../packages/opengrid/src/schema.js"),
            include_str!("../../../packages/opengrid/src/wasm.js"),
            include_str!("../../../packages/opengrid/src/connect.js"),
            include_str!("../../../packages/opengrid/src/export.js"),
            include_str!("../../../packages/opengrid/src/pack.js"),
            include_str!("../../../packages/opengrid/src/providers/worker.js"),
            include_str!("../../../packages/opengrid/src/providers/local.js"),
            include_str!("../../../packages/opengrid/src/providers/rest.js"),
            include_str!("../../../packages/opengrid/src/providers/pivot.js"),
            include_str!("../../../packages/opengrid/src/providers/hybrid.js"),
        ];
        let mut given: Vec<&str> = sources
            .iter()
            .flat_map(|source| source.split("coded(").skip(1))
            .filter_map(|rest| {
                // A call, `coded(\n      "too_many_rows",`, not the definition.
                let rest = rest.trim_start().strip_prefix('"')?;
                rest.split_once('"').map(|(code, _)| code)
            })
            .collect();
        given.sort_unstable();
        given.dedup();
        let mut frozen = EXPORT_ERROR_CODES.to_vec();
        frozen.sort_unstable();
        assert_eq!(given, frozen);
        for code in EXPORT_ERROR_CODES {
            assert!(!SERVER_ERROR_CODES.contains(&code), "{code} is a server's");
        }
    }

    /// `ErrorCode` in loader.d.ts is the whole list, both halves, in their
    /// order: a page in TypeScript switches over that union, and a code
    /// missing from it would be one its `switch` cannot name.
    #[test]
    fn the_typed_codes_are_the_frozen_codes() {
        let types = include_str!("../../../packages/opengrid/loader.d.ts");
        let union = types
            .split("export type ErrorCode =")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .expect("loader.d.ts declares ErrorCode");
        let typed: Vec<&str> = union.split('"').skip(1).step_by(2).collect();
        let frozen: Vec<&str> = SERVER_ERROR_CODES
            .iter()
            .chain(EXPORT_ERROR_CODES.iter())
            .copied()
            .collect();
        assert_eq!(typed, frozen);
    }
}
