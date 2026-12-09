use std::convert::Infallible;
use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::Stream;
use futures_util::stream;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::app::App;

const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// `GET /api/events` : un événement `changed` `{ date }` après chaque écriture
/// réussie (REST, MCP ou rollover). Le flux se termine à l'arrêt du serveur.
pub async fn events(
    State(app): State<App>,
    Extension(shutdown): Extension<CancellationToken>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = app.subscribe();
    let stream = stream::unfold((app, rx, shutdown), |(app, mut rx, shutdown)| async move {
        let date = tokio::select! {
            _ = shutdown.cancelled() => return None,
            msg = rx.recv() => match msg {
                Ok(date) => date,
                // Abonné en retard : des événements ont été perdus, on force un rechargement.
                Err(RecvError::Lagged(_)) => app.today(),
                Err(RecvError::Closed) => return None,
            },
        };
        let event = Event::default()
            .event("changed")
            .data(json!({ "date": date }).to_string());
        Some((Ok(event), (app, rx, shutdown)))
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
}
