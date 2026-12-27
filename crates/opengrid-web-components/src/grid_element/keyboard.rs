//! Keys in the grid: the WAI-ARIA grid matrix and where each key goes.

use super::*;

/// Handles the WAI-ARIA grid keyboard matrix (`docs/guides/accessibility.md`).
///
/// Keys typed into a filter control are left to that control; only `Enter` in a
/// value/operator control applies the filter (the clear button keeps its native
/// click). `Tab`/`Shift+Tab` and any other key are left to the browser: the
/// roving tabindex makes the browser move focus out of the grid on its own.
///
/// The order below is the order of the matrix: the controls around the table,
/// the popups and editors, and only then the keys of the grid itself. Each
/// handler answers whether it took the key.
pub(super) fn on_key_down(event: KeyboardEvent) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    if handle_columns_key(&root, &event)
        || handle_filter_key(&root, &event)
        || handle_outside_key(&root, &event)
    {
        return;
    }

    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    let Some(runtime) = runtime(&host) else {
        return;
    };
    let viewport_rows = viewport_rows(&runtime);

    if handle_popup_key(&host, &event) || handle_editor_key(&host, &runtime, &event) {
        return;
    }

    // Everything below is the grid's matrix, and it acts on the *remembered*
    // active cell — so it may only run for a key pressed inside the table. The
    // viewport is focusable by mouse (`tabindex="-1"`, so that Firefox does not
    // make it a tab stop): a click on the blank space under the rows, or on the
    // empty state's text, focuses it, and `Space` there selected a row, `Enter`
    // sorted. A key on the viewport itself does what the browser does: scroll.
    if !target_of(&event).is_some_and(|target| target.closest("table").ok().flatten().is_some()) {
        return;
    }

    if handle_menu_key(&host, &runtime, &event) {
        return;
    }

    // Column operations live on the header cell and are **keyboard first**:
    // WCAG 2.5.7 requires that everything reachable by dragging is reachable
    // without it, so this is the primary way, not a fallback.
    // Read the active cell out first: a `borrow()` held across the body makes
    // the `borrow_mut` inside panic, and a panic in an event handler is a
    // silently dead key.
    let active = runtime.borrow().active;
    // `←` and `→` by what the reader sees (issue #320): in a right-to-left
    // layout the next cell is on the left, so the two change places — for
    // moving, for a column's place and width, and for a group or a node.
    // `Home` and `End` name the row's ends and stay as they are.
    let pressed = event.key();
    let sideways = matches!(pressed.as_str(), "ArrowLeft" | "ArrowRight");
    let key = match pressed.as_str() {
        "ArrowLeft" if crate::element::is_rtl(&host) => "ArrowRight",
        "ArrowRight" if crate::element::is_rtl(&host) => "ArrowLeft",
        other => other,
    };
    if handle_column_key(&host, &event, active, key, sideways)
        || handle_group_key(&host, &event, active, key)
        || handle_tree_key(&host, &runtime, &event, active, key)
        || handle_history_key(&host, &event)
        || handle_action_key(&host, &runtime, &event, active)
        || handle_refused_key(&host, &runtime, &event, active)
        || handle_panel_key(&host, &runtime, &event, active)
    {
        return;
    }
    // `F2` and a typed character open no editor there either; they are left
    // to the browser, as on any cell that edits nothing.
    let typed = grid::typed_character(&event.key(), event.ctrl_key(), event.meta_key())
        .filter(|_| !event.is_composing())
        .map(str::to_owned);
    let opens_editor = event.key() == "F2" || typed.is_some();
    if opens_editor && (is_tree(&host) || (is_grouped(&host) && !editable_group_row(&host, active)))
    {
        return;
    }

    if handle_select_all_key(&host, &runtime, &event)
        || handle_add_record_key(&host, &runtime, &event, active)
    {
        return;
    }

    handle_navigation_key(
        &host,
        &runtime,
        &event,
        active,
        key,
        viewport_rows,
        opens_editor,
        typed.as_deref(),
    );
}

/// The element a key was pressed on, if it is one.
fn target_of(event: &KeyboardEvent) -> Option<Element> {
    event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
}

/// The column list (issue #101): `Escape` closes it and the focus goes back to its
/// button.
fn handle_columns_key(root: &ShadowRoot, event: &KeyboardEvent) -> bool {
    // The column list (issue #101): `Escape` closes it and the focus goes back
    // to its button, which a light-dismissed popover would not do by itself.
    if event.key() == "Escape"
        && target_of(event)
            .and_then(|target| target.closest("[part=\"columns\"]").ok().flatten())
            .is_some()
    {
        event.prevent_default();
        close_columns(root, true);
        return true;
    }
    false
}

/// A key typed into a filter control is the control's; the operator select, the
/// operator button and `Enter` are the filter row's own.
fn handle_filter_key(root: &ShadowRoot, event: &KeyboardEvent) -> bool {
    if let Some(target) = target_of(event)
        && is_filter_control(&target)
    {
        // The operator select is driven directly: native `<select>` keyboard
        // behaviour differs per platform (on macOS the popup needs opening
        // first), so the component implements the standard arrow/Home/End moves
        // itself. This keeps the filter row operable the same way everywhere.
        if target.tag_name().eq_ignore_ascii_case("select")
            && let Ok(select) = target.clone().dyn_into::<HtmlSelectElement>()
        {
            let last = select.length().saturating_sub(1) as i32;
            let selected = select.selected_index();
            match event.key().as_str() {
                "ArrowDown" => {
                    event.prevent_default();
                    select.set_selected_index((selected + 1).min(last));
                }
                "ArrowUp" => {
                    event.prevent_default();
                    select.set_selected_index((selected - 1).max(0));
                }
                "Home" => {
                    event.prevent_default();
                    select.set_selected_index(0);
                }
                "End" => {
                    event.prevent_default();
                    select.set_selected_index(last);
                }
                _ => {}
            }
        }
        // The operator button is a menu button (issue #96): the arrows open
        // its menu, Enter and Space are its native click.
        if target.get_attribute("part").as_deref() == Some("filter-operator")
            && matches!(event.key().as_str(), "ArrowDown" | "ArrowUp")
            && let Some(col) = target
                .get_attribute("data-col")
                .and_then(|col| col.parse::<usize>().ok())
            && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        {
            event.prevent_default();
            open_operator_menu(&host, col, event.key() == "ArrowUp");
            return true;
        }
        // A button (the clear control) keeps its native Enter/Space activation.
        if event.key() == "Enter" && !target.tag_name().eq_ignore_ascii_case("button") {
            event.prevent_default();
            if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
                apply_filters(&host);
            }
        }
        return true;
    }
    false
}

/// The controls around the table keep their own keys: the page's toolbar items,
/// its presets, and the pager, the toolbar, the chips and the facets.
fn handle_outside_key(root: &ShadowRoot, event: &KeyboardEvent) -> bool {
    // A menu button of the page's own items opens with the arrows (issue #531).
    if let Some(target) = target_of(event)
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && toolbar_items::on_button_key(&host, event, &target)
    {
        return true;
    }
    // The segments of the page's presets (issue #532) are a radiogroup: the
    // arrows move and choose, and the rest is the browser's.
    if let Some(target) = target_of(event)
        && target
            .closest("[part=\"presets\"]")
            .ok()
            .flatten()
            .is_some()
    {
        if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
            presets::on_key(&host, event, &target);
        }
        return true;
    }
    // The paging buttons sit outside the grid table and keep their **native**
    // keyboard activation: the grid's matrix below would call
    // `prevent_default()` on `Enter` and swallow the click. The
    // toolbar and the chips are the same kind of control, and hit
    // the same trap the first time they were tried.
    if let Some(target) = target_of(event)
        && target
            .closest(
                "[part=\"pager\"], [part=\"toolbar\"], [part=\"chips\"], [part=\"facets\"], \
                 [part=\"empty\"]",
            )
            .ok()
            .flatten()
            .is_some()
        // The search field sits in the toolbar's row (issue #33), and its keys
        // are the combobox's below.
        && target.closest("[part=\"search\"]").ok().flatten().is_none()
    {
        return true;
    }
    false
}

/// The search field's combobox, the open menus and dialogs, the editors' combobox,
/// the record form, a cell template, a detail panel, the bulk panel and the paste
/// preview: each takes its own keys, and the grid's matrix stays out of it.
fn handle_popup_key(host: &HtmlElement, event: &KeyboardEvent) -> bool {
    // In the search field the keys are the combobox's.
    if let Some(target) = target_of(event)
        && target.closest("[part=\"search\"]").ok().flatten().is_some()
    {
        on_search_key(host, event, &target);
        return true;
    }

    // Inside an open menu of the page's toolbar items, the same (issue #531).
    if let Some(target) = target_of(event)
        && toolbar_items::contains(&target)
    {
        toolbar_items::on_menu_key(host, event, &target);
        return true;
    }
    // Inside an open cell menu the keys are the menu's (issue #524).
    if let Some(target) = target_of(event)
        && cell_menu::contains(&target)
    {
        cell_menu::on_menu_key(host, event, &target);
        return true;
    }
    // Inside an open column menu the keys are the menu's.
    if let Some(target) = target_of(event)
        && target
            .closest("[part=\"column-menu\"]")
            .ok()
            .flatten()
            .is_some()
    {
        on_menu_key(host, event, &target);
        return true;
    }
    // The quick doors of issue #34: the dialog's and the menu's own keys.
    if let Some(target) = target_of(event) {
        if target
            .closest("[part=\"filter-dialog\"]")
            .ok()
            .flatten()
            .is_some()
        {
            on_dialog_key(host, event, &target);
            return true;
        }
        if target
            .closest("[part=\"grouping-menu\"]")
            .ok()
            .flatten()
            .is_some()
        {
            on_group_menu_key(host, event, &target);
            return true;
        }
        if target
            .closest("[part=\"operator-menu\"]")
            .ok()
            .flatten()
            .is_some()
        {
            on_operator_menu_key(host, event, &target);
            return true;
        }
    }

    // The combobox of an editor (issue #185) takes its own keys first: the arrows,
    // `Backspace` on its chips, `Enter` on an option.
    if let Some(target) = target_of(event)
        && combo::on_key(host, event, &target)
    {
        return true;
    }
    // The record form (issue #325) is a modal dialog: its keys are the
    // platform's — `Enter` submits, `Escape` closes — and the grid's matrix
    // stays out of it.
    if let Some(target) = target_of(event)
        && record::in_dialog(&target)
    {
        return true;
    }
    // A control inside a cell template (issue #317) keeps its own keys, bar
    // `Escape`, which comes back to the cell.
    if let Some(target) = target_of(event)
        && template::on_key(host, event, &target)
    {
        return true;
    }
    // A page's panel under a row (issue #318) keeps its own keys, bar `Escape`.
    if let Some(target) = target_of(event)
        && detail::on_key(host, event, &target)
    {
        return true;
    }
    // The bulk panel (issue #187) answers `Enter` and `Escape`.
    if let Some(target) = target_of(event)
        && bulk::in_panel(&target)
    {
        bulk::on_key(host, event, &target);
        return true;
    }
    // The preview of a paste (issue #184) answers `Enter` and `Escape`.
    if let Some(target) = target_of(event)
        && paste::in_preview(&target)
    {
        paste::on_preview_key(host, event, &target);
        return true;
    }
    false
}

/// Keys inside an open editor belong to the editor.
fn handle_editor_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
) -> bool {
    // Keys inside an open editor belong to the editor: `Enter`
    // commits, `Escape` discards, everything else is ordinary typing. The grid
    // matrix below would eat the arrow keys mid-word.
    if let Some(target) = target_of(event)
        && target.closest("[part=\"editor\"]").ok().flatten().is_some()
    {
        match event.key().as_str() {
            "Enter" => {
                event.prevent_default();
                let cell = runtime.borrow().state.editing();
                let committed = end_edit(host, true);
                // A refused value keeps the editor open: the new row waits.
                if let Some(cell) = cell
                    && runtime.borrow().state.editing().is_none()
                {
                    after_new_row_enter(host, cell, event.ctrl_key() || event.meta_key());
                    after_enter_commit(host, cell, committed, event.shift_key());
                }
            }
            "Escape" => {
                event.prevent_default();
                end_edit(host, false);
            }
            _ => {}
        }
        return true;
    }
    false
}

/// The menus a key opens: a header's column menu, a data cell's menu and a band's,
/// and `Delete` on a band.
fn handle_menu_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
) -> bool {
    // The column menu opens from its header cell: `Alt`+`↓`, the
    // way a menu button or a combobox opens, and the two context-menu keys.
    let opens_menu = (event.alt_key() && event.key() == "ArrowDown")
        || (event.shift_key() && event.key() == "F10")
        || event.key() == "ContextMenu";
    if opens_menu
        && host.has_attribute(grid::COLUMN_MENU_ATTRIBUTE)
        && let ActiveCell::Header { col } = runtime.borrow().active
    {
        event.prevent_default();
        open_column_menu(host, col);
        return true;
    }
    // A data cell opens its own menu with the two context-menu keys (issue
    // #524) — not with `Alt`+`↓`, which opens the panel under the row.
    let context_key = (event.shift_key() && event.key() == "F10") || event.key() == "ContextMenu";
    let data_cell = runtime.borrow().active.data();
    if context_key && let Some(cell) = data_cell {
        event.prevent_default();
        cell_menu::open(host, cell);
        return true;
    }
    // A band's cell offers hiding the band (issue #352): in its menu and with
    // `Delete`, which needs no menu.
    let band_cell = runtime.borrow().active;
    if let ActiveCell::Band { col } = band_cell {
        if opens_menu && host.has_attribute(grid::COLUMN_MENU_ATTRIBUTE) {
            event.prevent_default();
            column_menu::open_band_menu(host, col);
            return true;
        }
        if event.key() == "Delete" && !event.ctrl_key() && !event.meta_key() && !event.alt_key() {
            event.prevent_default();
            hide_band(host, col);
            return true;
        }
    }
    false
}

/// Column operations on the header and band cells: move, resize, pin.
fn handle_column_key(
    host: &HtmlElement,
    event: &KeyboardEvent,
    active: ActiveCell,
    key: &str,
    sideways: bool,
) -> bool {
    if (event.ctrl_key() || event.meta_key())
        && sideways
        && let ActiveCell::Header { col } = active
    {
        event.prevent_default();
        let by = if key == "ArrowLeft" { -1 } else { 1 };
        if event.shift_key() {
            resize_column(host, col, by * WIDTH_STEP as i32);
        } else {
            move_column(host, col, by);
        }
        return true;
    }
    // A band's cell (issue #319) moves the band as a whole. A band has no
    // width of its own — its columns have — so the resize key does nothing.
    if (event.ctrl_key() || event.meta_key())
        && sideways
        && let ActiveCell::Band { col } = active
    {
        event.prevent_default();
        if !event.shift_key() {
            move_band(host, col, if key == "ArrowLeft" { -1 } else { 1 });
        }
        return true;
    }
    // Pinning lives on the header cell as well (issue #316): one press takes
    // the column one step towards that side — from the other end to not
    // pinned, from not pinned to this end. On a band's cell, and on the header
    // of a column in a band, it is the band that is pinned.
    if event.alt_key()
        && event.shift_key()
        && sideways
        && let ActiveCell::Header { col } | ActiveCell::Band { col } = active
    {
        event.prevent_default();
        step_pin(host, col, key == "ArrowRight");
        return true;
    }
    false
}

/// A group header opens and closes with `Enter`, `Space` and the arrows.
fn handle_group_key(
    host: &HtmlElement,
    event: &KeyboardEvent,
    active: ActiveCell,
    key: &str,
) -> bool {
    // A group header: `Enter` and `Space` open and close it, and on
    // its first cell `→` opens and `←` closes — the treegrid keys (F2). `→` on
    // an open group and `←` on a closed one fall through to moving, so nothing
    // is a dead end.
    if let Some((position, expanded)) = active_group(host) {
        let on_first = matches!(active, ActiveCell::Data(cell) if cell.col == 0);
        let toggles = match key {
            "Enter" | " " => true,
            "ArrowRight" => on_first && !expanded,
            "ArrowLeft" => on_first && expanded,
            _ => false,
        };
        if toggles && !event.ctrl_key() && !event.meta_key() {
            event.prevent_default();
            toggle_group(host, position);
            return true;
        }
    }
    false
}

/// A tree's node: the WAI-ARIA treegrid keys on its first cell.
fn handle_tree_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
    key: &str,
) -> bool {
    // A tree's node (issue #135), the WAI-ARIA treegrid keys on its first
    // cell: `→` opens a closed node and goes to the first child of an open
    // one; `←` closes an open node and goes to the parent of a closed one or a
    // leaf — so the reader climbs without counting rows. `Enter` and `Space`
    // keep their grid meaning; `Space` selects the node.
    if let Some((position, entry)) = active_tree(host)
        && !event.ctrl_key()
        && !event.meta_key()
    {
        let on_first = matches!(active, ActiveCell::Data(cell) if cell.col == 0);
        let opens = entry.children > 0;
        match key {
            "ArrowRight" if on_first && opens && !entry.expanded => {
                event.prevent_default();
                toggle_tree(host, position);
                return true;
            }
            "ArrowRight" if on_first && entry.expanded => {
                event.prevent_default();
                let child = runtime
                    .borrow()
                    .outline
                    .tree
                    .as_ref()
                    .and_then(|tree| tree.first_child_of(position));
                // Still loading: the key waits for the children, not moves on.
                if let Some(child) = child {
                    move_to_row(host, runtime, child);
                }
                return true;
            }
            "ArrowLeft" if on_first && entry.expanded => {
                event.prevent_default();
                toggle_tree(host, position);
                return true;
            }
            "ArrowLeft" if on_first => {
                let parent = runtime
                    .borrow()
                    .outline
                    .tree
                    .as_ref()
                    .and_then(|tree| tree.parent_of(position));
                if let Some(parent) = parent {
                    event.prevent_default();
                    move_to_row(host, runtime, parent);
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Undo and redo of what the reader did.
fn handle_history_key(host: &HtmlElement, event: &KeyboardEvent) -> bool {
    // Undo and redo of what the reader did (issue #186): `Ctrl`/`Cmd`+`Z`, and
    // forward with `Shift` or `Ctrl`+`Y`. An open editor has its own, above.
    if (event.ctrl_key() || event.meta_key()) && !event.alt_key() {
        match event.key().to_ascii_lowercase().as_str() {
            "z" => {
                event.prevent_default();
                if event.shift_key() {
                    history::redo(host);
                } else {
                    history::undo(host);
                }
                return true;
            }
            "y" if event.ctrl_key() => {
                event.prevent_default();
                history::redo(host);
                return true;
            }
            _ => {}
        }
    }
    false
}

/// An action cell: `Enter` and `Space` press its button.
fn handle_action_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
) -> bool {
    // An action cell (issue #189): `Enter` and `Space` press its button.
    if let ActiveCell::Data(cell) = active
        && let Some(index) = cell.col.checked_sub(runtime.borrow().state.schema().len())
        && (event.key() == "Enter" || event.key() == " ")
        && !event.ctrl_key()
        && !event.meta_key()
    {
        event.prevent_default();
        fire_action(host, cell.row, index);
        return true;
    }
    false
}

/// What a grouped grid and a tree refuse: a selection or an edit by position.
fn handle_refused_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
) -> bool {
    // Grouped, a position is a display position: a selection would name
    // headers as well as rows and move on every toggle. So a grouped grid
    // selects and edits by `row-key` (issues #322 and #190), on its data rows
    // only — and without one it does neither.
    if is_grouped(host) {
        let borrowed = runtime.borrow();
        let keyed = keyed(&borrowed);
        // The selection header, or a data row — its cells or its selection
        // cell.
        let picks = keyed
            && match active {
                ActiveCell::SelectAll => true,
                ActiveCell::Header { .. } | ActiveCell::Band { .. } => false,
                _ => active
                    .row()
                    .is_some_and(|row| record_at(&borrowed, row).is_some()),
            };
        drop(borrowed);
        let refused = match event.key().as_str() {
            " " => !picks,
            // A templated data row's control takes `Enter` first (issue #533).
            "Enter" if matches!(active, ActiveCell::Data(cell) if template::enter(host, cell)) => {
                event.prevent_default();
                return true;
            }
            "Enter" if matches!(active, ActiveCell::Data(_)) => !editable_group_row(host, active),
            "Enter" => !picks,
            key => {
                key.eq_ignore_ascii_case("a") && (event.ctrl_key() || event.meta_key()) && !keyed
            }
        };
        if refused {
            event.prevent_default();
            return true;
        }
    }
    // In a tree a node is selected by its key, but an edit would still be
    // reported against a display position: `Enter` on a leaf opens no editor.
    if is_tree(host) && event.key() == "Enter" && matches!(active, ActiveCell::Data(_)) {
        event.prevent_default();
        return true;
    }
    false
}

/// The block of cells, the panel under a row, the record form and the bulk panel.
fn handle_panel_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
) -> bool {
    // `Shift`+arrows mark a block of cells; any other key that moves or edits
    // ends it (issue #327).
    if range::on_key(host, runtime, event, active) {
        return true;
    }
    // `Alt`+`↓` and `Alt`+`↑` open and close the panel under the row (issue #318).
    if detail::on_key_down(host, event, active) {
        return true;
    }
    // `Shift`+`F2` opens the record as a form (issue #325).
    if event.key() == "F2"
        && event.shift_key()
        && let ActiveCell::Data(cell) = active
        && record::applicable(host, &runtime.borrow(), cell)
    {
        event.prevent_default();
        record::open(host, cell);
        return true;
    }
    // `F2` with rows selected sets one value for all of them (issue #187).
    if event.key() == "F2"
        && let ActiveCell::Data(cell) = active
        && bulk::applicable(host, &runtime.borrow())
    {
        event.prevent_default();
        bulk::open(host, cell.col);
        return true;
    }
    false
}

/// `Ctrl`/`Cmd`+`A` selects every matching row, not only the loaded page.
fn handle_select_all_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
) -> bool {
    // `Ctrl`/`Cmd`+`A` selects every matching row, not only the loaded page —
    // in a tree, every node shown.
    if event.key().eq_ignore_ascii_case("a") && (event.ctrl_key() || event.meta_key()) {
        event.prevent_default();
        if is_tree(host) {
            select_in_tree(host, runtime, Tree::select_shown);
            return true;
        }
        if is_grouped(host) || keyed(&runtime.borrow()) {
            pick_all(host, runtime, false);
            return true;
        }
        let patches = runtime.borrow_mut().state.select_all();
        settle_selection(host, runtime, patches);
        return true;
    }
    false
}

/// `Ctrl`/`Cmd`+`Enter` anywhere in the new row adds the record.
fn handle_add_record_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
) -> bool {
    // `Ctrl`/`Cmd`+`Enter` anywhere in the new row adds the record (issue #183).
    if event.key() == "Enter"
        && (event.ctrl_key() || event.meta_key())
        && let ActiveCell::Data(cell) = active
        && runtime.borrow().state.row_kind(cell.row) == RowKind::Draft
    {
        event.prevent_default();
        add_record(host);
        return true;
    }
    false
}

/// `Enter`, `Space`, `Escape`, the editor's other doors and the keys that move.
#[allow(clippy::too_many_arguments)]
fn handle_navigation_key(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    event: &KeyboardEvent,
    active: ActiveCell,
    key: &str,
    viewport_rows: u64,
    opens_editor: bool,
    typed: Option<&str>,
) {
    match (key, event.ctrl_key()) {
        ("Enter", _) => {
            event.prevent_default();
            // On a header `Enter` sorts, as it always has; on a data cell it
            // opens the editor — a meaning left free for this.
            match active {
                // The selection column's two cells do the same on `Enter` as
                // on `Space`: there is nothing else they could mean, and a key
                // that does nothing on a focusable cell is a dead end.
                ActiveCell::SelectAll => toggle_all(host, runtime),
                ActiveCell::Select { row } => toggle_row(host, runtime, row, false),
                ActiveCell::Header { .. } => activate_header(host, runtime, event.shift_key()),
                // A band sorts nothing: its columns do, each on its own.
                ActiveCell::Band { .. } => {}
                ActiveCell::Data(cell) => {
                    if !template::enter(host, cell) {
                        begin_edit(host, cell, None);
                    }
                }
            }
        }
        // The other two ways into the editor of the WAI-ARIA grid pattern:
        // `F2`, as `Enter`, and a typed character, which also goes into it —
        // a marks sheet is filled by focusing a cell and typing the mark.
        // Only on a data cell; a header or the selection column takes neither.
        _ if opens_editor => {
            if let ActiveCell::Data(cell) = active {
                begin_edit(host, cell, typed);
                // Kept only if the editor opened: a read-only cell leaves the
                // key to the browser. Prevented, the typed character is not
                // typed a second time into the editor that now has the focus.
                if runtime.borrow().state.editing().is_some() {
                    event.prevent_default();
                }
            }
        }
        (" ", _) => {
            event.prevent_default();
            // On a header `Space` sorts, as it always has; on a data cell it
            // now selects the row. `Shift` extends from the anchor.
            match active {
                ActiveCell::SelectAll => toggle_all(host, runtime),
                ActiveCell::Select { row } => toggle_row(host, runtime, row, event.shift_key()),
                ActiveCell::Header { .. } => {
                    activate_header(host, runtime, event.shift_key());
                }
                ActiveCell::Band { .. } => {}
                ActiveCell::Data(cell) => {
                    toggle_row(host, runtime, cell.row, event.shift_key());
                }
            }
        }
        ("Escape", _) => {
            event.prevent_default();
            escape_to_first(host, runtime);
        }
        ("ArrowUp", _) => move_with_key(event, host, runtime, viewport_rows, GridKey::ArrowUp),
        ("ArrowDown", _) => move_with_key(event, host, runtime, viewport_rows, GridKey::ArrowDown),
        ("ArrowLeft", _) => move_with_key(event, host, runtime, viewport_rows, GridKey::ArrowLeft),
        ("ArrowRight", _) => {
            move_with_key(event, host, runtime, viewport_rows, GridKey::ArrowRight)
        }
        ("Home", true) => move_with_key(event, host, runtime, viewport_rows, GridKey::CtrlHome),
        ("End", true) => move_with_key(event, host, runtime, viewport_rows, GridKey::CtrlEnd),
        ("Home", false) => move_with_key(event, host, runtime, viewport_rows, GridKey::Home),
        ("End", false) => move_with_key(event, host, runtime, viewport_rows, GridKey::End),
        ("PageUp", _) => move_with_key(event, host, runtime, viewport_rows, GridKey::PageUp),
        ("PageDown", _) => move_with_key(event, host, runtime, viewport_rows, GridKey::PageDown),
        _ => {}
    }
}

/// Moves focus for one navigation key, reloading the window only when the target
/// leaves it (the window follows the focus).
fn move_with_key(
    event: &KeyboardEvent,
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    viewport_rows: u64,
    key: GridKey,
) {
    event.prevent_default();
    let (active, ncols, bands) = {
        let runtime = runtime.borrow();
        // The bands the header shows (issue #319); none is the one-row header.
        let bands: Vec<(usize, usize)> = runtime.view.as_ref().map_or_else(Vec::new, |view| {
            view.bands
                .iter()
                .map(|band| (band.first, band.count))
                .collect()
        });
        (
            runtime.active,
            // The action columns are places on the row like any other.
            runtime.state.schema().len() + actions_of(host).len(),
            bands,
        )
    };
    // The keys walk what is rendered: every row, or the page.
    let area = paging_of(host, runtime);
    let next = grid::move_banded(
        active.in_row(|row| row.saturating_sub(area.base)),
        key,
        ncols,
        area.rows,
        viewport_rows,
        shows_selection(host),
        &bands,
    )
    .in_row(|row| area.base + row);
    go_to(host, runtime, key, active, next);
}

/// Makes `next` the active cell and puts the focus on it; a row outside the
/// window moves the window — and the scroll — to it first. `key` says which way
/// the move went, `active` is where it came from.
pub(super) fn go_to(
    host: &HtmlElement,
    runtime: &Rc<RefCell<GridRuntime>>,
    key: GridKey,
    active: ActiveCell,
    next: ActiveCell,
) {
    let (total_count, window, pool) = {
        let runtime = runtime.borrow();
        let pool = runtime
            .view
            .as_ref()
            .map(|view| view.pool() as u64)
            .unwrap_or_else(|| pool_of(host));
        (runtime.state.row_count(), runtime.state.window(), pool)
    };
    let area = paging_of(host, runtime);
    // A page has no window to move: a row past its end is its last one.
    let (next, reload) = if area.size.is_some() {
        let last = area.base + area.rows.saturating_sub(1);
        (next.in_row(|row| row.clamp(area.base, last)), None)
    } else {
        let reload = grid::requested_window(key, next, window, total_count, pool);
        (next, reload)
    };

    runtime.borrow_mut().set_active(next);
    match reload {
        Some(new_offset) => {
            if let Some(cell) = next.data() {
                scroll_to_far_row(runtime, cell.row);
            }
            runtime
                .borrow_mut()
                .state
                .set_window(Window::new(new_offset, pool));
            run_query(host, QueryKind::Window, true);
        }
        None => {
            if let Some(root) = host.shadow_root() {
                let viewport = runtime.borrow().scroll.viewport.clone();
                focus_from(&root, viewport.as_ref(), active, next);
            }
        }
    }
}

/// `Enter`/`Space` on a header cell sorts by its column and re-runs the query;
/// on a data cell it is a no-op.
///
/// A plain activation toggles the **single** sort (asc → desc → default). With
/// `Shift` the column is added/removed as an **additional** key, keeping the
/// existing keys' order. Either way the grid keeps at least the default sort
/// (rule S6) and returns to the first window.
pub(super) fn activate_header(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, multi: bool) {
    let active = runtime.borrow().active;
    let ActiveCell::Header { col } = active else {
        return;
    };
    let field = {
        let runtime = runtime.borrow();
        runtime
            .state
            .schema()
            .fields()
            .get(col)
            .map(|field| field.name.as_str().to_owned())
    };
    let Some(field) = field else {
        return;
    };
    let pool = pool_of(host);
    {
        let mut runtime = runtime.borrow_mut();
        if multi {
            runtime.state.toggle_sort_multi(&field);
        } else {
            runtime.state.toggle_sort(&field);
        }
        // Clearing the last sort falls back to the default first column so the
        // next page request still has a total order (rule S6).
        runtime.state.ensure_sorted();
        runtime.state.set_window(Window::new(0, pool));
    }
    // Sorting drops the selection (a selection names positions, and the order
    // just changed): the page hears it the same way it hears every other
    // selection change.
    announce_if_cleared(host, runtime);
    run_query(host, QueryKind::Data, true);
    dispatch_view(host);
}

/// `Escape` returns focus to the first cell of the grid (the top-left header
/// cell), loading the first window if the grid had scrolled on.
fn escape_to_first(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) {
    let (from, offset, ncols) = {
        let runtime = runtime.borrow();
        (
            runtime.active,
            runtime.state.window().offset,
            runtime.state.schema().len(),
        )
    };
    if ncols == 0 {
        return;
    }
    let pool = pool_of(host);
    let first = ActiveCell::Header { col: 0 };
    runtime.borrow_mut().set_active(first);
    if offset != 0 {
        runtime.borrow_mut().state.set_window(Window::new(0, pool));
        run_query(host, QueryKind::Window, true);
    } else if let Some(root) = host.shadow_root() {
        let viewport = runtime.borrow().scroll.viewport.clone();
        focus_from(&root, viewport.as_ref(), from, first);
    }
}

/// Moves the focus to the first cell of the row at `row` — a node's parent
/// (issue #135) — loading the window around it when it is not in view.
fn move_to_row(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>, row: u64) {
    let (from, window, total) = {
        let runtime = runtime.borrow();
        (
            runtime.active,
            runtime.state.window(),
            runtime.state.total_count(),
        )
    };
    let next = ActiveCell::Data(CellRef { row, col: 0 });
    runtime.borrow_mut().set_active(next);
    if row < window.offset || row >= window.offset + window.count {
        let pool = pool_of(host);
        let offset = grid::window_offset_for_row(row, total, pool);
        scroll_to_far_row(runtime, row);
        runtime
            .borrow_mut()
            .state
            .set_window(Window::new(offset, pool));
        run_query(host, QueryKind::Window, true);
    } else if let Some(root) = host.shadow_root() {
        let viewport = runtime.borrow().scroll.viewport.clone();
        focus_from(&root, viewport.as_ref(), from, next);
    }
}
