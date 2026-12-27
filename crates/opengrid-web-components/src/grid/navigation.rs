//! Moving around the grid: the paging model, the active cell, the keys that move
//! it, and the window a move asks for. No DOM here, so all of it runs (and is
//! tested) on the host.

use opengrid_grid::{CellRef, Window};

use super::window_offset_for_row;

/// Reads `page-size`; absent, empty or unusable means "do not page".
pub fn parse_page_size(raw: Option<&str>) -> Option<u64> {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|size| *size > 0)
}

/// What the rendered area covers.
///
/// While virtualizing it is the whole result (`base = 0`), so the sizer spans
/// every row and the window slides inside it. While paging it is **one page**:
/// the sizer is the page, `aria-rowcount` counts the page, and a row's position
/// is relative to it — a screen reader reads what is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paging {
    /// The first logical row of the rendered area.
    pub base: u64,
    /// How many rows the rendered area holds.
    pub rows: u64,
    /// The page size while paging; `None` while virtualizing.
    pub size: Option<u64>,
    /// Pixels the rows sit higher than `row * row_height` in the sizer: 0
    /// unless the result is taller than [`MAX_SIZER_PX`] (see [`ScrollScale`]).
    pub shift: u64,
}

impl Paging {
    /// The whole result, as the virtualizing grid renders it.
    pub const fn whole(total_count: u64) -> Self {
        Self {
            base: 0,
            rows: total_count,
            size: None,
            shift: 0,
        }
    }

    /// The same area with its rows lifted by `shift` pixels.
    pub const fn shifted(self, shift: u64) -> Self {
        Self { shift, ..self }
    }

    /// One page of `size` rows out of `total_count`, `page` counted from 0.
    pub fn page(page: u64, size: u64, total_count: u64) -> Self {
        let base = page.saturating_mul(size).min(total_count);
        Self {
            base,
            rows: (total_count - base).min(size),
            size: Some(size),
            shift: 0,
        }
    }

    /// The 0-based page currently rendered.
    pub fn index(&self) -> u64 {
        match self.size {
            Some(size) if size > 0 => self.base / size,
            _ => 0,
        }
    }

    /// How many pages `total_count` rows make at this size.
    pub fn count(total_count: u64, size: u64) -> u64 {
        if size == 0 {
            return 1;
        }
        total_count.div_ceil(size).max(1)
    }
}

/// Which cell owns the roving tabindex.
///
/// A header cell is addressed by its column alone; the logical data model has no
/// header row, so it cannot be a [`CellRef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveCell {
    /// The `<th>` above the selection column.
    ///
    /// Its own variant rather than `Header { col: 0 }` with everything shifted:
    /// `col` means **schema column** everywhere else in this crate — formats,
    /// presentation, filters and every `data-col` in the DOM key on it. Making
    /// it mean "position in the row" instead would have renumbered all of them
    /// to save two variants.
    SelectAll,
    /// The `<td>` of a row's selection column.
    Select {
        /// Logical row in the whole result.
        row: u64,
    },
    /// A `<th>` of the header row.
    Header {
        /// Column index into the schema.
        col: usize,
    },
    /// The `<th>` of a column band (issue #319), in the row above the
    /// columns' own headers.
    Band {
        /// A column of the band: the one the reader came up from, so `↓` goes
        /// back to it. Every column of a band names the same cell.
        col: usize,
    },
    /// A `<td>` of a data row.
    Data(CellRef),
}

impl ActiveCell {
    /// The logical data cell, or `None` for a header or selection cell.
    pub const fn data(self) -> Option<CellRef> {
        match self {
            Self::SelectAll | Self::Select { .. } | Self::Header { .. } | Self::Band { .. } => None,
            Self::Data(cell) => Some(cell),
        }
    }

    /// The logical row this cell belongs to, header rows excluded.
    pub const fn row(self) -> Option<u64> {
        match self {
            Self::SelectAll | Self::Header { .. } | Self::Band { .. } => None,
            Self::Select { row } => Some(row),
            Self::Data(cell) => Some(cell.row),
        }
    }

    /// The same cell in the row `to` makes of its row; a header stays.
    pub fn in_row(self, to: impl FnOnce(u64) -> u64) -> Self {
        match self {
            Self::Select { row } => Self::Select { row: to(row) },
            Self::Data(cell) => Self::Data(CellRef::new(to(cell.row), cell.col)),
            header => header,
        }
    }
}

/// A key the grid handles (decoded from a `keydown` in the element).
///
/// The matrix is the WAI-ARIA grid's (`docs/guides/accessibility.md`).
/// `Tab`/`Shift+Tab` are deliberately absent: the roving tabindex lets
/// the browser move out of the grid on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridKey {
    /// One row up.
    ArrowUp,
    /// One row down.
    ArrowDown,
    /// One column left.
    ArrowLeft,
    /// One column right.
    ArrowRight,
    /// First column of the current row.
    Home,
    /// Last column of the current row.
    End,
    /// First cell of the grid.
    CtrlHome,
    /// Last cell of the grid.
    CtrlEnd,
    /// One viewport up.
    PageUp,
    /// One viewport down.
    PageDown,
}

/// The active cell after pressing `key`, before any reload.
///
/// Movement is clamped: arrows stay inside the columns and the whole result, `Home`/
/// `End` stay on the row, the page keys move by `viewport_rows` and
/// `Ctrl+Home`/`Ctrl+End` jump to the first/last cell of the whole result. The
/// caller derives from the answer whether the window has to be reloaded and, if
/// so, to which offset.
pub fn move_active(
    active: ActiveCell,
    key: GridKey,
    ncols: usize,
    total_count: u64,
    viewport_rows: u64,
    selection: bool,
) -> ActiveCell {
    if ncols == 0 {
        return active;
    }
    let last_row = total_count.saturating_sub(1);

    // One axis for the whole row, so the selection column is a place rather
    // than a special case in every arm: `-1` is the selection cell, `0..ncols`
    // are the schema columns. Without the column the axis simply
    // starts at 0, and nothing else in here changes.
    const SELECT: isize = -1;
    let first_col = if selection { SELECT } else { 0 };
    let last_col = ncols as isize - 1;
    let clamp = |col: isize| col.clamp(first_col, last_col);

    let column_of = |cell: ActiveCell| -> isize {
        match cell {
            ActiveCell::SelectAll | ActiveCell::Select { .. } => SELECT,
            // A band counts as the header of its column here; its own moves are
            // [`move_banded`]'s.
            ActiveCell::Header { col } | ActiveCell::Band { col } => col as isize,
            ActiveCell::Data(reference) => reference.col as isize,
        }
    };
    let header = |col: isize| match clamp(col) {
        SELECT => ActiveCell::SelectAll,
        col => ActiveCell::Header { col: col as usize },
    };
    let data = |row: u64, col: isize| match clamp(col) {
        SELECT => ActiveCell::Select {
            row: row.min(last_row),
        },
        col => ActiveCell::Data(CellRef::new(row.min(last_row), col as usize)),
    };
    let is_header = matches!(
        active,
        ActiveCell::SelectAll | ActiveCell::Header { .. } | ActiveCell::Band { .. }
    );
    let row = active.row().unwrap_or(0);
    let col = column_of(active);

    match key {
        GridKey::ArrowUp => {
            if is_header {
                active
            } else if row == 0 {
                header(col)
            } else {
                data(row - 1, col)
            }
        }
        GridKey::ArrowDown => {
            if is_header {
                if total_count == 0 {
                    active
                } else {
                    data(0, col)
                }
            } else {
                data(row + 1, col)
            }
        }
        GridKey::ArrowLeft => {
            if is_header {
                header(col - 1)
            } else {
                data(row, col - 1)
            }
        }
        GridKey::ArrowRight => {
            if is_header {
                header(col + 1)
            } else {
                data(row, col + 1)
            }
        }
        // `Home` is the start of the row, and with a selection column that is
        // the selection cell — the same place the eye starts.
        GridKey::Home => {
            if is_header {
                header(first_col)
            } else {
                data(row, first_col)
            }
        }
        GridKey::End => {
            if is_header {
                header(last_col)
            } else {
                data(row, last_col)
            }
        }
        GridKey::CtrlHome => header(first_col),
        GridKey::CtrlEnd => {
            if total_count == 0 {
                header(last_col)
            } else {
                data(last_row, last_col)
            }
        }
        GridKey::PageUp => {
            if is_header {
                active
            } else {
                data(row.saturating_sub(viewport_rows), col)
            }
        }
        GridKey::PageDown => {
            if is_header {
                if total_count == 0 {
                    active
                } else {
                    data(viewport_rows.saturating_sub(1), col)
                }
            } else {
                data(row.saturating_add(viewport_rows), col)
            }
        }
    }
}

/// [`move_active`] in a grid with column bands (issue #319), whose header has
/// two rows: the bands above, the columns below. `bands` are the bands as
/// `(first column, how many)`.
///
/// A band's cell spans its columns, and the header of a column without a band
/// spans both rows. The moves that differ from the one-row header:
///
/// * `↑` on the header of a column in a band goes to the band; `↓` on a band
///   goes back to the column the reader came from — to the band's first
///   column when it was reached sideways. `↑` on a band stays.
/// * `←`/`→` on a band go to what stands beside it in the upper row — the next
///   band, or the header of a column without one — and `Home`/`End` to that
///   row's ends.
/// * `Ctrl`+`Home` is the first cell of the upper row.
///
/// Everything else is [`move_active`]: `←`/`→`/`Home`/`End` on a column's
/// header walk the columns' headers, a band's or not, and `↑` from the first
/// data row reaches the column's own header.
pub fn move_banded(
    active: ActiveCell,
    key: GridKey,
    ncols: usize,
    total_count: u64,
    viewport_rows: u64,
    selection: bool,
    bands: &[(usize, usize)],
) -> ActiveCell {
    let band_of = |col: usize| {
        bands
            .iter()
            .copied()
            .find(|(first, count)| (*first..first + count).contains(&col))
    };
    // The cell of the upper row above a column. A band reached sideways
    // leads down to its first column.
    let upper = |col: usize| match band_of(col) {
        Some((first, _)) => ActiveCell::Band { col: first },
        None => ActiveCell::Header { col },
    };
    let first = if selection {
        ActiveCell::SelectAll
    } else {
        upper(0)
    };
    let plain =
        |from: ActiveCell| move_active(from, key, ncols, total_count, viewport_rows, selection);
    if ncols == 0 {
        return active;
    }
    match (active, key) {
        (_, GridKey::CtrlHome) => first,
        (ActiveCell::Header { col }, GridKey::ArrowUp) if band_of(col).is_some() => {
            ActiveCell::Band { col }
        }
        (ActiveCell::Band { col }, _) => {
            let Some((start, count)) = band_of(col) else {
                return plain(ActiveCell::Header { col });
            };
            match key {
                GridKey::ArrowUp | GridKey::PageUp => active,
                GridKey::ArrowDown => ActiveCell::Header { col },
                GridKey::ArrowLeft if start == 0 => first,
                GridKey::ArrowLeft => upper(start - 1),
                GridKey::ArrowRight if start + count >= ncols => active,
                GridKey::ArrowRight => upper(start + count),
                GridKey::Home => first,
                GridKey::End => upper(ncols - 1),
                // The last cell of the grid, and a viewport down from the
                // column the reader came from.
                _ => plain(ActiveCell::Header { col }),
            }
        }
        _ => plain(active),
    }
}

/// The window offset a key asks for, given the cell it moved to.
///
/// A move that lands inside the current window needs no reload (`None`).
/// `Ctrl+Home`/`Ctrl+End` name the first/last window directly; any other move to
/// a cell of a row outside the window asks for the window that contains it.
pub fn requested_window(
    key: GridKey,
    next: ActiveCell,
    window: Window,
    total_count: u64,
    pool: u64,
) -> Option<u64> {
    let wanted = match key {
        GridKey::CtrlHome => 0,
        GridKey::CtrlEnd if total_count > 0 => {
            window_offset_for_row(total_count - 1, total_count, pool)
        }
        // A selection cell is in a row like any other.
        _ => match next.row() {
            Some(row) if !window.contains(row) => window_offset_for_row(row, total_count, pool),
            _ => window.offset,
        },
    };
    (wanted != window.offset).then_some(wanted)
}
