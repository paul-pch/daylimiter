use daylimiter_core::{Error, NewTask, Status, TaskPatch, parse_date};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::app::App;

const INSTRUCTIONS: &str = "\
Daylimiter suit les tâches de la journée de l'utilisateur, chiffrées en points. \
100 points = une journée complète de travail. Les points sont OBLIGATOIRES (entier > 0) \
et sont une estimation de l'utilisateur : ne les invente pas, demande-les s'ils ne sont \
pas connus. Le score du jour est la somme des points des tâches `done` ; l'objectif est \
d'atteindre exactement 100. Seules les tâches du jour sont modifiables, les jours passés \
sont en lecture seule. Mets à jour le statut des tâches au fil du travail \
(todo → doing → done). Une tâche peut être reportée « à plus tard » (defer_task) : \
la file « plus tard » n'a pas de date et revient entièrement sur le jour courant \
au changement de jour.";

/// Endpoint `/mcp` (streamable HTTP). Une instance par session, toutes
/// partagent le même `App`.
pub fn service(
    app: App,
    shutdown: CancellationToken,
) -> StreamableHttpService<DaylimiterMcp, LocalSessionManager> {
    let config = StreamableHttpServerConfig::default().with_cancellation_token(shutdown);
    StreamableHttpService::new(
        move || Ok(DaylimiterMcp::new(app.clone())),
        Default::default(),
        config,
    )
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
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

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListTasksParams {
    /// Jour à lire, format YYYY-MM-DD. Par défaut : aujourd'hui.
    pub date: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddTaskParams {
    /// Intitulé court de la tâche.
    pub title: String,
    /// Estimation en points, entier > 0, fournie par l'utilisateur (100 = une journée).
    pub points: i64,
    /// Statut initial, `todo` par défaut.
    pub status: Option<StatusParam>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateTaskParams {
    /// Id de la tâche (6 caractères), tel que renvoyé par list_tasks.
    pub id: String,
    /// Nouvel intitulé.
    pub title: Option<String>,
    /// Nouvelle estimation en points, entier > 0.
    pub points: Option<i64>,
    /// Nouveau statut.
    pub status: Option<StatusParam>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteTaskParams {
    /// Id de la tâche à supprimer.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TaskIdParams {
    /// Id de la tâche (6 caractères).
    pub id: String,
}

#[derive(Clone)]
pub struct DaylimiterMcp {
    app: App,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl DaylimiterMcp {
    pub fn new(app: App) -> Self {
        Self {
            app,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Liste les tâches d'un jour (aujourd'hui par défaut) avec leur id, titre, points et statut, plus `score` (points des tâches done) et `planned` (points de toutes les tâches). 100 points = une journée. À appeler pour connaître les ids avant update_task / delete_task."
    )]
    pub async fn list_tasks(&self, Parameters(p): Parameters<ListTasksParams>) -> CallToolResult {
        let date = match p.date.as_deref().map(parse_date).transpose() {
            Ok(d) => d,
            Err(e) => return error(e),
        };
        respond(self.app.day(date))
    }

    #[tool(
        description = "Ajoute une tâche au jour courant. `points` est obligatoire (entier > 0) : c'est l'estimation de l'utilisateur en fraction de sa journée (100 = une journée entière). Ne pas inventer les points : les demander s'ils ne sont pas connus. Renvoie la tâche créée avec son id."
    )]
    pub async fn add_task(&self, Parameters(p): Parameters<AddTaskParams>) -> CallToolResult {
        respond(self.app.add_task(NewTask {
            title: p.title,
            points: p.points,
            status: p.status.map_or(Status::Todo, Into::into),
        }))
    }

    #[tool(
        description = "Modifie une tâche du jour courant : titre, points (entier > 0, 100 = une journée) et/ou statut (todo, doing, done). Passer en `done` quand la tâche est terminée : ses points comptent alors dans le score. Les tâches des jours passés sont en lecture seule."
    )]
    pub async fn update_task(&self, Parameters(p): Parameters<UpdateTaskParams>) -> CallToolResult {
        respond(self.app.update_task(
            &p.id,
            TaskPatch {
                title: p.title,
                points: p.points,
                status: p.status.map(Into::into),
            },
        ))
    }

    #[tool(
        description = "Supprime une tâche du jour courant ou de la file « plus tard ». Les tâches des jours passés sont en lecture seule."
    )]
    pub async fn delete_task(&self, Parameters(p): Parameters<DeleteTaskParams>) -> CallToolResult {
        respond(self.app.delete_task(&p.id).map(|_| json!({ "ok": true })))
    }

    #[tool(
        description = "Reporte une tâche du jour courant « à plus tard » : elle sort du jour (et de son `planned`), repasse en `todo` et reviendra sur le jour courant au prochain changement de jour."
    )]
    pub async fn defer_task(&self, Parameters(p): Parameters<TaskIdParams>) -> CallToolResult {
        respond(self.app.defer_task(&p.id))
    }

    #[tool(
        description = "Remet une tâche de la file « plus tard » sur le jour courant (ids via list_later)."
    )]
    pub async fn restore_task(&self, Parameters(p): Parameters<TaskIdParams>) -> CallToolResult {
        respond(self.app.restore_task(&p.id))
    }

    #[tool(
        description = "Liste la file « plus tard » : tâches reportées sans date, avec `planned` (somme de leurs points). Elles reviennent toutes sur le jour courant au changement de jour."
    )]
    pub async fn list_later(&self) -> CallToolResult {
        respond(self.app.later())
    }

    #[tool(
        description = "Liste les jours conservés (14 derniers jours) avec `score` et `planned`, la date du jour (`today`) et la tendance sur les jours terminés : `avg_gap` (écart moyen à 100), `on_target` (jours à ±5 de 100) sur `total`."
    )]
    pub async fn list_days(&self) -> CallToolResult {
        respond(self.app.overview())
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for DaylimiterMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("daylimiter", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

fn respond<T: Serialize>(result: daylimiter_core::Result<T>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(
            serde_json::to_string_pretty(&value).expect("valeur sérialisable"),
        )]),
        Err(e) => error(e),
    }
}

/// Erreur métier côté outil (`isError: true`), mêmes codes que REST.
fn error(e: Error) -> CallToolResult {
    let body = json!({ "error": e.kind().code(), "message": e.to_string() });
    CallToolResult::error(vec![ContentBlock::text(body.to_string())])
}
