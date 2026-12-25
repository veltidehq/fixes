//! Starts Fixes: reads the settings, opens the database and connects the modules.

mod access;
mod agent;
mod httpapi;
mod secrets;

use std::env;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{ConnectOptions, Connection};
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::oneshot;
use tokio::time::timeout;
use tracing_subscriber::EnvFilter;

// The other crates of the stack: later stories call them, and Cargo warns about an unused dependency.
use {
    bollard as _, k8s_openapi as _, kube as _, oci_client as _, octocrab as _, oi_kit_agent as _,
    oi_kit_providers as _, riverqueue as _, wasmtime as _, wasmtime_wasi as _, wit_bindgen as _,
};

const DATABASE_START_LIMIT: Duration = Duration::from_secs(5);
// Shorter than the 10 s after which a container engine kills the process.
const STOP_LIMIT: Duration = Duration::from_secs(5);

/// The parameters that sqlx knows. It drops any other one, so a misspelt `sslmode` would switch TLS off.
const DATABASE_PARAMETERS: [&str; 18] = [
    "application_name",
    "dbname",
    "host",
    "hostaddr",
    "options",
    "password",
    "port",
    "ssl-ca",
    "ssl-cert",
    "ssl-key",
    "ssl-mode",
    "ssl-root-cert",
    "sslcert",
    "sslkey",
    "sslmode",
    "sslrootcert",
    "statement-cache-capacity",
    "user",
];

struct Config {
    access: access::Settings,
    database: PgConnectOptions,
    listen: SocketAddr,
    secrets: secrets::Secrets,
    web: PathBuf,
}

#[tokio::main]
async fn main() {
    let tls_provider = rustls::crypto::aws_lc_rs::default_provider().install_default();
    log_as_json();

    let result = match tls_provider {
        Ok(()) => run().await,
        Err(_) => Err(anyhow!("a TLS crypto provider is already installed")),
    };
    let code = match result {
        Ok(()) => 0,
        Err(error) => {
            tracing::error!(cause = format!("{error:#}"), "Fixes stops");
            1
        }
    };
    // NOTE: a return waits for a name lookup that hangs, so the process would not end in time.
    std::process::exit(code);
}

async fn run() -> Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let config = read_config(|name| env::var(name).ok())?;
    let pool = tokio::select! {
        pool = open_database(config.database) => pool?,
        () = stop_signal(&mut terminate, &mut interrupt) => return Ok(()),
    };

    let access = access::Access::new(pool.clone(), config.access)?;
    let agent = agent::Agent::new(pool.clone(), config.secrets);
    let listener = TcpListener::bind(config.listen)
        .await
        .with_context(|| format!("cannot listen on {}", config.listen))?;
    tracing::info!(address = %listener.local_addr()?, "Fixes listens");
    let (begin_stop, stop_begins) = oneshot::channel::<()>();
    let router = httpapi::router(pool.clone(), access, agent, &config.web);
    let mut server = pin!(
        axum::serve(listener, router)
            .with_graceful_shutdown(async { stop_begins.await.unwrap_or_default() })
            .into_future()
    );
    tokio::select! {
        ended = &mut server => return Ok(ended?),
        () = stop_signal(&mut terminate, &mut interrupt) => {}
    }
    drop(begin_stop);
    let finish = async {
        server.await?;
        pool.close().await;
        anyhow::Ok(())
    };
    match timeout(STOP_LIMIT, finish).await {
        Ok(finished) => finished?,
        Err(_) => tracing::warn!("a request did not end in time"),
    }
    tracing::info!("Fixes stopped");
    Ok(())
}

fn log_as_json() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_env_filter(filter)
        .init();
}

/// The messages name a setting and never its value, because a value can hold a password.
fn read_config(setting: impl Fn(&str) -> Option<String>) -> Result<Config> {
    let database = setting("DATABASE_URL")
        .filter(|url| !url.is_empty())
        .context("DATABASE_URL is missing")?;
    ensure!(
        database.starts_with("postgres://") || database.starts_with("postgresql://"),
        "DATABASE_URL does not start with postgres:// or postgresql://"
    );
    let parameters = database.split_once('?').map_or("", |(_, query)| query);
    ensure!(
        parameters
            .split('&')
            .filter_map(|parameter| parameter.split('=').next())
            .all(|name| name.is_empty() || DATABASE_PARAMETERS.contains(&name)),
        "DATABASE_URL has an unknown parameter"
    );
    let database = database
        .parse()
        .map_err(|_| anyhow!("DATABASE_URL is not a valid PostgreSQL address"))?;

    let listen = setting("FIXES_LISTEN")
        .unwrap_or_else(|| "127.0.0.1:8080".to_owned())
        .parse()
        .map_err(|_| anyhow!("FIXES_LISTEN is not an IP address with a port"))?;

    let web = PathBuf::from(setting("FIXES_WEB_DIR").unwrap_or_else(|| "web/build".to_owned()));
    ensure!(
        Path::is_file(&web.join("index.html")),
        "FIXES_WEB_DIR has no index.html; build the web interface first"
    );
    Ok(Config {
        access: access::Settings::read(&setting)?,
        database,
        listen,
        // Last, so that the message about each other setting comes first.
        secrets: secrets::Secrets::read(setting)?,
        web,
    })
}

/// Opens one direct connection first: a pool reports a refused connection or a wrong password only as a timeout.
async fn open_database(options: PgConnectOptions) -> Result<PgPool> {
    let mut connection = timeout(DATABASE_START_LIMIT, options.connect())
        .await
        .map_err(|_| anyhow!("no answer in {} s", DATABASE_START_LIMIT.as_secs()))
        .and_then(|connected| connected.map_err(|error| anyhow!("{error}")))
        .context("cannot connect to the database")?;
    // Without a time limit, because a migration of much data can take long.
    tracing::info!("database migrations start");
    sqlx::migrate!()
        .run(&mut connection)
        .await
        .context("cannot apply the database migrations")?;
    connection.close().await?;
    tracing::info!("database migrations are applied");
    Ok(PgPoolOptions::new().connect_lazy_with(options))
}

async fn stop_signal(terminate: &mut Signal, interrupt: &mut Signal) {
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    tracing::info!("Fixes got a stop signal");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(listen: Option<&str>) -> Result<Config> {
        let web = env::temp_dir().join(format!("fixes-config-{}", std::process::id()));
        std::fs::create_dir_all(&web)?;
        std::fs::write(web.join("index.html"), "")?;
        read_config(|name| match name {
            "DATABASE_URL" => Some("postgres://fixes@localhost/fixes?sslmode=require".to_owned()),
            "FIXES_WEB_DIR" => web.to_str().map(str::to_owned),
            "FIXES_LISTEN" => listen.map(str::to_owned),
            // 32 zero bytes in base64.
            "FIXES_ENCRYPTION_KEY" => Some(format!("{}=", "A".repeat(43))),
            _ => None,
        })
    }

    #[test]
    fn only_this_machine_can_connect_by_default() {
        assert_eq!(config(None).unwrap().listen.to_string(), "127.0.0.1:8080");
    }

    #[test]
    fn a_bad_listen_address_is_named() {
        let error = config(Some("localhost")).err().unwrap();
        assert!(error.to_string().contains("FIXES_LISTEN"));
    }
}
