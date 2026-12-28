//! Pasting a block of cells from a spreadsheet (issue #184).
//!
//! `Ctrl`/`Cmd`+`V` on a data cell reads the clipboard's text, anchors it at
//! the focused cell and **shows what would happen** before anything changes:
//! each value read against its column, the ones that cannot be read marked with
//! the reason, a sentence in the live region. `Enter` applies — one
//! `opengrid-paste` event for the whole block — and `Escape` drops it.

use super::*;

use crate::texts::GridTexts;
use opengrid_grid::paste::{Notation, is_title_row, split_block};
use opengrid_grid::scaled::parse_cell_scaled;

/// One row of the preview: whether it is a new record, and per cell its text and
/// what is wrong with it, if anything.
type PreviewRow = (bool, Vec<(String, Option<Problem>)>);

/// What a paste would change in one existing row.
pub(super) struct Change {
    row: u64,
    key: Option<Value>,
    col: usize,
    column: String,
    value: Value,
    before: Value,
    previous: String,
}

/// A paste shown and not yet applied.
pub(super) struct Pending {
    changes: Vec<Change>,
    /// The rows past the end that become added rows, in schema order.
    added: Vec<Vec<Value>>,
    /// The cells of those rows the block gave a value (not the start values).
    added_cells: usize,
    unreadable: usize,
    cut_off: usize,
    /// Columns the page fills: a paste does not write into them (issue #228).
    read_only: std::collections::BTreeSet<String>,
    /// Set when the block's first row was read as titles and left out: where the
    /// block was anchored and all of it, so "paste it as data" can read it again.
    titles: Option<(CellRef, Vec<Vec<String>>)>,
}

/// What the preview says about one pasted cell: the reason, and whether it
/// blocks the paste (a value that cannot be read does; a read-only column only
/// leaves its cells out).
type Problem = (String, bool);

/// The paste event: read the text, work out the block, show it.
pub(super) fn on_paste(event: Event) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    // Into a field — the filter row, the search, an open editor — the browser
    // pastes as it always did.
    if let Some(target) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
        && target
            .closest("input, select, textarea, [part=\"editor\"]")
            .ok()
            .flatten()
            .is_some()
    {
        return;
    }
    let Some(runtime) = runtime(&host) else {
        return;
    };
    // Grouped or in a tree a position is not a place to paste at.
    if is_grouped(&host) || is_tree(&host) {
        return;
    }
    // A locked grid takes no paste; the browser does not get it either (#494).
    if edit_locked(&host) {
        event.prevent_default();
        refuse_locked(&host);
        return;
    }
    let ActiveCell::Data(anchor) = runtime.borrow().active else {
        return;
    };
    if !matches!(
        runtime.borrow().state.row_kind(anchor.row),
        RowKind::Source | RowKind::Draft
    ) {
        return;
    }
    let text = event
        .dyn_ref::<web_sys::ClipboardEvent>()
        .and_then(|event| event.clipboard_data())
        .and_then(|data| data.get_data("text/plain").ok())
        .unwrap_or_default();
    let rows = split_block(&text);
    if rows.is_empty() {
        return;
    }
    event.prevent_default();
    spawn_local(async move {
        prepare(&host, anchor, rows, true).await;
    });
}

/// How the page writes numbers: `1.234,5` or `1,234.5`, from the language of the
/// page — the data is the page's, in the page's language, whatever the
/// component's own sentences are written in — and the browser's where the page
/// names none.
pub(super) fn notation_of(host: &HtmlElement) -> Notation {
    // What is typed and read is in the digits 0–9, whatever the language's own.
    let latin = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &latin,
        &JsValue::from_str("numberingSystem"),
        &JsValue::from_str("latn"),
    );
    let shown = page_number(host, 1_234_567.5, &latin);
    let marks: Vec<char> = shown.chars().filter(|c| !c.is_ascii_digit()).collect();
    match marks.as_slice() {
        [] => Notation::default(),
        [decimal] => Notation {
            decimal: *decimal,
            group: None,
        },
        [group, .., decimal] => Notation {
            decimal: *decimal,
            group: Some(*group),
        },
    }
}

/// The name of a column's type, for the reason a value is refused.
fn type_name(texts: &GridTexts, data_type: DataType) -> String {
    match data_type {
        DataType::Utf8 => &texts.type_text,
        DataType::Bool => &texts.type_bool,
        DataType::Int64 => &texts.type_integer,
        DataType::Float64 | DataType::Decimal { .. } => &texts.type_number,
        DataType::Date => &texts.type_date,
        DataType::Timestamp => &texts.type_time,
        DataType::ListUtf8 | DataType::ListInt64 => &texts.type_list,
    }
    .clone()
}

/// Reads the rows the block lands on, parses the block against the columns it
/// lands in and shows the preview. With `detect_titles` a first row that is a
/// title row (see [`is_title_row`]) is left out and the preview says so.
async fn prepare(
    host: &HtmlElement,
    anchor: CellRef,
    mut rows: Vec<Vec<String>>,
    detect_titles: bool,
) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let Some(provider) = provider(host) else {
        return;
    };
    let Some(source) = host.get_attribute(DATASOURCE_ATTRIBUTE) else {
        return;
    };
    let (epoch, source_rows, add_row, schema, sorts, filter) = {
        let borrowed = runtime.borrow();
        (
            borrowed.query.epoch,
            borrowed.state.total_count(),
            borrowed.state.added().enabled(),
            borrowed.state.schema().clone(),
            borrowed.state.sort_keys(),
            effective_filter(host, &borrowed, None),
        )
    };
    let Ok(filter) = filter else {
        return;
    };
    let width = schema.len();
    let notation = notation_of(host);
    let texts = texts(host);

    // A first row of titles is not data (issue #651): the rest lands at the anchor.
    let mut titles = None;
    if detect_titles {
        let landing: Vec<Option<(&str, &str)>> = (0..rows[0].len())
            .map(|offset| {
                let name = schema.fields().get(anchor.col + offset)?.name.as_str();
                Some((name, texts.column(name)))
            })
            .collect();
        if is_title_row(&rows[0], &landing, rows.len()) {
            titles = Some((anchor, rows.clone()));
            rows.remove(0);
        }
    }

    // The existing rows the block covers: their keys and what they hold now are
    // asked of the source, so a block longer than the window is the same as one
    // inside it.
    let first = anchor.row.min(source_rows);
    let covered = (anchor.row + rows.len() as u64).min(source_rows) - first;
    let mut existing: Option<opengrid_datasource::QueryResult> = None;
    if covered > 0 && anchor.row < source_rows {
        let columns = select_of(host);
        let query = grid::query_json(&source, &columns, &sorts, filter.as_ref(), first, covered);
        let mode = host.get_attribute(MODE_ATTRIBUTE).unwrap_or_default();
        // Not counted: the footer's query count is about the rows shown.
        let answered = ask_uncounted(host, &provider, &query, &mode).await;
        // Other rows sit in these positions now (a sort, a filter, a source
        // replaced while the answer was on its way): what it holds is not what
        // the block lands on.
        if runtime.borrow().query.epoch != epoch {
            runtime
                .borrow_mut()
                .state
                .set_notice(texts.paste_discarded.clone());
            render(host, false);
            return;
        }
        match answered {
            Ok(result) => existing = Some(result),
            Err(message) => {
                runtime.borrow_mut().state.set_notice(texts.error(&message));
                render(host, false);
                return;
            }
        }
    }
    let key_column = row_key_of(host).and_then(|name| {
        let held = existing.as_ref().map_or(&schema, |result| &result.schema);
        held.fields().iter().position(|field| field.name == name)
    });

    let mut pending = Pending {
        changes: Vec::new(),
        added: Vec::new(),
        added_cells: 0,
        unreadable: 0,
        cut_off: 0,
        read_only: Default::default(),
        titles,
    };
    // What the preview shows: per block row, per cell, the text and what is
    // wrong with it, if anything.
    let mut shown: Vec<PreviewRow> = Vec::new();
    for (index, cells) in rows.iter().enumerate() {
        let row = anchor.row + index as u64;
        let is_new = row >= source_rows;
        let mut line: Vec<(String, Option<Problem>)> = Vec::new();
        // A new row starts from the start values; the cells the block covers
        // override them (issue #654).
        let mut values: Vec<Value> = if is_new {
            let borrowed = runtime.borrow();
            (0..width)
                .map(|col| borrowed.state.added().start(col))
                .collect()
        } else {
            vec![Value::Null; width]
        };
        let mut cut = 0;
        // The cells that were read: their place in `line`, their column, value.
        let mut parsed: Vec<(usize, usize, Value)> = Vec::new();
        if is_new && !add_row {
            pending.cut_off += cells.len();
            continue;
        }
        if is_new
            && !matches!(
                runtime.borrow().state.row_kind(row),
                RowKind::Draft | RowKind::Source
            )
            && row < source_rows + runtime.borrow().state.added().rows().len() as u64
        {
            // A row added earlier waits for the page; it is not pasted over.
            pending.cut_off += cells.len();
            continue;
        }
        for (offset, text) in cells.iter().enumerate() {
            let col = anchor.col + offset;
            let Some(field) = schema.fields().get(col) else {
                cut += 1;
                continue;
            };
            // The page fills this column, it is derived, or it names the record:
            // nothing is pasted into it, as nothing is typed (issues #153, #523).
            if readonly_column(host, field) {
                pending.read_only.insert(field.name.as_str().to_owned());
                line.push((
                    text.clone(),
                    Some((texts.bulk_readonly(field.name.as_str()), false)),
                ));
                continue;
            }
            // A copy of a range guards a text cell a spreadsheet would run as a
            // formula with a leading quote; here it is the text again (#327).
            let read = if field.data_type == DataType::Utf8 {
                opengrid_grid::range::unguard(text)
            } else {
                text.as_str()
            };
            // A scaled integer column reads the scaled number (issue #537).
            let scale = number::scale_of(host, field.name.as_str());
            match parse_cell_scaled(read, field.data_type, field.nullable, scale, &notation) {
                Some(value) => {
                    parsed.push((line.len(), col, value.clone()));
                    if is_new {
                        values[col] = value;
                    } else {
                        let at = (row - first) as usize;
                        let before = existing
                            .as_ref()
                            .and_then(|result| result.columns.get(col)?.get(at))
                            .cloned()
                            .unwrap_or(Value::Null);
                        let previous = crate::formats::event_text(&before);
                        let key = key_column.and_then(|key_col| {
                            existing.as_ref()?.columns.get(key_col)?.get(at).cloned()
                        });
                        pending.changes.push(Change {
                            row,
                            key,
                            col,
                            column: field.name.as_str().to_owned(),
                            value,
                            before,
                            previous,
                        });
                    }
                    line.push((text.clone(), None));
                }
                None => {
                    pending.unreadable += 1;
                    let reason = if text.trim().is_empty() {
                        texts.cell_required(field.name.as_str())
                    } else {
                        let kind = match scale {
                            Some(_) => texts.type_number.clone(),
                            None => type_name(&texts, field.data_type),
                        };
                        texts.paste_unreadable(text, &kind)
                    };
                    line.push((text.clone(), Some((reason, true))));
                }
            }
        }
        pending.cut_off += cut;
        // A value outside the list the page gave the column for this row is
        // invalid, as a typed one is refused (issue #636). The row the function
        // is asked of is the record as it stands; a new row, as it is pasted.
        if !parsed.is_empty() {
            let at = (row - first) as usize;
            let (names, held): (Vec<&str>, Vec<Value>) = match (&existing, is_new) {
                (Some(result), false) => (
                    result
                        .schema
                        .fields()
                        .iter()
                        .map(|field| field.name.as_str())
                        .collect(),
                    result
                        .columns
                        .iter()
                        .map(|column| column.get(at).cloned().unwrap_or(Value::Null))
                        .collect(),
                ),
                _ => (
                    schema
                        .fields()
                        .iter()
                        .map(|field| field.name.as_str())
                        .collect(),
                    values.clone(),
                ),
            };
            let record = js_sys::Object::new();
            for (name, value) in names.iter().zip(&held) {
                let _ = js_sys::Reflect::set(
                    &record,
                    &JsValue::from_str(name),
                    &to_js(&opengrid_json::ToJson::to_json(value)),
                );
            }
            let key = (!is_new)
                .then(|| {
                    let held_key = key_column.and_then(|key_col| held.get(key_col))?;
                    Some(to_js(&opengrid_json::ToJson::to_json(held_key)))
                })
                .flatten()
                .unwrap_or(JsValue::UNDEFINED);
            let args = combo::RowArgs {
                row: record.into(),
                key,
            };
            for (place, col, value) in &parsed {
                if let Some(text) = combo::refused_by_page(host, *col, &args, value) {
                    pending.unreadable += 1;
                    line[*place].1 = Some((texts.choice_refused(&text), true));
                }
            }
        }
        if is_new {
            // A required column the block did not reach is missing too — not a
            // read-only one, which the page or the source fills, as in a typed
            // new row (issues #523, #751).
            for (col, field) in schema.fields().iter().enumerate() {
                if values[col] == Value::Null && !field.nullable && !readonly_column(host, field) {
                    let reached = col >= anchor.col && col < anchor.col + cells.len();
                    if !reached {
                        pending.unreadable += 1;
                    }
                }
            }
            pending.added_cells += parsed
                .iter()
                .filter(|(_, _, value)| *value != Value::Null)
                .count();
            pending.added.push(values);
        }
        shown.push((is_new, line));
    }

    show_preview(host, &runtime, &pending, &schema, anchor.col, &shown);
    runtime.borrow_mut().edit.paste = Some(pending);
}

/// The sentence the live region says, and the preview's caption.
fn summary(host: &HtmlElement, pending: &Pending) -> String {
    let texts = texts(host);
    let rows = pending
        .changes
        .iter()
        .map(|change| change.row)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        + pending.added.len();
    let mut parts = vec![texts.rows(rows as u64)];
    if pending.unreadable > 0 {
        parts.push(texts.paste_bad(pending.unreadable));
    }
    if pending.cut_off > 0 {
        parts.push(texts.paste_cut_off(pending.cut_off));
    }
    for column in &pending.read_only {
        parts.push(texts.bulk_readonly(column));
    }
    if pending.titles.is_some() {
        parts.push(texts.paste_titles.clone());
    }
    parts.join(", ")
}

/// Draws the preview above the rows and moves the focus into it.
fn show_preview(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    pending: &Pending,
    schema: &opengrid_types::Schema,
    first_col: usize,
    shown: &[PreviewRow],
) {
    let (Some(root), Some(document)) = (host.shadow_root(), host.owner_document()) else {
        return;
    };
    close_preview(&root);
    let Ok(Some(viewport)) = root.query_selector("[part=\"viewport\"]") else {
        return;
    };
    let Some(layout) = viewport.parent_element() else {
        return;
    };
    let texts = texts(host);
    let make = |tag: &str| document.create_element(tag).ok();
    let (Some(panel), Some(caption), Some(scroller), Some(table)) =
        (make("div"), make("p"), make("div"), make("table"))
    else {
        return;
    };
    let _ = panel.set_attribute("part", grid::PASTE_PARTS[0]);
    let _ = panel.set_attribute("role", "region");
    let _ = panel.set_attribute("aria-label", &texts.paste_preview);
    let _ = panel.set_attribute("tabindex", "-1");
    if !texts.lang.trim().is_empty() {
        let _ = panel.set_attribute("lang", &texts.lang);
    }
    let sentence = summary(host, pending);
    let _ = caption.set_attribute("part", grid::PASTE_PARTS[1]);
    caption.set_text_content(Some(&sentence));
    let _ = panel.append_child(&caption);

    // The block scrolls when it is long, so the keys can reach it.
    let _ = scroller.set_attribute("data-paste-scroll", "");
    let _ = scroller.set_attribute("tabindex", "0");
    let _ = scroller.set_attribute("role", "group");
    let _ = scroller.set_attribute("aria-label", &texts.paste_preview);
    let _ = table.set_attribute("aria-label", &texts.paste_preview);
    // The columns the block reaches, by name.
    let width = shown.iter().map(|(_, line)| line.len()).max().unwrap_or(0);
    if let Some(head) = make("thead")
        && let Some(row) = make("tr")
    {
        for offset in 0..width {
            if let Some(th) = make("th") {
                let _ = th.set_attribute("scope", "col");
                let name = schema
                    .fields()
                    .get(first_col + offset)
                    .map_or("", |field| field.name.as_str());
                th.set_text_content(Some(texts.column(name)));
                let _ = row.append_child(&th);
            }
        }
        let _ = head.append_child(&row);
        let _ = table.append_child(&head);
    }
    if let Some(body) = make("tbody") {
        // A long block is shown in part; the sentence above counts all of it.
        for (is_new, line) in shown.iter().take(200) {
            let Some(row) = make("tr") else { continue };
            if *is_new {
                let _ = row.set_attribute("data-new", "");
            }
            for (text, problem) in line {
                let Some(td) = make("td") else { continue };
                td.set_text_content(Some(text));
                if let Some((reason, blocks)) = problem {
                    let flag = if *blocks {
                        "aria-invalid"
                    } else {
                        "aria-readonly"
                    };
                    let _ = td.set_attribute(flag, "true");
                    if let Some(note) = make("span") {
                        let _ = note.set_attribute("data-reason", "");
                        note.set_text_content(Some(&format!(" — {reason}")));
                        let _ = td.append_child(&note);
                    }
                }
                let _ = row.append_child(&td);
            }
            let _ = body.append_child(&row);
        }
        let _ = table.append_child(&body);
    }
    let _ = scroller.append_child(&table);
    let _ = panel.append_child(&scroller);

    if let Some(buttons) = make("div") {
        for (part, label) in [
            (grid::PASTE_PARTS[2], &texts.paste_apply),
            (grid::PASTE_PARTS[3], &texts.paste_discard),
        ] {
            if let Some(button) = make("button") {
                let _ = button.set_attribute("type", "button");
                let _ = button.set_attribute("part", part);
                button.set_text_content(Some(label));
                let _ = buttons.append_child(&button);
            }
        }
        if pending.titles.is_some()
            && let Some(button) = make("button")
        {
            let _ = button.set_attribute("type", "button");
            let _ = button.set_attribute("part", grid::PASTE_PARTS[4]);
            button.set_text_content(Some(&texts.paste_titles_as_data));
            let _ = buttons.append_child(&button);
        }
        let _ = panel.append_child(&buttons);
    }
    let rows_height = viewport.get_bounding_client_rect().height();
    let _ = layout.insert_before(&panel, Some(&viewport));
    grow_for(
        host,
        &panel,
        rows_height - viewport.get_bounding_client_rect().height(),
    );

    // One live region: the sentence rides with the status line.
    runtime.borrow_mut().state.set_notice(sentence);
    render(host, false);
    if let Ok(panel) = panel.dyn_into::<HtmlElement>() {
        let _ = panel.focus();
    }
}

/// A grid of fixed height gives the preview room by taking it from the rows,
/// and the status line stands over the last of them (#653). The grid grows by
/// what the rows lost instead; the height the page set is kept on the panel
/// and given back by [`close_preview`].
fn grow_for(host: &HtmlElement, panel: &Element, lost: f64) {
    if lost <= 0.0 {
        return;
    }
    let Some(height) = web_sys::window()
        .and_then(|window| window.get_computed_style(host).ok().flatten())
        .and_then(|style| style.get_property_value("height").ok())
        .and_then(|value| value.trim_end_matches("px").parse::<f64>().ok())
    else {
        return;
    };
    let style = host.style();
    let _ = panel.set_attribute(
        "data-host-height",
        &style.get_property_value("height").unwrap_or_default(),
    );
    let _ = style.set_property("height", &format!("{}px", height + lost));
}

/// Removes the preview, if there is one, and gives the grid its height back.
pub(super) fn close_preview(root: &ShadowRoot) {
    if let Ok(Some(panel)) = root.query_selector("[part=\"paste-preview\"]") {
        if let Some(previous) = panel.get_attribute("data-host-height")
            && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        {
            let style = host.style();
            if previous.is_empty() {
                let _ = style.remove_property("height");
            } else {
                let _ = style.set_property("height", &previous);
            }
        }
        panel.remove();
    }
}

/// Whether a key or click target is inside the preview.
pub(super) fn in_preview(target: &Element) -> bool {
    target
        .closest("[part=\"paste-preview\"]")
        .ok()
        .flatten()
        .is_some()
}

/// `Enter` applies and `Escape` drops, from anywhere in the preview; a button
/// does what a button does.
pub(super) fn on_preview_key(host: &HtmlElement, event: &KeyboardEvent, target: &Element) {
    match event.key().as_str() {
        "Enter" if target.tag_name().eq_ignore_ascii_case("button") => {}
        "Enter" => {
            event.prevent_default();
            apply(host);
        }
        "Escape" => {
            event.prevent_default();
            discard(host);
        }
        _ => {}
    }
}

/// A click on one of the preview's buttons.
pub(super) fn on_preview_click(host: &HtmlElement, target: &Element) -> bool {
    if target
        .closest("[part=\"paste-apply\"]")
        .ok()
        .flatten()
        .is_some()
    {
        apply(host);
        return true;
    }
    if target
        .closest("[part=\"paste-titles\"]")
        .ok()
        .flatten()
        .is_some()
    {
        paste_titles_as_data(host);
        return true;
    }
    if target
        .closest("[part=\"paste-discard\"]")
        .ok()
        .flatten()
        .is_some()
    {
        discard(host);
        return true;
    }
    false
}

/// Reads the block again with its first row as data, after all (issue #651).
fn paste_titles_as_data(host: &HtmlElement) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    let Some((anchor, rows)) = runtime
        .borrow_mut()
        .edit
        .paste
        .take()
        .and_then(|pending| pending.titles)
    else {
        return;
    };
    if let Some(root) = host.shadow_root() {
        close_preview(&root);
    }
    let host = host.clone();
    spawn_local(async move {
        prepare(&host, anchor, rows, false).await;
    });
}

/// Drops the preview and puts the focus back on the cell it started from.
pub(super) fn discard(host: &HtmlElement) {
    let Some(runtime) = runtime(host) else {
        return;
    };
    if runtime.borrow_mut().edit.paste.take().is_none() {
        return;
    }
    if let Some(root) = host.shadow_root() {
        close_preview(&root);
    }
    runtime
        .borrow_mut()
        .state
        .set_notice(texts(host).paste_discarded.clone());
    render(host, true);
}

/// Applies the previewed paste: the cells of existing rows change as an edit
/// would — marked unsaved — and the rows past the end are added; the page hears
/// of all of it in one event.
fn apply(host: &HtmlElement) {
    if refuse_locked(host) {
        return;
    }
    let Some(runtime) = runtime(host) else {
        return;
    };
    {
        let borrowed = runtime.borrow();
        let Some(pending) = borrowed.edit.paste.as_ref() else {
            return;
        };
        if pending.unreadable > 0 {
            let message = texts(host).paste_blocked(&texts(host).paste_bad(pending.unreadable));
            drop(borrowed);
            runtime.borrow_mut().state.set_notice(message);
            render(host, false);
            return;
        }
    }
    // Every cell was left out (a read-only column, beyond the end): there is
    // nothing to tell the page.
    if runtime
        .borrow()
        .edit
        .paste
        .as_ref()
        .is_some_and(|pending| pending.changes.is_empty() && pending.added.is_empty())
    {
        discard(host);
        return;
    }
    let Some(pending) = runtime.borrow_mut().edit.paste.take() else {
        return;
    };
    if let Some(root) = host.shadow_root() {
        close_preview(&root);
    }

    let changes = js_sys::Array::new();
    for change in &pending.changes {
        runtime
            .borrow_mut()
            .state
            .set_cell(CellRef::new(change.row, change.col), change.value.clone());
        let item = js_sys::Object::new();
        if let Some(key) = &change.key {
            let _ = js_sys::Reflect::set(
                &item,
                &JsValue::from_str("key"),
                &to_js(&opengrid_json::ToJson::to_json(key)),
            );
        }
        for (name, value) in [
            ("row", JsValue::from_f64(change.row as f64)),
            ("column", JsValue::from_str(&change.column)),
            (
                "value",
                JsValue::from_str(&crate::formats::event_text(&change.value)),
            ),
            ("previous", JsValue::from_str(&change.previous)),
        ] {
            let _ = js_sys::Reflect::set(&item, &JsValue::from_str(name), &value);
        }
        changes.push(&item);
    }
    let added = js_sys::Array::new();
    let mut entries: Vec<opengrid_grid::AddedEntry> = Vec::new();
    let names: Vec<String> = runtime
        .borrow()
        .state
        .schema()
        .fields()
        .iter()
        .map(|field| field.name.as_str().to_owned())
        .collect();
    for values in &pending.added {
        let Some(row) = runtime
            .borrow_mut()
            .state
            .added_mut()
            .push(values.clone())
            .cloned()
        else {
            continue;
        };
        let by_name = js_sys::Object::new();
        for (name, value) in names.iter().zip(&row.values) {
            let _ = js_sys::Reflect::set(
                &by_name,
                &JsValue::from_str(name),
                &to_js(&opengrid_json::ToJson::to_json(value)),
            );
        }
        let item = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&item, &JsValue::from_str("values"), &by_name);
        let _ = js_sys::Reflect::set(
            &item,
            &JsValue::from_str("provisionalKey"),
            &JsValue::from_str(&row.provisional),
        );
        added.push(&item);
        entries.push(opengrid_grid::AddedEntry {
            provisional: row.provisional.clone(),
            values: row.values.clone(),
        });
    }

    dispatch(host, &changes, &added, None);
    // One step: its cells and its rows go back together (issue #186).
    let edits = pending
        .changes
        .iter()
        .map(|change| opengrid_grid::CellEdit {
            row: change.row,
            col: change.col,
            key: change.key.clone(),
            before: change.before.clone(),
            after: change.value.clone(),
        })
        .collect();
    runtime
        .borrow_mut()
        .state
        .history_mut()
        .record(opengrid_grid::Step::Paste {
            edits,
            added: entries,
        });

    let cells = pending.changes.len() + pending.added_cells;
    runtime
        .borrow_mut()
        .state
        .set_notice(texts(host).paste_applied(cells));
    // The block began in the new row: that row is an added one now, and the
    // focus moves on to the fresh new row below the rows it brought (#652).
    let from_new_row = {
        let borrowed = runtime.borrow();
        match borrowed.active {
            ActiveCell::Data(cell)
                if matches!(borrowed.state.row_kind(cell.row), RowKind::Added(_)) =>
            {
                Some(cell.col)
            }
            _ => None,
        }
    };
    match from_new_row {
        Some(col) => focus_new_row(host, col),
        None => render(host, true),
    }
    // The focused row is the one the renderer leaves alone: the cells it holds
    // are redrawn where they stand.
    for change in &pending.changes {
        redraw_cell(host, CellRef::new(change.row, change.col));
    }
}

/// Fires `opengrid-paste` — `changes` and `added` as the event gives them. A paste
/// that is undone or redone says so with `undo` or `redo` (issue #186).
pub(super) fn dispatch(
    host: &HtmlElement,
    changes: &js_sys::Array,
    added: &js_sys::Array,
    step: Option<&str>,
) {
    let detail = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("changes"), changes);
    let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("added"), added);
    if let Some(step) = step {
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str(step), &JsValue::TRUE);
    }
    crate::element::dispatch(host, PASTE_EVENT, &detail);
}
