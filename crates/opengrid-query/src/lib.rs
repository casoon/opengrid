//! The opengrid query contract: AST, JSON shape and validation.
//!
//! ```no_run
//! use opengrid_query::{Query, Limits};
//! use opengrid_types::{DataType, Field, FieldName, Schema};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let schema = Schema::new(vec![Field::required(
//!     FieldName::new("customer")?,
//!     DataType::Utf8,
//! )]);
//! let query: Query = opengrid_json::from_str(r#"{"source":"orders","select":["customer"]}"#)?;
//! let _validated = query.validate(&schema, &Limits::default())?;
//! # Ok(())
//! # }
//! ```
//!
//! The JSON contract is described in `docs/protocol.md`, the semantics rules S1–S14
//! in `docs/guides/query-semantics.mdx`.

mod ast;
mod error;
mod validate;

pub use ast::{
    Aggregate, AggregateFn, CmpOp, Collation, FilterExpr, Locale, NullsOrder, Query, Sort,
    SortDirection, TreeSpec, fold_case,
};
pub use error::QueryError;
pub use validate::{FLAT_COLUMNS, Limits, ValidatedFilter, ValidatedQuery, ValidatedTree};
