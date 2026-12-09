//! The opengrid engine: ingest (CSV/JSON → [`Table`]),
//! the local query executor and the `DataSource` adapter over it.
//!
//! The data lives in `opengrid-columns` — typed columns of exactly the types of
//! the query model (decision E34, which replaced Arrow). It is an engine crate,
//! so it pulls in no browser dependency (`web-sys`/`js-sys`).

pub mod collation;
pub mod datasource;
pub mod execute;
pub mod hybrid;
pub mod ingest;

pub use opengrid_columns::Table;
