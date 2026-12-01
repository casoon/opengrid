//! Test helpers shared by more than one test file.

use opengrid_types::Value;

use super::super::*;

pub(super) fn state_with(rows: &[&str], total: u64, offset: u64, pool: u64) -> GridState {
    let schema = Schema::new(vec![
        Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
        Field::new(FieldName::new("qty").unwrap(), DataType::Utf8),
    ]);
    let mut state = GridState::new(schema);
    state.set_window(Window::new(offset, pool));
    let customers = rows
        .iter()
        .map(|row| Value::Utf8((*row).to_owned()))
        .collect();
    let qtys = (0..rows.len())
        .map(|index| Value::Utf8(index.to_string()))
        .collect();
    state.apply_result(QueryResult::new(
        Schema::new(vec![
            Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
            Field::new(FieldName::new("qty").unwrap(), DataType::Utf8),
        ]),
        vec![customers, qtys],
        total,
    ));
    state
}

/// A schema with one column of each interesting type.
pub(super) fn typed_schema() -> Schema {
    Schema::new(vec![
        Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
        Field::new(FieldName::new("qty").unwrap(), DataType::Int64),
        Field::new(
            FieldName::new("amount").unwrap(),
            DataType::decimal(12, 2).unwrap(),
        ),
        Field::new(FieldName::new("ordered_on").unwrap(), DataType::Date),
        Field::new(FieldName::new("flag").unwrap(), DataType::Bool),
        Field::required(FieldName::new("id").unwrap(), DataType::Int64),
    ])
}
