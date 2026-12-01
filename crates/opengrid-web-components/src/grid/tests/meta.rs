//! Tests: What the grid reads from attributes and results: columns, sizes, operators, status, result types.

use opengrid_types::Value;

use super::super::*;
use super::support::*;

/// The columns attribute is the table's trimmed list.
#[test]
fn columns_attribute_is_a_trimmed_list() {
    assert_eq!(
        parse_columns(Some(" a , b ,,")),
        ["a".to_owned(), "b".to_owned()]
    );
}

/// The pool size falls back to the default on a missing, broken or zero value.
#[test]
fn pool_size_falls_back_to_the_default() {
    assert_eq!(parse_window_size(None), 40);
    assert_eq!(parse_window_size(Some(" 25 ")), 25);
    assert_eq!(parse_window_size(Some("0")), 40);
    assert_eq!(parse_window_size(Some("nope")), 40);
}

/// The row height accepts `<number>px` and falls back on anything else.
#[test]
fn row_height_parses_pixels_and_falls_back() {
    assert_eq!(parse_row_height("48px"), 48);
    assert_eq!(parse_row_height(" 20px "), 20);
    assert_eq!(parse_row_height("48"), DEFAULT_ROW_HEIGHT);
    assert_eq!(parse_row_height("48em"), DEFAULT_ROW_HEIGHT);
    assert_eq!(parse_row_height("0px"), DEFAULT_ROW_HEIGHT);
    assert_eq!(parse_row_height("-4px"), DEFAULT_ROW_HEIGHT);
    assert_eq!(parse_row_height("NaNpx"), DEFAULT_ROW_HEIGHT);
    assert_eq!(parse_row_height("40.5px"), 41);
    assert_eq!(parse_row_height("40.0px"), 40);
    assert_eq!(parse_row_height(""), DEFAULT_ROW_HEIGHT);
}

/// Which operators a column offers, and which value input it gets.
#[test]
fn a_column_offers_the_operators_that_fit_it() {
    // Substring tests belong to text alone.
    assert!(operators_for(DataType::Utf8, true, false).contains(&"contains"));
    assert!(!operators_for(DataType::Int64, true, false).contains(&"contains"));

    // A boolean has two values and no useful order.
    let flags = operators_for(DataType::Bool, true, false);
    assert!(flags.contains(&"eq") && !flags.contains(&"gt"));

    // The null tests need a column that can be null.
    assert!(operators_for(DataType::Int64, true, false).contains(&"is_null"));
    assert!(!operators_for(DataType::Int64, false, false).contains(&"is_null"));

    // Every operator offered is one the filter row knows.
    for data_type in [
        DataType::Utf8,
        DataType::Int64,
        DataType::Bool,
        DataType::Date,
    ] {
        for op in operators_for(data_type, true, false) {
            assert!(FILTER_OPERATORS.contains(&op), "{op}");
            assert!(FilterOp::parse(op).is_some(), "{op}");
        }
    }

    assert_eq!(input_type(DataType::Date), "date");
    assert_eq!(input_type(DataType::Bool), "checkbox");
    assert_eq!(input_type(DataType::Int64), "number");
    assert_eq!(input_type(DataType::Utf8), "text");
    // A decimal input must accept its own scale, or the browser rounds it
    // away before anyone sees it.
    assert_eq!(
        input_step(DataType::decimal(12, 2).unwrap()).as_deref(),
        Some("0.01")
    );
    assert_eq!(input_step(DataType::Int64).as_deref(), Some("1"));
    assert_eq!(input_step(DataType::Utf8), None);
}

/// A text column's operator list starts with the form a new filter takes
/// (issue #625): the one that ignores case, unless the column is case
/// sensitive. Both forms are offered either way; only the order differs.
#[test]
fn the_first_text_operator_is_the_default_and_follows_the_case_option() {
    assert_eq!(
        operators_for(DataType::Utf8, false, false)[..4],
        ["icontains", "istarts_with", "contains", "starts_with"]
    );
    assert_eq!(
        operators_for(DataType::Utf8, false, true)[..4],
        ["contains", "starts_with", "icontains", "istarts_with"]
    );
    // Nothing else changes with it: a number has no substring test to order.
    assert_eq!(
        operators_for(DataType::Int64, true, true),
        operators_for(DataType::Int64, true, false)
    );
    // A lookup column is compared by key; its two operators stay.
    assert_eq!(
        operators_of(DataType::Utf8, false, true, true),
        ["eq", "ne"]
    );
}

/// A lookup column is one of its labels or it is not (issue #326): no
/// order, no substring — whatever the type of its keys.
#[test]
fn a_lookup_column_offers_is_and_is_not() {
    assert_eq!(
        operators_of(DataType::Utf8, false, true, false),
        ["eq", "ne"]
    );
    assert_eq!(
        operators_of(DataType::Int64, true, true, false),
        ["eq", "ne", "is_null", "is_not_null"]
    );
    assert_eq!(
        operators_of(DataType::Int64, true, false, false),
        operators_for(DataType::Int64, true, false)
    );
}

/// The filter value of a lookup column is a choice among the page's
/// labels, with the key as each option's value (issue #326) — shown from
/// the skeleton on, and kept shown by every frame, whatever type the
/// result gives the column.
#[test]
fn a_lookup_column_filters_by_a_choice_among_its_labels() {
    use crate::presentation::{ColumnStyles, RawColumn, validate};
    let schema = initial_schema(&["customer".to_owned(), "qty".to_owned()]);
    let styles = ColumnStyles::new(
        validate(
            &[(
                "qty".to_owned(),
                RawColumn {
                    lookup: Some(Some(vec![
                        ("2".to_owned(), "Two".to_owned()),
                        ("1".to_owned(), "One".to_owned()),
                    ])),
                    ..RawColumn::default()
                },
            )],
            &schema,
            &[],
        )
        .expect("is accepted"),
    );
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
            presentation: &styles,
            selection: false,
            column_menu: false,
            toolbar: false,
            facets: false,
            search: false,
            actions: &[],
            bands: &[],
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
        },
    );
    let (plain, lookup) = (&view.filter.columns[0], &view.filter.columns[1]);
    assert!(!plain.lookup && lookup.lookup);

    // The options of a node, as `(value, text)`, and who is hidden.
    let options = |buffer: &PatchBuffer, select: NodeId| -> Vec<(String, String)> {
        let children: Vec<NodeId> = buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::AppendChild { parent, child } if *parent == select => Some(*child),
                _ => None,
            })
            .collect();
        children
            .iter()
            .map(|option| {
                let mut pair = (String::new(), String::new());
                for patch in buffer.patches() {
                    match patch {
                        Patch::SetAttribute { node, name, value }
                            if node == option && name == "value" =>
                        {
                            pair.0 = value.clone()
                        }
                        Patch::SetText { node, text } if node == option => pair.1 = text.clone(),
                        _ => {}
                    }
                }
                pair
            })
            .collect()
    };
    let hidden = |buffer: &PatchBuffer| -> Vec<NodeId> {
        buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute { node, name, .. } if name == "hidden" => Some(*node),
                _ => None,
            })
            .collect()
    };
    let texts = GridTexts::default();
    assert_eq!(
        options(&buffer, lookup.choice),
        [
            (String::new(), texts.filter_any.clone()),
            ("2".to_owned(), "Two".to_owned()),
            ("1".to_owned(), "One".to_owned()),
        ],
        "any, then the labels in the page's order, each with its key"
    );
    assert_eq!(options(&buffer, plain.choice).len(), 3, "any, yes, no");
    let built = hidden(&buffer);
    assert!(built.contains(&lookup.input) && !built.contains(&lookup.choice));
    assert!(built.contains(&plain.choice) && !built.contains(&plain.input));
    // The labels are the page's words: the choice carries no `lang` of ours.
    assert!(!buffer.patches().iter().any(|patch| matches!(
        patch,
        Patch::SetAttribute { node, name, .. } if *node == lookup.choice && name == "lang"
    )));

    // A frame: the result types the column, and the choice stays.
    let state = state_with(&["Gamma", "Alpha"], 2, 0, 2);
    let slots = assign_pool(&[None; 2], None, &window_rows(0, 2, 2), 2, 2);
    let mut frame = PatchBuffer::new();
    patch_grid(
        &mut frame,
        &view,
        &state,
        &slots,
        ActiveCell::Header { col: 0 },
        &[],
        None,
        DEFAULT_ROW_HEIGHT,
        &texts,
        &crate::formats::Plain,
        Paging::whole(state.total_count()),
        None,
        None,
        None,
        &[],
    );
    let shown = hidden(&frame);
    assert!(shown.contains(&lookup.input) && !shown.contains(&lookup.choice));
    assert!(shown.contains(&plain.choice) && !shown.contains(&plain.input));
    let ops: Vec<&str> = frame
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetAttribute { node, name, value }
                if *node == lookup.operator && name == "data-ops" =>
            {
                Some(value.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(ops.len(), 1);
    assert!(ops[0].starts_with("eq ne"), "{ops:?}");
    assert!(!ops[0].contains("contains") && !ops[0].contains("gt"));
}

/// The filter field of a scaled integer column is typed as the scaled
/// number (issue #537): a decimal text field that says its places, from the
/// skeleton on and in every frame — where an integer column's is a number
/// spinner with a whole-number step.
#[test]
fn a_scaled_column_has_a_decimal_filter_field() {
    use crate::presentation::{ColumnStyles, RawColumn, validate};
    let schema = typed_schema();
    let styles = ColumnStyles::new(
        validate(
            &[(
                "qty".to_owned(),
                RawColumn {
                    scale: Some(Some(2)),
                    ..RawColumn::default()
                },
            )],
            &schema,
            &[],
        )
        .expect("is accepted"),
    );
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
            presentation: &styles,
            selection: false,
            column_menu: false,
            toolbar: false,
            facets: false,
            search: false,
            actions: &[],
            bands: &[],
            filter_builder: false,
            case_sensitive: false,
            edit_toggle: None,
        },
    );
    let (customer, qty, id) = (
        &view.filter.columns[0],
        &view.filter.columns[1],
        &view.filter.columns[5],
    );
    assert_eq!((customer.scale, qty.scale, id.scale), (None, Some(2), None));
    let attribute = |buffer: &PatchBuffer, node: NodeId, name: &str| -> Vec<String> {
        buffer
            .patches()
            .iter()
            .filter_map(|patch| match patch {
                Patch::SetAttribute {
                    node: at,
                    name: attribute,
                    value,
                } if *at == node && attribute == name => Some(value.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(attribute(&buffer, qty.input, "data-scale"), ["2"]);
    assert!(attribute(&buffer, id.input, "data-scale").is_empty());

    // A frame types the columns; the scaled one is still a decimal text,
    // and the other integer column keeps its spinner and its whole step.
    let mut state = GridState::new(schema.clone());
    state.set_window(Window::new(0, 2));
    state.apply_result(QueryResult::new(
        schema.clone(),
        vec![vec![Value::Null; 2]; schema.len()],
        2,
    ));
    let slots = assign_pool(&[None; 2], None, &window_rows(0, 2, 2), 2, 2);
    let mut frame = PatchBuffer::new();
    patch_grid(
        &mut frame,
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
    assert_eq!(attribute(&frame, qty.input, "type"), ["text"]);
    assert_eq!(attribute(&frame, qty.input, "inputmode"), ["decimal"]);
    assert!(attribute(&frame, qty.input, "step").is_empty());
    assert_eq!(attribute(&frame, id.input, "type"), ["number"]);
    assert_eq!(attribute(&frame, id.input, "step"), ["1"]);
    assert!(attribute(&frame, id.input, "inputmode").is_empty());
}

/// Every status has its own sentence; only `Ready` shows the count. The
/// wording comes from the texts, so the same state reads differently once a
/// page overrides them (point 48).
#[test]
fn the_status_line_has_one_sentence_per_state() {
    let texts = GridTexts::default();
    assert_eq!(status_text(&texts, &GridStatus::Ready, 1), "1 match");
    assert_eq!(
        status_text(&texts, &GridStatus::Ready, 1_234),
        "1234 matches"
    );
    assert_eq!(status_text(&texts, &GridStatus::Loading, 7), "Loading …");
    assert_eq!(status_text(&texts, &GridStatus::Empty, 0), "No matches");

    let failed = GridStatus::Error(texts.error("unknown source \"orders\""));
    assert_eq!(
        status_text(&texts, &failed, 5),
        "The data could not be loaded: unknown source \"orders\""
    );
    assert_eq!(status_state(&failed), "error");

    let german = GridTexts {
        empty: "Keine Treffer".to_owned(),
        ..GridTexts::default()
    };
    assert_eq!(status_text(&german, &GridStatus::Empty, 0), "Keine Treffer");
}

/// The result arrives **typed** (point 23): a decimal is a decimal, and a
/// null is a null — not both of them text.
#[test]
fn a_result_keeps_the_types_of_its_columns() {
    let result = r#"{
        "total_count": 7,
        "row_count": 2,
        "columns": [
            { "name": "customer", "type": "utf8", "nullable": true, "values": ["Alpha", null] },
            { "name": "amount", "type": { "decimal": { "precision": 12, "scale": 2 } },
              "nullable": true, "values": ["10.00", "20.00"] }
        ]
    }"#;
    let parsed = parse_result(result).expect("parses");
    assert_eq!(parsed.total_count, 7);
    assert_eq!(parsed.row_count(), 2);
    assert_eq!(
        parsed
            .schema
            .fields()
            .iter()
            .map(|field| field.data_type)
            .collect::<Vec<_>>(),
        [
            DataType::Utf8,
            DataType::Decimal {
                precision: 12,
                scale: 2
            }
        ]
    );
    assert_eq!(
        parsed.columns[0],
        [Value::Utf8("Alpha".to_owned()), Value::Null]
    );
    // And the renderer still turns them into the same text as before.
    assert_eq!(crate::formats::plain_text(&parsed.columns[1][0]), "10.00");
    assert_eq!(crate::formats::plain_text(&parsed.columns[0][1]), "");
}

/// A malformed result is an error, not a panic.
#[test]
fn a_result_without_columns_is_an_error() {
    assert!(parse_result("{}").is_err());
    assert!(parse_result("not json").is_err());
}
