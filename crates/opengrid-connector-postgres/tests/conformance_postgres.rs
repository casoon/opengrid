//! The conformance suite against a real PostgreSQL.
//!
//! This is the test risk R4 exists for: the same 48 cases, the same expectations,
//! answered once by the local engine in the browser and once by a database, and
//! the two must agree exactly — NULL ordering, binary collation, exact decimals,
//! NaN, microseconds and the NFC/NFD pair included.
//!
//! # Getting a database
//!
//! The tests need one and **skip themselves** when there is none, so
//! `just check` stays runnable on a machine without PostgreSQL. Set
//! `OPENGRID_TEST_PG` to a libpq connection string, or have a local server that
//! the usual `PG*` environment variables reach.
//!
//! Every run creates its own table with a unique name and drops it afterwards,
//! so a shared database is safe and two runs do not collide.

mod pg;

use opengrid_conformance::{RowOrder, Table, block_on, compare};
use opengrid_connector::AsSource;
use opengrid_connector_postgres::PostgresConnector;
use opengrid_datasource::{QueryResult, SendDataSource};

/// A result as the suite's comparison sees it.
fn as_table(result: &QueryResult) -> Table {
    let columns = result
        .schema
        .fields()
        .iter()
        .map(|field| field.name.clone())
        .collect();
    let rows = (0..result.row_count())
        .map(|row| result.columns.iter().map(|c| c[row].clone()).collect())
        .collect();
    Table::new(columns, rows)
}

/// **The point of this plan point:** 48/48, against a database.
#[tokio::test]
async fn postgresql_answers_every_conformance_case() {
    let Some((client, url)) = pg::connect().await else {
        return;
    };
    let schema = pg::schema();
    let table = pg::create_fixture(&client, &schema, "opengrid_conformance_cases").await;

    // Through the contract the server uses (issue #45) and the suite's own
    // runner for connector authors (issue #47).
    let source = PostgresConnector::connect(&url, &table, schema).expect("a source");
    let report = opengrid_conformance::check_source(&AsSource(&source)).await;
    let (ran, failures) = (report.cases, report.failures);

    client
        .batch_execute(&format!("DROP TABLE \"{table}\";"))
        .await
        .expect("drop table");

    let version: String = client
        .query_one("select version()", &[])
        .await
        .map(|row| row.get(0))
        .unwrap_or_default();
    println!(
        "conformance against {}: {ran} cases, {} failures",
        version.split(" on ").next().unwrap_or("PostgreSQL"),
        failures.len()
    );
    assert_eq!(ran, 58, "the suite has 58 cases");
    assert!(
        failures.is_empty(),
        "{} of {ran} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The differential test of risk R4: the same query, both engines, cell by cell.
///
/// Beyond the 48 cases, over generated queries — every operator against every
/// column type, which is where a compiler quietly disagrees with the engine.
#[tokio::test]
async fn both_engines_answer_the_same_thing() {
    use opengrid_query::{Limits, Query};

    let Some((client, url)) = pg::connect().await else {
        return;
    };
    let schema = pg::schema();
    let table = pg::create_fixture(&client, &schema, "opengrid_conformance_diff").await;
    let remote = PostgresConnector::connect(&url, &table, schema.clone()).expect("a source");

    let local = pg::local_source(&schema);

    // One literal per column type that exists in the data set.
    let probes: &[(&str, &str)] = &[
        ("id", "25"),
        ("customer", "\"Alpha\""),
        ("country", "\"DE\""),
        ("amount", "\"10.00\""),
        ("qty", "5"),
        ("ratio", "1.5"),
        ("note", "\"\""),
        ("ordered_on", "\"2024-12-31\""),
        ("created_at", "\"2024-06-01T12:00:00.000000Z\""),
    ];
    let operators = ["eq", "ne", "lt", "lte", "gt", "gte"];

    let mut failures = Vec::new();
    let mut ran = 0;
    for (column, literal) in probes {
        for op in operators {
            let json = format!(
                r#"{{"source":"orders","select":["id"],
                     "filter":{{"field":"{column}","op":"{op}","value":{literal}}},
                     "sort":[{{"field":"id","direction":"asc"}}]}}"#
            );
            let query: Query = opengrid_json::from_str(&json).expect("a query");
            let Ok(validated) = query.validate(&schema, &Limits::default()) else {
                // Not every operator fits every type — the validator says so, and
                // that is a case the compiler never sees.
                continue;
            };
            ran += 1;

            let here = block_on(SendDataSource::execute(&local, validated.clone()))
                .expect("the local engine answers");
            let there = SendDataSource::execute(&remote, validated)
                .await
                .unwrap_or_else(|error| panic!("{column} {op}: {error}"));

            if let Err(difference) = compare(&as_table(&here), &as_table(&there), RowOrder::Ordered)
            {
                failures.push(format!("{column} {op}: {difference}"));
            }
            if here.total_count != there.total_count {
                failures.push(format!(
                    "{column} {op}: total_count {} here, {} there",
                    here.total_count, there.total_count
                ));
            }
        }
    }

    client
        .batch_execute(&format!("DROP TABLE \"{table}\";"))
        .await
        .expect("drop table");

    println!(
        "differential: {ran} comparisons, {} failures",
        failures.len()
    );
    assert!(ran >= 40, "expected a broad sweep, ran {ran}");
    assert!(
        failures.is_empty(),
        "{} of {ran} comparisons differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The case-folding cases (issue #323, rule S5a) against a real PostgreSQL:
/// `lower` under ICU's root collation folds as the engine does — German, Turkish
/// and a final sigma — whatever collation the database was made with.
#[tokio::test]
async fn postgresql_folds_case_like_the_engine() {
    let Some((client, url)) = pg::connect().await else {
        return;
    };
    let schema = opengrid_conformance::words_schema();
    let table =
        pg::create_fixture_of(&client, &schema, "opengrid_conformance_words", "words.csv").await;

    let source = PostgresConnector::connect(&url, &table, schema).expect("a source");
    let report = opengrid_conformance::check_words(&AsSource(&source)).await;

    client
        .batch_execute(&format!("DROP TABLE \"{table}\";"))
        .await
        .expect("drop table");
    println!("case-folding conformance (PostgreSQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 10, "{report}");
}

/// The list cases (issue #185) against a real PostgreSQL: arrays, `= ANY`,
/// `@>` and `cardinality` answer as the engine does — a NULL array unknown,
/// the empty array empty, order and repeats kept on the way out.
#[tokio::test]
async fn postgresql_answers_every_list_case() {
    let Some((client, url)) = pg::connect().await else {
        return;
    };
    let schema = opengrid_conformance::lists_schema();
    let table =
        pg::create_fixture_of(&client, &schema, "opengrid_conformance_lists", "lists.csv").await;

    let source = PostgresConnector::connect(&url, &table, schema).expect("a source");
    let report = opengrid_conformance::check_lists(&AsSource(&source)).await;

    client
        .batch_execute(&format!("DROP TABLE \"{table}\";"))
        .await
        .expect("drop table");
    println!("list conformance (PostgreSQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 20, "{report}");
}

/// The collation cases (issue #391, rule S4a) against a real PostgreSQL: a sort
/// key with a locale is ICU's collation of it, whatever collation the database
/// and the column were made with.
#[tokio::test]
async fn postgresql_sorts_by_a_locale_like_the_engine() {
    let Some((client, url)) = pg::connect().await else {
        return;
    };
    let schema = opengrid_conformance::collation_schema();
    let table = pg::create_fixture_of(
        &client,
        &schema,
        "opengrid_conformance_collation",
        "collation.csv",
    )
    .await;

    let source = PostgresConnector::connect(&url, &table, schema).expect("a source");
    let report = opengrid_conformance::check_collation(&AsSource(&source)).await;

    client
        .batch_execute(&format!("DROP TABLE \"{table}\";"))
        .await
        .expect("drop table");
    println!("collation conformance (PostgreSQL): {report}");
    report.assert_ok();
    assert!(report.cases >= 18, "{report}");
}

/// Columns the fixture does not have: text under a collation that calls `abc`
/// and `Abc` equal, and arrays that are not `bigint[]` and `text[]` — which
/// `propose` reads as lists all the same.
#[tokio::test]
async fn postgresql_answers_over_the_column_types_it_proposes() {
    use opengrid_query::{Limits, Query};
    use opengrid_types::Schema;

    let Some((client, url)) = pg::connect().await else {
        return;
    };
    let table = "opengrid_conformance_columns";
    let collation = "opengrid_conformance_ci";
    let drop = format!("DROP TABLE IF EXISTS {table}; DROP COLLATION IF EXISTS {collation};");
    client.batch_execute(&drop).await.expect("leftovers");
    client
        .batch_execute(&format!(
            "CREATE COLLATION {collation}
               (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
             CREATE TABLE {table} (id int, word text COLLATE {collation},
                                   small smallint[], plain int[], codes varchar(9)[]);
             INSERT INTO {table} VALUES
               (1, 'abc', '{{1,2}}', '{{1,2}}', '{{a,b}}'),
               (2, 'Abc', '{{2}}', '{{2}}', '{{b}}'),
               (3, 'abc', NULL, NULL, NULL);"
        ))
        .await
        .expect("create table");
    let schema: Schema = opengrid_json::from_str(
        r#"{"fields":[{"name":"id","type":"int64","nullable":false},
             {"name":"word","type":"utf8","nullable":true},
             {"name":"small","type":"list<int64>","nullable":true},
             {"name":"plain","type":"list<int64>","nullable":true},
             {"name":"codes","type":"list<utf8>","nullable":true}]}"#,
    )
    .expect("a schema");
    let source = PostgresConnector::connect(&url, table, schema.clone()).expect("a source");

    let cases = [
        (
            r#"{"source":"t","select":["word"],"group":["word"],
                "aggregate":[{"fn":"count","as":"n"}],"sort":[{"field":"word"}]}"#,
            r#"[["Abc","abc"],[1,2]]"#,
        ),
        (
            r#"{"source":"t","select":["id"],"sort":[{"field":"id"}],
                "filter":{"field":"small","op":"has_all","value":[1,2]}}"#,
            "[[1]]",
        ),
        (
            r#"{"source":"t","select":["id"],"sort":[{"field":"id"}],
                "filter":{"field":"plain","op":"has_all","value":[2]}}"#,
            "[[1,2]]",
        ),
        (
            r#"{"source":"t","select":["id"],"sort":[{"field":"id"}],
                "filter":{"field":"codes","op":"has_all","value":["b","a"]}}"#,
            "[[1]]",
        ),
        (
            r#"{"source":"t","select":["id"],"sort":[{"field":"id"}],
                "filter":{"field":"codes","op":"has","value":"b"}}"#,
            "[[1,2]]",
        ),
    ];
    let mut answers = Vec::new();
    for (json, _) in &cases {
        let query: Query = opengrid_json::from_str(json).expect("a query");
        let query = query.validate(&schema, &Limits::default()).expect("valid");
        answers.push(
            SendDataSource::execute(&source, query)
                .await
                .map(|result| opengrid_json::to_string(&result.columns))
                .map_err(|error| error.to_string()),
        );
    }
    client.batch_execute(&drop).await.expect("drop table");
    for ((json, expected), answer) in cases.iter().zip(answers) {
        assert_eq!(answer.as_deref(), Ok(*expected), "{json}");
    }
}
