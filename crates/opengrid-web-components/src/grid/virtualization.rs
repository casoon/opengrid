//! The pure arithmetic of a virtualized grid: how tall the sizer is, which rows
//! a scroll offset shows, where a row stands, and which pool element draws it.
//! No DOM here, so all of it runs (and is tested) on the host.

use super::OVERSCAN;

/// The first logical row visible at `scroll_top`.
///
/// With rows at `r * row_height` and a sticky header, the row whose top is at or
/// below the scroll offset is `scroll_top / row_height`. Past [`MAX_SIZER_PX`]
/// the argument is the *virtual* top, `scroll_top + shift` (see [`ScrollScale`]).
pub const fn visible_start(scroll_top: u64, row_height: u64) -> u64 {
    scroll_top / row_height
}

/// The tallest sizer the grid asks a browser for, in pixels.
///
/// A browser caps the height of an element: measured, Chromium 153 and WebKit
/// 26.6 stop at 33 554 428 px, Firefox at about 17.9 million. 10 million leaves
/// 40 % headroom below the lowest, and stays under 2^24, so every pixel offset
/// written into a `translateY` is an exact `f32` in the compositor. It is
/// 312 500 rows at 32 px. A result whose rows need more is scrolled through a
/// [`ScrollScale`]; one that needs less is drawn exactly as before.
pub const MAX_SIZER_PX: u64 = 10_000_000;

/// The sizer's height: the rows' height, never more than [`MAX_SIZER_PX`].
pub fn sizer_height(rows: u64, row_height: u64) -> u64 {
    rows.saturating_mul(row_height).min(MAX_SIZER_PX)
}

/// How many pixels `rows` rows of `row_height` are taller than the sizer may be.
pub fn squeezed_px(rows: u64, row_height: u64) -> u64 {
    rows.saturating_mul(row_height).saturating_sub(MAX_SIZER_PX)
}

/// Whether `rows` rows of `row_height` need more than [`MAX_SIZER_PX`].
pub fn is_capped(rows: u64, row_height: u64) -> bool {
    squeezed_px(rows, row_height) > 0
}

/// The rows whose detail panel is open, as `(row, height in px)` sorted by row
/// (issue #318). A panel is one more `row` under its master, `height` tall, and
/// every row after it sits that much lower — and one `aria-rowindex` later.
pub type Panels = [(u64, u64)];

/// The pixels of the panels that stand above `row` (the row's own is below it).
pub fn panel_px_before(panels: &Panels, row: u64) -> u64 {
    panels
        .iter()
        .take_while(|(open, _)| *open < row)
        .map(|(_, px)| px)
        .sum()
}

/// How many panels stand above `row`.
pub fn panels_before(panels: &Panels, row: u64) -> u64 {
    panels.iter().take_while(|(open, _)| *open < row).count() as u64
}

/// The row at the pixel `y` of the sizer, panels counted: [`visible_start`] when
/// there are none. Inside a panel it is the panel's master, so the window keeps
/// the row the panel belongs to.
pub fn row_at(panels: &Panels, row_height: u64, y: u64) -> u64 {
    let mut above = 0;
    for (row, px) in panels {
        let end = (row + 1).saturating_mul(row_height).saturating_add(above);
        if y < end {
            break;
        }
        if y < end.saturating_add(*px) {
            return *row;
        }
        above = above.saturating_add(*px);
    }
    visible_start(y.saturating_sub(above), row_height)
}

/// The row `row`'s offset in the sizer: `row * row_height - shift`.
///
/// Unscaled (`capped` false, `shift` 0) it is the product, as it always was.
/// Capped, a row whose place would lie outside the sizer — the focused row,
/// pinned while the reader scrolled far away from it — is parked two rows above
/// the sizer (or at its last slot). There it is clipped or under the sticky
/// header, and it does not stretch the scroll area: a place at millions of
/// pixels would, in Firefox even upwards (measured: a row parked at -10 000 000
/// px halved the scroll height, which then ended at row 2 967 129 of 3 000 000).
pub fn row_top(row: u64, row_height: u64, shift: u64, capped: bool) -> i64 {
    let top = i128::from(row) * i128::from(row_height) - i128::from(shift);
    if !capped {
        return top as i64;
    }
    let last_slot = i128::from(MAX_SIZER_PX.saturating_sub(row_height));
    top.clamp(-2 * i128::from(row_height), last_slot) as i64
}

/// Where a scrolled viewport stands once a [`ScrollScale`] has read it: the
/// browser's `scrollTop` and the pixels the rows are shifted by. The virtual
/// position — what [`visible_start`] divides — is their sum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub scroll_top: u64,
    pub shift: u64,
}

impl Placement {
    /// The scroll position in the unsqueezed result, in pixels.
    pub const fn virtual_top(self) -> u64 {
        self.scroll_top + self.shift
    }
}

/// How a result taller than [`MAX_SIZER_PX`] is scrolled (issue #284).
///
/// The sizer is `MAX_SIZER_PX` high, the result `squeezed` pixels higher. A
/// row sits at `row * row_height - shift` in the sizer and the first visible row
/// comes from the *virtual* top, `scrollTop + shift`. Two maps keep the scroll
/// bar and the wheel both honest:
///
/// * **Coarse.** A scroll that moved by more than a scroll bar's thumb can
///   ([`Self::jump`]) maps proportionally, `virtual = scrollTop * (max + squeezed) / max`,
///   so the thumb says where in the result the reader is. `scrollTop` 0 is row 0
///   and `scrollTop` = max is the last row at the bottom edge, to the pixel.
/// * **Fine.** Anything smaller — a wheel notch, a touch drag, `PageDown`, an arrow
///   key — moves the virtual position by as many pixels as the browser moved
///   `scrollTop`: a notch is a few rows, not thousands. The shift stays.
///   Within [`Self::margin`] of either end of the scroll range the scroll position is put
///   back to the proportional place of the virtual one (the shift absorbs the
///   difference, so the rows do not move on screen), which is what lets the
///   wheel run into row 0 and the last row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollScale {
    /// `scrollHeight - clientHeight` of the viewport.
    max_scroll: u64,
    /// How many pixels the rows are taller than the sizer.
    squeezed: u64,
    client_height: u64,
}

impl ScrollScale {
    /// The scale for `rows` rows of `row_height`, or `None` while they fit the
    /// sizer or the viewport has no scroll range (not laid out).
    pub fn new(rows: u64, row_height: u64, max_scroll: u64, client_height: u64) -> Option<Self> {
        let squeezed = squeezed_px(rows, row_height);
        (squeezed > 0 && max_scroll > 0).then_some(Self {
            max_scroll,
            squeezed,
            client_height,
        })
    }

    /// The virtual scroll range: the last position the rows can be scrolled to.
    pub const fn virtual_range(&self) -> u64 {
        self.max_scroll + self.squeezed
    }

    /// A scroll that moved further than this is a drag of the thumb: the least
    /// the thumb can move is `max_scroll / client_height` pixels.
    pub fn jump(&self) -> u64 {
        (self.max_scroll / (2 * self.client_height.max(1))).max(4 * self.client_height)
    }

    /// A row this close to the virtual top, in pixels, is reached by the
    /// browser's own scrolling (`scrollIntoView`); a further one needs the
    /// position placed first.
    pub fn near(&self) -> u64 {
        4 * self.client_height
    }

    /// The distance from either end of the scroll range within which the scroll
    /// position follows the virtual one.
    pub fn margin(&self) -> u64 {
        (2 * self.client_height).max(1000)
    }

    /// The virtual position the proportional map gives `scroll_top`.
    pub fn coarse(&self, scroll_top: u64) -> u64 {
        let scroll_top = u128::from(scroll_top.min(self.max_scroll));
        (scroll_top * u128::from(self.virtual_range()) / u128::from(self.max_scroll)) as u64
    }

    /// The inverse of [`Self::coarse`]: `scroll_top_of(coarse(s)) == s`.
    pub fn scroll_top_of(&self, virtual_top: u64) -> u64 {
        let virtual_top = u128::from(virtual_top.min(self.virtual_range()));
        let range = u128::from(self.virtual_range());
        (virtual_top * u128::from(self.max_scroll)).div_ceil(range) as u64
    }

    /// The placement that shows `virtual_top` with the scroll position at its
    /// proportional place.
    pub fn place_virtual(&self, virtual_top: u64) -> Placement {
        let virtual_top = virtual_top.min(self.virtual_range());
        let scroll_top = self.scroll_top_of(virtual_top);
        Placement {
            scroll_top,
            shift: virtual_top - scroll_top,
        }
    }

    /// The placement after the viewport scrolled to `scroll_top` from
    /// `previous`. When the answer's `scroll_top` differs, the caller sets it.
    pub fn place(&self, previous: Placement, scroll_top: u64) -> Placement {
        if scroll_top == 0 {
            return Placement::default();
        }
        if scroll_top >= self.max_scroll {
            return Placement {
                scroll_top,
                shift: self.squeezed,
            };
        }
        if scroll_top.abs_diff(previous.scroll_top) > self.jump() {
            return Placement {
                scroll_top,
                shift: self.coarse(scroll_top) - scroll_top,
            };
        }
        let margin = self.margin();
        if scroll_top < margin || scroll_top + margin > self.max_scroll {
            return self.place_virtual(scroll_top + previous.shift);
        }
        Placement {
            scroll_top,
            shift: previous.shift.min(self.squeezed),
        }
    }
}

/// The window start for a visible row, keeping [`OVERSCAN`] rows above it.
///
/// Clamped to `[0, total_count - pool]` so the last window ends at the last row
/// and never runs past the result.
pub fn window_offset(visible_start: u64, total_count: u64, pool: u64) -> u64 {
    window_offset_for_row(visible_start, total_count, pool)
}

/// The window start that contains `row`, keeping [`OVERSCAN`] rows above it and
/// clamped so the window stays inside `[0, total_count)`.
///
/// `lead` shrinks with a small pool so the row is always inside the window even
/// when the pool is shorter than the overscan.
pub fn window_offset_for_row(row: u64, total_count: u64, pool: u64) -> u64 {
    let max_offset = total_count.saturating_sub(pool);
    let lead = OVERSCAN.min(pool.saturating_sub(1));
    row.saturating_sub(lead).min(max_offset)
}

/// Keeps a window offset inside `[0, total_count - pool]`.
///
/// For an offset that already is a window start, when the list under it got
/// shorter: unlike [`window_offset_for_row`] it takes no [`OVERSCAN`] lead off,
/// so a start that fits stays where it is.
pub fn clamp_window_offset(offset: u64, total_count: u64, pool: u64) -> u64 {
    offset.min(total_count.saturating_sub(pool))
}

/// The logical rows of a window, hidded by `total_count`.
pub fn window_rows(offset: u64, total_count: u64, pool: u64) -> Vec<u64> {
    let end = offset.saturating_add(pool).min(total_count);
    (offset..end).collect()
}

/// Assigns logical rows to pool slots, **pinning the focused row**.
///
/// Rules (point 17):
///
/// * A slot whose row is still inside `rows` keeps it, so scrolling reuses the
///   same node for the same logical row where possible.
/// * The slot that already holds `focus` always keeps it — even when the row
///   left the window — so the focused DOM node is never reassigned and focus
///   survives scrolling.
/// * Remaining rows fill the free slots in order. If the pinned row leaves no
///   room for the whole window, one window row is dropped from the edge farthest
///   from the focus (still invisible thanks to the overscan) — but never the first
///   or the last row of the result (`total`), which a window that reaches it must
///   draw (#309).
pub fn assign_pool(
    old: &[Option<u64>],
    focus: Option<u64>,
    rows: &[u64],
    pool: usize,
    total: u64,
) -> Vec<Option<u64>> {
    use std::collections::HashSet;

    let row_set: HashSet<u64> = rows.iter().copied().collect();
    let mut new = vec![None; pool];
    for (slot, current) in old.iter().enumerate().take(pool) {
        if let Some(row) = current
            && (row_set.contains(row) || Some(*row) == focus)
        {
            new[slot] = Some(*row);
        }
    }

    let pinned = new.iter().filter(|slot| slot.is_some()).count();
    let capacity = pool.saturating_sub(pinned);
    let mut to_place: Vec<u64> = rows
        .iter()
        .copied()
        .filter(|row| !new.contains(&Some(*row)))
        .collect();
    if to_place.len() > capacity {
        let drop = to_place.len() - capacity;
        // The focus is below the window when it scrolls down past it: drop the
        // rows at the top (smallest), otherwise drop the bottom (largest).
        // A window that ends at the last row keeps it, one that starts at row 0
        // keeps that: the edge that is not an end of the result is the one to drop.
        let at_start = rows.first() == Some(&0);
        let at_end = rows.last().is_some_and(|last| last + 1 == total);
        let focus_below = focus
            .map(|focus| rows.last().is_none_or(|last| focus > *last))
            .unwrap_or(false);
        let drop_top = match (at_start, at_end) {
            (false, true) => true,
            (true, false) => false,
            _ => focus_below,
        };
        if drop_top {
            to_place.drain(0..drop);
        } else {
            let keep = to_place.len() - drop;
            to_place.truncate(keep);
        }
    }

    let mut free: Vec<usize> = (0..pool).filter(|slot| new[*slot].is_none()).collect();
    free.reverse();
    for row in to_place {
        if let Some(slot) = free.pop() {
            new[slot] = Some(row);
        }
    }
    new
}
