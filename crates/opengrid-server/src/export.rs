//! `POST /export/{source}` — every row of a query's answer, streamed as a file
//! (issue #2, E33).
//!
//! The request is the one `POST /query` takes: the same body, the same token,
//! and the same path through [`admit`] — the client schema narrowed to
//! `allowed_fields`, the mandatory row filter and-ed in, both validations. The
//! only rule that differs is the bound: `max_export_rows` takes the place of
//! `max_limit`, because an export is every match, not a page.
//!
//! # Format and options
//!
//! `?format=csv`, `?format=json` or `?format=xlsx`; without it, whichever of
//! `text/csv`, `application/json` and the XLSX media type the `Accept` header
//! prefers; without any, CSV. An XLSX file (issue #72) is written as the rows
//! come and goes out as one piece at the end — a ZIP archive cannot be sent in
//! pieces — so its status and headers still come first. The CSV
//! options are parameters too, spelled as `exportRows` spells them —
//! `delimiter`, `bom`, `protectFormulas`, `null` — and checked with
//! [`CsvOptions::check`] before anything runs. An unknown parameter, and a CSV
//! option on a JSON export, are refused rather than ignored.
//!
//! # Before the first byte
//!
//! Everything that can still be a status code is decided before the first byte
//! goes out: the request, the count, and the first piece. An export with more
//! rows than `max_export_rows` is a `413` then — **counted, not cut off**: a
//! limit in the cursor would only notice after that many rows had been sent,
//! too late for a status, and the file would end short without saying so. The
//! count and the rows come from one snapshot (see `opengrid-connector-postgres`),
//! so the number in [`ROWS_HEADER`] is the number of rows that come.
//!
//! The timeout bounds the time to the first byte and then **each** fetch from
//! the source; the whole length is bounded by `max_export_rows`, not by a
//! clock — a million rows to a slow client may take longer than any one query.
//!
//! # Streaming
//!
//! The rows are read a piece at a time and written through `opengrid-export`
//! into a bounded channel that is the response body. The channel holds at most
//! [`BUFFERED_PIECES`] pieces; when the client reads slowly, the next fetch
//! waits, so the server holds a few pieces whatever the export's length.
//!
//! A client that goes away is noticed while the next piece is read, by its
//! dropped body — an Excel file sends nothing until its end, so a failed send
//! would come too late (issue #747). The export is dropped, and PostgreSQL's
//! transaction and cursor end with it.
//!
//! # Three bounds on what an export holds
//!
//! An export holds a pooled connection and a snapshot (its `xmin`, which keeps
//! `VACUUM` from removing rows that are dead since it began) for as long as it
//! runs, and a client decides how long that is. So:
//!
//! 1. **Each piece must be taken within the timeout.** A client that stops
//!    reading keeps the channel full; when a piece waits longer than that, the
//!    body is broken off and the export dropped — connection out of the pool,
//!    transaction and cursor gone.
//! 2. **At most `max_concurrent_exports` at once** (its default in
//!    `Registry::default_concurrent_exports`, why in
//!    `docs/guides/where-queries-run.mdx`, "For operators"). One more is a `503`,
//!    code `busy`, before any database work, so exports never take the connections `/query`
//!    needs.
//! 3. **PostgreSQL's own backstop**: the transaction sets
//!    `idle_in_transaction_session_timeout` to [`BACKSTOP_FACTOR`] times
//!    the timeout, and the database ends it if the server's own bound ever
//!    fails.
//!
//! The local engine holds its whole answer (columns, not values) for the length
//! of the download instead of a cursor; the same bounds apply to it.
//!
//! # Never a short file that looks whole
//!
//! A failure **after** the first byte cannot be a status any more; the body is
//! broken off instead, so the connection ends without the end of a chunked
//! body and a client can never mistake half a file for a whole one. The body's
//! sender lives in an [`Outlet`] that breaks the body off when it is dropped
//! without having reached the end — a panic after the first byte included.
//! That holds end to end only over HTTP/1.1 chunked or HTTP/2: a proxy that
//! speaks HTTP/1.0 to the client turns the break into an ordinary end of file
//! (for nginx: `proxy_http_version 1.1`).
//!
//! # A pivot as a workbook
//!
//! `POST /pivot/{source}?format=xlsx` (issue #331) answers the pivot as the one
//! flat sheet its CSV is, instead of the wire form: [`pivot_words`] reads the
//! parameters, [`pivot_workbook`] writes the file. A pivot is bounded and
//! answered whole, so nothing is streamed; it takes a place among
//! `max_concurrent_exports` all the same, and `max_xlsx_rows` bounds it.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, Query as Parameters, State};
use axum::http::{HeaderMap, HeaderValue, Uri, header};
use axum::response::Response;
use http_body_util::channel::{Channel, Sender};
use opengrid_connector::Cancel;
use opengrid_datasource::wire::{ErrorCode, WireError};
use opengrid_datasource::{DataSourceError, QueryResult};
use opengrid_export::{
    CsvOptions, CsvWriter, EnglishPivotLabels, JsonWriter, PivotLabels, XLSX_MAX_ROWS,
    XLSX_MEDIA_TYPE, XlsxWriter,
};
use opengrid_pivot::{Calc, Measure, PivotResult};
use opengrid_query::{Limits, ValidatedQuery};
use tokio::sync::{OwnedSemaphorePermit, oneshot};

use crate::api::{AppState, Failure, Reporter, admit, source_failed, watched_body};
use crate::registry::Source;

/// Rows read from the source at a time — the `max_limit` a page has by default,
/// and the `chunkSize` `exportRows` fetches in the browser.
const PIECE_ROWS: usize = 10_000;

/// Pieces the body holds ahead of the client. With the one being written and
/// the one being read, this is all an export keeps in memory.
const BUFFERED_PIECES: usize = 2;

/// PostgreSQL's backstop, in multiples of the timeout. The server bounds each
/// pause in the transaction itself — a piece taken within the timeout, then a
/// piece written, which takes milliseconds — so twice that is only reached
/// when the server's own bound has failed.
const BACKSTOP_FACTOR: u32 = 2;

/// The response header that carries the number of rows, known before the
/// first byte — a client's progress and its own bound read it.
pub(crate) const ROWS_HEADER: &str = "x-total-count";

/// The CSV options as parameters: the names `exportRows` and `get_pivot` take,
/// so a page spells them one way. A test in `opengrid-web-components`
/// (`api.rs`) compares this list with the loader's.
const CSV_PARAMETERS: [&str; 4] = ["delimiter", "bom", "protectFormulas", "null"];

/// What the export is written as.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Format {
    Csv(CsvOptions),
    Json,
    Xlsx,
}

impl Format {
    fn content_type(&self) -> &'static str {
        match self {
            Format::Csv(_) => "text/csv; charset=utf-8",
            Format::Json => "application/json",
            Format::Xlsx => XLSX_MEDIA_TYPE,
        }
    }

    fn extension(&self) -> &'static str {
        match self {
            Format::Csv(_) => "csv",
            Format::Json => "json",
            Format::Xlsx => "xlsx",
        }
    }
}

/// `POST /export/{source}`.
pub(crate) async fn export(
    State(state): State<Arc<AppState>>,
    Path(source_name): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Failure> {
    let body = crate::api::payload(body, &state)?;
    let limits = Limits {
        max_limit: state.max_export_rows,
        ..state.registry.limits
    };
    let (source, query) = admit(&state, &source_name, &headers, &body, &limits, None)?;
    let format = format_of(&uri, headers.get(header::ACCEPT))?;
    let header_texts = header_texts_of(&uri, &format)?;
    // A tree export builds the whole tree before it counts (issue #218).
    crate::api::within_tree_bound(&state, &source, &query).await?;

    // Before any database work: an export over the bound costs nothing.
    let permit = place(&state)?;

    let (ready, started) = oneshot::channel();
    let (sender, channel) = Channel::<Bytes, Broken>::new(BUFFERED_PIECES);
    let (body, gone) = watched_body(channel);
    tokio::spawn(stream(
        Arc::clone(&source),
        query,
        format.clone(),
        header_texts,
        state.max_export_rows,
        state.max_xlsx_rows,
        state.timeout,
        ready,
        Outlet::new(sender),
        gone,
        permit,
        state.reporter.clone(),
    ));

    // Dropping `started` — on the timeout, or when the client leaves before
    // the answer — is what tells the task to give up and cancel its statement.
    let rows = match tokio::time::timeout(state.timeout, started).await {
        Err(_) => {
            return Err(WireError::new(
                ErrorCode::LimitExceeded,
                format!(
                    "the export took longer than {} ms to start",
                    state.timeout.as_millis()
                ),
            )
            .into());
        }
        // The task ended without a word, which only a panic does.
        Ok(Err(_)) => {
            return Err(state
                .reporter
                .backend("the export task ended without a word (a panic)")
                .into());
        }
        Ok(Ok(started)) => started?,
    };

    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.content_type()),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        content_disposition(&source.name, format.extension()),
    );
    headers.insert(ROWS_HEADER, HeaderValue::from(rows));
    Ok(response)
}

/// A place among `max_concurrent_exports`, or `busy` — a `503`: the same
/// export may pass in a moment.
pub(crate) fn place(state: &AppState) -> Result<OwnedSemaphorePermit, WireError> {
    Arc::clone(&state.exports).try_acquire_owned().map_err(|_| {
        WireError::new(
            ErrorCode::Busy,
            format!(
                "{} exports are running, the most this server runs at once \
                     (max_concurrent_exports); try again later",
                state.max_concurrent_exports
            ),
        )
    })
}

/// The words of a pivot's workbook where the data has none — the element's
/// texts, under the names `set_texts` gives them, and its English defaults
/// ([`EnglishPivotLabels`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PivotWords {
    no_value: String,
    empty_value: String,
    total: String,
    /// With `{value}` where the closed group's header goes.
    subtotal: String,
    /// What a calculated measure is shown as (issue #329), in the order of
    /// `Calc::ALL`: a share of the row, the column, the total; a running total.
    calcs: [String; 4],
    /// The calculated measures of the pivot being written, by alias — the
    /// query's, set with [`PivotWords::showing`]; the answer does not say.
    shown: Vec<(String, Calc)>,
}

/// The parameters that carry [`PivotWords`], in the order of its fields.
const PIVOT_WORDS: [&str; 8] = [
    "noValue",
    "emptyValue",
    "total",
    "subtotal",
    "shareOfRow",
    "shareOfColumn",
    "shareOfTotal",
    "runningTotal",
];

impl PivotWords {
    /// These words for a pivot of `values`: its calculated measures are named
    /// by what they show.
    pub(crate) fn showing(mut self, values: &[Measure]) -> Self {
        self.shown = values
            .iter()
            .filter_map(|value| Some((value.aggregate.alias.to_string(), value.calc?)))
            .collect();
        self
    }
}

impl Default for PivotWords {
    fn default() -> Self {
        Self {
            no_value: EnglishPivotLabels::NO_VALUE.to_owned(),
            empty_value: EnglishPivotLabels::EMPTY_VALUE.to_owned(),
            total: EnglishPivotLabels::TOTAL.to_owned(),
            subtotal: EnglishPivotLabels::SUBTOTAL.to_owned(),
            calcs: [
                "share of row",
                "share of column",
                "share of total",
                "running total",
            ]
            .map(str::to_owned),
            shown: Vec::new(),
        }
    }
}

impl PivotLabels for PivotWords {
    fn dimension(&self, value: Option<&str>) -> String {
        match value {
            None => self.no_value.clone(),
            Some("") => self.empty_value.clone(),
            Some(text) => text.to_owned(),
        }
    }

    fn total(&self) -> String {
        self.total.clone()
    }

    fn subtotal(&self, value: &str) -> String {
        self.subtotal.replace("{value}", value)
    }

    fn calc(&self, alias: &str) -> Option<String> {
        let (_, calc) = self.shown.iter().find(|(shown, _)| shown == alias)?;
        let index = Calc::ALL.iter().position(|known| known == calc)?;
        Some(self.calcs[index].clone())
    }
}

/// Whether `POST /pivot` is asked for a workbook, and in which words: `None`
/// without `format` — the wire form, as before, whatever else the query string
/// holds. With it, the parameters are checked as an export's are: `format` is
/// `xlsx`, and nothing but the words may come with it.
pub(crate) fn pivot_words(uri: &Uri) -> Result<Option<PivotWords>, WireError> {
    let malformed = |message: String| WireError::new(ErrorCode::Malformed, message);

    let Parameters(pairs) = Parameters::<Vec<(String, String)>>::try_from_uri(uri)
        .map_err(|error| malformed(format!("the query string: {error}")))?;
    if !pairs.iter().any(|(key, _)| key == "format") {
        return Ok(None);
    }

    let mut words = PivotWords::default();
    let mut seen: Vec<&str> = Vec::new();
    for (key, value) in &pairs {
        if seen.contains(&key.as_str()) {
            return Err(malformed(format!("{key:?} is given twice")));
        }
        seen.push(key);
        let [no_value, empty_value, total, subtotal, calcs @ ..] = PIVOT_WORDS;
        let word = match key.as_str() {
            "format" if value == "xlsx" => continue,
            "format" => {
                return Err(malformed(format!(
                    "format is \"xlsx\" for a pivot, not {value:?}; without it the answer is \
                     the pivot itself"
                )));
            }
            key if key == no_value => &mut words.no_value,
            key if key == empty_value => &mut words.empty_value,
            key if key == total => &mut words.total,
            key if key == subtotal => &mut words.subtotal,
            key if calcs.contains(&key) => {
                let index = calcs.iter().position(|calc| *calc == key).unwrap_or(0);
                &mut words.calcs[index]
            }
            _ => {
                return Err(malformed(format!(
                    "{key:?} is not a parameter of a pivot's export (format, {})",
                    PIVOT_WORDS.join(", ")
                )));
            }
        };
        value.clone_into(word);
    }
    Ok(Some(words))
}

/// A pivot as an XLSX file: one flat sheet, as `XlsxWriter::write_pivot` lays
/// it out. `_permit` is its place among `max_concurrent_exports`, held until
/// the file is assembled — off the async threads, as every workbook is.
pub(crate) async fn pivot_workbook(
    state: &AppState,
    source: &str,
    pivot: PivotResult,
    words: PivotWords,
    _permit: OwnedSemaphorePermit,
) -> Result<Response, Failure> {
    let rows = pivot.row_count() as u64;
    let bound = XLSX_MAX_ROWS.min(state.max_xlsx_rows);
    if rows > bound {
        return Err(WireError::new(
            ErrorCode::LimitExceeded,
            format!(
                "the pivot has {rows} rows, more than the {bound} an Excel export may have \
                 (max_xlsx_rows, at most the {XLSX_MAX_ROWS} a sheet holds)"
            ),
        )
        .into());
    }

    let sheet = source.to_owned();
    let written = tokio::task::spawn_blocking(move || {
        // `Err(Ok(_))` is Excel's limit, `Err(Err(_))` the writer's failure.
        let mut writer = XlsxWriter::new(&sheet).map_err(Err)?;
        writer.write_pivot(&pivot, &words).map_err(Ok)?;
        writer.finish().map_err(Err)
    })
    .await
    .unwrap_or_else(|_| Err(Err("the XLSX file could not be assembled".to_owned())));
    let file = match written {
        Ok(file) => file,
        // A value past what Excel holds: the caller's to narrow.
        Err(Ok(message)) => return Err(WireError::new(ErrorCode::LimitExceeded, message).into()),
        Err(Err(message)) => return Err(state.reporter.backend(message).into()),
    };

    let mut response = Response::new(Body::from(file));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(XLSX_MEDIA_TYPE),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        content_disposition(source, "xlsx"),
    );
    headers.insert(ROWS_HEADER, HeaderValue::from(rows));
    Ok(response)
}

/// The export itself, in its own task: the handler waits for its first piece
/// (or its failure) through `ready`, and the rest goes to the body. `_permit`
/// is its place among `max_concurrent_exports`, given back when the task ends.
#[allow(clippy::too_many_arguments)]
async fn stream(
    source: Arc<Source>,
    query: ValidatedQuery,
    format: Format,
    header_texts: BTreeMap<String, String>,
    max_rows: u64,
    max_xlsx_rows: u64,
    timeout: Duration,
    mut ready: oneshot::Sender<Result<u64, Failure>>,
    mut outlet: Outlet,
    gone: impl Future<Output = ()>,
    _permit: OwnedSemaphorePermit,
    reporter: Reporter,
) {
    // Before the first byte: every step races the handler, which gives up on
    // the timeout or when the client leaves — `ready.closed()` resolves then.
    // A failure is still a status then, and a clean one hands the connection
    // back (`close`); a step given up on drops it.
    let backstop = timeout * BACKSTOP_FACTOR;
    // A tree (T8, issue #166) is answered whole, the way `/query` answers it,
    // and handed out in pieces with their part of the tree.
    let opened = async {
        if query.tree.is_some() {
            Ok(opengrid_connector::tree_export(&*source.data, &query))
        } else {
            source.data.export(&query, backstop).await
        }
    };
    let mut rows = match step(opened, ready.closed(), None).await {
        None => return,
        Some(Err(error)) => {
            let _ = ready.send(Err(source_failed(error, &reporter).into()));
            return;
        }
        Some(Ok(rows)) => rows,
    };
    let canceller = rows.canceller();

    let count = match step(rows.count(), ready.closed(), canceller.as_ref()).await {
        None => return,
        Some(Err(error)) => {
            let _ = ready.send(Err(source_failed(error, &reporter).into()));
            rows.close().await;
            return;
        }
        Some(Ok(count)) => count,
    };
    if format == Format::Xlsx && count > XLSX_MAX_ROWS.min(max_xlsx_rows) {
        let _ = ready.send(Err(WireError::new(
            ErrorCode::LimitExceeded,
            format!(
                "the export has {count} rows, more than the {} an Excel export may have \
                 (max_xlsx_rows, at most the {XLSX_MAX_ROWS} a sheet holds); export it as CSV or JSON",
                XLSX_MAX_ROWS.min(max_xlsx_rows)
            ),
        )
        .into()));
        rows.close().await;
        return;
    }
    if count > max_rows {
        let _ = ready.send(Err(WireError::new(
            ErrorCode::LimitExceeded,
            format!(
                "the export has {count} rows, more than the {max_rows} allowed (max_export_rows)"
            ),
        )
        .into()));
        rows.close().await;
        return;
    }

    let first = match step(
        rows.next_piece(PIECE_ROWS),
        ready.closed(),
        canceller.as_ref(),
    )
    .await
    {
        None => return,
        Some(Err(error)) => {
            let _ = ready.send(Err(source_failed(error, &reporter).into()));
            rows.close().await;
            return;
        }
        Some(Ok(first)) => first,
    };

    let mut writer = match Writer::new(format, &source.name, header_texts) {
        Ok(writer) => writer,
        Err(message) => {
            let _ = ready.send(Err(reporter.backend(message).into()));
            rows.close().await;
            return;
        }
    };
    let mut last = first.row_count() < PIECE_ROWS;
    // The channel is empty, so this does not wait for the client.
    let piece = match writer.write(&first) {
        Ok(piece) => piece,
        Err(message) => {
            let _ = ready.send(Err(WireError::new(ErrorCode::LimitExceeded, message).into()));
            rows.close().await;
            return;
        }
    };
    if !piece.is_empty() && outlet.send(piece, timeout).await.is_err() {
        return;
    }
    drop(first);
    if ready.send(Ok(count)).is_err() {
        // The handler gave up in the meantime; dropping `rows` ends the export.
        return;
    }

    // After the first byte: each fetch has the timeout to itself, and so has
    // the client to take each piece. Any return from here on without
    // `finish` breaks the body off (`Outlet`).
    let mut gone = std::pin::pin!(gone);
    while !last {
        let give_up = async {
            tokio::select! {
                () = tokio::time::sleep(timeout) => {}
                () = &mut gone => {}
            }
        };
        let piece = match step(rows.next_piece(PIECE_ROWS), give_up, canceller.as_ref()).await {
            Some(Ok(piece)) => piece,
            Some(Err(error)) => {
                outlet.abort(source_failed(error, &reporter).message);
                return;
            }
            None => {
                outlet.abort(format!(
                    "a fetch took longer than {} ms",
                    timeout.as_millis()
                ));
                return;
            }
        };
        last = piece.row_count() < PIECE_ROWS;
        let piece = match writer.write(&piece) {
            Ok(piece) => piece,
            Err(message) => {
                outlet.abort(message);
                return;
            }
        };
        if !piece.is_empty() && outlet.send(piece, timeout).await.is_err() {
            // The client is gone, or took too long. Dropping `rows` ends the
            // transaction.
            return;
        }
    }
    // The source is read to the end: its transaction can go before the file
    // is assembled.
    drop(rows);
    let end = match writer.finish().await {
        Ok(end) => end,
        Err(message) => {
            outlet.abort(message);
            return;
        }
    };
    if let Some(end) = end
        && outlet.send(end, timeout).await.is_err()
    {
        return;
    }
    outlet.finish();
}

/// The body's sender, which breaks the body off when it is dropped before the
/// end — on every early return, and on a panic, since unwinding drops it too.
/// Only [`Outlet::finish`] ends the body as a whole file.
struct Outlet {
    /// `Some` until the body is ended, one way or the other.
    sender: Option<Sender<Bytes, Broken>>,
}

impl Outlet {
    fn new(sender: Sender<Bytes, Broken>) -> Self {
        Self {
            sender: Some(sender),
        }
    }

    /// Hands a piece to the client, which has `deadline` to take it — a
    /// client that stops reading keeps the channel full, and would otherwise
    /// keep the export, its connection and its snapshot as long as it liked.
    /// `Err` means the export is over: the client left, or was too slow and
    /// the body is broken off.
    async fn send(&mut self, piece: Bytes, deadline: Duration) -> Result<(), ()> {
        let sender = self.sender.as_mut().expect("sending before the end");
        match tokio::time::timeout(deadline, sender.send_data(piece)).await {
            Ok(Ok(())) => Ok(()),
            // Nobody is reading any more.
            Ok(Err(_)) => Err(()),
            Err(_) => {
                self.abort(format!(
                    "the client took no piece for {} ms",
                    deadline.as_millis()
                ));
                Err(())
            }
        }
    }

    /// Breaks the body off: the client gets an error after what it has, never
    /// the end of a file.
    fn abort(&mut self, reason: String) {
        if let Some(sender) = self.sender.take() {
            sender.abort(Broken(reason));
        }
    }

    /// The end of the file: the body ends as a whole.
    fn finish(mut self) {
        self.sender.take();
    }
}

impl Drop for Outlet {
    fn drop(&mut self) {
        self.abort("the export ended before its last row".to_owned());
    }
}

/// One step against the source, raced against `give_up`. When `give_up` comes
/// first, the step is abandoned — and a statement it left running in the
/// database is cancelled there, not only forgotten here.
async fn step<T>(
    work: impl Future<Output = Result<T, DataSourceError>>,
    give_up: impl Future<Output = ()>,
    canceller: Option<&Arc<dyn Cancel>>,
) -> Option<Result<T, DataSourceError>> {
    tokio::select! {
        result = work => Some(result),
        () = give_up => {
            if let Some(canceller) = canceller {
                canceller.cancel().await;
            }
            None
        }
    }
}

/// Why a body that had started was broken off. The client sees the connection
/// end without the end of the body, never a file that looks complete.
#[derive(Debug)]
struct Broken(String);

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the export broke off: {}", self.0)
    }
}

impl std::error::Error for Broken {}

/// The writer of the chosen format, piece by piece.
enum Writer {
    Csv(CsvWriter),
    Json(JsonWriter),
    Xlsx(Box<XlsxWriter>),
}

impl Writer {
    fn new(
        format: Format,
        source: &str,
        headers: BTreeMap<String, String>,
    ) -> Result<Self, String> {
        Ok(match format {
            Format::Csv(options) => Writer::Csv(CsvWriter::new(options).with_headers(headers)),
            Format::Json => Writer::Json(JsonWriter::new()),
            Format::Xlsx => Writer::Xlsx(Box::new(XlsxWriter::new(source)?.with_headers(headers))),
        })
    }

    /// The next piece; the first carries the header, or the `[`. An XLSX
    /// piece goes into the workbook and nothing goes out yet. `Err` is a
    /// value past what Excel holds.
    fn write(&mut self, piece: &QueryResult) -> Result<Bytes, String> {
        Ok(Bytes::from(match self {
            Writer::Csv(writer) => writer.write(piece),
            Writer::Json(writer) => writer.write(piece),
            Writer::Xlsx(writer) => {
                writer.write(piece)?;
                String::new()
            }
        }))
    }

    /// What closes the file: the `]` of a JSON array, the whole XLSX file —
    /// assembled off the async threads, it compresses every row — nothing for
    /// a CSV.
    async fn finish(self) -> Result<Option<Bytes>, String> {
        match self {
            Writer::Csv(_) => Ok(None),
            Writer::Json(writer) => Ok(Some(Bytes::from(writer.finish()))),
            Writer::Xlsx(writer) => tokio::task::spawn_blocking(move || writer.finish())
                .await
                .map_err(|_| "the XLSX file could not be assembled".to_owned())?
                .map(|file| Some(Bytes::from(file))),
        }
    }
}

/// The prefix of a header text parameter: `header.city=Address · City` names
/// the column `city` as the file's header says (issue #353).
const HEADER_PREFIX: &str = "header.";

/// The header texts of a CSV or XLSX export, by field name. A JSON export has
/// no header row, and a text that would do nothing is refused, not ignored.
fn header_texts_of(uri: &Uri, format: &Format) -> Result<BTreeMap<String, String>, WireError> {
    let Parameters(pairs) =
        Parameters::<Vec<(String, String)>>::try_from_uri(uri).map_err(|error| {
            WireError::new(ErrorCode::Malformed, format!("the query string: {error}"))
        })?;
    let mut texts = BTreeMap::new();
    for (key, value) in pairs {
        let Some(column) = key.strip_prefix(HEADER_PREFIX) else {
            continue;
        };
        if *format == Format::Json {
            return Err(WireError::new(
                ErrorCode::Malformed,
                format!("{key:?} names a header, and a JSON export has none"),
            ));
        }
        if column.is_empty() {
            return Err(WireError::new(
                ErrorCode::Malformed,
                format!("{key:?}: the column is missing after {HEADER_PREFIX}"),
            ));
        }
        texts.insert(column.to_owned(), value);
    }
    Ok(texts)
}

/// The format and its options, from the request's query string and `Accept`.
fn format_of(uri: &Uri, accept: Option<&HeaderValue>) -> Result<Format, WireError> {
    let malformed = |message: String| WireError::new(ErrorCode::Malformed, message);

    let Parameters(pairs) = Parameters::<Vec<(String, String)>>::try_from_uri(uri)
        .map_err(|error| malformed(format!("the query string: {error}")))?;

    let mut seen: Vec<&str> = Vec::new();
    for (key, _) in &pairs {
        if key != "format"
            && !CSV_PARAMETERS.contains(&key.as_str())
            && !key.starts_with(HEADER_PREFIX)
        {
            return Err(malformed(format!(
                "{key:?} is not a parameter of an export (format, {}, {HEADER_PREFIX}<column>)",
                CSV_PARAMETERS.join(", ")
            )));
        }
        if seen.contains(&key.as_str()) {
            return Err(malformed(format!("{key:?} is given twice")));
        }
        seen.push(key);
    }
    let value = |key: &str| {
        pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };

    let kind = match value("format") {
        Some("csv") => Kind::Csv,
        Some("json") => Kind::Json,
        Some("xlsx") => Kind::Xlsx,
        Some(other) => {
            return Err(malformed(format!(
                "format is \"csv\", \"json\" or \"xlsx\", not {other:?}"
            )));
        }
        None => accept.map_or(Kind::Csv, preferred),
    };
    if kind != Kind::Csv {
        let name = if kind == Kind::Json { "JSON" } else { "XLSX" };
        // A CSV option on another export would do nothing, and do it silently.
        if let Some(stray) = CSV_PARAMETERS.iter().find(|key| value(key).is_some()) {
            return Err(malformed(format!(
                "{stray:?} is a CSV option, and this export is {name}"
            )));
        }
        return Ok(if kind == Kind::Json {
            Format::Json
        } else {
            Format::Xlsx
        });
    }

    let [delimiter_key, bom_key, protect_key, null_key] = CSV_PARAMETERS;
    let flag = |key: &str| match value(key) {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(other) => Err(malformed(format!("{key} is true or false, not {other:?}"))),
    };
    let mut options = CsvOptions::default();
    if let Some(delimiter) = value(delimiter_key) {
        let mut chars = delimiter.chars();
        match (chars.next(), chars.next()) {
            (Some(one), None) => options.delimiter = one,
            _ => return Err(malformed(format!("{delimiter_key}: one character"))),
        }
    }
    if let Some(bom) = flag(bom_key)? {
        options.bom = bom;
    }
    if let Some(protect) = flag(protect_key)? {
        options.protect_formulas = protect;
    }
    if let Some(null) = value(null_key) {
        options.null = null.to_owned();
    }
    // The writers trust options that passed this; this is the boundary.
    options
        .check()
        .map_err(|message| malformed(message.to_owned()))?;
    Ok(Format::Csv(options))
}

/// Which export `Accept` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Csv,
    Json,
    Xlsx,
}

/// The export `Accept` prefers among CSV, JSON and XLSX. The higher `q` wins,
/// the earlier one on a tie; a header that names none leaves the default, CSV.
fn preferred(accept: &HeaderValue) -> Kind {
    let Ok(accept) = accept.to_str() else {
        return Kind::Csv;
    };
    let mut best: Option<(Kind, f32)> = None;
    for entry in accept.split(',') {
        let mut parts = entry.split(';');
        let kind = match parts.next().map(str::trim) {
            Some(media) if media.eq_ignore_ascii_case("application/json") => Kind::Json,
            Some(media) if media.eq_ignore_ascii_case("text/csv") => Kind::Csv,
            Some(media) if media.eq_ignore_ascii_case(XLSX_MEDIA_TYPE) => Kind::Xlsx,
            _ => continue,
        };
        let q = parts
            .filter_map(|part| part.trim().strip_prefix("q="))
            .find_map(|q| q.trim().parse::<f32>().ok())
            .unwrap_or(1.0);
        if q > 0.0 && best.is_none_or(|(_, top)| q > top) {
            best = Some((kind, q));
        }
    }
    best.map_or(Kind::Csv, |(kind, _)| kind)
}

/// `attachment` with a file name from the source: a plain ASCII `filename`
/// for old clients — every character outside `[A-Za-z0-9._-]` becomes `_`, so
/// no quote, separator or line break reaches the header — and the exact name
/// as `filename*`, percent-encoded UTF-8 after RFC 8187.
fn content_disposition(source: &str, extension: &str) -> HeaderValue {
    let plain: String = source
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut exact = String::new();
    for byte in format!("{source}.{extension}").bytes() {
        // RFC 8187 `attr-char`: what may stand unencoded.
        if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
            exact.push(char::from(byte));
        } else {
            exact.push_str(&format!("%{byte:02X}"));
        }
    }
    HeaderValue::from_str(&format!(
        "attachment; filename=\"{plain}.{extension}\"; filename*=UTF-8''{exact}"
    ))
    .expect("only visible ASCII is left")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(options: CsvOptions) -> Result<Format, WireError> {
        Ok(Format::Csv(options))
    }

    /// `format_of` for a request with this query string, if any.
    fn format(query: Option<&str>, accept: Option<&HeaderValue>) -> Result<Format, WireError> {
        let uri: Uri = match query {
            Some(query) => format!("/export/orders?{query}"),
            None => "/export/orders".to_owned(),
        }
        .parse()
        .expect("a request URI");
        format_of(&uri, accept)
    }

    use http_body_util::BodyExt;

    /// The body a client reads: the pieces, then its end — or an error.
    async fn read(channel: Channel<Bytes, Broken>) -> (String, Option<String>) {
        let mut body = Body::new(channel);
        let mut text = String::new();
        loop {
            match body.frame().await {
                None => return (text, None),
                Some(Ok(frame)) => {
                    text.push_str(std::str::from_utf8(frame.data_ref().unwrap()).unwrap());
                }
                Some(Err(error)) => return (text, Some(error.to_string())),
            }
        }
    }

    /// Only `finish` ends the body as a whole file.
    #[tokio::test]
    async fn only_the_end_ends_the_body() {
        let (sender, channel) = Channel::new(4);
        let mut outlet = Outlet::new(sender);
        outlet
            .send(Bytes::from("a\r\n"), Duration::from_secs(1))
            .await
            .unwrap();
        outlet.finish();
        assert_eq!(read(channel).await, ("a\r\n".to_owned(), None));

        let (sender, channel) = Channel::new(4);
        let mut outlet = Outlet::new(sender);
        outlet
            .send(Bytes::from("a\r\n"), Duration::from_secs(1))
            .await
            .unwrap();
        drop(outlet);
        let (text, error) = read(channel).await;
        assert_eq!(text, "a\r\n");
        assert!(error.is_some_and(|error| error.contains("before its last row")));
    }

    /// **A panic after the first byte breaks the body off**, it does not end
    /// it: unwinding drops the outlet, and the client gets an error after the
    /// rows it has — never a shorter file that looks whole.
    #[tokio::test]
    async fn a_panic_after_the_first_byte_breaks_the_body_off() {
        let (sender, channel) = Channel::new(4);
        let task = tokio::spawn(async move {
            let mut outlet = Outlet::new(sender);
            outlet
                .send(Bytes::from("id\r\n1\r\n"), Duration::from_secs(1))
                .await
                .unwrap();
            panic!("a bug after the first piece");
        });
        assert!(task.await.unwrap_err().is_panic());
        let (text, error) = read(channel).await;
        assert_eq!(text, "id\r\n1\r\n");
        assert!(error.is_some(), "the body ended as if it were whole");
    }

    /// A client that takes no piece within the deadline is cut off: the send
    /// fails, and what the client reads afterwards ends in an error.
    #[tokio::test]
    async fn a_client_that_stops_reading_is_cut_off() {
        let (sender, channel) = Channel::new(1);
        let mut outlet = Outlet::new(sender);
        let deadline = Duration::from_millis(100);
        outlet.send(Bytes::from("one"), deadline).await.unwrap();
        // The channel holds one piece and nobody reads it.
        let started = std::time::Instant::now();
        assert!(outlet.send(Bytes::from("two"), deadline).await.is_err());
        assert!(started.elapsed() < Duration::from_secs(1));
        let (text, error) = read(channel).await;
        assert_eq!(text, "one");
        assert!(error.is_some_and(|error| error.contains("took no piece for 100 ms")));
    }

    #[test]
    fn the_format_comes_from_the_parameter_then_accept_then_the_default() {
        let accept = |value: &'static str| HeaderValue::from_static(value);
        assert_eq!(format(None, None), csv(CsvOptions::default()));
        assert_eq!(format(Some("format=json"), None), Ok(Format::Json));
        assert_eq!(
            format(Some("format=csv"), Some(&accept("application/json"))),
            csv(CsvOptions::default()),
            "the parameter wins"
        );
        assert_eq!(
            format(None, Some(&accept("application/json"))),
            Ok(Format::Json)
        );
        assert_eq!(
            format(None, Some(&accept("text/csv, application/json"))),
            csv(CsvOptions::default()),
            "the earlier one on a tie"
        );
        assert_eq!(
            format(None, Some(&accept("text/csv;q=0.5, application/json"))),
            Ok(Format::Json),
            "the higher q"
        );
        assert_eq!(
            format(None, Some(&accept("*/*"))),
            csv(CsvOptions::default())
        );
        assert_eq!(
            format(None, Some(&accept("application/json;q=0"))),
            csv(CsvOptions::default()),
            "q=0 means not this one"
        );
        // XLSX (issue #72): by the parameter, or by its media type in `Accept`.
        assert_eq!(format(Some("format=xlsx"), None), Ok(Format::Xlsx));
        assert_eq!(
            format(
                None,
                Some(&accept(
                    "text/csv;q=0.5, application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                ))
            ),
            Ok(Format::Xlsx)
        );
        assert!(format(Some("format=xls"), None).is_err());
        assert!(
            format(Some("format=xlsx&bom=false"), None)
                .unwrap_err()
                .message
                .contains("this export is XLSX"),
            "a CSV option on an XLSX export is refused"
        );
    }

    /// Issue #331: `format=xlsx` on `/pivot` and the element's words; without
    /// `format` the query string is not this module's business.
    #[test]
    fn a_pivots_workbook_is_asked_for_by_format_and_takes_only_its_words() {
        let words = |query: &str| {
            let uri: Uri = format!("/pivot/orders{query}").parse().unwrap();
            pivot_words(&uri)
        };
        assert_eq!(words(""), Ok(None));
        assert_eq!(words("?total=Summe"), Ok(None), "the wire form, as before");
        assert_eq!(words("?format=xlsx"), Ok(Some(PivotWords::default())));

        let german = words(
            "?format=xlsx&total=Summe&subtotal=Summe%20%7Bvalue%7D&noValue=(leer)&emptyValue=",
        )
        .unwrap()
        .unwrap();
        assert_eq!(german.total(), "Summe");
        assert_eq!(german.subtotal("DE"), "Summe DE");
        assert_eq!(german.dimension(None), "(leer)");
        assert_eq!(german.dimension(Some("")), "");
        assert_eq!(german.dimension(Some("DE")), "DE");

        // Issue #329: the words for a calculated measure, and only for the
        // measures the query calculates.
        let measures: Vec<Measure> = opengrid_json::from_str(
            r#"[{"fn":"count","as":"n"},
                {"fn":"count","as":"share","calc":"share_of_column"},
                {"fn":"count","as":"running","calc":"running_total"}]"#,
        )
        .unwrap();
        let shown = words("?format=xlsx&shareOfColumn=Anteil%20an%20der%20Spalte")
            .unwrap()
            .unwrap()
            .showing(&measures);
        assert_eq!(shown.calc("n"), None);
        assert_eq!(shown.calc("share").as_deref(), Some("Anteil an der Spalte"));
        assert_eq!(shown.calc("running").as_deref(), Some("running total"));
        assert_eq!(
            PivotWords::default().calc("share"),
            None,
            "no query, no word"
        );

        let refused = |query: &str| words(query).expect_err(query).message;
        assert!(refused("?format=csv").contains("\"xlsx\" for a pivot, not \"csv\""));
        assert!(refused("?format=xlsx&delimiter=%3B").contains("not a parameter"));
        assert!(refused("?format=xlsx&total=a&total=b").contains("twice"));
        assert!(refused("?format=xlsx&format=xlsx").contains("twice"));
    }

    #[test]
    fn the_csv_options_are_read_and_checked() {
        assert_eq!(
            format(
                Some("delimiter=%3B&bom=false&protectFormulas=false&null=%5CN"),
                None
            ),
            csv(CsvOptions {
                delimiter: ';',
                bom: false,
                protect_formulas: false,
                null: "\\N".to_owned(),
            })
        );
        let refused = |query: &str| {
            format(Some(query), None)
                .map(|_| ())
                .expect_err(query)
                .message
        };
        assert!(refused("filename=x").contains("not a parameter"));
        assert!(refused("format=xls").contains("\"xlsx\", not \"xls\""));
        assert!(refused("format=json&delimiter=%3B").contains("CSV option"));
        assert!(refused("delimiter=ab").contains("one character"));
        assert!(refused("bom=yes").contains("true or false"));
        assert!(refused("bom=true&bom=false").contains("twice"));
        // What `CsvOptions::check` refuses, the boundary refuses.
        assert!(refused("delimiter=%22").contains("delimiter"));
        assert!(refused("null=a%2Cb").contains("null"));
    }

    #[test]
    fn the_file_name_is_the_source_and_nothing_can_break_the_header() {
        assert_eq!(
            content_disposition("orders", "csv"),
            "attachment; filename=\"orders.csv\"; filename*=UTF-8''orders.csv"
        );
        assert_eq!(
            content_disposition("Aufträge 2026", "json"),
            "attachment; filename=\"Auftr_ge_2026.json\"; \
             filename*=UTF-8''Auftr%C3%A4ge%202026.json"
        );
        // A quote, a separator, a line break: none of them survives as itself.
        let hostile = content_disposition("a\"; filename=x.exe\r\nSet-Cookie: y/../z", "csv");
        let text = hostile.to_str().unwrap();
        assert_eq!(text.matches('"').count(), 2, "{text}");
        assert!(!text.contains(['\r', '\n', '/']), "{text}");
        assert!(!text.contains("; filename=x"), "{text}");
    }
}
