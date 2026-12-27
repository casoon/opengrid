//! Running the grouping sets and stitching the matrix together.

use std::collections::HashMap;

use opengrid_datasource::{DataSource, DataSourceError, QueryResult};
use opengrid_query::AggregateFn;
use opengrid_types::{DataType, Decimal, Field, FieldName, Schema, Value};

use crate::query::{Calc, Measure, PivotError, ValidatedPivotQuery};
use crate::result::{PivotColumn, PivotResult};
use crate::{Key, same_key};

/// A pivot that failed somewhere between the source and the matrix.
#[derive(Debug)]
pub enum ExecuteError {
    /// The source could not answer one of the grouping sets.
    Source(DataSourceError),
    /// The pivot itself does not work — a limit, usually.
    Pivot(PivotError),
}

impl std::fmt::Display for ExecuteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecuteError::Source(error) => write!(f, "{error}"),
            ExecuteError::Pivot(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ExecuteError {}

impl From<DataSourceError> for ExecuteError {
    fn from(error: DataSourceError) -> Self {
        ExecuteError::Source(error)
    }
}

/// A pivot over a bound is a limit the caller can narrow (`LimitExceeded`),
/// not an outage of the source (issue #218).
impl From<PivotError> for DataSourceError {
    fn from(error: PivotError) -> Self {
        let message = error.to_string();
        match error {
            PivotError::TooManyColumns { .. }
            | PivotError::TooManyRows { .. }
            | PivotError::TooManyCells { .. }
            // At run time a calculation fails only where a total outgrows
            // its type, and a narrower filter is what helps.
            | PivotError::Calc { .. } => DataSourceError::LimitExceeded { message },
            _ => DataSourceError::Backend { message },
        }
    }
}

impl From<ExecuteError> for DataSourceError {
    fn from(error: ExecuteError) -> Self {
        match error {
            ExecuteError::Source(error) => error,
            ExecuteError::Pivot(error) => error.into(),
        }
    }
}

impl From<PivotError> for ExecuteError {
    fn from(error: PivotError) -> Self {
        ExecuteError::Pivot(error)
    }
}

/// The pivot over a source: ask each level, then arrange the answers.
pub struct PivotEngine;

/// Runs `pivot` against `source`.
///
/// One query per level (`n+1` for `n` row dimensions), each already sorted by
/// its own keys. Nothing here compares two values to decide an order.
pub async fn execute<S: DataSource>(
    source: &S,
    pivot: &ValidatedPivotQuery,
) -> Result<PivotResult, ExecuteError> {
    let mut levels = Vec::with_capacity(pivot.sets.len() + pivot.orders.len());
    for set in pivot
        .sets
        .iter()
        .chain(pivot.orders.iter().map(|(_, set)| set))
    {
        levels.push(source.execute(set.clone()).await?);
    }
    assemble(pivot, &levels).map_err(ExecuteError::Pivot)
}

impl PivotEngine {
    /// The same thing as [`execute`], as a method, for callers that prefer one.
    pub async fn run<S: DataSource>(
        source: &S,
        pivot: &ValidatedPivotQuery,
    ) -> Result<PivotResult, ExecuteError> {
        execute(source, pivot).await
    }
}

/// One level's answer, indexed the way the assembly reads it.
struct Level<'a> {
    result: &'a QueryResult,
    /// `(row key, column key)` → the row's index in `result`.
    cells: HashMap<(Key, Key), usize>,
}

impl<'a> Level<'a> {
    fn of(depth: usize, columns: usize, result: &'a QueryResult) -> Self {
        let mut cells = HashMap::with_capacity(result.row_count());
        for row in 0..result.row_count() {
            let keys: Vec<Value> = result.columns[..depth + columns]
                .iter()
                .map(|column| column[row].clone())
                .collect();
            cells.insert((same_key(&keys[..depth]), same_key(&keys[depth..])), row);
        }
        Level { result, cells }
    }

    /// The measures of one cell, or NULL/0 where the group does not exist.
    ///
    /// Rule P4 applied through S11: a cell nobody's rows fall into is an empty
    /// set, and `count` of an empty set is 0 while the others are NULL.
    fn measures(&self, row: &Key, column: &Key, values: &[Measure]) -> Vec<Value> {
        // The measures are the last columns of every grouping set: the select is
        // group keys first, aliases after.
        let first = self.result.schema.len() - values.len();
        match self.cells.get(&(row.clone(), column.clone())) {
            Some(index) => (0..values.len())
                .map(|offset| self.result.columns[first + offset][*index].clone())
                .collect(),
            None => values.iter().map(empty_cell).collect(),
        }
    }
}

/// Emits the groups below `parent`, each followed by its subtotal (P6).
fn place(
    children: &[HashMap<Key, Vec<Vec<Value>>>],
    parent: &[Value],
    depth: usize,
    paths: &mut Vec<(Vec<Value>, u16)>,
) {
    let level = parent.len() + 1;
    let Some(groups) = children[level].get(&same_key(parent)) else {
        return;
    };
    for path in groups {
        if level < depth {
            place(children, path, depth, paths);
        }
        paths.push((path.clone(), level as u16));
    }
}

/// What a cell holds when no row falls into it (P4 through S11).
///
/// `count` of an empty set is 0; `sum`, `avg`, `min` and `max` of an empty set
/// are NULL. The distinction is not decoration — a pivot that wrote NULL into
/// every empty count cell would show gaps where the answer is "none".
fn empty_cell(value: &Measure) -> Value {
    match value.aggregate.function {
        AggregateFn::Count => Value::Int64(0),
        _ => Value::Null,
    }
}

/// Turns the levels into the matrix.
///
/// Public because there is more than one way to *get* the levels and only one
/// way to arrange them: the generic path runs `n+1` queries, and the PostgreSQL
/// pushdown runs one `GROUPING SETS` statement and splits the
/// answer back into the same levels. Two assemblers would mean the differential
/// test compared two reshapers instead of the database.
///
/// `results` holds the answers to `pivot.sets`, then to `pivot.orders`.
pub fn assemble(
    pivot: &ValidatedPivotQuery,
    results: &[QueryResult],
) -> Result<PivotResult, PivotError> {
    let depth = pivot.rows.len();
    let across = pivot.columns.len();
    let measures = pivot.values.len();

    // The sets were asked for with a limit one past these bounds (issue #218):
    // a level that reaches it is a pivot that is too big, whatever else is in
    // the answer.
    for result in &results[..pivot.sets.len()] {
        if result.row_count() > pivot.limits.max_cells {
            return Err(PivotError::TooManyCells {
                rows: result.row_count(),
                columns: 1,
                maximum: pivot.limits.max_cells,
            });
        }
    }
    for result in &results[pivot.sets.len()..] {
        if result.row_count() > pivot.limits.max_rows {
            return Err(PivotError::TooManyRows {
                found: result.row_count(),
                maximum: pivot.limits.max_rows,
            });
        }
    }

    // `sets` is deepest first, so `results[0]` is the detail level and the last
    // one is the grand total — which doubles as the catalogue of columns.
    let detail = &results[0];
    let catalogue = &results[pivot.sets.len() - 1];

    // The columns, in the order the source sorted them (S3/S4).
    let mut columns = Vec::new();
    for row in 0..catalogue.row_count() {
        let path: Vec<Value> = catalogue.columns[..across]
            .iter()
            .map(|column| column[row].clone())
            .collect();
        for value in &pivot.values {
            columns.push(PivotColumn {
                path: path.clone(),
                measure: value.aggregate.alias.clone(),
            });
        }
    }
    if columns.len() > pivot.limits.max_columns {
        return Err(PivotError::TooManyColumns {
            found: columns.len(),
            maximum: pivot.limits.max_columns,
        });
    }
    let column_keys: Vec<Key> = (0..catalogue.row_count())
        .map(|row| {
            same_key(
                &(0..across)
                    .map(|index| catalogue.columns[index][row].clone())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();

    let levels: Vec<Level> = results[..pivot.sets.len()]
        .iter()
        .enumerate()
        .map(|(index, result)| Level::of(depth - index, across, result))
        .collect();

    // Each level's groups, in the order the source named them: its order set
    // when rule P9 needs one, else its own set. Placing each level's groups
    // under their parent in that order is P9 — siblings ordered among
    // themselves — and a subtotal after its group is P6. Only equality is
    // used; the order is the source's.
    let sets = pivot.sets.len();
    let mut children: Vec<HashMap<Key, Vec<Vec<Value>>>> = vec![HashMap::new(); depth + 1];
    for level in 1..=depth {
        let ordering = pivot
            .orders
            .iter()
            .position(|(of, _)| *of == level)
            .map_or(&results[depth - level], |index| &results[sets + index]);
        let mut seen: std::collections::HashSet<Key> = std::collections::HashSet::new();
        for row in 0..ordering.row_count() {
            let path: Vec<Value> = ordering.columns[..level]
                .iter()
                .map(|column| column[row].clone())
                .collect();
            if seen.insert(same_key(&path)) {
                children[level]
                    .entry(same_key(&path[..level - 1]))
                    .or_default()
                    .push(path);
            }
        }
    }
    let mut paths: Vec<(Vec<Value>, u16)> = Vec::new();
    if depth > 0 {
        place(&children, &[], depth, &mut paths);
    }
    // The grand total is the level that groups by nothing but the columns.
    paths.push((Vec::new(), 0));

    if paths.len() > pivot.limits.max_rows {
        return Err(PivotError::TooManyRows {
            found: paths.len(),
            maximum: pivot.limits.max_rows,
        });
    }
    // E39: what a browser draws in about a second is a number of cells,
    // whatever their shape (issue #122).
    if paths.len() * columns.len() > pivot.limits.max_cells {
        return Err(PivotError::TooManyCells {
            rows: paths.len(),
            columns: columns.len(),
            maximum: pivot.limits.max_cells,
        });
    }

    // The output schema: the row dimensions as they are, then one column per
    // generated leaf. A dimension column is nullable here even when the source
    // column is not — a subtotal has no value at the levels below it.
    let mut fields: Vec<Field> = pivot
        .rows
        .iter()
        .enumerate()
        .map(|(index, name)| Field {
            name: name.clone(),
            data_type: detail.schema.fields()[index].data_type,
            nullable: true,
            from: None,
        })
        .collect();
    for (index, column) in columns.iter().enumerate() {
        let measure = index % measures.max(1);
        let source = &detail.schema.fields()[depth + across + measure];
        // P11: a share is a fraction, whatever its measure's type; a running
        // total (P12) keeps the type.
        let data_type = match pivot.values[measure].calc {
            None | Some(Calc::RunningTotal) => source.data_type,
            Some(_) => DataType::Float64,
        };
        fields.push(Field {
            name: column_name(&column.measure, index),
            data_type,
            nullable: true,
            from: None,
        });
    }

    let mut cells: Vec<Vec<Value>> = vec![Vec::with_capacity(paths.len()); fields.len()];
    let mut row_levels = Vec::with_capacity(paths.len());
    for (path, level) in &paths {
        row_levels.push(*level);
        for (index, column) in cells.iter_mut().take(depth).enumerate() {
            // Below the row's level the dimensions have no value — `row_levels`
            // is what says so, not this NULL (P2).
            column.push(path.get(index).cloned().unwrap_or(Value::Null));
        }
        let level_of = &levels[depth - usize::from(*level)];
        let row_key = same_key(path);
        for (index, column_key) in column_keys.iter().enumerate() {
            for (offset, value) in level_of
                .measures(&row_key, column_key, &pivot.values)
                .into_iter()
                .enumerate()
            {
                cells[depth + index * measures + offset].push(value);
            }
        }
    }

    calculate(pivot, &fields, &mut cells, depth, column_keys.len())?;

    let total = paths.len() as u64;
    Ok(PivotResult {
        data: QueryResult::new(Schema::new(fields), cells, total),
        row_levels,
        columns,
    })
}

/// The name of a generated column: the measure's alias and the column's index.
///
/// An alias may be as long as an identifier can be; it is cut so that the index
/// fits, and the index keeps the name apart from the others.
/// [`PivotColumn::measure`] holds the whole alias.
fn column_name(measure: &FieldName, index: usize) -> FieldName {
    let suffix = format!("_{index}");
    let alias = measure.as_str();
    let kept = alias.len().min(MAX_IDENTIFIER - suffix.len());
    FieldName::new(format!("{}{suffix}", &alias[..kept]))
        .expect("a measure alias plus an index is an identifier")
}

/// The longest identifier (`opengrid_types::is_valid_identifier`).
const MAX_IDENTIFIER: usize = 63;

/// Turns the cells of every calculated measure into what it shows (P10-P12).
///
/// Here, over the assembled matrix, because every source's pivot comes
/// through [`assemble`]: the engine, SQLite and PostgreSQL agree on a share
/// or a running total by construction, given that they agree on the
/// aggregates. `cells` is one vector per output column — the `depth` row
/// dimensions, then per column value one cell per measure; the grand total is
/// the last row.
fn calculate(
    pivot: &ValidatedPivotQuery,
    fields: &[Field],
    cells: &mut [Vec<Value>],
    depth: usize,
    groups: usize,
) -> Result<(), PivotError> {
    let measures = pivot.values.len();
    for (offset, value) in pivot.values.iter().enumerate() {
        let Some(calc) = value.calc else {
            continue;
        };
        let too_big = || PivotError::Calc {
            measure: value.aggregate.alias.to_string(),
            reason: format!(
                "the total behind {} does not fit the measure's type — narrow the filter",
                calc.as_str()
            ),
        };
        let columns: Vec<usize> = (0..groups)
            .map(|group| depth + group * measures + offset)
            .collect();
        let rows = cells.first().map_or(0, Vec::len);
        // How many digits a decimal total may have: its column's precision —
        // 38 for a sum (S12), the field's own for a smallest or largest value.
        let digits = match columns.first().map(|column| fields[*column].data_type) {
            Some(DataType::Decimal { precision, .. }) => u32::from(precision),
            _ => 38,
        };

        if calc == Calc::RunningTotal {
            // P12: along the columns in their order, anew in every row — one
            // running sum per row, carried from column to column. NULL adds
            // nothing; before the first value the cell stays NULL.
            let mut running = vec![Value::Null; rows];
            for &column in &columns {
                for (cell, running) in cells[column].iter_mut().zip(&mut running) {
                    *running = add(running, cell, digits).ok_or_else(too_big)?;
                    *cell = running.clone();
                }
            }
            continue;
        }

        // P11. The totals are read before any cell changes. A row's total is
        // the sum of its cells: the measure is a sum or a count (P10), so
        // that is the aggregate over the row's raw rows (P5).
        let mut row_totals = vec![Value::Null; rows];
        for &column in &columns {
            for (cell, total) in cells[column].iter().zip(&mut row_totals) {
                *total = add(total, cell, digits).ok_or_else(too_big)?;
            }
        }
        // The grand total row is the last one (P6).
        let grand_total = row_totals.last().cloned().unwrap_or(Value::Null);
        for &column in &columns {
            let column_total = cells[column].last().cloned().unwrap_or(Value::Null);
            for (cell, row_total) in cells[column].iter_mut().zip(&row_totals) {
                let whole = match calc {
                    Calc::ShareOfRow => row_total,
                    Calc::ShareOfColumn => &column_total,
                    _ => &grand_total,
                };
                *cell = share(cell, whole);
            }
        }
    }
    Ok(())
}

/// `total + value`, NULL adding nothing (S11); `None` when the sum does not
/// fit its type — 64 bits, or the `digits` of its decimal. Both are cells of
/// one measure, so they have one type.
fn add(total: &Value, value: &Value, digits: u32) -> Option<Value> {
    Some(match (total, value) {
        (total, Value::Null) => total.clone(),
        (Value::Null, value) => value.clone(),
        (Value::Int64(total), Value::Int64(value)) => Value::Int64(total.checked_add(*value)?),
        (Value::Decimal(total), Value::Decimal(value)) => {
            let sum = total.value().checked_add(value.value())?;
            if sum.unsigned_abs() >= 10u128.pow(digits) {
                return None;
            }
            Value::Decimal(Decimal::new(sum, total.scale()))
        }
        (Value::Float64(total), Value::Float64(value)) => Value::Float64(total + value),
        _ => return None,
    })
}

/// `part / whole` as a fraction (P11): NULL when either is NULL or the whole
/// is zero. NaN is a value (S7) and stays one.
fn share(part: &Value, whole: &Value) -> Value {
    match (number(part), number(whole)) {
        (Some(part), Some(whole)) if whole != 0.0 => Value::Float64(part / whole),
        _ => Value::Null,
    }
}

/// A sum or a count as a float; `None` for NULL.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Int64(number) => Some(*number as f64),
        Value::Float64(number) => Some(*number),
        Value::Decimal(number) => {
            Some(number.value() as f64 / 10f64.powi(i32::from(number.scale())))
        }
        _ => None,
    }
}
