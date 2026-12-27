//! Row and key selection: picking by position or by key, in a tree, select-all, and the events and announcements that follow.

use super::*;

/// Resolves the `--og-row-height` custom property on the host.
///
/// Whether this grid shows the selection column.
///
/// A boolean attribute: present means yes, whatever its value — the HTML rule
/// for boolean attributes, so `selection` and `selection=""` mean the same.
pub(super) fn shows_selection(host: &HtmlElement) -> bool {
    host.has_attribute(grid::SELECTION_ATTRIBUTE)
}

/// Whether the grid selects by key right now (issue #322): its records have a
/// `row-key` among the columns — grouped or not. A tree selects by key too,
/// but by its own (`tree-key`), and keeps that selection itself.
pub(super) fn keyed(runtime: &GridRuntime) -> bool {
    runtime.outline.tree.is_none() && runtime.state.row_key_type().is_some()
}

/// The record at row `row`: its key as an id and where it sits — grouped, its
/// innermost group and its place in it; ungrouped, the row itself. `None` on a
/// group header, on the total, without a `row-key` and for a row that is not
/// loaded.
pub(super) fn record_at(
    runtime: &GridRuntime,
    row: u64,
) -> Option<(String, Vec<opengrid_json::Json>, u64)> {
    let (keys, offset) = match runtime.outline.grouping.as_ref() {
        Some(grouping) => match grouping.item_at(row)? {
            grouping::Item::Row { keys, offset, .. } => (keys, offset),
            _ => return None,
        },
        None => (Vec::new(), row),
    };
    let key = runtime.state.row_key(row)?;
    Some((grouping::key_id(key), keys, offset))
}

/// Shows the selection by key at the positions its records sit at in the
/// loaded window — the tree does the same with its nodes. A sort or a filter
/// has dropped those positions and not the selection, so it is not said.
pub(super) fn show_picked(runtime: &mut GridRuntime) {
    if !keyed(runtime)
        || (runtime.selection.picked.is_empty() && runtime.state.selection().is_empty())
    {
        return;
    }
    let offset = runtime.state.window().offset;
    let loaded = runtime.scroll.slots.len().max(runtime.state.loaded_rows()) as u64;
    let rows = (offset..offset + loaded)
        .filter(|row| {
            record_at(runtime, *row).is_some_and(|(id, ..)| runtime.selection.picked.contains(&id))
        })
        .collect();
    runtime.state.set_selection(rows);
}

/// Draws a changed selection by key and tells the page, with the keys.
fn settle_picked(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    let keys = {
        let mut borrowed = runtime.borrow_mut();
        show_picked(&mut borrowed);
        borrowed.selection.picked.keys()
    };
    render(host, false);
    dispatch_keys(host, &keys);
}

/// `Space` on a data row of a grid that selects by key (issue #322): selects
/// or deselects its record. With `extend` — `Shift` — every data row from the
/// anchor to this one is selected; grouped, those of the display list: group
/// headers in between are passed over, and a closed group has no rows there.
/// Without an anchor in the list — nothing toggled yet, its group closed, or
/// another record in its place since — it is a plain toggle.
fn pick_row(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, row: u64, extend: bool) {
    let (target, range) = {
        let borrowed = runtime.borrow();
        let Some(target) = record_at(&borrowed, row) else {
            return;
        };
        let anchor = borrowed.selection.picked.anchor().filter(|_| extend);
        let range = anchor.and_then(|(id, keys, offset)| {
            let from = match borrowed.outline.grouping.as_ref() {
                Some(grouping) => grouping.row_position(keys, *offset)?,
                None => *offset,
            };
            Some((id.clone(), from))
        });
        (target, range)
    };
    let Some((anchor, from)) = range else {
        let (id, keys, offset) = target;
        runtime
            .borrow_mut()
            .selection
            .picked
            .toggle(id, keys, offset);
        settle_picked(host, runtime);
        return;
    };
    let (low, high) = (from.min(row), from.max(row));
    let slices = match runtime.borrow().outline.grouping.as_ref() {
        Some(grouping) => grouping
            .fetches(low, high - low + 1)
            .into_iter()
            .map(|fetch| (fetch.keys, fetch.offset, fetch.limit))
            .collect(),
        None => vec![(Vec::new(), low, high - low + 1)],
    };
    let (host, runtime) = (host.clone(), runtime.clone());
    spawn_local(async move {
        let Some(ids) = ids_of(&host, &runtime, slices, false).await else {
            return;
        };
        // The anchor's row holds another record now (a sort, a filter, a
        // change of the data): there is no range to speak of.
        let at_anchor = if from <= row { ids.first() } else { ids.last() };
        let changed = if at_anchor == Some(&anchor) {
            runtime.borrow_mut().selection.picked.add(ids)
        } else {
            let (id, keys, offset) = target;
            runtime
                .borrow_mut()
                .selection
                .picked
                .toggle(id, keys, offset);
            true
        };
        if changed {
            settle_picked(&host, &runtime);
        }
    });
}

/// Selects **every row of the filter** by key — grouped, whether its group is
/// open or not (issue #322): their keys are asked of the source. `toggle`
/// is the selection header: with all of them selected already, it clears the
/// selection instead, and it says the count either way.
pub(super) fn pick_all(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, toggle: bool) {
    let rows = {
        let borrowed = runtime.borrow();
        if !keyed(&borrowed) {
            return;
        }
        match borrowed.outline.grouping.as_ref() {
            Some(grouping) => grouping.row_count(),
            None => borrowed.state.total_count(),
        }
    };
    let (host, runtime) = (host.clone(), runtime.clone());
    spawn_local(async move {
        let Some(ids) = ids_of(&host, &runtime, vec![(Vec::new(), 0, rows)], true).await else {
            return;
        };
        let changed = {
            let mut borrowed = runtime.borrow_mut();
            let all =
                !ids.is_empty() && ids.iter().all(|id| borrowed.selection.picked.contains(id));
            if toggle && all {
                borrowed.selection.picked.clear()
            } else {
                borrowed.selection.picked.add(ids)
            }
        };
        if changed {
            settle_picked(&host, &runtime);
        }
        if toggle {
            let count = runtime.borrow().selection.picked.len() as u64;
            announce(&host, &texts(&host).selected_all(count));
        }
    });
}

/// Whether `row` is the new row, which is no record yet and is never selected
/// (issue #649): a click or a key there only moves the active cell.
fn is_draft_row(runtime: &Rc<RefCell<GridRuntime>>, row: u64) -> bool {
    runtime.borrow().state.row_kind(row) == RowKind::Draft
}

/// Selects or deselects one row; `extend` continues a range from the anchor.
pub(super) fn toggle_row(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    row: u64,
    extend: bool,
) {
    if is_draft_row(runtime, row) {
        return;
    }
    if is_tree(host) {
        select_in_tree(host, runtime, |tree| {
            if extend {
                tree.extend_selected(row)
            } else {
                tree.toggle_selected(row)
            }
        });
        return;
    }
    // By key wherever the records have one; grouped without one, not at all.
    if is_grouped(host) || keyed(&runtime.borrow()) {
        pick_row(host, runtime, row, extend);
        return;
    }
    let patches = {
        let mut borrowed = runtime.borrow_mut();
        if extend {
            borrowed.state.extend_selection(row)
        } else {
            borrowed.state.toggle_selection(row)
        }
    };
    settle_selection(host, runtime, patches);
}

/// Selects `row` and nothing else (issue #566): what a plain click on a row does
/// where the grid shows its selection. The same four selections as
/// [`toggle_row`] — a tree's nodes, the records of a keyed or a grouped grid,
/// else positions.
pub(super) fn select_only(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, row: u64) {
    if is_draft_row(runtime, row) {
        return;
    }
    if is_tree(host) {
        select_in_tree(host, runtime, |tree| {
            tree.clear_selected();
            tree.toggle_selected(row)
        });
        return;
    }
    if is_grouped(host) || keyed(&runtime.borrow()) {
        // A group header or a total is no record: the click is not about the
        // selection, and clearing it would be a change nobody is told of.
        if record_at(&runtime.borrow(), row).is_none() {
            return;
        }
        runtime.borrow_mut().selection.picked.clear();
        pick_row(host, runtime, row, false);
        return;
    }
    let patches = {
        let mut borrowed = runtime.borrow_mut();
        if borrowed.state.selection() == [row] {
            return;
        }
        borrowed.state.clear_selection();
        borrowed.state.toggle_selection(row)
    };
    settle_selection(host, runtime, patches);
}

/// Selects **every matching row**, or clears the selection if all are already
/// selected.
///
/// The same promise `Ctrl`+`A` makes, now with a control attached: a header
/// that said "all" about the loaded window would be a different and smaller
/// promise, and the grid holds one window at a time.
pub(super) fn toggle_all(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    if is_tree(host) {
        // Every node shown, or — when they all are — nothing at all.
        let all = runtime
            .borrow()
            .outline
            .tree
            .as_ref()
            .is_some_and(Tree::all_shown_selected);
        if all {
            select_in_tree(host, runtime, Tree::clear_selected);
        } else {
            select_in_tree(host, runtime, Tree::select_shown);
        }
        let count = runtime.borrow().state.selection().len() as u64;
        announce(host, &texts(host).selected_all(count));
        return;
    }
    if is_grouped(host) || keyed(&runtime.borrow()) {
        pick_all(host, runtime, true);
        return;
    }
    let (patches, count) = {
        let mut borrowed = runtime.borrow_mut();
        let total = borrowed.state.total_count();
        let all = borrowed.state.selection().len() as u64 >= total && total > 0;
        let patches = if all {
            borrowed.state.clear_selection()
        } else {
            borrowed.state.select_all()
        };
        (patches, if all { 0 } else { total })
    };
    settle_selection(host, runtime, patches);
    // Said in words, because the change is off screen: selecting 100 000 rows
    // looks, on screen, exactly like selecting the eight that are visible.
    announce(host, &texts(host).selected_all(count));
}

/// Fires the selection event when the state has just dropped the selection.
///
/// Sorting and filtering do it as a side effect, so the page would otherwise
/// keep acting on rows that are no longer selected.
pub(super) fn announce_if_cleared(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    // A selection by key names records and stays: a tree's (issue #135) and
    // that of every grid with a `row-key` (issue #322).
    if runtime.borrow().outline.tree.is_some() || keyed(&runtime.borrow()) {
        return;
    }
    if runtime.borrow().state.selection().is_empty() {
        dispatch_selection(host, &[]);
    }
}

/// Changes a tree's selection (issue #135): the tree keeps it by key, the
/// state shows it at the positions the keys sit at now, and the page hears it
/// with the keys.
pub(super) fn select_in_tree(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    change: impl FnOnce(&mut Tree) -> bool,
) {
    let keys = {
        let mut borrowed = runtime.borrow_mut();
        let borrowed = &mut *borrowed;
        let Some(tree) = borrowed.outline.tree.as_mut() else {
            return;
        };
        if !change(tree) {
            return;
        }
        borrowed.state.set_selection(tree.selected_positions());
        tree.selected_keys()
    };
    render(host, false);
    dispatch_keys(host, &keys);
}

/// Renders a changed selection and tells the page about it.
///
/// One place, so the event and what is on screen can never disagree: whatever
/// changed the selection produces patches, and this turns them into both.
pub(super) fn settle_selection(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    patches: Vec<GridPatch>,
) {
    let Some(rows) = patches.into_iter().find_map(|patch| match patch {
        GridPatch::Selection(rows) => Some(rows),
        _ => None,
    }) else {
        return;
    };
    render(host, false);
    dispatch_selection(host, &rows);
    let _ = runtime;
}

/// Fires `opengrid-selection-change` on the host.
///
/// **The event contract, which every later event follows:**
///
/// * The name is prefixed with `opengrid-`, so it cannot collide with an event
///   the page already uses.
/// * `bubbles` **and** `composed`: the event is dispatched on the host, and
///   `composed` lets it cross a shadow boundary the host may itself sit in —
///   without it, a page that wraps the grid in its own component hears nothing.
/// * Not `cancelable`: it reports what has already happened. An event that can
///   be prevented needs a state machine that can be rolled back, and V1 has
///   none.
/// * `detail` is plain JSON-ish data — no Rust types, no live references:
///   `{ rows: [u64], ranges: [{ from, to }], count: number }` — a selection
///   by position, in a grid without a `row-key`. One by key is
///   [`dispatch_keys`]'s `{ count, keys }`.
pub(super) fn dispatch_selection(host: &HtmlElement, rows: &[u64]) {
    crate::element::dispatch(host, SELECTION_EVENT, &rows_detail(rows));
}

/// What `opengrid-selection-change` carries for a selection by position.
fn rows_detail(rows: &[u64]) -> js_sys::Object {
    // One call and a loop in JavaScript, not one call per row: "select all"
    // over 100 000 rows names them all. The event still carries a plain array
    // of numbers (`Array.from` over a typed array was slower than the calls).
    let numbers: Vec<f64> = rows.iter().map(|row| *row as f64).collect();
    let list = numbers_to_array(&numbers);
    let detail = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("rows"), &list);
    // The same rows as runs of adjacent ones: `Ctrl`+`A` over 100 000 rows is
    // one `{ from, to }`, for a page that must not walk the list.
    let ranges = js_sys::Array::new();
    for (from, to) in grid::selection_ranges(rows) {
        let range = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &range,
            &JsValue::from_str("from"),
            &JsValue::from_f64(from as f64),
        );
        let _ = js_sys::Reflect::set(
            &range,
            &JsValue::from_str("to"),
            &JsValue::from_f64(to as f64),
        );
        ranges.push(&range);
    }
    let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("ranges"), &ranges);
    let _ = js_sys::Reflect::set(
        &detail,
        &JsValue::from_str("count"),
        &JsValue::from_f64(rows.len() as f64),
    );
    detail
}

/// Fires `opengrid-selection-change` for a selection by key (issue #322) —
/// a tree's nodes, or the records of a grid with a `row-key`: `{ count, keys }`,
/// and neither `rows` nor `ranges`, because a position names no record.
pub(super) fn dispatch_keys(host: &HtmlElement, keys: &[opengrid_json::Json]) {
    crate::element::dispatch(host, SELECTION_EVENT, &keys_detail(keys));
}

/// What `opengrid-selection-change` carries for a selection by key.
fn keys_detail(keys: &[opengrid_json::Json]) -> js_sys::Object {
    let detail = js_sys::Object::new();
    let list = js_sys::Array::new();
    for key in keys {
        list.push(&to_js(key));
    }
    let _ = js_sys::Reflect::set(
        &detail,
        &JsValue::from_str("count"),
        &JsValue::from_f64(keys.len() as f64),
    );
    let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("keys"), &list);
    detail
}

/// The selection as `opengrid-selection-change` says it now: by key where the
/// grid selects by key — a tree's nodes, the records of a `row-key` grid —
/// else by position (issue #531).
pub(super) fn selection_detail(host: &HtmlElement) -> JsValue {
    let Some(runtime) = runtime(host) else {
        return rows_detail(&[]).into();
    };
    let borrowed = runtime.borrow();
    match &borrowed.outline.tree {
        Some(tree) => keys_detail(&tree.selected_keys()),
        None if keyed(&borrowed) => keys_detail(&borrowed.selection.picked.keys()),
        None => rows_detail(borrowed.state.selection()),
    }
    .into()
}

/// The sentence that says a group or a node opened or closed: its value as the
/// grid shows it, how many rows or children it holds, and which way it went.
pub(super) fn toggled_message(
    host: &HtmlElement,
    schema: &opengrid_types::Schema,
    value: &Value,
    column: &str,
    count: u64,
    open: bool,
) -> String {
    let texts = texts(host);
    let label = grid::group_value_text(
        value,
        column,
        schema.fields(),
        &texts,
        &formatter(host, schema),
    );
    texts.group_toggled(&label, count, open)
}

/// Says a toggle once, riding with the result that follows, and asks for the
/// window again — as a window, so the status line stays quiet — with the focus
/// kept.
pub(super) fn announce_toggle(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    message: String,
) {
    runtime.borrow_mut().state.set_notice(message);
    run_query(host, QueryKind::Window, true);
    dispatch_view(host);
}
