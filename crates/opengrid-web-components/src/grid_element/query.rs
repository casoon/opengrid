//! Running a query and settling its answer: the generation counter, the probe, the answer and its report, and the loading and empty states.

use super::*;

/// Why a query runs — which decides whether it announces "loading".
///
/// A [`Window`](QueryKind::Window) query re-fetches rows of the *same* result
/// set: scrolling fires one per animation frame, and announcing each would turn
/// the polite live region into chatter while the user reads. Only a
/// [`Data`](QueryKind::Data) query — the first load, a sort, a filter, an
/// attribute change — changes what the result *is*, and that is worth
/// announcing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryKind {
    /// The result set changes: announce that the grid is loading.
    Data,
    /// Only the window moves: keep the current status.
    Window,
}

/// What a display list's result is settled as (issue #342).
///
/// A group or a node that opens or closes is asked for as a window, to keep
/// the status line quiet, yet it puts other rows at the positions: that is a
/// new result. A scroll or a key leaves the list as long as it was, and then
/// the result is the same rows moved — the focused row keeps its slot, as in
/// an ungrouped grid.
pub(super) fn settled_kind(asked: QueryKind, shown: u64, total: u64) -> QueryKind {
    if asked == QueryKind::Window && shown == total {
        QueryKind::Window
    } else {
        QueryKind::Data
    }
}

/// Builds the query from the runtime and the host attributes and runs it.
///
/// Returns without doing anything if there is no provider, no shadow root or no
/// columns — the "not ready yet" states, not errors; the status line stays at
/// "loading", which is what the grid is in fact waiting for. `focus` re-focuses
/// the active cell once the result landed, so a keyboard-driven re-render does
/// not drop the focus.
/// Puts the window on the current page, so the query asks for exactly it.
///
/// Paging and virtualizing are exclusive: while `page-size` is set the window
/// **is** the page, and nothing scrolls it.
pub(super) fn sync_page_window(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    let Some(size) = grid::parse_page_size(host.get_attribute(PAGE_SIZE_ATTRIBUTE).as_deref())
    else {
        return;
    };
    let mut borrowed = runtime.borrow_mut();
    let page = borrowed.query.page;
    borrowed.state.set_window(Window::new(page * size, size));
}

pub(crate) fn run_query(host: &HtmlElement, kind: QueryKind, focus: bool) {
    let Some(provider) = provider(host) else {
        return;
    };
    if host.shadow_root().is_none() {
        return;
    }
    let Some(source) = host.get_attribute(DATASOURCE_ATTRIBUTE) else {
        return;
    };
    let columns = columns_of(host);
    if columns.is_empty() {
        return;
    }
    let Some(grid_runtime) = runtime(host) else {
        return;
    };
    // A collation goes on text keys only, so the types of the keys come first
    // (issue #650).
    let probed = std::mem::take(&mut grid_runtime.borrow_mut().query.collation_probed);
    if !probed && facets::collation_needs_types(host, &grid_runtime.borrow()) {
        probe_types_then_query(host, &grid_runtime, kind, focus);
        return;
    }
    // A view's selection is checked against the source first (issue #322).
    if grid_runtime.borrow().selection.restore.is_some() {
        restore_then_query(host, &grid_runtime, kind, focus);
        return;
    }
    if grid_runtime.borrow().query.retype_filter {
        probe_then_query(host, &grid_runtime, kind, focus);
        return;
    }
    if grid_runtime.borrow().outline.grouping.is_some() {
        run_grouped(host, &grid_runtime, kind, focus);
        return;
    }
    if grid_runtime.borrow().outline.tree.is_some() {
        run_tree(host, &grid_runtime, kind, focus);
        return;
    }
    let page_size = grid::parse_page_size(host.get_attribute(PAGE_SIZE_ATTRIBUTE).as_deref());
    let pool = page_size.unwrap_or_else(|| pool_of(host));

    // Into a local first: in the `match` scrutinee the `borrow()` would live
    // for the whole expression, and the `borrow_mut()` in the error arm would
    // panic — a panic in an event handler is a silently dead key. (Found by
    // the facet test: an invalid bound said nothing at all.)
    let effective = effective_filter(host, &grid_runtime.borrow(), None);
    let filter = match effective {
        Ok(filter) => filter,
        Err(message) => {
            grid_runtime
                .borrow_mut()
                .state
                .set_status(GridStatus::Error(message));
            render(host, false);
            return;
        }
    };
    if let Some(size) = page_size {
        // Another filter or another order: page 3 of it has nothing to do with
        // the page 3 the reader was on.
        let mut runtime = grid_runtime.borrow_mut();
        let paged = Some((filter.clone(), runtime.state.sort_keys()));
        if runtime.query.paged != paged {
            if runtime.query.paged.is_some() {
                turn_to(&mut runtime, 0, size);
            }
            runtime.query.paged = paged;
        }
    }
    sync_page_window(host, &grid_runtime);
    let (sorts, offset, generation) = {
        let mut runtime = grid_runtime.borrow_mut();
        let generation = runtime.query.generation + 1;
        runtime.query.generation = generation;
        (
            runtime.state.sort_keys(),
            runtime.state.window().offset,
            generation,
        )
    };
    if kind == QueryKind::Data {
        grid_runtime
            .borrow_mut()
            .state
            .set_status(GridStatus::Loading);
        render(host, false);
    }

    let query = grid::query_json(
        &source,
        &select_of(host),
        &sorts,
        filter.as_ref(),
        offset,
        pool,
    );
    let query = collated(host, query);
    let mode = host.get_attribute(MODE_ATTRIBUTE).unwrap_or_default();
    let started = now();
    let promise = provider.execute(&query, &mode);
    let provider_kind = provider.kind();
    // One query for what is shown: a scroll or a new page replaces the rows.
    grid_runtime.borrow_mut().query.queries = 1;
    if kind == QueryKind::Data {
        refresh_facets(host);
        refresh_presets(host);
    }

    let host = host.clone();
    spawn_local(async move {
        let answered = JsFuture::from(promise).await;
        let outcome = measured(&host, provider_kind, started, answered);
        // The source has fewer rows than before, and the page is past the end:
        // its last page is what is left of it.
        if let (Some(size), Ok(result)) = (page_size, &outcome)
            && offset > 0
            && offset >= result.total_count
            && let Some(runtime) = runtime(&host)
            && runtime.borrow().query.generation == generation
        {
            let last = grid::Paging::count(result.total_count, size) - 1;
            turn_to(&mut runtime.borrow_mut(), last, size);
            return run_query(&host, kind, focus);
        }
        settle(&host, generation, outcome, focus, kind);
    });
}

/// Makes `page` the page shown; an active row keeps its place on it.
fn turn_to(runtime: &mut GridRuntime, page: u64, size: u64) {
    runtime.query.page = page;
    let active = runtime.active.in_row(|row| page * size + row % size);
    runtime.set_active(active);
}

/// Remembers the types a result brought.
pub(super) fn learn_types(runtime: &mut GridRuntime, schema: &opengrid_types::Schema) {
    for field in schema.fields() {
        runtime
            .query
            .known
            .insert(field.name.as_str().to_owned(), field.clone());
    }
}

/// Asks for the schema of the grid's columns, then runs the query that was
/// asked for (issue #650): the page's `collation` belongs on the text sort
/// keys, and which those are is only known from a result. The probe is the
/// query with `limit 0`, the grid's sort and no filter; it is not drawn.
fn probe_types_then_query(
    host: &HtmlElement,
    grid_runtime: &Rc<RefCell<GridRuntime>>,
    kind: QueryKind,
    focus: bool,
) {
    let Some(provider) = provider(host) else {
        return;
    };
    let Some(source) = host.get_attribute(DATASOURCE_ATTRIBUTE) else {
        return;
    };
    let columns = columns_of(host);
    let mode = host.get_attribute(MODE_ATTRIBUTE).unwrap_or_default();
    let (generation, sorts) = {
        let mut runtime = grid_runtime.borrow_mut();
        runtime.query.generation += 1;
        if kind == QueryKind::Data {
            runtime.state.set_status(GridStatus::Loading);
        }
        (runtime.query.generation, runtime.state.sort_keys())
    };
    if kind == QueryKind::Data {
        render(host, false);
    }
    let probe = grid::query_json(&source, &columns, &sorts, None, 0, 0);
    let host = host.clone();
    let grid_runtime = grid_runtime.clone();
    spawn_local(async move {
        let schema = match ask(&host, &provider, &grid_runtime, &probe, &mode).await {
            Ok(result) => result.schema,
            Err(message) => return settle(&host, generation, Err(message), focus, kind),
        };
        learn_types(&mut grid_runtime.borrow_mut(), &schema);
        if superseded(&grid_runtime, generation, focus) {
            return;
        }
        grid_runtime.borrow_mut().query.collation_probed = true;
        run_query(&host, kind, focus);
    });
}

/// Asks for the schema, then types the filter row against it, then runs the
/// data query.
///
/// Only when a view put a filter on a column whose type no result has told yet
/// — a view applied before the first result, which is what `connect` does on
/// mount. The probe is the query with `limit 0` and no filter: it cannot fail
/// on a literal, and it answers nothing but the schema. It is not drawn and not
/// announced; the status line is already "loading".
pub(super) fn probe_then_query(
    host: &HtmlElement,
    grid_runtime: &Rc<RefCell<GridRuntime>>,
    kind: QueryKind,
    focus: bool,
) {
    let Some(provider) = provider(host) else {
        return;
    };
    let Some(source) = host.get_attribute(DATASOURCE_ATTRIBUTE) else {
        return;
    };
    let columns = columns_of(host);
    let mode = host.get_attribute(MODE_ATTRIBUTE).unwrap_or_default();
    let (generation, sorts) = {
        let mut runtime = grid_runtime.borrow_mut();
        // `retype_filter` stays set until the filter is typed: a query that
        // comes in meanwhile — a density, a key, an update from a page — must
        // not send the text literal; it probes again instead.
        runtime.query.generation += 1;
        runtime.state.set_status(GridStatus::Loading);
        (runtime.query.generation, runtime.state.sort_keys())
    };
    render(host, false);
    // With the grid's sort: an `offset` needs a total order (S6), even at 0.
    let probe = grid::query_json(&source, &columns, &sorts, None, 0, 0);
    let host = host.clone();
    let grid_runtime = grid_runtime.clone();
    spawn_local(async move {
        let schema = match ask(&host, &provider, &grid_runtime, &probe, &mode).await {
            Ok(result) => result.schema,
            Err(message) => return settle(&host, generation, Err(message), focus, kind),
        };
        // The types are the source's, whichever query asked for them.
        learn_types(&mut grid_runtime.borrow_mut(), &schema);
        if superseded(&grid_runtime, generation, focus) {
            return;
        }
        let Some(root) = host.shadow_root() else {
            return;
        };
        let entries = read_filter_entries(&root, &columns_of(&host));
        let typed = grid::filter_expr(&entries, &schema);
        {
            let mut runtime = grid_runtime.borrow_mut();
            runtime.query.retype_filter = false;
            runtime.state.adopt_schema(schema.clone());
            match typed {
                Ok(filter) => runtime.state.set_filter(filter),
                Err(problems) => {
                    // Said, not dropped: a view that looks applied and is not
                    // is the worse failure (the rule of set_view).
                    let texts = texts(&host);
                    let message = problems
                        .iter()
                        .map(|problem| texts.filter_invalid(&problem.column, &problem.value))
                        .collect::<Vec<_>>()
                        .join(" ");
                    runtime.state.set_status(GridStatus::Error(message));
                    drop(runtime);
                    render(&host, false);
                    return;
                }
            };
        }
        run_query(&host, kind, focus);
    });
}

/// Applies a finished query to the runtime and renders one frame.
///
/// Success and failure take the same path on purpose: both are a status the
/// state machine owns, both are dropped when a newer query has superseded this
/// one (the generation check), and both end in exactly one [`render`]. An error
/// therefore leaves the table, the roving tabindex and the last loaded rows in
/// place — only the status line changes.
pub(super) fn settle(
    host: &HtmlElement,
    generation: u64,
    outcome: Result<opengrid_datasource::QueryResult, String>,
    focus: bool,
    kind: QueryKind,
) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let mut paste_dropped = false;
    // Rows of the selection that the result no longer has (issue #226).
    let mut shrunk = None;
    let mut unkeyed = false;
    {
        let mut runtime = runtime.borrow_mut();
        // A newer scroll, key or filter superseded this query; its focus request
        // is not lost with it.
        if runtime.query.generation != generation {
            runtime.query.pending_focus |= focus;
            return;
        }
        // Another result for the whole query: the rows a shown paste would
        // land on are other rows now (issue #228).
        if kind == QueryKind::Data {
            runtime.query.epoch += 1;
            // The positions a range marked are other rows now.
            runtime.selection.range = None;
            // And the rows a panel stands under (issue #318).
            detail::close_all(&mut runtime);
            paste_dropped = runtime.edit.paste.take().is_some();
        }
        match outcome {
            Ok(result) => {
                learn_types(&mut runtime, &result.schema);
                // The selection by key ends where the grid stops selecting by
                // key — without its `row-key`, or as a tree (issue #322):
                // said with this result, like every dropped selection.
                if !keyed(&runtime) {
                    if runtime.selection.picked.clear() {
                        unkeyed = true;
                        runtime.state.note_selection_dropped();
                    }
                } else if !runtime.selection.picked.is_empty() {
                    // A sort or a filter dropped the positions the records
                    // sat at, not the selection: that is not said.
                    runtime.state.set_selection(Vec::new());
                }
                // A window is the same result moved, so what the reader is in
                // the middle of — an editor, unsaved marks — stays (issue #224).
                let hidden = runtime.outline.tree.is_none() && row_key_hidden(host);
                runtime.state.set_row_key_hidden(hidden);
                runtime
                    .state
                    .set_row_muted(row_muted_of(host), row_muted_hidden(host));
                let patches = if kind == QueryKind::Window {
                    runtime.state.apply_window_result(result)
                } else {
                    runtime.state.apply_result(result)
                };
                if runtime.outline.tree.is_none()
                    && !keyed(&runtime)
                    && patches
                        .iter()
                        .any(|patch| matches!(patch, GridPatch::Selection(_)))
                {
                    shrunk = Some(runtime.state.selection().to_vec());
                }
                show_picked(&mut runtime);
                if kind == QueryKind::Data
                    && let Some(said) = runtime.selection.restore_said.take()
                {
                    runtime.state.append_notice(said);
                }
                if let Some(key) = runtime.query.replaced.take() {
                    follow_replaced(&mut runtime, key);
                } else if kind == QueryKind::Data {
                    // Other rows sit in the positions now. The renderer keeps
                    // the focused row's slot as it was, which for a scroll is
                    // right and for a new result shows the old record — or
                    // one past the end (issue #223).
                    follow_replaced(&mut runtime, None);
                }
            }
            Err(cause) => {
                runtime.query.replaced = None;
                runtime
                    .state
                    .set_status(GridStatus::Error(texts(host).error(&cause)));
            }
        }
    }
    if paste_dropped {
        if let Some(root) = host.shadow_root() {
            paste::close_preview(&root);
        }
        runtime
            .borrow_mut()
            .state
            .set_notice(texts(host).paste_discarded.clone());
    }
    let focus = {
        let mut runtime = runtime.borrow_mut();
        let asked = focus || paste_dropped || std::mem::take(&mut runtime.query.pending_focus);
        asked && may_take_focus(host)
    };
    // The first result brings the real schema, and a `set_columns` made before the
    // provider was attached has only met the display schema so far — where every
    // column is `Utf8` and `sum` on a number would read as a sum on text.
    // Re-checking here is cheap and terminates: it only rebuilds when the checked
    // presentation actually changed.
    recolumn(host);
    render(host, focus);
    if let Some(rows) = shrunk {
        dispatch_selection(host, &rows);
    }
    if unkeyed {
        dispatch_keys(host, &[]);
    }
}

/// Whether a newer query has replaced this one; a focus request it carried is
/// kept for the answer that lands (issue #223).
pub(super) fn superseded(runtime: &Rc<RefCell<GridRuntime>>, generation: u64, focus: bool) -> bool {
    let Ok(mut runtime) = runtime.try_borrow_mut() else {
        return false;
    };
    let stale = runtime.query.generation != generation;
    if stale && focus {
        runtime.query.pending_focus = true;
    }
    stale
}

/// A provider's answer as a result, whichever form it came in (E35).
pub(super) fn read_answer(value: &JsValue) -> Result<opengrid_datasource::QueryResult, String> {
    match crate::element::answer(value) {
        Some(crate::element::Answer::Json(json)) => grid::parse_result(&json),
        Some(crate::element::Answer::Binary(bytes)) => grid::parse_result_bytes(&bytes),
        None => Err(crate::element::NOT_AN_ANSWER.to_owned()),
    }
}

/// Reads an answer and reports it as `opengrid-query` (issue #70) — for
/// [`ask_uncounted`] and for the window query, which starts its promise
/// before it awaits it.
pub(super) fn measured(
    host: &HtmlElement,
    kind: Option<String>,
    started: f64,
    answered: Result<JsValue, JsValue>,
) -> Result<opengrid_datasource::QueryResult, String> {
    let value = match answered {
        Ok(value) => value,
        Err(value) => return Err(describe(&value)),
    };
    let ms = now() - started;
    let (bytes, form) = answer_size(&value);
    let result = read_answer(&value)?;
    dispatch_query(
        host,
        kind,
        ms,
        result.row_count() as u64,
        result.total_count,
        bytes,
        form,
    );
    Ok(result)
}

/// What a grouped or a tree run starts from.
pub(super) struct RunStart {
    pub(super) provider: Rc<dyn crate::dom::provider::DataProvider>,
    pub(super) source: String,
    pub(super) columns: Vec<String>,
    pub(super) pool: u64,
    pub(super) mode: String,
    pub(super) filter: Option<FilterExpr>,
    /// The number of this run: it supersedes every run that began before it.
    pub(super) generation: u64,
}

/// The start the grouped and the tree runs share (#355): the provider and the
/// source, the columns, the filter, and the new generation.
///
/// `None` when there is nothing to ask — no provider, no source — or when a
/// bound is not a value of its column, which is the same sentence for the
/// status line as ungrouped ([`run_query`]).
pub(super) fn begin_run(
    host: &HtmlElement,
    grid_runtime: &Rc<RefCell<GridRuntime>>,
) -> Option<RunStart> {
    let provider = provider(host)?;
    let source = host.get_attribute(DATASOURCE_ATTRIBUTE)?;
    let columns = columns_of(host);
    let pool = pool_of(host);
    let mode = host.get_attribute(MODE_ATTRIBUTE).unwrap_or_default();

    // The filter row *and* the facets: a facet change makes the
    // group counts stale exactly like a filter change does. This fell back to
    // the filter row alone once — silently dropping the facets and the search,
    // and showing rows that `get_query` (which answers `null` here) would not
    // export.
    let effective = effective_filter(host, &grid_runtime.borrow(), None);
    let filter = match effective {
        Ok(filter) => filter,
        Err(message) => {
            grid_runtime
                .borrow_mut()
                .state
                .set_status(GridStatus::Error(message));
            render(host, false);
            return None;
        }
    };
    let generation = {
        let mut runtime = grid_runtime.borrow_mut();
        runtime.query.generation += 1;
        runtime.query.generation
    };
    Some(RunStart {
        provider,
        source,
        columns,
        pool,
        mode,
        filter,
        generation,
    })
}

/// The lines before a run that asks again: "loading" in the status line — not
/// when only the window moves — and the count of the queries it asks, from here
/// (issue #33).
pub(super) fn announce_loading(
    host: &HtmlElement,
    grid_runtime: &Rc<RefCell<GridRuntime>>,
    kind: QueryKind,
) {
    if kind == QueryKind::Data {
        grid_runtime
            .borrow_mut()
            .state
            .set_status(GridStatus::Loading);
        render(host, false);
        refresh_facets(host);
        refresh_presets(host);
    }
    grid_runtime.borrow_mut().query.queries = 0;
}

/// Shows the empty state when a result has no rows.
///
/// Two sentences, because they are two situations: no row matches **these
/// filters** — and then there is a way out, the reset — or the source has no
/// rows at all, where a reset would promise something it cannot do.
pub(super) fn draw_empty(
    host: &HtmlElement,
    root: &ShadowRoot,
    runtime: &Rc<RefCell<GridRuntime>>,
) {
    let Ok(Some(panel)) = root.query_selector("[part=\"empty\"]") else {
        return;
    };
    let (empty, filtered, preset) = {
        let borrowed = runtime.borrow();
        // Rows the reader added are rows: the empty state would cover them.
        let empty = matches!(borrowed.state.status(), GridStatus::Empty)
            && borrowed.state.added().is_empty();
        // The reader's filters alone: the reset takes back nothing of the page's.
        let filtered = reader_filter(host, &borrowed, None).is_ok_and(|filter| filter.is_some());
        // The page's preset, where its filter is among the reasons (issue #532).
        (empty, filtered, presets::empty_text(host, &borrowed))
    };
    if !empty {
        let _ = panel.set_attribute("hidden", "");
        return;
    }
    let texts = texts(host);
    if let Ok(Some(sentence)) = panel.query_selector("[part=\"empty-text\"]") {
        let text = match preset {
            Some(preset) => preset,
            None if filtered => texts.empty_filtered.clone(),
            None => texts.empty_source.clone(),
        };
        if sentence.text_content().as_deref() != Some(text.as_str()) {
            sentence.set_text_content(Some(&text));
        }
    }
    if let Ok(Some(reset)) = panel.query_selector("[part=\"empty-reset\"]") {
        let _ = if filtered {
            reset.remove_attribute("hidden")
        } else {
            reset.set_attribute("hidden", "")
        };
    }
    let _ = panel.remove_attribute("hidden");
}
