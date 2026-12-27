//! `opengrid-connector-mysql` — MySQL 8.0 and later as a [`Connector`] for
//! `opengrid-server` (issue #501).
//!
//! Queries go through the one SQL compiler (`opengrid-sql`) in its MySQL
//! dialect; the driver is `mysql_async`, and only this crate depends on it.
//!
//! # The connection
//!
//! A URL, `mysql://user:password@host:3306/database`. Every connection the
//! pool opens runs with `ANSI_QUOTES` added to its `sql_mode` (the compiler
//! quotes identifiers with `"`), the time zone `+00:00` (a `TIMESTAMP` is read
//! as the instant in UTC, rule S9) and `utf8mb4`. TLS is the URL's:
//! `?require_ssl=true` makes it required, verified against the system's roots
//! through rustls.
//!
//! # What the database answers, and what the engine does
//!
//! MySQL answers filters, sorts, groups, aggregates and pages. Where it cannot
//! answer exactly as the engine would — `icontains` and `istarts_with` (its
//! `LOWER` maps one character to one, rule S5a), a sort by a locale it has no
//! collation for (S4a) — the connector asks MySQL for the rows the filter
//! matches and the engine answers the query over them, at most
//! [`MAX_ENGINE_ROWS`] of them. A tree is always answered that way (MySQL
//! cannot read a temporary table twice in one statement), as is a pivot level
//! by level (MySQL has no `GROUPING SETS`).
//!
//! # The table
//!
//! A string column is `utf8mb4` (the compiler compares under
//! `utf8mb4_0900_bin`); a timestamp is a `TIMESTAMP`, the instant; a list is a
//! `JSON` array of strings or of integers. A `DOUBLE` holds no NaN, so rule S7
//! never comes up.

mod introspect;

use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Opts, OptsBuilder, Params, Pool};
use opengrid_connector::{
    BoxFuture, Connector, DataSourceCapabilities, DataSourceError, QueryResult, Schema,
    ValidatedQuery,
};
use opengrid_query::ValidatedFilter;
use opengrid_sql::{CompileError, CompiledQuery, Compiler, MySql, QueryCompiler, output_of};
use opengrid_types::{DataType, Value};

pub use introspect::read_tables;

/// The shared SQL compiler in its MySQL dialect.
pub type MySqlCompiler = Compiler<MySql>;

/// The most rows the engine answers a query over when MySQL cannot answer it
/// by itself: about 300 MiB for ten columns. More is an error that says so.
pub const MAX_ENGINE_ROWS: u64 = 1_000_000;

/// What every connection runs when it is opened, and again after the pool
/// resets it.
const SETUP: &str = "SET SESSION sql_mode = CONCAT(@@SESSION.sql_mode, ',ANSI_QUOTES'), \
                     time_zone = '+00:00', NAMES utf8mb4";

/// A table in a MySQL database, behind the [`Connector`] contract.
pub struct MySqlConnector {
    pool: Pool,
    /// What a connection outside the pool is opened with: the one that kills.
    opts: Opts,
    compiler: MySqlCompiler,
    schema: Schema,
    max_engine_rows: u64,
}

impl MySqlConnector {
    /// Connects to `url` (`mysql://…`) for `table`. Nothing is opened until the
    /// first query; a URL that does not parse is refused here.
    ///
    /// The schema comes from the configuration, not from the catalogue: it is
    /// the contract queries are validated against.
    pub fn connect(url: &str, table: &str, schema: Schema) -> Result<Self, DataSourceError> {
        let opts = Opts::from_url(url).map_err(backend)?;
        let opts = Opts::from(OptsBuilder::from_opts(opts).setup(vec![SETUP]));
        Ok(Self {
            pool: Pool::new(opts.clone()),
            opts,
            compiler: MySqlCompiler::new(table, schema.clone()),
            schema,
            max_engine_rows: MAX_ENGINE_ROWS,
        })
    }

    /// The same for a table in another database than the URL's:
    /// `"database"."table"`.
    pub fn connect_in_database(
        url: &str,
        database: &str,
        table: &str,
        schema: Schema,
    ) -> Result<Self, DataSourceError> {
        let mut connector = Self::connect(url, table, schema)?;
        connector.compiler = connector.compiler.in_namespace(database);
        Ok(connector)
    }

    /// The most rows the engine answers one query over ([`MAX_ENGINE_ROWS`]).
    pub fn max_engine_rows(mut self, rows: u64) -> Self {
        self.max_engine_rows = rows;
        self
    }

    /// The compiler this connector uses — for tests and for inspecting the SQL.
    pub fn compiler(&self) -> &MySqlCompiler {
        &self.compiler
    }

    /// Closes the pool's connections.
    pub async fn disconnect(self) -> Result<(), DataSourceError> {
        self.pool.disconnect().await.map_err(backend)
    }

    /// Runs one compiled statement and answers its cells as text, or NULL.
    async fn rows(
        &self,
        compiled: &CompiledQuery,
        output: &[(String, DataType)],
    ) -> Result<Vec<Vec<Option<String>>>, DataSourceError> {
        let sql = opengrid_sql::wrap_for_reading(&MySql, &compiled.sql, output).map_err(compile)?;
        let params = if compiled.params.is_empty() {
            Params::Empty
        } else {
            Params::Positional(compiled.params.iter().map(bind).collect())
        };
        let mut connection = self.pool.get_conn().await.map_err(backend)?;
        // Dropped before the answer (the server's timeout, a client that
        // left), the statement is killed, not left running.
        let guard = KillOnDrop {
            opts: self.opts.clone(),
            connection: connection.id(),
            armed: true,
        };
        let answer: Result<Vec<mysql_async::Row>, _> = connection.exec(sql, params).await;
        // An error ends the statement too: the connection goes back to the
        // pool, and a kill would hit the next request on it.
        guard.disarm();
        answer
            .map_err(backend)?
            .into_iter()
            .map(|row| row.unwrap().into_iter().map(text).collect())
            .collect()
    }

    async fn execute_with_count(
        &self,
        query: ValidatedQuery,
        known_count: Option<u64>,
    ) -> Result<QueryResult, DataSourceError> {
        if query.tree.is_some() {
            return Connector::tree(self, &query).await;
        }
        let compiled = match self.compiler.compile(&query) {
            Ok(compiled) => compiled,
            Err(CompileError::Unsupported { .. }) => return self.engine_answers(&query).await,
            Err(error) => return Err(compile(error)),
        };
        let output = output_of(&query);
        let rows = self.rows(&compiled, &output).await?;
        // The rows before paging: a second statement, for the reasons in
        // `CompiledQuery::count_of`.
        let total_count = match known_count {
            Some(known) => known,
            None => {
                let counting = CompiledQuery::count_of(&query, &self.compiler).map_err(compile)?;
                let counted = self
                    .rows(&counting, &[("total_count".to_owned(), DataType::Int64)])
                    .await?;
                opengrid_sql::count_of_rows(&counted, rows.len() as u64)
            }
        };
        Ok(QueryResult::new(
            query.output_schema.clone(),
            columns_of(rows, &output)?,
            total_count,
        ))
    }

    /// `filter` without the parts of a top-level `and` MySQL cannot say. What is
    /// left lets more rows through, never fewer: the engine applies all of it.
    fn sayable(&self, rows: &ValidatedQuery, filter: ValidatedFilter) -> Option<ValidatedFilter> {
        match filter {
            ValidatedFilter::And(parts) => {
                let said: Vec<_> = parts
                    .into_iter()
                    .filter_map(|part| self.sayable(rows, part))
                    .collect();
                (!said.is_empty()).then_some(ValidatedFilter::And(said))
            }
            part => {
                let mut alone = rows.clone();
                alone.filter = Some(part.clone());
                self.compiler.compile(&alone).is_ok().then_some(part)
            }
        }
    }

    /// A query MySQL cannot answer as the engine would: MySQL sends the rows
    /// its filter matches — the parts of the filter it can say, if it cannot
    /// say all of it — and the engine answers the query over them.
    async fn engine_answers(&self, query: &ValidatedQuery) -> Result<QueryResult, DataSourceError> {
        let schema = self.schema.materialized();
        // One more than may be held, to know that there are more.
        let mut rows = opengrid_connector::rows_query(
            query,
            &schema,
            query.filter.clone(),
            Some(self.max_engine_rows.saturating_add(1)),
        );
        let compiled = match self.compiler.compile(&rows) {
            Err(CompileError::Unsupported { .. }) => {
                rows.filter = rows
                    .filter
                    .clone()
                    .and_then(|filter| self.sayable(&rows, filter));
                self.compiler.compile(&rows)
            }
            other => other,
        }
        .map_err(compile)?;
        let output = output_of(&rows);
        let cells = self.rows(&compiled, &output).await?;
        if cells.len() as u64 > self.max_engine_rows {
            return Err(DataSourceError::LimitExceeded {
                message: format!(
                    "more than {} rows for the engine to answer this query over \
                     (MySQL cannot answer it by itself); narrow the filter",
                    self.max_engine_rows
                ),
            });
        }
        opengrid_connector::engine_answer(&schema, &columns_of(cells, &output)?, query)
    }
}

impl Connector for MySqlConnector {
    fn schema(&self) -> BoxFuture<'_, Result<Schema, DataSourceError>> {
        let schema = self.schema.clone();
        Box::pin(async move { Ok(schema) })
    }

    fn capabilities(&self) -> DataSourceCapabilities {
        DataSourceCapabilities {
            filter: true,
            sort: true,
            group: true,
            aggregate: true,
            paging: true,
            // Level by level, each one a statement.
            pivot: true,
            // A locale MySQL has no collation for is the engine's (S4a).
            collation: true,
            // The engine answers a tree over the scope's rows.
            tree: false,
            ..DataSourceCapabilities::default()
        }
    }

    fn execute(
        &self,
        query: ValidatedQuery,
    ) -> BoxFuture<'_, Result<QueryResult, DataSourceError>> {
        Box::pin(self.execute_with_count(query, None))
    }

    fn execute_counted(
        &self,
        query: ValidatedQuery,
        known_count: Option<u64>,
    ) -> BoxFuture<'_, Result<QueryResult, DataSourceError>> {
        Box::pin(self.execute_with_count(query, known_count))
    }
}

/// Kills the statement running on `connection` when it is dropped armed: a
/// future dropped mid-statement would otherwise leave MySQL working on it,
/// holding the connection and its CPU.
///
/// Over a connection of its own: the pool's may all be busy, with the very
/// statements to be killed.
struct KillOnDrop {
    opts: Opts,
    connection: u32,
    armed: bool,
}

impl KillOnDrop {
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let opts = self.opts.clone();
        let kill = format!("KILL QUERY {}", self.connection);
        runtime.spawn(async move {
            if let Ok(mut connection) = Conn::new(opts).await {
                let _ = connection.query_drop(kill).await;
                let _ = connection.disconnect().await;
            }
        });
    }
}

/// A parameter as MySQL takes it: numbers as numbers, everything else as the
/// text the compiler's cast reads (`CAST(? AS DECIMAL(12,2))`).
fn bind(value: &Value) -> mysql_async::Value {
    use mysql_async::Value as My;
    match value {
        Value::Null => My::NULL,
        Value::Bool(flag) => My::Int(i64::from(*flag)),
        Value::Int64(number) => My::Int(*number),
        Value::Float64(number) => My::Double(*number),
        // `2026-01-01T00:00:00.5Z` is read by `CAST(? AS DATETIME(6))` without
        // its zone; the session's zone is UTC.
        Value::Timestamp(timestamp) => My::Bytes(
            timestamp
                .to_string()
                .trim_end_matches('Z')
                .replacen('T', " ", 1)
                .into_bytes(),
        ),
        Value::Decimal(_) | Value::Utf8(_) | Value::Date(_) | Value::List(_) => {
            My::Bytes(value.to_wire_string().unwrap_or_default().into_bytes())
        }
    }
}

/// A cell MySQL sent as text, or NULL.
fn text(value: mysql_async::Value) -> Result<Option<String>, DataSourceError> {
    use mysql_async::Value as My;
    match value {
        My::NULL => Ok(None),
        My::Bytes(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|error| backend(format!("a cell is not UTF-8: {error}"))),
        // Every column is cast to text; a number here is still its digits.
        My::Int(number) => Ok(Some(number.to_string())),
        My::UInt(number) => Ok(Some(number.to_string())),
        My::Double(number) => Ok(Some(number.to_string())),
        My::Float(number) => Ok(Some(number.to_string())),
        other => Err(backend(format!(
            "a cell came back as {other:?}, not as text"
        ))),
    }
}

/// Rows of text, turned column-oriented in output order.
fn columns_of(
    rows: Vec<Vec<Option<String>>>,
    output: &[(String, DataType)],
) -> Result<Vec<Vec<Value>>, DataSourceError> {
    opengrid_sql::columns_of(rows, output).map_err(backend)
}

#[cfg(test)]
fn value_from_text(
    text: Option<&str>,
    data_type: DataType,
    column: &str,
) -> Result<Value, DataSourceError> {
    opengrid_sql::value_from_text(text, data_type, column).map_err(backend)
}

fn backend(error: impl std::fmt::Display) -> DataSourceError {
    DataSourceError::Backend {
        message: error.to_string(),
    }
}

fn compile(error: CompileError) -> DataSourceError {
    DataSourceError::Backend {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opengrid_types::{Date, Decimal, Timestamp};

    #[test]
    fn a_value_survives_the_text_form_both_ways() {
        let cases = [
            (Value::Int64(-42), DataType::Int64, "-42"),
            (Value::Bool(true), DataType::Bool, "1"),
            (Value::Bool(false), DataType::Bool, "0"),
            (Value::Float64(1.5), DataType::Float64, "1.5"),
            (
                Value::Decimal(Decimal::new(-1050, 2)),
                DataType::decimal(12, 2).unwrap(),
                "-10.50",
            ),
            (
                Value::Date(Date::from_ymd(2026, 1, 1).unwrap()),
                DataType::Date,
                "2026-01-01",
            ),
            (
                Value::Timestamp(Timestamp::from_micros(1_767_225_600_000_001)),
                DataType::Timestamp,
                "2026-01-01T00:00:00.000001Z",
            ),
        ];
        for (value, data_type, from_mysql) in cases {
            assert_eq!(
                value_from_text(Some(from_mysql), data_type, "x").unwrap(),
                value,
                "reading {from_mysql:?}"
            );
        }
    }

    fn pooled(url: &str, connections: usize) -> MySqlConnector {
        let url = format!("{url}?pool_min={connections}&pool_max={connections}");
        MySqlConnector::connect(&url, "unused", Schema::new(Vec::new())).unwrap()
    }

    fn statement(sql: &str) -> CompiledQuery {
        CompiledQuery {
            sql: sql.to_owned(),
            params: Vec::new(),
        }
    }

    /// A statement that failed has ended: a kill sent after it would hit the
    /// next request on its connection. Needs `OPENGRID_TEST_MYSQL`.
    #[tokio::test]
    async fn a_failed_statement_is_not_killed_afterwards() {
        let Ok(url) = std::env::var("OPENGRID_TEST_MYSQL") else {
            return;
        };
        let connector = pooled(&url, 2);
        let busy = statement("SELECT SLEEP(1) AS \"x\"");
        let fails = statement("SELECT no_such_column AS \"x\"");
        let naps = statement("SELECT SLEEP(2) AS \"x\"");
        let output = [("x".to_owned(), DataType::Int64)];
        // One connection is busy for a second, so the next request gets the one
        // the failure was on, and is still on it when the other is free again.
        let (other, slept) = tokio::join!(connector.rows(&busy, &output), async {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            connector.rows(&fails, &output).await.unwrap_err();
            connector.rows(&naps, &output).await
        });
        other.unwrap();
        // `SLEEP` answers 1, or an error, when it is interrupted.
        assert_eq!(slept.unwrap(), [[Some("0".to_owned())]]);
    }

    /// A statement dropped mid-way is killed, not left running (the server's
    /// timeout drops the future). Needs `OPENGRID_TEST_MYSQL`.
    #[tokio::test]
    async fn a_dropped_statement_is_killed() {
        let Ok(url) = std::env::var("OPENGRID_TEST_MYSQL") else {
            return;
        };
        // One connection, and a request that waits for it: the place the dropped
        // statement leaves is taken, and the kill has to do without one.
        let connector = pooled(&url, 1);
        let slow = statement("SELECT SLEEP(20) AS \"x\"");
        let next = statement("SELECT SLEEP(4) AS \"x\"");
        let output = [("x".to_owned(), DataType::Int64)];
        let slow = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            connector.rows(&slow, &output),
        );
        let ((), next) = tokio::join!(
            async {
                let dropped = slow.await;
                assert!(dropped.is_err(), "the statement should still have run");
                assert_killed(&connector).await;
            },
            connector.rows(&next, &output)
        );
        next.unwrap();
    }

    /// Fails unless the `SLEEP(20)` is gone within a second: a dropped
    /// connection alone ends one only after several, and a heavy statement not
    /// until it next writes.
    async fn assert_killed(connector: &MySqlConnector) {
        let mut watcher = Conn::new(connector.opts.clone()).await.unwrap();
        let mut running = true;
        for _ in 0..10 {
            let sleeping: Vec<u64> = watcher
                .query(
                    "SELECT ID FROM information_schema.PROCESSLIST \
                     WHERE INFO LIKE 'SELECT CAST(%SLEEP(20)%'",
                )
                .await
                .unwrap();
            if sleeping.is_empty() {
                running = false;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(!running, "the dropped statement still runs");
    }

    /// The timestamp goes in without its zone, as `CAST(? AS DATETIME(6))`
    /// reads it.
    #[test]
    fn a_timestamp_is_bound_as_mysql_reads_it() {
        let value = Value::Timestamp(Timestamp::from_micros(1_767_225_600_000_001));
        assert_eq!(
            bind(&value),
            mysql_async::Value::Bytes(b"2026-01-01 00:00:00.000001".to_vec())
        );
    }
}
