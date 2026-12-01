//! Patching the rows of one kind: added, action, group and tree rows, and the
//! cells of a subtree.

use opengrid_grid::{CellRef, GridState, RowKind};
use opengrid_web_core::patch::{Patch, PatchBuffer};

use super::patch::{patch_row_muted, tabindex_for};
use super::{
    ActiveCell, GridRowNodes, Panels, TREE_CONTEXT_ID, panel_px_before, row_top, set_style,
};
use crate::formats::CellFormat;
use crate::texts::GridTexts;

/// The row-level marks of the rows the reader added (issue #183): the empty
/// row is named, an added row says what became of it. Every other row loses
/// them — a pooled `<tr>` is recycled.
pub(super) fn patch_added_row(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    state: &GridState,
    kind: RowKind,
    texts: &GridTexts,
) {
    let set = |buffer: &mut PatchBuffer, name: &str, value: String| {
        buffer.push(Patch::SetAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
            value,
        });
    };
    let remove = |buffer: &mut PatchBuffer, name: &str| {
        buffer.push(Patch::RemoveAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
        });
    };
    match kind {
        RowKind::Draft => {
            set(buffer, "data-new-row", String::new());
            set(buffer, "aria-label", texts.new_row.clone());
            remove(buffer, "data-added");
        }
        RowKind::Added(place) => {
            set(
                buffer,
                "data-added",
                state.added().rows()[place].state.as_str().to_owned(),
            );
            remove(buffer, "data-new-row");
            remove(buffer, "aria-label");
        }
        RowKind::Source => {
            for name in ["data-new-row", "data-added", "aria-label"] {
                remove(buffer, name);
            }
        }
    }
}

/// The action cells of a row (issue #189): which row they are on, where the
/// roving tabindex is, and whether there is a button at all — a group header
/// or the total has no record to act on.
pub(super) fn patch_actions(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    row: u64,
    first_col: usize,
    active: ActiveCell,
    is_record: bool,
) {
    for (index, (cell, button)) in row_nodes.actions.iter().enumerate() {
        buffer.push(Patch::SetAttribute {
            node: *cell,
            name: "data-row".to_owned(),
            value: row.to_string(),
        });
        let is_active = active == ActiveCell::Data(CellRef::new(row, first_col + index));
        buffer.push(Patch::SetAttribute {
            node: *cell,
            name: "tabindex".to_owned(),
            value: tabindex_for(is_active).to_owned(),
        });
        if is_record {
            buffer.push(Patch::RemoveAttribute {
                node: *button,
                name: "hidden".to_owned(),
            });
        } else {
            buffer.push(Patch::SetAttribute {
                node: *button,
                name: "hidden".to_owned(),
                value: String::new(),
            });
        }
    }
}

/// Writes a row's selection: the announcement and the styling hook.
///
/// `aria-selected` is what assistive technology reads; `data-selected` is what a
/// theme can shade. Both, because shading alone is not information
/// (WCAG 1.4.1) and an ARIA state alone is invisible.
/// Writes a group header — or the grand total — into a pooled row (points 62
/// and 63).
///
/// The label goes into the first data cell, as one sentence ("country: DE
/// (52 rows)", "Total (200 rows)"). Every column with a chosen aggregate gets
/// its value; the rest are emptied. The chevron is not text: it is drawn from
/// `aria-expanded` in the stylesheet, with an empty alternative, so it is seen
/// and not read twice — the state is already said by `aria-expanded` itself.
pub(super) fn patch_group_row(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    item: &crate::grouping::Item,
    grouping: &crate::grouping::Grouping,
    fields: &[opengrid_types::Field],
    texts: &GridTexts,
    format: &dyn CellFormat,
) {
    use crate::grouping::Item;
    let (label, level, expanded, aggregates, kind, place) = match item {
        Item::Group {
            level,
            value,
            count,
            expanded,
            aggregates,
            position,
            siblings,
            ..
        } => {
            let column = grouping
                .by()
                .get(level - 1)
                .map(String::as_str)
                .unwrap_or_default();
            let value = group_value_text(value, column, fields, texts, format);
            (
                texts.group_row(column, &value, *count),
                *level,
                Some(*expanded),
                aggregates,
                "group",
                Some((*position, *siblings)),
            )
        }
        // The grand total is a row of its own, not one of the groups: counting
        // it in would make "group 3 of 7" say "of 8".
        Item::Total { count, aggregates } => {
            (texts.total_row(*count), 1, None, aggregates, "total", None)
        }
        Item::Row { .. } => return,
    };

    for (name, value) in [
        ("data-kind", kind.to_owned()),
        ("data-level", level.to_string()),
        ("aria-level", level.to_string()),
    ] {
        buffer.push(Patch::SetAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
            value,
        });
    }
    match place {
        Some((position, siblings)) => {
            for (name, value) in [("aria-posinset", position), ("aria-setsize", siblings)] {
                buffer.push(Patch::SetAttribute {
                    node: row_nodes.row,
                    name: name.to_owned(),
                    value: value.to_string(),
                });
            }
        }
        None => {
            for name in ["aria-posinset", "aria-setsize"] {
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: name.to_owned(),
                });
            }
        }
    }
    match expanded {
        Some(expanded) => buffer.push(Patch::SetAttribute {
            node: row_nodes.row,
            name: "aria-expanded".to_owned(),
            value: expanded.to_string(),
        }),
        // The total opens nothing, and `aria-expanded` on it would promise that
        // it does.
        None => buffer.push(Patch::RemoveAttribute {
            node: row_nodes.row,
            name: "aria-expanded".to_owned(),
        }),
    }
    // A group is not a record: it cannot be selected, and saying
    // `aria-selected="false"` about it would invite trying. Nor is it muted.
    for name in ["aria-selected", "data-selected"] {
        buffer.push(Patch::RemoveAttribute {
            node: row_nodes.row,
            name: name.to_owned(),
        });
    }
    patch_row_muted(buffer, row_nodes.row, false);

    // One slice of values per chosen summary: a range answers two.
    let values = crate::grouping::split(grouping.aggregates(), aggregates);
    for (col, cell) in row_nodes.cells.iter().enumerate() {
        let chosen = fields.get(col).and_then(|field| {
            grouping
                .aggregates()
                .iter()
                .position(|(column, _)| column == field.name.as_str())
                .map(|index| (index, grouping.aggregates()[index].1))
        });
        // The first cell is the label, even when its column has an aggregate:
        // a row nobody can name is worse than one number fewer.
        let (text, aggregate) = if col == 0 {
            // The total's label is all ours ("Total (6 rows)"); a group's names
            // a column and a value, the page's words, so it claims no language.
            if kind == "total" && !texts.lang.trim().is_empty() {
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "lang".to_owned(),
                    value: texts.lang.clone(),
                });
            } else {
                buffer.push(Patch::RemoveAttribute {
                    node: *cell,
                    name: "lang".to_owned(),
                });
            }
            (label.clone(), None)
        } else if let Some((index, function)) = chosen {
            let value = values.get(index).copied().unwrap_or(&[]);
            (aggregate_text(function, col, value, format), Some(function))
        } else {
            (String::new(), None)
        };
        match aggregate {
            // An aggregate over nothing is NULL (S11): the cell stays empty and
            // draws no glyph — a "Σ" with no number beside it reads as a zero —
            // but it still *says* what it is, with the word every other missing
            // value gets. "Average: " would be half a sentence.
            Some(function) if text.is_empty() => {
                buffer.push(Patch::RemoveAttribute {
                    node: *cell,
                    name: "data-aggregate".to_owned(),
                });
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "aria-label".to_owned(),
                    value: texts.aggregate_cell(function, &texts.no_value),
                });
            }
            Some(function) => {
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "data-aggregate".to_owned(),
                    value: function.as_str().to_owned(),
                });
                buffer.push(Patch::SetAttribute {
                    node: *cell,
                    name: "aria-label".to_owned(),
                    value: texts.aggregate_cell(function, &text),
                });
            }
            None => {
                for name in ["data-aggregate", "aria-label"] {
                    buffer.push(Patch::RemoveAttribute {
                        node: *cell,
                        name: name.to_owned(),
                    });
                }
            }
        }
        buffer.push(Patch::SetText { node: *cell, text });
    }
}

/// An aggregate as text.
///
/// `count` is a number of rows, whatever the column holds — a count of a
/// currency column printed as currency would be "€52.00" rows. Everything else
/// goes through the column's format, so a sum reads like the values it sums.
/// NULL (S11: a sum over nothing) is empty, not zero: zero would be a claim.
///
/// A range (F7) is its two ends, "from – to", each in the column's format; a
/// group whose rows all hold the same value shows it once, since "2.3.2026 –
/// 2.3.2026" says less than "2.3.2026".
/// What a tree node's cell shows and says when its column has a summary
/// and the node has children (T7, issue #165): its own value, then the
/// summary over its subtree — `120 · Σ 1,450`, said "120 · Σ 1,450, Sum of
/// the subtree". A leaf, or a column without a summary, gets `None`.
pub(super) fn subtree_cell(
    tree: &crate::tree::Tree,
    row: u64,
    col: usize,
    fields: &[opengrid_types::Field],
    own: &str,
    texts: &GridTexts,
    format: &dyn CellFormat,
) -> Option<(String, String)> {
    use crate::presentation::Summary;
    use opengrid_query::AggregateFn;
    let entry = tree.entry_at(row)?;
    if entry.children == 0 {
        return None;
    }
    let name = fields.get(col)?.name.as_str();
    let index = tree
        .aggregates()
        .iter()
        .position(|(column, _)| column == name)?;
    let function = tree.aggregates()[index].1;
    let values = crate::grouping::split(tree.aggregates(), tree.aggregate_values(row)?);
    let total = aggregate_text(
        function,
        col,
        values.get(index).copied().unwrap_or(&[]),
        format,
    );
    // The glyph the group rows draw with CSS, written here: it sits between
    // two values, not before the cell. A range needs none — its dash says it.
    let glyph = match function {
        Summary::Fn(AggregateFn::Sum) => "\u{03A3} ",
        Summary::Fn(AggregateFn::Avg) => "\u{2300} ",
        Summary::Fn(AggregateFn::Count) => "# ",
        Summary::Fn(AggregateFn::Min) => "min ",
        Summary::Fn(AggregateFn::Max) => "max ",
        Summary::Range => "",
    };
    let join = |own: &str, total: &str| {
        if own.is_empty() {
            format!("{glyph}{total}")
        } else {
            format!("{own} \u{00B7} {glyph}{total}")
        }
    };
    // A node without a value of its own — a team lead who sells nothing —
    // says only its subtree's summary; "(no value)" first would be noise.
    // `shown` is what the name starts with (WCAG 2.5.3, Label in Name): the
    // cell's text.
    let said = |shown: &str, total: &str| {
        if own.is_empty() {
            texts.subtree_only(shown, function, total)
        } else {
            texts.subtree_cell(shown, own, function, total)
        }
    };
    // An aggregate over nothing is NULL (S11): the cell shows the node's own
    // value only, and says that the summary has none — in the name, which
    // starts with the cell's text and then has the word for none.
    if total.is_empty() {
        let none = &texts.no_value;
        return Some((own.to_owned(), said(&join(own, none), none)));
    }
    let shown = join(own, &total);
    let name = said(&shown, &total);
    Some((shown, name))
}

pub(super) fn aggregate_text(
    summary: crate::presentation::Summary,
    col: usize,
    values: &[opengrid_types::Value],
    format: &dyn CellFormat,
) -> String {
    use crate::presentation::Summary;
    use opengrid_types::Value;
    match (summary, values) {
        (Summary::Range, [Value::Null, Value::Null]) => String::new(),
        (Summary::Range, [low, high]) if low == high => format.text(col, low),
        (Summary::Range, [low, high]) => {
            format!(
                "{} \u{2013} {}",
                format.text(col, low),
                format.text(col, high)
            )
        }
        (_, [Value::Null] | []) => String::new(),
        (Summary::Fn(opengrid_query::AggregateFn::Count), [value]) => {
            crate::formats::plain_text(value)
        }
        (_, [value, ..]) => format.text(col, value),
    }
}

/// The key of a group as a reader sees it.
///
/// NULL and the empty string are different groups (S10, S14) and get different
/// words — an empty label is silence to a screen reader, the reason
/// `noValue`/`emptyValue` exist since the pivot of point 32. Anything else goes
/// through the column's format, so a date key reads like the dates below it.
pub fn group_value_text(
    value: &opengrid_types::Value,
    column: &str,
    fields: &[opengrid_types::Field],
    texts: &GridTexts,
    format: &dyn CellFormat,
) -> String {
    match value {
        opengrid_types::Value::Null => texts.no_value.clone(),
        opengrid_types::Value::Utf8(text) if text.is_empty() => texts.empty_value.clone(),
        value => match fields
            .iter()
            .position(|field| field.name.as_str() == column)
        {
            Some(col) => format.text(col, value),
            None => crate::formats::plain_text(value),
        },
    }
}

/// The inline style placing a visible pool row at its logical position.
///
/// The static `position: absolute` box comes from the shadow stylesheet; only
/// the logical offset is per-row.
pub(super) fn row_style(row: u64, place: RowPlace<'_>) -> String {
    format!(
        "transform: translateY({}px);",
        row_top(row, place.row_height, place.shift, place.capped)
            + panel_px_before(place.panels, row) as i64
    )
}

/// What puts a row at its place: the pixel height of a row and, for a result
/// taller than [`MAX_SIZER_PX`], the shift and the clamping of [`row_top`].
#[derive(Clone, Copy)]
pub(super) struct RowPlace<'a> {
    pub(super) row_height: u64,
    pub(super) shift: u64,
    pub(super) capped: bool,
    /// The open panels above, in the page's rows (issue #318).
    pub(super) panels: &'a Panels,
}

/// The attributes a tree's node carries (issue #135, plan point 123):
/// `aria-level` (its depth), `aria-posinset`/`aria-setsize` (its place among
/// its siblings), `aria-expanded` when it has children — absent on a leaf, so
/// a screen reader does not offer to open it — and `aria-busy` while its
/// children load. The depth also indents the first column, through a custom
/// property beside the row's position. A node that only leads to a match is
/// context (T5): marked for the eye and named for the ear.
pub(super) fn patch_tree_row(
    buffer: &mut PatchBuffer,
    row_nodes: &GridRowNodes,
    entry: &crate::tree::Entry,
    local: u64,
    place: RowPlace<'_>,
) {
    let row = row_nodes.row;
    let set = |buffer: &mut PatchBuffer, name: &str, value: String| {
        buffer.push(Patch::SetAttribute {
            node: row,
            name: name.to_owned(),
            value,
        });
    };
    let unset = |buffer: &mut PatchBuffer, name: &str| {
        buffer.push(Patch::RemoveAttribute {
            node: row,
            name: name.to_owned(),
        });
    };
    set(buffer, "aria-level", entry.depth.to_string());
    set(buffer, "aria-posinset", entry.position.to_string());
    set(buffer, "aria-setsize", entry.siblings.to_string());
    set(buffer, "data-tree", String::new());
    set_style(
        buffer,
        row,
        &format!("{} --og-depth: {};", row_style(local, place), entry.depth),
    );
    if entry.children > 0 {
        set(buffer, "aria-expanded", entry.expanded.to_string());
    } else {
        unset(buffer, "aria-expanded");
    }
    if entry.loading {
        set(buffer, "aria-busy", "true".to_owned());
    } else {
        unset(buffer, "aria-busy");
    }
    if entry.matched {
        unset(buffer, "data-context");
        if let Some(first) = row_nodes.cells.first() {
            buffer.push(Patch::RemoveAttribute {
                node: *first,
                name: "aria-describedby".to_owned(),
            });
        }
    } else {
        set(buffer, "data-context", String::new());
        // The words are a hidden node the element keeps (`TREE_CONTEXT_ID`).
        if let Some(first) = row_nodes.cells.first() {
            buffer.push(Patch::SetAttribute {
                node: *first,
                name: "aria-describedby".to_owned(),
                value: TREE_CONTEXT_ID.to_owned(),
            });
        }
    }
}
