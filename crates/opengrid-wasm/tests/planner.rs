//! The browser planner's API, driven on the host.
//!
//! `Planner` is what a page uses to split a query between a remote source and
//! the engine in the tab. The loop is three steps — plan, send, finish — and it
//! is all JSON, so it can be run here without a browser: a second `Engine`
//! stands in for the remote source, and the answer must match what one engine
//! alone would have said.

use opengrid_wasm::{Engine, Planner};

const ORDERS_CSV: &str = include_str!("../../opengrid-conformance/data/orders.csv");
const ORDERS_SCHEMA: &str = include_str!("../../opengrid-conformance/data/orders.schema.json");

/// Everything false but the named capabilities.
fn capabilities(can: &[&str]) -> String {
    let flags: Vec<String> = [
        "filter",
        "sort",
        "group",
        "aggregate",
        "paging",
        "pivot",
        "calculated_fields",
        "streaming",
    ]
    .iter()
    .map(|name| format!("\"{name}\":{}", can.contains(name)))
    .collect();
    format!("{{{}}}", flags.join(","))
}

fn engine() -> Engine {
    let mut engine = Engine::new();
    engine
        .load_csv("orders", ORDERS_CSV.as_bytes(), ORDERS_SCHEMA)
        .expect("the dataset loads");
    engine
}

/// The whole loop: plan, let the "remote" answer, finish here.
fn hybrid(planner: &Planner, remote: &Engine, query: &str, mode: &str) -> (String, String) {
    let plan: opengrid_json::Json = opengrid_json::from_str(
        &planner
            .plan_json(query, mode)
            .unwrap_or_else(|_| panic!("planning {query} in mode {mode:?}")),
    )
    .expect("the plan is JSON");

    let partial = remote
        .execute_result(&plan["source"].to_string())
        .expect("the remote answers its half");
    let partial_json = opengrid_datasource::wire::result_to_json(&partial);

    let describe = plan["describe"].as_str().expect("a description").to_owned();
    if plan["client"].is_null() {
        return (partial_json, describe);
    }
    let finished = planner
        .finish_result(&plan["client"].to_string(), &partial_json)
        .expect("the client half runs");
    (
        opengrid_datasource::wire::result_to_json(&finished),
        describe,
    )
}

const QUERY: &str = r#"{"source":"orders","select":["id","country"],
    "filter":{"field":"country","op":"eq","value":"DE"},
    "sort":[{"field":"id","direction":"asc"}],"offset":2,"limit":5}"#;

/// However the work is divided, the answer is the same answer.
#[test]
fn every_split_gives_the_same_answer() {
    let remote = engine();
    let alone = opengrid_datasource::wire::result_to_json(
        &remote.execute_result(QUERY).expect("one engine answers"),
    );

    let splits = [
        (capabilities(&["filter", "sort", "paging"]), "auto"),
        (capabilities(&["filter", "sort"]), "auto"),
        (capabilities(&["filter"]), "auto"),
        (capabilities(&[]), "auto"),
        // The mode overrides what the capabilities would have allowed.
        (capabilities(&["filter", "sort", "paging"]), "local"),
        (capabilities(&["filter", "sort", "paging"]), "remote"),
        (capabilities(&["filter", "sort", "paging"]), "hybrid"),
    ];

    for (caps, mode) in splits {
        let planner = Planner::build(ORDERS_SCHEMA, &caps, "auto").expect("a planner");
        let (answer, describe) = hybrid(&planner, &remote, QUERY, mode);
        assert_eq!(answer, alone, "mode {mode:?} with {caps}: {describe}");
    }
}

/// The plan is readable — this is the string a developer tool shows.
#[test]
fn the_plan_says_who_does_what() {
    let remote = engine();
    let planner =
        Planner::build(ORDERS_SCHEMA, &capabilities(&["filter"]), "auto").expect("planner");

    let (_, describe) = hybrid(&planner, &remote, QUERY, "");
    assert_eq!(describe, "source: filter | client: sort · page");

    let planner = Planner::build(
        ORDERS_SCHEMA,
        &capabilities(&["filter", "sort", "paging"]),
        "auto",
    )
    .expect("planner");
    let (_, describe) = hybrid(&planner, &remote, QUERY, "");
    assert_eq!(describe, "source: filter · sort · page | client: —");

    // `local` is the other extreme, on the very same source.
    let (_, describe) = hybrid(&planner, &remote, QUERY, "local");
    assert_eq!(describe, "source: scan | client: filter · sort · page");
}

/// `remote` refuses rather than quietly finishing the work in the tab.
#[test]
fn remote_mode_refuses_what_the_source_cannot_do() {
    let planner =
        Planner::build(ORDERS_SCHEMA, &capabilities(&["filter"]), "auto").expect("planner");
    assert!(
        planner.plan_json(QUERY, "remote").is_err(),
        "this source cannot sort, and mode=remote must say so"
    );
}

/// A misspelt mode is an error, not a silent fallback to another one.
#[test]
fn an_unknown_mode_is_refused() {
    assert!(Planner::build(ORDERS_SCHEMA, &capabilities(&[]), "hybrd").is_err());
    let planner = Planner::build(ORDERS_SCHEMA, &capabilities(&[]), "auto").expect("planner");
    assert!(planner.plan_json(QUERY, "server").is_err());
}

/// A grouped query survives the split too: the source hands over the raw
/// columns the client needs, not the columns the query selected.
#[test]
fn a_grouped_query_splits_and_still_adds_up() {
    let remote = engine();
    let query = r#"{"source":"orders","select":["country","total"],
        "group":["country"],
        "aggregate":[{"field":"amount","fn":"sum","as":"total"}],
        "sort":[{"field":"total","direction":"desc"}]}"#;
    let alone = opengrid_datasource::wire::result_to_json(
        &remote.execute_result(query).expect("one engine answers"),
    );

    let planner = Planner::build(ORDERS_SCHEMA, &capabilities(&["filter", "paging"]), "auto")
        .expect("planner");
    let plan: opengrid_json::Json =
        opengrid_json::from_str(&planner.plan_json(query, "").expect("a plan")).expect("JSON");
    assert_eq!(
        plan["source"]["select"],
        opengrid_json::json!(["country", "amount"]),
        "the group key and the column the sum reads"
    );

    let (answer, describe) = hybrid(&planner, &remote, query, "");
    assert_eq!(describe, "source: scan | client: group · aggregate · sort");
    assert_eq!(answer, alone);
}

/// The same loop in the binary form (E35): the remote answers bytes, the
/// planner finishes over bytes — and the answer is the one engine alone gives.
#[test]
fn every_split_gives_the_same_answer_in_the_binary_form() {
    let remote = engine();
    let alone = opengrid_datasource::wire::result_to_json(
        &remote.execute_result(QUERY).expect("one engine answers"),
    );
    let as_json = |bytes: &[u8]| {
        let (table, total_count) = opengrid_columns::wire::decode_result(bytes).expect("bytes");
        opengrid_datasource::wire::result_to_json(&opengrid_datasource::QueryResult::new(
            table.schema().clone(),
            table.to_values(),
            total_count,
        ))
    };

    for caps in [
        capabilities(&["filter", "sort", "paging"]),
        capabilities(&["filter"]),
        capabilities(&[]),
    ] {
        let planner = Planner::build(ORDERS_SCHEMA, &caps, "auto").expect("a planner");
        let plan: opengrid_json::Json =
            opengrid_json::from_str(&planner.plan_json(QUERY, "").unwrap()).unwrap();
        let partial = remote
            .execute_columns(&plan["source"].to_string())
            .expect("the remote answers its half");
        let answer = if plan["client"].is_null() {
            partial
        } else {
            planner
                .finish_columns(&plan["client"].to_string(), &partial)
                .expect("the client half runs")
        };
        assert_eq!(as_json(&answer), alone, "{caps}");
    }
}

/// An answer the source cut at its own limit is refused, in both forms: the
/// rest of the query would be computed on some of the rows (issue #697).
#[test]
fn a_truncated_source_answer_is_refused() {
    let remote = engine();
    let planner = Planner::build(ORDERS_SCHEMA, &capabilities(&[]), "auto").expect("planner");
    let query = r#"{"source":"orders","select":[],
        "aggregate":[{"field":"id","fn":"count","as":"n"}]}"#;
    let plan: opengrid_json::Json =
        opengrid_json::from_str(&planner.plan_json(query, "").expect("a plan")).expect("JSON");
    let client = plan["client"].to_string();

    // What a server with `max_limit` 10 answers to the source half.
    let cut = r#"{"source":"orders","select":["id"],"sort":[{"field":"id"}],"limit":10}"#;
    let json =
        opengrid_datasource::wire::result_to_json(&remote.execute_result(cut).expect("ten rows"));
    let bytes = remote.execute_columns(cut).expect("ten rows");

    for error in [
        planner.finish_result(&client, &json).map(|_| ()),
        planner.finish_columns(&client, &bytes).map(|_| ()),
    ] {
        let error = error.expect_err("ten of fifty rows are not the answer");
        assert!(error.contains("10 of the 50 rows"), "{error}");
    }
}

/// An aggregate that is not in `select` is still in the output, also when the
/// source aggregates and only the sort is left for here (issue #697).
#[test]
fn an_unselected_aggregate_survives_the_split() {
    let remote = engine();
    let planner = Planner::build(
        ORDERS_SCHEMA,
        &capabilities(&["filter", "group", "aggregate", "paging"]),
        "auto",
    )
    .expect("planner");
    for sort in ["total", "country"] {
        let query = format!(
            r#"{{"source":"orders","select":["country"],"group":["country"],
                "aggregate":[{{"field":"amount","fn":"sum","as":"total"}}],
                "sort":[{{"field":"{sort}"}}]}}"#
        );
        let alone = opengrid_datasource::wire::result_to_json(
            &remote.execute_result(&query).expect("one engine answers"),
        );
        let (answer, describe) = hybrid(&planner, &remote, &query, "");
        assert_eq!(describe, "source: group · aggregate | client: sort");
        assert_eq!(answer, alone, "sorted by {sort}");
    }
}

/// `count(*)` alone reads no column, and the rows still have to come (issue #697).
#[test]
fn a_lone_count_is_counted_here() {
    let remote = engine();
    let query = r#"{"source":"orders","select":[],"aggregate":[{"fn":"count","as":"n"}]}"#;
    let alone = opengrid_datasource::wire::result_to_json(
        &remote.execute_result(query).expect("one engine answers"),
    );
    let planner = Planner::build(ORDERS_SCHEMA, &capabilities(&[]), "auto").expect("planner");
    let (answer, describe) = hybrid(&planner, &remote, query, "");
    assert_eq!(describe, "source: scan | client: aggregate");
    assert_eq!(answer, alone);
}
