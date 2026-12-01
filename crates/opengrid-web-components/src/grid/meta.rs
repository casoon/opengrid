//! What the grid reads from its attributes and its results: density, filter
//! operators and input types, the schema, and the status line. No DOM here, so
//! all of it runs (and is tested) on the host.

use opengrid_datasource::QueryResult;
use opengrid_grid::GridStatus;
use opengrid_types::{DataType, Field, FieldName, Schema};

use super::{DEFAULT_POOL_SIZE, DEFAULT_ROW_HEIGHT, DENSITIES};
use crate::shared::FILTER_OPERATORS;
use crate::texts::GridTexts;

/// The density a value names, or `normal` for anything else — including absent.
pub fn density_of(raw: Option<&str>) -> &'static (&'static str, u64, u64, &'static str) {
    let wanted = raw.unwrap_or("").trim();
    DENSITIES
        .iter()
        .find(|(name, ..)| *name == wanted)
        .unwrap_or(&DENSITIES[1])
}

/// The operators that make sense for a column (plan point 51).
///
/// Until point 23 the grid had no types and offered all eight comparisons for
/// every column — against a number or a date that is a type error, which is why
/// filtering only ever worked on text. Now the column decides:
///
/// * `contains`/`starts_with` are substring tests and belong to `Utf8` alone.
///   Each has a form that ignores case (`icontains`/`istarts_with`, rule S5a).
///   The first operator of the list is the one a new filter starts with, so
///   the order is the default (issue #625): the forms that ignore case lead,
///   unless the column is `case_sensitive`, and then the exact ones do.
/// * the ordered comparisons apply to every type but `Bool`, which has two
///   values and no order worth offering.
/// * `eq`/`ne` apply everywhere.
/// * `is_null`/`is_not_null` only where the column may actually be null — on a
///   required column they would be a question with a constant answer.
pub fn operators_for(
    data_type: DataType,
    nullable: bool,
    case_sensitive: bool,
) -> Vec<&'static str> {
    let mut operators = Vec::with_capacity(FILTER_OPERATORS.len());
    // A list answers whether it holds a value, holds all of them, or holds none
    // (issue #185); it is not compared as a whole.
    if data_type.is_list() {
        operators.extend(["has", "has_all", "is_empty"]);
        if nullable {
            operators.extend(["is_null", "is_not_null"]);
        }
        return operators;
    }
    if data_type == DataType::Utf8 {
        if case_sensitive {
            operators.extend(["contains", "starts_with", "icontains", "istarts_with"]);
        } else {
            operators.extend(["icontains", "istarts_with", "contains", "starts_with"]);
        }
    }
    operators.push("eq");
    operators.push("ne");
    if data_type != DataType::Bool {
        operators.extend(["gt", "gte", "lt", "lte"]);
    }
    if nullable {
        operators.extend(["is_null", "is_not_null"]);
    }
    operators
}

/// [`operators_for`], for a column that may be a lookup (issue #326): its
/// value is a choice among labels, so it is one of them or it is not — a
/// label has no order the key shares, and no part to look for in the key.
pub fn operators_of(
    data_type: DataType,
    nullable: bool,
    lookup: bool,
    case_sensitive: bool,
) -> Vec<&'static str> {
    if !lookup {
        return operators_for(data_type, nullable, case_sensitive);
    }
    let mut operators = vec!["eq", "ne"];
    if nullable {
        operators.extend(["is_null", "is_not_null"]);
    }
    operators
}

/// Whether an operator needs a value at all.
///
/// `is_null`/`is_not_null` are the two that do not; their value input is
/// disabled rather than ignored, so the control says what it does.
pub fn takes_value(op: &str) -> bool {
    !matches!(op, "is_null" | "is_not_null" | "is_empty")
}

/// What the operator button shows for `op` (issue #96): a sign, since the
/// button is small. It is not read — the button's name says the comparison in
/// words.
pub fn operator_glyph(op: &str) -> &'static str {
    match op {
        // The form that ignores case is the default (issue #625) and carries the
        // plain sign; the exact one adds `≡`, identical, and says so.
        "icontains" => "\u{2217}",
        "istarts_with" => "a\u{2026}",
        "contains" => "\u{2217}\u{2261}",
        "starts_with" => "a\u{2026}\u{2261}",
        "eq" => "=",
        "ne" => "\u{2260}",
        "gt" => ">",
        "gte" => "\u{2265}",
        "lt" => "<",
        "lte" => "\u{2264}",
        "is_null" => "\u{2205}",
        "is_not_null" => "!\u{2205}",
        "has" => "\u{220B}",
        "has_all" => "\u{2287}",
        "is_empty" => "[ ]",
        _ => "=",
    }
}

/// The narrowest a column is drawn, whatever width the page or the reader
/// gave it (issue #61): the header's padding (2 × 12 px), two characters of
/// its name, the sort direction and order (about 13 px each) and, with the
/// column menu, its 24 px button and gap. Narrower, the name was cut to
/// nothing.
pub fn header_min_width(column_menu: bool) -> u32 {
    if column_menu { 96 } else { 64 }
}

/// The `type` of the value input for a column (plan point 51).
///
/// A date picker for a date, a number spinner for a number, a checkbox for a
/// boolean — the browser then does the parsing, the keyboard support and the
/// locale-correct presentation for free, and an impossible value is harder to
/// type in the first place.
pub fn input_type(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Bool => "checkbox",
        DataType::Int64 | DataType::Float64 | DataType::Decimal { .. } => "number",
        DataType::Date => "date",
        // A timestamp needs a time zone-free local field; the wire form is UTC
        // ISO-8601, which `datetime-local` does not produce — text for now.
        DataType::Timestamp | DataType::Utf8 => "text",
        // A list is typed one element at a time (issue #185).
        DataType::ListUtf8 | DataType::ListInt64 => "text",
    }
}

/// The character a key press types, if it is one that opens the editor on a
/// data cell — the quick entry of a marks sheet: focus a cell, type `3`.
///
/// One printable character (`KeyboardEvent.key` names every other key with a
/// word: `Enter`, `F2`, `ArrowDown`), with neither `Ctrl` nor `Cmd`, which
/// make it a shortcut. `Space` is not one: on a data cell it selects the row
/// (point 35). `Alt` is allowed — on a Mac it is how `@` or `€` are typed.
pub fn typed_character(key: &str, ctrl: bool, meta: bool) -> Option<&str> {
    let mut chars = key.chars();
    let printable = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_control());
    (printable && key != " " && !ctrl && !meta).then_some(key)
}

/// The step attribute that lets a number input accept the column's precision.
///
/// Without it a browser rounds a decimal input to whole numbers, and the value
/// the user typed is not the value that gets filtered.
pub fn input_step(data_type: DataType) -> Option<String> {
    match data_type {
        DataType::Int64 => Some("1".to_owned()),
        DataType::Float64 => Some("any".to_owned()),
        DataType::Decimal { scale, .. } if scale > 0 => {
            Some(format!("0.{}1", "0".repeat(scale as usize - 1)))
        }
        DataType::Decimal { .. } => Some("1".to_owned()),
        _ => None,
    }
}

/// Splits the `columns` attribute into field names (same rule as table mode).
pub fn parse_columns(raw: Option<&str>) -> Vec<String> {
    crate::table::parse_columns(raw)
}

/// The pool size from the `window-size` attribute, or [`DEFAULT_POOL_SIZE`].
///
/// A missing, non-numeric or zero value falls back to the default, so a typo
/// never turns into a zero-row pool.
pub fn parse_window_size(raw: Option<&str>) -> u64 {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|size| *size > 0)
        .unwrap_or(DEFAULT_POOL_SIZE)
}

/// The row height from a computed CSS value, or [`DEFAULT_ROW_HEIGHT`].
///
/// Accepts a `<number>px` value (e.g. `48px`); anything else — absent, a
/// different unit, or zero — falls back to the default, so the window math
/// always has a positive, well-defined height. A fractional length (`40.5px`)
/// is rounded **up** to the next whole pixel: the window math is in whole
/// pixels, and rounding up leaves rows the page drew 40.5px high a gap of half
/// a pixel instead of an overlap.
pub fn parse_row_height(raw: &str) -> u64 {
    raw.trim()
        .strip_suffix("px")
        .and_then(|number| number.trim().parse::<f64>().ok())
        .filter(|height| height.is_finite() && *height > 0.0)
        .map(|height| height.ceil() as u64)
        .unwrap_or(DEFAULT_ROW_HEIGHT)
}

/// The display schema for the initial render, before the first result arrives.
///
/// All fields are [`DataType::Utf8`] — the display schema decision documented on
/// the module. Names that are not valid identifiers are skipped; the result
/// schema replaces this one on the first [`GridState::apply_result`].
#[cfg(test)]
pub fn initial_schema(columns: &[String]) -> Schema {
    known_schema(columns, &std::collections::BTreeMap::new())
}

/// The schema of `columns` as far as it is known (plan point 88): a column a
/// result has already typed keeps that type across a rebuild, the rest are
/// display text until a result says otherwise.
///
/// Without this a rebuild — applying a view, showing a column — fell back to
/// all text, and a view's `qty ≥ 2` went out as the string `"2"`.
pub fn known_schema(
    columns: &[String],
    known: &std::collections::BTreeMap<String, Field>,
) -> Schema {
    let fields = columns
        .iter()
        .filter_map(|name| match known.get(name) {
            Some(field) => Some(field.clone()),
            None => FieldName::new(name.as_str())
                .ok()
                .map(|name| Field::new(name, DataType::Utf8)),
        })
        .collect();
    Schema::new(fields)
}

/// The text of the status line for a status (plan point 41).
///
/// One sentence per state, from the component's [`GridTexts`] (point 48), so the
/// page decides the wording and the language. It is both what the user reads and
/// what the `aria-live` region announces, so it names a cause instead of a code:
/// the [`GridStatus::Error`] message is already the user-facing sentence
/// ([`GridTexts::error`] builds it).
pub fn status_text(texts: &GridTexts, status: &GridStatus, total_count: u64) -> String {
    match status {
        GridStatus::Loading => texts.loading.clone(),
        GridStatus::Ready => texts.matches(total_count),
        GridStatus::Empty => texts.empty.clone(),
        GridStatus::Error(message) => message.clone(),
    }
}

/// The status line, including the notice that a selection was dropped.
///
/// The notice rides along with the result that replaced the rows instead of
/// getting a live region of its own — point 41 left the grid exactly **one**,
/// and two would talk over each other.
pub fn status_line(texts: &GridTexts, state: &opengrid_grid::GridState) -> String {
    status_line_counting(texts, state, state.total_count())
}

/// [`status_line`] with the number of matches given rather than read — under
/// grouping (point 62) the state counts display positions, and those include
/// the group headers.
pub fn status_line_counting(
    texts: &GridTexts,
    state: &opengrid_grid::GridState,
    matches: u64,
) -> String {
    let mut text = status_text(texts, state.status(), matches);
    if state.announce_selection_cleared() {
        text = format!("{text} · {}", texts.selection_cleared);
    }
    // A column operation rides along with the result line, in the one live
    // region the grid has (points 36 and 41).
    if let Some(notice) = state.notice() {
        text = format!("{text} · {notice}");
    }
    text
}

/// The `data-state` token of the status line, for styling (`::part(status)`).
pub fn status_state(status: &GridStatus) -> &'static str {
    match status {
        GridStatus::Loading => "loading",
        GridStatus::Ready => "ready",
        GridStatus::Empty => "empty",
        GridStatus::Error(_) => "error",
    }
}

/// Parses a result in the wire form of point 23 into a [`QueryResult`].
///
/// The reading itself lives in [`opengrid_datasource::wire`], because server and
/// client must read the same bytes the same way. What this adds is the grid's
/// error type: a malformed result is a message the status line can show, not a
/// panic.
///
/// Since point 23 the values arrive **typed** — a decimal is a decimal, not its
/// display text — which is what makes typed filters (point 51) possible.
pub fn parse_result(result_json: &str) -> Result<QueryResult, String> {
    opengrid_datasource::wire::result_from_json(result_json)
        .map_err(|error| error.message().to_owned())
}

/// Reads a result in the binary form (E35) — the answer of the engine's
/// `execute_columns` or of a server asked with `Accept` — into the same
/// [`QueryResult`] as [`parse_result`]. No text per cell on the way.
pub fn parse_result_bytes(bytes: &[u8]) -> Result<QueryResult, String> {
    crate::shared::result_from_bytes(bytes)
}
