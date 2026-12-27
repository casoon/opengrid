//! `<opengrid-grid>` — the registered element (browser only).
//!
//! The lifecycle mirrors [`crate::element`] (the table): on connect the host gets
//! an **open** shadow root, the empty `<table role="grid">` skeleton is rendered
//! as one patch list, the host `label` is mirrored to the table's `aria-label`
//! (E8) and the provider attached with the exported `set_provider` runs the
//! first query.
//!
//! The interactive part lives here:
//!
//! * **Roving tabindex** — exactly one cell carries `tabindex="0"`; the element
//!   keeps the active cell and mirrors a data cell into
//!   [`GridState::set_focus`](opengrid_grid::GridState::set_focus), so the state
//!   machine owns the logical focus.
//! * **Keyboard matrix** — `keydown` on the shadow root decodes a
//!   [`GridKey`](crate::grid::GridKey) and asks the portable
//!   [`move_active`](crate::grid::move_active) for the next cell. A move inside
//!   the window only moves the DOM focus; a move that leaves it sets the window
//!   and re-runs the query, so the window always follows the focus.
//! * **Sorting** — `Enter`/`Space` on a header cell toggles the single-column
//!   sort through [`GridState::toggle_sort`](opengrid_grid::GridState::toggle_sort)
//!   and re-runs the query; `Shift`+`Enter`/`Space` adds/removes the column as an
//!   additional key through
//!   [`GridState::toggle_sort_multi`](opengrid_grid::GridState::toggle_sort_multi),
//!   preserving the key order. `aria-sort` is rendered on each `<th>`
//!   and a visible, `aria-hidden` index shows the multi-sort order. Paging needs
//!   a total order (rule S6), so the grid starts sorted by its first column and
//!   falls back to it when the user clears the sort
//!   ([`GridState::ensure_sorted`](opengrid_grid::GridState::ensure_sorted)).
//! * **Filtering** — the type-agnostic filter row (`part="filter"`) above the
//!   table has one operator `select` and one value `input` per column; `Enter` in
//!   a control applies the `and` of all non-empty entries as the query's
//!   `filter`, "Clear" empties it. The result count is shown in the status line.
//!   The controls are ordinary focusables outside the `role="grid"` table, so
//!   the roving tabindex and keyboard matrix are untouched.
//! * **Status** — the one `role="status"` line below the filter row carries
//!   every state of a query: "loading" while one runs, the result count, "no
//!   matches" for an empty result and a readable sentence when it failed. The
//!   wording and its language come from the component's texts. A failure no
//!   longer replaces the grid with an error paragraph — the table, its focus
//!   and the last loaded rows stay and only the status line changes, so a
//!   screen reader user is not dropped out of the grid they were navigating.
//!
//! # Virtualization
//!
//! The skeleton ([`grid::build_grid`]) is built **once** and the element keeps
//! the [`Dom`] that created its nodes, so every later frame patches the same
//! nodes ([`grid::patch_grid`]) instead of rebuilding the table. A scroll on the
//! viewport maps to a new logical window (the portable arithmetic lives in
//! [`crate::grid`]); the provider is asked for exactly that window (`limit` =
//! pool, `offset` = window start) and the pool rows are recycled — no new nodes
//! appear per scroll step.
//!
//! Focus survives scrolling because [`grid::assign_pool`] pins the slot holding
//! the focused cell: [`grid::patch_grid`] leaves that slot completely untouched.
//! Scroll-driven queries are coalesced to one per animation frame and a
//! generation counter drops results whose window has already been superseded.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Element, Event, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent, Node,
    ShadowRoot,
};

use crate::dom::element::{
    ARIA_LABEL_ATTRIBUTE, LABEL_ATTRIBUTE, attach_open_shadow_root, define, mirror_label,
};
use crate::dom::host;
use crate::dom::patch::{NodeAllocator, PatchBuffer};
use crate::dom::provider::provider;
use opengrid_grid::{CellRef, GridState, GridStatus, Patch as GridPatch, RowKind, Window};
use opengrid_query::{CmpOp, FilterExpr, Sort, SortDirection};
use opengrid_types::{DataType, Value};

use crate::columns::{self, Pin, WIDTH_STEP};
use crate::formats::{CellFormat, Formatter, formats};
use crate::grid_element_events::{
    BULK_EVENT, CELL_ACTION_EVENT, CELL_EVENT, PASTE_EVENT, RECORD_OPEN_EVENT, ROW_ACTION_EVENT,
    ROW_ADD_EVENT, SELECTION_EVENT, VIEW_EVENT,
};

mod builder;
mod bulk;
mod cell_io;
mod cell_menu;
mod chips;
mod column_menu;
mod column_ops;
mod combo;
mod detail;
mod editing;
mod facets;
mod filter_row;
mod focus;
mod group_path;
mod history;
mod keyboard;
mod lifecycle;
mod live;
mod number;
mod orientation;
mod paste;
mod pointer;
mod presentation_columns;
mod presets;
mod print;
mod query;
mod quick_doors;
mod range;
mod record;
mod runtime;
mod scroll;
mod search;
mod selection;
mod template;
mod toolbar_items;
mod tree_path;
mod validate;
mod view;
use crate::dom::renderer::{Dom, WebRenderer};

use crate::element::{
    MenuAct, answer_size, clear_root, describe, dispatch_query, menu_items, menu_key, now,
    place_under,
};
use crate::grid::{
    self, ActiveCell, COLUMNS_ATTRIBUTE, DATASOURCE_ATTRIBUTE, FilterEntry, GRID_TAG, GridKey,
    GridNodes, GridSkeleton, MODE_ATTRIBUTE, PAGE_SIZE_ATTRIBUTE, ROW_HEIGHT_PROPERTY,
    WINDOW_SIZE_ATTRIBUTE,
};
use crate::grouping::{self, Grouping};
use crate::presentation;
use crate::texts::texts;
use crate::tree::{self, Tree};
use crate::view::GridView;

use cell_io::{
    commit_cell, dispatch_cell_change, key_from_js, redraw_cell, row_key_js, sync_descriptions,
};
pub(crate) use cell_io::{
    set_cell_templates, set_detail_renderer, set_validators, write_cell_state, write_values,
};
use chips::{chips_of, clear_chips, draw_chips, remove_chip, sync_chrome, toggle_filter_row};
use column_menu::{activate_menu_item, on_menu_key, open_column_menu};
use column_ops::{
    Arrangement, adopt_sheets, announce, announce_refusals, apply_widths, arrangement,
    autosize_column, bands_of, begin_width_drag, close_columns, columns_of, drag_width,
    end_width_drag, hide_band, move_band, move_column, move_column_to, observe_columns,
    open_columns, pin_column, pin_narrow, pool_of, rearrange, resize_column, retree, select_of,
    set_column_hidden, step_pin,
};
pub(crate) use editing::{CHOICES_KEY, write_row_state};
use editing::{
    add_record, after_enter_commit, after_new_row_enter, begin_edit, build_editor,
    dispatch_row_add, edit_locked, edit_state_changed, editor_text, end_edit, focus_editor,
    focus_new_row, formatter, is_untouched, page_readonly_column, readonly_column, refuse_locked,
    set_column_locked, show_edit_hint, toggle_editing, typed_value,
};
use facets::{
    apply_facets, clear_selection, collated, draw_facets, effective_filter, facet_chip_text,
    on_facet_change, page_filter, reader_filter, refresh_facets, reset_facets, show_source,
    toggle_facet_value,
};
use filter_row::{
    ColumnEdit, Decorated, OperatorControl, ValueControl, apply_filters, fix_operator_choices,
    fix_presentation, is_filter_control, on_filter_change, on_filter_clear, on_filter_input,
    operator_word, read_filter_entries, text_columns,
};
use focus::{
    active_from_element, current_shadow_root, focus_active, focus_from, keep_pager_focus,
    may_take_focus, on_focus_in, on_focus_without_focusin, root_of_target,
};
use group_path::{active_group, run_grouped, toggle_group};
use keyboard::{activate_header, go_to, on_key_down};
pub(crate) use lifecycle::retext;
use lifecycle::{
    ensure_skeleton, follow_replaced, on_attribute_changed, on_connected, on_disconnected, render,
    reskeleton, search_input, start_following, sync_add_row, write_filter_entries,
};
use presentation_columns::recolumn;
pub(crate) use presentation_columns::set_columns;
pub(crate) use presets::set_presets;
use presets::{draw_presets, refresh_presets};
pub(crate) use query::{QueryKind, run_query};
use query::{
    RunStart, announce_loading, begin_run, draw_empty, measured, settle, settled_kind, superseded,
    sync_page_window,
};
use quick_doors::{
    apply_filter_dialog, close_operator_menu, close_quick, fill_conditions, on_dialog_key,
    on_group_menu_key, on_operator_menu_key, open_filter_dialog, open_group_menu,
    open_operator_menu, pick_grouping, pick_operator, quick_button, show_value_field, shown_fields,
    sync_quick_buttons,
};
use runtime::{
    GridRuntime, column_edits, has_row_key, is_paging, reset_runtime, resolve_row_height,
    row_key_of, row_muted_of, runtime, runtime_or_init,
};
use scroll::{
    after_frames, follow_active_row, on_scroll, restore_scroll, scroll_to_far_row, viewport_rows,
    window_from_scroll,
};
use search::{on_search_input, on_search_key, take_suggestion};
use selection::{
    announce_if_cleared, announce_toggle, dispatch_keys, dispatch_selection, keyed, pick_all,
    record_at, select_in_tree, select_only, selection_detail, settle_selection, show_picked,
    shows_selection, toggle_all, toggle_row, toggled_message,
};
pub(crate) use toolbar_items::set_toolbar;
use tree_path::{active_tree, run_tree, toggle_tree};
use view::{Restore, apply_view, applying_view, current_query, restore_then_query, to_js};
pub(crate) use view::{
    current_view, dispatch_view, prepare_print, read_query, read_view, write_view,
};

/// Registers `<opengrid-grid>`; safe to call more than once.
pub(crate) fn define_grid() -> Result<(), JsValue> {
    define(
        GRID_TAG,
        grid::OBSERVED,
        on_connected,
        on_disconnected,
        on_attribute_changed,
    )
}

/// Attaches a data provider to a grid host.
///
/// Shared with the table: [`crate::element::set_provider`] dispatches on the tag
/// name and calls this once the provider is stored.
pub(crate) fn start(host: &HtmlElement) {
    // Another provider may answer the same source name with other types.
    if let Some(runtime) = runtime(host) {
        let mut runtime = runtime.borrow_mut();
        runtime.query.known.clear();
        runtime.query.derived.clear();
        // Nor are its groups, nodes and facet values the old one's.
        runtime.forget_source();
    }
    editing::describe_source(host);
    ensure_skeleton(host);
    render(host, false);
    run_query(host, QueryKind::Data, false);
}

thread_local! {
    static RUNTIMES: RefCell<HashMap<u32, Rc<RefCell<GridRuntime>>>> =
        RefCell::new(HashMap::new());
}

/// The paging buttons in the order they stand in the pager.
const PAGER_BUTTONS: [&str; 4] = ["page-first", "page-previous", "page-next", "page-last"];

/// Whether the `row-key` field is outside the shown columns: fetched with
/// every window, never drawn (issues #495, #529).
fn row_key_hidden(host: &HtmlElement) -> bool {
    row_key_of(host).is_some_and(|key| !columns_of(host).iter().any(|name| name == key.as_str()))
}

/// Whether the `row-muted` field is outside the shown columns: fetched with
/// every window, never drawn (issue #534).
fn row_muted_hidden(host: &HtmlElement) -> bool {
    row_muted_of(host)
        .is_some_and(|field| !columns_of(host).iter().any(|name| name == field.as_str()))
}

/// The ids of the records in these slices — `(keys, offset, limit)`: rows of
/// the group with these keys, as a window's [`grouping::Fetch`], or with no
/// keys rows of the whole result — asked of the source in the grid's order.
/// `all` is every row of the filter: any order will do, as long as it is
/// total. `None` when the source fails (said in the status line) or when
/// another result has come meanwhile: the slices were cut from the old one.
async fn ids_of(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    slices: Vec<(Vec<opengrid_json::Json>, u64, u64)>,
    all: bool,
) -> Option<Vec<String>> {
    let provider = provider(host)?;
    let source = host.get_attribute(DATASOURCE_ATTRIBUTE)?;
    let key_name = row_key_of(host)?;
    let columns = columns_of(host);
    let mode = host.get_attribute(MODE_ATTRIBUTE).unwrap_or_default();
    let (mut sorts, filter, epoch) = {
        let borrowed = runtime.borrow();
        (
            borrowed.state.sort_keys(),
            effective_filter(host, &borrowed, None).ok()?,
            borrowed.query.epoch,
        )
    };
    // The same total order the rows of a group are paged under (S6).
    if sorts.is_empty() {
        sorts.push((columns.first()?.clone(), "asc"));
    }
    let mut ids = Vec::new();
    for (keys, offset, limit) in slices {
        let scoped = match runtime.borrow().outline.grouping.as_ref() {
            Some(grouping) => grouping.filter_for(&keys, filter.as_ref()),
            None => filter.clone(),
        };
        // Every row of the filter comes in pieces, and pieces need a total
        // order: the key ends every tie. A range keeps the order its rows
        // are shown in.
        let mut sorts = sorts.clone();
        if all && !sorts.iter().any(|(field, _)| field == key_name.as_str()) {
            sorts.push((key_name.as_str().to_owned(), "asc"));
        }
        let mut at = offset;
        while at < offset + limit {
            // The largest `limit` a query may ask.
            let piece = (offset + limit - at).min(crate::tree::MAX_LEVEL);
            let query = grid::query_json(
                &source,
                &select_of(host),
                &sorts,
                scoped.as_ref(),
                at,
                piece,
            );
            let result = match ask_uncounted(host, &provider, &query, &mode).await {
                Ok(result) => result,
                Err(message) => {
                    announce(host, &texts(host).error(&message));
                    return None;
                }
            };
            if runtime.borrow().query.epoch != epoch {
                return None;
            }
            let col = result
                .schema
                .fields()
                .iter()
                .position(|field| field.name == key_name)?;
            ids.extend(result.columns.get(col)?.iter().map(grouping::key_id));
            at += piece;
        }
    }
    Some(ids)
}

/// Installs the delegated `keydown`, `focusin`, `click` and capture-phase
/// `scroll` listeners once.
fn add_listeners(root: &ShadowRoot) {
    let keydown = Closure::<dyn FnMut(KeyboardEvent)>::new(on_key_down).into_js_value();
    let _ = root.add_event_listener_with_callback("keydown", keydown.unchecked_ref());
    let focusin = Closure::<dyn FnMut(Event)>::new(on_focus_in).into_js_value();
    let _ = root.add_event_listener_with_callback("focusin", focusin.unchecked_ref());
    // WebKit fires `focus` and no `focusin` when script gives a date or time
    // field the focus (#379). `focus` does not bubble, so it is heard on the way
    // down, and only for those fields: every other control fires both, and
    // would be handled twice.
    let focus = Closure::<dyn FnMut(Event)>::new(on_focus_without_focusin).into_js_value();
    let _ = root.add_event_listener_with_callback_and_bool("focus", focus.unchecked_ref(), true);
    // The "Clear" button of the filter row needs a click handler; keyboard
    // activation fires a click too, so one listener covers both.
    let click = Closure::<dyn FnMut(Event)>::new(on_filter_clear).into_js_value();
    let _ = root.add_event_listener_with_callback("click", click.unchecked_ref());
    // Choosing an operator changes what the value field means — "has no value"
    // takes none — so the controls follow the choice at once instead of at the
    // next frame.
    let change = Closure::<dyn FnMut(Event)>::new(on_filter_change).into_js_value();
    let _ = root.add_event_listener_with_callback("change", change.unchecked_ref());
    // The search field follows the typing: its hint and its suggestions.
    let input = Closure::<dyn FnMut(Event)>::new(on_search_input).into_js_value();
    let _ = root.add_event_listener_with_callback("input", input.unchecked_ref());
    // Scroll does not bubble, but a capture listener on the shadow root sees the
    // viewport's scroll events.
    // What the page's validators say while the reader types (issue #188).
    let validating = Closure::<dyn FnMut(Event)>::new(validate::on_editor_event).into_js_value();
    let _ = root.add_event_listener_with_callback("input", validating.unchecked_ref());
    let _ = root.add_event_listener_with_callback("change", validating.unchecked_ref());
    let typing = Closure::<dyn FnMut(Event)>::new(combo::on_input).into_js_value();
    let _ = root.add_event_listener_with_callback("input", typing.unchecked_ref());
    // The filter row follows the typing, after a pause (issue #571).
    let filtering = Closure::<dyn FnMut(Event)>::new(on_filter_input).into_js_value();
    let _ = root.add_event_listener_with_callback("input", filtering.unchecked_ref());
    let copied = Closure::<dyn FnMut(Event)>::new(range::on_copy).into_js_value();
    let _ = root.add_event_listener_with_callback("copy", copied.unchecked_ref());
    // WebKit and Firefox aim the event at the host, past the shadow root.
    let _ = root
        .host()
        .add_event_listener_with_callback("copy", copied.unchecked_ref());
    // Taps, double-clicks, long-presses and the range (issues #327, #524).
    pointer::add_listeners(root);
    let focusout = Closure::<dyn FnMut(Event)>::new(template::on_focus_out).into_js_value();
    let _ = root.add_event_listener_with_callback("focusout", focusout.unchecked_ref());
    let pasted = Closure::<dyn FnMut(Event)>::new(paste::on_paste).into_js_value();
    let _ = root.add_event_listener_with_callback("paste", pasted.unchecked_ref());
    let scroll = Closure::<dyn FnMut(Event)>::new(on_scroll).into_js_value();
    let _ = root.add_event_listener_with_callback_and_bool("scroll", scroll.unchecked_ref(), true);
    // The end of a fling or a thumb drag takes the bubble away (issue #525).
    let ended = Closure::<dyn FnMut(Event)>::new(orientation::on_scroll_end).into_js_value();
    let _ =
        root.add_event_listener_with_callback_and_bool("scrollend", ended.unchecked_ref(), true);
}

/// A click on one of the paging buttons.
///
/// Returns whether it was one, so the shared click listener can stop there.
fn on_pager_click(host: &HtmlElement, target: &Element) -> bool {
    let Ok(Some(button)) = target.closest("button[part^=\"page-\"]") else {
        return false;
    };
    let Some(part) = button.get_attribute("part") else {
        return false;
    };
    let Some(size) = grid::parse_page_size(host.get_attribute(PAGE_SIZE_ATTRIBUTE).as_deref())
    else {
        return false;
    };
    let Some(runtime) = runtime(host) else {
        return false;
    };

    let pages = {
        let borrowed = runtime.borrow();
        grid::Paging::count(borrowed.state.total_count(), size)
    };
    let current = runtime.borrow().query.page;
    let next = match part.as_str() {
        "page-first" => 0,
        "page-previous" => current.saturating_sub(1),
        "page-next" => (current + 1).min(pages - 1),
        "page-last" => pages - 1,
        _ => return false,
    };
    if next == current {
        return true;
    }
    {
        let mut borrowed = runtime.borrow_mut();
        borrowed.query.page = next;
        // The focus goes to the first cell of the new page: leaving it on a row
        // that no longer exists drops it to the document.
        borrowed.set_active(ActiveCell::Data(CellRef::new(next * size, 0)));
    }
    // A page change is a different set of rows, so it announces.
    //
    // It has to say *which* page: the row count does not change when you turn
    // one, so without this the line reads "60 matches" before and after and the
    // only thing that moved is invisible to anyone not looking at the pager.
    // `page_of` is the pager's own wording, so the label and the announcement
    // cannot drift apart. `set_notice` carries it across the query that follows
    // (the result line would otherwise wipe it out before it was read).
    let message = texts(host).page_of(next + 1, pages);
    runtime.borrow_mut().state.set_notice(message);
    run_query(host, QueryKind::Data, true);
    true
}

/// What the grid is rendering: one page, or the whole virtualized result.
fn paging_of(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) -> grid::Paging {
    let total = runtime.borrow().state.total_count();
    match grid::parse_page_size(host.get_attribute(PAGE_SIZE_ATTRIBUTE).as_deref()) {
        Some(size) => grid::Paging::page(runtime.borrow().query.page, size, total),
        // The rows the reader added count (issue #183).
        None => grid::Paging::whole(runtime.borrow().state.row_count()),
    }
}

/// Draws the grid again without asking the source anything.
///
/// What changed is how the values are written, not which ones there are.
pub(crate) fn rerender(host: &HtmlElement) {
    render(host, false);
}

/// Stores the page's items of the cell menu (issue #524).
pub(crate) fn set_cell_actions(host: &HtmlElement, actions: &JsValue) {
    cell_menu::set_cell_actions(host, actions);
}

/// Where `set_actions` stores what the page supplied.
pub(crate) const ACTIONS_KEY: &str = "__opengridActions";

/// The actions the page supplied (issue #189): `[{ id, label }]`, in order. An
/// entry without both is left out — an action nobody can name has no button.
fn actions_of(host: &HtmlElement) -> Vec<grid::Action> {
    let Ok(list) = js_sys::Reflect::get(host.as_ref(), &JsValue::from_str(ACTIONS_KEY)) else {
        return Vec::new();
    };
    let Ok(list) = list.dyn_into::<js_sys::Array>() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|entry| {
            let text = |name: &str| {
                js_sys::Reflect::get(&entry, &JsValue::from_str(name))
                    .ok()
                    .and_then(|value| value.as_string())
                    .filter(|value| !value.is_empty())
            };
            Some(grid::Action {
                id: text("id")?,
                label: text("label")?,
            })
        })
        .collect()
}

/// Stores the page's actions and draws the columns (issue #189).
pub(crate) fn set_actions(host: &HtmlElement, actions: &JsValue) {
    let _ = js_sys::Reflect::set(host.as_ref(), &JsValue::from_str(ACTIONS_KEY), actions);
    let Some(runtime) = runtime(host) else {
        return;
    };
    if host.shadow_root().is_none() {
        return;
    }
    // Part of the one-time skeleton: new columns are a new skeleton, around the
    // same state.
    let had_focus = reskeleton(host, &runtime);
    run_query(host, QueryKind::Data, had_focus);
}

/// Whether row `row` is a record an action may name: not a group header and
/// not the total.
fn is_record(runtime: &GridRuntime, row: u64) -> bool {
    runtime
        .outline
        .grouping
        .as_ref()
        .is_none_or(|grouping| matches!(grouping.item_at(row), Some(grouping::Item::Row { .. })))
}

/// Fires `opengrid-row-action` for the action at `index` on `row`.
fn fire_action(host: &HtmlElement, row: u64, index: usize) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let Some(action) = actions_of(host).into_iter().nth(index) else {
        return;
    };
    let key = {
        let borrowed = runtime.borrow();
        if !is_record(&borrowed, row) {
            return;
        }
        row_key_js(host, &borrowed.state, row)
    };
    let detail = js_sys::Object::new();
    if let Some(key) = key {
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("key"), &key);
    }
    for (name, value) in [
        ("id", JsValue::from_str(&action.id)),
        ("row", JsValue::from_f64(row as f64)),
    ] {
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str(name), &value);
    }
    crate::element::dispatch(host, ROW_ACTION_EVENT, &detail);
}

/// A click on an action button.
fn on_action_click(host: &HtmlElement, target: &Element) -> bool {
    let Ok(Some(cell)) = target.closest("td[part=\"action-cell\"]") else {
        return false;
    };
    let (Some(row), Some(col)) = (
        cell.get_attribute("data-row")
            .and_then(|row| row.parse::<u64>().ok()),
        cell.get_attribute("data-col")
            .and_then(|col| col.parse::<usize>().ok()),
    ) else {
        return true;
    };
    if let Some(runtime) = runtime(host) {
        let first = runtime.borrow().state.schema().len();
        if let Some(index) = col.checked_sub(first) {
            fire_action(host, row, index);
        }
    }
    true
}

/// [`crate::element::get_export_headers`] (issue #353).
pub(crate) fn export_headers(host: &HtmlElement) -> std::collections::BTreeMap<String, String> {
    print::export_headers(host)
}

/// [`crate::element::refresh`] (issue #328).
pub(crate) fn refresh(host: &HtmlElement) {
    live::refresh(host);
}

#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function __opengrid_numbers(values) {
    const list = new Array(values.length);
    for (let at = 0; at < list.length; at += 1) {
        list[at] = values[at];
    }
    return list;
}
// A `lang` that is no language tag (`de_DE`) makes `toLocaleString` throw: the
// browser's language stands in for it.
export function __opengrid_localized(value, lang, options) {
    try {
        return value.toLocaleString(lang || undefined, options);
    } catch {
        return value.toLocaleString(undefined, options);
    }
}
")]
extern "C" {
    #[wasm_bindgen::prelude::wasm_bindgen(js_name = __opengrid_numbers)]
    fn numbers_to_array(values: &[f64]) -> js_sys::Array;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name = __opengrid_localized)]
    fn localized(value: f64, lang: &str, options: &JsValue) -> String;
}

/// `value` as the page writes numbers: in the language of the page around
/// `host`, or the browser's. `options` are `Intl.NumberFormat`'s.
fn page_number(host: &HtmlElement, value: f64, options: &JsValue) -> String {
    let lang = host
        .closest("[lang]")
        .ok()
        .flatten()
        .and_then(|owner| owner.get_attribute("lang"))
        .unwrap_or_default();
    localized(value, lang.trim(), options)
}

/// Updates the existing table's `aria-label` after a label change.
fn update_label(root: &ShadowRoot, label: Option<&str>) {
    let Ok(Some(table)) = root.query_selector("table") else {
        return;
    };
    match mirror_label(label) {
        Some((name, value)) => {
            let _ = table.set_attribute(name, value);
        }
        None => {
            let _ = table.remove_attribute(ARIA_LABEL_ATTRIBUTE);
        }
    }
}

// ---------------------------------------------------------------------------
// Grouping
// ---------------------------------------------------------------------------

/// The grouping the attributes ask for, or why it cannot be had.
///
/// `Ok(None)`: no `group-by`. `Err`: a sentence for the status line — more than
/// three levels, a column the grid does not show, or paging, which grouping
/// cannot live beside (paging excludes virtualization, and the group arithmetic
/// presupposes it).
fn grouping_of(host: &HtmlElement) -> Result<Option<Grouping>, String> {
    let raw = host.get_attribute(grid::GROUP_BY_ATTRIBUTE);
    let texts = texts(host);
    let by = grouping::parse_group_by(raw.as_deref()).map_err(|all| texts.group_invalid(&all))?;
    if by.is_empty() {
        return Ok(None);
    }
    // A tree is its own hierarchy: grouping beside it is not used, and said.
    if tree_of(host).is_ok_and(|tree| tree.is_some()) {
        return Err(texts.tree_group_ignored.clone());
    }
    let shown = columns_of(host);
    if let Some(missing) = by.iter().find(|name| !shown.contains(name)) {
        return Err(texts.group_invalid(missing));
    }
    if is_paging(host) {
        return Err(format!(
            "{} ({PAGE_SIZE_ATTRIBUTE})",
            texts.group_invalid(&by.join(","))
        ));
    }
    Ok(Some(Grouping::new(by)))
}

/// Whether the grid is grouped right now.
fn is_grouped(host: &HtmlElement) -> bool {
    runtime(host).is_some_and(|runtime| runtime.borrow().outline.grouping.is_some())
}

/// Whether `active` is a data row of a grouped grid that may be edited: the
/// grid has a `row-key` (an edit names its record, not a display position) and
/// the position is a row, not a group header or the total (issue #190).
fn editable_group_row(host: &HtmlElement, active: ActiveCell) -> bool {
    let Some(runtime) = runtime(host) else {
        return false;
    };
    let borrowed = runtime.borrow();
    has_row_key(host)
        && matches!(active, ActiveCell::Data(_))
        && active.row().is_some_and(|row| {
            matches!(
                borrowed
                    .outline
                    .grouping
                    .as_ref()
                    .and_then(|grouping| grouping.item_at(row)),
                Some(grouping::Item::Row { .. })
            )
        })
}

/// Whether the grid is a tree right now.
fn is_tree(host: &HtmlElement) -> bool {
    runtime(host).is_some_and(|runtime| runtime.borrow().outline.tree.is_some())
}

/// The tree the attributes ask for, or why it cannot be had.
///
/// `Ok(None)`: no `tree`. `Err`: beside `page-size` — a level is loaded whole
/// and the display list scrolls, so there is no page to cut (issue #135).
fn tree_of(host: &HtmlElement) -> Result<Option<Tree>, String> {
    let Some(parent) = host
        .get_attribute(grid::TREE_ATTRIBUTE)
        .filter(|parent| !parent.trim().is_empty())
    else {
        return Ok(None);
    };
    if is_paging(host) {
        return Err(texts(host).tree_refused.clone());
    }
    let key = host
        .get_attribute(grid::TREE_KEY_ATTRIBUTE)
        .filter(|key| !key.trim().is_empty())
        .unwrap_or_else(|| "id".to_owned());
    Ok(Some(Tree::new(key.trim(), parent.trim())))
}

/// Takes a new `group-by`: starts at the top, drops the selection, and says it
/// when the grouping is refused — once, riding with the next result.
fn regroup(host: &HtmlElement) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let pool = pool_of(host);
    let grouping = grouping_of(host);
    // The focus goes with the active cell, but only if it was in the table:
    // from a toolbar button or a closing menu it stays where it is (#345).
    let in_table = host.shadow_root().is_some_and(|root| {
        root.active_element()
            .is_some_and(|focused| focused.closest("td, th").ok().flatten().is_some())
    });
    let dropped = {
        let mut borrowed = runtime.borrow_mut();
        borrowed.outline.grouping = grouping.clone().ok().flatten();
        borrowed.outline.groups_filter = None;
        borrowed.state.set_window(Window::new(0, pool));
        // A row means something else once the list is grouped differently:
        // the cell goes to its column's header. A header or a band is still
        // there, and stays the active cell — the one a column menu came from.
        let active = match borrowed.active {
            ActiveCell::Data(cell) => ActiveCell::Header { col: cell.col },
            ActiveCell::Select { .. } => ActiveCell::Header { col: 0 },
            kept
            @ (ActiveCell::Header { .. } | ActiveCell::Band { .. } | ActiveCell::SelectAll) => kept,
        };
        borrowed.set_active(active);
        // A selection by key names records and stays from one grouping to the
        // next (issue #322); the result shows it where they sit then — or
        // drops it, when the grid is ungrouped now ([`settle`]). A selection
        // of positions cannot follow into a display list, where a position
        // is a header as often as a row: it is dropped, and said.
        let dropped = if borrowed.selection.picked.is_empty() {
            !borrowed.state.invalidate_selection().is_empty()
        } else {
            borrowed.state.set_selection(Vec::new());
            false
        };
        if let Err(message) = &grouping {
            borrowed.state.set_notice(message.clone());
        }
        dropped
    };
    if dropped {
        dispatch_selection(host, &[]);
    }
    let viewport = runtime.borrow().scroll.viewport.clone();
    if let Some(viewport) = viewport {
        viewport.set_scroll_top(0);
    }
    run_query(host, QueryKind::Data, in_table);
    dispatch_view(host);
}

/// The aggregates the groups show, and what could not be had.
///
/// Per shown column: the reader's choice from the view, else what `set_columns`
/// configured, else **nothing** — a default "sum every number" would sum the
/// ids. A choice the column's type does not allow (a sum over text) is named,
/// not tried: the view is checked against names when it is set, but types are
/// only known once a result has come.
fn effective_aggregates(
    host: &HtmlElement,
    schema: &opengrid_types::Schema,
    choice: &std::collections::BTreeMap<String, presentation::Summary>,
) -> (Vec<(String, presentation::Summary)>, Vec<String>) {
    let configured = presentation::styles(host);
    let mut chosen = Vec::new();
    let mut refused = Vec::new();
    for field in schema.fields() {
        let name = field.name.as_str();
        let Some(function) = choice
            .get(name)
            .copied()
            .or_else(|| configured.get(name).and_then(|column| column.aggregate))
        else {
            continue;
        };
        // A lookup column is counted and nothing else (issue #326).
        let lookup = configured.lookup(name).is_some();
        if presentation::aggregates_of(field.data_type, lookup).contains(&function) {
            chosen.push((name.to_owned(), function));
        } else {
            refused.push(format!(
                "{name}: {} is not an aggregate for {}",
                function.as_str(),
                if lookup {
                    "a lookup column"
                } else {
                    "this type"
                }
            ));
        }
    }
    (chosen, refused)
}

/// Runs one query through the provider and reads its result.
///
/// Counted for the footer (issue #33); the facets count theirs themselves and
/// ask through [`ask_uncounted`].
async fn ask(
    host: &HtmlElement,
    provider: &Rc<dyn crate::dom::provider::DataProvider>,
    runtime: &Rc<RefCell<GridRuntime>>,
    query: &str,
    mode: &str,
) -> Result<opengrid_datasource::QueryResult, String> {
    runtime.borrow_mut().query.queries += 1;
    ask_uncounted(host, provider, query, mode).await
}

/// [`ask`] without counting the query.
///
/// Every query of the grid passes here, so here it is measured (issue #70):
/// the round trip, and the answer's size as it arrived — reported on the
/// element as `opengrid-query`.
async fn ask_uncounted(
    host: &HtmlElement,
    provider: &Rc<dyn crate::dom::provider::DataProvider>,
    query: &str,
    mode: &str,
) -> Result<opengrid_datasource::QueryResult, String> {
    // The page's collation (S4a) on the text keys of whatever is asked.
    let query = collated(host, query.to_owned());
    let started = now();
    let answered = JsFuture::from(provider.execute(&query, mode)).await;
    measured(host, provider.kind(), started, answered)
}

// ---------------------------------------------------------------------------
// The empty state
// ---------------------------------------------------------------------------
