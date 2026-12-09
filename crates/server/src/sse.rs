use std::convert::Infallible;
use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures::{Stream, StreamExt};
use serde_json::json;
use tokio_stream::wrappers::BroadcastStream;
use tokio_util::sync::CancellationToken;

use crate::app::App;

const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// `GET /api/events` : un événement `changed` `{ date }` après chaque écriture
/// réussie (REST, MCP ou rollover). Le flux se termine à l'arrêt du serveur.
pub async fn events(
    State(app): State<App>,
    Extension(shutdown): Extension<CancellationToken>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let today = app.today();
    let stream = BroadcastStream::new(app.subscribe())
        // Abonné en retard : des événements ont été perdus, on force un rechargement.
        .map(move |msg| Ok(changed(msg.unwrap_or(today))))
        .take_until(shutdown.cancelled_owned());
    Sse::new(stream).keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
}

fn changed(date: chrono::NaiveDate) -> Event {
    Event::default()
        .event("changed")
        .data(json!({ "date": date }).to_string())
}
