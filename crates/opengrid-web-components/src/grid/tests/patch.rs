//! Tests: What a frame patches: rows, sort marks, sizer, language, summaries.

use super::super::*;
use super::support::*;

#[test]
fn a_selection_is_named_as_runs_of_adjacent_rows() {
    use super::super::selection_ranges;
    assert_eq!(selection_ranges(&[]), []);
    assert_eq!(selection_ranges(&[7]), [(7, 7)]);
    assert_eq!(
        selection_ranges(&[0, 1, 2, 4, 6, 7]),
        [(0, 2), (4, 4), (6, 7)]
    );
    let all: Vec<u64> = (0..100_000).collect();
    assert_eq!(selection_ranges(&all), [(0, 99_999)]);
}

/// A tree's node with children shows its own value and its subtree's
/// summary, and says both; a leaf shows its own (T7, #165).
#[test]
fn a_node_with_children_shows_its_subtree_summary() {
    use crate::presentation::Summary;
    use crate::tree::{Level, Tree};
    use opengrid_query::AggregateFn;
    let fields = vec![
        opengrid_types::Field::new(
            opengrid_types::FieldName::new("name").unwrap(),
            opengrid_types::DataType::Utf8,
        ),
        opengrid_types::Field::new(
            opengrid_types::FieldName::new("revenue").unwrap(),
            opengrid_types::DataType::Int64,
        ),
    ];
    let mut tree = Tree::new("id", "parent_id");
    tree.set_aggregates(vec![("revenue".to_owned(), Summary::Fn(AggregateFn::Sum))]);
    tree.set_level(
        None,
        Level {
            rows: vec![vec![opengrid_types::Value::Utf8("Sales".to_owned())]; 3],
            keys: vec![1.into(), 7.into(), 9.into()],
            children: vec![2, 1, 0],
            matched: vec![true; 3],
            aggregates: vec![
                vec![opengrid_types::Value::Int64(1450)],
                vec![opengrid_types::Value::Null],
                vec![opengrid_types::Value::Int64(7)],
            ],
        },
        10,
        1,
    );
    let texts = GridTexts::default();
    let plain = crate::formats::Plain;
    assert_eq!(
        subtree_cell(&tree, 0, 1, &fields, "120", &texts, &plain),
        Some((
            "120 \u{00B7} \u{03A3} 1450".to_owned(),
            "120 \u{00B7} \u{03A3} 1450, Sum of the subtree".to_owned()
        ))
    );
    // NULL over the subtree (S11): the own value, and the word for none.
    assert_eq!(
        subtree_cell(&tree, 1, 1, &fields, "10", &texts, &plain),
        Some((
            "10".to_owned(),
            "10 \u{00B7} \u{03A3} (no value), Sum of the subtree".to_owned()
        ))
    );
    // No value of its own: only the summary is said.
    assert_eq!(
        subtree_cell(&tree, 0, 1, &fields, "", &texts, &plain),
        Some((
            "\u{03A3} 1450".to_owned(),
            "\u{03A3} 1450, Sum of the subtree".to_owned()
        ))
    );
    assert_eq!(
        subtree_cell(&tree, 2, 1, &fields, "7", &texts, &plain),
        None,
        "a leaf"
    );
    assert_eq!(
        subtree_cell(&tree, 0, 0, &fields, "Sales", &texts, &plain),
        None,
        "no summary"
    );
}

/// Patching the pool recycles the existing rows: counts, rowindexes and
/// exactly one `tabindex=0`.
#[test]
fn patching_recycles_the_pool() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: Some("Bestellungen"),
            schema: &schema,
            pool: 4,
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
    let state = state_with(&["Gamma", "Alpha"], 5, 0, 4);
    let slots = assign_pool(&[None; 4], None, &window_rows(0, 5, 4), 4, 5);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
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

    assert_eq!(attributes("aria-rowcount"), ["6"]);
    // The header row (1) is set in the skeleton; this frame patches the four
    // data rows 0..4 → 2..5.
    assert_eq!(attributes("aria-rowindex"), ["2", "3", "4", "5"]);
    // Exactly one tabindex 0: the active header cell.
    let tabindexes = attributes("tabindex");
    assert_eq!(
        tabindexes
            .iter()
            .filter(|value| value.as_str() == "0")
            .count(),
        1
    );
}

/// The sorted column is the only one with a non-`none` `aria-sort`.
#[test]
fn only_the_sorted_header_carries_aria_sort() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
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
    let state = state_with(&["Gamma"], 1, 0, 1);
    let slots = assign_pool(&[None], None, &window_rows(0, 1, 1), 1, 1);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Data(CellRef::new(0, 1)),
        &[("qty".to_owned(), "asc")],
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
    let sorts: Vec<&str> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { name, value, .. } if name == "aria-sort" => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sorts, ["none", "ascending"]);
}

/// Multi-sort marks each key with its direction and shows its order index.
#[test]
fn a_multi_sort_shows_each_key_with_its_order() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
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
    let state = state_with(&["Gamma"], 1, 0, 1);
    let slots = assign_pool(&[None], None, &window_rows(0, 1, 1), 1, 1);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
        &[("customer".to_owned(), "asc"), ("qty".to_owned(), "desc")],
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

    let aria: Vec<&str> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { name, value, .. } if name == "aria-sort" => Some(value.as_str()),
            _ => None,
        })
        .collect();
    // One header at a time (ARIA 1.2): the second key shows in the marks.
    assert_eq!(aria, ["ascending", "none"]);

    let text_of = |node: NodeId| -> String {
        buffer
            .patches()
            .iter()
            .find_map(|patch| match patch {
                Patch::SetText {
                    node: current,
                    text,
                } if *current == node => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default()
    };
    assert_eq!(text_of(view.header_cells[0].index), "1");
    assert_eq!(text_of(view.header_cells[1].index), "2");
    assert_eq!(text_of(view.status), "1 match");
}

/// Only the component's own texts claim a language — the data must keep the
/// page's (point 48).
#[test]
fn only_the_texts_carry_a_language() {
    let schema = initial_schema(&["customer".to_owned()]);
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

    let tagged: Vec<NodeId> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { node, name, .. } if name == "lang" => Some(*node),
            _ => None,
        })
        .collect();
    // Tagged: every node whose whole subtree is our own wording — the
    // status line, the pager (it writes words too, point 38), the
    // disclosure's toggle, each operator button (its name says our word
    // for the comparison, issue #96) and each boolean choice (its options
    // are our words) and the clear button.
    // And the empty state of point 68: its sentence and its button are
    // ours, and it holds no data of the page's.
    let mut expected = vec![
        view.status,
        view.source,
        view.edit_hint,
        view.position,
        view.columns.toggle,
        view.pager.container,
        view.empty,
    ];
    expected.push(view.filter.clear);
    for column in &view.filter.columns {
        expected.push(column.operator);
        // A boolean's choice — any, yes, no — is our words too (#60).
        expected.push(column.choice);
    }
    // And the hidden names of the two containers below (F9): the name is
    // ours even where the container's contents are not.
    for id in ["og-label-filter", "og-label-columns"] {
        let label = buffer
            .patches()
            .iter()
            .find_map(|patch| match patch {
                Patch::SetAttribute { node, name, value } if name == "id" && value == id => {
                    Some(*node)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{id} names its container"));
        expected.push(label);
    }
    for node in &expected {
        assert!(tagged.contains(node), "{node:?} should carry the language");
    }

    // Never tagged: the two containers that hold column names. `lang` is
    // inherited, so tagging either would declare the page's own words
    // English — `part="filter"` counts because the disclosure sits inside
    // it (point 37).
    for node in [
        view.filter.container,
        view.columns.container,
        view.table,
        view.tbody,
    ] {
        assert!(
            !tagged.contains(&node),
            "{node:?} holds the page's data and must not claim a language"
        );
    }
    assert_eq!(tagged.len(), expected.len());

    // No language at all when the texts do not claim one.
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let silent = GridTexts {
        lang: String::new(),
        ..GridTexts::default()
    };
    build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 2,
            texts: &silent,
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
    assert!(
        !buffer
            .patches()
            .iter()
            .any(|patch| matches!(patch, Patch::SetAttribute { name, .. } if name == "lang"))
    );
}

/// The direction is visible, not only in `aria-sort` (point 49) — and both
/// come from the same key, so they cannot disagree.
#[test]
fn the_header_shows_its_sort_direction() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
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
    let state = state_with(&["Gamma"], 1, 0, 1);

    let glyphs = |sorts: &[(String, &str)]| -> Vec<String> {
        let mut buffer = PatchBuffer::new();
        patch_grid(
            &mut buffer,
            &view,
            &state,
            &[Some(0)],
            ActiveCell::Header { col: 0 },
            sorts,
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
        view.header_cells
            .iter()
            .map(|header| {
                buffer
                    .patches()
                    .iter()
                    .find_map(|patch| match patch {
                        Patch::SetText { node, text } if *node == header.direction => {
                            Some(text.clone())
                        }
                        _ => None,
                    })
                    .expect("every header's direction is written on every frame")
            })
            .collect()
    };

    assert_eq!(glyphs(&[]), ["", ""]);
    assert_eq!(
        glyphs(&[("customer".to_owned(), "asc")]),
        [ASCENDING_GLYPH, ""]
    );
    assert_eq!(
        glyphs(&[("qty".to_owned(), "desc")]),
        ["", DESCENDING_GLYPH]
    );
    // Multi-sort: every key shows its own direction.
    assert_eq!(
        glyphs(&[("customer".to_owned(), "desc"), ("qty".to_owned(), "asc")]),
        [DESCENDING_GLYPH, ASCENDING_GLYPH]
    );
}

/// A range reads "from – to" in the column's format, once when both ends
/// are the same, and not at all over nothing (F7, S11).
#[test]
fn a_range_reads_from_to() {
    use crate::presentation::Summary;
    use opengrid_types::Value;
    let range =
        |values: &[Value]| aggregate_text(Summary::Range, 0, values, &crate::formats::Plain);
    assert_eq!(range(&[Value::Int64(1), Value::Int64(9)]), "1 \u{2013} 9");
    assert_eq!(range(&[Value::Int64(4), Value::Int64(4)]), "4");
    assert_eq!(range(&[Value::Null, Value::Null]), "");
    assert_eq!(
        aggregate_text(
            Summary::Fn(opengrid_query::AggregateFn::Count),
            0,
            &[Value::Int64(3)],
            &crate::formats::Plain
        ),
        "3"
    );
}

/// A single sort leaves the header's order index empty.
#[test]
fn a_single_sort_hides_the_order_index() {
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 1,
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
    let state = state_with(&["Gamma"], 1, 0, 1);
    let slots = assign_pool(&[None], None, &window_rows(0, 1, 1), 1, 1);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
        &[("customer".to_owned(), "asc")],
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
    let indexes: Vec<&str> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetText { node, text } if *node == view.header_cells[0].index => {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(indexes, [""]);
}

/// The sizer height is `total_count * row_height`.
#[test]
fn the_sizer_reflects_the_total_count() {
    let schema = initial_schema(&["customer".to_owned()]);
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
    let state = state_with(&["Gamma", "Alpha"], 5, 0, 2);
    let slots = assign_pool(&[None, None], None, &window_rows(0, 5, 2), 2, 5);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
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
    assert!(buffer.patches().iter().any(|patch| matches!(
        patch,
        Patch::SetAttribute { node, name, value }
            if *node == view.tbody && name == "style"
                && *value == format!("position: relative; height: {}px;", 5 * DEFAULT_ROW_HEIGHT)
    )));
}

/// Issue #318: with a panel open under row 0, the sizer and `aria-rowcount`
/// count it, and the row below sits lower and one `aria-rowindex` later.
#[test]
fn an_open_panel_is_counted_by_the_sizer_the_places_and_the_indexes() {
    let schema = initial_schema(&["customer".to_owned()]);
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
    let state = state_with(&["Gamma", "Alpha"], 2, 0, 2);
    let slots = assign_pool(&[None, None], None, &window_rows(0, 2, 2), 2, 2);
    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
        &[],
        None,
        DEFAULT_ROW_HEIGHT,
        &GridTexts::default(),
        &crate::formats::Plain,
        Paging::whole(state.total_count()),
        None,
        None,
        None,
        &[(0, 100)],
    );
    let attribute = |node: NodeId, wanted: &str| {
        buffer.patches().iter().rev().find_map(|patch| match patch {
            Patch::SetAttribute {
                node: n,
                name,
                value,
            } if *n == node && name == wanted => Some(value.clone()),
            _ => None,
        })
    };
    assert_eq!(
        attribute(view.tbody, "style").as_deref(),
        Some(
            format!(
                "position: relative; height: {}px;",
                2 * DEFAULT_ROW_HEIGHT + 100
            )
            .as_str()
        )
    );
    assert_eq!(attribute(view.table, "aria-rowcount").as_deref(), Some("4"));
    // Row 0 stays; row 1 is one row and the panel lower, one index later.
    assert_eq!(
        attribute(view.rows[0].row, "aria-rowindex").as_deref(),
        Some("2")
    );
    assert_eq!(
        attribute(view.rows[1].row, "aria-rowindex").as_deref(),
        Some("4")
    );
    assert_eq!(
        attribute(view.rows[1].row, "style"),
        Some(format!(
            "transform: translateY({}px);",
            DEFAULT_ROW_HEIGHT + 100
        ))
    );
}

/// Past the limit the sizer stops at it and the rows sit by the shift, while
/// `aria-rowindex` and `aria-rowcount` stay logical (issue #284).
#[test]
fn a_capped_sizer_keeps_logical_row_indexes() {
    let schema = initial_schema(&["customer".to_owned()]);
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
    let total = 3_000_000;
    let state = state_with(&["Gamma", "Alpha"], total, total - 2, 2);
    let slots = assign_pool(
        &[None, None],
        None,
        &window_rows(total - 2, total, 2),
        2,
        total,
    );
    let shift = squeezed_px(total, 32);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
        &[],
        None,
        32,
        &GridTexts::default(),
        &crate::formats::Plain,
        Paging::whole(state.total_count()).shifted(shift),
        None,
        None,
        None,
        &[],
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
    assert_eq!(
        attribute(view.tbody, "style").as_deref(),
        Some("position: relative; height: 10000000px;")
    );
    assert_eq!(
        attribute(view.table, "aria-rowcount").as_deref(),
        Some("3000001")
    );
    assert_eq!(
        attribute(view.rows[0].row, "aria-rowindex").as_deref(),
        Some("3000000")
    );
    assert_eq!(
        attribute(view.rows[1].row, "aria-rowindex").as_deref(),
        Some("3000001")
    );
    // The last row sits in the last slot of the sizer.
    assert_eq!(
        attribute(view.rows[1].row, "style").as_deref(),
        Some("transform: translateY(9999968px);")
    );
    assert_eq!(
        attribute(view.rows[0].row, "style").as_deref(),
        Some("transform: translateY(9999936px);")
    );
}

/// A non-default row height drives both the sizer and the row offsets.
#[test]
fn a_custom_row_height_rescales_the_sizer_and_the_rows() {
    let schema = initial_schema(&["customer".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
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
    let state = state_with(&["Gamma", "Alpha"], 5, 0, 3);
    let slots = assign_pool(&[None, None, None], None, &window_rows(0, 5, 3), 3, 5);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
        &[],
        None,
        48,
        &GridTexts::default(),
        &crate::formats::Plain,
        Paging::whole(state.total_count()),
        None,
        None,
        None,
        &[],
    );

    // The sizer is `total * 48`, not `total * 32`.
    assert!(buffer.patches().iter().any(|patch| matches!(
        patch,
        Patch::SetAttribute { node, name, value }
            if *node == view.tbody && name == "style" && value == "position: relative; height: 240px;"
    )));
    // Row 2 sits at `2 * 48`.
    assert!(buffer.patches().iter().any(|patch| matches!(
        patch,
        Patch::SetAttribute { node, name, value }
            if *node == view.rows[2].row && name == "style" && value == "transform: translateY(96px);"
    )));
}

/// The pinned slot is not patched, so the focused node keeps its `data-row`.
#[test]
fn the_pinned_slot_is_left_untouched() {
    let schema = initial_schema(&["customer".to_owned()]);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let view = build_grid(
        &mut buffer,
        &mut nodes,
        &GridSkeleton {
            label: None,
            schema: &schema,
            pool: 4,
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
    // Slot 3 holds the focused row 6; the window scrolled to rows 20..24.
    let old = [Some(20), Some(21), Some(22), Some(6)];
    let focus = Some(6);
    let rows = window_rows(20, 100, 4);
    let slots = assign_pool(&old, focus, &rows, 4, 100);
    let pinned = old.iter().position(|slot| *slot == focus);

    let mut buffer = PatchBuffer::new();
    patch_grid(
        &mut buffer,
        &view,
        &state_with(&[], 100, 20, 4),
        &slots,
        ActiveCell::Data(CellRef::new(6, 0)),
        &[],
        pinned,
        DEFAULT_ROW_HEIGHT,
        &GridTexts::default(),
        &crate::formats::Plain,
        Paging::whole(100),
        None,
        None,
        None,
        &[],
    );

    let pinned_row = view.rows[3].row;
    // Its identity and position must not move — that is what keeps the
    // browser's focus where it is. Since point 35 its **selection** does
    // follow: `aria-selected` touches neither, and without it, selecting
    // the row you are standing on would show nothing. So does whether it is
    // muted (issue #534): a marker, a part and a description, no identity.
    let touched: Vec<&str> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { node, name, .. } if *node == pinned_row => Some(name.as_str()),
            Patch::RemoveAttribute { node, name } if *node == pinned_row => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        touched,
        [
            "aria-selected",
            "data-selected",
            "part",
            "data-muted",
            "aria-describedby"
        ],
        "only the selection and the muted state may be written to the pinned row"
    );
    assert!(
        !buffer.patches().iter().any(|patch| matches!(
            patch,
            Patch::SetText { node, .. } if *node == pinned_row
        )),
        "the pinned row keeps its text"
    );
    assert!(slots.contains(&focus));
}

/// **No frame ever patches the shadow root itself.**
///
/// [`NodeId::ROOT`] is a legal node, so a `SetText` aimed at it replaces
/// every child the skeleton built — the whole grid disappears, in silence,
/// and every DOM test times out waiting for a row. That is what an
/// `Option`-shaped node was used as a sentinel for, once. This test is the
/// wall that keeps it from happening again: the portable patch tests cannot
/// see the consequence, because destroying a subtree is a DOM semantic and
/// they hold no DOM.
#[test]
fn no_frame_writes_to_the_shadow_root() {
    for selection in [false, true] {
        let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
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

        let mut state = GridState::new(schema);
        state.set_window(Window::new(0, 2));
        let mut frame = PatchBuffer::new();
        patch_grid(
            &mut frame,
            &view,
            &state,
            &[Some(0), Some(1)],
            ActiveCell::Header { col: 0 },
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

        for patch in frame.patches() {
            let node = match patch {
                Patch::SetAttribute { node, .. }
                | Patch::RemoveAttribute { node, .. }
                | Patch::SetText { node, .. } => Some(*node),
                _ => None,
            };
            assert_ne!(
                node,
                Some(NodeId::ROOT),
                "selection={selection}: a frame patched the shadow root ({patch:?})"
            );
        }
    }
}
