//! The pivot's unit tests.

use super::*;

const ANSWER: &str = r#"{
    "row_dimensions": ["country"],
    "columns": [
        {"path": [2025], "measure": "total"},
        {"path": [2026], "measure": "total"}
    ],
    "levels": [1, 1, 1, 0],
    "result": {
        "total_count": 4,
        "row_count": 4,
        "columns": [
            {"name": "country", "type": "utf8", "nullable": true,
             "values": ["DE", "FR", null, null]},
            {"name": "total_0", "type": "int64", "nullable": true,
             "values": [1, null, null, 1]},
            {"name": "total_1", "type": "int64", "nullable": true,
             "values": [258, 172, 269, 699]}
        ]
    }
}"#;

fn model() -> PivotModel {
    parse_result(ANSWER).expect("the pivot wire form parses")
}

fn markup(model: Option<&PivotModel>) -> String {
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_pivot(
        &mut buffer,
        &mut nodes,
        Some("Orders"),
        model,
        "3 matches",
        "ready",
        &GridTexts::default(),
        &PlainLook,
        None,
    );
    format!("{:?}", buffer.patches())
}

#[test]
fn a_measure_list_must_be_json() {
    let rows = vec!["country".to_owned()];
    assert!(
        pivot_json(
            "orders",
            &rows,
            &[],
            Some(r#"[{"fn":"count","as":"n"}]"#),
            &[],
            None
        )
        .is_ok()
    );
    assert!(pivot_json("orders", &rows, &[], None, &[], None).is_err());
    assert!(pivot_json("orders", &rows, &[], Some("count(qty)"), &[], None).is_err());
    assert!(
        pivot_json("orders", &rows, &[], Some(r#"{"fn":"count"}"#), &[], None).is_err(),
        "an object is not a list of measures"
    );
}

#[test]
fn dimensions_come_from_a_comma_separated_attribute() {
    assert_eq!(
        parse_dimensions(Some(" country , customer ,")),
        vec!["country".to_owned(), "customer".to_owned()]
    );
    assert!(parse_dimensions(None).is_empty());
}

/// The wire form becomes rows, columns and levels.
#[test]
fn the_pivot_wire_form_becomes_a_model() {
    let model = model();
    assert_eq!(model.row_dimensions, vec!["country".to_owned()]);
    assert_eq!(model.measures(), 1, "one measure under each column value");
    assert_eq!(model.groups().len(), 2);
    assert_eq!(model.levels, vec![1, 1, 1, 0]);
    // Row 2 is the NULL **group** and row 3 the grand total. Both carry a
    // NULL in the dimension column; only the level tells them apart (P2).
    assert_eq!(model.levels[2], 1);
    assert_eq!(model.levels[3], 0);
    assert_eq!(model.rows[2][0], Value::Null);
    assert_eq!(model.rows[3][0], Value::Null);
}

/// The two-level column header: values with `colspan`, measures below.
#[test]
fn a_column_dimension_gives_a_two_level_header() {
    let markup = markup(Some(&model()));
    assert!(markup.contains("colgroup"), "{markup}");
    assert!(
        markup.contains("rowspan"),
        "the dimension name spans both rows"
    );
    assert!(markup.contains("\"2025\""), "{markup}");
}

/// Two column dimensions (#120): a header row per dimension, the outer
/// value spanning its inner ones, and — a complex table — every value
/// cell naming its headers by id.
#[test]
fn two_column_dimensions_give_a_named_three_row_header() {
    let mut model = parse_result(
        r#"{"row_dimensions":["country"],
        "columns":[{"path":[2025,true],"measure":"n"},{"path":[2025,false],"measure":"n"},
                   {"path":[2026,true],"measure":"n"}],
        "levels":[1,0],"result":{"total_count":2,"row_count":2,"columns":[
        {"name":"country","type":"utf8","nullable":true,"values":["DE",null]},
        {"name":"n_0","type":"int64","nullable":true,"values":[1,2]},
        {"name":"n_1","type":"int64","nullable":true,"values":[3,4]},
        {"name":"n_2","type":"int64","nullable":true,"values":[5,6]}]}}"#,
    )
    .unwrap();
    model.column_dimensions = vec!["year".to_owned(), "flag".to_owned()];
    let drawn = markup(Some(&model));
    assert!(drawn.contains("name: \"rowspan\", value: \"3\""), "{drawn}");
    // 2025 over two columns, 2026 over one; true, false, true below.
    assert!(drawn.contains("name: \"colspan\", value: \"2\""), "{drawn}");
    assert_eq!(
        drawn.matches("value: \"colgroup\"").count(),
        5,
        "2 years + 3 flags"
    );
    // DE's value under 2025 · false · n names exactly those headers.
    assert!(
        drawn.contains("name: \"headers\", value: \"og-r0-0 og-c0-0 og-c1-1 og-m1\""),
        "{drawn}"
    );
    // The grand total's row header is named too.
    assert!(
        drawn.contains("value: \"og-r1 og-c0-1 og-c1-2 og-m2\""),
        "{drawn}"
    );
    // With one column dimension nothing is named: scope says it all.
    assert!(!markup(Some(&self::model())).contains("headers"));
}

/// A subtotal says that it is one. Colour alone is not information
/// (WCAG 1.4.1), and a screen reader has nothing but the text.
#[test]
fn a_total_row_is_readable_as_a_total() {
    let markup = markup(Some(&model()));
    assert!(markup.contains("data-total"), "{markup}");
    assert!(
        markup.contains("Total"),
        "the grand total carries its name: {markup}"
    );
}

/// Every data row starts with a row header, so a cell is announced with the
/// row it is in.
#[test]
fn every_row_has_a_header() {
    let markup = markup(Some(&model()));
    assert_eq!(
        markup.matches("name: \"scope\", value: \"row\"").count(),
        4,
        "{markup}"
    );
}

/// **No header cell is ever empty.** NULL and the empty string are two
/// different groups (S10, S14) and both need a word: a blank header is
/// silence to a screen reader and a shrug to everyone else.
#[test]
fn a_null_group_and_an_empty_string_group_are_both_named() {
    let texts = GridTexts::default();
    assert_eq!(texts.dimension(None), "(no value)");
    assert_eq!(texts.dimension(Some("")), "(empty)");
    assert_eq!(texts.dimension(Some("DE")), "DE");

    // The fixture's third row is the NULL country group.
    let markup = markup(Some(&model()));
    assert!(
        markup.contains("(no value)"),
        "the NULL group needs a name, and the total is not it"
    );
}

/// The page's look (issue #104): titles on the dimension and measure
/// headers, formats on every value by its own name — and never on NULL.
#[test]
fn titles_and_formats_are_the_pages() {
    struct Page;
    impl PivotLook for Page {
        fn title(&self, name: &str) -> String {
            match name {
                "country" => "Land".to_owned(),
                "total" => "Umsatz".to_owned(),
                other => other.to_owned(),
            }
        }
        fn text(&self, name: &str, value: &Value) -> String {
            format!("{name}={}", plain(value).unwrap_or_default())
        }
    }
    let mut model = model();
    model.column_dimensions = vec!["year".to_owned()];
    // The empty-string group, beside the NULL one.
    model.rows[1][0] = Value::String(String::new());
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_pivot(
        &mut buffer,
        &mut nodes,
        None,
        Some(&model),
        "",
        "ready",
        &GridTexts::default(),
        &Page,
        None,
    );
    let texts: Vec<String> = buffer
        .patches()
        .iter()
        .filter_map(|patch| match patch {
            Patch::SetText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    for expected in ["Land", "Umsatz", "year=2025", "country=DE"] {
        assert!(
            texts.iter().any(|text| text == expected),
            "{expected}: {texts:?}"
        );
    }
    // The measure's alias names its format, not the result column's name.
    assert!(texts.iter().any(|text| text == "total=258"), "{texts:?}");
    assert!(
        !texts.iter().any(|text| text == "country"),
        "titled: {texts:?}"
    );
    // NULL and "" keep their words in a header; NULL stays empty in a cell.
    assert!(texts.iter().any(|text| text == "(no value)"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "(empty)"), "{texts:?}");
    assert!(!texts.iter().any(|text| text.ends_with('=')), "{texts:?}");
}

/// The view is the attributes, and reads back as it was written.
#[test]
fn a_view_is_the_attributes_and_reads_back() {
    let view = PivotView::from_attributes(
        Some("country, customer"),
        Some("ordered_year"),
        Some(r#"[{"field":"qty","fn":"sum","as":"total"}]"#),
        Some(r#"[{"field":"country","by":"total","direction":"desc"}]"#),
        Some(r#"[["DE"],[null]]"#),
        Some(r#"{"field":"qty","op":"gte","value":3}"#),
    );
    assert_eq!(view.rows, vec!["country".to_owned(), "customer".to_owned()]);
    assert_eq!(view.sort.len(), 1);
    assert_eq!(view.collapsed, vec![vec![json!("DE")], vec![Value::Null]]);
    let [rows, columns, values, sort, collapsed, filter] = view.attributes();
    assert_eq!(rows, "country,customer");
    assert_eq!(columns, "ordered_year");
    assert_eq!(
        PivotView::from_attributes(
            Some(&rows),
            Some(&columns),
            Some(&values),
            Some(&sort),
            Some(&collapsed),
            Some(&filter)
        ),
        view
    );
    assert_eq!(PivotView::from_json(&view.to_json()), Ok(view));
    // Unreadable measures are none — the status line says why.
    assert!(
        PivotView::from_attributes(None, None, Some("sum(qty)"), None, None, None)
            .values
            .is_empty()
    );
}

/// The reader's presses (issue #108): a dimension toggles its level, and
/// ascending — the default — is no entry; a measure orders every level.
#[test]
fn a_press_toggles_the_order() {
    let rows = vec!["country".to_owned(), "customer".to_owned()];
    let desc = |field: &str| PivotOrder {
        field: field.to_owned(),
        by: None,
        descending: true,
    };
    let country = SortTarget::Dimension("country");
    assert_eq!(next_sort(&[], &rows, country), vec![desc("country")]);
    assert_eq!(next_sort(&[desc("country")], &rows, country), vec![]);
    // The other level keeps its order.
    assert_eq!(
        next_sort(&[desc("customer")], &rows, country),
        vec![desc("customer"), desc("country")]
    );

    let by_n = next_sort(&[], &rows, SortTarget::Measure("n"));
    assert_eq!(by_n.len(), 2);
    assert!(
        by_n.iter()
            .all(|order| order.by.as_deref() == Some("n") && !order.descending)
    );
    let again = next_sort(&by_n, &rows, SortTarget::Measure("n"));
    assert!(
        again.iter().all(|order| order.descending),
        "then descending"
    );
    assert!(
        next_sort(&again, &rows, SortTarget::Measure("n"))
            .iter()
            .all(|order| !order.descending),
        "and back"
    );
    // A level a measure orders starts again ascending by its values.
    assert_eq!(next_sort(&by_n, &rows, country).len(), 1);
}

/// The attribute is the wire's JSON; anything else is said.
#[test]
fn the_sort_attribute_is_the_wires_json() {
    assert_eq!(parse_sort(None), Ok(vec![]));
    assert_eq!(parse_sort(Some(" ")), Ok(vec![]));
    let sort = parse_sort(Some(r#"[{"field":"country","by":"n","direction":"desc"}]"#))
        .expect("the wire form");
    assert_eq!(sort[0].by.as_deref(), Some("n"));
    assert!(parse_sort(Some(r#"[{"field":"country","direction":"down"}]"#)).is_err());
    assert!(parse_sort(Some("country")).is_err());
    let request: Value = opengrid_json::from_str(
        &pivot_json(
            "orders",
            &["country".to_owned()],
            &[],
            Some(r#"[{"fn":"count","as":"n"}]"#),
            &sort,
            Some(&json!({ "field": "qty", "op": "gte", "value": 3 })),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(request["sort"][0]["direction"].as_str(), Some("desc"));
    assert_eq!(
        request["filter"]["op"].as_str(),
        Some("gte"),
        "the filter goes along"
    );
    let unsorted = pivot_json(
        "orders",
        &["country".to_owned()],
        &[],
        Some(r#"[{"fn":"count","as":"n"}]"#),
        &[],
        None,
    )
    .unwrap();
    assert!(!unsorted.contains("sort"), "no key without an order");
    assert!(!unsorted.contains("filter"));
}

/// The headers say the order: a dimension ascending by default, a
/// measure only when it orders every level — and without a column
/// dimension alone is a measure header a button.
#[test]
fn the_headers_say_the_order() {
    let answer = r#"{"row_dimensions":["country"],"columns":[{"path":[],"measure":"n"}],
        "levels":[1,0],"result":{"total_count":2,"row_count":2,"columns":[
        {"name":"country","type":"utf8","nullable":true,"values":["DE",null]},
        {"name":"n_0","type":"int64","nullable":true,"values":[1,1]}]}}"#;
    let mut flat = parse_result(answer).unwrap();
    let sorts = |model: &PivotModel| {
        let markup = markup(Some(model));
        (
            markup.matches("value: \"sort-button\"").count(),
            markup
                .match_indices("name: \"aria-sort\", value: \"")
                .map(|(at, found)| {
                    let rest = &markup[at + found.len()..];
                    rest[..rest.find('"').unwrap()].to_owned()
                })
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(sorts(&flat), (2, vec!["ascending".into(), "none".into()]));
    flat.sort = vec![PivotOrder {
        field: "country".to_owned(),
        by: Some("n".to_owned()),
        descending: true,
    }];
    assert_eq!(sorts(&flat), (2, vec!["none".into(), "descending".into()]));
    // With a column dimension only the dimension header sorts.
    assert_eq!(sorts(&model()).0, 1);
}

/// A folded group keeps its own row, now closed, and draws nothing below
/// it (issue #110). The grand total and the innermost level fold nothing.
#[test]
fn a_folded_group_keeps_its_subtotal_alone() {
    let answer = r#"{"row_dimensions":["country","customer"],
        "columns":[{"path":[],"measure":"n"}],
        "levels":[2,2,1,2,1,0],"result":{"total_count":6,"row_count":6,"columns":[
        {"name":"country","type":"utf8","nullable":true,
         "values":["DE","DE","DE","FR","FR",null]},
        {"name":"customer","type":"utf8","nullable":true,
         "values":["Alpha","Beta",null,"Gamma",null,null]},
        {"name":"n_0","type":"int64","nullable":true,"values":[1,2,3,4,4,7]}]}}"#;
    let mut model = parse_result(answer).unwrap();
    let rows = |model: &PivotModel| markup(Some(model)).matches("data-level").count();
    let toggles = |model: &PivotModel| {
        let markup = markup(Some(model));
        (
            markup.matches("value: \"group-toggle\"").count(),
            markup
                .matches("name: \"aria-expanded\", value: \"false\"")
                .count(),
        )
    };
    assert_eq!(rows(&model), 6);
    assert_eq!(toggles(&model), (2, 0), "one per group, none for the total");
    assert_eq!(model.shown_below(&[json!("DE")]), 2);

    model.collapsed = toggle_collapsed(&[], &[json!("DE")]);
    assert_eq!(rows(&model), 4, "DE's two customers are not drawn");
    assert_eq!(toggles(&model), (2, 1));
    assert!(
        markup(Some(&model)).contains("Total DE"),
        "its subtotal stays"
    );
    assert_eq!(model.shown_below(&[json!("DE")]), 0);

    model.collapsed = toggle_collapsed(&model.collapsed, &[json!("DE")]);
    assert!(model.collapsed.is_empty(), "pressed again, open again");
    // A path that matches no group folds nothing.
    model.collapsed = vec![vec![json!("XX")]];
    assert_eq!(rows(&model), 6);

    assert_eq!(
        parse_collapsed(Some(r#"[["DE"],[null]]"#)).unwrap().len(),
        2
    );
    assert!(parse_collapsed(Some(r#"["DE"]"#)).is_err());
    assert_eq!(collapsed_attribute(&[]), "");
}

/// The toolbar's actions (issue #112): an add offers what is offered and
/// not in use; a change takes along the sort and the folds it breaks.
#[test]
fn a_field_action_is_one_clean_view() {
    let offer = Offer::from_attributes(
        Some("country,customer,ordered_year"),
        Some(r#"[{"fn":"count","as":"n"},{"field":"qty","fn":"sum","as":"total"}]"#),
    )
    .unwrap();
    assert!(Offer::from_attributes(None, Some(r#"[{"fn":"count"}]"#)).is_err());
    let view = PivotView::from_attributes(
        Some("country,customer"),
        None,
        Some(r#"[{"fn":"count","as":"n"}]"#),
        Some(r#"[{"field":"customer","by":"n","direction":"desc"}]"#),
        Some(r#"[["DE"]]"#),
        None,
    );
    assert_eq!(
        offer.open(&view, Axis::Rows),
        vec!["ordered_year".to_owned()]
    );
    assert_eq!(offer.open(&view, Axis::Values), vec!["total".to_owned()]);

    let added = apply_field(
        &view,
        &offer,
        &FieldAction::Add(Axis::Values, "total".into()),
    );
    assert_eq!(
        names(&added, Axis::Values),
        vec!["n".to_owned(), "total".to_owned()]
    );
    assert_eq!(
        added.values[1]["fn"].as_str(),
        Some("sum"),
        "the offered measure, whole"
    );
    assert_eq!(added.collapsed.len(), 1, "the rows did not change");

    let moved = apply_field(
        &view,
        &offer,
        &FieldAction::Move(Axis::Rows, "country".into(), true),
    );
    assert_eq!(
        moved.rows,
        vec!["customer".to_owned(), "country".to_owned()]
    );
    assert!(
        moved.collapsed.is_empty(),
        "the paths would name other groups"
    );
    let edge = apply_field(
        &view,
        &offer,
        &FieldAction::Move(Axis::Rows, "country".into(), false),
    );
    assert_eq!(edge.rows, view.rows, "nothing before the first");

    let removed = apply_field(
        &view,
        &offer,
        &FieldAction::Remove(Axis::Rows, "customer".into()),
    );
    assert!(removed.sort.is_empty(), "its sort went with it");
    let no_measure = apply_field(
        &view,
        &offer,
        &FieldAction::Remove(Axis::Values, "n".into()),
    );
    assert!(
        no_measure.sort.is_empty(),
        "a sort by a measure that went, went"
    );
}

/// The toolbar: a group per axis, a chip per field with its buttons, and
/// an add button that says why when it cannot add.
#[test]
fn the_toolbar_says_what_it_can_do() {
    let view = PivotView::from_attributes(
        Some("country,customer"),
        Some("ordered_year"),
        Some(r#"[{"fn":"count","as":"n"}]"#),
        None,
        None,
        None,
    );
    let offer = Offer::from_attributes(Some("country,customer,ordered_year"), None).unwrap();
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_toolbar(
        &mut buffer,
        &mut nodes,
        NodeId::ROOT,
        &view,
        &offer,
        &GridTexts::default(),
        &PlainLook,
    );
    let markup = format!("{:?}", buffer.patches());
    // Rows, columns, measures — and the filter (issue #114).
    assert_eq!(markup.matches("value: \"field-group\"").count(), 4);
    assert!(markup.contains("data-filter-input"), "the expression field");
    assert!(
        !markup.contains("data-filter-clear"),
        "nothing to remove yet"
    );
    assert!(markup.contains("Move country later") && markup.contains("Move customer earlier"));
    assert!(
        !markup.contains("Move country earlier"),
        "nothing before the first"
    );
    assert!(markup.contains("Remove ordered_year"));
    // Every field is in use; one column of two (V1, #120) does not fill
    // the column axis — nothing left to offer does.
    assert!(!markup.contains("Two column fields already"));
    assert_eq!(markup.matches("Nothing left to add").count(), 3);
    // The name starts with the visible text (WCAG 2.5.3).
    for add in ["+ Row", "+ Column", "+ Measure"] {
        assert!(
            markup.contains(&format!("{add}. Nothing left to add")),
            "{add}: {markup}"
        );
    }

    let two = PivotView {
        rows: vec!["country".to_owned()],
        columns: vec!["customer".to_owned(), "ordered_year".to_owned()],
        ..view
    };
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_toolbar(
        &mut buffer,
        &mut nodes,
        NodeId::ROOT,
        &two,
        &Offer::from_attributes(Some("country,customer,ordered_year,qty"), None).unwrap(),
        &GridTexts::default(),
        &PlainLook,
    );
    let markup = format!("{:?}", buffer.patches());
    assert!(
        markup.contains("+ Column. Two column fields already"),
        "{markup}"
    );
}

/// Issue #329: a measure's chip has a button that says what the measure
/// is shown as and of which measure. A sum and a count are offered all
/// four calculations, an average and a smallest value the running total.
#[test]
fn a_measure_chip_offers_what_it_is_shown_as() {
    let view = PivotView::from_attributes(
        Some("country"),
        Some("ordered_year"),
        Some(
            r#"[{"field":"qty","fn":"sum","as":"total"},
                {"field":"qty","fn":"sum","as":"share","calc":"share_of_row"},
                {"fn":"count","as":"n"},
                {"field":"qty","fn":"avg","as":"mean"}]"#,
        ),
        None,
        None,
        None,
    );
    struct Titled;
    impl PivotLook for Titled {
        fn title(&self, name: &str) -> String {
            if name == "total" { "Quantity" } else { name }.to_owned()
        }
        fn text(&self, name: &str, value: &Value) -> String {
            PlainLook.text(name, value)
        }
    }
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    build_toolbar(
        &mut buffer,
        &mut nodes,
        NodeId::ROOT,
        &view,
        &Offer::default(),
        &GridTexts::default(),
        &Titled,
    );
    let markup = format!("{:?}", buffer.patches());
    assert_eq!(
        markup.matches("value: \"chip-calc\"").count(),
        4,
        "{markup}"
    );
    assert_eq!(offered(&view.values[0]), &Calc::ALL);
    assert_eq!(offered(&view.values[2]), &Calc::ALL);
    for function in ["avg", "min", "max"] {
        assert_eq!(
            offered(&json!({ "field": "qty", "fn": function, "as": "m" })),
            &[Calc::RunningTotal],
            "P10: no share of {function}"
        );
    }
    assert!(offered(&json!({ "fn": "median", "as": "m" })).is_empty());
    for (alias, name) in [
        ("total", "Show Quantity as: value"),
        ("share", "Show share as: share of row"),
        ("n", "Show n as: value"),
        ("mean", "Show mean as: value"),
    ] {
        assert!(
            markup.contains(&format!("name: \"data-calc\", value: \"{alias}\"")),
            "{alias}: {markup}"
        );
        assert!(
            markup.contains(&format!("value: \"{name}\"")),
            "{name}: {markup}"
        );
    }
    // The visible text is the choice, and the name ends with it (WCAG 2.5.3).
    assert!(markup.contains("text: \"share of row\""), "{markup}");
    assert_eq!(
        markup
            .matches("name: \"aria-haspopup\", value: \"menu\"")
            .count(),
        7
    );
}

/// Choosing a calculation writes `calc` into the measure and nothing
/// else; choosing the value takes it out again. A sort by the measure
/// stays — it orders by the aggregate either way (P10).
#[test]
fn showing_a_measure_as_a_calculation_is_one_clean_view() {
    let view = PivotView::from_attributes(
        Some("country"),
        Some("ordered_year"),
        Some(r#"[{"field":"qty","fn":"sum","as":"total"},{"fn":"count","as":"n"}]"#),
        Some(r#"[{"field":"country","by":"total","direction":"desc"}]"#),
        None,
        None,
    );
    let shared = apply_field(
        &view,
        &Offer::default(),
        &FieldAction::ShowAs("total".into(), Some(Calc::ShareOfColumn)),
    );
    assert_eq!(
        shared.attributes()[2],
        r#"[{"field":"qty","fn":"sum","as":"total","calc":"share_of_column"},{"fn":"count","as":"n"}]"#
    );
    assert_eq!(shared.sort, view.sort);
    assert_eq!(
        calcs(&shared.values),
        vec![("total".to_owned(), Calc::ShareOfColumn)]
    );
    // The view reads back with it, and from the attribute.
    assert_eq!(PivotView::from_json(&shared.to_json()), Ok(shared.clone()));
    assert_eq!(
        PivotView::from_attributes(
            Some("country"),
            Some("ordered_year"),
            Some(&shared.attributes()[2]),
            Some(&shared.attributes()[3]),
            None,
            None
        ),
        shared
    );
    let plain = apply_field(
        &shared,
        &Offer::default(),
        &FieldAction::ShowAs("total".into(), None),
    );
    assert_eq!(plain, view);
    // A `calc` that is not a name is not a measure.
    assert!(
        PivotView::from_json(&json!({ "values": [{ "fn": "count", "as": "n", "calc": 1 }] }))
            .is_err()
    );
}

/// A calculated measure's header says what it shows, after its title —
/// under a column value and as a sort button without one.
#[test]
fn a_calculated_measure_is_headed_by_what_it_shows() {
    let mut nested = model();
    nested.calcs = vec![("total".to_owned(), Calc::ShareOfRow)];
    let markup = markup(Some(&nested));
    let headers = markup
        .matches("text: \"total \u{b7} share of row\"")
        .count();
    assert_eq!(headers, nested.columns.len(), "{markup}");
    assert!(!markup.contains("text: \"total\""), "{markup}");

    let mut flat = drilled();
    flat.columns.truncate(1);
    flat.columns[0].path.clear();
    flat.calcs = vec![("n".to_owned(), Calc::RunningTotal)];
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    let german = GridTexts {
        running_total: "laufende Summe".to_owned(),
        ..GridTexts::default()
    };
    build_pivot(
        &mut buffer,
        &mut nodes,
        None,
        Some(&flat),
        "",
        "ready",
        &german,
        &PlainLook,
        None,
    );
    let markup = format!("{:?}", buffer.patches());
    assert!(
        markup.contains("text: \"n \u{b7} laufende Summe\""),
        "{markup}"
    );
    assert!(
        markup.contains("name: \"data-sort-by\", value: \"n\""),
        "{markup}"
    );
}

/// The rows behind a calculated cell are the cell's own (issue #330): the
/// event does not change with what the measure is shown as, but for the
/// value it carries.
#[test]
fn a_calculated_cell_still_names_the_rows_behind_it() {
    let plain = drilled();
    let mut shared = drilled();
    shared.calcs = vec![("n".to_owned(), Calc::ShareOfRow)];
    // DE / open under 2025: 2 of the row's 2 — its share is 1.
    shared.rows[0][2] = json!(1.0);
    let before = drill_down(&plain, "orders", None, 0, 0).unwrap();
    let after = drill_down(&shared, "orders", None, 0, 0).unwrap();
    assert_eq!(after["query"], before["query"]);
    assert_eq!(after["row"], before["row"]);
    assert_eq!(after["column"], before["column"]);
    assert_eq!(after["measure"], "n");
    assert_eq!(after["value"], json!(1.0));
    assert_eq!(before["value"], json!(2));
}

/// A filter's chips are its clauses, said in words; they join back to one
/// filter (issue #114).
#[test]
fn a_filter_is_its_clauses() {
    assert_eq!(parse_filter(None), Ok(None));
    assert!(parse_filter(Some("country = DE")).is_err());
    assert!(parse_filter(Some("[]")).is_err(), "a list is not a filter");
    let filter = parse_filter(Some(
        r#"{"and":[{"field":"country","op":"eq","value":"DE"},{"field":"note","op":"is_null"}]}"#,
    ))
    .unwrap();
    let parts = clauses(filter.as_ref());
    assert_eq!(parts.len(), 2);
    let texts = GridTexts::default();
    assert_eq!(clause_text(&parts[0], &texts, &PlainLook), "country is DE");
    assert_eq!(
        clause_text(&parts[1], &texts, &PlainLook),
        "note has no value"
    );
    assert_eq!(join_clauses(parts.clone()), filter);
    assert_eq!(join_clauses(parts[..1].to_vec()), Some(parts[0].clone()));
    assert_eq!(join_clauses(Vec::new()), None);
    // A filter that is not an `and` is one clause.
    assert_eq!(clauses(Some(&parts[0])).len(), 1);
}

/// Two row dimensions under one column dimension, with a NULL and an
/// empty-string country: rows 0-2 are DE (open, "" and its subtotal),
/// 3-4 the NULL country, 5-6 the empty one, 7 the grand total.
fn drilled() -> PivotModel {
    let mut model = parse_result(
        r#"{"row_dimensions":["country","status"],
            "columns":[{"path":[2025],"measure":"n"},{"path":[null],"measure":"n"}],
            "levels":[2,2,1,2,1,2,1,0],"result":{"total_count":8,"row_count":8,"columns":[
            {"name":"country","type":"utf8","nullable":true,
             "values":["DE","DE","DE",null,null,"","",null]},
            {"name":"status","type":"utf8","nullable":true,
             "values":["open","",null,"open",null,null,null,null]},
            {"name":"n_0","type":"int64","nullable":true,"values":[2,1,3,4,4,5,5,12]},
            {"name":"n_1","type":"int64","nullable":true,
             "values":[null,1,1,null,null,null,null,1]}]}}"#,
    )
    .expect("the pivot wire form parses");
    model.column_dimensions = vec!["year".to_owned()];
    model.drill_down = true;
    model
}

/// The rows behind a cell (issue #330): one clause per dimension the
/// cell lies in, NULL and the empty string apart, a total naming fewer.
#[test]
fn a_cell_names_the_rows_behind_it() {
    let model = drilled();
    let eq = |field: &str, value: Value| json!({ "field": field, "op": "eq", "value": value });
    let null = |field: &str| json!({ "field": field, "op": "is_null" });
    let year = eq("year", json!(2025));
    let filter = |index, at| {
        drill_down(&model, "orders", None, index, at).unwrap()["query"]["filter"].clone()
    };

    // An ordinary cell: every row dimension and the column dimension.
    let detail = drill_down(&model, "orders", None, 0, 0).unwrap();
    assert_eq!(
        detail,
        json!({
            "query": { "source": "orders", "filter": { "and": [
                eq("country", json!("DE")), eq("status", json!("open")), year.clone(),
            ] } },
            "row": ["DE", "open"],
            "column": [2025],
            "measure": "n",
            "value": 2,
        })
    );
    // The empty string is a value of its own, not NULL (S14) ...
    assert_eq!(
        filter(1, 0),
        json!({ "and": [eq("country", json!("DE")), eq("status", json!("")), year.clone()] })
    );
    assert_eq!(
        filter(5, 0),
        json!({ "and": [eq("country", json!("")), null("status"), year.clone()] })
    );
    // ... and NULL is `is_null`: `eq null` matches nothing (S1). On the
    // column axis too.
    assert_eq!(
        filter(3, 0),
        json!({ "and": [null("country"), eq("status", json!("open")), year.clone()] })
    );
    assert_eq!(
        filter(1, 1),
        json!({ "and": [eq("country", json!("DE")), eq("status", json!("")), null("year")] })
    );
    // A subtotal lies in its group alone: the NULL country's is not the
    // grand total's, which names no row dimension at all.
    assert_eq!(
        filter(2, 0),
        json!({ "and": [eq("country", json!("DE")), year.clone()] })
    );
    assert_eq!(
        filter(4, 0),
        json!({ "and": [null("country"), year.clone()] })
    );
    assert_eq!(
        filter(6, 0),
        json!({ "and": [eq("country", json!("")), year.clone()] })
    );
    assert_eq!(filter(7, 0), year);
    assert_eq!(
        drill_down(&model, "orders", None, 7, 0).unwrap()["row"],
        json!([])
    );

    // The pivot's own filter leads, clause by clause; an `or` is one.
    let own = eq("qty", json!(3));
    assert_eq!(
        drill_down(&model, "orders", Some(&own), 7, 0).unwrap()["query"]["filter"],
        json!({ "and": [own.clone(), year.clone()] })
    );
    let both = json!({ "and": [own.clone(), null("note")] });
    assert_eq!(
        drill_down(&model, "orders", Some(&both), 4, 0).unwrap()["query"]["filter"],
        json!({ "and": [own.clone(), null("note"), null("country"), year.clone()] })
    );
    let either = json!({ "or": [own.clone(), null("note")] });
    assert_eq!(
        drill_down(&model, "orders", Some(&either), 7, 0).unwrap()["query"]["filter"],
        json!({ "and": [either.clone(), year] })
    );

    // The grand total of a pivot without a column dimension and without a
    // filter is every row: a query with no `filter`.
    let mut flat = model.clone();
    flat.column_dimensions.clear();
    flat.columns = vec![ColumnHeader {
        path: Vec::new(),
        measure: "n".to_owned(),
    }];
    assert_eq!(
        drill_down(&flat, "orders", None, 7, 0).unwrap()["query"],
        json!({ "source": "orders" })
    );
    assert_eq!(
        drill_down(&flat, "orders", Some(&own), 7, 0).unwrap()["query"]["filter"],
        own
    );

    // No such cell, no event.
    assert_eq!(drill_down(&model, "orders", None, 8, 0), None);
    assert_eq!(drill_down(&model, "orders", None, 0, 2), None);
}

/// With `drill-down` a value is a button named by what it shows and does;
/// a cell without a value has none, and neither has a pivot without it.
#[test]
fn a_value_is_a_button_only_with_drill_down() {
    let mut model = drilled();
    let drawn = markup(Some(&model));
    assert_eq!(drawn.matches(r#"value: "drill-down""#).count(), 11);
    assert!(drawn.contains(r#"name: "data-cell", value: "7:1""#));
    assert!(drawn.contains(r#"name: "aria-label", value: "12, show rows""#));
    // Row 0 has no value under the NULL year.
    assert!(!drawn.contains(r#"value: "0:1""#));

    model.drill_down = false;
    let plain = markup(Some(&model));
    assert!(!plain.contains("drill-down") && !plain.contains("data-cell"));
}

/// A view that does not hold is refused whole, with every reason.
#[test]
fn a_view_that_does_not_hold_is_refused_whole() {
    let read = |text: &str| PivotView::from_json(&opengrid_json::from_str(text).unwrap());
    assert!(read("[]").is_err());
    let problems = read(r#"{"rows":"country","values":[{"fn":"sum"}]}"#).unwrap_err();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(read(r#"{"rows":["country",""]}"#).is_err(), "an empty name");
    assert!(read(r#"{"columns":[1]}"#).is_err());
    assert!(read(r#"{"values":[{"field":1,"fn":"sum","as":"n"}]}"#).is_err());
    // Left out is empty; an unknown key is a later version's.
    let view = read(r#"{"rows":["country"],"collapsed":[]}"#).unwrap();
    assert!(view.columns.is_empty() && view.values.is_empty());
    assert!(read(r#"{"values":[{"fn":"count","as":"n"}]}"#).is_ok());
}

/// Without a model there is a status line and an empty table — the state
/// before the first answer, not an error.
#[test]
fn the_skeleton_is_a_status_line_and_an_empty_table() {
    let markup = markup(None);
    assert!(markup.contains("status"));
    assert!(markup.contains("table"));
    assert!(!markup.contains("tbody"));
}

/// The grand total is a row of its own accord, so alone it means nothing
/// matched — unless there is no row dimension and it is the whole answer.
#[test]
fn an_answer_without_rows_is_told_from_one_without_a_row_dimension() {
    let model = |rows: &[&str], columns: Vec<ColumnHeader>, cells: Vec<Value>| PivotModel {
        row_dimensions: rows.iter().map(|name| (*name).to_owned()).collect(),
        column_dimensions: Vec::new(),
        sort: Vec::new(),
        collapsed: Vec::new(),
        drill_down: false,
        calcs: Vec::new(),
        columns,
        levels: vec![0],
        rows: vec![cells],
    };
    let column = |path: Vec<Value>, measure: &str| ColumnHeader {
        path,
        measure: measure.to_owned(),
    };
    let measures = || vec![column(Vec::new(), "n"), column(Vec::new(), "total")];
    let zero = || Value::from(0);

    // The total row alone, under a row dimension.
    assert!(
        model(
            &["zone"],
            measures(),
            vec![Value::Null, zero(), Value::Null]
        )
        .nothing_matched(&["n"])
    );
    // No dimension: nothing counted, nothing summed — or a sum that is 0.
    assert!(model(&[], measures(), vec![zero(), Value::Null]).nothing_matched(&["n"]));
    assert!(!model(&[], measures(), vec![zero(), zero()]).nothing_matched(&["n"]));
    // A column dimension: a value of it came, or none did.
    let north = vec![column(vec![Value::from("north")], "total")];
    assert!(!model(&[], north, vec![Value::Null]).nothing_matched(&[]));
    assert!(model(&[], Vec::new(), Vec::new()).nothing_matched(&[]));
}

/// Issue #753: the drawing slices by dimension and by path, so an answer too
/// short for that is refused where it is read — and no other one.
#[test]
fn an_answer_that_cannot_be_drawn_is_refused() {
    let answer = |columns: &str, levels: &str, cells: usize| {
        let cells = vec![r#"{"values":["A"]}"#; cells].join(",");
        parse_result(&format!(
            r#"{{"row_dimensions":["zone"],"columns":[{columns}],"levels":[{levels}],
                 "result":{{"columns":[{cells}]}}}}"#
        ))
    };
    let year = r#"{"path":[2024],"measure":"n"}"#;
    let bare = r#"{"path":[],"measure":"n"}"#;
    assert!(answer(year, "1", 2).is_ok());
    assert!(answer("", "1, 0", 1).is_ok(), "a pivot without columns");
    assert!(answer(year, "1", 1).is_ok(), "a value column missing");
    assert!(answer(year, "1", 3).is_ok(), "one too many");
    assert!(answer(year, "2", 2).is_ok(), "a level too deep");
    for (columns, levels, cells, said) in [
        (year.to_owned(), "1", 0, "0 columns of cells"),
        (format!("{year},{bare}"), "1", 3, "different lengths"),
    ] {
        let error = answer(&columns, levels, cells).unwrap_err();
        assert!(error.contains(said), "{error}");
    }
}
