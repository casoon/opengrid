//! Tests: The queries the grid builds: sort, view, filter.

use super::super::*;
use super::support::*;

/// The query carries select, limit and offset, and omits sort when unsorted.
#[test]
fn an_unsorted_query_has_limit_and_offset() {
    use opengrid_json::{Json, json};
    let query = query_json("orders", &["a".to_owned()], &[], None, 100, 40);
    let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
    assert_eq!(value["source"], "orders");
    assert_eq!(value["select"], json!(["a"]));
    assert_eq!(value["limit"], json!(40));
    assert_eq!(value["offset"], json!(100));
    assert!(value.get("sort").is_none());
    assert!(value.get("filter").is_none());
}

/// A sorted query carries one sort object per key, in order.
#[test]
fn a_sorted_query_names_one_direction() {
    use opengrid_json::{Json, json};
    let query = query_json(
        "orders",
        &["customer".to_owned()],
        &[("customer".to_owned(), "desc")],
        None,
        0,
        40,
    );
    let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
    assert_eq!(
        value["sort"],
        json!([{ "field": "customer", "direction": "desc" }])
    );
}

/// A view's query: the group keys first, NULL last said explicitly as the
/// group query says it, then the sort without the keys already there —
/// and no window.
#[test]
fn a_view_query_leads_with_the_group_keys_null_last() {
    use opengrid_json::{Json, json};
    let query = view_query_json(
        "orders",
        &["country".to_owned(), "amount".to_owned()],
        &["country".to_owned(), "customer".to_owned()],
        &[
            ("amount".to_owned(), "desc"),
            ("country".to_owned(), "desc"),
        ],
        None,
    );
    let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
    assert_eq!(
        value["sort"],
        json!([
            { "field": "country", "direction": "asc", "nulls": "last" },
            { "field": "customer", "direction": "asc", "nulls": "last" },
            { "field": "amount", "direction": "desc" }
        ])
    );
    assert!(value.get("limit").is_none());
    assert!(value.get("offset").is_none());
    // Ungrouped, the sort is the sort as it is.
    let plain = view_query_json(
        "orders",
        &["amount".to_owned()],
        &[],
        &[("amount".to_owned(), "desc")],
        None,
    );
    let value: Json = opengrid_json::from_str(&plain).expect("valid JSON");
    assert_eq!(
        value["sort"],
        json!([{ "field": "amount", "direction": "desc" }])
    );
}

/// A multi-sort query keeps the keys in the user's order.
#[test]
fn a_multi_sort_query_keeps_the_key_order() {
    use opengrid_json::{Json, json};
    let query = query_json(
        "orders",
        &["customer".to_owned()],
        &[
            ("customer".to_owned(), "asc"),
            ("amount".to_owned(), "desc"),
        ],
        None,
        0,
        40,
    );
    let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
    assert_eq!(
        value["sort"],
        json!([
            { "field": "customer", "direction": "asc" },
            { "field": "amount", "direction": "desc" }
        ])
    );
}

fn entry(column: &str, op: &str, value: &str) -> FilterEntry {
    FilterEntry {
        column: column.to_owned(),
        op: FilterOp::parse(op).expect("a known operator"),
        value: value.to_owned(),
    }
}

/// The filter expression is the `and` of the non-empty entries, each literal
/// written the way its column expects (point 51).
#[test]
fn the_filter_query_types_every_literal() {
    use opengrid_json::{Json, json};
    let entries = [
        entry("customer", "contains", "Al"),
        entry("qty", "gt", "2"),
        entry("amount", "lte", "10.50"),
        entry("ordered_on", "eq", "2026-01-01"),
        entry("flag", "eq", "true"),
    ];
    let filter = filter_expr(&entries, &typed_schema())
        .expect("no problems")
        .expect("a filter");
    let query = query_json(
        "orders",
        &["customer".to_owned()],
        &[],
        Some(&filter),
        0,
        40,
    );
    let value: Json = opengrid_json::from_str(&query).expect("valid JSON");

    assert_eq!(
        value["filter"],
        json!({ "and": [
            { "field": "customer", "op": "contains", "value": "Al" },
            // A number, not the string "2" — which is what made numeric
            // filters a type error before this point.
            { "field": "qty", "op": "gt", "value": 2 },
            // A decimal stays a string so no precision is lost.
            { "field": "amount", "op": "lte", "value": "10.50" },
            { "field": "ordered_on", "op": "eq", "value": "2026-01-01" },
            { "field": "flag", "op": "eq", "value": true }
        ]})
    );
}

/// The two operators that take no value become their own filter nodes.
#[test]
fn the_null_operators_need_no_value() {
    use opengrid_json::{Json, json};
    let entries = [
        entry("customer", "is_null", ""),
        entry("qty", "is_not_null", ""),
    ];
    let filter = filter_expr(&entries, &typed_schema())
        .expect("no problems")
        .expect("a filter");
    let query = query_json(
        "orders",
        &["customer".to_owned()],
        &[],
        Some(&filter),
        0,
        40,
    );
    let value: Json = opengrid_json::from_str(&query).expect("valid JSON");
    assert_eq!(
        value["filter"],
        json!({ "and": [
            { "field": "customer", "op": "is_null" },
            { "field": "qty", "op": "is_not_null" }
        ]})
    );
}

/// An input the column cannot hold never becomes a query — the user hears
/// about it instead of the engine.
#[test]
fn an_impossible_value_is_a_problem_not_a_query() {
    let schema = typed_schema();
    for (column, text) in [
        ("qty", "zwei"),
        ("qty", "2.5"),
        ("amount", "10,50"),
        ("ordered_on", "01.01.2026"),
        ("flag", "vielleicht"),
    ] {
        let problems = filter_expr(&[entry(column, "eq", text)], &schema)
            .expect_err(&format!("{column} = {text:?} must be refused"));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].column, column);
        assert_eq!(problems[0].value, text);
    }
}

/// Blank entries are skipped; an all-blank input clears the filter.
#[test]
fn blank_filter_entries_do_not_build_a_filter() {
    let schema = typed_schema();
    assert_eq!(filter_expr(&[], &schema), Ok(None));
    assert_eq!(
        filter_expr(&[entry("customer", "eq", "  ")], &schema),
        Ok(None)
    );
    assert!(
        filter_expr(&[entry("customer", "eq", "DE")], &schema)
            .unwrap()
            .is_some()
    );
}
