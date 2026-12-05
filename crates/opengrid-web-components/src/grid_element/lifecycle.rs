//! The element's life: connecting and disconnecting, attribute changes, the skeleton and the frame.

use super::*;

/// Renders the skeleton, installs the listeners and runs the first query — or,
/// for a grid that comes back, puts it back as the reader left it.
///
/// Coming back is a move within the page (disconnect and connect in one task)
/// or a return from a cache like Vue's `<KeepAlive>`, after the grid let go of
/// its DOM (see [`on_disconnected`]). Neither is a new result: the state still
/// holds the rows, so the grid redraws and asks nothing — unless the new place
/// gives it a different row height, which changes the window it needs.
pub(super) fn on_connected(host: HtmlElement) {
    let Ok(root) = attach_open_shadow_root(&host) else {
        return;
    };
    let returning = runtime(&host).is_some();
    let runtime = runtime_or_init(&host);
    let height = resolve_row_height(&host);

    if !returning {
        adopt_sheets(&root);
        add_listeners(&root);
        // A provider that replaced the source this grid shows (issue #182).
        let replaced = Closure::<dyn FnMut(Event)>::new(on_source_replaced).into_js_value();
        let _ = host.add_event_listener_with_callback(
            crate::grid_element_events::SOURCE_REPLACED_EVENT,
            replaced.unchecked_ref(),
        );
        // A provider that says the source changed (issue #328).
        let changed = Closure::<dyn FnMut(Event)>::new(live::on_changed).into_js_value();
        let _ = host.add_event_listener_with_callback(
            crate::grid_element_events::SOURCE_CHANGED_EVENT,
            changed.unchecked_ref(),
        );
        runtime.borrow_mut().scroll.row_height = height;
        // A `group-by` in the markup is read before anything else happens; one
        // the grid refuses is said with the first result, and it runs ungrouped.
        announce_refusals(&host, &runtime);
        // What `set_presets` was given before the grid existed (issue #532).
        presets::adopt(&host, &runtime);
        ensure_skeleton(&host);
        render(&host, false);
        run_query(&host, QueryKind::Data, false);
        return;
    }

    let resized = {
        let mut borrowed = runtime.borrow_mut();
        let resized = borrowed.scroll.row_height != height;
        borrowed.scroll.row_height = height;
        resized
    };
    let refetch = runtime.borrow().view.is_none() && follow_active_row(&host, &runtime);
    if resized {
        // The same pixel offset is a different row now; the window follows
        // it, so the scroll event after the restore finds it in place.
        window_from_scroll(&runtime);
    }
    // Drawn first: a fresh skeleton gets its scroll height from the frame, and
    // an offset set before that is clamped to nothing.
    render(&host, false);
    restore_scroll(&runtime);
    if resized {
        run_query(&host, QueryKind::Data, false);
    } else if refetch {
        run_query(&host, QueryKind::Window, false);
    }
}

/// The source this grid shows was replaced: the same query runs again over the
/// new rows, and the view — sort, filter, focus — stays (issue #182).
fn on_source_replaced(event: Event) {
    let Some(host) = event
        .current_target()
        .and_then(|target| target.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    if let Some(runtime) = runtime(&host) {
        let focused_in_grid = host
            .shadow_root()
            .and_then(|root| root.active_element())
            .is_some_and(|element| element.tag_name().eq_ignore_ascii_case("td"));
        let selection_dropped;
        let keys_dropped;
        {
            let mut runtime = runtime.borrow_mut();
            let key = runtime
                .active
                .row()
                .and_then(|row| runtime.state.row_key(row).cloned());
            runtime.query.replaced = Some(key);
            runtime.state.added_mut().drop_saved();
            // What the reader did was on the source that is replaced.
            runtime.state.history_mut().clear();
            // A selection names positions, and other records sit in them now.
            selection_dropped = !runtime.state.invalidate_selection().is_empty();
            // One by key goes the same way (issue #322): whether its records
            // are in the new source is not known, and the rule is one.
            keys_dropped = runtime.selection.picked.clear();
            if keys_dropped {
                runtime.state.note_selection_dropped();
            }
            // The aggregates of a group come from the fresh rows too.
            runtime.outline.groups_filter = None;
            if let Some(grouping) = runtime.outline.grouping.as_mut() {
                grouping.invalidate();
            }
            // The levels of a tree are the old source's: without this the
            // query finds them loaded and asks for nothing.
            if let Some(tree) = runtime.outline.tree.as_mut() {
                tree.invalidate();
            }
            runtime.outline.tree_asked = None;
            // So are the values a facet lists and their counts.
            runtime.facet.facet_domain.clear();
            runtime.facet.facet_counts.clear();
        }
        if keys_dropped {
            dispatch_keys(&host, &[]);
        } else if selection_dropped {
            announce_if_cleared(&host, &runtime);
        }
        start_following(&host, focused_in_grid);
        return;
    }
    start(&host);
}

/// [`start`], and the focus goes back to the active cell once the result lands.
pub(super) fn start_following(host: &HtmlElement, focus: bool) {
    if let Some(runtime) = runtime(host) {
        runtime.borrow_mut().query.known.clear();
    }
    // The same source under new rows may have a new schema.
    editing::describe_source(host);
    ensure_skeleton(host);
    render(host, false);
    run_query(host, QueryKind::Data, focus);
}

/// The new rows are in: the pin is dropped and the active cell follows the
/// record it stood on, or stays at its place where the record is gone.
pub(super) fn follow_replaced(runtime: &mut GridRuntime, key: Option<Value>) {
    runtime
        .scroll
        .slots
        .iter_mut()
        .for_each(|slot| *slot = None);
    let Some(row) = runtime.active.row() else {
        return;
    };
    let total = runtime.state.row_count();
    let found = key.and_then(|key| runtime.state.row_of_key(&key));
    let row = found.unwrap_or(row.min(total.saturating_sub(1)));
    let active = match runtime.active {
        ActiveCell::Data(cell) if total > 0 => ActiveCell::Data(CellRef::new(row, cell.col)),
        ActiveCell::Select { .. } if total > 0 => ActiveCell::Select { row },
        _ => ActiveCell::Header { col: 0 },
    };
    runtime.set_active(active);
}

/// The empty row at the end is there while `add-row` is set and the grid
/// shows plain rows: a group header or a tree node has no end to add after, and
/// a page is not the end of the list (issue #183).
pub(super) fn sync_add_row(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    let on = host.has_attribute(grid::ADD_ROW_ATTRIBUTE)
        && !edit_locked(host)
        && !is_paging(host)
        && !host.has_attribute(grid::TREE_ATTRIBUTE)
        && runtime.borrow().outline.grouping.is_none();
    let mut borrowed = runtime.borrow_mut();
    if borrowed.state.added().enabled() != on {
        borrowed.state.set_add_row(on);
    }
}

/// Lets go of the DOM once the grid has really left the document (point 74).
///
/// Not at once: a move disconnects and reconnects in the same task, and must
/// not cost a rebuild. After that, the grid drops every reference it holds into
/// its shadow tree. A reference from WASM is a root the garbage collector
/// cannot see through; as long as one exists, a grid removed for good would be
/// kept alive for ever, and with it its rows and whatever the page handed it.
/// The shadow tree itself stays — it is the host's, and it still holds what
/// the reader typed into the filter row, which [`ensure_skeleton`] carries
/// into a fresh skeleton if the grid comes back.
pub(super) fn on_disconnected(host: HtmlElement) {
    park_later(&host);
}

/// Parks `host` once the current script and its microtasks are through, if it
/// is still out of the document by then. A framework that removes and inserts
/// further apart pays a rebuild — correct, only dearer.
fn park_later(host: &HtmlElement) {
    let host = host.clone();
    spawn_local(async move {
        let _ = JsFuture::from(js_sys::Promise::resolve(&JsValue::UNDEFINED)).await;
        if host.is_connected() {
            return;
        }
        if let Some(runtime) = runtime(&host) {
            let mut runtime = runtime.borrow_mut();
            runtime.view = None;
            runtime.dom = None;
            runtime.scroll.viewport = None;
        }
    });
}

/// Rebuilds the grid after its texts changed (point 48).
///
/// The labels of the filter row and the operator names sit in the one-time
/// skeleton, so new texts mean a new skeleton — and a rebuild that only kept the
/// *model* would leave the user somewhere else entirely: the new filter row
/// would be empty while the query still filters, the new viewport would sit at
/// the top while the window is at row 500, and the focused cell would be gone
/// from the DOM. So everything the user can see is carried across: the grid
/// lets go of its skeleton the way a parked grid does, [`ensure_skeleton`]
/// carries the filter row and the search into the new one, the scroll offset is
/// restored once the frame gave the viewport its height, and the active cell
/// takes the focus back — if the grid had it.
pub(crate) fn retext(host: &HtmlElement) {
    if host.shadow_root().is_none() {
        return;
    }
    let Some(runtime) = runtime(host) else {
        return;
    };
    let had_focus = reskeleton(host, &runtime);
    run_query(host, QueryKind::Data, had_focus);
}

/// A new skeleton around the **same** state: the words or the markers of the
/// columns changed, not what is shown (points 48, 60, 88).
///
/// The grid lets go of its skeleton the way a parked grid does, and
/// [`ensure_skeleton`] carries the filter row and the search into the new one;
/// sort, filter, selection and the window stay in the state.
///
/// The focus comes back to the active cell only if it was in the grid, and the
/// answer says whether it was. Texts and a presentation arrive while a page
/// loads — a grid that took the focus then would take it from the page, and
/// a control of the page that sets them keeps the focus (the rule of
/// `set_view`).
pub(super) fn reskeleton(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) -> bool {
    let had_focus = host
        .shadow_root()
        .is_some_and(|root| root.active_element().is_some());
    {
        let mut runtime = runtime.borrow_mut();
        runtime.view = None;
        runtime.dom = None;
        runtime.scroll.viewport = None;
    }
    follow_active_row(host, runtime);
    render(host, false);
    restore_scroll(runtime);
    if had_focus {
        focus_active(host);
    }
    had_focus
}

/// Writes `entries` back into the filter row after a rebuild.
///
/// The counterpart of [`read_filter_entries`]: the state keeps the filter as an
/// expression, but the controls are what the user reads, and an empty row above
/// filtered data is a lie.
pub(super) fn write_filter_entries(root: &ShadowRoot, entries: &[FilterEntry]) {
    for (col, entry) in entries.iter().enumerate() {
        if let Some(operator) = OperatorControl::of(root, col) {
            // A column without a filter shows its type's default comparison,
            // not the entry's placeholder `eq` — "is" over a text column
            // that nobody filtered (issue #96).
            if grid::takes_value(entry.op.as_str()) && entry.value.trim().is_empty() {
                operator.reset();
            } else {
                operator.set_value(entry.op.as_str());
            }
        }
        if let Some(control) = ValueControl::of(root, col) {
            control.set_value(&entry.value);
        }
    }
}

/// Re-mirrors `label`, resets and re-queries on a data attribute change.
pub(super) fn on_attribute_changed(
    host: HtmlElement,
    name: String,
    _old_value: Option<String>,
    new_value: Option<String>,
) {
    match name.as_str() {
        LABEL_ATTRIBUTE => {
            if let Some(root) = host.shadow_root() {
                update_label(&root, new_value.as_deref());
            }
        }
        // A tree refuses `page-size`: either way round, it is asked again.
        PAGE_SIZE_ATTRIBUTE if host.has_attribute(grid::TREE_ATTRIBUTE) => retree(&host),
        grid::TREE_ATTRIBUTE | grid::TREE_KEY_ATTRIBUTE => retree(&host),
        // The field rides with the query when it is not a column: asked again,
        // and the same result moved, so what the reader has open stays (#534).
        grid::ROW_MUTED_ATTRIBUTE if host.has_attribute(grid::TREE_ATTRIBUTE) => retree(&host),
        grid::ROW_MUTED_ATTRIBUTE => run_query(&host, QueryKind::Window, false),
        grid::ADD_ROW_ATTRIBUTE => {
            render(&host, false);
            run_query(&host, QueryKind::Window, false);
        }
        // The attribute is the state: no event, no query. What the reader had
        // open is dropped unconfirmed, and the new row goes or comes back
        // (issue #494).
        grid::EDIT_LOCKED_ATTRIBUTE => edit_state_changed(&host, edit_locked(&host)),
        grid::ROW_KEY_ATTRIBUTE => {
            if let Some(runtime) = runtime(&host) {
                // Keys of another field name nothing, and positions do not
                // turn into keys (issue #322): the selection is dropped, and
                // said. A tree's is by `tree-key` and stays.
                let (had_keys, had_rows) = {
                    let mut borrowed = runtime.borrow_mut();
                    borrowed.state.set_row_key(row_key_of(&host));
                    let had_keys = borrowed.selection.picked.clear();
                    let had_rows =
                        borrowed.outline.tree.is_none() && !borrowed.state.selection().is_empty();
                    if had_keys || had_rows {
                        borrowed.state.set_selection(Vec::new());
                        borrowed
                            .state
                            .set_notice(texts(&host).selection_cleared.clone());
                    }
                    (had_keys, had_rows)
                };
                render(&host, false);
                if had_keys {
                    dispatch_keys(&host, &[]);
                } else if had_rows {
                    dispatch_selection(&host, &[]);
                }
            }
        }
        PAGE_SIZE_ATTRIBUTE => {
            // Switching between paging and scrolling changes what the window
            // means, so the grid starts at the first page either way.
            if let Some(runtime) = runtime(&host) {
                // The pool is part of the skeleton: one of another size is a
                // new skeleton around the same state, or the page is drawn in
                // the old pool — empty rows a reader counts, or a page cut
                // short (issue #539).
                let pool = pool_of(&host) as usize;
                let resized = {
                    let mut borrowed = runtime.borrow_mut();
                    borrowed.query.page = 0;
                    let resized = borrowed
                        .view
                        .as_ref()
                        .is_some_and(|view| view.pool() != pool);
                    if resized {
                        borrowed.view = None;
                        borrowed.dom = None;
                        borrowed.scroll.viewport = None;
                    }
                    resized
                };
                if resized {
                    render(&host, false);
                }
            }
            run_query(&host, QueryKind::Data, false);
        }
        grid::DENSITY_ATTRIBUTE => {
            // A density changes the row height, and the row height is the
            // virtualization contract: the sizer's height, every row's
            // `translateY` and the window the provider is asked for are all
            // derived from it. Resolving it once at connect is therefore not
            // enough — without this the sizer keeps the old total height and
            // the rows sit at offsets that no longer match their slots.
            if applying_view() {
                // `write_view` sets the density on its way to setting
                // everything else and owns the single query that follows.
                return;
            }
            let Some(runtime) = runtime(&host) else {
                return;
            };
            let height = resolve_row_height(&host);
            {
                let mut runtime = runtime.borrow_mut();
                if runtime.scroll.row_height == height {
                    return;
                }
                runtime.scroll.row_height = height;
            }
            // The viewport now holds a different number of rows, so the window
            // is re-asked for rather than re-drawn at the old size.
            sync_page_window(&host, &runtime);
            render(&host, false);
            run_query(&host, QueryKind::Data, false);
            dispatch_view(&host);
        }
        // The page's filter (issue #330): other rows exist, as after a filter
        // of the reader's — the first window, no selection, the facets' values
        // listed anew. It is not the reader's, so the view has not changed.
        // The page's collation (#391) is another order of the same rows, and
        // what holds for a new filter holds for it: the first window, and a
        // selection by position gone.
        grid::FILTER_ATTRIBUTE | grid::COLLATION_ATTRIBUTE => {
            let Some(runtime) = runtime(&host) else {
                return;
            };
            let pool = pool_of(&host);
            let selection_dropped;
            let keys_dropped;
            {
                let mut runtime = runtime.borrow_mut();
                runtime.query.page = 0;
                runtime.state.set_window(Window::new(0, pool));
                // A selection names positions, and other records sit in them now.
                selection_dropped = !runtime.state.invalidate_selection().is_empty();
                // One by key goes too (issue #322): the page's filter says
                // which records this grid has, as a replaced source does.
                keys_dropped = runtime.selection.picked.clear();
                if keys_dropped {
                    runtime.state.note_selection_dropped();
                }
                runtime.facet.facet_domain.clear();
                runtime.facet.facet_counts.clear();
            }
            if keys_dropped {
                dispatch_keys(&host, &[]);
            } else if selection_dropped {
                announce_if_cleared(&host, &runtime);
            }
            run_query(&host, QueryKind::Data, false);
        }
        // `write_view` sets it on its way and owns the single query after.
        grid::GROUP_BY_ATTRIBUTE if applying_view() => {}
        grid::GROUP_BY_ATTRIBUTE => regroup(&host),
        // The selection column is part of the one-time skeleton, so switching
        // it means a new skeleton — the same as changing the columns.
        grid::SELECTION_ATTRIBUTE
        | grid::COLUMN_MENU_ATTRIBUTE
        | grid::FILTER_BUILDER_ATTRIBUTE
        | grid::FILTER_CASE_SENSITIVE_ATTRIBUTE
        | grid::EDIT_TOGGLE_ATTRIBUTE
        | grid::TOOLBAR_ATTRIBUTE
        | grid::FACETS_ATTRIBUTE
        | grid::SEARCH_ATTRIBUTE
        | DATASOURCE_ATTRIBUTE
        | COLUMNS_ATTRIBUTE
        | WINDOW_SIZE_ATTRIBUTE
        | MODE_ATTRIBUTE => {
            let Some(root) = host.shadow_root() else {
                return;
            };
            // Another source: the types this grid learned belong to the old
            // one, and so do the records the page said something about.
            if name == DATASOURCE_ATTRIBUTE
                && let Some(runtime) = runtime(&host)
            {
                let mut runtime = runtime.borrow_mut();
                runtime.query.known.clear();
                runtime.query.derived.clear();
                runtime.state.take_saves();
                // The rows the reader added and what they did belong to it too,
                // and so do the values the facets list.
                let _ = runtime.state.take_edits();
                runtime.facet.facet_domain.clear();
                runtime.facet.facet_counts.clear();
            }
            if name == DATASOURCE_ATTRIBUTE {
                editing::describe_source(&host);
            }
            clear_root(&root);
            reset_runtime(&host);
            ensure_skeleton(&host);
            render(&host, false);
            run_query(&host, QueryKind::Data, false);
        }
        _ => {}
    }
}

/// Builds the one-time skeleton and stores its nodes and the DOM.
pub(super) fn ensure_skeleton(host: &HtmlElement) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some(runtime) = runtime(host) else {
        return;
    };
    if runtime.borrow().view.is_some() {
        return;
    }
    let Some(document) = host.owner_document() else {
        return;
    };
    // Children without a view: a skeleton the grid let go of — parked while
    // it was out of the document, or dropped for new texts. What the reader
    // typed lives in it (the filter row is where a view reads its filters
    // from), so it is carried into the new one.
    let carried = (root.child_element_count() > 0).then(|| {
        let entries = read_filter_entries(&root, &columns_of(host));
        let search = search_input(&root).map(|input| input.value());
        clear_root(&root);
        (entries, search)
    });
    let pool = pool_of(host) as usize;
    let label = host.get_attribute(LABEL_ATTRIBUTE);
    let schema = runtime.borrow().state.schema().clone();

    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    // The visibility group lists **every** declared column, the hidden ones
    // included — that is the way back (point 36).
    let declared: Vec<(String, bool)> = {
        let layout = columns::layout(host);
        let layout = layout.borrow();
        grid::parse_columns(host.get_attribute(COLUMNS_ATTRIBUTE).as_deref())
            .into_iter()
            .map(|name| {
                let visible = !layout.is_hidden(&name);
                (name, visible)
            })
            .collect()
    };
    let view = grid::build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: label.as_deref(),
            schema: &schema,
            pool,
            texts: &texts(host),
            declared: &declared,
            presentation: &presentation::styles(host),
            selection: shows_selection(host),
            column_menu: host.has_attribute(grid::COLUMN_MENU_ATTRIBUTE),
            toolbar: host.has_attribute(grid::TOOLBAR_ATTRIBUTE),
            filter_builder: host.has_attribute(grid::FILTER_BUILDER_ATTRIBUTE),
            case_sensitive: host.has_attribute(grid::FILTER_CASE_SENSITIVE_ATTRIBUTE),
            edit_toggle: host
                .has_attribute(grid::EDIT_TOGGLE_ATTRIBUTE)
                .then(|| !edit_locked(host)),
            facets: host.has_attribute(grid::FACETS_ATTRIBUTE),
            search: host.has_attribute(grid::SEARCH_ATTRIBUTE),
            actions: &actions_of(host),
            bands: &bands_of(host),
        },
    );
    let root_node: Node = root.clone().unchecked_into();
    let mut dom = Dom::new(WebRenderer::from_document(document), root_node);
    dom.apply_buffer(&buffer);
    let viewport = dom.node(view.viewport).clone().dyn_into::<Element>().ok();

    {
        let mut borrowed = runtime.borrow_mut();
        borrowed.scroll.slots = vec![None; pool];
        borrowed.scroll.viewport = viewport;
        borrowed.dom = Some(dom);
        borrowed.view = Some(view);
        borrowed.look.decorated = None;
    }
    // The reader's widths live on the header cells and survive the frames that
    // follow; a fresh skeleton has to get them back (point 36).
    apply_widths(host);
    // The page's own buttons in the toolbar (issue #531) belong to the
    // skeleton the way the reader's widths do.
    toolbar_items::fill(host);
    // The filter row follows the columns' widths as the table changes size
    // (issue #62); the observer fires once at once, which lines it up.
    observe_columns(&root);
    if let Some((entries, search)) = carried {
        write_filter_entries(&root, &entries);
        if let (Some(input), Some(search)) = (search_input(&root), search) {
            input.set_value(&search);
        }
    }
    // Built while out of the document — a page called into a parked grid, or a
    // result arrived after it left: let go again, or it is never collected.
    if !host.is_connected() {
        park_later(host);
    }
}

/// The search field, when the grid has one (point 67).
pub(super) fn search_input(root: &ShadowRoot) -> Option<HtmlInputElement> {
    root.query_selector("[part~=\"search-input\"]")
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<HtmlInputElement>().ok())
}

/// Computes the current window assignment and applies it as one patch list.
///
/// The focused slot is pinned (see [`grid::assign_pool`]); the function never
/// rebuilds the table. `focus_after` re-focuses the active cell once the frame
/// landed, so a keyboard-driven reload does not drop the focus.
pub(super) fn render(host: &HtmlElement, focus_after: bool) {
    // Nobody sees a grid out of the document, and drawing would only build a
    // skeleton to let go of again; it draws when it comes back (point 74).
    if !host.is_connected() {
        return;
    }
    ensure_skeleton(host);
    show_source(host);
    let Some(runtime) = runtime(host) else {
        return;
    };
    sync_add_row(host, &runtime);

    let paging = paging_of(host, &runtime);
    // Past the sizer's limit the rows are lifted by the shift, which cannot be
    // more than the rows are taller than the sizer (the result may have shrunk).
    let paging = {
        let mut borrowed = runtime.borrow_mut();
        let shift = match paging.size {
            None => borrowed
                .scroll
                .shift
                .min(grid::squeezed_px(paging.rows, borrowed.scroll.row_height)),
            Some(_) => 0,
        };
        borrowed.scroll.shift = shift;
        paging.shifted(shift)
    };
    let (sorts, slots, pinned_slot) = {
        let borrowed = runtime.borrow();
        let Some(view) = borrowed.view.as_ref() else {
            return;
        };
        let pool = view.pool();
        let total = borrowed.state.row_count();
        let window = borrowed.state.window();
        let rows = grid::window_rows(window.offset, total, pool as u64);
        let focus = borrowed.active.data().map(|cell| cell.row);
        // The pin keeps the focused row from being recycled out from under the
        // focus while **scrolling** (point 17). A page change replaces every
        // row, so there is nothing to protect — and pinning would leave the
        // focused slot showing the old page's cell (point 38).
        // The last panel closing moves the rows it pushed, the pinned one too.
        let pinned_slot = if paging.size.is_some()
            || (borrowed.panel.panels_shown && borrowed.panel.details.is_empty())
        {
            None
        } else {
            focus.and_then(|row| {
                borrowed
                    .scroll
                    .slots
                    .iter()
                    .position(|slot| *slot == Some(row))
            })
        };
        let slots = grid::assign_pool(&borrowed.scroll.slots, focus, &rows, pool, total);
        let sorts = borrowed.state.sort_keys();
        (sorts, slots, pinned_slot)
    };

    // The new row asks nothing of a column the reader cannot fill (#523).
    let assigned: Vec<usize> = {
        let schema = runtime.borrow().state.schema().clone();
        schema
            .fields()
            .iter()
            .enumerate()
            .filter(|(_, field)| readonly_column(host, field))
            .map(|(col, _)| col)
            .collect()
    };
    // The new row starts from the page's start values (issue #654).
    let starts: Vec<Value> = {
        let schema = runtime.borrow().state.schema().clone();
        let styles = presentation::styles(host);
        schema
            .fields()
            .iter()
            .map(|field| {
                styles
                    .get(field.name.as_str())
                    .and_then(|column| column.new_value.clone())
                    .unwrap_or(Value::Null)
            })
            .collect()
    };
    {
        let mut borrowed = runtime.borrow_mut();
        borrowed.scroll.slots = slots;
        borrowed.state.added_mut().set_assigned(assigned);
        borrowed.state.added_mut().set_starts(starts);
    }
    {
        let mut borrowed = runtime.borrow_mut();
        let borrowed = &mut *borrowed;
        let Some(view) = borrowed.view.as_ref() else {
            return;
        };
        let panels: Vec<(u64, u64)> = detail::panels(borrowed)
            .into_iter()
            .filter(|(row, _)| *row >= paging.base && *row < paging.base + paging.rows)
            .collect();
        borrowed.panel.panels_shown = !panels.is_empty();
        let mut buffer = PatchBuffer::new();
        grid::patch_grid(
            &mut buffer,
            view,
            &borrowed.state,
            &borrowed.scroll.slots,
            borrowed.active,
            &sorts,
            pinned_slot,
            borrowed.scroll.row_height,
            &texts(host),
            &formatter(host, borrowed.state.schema()),
            paging,
            borrowed.outline.grouping.as_ref(),
            borrowed.outline.tree.as_ref(),
            keyed(borrowed).then_some(&borrowed.selection.picked),
            &panels,
        );
        if let Some(dom) = borrowed.dom.as_mut() {
            dom.apply_buffer(&buffer);
        }
    }

    if let Some(root) = host.shadow_root() {
        let schema = runtime.borrow().state.schema().clone();
        let styles = presentation::styles(host);
        let locked = edit_locked(host);
        let edits = column_edits(host, &schema, &styles, locked);
        let decorated = Decorated::of(&schema, &styles, locked, edits.clone());
        if runtime.borrow().look.decorated.as_ref() != Some(&decorated) {
            fix_operator_choices(
                &root,
                &schema,
                &styles,
                host.has_attribute(grid::FILTER_CASE_SENSITIVE_ATTRIBUTE),
            );
            fix_presentation(&root, &schema, &styles, locked, &edits);
            // The grid says it, and its cells with it.
            if let Ok(Some(table)) = root.query_selector("table[role=\"grid\"]") {
                if locked {
                    let _ = table.set_attribute("aria-readonly", "true");
                } else {
                    let _ = table.remove_attribute("aria-readonly");
                }
            }
            runtime.borrow_mut().look.decorated = Some(decorated);
        }
    }
    sync_chrome(host);
    sync_descriptions(host);
    show_edit_hint(host);
    // The lists of list columns are chips, drawn over the text the frame wrote.
    if let Some(root) = host.shadow_root() {
        combo::draw_cells(host, &root);
        template::draw_cells(host, &root);
        detail::draw(host, &root);
    }

    range::paint(host);
    keep_pager_focus(host);
    if focus_after {
        focus_active(host);
    }
}
