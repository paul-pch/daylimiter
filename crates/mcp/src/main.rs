//! daypoints MCP server over stdio.

mod server;

use anyhow::Context;
use daypoints_core::Store;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let store = Store::from_env().context("cannot locate tasks.json")?;
    eprintln!("daypoints-mcp: using {}", store.path().display());
    let service = server::DayServer::new(store)
        .serve(stdio())
        .await
        .context("MCP initialization failed")?;
    service.waiting().await?;
    Ok(())
}
