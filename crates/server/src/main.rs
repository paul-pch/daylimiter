use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use daylimiter_core::{Store, SystemClock};
use daylimiter_server::{App, Config, router};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::prelude::*;

const DAY_CHECK_INTERVAL: Duration = Duration::from_secs(60);

fn main() -> ExitCode {
    // RUST_LOG : syntaxe `niveau,cible=niveau` (ex. `debug,rmcp=info`).
    let filter = std::env::var("RUST_LOG")
        .ok()
        .and_then(|v| v.parse::<Targets>().ok())
        .unwrap_or_else(|| "info,rmcp=warn".parse().expect("filtre par défaut valide"));
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(filter)
        .init();

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            tracing::error!("runtime tokio : {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    // Toute erreur ici (fichier invalide, version inconnue…) arrête le
    // processus avec un code ≠ 0 : le fichier n'est jamais écrasé.
    let config = Config::from_env()?;
    let store = Store::open(&config.file)
        .map_err(|e| format!("chargement de {} : {e}", config.file.display()))?;
    tracing::info!(file = %config.file.display(), "données chargées");

    let app = App::new(store, Arc::new(SystemClock));
    app.tick()
        .map_err(|e| format!("rollover au démarrage : {e}"))?;

    let shutdown = CancellationToken::new();
    tokio::spawn(watch_day(app.clone(), shutdown.clone()));

    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("écoute sur {addr} : {e}"))?;
    tracing::info!(%addr, "daylimiter démarré");

    axum::serve(listener, router(app, shutdown.clone()))
        .with_graceful_shutdown(wait_for_signal(shutdown))
        .await
        .map_err(|e| format!("serveur : {e}"))?;
    tracing::info!("arrêt");
    Ok(())
}

/// Vérifie la date toutes les minutes ; le rollover publie un événement SSE
/// pour que l'interface bascule sur le nouveau jour.
async fn watch_day(app: App, shutdown: CancellationToken) {
    let mut interval = tokio::time::interval(DAY_CHECK_INTERVAL);
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => return,
            _ = interval.tick() => {
                match app.tick() {
                    Ok(true) => tracing::info!(today = %app.today(), "nouveau jour"),
                    Ok(false) => {}
                    Err(e) => tracing::error!(error = %e, "rollover impossible"),
                }
            }
        }
    }
}

/// SIGTERM (systemd) ou Ctrl-C → annule le token (ferme SSE et sessions MCP).
async fn wait_for_signal(shutdown: CancellationToken) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
    tracing::info!("signal reçu, arrêt en cours");
    shutdown.cancel();
}
