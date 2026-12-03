//! Cell I/O: committing an edit, the save state and values a page writes, the cell redraws, and the description nodes cells point to.

use super::*;

/// `key` of `opengrid-cell-change`: the `row-key` field's value in the row,
/// `null` when the result does not carry the field — and `None`, no `key` at
/// all, without the attribute.
pub(super) fn row_key_js(host: &HtmlElement, state: &GridState, row: u64) -> Option<JsValue> {
    has_row_key(host).then(|| {
        state.row_key(row).map_or(JsValue::NULL, |value| {
            to_js(&opengrid_json::ToJson::to_json(value))
        })
    })
}

/// A key the page gave, read as a value of the `row-key` field's type.
pub(super) fn key_from_js(state: &GridState, key: &JsValue) -> Option<Value> {
    let data_type = state.row_key_type()?;
    if key.is_undefined() {
        return None;
    }
    let text = js_sys::JSON::stringify(key).ok().map(String::from)?;
    let json = opengrid_json::Json::parse(&text).ok()?;
    Value::from_json_typed(&json, &data_type).ok()
}

/// Makes what a cell says about itself a node it is described by.
///
/// A validation sentence and a tree's "context" were `aria-description`, which
/// is ARIA 1.3 draft with uneven support, and one attribute for two things: a
/// finding on a tree's first cell overwrote the context. They are hidden text
/// nodes now, in one hidden box in the shadow root, and a cell lists the ones
/// it has in `aria-describedby` — the established pair (ARIA 1.1). The frame
/// writes the cell's marks as patches; this runs after it, since a patch cannot
/// make a node of its own.
pub(super) fn sync_descriptions(host: &HtmlElement) {
    let (Some(runtime), Some(root), Some(document)) =
        (runtime(host), host.shadow_root(), host.owner_document())
    else {
        return;
    };
    let borrowed = runtime.borrow();
    let tree_context = texts(host);
    let Some(store) = description_store(&root, &document) else {
        return;
    };
    let mut wanted: Vec<String> = Vec::new();
    // Every cell that carries a finding is described by it — and by the
    // context, when the frame put that on it.
    if let Ok(cells) = root.query_selector_all("td[data-validation]") {
        for index in 0..cells.length() {
            let Some(td) = cells
                .item(index)
                .and_then(|node| node.dyn_into::<HtmlElement>().ok())
            else {
                continue;
            };
            let (Some(row), Some(col)) = (
                td.get_attribute("data-row")
                    .and_then(|row| row.parse().ok()),
                td.get_attribute("data-col")
                    .and_then(|col| col.parse().ok()),
            ) else {
                continue;
            };
            let Some(finding) = borrowed.state.finding(CellRef::new(row, col)) else {
                continue;
            };
            let id = format!("{}{row}-{col}", grid::FINDING_ID_PREFIX);
            description_node(&document, &store, &id, &finding.message, None);
            let mut ids: Vec<String> = td
                .get_attribute("aria-describedby")
                .unwrap_or_default()
                .split_whitespace()
                .filter(|token| !token.starts_with(grid::FINDING_ID_PREFIX))
                .map(str::to_owned)
                .collect();
            ids.push(id.clone());
            let _ = td.set_attribute("aria-describedby", &ids.join(" "));
            wanted.push(id);
        }
    }
    // A cell whose finding is gone loses its token — a tree's context stays.
    if let Ok(cells) = root.query_selector_all(r#"td[aria-describedby]:not([data-validation])"#) {
        for index in 0..cells.length() {
            let Some(td) = cells
                .item(index)
                .and_then(|node| node.dyn_into::<Element>().ok())
            else {
                continue;
            };
            let kept: Vec<String> = td
                .get_attribute("aria-describedby")
                .unwrap_or_default()
                .split_whitespace()
                .filter(|token| !token.starts_with(grid::FINDING_ID_PREFIX))
                .map(str::to_owned)
                .collect();
            if kept.is_empty() {
                let _ = td.remove_attribute("aria-describedby");
            } else {
                let _ = td.set_attribute("aria-describedby", &kept.join(" "));
            }
        }
    }
    // A further sort key's header is described by its place.
    if let Ok(headers) = root.query_selector_all("th[aria-describedby]") {
        for index in 0..headers.length() {
            let Some(th) = headers
                .item(index)
                .and_then(|node| node.dyn_into::<Element>().ok())
            else {
                continue;
            };
            let Some(id) = th.get_attribute("aria-describedby") else {
                continue;
            };
            let Some(position) = id
                .strip_prefix(grid::SORT_KEY_ID_PREFIX)
                .and_then(|position| position.parse().ok())
            else {
                continue;
            };
            description_node(
                &document,
                &store,
                &id,
                &tree_context.sort_key(position),
                Some(&tree_context.lang),
            );
            wanted.push(id);
        }
    }
    // A muted row is described by the page's word for it (issue #534).
    if root
        .query_selector(&format!(r#"[aria-describedby~="{}"]"#, grid::ROW_MUTED_ID))
        .ok()
        .flatten()
        .is_some()
    {
        description_node(
            &document,
            &store,
            grid::ROW_MUTED_ID,
            &tree_context.row_muted,
            Some(&tree_context.lang),
        );
        wanted.push(grid::ROW_MUTED_ID.to_owned());
    }
    let context = root
        .query_selector(&format!(
            r#"[aria-describedby~="{}"]"#,
            grid::TREE_CONTEXT_ID
        ))
        .ok()
        .flatten()
        .is_some();
    if context {
        description_node(
            &document,
            &store,
            grid::TREE_CONTEXT_ID,
            &tree_context.tree_context,
            Some(&tree_context.lang),
        );
        wanted.push(grid::TREE_CONTEXT_ID.to_owned());
    }
    // Nodes nothing refers to any more.
    let mut child = store.first_element_child();
    while let Some(node) = child {
        child = node.next_element_sibling();
        if !wanted.contains(&node.id()) {
            node.remove();
        }
    }
}

/// The hidden box the description nodes live in, made on first need.
fn description_store(root: &web_sys::ShadowRoot, document: &web_sys::Document) -> Option<Element> {
    if let Ok(Some(store)) = root.query_selector("[data-descriptions]") {
        return Some(store);
    }
    let store = document.create_element("div").ok()?;
    store.set_attribute("data-descriptions", "").ok()?;
    store.set_attribute("hidden", "").ok()?;
    root.append_child(&store).ok()?;
    Some(store)
}

/// One description node: made if it is not there, its words and language set.
fn description_node(
    document: &web_sys::Document,
    store: &Element,
    id: &str,
    text: &str,
    lang: Option<&str>,
) {
    let node = match store
        .query_selector(&format!(r#"[id="{id}"]"#))
        .ok()
        .flatten()
    {
        Some(node) => node,
        None => {
            let Ok(node) = document.create_element("span") else {
                return;
            };
            node.set_id(id);
            let _ = store.append_child(&node);
            node
        }
    };
    if node.text_content().as_deref() != Some(text) {
        node.set_text_content(Some(text));
    }
    match lang.filter(|lang| !lang.trim().is_empty()) {
        Some(lang) => {
            let _ = node.set_attribute("lang", lang);
        }
        None => {
            let _ = node.remove_attribute("lang");
        }
    }
}

/// Redraws one cell in place: the focused row's slot is pinned and the
/// renderer leaves it alone (point 17), so the page's word on a cell there
/// would otherwise wait for the focus to move.
pub(super) fn redraw_cell(host: &HtmlElement, cell: CellRef) {
    let (Some(runtime), Some(root)) = (runtime(host), host.shadow_root()) else {
        return;
    };
    let Ok(Some(td)) = root.query_selector(&format!(
        "td[data-row=\"{}\"][data-col=\"{}\"]",
        cell.row, cell.col
    )) else {
        return;
    };
    let borrowed = runtime.borrow();
    if borrowed.state.editing() != Some(cell) {
        let text = borrowed
            .state
            .cell(cell)
            .map(|value| formatter(host, borrowed.state.schema()).text(cell.col, value))
            .unwrap_or_default();
        td.set_text_content(Some(&text));
        let _ = td.remove_attribute("data-validating");
        combo::draw_cell(host, &td, cell);
    }
    if borrowed.state.is_changed(cell) {
        let _ = td.set_attribute("data-changed", "true");
    } else {
        let _ = td.remove_attribute("data-changed");
    }
    let _ = td.set_attribute(
        "part",
        borrowed
            .state
            .cell_state(cell)
            .map_or("cell", |state| state.part()),
    );
    match borrowed.state.cell_state(cell) {
        Some(state) => {
            let _ = td.set_attribute("data-state", state.as_str());
        }
        None => {
            let _ = td.remove_attribute("data-state");
        }
    }
    let lacking = borrowed.state.row_kind(cell.row) == RowKind::Draft
        && borrowed.state.added().missing().contains(&cell.col);
    // What a validator or the page said about the value (issue #188).
    let finding = borrowed.state.finding(cell);
    match &finding {
        Some(finding) => {
            let _ = td.set_attribute("data-validation", finding.level.as_str());
        }
        None => {
            let _ = td.remove_attribute("data-validation");
            // A tree's context is named by the same attribute (issue #135).
            if !is_tree(host) {
                let _ = td.remove_attribute("aria-describedby");
            }
        }
    }
    let found_error = finding
        .as_ref()
        .is_some_and(|finding| finding.level == opengrid_grid::Level::Error);
    if matches!(
        borrowed.state.cell_state(cell),
        Some(opengrid_grid::CellState::Error | opengrid_grid::CellState::Invalid)
    ) || lacking
        || found_error
    {
        let _ = td.set_attribute("aria-invalid", "true");
    } else {
        let _ = td.remove_attribute("aria-invalid");
    }
    drop(borrowed);
    sync_descriptions(host);
}

/// [`crate::element::set_cell_state`] (issue #153).
pub(crate) fn write_cell_state(
    host: &HtmlElement,
    key: &JsValue,
    column: &str,
    state: opengrid_grid::CellState,
    message: Option<String>,
) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let Ok(column) = opengrid_types::FieldName::new(column) else {
        return;
    };
    let Some(key) = key_from_js(&runtime.borrow().state, key) else {
        return;
    };
    let cell = {
        let mut borrowed = runtime.borrow_mut();
        // The sentence of an `invalid` cell stays with the record (issue #188).
        borrowed.state.set_cell_message(
            key.clone(),
            column.clone(),
            message
                .clone()
                .filter(|_| state == opengrid_grid::CellState::Invalid),
        );
        borrowed
            .state
            .set_cell_state(key.clone(), column.clone(), state)
    };
    // One live region (point 41): a failure is said in the status line,
    // politely, and the focus stays where the reader is.
    if matches!(
        state,
        opengrid_grid::CellState::Error | opengrid_grid::CellState::Invalid
    ) {
        if let Some(message) = message {
            runtime
                .borrow_mut()
                .state
                .set_cell_notice(key, column, message);
        }
    } else {
        // The cell is no longer failing: its sentence goes, if still the line's
        // (issue #635).
        runtime
            .borrow_mut()
            .state
            .withdraw_cell_notice(&key, &column);
    }
    render(host, false);
    if let Some(cell) = cell {
        redraw_cell(host, cell);
    }
}

/// [`crate::element::set_detail_renderer`] (issue #318).
pub(crate) fn set_detail_renderer(host: &HtmlElement, renderer: &JsValue) {
    detail::store(host, renderer);
}

/// [`crate::element::set_cell_templates`] (issue #317).
pub(crate) fn set_cell_templates(host: &HtmlElement, templates: &JsValue) {
    template::store(host, templates);
}

/// [`crate::element::set_validators`] (issue #188).
pub(crate) fn set_validators(host: &HtmlElement, validators: &JsValue) {
    validate::store(host, validators);
}

/// [`crate::element::set_values`] (issue #153).
pub(crate) fn write_values(host: &HtmlElement, values: &JsValue) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let Some(list) = values.dyn_ref::<js_sys::Array>() else {
        return;
    };
    let entries: Vec<(Value, opengrid_types::FieldName, Value)> = {
        let borrowed = runtime.borrow();
        let schema = borrowed.state.schema();
        list.iter()
            .filter_map(|entry| {
                let field =
                    |name: &str| js_sys::Reflect::get(&entry, &JsValue::from_str(name)).ok();
                let key = key_from_js(&borrowed.state, &field("key")?)?;
                let column = opengrid_types::FieldName::new(field("column")?.as_string()?).ok()?;
                let data_type = schema
                    .fields()
                    .iter()
                    .find(|candidate| candidate.name == column)?
                    .data_type;
                let value = field("value").filter(|value| !value.is_undefined())?;
                let text = js_sys::JSON::stringify(&value).ok().map(String::from)?;
                let json = opengrid_json::Json::parse(&text).ok()?;
                let value = Value::from_json_typed(&json, &data_type).ok()?;
                Some((key, column, value))
            })
            .collect()
    };
    let cells = runtime.borrow_mut().state.set_values(entries);
    render(host, false);
    for cell in cells {
        redraw_cell(host, cell);
    }
}

/// Writes an edited value into its cell, tells the page and — for a real cell,
/// not the new row's — remembers it for undo (issue #186).
#[allow(clippy::too_many_arguments)]
pub(super) fn commit_cell(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    cell: CellRef,
    value: Value,
    key: Option<&JsValue>,
    column: &str,
    text: &str,
    in_draft: bool,
) {
    let (before, record_key) = {
        let borrowed = runtime.borrow();
        (
            borrowed.state.cell(cell).cloned().unwrap_or(Value::Null),
            borrowed.state.row_key(cell.row).cloned(),
        )
    };
    let previous = crate::formats::event_text(&before);
    let changed = !runtime
        .borrow_mut()
        .state
        .set_cell(cell, value.clone())
        .is_empty();
    if !changed || in_draft {
        return;
    }
    dispatch_cell_change(host, cell, key, column, text, &previous, None);
    runtime
        .borrow_mut()
        .state
        .history_mut()
        .record(opengrid_grid::Step::Cell(opengrid_grid::CellEdit {
            row: cell.row,
            col: cell.col,
            key: record_key,
            before,
            after: value,
        }));
}

/// Fires `opengrid-cell-change` on the host — the contract of point 35. `step`
/// says `undo` or `redo` when the change is one of those (issue #186).
pub(super) fn dispatch_cell_change(
    host: &HtmlElement,
    cell: CellRef,
    key: Option<&JsValue>,
    column: &str,
    value: &str,
    previous: &str,
    step: Option<&str>,
) {
    let detail = js_sys::Object::new();
    if let Some(key) = key {
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("key"), key);
    }
    if let Some(step) = step {
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str(step), &JsValue::TRUE);
    }
    for (key, value) in [
        ("row", JsValue::from_f64(cell.row as f64)),
        ("column", JsValue::from_str(column)),
        ("value", JsValue::from_str(value)),
        ("previous", JsValue::from_str(previous)),
    ] {
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str(key), &value);
    }

    crate::element::dispatch(host, CELL_EVENT, &detail);
}
