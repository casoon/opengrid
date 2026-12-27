//! The grid's runtime state: what a host keeps between frames, the registry that finds it, and the host attributes it reads.

use super::*;

/// The viewport, the pool and the scroll position.
pub(super) struct ScrollRuntime {
    /// The scrollable viewport element (cached for scroll math).
    pub(super) viewport: Option<Element>,
    /// The resolved pixel height of one logical row (`--og-row-height`).
    ///
    /// Resolved per host from the computed style, so multiple grids can differ;
    /// the portable window math is parameterised by it.
    pub(super) row_height: u64,
    /// Current slot → logical row assignment of the pool.
    pub(super) slots: Vec<Option<u64>>,
    /// Window offset a coalesced scroll asked for, if any.
    pub(super) pending_offset: Option<u64>,
    /// Whether a scroll query is scheduled for the next animation frame.
    pub(super) raf_pending: bool,
    /// How far the viewport is scrolled sideways, as of its last scroll event:
    /// where it stood before a browser scrolled to a pinned cell's place in
    /// the row ([`focus_cell`]).
    pub(super) scroll_left: i32,
    /// The viewport's scroll offset, as the reader left it. A browser forgets
    /// the offset of an element that leaves the document, even for a move;
    /// this is what puts it back.
    pub(super) scroll_top: i32,
    /// How many pixels the rows sit higher than `row * row_height` while the
    /// result is taller than the sizer may be ([`grid::MAX_SIZER_PX`]); the
    /// virtual scroll position is `scroll_top + shift`. 0 otherwise.
    pub(super) shift: u64,
    /// Which of viewport (`true`) and filter row (`false`) was just scrolled
    /// to follow the other, and to where (issue #62). A scroll event from it
    /// at exactly that position is the echo; passing it back would pull the
    /// other to where it cannot go — the filter row reaches further than the
    /// rows, past its "Clear". Anywhere else, the reader moved it.
    pub(super) scroll_echo: Option<(bool, i32)>,
}

/// The filter and the sort keys a page belongs to.
type Paged = (Option<FilterExpr>, Vec<(String, &'static str)>);

/// What a query is asked and answered with: the generation, the page, the types learned.
pub(super) struct QueryRuntime {
    /// The 0-based page, while `page-size` is set.
    pub(super) page: u64,
    /// The filter and the sort `page` is a page of: under others it means nothing.
    pub(super) paged: Option<Paged>,
    /// Bumped per query; a result from an older generation is discarded.
    pub(super) generation: u64,
    /// A focus request that a newer query superseded. The answer that does land
    /// carries it, or nobody would have the focus (issue #223).
    pub(super) pending_focus: bool,
    /// Queries asked for the rows or groups shown now (issue #33); the footer
    /// adds the facets' to it.
    pub(super) queries: usize,
    /// The free text the search field applied, or empty.
    pub(super) search_text: String,
    /// The nested filter (issue #324): the one tree of conditions joined by
    /// `and` and `or`, in the wire form — written by the search expression
    /// and by the builder, and-ed onto the filter row's. A rebuild keeps it,
    /// like the facets.
    pub(super) nested: Option<FilterExpr>,
    /// Every column a result has typed, by name. Kept across
    /// rebuilds — a view, a shown column — so a filter meets its real type;
    /// forgotten when the `datasource` changes.
    pub(super) known: std::collections::BTreeMap<String, opengrid_types::Field>,
    /// The fields the source's own schema says are derived (issue #528) — what
    /// a result's schema never says. Asked of the provider once per
    /// `datasource`; forgotten with it.
    pub(super) derived: std::collections::BTreeSet<String>,
    /// Which ask for the source's schema is the latest: an older answer is dropped.
    pub(super) describing: u64,
    /// A view's filter was typed before its columns' types were known; the
    /// next data query asks for the schema first.
    pub(super) retype_filter: bool,
    /// Set once the types for the page's collation were asked for: the query
    /// that follows goes out as it is, even when a sort key's column was not
    /// in the probe's result, so it cannot probe again (issue #650).
    pub(super) collation_probed: bool,
    /// The source was replaced (issue #182) and the next result is the new
    /// one: the key of the focused record, if it had one. The pinned slot would
    /// keep showing the old row, so the result drops the pin and the focus
    /// follows the record.
    pub(super) replaced: Option<Option<Value>>,
    /// Bumped by every result of the whole query (not by a scroll's window): a
    /// paste prepared against an earlier one lands on other rows (issue #228).
    pub(super) epoch: u64,
}

/// The selection by key, a view's selection waiting for its source, and the block of cells.
pub(super) struct SelectionRuntime {
    /// The selection while grouped (issue #322): records by `row-key`. The
    /// state shows it at the positions the records sit at in the window.
    pub(super) picked: grouping::Picked,
    /// A view's selection, until the source has said which of its keys name
    /// a record (issue #322).
    pub(super) restore: Option<Restore>,
    /// What the check of a view's selection found — keys that name no record,
    /// or that it failed — to be said with the result that follows.
    pub(super) restore_said: Option<String>,
    /// Bumped by every view applied: an older view's check is void.
    pub(super) view_round: u64,
    /// The block of cells marked by `Shift`+arrows or the pointer (issue #327).
    pub(super) range: Option<opengrid_grid::CellRange>,
    /// Where a drag with the pointer started, while the button is down.
    pub(super) drag_from: Option<CellRef>,
}

/// Grouping and the tree: what is open, and what the loaded levels were asked under.
pub(super) struct OutlineRuntime {
    /// The grouping, while `group-by` is set and valid.
    pub(super) grouping: Option<Grouping>,
    /// The filter the loaded groups were counted under — a different one means
    /// the counts are stale and the group query has to run again.
    pub(super) groups_filter: Option<Option<FilterExpr>>,
    /// The tree, while `tree` is set and allowed.
    pub(super) tree: Option<Tree>,
    /// The filter and order the loaded levels were asked under: another one
    /// makes them stale.
    pub(super) tree_asked: Option<String>,
    /// The reader's choice of aggregate per column, from the view.
    /// Leads over what `set_columns` configured.
    pub(super) aggregate_choice: std::collections::BTreeMap<String, presentation::Summary>,
}

/// The facets: the reader's picks, the values they list and their counts.
pub(super) struct FacetRuntime {
    /// The reader's facet selections, by column.
    pub(super) facets: Vec<(String, crate::facets::Selection)>,
    /// Each list facet's values without any filter — what the facet lists.
    pub(super) facet_domain: std::collections::BTreeMap<String, Vec<grouping::Group>>,
    /// The facets with more values than the source sends. What they list is the
    /// values under the other filters, once those come whole.
    pub(super) facet_partial: std::collections::BTreeSet<String>,
    /// The facets even those did not come whole for: how many values there are
    /// and how many came. Nothing is listed.
    pub(super) facet_cut_off: std::collections::BTreeMap<String, (u64, u64)>,
    /// The counts under every filter but the facet's own, by key.
    pub(super) facet_counts:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, u64>>,
    /// Queries the last count round took — what a facet costs (F4).
    pub(super) facet_queries: usize,
    /// Bumped per count round; an older round's answers are dropped.
    pub(super) facet_generation: u64,
}

/// Editing and the pointer: a paste shown, the finding said, a press or a tap.
pub(super) struct EditRuntime {
    /// A paste shown and not yet applied (issue #184).
    pub(super) paste: Option<paste::Pending>,
    /// The finding the live region has said for the cell being edited, so it is
    /// said once (issue #188).
    pub(super) validation_said: Option<String>,
    /// A finger or pen on a cell, until it lifts (issue #524).
    pub(super) press: Option<pointer::Press>,
    /// A tap that ended where it began, for the `click` that follows.
    pub(super) tap: Option<pointer::Tap>,
    /// The cell whose menu a long-press opened as the finger lifted, for the
    /// `click` that may follow and light-dismiss it (issue #655).
    pub(super) long_press_menu: Option<CellRef>,
    /// Bumped by every `set_cell_templates`: a cell drawn under another round
    /// is drawn again (issue #317).
    pub(super) templates_round: u64,
}

/// The detail panels under rows.
pub(super) struct PanelRuntime {
    /// The rows whose detail panel is open, by row (issue #318).
    pub(super) details: Vec<detail::Opened>,
    /// Whether the last frame drew with panels open.
    pub(super) panels_shown: bool,
    /// Keys of open panels a restored view asked for, opened as their rows load.
    pub(super) detail_wanted: Vec<opengrid_json::Json>,
    /// The nodes the page built for open panels, by key, so a panel scrolled
    /// out of view and back is the same node.
    pub(super) detail_nodes: Vec<(String, JsValue)>,
}

/// How the grid looks and orients itself: decoration, pins, presets, the filter row.
pub(super) struct LookRuntime {
    /// Whether the filter row shows. Part of the view; on unless
    /// the reader or a view turned it off.
    pub(super) filter_row: bool,
    /// The pinned columns take more than their share of the width and scroll
    /// with the others (issue #316) — and whether that still has to be said.
    pub(super) pins_released: bool,
    pub(super) release_unsaid: bool,
    /// The types and markers [`fix_operator_choices`] and [`fix_presentation`]
    /// last wrote into the skeleton. They belong to a result (the types arrive
    /// with it) and to the pool's cells, which exist from the skeleton on, so a
    /// frame that finds the same ones writes nothing; a new skeleton clears it.
    pub(super) decorated: Option<Decorated>,
    /// A range's sums from the source and the scroll gesture (issue #525).
    pub(super) orientation: orientation::Orientation,
    /// The page's presets and the one chosen (issue #532): part of the view.
    pub(super) presets: opengrid_grid::presets::Presets,
    /// What the presets' counts are, where the page asked for them.
    pub(super) preset_counts: presets::Counts,
}

/// The per-host interactive state.
///
/// `active` is the cell with the roving tabindex — a header cell or a logical
/// data cell; a data cell is mirrored into the [`GridState`] focus so the state
/// machine stays the owner of the logical focus.
///
/// The rest is grouped by what it serves: the scroll position, the query, the
/// selection, grouping and the tree, the facets, editing, the detail panels and
/// the look. A module takes the group it needs.
pub(super) struct GridRuntime {
    pub(super) state: GridState,
    pub(super) active: ActiveCell,
    /// The stable node ids of the one-time skeleton, if it was built.
    pub(super) view: Option<GridNodes>,
    /// The DOM that created `view`'s nodes; kept so later frames patch them.
    pub(super) dom: Option<Dom<WebRenderer>>,
    /// The viewport, the pool and the scroll position.
    pub(super) scroll: ScrollRuntime,
    /// What a query is asked and answered with: the generation, the page, the types learned.
    pub(super) query: QueryRuntime,
    /// The selection by key, a view's selection waiting for its source, and the block of cells.
    pub(super) selection: SelectionRuntime,
    /// Grouping and the tree: what is open, and what the loaded levels were asked under.
    pub(super) outline: OutlineRuntime,
    /// The facets: the reader's picks, the values they list and their counts.
    pub(super) facet: FacetRuntime,
    /// Editing and the pointer: a paste shown, the finding said, a press or a tap.
    pub(super) edit: EditRuntime,
    /// The detail panels under rows.
    pub(super) panel: PanelRuntime,
    /// How the grid looks and orients itself: decoration, pins, presets, the filter row.
    pub(super) look: LookRuntime,
}

impl GridRuntime {
    /// Moves the active cell and keeps [`GridState`]'s focus in step.
    pub(super) fn set_active(&mut self, active: ActiveCell) {
        self.active = active;
        self.state.set_focus(active.data());
    }

    /// Lets go of what was read from the source and is not asked for with every
    /// query: the rows changed, or another source stands behind the grid. The
    /// one place that knows what that is (issue #722).
    pub(super) fn forget_source(&mut self) {
        // The next answer has them, and they would stand there twice.
        self.state.added_mut().drop_saved();
        // The groups and their aggregates, a tree's levels.
        self.outline.groups_filter = None;
        if let Some(grouping) = self.outline.grouping.as_mut() {
            grouping.invalidate();
        }
        if let Some(tree) = self.outline.tree.as_mut() {
            tree.invalidate();
        }
        self.outline.tree_asked = None;
        // The values a facet lists and their counts.
        self.facet.facet_domain.clear();
        self.facet.facet_counts.clear();
    }
}

/// Forgets the runtime of a collected host.
fn release(id: u32) {
    RUNTIMES.with(|runtimes| runtimes.borrow_mut().remove(&id));
}

/// The runtime attached to `host`, if any.
pub(super) fn runtime(host: &HtmlElement) -> Option<Rc<RefCell<GridRuntime>>> {
    let id = host::existing_id(host)?;
    RUNTIMES.with(|runtimes| runtimes.borrow().get(&id).cloned())
}

/// Stores `runtime` under the host's id.
fn attach_runtime(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    host::on_release(release);
    let id = host::id(host);
    RUNTIMES.with(|runtimes| runtimes.borrow_mut().insert(id, Rc::clone(runtime)));
}

/// Creates the runtime from the host attributes if it does not exist yet.
pub(super) fn runtime_or_init(host: &HtmlElement) -> Rc<RefCell<GridRuntime>> {
    if let Some(runtime) = runtime(host) {
        return runtime;
    }
    let runtime = Rc::new(RefCell::new(fresh_runtime(host, &Default::default())));
    attach_runtime(host, &runtime);
    runtime
}

/// A fresh runtime: display schema from `columns`, window at offset 0 and the
/// top-left header cell active.
fn fresh_runtime(
    host: &HtmlElement,
    known: &std::collections::BTreeMap<String, opengrid_types::Field>,
) -> GridRuntime {
    // Narrow or not decides where the narrow pins stand (issue #525), and so
    // the order the first query asks for.
    if let Some(narrow) = column_ops::narrow_now(host) {
        presentation::set_narrow(host, narrow);
    }
    let columns = columns_of(host);
    let pool = pool_of(host);
    let row_height = resolve_row_height(host);
    let mut state = GridState::new(grid::known_schema(&columns, known));
    state.set_row_key(row_key_of(host));
    state.set_window(Window::new(0, pool));
    // Paging needs a total order (rule S6), so the grid starts sorted by its
    // first column; the header shows it as `aria-sort="ascending"`.
    state.ensure_sorted();
    GridRuntime {
        state,
        active: ActiveCell::Header { col: 0 },
        view: None,
        dom: None,
        scroll: ScrollRuntime {
            viewport: None,
            row_height,
            slots: vec![None; pool as usize],
            pending_offset: None,
            raf_pending: false,
            scroll_top: 0,
            scroll_left: 0,
            shift: 0,
            scroll_echo: None,
        },
        query: QueryRuntime {
            page: 0,
            paged: None,
            generation: 0,
            pending_focus: false,
            queries: 0,
            epoch: 0,
            search_text: String::new(),
            nested: None,
            known: known.clone(),
            derived: std::collections::BTreeSet::new(),
            describing: 0,
            retype_filter: false,
            collation_probed: false,
            replaced: None,
        },
        selection: SelectionRuntime {
            picked: Default::default(),
            restore: None,
            restore_said: None,
            view_round: 0,
            range: None,
            drag_from: None,
        },
        outline: OutlineRuntime {
            grouping: grouping_of(host).ok().flatten(),
            groups_filter: None,
            tree: tree_of(host).ok().flatten(),
            tree_asked: None,
            aggregate_choice: Default::default(),
        },
        facet: FacetRuntime {
            facets: Vec::new(),
            facet_domain: Default::default(),
            facet_partial: Default::default(),
            facet_cut_off: Default::default(),
            facet_counts: Default::default(),
            facet_queries: 0,
            facet_generation: 0,
        },
        edit: EditRuntime {
            paste: None,
            validation_said: None,
            templates_round: 0,
            press: None,
            tap: None,
            long_press_menu: None,
        },
        panel: PanelRuntime {
            details: Vec::new(),
            panels_shown: false,
            detail_wanted: Vec::new(),
            detail_nodes: Vec::new(),
        },
        look: LookRuntime {
            decorated: None,
            pins_released: false,
            release_unsaid: false,
            orientation: Default::default(),
            presets: Default::default(),
            preset_counts: Default::default(),
            filter_row: true,
        },
    }
}

/// What each column says about editing (issue #523). Marks are drawn only
/// where the grid edits at all: not under `edit-locked` (which says so once),
/// not in a tree, not grouped without a `row-key`. A list column with nothing
/// to pick from opens no editor, so it is not drawn as one to edit.
pub(super) fn column_edits(
    host: &HtmlElement,
    schema: &opengrid_types::Schema,
    styles: &presentation::ColumnStyles,
    locked: bool,
) -> Vec<ColumnEdit> {
    let edits = !locked && !is_tree(host) && (!is_grouped(host) || has_row_key(host));
    schema
        .fields()
        .iter()
        .enumerate()
        .map(|(col, field)| {
            let pickless = field.data_type.is_list() && !combo::has_choices(host, col, None);
            ColumnEdit::of(
                readonly_column(host, field),
                styles.editable(field.name.as_str()) && !pickless,
                edits,
            )
        })
        .collect()
}

/// The `row-key` field, if the attribute names a valid one.
pub(super) fn row_key_of(host: &HtmlElement) -> Option<opengrid_types::FieldName> {
    host.get_attribute(grid::ROW_KEY_ATTRIBUTE)
        .and_then(|name| opengrid_types::FieldName::new(name.trim()).ok())
}

/// The `row-muted` field, if the attribute names a valid one (issue #534).
pub(super) fn row_muted_of(host: &HtmlElement) -> Option<opengrid_types::FieldName> {
    host.get_attribute(grid::ROW_MUTED_ATTRIBUTE)
        .and_then(|name| opengrid_types::FieldName::new(name.trim()).ok())
}

/// Whether the host pages: a `page-size` that reads as a size. `page-size="0"`
/// or a word is no paging, so it refuses nothing (issue #233).
pub(super) fn is_paging(host: &HtmlElement) -> bool {
    grid::parse_page_size(host.get_attribute(PAGE_SIZE_ATTRIBUTE).as_deref()).is_some()
}

/// Whether the host names its records: a `row-key` that is a field name.
pub(super) fn has_row_key(host: &HtmlElement) -> bool {
    row_key_of(host).is_some()
}

/// Reads the host's computed style (the shadow stylesheet seeds the property
/// with the default, a document/inline rule on the host overrides it and the
/// value inherits into the shadow tree) and parses a `<number>px` value. An
/// absent or invalid value falls back to [`grid::DEFAULT_ROW_HEIGHT`].
pub(super) fn resolve_row_height(host: &HtmlElement) -> u64 {
    let raw = web_sys::window()
        .and_then(|window| window.get_computed_style(host).ok().flatten())
        .and_then(|style| style.get_property_value(ROW_HEIGHT_PROPERTY).ok())
        .unwrap_or_default();
    grid::parse_row_height(&raw)
}

/// Resets the runtime after a data attribute changed and drops the skeleton.
pub(super) fn reset_runtime(host: &HtmlElement) {
    if let Some(runtime) = runtime(host) {
        let known = runtime.borrow().query.known.clone();
        let mut fresh = fresh_runtime(host, &known);
        let mut runtime = runtime.borrow_mut();
        // What the page said about cells names records, and a rebuild keeps
        // the records (issue #153).
        fresh.state.restore_saves(runtime.state.take_saves());
        // The rows the reader added and the history are the same: they wait
        // for the page, and a column moving is not their end (issue #226). A
        // tree or a grouping has no end to add after (see `sync_add_row`).
        let edits = runtime.state.take_edits();
        if fresh.outline.tree.is_none() && fresh.outline.grouping.is_none() {
            fresh.state.restore_edits(edits);
        }
        fresh.state.set_row_key(row_key_of(host));
        // A key outside the columns is in no display schema: its type, told by
        // an earlier result, lets the view's selection be checked before the
        // rebuild's first result (issue #529).
        if fresh.outline.tree.is_none()
            && let Some(field) = row_key_of(host)
                .filter(|_| row_key_hidden(host))
                .and_then(|key| known.get(key.as_str()))
        {
            fresh.state.hold_row_key_type(field.data_type);
        }
        runtime.state = fresh.state;
        runtime.set_active(fresh.active);
        runtime.view = None;
        runtime.dom = None;
        runtime.scroll.viewport = None;
        runtime.scroll.slots = fresh.scroll.slots;
        runtime.scroll.pending_offset = None;
        runtime.scroll.raf_pending = false;
        runtime.scroll.scroll_top = 0;
        runtime.scroll.scroll_left = 0;
        runtime.scroll.shift = 0;
        // The preview went with the DOM (`clear_root`); what it would apply
        // names cells of a layout that is gone.
        runtime.edit.paste = None;
        runtime.selection.range = None;
        runtime.query.epoch += 1;
        // A rebuild (columns, texts, presentation) is not a reason to close
        // every group the reader opened: the same grouping keeps its expanded
        // set, and only its counts are asked for again.
        let keep = matches!(
            (&runtime.outline.grouping, &fresh.outline.grouping),
            (Some(old), Some(new)) if old.by() == new.by()
        );
        if keep {
            if let Some(grouping) = runtime.outline.grouping.as_mut() {
                grouping.invalidate();
            }
        } else {
            runtime.outline.grouping = fresh.outline.grouping;
        }
        runtime.outline.groups_filter = None;
        // A tree the same way: the same key and parent keep what is open.
        let keep = matches!(
            (&runtime.outline.tree, &fresh.outline.tree),
            (Some(old), Some(new)) if old.key() == new.key() && old.parent() == new.parent()
        );
        if keep {
            if let Some(tree) = runtime.outline.tree.as_mut() {
                tree.invalidate();
            }
        } else {
            runtime.outline.tree = fresh.outline.tree;
        }
        runtime.outline.tree_asked = None;
        // `filter_row` and `aggregate_choice` are the reader's, not the
        // skeleton's: a rebuild keeps them, like it keeps the column layout.
    }
}
