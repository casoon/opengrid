//! Builds the empty grid skeleton: the viewport, the table with its header and a
//! pool of empty rows, and the bars around it. [`patch_grid`](super::patch_grid) then fills the nodes.

use opengrid_grid::GridStatus;
use opengrid_types::Field;
use opengrid_web_core::element::mirror_label;
use opengrid_web_core::patch::{NodeAllocator, NodeId, Patch, PatchBuffer};

use super::{
    BAND_ATTRIBUTE, BAND_ID_PREFIX, BANDS_ATTRIBUTE, BandNodes, COLUMN_ID_PREFIX, ColumnsNodes,
    DENSITIES, FilterColumnNodes, FilterNodes, GridHeaderNodes, GridNodes, GridRowNodes,
    GridSkeleton, PagerNodes, ROW_HIDDEN_STYLE, TOOLBAR_SLOT, label_by, set_lang, set_style,
    status_state, status_text,
};
use crate::shared::{element, marker};
use crate::texts::GridTexts;

/// Builds the empty grid skeleton (point 17): the scrollable viewport, the
/// `<table role="grid">` with its sticky header and a fixed pool of empty data
/// rows, all hidden until the first result arrives.
///
/// This runs exactly once per data-attribute configuration. [`patch_grid`](super::patch_grid) then
/// recycles the returned nodes for every frame.
pub fn build_grid(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    skeleton: &GridSkeleton<'_>,
) -> GridNodes {
    let GridSkeleton {
        label,
        schema,
        pool,
        texts,
        declared,
        presentation,
        selection,
        column_menu,
        toolbar,
        filter_builder,
        case_sensitive,
        edit_toggle,
        facets,
        search,
        actions,
        bands,
    } = *skeleton;
    let fields = schema.fields();
    let ncols = fields.len();

    let layout = element(buffer, nodes, Some(NodeId::ROOT), "div");
    buffer.push(Patch::SetAttribute {
        node: layout,
        name: "part".to_owned(),
        value: "layout".to_owned(),
    });
    // The toolbar and the chips (point 65), above the filter row. The search
    // field (point 67) is first — it is where a reader starts — and with a
    // toolbar it opens the toolbar's row, as in the prototype (issue #33).
    let tools = toolbar.then(|| {
        build_toolbar(
            buffer,
            nodes,
            layout,
            texts,
            search,
            filter_builder,
            !presentation.facets().is_empty(),
            facets,
            edit_toggle,
        )
    });
    if search && !toolbar {
        build_search(buffer, nodes, layout, texts);
    }
    let filter = build_filter(
        buffer,
        nodes,
        layout,
        fields,
        texts,
        skeleton.presentation,
        case_sensitive,
    );

    // Inside the filter row, not above it: a new row of its own would shrink
    // the viewport, and the viewport is what `PageUp`/`PageDown` step by. With a
    // toolbar it moves there, where the prototype has it — and where it stays
    // reachable when the reader hides the filter row.
    let columns = build_columns(
        buffer,
        nodes,
        tools.map_or(filter.container, |(_, row)| row),
        tools.map_or(filter.container, |(bar, _)| bar),
        declared,
        texts,
    );
    // The density closes the toolbar's row, after the column list's toggle.
    // The page's own items (issue #531) stand after the grid's controls: its
    // buttons, which the element draws in front of the slot, and the slot.
    if let Some((_, row)) = tools {
        build_density(buffer, nodes, row, texts);
        let slot = element(buffer, nodes, Some(row), "slot");
        buffer.push(Patch::SetAttribute {
            node: slot,
            name: "name".to_owned(),
            value: TOOLBAR_SLOT.to_owned(),
        });
    }
    // With facets, the viewport shares a row with the sidebar (point 66).
    // Without, the skeleton is exactly what it was: the wrapper would be one
    // more box around the viewport, and the viewport's height is what the
    // window math and `PageDown` are made of.
    let viewport_parent = if facets {
        let body = element(buffer, nodes, Some(layout), "div");
        buffer.push(Patch::SetAttribute {
            node: body,
            name: "part".to_owned(),
            value: "body".to_owned(),
        });
        let sidebar = element(buffer, nodes, Some(body), "div");
        // A scroller: out of the tab sequence, like the viewport below.
        for (name, value) in [("part", "facets"), ("role", "group"), ("tabindex", "-1")] {
            buffer.push(Patch::SetAttribute {
                node: sidebar,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        label_by(
            buffer,
            nodes,
            body,
            sidebar,
            "og-label-facets",
            &texts.facets_group,
            texts,
        );
        body
    } else {
        layout
    };
    let viewport = element(buffer, nodes, Some(viewport_parent), "div");
    buffer.push(Patch::SetAttribute {
        node: viewport,
        name: "part".to_owned(),
        value: "viewport".to_owned(),
    });
    // Firefox makes every scroll container a tab stop of its own, focusable
    // children or not: Shift+Tab from the header landed on this unnamed div
    // before reaching the filter row. The grid is one tab stop, and its keys
    // do the scrolling; `-1` takes the div out of the sequence and nothing else.
    // The filter row and the facets scroll too, and get the same.
    buffer.push(Patch::SetAttribute {
        node: viewport,
        name: "tabindex".to_owned(),
        value: "-1".to_owned(),
    });
    // Where am I (issue #525): a shadow at each edge with columns past it, and
    // the rows in sight while a fling or a thumb drag runs. Laid over the
    // viewport, not into it — inside, they would scroll with the rows — and
    // drawn only: what they show, the scroll bar and `aria-rowindex` say too.
    for part in ["edge-start", "edge-end", "scroll-position"] {
        let node = element(buffer, nodes, Some(viewport_parent), "div");
        for (name, value) in [("part", part), ("aria-hidden", "true")] {
            buffer.push(Patch::SetAttribute {
                node,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
    }

    // The footer (issue #33): the status line, and beside it where the
    // queries ran. The status line is the same live region as before; only
    // its place moved, below the rows. The source is not live — it changes
    // with every answer and would talk over the status line.
    let footer = element(buffer, nodes, Some(layout), "div");
    buffer.push(Patch::SetAttribute {
        node: footer,
        name: "part".to_owned(),
        value: "footer".to_owned(),
    });
    let status = build_status(buffer, nodes, footer, texts);
    // Where the focus is (issue #525): "Row 1,234 of 5,000 · Customer", or a
    // range's size and sums. Not live: the grid says every move already.
    let position = element(buffer, nodes, Some(footer), "span");
    buffer.push(Patch::SetAttribute {
        node: position,
        name: "part".to_owned(),
        value: "position".to_owned(),
    });
    set_lang(buffer, position, texts);
    // How the focused cell is edited, or that editing is locked (issue #523).
    // Not live, like the source: it changes with every move of the focus, and
    // the cells already say `aria-readonly`.
    let hint = element(buffer, nodes, Some(footer), "span");
    buffer.push(Patch::SetAttribute {
        node: hint,
        name: "part".to_owned(),
        value: "edit-hint".to_owned(),
    });
    set_lang(buffer, hint, texts);
    // The pager pages the rows above it, so it sits below them (issue #75),
    // between what the rows say and where they came from.
    let pager = build_pager(buffer, nodes, footer, texts);
    let source = element(buffer, nodes, Some(footer), "span");
    buffer.push(Patch::SetAttribute {
        node: source,
        name: "part".to_owned(),
        value: "source".to_owned(),
    });
    set_lang(buffer, source, texts);

    let table = element(buffer, nodes, Some(viewport), "table");
    buffer.push(Patch::SetAttribute {
        node: table,
        name: "role".to_owned(),
        value: "grid".to_owned(),
    });
    if let Some((name, value)) = mirror_label(label) {
        buffer.push(Patch::SetAttribute {
            node: table,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    buffer.push(Patch::SetAttribute {
        node: table,
        name: "aria-rowcount".to_owned(),
        value: "1".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: table,
        name: "aria-colcount".to_owned(),
        // The selection column counts when it is there: a reader told there are
        // five would look for a sixth.
        value: (ncols + usize::from(selection) + actions.len()).to_string(),
    });

    // Column bands (issue #319): a second header row. The bands stand in the
    // first one, each across its columns; the header of a column without a
    // band spans both rows, and the columns of a band have theirs in the
    // second. A grid without a band keeps the one row it always had.
    let banded = !bands.is_empty();
    let band_at = |col: usize| {
        bands
            .iter()
            .find(|(_, first, count)| (*first..first + count).contains(&col))
    };
    // A header cell says its column where the rows are not the columns in DOM
    // order; the selection column is the first when it is there.
    let leading = usize::from(selection);
    if banded {
        buffer.push(Patch::SetAttribute {
            node: table,
            name: BANDS_ATTRIBUTE.to_owned(),
            value: String::new(),
        });
        // In a fixed table layout the first row sizes the columns, and that
        // row now holds the bands: the widths go on a `<col>` per column
        // (`apply_widths` writes them by `data-width-col`).
        let colgroup = element(buffer, nodes, Some(table), "colgroup");
        for index in 0..leading + ncols + actions.len() {
            let col = element(buffer, nodes, Some(colgroup), "col");
            if (leading..leading + ncols).contains(&index) {
                buffer.push(Patch::SetAttribute {
                    node: col,
                    name: "data-width-col".to_owned(),
                    value: (index - leading).to_string(),
                });
            }
        }
    }
    let thead = element(buffer, nodes, Some(table), "thead");
    let header_row = element(buffer, nodes, Some(thead), "tr");
    buffer.push(Patch::SetAttribute {
        node: header_row,
        name: "aria-rowindex".to_owned(),
        value: "1".to_owned(),
    });
    let column_row = banded.then(|| {
        let row = element(buffer, nodes, Some(thead), "tr");
        buffer.push(Patch::SetAttribute {
            node: row,
            name: "aria-rowindex".to_owned(),
            value: "2".to_owned(),
        });
        row
    });
    // A header cell that is not under a band spans both header rows.
    let tall = |buffer: &mut PatchBuffer, th: NodeId, position: usize| {
        if banded {
            for (name, value) in [
                ("rowspan", "2".to_owned()),
                ("aria-colindex", (position + 1).to_string()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: th,
                    name: name.to_owned(),
                    value,
                });
            }
        }
    };
    let (select_all, select_all_mark) = if selection {
        // The selection column's header (point 61). A `<th>` like any other, so
        // the arrow keys reach it and a screen reader counts it; `Enter`/`Space` on
        // it selects every matching row — the same promise `Ctrl`+`A` already made,
        // now visible.
        let select_all = element(buffer, nodes, Some(header_row), "th");
        for (name, value) in [
            ("part", "select-all"),
            ("scope", "col"),
            // On the **cell**: this is what a pointer hits (44px wide, a row tall),
            // and WCAG 2.2 §2.5.8 measures the target, not the drawn box. The
            // widget below carries the role and the state.
            ("data-select", "all"),
        ] {
            buffer.push(Patch::SetAttribute {
                node: select_all,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        // The checkbox is the **span**, not the cell. `aria-checked` on a
        // `columnheader` is not allowed (axe says so, and it is right): a cell is
        // not a widget. The grid pattern answers this directly — when a cell holds
        // a single widget, the widget is the focusable element — so the roving
        // tabindex lands here and the cell stays a plain header.
        let select_all_mark = element(buffer, nodes, Some(select_all), "span");
        for (name, value) in [
            ("role", "checkbox"),
            ("part", "select-mark"),
            ("tabindex", "-1"),
            ("aria-checked", "false"),
        ] {
            buffer.push(Patch::SetAttribute {
                node: select_all_mark,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        // A word, not the glyph: "✓" read aloud is not a promise anybody can act
        // on, and what this selects is **every matching row**, not the page.
        buffer.push(Patch::SetAttribute {
            node: select_all_mark,
            name: "aria-label".to_owned(),
            value: texts.select_all.clone(),
        });
        // The label is our sentence, so the language sits here — and not on the
        // `<th>`, whose siblings hold the page's column names (point 39, and the
        // lesson of phase E (k)).
        set_lang(buffer, select_all_mark, texts);
        tall(buffer, select_all, 0);
        (Some(select_all), Some(select_all_mark))
    } else {
        (None, None)
    };

    let mut header_cells = Vec::with_capacity(ncols);
    let mut band_cells = Vec::with_capacity(bands.len());
    for (col, field) in fields.iter().enumerate() {
        let band = band_at(col);
        // The band's cell, before the first of its columns. It is a header of
        // the group of columns under it (`scope="colgroup"`), so a data cell
        // has two headers: its band and its column.
        if let Some((name, first, count)) = band
            && *first == col
        {
            let th = element(buffer, nodes, Some(header_row), "th");
            // The columns it spans, each a word of its own: the cell is found
            // by any of them (`[data-band~="2"]`).
            let spanned = (*first..first + count)
                .map(|col| col.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            for (attribute, value) in [
                ("part", "band".to_owned()),
                ("scope", "colgroup".to_owned()),
                ("colspan", count.to_string()),
                ("id", format!("{BAND_ID_PREFIX}{first}")),
                (BAND_ATTRIBUTE, spanned),
                ("aria-colindex", (leading + first + 1).to_string()),
                ("tabindex", "-1".to_owned()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: th,
                    name: attribute.to_owned(),
                    value,
                });
            }
            let label = element(buffer, nodes, Some(th), "span");
            buffer.push(Patch::SetText {
                node: label,
                text: name.clone(),
            });
            band_cells.push(BandNodes {
                cell: th,
                first: *first,
                count: *count,
            });
        }
        let th = element(
            buffer,
            nodes,
            Some(match (band, column_row) {
                (Some(_), Some(row)) => row,
                _ => header_row,
            }),
            "th",
        );
        match band {
            Some(_) => {
                for (attribute, value) in [
                    ("id", format!("{COLUMN_ID_PREFIX}{col}")),
                    ("aria-colindex", (leading + col + 1).to_string()),
                ] {
                    buffer.push(Patch::SetAttribute {
                        node: th,
                        name: attribute.to_owned(),
                        value,
                    });
                }
            }
            None => tall(buffer, th, leading + col),
        }
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "part".to_owned(),
            value: "header".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "scope".to_owned(),
            value: "col".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "data-col".to_owned(),
            value: col.to_string(),
        });
        // The header lines up with the values under it, or the column reads
        // as two columns.
        for (marker, value) in presentation.markers(field.name.as_str(), field.data_type) {
            buffer.push(Patch::SetAttribute {
                node: th,
                name: marker.to_owned(),
                value,
            });
        }
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "aria-sort".to_owned(),
            value: "none".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: th,
            name: "tabindex".to_owned(),
            value: "-1".to_owned(),
        });
        // The column name lives in its own span so the sort marks can be added
        // as further, `aria-hidden` spans without touching the name: the header's
        // accessible name stays the column, and the direction is announced once,
        // through `aria-sort`. Reading order is name, direction, order index —
        // "customer ▲ 2".
        let name = element(buffer, nodes, Some(th), "span");
        // The page's title for the column where it gave one (issue #66).
        buffer.push(Patch::SetText {
            node: name,
            text: texts.column(field.name.as_str()).to_owned(),
        });
        // Lock or pencil, drawn by the stylesheet from the header's
        // `data-edit` (issue #523); empty and hidden otherwise.
        marker(buffer, nodes, th, "edit-mark");
        let direction = marker(buffer, nodes, th, "sort-direction");
        let index = marker(buffer, nodes, th, "sort-index");
        // The column menu (point 64): a pointer target only. The keyboard path
        // is `Alt`+`↓` on the cell itself, said by `aria-keyshortcuts` — a
        // focusable button in here would be a second tab stop inside the grid,
        // next to the cell that already holds the roving tabindex.
        if column_menu {
            buffer.push(Patch::SetAttribute {
                node: th,
                name: "aria-keyshortcuts".to_owned(),
                value: "Alt+ArrowDown".to_owned(),
            });
            let button = element(buffer, nodes, Some(th), "span");
            // A name on hover for what the pointer finds (issue #570); the
            // button stays out of the accessibility tree and the tab order —
            // the key and the cell itself are the keyboard path.
            for (name, value) in [
                ("part", "column-menu-button"),
                ("aria-hidden", "true"),
                ("title", texts.cell_column_menu.as_str()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: button,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            buffer.push(Patch::SetText {
                node: button,
                text: "\u{22EF}".to_owned(),
            });
        }
        header_cells.push(GridHeaderNodes {
            cell: th,
            direction,
            index,
        });
    }

    // The action columns (issue #189): headers named by the label, so the
    // column says what its buttons do. Not sortable, not filterable.
    let mut action_headers = Vec::with_capacity(actions.len());
    for (index, action) in actions.iter().enumerate() {
        let th = element(buffer, nodes, Some(header_row), "th");
        for (name, value) in [
            ("part", "action-header"),
            ("scope", "col"),
            ("data-col", &(ncols + index).to_string()),
            ("tabindex", "-1"),
        ] {
            buffer.push(Patch::SetAttribute {
                node: th,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        let name = element(buffer, nodes, Some(th), "span");
        buffer.push(Patch::SetText {
            node: name,
            text: action.label.clone(),
        });
        tall(buffer, th, leading + ncols + index);
        action_headers.push(th);
    }

    let tbody = element(buffer, nodes, Some(table), "tbody");
    set_style(buffer, tbody, "position: relative; height: 0px;");

    let mut rows = Vec::with_capacity(pool);
    for _ in 0..pool {
        let tr = element(buffer, nodes, Some(tbody), "tr");
        buffer.push(Patch::SetAttribute {
            node: tr,
            name: "part".to_owned(),
            value: "row".to_owned(),
        });
        set_style(buffer, tr, ROW_HIDDEN_STYLE);
        let mut cells = Vec::with_capacity(ncols);
        let (select, select_mark) = if selection {
            let select = element(buffer, nodes, Some(tr), "td");
            for (name, value) in [
                ("part", "select"),
                ("data-select", "row"),
                ("tabindex", "-1"),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: select,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            let select_mark = element(buffer, nodes, Some(select), "span");
            // Decoration: the row already says whether it is selected
            // (`aria-selected`), and a second voice per row would double every
            // announcement.
            buffer.push(Patch::SetAttribute {
                node: select_mark,
                name: "aria-hidden".to_owned(),
                value: "true".to_owned(),
            });
            buffer.push(Patch::SetAttribute {
                node: select_mark,
                name: "part".to_owned(),
                value: "select-mark".to_owned(),
            });
            (Some(select), Some(select_mark))
        } else {
            (None, None)
        };

        for (col, field) in fields.iter().enumerate() {
            let td = element(buffer, nodes, Some(tr), "td");
            buffer.push(Patch::SetAttribute {
                node: td,
                name: "part".to_owned(),
                value: "cell".to_owned(),
            });
            buffer.push(Patch::SetAttribute {
                node: td,
                name: "data-col".to_owned(),
                value: col.to_string(),
            });
            // The presentation of point 60. It belongs in the skeleton, not in
            // the per-frame patch: a pool cell always shows the same column, so
            // writing these once is the whole cost of them.
            for (marker, value) in presentation.markers(field.name.as_str(), field.data_type) {
                buffer.push(Patch::SetAttribute {
                    node: td,
                    name: marker.to_owned(),
                    value,
                });
            }
            // Under a band a cell names both its headers, the band first —
            // "Address, City" — instead of leaving it to each browser to find
            // the cell that spans its column (issue #319).
            if let Some((_, first, _)) = band_at(col) {
                buffer.push(Patch::SetAttribute {
                    node: td,
                    name: "headers".to_owned(),
                    value: format!("{BAND_ID_PREFIX}{first} {COLUMN_ID_PREFIX}{col}"),
                });
            }
            buffer.push(Patch::SetAttribute {
                node: td,
                name: "tabindex".to_owned(),
                value: "-1".to_owned(),
            });
            cells.push(td);
        }
        // One cell per action, with the button the pointer hits. The cell is
        // what the roving tabindex lands on; `Enter` and `Space` on it press
        // the button, which is not a tab stop of its own.
        let mut action_cells = Vec::with_capacity(actions.len());
        for (index, action) in actions.iter().enumerate() {
            let td = element(buffer, nodes, Some(tr), "td");
            for (name, value) in [
                ("part", "action-cell"),
                ("data-col", &(ncols + index).to_string()),
                ("data-action", action.id.as_str()),
                ("tabindex", "-1"),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: td,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            let button = element(buffer, nodes, Some(td), "button");
            for (name, value) in [
                ("type", "button"),
                ("part", "action"),
                ("tabindex", "-1"),
                ("data-action", action.id.as_str()),
            ] {
                buffer.push(Patch::SetAttribute {
                    node: button,
                    name: name.to_owned(),
                    value: value.to_owned(),
                });
            }
            buffer.push(Patch::SetText {
                node: button,
                text: action.label.clone(),
            });
            action_cells.push((td, button));
        }
        rows.push(GridRowNodes {
            row: tr,
            select,
            select_mark,
            cells,
            actions: action_cells,
        });
    }

    // The empty state (point 68): drawn by the element when a result has no
    // rows. It sits in the viewport, under the header, where the rows would
    // be — and says nothing aloud: the status line already said "No matches",
    // and a second voice would be the doubling phase E (o) made visible.
    let empty = element(buffer, nodes, Some(viewport), "div");
    for (name, value) in [("part", "empty"), ("hidden", "")] {
        buffer.push(Patch::SetAttribute {
            node: empty,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, empty, texts);
    let sentence = element(buffer, nodes, Some(empty), "p");
    buffer.push(Patch::SetAttribute {
        node: sentence,
        name: "part".to_owned(),
        value: "empty-text".to_owned(),
    });
    let reset = element(buffer, nodes, Some(empty), "button");
    for (name, value) in [
        ("type", "button"),
        ("part", "empty-reset"),
        ("data-empty-reset", ""),
    ] {
        buffer.push(Patch::SetAttribute {
            node: reset,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    buffer.push(Patch::SetText {
        node: reset,
        text: texts.empty_reset.clone(),
    });

    GridNodes {
        filter,
        status,
        source,
        edit_hint: hint,
        position,
        viewport,
        tbody,
        table,
        select_all,
        select_all_mark,
        header_cells,
        bands: band_cells,
        action_headers,
        rows,
        pager,
        columns,
        empty,
    }
}

/// Builds the search field (point 67): an ARIA combobox — the text field, a
/// listbox of column suggestions it controls, and the hint that says an input
/// reads as a filter. The listbox is filled by the element as the reader
/// types; `aria-activedescendant` moves through it while the focus stays in the
/// field, as the combobox pattern has it.
fn build_search(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
) {
    let attribute = |buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str| {
        buffer.push(Patch::SetAttribute {
            node,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    };
    let row = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, row, "part", "search");

    let input = element(buffer, nodes, Some(row), "input");
    for (name, value) in [("type", "text"), ("part", "search-input")] {
        attribute(buffer, input, name, value);
    }
    for (name, value) in combobox_attributes("og-search-list") {
        attribute(buffer, input, name, value);
    }
    label_by(
        buffer,
        nodes,
        row,
        input,
        "og-label-search",
        &texts.search_label,
        texts,
    );
    attribute(buffer, input, "placeholder", &texts.search_placeholder);

    let hint = element(buffer, nodes, Some(row), "span");
    attribute(buffer, hint, "part", "search-hint");
    attribute(buffer, hint, "hidden", "");
    set_lang(buffer, hint, texts);
    buffer.push(Patch::SetText {
        node: hint,
        text: texts.search_hint.clone(),
    });

    build_suggestion_list(
        buffer,
        nodes,
        row,
        "og-search-list",
        "og-label-suggestions",
        texts,
    );
}

/// What makes an `<input>` the combobox of a search or expression field: the
/// role, the list it controls, and no help from the browser. Shared by the
/// grid's search field and the pivot's expression field.
pub(crate) fn combobox_attributes(list_id: &str) -> [(&str, &str); 6] {
    [
        ("role", "combobox"),
        ("aria-autocomplete", "list"),
        ("aria-expanded", "false"),
        ("aria-controls", list_id),
        ("autocomplete", "off"),
        ("spellcheck", "false"),
    ]
}

/// The (closed, empty) listbox a combobox controls, with its label; the
/// element fills it as the reader types.
pub(crate) fn build_suggestion_list(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    list_id: &str,
    label_id: &str,
    texts: &GridTexts,
) {
    let list = element(buffer, nodes, Some(parent), "ul");
    for (name, value) in [
        ("part", "search-list"),
        ("role", "listbox"),
        ("id", list_id),
        ("hidden", ""),
    ] {
        buffer.push(Patch::SetAttribute {
            node: list,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    label_by(
        buffer,
        nodes,
        parent,
        list,
        label_id,
        &texts.search_suggestions,
        texts,
    );
}

/// Builds the toolbar and the (empty) chip group (point 65); answers the
/// toolbar's node and its row of buttons, into which the column list's toggle
/// and the density are then put (its panel goes into the toolbar, after the
/// row).
///
/// A labelled `group` of ordinary buttons, **outside** `role="grid"`, like the
/// filter row: `role="toolbar"` would promise arrow-key movement between the
/// controls, and a promise not kept is worse than the plainer role. The chips
/// are filled by the element from the view, because the filters live in the
/// filter row's fields rather than in the grid state.
#[allow(clippy::too_many_arguments)]
fn build_toolbar(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
    search: bool,
    filter_builder: bool,
    has_facets: bool,
    facets_shown: bool,
    edit_toggle: Option<bool>,
) -> (NodeId, NodeId) {
    let attribute = |buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str| {
        buffer.push(Patch::SetAttribute {
            node,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    };
    let bar = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, bar, "part", "toolbar");
    attribute(buffer, bar, "role", "group");
    label_by(
        buffer,
        nodes,
        parent,
        bar,
        "og-label-toolbar",
        &texts.toolbar_group,
        texts,
    );

    if search {
        build_search(buffer, nodes, bar, texts);
    }

    // The buttons in a row of their own, without a part (issue #77): no box on
    // a wide grid, one row that scrolls sideways on a narrow one.
    let row = element(buffer, nodes, Some(bar), "div");
    attribute(buffer, row, "data-toolbar-row", "");
    // Not a stop of its own (issue #157): Firefox makes a scroll container
    // keyboard-focusable, which put an unnamed stop before the first button.
    // Every button is reachable by `Tab` and scrolls into view when focused,
    // so the row has nothing to offer a keyboard.
    attribute(buffer, row, "tabindex", "-1");

    // The two quick doors of the prototype (issue #34): a filter through a
    // small dialog, a grouping level through a menu. Each opens its popup,
    // built when it opens, like the column menu.
    for (key, popup, text) in [
        ("add-filter", "dialog", &texts.add_filter),
        ("add-grouping", "menu", &texts.add_grouping),
    ] {
        let button = element(buffer, nodes, Some(row), "button");
        attribute(buffer, button, "type", "button");
        attribute(buffer, button, "part", key);
        attribute(buffer, button, "data-toolbar", key);
        attribute(buffer, button, "aria-haspopup", popup);
        attribute(buffer, button, "aria-expanded", "false");
        buffer.push(Patch::SetText {
            node: button,
            text: text.clone(),
        });
        set_lang(buffer, button, texts);
    }

    // The builder of the nested filter (issue #324), with `filter-builder`.
    // A modal dialog, so the button has nothing to say about an expanded
    // state — while the dialog is open, nobody reaches the button.
    if filter_builder {
        let builder = element(buffer, nodes, Some(row), "button");
        attribute(buffer, builder, "type", "button");
        attribute(buffer, builder, "part", "filter-builder");
        attribute(buffer, builder, "data-toolbar", "filter-builder");
        attribute(buffer, builder, "aria-haspopup", "dialog");
        buffer.push(Patch::SetText {
            node: builder,
            text: texts.filter_builder.clone(),
        });
        set_lang(buffer, builder, texts);
    }

    let toggle = element(buffer, nodes, Some(row), "button");
    attribute(buffer, toggle, "type", "button");
    attribute(buffer, toggle, "part", "filter-row-toggle");
    attribute(buffer, toggle, "data-toolbar", "filter-row");
    attribute(buffer, toggle, "aria-pressed", "true");
    buffer.push(Patch::SetText {
        node: toggle,
        text: texts.filter_row_toggle.clone(),
    });
    set_lang(buffer, toggle, texts);

    // The facet switch, only where there are facets to show (point 66).
    if has_facets {
        let switch = element(buffer, nodes, Some(row), "button");
        attribute(buffer, switch, "type", "button");
        attribute(buffer, switch, "part", "facets-toggle");
        attribute(buffer, switch, "data-toolbar", "facets");
        attribute(buffer, switch, "aria-pressed", &facets_shown.to_string());
        buffer.push(Patch::SetText {
            node: switch,
            text: texts.facets_toggle.clone(),
        });
        set_lang(buffer, switch, texts);
    }

    // The switch for editing (issue #527): pressed while editing is on, so the
    // lock the page set at first is a button that unlocks.
    if let Some(pressed) = edit_toggle {
        let switch = element(buffer, nodes, Some(row), "button");
        attribute(buffer, switch, "type", "button");
        attribute(buffer, switch, "part", "edit-toggle");
        attribute(buffer, switch, "data-toolbar", "edit");
        attribute(buffer, switch, "aria-pressed", &pressed.to_string());
        buffer.push(Patch::SetText {
            node: switch,
            text: texts.edit_toggle.clone(),
        });
        set_lang(buffer, switch, texts);
    }

    let chips = element(buffer, nodes, Some(parent), "div");
    attribute(buffer, chips, "part", "chips");
    attribute(buffer, chips, "role", "group");
    label_by(
        buffer,
        nodes,
        parent,
        chips,
        "og-label-chips",
        &texts.chips_group,
        texts,
    );
    attribute(buffer, chips, "hidden", "");
    (bar, row)
}

/// The density switch (point 58): three buttons in a labelled group, at the
/// end of the toolbar's row.
fn build_density(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    bar: NodeId,
    texts: &GridTexts,
) {
    let attribute = |buffer: &mut PatchBuffer, node: NodeId, name: &str, value: &str| {
        buffer.push(Patch::SetAttribute {
            node,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    };
    let density = element(buffer, nodes, Some(bar), "div");
    attribute(buffer, density, "part", "density");
    attribute(buffer, density, "role", "group");
    attribute(buffer, density, "aria-label", &texts.density_group);
    set_lang(buffer, density, texts);
    for (name, ..) in DENSITIES {
        let button = element(buffer, nodes, Some(density), "button");
        attribute(buffer, button, "type", "button");
        attribute(buffer, button, "data-density", name);
        attribute(
            buffer,
            button,
            "aria-pressed",
            if *name == "normal" { "true" } else { "false" },
        );
        buffer.push(Patch::SetText {
            node: button,
            text: texts.density(name).to_owned(),
        });
    }
}

/// Builds the column-visibility group (plan point 36).
///
/// One `<input type="checkbox">` with a `<label>` per **declared** column — the
/// hidden ones included, or there would be no way back. The group is empty
/// (and hidden) when the grid has no columns yet.
fn build_columns(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    panel_parent: NodeId,
    declared: &[(String, bool)],
    texts: &GridTexts,
) -> ColumnsNodes {
    // A panel under its button (issue #101), not a permanent list: a grid with
    // twenty columns would otherwise carry twenty checkboxes above its data
    // forever. It stays open while columns are ticked — the one control of the
    // toolbar that takes several choices in a row.
    let toggle = element(buffer, nodes, Some(parent), "button");
    for (name, value) in [
        ("type", "button"),
        ("part", "columns-toggle"),
        ("aria-expanded", "false"),
        ("aria-controls", "og-columns"),
    ] {
        buffer.push(Patch::SetAttribute {
            node: toggle,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    buffer.push(Patch::SetText {
        node: toggle,
        text: texts.columns_group.clone(),
    });
    // The toggle carries the word, so the toggle carries its language — not the
    // container below, whose children are column names (see `set_lang`).
    set_lang(buffer, toggle, texts);

    let container = element(buffer, nodes, Some(panel_parent), "div");
    for (name, value) in [
        ("part", "columns"),
        ("id", "og-columns"),
        ("role", "group"),
        ("popover", "auto"),
    ] {
        buffer.push(Patch::SetAttribute {
            node: container,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    label_by(
        buffer,
        nodes,
        parent,
        container,
        "og-label-columns",
        &texts.columns_group,
        texts,
    );

    let mut boxes = Vec::with_capacity(declared.len());
    for (name, visible) in declared {
        let label = element(buffer, nodes, Some(container), "label");
        buffer.push(Patch::SetAttribute {
            node: label,
            name: "part".to_owned(),
            value: "column-toggle".to_owned(),
        });
        let input = element(buffer, nodes, Some(label), "input");
        for (attribute, value) in [("type", "checkbox"), ("data-column", name.as_str())] {
            buffer.push(Patch::SetAttribute {
                node: input,
                name: attribute.to_owned(),
                value: value.to_owned(),
            });
        }
        if *visible {
            buffer.push(Patch::SetAttribute {
                node: input,
                name: "checked".to_owned(),
                value: String::new(),
            });
        }
        // The column name is the label's text, so it is the accessible name —
        // and it is the page's word, in the page's language, not ours.
        let text = element(buffer, nodes, Some(label), "span");
        buffer.push(Patch::SetText {
            node: text,
            text: texts.column(name).to_owned(),
        });
        boxes.push((input, name.clone()));
    }

    ColumnsNodes {
        toggle,
        container,
        boxes,
    }
}

/// Builds the status line (point 41): the one live region of the grid.
///
/// It is created with the skeleton and never removed, so an announcement is a
/// text change in a region assistive technology already observes — a region that
/// only appears when something goes wrong is announced unreliably. `role`
/// already implies `aria-live="polite"`; the attribute is written out because
/// the status is the contract of this point, not an implementation detail.
/// `data-state` carries the state for `::part(status)` styling.
fn build_status(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
) -> NodeId {
    let status = element(buffer, nodes, Some(parent), "p");
    for (name, value) in [
        ("part", "status"),
        ("role", "status"),
        ("aria-live", "polite"),
        ("data-state", status_state(&GridStatus::Loading)),
    ] {
        buffer.push(Patch::SetAttribute {
            node: status,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, status, texts);
    buffer.push(Patch::SetText {
        node: status,
        text: status_text(texts, &GridStatus::Loading, 0),
    });
    status
}

/// Builds the paging controls (plan point 38).
///
/// Built once and hidden while the grid virtualizes, so switching `page-size`
/// on and off does not rebuild the skeleton. Ordinary `<button>`s in a labelled
/// group **outside** the grid table: the keyboard reaches them with `Tab`, and
/// the grid's own matrix stays exactly as it was.
fn build_pager(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    texts: &GridTexts,
) -> PagerNodes {
    let container = element(buffer, nodes, Some(parent), "div");
    for (name, value) in [("part", "pager"), ("role", "group"), ("hidden", "")] {
        buffer.push(Patch::SetAttribute {
            node: container,
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    set_lang(buffer, container, texts);

    // A glyph to see, the words to hear (issue #75): the buttons show « ‹ › »
    // and are named by the texts, which the container's `lang` covers.
    let button = |buffer: &mut PatchBuffer,
                  nodes: &mut NodeAllocator,
                  part: &str,
                  glyph: &str,
                  label: &str|
     -> NodeId {
        let node = element(buffer, nodes, Some(container), "button");
        for (name, value) in [("type", "button"), ("part", part), ("aria-label", label)] {
            buffer.push(Patch::SetAttribute {
                node,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
        buffer.push(Patch::SetText {
            node,
            text: glyph.to_owned(),
        });
        node
    };

    let first = button(buffer, nodes, "page-first", "\u{ab}", &texts.page_first);
    let previous = button(
        buffer,
        nodes,
        "page-previous",
        "\u{2039}",
        &texts.page_previous,
    );
    let label = element(buffer, nodes, Some(container), "span");
    buffer.push(Patch::SetAttribute {
        node: label,
        name: "part".to_owned(),
        value: "page-label".to_owned(),
    });
    let next = button(buffer, nodes, "page-next", "\u{203a}", &texts.page_next);
    let last = button(buffer, nodes, "page-last", "\u{bb}", &texts.page_last);

    PagerNodes {
        container,
        first,
        previous,
        next,
        last,
        label,
    }
}

/// Builds the type-agnostic filter row: one operator `select` and one value
/// `input` per column, plus a clear button (point 18).
///
/// It sits **outside** the `role="grid"` table (`part="filter"`), so the grid's
/// roving tabindex and keyboard matrix are untouched; the controls are ordinary
/// focusable form elements. Each control is labelled with its column name via
/// `aria-label` (all references stay inside the shadow root, E8/R6).
fn build_filter(
    buffer: &mut PatchBuffer,
    nodes: &mut NodeAllocator,
    parent: NodeId,
    fields: &[Field],
    texts: &GridTexts,
    presentation: &crate::presentation::ColumnStyles,
    case_sensitive: bool,
) -> FilterNodes {
    let container = element(buffer, nodes, Some(parent), "div");
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "part".to_owned(),
        value: "filter".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "data-filter".to_owned(),
        value: String::new(),
    });
    // It scrolls sideways when narrow, so Firefox would make it a tab stop of
    // its own — out of the sequence, like the viewport (`build_grid`).
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "tabindex".to_owned(),
        value: "-1".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: container,
        name: "role".to_owned(),
        value: "group".to_owned(),
    });
    label_by(
        buffer,
        nodes,
        parent,
        container,
        "og-label-filter",
        &texts.filter_group,
        texts,
    );
    // The fields stand in a track inside the row, which is the scroller. A
    // pinned field is `sticky` in the track: WebKit keeps it in place right to
    // left only when it is a child of a box that is wider than the scroller,
    // and not a child of the scroller itself, which is the flex row (#379).
    let track = element(buffer, nodes, Some(container), "div");
    buffer.push(Patch::SetAttribute {
        node: track,
        name: "data-filter-track".to_owned(),
        value: String::new(),
    });

    let mut columns = Vec::with_capacity(fields.len());
    for (col, field) in fields.iter().enumerate() {
        let group = element(buffer, nodes, Some(track), "span");
        buffer.push(Patch::SetAttribute {
            node: group,
            name: "data-filter-field".to_owned(),
            value: String::new(),
        });
        set_style(
            buffer,
            group,
            "display: inline-flex; align-items: center; gap: 0.25rem;",
        );

        // The comparison sits inside the field, as a button (issue #96): one
        // field per column, as wide as the column, with a sensible default
        // per type. The button opens a menu of what the type allows; its name
        // says the column and the comparison, the element keeps it current.
        let operator = element(buffer, nodes, Some(group), "button");
        for (name, value) in [
            ("type", "button".to_owned()),
            ("part", "filter-operator".to_owned()),
            ("data-col", col.to_string()),
            ("aria-haspopup", "menu".to_owned()),
            ("aria-expanded", "false".to_owned()),
            ("aria-label", texts.operator_label(field.name.as_str())),
        ] {
            buffer.push(Patch::SetAttribute {
                node: operator,
                name: name.to_owned(),
                value,
            });
        }
        // Its name is our word with the column's, the one place no `lang` can
        // be right for both (as for the `select` it replaces); ours wins, so a
        // reader hears the comparison in the language it is written in.
        set_lang(buffer, operator, texts);

        let input = element(buffer, nodes, Some(group), "input");
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "type".to_owned(),
            value: "text".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "part".to_owned(),
            value: "filter-value".to_owned(),
        });
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "data-col".to_owned(),
            value: col.to_string(),
        });
        buffer.push(Patch::SetAttribute {
            node: input,
            name: "aria-label".to_owned(),
            value: texts.value_label(field.name.as_str()),
        });
        // A scaled integer column is typed as the scaled number (issue #537):
        // the element reads the field, and writes it, by this attribute.
        let scale = presentation.scale(field.name.as_str());
        if let Some(scale) = scale {
            buffer.push(Patch::SetAttribute {
                node: input,
                name: "data-scale".to_owned(),
                value: scale.to_string(),
            });
        }

        // A boolean column's value is a choice of three (issue #60): no
        // filter, yes, no. A checkbox cannot say "no filter", and its `value`
        // is `on` whether it is ticked or not. Built for every column, because
        // the type only arrives with the first answer; shown for booleans only.
        //
        // A lookup column's value is a choice as well (issue #326): no filter,
        // or one of the labels — the option's `value` is the key, which is
        // what the filter compares and the view holds. The page said so, so
        // it is known here and shown from the start.
        let lookup = presentation.lookup(field.name.as_str());
        let choice = element(buffer, nodes, Some(group), "select");
        for (name, value) in [
            ("part", "filter-value".to_owned()),
            ("data-value-col", col.to_string()),
            ("aria-label", texts.value_label(field.name.as_str())),
        ] {
            buffer.push(Patch::SetAttribute {
                node: choice,
                name: name.to_owned(),
                value,
            });
        }
        buffer.push(Patch::SetAttribute {
            node: if lookup.is_some() { input } else { choice },
            name: "hidden".to_owned(),
            value: String::new(),
        });
        let mut option = |buffer: &mut PatchBuffer, value: &str, text: &str, ours: bool| {
            let option = element(buffer, nodes, Some(choice), "option");
            buffer.push(Patch::SetAttribute {
                node: option,
                name: "value".to_owned(),
                value: value.to_owned(),
            });
            buffer.push(Patch::SetText {
                node: option,
                text: text.to_owned(),
            });
            if ours {
                set_lang(buffer, option, texts);
            }
        };
        match lookup {
            // The labels are the page's words; only *any* is ours.
            Some(lookup) => {
                option(buffer, "", &texts.filter_any, true);
                for (key, label) in lookup.entries() {
                    option(buffer, key, label, false);
                }
            }
            None => {
                set_lang(buffer, choice, texts);
                for (value, text) in [
                    ("", &texts.filter_any),
                    ("true", &texts.boolean_true),
                    ("false", &texts.boolean_false),
                ] {
                    option(buffer, value, text, false);
                }
            }
        }
        columns.push(FilterColumnNodes {
            operator,
            input,
            choice,
            lookup: lookup.is_some(),
            scale,
            case_sensitive: presentation.case_sensitive(field.name.as_str(), case_sensitive),
        });
    }

    let clear = element(buffer, nodes, Some(track), "button");
    buffer.push(Patch::SetAttribute {
        node: clear,
        name: "type".to_owned(),
        value: "button".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: clear,
        name: "part".to_owned(),
        value: "filter-clear".to_owned(),
    });
    buffer.push(Patch::SetAttribute {
        node: clear,
        name: "data-filter-clear".to_owned(),
        value: String::new(),
    });
    buffer.push(Patch::SetText {
        node: clear,
        text: texts.clear.clone(),
    });
    set_lang(buffer, clear, texts);

    FilterNodes {
        container,
        clear,
        columns,
    }
}
