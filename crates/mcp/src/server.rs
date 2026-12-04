//! MCP tools exposing today's tasks to an AI client.

use chrono::{Local, NaiveDate};
use daypoints_core::{self as core, Data, Status, Store, Task, TaskPatch};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const INSTRUCTIONS: &str = "daypoints tracks the user's daily tasks, each weighted in points. \
100 points = one full day of the user's work capacity; points are a fraction of the day, not story points. \
The day's score is the sum of points of done tasks; the goal is to finish the day at exactly 100. \
Only today's tasks can be created or modified; past days are read-only. \
Call list_tasks first to get task ids, then keep statuses up to date as work progresses \
(todo -> doing -> done).";

/// Local date, read at each call so a long-running server follows midnight.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Task status as exposed to the AI client.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum StatusParam {
    Todo,
    Doing,
    Done,
}

impl From<StatusParam> for Status {
    fn from(s: StatusParam) -> Self {
        match s {
            StatusParam::Todo => Status::Todo,
            StatusParam::Doing => Status::Doing,
            StatusParam::Done => Status::Done,
        }
    }
}

impl From<Status> for StatusParam {
    fn from(s: Status) -> Self {
        match s {
            Status::Todo => StatusParam::Todo,
            Status::Doing => StatusParam::Doing,
            Status::Done => StatusParam::Done,
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct ListTasksParams {
    /// Day to list, format YYYY-MM-DD. Defaults to today.
    pub date: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct AddTaskParams {
    /// Short task title, non-empty.
    pub title: String,
    /// Mandatory estimate, integer > 0. 100 = one full day of work (e.g. 25 = a quarter of a day).
    pub points: i64,
    /// Initial status, defaults to todo.
    pub status: Option<StatusParam>,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct UpdateTaskParams {
    /// Id of a task of today (6 characters, from list_tasks).
    pub id: String,
    /// New title, if changing it.
    pub title: Option<String>,
    /// New estimate, integer > 0 (100 = one full day), if changing it.
    pub points: Option<i64>,
    /// New status, if changing it.
    pub status: Option<StatusParam>,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct DeleteTaskParams {
    /// Id of a task of today (6 characters, from list_tasks).
    pub id: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
pub struct TaskOut {
    pub id: String,
    pub title: String,
    pub points: u32,
    pub status: StatusParam,
}

impl From<Task> for TaskOut {
    fn from(t: Task) -> Self {
        TaskOut {
            id: t.id,
            title: t.title,
            points: t.points,
            status: t.status.into(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct DayTasks {
    /// Day listed (YYYY-MM-DD).
    pub date: String,
    /// True for past days: they cannot be modified.
    pub read_only: bool,
    pub tasks: Vec<TaskOut>,
    /// Sum of points of done tasks (goal: 100).
    pub score: u64,
    /// Sum of points of all tasks.
    pub planned: u64,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct DaySummary {
    pub date: String,
    pub score: u64,
    pub planned: u64,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct DaysOut {
    /// Stored days, oldest first (the last 14 are kept).
    pub days: Vec<DaySummary>,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug)]
pub struct Deleted {
    pub deleted: String,
}

fn to_mcp(e: core::Error) -> ErrorData {
    match e {
        core::Error::LockTimeout
        | core::Error::InvalidFile(_)
        | core::Error::UnsupportedVersion(_)
        | core::Error::Io(_)
        | core::Error::NoHomeDir => ErrorData::internal_error(e.to_string(), None),
        _ => ErrorData::invalid_params(e.to_string(), None),
    }
}

/// Turns a tool outcome into an MCP result. Domain errors (validation, unknown or
/// past id, lock timeout, invalid file) are tool-level errors (`isError: true`) so
/// the model sees the message and can correct itself, not JSON-RPC errors.
fn respond<T: Serialize>(outcome: Result<T, ErrorData>) -> Result<CallToolResult, ErrorData> {
    match outcome {
        Ok(value) => {
            let json = serde_json::to_value(value)
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
            Ok(CallToolResult::structured(json))
        }
        Err(e) => Ok(CallToolResult::error(vec![ContentBlock::text(
            e.message.to_string(),
        )])),
    }
}

/// MCP server bound to one `tasks.json`.
#[derive(Clone)]
pub struct DayServer {
    store: Store,
    tool_router: ToolRouter<Self>,
}

impl DayServer {
    pub fn new(store: Store) -> Self {
        DayServer {
            store,
            tool_router: Self::tool_router(),
        }
    }

    fn day_tasks(data: &Data, date: NaiveDate, today: NaiveDate) -> DayTasks {
        let day = data.days.get(&date).cloned().unwrap_or_default();
        DayTasks {
            date: date.to_string(),
            read_only: date != today,
            score: core::score(&day),
            planned: core::planned(&day),
            tasks: day.tasks.into_iter().map(TaskOut::from).collect(),
        }
    }

    pub fn do_list_tasks(&self, p: ListTasksParams) -> Result<DayTasks, ErrorData> {
        let today = today();
        let date = match p.date.as_deref() {
            None | Some("") => today,
            Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| {
                ErrorData::invalid_params(format!("invalid date {s:?}: expected YYYY-MM-DD"), None)
            })?,
        };
        // Reading today goes through a write so the rollover is applied first.
        let data = if date == today {
            self.store.update(today, |data| Ok(data.clone()))
        } else {
            self.store.load()
        }
        .map_err(to_mcp)?;
        Ok(Self::day_tasks(&data, date, today))
    }

    pub fn do_add_task(&self, p: AddTaskParams) -> Result<TaskOut, ErrorData> {
        let today = today();
        let status = p.status.unwrap_or(StatusParam::Todo).into();
        self.store
            .update(today, |data| {
                core::add_task(data, today, &p.title, p.points, status, &mut rand::rng())
            })
            .map(TaskOut::from)
            .map_err(to_mcp)
    }

    pub fn do_update_task(&self, p: UpdateTaskParams) -> Result<TaskOut, ErrorData> {
        let today = today();
        let patch = TaskPatch {
            title: p.title,
            points: p.points,
            status: p.status.map(Status::from),
        };
        self.store
            .update(today, |data| core::update_task(data, today, &p.id, patch))
            .map(TaskOut::from)
            .map_err(to_mcp)
    }

    pub fn do_delete_task(&self, p: DeleteTaskParams) -> Result<Deleted, ErrorData> {
        let today = today();
        self.store
            .update(today, |data| core::delete_task(data, today, &p.id))
            .map_err(to_mcp)?;
        Ok(Deleted { deleted: p.id })
    }

    pub fn do_list_days(&self) -> Result<DaysOut, ErrorData> {
        let data = self.store.load().map_err(to_mcp)?;
        let days = data
            .days
            .iter()
            .map(|(date, day)| DaySummary {
                date: date.to_string(),
                score: core::score(day),
                planned: core::planned(day),
            })
            .collect();
        Ok(DaysOut { days })
    }
}

#[tool_router]
impl DayServer {
    #[tool(
        description = "List the tasks of a day with their ids, points and status, plus the day's \
score (points of done tasks, goal 100) and planned points. Defaults to today; past days are read-only."
    )]
    async fn list_tasks(
        &self,
        Parameters(p): Parameters<ListTasksParams>,
    ) -> Result<CallToolResult, ErrorData> {
        respond(self.do_list_tasks(p))
    }

    #[tool(
        description = "Add a task to today. Points are mandatory: an integer > 0 estimating the share \
of one day of work, where 100 = a full day (e.g. 25 = a quarter of a day). Status defaults to todo."
    )]
    async fn add_task(
        &self,
        Parameters(p): Parameters<AddTaskParams>,
    ) -> Result<CallToolResult, ErrorData> {
        respond(self.do_add_task(p))
    }

    #[tool(
        description = "Update a task of today by id: title, points (integer > 0, 100 = a full day) \
and/or status (todo, doing, done). Omitted fields are unchanged. Tasks of past days cannot be modified."
    )]
    async fn update_task(
        &self,
        Parameters(p): Parameters<UpdateTaskParams>,
    ) -> Result<CallToolResult, ErrorData> {
        respond(self.do_update_task(p))
    }

    #[tool(description = "Delete a task of today by id. Tasks of past days cannot be deleted.")]
    async fn delete_task(
        &self,
        Parameters(p): Parameters<DeleteTaskParams>,
    ) -> Result<CallToolResult, ErrorData> {
        respond(self.do_delete_task(p))
    }

    #[tool(
        description = "List the stored days (up to the last 14) with their score (points of done \
tasks, goal 100) and planned points, oldest first."
    )]
    async fn list_days(&self) -> Result<CallToolResult, ErrorData> {
        respond(self.do_list_days())
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for DayServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(INSTRUCTIONS)
            .with_server_info(Implementation::new("daypoints", env!("CARGO_PKG_VERSION")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::handler::server::wrapper::Parameters;

    fn server() -> (tempfile::TempDir, DayServer) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("tasks.json"));
        (dir, DayServer::new(store))
    }

    fn add(s: &DayServer, title: &str, points: i64) -> Result<TaskOut, ErrorData> {
        s.do_add_task(AddTaskParams {
            title: title.into(),
            points,
            status: None,
        })
    }

    #[test]
    fn add_then_list_reports_score_and_planned() {
        let (_d, s) = server();
        let a = add(&s, "Migration CI", 40).unwrap();
        add(&s, "Doc runbook", 15).unwrap();
        s.do_update_task(UpdateTaskParams {
            id: a.id.clone(),
            title: None,
            points: None,
            status: Some(StatusParam::Done),
        })
        .unwrap();
        let list = s.do_list_tasks(ListTasksParams { date: None }).unwrap();
        assert_eq!(list.tasks.len(), 2);
        assert_eq!(list.score, 40);
        assert_eq!(list.planned, 55);
        assert!(!list.read_only);
        assert_eq!(list.tasks[0].status, StatusParam::Done);
    }

    #[test]
    fn update_unknown_id_names_the_id() {
        let (_d, s) = server();
        let err = s
            .do_update_task(UpdateTaskParams {
                id: "zzz999".into(),
                title: None,
                points: None,
                status: None,
            })
            .unwrap_err();
        assert!(err.message.contains("zzz999"), "{}", err.message);
    }

    #[test]
    fn add_with_zero_points_is_refused() {
        let (_d, s) = server();
        let err = add(&s, "x", 0).unwrap_err();
        assert!(err.message.contains("points"), "{}", err.message);
        assert!(
            s.do_list_tasks(ListTasksParams { date: None })
                .unwrap()
                .tasks
                .is_empty()
        );
    }

    #[test]
    fn list_tasks_today_applies_rollover() {
        let (dir, s) = server();
        let yesterday = today() - chrono::Days::new(1);
        let json = format!(
            r#"{{"version":1,"days":{{"{yesterday}":{{"tasks":[{{"id":"old000","title":"Reste","points":30,"status":"doing"}}]}}}}}}"#
        );
        std::fs::write(dir.path().join("tasks.json"), json).unwrap();
        let list = s.do_list_tasks(ListTasksParams { date: None }).unwrap();
        assert_eq!(list.tasks.len(), 1);
        assert_eq!(list.tasks[0].title, "Reste");
        let past = s
            .do_list_tasks(ListTasksParams {
                date: Some(yesterday.to_string()),
            })
            .unwrap();
        assert!(past.read_only);
        assert_eq!(past.tasks[0].id, "old000");
    }

    #[test]
    fn list_tasks_rejects_bad_date() {
        let (_d, s) = server();
        assert!(
            s.do_list_tasks(ListTasksParams {
                date: Some("04/12/2026".into())
            })
            .is_err()
        );
    }

    #[test]
    fn delete_then_list_days() {
        let (_d, s) = server();
        let a = add(&s, "A", 10).unwrap();
        s.do_delete_task(DeleteTaskParams { id: a.id }).unwrap();
        let days = s.do_list_days().unwrap();
        assert_eq!(days.days.len(), 1);
        assert_eq!(days.days[0].planned, 0);
    }

    fn text_of(r: &rmcp::model::CallToolResult) -> String {
        serde_json::to_string(&r.content).unwrap()
    }

    #[tokio::test]
    async fn domain_errors_are_tool_results_not_protocol_errors() {
        let (_d, s) = server();
        let bad_points = s
            .add_task(Parameters(AddTaskParams {
                title: "x".into(),
                points: 0,
                status: None,
            }))
            .await
            .expect("tool-level error, not a JSON-RPC error");
        assert_eq!(bad_points.is_error, Some(true));
        assert!(
            text_of(&bad_points).contains("points"),
            "{}",
            text_of(&bad_points)
        );

        let unknown = s
            .delete_task(Parameters(DeleteTaskParams {
                id: "zzz999".into(),
            }))
            .await
            .expect("tool-level error");
        assert_eq!(unknown.is_error, Some(true));
        assert!(text_of(&unknown).contains("zzz999"));
    }

    #[tokio::test]
    async fn success_carries_structured_content() {
        let (_d, s) = server();
        let ok = s
            .add_task(Parameters(AddTaskParams {
                title: "Doc".into(),
                points: 15,
                status: None,
            }))
            .await
            .unwrap();
        assert_ne!(ok.is_error, Some(true));
        assert_eq!(ok.structured_content.as_ref().unwrap()["points"], 15);
    }

    #[test]
    fn tools_are_registered() {
        let router = DayServer::tool_router();
        for n in [
            "list_tasks",
            "add_task",
            "update_task",
            "delete_task",
            "list_days",
        ] {
            assert!(router.has_route(n), "{n}");
        }
    }
}
