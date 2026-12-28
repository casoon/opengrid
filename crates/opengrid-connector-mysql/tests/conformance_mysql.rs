//! The conformance suite against a real MySQL 8 (issue #501): the same cases
//! and expectations as for the engine, PostgreSQL and SQLite, through the
//! connector.

mod my;

use opengrid_conformance::{Report, block_on};
use opengrid_connector::{AsSource, Connector, LocalConnector};
use opengrid_connector_mysql::MySqlConnector;

/// The cases that read the fixture's one NaN, which a `DOUBLE` cannot hold
/// (it goes in as NULL). Every other case has to agree.
const READS_THE_NAN: &[&str] = &[
    "s7-nan-is-not-null-in-comparisons",
    "s7-nan-sorts-after-numbers",
    "s7-nan-sorts-before-numbers-descending",
    "p11-a-nan-total-is-not-a-null-total",
];

/// The report, without the failures of the cases named in `excused`.
fn without(report: Report, excused: &[&str]) -> Report {
    let failures = report
        .failures
        .into_iter()
        .filter(|failure| !excused.iter().any(|id| failure.starts_with(id)))
        .collect();
    Report { failures, ..report }
}

async fn connector(table: &str, schema_file: &str, csv: &str) -> Option<MySqlConnector> {
    let url = my::url()?;
    let schema = my::schema_of(schema_file);
    let mut connection = my::connect(&url).await;
    my::create(&mut connection, &schema, table, csv).await;
    Some(MySqlConnector::connect(&url, table, schema).expect("a connector"))
}

#[tokio::test]
async fn mysql_answers_every_case() {
    let Some(mysql) = connector("og_conformance_orders", "orders.schema.json", "orders.csv").await
    else {
        return;
    };
    let report = without(
        opengrid_conformance::check_source(&AsSource(&mysql)).await,
        READS_THE_NAN,
    );
    println!("conformance (MySQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 50, "{report}");
}

/// A list is a JSON array: `MEMBER OF`, `JSON_CONTAINS` and `JSON_LENGTH`
/// answer `has`, `has_all` and `is_empty` as the engine does (L1–L6).
#[tokio::test]
async fn mysql_answers_every_list_case() {
    let Some(mysql) = connector("og_conformance_lists", "lists.schema.json", "lists.csv").await
    else {
        return;
    };
    let report = opengrid_conformance::check_lists(&AsSource(&mysql)).await;
    println!("list conformance (MySQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 20, "{report}");
}

/// `icontains` and `istarts_with` are the engine's over MySQL's rows (S5a).
#[tokio::test]
async fn mysql_folds_case_like_the_engine() {
    let Some(mysql) = connector("og_conformance_words", "words.schema.json", "words.csv").await
    else {
        return;
    };
    let report = opengrid_conformance::check_words(&AsSource(&mysql)).await;
    println!("case-folding conformance (MySQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 10, "{report}");
}

/// A sort by a locale (S4a): MySQL's collation where it has one, ties by bytes.
#[tokio::test]
async fn mysql_sorts_by_a_locale_like_the_engine() {
    let Some(mysql) = connector(
        "og_conformance_collation",
        "collation.schema.json",
        "collation.csv",
    )
    .await
    else {
        return;
    };
    let report = opengrid_conformance::check_collation(&AsSource(&mysql)).await;
    println!("collation conformance (MySQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 18, "{report}");
}

/// The pivot cases, level by level, against the engine, cell by cell.
#[tokio::test]
async fn mysql_answers_every_pivot_case_like_the_engine() {
    use opengrid_conformance::{FLOAT_TOLERANCE, fixture_csv, fixture_schema, suite_dir};
    use opengrid_pivot::{PivotLimits, PivotQuery};
    use opengrid_types::Value;

    let Some(mysql) = connector("og_conformance_pivot", "orders.schema.json", "orders.csv").await
    else {
        return;
    };
    let engine =
        LocalConnector::from_csv(&fixture_csv(), &suite_dir().join("data/orders.schema.json"))
            .expect("the engine");
    let schema = fixture_schema();
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(suite_dir().join("pivot-cases"))
        .expect("the pivot cases")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();

    let mut differences = Vec::new();
    for path in &paths {
        let text = std::fs::read_to_string(path).expect("read case");
        let case: opengrid_json::Json = opengrid_json::from_str(&text).expect("JSON");
        let id = case["id"].as_str().expect("an id");
        if READS_THE_NAN.contains(&id) {
            continue;
        }
        let pivot: PivotQuery = opengrid_json::FromJson::from_json(&case["pivot"])
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        let validated = pivot
            .validate(
                &schema,
                &PivotLimits::default(),
                &opengrid_query::Limits::default(),
            )
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        let expected = block_on(engine.pivot(&validated)).expect("the engine answers");
        let actual = mysql
            .pivot(&validated)
            .await
            .unwrap_or_else(|error| panic!("{id}: MySQL: {error}"));
        if actual.columns != expected.columns || actual.row_levels != expected.row_levels {
            differences.push(format!("{id}: the columns or the levels differ"));
            continue;
        }
        for (column, (ours, theirs)) in actual
            .data
            .columns
            .iter()
            .zip(&expected.data.columns)
            .enumerate()
        {
            for (row, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                let same = match (ours, theirs) {
                    (Value::Float64(a), Value::Float64(b)) => {
                        (a.is_nan() && b.is_nan())
                            || (a - b).abs() <= FLOAT_TOLERANCE * b.abs().max(1.0)
                    }
                    _ => ours == theirs,
                };
                if !same {
                    differences.push(format!(
                        "{id}, row {row}, column {column}: engine {theirs:?}, MySQL {ours:?}"
                    ));
                }
            }
        }
    }
    println!(
        "pivot conformance (MySQL against the engine): {} cases, {} differences",
        paths.len(),
        differences.len()
    );
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(paths.len() >= 20, "the suite shrank");
}

/// A filter MySQL can say in part (`icontains` is the engine's): the rest still
/// narrows the rows it sends, so the bound on them counts the narrow set.
#[tokio::test]
async fn mysql_keeps_the_parts_of_a_filter_it_can_say() {
    use opengrid_query::{Limits, Query};

    let Some(mysql) = connector("og_partial_filter", "words.schema.json", "words.csv").await else {
        return;
    };
    let mysql = mysql.max_engine_rows(3);
    let query: Query = opengrid_json::from_str(
        r#"{"source":"t","select":["id"],"sort":[{"field":"id"}],
            "filter":{"and":[
              {"field":"id","op":"lte","value":3},
              {"field":"word","op":"icontains","value":"müller"}]}}"#,
    )
    .expect("a query");
    let query = query
        .validate(&my::schema_of("words.schema.json"), &Limits::default())
        .expect("valid");
    let answer = mysql
        .execute(query)
        .await
        .expect("three rows, not thirteen");
    assert_eq!(answer.row_count(), 3);
}

/// The server lets an alias have the name of a column its caller cannot see
/// (issue #748): the row filter and a derived group key still read the column,
/// the sort the alias.
#[tokio::test]
async fn an_alias_may_shadow_a_column_the_caller_cannot_see() {
    use opengrid_query::{Limits, Query, ValidatedFilter};
    use opengrid_types::Schema;

    let Some(mysql) = connector("og_hidden_alias", "orders.schema.json", "orders.csv").await else {
        return;
    };
    let engine = LocalConnector::from_csv(
        &opengrid_conformance::fixture_csv(),
        &opengrid_conformance::suite_dir().join("data/orders.schema.json"),
    )
    .expect("the engine");
    let schema = my::schema_of("orders.schema.json");
    let visible = schema
        .fields()
        .iter()
        .filter(|field| !["country", "ordered_on"].contains(&field.name.as_str()))
        .cloned()
        .collect();
    let visible = Schema::new(visible).materialized();
    let validated = |text: &str, schema: &Schema| {
        let query: Query = opengrid_json::from_str(text).expect("a query");
        query.validate(schema, &Limits::default()).expect("valid")
    };
    let tenant: Option<ValidatedFilter> = validated(
        r#"{"source":"t","select":["id"],"filter":{"field":"country","op":"eq","value":"DE"}}"#,
        &schema,
    )
    .filter;

    for alias in ["country", "ordered_on"] {
        for group in ["customer", "ordered_year"] {
            let mut query = validated(
                &format!(
                    r#"{{"source":"t","select":["{group}","{alias}"],"group":["{group}"],
                        "aggregate":[{{"fn":"sum","field":"qty","as":"{alias}"}}],
                        "sort":[{{"field":"{alias}","direction":"desc"}},{{"field":"{group}"}}]}}"#
                ),
                &visible,
            );
            query.filter = tenant.clone();
            let expected = block_on(engine.execute(query.clone())).expect("the engine answers");
            assert!(expected.row_count() > 1, "{alias}, {group}");
            let actual = mysql
                .execute(query)
                .await
                .unwrap_or_else(|error| panic!("{alias}, {group}: {error}"));
            assert_eq!(actual.columns, expected.columns, "{alias}, {group}");
            assert_eq!(actual.total_count, expected.total_count, "{alias}, {group}");
        }
    }
}

/// A sum past the type rule S12 gives it is an error, not the largest number
/// that fits.
#[tokio::test]
async fn a_sum_that_does_not_fit_is_an_error() {
    use mysql_async::prelude::Queryable;
    use opengrid_query::{Limits, Query};

    let Some(url) = my::url() else {
        return;
    };
    let table = "og_sum_overflow";
    let mut connection = my::connect(&url).await;
    for sql in [
        format!("DROP TABLE IF EXISTS {table}"),
        format!("CREATE TABLE {table} (whole BIGINT, exact DECIMAL(38,0))"),
        format!(
            "INSERT INTO {table} VALUES (9223372036854775807, {nines}), (1, 1)",
            nines = "9".repeat(38)
        ),
    ] {
        connection.query_drop(sql).await.expect("the table");
    }
    let schema: opengrid_types::Schema = opengrid_json::from_str(
        r#"{"fields":[{"name":"whole","type":"int64","nullable":true},
             {"name":"exact","type":{"decimal":{"precision":38,"scale":0}},"nullable":true}]}"#,
    )
    .expect("a schema");
    let mysql = MySqlConnector::connect(&url, table, schema.clone()).expect("a connector");
    for field in ["whole", "exact"] {
        let query: Query = opengrid_json::from_str(&format!(
            r#"{{"source":"t","aggregate":[{{"fn":"sum","as":"s","field":"{field}"}}]}}"#
        ))
        .expect("a query");
        let query = query.validate(&schema, &Limits::default()).expect("valid");
        let answer = mysql.execute(query).await;
        assert!(answer.is_err(), "{field}: {:?}", answer.map(|a| a.columns));
    }
    my::drop_table(&mut connection, table).await;
}
