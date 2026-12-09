//! Tests: Keyboard movement and the window a move asks for.

use super::super::*;
use super::support::*;

#[test]
fn a_printable_character_opens_the_editor_and_other_keys_do_not() {
    assert_eq!(typed_character("3", false, false), Some("3"));
    assert_eq!(typed_character("a", false, false), Some("a"));
    assert_eq!(typed_character("ä", false, false), Some("ä"));
    assert_eq!(typed_character("€", false, false), Some("€"));
    // Space selects the row; a named key is not a character.
    assert_eq!(typed_character(" ", false, false), None);
    for key in [
        "Enter",
        "F2",
        "Tab",
        "ArrowDown",
        "Delete",
        "Backspace",
        "Dead",
        "",
    ] {
        assert_eq!(typed_character(key, false, false), None, "{key}");
    }
    // A shortcut is not typing.
    assert_eq!(typed_character("a", true, false), None);
    assert_eq!(typed_character("c", false, true), None);
}

/// Arrow keys move by one and clamp to the whole result, not the window.
#[test]
fn arrows_move_and_clamp() {
    let active = ActiveCell::Data(CellRef::new(0, 0));
    let down = move_active(active, GridKey::ArrowDown, 2, 5, 3, true);
    assert_eq!(down, ActiveCell::Data(CellRef::new(1, 0)));
    // At the last row the move is clamped.
    assert_eq!(
        move_active(
            ActiveCell::Data(CellRef::new(4, 0)),
            GridKey::ArrowDown,
            2,
            5,
            3,
            true,
        ),
        ActiveCell::Data(CellRef::new(4, 0))
    );
    // Up from the first row enters the header.
    assert_eq!(
        move_active(active, GridKey::ArrowUp, 2, 5, 3, true),
        ActiveCell::Header { col: 0 }
    );
    // Down from the header enters the first row.
    assert_eq!(
        move_active(
            ActiveCell::Header { col: 0 },
            GridKey::ArrowDown,
            2,
            5,
            3,
            true
        ),
        ActiveCell::Data(CellRef::new(0, 0))
    );
    // Right/left clamp at the last/first column.
    assert_eq!(
        move_active(active, GridKey::ArrowRight, 2, 5, 3, true),
        ActiveCell::Data(CellRef::new(0, 1))
    );
    assert_eq!(
        move_active(
            ActiveCell::Data(CellRef::new(0, 1)),
            GridKey::ArrowRight,
            2,
            5,
            3,
            true,
        ),
        ActiveCell::Data(CellRef::new(0, 1))
    );
    // Left from the first schema column is the selection cell — with a
    // selection column that is the start of the row, not column 0.
    assert_eq!(
        move_active(active, GridKey::ArrowLeft, 2, 5, 3, true),
        ActiveCell::Select { row: 0 }
    );
    assert_eq!(
        move_active(
            ActiveCell::Select { row: 0 },
            GridKey::ArrowLeft,
            2,
            5,
            3,
            true
        ),
        ActiveCell::Select { row: 0 }
    );
    assert_eq!(
        move_active(
            ActiveCell::Select { row: 0 },
            GridKey::ArrowRight,
            2,
            5,
            3,
            true
        ),
        ActiveCell::Data(CellRef::new(0, 0))
    );
    // The selection column has a header of its own, and the vertical moves
    // treat it like any other column.
    assert_eq!(
        move_active(
            ActiveCell::Select { row: 0 },
            GridKey::ArrowUp,
            2,
            5,
            3,
            true
        ),
        ActiveCell::SelectAll
    );
    assert_eq!(
        move_active(ActiveCell::SelectAll, GridKey::ArrowDown, 2, 5, 3, true),
        ActiveCell::Select { row: 0 }
    );
    assert_eq!(
        move_active(ActiveCell::SelectAll, GridKey::ArrowRight, 2, 5, 3, true),
        ActiveCell::Header { col: 0 }
    );
    assert_eq!(
        move_active(
            ActiveCell::Header { col: 0 },
            GridKey::ArrowLeft,
            2,
            5,
            3,
            true
        ),
        ActiveCell::SelectAll
    );
}

/// Home/End move within the row; Ctrl+Home/End jump to the grid's corners.
#[test]
fn home_end_and_ctrl_jump() {
    let active = ActiveCell::Data(CellRef::new(1, 1));
    // `Home` is the start of the row, and with a selection column that is the
    // selection cell — the same place the eye starts.
    assert_eq!(
        move_active(active, GridKey::Home, 2, 5, 3, true),
        ActiveCell::Select { row: 1 }
    );
    assert_eq!(
        move_active(active, GridKey::End, 2, 5, 3, true),
        ActiveCell::Data(CellRef::new(1, 1))
    );
    assert_eq!(
        move_active(active, GridKey::CtrlHome, 2, 5, 3, true),
        ActiveCell::SelectAll
    );
    assert_eq!(
        move_active(active, GridKey::CtrlEnd, 2, 5, 3, true),
        ActiveCell::Data(CellRef::new(4, 1))
    );
}

/// Page keys move by a viewport and clamp to the whole result.
#[test]
fn page_keys_move_by_a_viewport() {
    let active = ActiveCell::Data(CellRef::new(0, 0));
    let next = move_active(active, GridKey::PageDown, 2, 100, 10, true);
    assert_eq!(next, ActiveCell::Data(CellRef::new(10, 0)));
    let up = move_active(
        ActiveCell::Data(CellRef::new(30, 0)),
        GridKey::PageUp,
        2,
        100,
        10,
        true,
    );
    assert_eq!(up, ActiveCell::Data(CellRef::new(20, 0)));
    // At the last row the move clamps.
    assert_eq!(
        move_active(
            ActiveCell::Data(CellRef::new(99, 0)),
            GridKey::PageDown,
            2,
            100,
            10,
            true,
        ),
        ActiveCell::Data(CellRef::new(99, 0))
    );
}

/// A move inside the window asks for no reload; a move outside does.
#[test]
fn a_move_outside_the_window_requests_it() {
    let window = Window::new(0, 10);
    assert_eq!(
        requested_window(
            GridKey::ArrowDown,
            ActiveCell::Data(CellRef::new(5, 0)),
            window,
            100,
            10
        ),
        None
    );
    assert_eq!(
        requested_window(
            GridKey::ArrowDown,
            ActiveCell::Data(CellRef::new(10, 0)),
            window,
            100,
            10
        ),
        Some(4)
    );
    assert_eq!(
        requested_window(
            GridKey::CtrlEnd,
            ActiveCell::Data(CellRef::new(99, 1)),
            window,
            100,
            10
        ),
        Some(90)
    );
    assert_eq!(
        requested_window(
            GridKey::CtrlHome,
            ActiveCell::Header { col: 0 },
            Window::new(40, 10),
            100,
            10
        ),
        Some(0)
    );
}

/// The keyboard axis has the column only when the column is there.
#[test]
fn home_stops_at_the_first_schema_column_without_the_selection_column() {
    let at = ActiveCell::Data(CellRef::new(1, 1));
    assert_eq!(
        move_active(at, GridKey::Home, 2, 5, 3, false),
        ActiveCell::Data(CellRef::new(1, 0))
    );
    assert_eq!(
        move_active(at, GridKey::CtrlHome, 2, 5, 3, false),
        ActiveCell::Header { col: 0 }
    );
    // And left from the first column stays put rather than falling off.
    assert_eq!(
        move_active(
            ActiveCell::Data(CellRef::new(1, 0)),
            GridKey::ArrowLeft,
            2,
            5,
            3,
            false,
        ),
        ActiveCell::Data(CellRef::new(1, 0))
    );
}

/// The keyboard matrix of a banded header (issue #319). Five columns:
/// `0` alone, the band A over `1` and `2`, the band B over `3`, `4` alone.
///
/// ```text
/// | 0 |   A   | B | 4 |
/// |   | 1 | 2 | 3 |   |
/// ```
#[test]
fn the_keys_cross_a_banded_header() {
    const BANDS: &[(usize, usize)] = &[(1, 2), (3, 1)];
    let go = |from: ActiveCell, key: GridKey, selection: bool| {
        move_banded(from, key, 5, 9, 4, selection, BANDS)
    };
    let header = |col: usize| ActiveCell::Header { col };
    let band = |col: usize| ActiveCell::Band { col };
    let data = |row: u64, col: usize| ActiveCell::Data(CellRef::new(row, col));

    // Up and down: a data cell, its column's header, the band — and back
    // to the column the reader came from.
    assert_eq!(go(data(0, 2), GridKey::ArrowUp, false), header(2));
    assert_eq!(go(header(2), GridKey::ArrowUp, false), band(2));
    assert_eq!(go(band(2), GridKey::ArrowUp, false), band(2));
    assert_eq!(go(band(2), GridKey::ArrowDown, false), header(2));
    assert_eq!(go(header(2), GridKey::ArrowDown, false), data(0, 2));
    // A header across both rows has nothing above it.
    assert_eq!(go(header(0), GridKey::ArrowUp, false), header(0));
    assert_eq!(go(header(0), GridKey::ArrowDown, false), data(0, 0));

    // Sideways in the upper row: band to band, and to the tall headers.
    assert_eq!(go(band(2), GridKey::ArrowRight, false), band(3));
    assert_eq!(go(band(1), GridKey::ArrowRight, false), band(3));
    assert_eq!(go(band(3), GridKey::ArrowRight, false), header(4));
    // Reached sideways, a band leads down to its first column.
    assert_eq!(go(band(3), GridKey::ArrowLeft, false), band(1));
    assert_eq!(go(band(1), GridKey::ArrowDown, false), header(1));
    assert_eq!(go(band(2), GridKey::ArrowLeft, false), header(0));
    assert_eq!(go(band(1), GridKey::Home, false), header(0));
    assert_eq!(go(band(1), GridKey::End, false), header(4));
    assert_eq!(go(band(1), GridKey::Home, true), ActiveCell::SelectAll);

    // Sideways in the lower row: the columns' headers, one by one.
    assert_eq!(go(header(0), GridKey::ArrowRight, false), header(1));
    assert_eq!(go(header(1), GridKey::ArrowRight, false), header(2));
    assert_eq!(go(header(2), GridKey::ArrowRight, false), header(3));
    assert_eq!(go(header(3), GridKey::ArrowRight, false), header(4));
    assert_eq!(go(header(4), GridKey::ArrowRight, false), header(4));
    assert_eq!(go(header(3), GridKey::ArrowLeft, false), header(2));
    assert_eq!(go(header(2), GridKey::Home, false), header(0));
    assert_eq!(go(header(2), GridKey::End, false), header(4));

    // The first cell of the grid is the first of the upper row.
    assert_eq!(go(data(3, 2), GridKey::CtrlHome, false), header(0));
    assert_eq!(
        go(data(3, 2), GridKey::CtrlHome, true),
        ActiveCell::SelectAll
    );
    assert_eq!(
        move_banded(data(3, 2), GridKey::CtrlHome, 5, 9, 4, false, &[(0, 2)]),
        band(0)
    );
    // A band at either end of the row.
    assert_eq!(
        move_banded(band(4), GridKey::ArrowRight, 5, 9, 4, false, &[(3, 2)]),
        band(4)
    );
    assert_eq!(
        move_banded(band(1), GridKey::ArrowLeft, 5, 9, 4, false, &[(0, 2)]),
        band(0)
    );
    assert_eq!(
        move_banded(band(1), GridKey::ArrowLeft, 5, 9, 4, true, &[(0, 2)]),
        ActiveCell::SelectAll
    );

    // The rest is the one-row header's: the last cell, and a viewport down
    // from the column the reader came from.
    assert_eq!(go(band(2), GridKey::CtrlEnd, false), data(8, 4));
    assert_eq!(go(band(2), GridKey::PageDown, false), data(3, 2));
    assert_eq!(go(band(2), GridKey::PageUp, false), band(2));

    // Without a band it is `move_active`, key by key.
    for key in [
        GridKey::ArrowUp,
        GridKey::ArrowDown,
        GridKey::ArrowLeft,
        GridKey::ArrowRight,
        GridKey::Home,
        GridKey::End,
        GridKey::CtrlHome,
        GridKey::CtrlEnd,
        GridKey::PageUp,
        GridKey::PageDown,
    ] {
        for from in [header(0), header(2), data(0, 1), ActiveCell::SelectAll] {
            assert_eq!(
                move_banded(from, key, 5, 9, 4, true, &[]),
                move_active(from, key, 5, 9, 4, true),
                "{from:?} {key:?}"
            );
        }
    }
}
