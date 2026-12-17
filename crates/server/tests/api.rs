use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use chrono::NaiveDate;
use daylimiter_core::{FixedClock, Store};
use daylimiter_server::{App, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

fn date(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

struct Harness {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    clock: Arc<FixedClock>,
    app: App,
    router: Router,
}

fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let clock = Arc::new(FixedClock::new(date(9)));
    let app = App::new(Store::open(&path).unwrap(), clock.clone());
    let router = router(app.clone(), CancellationToken::new());
    Harness {
        _dir: dir,
        path,
        clock,
        app,
        router,
    }
}

impl Harness {
    async fn call(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "localhost:7420");
        let body = match body {
            Some(v) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let res = self
            .router
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
        (status, json)
    }

    async fn add(&self, title: &str, points: i64, status: &str) -> Value {
        let (code, task) = self
            .call(
                "POST",
                "/api/tasks",
                Some(json!({ "title": title, "points": points, "status": status })),
            )
            .await;
        assert_eq!(code, StatusCode::CREATED, "{task}");
        task
    }
}

#[tokio::test]
async fn health_and_assets() {
    let h = harness();
    assert_eq!(h.call("GET", "/healthz", None).await.0, StatusCode::OK);
    let (code, body) = h.call("GET", "/", None).await;
    assert_eq!(code, StatusCode::OK);
    assert!(body.as_str().unwrap().contains("<html"));
    assert_eq!(
        h.call("GET", "/assets/app.js", None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        h.call("GET", "/assets/nope.js", None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn crud_flow() {
    let h = harness();
    let task = h.add("  Migration CI ", 40, "doing").await;
    assert_eq!(task["title"], "Migration CI");
    let id = task["id"].as_str().unwrap();

    let (code, updated) = h
        .call(
            "PATCH",
            &format!("/api/tasks/{id}"),
            Some(json!({ "status": "done", "points": 45 })),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(updated["points"], 45);

    let (code, day) = h.call("GET", "/api/days/2026-12-09", None).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(day["readonly"], false);
    assert_eq!(
        (day["score"].clone(), day["planned"].clone()),
        (json!(45), json!(45))
    );

    let (code, overview) = h.call("GET", "/api/days", None).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(overview["today"], "2026-12-09");
    assert_eq!(overview["days"][0]["score"], 45);
    assert_eq!(overview["trend"]["total"], 0);

    let (code, _) = h.call("DELETE", &format!("/api/tasks/{id}"), None).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (_, day) = h.call("GET", "/api/days/2026-12-09", None).await;
    assert_eq!(day["tasks"], json!([]));
}

#[tokio::test]
async fn invalid_input_is_400() {
    let h = harness();
    for body in [
        json!({ "title": "x", "points": 0 }),
        json!({ "title": "x", "points": -2 }),
        json!({ "title": "   ", "points": 5 }),
        json!({ "title": "x", "points": 5, "status": "wip" }),
        json!({ "title": "x" }),
        json!({ "title": "x", "points": "dix" }),
    ] {
        let (code, err) = h.call("POST", "/api/tasks", Some(body.clone())).await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(err["error"], "invalid_input", "{body}");
        assert!(err["message"].as_str().is_some_and(|m| !m.is_empty()));
    }
    let (code, err) = h.call("GET", "/api/days/09-12-2026", None).await;
    assert_eq!(
        (code, err["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_input"))
    );
}

#[tokio::test]
async fn unknown_ids_and_dates_are_404() {
    let h = harness();
    let (code, err) = h
        .call("PATCH", "/api/tasks/zzzzzz", Some(json!({ "points": 3 })))
        .await;
    assert_eq!(
        (code, err["error"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    let (code, _) = h.call("DELETE", "/api/tasks/zzzzzz", None).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _) = h.call("GET", "/api/days/2026-12-01", None).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn past_days_are_read_only_409() {
    let h = harness();
    let open = h.add("Migration CI", 40, "doing").await;
    h.add("Revue PR", 20, "done").await;
    let old_id = open["id"].as_str().unwrap();

    h.clock.set(date(10));
    let (code, err) = h
        .call(
            "PATCH",
            &format!("/api/tasks/{old_id}"),
            Some(json!({ "status": "done" })),
        )
        .await;
    assert_eq!(
        (code, err["error"].as_str()),
        (StatusCode::CONFLICT, Some("read_only"))
    );

    // La requête a déclenché le rollover : la tâche ouverte est reportée.
    let (_, today) = h.call("GET", "/api/days/2026-12-10", None).await;
    assert_eq!(today["tasks"].as_array().unwrap().len(), 1);
    assert_ne!(today["tasks"][0]["id"], open["id"]);
    let (_, past) = h.call("GET", "/api/days/2026-12-09", None).await;
    assert_eq!(past["readonly"], true);
    assert_eq!(past["score"], 20);
}

#[tokio::test]
async fn storage_failure_is_500_and_state_unchanged() {
    let h = harness();
    h.add("A", 30, "todo").await;
    std::fs::create_dir(h.path.with_file_name("tasks.json.tmp")).unwrap();

    let (code, err) = h
        .call(
            "POST",
            "/api/tasks",
            Some(json!({ "title": "B", "points": 10 })),
        )
        .await;
    assert_eq!(
        (code, err["error"].as_str()),
        (StatusCode::INTERNAL_SERVER_ERROR, Some("storage"))
    );

    let (_, day) = h.call("GET", "/api/days/2026-12-09", None).await;
    assert_eq!(day["tasks"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn persisted_file_matches_memory() {
    let h = harness();
    h.add("A", 30, "doing").await;
    h.add("B", 70, "done").await;
    let reopened = Store::open(&h.path).unwrap();
    let (_, day) = h.call("GET", "/api/days/2026-12-09", None).await;
    assert_eq!(
        serde_json::to_value(&reopened.data().days[&date(9)].tasks).unwrap(),
        day["tasks"]
    );
}

#[tokio::test]
async fn foreign_host_is_rejected() {
    let h = harness();
    let req = Request::builder()
        .uri("/api/days")
        .header(header::HOST, "evil.example:7420")
        .body(Body::empty())
        .unwrap();
    let res = h.router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn sse_emits_changed_after_mutation() {
    let h = harness();
    let req = Request::builder()
        .uri("/api/events")
        .header(header::HOST, "127.0.0.1:7420")
        .body(Body::empty())
        .unwrap();
    let res = h.router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "text/event-stream");
    let mut body = res.into_body();

    h.add("A", 10, "todo").await;

    let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .expect("événement attendu")
        .unwrap()
        .unwrap();
    let text = String::from_utf8(frame.into_data().unwrap().to_vec()).unwrap();
    assert!(text.contains("event: changed"), "{text}");
    assert!(text.contains(r#"{"date":"2026-12-09"}"#), "{text}");
}

#[tokio::test]
async fn day_change_triggers_rollover_and_event() {
    let h = harness();
    h.add("Migration CI", 40, "doing").await;
    let mut events = h.app.subscribe();

    assert!(!h.app.tick().unwrap());
    h.clock.set(date(10));
    assert!(h.app.tick().unwrap());
    assert_eq!(events.try_recv().unwrap(), date(10));
    assert!(!h.app.tick().unwrap());

    let (_, overview) = h.call("GET", "/api/days", None).await;
    assert_eq!(overview["today"], "2026-12-10");
    assert_eq!(overview["days"][1]["planned"], 40);
}

#[tokio::test]
async fn defer_restore_and_rollover() {
    let h = harness();
    let a = h.add("Migration CI", 40, "doing").await;
    let b = h.add("Runbook", 10, "todo").await;
    let (a, b) = (a["id"].as_str().unwrap(), b["id"].as_str().unwrap());

    let (code, task) = h.call("POST", &format!("/api/tasks/{a}/defer"), None).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(task["status"], "todo");
    h.call("POST", &format!("/api/tasks/{b}/defer"), None).await;

    let (code, later) = h.call("GET", "/api/later", None).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(later["planned"], 50);
    let (_, overview) = h.call("GET", "/api/days", None).await;
    assert_eq!(overview["later"], 2);

    let (code, _) = h
        .call("POST", &format!("/api/tasks/{b}/restore"), None)
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _) = h
        .call("POST", &format!("/api/tasks/{b}/restore"), None)
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    h.clock.set(date(10));
    let (_, day) = h.call("GET", "/api/days/2026-12-10", None).await;
    let titles: Vec<_> = day["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["title"].clone())
        .collect();
    assert_eq!(titles, vec![json!("Runbook"), json!("Migration CI")]);
    let (_, later) = h.call("GET", "/api/later", None).await;
    assert_eq!(later["tasks"], json!([]));
}
