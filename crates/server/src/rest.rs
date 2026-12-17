use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use daylimiter_core::{
    DayView, Error, ErrorKind, LaterView, NewTask, Overview, Status, Task, TaskPatch, parse_date,
    parse_status,
};
use serde::Deserialize;
use serde_json::json;

use crate::app::App;

pub fn router() -> Router<App> {
    Router::new()
        .route("/days", get(list_days))
        .route("/days/{date}", get(get_day))
        .route("/tasks", post(create_task))
        .route("/tasks/{id}", patch(update_task).delete(delete_task))
        .route("/tasks/{id}/defer", post(defer_task))
        .route("/tasks/{id}/restore", post(restore_task))
        .route("/later", get(list_later))
}

async fn list_later(State(app): State<App>) -> Result<Json<LaterView>, ApiError> {
    Ok(Json(app.later()?))
}

async fn defer_task(
    State(app): State<App>,
    Path(id): Path<String>,
) -> Result<Json<Task>, ApiError> {
    Ok(Json(app.defer_task(&id)?))
}

async fn restore_task(
    State(app): State<App>,
    Path(id): Path<String>,
) -> Result<Json<Task>, ApiError> {
    Ok(Json(app.restore_task(&id)?))
}

async fn list_days(State(app): State<App>) -> Result<Json<Overview>, ApiError> {
    Ok(Json(app.overview()?))
}

async fn get_day(
    State(app): State<App>,
    Path(date): Path<String>,
) -> Result<Json<DayView>, ApiError> {
    let date = parse_date(&date)?;
    Ok(Json(app.day(Some(date))?))
}

#[derive(Deserialize)]
struct CreateBody {
    title: String,
    points: i64,
    status: Option<String>,
}

async fn create_task(
    State(app): State<App>,
    body: Result<Json<CreateBody>, JsonRejection>,
) -> Result<(StatusCode, Json<Task>), ApiError> {
    let Json(body) = body?;
    let status = body.status.as_deref().map(parse_status).transpose()?;
    let task = app.add_task(NewTask {
        title: body.title,
        points: body.points,
        status: status.unwrap_or(Status::Todo),
    })?;
    Ok((StatusCode::CREATED, Json(task)))
}

#[derive(Deserialize)]
struct PatchBody {
    title: Option<String>,
    points: Option<i64>,
    status: Option<String>,
}

async fn update_task(
    State(app): State<App>,
    Path(id): Path<String>,
    body: Result<Json<PatchBody>, JsonRejection>,
) -> Result<Json<Task>, ApiError> {
    let Json(body) = body?;
    let patch = TaskPatch {
        title: body.title,
        points: body.points,
        status: body.status.as_deref().map(parse_status).transpose()?,
    };
    Ok(Json(app.update_task(&id, patch)?))
}

async fn delete_task(
    State(app): State<App>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    app.delete_task(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Erreur API : `{ "error": "<code>", "message": "<texte>" }`.
pub struct ApiError {
    kind: ErrorKind,
    message: String,
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        if e.kind() == ErrorKind::Storage {
            tracing::error!(error = %e, "échec de stockage");
        }
        Self {
            kind: e.kind(),
            message: e.to_string(),
        }
    }
}

impl From<JsonRejection> for ApiError {
    fn from(e: JsonRejection) -> Self {
        Self {
            kind: ErrorKind::InvalidInput,
            message: e.body_text(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.kind {
            ErrorKind::InvalidInput => StatusCode::BAD_REQUEST,
            ErrorKind::NotFound => StatusCode::NOT_FOUND,
            ErrorKind::ReadOnly => StatusCode::CONFLICT,
            ErrorKind::Storage => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = json!({ "error": self.kind.code(), "message": self.message });
        (status, Json(body)).into_response()
    }
}
