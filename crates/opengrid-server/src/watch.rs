//! `GET /watch/{source}` — a stream that says when a source changed
//! (issue #328).
//!
//! **Notification only.** The server says "this source changed, ask again"; it
//! sends no rows, so nothing a row filter keeps from a caller can travel on it,
//! and the client asks the ordinary `/query` — with its token, row filter and
//! allowlist — for what it shows. The stream needs the same bearer token as
//! every other endpoint and names a source the registry knows.
//!
//! The wire is Server-Sent Events: `event: changed` with `{"source": name}`,
//! a comment every 20 seconds to keep proxies from closing an idle stream, and
//! `retry: 5000` so a client that is cut off asks again after five seconds.
//! The application says when a source changed with
//! [`Server::notify_changed`](crate::Server::notify_changed); the server cannot
//! know, since the data lives behind a connector.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use http_body_util::channel::{Channel, Sender};
use tokio::sync::broadcast::{Receiver, error::RecvError};

use crate::api::{AppState, Failure, authorize, watched_body};
use opengrid_datasource::wire::{ErrorCode, WireError};

/// Pieces waiting for a slow reader; a client that takes none of them for
/// [`KEEP_ALIVE`] is dropped.
const BUFFERED_PIECES: usize = 8;
const KEEP_ALIVE: Duration = Duration::from_secs(20);

#[derive(Debug)]
pub(crate) struct Gone;

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the watching client is gone")
    }
}

impl std::error::Error for Gone {}

pub(crate) async fn watch(
    State(state): State<Arc<AppState>>,
    Path(source_name): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    authorize(&state, &headers)?;
    if state.registry.get(&source_name).is_none() {
        return Err(WireError::new(
            ErrorCode::UnknownSource,
            format!("unknown source {source_name:?}"),
        )
        .into());
    }

    let (sender, channel) = Channel::<Bytes, Gone>::new(BUFFERED_PIECES);
    let (body, gone) = watched_body(channel);
    tokio::spawn(tell(state.changes.subscribe(), source_name, sender, gone));

    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    Ok(response.into_response())
}

/// Writes the stream until the client is `gone`, or takes no piece any more.
async fn tell(
    mut changes: Receiver<String>,
    source: String,
    mut sender: Sender<Bytes, Gone>,
    gone: impl Future<Output = ()>,
) {
    let mut gone = std::pin::pin!(gone);
    // Only a piece that was sent starts it again: another source's change is
    // nothing this client hears of, and must not put the keep-alive off.
    let mut quiet = std::pin::pin!(tokio::time::sleep(KEEP_ALIVE));
    let mut piece = Bytes::from_static(b"retry: 5000\n\n: ready\n\n");
    loop {
        match tokio::time::timeout(KEEP_ALIVE, sender.send_data(piece)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) | Err(_) => return,
        }
        quiet
            .as_mut()
            .reset(tokio::time::Instant::now() + KEEP_ALIVE);
        piece = loop {
            tokio::select! {
                () = &mut gone => return,
                changed = changes.recv() => match changed {
                    Ok(name) if name == source => break changed_event(&name),
                    Ok(_) => {}
                    // Missed some: the client asks again either way.
                    Err(RecvError::Lagged(_)) => break changed_event(&source),
                    Err(RecvError::Closed) => return,
                },
                () = &mut quiet => break Bytes::from_static(b": keep-alive\n\n"),
            }
        };
    }
}

fn changed_event(source: &str) -> Bytes {
    let data = opengrid_json::json!({ "source": source });
    Bytes::from(format!("event: changed\ndata: {data}\n\n"))
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt;
    use tokio::sync::broadcast;

    use super::*;

    /// A stream over a change list of its own, as the handler starts it.
    fn started() -> (broadcast::Sender<String>, axum::body::Body) {
        let (changes, heard) = broadcast::channel(64);
        let (sender, channel) = Channel::<Bytes, Gone>::new(BUFFERED_PIECES);
        let (body, gone) = watched_body(channel);
        tokio::spawn(tell(heard, "orders".to_owned(), sender, gone));
        (changes, body)
    }

    /// Issue #745: every change of another source started the 20 seconds
    /// again, so a busy neighbour kept the stream silent for ever.
    #[tokio::test(start_paused = true)]
    async fn another_sources_changes_do_not_put_the_keep_alive_off() {
        let (changes, mut body) = started();
        let neighbour = changes.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(KEEP_ALIVE / 2).await;
                let _ = neighbour.send("elsewhere".to_owned());
            }
        });
        let mut seen = String::new();
        let _ = tokio::time::timeout(KEEP_ALIVE * 3, async {
            while !seen.contains(": keep-alive") {
                let frame = body.frame().await.expect("a stream").expect("a frame");
                seen.push_str(std::str::from_utf8(frame.data_ref().expect("data")).unwrap());
            }
        })
        .await;
        assert!(seen.contains(": keep-alive"), "{seen:?}");
        assert!(!seen.contains("changed"), "{seen:?}");
    }

    /// Without a send there was nothing to notice the client's leaving by.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_left_is_forgotten_at_once() {
        let (changes, mut body) = started();
        body.frame().await.expect("a stream").expect("a frame");
        assert_eq!(changes.receiver_count(), 1);
        drop(body);
        tokio::time::sleep(Duration::from_millis(1)).await;
        assert_eq!(changes.receiver_count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_takes_nothing_is_dropped() {
        let (changes, body) = started();
        for _ in 0..BUFFERED_PIECES * 2 {
            let _ = changes.send("orders".to_owned());
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!(changes.receiver_count(), 1, "slow is not gone");
        tokio::time::sleep(KEEP_ALIVE * 2).await;
        assert_eq!(changes.receiver_count(), 0);
        drop(body);
    }
}
