//! Starts Fixes: reads the settings, opens the database and connects the modules.

mod access;
mod agent;
#[path = "main/database.rs"]
mod database;
mod github;
mod httpapi;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        unused_imports,
        reason = "Story 2.5 calls it for each answer of a Plugin"
    )
)]
mod plugins;
#[path = "main/ports.rs"]
mod ports;
mod projects;
mod secrets;

use std::env;
use std::ffi::OsString;
use std::future::pending;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use sqlx::postgres::PgConnectOptions;
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::oneshot;
use tokio::time::timeout;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use httpapi::metrics::Counts;

// The other crates of the stack: later stories call them, and Cargo warns about an unused dependency.
use {
    bollard as _, k8s_openapi as _, kube as _, oci_client as _, oi_kit_agent as _,
    oi_kit_providers as _, riverqueue as _, wasmtime as _, wasmtime_wasi as _, wit_bindgen as _,
};

// Shorter than the 10 s after which a container engine kills the process.
const STOP_LIMIT: Duration = Duration::from_secs(5);
/// Without this setting, Fixes gives no counts.
const METRICS_LISTEN: &str = "FIXES_METRICS_LISTEN";

/// What the one argument of the program asks for.
enum Command {
    /// `migrate`: only the migrations and the rights, as the owner of the tables.
    Migrate,
    /// `serve`: only the server, as a user that cannot change the audit record.
    Serve,
    /// No argument: both with one user, for Compose and the dev loop.
    MigrateAndServe,
}

impl Command {
    /// The message does not repeat the argument, because it can be a credential in the wrong place.
    fn read(arguments: impl Iterator<Item = OsString>) -> Result<Self> {
        let arguments: Vec<_> = arguments.collect();
        let arguments: Vec<_> = arguments.iter().map(|one| one.to_str()).collect();
        match arguments[..] {
            [] => Ok(Self::MigrateAndServe),
            [Some("migrate")] => Ok(Self::Migrate),
            [Some("serve")] => Ok(Self::Serve),
            _ => bail!("unknown argument; give the command `migrate` or `serve`, or none"),
        }
    }
}

struct Config {
    access: access::Settings,
    database: PgConnectOptions,
    listen: SocketAddr,
    metrics: Option<SocketAddr>,
    secrets: secrets::Secrets,
    web: PathBuf,
}

#[tokio::main]
async fn main() {
    let tls_provider = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let counts = Counts::default();
    log_as_json(counts.clone());

    let result = match tls_provider {
        Ok(()) => run(counts).await,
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

async fn run(counts: Counts) -> Result<()> {
    let command = Command::read(env::args_os().skip(1))?;
    let setting = |name: &str| env::var(name).ok();
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    if matches!(command, Command::Migrate) {
        let owner = database::address(database::ADDRESS, setting)?;
        let server_user = database::address(database::SERVER_ADDRESS, setting)?;
        return tokio::select! {
            migrated = database::migrate(owner, server_user.get_username()) => migrated,
            // An error, because the exit code 0 says that the server can start.
            () = stop_signal(&mut terminate, &mut interrupt) => Err(anyhow!("a stop signal ended `migrate`")),
        };
    }

    let config = read_config(setting)?;
    // Before the database, so that a wrong setting shows at once.
    let metrics = listen_for_prometheus(config.metrics).await?;
    let open = async {
        match command {
            Command::Serve => database::open(config.database).await,
            _ => database::migrate_and_open(config.database).await,
        }
    };
    let pool = tokio::select! {
        pool = open => pool?,
        () = stop_signal(&mut terminate, &mut interrupt) => return Ok(()),
    };

    let access = access::Access::new(pool.clone(), config.access)?;
    let github = github::Github::new(pool.clone(), config.secrets.clone(), access.origin());
    let agent = agent::Agent::new(pool.clone(), config.secrets);
    let projects = projects::Projects::new(pool.clone(), github.clone());
    let listener = TcpListener::bind(config.listen)
        .await
        .with_context(|| format!("cannot listen on {}", config.listen))?;
    tracing::info!(address = %listener.local_addr()?, "Fixes listens");
    let (begin_stop, stop_begins) = oneshot::channel::<()>();
    let operations = httpapi::operations(agent, github.clone(), projects);
    let router = httpapi::router(
        pool.clone(),
        access,
        operations,
        &config.web,
        counts.clone(),
    );
    let stop = async { stop_begins.await.unwrap_or_default() };
    let mut server = pin!(ports::serve(listener, router, stop));
    let metrics = async {
        match metrics {
            Some(listener) => ports::serve(listener, counts.routes(), pending()).await,
            None => pending().await,
        }
    };
    tokio::select! {
        () = &mut server => return Ok(()),
        // Nothing waits for this port at the stop, so a slow scrape does not make the stop longer.
        () = metrics => return Ok(()),
        () = stop_signal(&mut terminate, &mut interrupt) => {}
    }
    drop(begin_stop);
    let finish = async {
        server.await;
        // ponytail: `STOP_LIMIT` also ends this wait, and GitHub may take 10 s. A longer limit needs more time from the engine.
        github.finish_returns().await;
        pool.close().await;
    };
    if timeout(STOP_LIMIT, finish).await.is_err() {
        tracing::warn!("a request did not end in time");
    }
    tracing::info!("Fixes stopped");
    Ok(())
}

async fn listen_for_prometheus(address: Option<SocketAddr>) -> Result<Option<TcpListener>> {
    let Some(address) = address else {
        return Ok(None);
    };
    let listener = TcpListener::bind(address)
        .await
        .with_context(|| format!("cannot listen on the address in {METRICS_LISTEN}"))?;
    Ok(Some(listener))
}

fn log_as_json(counts: Counts) {
    // An empty value, or a space beside a level, would hide each line, also the one that says why Fixes stops.
    let levels = env::var("RUST_LOG").unwrap_or_default();
    let levels: Vec<_> = levels.split(',').map(str::trim).collect();
    let levels = Some(levels.join(",")).filter(|levels| !levels.is_empty());
    let filter = levels.and_then(|levels| EnvFilter::try_new(levels).ok());
    let filter = filter.unwrap_or_else(|| EnvFilter::new("info"));
    let lines = tracing_subscriber::fmt::layer().json().flatten_event(true);
    tracing_subscriber::registry()
        .with(lines.with_filter(filter))
        .with(counts)
        .init();
}

/// The messages name a setting and never its value, because a value can hold a password.
fn read_config(setting: impl Fn(&str) -> Option<String>) -> Result<Config> {
    let database = database::address(database::ADDRESS, &setting)?;
    let listen = setting("FIXES_LISTEN")
        .unwrap_or_else(|| "127.0.0.1:8080".to_owned())
        .parse()
        .map_err(|_| anyhow!("FIXES_LISTEN is not an IP address with a port"))?;
    let metrics = setting(METRICS_LISTEN).map(|address| {
        let address = address.parse();
        address.map_err(|_| anyhow!("{METRICS_LISTEN} is not an IP address with a port"))
    });

    let web = PathBuf::from(setting("FIXES_WEB_DIR").unwrap_or_else(|| "web/build".to_owned()));
    ensure!(
        Path::is_file(&web.join("index.html")),
        "FIXES_WEB_DIR has no index.html; build the web interface first"
    );
    Ok(Config {
        access: access::Settings::read(&setting)?,
        database,
        listen,
        metrics: metrics.transpose()?,
        // Last, so that the message about each other setting comes first.
        secrets: secrets::Secrets::read(setting)?,
        web,
    })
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

    /// The port has no sign-in, so only an Admin who asks for it gets it.
    #[test]
    fn without_its_setting_there_is_no_metrics_port() {
        assert_eq!(config(None).unwrap().metrics, None);
    }

    #[tokio::test]
    async fn the_metrics_port_is_only_at_the_address_of_its_setting() {
        assert!(listen_for_prometheus(None).await.unwrap().is_none());
        let asked = "127.0.0.1:0".parse().ok();
        let listener = listen_for_prometheus(asked).await.unwrap().unwrap();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
    }

    #[test]
    fn a_bad_listen_address_is_named() {
        let error = config(Some("localhost")).err().unwrap();
        assert!(error.to_string().contains("FIXES_LISTEN"));
    }
}
