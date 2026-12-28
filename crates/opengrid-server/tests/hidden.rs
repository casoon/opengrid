//! A column outside `allowed_fields` does not exist for the caller (issue
//! #748): its name is free for an alias, a flat tree does not trip over it, and
//! the mandatory row filter costs none of the caller's nesting depth. Against
//! the engine, SQLite and PostgreSQL — an alias that shadows a column of the
//! table is the database's to tell apart.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use opengrid_connector::{
    BoxFuture, Connector, DataSourceCapabilities, DataSourceError, FromSource, PivotResult,
    QueryResult, Schema, ValidatedPivotQuery, ValidatedQuery,
};
use opengrid_connector_sqlite::{Connection, SqliteConnector, create_table, insert};
use opengrid_engine::datasource::LocalDataSource;
use opengrid_engine::ingest::{CsvOptions, load_csv};
use opengrid_json::Json;
use opengrid_server::{RowFilter, Server, SourcePolicy};
use tower::ServiceExt;

const TOKEN: &str = "hidden-token";

/// `tenant`, `level` and `ordered_on` are hidden; `ordered_year`, derived from
/// the last of them, is not.
const SCHEMA: &str = r#"{ "fields": [
    { "name": "id", "type": "int64", "nullable": false },
    { "name": "parent_id", "type": "int64", "nullable": true },
    { "name": "customer", "type": "utf8", "nullable": true },
    { "name": "amount", "type": "int64", "nullable": true },
    { "name": "tenant", "type": "utf8", "nullable": true },
    { "name": "level", "type": "int64", "nullable": true },
    { "name": "ordered_on", "type": "date", "nullable": true },
    { "name": "ordered_year", "type": "int64", "nullable": true,
      "from": { "part": "year", "field": "ordered_on" } }
] }"#;
const VISIBLE: [&str; 5] = ["id", "parent_id", "customer", "amount", "ordered_year"];

/// Tenant A sells more to Ann, everyone together more to Bob: an answer or an
/// order over other rows than A's shows.
const ROWS: &str = "id,parent_id,customer,amount,tenant,level,ordered_on
1,\\N,Ann,10,A,1,2024-05-01
2,1,Bob,20,A,2,2024-06-01
3,1,Ann,40,A,2,2025-01-01
4,\\N,Ann,1000,B,1,2024-01-01
5,1,Bob,2000,B,2,2025-02-01
";

/// A connector picked at run time, as the builder takes one.
struct Shared(Arc<dyn Connector>);

impl Connector for Shared {
    fn schema(&self) -> BoxFuture<'_, Result<Schema, DataSourceError>> {
        self.0.schema()
    }
    fn capabilities(&self) -> DataSourceCapabilities {
        self.0.capabilities()
    }
    fn execute(
        &self,
        query: ValidatedQuery,
    ) -> BoxFuture<'_, Result<QueryResult, DataSourceError>> {
        self.0.execute(query)
    }
    fn pivot<'a>(
        &'a self,
        pivot: &'a ValidatedPivotQuery,
    ) -> BoxFuture<'a, Result<PivotResult, DataSourceError>> {
        self.0.pivot(pivot)
    }
    fn tree<'a>(
        &'a self,
        query: &'a ValidatedQuery,
    ) -> BoxFuture<'a, Result<QueryResult, DataSourceError>> {
        self.0.tree(query)
    }
}

/// The rows behind every connector there is, SQL trees pushed down and not.
/// `table` is this test's own: the tests run side by side.
async fn sources(table: &str) -> Vec<(&'static str, Arc<dyn Connector>)> {
    let schema: Schema = opengrid_json::from_str(SCHEMA).expect("the schema");
    let loaded = load_csv(ROWS.as_bytes(), &schema, CsvOptions::default()).expect("the rows");
    let rows = QueryResult::new(schema.clone(), loaded.to_values(), 0);
    let mut sources: Vec<(&'static str, Arc<dyn Connector>)> =
        vec![("engine", Arc::new(FromSource(LocalDataSource::new(loaded))))];
    for (kind, pushdown) in [("sqlite", false), ("sqlite, trees in SQL", true)] {
        let mut connection = Connection::open_in_memory().expect("a database");
        create_table(&connection, table, &schema).expect("the table");
        insert(&mut connection, table, &schema, &rows).expect("the rows");
        let connector = SqliteConnector::new(connection, table, schema.clone())
            .expect("a connector")
            .with_tree_pushdown(pushdown);
        sources.push((kind, Arc::new(connector)));
    }

    let url = std::env::var("OPENGRID_TEST_PG")
        .unwrap_or_else(|_| "host=localhost dbname=postgres".to_owned());
    match tokio_postgres::connect(&url, tokio_postgres::NoTls).await {
        Err(error) => eprintln!("skipping PostgreSQL: {error}"),
        Ok((client, connection)) => {
            tokio::spawn(async move {
                let _ = connection.await;
            });
            let values: Vec<String> = ROWS
                .lines()
                .skip(1)
                .map(|line| {
                    let cells: Vec<String> = line
                        .split(',')
                        .map(|cell| match cell {
                            "\\N" => "NULL".to_owned(),
                            cell => format!("'{cell}'"),
                        })
                        .collect();
                    format!("({})", cells.join(", "))
                })
                .collect();
            client
                .batch_execute(&format!(
                    "DROP TABLE IF EXISTS \"{table}\";
                     CREATE TABLE \"{table}\" (id bigint, parent_id bigint, customer text,
                         amount bigint, tenant text, level bigint, ordered_on date);
                     INSERT INTO \"{table}\" VALUES {};",
                    values.join(", ")
                ))
                .await
                .expect("the table");
            for (kind, pushdown) in [("postgres", false), ("postgres, trees in SQL", true)] {
                let connector = opengrid_connector_postgres::PostgresConnector::connect(
                    &url,
                    table,
                    schema.clone(),
                )
                .expect("a source")
                .with_tree_pushdown(pushdown);
                sources.push((kind, Arc::new(connector)));
            }
        }
    }
    sources
}

async fn app(connector: Arc<dyn Connector>) -> axum::Router {
    Server::builder()
        .token(TOKEN, [("tenant", "A")])
        .source(
            "orders",
            Shared(connector),
            SourcePolicy {
                allowed_fields: VISIBLE.map(String::from).to_vec(),
                row_filter: Some(RowFilter::new("tenant", "eq", ":tenant")),
            },
        )
        .build()
        .await
        .expect("a server")
        .router()
}

async fn post(app: &axum::Router, path: &str, body: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = app.clone().oneshot(request).await.expect("an answer");
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

/// The values of the answer's column `at`, as JSON text.
fn values(answer: &Json, at: usize) -> String {
    opengrid_json::to_string(&answer["columns"][at]["values"])
}

/// An alias that is a hidden column's name is an alias like any other: the
/// answer is the one under a name nothing has, over the tenant's rows only.
#[tokio::test]
async fn an_alias_may_be_a_hidden_columns_name() {
    // Each with the values its second column (or its only one) must have.
    let queries = [
        (
            r#"{"source":"orders","select":["customer","ALIAS"],"group":["customer"],
                "aggregate":[{"field":"amount","fn":"sum","as":"ALIAS"}],
                "sort":[{"field":"ALIAS","direction":"desc"}]}"#,
            1,
            "[50,20]",
        ),
        // Grouped by a column that is computed from a hidden one.
        (
            r#"{"source":"orders","select":["ordered_year","ALIAS"],"group":["ordered_year"],
                "aggregate":[{"field":"amount","fn":"sum","as":"ALIAS"}],
                "sort":[{"field":"ordered_year"}],
                "filter":{"field":"ordered_year","op":"gte","value":2024}}"#,
            1,
            "[30,40]",
        ),
        (
            r#"{"source":"orders","select":["ALIAS"],
                "aggregate":[{"field":"customer","fn":"max","as":"ALIAS"}],
                "sort":[{"field":"ALIAS"}]}"#,
            0,
            r#"["Bob"]"#,
        ),
    ];
    let tree = r#"{"source":"orders","select":["id"],"sort":[{"field":"id"}],
        "tree":{"parent":"parent_id","aggregate":[{"field":"amount","fn":"sum","as":"ALIAS"}]}}"#;
    // Ordered by the measure beside a column dimension: an order set (P9).
    let pivot = r#"{"source":"orders","rows":["customer"],"columns":["ordered_year"],
        "values":[{"field":"amount","fn":"sum","as":"ALIAS"}],
        "sort":[{"field":"customer","by":"ALIAS","direction":"desc"}]}"#;

    for (kind, connector) in sources("og_test_hidden_alias").await {
        let app = app(connector).await;
        let ask = async |path: &str, body: &str, alias: &str| {
            let (status, answer) = post(&app, path, &body.replace("ALIAS", alias)).await;
            assert_eq!(status, StatusCode::OK, "{kind}, {alias}: {answer}\n{body}");
            // A pivot names its generated columns after the measure: `tenant_0`.
            answer
                .replace(&format!("\"{alias}\""), "\"ALIAS\"")
                .replace(&format!("\"{alias}_"), "\"ALIAS_")
        };
        for (body, at, expected) in queries {
            let plain = ask("/query/orders", body, "free").await;
            let read: Json = opengrid_json::from_str(&plain).unwrap();
            assert_eq!(values(&read, at), expected, "{kind}: {plain}");
            for alias in ["tenant", "ordered_on", "level"] {
                assert_eq!(
                    ask("/query/orders", body, alias).await,
                    plain,
                    "{kind}, {alias}"
                );
            }
        }

        let plain = ask("/query/orders", tree, "free").await;
        assert!(
            plain.contains("[70]"),
            "{kind}: the one root's subtree: {plain}"
        );
        for alias in ["tenant", "ordered_on"] {
            assert_eq!(
                ask("/query/orders", tree, alias).await,
                plain,
                "{kind}, {alias}"
            );
        }

        let plain = ask("/pivot/orders", pivot, "free").await;
        let read: Json = opengrid_json::from_str(&plain).unwrap();
        let cells = |at| values(&read["result"], at);
        assert_eq!(cells(0), r#"["Ann","Bob",null]"#, "{kind}: {plain}");
        assert_eq!(cells(1), "[10,20,30]", "{kind}: {plain}");
        assert_eq!(cells(2), "[40,null,40]", "{kind}: {plain}");
        for alias in ["tenant", "ordered_on", "level"] {
            assert_eq!(
                ask("/pivot/orders", pivot, alias).await,
                plain,
                "{kind}, {alias}"
            );
        }
    }
}

/// A flat tree adds `level` and `path` to an export, so a visible column of
/// that name is refused — a hidden one is not there to be in the way.
#[tokio::test]
async fn a_flat_tree_does_not_trip_over_a_hidden_column() {
    let flat = r#"{"source":"orders","select":["id"],"sort":[{"field":"id"}],
        "tree":{"parent":"parent_id","flat":true}}"#;
    for (kind, connector) in sources("og_test_hidden_flat").await {
        let (status, body) = post(&app(connector).await, "/query/orders", flat).await;
        assert_eq!(status, StatusCode::OK, "{kind}: {body}");
        let read: Json = opengrid_json::from_str(&body).unwrap();
        assert_eq!(values(&read, 0), "[1,2,3]", "{kind}: {body}");
    }
}

/// The deepest filter a caller may send is the same with a row filter as
/// without one.
#[tokio::test]
async fn the_row_filter_costs_no_depth() {
    let deep = |depth: usize| {
        let mut filter = r#"{"field":"amount","op":"gt","value":15}"#.to_owned();
        for _ in 1..depth {
            filter = format!(r#"{{"not":{filter}}}"#);
        }
        filter
    };
    let (_, engine) = sources("og_test_hidden_depth").await.swap_remove(0);
    let app = app(engine).await;
    let query = |filter: &str| {
        format!(
            r#"{{"source":"orders","select":["id"],"sort":[{{"field":"id"}}],"filter":{filter}}}"#
        )
    };
    let pivot = |filter: &str| {
        format!(
            r#"{{"source":"orders","rows":["customer"],"values":[{{"fn":"count","as":"n"}}],"filter":{filter}}}"#
        )
    };

    // Seven times `not`: the amounts up to 15.
    let (status, body) = post(&app, "/query/orders", &query(&deep(8))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let read: Json = opengrid_json::from_str(&body).unwrap();
    assert_eq!(values(&read, 0), "[1]", "{body}");
    let (status, body) = post(&app, "/pivot/orders", &pivot(&deep(8))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    for (path, body) in [
        ("/query/orders", query(&deep(9))),
        ("/pivot/orders", pivot(&deep(9))),
    ] {
        let (status, answer) = post(&app, path, &body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    }
}

/// Wherever a hidden column is named, the answer is a typo's, word for word.
#[tokio::test]
async fn a_hidden_column_is_answered_like_a_typo() {
    let (_, engine) = sources("og_test_hidden_typo").await.swap_remove(0);
    let app = app(engine).await;
    for (path, body) in [
        ("/query/orders", r#"{"source":"orders","select":["NAME"]}"#),
        (
            "/query/orders",
            r#"{"source":"orders","select":["id"],"filter":{"field":"NAME","op":"eq","value":"A"}}"#,
        ),
        (
            "/query/orders",
            r#"{"source":"orders","select":["id"],"sort":[{"field":"NAME"}]}"#,
        ),
        (
            "/query/orders",
            r#"{"source":"orders","select":["NAME"],"group":["NAME"]}"#,
        ),
        (
            "/query/orders",
            r#"{"source":"orders","select":["n"],"aggregate":[{"field":"NAME","fn":"max","as":"n"}]}"#,
        ),
        (
            "/query/orders",
            r#"{"source":"orders","select":["id"],"tree":{"parent":"parent_id",
                "scope":{"field":"NAME","op":"eq","value":"A"}}}"#,
        ),
        (
            "/pivot/orders",
            r#"{"source":"orders","rows":["NAME"],"values":[{"fn":"count","as":"n"}]}"#,
        ),
    ] {
        let (status, hidden) = post(&app, path, &body.replace("NAME", "tenant")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{hidden}");
        let (_, typo) = post(&app, path, &body.replace("NAME", "tenamt")).await;
        assert_eq!(hidden.replace("tenant", "tenamt"), typo);
    }
}
