//! Reading an answer back: every column as text, through the wire's parser (#677).
//!
//! PostgreSQL and MySQL send each cell as the text [`Dialect::read_column`]
//! asks for, and the connector reads it with the same parser the wire format
//! uses, so there is one notation in the project. SQLite reads its own typed
//! cells and does not use this.

use opengrid_query::ValidatedQuery;
use opengrid_types::{DataType, Value};

use crate::{CompileError, Dialect, quote_ident};

/// The output columns of a query, with their types, in output order.
pub fn output_of(query: &ValidatedQuery) -> Vec<(String, DataType)> {
    query
        .output_schema
        .fields()
        .iter()
        .map(|field| (field.name.as_str().to_owned(), field.data_type))
        .collect()
}

/// Wraps a compiled statement so every column of `output` comes back as text
/// or NULL, in the form [`Dialect::read_column`] gives.
///
/// The names are quoted by [`quote_ident`], so this is safe whatever reached
/// it — not only because the compiler ran first and would have refused the
/// same name.
pub fn wrap_for_reading<D: Dialect + ?Sized>(
    dialect: &D,
    sql: &str,
    output: &[(String, DataType)],
) -> Result<String, CompileError> {
    let mut projection = Vec::with_capacity(output.len());
    for (name, data_type) in output {
        let column = quote_ident(name)?;
        projection.push(format!(
            "{} AS {column}",
            dialect.read_column(&column, *data_type)
        ));
    }
    Ok(format!(
        "SELECT {} FROM ({sql}) AS \"result\"",
        projection.join(", ")
    ))
}

/// Reads one cell of text, or NULL, as a value of `data_type`. The error
/// names the column and the text.
///
/// Booleans are read in both databases' spellings — PostgreSQL's `t`/`f` and
/// MySQL's `1`/`0` — and a float's `NaN`, `Infinity` and `-Infinity` as the
/// words PostgreSQL writes (E13).
pub fn value_from_text(
    text: Option<&str>,
    data_type: DataType,
    column: &str,
) -> Result<Value, String> {
    let Some(text) = text else {
        return Ok(Value::Null);
    };
    // A JSON string is what `from_json_typed` reads for every type whose text
    // form is a string; for numbers, booleans and lists the text is the JSON.
    let json = match (data_type, text) {
        (DataType::Bool, "t" | "1") => "true".to_owned(),
        (DataType::Bool, "f" | "0") => "false".to_owned(),
        (DataType::Float64, "NaN" | "Infinity" | "-Infinity") => format!("\"{text}\""),
        (
            DataType::Bool
            | DataType::Int64
            | DataType::Float64
            | DataType::ListUtf8
            | DataType::ListInt64,
            _,
        ) => text.to_owned(),
        _ => opengrid_json::Json::from(text).to_string(),
    };
    let invalid = |error: &dyn std::fmt::Display| {
        format!("column {column:?}: {text:?} is not a {data_type:?}: {error}")
    };
    let parsed = opengrid_json::Json::parse(&json).map_err(|error| invalid(&error))?;
    Value::from_json_typed(&parsed, &data_type).map_err(|error| invalid(&error))
}

/// Rows of text, turned column-oriented in output order (E14).
pub fn columns_of(
    rows: Vec<Vec<Option<String>>>,
    output: &[(String, DataType)],
) -> Result<Vec<Vec<Value>>, String> {
    let mut columns = vec![Vec::with_capacity(rows.len()); output.len()];
    for row in rows {
        for (index, cell) in row.into_iter().enumerate() {
            let (name, data_type) = &output[index];
            columns[index].push(value_from_text(cell.as_deref(), *data_type, name)?);
        }
    }
    Ok(columns)
}

/// The number in the first cell of the answer to
/// [`CompiledQuery::count_of`](crate::CompiledQuery::count_of), or `otherwise`
/// when there is none.
pub fn count_of_rows(rows: &[Vec<Option<String>>], otherwise: u64) -> u64 {
    rows.first()
        .and_then(|row| row.first().cloned().flatten())
        .and_then(|text| text.parse().ok())
        .unwrap_or(otherwise)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, data_type: DataType) -> Value {
        value_from_text(Some(text), data_type, "c").expect("a value")
    }

    #[test]
    fn both_spellings_of_a_boolean_are_read() {
        assert_eq!(read("t", DataType::Bool), Value::Bool(true));
        assert_eq!(read("1", DataType::Bool), Value::Bool(true));
        assert_eq!(read("f", DataType::Bool), Value::Bool(false));
        assert_eq!(read("0", DataType::Bool), Value::Bool(false));
        assert!(value_from_text(Some("yes"), DataType::Bool, "c").is_err());
    }

    #[test]
    fn non_finite_floats_are_read_from_their_words() {
        assert!(matches!(read("NaN", DataType::Float64), Value::Float64(x) if x.is_nan()));
        assert_eq!(
            read("-Infinity", DataType::Float64),
            Value::Float64(f64::NEG_INFINITY)
        );
        assert_eq!(read("2.5", DataType::Float64), Value::Float64(2.5));
    }

    #[test]
    fn null_is_null_and_text_is_text() {
        assert_eq!(
            value_from_text(None, DataType::Utf8, "c").unwrap(),
            Value::Null
        );
        assert_eq!(read("t", DataType::Utf8), Value::Utf8("t".to_owned()));
    }

    #[test]
    fn the_error_names_the_column_and_the_text() {
        let error = value_from_text(Some("x"), DataType::Int64, "amount").unwrap_err();
        assert!(
            error.contains("\"amount\"") && error.contains("\"x\""),
            "{error}"
        );
    }

    #[test]
    fn a_missing_count_falls_back() {
        assert_eq!(count_of_rows(&[vec![Some("42".to_owned())]], 7), 42);
        assert_eq!(count_of_rows(&[], 7), 7);
        assert_eq!(count_of_rows(&[vec![None]], 7), 7);
    }
}
