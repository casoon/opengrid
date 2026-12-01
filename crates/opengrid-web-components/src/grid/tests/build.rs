//! Tests: The skeleton `build_grid` creates: parts, bands, header rows, tab order.

use opengrid_types::Value;

use super::super::*;
use super::support::*;

/// The skeleton builds role, counts, header and exactly `pool` hidden rows.
#[test]
fn the_skeleton_counts_rows_and_columns() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: Some("Bestellungen"),
            schema: &schema,
            pool: 3,
            texts: &GridTexts::default(),
            declared: &[],
            presentation: &crate::presentation::ColumnStyles::default(),
            selection: false,
            column_menu: false,
            toolbar: false,
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
            facets: false,
            search: false,
            actions: &[],
            bands: &[],
        },
    );

    assert_eq!(view.pool(), 3);
    assert_eq!(view.header_cells.len(), 2);
    assert_eq!(view.rows[0].cells.len(), 2);
    assert_eq!(view.filter.columns.len(), 2);

    let attributes = |name: &str| -> Vec<String> {
        buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute {
                    name: attr, value, ..
                } if attr == name => Some(value.clone()),
                _ => None,
            })
            .collect()
    };

    // The filter group, the column list, the status line and the pager —
    // both in the footer (issues #33, #75), below the rows in the DOM —
    // and the grid itself carry roles; the status line stays the single
    // polite live region (point 41), and the three groups all sit outside
    // `role="grid"` so the roving tabindex and the keyboard matrix are
    // untouched.
    assert_eq!(
        attributes("role"),
        ["group", "group", "status", "group", "grid"]
    );
    assert_eq!(attributes("aria-live"), ["polite"]);
    // Three accessible names, and each names a different thing: the filter
    // group, the selection column's header (point 61) and the grid itself.
    // Asserted as a set, not by position — the order is where they happen
    // to be built, which is not a promise to anybody.
    // (The filter row adds an operator and a value name per column, so the
    // list is longer than these two.) Asserted as a set, not by position —
    // the order is where they happen to be built, which is not a promise.
    let labels = attributes("aria-label");
    assert!(
        labels.iter().any(|label| label == "Bestellungen"),
        "the grid is not named"
    );
    // The filter group and the column list are named by reference (F9):
    // the name sits in a hidden element that can carry our language.
    assert_eq!(
        attributes("aria-labelledby"),
        ["og-label-filter", "og-label-columns"]
    );
    // Two columns, and no selection column: it is opt-in (point 61).
    assert_eq!(attributes("aria-colcount"), ["2"]);
    // Only the header row carries an index in the skeleton; the pool rows
    // get theirs from `patch_grid`.
    assert_eq!(attributes("aria-rowindex"), ["1"]);
    let parts = attributes("part");
    assert_eq!(&parts[..2], ["layout", "filter"]);
    assert!(parts.iter().any(|part| part == "viewport"));
    assert_eq!(
        parts
            .iter()
            .filter(|part| part.as_str() == "filter-operator")
            .count(),
        2
    );
    // Every header carries both sort marks, not just one somewhere.
    for mark in ["sort-direction", "sort-index"] {
        assert_eq!(
            parts.iter().filter(|part| part.as_str() == mark).count(),
            2,
            "every column needs its own {mark}"
        );
    }
}

/// The exported parts are the theming contract (point 20): a page styles the
/// grid through them, so the skeleton must name every one of them.
#[test]
fn the_skeleton_exports_the_documented_parts() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
            texts: &GridTexts::default(),
            declared: &[],
            presentation: &Default::default(),
            selection: false,
            column_menu: false,
            toolbar: false,
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
            facets: false,
            search: false,
            actions: &[],
            bands: &[],
        },
    );

    let mut parts: Vec<&str> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { name, value, .. } if name == "part" => Some(value.as_str()),
            _ => None,
        })
        .collect();
    parts.sort_unstable();
    parts.dedup();
    assert_eq!(
        parts,
        [
            "cell",
            "columns",
            "columns-toggle",
            "edge-end",
            "edge-start",
            "edit-hint",
            "edit-mark",
            "empty",
            "empty-reset",
            "empty-text",
            "filter",
            "filter-clear",
            "filter-operator",
            "filter-value",
            "footer",
            "header",
            "layout",
            "page-first",
            "page-label",
            "page-last",
            "page-next",
            "page-previous",
            "pager",
            "position",
            "row",
            "scroll-position",
            "sort-direction",
            "sort-index",
            "source",
            "status",
            "viewport",
        ]
    );
}

/// Every scroller is out of the tab sequence. Firefox makes a scroll
/// container a tab stop of its own even with focusable children, and CI
/// runs Chromium, which does not — so this is where it has to hold.
#[test]
fn no_scroller_is_a_tab_stop() {
    let schema = initial_schema(&["customer".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
            texts: &GridTexts::default(),
            declared: &[],
            presentation: &Default::default(),
            selection: false,
            column_menu: false,
            toolbar: false,
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
            facets: true,
            search: false,
            actions: &[],
            bands: &[],
        },
    );
    let attribute = |node: NodeId, wanted: &str| {
        buffer.patches().iter().find_map(|patch| match patch {
            Patch::SetAttribute {
                node: at,
                name,
                value,
            } if *at == node && name == wanted => Some(value.clone()),
            _ => None,
        })
    };
    for part in ["filter", "facets", "viewport"] {
        let node = buffer
            .patches()
            .iter()
            .find_map(|patch| match patch {
                Patch::SetAttribute { node, name, value } if name == "part" && value == part => {
                    Some(*node)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("the skeleton has part={part}"));
        assert_eq!(attribute(node, "tabindex").as_deref(), Some("-1"), "{part}");
    }
}

/// No `<style>` element in the skeleton: a page whose `style-src` lacks
/// 'unsafe-inline' refuses it, and the grid would draw without its look.
/// The sheet is [`grid_css`], adopted by the element.
#[test]
fn the_skeleton_writes_no_style_element() {
    let schema = initial_schema(&["customer".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
            texts: &GridTexts::default(),
            declared: &[],
            presentation: &Default::default(),
            selection: true,
            column_menu: true,
            toolbar: true,
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
            facets: true,
            search: true,
            actions: &[],
            bands: &[],
        },
    );
    assert!(!buffer.patches().iter().any(|patch| matches!(
        patch,
        Patch::CreateElement { tag, .. } if tag == "style"
    )));
    assert!(grid_css().contains(":host"));
}

/// Without the attribute nothing of the selection column exists — no cell,
/// no header, and no place on the keyboard axis. It is opt-in for the same
/// reason the filter row and the column menu are: a grid that is read
/// rather than worked with should not carry a control that does nothing
/// for it, and a reader should not be told there is a column there.
#[test]
fn the_selection_column_is_opt_in() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let build = |selection: bool| {
        let mut nodes = NodeAllocator::new();
        let mut buffer = PatchBuffer::new();
        build_grid(
            &mut buffer,
            &mut nodes,
            &GridSkeleton {
                label: None,
                schema: &schema,
                pool: 1,
                texts: &GridTexts::default(),
                declared: &[],
                presentation: &Default::default(),
                selection,
                column_menu: false,
                toolbar: false,
                filter_builder: false,
                case_sensitive: false,
                edit_toggle: None,
                facets: false,
                search: false,
                actions: &[],
                bands: &[],
            },
        );
        buffer
    };

    let value_of = |buffer: &PatchBuffer, wanted: &str| -> Vec<String> {
        buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { name, value, .. } if name == wanted => Some(value.clone()),
                _ => None,
            })
            .collect()
    };

    let without = build(false);
    assert_eq!(value_of(&without, "aria-colcount"), ["2"]);
    assert!(value_of(&without, "data-select").is_empty());
    assert!(!value_of(&without, "role").iter().any(|r| r == "checkbox"));

    let with = build(true);
    assert_eq!(value_of(&with, "aria-colcount"), ["3"]);
    assert_eq!(value_of(&with, "data-select"), ["all", "row"]);
    assert!(value_of(&with, "role").iter().any(|r| r == "checkbox"));
}

/// `id`, the band `Address` over `street` and `city`, `amount` — with the
/// selection column and one action column, or bare.
fn banded_skeleton(bands: &[(String, usize, usize)]) -> (GridNodes, PatchBuffer) {
    let schema = initial_schema(&["id", "street", "city", "amount"].map(str::to_owned));
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 2,
            texts: &GridTexts::default(),
            declared: &[],
            presentation: &Default::default(),
            selection: true,
            column_menu: false,
            toolbar: false,
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
            facets: false,
            search: false,
            actions: &[Action {
                id: "open".to_owned(),
                label: "Open".to_owned(),
            }],
            bands,
        },
    );
    (view, buffer)
}

fn attribute_of(buffer: &PatchBuffer, node: NodeId, wanted: &str) -> Option<String> {
    buffer.patches().iter().rev().find_map(|patch| match patch {
        Patch::SetAttribute {
            node: at,
            name,
            value,
        } if *at == node && name == wanted => Some(value.clone()),
        _ => None,
    })
}

fn children_of(buffer: &PatchBuffer, node: NodeId) -> Vec<NodeId> {
    buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::AppendChild { parent, child } if *parent == node => Some(*child),
            _ => None,
        })
        .collect()
}

/// Column bands (issue #319): the bands in a first header row, each across
/// its columns as the header of that group; the columns of a band in the
/// second row, every other header across both. Each header cell says its
/// column, and a data cell under a band names its band and its column.
#[test]
fn a_banded_header_has_two_rows() {
    let (view, buffer) = banded_skeleton(&[("Address".to_owned(), 1, 2)]);
    let attribute = |node: NodeId, wanted: &str| attribute_of(&buffer, node, wanted);
    let tags = |wanted: &str| {
        buffer
            .patches()
            .iter()
            .filter(|patch| matches!(patch, Patch::CreateElement { tag, .. } if tag == wanted))
            .count()
    };

    assert_eq!(attribute(view.table, "data-bands").as_deref(), Some(""));
    // One `<col>` per column of the table: selection, four, one action.
    assert_eq!((tags("colgroup"), tags("col")), (1, 6));
    assert_eq!(attribute(view.table, "aria-colcount").as_deref(), Some("6"));

    assert_eq!(view.bands.len(), 1);
    let band = &view.bands[0];
    assert_eq!((band.first, band.count), (1, 2));
    for (name, value) in [
        ("part", "band"),
        ("scope", "colgroup"),
        ("colspan", "2"),
        ("id", "og-band-1"),
        ("data-band", "1 2"),
        ("aria-colindex", "3"),
        ("tabindex", "-1"),
    ] {
        assert_eq!(attribute(band.cell, name).as_deref(), Some(value), "{name}");
    }
    assert_eq!(attribute(band.cell, "data-col"), None);

    // The two rows, in the order they are read.
    let header = |col: usize| view.header_cells[col].cell;
    let select_all = view.select_all.expect("the selection header");
    let upper = children_parent(&buffer, select_all).expect("the upper row");
    let lower = children_parent(&buffer, header(1)).expect("the lower row");
    assert_eq!(attribute(upper, "aria-rowindex").as_deref(), Some("1"));
    assert_eq!(attribute(lower, "aria-rowindex").as_deref(), Some("2"));
    assert_eq!(
        children_of(&buffer, upper),
        [
            select_all,
            header(0),
            band.cell,
            header(3),
            view.action_headers[0]
        ]
    );
    assert_eq!(children_of(&buffer, lower), [header(1), header(2)]);

    // A header that is not under a band spans both rows.
    for (cell, colindex) in [
        (select_all, "1"),
        (header(0), "2"),
        (header(3), "5"),
        (view.action_headers[0], "6"),
    ] {
        assert_eq!(attribute(cell, "rowspan").as_deref(), Some("2"));
        assert_eq!(attribute(cell, "aria-colindex").as_deref(), Some(colindex));
    }
    for (col, id, colindex) in [(1, "og-col-1", "3"), (2, "og-col-2", "4")] {
        assert_eq!(attribute(header(col), "rowspan"), None);
        assert_eq!(attribute(header(col), "scope").as_deref(), Some("col"));
        assert_eq!(attribute(header(col), "id").as_deref(), Some(id));
        assert_eq!(
            attribute(header(col), "aria-colindex").as_deref(),
            Some(colindex)
        );
    }

    // The band is part of what a cell's header says.
    for row in &view.rows {
        assert_eq!(attribute(row.cells[0], "headers"), None);
        assert_eq!(
            attribute(row.cells[1], "headers").as_deref(),
            Some("og-band-1 og-col-1")
        );
        assert_eq!(
            attribute(row.cells[2], "headers").as_deref(),
            Some("og-band-1 og-col-2")
        );
        assert_eq!(attribute(row.cells[3], "headers"), None);
    }
}

/// The row a header cell was put into.
fn children_parent(buffer: &PatchBuffer, node: NodeId) -> Option<NodeId> {
    buffer.patches().iter().find_map(|patch| match patch {
        Patch::AppendChild { parent, child } if *child == node => Some(*parent),
        _ => None,
    })
}

/// Without a band the header is the one row it always was: no `<col>`, no
/// span, no `aria-colindex`, no `headers`.
#[test]
fn a_header_without_bands_is_one_row() {
    let (view, buffer) = banded_skeleton(&[]);
    assert!(view.bands.is_empty());
    assert_eq!(view.header_rows(), 1);
    for patch in buffer.patches() {
        match patch {
            Patch::CreateElement { tag, .. } => {
                assert!(tag != "col" && tag != "colgroup", "{tag}");
            }
            Patch::SetAttribute { name, .. } => assert!(
                ![
                    "rowspan",
                    "colspan",
                    "aria-colindex",
                    "headers",
                    "data-bands",
                    "data-band"
                ]
                .contains(&name.as_str()),
                "{name}"
            ),
            _ => {}
        }
    }
}

/// Two header rows count: `aria-rowcount` and every `aria-rowindex` are
/// one more than under a one-row header, and the band's cell takes the
/// roving tabindex from any of its columns.
#[test]
fn the_rows_count_both_header_rows() {
    let state = {
        let schema = initial_schema(&["id", "street", "city", "amount"].map(str::to_owned));
        let mut state = GridState::new(schema.clone());
        state.set_window(Window::new(0, 2));
        state.apply_result(QueryResult::new(
            schema,
            vec![
                vec![Value::Utf8("1".to_owned())],
                vec![Value::Utf8("Main St".to_owned())],
                vec![Value::Utf8("Bonn".to_owned())],
                vec![Value::Utf8("5".to_owned())],
            ],
            1,
        ));
        state
    };
    let frame = |bands: &[(String, usize, usize)], active: ActiveCell| {
        let (view, _) = banded_skeleton(bands);
        let slots = assign_pool(&[None, None], None, &window_rows(0, 1, 2), 2, 1);
        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &slots,
            active,
            &[],
            None,
            DEFAULT_ROW_HEIGHT,
            &GridTexts::default(),
            &crate::formats::Plain,
            Paging::whole(state.total_count()),
            None,
            None,
            None,
            &[],
        );
        (view, buffer)
    };
    let banded = [("Address".to_owned(), 1, 2)];

    let (view, buffer) = frame(&banded, ActiveCell::Band { col: 2 });
    assert_eq!(view.header_rows(), 2);
    assert_eq!(
        attribute_of(&buffer, view.table, "aria-rowcount").as_deref(),
        Some("3")
    );
    assert_eq!(
        attribute_of(&buffer, view.rows[0].row, "aria-rowindex").as_deref(),
        Some("3")
    );
    assert_eq!(
        attribute_of(&buffer, view.bands[0].cell, "tabindex").as_deref(),
        Some("0")
    );
    for header in &view.header_cells {
        assert_eq!(
            attribute_of(&buffer, header.cell, "tabindex").as_deref(),
            Some("-1")
        );
    }

    let (view, buffer) = frame(&banded, ActiveCell::Header { col: 2 });
    assert_eq!(
        attribute_of(&buffer, view.bands[0].cell, "tabindex").as_deref(),
        Some("-1")
    );
    assert_eq!(
        attribute_of(&buffer, view.header_cells[2].cell, "tabindex").as_deref(),
        Some("0")
    );

    let (view, buffer) = frame(&[], ActiveCell::Header { col: 0 });
    assert_eq!(
        attribute_of(&buffer, view.table, "aria-rowcount").as_deref(),
        Some("2")
    );
    assert_eq!(
        attribute_of(&buffer, view.rows[0].row, "aria-rowindex").as_deref(),
        Some("2")
    );
}
