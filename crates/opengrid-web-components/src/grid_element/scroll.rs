//! The scroll controller: the window that follows the viewport, jumps to a far row, and the queries a scroll schedules.

use super::*;

/// Puts the viewport back at the offset the runtime remembers.
pub(super) fn restore_scroll(runtime: &Rc<RefCell<GridRuntime>>) {
    let (viewport, top) = {
        let borrowed = runtime.borrow();
        (borrowed.scroll.viewport.clone(), borrowed.scroll.scroll_top)
    };
    if let Some(viewport) = viewport
        && viewport.scroll_top() != top
    {
        viewport.set_scroll_top(top);
    }
}

/// Sets the window to the one the remembered offset shows — what
/// [`on_scroll`] would ask for, so its event after a restore asks nothing.
pub(super) fn window_from_scroll(runtime: &Rc<RefCell<GridRuntime>>) {
    let mut borrowed = runtime.borrow_mut();
    let window = borrowed.state.window();
    let virtual_top = grid::Placement {
        scroll_top: borrowed.scroll.scroll_top.max(0) as u64,
        shift: borrowed.scroll.shift,
    }
    .virtual_top();
    let offset = grid::window_offset(
        detail::row_at(&borrowed, virtual_top),
        borrowed.state.row_count(),
        window.count,
    );
    borrowed.state.set_window(Window::new(offset, window.count));
}

/// How a result taller than the sizer may be is scrolled, measured now: `None`
/// while its rows fit (nothing is scaled then) or the viewport has no scroll
/// range yet.
fn scroll_scale(runtime: &GridRuntime, viewport: &Element) -> Option<grid::ScrollScale> {
    // Asked on every scroll event: the layout is not read for a result that fits.
    if !grid::is_capped(runtime.state.row_count(), runtime.scroll.row_height) {
        return None;
    }
    let client = viewport.client_height();
    grid::ScrollScale::new(
        runtime.state.row_count(),
        runtime.scroll.row_height,
        (viewport.scroll_height() - client).max(0) as u64,
        client.max(0) as u64,
    )
}

/// Puts the scroll position where `row` is, when it is further from the viewport
/// than the browser's own scrolling (`scrollIntoView` of the focus) should be
/// trusted with: past [`grid::MAX_SIZER_PX`] a row far away sits outside the
/// sizer until the position is placed (issue #284). Nothing happens for a row
/// close by, or while the rows fit the sizer.
pub(super) fn scroll_to_far_row(runtime: &Rc<RefCell<GridRuntime>>, row: u64) {
    let (viewport, top) = {
        let mut borrowed = runtime.borrow_mut();
        let Some(viewport) = borrowed.scroll.viewport.clone() else {
            return;
        };
        let Some(scale) = scroll_scale(&borrowed, &viewport) else {
            return;
        };
        let wanted = row.saturating_mul(borrowed.scroll.row_height);
        let current = grid::Placement {
            scroll_top: borrowed.scroll.scroll_top.max(0) as u64,
            shift: borrowed.scroll.shift,
        }
        .virtual_top();
        if wanted.abs_diff(current) <= scale.near() {
            return;
        }
        let placed = scale.place_virtual(wanted);
        let top = i32::try_from(placed.scroll_top).unwrap_or(i32::MAX);
        borrowed.scroll.scroll_top = top;
        borrowed.scroll.shift = placed.shift;
        (viewport, top)
    };
    viewport.set_scroll_top(top);
}

/// Scrolls to the active row when a fresh pool cannot show it, and answers
/// whether it did.
///
/// A fresh pool has no pinned slot (see [`grid::assign_pool`]): an active row
/// the pin kept on screen outside the loaded window exists only in the DOM the
/// grid just threw away. Left like that, no cell would carry `tabindex="0"`,
/// and `Tab` would skip the grid. The grid goes where its active cell is —
/// where `Tab` would take the reader anyway — and loads that window: one
/// [`QueryKind::Window`] query, because what the result *is* has not changed.
pub(super) fn follow_active_row(host: &HtmlElement, runtime: &Rc<RefCell<GridRuntime>>) -> bool {
    // While paging, the window is the page, and the active row is on it.
    if is_paging(host) {
        return false;
    }
    {
        let mut borrowed = runtime.borrow_mut();
        let Some(row) = borrowed.active.data().map(|cell| cell.row) else {
            return false;
        };
        let window = borrowed.state.window();
        if (window.offset..window.offset.saturating_add(window.count)).contains(&row) {
            return false;
        }
        let top = detail::top_of(&borrowed, row);
        let scale = borrowed
            .scroll
            .viewport
            .as_ref()
            .and_then(|viewport| scroll_scale(&borrowed, viewport));
        let placed = match scale {
            Some(scale) => scale.place_virtual(top),
            None => grid::Placement {
                scroll_top: top,
                shift: 0,
            },
        };
        borrowed.scroll.scroll_top = i32::try_from(placed.scroll_top).unwrap_or(i32::MAX);
        borrowed.scroll.shift = placed.shift;
    }
    window_from_scroll(runtime);
    true
}

/// Handles a scroll of the viewport: derives the new window from `scrollTop` and
/// schedules a coalesced query for the next animation frame.
///
/// A fast scroll can fire many events before a frame renders; the schedule flag
/// makes them collapse into a single query.
pub(super) fn on_scroll(event: Event) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    // The filter row and the viewport share one horizontal position, so a
    // filter field stays under its column (issue #62). Written only where it
    // differs, so the echo of the other's scroll event stops at once.
    if let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        && let Some(runtime) = runtime(&host)
    {
        let part = target.get_attribute("part").unwrap_or_default();
        let from_viewport = part.split_whitespace().any(|name| name == "viewport");
        let other = if from_viewport {
            root.query_selector("[part=\"filter\"]").ok().flatten()
        } else if part == "filter" {
            root.query_selector("[part~=\"viewport\"]").ok().flatten()
        } else {
            None
        };
        if let Some(other) = other {
            let echo = runtime.borrow_mut().scroll.scroll_echo.take();
            let is_echo = echo == Some((from_viewport, target.scroll_left()));
            // Scrolled sideways, a group's label keeps to its pinned column
            // (issue #316, `pins::pins_css`). Written when it changes.
            if from_viewport && target.has_attribute("data-scrolled") != (target.scroll_left() != 0)
            {
                let _ = target.toggle_attribute("data-scrolled");
            }
            runtime.borrow_mut().scroll.scroll_left = target.scroll_left();
            if !is_echo && other.scroll_left() != target.scroll_left() {
                let before = other.scroll_left();
                other.set_scroll_left(target.scroll_left());
                // Only a scroll that happened sends an event back.
                if other.scroll_left() != before {
                    runtime.borrow_mut().scroll.scroll_echo =
                        Some((!from_viewport, other.scroll_left()));
                }
            }
        }
    }
    // The shadows at the edges follow a sideways scroll (issue #525).
    if event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|target| target.get_attribute("part"))
        .is_some_and(|part| part.split_whitespace().any(|name| name == "viewport"))
    {
        orientation::edges(&root);
    }
    // While paging there is nothing to scroll into: the sizer is the page, and
    // the window belongs to the pager (point 38).
    if is_paging(&host) {
        return;
    }
    let Some(runtime) = runtime(&host) else {
        return;
    };
    // The capture listener hears every scroller in the root — the filter row
    // and the facets scroll too — and only the viewport moves the window.
    let Some(viewport) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .filter(|target| {
            target
                .get_attribute("part")
                .is_some_and(|part| part.split_whitespace().any(|name| name == "viewport"))
        })
    else {
        return;
    };
    let mut scroll_top = viewport.scroll_top().max(0);
    let read_top = scroll_top;
    // Past the sizer's limit the position is read through the scale (issue
    // #284); a change of the shift moves every row, window or not.
    let (shifted, moved, put_back) = {
        let mut borrowed = runtime.borrow_mut();
        let previous = grid::Placement {
            scroll_top: borrowed.scroll.scroll_top.max(0) as u64,
            shift: borrowed.scroll.shift,
        };
        let placed = match scroll_scale(&borrowed, &viewport) {
            Some(scale) => scale.place(previous, scroll_top as u64),
            None => grid::Placement {
                scroll_top: scroll_top as u64,
                shift: 0,
            },
        };
        if placed.scroll_top != scroll_top as u64 {
            scroll_top = i32::try_from(placed.scroll_top).unwrap_or(i32::MAX);
            viewport.set_scroll_top(scroll_top);
        }
        borrowed.scroll.shift = placed.shift;
        // Remembered for the return: a browser forgets it (point 74).
        borrowed.scroll.scroll_top = scroll_top;
        (
            placed.shift != previous.shift,
            u64::from(read_top.abs_diff(previous.scroll_top as i32)),
            scroll_top != read_top,
        )
    };
    let scroll_top = grid::Placement {
        scroll_top: scroll_top as u64,
        shift: runtime.borrow().scroll.shift,
    }
    .virtual_top();

    let (total_count, pool, offset, first_row) = {
        let runtime = runtime.borrow();
        let pool = runtime
            .view
            .as_ref()
            .map(|view| view.pool() as u64)
            .unwrap_or(0);
        (
            runtime.state.row_count(),
            pool,
            runtime.state.window().offset,
            detail::row_at(&runtime, scroll_top),
        )
    };
    // The rows in sight beside the scroll bar, while a fling runs (#525).
    orientation::on_scroll(&host, &viewport, moved as f64, first_row);
    let wanted = (total_count > 0 && pool > 0)
        .then(|| grid::window_offset(first_row, total_count, pool))
        .filter(|wanted| *wanted != offset);
    // A changed shift moves every row of the window. After a jump that asks for
    // another window and carried the old rows out of sight — the browser moved
    // them by more than the window and the viewport are high, and the position
    // was not put back — the answer's render places the new rows with the new
    // shift. Placing the old ones first is a second pass over the whole window
    // in the same frame, which every jump over a scaled result paid (#518).
    let out_of_sight = {
        let borrowed = runtime.borrow();
        let client = viewport.client_height().max(0) as u64;
        !put_back && moved > pool.saturating_mul(borrowed.scroll.row_height) + client
    };
    if shifted && !(wanted.is_some() && out_of_sight) {
        render(&host, false);
    }
    let Some(wanted) = wanted else {
        return;
    };
    runtime.borrow_mut().scroll.pending_offset = Some(wanted);
    schedule_scroll_query(&host, &runtime);
}

/// Schedules the pending scroll window as one query on the next animation frame.
fn schedule_scroll_query(host: &HtmlElement, grid_runtime: &Rc<RefCell<GridRuntime>>) {
    if grid_runtime.borrow().scroll.raf_pending {
        return;
    }
    grid_runtime.borrow_mut().scroll.raf_pending = true;
    let host = host.clone();
    let callback = Closure::once_into_js(move || {
        let Some(runtime) = runtime(&host) else {
            return;
        };
        let offset = {
            let mut runtime = runtime.borrow_mut();
            runtime.scroll.raf_pending = false;
            runtime.scroll.pending_offset.take()
        };
        let Some(offset) = offset else {
            return;
        };
        let pool = {
            let runtime = runtime.borrow();
            runtime
                .view
                .as_ref()
                .map(|view| view.pool() as u64)
                .unwrap_or(0)
        };
        if pool == 0 {
            return;
        }
        {
            let mut runtime = runtime.borrow_mut();
            if runtime.state.window().offset == offset {
                return;
            }
            runtime.state.set_window(Window::new(offset, pool));
        }
        run_query(&host, QueryKind::Window, false);
    });
    if let Some(window) = web_sys::window() {
        let _ = window.request_animation_frame(callback.unchecked_ref::<js_sys::Function>());
    }
}

/// The viewport height in rows, for the `PageUp`/`PageDown` step; falls back to
/// a constant when the browser has not laid the grid out yet.
pub(super) fn viewport_rows(runtime: &Rc<RefCell<GridRuntime>>) -> u64 {
    let borrowed = runtime.borrow();
    let height = borrowed
        .scroll
        .viewport
        .as_ref()
        .map(|viewport| viewport.client_height())
        .unwrap_or(0);
    if height > 0 {
        (height as u64 / borrowed.scroll.row_height).max(1)
    } else {
        grid::DEFAULT_VIEWPORT_ROWS
    }
}

/// Runs `f` once the browser has drawn `frames` more frames.
pub(super) fn after_frames(frames: u32, f: impl FnOnce() + 'static) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let callback = Closure::once_into_js(move || {
        if frames <= 1 {
            f();
        } else {
            after_frames(frames - 1, f);
        }
    });
    let _ = window.request_animation_frame(callback.unchecked_ref::<js_sys::Function>());
}
