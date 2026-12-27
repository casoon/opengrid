//! The server as a library (issue #45, E36): the application builds it and
//! hands it its sources.
//!
//! ```no_run
//! # async fn run(orders: impl opengrid_connector::Connector + 'static) -> Result<(), Box<dyn std::error::Error>> {
//! use opengrid_server::{RowFilter, Server, SourcePolicy};
//!
//! let server = Server::builder()
//!     .source("orders", orders, SourcePolicy {
//!         allowed_fields: vec!["id".into(), "customer".into(), "amount".into()],
//!         row_filter: Some(RowFilter::new("tenant_id", "eq", ":tenant")),
//!     })
//!     .token(std::env::var("ORDERS_TOKEN")?, [("tenant", "acme")])
//!     .build()
//!     .await?;
//! let listener = tokio::net::TcpListener::bind("127.0.0.1:8081").await?;
//! axum::serve(listener, server.router()).await?;
//! # Ok(()) }
//! ```
//!
//! Every rule of the gateway holds for every source handed in: the token, the
//! narrowed schema, the mandatory row filter, the limits. The connector answers; the server decides
//! what it gets asked.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use opengrid_connector::Connector;
use opengrid_pivot::PivotLimits;
use opengrid_query::Limits;

use crate::api::{AppState, ErrorReport, Hook, Reporter};
use crate::registry::{Registry, RegistryError, Source, SourcePolicy};

/// A built server: its router, ready to serve.
pub struct Server {
    state: Arc<AppState>,
}

impl Server {
    /// Starts a server description with the defaults: 64 KiB bodies, a 10 s
    /// timeout, no CORS, a million rows per export.
    pub fn builder() -> ServerBuilder {
        ServerBuilder::default()
    }

    /// The router, to hand to `axum::serve` or to nest in an application's own.
    pub fn router(&self) -> Router {
        crate::api::router(Arc::clone(&self.state))
    }

    /// Says that the source `name` changed (issue #328): every client watching
    /// it with `GET /watch/{source}` is told, and asks again. The server cannot
    /// know when data behind a connector changes; the application that writes it
    /// does. A source nobody watches costs nothing.
    pub fn notify_changed(&self, name: &str) {
        // No receiver is not a failure: nobody is watching.
        self.state.counts.forget(name);
        let _ = self.state.changes.send(name.to_owned());
    }

    /// The shared state — the sources and the settings the server runs with.
    pub fn state(&self) -> &Arc<AppState> {
        &self.state
    }
}

/// The settings that are not sources or tokens.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub max_payload_bytes: usize,
    pub timeout: Duration,
    pub allowed_origins: Vec<String>,
    pub max_export_rows: u64,
    pub max_concurrent_exports: Option<usize>,
    pub max_tree_rows: u64,
    pub max_xlsx_rows: u64,
    pub count_cache_ttl: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_payload_bytes: 64 * 1024,
            timeout: Duration::from_secs(10),
            allowed_origins: Vec::new(),
            max_export_rows: 1_000_000,
            max_concurrent_exports: None,
            max_tree_rows: 5_000_000,
            max_xlsx_rows: 1_000_000,
            count_cache_ttl: Duration::from_secs(5),
        }
    }
}

/// What [`Server::builder`] collects.
#[derive(Default)]
pub struct ServerBuilder {
    sources: Vec<(String, Arc<dyn Connector>, SourcePolicy)>,
    tokens: Vec<(String, BTreeMap<String, String>)>,
    settings: Settings,
    limits: Limits,
    pivot_limits: PivotLimits,
    on_error: Option<Hook>,
}

impl ServerBuilder {
    /// A source under `name`, answered by `connector`, with what the server
    /// enforces for it.
    pub fn source(
        self,
        name: impl Into<String>,
        connector: impl Connector + 'static,
        policy: SourcePolicy,
    ) -> Self {
        self.shared_source(name, Arc::new(connector), policy)
    }

    /// The same, for a connector the application keeps a handle to.
    pub fn shared_source(
        mut self,
        name: impl Into<String>,
        connector: Arc<dyn Connector>,
        policy: SourcePolicy,
    ) -> Self {
        self.sources.push((name.into(), connector, policy));
        self
    }

    /// A bearer token and the context it stands for — the values a row filter
    /// names as `:key` (E15, E16). A server without tokens refuses every request.
    pub fn token<K: Into<String>, V: Into<String>>(
        mut self,
        value: impl Into<String>,
        context: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        let context = context
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();
        self.tokens.push((value.into(), context));
        self
    }

    /// Largest request body, in bytes.
    pub fn max_payload_bytes(mut self, bytes: usize) -> Self {
        self.settings.max_payload_bytes = bytes;
        self
    }

    /// How long a query may take; for an export, each step of it.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.settings.timeout = timeout;
        self
    }

    /// An origin a browser may call from. None means no CORS headers at all;
    /// never `*` — a wildcard plus a bearer token hands the token to every site.
    pub fn allow_origin(mut self, origin: impl Into<String>) -> Self {
        self.settings.allowed_origins.push(origin.into());
        self
    }

    /// The most rows one export may have.
    pub fn max_export_rows(mut self, rows: u64) -> Self {
        self.settings.max_export_rows = rows;
        self
    }

    /// The most rows a tree may consist of (its scope) for the server to
    /// answer a level of it or export it, when the source does not answer trees
    /// itself: the engine builds a tree from all of its rows. Counted before the
    /// rows are read; over it the request is `limit_exceeded`. Default 5 000 000.
    pub fn max_tree_rows(mut self, rows: u64) -> Self {
        self.settings.max_tree_rows = rows;
        self
    }

    /// The most rows an Excel export may have, below the 1 048 576 a sheet
    /// holds (that stays the hard bound): the workbook is assembled before its
    /// first byte, so the file is held in memory once per running export. Its
    /// status is sent once the first rows are read; from then on the timeout
    /// bounds each fetch, not the whole. Default 1 000 000.
    pub fn max_xlsx_rows(mut self, rows: u64) -> Self {
        self.settings.max_xlsx_rows = rows;
        self
    }

    /// How long the server remembers how many rows a query matches, so that
    /// the next window of it (only `offset` changes) does not count again
    /// (issue #457). A change announced with
    /// [`notify_changed`](Server::notify_changed) drops the counts of that
    /// source at once; the time is the backstop for a database that changes
    /// without the server being told. `Duration::ZERO` switches it off.
    /// Default 5 seconds.
    pub fn count_cache_ttl(mut self, ttl: Duration) -> Self {
        self.settings.count_cache_ttl = ttl;
        self
    }

    /// How many exports may run at once. Unset: the smallest bound a
    /// connector names, or the machine's parallelism.
    pub fn max_concurrent_exports(mut self, exports: usize) -> Self {
        self.settings.max_concurrent_exports = Some(exports);
        self
    }

    /// Called for every failure the caller is not told in full — a backend
    /// failure (the caller gets a fixed sentence and a reference; the report
    /// has the cause and the same reference) and a refused token (the caller
    /// gets one answer; the report says which way it failed). Without it
    /// nothing is written down. Bridge it to `tracing` or `log` in the
    /// application; the report never holds a token value.
    pub fn on_error(mut self, hook: impl Fn(&ErrorReport) + Send + Sync + 'static) -> Self {
        self.on_error = Some(Arc::new(hook));
        self
    }

    /// The query limits every source is validated with.
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// The bounds a pivot must stay inside.
    pub fn pivot_limits(mut self, limits: PivotLimits) -> Self {
        self.pivot_limits = limits;
        self
    }

    /// Asks every connector for its schema and checks everything that can be
    /// wrong before the first request: no sources, a name twice, an empty
    /// or repeated token, an unparsable origin, an allowed field or a row
    /// filter the schema does not have, a token whose context does not fit a
    /// row filter.
    pub async fn build(self) -> Result<Server, RegistryError> {
        if self.sources.is_empty() {
            return Err(RegistryError::new(
                "no sources: a server needs at least one",
            ));
        }
        if self.settings.max_concurrent_exports == Some(0) {
            return Err(RegistryError::new(
                "max_concurrent_exports is 0, which would refuse every export",
            ));
        }
        if self.tokens.iter().any(|(value, _)| value.trim().is_empty()) {
            return Err(RegistryError::new("a token value is empty"));
        }

        let mut sources = Vec::with_capacity(self.sources.len());
        for (name, connector, policy) in self.sources {
            if sources.iter().any(|source: &Source| source.name == name) {
                return Err(RegistryError::new(format!(
                    "source {name:?} is handed in twice"
                )));
            }
            let schema = connector.schema().await.map_err(|error| {
                RegistryError::new(format!("source {name:?}: its schema: {error}"))
            })?;
            sources.push(Source::new(&name, connector, schema, policy)?);
        }

        // Two tokens of one value would keep only the last one's context: the
        // first tenant would be handed the second's rows.
        let mut tokens = BTreeMap::new();
        for (value, context) in self.tokens {
            if tokens.insert(value, context).is_some() {
                return Err(RegistryError::new(
                    "a token value is handed in twice (the second would replace the first's context)",
                ));
            }
        }
        // Every token against every source's row filter, so a context that
        // does not fit fails here and not as a 422 on each request.
        for (number, context) in tokens.values().enumerate() {
            for source in &sources {
                source
                    .check_context(context, &self.limits)
                    .map_err(|message| {
                        RegistryError::new(format!(
                            "source {:?}: the context of a token ({}. by value) does not fit its row filter: {message}",
                            source.name,
                            number + 1,
                        ))
                    })?;
            }
        }
        // An origin no browser sends would match nothing, and the page behind
        // it would see a CORS failure and nothing else; `*` would panic in the
        // router (issue #746).
        for origin in &self.settings.allowed_origins {
            if !is_origin(origin) {
                return Err(RegistryError::new(format!(
                    "allow_origin {origin:?} is not a valid origin: it is scheme://host[:port], \
                     without a path or a trailing slash, and never a wildcard"
                )));
            }
        }

        let registry = Registry::new(sources, self.limits, self.pivot_limits);
        let mut state = AppState::from_parts(registry, tokens, &self.settings);
        if let Some(hook) = self.on_error {
            state.reporter = Reporter::with_hook(hook);
        }
        Ok(Server {
            state: Arc::new(state),
        })
    }
}

/// Whether `text` is what a browser puts into `Origin`: `scheme://host[:port]`,
/// or `null` for a page without an origin of its own.
fn is_origin(text: &str) -> bool {
    text.parse::<axum::http::HeaderValue>().is_ok()
        && (text == "null"
            || text.split_once("://").is_some_and(|(scheme, host)| {
                !scheme.is_empty() && !host.is_empty() && !host.contains(['/', '?', '#', '*'])
            }))
}

#[cfg(test)]
mod tests {
    use super::Settings;

    /// Issue #218: the owner's defaults. The Excel one stays under the sheet's
    /// 1 048 575 rows, which is the hard bound whatever is set.
    #[test]
    fn the_bounds_of_work_have_their_decided_defaults() {
        let settings = Settings::default();
        assert_eq!(settings.max_xlsx_rows, 1_000_000);
        assert_eq!(settings.max_tree_rows, 5_000_000);
    }
}
