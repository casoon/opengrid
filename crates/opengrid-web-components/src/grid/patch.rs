//! Patching the skeleton for a frame: the sizer, header and pool rows, the pager,
//! the selection and muted attributes, and the small attribute helpers they share.

use opengrid_grid::{CellRef, GridState, RowKind};
use opengrid_types::DataType;
use opengrid_web_core::patch::{NodeAllocator, NodeId, Patch, PatchBuffer};

use super::patch_rows::{
    RowPlace, patch_actions, patch_added_row, patch_group_row, patch_tree_row, row_style,
    subtree_cell,
};
use super::{
    ActiveCell, GridNodes, PagerNodes, Paging, Panels, ROW_HIDDEN_STYLE, ROW_MUTED_ID,
    SORT_KEY_ID_PREFIX, input_step, input_type, is_capped, operators_of, panels_before,
    sizer_height, status_line, status_line_counting, status_state,
};
use crate::formats::CellFormat;
use crate::shared::{ASCENDING_GLYPH, DESCENDING_GLYPH, element};
use crate::texts::GridTexts;

/// Updates the skeleton in one frame: sizes the sizer, refreshes the header and
/// the result count and recycles the pool rows for the current window.
///
/// `slots` is the slot → logical row assignment (computed by [`assign_pool`]).
/// `pinned_slot` is the slot holding the focused cell: it is left completely
/// untouched, so the focused DOM node keeps its `data-row` and the browser keeps
/// the focus. Every other slot gets its new `aria-rowindex`, `data-row`, text
/// and `translateY` — no node is created or removed.
///
/// `sorts` is the whole sort list in order (point 18): a column's `aria-sort`
/// reflects its key and, when more than one key is active, its 1-based position
/// is shown in the header's `aria-hidden` index span.
#[allow(clippy::too_many_arguments)]
pub fn patch_grid(
    buffer: &mut PatchBuffer,
    nodes: &GridNodes,
    state: &GridState,
    slots: &[Option<u64>],
    active: ActiveCell,
    sorts: &[(String, &str)],
    pinned_slot: Option<usize>,
    row_height: u64,
    texts: &GridTexts,
    format: &dyn CellFormat,
    paging: Paging,
    grouping: Option<&crate::grouping::Grouping>,
    tree: Option<&crate::tree::Tree>,
    picked: Option<&crate::grouping::Picked>,
    panels: &Panels,
) {
    let fields = state.schema().fields();
    // The rows shown: the result's and the ones the reader added (issue #183).
    let total_count = state.row_count();
    // The panels in the page's own rows (issue #318); none while the sizer is
    // capped, where a row's place is the scale's and not a sum.
    let capped = paging.size.is_none() && is_capped(paging.rows, row_height);
    let local_panels: Vec<(u64, u64)> = if capped || grouping.is_some() || tree.is_some() {
        Vec::new()
    } else {
        panels
            .iter()
            .filter(|(row, _)| *row >= paging.base)
            .map(|(row, px)| (row - paging.base, *px))
            .collect()
    };
    let panel_px: u64 = local_panels.iter().map(|(_, px)| px).sum();
    let place = RowPlace {
        row_height,
        shift: paging.shift,
        capped,
        panels: &local_panels,
    };

    // **The one place the role is decided** (F2): a grouped grid is a
    // `treegrid`, an ungrouped one a `grid`. Kept here, and nowhere else, so
    // that the screen-reader run of point 71 can turn it back with one line if
    // the switch at run time turns out to be louder than the lie it avoids.
    buffer.push(Patch::SetAttribute {
        node: nodes.table,
        name: "role".to_owned(),
        value: if grouping.is_some() || tree.is_some() {
            "treegrid"
        } else {
            "grid"
        }
        .to_owned(),
    });

    buffer.push(Patch::SetAttribute {
        node: nodes.tbody,
        name: "style".to_owned(),
        value: format!(
            "position: relative; height: {}px;",
            if paging.size.is_some() {
                paging.rows * row_height + panel_px
            } else {
                sizer_height(paging.rows, row_height) + panel_px
            }
        ),
    });
    buffer.push(Patch::SetAttribute {
        node: nodes.table,
        name: "aria-rowcount".to_owned(),
        value: (paging.rows + nodes.header_rows() + local_panels.len() as u64).to_string(),
    });
    // Rows can be selected, several at once (`Shift`+`Space`, `Ctrl`+`A`) —
    // except while grouped without a `row-key`, where a selection would name
    // display positions (`picked` is the selection by key, issue #322). The
    // table says so; the rows below say nothing of a selection they cannot
    // have.
    let offered = grouping.is_none() || picked.is_some();
    if offered {
        buffer.push(Patch::SetAttribute {
            node: nodes.table,
            name: "aria-multiselectable".to_owned(),
            value: "true".to_owned(),
        });
    } else {
        buffer.push(Patch::RemoveAttribute {
            node: nodes.table,
            name: "aria-multiselectable".to_owned(),
        });
    }
    patch_pager(buffer, &nodes.pager, paging, total_count, texts);

    // The select-all header, in its three states (point 61).
    if let Some(mark) = nodes.select_all_mark {
        let all = match picked {
            // By key the selection counts records, and "all" is every row
            // of the filter — grouped, open or not.
            Some(picked) => {
                let rows = grouping.map_or(state.total_count(), |grouping| grouping.row_count());
                if picked.covers(rows) {
                    CheckState::On
                } else if picked.is_empty() {
                    CheckState::Off
                } else {
                    CheckState::Mixed
                }
            }
            None => select_all_state(state.selection().len(), total_count),
        };
        buffer.push(Patch::SetAttribute {
            node: mark,
            name: "tabindex".to_owned(),
            value: tabindex_for(active == ActiveCell::SelectAll).to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: mark,
            name: "aria-checked".to_owned(),
            value: all.as_str().to_owned(),
        });
        buffer.push(Patch::SetText {
            node: mark,
            text: check_glyph(all).to_owned(),
        });
    }

    buffer.push(Patch::SetAttribute {
        node: nodes.status,
        name: "data-state".to_owned(),
        value: status_state(state.status()).to_owned(),
    });
    buffer.push(Patch::SetText {
        node: nodes.status,
        text: match (grouping, tree) {
            // "57 matches" for 52 rows and five group headers would be false:
            // under grouping the display list is longer than the result.
            (Some(grouping), _) => status_line_counting(texts, state, grouping.row_count()),
            // A tree counts its matches (T5), not the rows it shows.
            (None, Some(tree)) => status_line_counting(texts, state, tree.matches()),
            (None, None) => status_line(texts, state),
        },
    });

    // The filter row follows the schema: which operators a column offers and what
    // kind of input it takes are decided by its type, which only exists once a
    // result has arrived (point 51).
    for (col, column) in nodes.filter.columns.iter().enumerate() {
        let Some(field) = fields.get(col) else {
            continue;
        };
        // What the operator menu offers; a boolean has its choice of any /
        // yes / no instead, and no button (issue #96).
        buffer.push(Patch::SetAttribute {
            node: column.operator,
            name: "data-ops".to_owned(),
            value: operators_of(
                field.data_type,
                field.nullable,
                column.lookup,
                column.case_sensitive,
            )
            .join(" "),
        });
        if field.data_type == DataType::Bool && !column.lookup {
            buffer.push(Patch::SetAttribute {
                node: column.operator,
                name: "hidden".to_owned(),
                value: String::new(),
            });
        } else {
            buffer.push(Patch::RemoveAttribute {
                node: column.operator,
                name: "hidden".to_owned(),
            });
        }
        // A scaled column's value is typed in the page's notation, which no
        // `type="number"` reads (issue #537): a text field for decimals.
        buffer.push(Patch::SetAttribute {
            node: column.input,
            name: "type".to_owned(),
            value: if column.scale.is_some() {
                "text".to_owned()
            } else {
                input_type(field.data_type).to_owned()
            },
        });
        if column.scale.is_some() {
            buffer.push(Patch::SetAttribute {
                node: column.input,
                name: "inputmode".to_owned(),
                value: "decimal".to_owned(),
            });
        }
        // One value control per column is shown: the choice for a boolean,
        // the input for everything else.
        let (shown, hidden) = if field.data_type == DataType::Bool || column.lookup {
            (column.choice, column.input)
        } else {
            (column.input, column.choice)
        };
        buffer.push(Patch::RemoveAttribute {
            node: shown,
            name: "hidden".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: hidden,
            name: "hidden".to_owned(),
            value: String::new(),
        });
        match input_step(field.data_type).filter(|_| column.scale.is_none()) {
            Some(step) => buffer.push(Patch::SetAttribute {
                node: column.input,
                name: "step".to_owned(),
                value: step,
            }),
            None => buffer.push(Patch::RemoveAttribute {
                node: column.input,
                name: "step".to_owned(),
            }),
        }
    }

    for band in &nodes.bands {
        let is_active = matches!(
            active,
            ActiveCell::Band { col } if (band.first..band.first + band.count).contains(&col)
        );
        buffer.push(Patch::SetAttribute {
            node: band.cell,
            name: "tabindex".to_owned(),
            value: tabindex_for(is_active).to_owned(),
        });
    }
    for (index, th) in nodes.action_headers.iter().enumerate() {
        buffer.push(Patch::SetAttribute {
            node: *th,
            name: "tabindex".to_owned(),
            value: tabindex_for(
                active
                    == ActiveCell::Header {
                        col: fields.len() + index,
                    },
            )
            .to_owned(),
        });
    }
    for (col, header) in nodes.header_cells.iter().enumerate() {
        let key = fields
            .get(col)
            .and_then(|field| sort_position(sorts, field.name.as_str()));
        buffer.push(Patch::SetAttribute {
            node: header.cell,
            name: "aria-sort".to_owned(),
            // One header at a time (ARIA 1.2): the primary key. The others show
            // their order and direction in the header's `aria-hidden` marks.
            value: key
                .filter(|position| *position == 0)
                .map_or("none", |position| aria_sort(sorts[position].1))
                .to_owned(),
        });
        // A further key says its place instead: a hidden node the element keeps
        // (`SORT_KEY_ID_PREFIX`), the header described by it.
        match key.filter(|position| *position > 0) {
            Some(position) => buffer.push(Patch::SetAttribute {
                node: header.cell,
                name: "aria-describedby".to_owned(),
                value: format!("{SORT_KEY_ID_PREFIX}{}", position + 1),
            }),
            None => buffer.push(Patch::RemoveAttribute {
                node: header.cell,
                name: "aria-describedby".to_owned(),
            }),
        }
        buffer.push(Patch::SetAttribute {
            node: header.cell,
            name: "tabindex".to_owned(),
            value: tabindex_for(active == ActiveCell::Header { col }).to_owned(),
        });
        // The aggregate a column shows in groups (point 63), drawn as a glyph
        // next to the name — the cells themselves say the word.
        let aggregate = grouping.and_then(|grouping| {
            fields.get(col).and_then(|field| {
                grouping
                    .aggregates()
                    .iter()
                    .find(|(column, _)| column == field.name.as_str())
                    .map(|(_, function)| function.as_str())
            })
        });
        match aggregate {
            Some(function) => buffer.push(Patch::SetAttribute {
                node: header.cell,
                name: "data-aggregate".to_owned(),
                value: function.to_owned(),
            }),
            None => buffer.push(Patch::RemoveAttribute {
                node: header.cell,
                name: "data-aggregate".to_owned(),
            }),
        }
        // Both marks come from the same key as `aria-sort`, so what is seen and
        // what is announced cannot drift apart.
        buffer.push(Patch::SetText {
            node: header.direction,
            text: key
                .map(|position| direction_glyph(sorts[position].1))
                .unwrap_or_default()
                .to_owned(),
        });
        let index = if sorts.len() > 1 {
            key.map(|position| (position + 1).to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        buffer.push(Patch::SetText {
            node: header.index,
            text: index,
        });
    }

    for (slot, row_nodes) in nodes.rows.iter().enumerate() {
        if Some(slot) == pinned_slot {
            // The pinned slot keeps its `data-row`, its text and its position —
            // rewriting them would move the row out from under the focus. Its
            // **selection** still has to follow, or selecting the row you are
            // standing on would show nothing: `aria-selected` touches neither
            // identity nor focus.
            if let Some(row) = slots.get(slot).copied().flatten() {
                // Past [`MAX_SIZER_PX`] the rows move with the shift, the pinned
                // one too: only its `transform` is written, which neither
                // blurs nor re-reads it.
                if place.capped {
                    set_style(buffer, row_nodes.row, &row_style(row, place));
                }
                // A panel opened or closed above the focused row moves it, and
                // its index; the same two writes, which keep the focus.
                if !place.panels.is_empty() {
                    let local = row.saturating_sub(paging.base);
                    set_style(buffer, row_nodes.row, &row_style(local, place));
                    buffer.push(Patch::SetAttribute {
                        node: row_nodes.row,
                        name: "aria-rowindex".to_owned(),
                        value: (local
                            + 1
                            + nodes.header_rows()
                            + panels_before(place.panels, local))
                        .to_string(),
                    });
                }
                // A group header is exactly what the focus stands on when it is
                // toggled — the fourth time the pin of point 17 meets a feature
                // (phase E (i)). Its own label and `aria-expanded` are rewritten;
                // its position and identity are not, so the focus stays.
                if let Some(grouping) = grouping
                    && let Some(
                        item @ (crate::grouping::Item::Group { .. }
                        | crate::grouping::Item::Total { .. }),
                    ) = grouping.item_at(row)
                {
                    patch_group_row(buffer, row_nodes, &item, grouping, fields, texts, format);
                    continue;
                }
                // A tree's node the focus stands on — the one just opened or
                // closed: its state is rewritten, its place is not.
                if let Some(entry) = tree.and_then(|tree| tree.entry_at(row)) {
                    let local = row.saturating_sub(paging.base);
                    patch_tree_row(buffer, row_nodes, entry, local, place);
                }
                let selected = state.is_selected(row);
                selection_attributes(buffer, row_nodes.row, selected, offered);
                patch_row_muted(buffer, row_nodes.row, state.row_muted(row));
                if let (Some(cell), Some(mark)) = (row_nodes.select, row_nodes.select_mark) {
                    buffer.push(Patch::SetAttribute {
                        node: cell,
                        name: "tabindex".to_owned(),
                        value: tabindex_for(active == ActiveCell::Select { row }).to_owned(),
                    });
                    // The mark is decoration: the row already carries
                    // `aria-selected`, and a second voice per row would double
                    // every announcement (point 61).
                    buffer.push(Patch::SetText {
                        node: mark,
                        text: check_glyph(if selected {
                            CheckState::On
                        } else {
                            CheckState::Off
                        })
                        .to_owned(),
                    });
                }
            }
            continue;
        }
        match slots.get(slot).copied().flatten() {
            Some(row) => {
                let local = row.saturating_sub(paging.base);
                set_style(buffer, row_nodes.row, &row_style(local, place));
                buffer.push(Patch::SetAttribute {
                    node: row_nodes.row,
                    name: "aria-rowindex".to_owned(),
                    value: (local + 1 + nodes.header_rows() + panels_before(place.panels, local))
                        .to_string(),
                });
                // Under grouping a position is a group header or a data row, and
                // the same pooled `<tr>` draws either — so scrolling still adds
                // no node, grouped or not (point 17's promise, kept).
                let item = grouping.and_then(|grouping| grouping.item_at(row));
                if let (
                    Some(grouping),
                    Some(
                        item @ (crate::grouping::Item::Group { .. }
                        | crate::grouping::Item::Total { .. }),
                    ),
                ) = (grouping, &item)
                {
                    for (col, cell) in row_nodes.cells.iter().enumerate() {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "data-row".to_owned(),
                            value: row.to_string(),
                        });
                        let is_active = active == ActiveCell::Data(CellRef::new(row, col));
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "tabindex".to_owned(),
                            value: tabindex_for(is_active).to_owned(),
                        });
                        for name in ["data-changed", "data-state", "aria-invalid"] {
                            buffer.push(Patch::RemoveAttribute {
                                node: *cell,
                                name: name.to_owned(),
                            });
                        }
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "part".to_owned(),
                            value: "cell".to_owned(),
                        });
                    }
                    if let (Some(cell), Some(mark)) = (row_nodes.select, row_nodes.select_mark) {
                        buffer.push(Patch::SetAttribute {
                            node: cell,
                            name: "tabindex".to_owned(),
                            value: tabindex_for(active == ActiveCell::Select { row }).to_owned(),
                        });
                        buffer.push(Patch::SetText {
                            node: mark,
                            text: String::new(),
                        });
                    }
                    patch_group_row(buffer, row_nodes, item, grouping, fields, texts, format);
                    patch_actions(buffer, row_nodes, row, fields.len(), active, false);
                    continue;
                }
                // A data row: one level deeper than the innermost group, or no
                // level at all when nothing is grouped.
                match grouping {
                    Some(grouping) => buffer.push(Patch::SetAttribute {
                        node: row_nodes.row,
                        name: "aria-level".to_owned(),
                        value: (grouping.levels() + 1).to_string(),
                    }),
                    None => buffer.push(Patch::RemoveAttribute {
                        node: row_nodes.row,
                        name: "aria-level".to_owned(),
                    }),
                }
                // Its place among the rows of its group: the pool holds about
                // forty rows, so assistive technology cannot count them itself.
                // A tree's node sets its own below.
                match &item {
                    Some(crate::grouping::Item::Row { offset, size, .. }) => {
                        for (name, value) in
                            [("aria-posinset", offset + 1), ("aria-setsize", *size)]
                        {
                            buffer.push(Patch::SetAttribute {
                                node: row_nodes.row,
                                name: name.to_owned(),
                                value: value.to_string(),
                            });
                        }
                    }
                    _ => {
                        for name in ["aria-posinset", "aria-setsize"] {
                            buffer.push(Patch::RemoveAttribute {
                                node: row_nodes.row,
                                name: name.to_owned(),
                            });
                        }
                    }
                }
                for name in ["aria-expanded", "data-kind", "data-level"] {
                    buffer.push(Patch::RemoveAttribute {
                        node: row_nodes.row,
                        name: name.to_owned(),
                    });
                }
                // A tree's node (issue #135): its depth, its place among its
                // siblings, whether it opens — the treegrid's own words.
                if let Some(entry) = tree.and_then(|tree| tree.entry_at(row)) {
                    patch_tree_row(buffer, row_nodes, entry, local, place);
                }
                // A slot that showed the total carried our `lang` on its label;
                // a value in it is the page's word again.
                if let Some(first) = row_nodes.cells.first() {
                    buffer.push(Patch::RemoveAttribute {
                        node: *first,
                        name: "lang".to_owned(),
                    });
                }
                // Selection is per **logical** row, so a recycled slot picks up
                // the state of whatever row it now shows — that is what makes a
                // selection survive scrolling (point 35). `data-selected` is the
                // styling hook; `aria-selected` is the announcement.
                let selected = state.is_selected(row);
                selection_attributes(buffer, row_nodes.row, selected, offered);
                patch_row_muted(buffer, row_nodes.row, state.row_muted(row));
                if let (Some(cell), Some(mark)) = (row_nodes.select, row_nodes.select_mark) {
                    buffer.push(Patch::SetAttribute {
                        node: cell,
                        name: "tabindex".to_owned(),
                        value: tabindex_for(active == ActiveCell::Select { row }).to_owned(),
                    });
                    // The mark is decoration: the row already carries
                    // `aria-selected`, and a second voice per row would double
                    // every announcement (point 61).
                    buffer.push(Patch::SetText {
                        node: mark,
                        text: check_glyph(if selected {
                            CheckState::On
                        } else {
                            CheckState::Off
                        })
                        .to_owned(),
                    });
                }
                patch_actions(buffer, row_nodes, row, fields.len(), active, true);
                let kind = state.row_kind(row);
                patch_added_row(buffer, row_nodes, state, kind, texts);
                // An added row waits for the page; its cells are marked the way
                // an edit nobody saved is (point 37).
                let waiting = matches!(kind, RowKind::Added(place)
                    if state.added().rows()[place].state != opengrid_grid::RowState::Saved);
                for (col, cell) in row_nodes.cells.iter().enumerate() {
                    buffer.push(Patch::SetAttribute {
                        node: *cell,
                        name: "data-row".to_owned(),
                        value: row.to_string(),
                    });
                    // A pooled cell that drew a group row a frame ago still
                    // carries its aggregate name; a data cell must not.
                    if grouping.is_some() {
                        for name in ["data-aggregate", "aria-label"] {
                            buffer.push(Patch::RemoveAttribute {
                                node: *cell,
                                name: name.to_owned(),
                            });
                        }
                    }
                    let reference = CellRef::new(row, col);
                    let is_active = active == ActiveCell::Data(reference);
                    buffer.push(Patch::SetAttribute {
                        node: *cell,
                        name: "tabindex".to_owned(),
                        value: tabindex_for(is_active).to_owned(),
                    });
                    // A cell the reader changed but nobody saved is marked —
                    // the grid shows what was typed and does not pretend it is
                    // stored (point 37).
                    if state.is_changed(reference) || waiting {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "data-changed".to_owned(),
                            value: "true".to_owned(),
                        });
                    } else {
                        buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "data-changed".to_owned(),
                        });
                    }
                    // What the page said became of the edit (issue #153). A
                    // failure is also said to whoever lands on the cell later.
                    let cell_state = state.cell_state(reference);
                    buffer.push(Patch::SetAttribute {
                        node: *cell,
                        name: "part".to_owned(),
                        value: cell_state
                            .map_or("cell", |cell_state| cell_state.part())
                            .to_owned(),
                    });
                    match cell_state {
                        Some(cell_state) => buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "data-state".to_owned(),
                            value: cell_state.as_str().to_owned(),
                        }),
                        None => buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "data-state".to_owned(),
                        }),
                    }
                    // The new row marks what it needs (issue #183): a required
                    // cell says so, and one a refused add lacked says why.
                    // A read-only one is filled by the page, not the reader (#523).
                    let required = kind == RowKind::Draft
                        && fields
                            .get(col)
                            .is_some_and(|field| state.added().requires(col, field));
                    if required {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "aria-required".to_owned(),
                            value: "true".to_owned(),
                        });
                    } else {
                        buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "aria-required".to_owned(),
                        });
                    }
                    let lacking = kind == RowKind::Draft && state.added().missing().contains(&col);
                    // What a validator or the page said about the value (issue #188).
                    let finding = state.finding(reference);
                    match &finding {
                        Some(finding) => {
                            buffer.push(Patch::SetAttribute {
                                node: *cell,
                                name: "data-validation".to_owned(),
                                value: finding.level.as_str().to_owned(),
                            });
                            // The sentence itself is a hidden node the cell is
                            // described by (`aria-describedby`, ARIA 1.1): the
                            // element writes it after the frame — see
                            // `sync_descriptions`.
                        }
                        None => {
                            buffer.push(Patch::RemoveAttribute {
                                node: *cell,
                                name: "data-validation".to_owned(),
                            });
                            // A tree names its context in the same attribute, on
                            // cells nobody edits (issue #135): not ours to clear.
                            if tree.is_none() {
                                buffer.push(Patch::RemoveAttribute {
                                    node: *cell,
                                    name: "aria-describedby".to_owned(),
                                });
                            }
                        }
                    }
                    let found_error = finding
                        .as_ref()
                        .is_some_and(|finding| finding.level == opengrid_grid::Level::Error);
                    if matches!(
                        cell_state,
                        Some(opengrid_grid::CellState::Error | opengrid_grid::CellState::Invalid)
                    ) || lacking
                        || found_error
                    {
                        buffer.push(Patch::SetAttribute {
                            node: *cell,
                            name: "aria-invalid".to_owned(),
                            value: "true".to_owned(),
                        });
                    } else {
                        buffer.push(Patch::RemoveAttribute {
                            node: *cell,
                            name: "aria-invalid".to_owned(),
                        });
                    }

                    // The cell being edited holds an `<input>`, not text: the
                    // element owns those nodes, and writing text here would
                    // throw the editor away mid-keystroke.
                    if state.editing() == Some(reference) {
                        continue;
                    }
                    // Display only (point 42): the value behind it is what the
                    // filter and the sort keep working on.
                    let text = state
                        .cell(reference)
                        .map(|value| format.text(col, value))
                        .unwrap_or_default();
                    // A tree's node with children shows its own value and its
                    // subtree's summary beside it (T7, #165), and says both.
                    let subtree = tree.and_then(|tree| {
                        subtree_cell(tree, row, col, fields, &text, texts, format)
                    });
                    match subtree {
                        Some((shown, said)) => {
                            buffer.push(Patch::SetAttribute {
                                node: *cell,
                                name: "aria-label".to_owned(),
                                value: said,
                            });
                            buffer.push(Patch::SetText {
                                node: *cell,
                                text: shown,
                            });
                        }
                        None => {
                            if tree.is_some() {
                                buffer.push(Patch::RemoveAttribute {
                                    node: *cell,
                                    name: "aria-label".to_owned(),
                                });
                            }
                            buffer.push(Patch::SetText { node: *cell, text });
                        }
                    }
                }
            }
            None => {
                set_style(buffer, row_nodes.row, ROW_HIDDEN_STYLE);
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: "aria-rowindex".to_owned(),
                });
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: "aria-selected".to_owned(),
                });
                buffer.push(Patch::RemoveAttribute {
                    node: row_nodes.row,
                    name: "data-selected".to_owned(),
                });
            }
        }
    }
}

/// The glyph of a checkbox in one of its three states.
///
/// Text, not an image or a pseudo-element: it survives forced colours, it
/// scales with the font, and it costs nothing. It is `aria-hidden` wherever it
/// appears — the state is on the cell, in words.
pub const fn check_glyph(state: CheckState) -> &'static str {
    match state {
        CheckState::On => "\u{2713}",
        CheckState::Mixed => "\u{2013}",
        CheckState::Off => "",
    }
}

/// What a checkbox says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Off,
    Mixed,
    On,
}

impl CheckState {
    /// The `aria-checked` value.
    pub const fn as_str(&self) -> &'static str {
        match self {
            CheckState::Off => "false",
            CheckState::Mixed => "mixed",
            CheckState::On => "true",
        }
    }
}

/// The selected rows as runs of adjacent rows, `(from, to)` both inclusive,
/// ascending — the `ranges` of `opengrid-selection-change` (issue #235). `rows`
/// is ascending, as the event promises; "select all" over 100 000 rows is one
/// run.
pub fn selection_ranges(rows: &[u64]) -> Vec<(u64, u64)> {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for &row in rows {
        match ranges.last_mut() {
            Some((_, to)) if *to + 1 == row => *to = row,
            _ => ranges.push((row, row)),
        }
    }
    ranges
}

/// The state of the select-all header for a selection over `total_count` rows.
///
/// **"All" means all matching rows, not the loaded page.** The grid holds one
/// window at a time; a header that said "all" about what happens to be on
/// screen would be a different promise from `Ctrl`+`A`, which has selected
/// every matching row since point 35.
pub fn select_all_state(selected: usize, total_count: u64) -> CheckState {
    if total_count == 0 || selected == 0 {
        CheckState::Off
    } else if selected as u64 >= total_count {
        CheckState::On
    } else {
        CheckState::Mixed
    }
}

pub(super) fn selection_attributes(
    buffer: &mut PatchBuffer,
    row: NodeId,
    selected: bool,
    offered: bool,
) {
    // A grouped grid refuses `Space` and `Ctrl`+`A`: `aria-selected="false"`
    // would say "this can be selected" about rows that cannot.
    if !offered {
        for name in ["aria-selected", "data-selected"] {
            buffer.push(Patch::RemoveAttribute {
                node: row,
                name: name.to_owned(),
            });
        }
        return;
    }
    buffer.push(Patch::SetAttribute {
        node: row,
        name: "aria-selected".to_owned(),
        value: selected.to_string(),
    });
    if selected {
        buffer.push(Patch::SetAttribute {
            node: row,
            name: "data-selected".to_owned(),
            value: "true".to_owned(),
        });
    } else {
        buffer.push(Patch::RemoveAttribute {
            node: row,
            name: "data-selected".to_owned(),
        });
    }
}

/// A muted row (issue #534): the marker the sheet draws by, the part a page
/// reaches it through, and the hidden text it is described by. A pooled `<tr>`
/// is recycled, so a row that is not muted takes all three off again.
pub(super) fn patch_row_muted(buffer: &mut PatchBuffer, row: NodeId, muted: bool) {
    let part = if muted { "row row-muted" } else { "row" };
    buffer.push(Patch::SetAttribute {
        node: row,
        name: "part".to_owned(),
        value: part.to_owned(),
    });
    if muted {
        for (name, value) in [("data-muted", "true"), ("aria-describedby", ROW_MUTED_ID)] {
            buffer.push(Patch::SetAttribute {
                node: row,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
    } else {
        for name in ["data-muted", "aria-describedby"] {
            buffer.push(Patch::RemoveAttribute {
                node: row,
                name: name.to_owned(),
            });
        }
    }
}

/// Updates the paging controls, or hides them while the grid virtualizes.
///
/// A button that cannot do anything is **disabled**, not missing: the row of
/// controls keeps its shape, and a screen reader is told why the first page has
/// no "previous" instead of finding one less button than last time.
pub(super) fn patch_pager(
    buffer: &mut PatchBuffer,
    pager: &PagerNodes,
    paging: Paging,
    total_count: u64,
    texts: &GridTexts,
) {
    let Some(size) = paging.size else {
        buffer.push(Patch::SetAttribute {
            node: pager.container,
            name: "hidden".to_owned(),
            value: String::new(),
        });
        return;
    };
    buffer.push(Patch::RemoveAttribute {
        node: pager.container,
        name: "hidden".to_owned(),
    });

    let pages = Paging::count(total_count, size);
    let page = paging.index();
    buffer.push(Patch::SetAttribute {
        node: pager.container,
        name: "aria-label".to_owned(),
        value: texts.page_of(page + 1, pages),
    });
    buffer.push(Patch::SetText {
        node: pager.label,
        text: texts.page_of(page + 1, pages),
    });

    for (node, disabled) in [
        (pager.first, page == 0),
        (pager.previous, page == 0),
        (pager.next, page + 1 >= pages),
        (pager.last, page + 1 >= pages),
    ] {
        if disabled {
            buffer.push(Patch::SetAttribute {
                node,
                name: "disabled".to_owned(),
                value: String::new(),
            });
        } else {
            buffer.push(Patch::RemoveAttribute {
                node,
                name: "disabled".to_owned(),
            });
        }
    }
}

/// Sets an element's `style` attribute.
pub(super) fn set_style(buffer: &mut PatchBuffer, node: NodeId, style: &str) {
    buffer.push(Patch::SetAttribute {
        node,
        name: "style".to_owned(),
        value: style.to_owned(),
    });
}

/// The position of a column in the sort list, if it is a key.
pub(super) fn sort_position(sorts: &[(String, &str)], name: &str) -> Option<usize> {
    sorts.iter().position(|(field, _)| field == name)
}

/// The visible glyph for a sort direction (point 49), empty for an unknown one.
pub(super) fn direction_glyph(direction: &str) -> &'static str {
    match direction {
        "asc" => ASCENDING_GLYPH,
        "desc" => DESCENDING_GLYPH,
        _ => "",
    }
}

/// The `aria-sort` token for a wire direction.
pub(super) fn aria_sort(direction: &str) -> &'static str {
    match direction {
        "asc" => "ascending",
        "desc" => "descending",
        _ => "none",
    }
}

/// The `tabindex` value of a cell: `0` for the active one, `-1` otherwise.
pub(super) fn tabindex_for(is_active: bool) -> &'static str {
    if is_active { "0" } else { "-1" }
}

/// Marks `node` as being written in the texts' language (point 48).
///
/// Only the elements that carry the component's **own** texts get it — the
/// filter row, the status line, the pager and the column disclosure's toggle.
/// The cells and the column headers are the page's data, in the page's
/// language; declaring them English because the built-in texts are English
/// would be the very WCAG 3.1.2 failure this is meant to remove. An empty
/// `lang` leaves the document's language everywhere.
///
/// The rule is about the node's **subtree**, not just its own text, because
/// `lang` is inherited. Two containers used to break it:
///
/// * `part="columns"`, the disclosure, holds one checkbox per column and every
///   label there is a **column name**.
/// * `part="filter"`, the filter row, *contains* that disclosure (point 37 moved
///   it there so the list would stop taking height), so its `lang` reached the
///   column names too.
///
/// So neither container is tagged. The language sits on the nodes whose whole
/// subtree is ours: the disclosure's toggle button, each operator `select` (its
/// `option`s are our words) and the clear button. Both containers keep their
/// `aria-label` untagged — two group names in the page's language are a far
/// smaller claim than every column name in the wrong one.
///
/// The one case no `lang` can settle is the `aria-label` of the operator and
/// value controls: `operatorLabel`/`valueLabel` splice a column name into one of
/// our words (`"{column} Operator"`), so the attribute is mixed by construction.
/// Whether that is audible is a question for a real screen reader — it is in the
/// point 55 protocol (S11), not decided here.
pub(super) fn set_lang(buffer: &mut PatchBuffer, node: NodeId, texts: &GridTexts) {
    if texts.lang.trim().is_empty() {
        return;
    }
    buffer.push(Patch::SetAttribute {
        node,
        name: "lang".to_owned(),
        value: texts.lang.clone(),
    });
}

/// Names `target` with our words when its subtree holds the page's (F9,
/// decided 2026-09-24).
///
/// A toolbar, the facets, the search field and the column list are named in
/// our language but contain column names or typed values — a `lang` on the
/// container would claim those, and an `aria-label` cannot carry one of its
/// own. So the name lives in a hidden `<span>` beside the target, with our
/// `lang`, and the target points at it with `aria-labelledby`. A hidden element
/// still names what refers to it, and the reference stays inside the shadow
/// root (E8).
pub(crate) fn label_by(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    target: NodeId,
    id: &str,
    text: &str,
    texts: &GridTexts,
) {
    let label = element(buffer, nodes, Some(parent), "span");
    for (name, value) in [("id", id), ("hidden", "")] {
        buffer.push(Patch::SetAttribute {
            node: label,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, label, texts);
    buffer.push(Patch::SetText {
        node: label,
        text: text.to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: target,
        name: "aria-labelledby".to_owned(),
        value: id.to_owned(),
    });
}
