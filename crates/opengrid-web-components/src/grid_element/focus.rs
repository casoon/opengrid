//! Focus: where it may go, which cell holds the roving tabindex, and keeping the focus across renders, paging and filtering.

use super::*;
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

/// Moves the focus off a paging button the render has just disabled.
///
/// Pressing "Next" on the way to the last page disables the button the focus
/// stands on, and a browser then drops the focus to the document (WCAG 2.4.3).
/// The focus goes to the nearest button that still works, on the side the
/// reader was heading away from: "next" and "last" hand it back to "previous",
/// "first" and "previous" to "next". With none left it goes to the active cell.
pub(super) fn keep_pager_focus(host: &HtmlElement) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some(focused) = root.active_element() else {
        return;
    };
    if !focused.has_attribute("disabled") {
        return;
    }
    let Some(position) = focused
        .get_attribute("part")
        .and_then(|part| PAGER_BUTTONS.iter().position(|name| *name == part))
    else {
        return;
    };
    let candidates: Vec<&str> = if position >= 2 {
        PAGER_BUTTONS[..position].iter().rev().copied().collect()
    } else {
        PAGER_BUTTONS[position + 1..].to_vec()
    };
    let target = candidates.into_iter().find_map(|name| {
        root.query_selector(&format!("[part=\"{name}\"]:not([disabled])"))
            .ok()
            .flatten()
            .and_then(|button| button.dyn_into::<HtmlElement>().ok())
    });
    match target {
        Some(button) => {
            let _ = button.focus();
        }
        None => focus_active(host),
    }
}

/// Whether an answer may move the focus: from the table itself — a header or a
/// cell — yes; not when the reader has gone to a filter field or a toolbar
/// button while it was on its way (issue #223).
pub(super) fn may_take_focus(host: &HtmlElement) -> bool {
    let Some(root) = host.shadow_root() else {
        return true;
    };
    root.active_element()
        .is_none_or(|focused| focused.closest("td, th").ok().flatten().is_some())
}

/// Focuses the active cell (after a re-render) and scrolls it into view.
pub(super) fn focus_active(host: &HtmlElement) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some(runtime) = runtime(host) else {
        return;
    };
    let (active, viewport) = {
        let runtime = runtime.borrow();
        (runtime.active, runtime.scroll.viewport.clone())
    };
    focus_cell(&root, viewport.as_ref(), active);
}

/// Moves the DOM focus from `from` to `to` without re-rendering.
pub(super) fn focus_from(
    root: &ShadowRoot,
    viewport: Option<&Element>,
    from: ActiveCell,
    to: ActiveCell,
) {
    if from != to {
        set_tabindex(root, from, "-1");
    }
    focus_cell(root, viewport, to);
}

/// Sets `tabindex="0"` on `to`, focuses it and scrolls it into view.
///
/// A header cell is always at the top of the viewport (the `<thead>` is sticky),
/// so moving to it scrolls the viewport back to the first row.
fn focus_cell(root: &ShadowRoot, viewport: Option<&Element>, to: ActiveCell) {
    set_tabindex(root, to, "0");
    if let (ActiveCell::Header { .. } | ActiveCell::Band { .. }, Some(viewport)) = (to, viewport) {
        viewport.set_scroll_top(0);
    }
    let Ok(Some(target)) = root.query_selector(&selector(to)) else {
        return;
    };
    let Ok(target) = target.dyn_into::<HtmlElement>() else {
        return;
    };
    // Where the viewport stands sideways before anything scrolls. A cell that
    // has the focus already took it from a click, and the browser has scrolled
    // for it: then the last scroll event knows.
    let sideways = viewport.map(|viewport| {
        if root.active_element().as_ref() == Some(target.as_ref()) {
            scrolled_sideways(root).unwrap_or_else(|| viewport.scroll_left())
        } else {
            viewport.scroll_left()
        }
    });
    // A pinned cell is in sight wherever the grid is scrolled to, and WebKit
    // scrolls to the place it has in the row — in the next frame, after anything
    // this function can put right. So the focus does not scroll at all; the
    // scroll below, which is made at once, takes care of the row (#379).
    if is_pinned(&target) {
        let focus = web_sys::FocusOptions::new();
        focus.set_prevent_scroll(true);
        let _ = target.focus_with_options(&focus);
    } else {
        let _ = target.focus();
    }
    let options = ScrollIntoViewOptions::new();
    // `nearest` scrolls the minimum. For a cell that unfolded past the height of
    // the viewport (point 47) that still aligns its **top**, and the cells'
    // `scroll-margin-top` keeps that top clear of the sticky header — so the
    // value is read from its first line and the rest is scrolled to. Measured,
    // not assumed: without the scroll margin the first lines end up above the
    // header, with it they start right below it.
    options.set_block(ScrollLogicalPosition::Nearest);
    target.scroll_into_view_with_scroll_into_view_options(&options);
    // A pinned cell is in sight wherever the grid is scrolled to, and a
    // browser scrolls to the place it has in the row all the same (issue
    // #316): the grid would jump sideways under the reader.
    if let (Some(viewport), Some(sideways)) = (viewport, sideways)
        && is_pinned(&target)
    {
        viewport.set_scroll_left(sideways);
    }
}

/// Whether an element is kept in place by the pinned columns' sheet.
fn is_pinned(element: &Element) -> bool {
    web_sys::window()
        .and_then(|window| window.get_computed_style(element).ok().flatten())
        .and_then(|style| style.get_property_value("position").ok())
        .is_some_and(|position| position == "sticky")
}

/// How far the grid of `root` was scrolled sideways at its last scroll event.
fn scrolled_sideways(root: &ShadowRoot) -> Option<i32> {
    let host = root.host().dyn_into::<HtmlElement>().ok()?;
    Some(runtime(&host)?.borrow().scroll.scroll_left)
}

/// Sets the `tabindex` attribute of the DOM node of `active`.
fn set_tabindex(root: &ShadowRoot, active: ActiveCell, value: &str) {
    if let Ok(Some(node)) = root.query_selector(&selector(active)) {
        let _ = node.set_attribute("tabindex", value);
    }
}

/// The selector of the DOM node of `active` (its data attributes are rendered by
/// [`grid::patch_grid`]).
fn selector(active: ActiveCell) -> String {
    match active {
        // The selection column is addressed by `data-select`, not by a
        // `data-col` of its own: `data-col` means *schema column* everywhere
        // else, and the selection column is not one (point 61).
        // The cell is the target, the mark inside it is the widget that takes
        // the focus — a `columnheader` may not be a checkbox (point 61).
        ActiveCell::SelectAll => "[data-select=\"all\"] > [part=\"select-mark\"]".to_owned(),
        ActiveCell::Select { row } => {
            format!("tr:has(td[data-row=\"{row}\"]) > td[data-select=\"row\"]")
        }
        ActiveCell::Header { col } => format!("th[data-col=\"{col}\"]"),
        // A band's cell lists the columns it spans, and is found by any.
        ActiveCell::Band { col } => format!("th[{}~=\"{col}\"]", grid::BAND_ATTRIBUTE),
        ActiveCell::Data(cell) => {
            format!("td[data-row=\"{}\"][data-col=\"{}\"]", cell.row, cell.col)
        }
    }
}

/// Reads the active cell back from a DOM cell (click or `focusin`).
pub(super) fn active_from_element(element: &Element) -> Option<ActiveCell> {
    // The button inside an action cell stands for the cell (issue #189).
    if let Ok(Some(cell)) = element.closest("td[part=\"action-cell\"]")
        && !cell.is_same_node(Some(element))
    {
        return active_from_element(&cell);
    }
    // `closest`, not the attribute: the focus lands on the checkbox *inside*
    // the header cell, and a click can land on either.
    if let Some(cell) = element.closest("[data-select]").ok().flatten()
        && let Some(kind) = cell.get_attribute("data-select")
    {
        let element = &cell;
        return match kind.as_str() {
            "all" => Some(ActiveCell::SelectAll),
            "row" => element
                .closest("tr")
                .ok()
                .flatten()
                .and_then(|row| row.query_selector("td[data-row]").ok().flatten())
                .and_then(|cell| cell.get_attribute("data-row"))
                .and_then(|row| row.parse().ok())
                .map(|row| ActiveCell::Select { row }),
            _ => None,
        };
    }
    // A band's cell (issue #319): the first of the columns it spans.
    if let Some(spanned) = element.get_attribute(grid::BAND_ATTRIBUTE) {
        let col = spanned.split(' ').next()?.parse().ok()?;
        return Some(ActiveCell::Band { col });
    }
    let col: usize = element.get_attribute("data-col")?.parse().ok()?;
    match element.tag_name().to_ascii_lowercase().as_str() {
        "th" => Some(ActiveCell::Header { col }),
        "td" => {
            let row: u64 = element.get_attribute("data-row")?.parse().ok()?;
            Some(ActiveCell::Data(CellRef::new(row, col)))
        }
        _ => None,
    }
}

/// Puts the filter row right after a control in it took the focus (#379).
///
/// WebKit scrolls to a focused control in the next frame, not at once, and
/// neither with the row's `scroll-padding` in mind — a control ends up under
/// the pinned fields — nor leaving a pinned field alone — the row jumps to the
/// place the field has in it. So what the handler did at once is looked at
/// again two frames later, when that scroll has happened:
///
/// * a pinned field is in sight already: the row goes back to where it was
///   (`sideways`);
/// * any other control stands clear of the pinned fields, between those at
///   either end.
///
/// Only while the control still has the focus: a reader who moved on is left
/// alone.
fn settle_filter_focus(root: &ShadowRoot, row: &Element, control: &Element, sideways: Option<i32>) {
    let (root, row, control) = (root.clone(), row.clone(), control.clone());
    after_frames(2, move || {
        let Some(active) = root.active_element() else {
            return;
        };
        let focused = if control.get_attribute("data-filter-field").is_some() {
            control.contains(Some(&active))
        } else {
            active == control
        };
        if !focused {
            return;
        }
        if let Some(sideways) = sideways {
            if row.scroll_left() != sideways {
                row.set_scroll_left(sideways);
            }
            // The row had moved the table with it, by its scroll event.
            if let Ok(Some(viewport)) = root.query_selector("[part~=\"viewport\"]")
                && viewport.scroll_left() != sideways
            {
                viewport.set_scroll_left(sideways);
            }
            return;
        }
        // The room between the pinned fields at either end, where they stand
        // now: the row's `scroll-padding` is meant to say the same, but is a
        // computed number that has to agree with the fields to the pixel.
        let scrollport_left = row.get_bounding_client_rect().left() + f64::from(row.client_left());
        let width = f64::from(row.client_width());
        let (mut allowed_left, mut allowed_right) = (scrollport_left, scrollport_left + width);
        if let Ok(fields) = row.query_selector_all("[data-filter-track] > span") {
            for index in 0..fields.length() {
                let Some(field) = fields
                    .item(index)
                    .and_then(|node| node.dyn_into::<Element>().ok())
                else {
                    continue;
                };
                if !is_pinned(&field) {
                    continue;
                }
                let rect = field.get_bounding_client_rect();
                if rect.left() + rect.width() / 2.0 < scrollport_left + width / 2.0 {
                    allowed_left = allowed_left.max(rect.right());
                } else {
                    allowed_right = allowed_right.min(rect.left());
                }
            }
        }
        let rect = control.get_bounding_client_rect();
        if rect.left() < allowed_left {
            row.set_scroll_left(row.scroll_left() - (allowed_left - rect.left()).ceil() as i32);
        } else if rect.right() > allowed_right {
            row.set_scroll_left(row.scroll_left() + (rect.right() - allowed_right).ceil() as i32);
        }
    });
}

/// [`on_focus_in`] for the fields that fire no `focusin` in WebKit.
pub(super) fn on_focus_without_focusin(event: Event) {
    let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return;
    };
    if target
        .matches("input[type=\"date\"], input[type=\"time\"], input[type=\"datetime-local\"]")
        .unwrap_or(false)
    {
        on_focus_in(event);
    }
}

/// Keeps the runtime in step when the user focuses a cell directly (mouse click
/// or `Tab` into the grid).
pub(super) fn on_focus_in(event: Event) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    let Some(runtime) = runtime(&host) else {
        return;
    };
    let Some(target) = event.target() else {
        return;
    };
    let Ok(target) = target.dyn_into::<Element>() else {
        return;
    };
    // The filter row and the toolbar's row (issue #77) scroll sideways when
    // narrow and the facets scroll down, and a browser does not reliably bring
    // a control that takes the focus into view inside them — Chromium leaves
    // one that shows a few pixels at the edge where it is. Tabbing to one hidden past the edge is losing sight of
    // the focus (WCAG 2.4.11). The scrollers themselves are only focused by a
    // click, and a click needs no scrolling.
    if target
        .closest("[part=\"filter\"], [part=\"facets\"], [data-toolbar-row]")
        .ok()
        .flatten()
        .is_some_and(|scroller| scroller != target)
    {
        let options = ScrollIntoViewOptions::new();
        options.set_block(ScrollLogicalPosition::Nearest);
        options.set_inline(ScrollLogicalPosition::Nearest);
        // The operator button sits inside its field (issue #96): the whole
        // field comes into view, so the Tab from the button to the value lands
        // on a control that is already in sight.
        let into = if target.get_attribute("part").as_deref() == Some("filter-operator") {
            target.parent_element().unwrap_or_else(|| target.clone())
        } else {
            target.clone()
        };
        // A pinned column's field is in sight already; the row stays where
        // it was instead of scrolling to the field's place in it.
        let row = target.closest("[part=\"filter\"]").ok().flatten();
        let sideways = scrolled_sideways(&root);
        if let Ok(Some(field)) = target.closest("[data-filter-track] > span")
            && is_pinned(&field)
        {
            if let (Some(row), Some(sideways)) = (&row, sideways) {
                row.set_scroll_left(sideways);
                settle_filter_focus(&root, row, &target, Some(sideways));
            }
            return;
        }
        into.scroll_into_view_with_scroll_into_view_options(&options);
        if let Some(row) = &row {
            settle_filter_focus(&root, row, &into, None);
        }
        return;
    }
    let Some(active) = active_from_element(&target) else {
        return;
    };
    let (from, viewport) = {
        let runtime = runtime.borrow();
        (runtime.active, runtime.scroll.viewport.clone())
    };
    // A band's cell that has the focus already keeps the column the reader
    // came up from (issue #319): `↓` goes back to it.
    let same_band =
        matches!(from, ActiveCell::Band { .. }) && target.matches(&selector(from)).unwrap_or(false);
    if from == active || same_band {
        show_edit_hint(&host);
        orientation::show(&host);
        return;
    }
    range::on_focus(&host, &runtime, active);
    runtime.borrow_mut().set_active(active);
    focus_from(&root, viewport.as_ref(), from, active);
    // The focus moves without a frame; the footer's hint follows it (#523),
    // and the position with the crosshair (#525).
    show_edit_hint(&host);
    orientation::show(&host);
}

/// The shadow root a delegated listener was installed on.
/// The shadow root the event's target sits in.
///
/// A listener that outlives its popup finds the grid from the event instead of
/// holding it: a closure that captures the host, the root or a button in the
/// grid is a root of its own and keeps a removed grid from being collected
/// (issue #227).
pub(super) fn root_of_target(event: &Event) -> Option<ShadowRoot> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .get_root_node()
        .dyn_into::<ShadowRoot>()
        .ok()
}

pub(super) fn current_shadow_root(event: &Event) -> Option<ShadowRoot> {
    event.current_target()?.dyn_into::<ShadowRoot>().ok()
}
