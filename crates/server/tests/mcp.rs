use std::sync::Arc;

use chrono::NaiveDate;
use daylimiter_core::{FixedClock, Store};
use daylimiter_server::{App, DaylimiterMcp, router};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn harness() -> (tempfile::TempDir, Arc<FixedClock>, App) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(FixedClock::new(
        NaiveDate::from_ymd_opt(2026, 12, 9).unwrap(),
    ));
    let app = App::new(
        Store::open(dir.path().join("t.json")).unwrap(),
        clock.clone(),
    );
    (dir, clock, app)
}

/// Appel d'un tool via le transport HTTP réel (session complète).
async fn http_call(app: App, tool: &str, args: Value) -> Value {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ct = CancellationToken::new();
    tokio::spawn(
        axum::serve(listener, router(app, ct.clone()))
            .with_graceful_shutdown(ct.clone().cancelled_owned())
            .into_future(),
    );
    let client = TestClient::new(format!("http://127.0.0.1:{}/mcp", addr.port()));
    client
        .rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}))
        .await;
    client
        .rpc(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .await;
    let res = client
        .rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool,"arguments":args}}))
        .await;
    ct.cancel();
    res
}

struct TestClient {
    url: String,
    session: tokio::sync::Mutex<Option<String>>,
}

impl TestClient {
    fn new(url: String) -> Self {
        Self {
            url,
            session: Default::default(),
        }
    }

    /// POST JSON-RPC minimal en HTTP/1.1 brut (évite une dépendance client).
    async fn rpc(&self, body: Value) -> Value {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let url = self.url.strip_prefix("http://").unwrap();
        let (authority, path) = url.split_once('/').unwrap();
        let mut stream = tokio::net::TcpStream::connect(authority).await.unwrap();
        let body = body.to_string();
        let mut session = self.session.lock().await;
        let sid = session
            .as_deref()
            .map(|s| format!("mcp-session-id: {s}\r\n"))
            .unwrap_or_default();
        let req = format!(
            "POST /{path} HTTP/1.1\r\nhost: {authority}\r\ncontent-type: application/json\r\n\
             accept: application/json, text/event-stream\r\n{sid}content-length: {}\r\n\
             connection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        if let Some(line) = raw
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("mcp-session-id:"))
        {
            *session = Some(line.split_once(':').unwrap().1.trim().to_owned());
        }
        raw.lines()
            .filter_map(|l| l.strip_prefix("data: "))
            .filter_map(|d| serde_json::from_str::<Value>(d).ok())
            .find(|v| v.get("result").is_some() || v.get("error").is_some())
            .unwrap_or(Value::Null)
    }
}

fn text(result: &rmcp::model::CallToolResult) -> Value {
    let raw = serde_json::to_value(result).unwrap();
    serde_json::from_str(raw["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn tools_share_core_rules() {
    use daylimiter_server::mcp_params::*;
    use rmcp::handler::server::wrapper::Parameters;

    let (_dir, clock, app) = harness();
    let mcp = DaylimiterMcp::new(app.clone());

    let res = mcp
        .add_task(Parameters(AddTaskParams {
            title: "Doc runbook".into(),
            points: 15,
            status: None,
        }))
        .await;
    assert_eq!(res.is_error, Some(false));
    let task = text(&res);
    assert_eq!(task["status"], "todo");

    let res = mcp
        .add_task(Parameters(AddTaskParams {
            title: "x".into(),
            points: 0,
            status: None,
        }))
        .await;
    assert_eq!(res.is_error, Some(true));
    assert_eq!(text(&res)["error"], "invalid_input");

    let id = task["id"].as_str().unwrap().to_owned();
    clock.set(NaiveDate::from_ymd_opt(2026, 12, 10).unwrap());
    let res = mcp
        .update_task(Parameters(UpdateTaskParams {
            id: id.clone(),
            title: None,
            points: None,
            status: Some(StatusParam::Done),
        }))
        .await;
    assert_eq!(text(&res)["error"], "read_only");

    let res = mcp
        .list_tasks(Parameters(ListTasksParams { date: None }))
        .await;
    let day = text(&res);
    assert_eq!(day["date"], "2026-12-10");
    assert_eq!(day["planned"], 15);

    let res = mcp.delete_task(Parameters(DeleteTaskParams { id })).await;
    assert_eq!(text(&res)["error"], "read_only");

    let overview = text(&mcp.list_days().await);
    assert_eq!(overview["trend"]["total"], 1);
}

#[tokio::test]
async fn http_transport_end_to_end() {
    let (_dir, _clock, app) = harness();
    let res = http_call(
        app.clone(),
        "add_task",
        json!({ "title": "Migration CI", "points": 40, "status": "doing" }),
    )
    .await;
    assert_eq!(res["result"]["isError"], false, "{res}");
    let day = app.day(None).unwrap();
    assert_eq!(day.tasks[0].title, "Migration CI");
}
