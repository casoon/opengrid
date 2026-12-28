//! How the command ends: the stop signal, and the streams that would otherwise
//! never end (issue #744).

use std::pin::Pin;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes, HttpBody};
use axum::http::header;
use axum::response::Response;
use http_body::Frame;
use tokio::sync::watch;

/// Resolves at Ctrl-C, and at SIGTERM where there is one.
pub async fn stop_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Ends `response` once `stopping` turns true, if it is an event stream: a
/// graceful shutdown waits for every open answer, and `/watch` has no end of
/// its own. A watcher asks again by itself; a query and an export run to theirs.
pub fn ends_with_the_server(response: Response, mut stopping: watch::Receiver<bool>) -> Response {
    let streams = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| value == "text/event-stream");
    if !streams {
        return response;
    }
    response.map(|body| {
        Body::new(UntilStopped {
            body,
            stopped: Box::pin(async move {
                let _ = stopping.wait_for(|stopping| *stopping).await;
            }),
        })
    })
}

struct UntilStopped {
    body: Body,
    stopped: Pin<Box<dyn Future<Output = ()> + Send>>,
}

impl HttpBody for UntilStopped {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        if self.stopped.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Pin::new(&mut self.body).poll_frame(cx)
    }
}
