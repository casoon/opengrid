//! Tests: The pure row/window arithmetic: pool assignment, window offsets, panels and the scroll scale.

use super::super::*;
use super::support::*;

/// The visible row is derived from the scroll offset and the row height.
#[test]
fn scroll_offset_maps_to_the_visible_row() {
    assert_eq!(visible_start(0, DEFAULT_ROW_HEIGHT), 0);
    assert_eq!(visible_start(DEFAULT_ROW_HEIGHT - 1, DEFAULT_ROW_HEIGHT), 0);
    assert_eq!(visible_start(DEFAULT_ROW_HEIGHT, DEFAULT_ROW_HEIGHT), 1);
    assert_eq!(
        visible_start(1_000_000, DEFAULT_ROW_HEIGHT),
        1_000_000 / DEFAULT_ROW_HEIGHT
    );
    // A configured row height scales the same math.
    assert_eq!(visible_start(95, 48), 1);
    assert_eq!(visible_start(96, 48), 2);
    assert_eq!(visible_start(480, 48), 10);
}

/// The window keeps the overscan above the visible row and clamps at the end.
#[test]
fn window_offset_clamps_to_the_result() {
    assert_eq!(window_offset(0, 100, 10), 0);
    assert_eq!(window_offset(50, 100, 10), 44);
    assert_eq!(window_offset(99, 100, 10), 90);
    assert_eq!(window_offset_for_row(0, 100, 10), 0);
    assert_eq!(window_offset_for_row(99, 100, 10), 90);
    assert_eq!(window_rows(90, 100, 10), (90..100).collect::<Vec<_>>());
    // A pool shorter than the overscan still contains its row.
    assert_eq!(window_offset_for_row(2, 5, 2), 1);
}

#[test]
fn clamping_a_window_offset_takes_no_lead_off() {
    // A start that fits is kept: running it through the row math again would
    // take the overscan off a second time (#342).
    assert_eq!(clamp_window_offset(40, 58, 12), 40);
    assert_eq!(clamp_window_offset(46, 58, 12), 46);
    // The list got shorter under the window: the last window that fits.
    assert_eq!(clamp_window_offset(46, 30, 12), 18);
    assert_eq!(clamp_window_offset(5, 3, 12), 0);
}

/// A result that fits the sizer is not scaled at all (issue #284).
/// Issue #318: a panel is that many pixels more between the rows, and the
/// position maps back to the row.
#[test]
fn panels_push_the_rows_below_and_scroll_back_to_their_row() {
    let panels: &Panels = &[(2, 100), (5, 50)];
    assert_eq!(panel_px_before(panels, 2), 0);
    assert_eq!(panel_px_before(panels, 3), 100);
    assert_eq!(panel_px_before(panels, 6), 150);
    assert_eq!(panels_before(panels, 3), 1);
    assert_eq!(panels_before(panels, 6), 2);
    // 32 px rows: row 2 is at 64, its panel at 96..196, row 3 at 196.
    assert_eq!(row_at(panels, 32, 95), 2);
    assert_eq!(
        row_at(panels, 32, 96),
        2,
        "inside the panel it is the master"
    );
    assert_eq!(row_at(panels, 32, 195), 2);
    assert_eq!(row_at(panels, 32, 196), 3);
    assert_eq!(row_at(&[], 32, 196), 6);
    // The inverse of the places the rows are given.
    for row in 0..12 {
        let top = row * 32 + panel_px_before(panels, row);
        assert_eq!(row_at(panels, 32, top), row, "row {row}");
    }
}

#[test]
fn a_result_that_fits_the_sizer_has_no_scale() {
    // 312 500 rows of 32px are exactly the limit.
    assert_eq!(sizer_height(312_500, 32), MAX_SIZER_PX);
    assert!(!is_capped(312_500, 32));
    assert!(ScrollScale::new(312_500, 32, 9_999_000, 800).is_none());
    assert!(is_capped(312_501, 32));
    assert_eq!(squeezed_px(312_501, 32), 32);
    assert_eq!(sizer_height(312_501, 32), MAX_SIZER_PX);
    assert_eq!(sizer_height(3_000_000, 32), MAX_SIZER_PX);
    assert_eq!(sizer_height(10, 32), 320);
    // Unscaled, a row sits at the product, as it always did.
    assert_eq!(row_top(7, 32, 0, false), 224);
    // An unlaid-out viewport has no scroll range to scale.
    assert!(ScrollScale::new(3_000_000, 32, 0, 0).is_none());
}

/// The proportional map is monotone, exact at both ends and invertible.
#[test]
fn the_coarse_map_is_monotone_and_exact_at_the_ends() {
    let scale = ScrollScale::new(3_000_000, 32, 9_999_700, 300).unwrap();
    let range = 9_999_700 + (96_000_000 - MAX_SIZER_PX);
    assert_eq!(scale.virtual_range(), range);
    assert_eq!(scale.coarse(0), 0);
    assert_eq!(scale.coarse(9_999_700), range);
    assert_eq!(scale.scroll_top_of(0), 0);
    assert_eq!(scale.scroll_top_of(range), 9_999_700);
    // Past the ends the map stays on them.
    assert_eq!(scale.coarse(u64::MAX), range);
    assert_eq!(scale.scroll_top_of(u64::MAX), 9_999_700);
    let mut last = 0;
    for scroll_top in (0..=9_999_700).step_by(99_997) {
        let virtual_top = scale.coarse(scroll_top);
        assert!(virtual_top >= last, "monotone at {scroll_top}");
        assert!(virtual_top >= scroll_top);
        // There and back is the same place.
        assert_eq!(scale.scroll_top_of(virtual_top), scroll_top);
        last = virtual_top;
    }
    // The other way round never leaves the range and is monotone too.
    let mut last = 0;
    for virtual_top in (0..=range).step_by(1_234_567) {
        let scroll_top = scale.scroll_top_of(virtual_top);
        assert!(scroll_top >= last && scroll_top <= 9_999_700);
        assert!(scroll_top <= virtual_top);
        last = scroll_top;
    }
    // The last scroll position shows the end of the result.
    let at_end = scale.place_virtual(scale.virtual_range());
    assert_eq!(at_end.scroll_top, 9_999_700);
    assert_eq!(at_end.virtual_top(), range);
}

/// A drag of the thumb maps proportionally; a wheel notch moves a few rows.
#[test]
fn a_jump_is_proportional_and_a_small_move_is_fine() {
    let scale = ScrollScale::new(3_000_000, 32, 9_999_700, 300).unwrap();
    let start = Placement::default();
    // Dragging the thumb to the middle lands in the middle of the result.
    let middle = scale.place(start, 4_999_850);
    assert_eq!(middle.scroll_top, 4_999_850);
    let row = visible_start(middle.virtual_top(), 32);
    assert!((1_499_000..=1_501_000).contains(&row), "row {row}");
    // A wheel notch from there is 100 virtual pixels, three rows.
    let after = scale.place(middle, 4_999_950);
    assert_eq!(after.shift, middle.shift);
    assert_eq!(after.virtual_top() - middle.virtual_top(), 100);
    // The very ends are the ends.
    assert_eq!(scale.place(middle, 0), Placement::default());
    let end = scale.place(middle, 9_999_700);
    assert_eq!(end.virtual_top(), scale.virtual_range());
    assert_eq!(end.shift, 96_000_000 - MAX_SIZER_PX);
}

/// Near an end the scroll position follows the virtual one, so the wheel can
/// run into row 0 and into the last row from anywhere.
#[test]
fn the_wheel_reaches_both_ends_after_a_jump() {
    let scale = ScrollScale::new(3_000_000, 32, 9_999_700, 300).unwrap();
    // Dragged to a spot near the top, then the wheel up: row 0 is reachable.
    let mut at = scale.place(Placement::default(), 70_000);
    let mut steps = 0;
    while at.virtual_top() > 0 {
        let moved = scale.place(at, at.scroll_top.saturating_sub(100));
        assert!(moved.virtual_top() <= at.virtual_top(), "never turns back");
        steps += 1;
        assert!(steps < 2_000_000, "the wheel gets there");
        at = moved;
    }
    assert_eq!(at, Placement::default());
    // And down to the last row from the middle.
    let mut at = scale.place(Placement::default(), 5_000_000);
    let mut steps = 0;
    while at.virtual_top() < scale.virtual_range() {
        let moved = scale.place(at, (at.scroll_top + 100).min(9_999_700));
        assert!(moved.virtual_top() >= at.virtual_top(), "never turns back");
        steps += 1;
        assert!(steps < 5_000_000, "the wheel gets there");
        at = moved;
    }
    assert_eq!(at.virtual_top(), scale.virtual_range());
    assert!(at.scroll_top <= 9_999_700);
}

/// A row's place is the product minus the shift; far away it is parked.
#[test]
fn a_far_row_is_parked_outside_the_sizer() {
    assert_eq!(row_top(1_000, 32, 31_000, true), 1_000);
    // Above the viewport by millions of pixels: above the sizer, not scrollable.
    assert_eq!(row_top(5, 32, 80_000_000, true), -64);
    // Below it: the last slot inside the sizer, never past its end.
    assert_eq!(row_top(2_999_999, 32, 0, true), (MAX_SIZER_PX - 32) as i64);
    // The last row at the last scroll position sits in the last slot exactly.
    let squeezed = squeezed_px(3_000_000, 32);
    assert_eq!(
        row_top(2_999_999, 32, squeezed, true),
        (MAX_SIZER_PX - 32) as i64
    );
}

/// A fresh assignment fills the free slots in order.
#[test]
fn assignment_fills_free_slots() {
    let slots = assign_pool(&[None; 3], None, &[0, 1, 2], 3, 3);
    assert_eq!(slots, [Some(0), Some(1), Some(2)]);
}

/// Existing assignments are kept when the row is still in the window.
#[test]
fn assignment_keeps_existing_rows() {
    let old = [Some(0), Some(1), Some(2)];
    let slots = assign_pool(&old, None, &[0, 1, 2, 3], 3, 4);
    assert_eq!(slots, [Some(0), Some(1), Some(2)]);
}

/// The focused row is pinned even when it left the window.
#[test]
fn assignment_pins_the_focused_row() {
    let old = [Some(6), Some(20), Some(21), Some(22)];
    let slots = assign_pool(&old, Some(6), &[20, 21, 22, 23], 4, 100);
    assert_eq!(slots[0], Some(6));
    assert!(!slots.contains(&Some(23)));
}

/// A far pin does not cost the last row of the result (#309): the window
/// ends at it, so the row dropped is the one at the top.
#[test]
fn a_far_pin_keeps_the_last_row_of_the_result() {
    let old = [Some(3), None, None, None];
    let rows = window_rows(96, 100, 4);
    let slots = assign_pool(&old, Some(3), &rows, 4, 100);
    assert_eq!(slots, [Some(3), Some(97), Some(98), Some(99)]);
}

/// Nor the first row, when the pin is far below a window at the start.
#[test]
fn a_far_pin_keeps_the_first_row_of_the_result() {
    let old = [Some(50), None, None, None];
    let rows = window_rows(0, 100, 4);
    let slots = assign_pool(&old, Some(50), &rows, 4, 100);
    assert_eq!(slots, [Some(50), Some(0), Some(1), Some(2)]);
}

/// A pin inside the window at the end costs nothing.
#[test]
fn a_pin_inside_the_window_at_the_end_loses_no_row() {
    let old = [Some(96), Some(97), Some(98), Some(99)];
    let rows = window_rows(96, 100, 4);
    let slots = assign_pool(&old, Some(97), &rows, 4, 100);
    assert_eq!(slots, [Some(96), Some(97), Some(98), Some(99)]);
}

/// When nothing is pinned the window fills the pool, dropping the far edge.
#[test]
fn assignment_scrolls_without_focus() {
    let old = [Some(0), Some(1), Some(2), Some(3)];
    let slots = assign_pool(&old, None, &[10, 11, 12, 13], 4, 100);
    assert_eq!(slots, [Some(10), Some(11), Some(12), Some(13)]);
}
