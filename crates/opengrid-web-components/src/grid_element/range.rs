//! A block of cells, marked and copied (issue #327).
//!
//! `Shift`+arrows on a data cell — or `Shift`+click, or dragging — mark the
//! rectangle between where it began and where the focus is, announced as a
//! size ("3 by 4 cells") and drawn with `data-range` on its cells. `Ctrl`/`Cmd`
//! +`C` puts it on the clipboard as values, tab-separated
//! ([`opengrid_grid::range`]); the row selection (`Shift`+`Space`) is another
//! thing and stays as it was, so no cell says `aria-selected` for it.
//!
//! A range is positions, so it ends with any key that moves or edits, with a
//! click elsewhere and with another result for the whole query. It is off while
//! grouped and in a tree, where a position is not a place. A copy covers the
//! rows that are loaded; a range that reaches past them says so and copies
//! nothing.

use super::*;

use opengrid_grid::{CellRange, range};

/// Whether ranges are allowed at all: plain rows, as a paste is.
fn allowed(host: &HtmlElement) -> bool {
    !is_grouped(host) && !is_tree(host)
}

/// Forgets the range and takes its marks off.
fn clear(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    if runtime.borrow_mut().selection.range.take().is_some() {
        paint(host);
    }
}

/// The focus moved by something other than the range's own keys and clicks — a
/// click elsewhere, a script, a `Tab` back in: the block ends. A focus on the
/// cell the block's edge is on is the block's own.
pub(super) fn on_focus(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, active: ActiveCell) {
    let edge = runtime.borrow().selection.range.map(|range| range.focus);
    if edge.is_some() && active.data() != edge {
        clear(host, runtime);
    }
}

/// Draws the range on the cells in view: `data-range` on each, and `data-ranging`
/// on the table, which keeps the browser from selecting text while one is marked.
pub(super) fn paint(host: &HtmlElement) {
    let (Some(runtime), Some(root)) = (runtime(host), host.shadow_root()) else {
        return;
    };
    let range = runtime.borrow().selection.range;
    if let Ok(Some(table)) = root.query_selector("table") {
        if range.is_some() {
            let _ = table.set_attribute("data-ranging", "");
        } else {
            let _ = table.remove_attribute("data-ranging");
        }
    }
    let Ok(cells) = root.query_selector_all("td[data-row][data-col]") else {
        return;
    };
    for index in 0..cells.length() {
        let Some(td) = cells
            .item(index)
            .and_then(|node| node.dyn_into::<Element>().ok())
        else {
            continue;
        };
        let inside =
            cell_of(&td).is_some_and(|cell| range.is_some_and(|range| range.contains(cell)));
        match (inside, td.has_attribute("data-range")) {
            (true, false) => {
                let _ = td.set_attribute("data-range", "");
            }
            (false, true) => {
                let _ = td.remove_attribute("data-range");
            }
            _ => {}
        }
    }
    // The footer says the range's size and sums, or the focus's place (#525).
    super::orientation::show(host);
}

pub(super) fn cell_of(td: &Element) -> Option<CellRef> {
    Some(CellRef::new(
        td.get_attribute("data-row")?.parse().ok()?,
        td.get_attribute("data-col")?.parse().ok()?,
    ))
}

/// Says the size of the range in the status line.
fn announce_size(host: &HtmlElement, range: &CellRange) {
    if range.is_single() {
        return;
    }
    let (rows, cols) = range.size();
    announce(host, &texts(host).range_size(rows, cols));
}

/// What `Ctrl`/`Cmd`+`C` copies: the marked block, else the one focused data
/// cell (issue #568) — the same text the cell menu's `Copy` puts on the
/// clipboard. Nothing while an editor is open: its field copies as a field.
fn copy_block(runtime: &Rc<RefCell<GridRuntime>>) -> Option<opengrid_grid::CellRange> {
    let borrowed = runtime.borrow();
    if let Some(range) = borrowed.selection.range.filter(|range| !range.is_single()) {
        return Some(range);
    }
    match borrowed.active {
        ActiveCell::Data(cell) if borrowed.state.editing().is_none() => {
            Some(opengrid_grid::CellRange::new(cell, cell))
        }
        _ => None,
    }
}

/// Takes the range keys: `Shift`+arrow extends, anything else that moves or
/// edits ends it. `true` when the key is spent.
pub(super) fn on_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
) -> bool {
    let key = event.key();
    // A modifier on its own, and the copy itself, leave the range alone.
    if matches!(
        key.as_str(),
        "Shift" | "Control" | "Meta" | "Alt" | "ContextMenu"
    ) {
        return false;
    }
    if (event.ctrl_key() || event.meta_key()) && key.eq_ignore_ascii_case("c") {
        if copy_block(runtime).is_some() {
            copy_fallback(host, runtime);
        }
        return false;
    }
    let (rows, cols) = match key.as_str() {
        "ArrowUp" => (-1i64, 0i64),
        "ArrowDown" => (1, 0),
        "ArrowLeft" => (0, -1),
        "ArrowRight" => (0, 1),
        _ => (0, 0),
    };
    let extends = event.shift_key()
        && !event.ctrl_key()
        && !event.meta_key()
        && !event.alt_key()
        && (rows, cols) != (0, 0);
    let ActiveCell::Data(cell) = active else {
        clear(host, runtime);
        return false;
    };
    if !extends || !allowed(host) {
        clear(host, runtime);
        return false;
    }
    event.prevent_default();
    let (anchor, from, row_count, col_count) = {
        let borrowed = runtime.borrow();
        let from = borrowed.selection.range.map_or(cell, |range| range.focus);
        let anchor = borrowed.selection.range.map_or(cell, |range| range.anchor);
        (
            anchor,
            from,
            borrowed.state.row_count(),
            borrowed.state.schema().len(),
        )
    };
    if row_count == 0 || col_count == 0 {
        return true;
    }
    let row = (from.row as i64 + rows).clamp(0, row_count as i64 - 1) as u64;
    let col = (from.col as i64 + cols).clamp(0, col_count as i64 - 1) as usize;
    let target = CellRef::new(row, col);
    if matches!(runtime.borrow().state.row_kind(row), RowKind::Draft) {
        return true;
    }
    let next = CellRange::new(anchor, target);
    runtime.borrow_mut().selection.range = Some(next);
    history::focus_after(host, runtime, Some(target));
    // `focus_after` may have redrawn or asked for another window; the marks
    // follow either way.
    paint(host);
    announce_size(host, &next);
    true
}

/// The cell under a pointer event, if it is a data cell of the grid and not a
/// field in it.
pub(super) fn data_cell(event: &Event) -> Option<(HtmlElement, CellRef, Element)> {
    let root = current_shadow_root(event)?;
    let host = root.host().dyn_into::<HtmlElement>().ok()?;
    let target = event.target()?.dyn_into::<Element>().ok()?;
    let td = cell_element(&target)?;
    let cell = cell_of(&td)?;
    Some((host, cell, td))
}

/// The data cell `target` is in, unless it is in a field or a button there.
pub(super) fn cell_element(target: &Element) -> Option<Element> {
    if target
        .closest("input, select, textarea, button, [part=\"editor\"]")
        .ok()
        .flatten()
        .is_some()
    {
        return None;
    }
    target.closest("td[data-row][data-col]").ok().flatten()
}

/// The main button went down on `cell`: `Shift` marks from where the focus
/// stands, anything else may begin a drag.
pub(super) fn press(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    cell: CellRef,
    mouse: &web_sys::MouseEvent,
) {
    if mouse.button() != 0 || !allowed(host) {
        return;
    }
    // With the selection column on, `Ctrl`/`Cmd`+click toggles the row (issue
    // #566): the pointer path to what `Space` does. On a Mac `Ctrl`+click is
    // the context menu, so there it is `Cmd` alone.
    if shows_selection(host) && (mouse.meta_key() || (mouse.ctrl_key() && !is_apple())) {
        toggle_row(host, runtime, cell.row, false);
        return;
    }
    if mouse.shift_key() {
        // The rows from the last one toggled to this one are selected too
        // (issue #566), beside the block of cells.
        if shows_selection(host) {
            toggle_row(host, runtime, cell.row, true);
        }
        // From where the focus stands (or the range began) to the cell.
        let anchor = {
            let borrowed = runtime.borrow();
            borrowed
                .selection
                .range
                .map(|range| range.anchor)
                .or_else(|| borrowed.active.data())
        };
        if let Some(anchor) = anchor {
            let next = CellRange::new(anchor, cell);
            runtime.borrow_mut().selection.range = Some(next);
            runtime.borrow_mut().selection.drag_from = None;
            paint(host);
            announce_size(host, &next);
        }
        return;
    }
    begin_drag(host, runtime, cell);
}

/// Whether this is an Apple platform, where `Ctrl`+click is a right click.
fn is_apple() -> bool {
    web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window, &"navigator".into()).ok())
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"platform".into()).ok())
        .and_then(|platform| platform.as_string())
        .is_some_and(|platform| platform.starts_with("Mac") || platform.starts_with("iP"))
}

/// A drag may begin at `cell`: the old block ends.
pub(super) fn begin_drag(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, cell: CellRef) {
    if !allowed(host) {
        return;
    }
    runtime.borrow_mut().selection.drag_from = Some(cell);
    clear(host, runtime);
}

/// The pointer is over `cell` while a drag is on; `held` is whether the
/// button (or the finger) is still down.
pub(super) fn drag_over(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    cell: CellRef,
    held: bool,
) {
    let from = runtime.borrow().selection.drag_from;
    let Some(from) = from else {
        return;
    };
    // A button let go outside the grid never reached `pointerup`.
    if !held {
        runtime.borrow_mut().selection.drag_from = None;
        return;
    }
    let next = CellRange::new(from, cell);
    if runtime.borrow().selection.range == Some(next)
        || (next.is_single() && runtime.borrow().selection.range.is_none())
    {
        return;
    }
    runtime.borrow_mut().selection.range = Some(next);
    if let Some(selection) =
        web_sys::window().and_then(|window| window.get_selection().ok().flatten())
    {
        let _ = selection.remove_all_ranges();
    }
    paint(host);
}

/// The drag ends: its block is said once.
pub(super) fn end_drag(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    let dragged = runtime.borrow_mut().selection.drag_from.take().is_some();
    let range = runtime.borrow().selection.range;
    if dragged && let Some(range) = range {
        announce_size(host, &range);
    }
}

thread_local! {
    /// Whether the browser sent a `copy` event for the key just pressed.
    static COPY_SEEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The text of a block as values, or `None` — with the sentence said — when it
/// reaches rows that are not loaded.
pub(super) fn copy_text(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    block: opengrid_grid::CellRange,
) -> Option<String> {
    let texts = texts(host);
    let text = {
        let borrowed = runtime.borrow();
        let (first_row, last_row) = block.rows();
        let (first_col, last_col) = block.cols();
        let lone = first_col == last_col;
        let mut lines: Vec<Vec<String>> = Vec::new();
        for row in first_row..=last_row {
            let mut line = Vec::new();
            for col in first_col..=last_col {
                let Some(value) = borrowed.state.cell(CellRef::new(row, col)) else {
                    drop(borrowed);
                    runtime
                        .borrow_mut()
                        .state
                        .set_notice(texts.range_unloaded.clone());
                    render(host, false);
                    return None;
                };
                let field = borrowed.state.schema().fields().get(col);
                let text_column = field.is_some_and(|field| field.data_type == DataType::Utf8);
                // What is copied is what a paste reads back: a scaled column's
                // scaled number, not the stored integer (issue #537).
                let plain =
                    match field.and_then(|field| number::scale_of(host, field.name.as_str())) {
                        Some(scale) => {
                            crate::formats::plain_text(&opengrid_grid::scaled::shown(value, scale))
                        }
                        None => crate::formats::plain_text(value),
                    };
                line.push(range::cell_text(&plain, text_column, lone));
            }
            lines.push(line);
        }
        range::block_text(&lines)
    };
    let (rows, cols) = block.size();
    let said = if block.is_single() {
        texts.cell_copied.clone()
    } else {
        texts.range_copied(rows, cols)
    };
    runtime.borrow_mut().state.set_notice(said);
    render(host, false);
    Some(text)
}

/// Puts `text` on the clipboard, where the browser offers `writeText`.
pub(super) fn write_clipboard(text: &str) {
    let Some(clipboard) = web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window, &"navigator".into()).ok())
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"clipboard".into()).ok())
        .filter(|clipboard| clipboard.is_object())
    else {
        return;
    };
    if let Ok(write) = js_sys::Reflect::get(&clipboard, &"writeText".into())
        .and_then(|write| write.dyn_into::<js_sys::Function>())
    {
        let _ = write.call1(&clipboard, &JsValue::from_str(text));
    }
}

/// Firefox sends no `copy` event for a key when nothing is selected: if none
/// came by the end of the task, the block goes to the clipboard directly.
pub(super) fn copy_fallback(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    COPY_SEEN.with(|seen| seen.set(false));
    let host = host.clone();
    let runtime = runtime.clone();
    let callback = Closure::once_into_js(move || {
        if COPY_SEEN.with(std::cell::Cell::get) {
            return;
        }
        let Some(block) = copy_block(&runtime) else {
            return;
        };
        if let Some(text) = copy_text(&host, &runtime, block) {
            write_clipboard(&text);
        }
    });
    if let Some(window) = web_sys::window() {
        let _ = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(), 0);
    }
}

/// `Ctrl`/`Cmd`+`C` with a range: the cells as tab-separated values, or — when
/// the range reaches rows that are not loaded — a sentence and nothing copied.
pub(super) fn on_copy(event: Event) {
    // Chromium aims the event at the cell, through the shadow root; WebKit and
    // Firefox aim it at the host. The first listener to act keeps the second.
    if event.default_prevented() {
        return;
    }
    let Some(current) = event.current_target() else {
        return;
    };
    let (root, host) = match current.dyn_into::<ShadowRoot>() {
        Ok(root) => {
            let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
                return;
            };
            (root, host)
        }
        Err(current) => {
            let Ok(host) = current.dyn_into::<HtmlElement>() else {
                return;
            };
            let Some(root) = host.shadow_root() else {
                return;
            };
            (root, host)
        }
    };
    // From a field — the filter row, the search, an open editor — the browser
    // copies as it always did. The focus says which, as the target of the
    // event is the host in some engines.
    if root.active_element().is_some_and(|active| {
        active
            .closest("input, select, textarea, [part=\"editor\"]")
            .ok()
            .flatten()
            .is_some()
    }) {
        return;
    }
    let Some(runtime) = runtime(&host) else {
        return;
    };
    let Some(block) = copy_block(&runtime) else {
        return;
    };
    COPY_SEEN.with(|seen| seen.set(true));
    let Some(text) = copy_text(&host, &runtime, block) else {
        event.prevent_default();
        return;
    };
    let Some(data) = event
        .dyn_ref::<web_sys::ClipboardEvent>()
        .and_then(|event| event.clipboard_data())
    else {
        return;
    };
    if data.set_data("text/plain", &text).is_err() {
        return;
    }
    event.prevent_default();
}
