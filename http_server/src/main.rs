use anyhow::{bail, Context, Result};
use core_lib::{auth::UserRepository, database, run_server, AppConfig, AppState};
use std::{future::Future, io::IsTerminal};
use tokio::net::TcpListener;
use tracing::{info, warn};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<()> {
    let config = AppConfig::load()?;

    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve(config).await,
        ["make-admin", username] => make_admin(config, username).await,
        _ => bail!("usage: server [make-admin <username>]"),
    }
}

async fn serve(config: AppConfig) -> Result<()> {
    init_tracing();
    let state = AppState::new(&config, &jwt_secret()?).await?;
    let (host, port) = (config.server.host.as_str(), config.server.port);
    let stop = shutdown_signal()?;
    let listener = TcpListener::bind((host, port))
        .await
        .with_context(|| format!("can't listen on {host}:{port}"))?;
    run_server(state, &config, listener, stop).await?;
    Ok(())
}

/// The API can't make an admin. It takes somebody who can already reach the database file.
async fn make_admin(config: AppConfig, username: &str) -> Result<()> {
    let pool = database::get_database_pool(&config.database.url).await?;
    database::run_migrations(pool.clone()).await?;
    UserRepository::new(pool).make_admin(username).await?;
    println!("{username} is an admin now");
    Ok(())
}

fn jwt_secret() -> Result<String> {
    match std::env::var("JWT_SECRET") {
        Ok(secret) => Ok(secret),
        Err(std::env::VarError::NotPresent) => {
            warn!("JWT_SECRET isn't set, so this run signs tokens with a random key and a restart signs everyone out");
            Ok(format!("{}{}", Uuid::new_v4(), Uuid::new_v4()))
        }
        Err(e) => Err(e).context("JWT_SECRET"),
    }
}

/// The handlers are in place when this returns, so a signal can't arrive before them.
#[cfg(unix)]
fn shutdown_signal() -> Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => info!("Ctrl+C, stopping"),
            _ = terminate.recv() => info!("SIGTERM, stopping"),
        }
    })
}

#[cfg(not(unix))]
fn shutdown_signal() -> Result<impl Future<Output = ()>> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
        info!("Ctrl+C, stopping");
    })
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into());
    let json = std::env::var("LOG_FORMAT").is_ok_and(|format| format.eq_ignore_ascii_case("json"));

    let registry = tracing_subscriber::registry().with(filter);
    if json {
        registry.with(fmt::layer().json()).init();
    } else {
        let colours = std::io::stdout().is_terminal();
        registry
            .with(fmt::layer().with_target(false).with_ansi(colours))
            .init();
    }
}
