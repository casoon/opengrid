//! One level of a tree from the rows a SQL source answers (issue #132, #677).
//!
//! PostgreSQL and SQLite run the same statements (`opengrid_sql::Compiler::tree_*`),
//! one asynchronously and one not, and read their cells differently. What they
//! make of the answers is the same, and it lives here.

use opengrid_query::{AggregateFn, ValidatedQuery, ValidatedTree};
use opengrid_types::{DataType, Value};

use crate::{DataSourceError, QueryResult, TreeLevel};

/// The answer when `under` does not exist (T4): no rows, and the counts of the
/// whole tree (T2, T5).
#[doc(hidden)]
pub fn no_tree_level(
    query: &ValidatedQuery,
    tree: &ValidatedTree,
    matches: u64,
    orphans: u64,
) -> QueryResult {
    let mut result = QueryResult::new(
        query.output_schema.clone(),
        vec![Vec::new(); query.output_schema.len()],
        0,
    );
    result.tree = Some(TreeLevel {
        matches,
        orphans,
        aggregate_schema: aggregate_schema(tree),
        aggregates: vec![Vec::new(); tree.aggregate.len()],
        ..TreeLevel::default()
    });
    result
}

/// One level from the rows of `Compiler::tree_level`, whose columns are
/// `output`: the query's columns, then each node's shown children (T4), whether
/// it matches (T5) and its subtree aggregates (T7). `read` turns a cell into the
/// value of its column's type.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn tree_level_from_rows<C>(
    query: &ValidatedQuery,
    tree: &ValidatedTree,
    output: &[(String, DataType)],
    rows: impl IntoIterator<Item = Vec<C>>,
    mut read: impl FnMut(C, DataType, &str) -> Result<Value, DataSourceError>,
    total: u64,
    matches: u64,
    orphans: u64,
) -> Result<QueryResult, DataSourceError> {
    let rows = rows.into_iter();
    let capacity = rows.size_hint().0;
    let width = query.output_schema.len();
    let mut columns = vec![Vec::with_capacity(capacity); width];
    let mut children = Vec::with_capacity(capacity);
    let mut matched = Vec::with_capacity(capacity);
    let mut aggregates = vec![Vec::with_capacity(capacity); tree.aggregate.len()];
    for row in rows {
        for (index, cell) in row.into_iter().enumerate() {
            let (name, data_type) = &output[index];
            let value = read(cell, *data_type, name)?;
            if index < width {
                columns[index].push(value);
            } else if index == width {
                children.push(match value {
                    Value::Int64(n) => u64::try_from(n).unwrap_or(0),
                    _ => 0,
                });
            } else if index == width + 1 {
                matched.push(value == Value::Bool(true));
            } else {
                // A node with no match at or below it (S11): no rows to
                // count, nothing else to aggregate.
                let position = index - width - 2;
                aggregates[position].push(match (value, tree.aggregate[position].function) {
                    (Value::Null, AggregateFn::Count) => Value::Int64(0),
                    (value, _) => value,
                });
            }
        }
    }

    let mut result = QueryResult::new(query.output_schema.clone(), columns, total);
    result.tree = Some(TreeLevel {
        children,
        matched,
        matches,
        orphans,
        aggregate_schema: aggregate_schema(tree),
        aggregates,
        flat: None,
    });
    Ok(result)
}

fn aggregate_schema(tree: &ValidatedTree) -> opengrid_types::Schema {
    if tree.aggregate.is_empty() {
        Default::default()
    } else {
        tree.aggregate_schema.clone()
    }
}
