//! The pivot as patch data: the field toolbar, the header rows and the body.

use super::*;

/// The field toolbar (issue #112), before the status line: per axis a
/// labelled group with its chips and its add button. The menus are built when
/// they open.
pub fn build_toolbar(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    view: &PivotView,
    offer: &Offer,
    texts: &GridTexts,
    look: &dyn PivotLook,
) {
    let toolbar = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, toolbar, "part", "toolbar");
    attribute(buffer, toolbar, "role", "group");
    attribute(buffer, toolbar, "aria-label", &texts.pivot_toolbar);
    if !texts.lang.is_empty() {
        attribute(buffer, toolbar, "lang", &texts.lang);
    }
    for axis in Axis::ALL {
        let (label, add) = match axis {
            Axis::Rows => (&texts.pivot_rows, &texts.add_row),
            Axis::Columns => (&texts.pivot_columns, &texts.add_column),
            Axis::Values => (&texts.pivot_measures, &texts.add_measure),
        };
        let group = element(buffer, nodes, Some(toolbar), "div");
        attribute(buffer, group, "part", "field-group");
        attribute(buffer, group, "role", "group");
        attribute(buffer, group, "aria-label", label);
        attribute(buffer, group, "data-axis", axis.token());
        let caption = element(buffer, nodes, Some(group), "span");
        attribute(buffer, caption, "part", "menu-label");
        attribute(buffer, caption, "aria-hidden", "true");
        buffer.push(Patch::SetText {
            node: caption,
            text: label.clone(),
        });

        let chosen = names(view, axis);
        for (index, name) in chosen.iter().enumerate() {
            let title = look.title(name);
            let chip = element(buffer, nodes, Some(group), "span");
            attribute(buffer, chip, "part", "chip");
            attribute(buffer, chip, "data-field", name);
            let handle = format!("{}|{name}", axis.token());
            if index > 0 {
                chip_button(
                    buffer,
                    nodes,
                    chip,
                    "chip-move",
                    &texts.field_earlier(&title),
                    "◂",
                    ("data-move", &format!("{handle}|earlier")),
                );
            }
            let text = element(buffer, nodes, Some(chip), "span");
            buffer.push(Patch::SetText {
                node: text,
                text: title.clone(),
            });
            // What the measure is shown as (issue #329): a menu button whose
            // text is the choice and whose name says of which measure.
            if let Some(measure) = view
                .values
                .iter()
                .find(|value| axis == Axis::Values && value["as"].as_str() == Some(name))
                .filter(|value| !offered(value).is_empty())
            {
                let calc = calc_of(measure);
                let button = element(buffer, nodes, Some(chip), "button");
                attribute(buffer, button, "part", "chip-calc");
                attribute(buffer, button, "type", "button");
                attribute(buffer, button, "data-calc", name);
                attribute(buffer, button, "aria-haspopup", "menu");
                attribute(buffer, button, "aria-expanded", "false");
                attribute(
                    buffer,
                    button,
                    "aria-label",
                    &texts.pivot_show_as(&title, calc),
                );
                buffer.push(Patch::SetText {
                    node: button,
                    text: texts.calc(calc).to_owned(),
                });
            }
            if index + 1 < chosen.len() {
                chip_button(
                    buffer,
                    nodes,
                    chip,
                    "chip-move",
                    &texts.field_later(&title),
                    "▸",
                    ("data-move", &format!("{handle}|later")),
                );
            }
            chip_button(
                buffer,
                nodes,
                chip,
                "chip-remove",
                &texts.field_remove(&title),
                "×",
                ("data-remove", &handle),
            );
        }

        let button = element(buffer, nodes, Some(group), "button");
        attribute(buffer, button, "part", "add-field");
        attribute(buffer, button, "type", "button");
        attribute(buffer, button, "data-add", axis.token());
        attribute(buffer, button, "aria-haspopup", "menu");
        attribute(buffer, button, "aria-expanded", "false");
        // V1 allows two column dimensions (E20, #120); and a menu with
        // nothing in it is not opened. Either way the button says why.
        let full = axis == Axis::Columns && view.columns.len() >= MAX_COLUMN_DIMENSIONS;
        if full || offer.open(view, axis).is_empty() {
            attribute(buffer, button, "aria-disabled", "true");
            attribute(
                buffer,
                button,
                "aria-label",
                &reasoned(
                    add,
                    if full {
                        &texts.column_full
                    } else {
                        &texts.nothing_to_add
                    },
                ),
            );
        }
        buffer.push(Patch::SetText {
            node: button,
            text: add.clone(),
        });
    }

    // The filter (issue #114): a chip per clause, and a field for more.
    let group = element(buffer, nodes, Some(toolbar), "div");
    attribute(buffer, group, "part", "field-group");
    attribute(buffer, group, "role", "group");
    attribute(buffer, group, "aria-label", &texts.pivot_filters);
    attribute(buffer, group, "data-axis", "filter");
    let caption = element(buffer, nodes, Some(group), "span");
    attribute(buffer, caption, "part", "menu-label");
    attribute(buffer, caption, "aria-hidden", "true");
    buffer.push(Patch::SetText {
        node: caption,
        text: texts.pivot_filters.clone(),
    });
    let parts = clauses(view.filter.as_ref());
    for (index, clause) in parts.iter().enumerate() {
        let text = clause_text(clause, texts, look);
        let chip = element(buffer, nodes, Some(group), "span");
        attribute(buffer, chip, "part", "chip");
        let label = element(buffer, nodes, Some(chip), "span");
        buffer.push(Patch::SetText {
            node: label,
            text: text.clone(),
        });
        chip_button(
            buffer,
            nodes,
            chip,
            "chip-remove",
            &texts.chip_remove(&text),
            "×",
            ("data-filter-remove", &index.to_string()),
        );
    }
    // The field reads the grid's expression language, so it comes with the
    // grid's parser; a pivot-only build keeps the `filter` attribute.
    #[cfg(feature = "grid")]
    {
        let input = element(buffer, nodes, Some(group), "input");
        attribute(buffer, input, "part", "search-input");
        attribute(buffer, input, "type", "text");
        attribute(buffer, input, "data-filter-input", "");
        // The grid's combobox: the suggestions are filled by the element.
        for (name, value) in crate::grid::combobox_attributes(FILTER_LIST) {
            attribute(buffer, input, name, value);
        }
        // Named in our words with our `lang`, not by `aria-label` (F9).
        crate::grid::label_by(
            buffer,
            nodes,
            group,
            input,
            "og-label-pivot-filter",
            &texts.pivot_filter_label,
            texts,
        );
        attribute(buffer, input, "placeholder", &texts.pivot_filter_hint);
        crate::grid::build_suggestion_list(
            buffer,
            nodes,
            group,
            FILTER_LIST,
            "og-label-pivot-suggestions",
            texts,
        );
    }
    if !parts.is_empty() {
        let clear = element(buffer, nodes, Some(group), "button");
        attribute(buffer, clear, "part", "chips-clear");
        attribute(buffer, clear, "type", "button");
        attribute(buffer, clear, "data-filter-clear", "");
        buffer.push(Patch::SetText {
            node: clear,
            text: texts.chips_clear.clone(),
        });
    }
}

/// The id of the expression field's list of suggestions.
#[cfg(feature = "grid")]
pub(crate) const FILTER_LIST: &str = "og-pivot-filter-list";

/// A chip's small button: its name in `aria-label`, its sign for the eye.
pub(super) fn chip_button(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    chip: NodeId,
    part: &str,
    name: &str,
    sign: &str,
    (key, value): (&str, &str),
) {
    let button = element(buffer, nodes, Some(chip), "button");
    attribute(buffer, button, "part", part);
    attribute(buffer, button, "type", "button");
    attribute(buffer, button, "aria-label", name);
    attribute(buffer, button, key, value);
    buffer.push(Patch::SetText {
        node: button,
        text: sign.to_owned(),
    });
}

/// Builds the whole pivot as one patch list.
///
/// Two header rows when there is a column dimension — values with `colspan` and
/// `scope="colgroup"`, measures under them with `scope="col"` — and one when
/// there is not. Every data row starts with `<th scope="row">`, so each cell is
/// announced with the row it is in and the column it is under.
///
/// Only the tests and the API listing (`api.rs`) build a pivot whole; the element
/// redraws it with [`build_pivot_redraw`].
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn build_pivot(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    label: Option<&str>,
    model: Option<&PivotModel>,
    status: &str,
    state: &str,
    texts: &GridTexts,
    look: &dyn PivotLook,
    toolbar: Option<(&PivotView, &Offer)>,
) {
    let layout = element(buffer, nodes, Some(NodeId::ROOT), "div");
    attribute(buffer, layout, "part", "layout");
    if let Some((view, offer)) = toolbar {
        build_toolbar(buffer, nodes, layout, view, offer, texts, look);
    }

    let status_node = element(buffer, nodes, Some(layout), "p");
    for (name, value) in STATUS_ATTRIBUTES {
        attribute(buffer, status_node, name, value);
    }
    attribute(buffer, status_node, "data-state", state);
    if !texts.lang.is_empty() {
        attribute(buffer, status_node, "lang", &texts.lang);
    }
    buffer.push(Patch::SetText {
        node: status_node,
        text: status.to_owned(),
    });
    build_pivot_table(buffer, nodes, layout, label, model, texts, look);
}

/// What makes the status line a live region. `<opengrid-pivot>` creates the
/// node once with these and then only changes its text, so the region is one
/// assistive technology already observes (WCAG 4.1.3) — the same rule as the
/// grid's status line.
pub const STATUS_ATTRIBUTES: [(&str, &str); 3] = [
    ("part", "status"),
    ("role", "status"),
    ("aria-live", "polite"),
];

/// The pivot without its toolbar and its status line — what an answer redraws.
///
/// `<opengrid-pivot>` keeps the status line across redraws and builds only the
/// toolbar and this table into a fragment next to it: the table is the last
/// node built under `ROOT`.
pub fn build_pivot_redraw(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    label: Option<&str>,
    model: Option<&PivotModel>,
    texts: &GridTexts,
    look: &dyn PivotLook,
    toolbar: Option<(&PivotView, &Offer)>,
) {
    if let Some((view, offer)) = toolbar {
        build_toolbar(buffer, nodes, NodeId::ROOT, view, offer, texts, look);
    }
    build_pivot_table(buffer, nodes, NodeId::ROOT, label, model, texts, look);
}

pub(super) fn build_pivot_table(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    layout: NodeId,
    label: Option<&str>,
    model: Option<&PivotModel>,
    texts: &GridTexts,
    look: &dyn PivotLook,
) {
    // Parts (issue #29) with the grid's names where there is one, so a page
    // styles the pivot from outside the shadow root: `table`, `caption`,
    // `header` (a column header cell), `row-header`, `row`, `total-row`, `cell`.
    let table = element(buffer, nodes, Some(layout), "table");
    attribute(buffer, table, "part", "table");
    if let Some((name, value)) = mirror_label(label) {
        attribute(buffer, table, name, value);
    }
    let caption = element(buffer, nodes, Some(table), "caption");
    attribute(buffer, caption, "part", "caption");
    buffer.push(Patch::SetText {
        node: caption,
        text: label.unwrap_or_default().to_owned(),
    });

    if let Some(model) = model {
        let groups = model.groups();
        // How many header rows of values: one per column dimension.
        let depth = groups.first().map_or(0, |path| path.len());
        let nested = depth > 0;
        // Two levels of spanning headers make a complex table (WCAG H43):
        // every header cell gets an `id` and every data cell names its
        // headers, so nothing is left for a screen reader to infer (#120).
        let complex = depth > 1;
        // Per generated column, the ids of the headers above it.
        let mut column_ids: Vec<Vec<String>> = vec![Vec::new(); model.columns.len()];

        let thead = element(buffer, nodes, Some(table), "thead");
        let first_row = element(buffer, nodes, Some(thead), "tr");
        for name in &model.row_dimensions {
            let th = element(buffer, nodes, Some(first_row), "th");
            attribute(buffer, th, "part", "header");
            attribute(buffer, th, "scope", "col");
            if nested {
                // The dimension name spans every header row, so the rows
                // beside it hold only the column values and the measures.
                attribute(buffer, th, "rowspan", &(depth + 1).to_string());
            }
            let aria_sort = dimension_aria_sort(&model.sort, name);
            sort_button(
                buffer,
                nodes,
                th,
                &look.title(name),
                aria_sort,
                ("data-sort-field", name),
            );
        }

        if nested {
            // One row per column dimension, outermost first: a value spans
            // every generated column under it. The columns come sorted by
            // their path (P3), so the columns of one value are adjacent.
            for level in 0..depth {
                let row = if level == 0 {
                    first_row
                } else {
                    element(buffer, nodes, Some(thead), "tr")
                };
                let name = model.column_dimensions.get(level);
                let mut start = 0;
                for (run, group) in model
                    .columns
                    .chunk_by(|left, right| left.path[..=level] == right.path[..=level])
                    .enumerate()
                {
                    let th = element(buffer, nodes, Some(row), "th");
                    attribute(buffer, th, "part", "header");
                    attribute(buffer, th, "scope", "colgroup");
                    attribute(buffer, th, "colspan", &group.len().to_string());
                    if complex {
                        let id = format!("og-c{level}-{run}");
                        attribute(buffer, th, "id", &id);
                        for ids in &mut column_ids[start..start + group.len()] {
                            ids.push(id.clone());
                        }
                    }
                    start += group.len();
                    buffer.push(Patch::SetText {
                        node: th,
                        text: header(
                            look,
                            texts,
                            name.map_or("", String::as_str),
                            &group[0].path[level],
                        ),
                    });
                }
            }
            // Not sort buttons: a cell here is one column value's, and a
            // measure orders by the whole row (P9) — the order would not be
            // the one these cells show.
            let measure_row = element(buffer, nodes, Some(thead), "tr");
            for (index, column) in model.columns.iter().enumerate() {
                let th = element(buffer, nodes, Some(measure_row), "th");
                attribute(buffer, th, "part", "header");
                attribute(buffer, th, "scope", "col");
                if complex {
                    let id = format!("og-m{index}");
                    attribute(buffer, th, "id", &id);
                    column_ids[index].push(id);
                }
                buffer.push(Patch::SetText {
                    node: th,
                    text: model.measure_title(look, texts, &column.measure),
                });
            }
        } else {
            // Without a column dimension a measure's cells are the whole row,
            // so its header sorts by exactly what it shows.
            for column in &model.columns {
                let th = element(buffer, nodes, Some(first_row), "th");
                attribute(buffer, th, "part", "header");
                attribute(buffer, th, "scope", "col");
                let aria_sort =
                    match measure_order(&model.sort, &model.row_dimensions, &column.measure) {
                        Some(true) => "descending",
                        Some(false) => "ascending",
                        None => "none",
                    };
                sort_button(
                    buffer,
                    nodes,
                    th,
                    &model.measure_title(look, texts, &column.measure),
                    aria_sort,
                    ("data-sort-by", &column.measure),
                );
            }
        }

        let tbody = element(buffer, nodes, Some(table), "tbody");
        let dimensions = model.row_dimensions.len();
        for (index, cells) in model.rows.iter().enumerate() {
            if model.folded(index) {
                continue;
            }
            let level = usize::from(*model.levels.get(index).unwrap_or(&0));
            let tr = element(buffer, nodes, Some(tbody), "tr");
            attribute(buffer, tr, "data-level", &level.to_string());
            // Table Mode ships no stylesheet (the same choice as
            // `<opengrid-table>`), so the page needs a hook to shade a total
            // row. The text says it as well — shading alone is not information
            // (WCAG 1.4.1).
            attribute(
                buffer,
                tr,
                "part",
                if level < dimensions {
                    "row total-row"
                } else {
                    "row"
                },
            );

            let mut row_ids: Vec<String> = Vec::new();
            if level < dimensions {
                // A subtotal: one header spanning the dimension columns, and it
                // **says** that it is a total (WCAG 1.4.1 — not colour alone).
                attribute(buffer, tr, "data-total", "true");
                let th = element(buffer, nodes, Some(tr), "th");
                attribute(buffer, th, "part", "row-header");
                attribute(buffer, th, "scope", "row");
                if complex {
                    let id = format!("og-r{index}");
                    attribute(buffer, th, "id", &id);
                    row_ids.push(id);
                }
                if dimensions > 1 {
                    attribute(buffer, th, "colspan", &dimensions.to_string());
                }
                if level == 0 {
                    // The total's word is ours, not the page's: it claims our
                    // language (the grid's total row does the same).
                    if !texts.lang.is_empty() {
                        attribute(buffer, th, "lang", &texts.lang);
                    }
                    buffer.push(Patch::SetText {
                        node: th,
                        text: texts.total.clone(),
                    });
                } else {
                    // The group's own row stays when it is folded, so its
                    // header holds the fold button (issue #110), named by the
                    // header's own words; the mark is beside the name.
                    let name = &model.row_dimensions[level - 1];
                    let text = texts.subtotal(&header(look, texts, name, &cells[level - 1]));
                    let path = &cells[..level];
                    let open = !model.collapsed.iter().any(|folded| folded == path);
                    let button = element(buffer, nodes, Some(th), "button");
                    attribute(buffer, button, "part", "group-toggle");
                    attribute(buffer, button, "type", "button");
                    attribute(buffer, button, "aria-expanded", &open.to_string());
                    attribute(
                        buffer,
                        button,
                        "data-path",
                        &Value::Array(path.to_vec()).to_string(),
                    );
                    let mark = crate::shared::marker(buffer, nodes, button, "group-mark");
                    buffer.push(Patch::SetText {
                        node: mark,
                        text: format!(
                            "{}\u{a0}",
                            if open { EXPANDED_MARK } else { COLLAPSED_MARK }
                        ),
                    });
                    let label = element(buffer, nodes, Some(button), "span");
                    buffer.push(Patch::SetText { node: label, text });
                }
            } else {
                for (at, (value, name)) in cells.iter().zip(&model.row_dimensions).enumerate() {
                    let th = element(buffer, nodes, Some(tr), "th");
                    attribute(buffer, th, "part", "row-header");
                    attribute(buffer, th, "scope", "row");
                    if complex {
                        let id = format!("og-r{index}-{at}");
                        attribute(buffer, th, "id", &id);
                        row_ids.push(id);
                    }
                    buffer.push(Patch::SetText {
                        node: th,
                        text: header(look, texts, name, value),
                    });
                }
            }

            for (at, (value, column)) in cells
                .iter()
                .skip(dimensions)
                .zip(&model.columns)
                .enumerate()
            {
                let td = element(buffer, nodes, Some(tr), "td");
                attribute(buffer, td, "part", "cell");
                if complex {
                    let mut ids = row_ids.clone();
                    ids.extend(column_ids[at].iter().cloned());
                    attribute(buffer, td, "headers", &ids.join(" "));
                }
                let text = cell(look, &column.measure, value);
                // A value the page shows the rows of (issue #330) is a button,
                // named by what it shows and what it does. NULL is no value:
                // nothing to press, and a button without a name is none.
                let node = if model.drill_down && !value.is_null() {
                    let button = element(buffer, nodes, Some(td), "button");
                    attribute(buffer, button, "part", "drill-down");
                    attribute(buffer, button, "type", "button");
                    attribute(buffer, button, "data-cell", &format!("{index}:{at}"));
                    attribute(buffer, button, "aria-label", &texts.pivot_drill_down(&text));
                    button
                } else {
                    td
                };
                buffer.push(Patch::SetText { node, text });
            }
        }
    }
}

/// A header's sort button, as the table has it (issue #108): `aria-sort` on
/// the `<th>`, the name in its own span, the direction mark beside it and out
/// of the accessible name — the `<th>` already says the direction.
pub(super) fn sort_button(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    th: NodeId,
    title: &str,
    aria_sort: &str,
    (key, value): (&str, &str),
) {
    attribute(buffer, th, "aria-sort", aria_sort);
    let button = element(buffer, nodes, Some(th), "button");
    attribute(buffer, button, "part", "sort-button");
    attribute(buffer, button, "type", "button");
    attribute(buffer, button, key, value);
    let name = element(buffer, nodes, Some(button), "span");
    buffer.push(Patch::SetText {
        node: name,
        text: title.to_owned(),
    });
    let mark = crate::shared::marker(buffer, nodes, button, "sort-direction");
    buffer.push(Patch::SetText {
        node: mark,
        text: crate::table::direction_mark(aria_sort),
    });
}

pub(super) fn attribute(buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str) {
    buffer.push(Patch::SetAttribute {
        node,
        name: name.to_owned(),
        value: value.to_owned(),
    });
}
