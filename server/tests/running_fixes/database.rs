//! The database of one test, with the two database users of an install on Kubernetes, and the commands that end.

use std::error::Error;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::time::sleep;
use url::Url;
use uuid::Uuid;

use super::USUAL_LOG;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const START_LIMIT: Duration = Duration::from_secs(60);
/// `migrate`, or a start that must stop, ends well before this.
const END_LIMIT: Duration = Duration::from_secs(30);
const CONTAINER_PASSWORD: &str = "fixes-test";
/// PostgreSQL cuts a longer name, and two cut names can be the same.
const NAME_LIMIT: usize = 63;

/// The PostgreSQL server of `FIXES_TEST_DATABASE_URL`, or a container that goes away with the test.
enum DatabaseServer {
    Given,
    Container(String),
}

impl Drop for DatabaseServer {
    fn drop(&mut self) {
        if let Self::Container(id) = self
            && let Err(error) = docker(&["rm", "--force", "--volumes", id])
        {
            println!("the database container is still there: {error}");
        }
    }
}

fn docker(arguments: &[&str]) -> TestResult<String> {
    let output = Command::new("docker").args(arguments).output()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return Err(format!("docker {arguments:?} failed:\n{text}{errors}").into());
    }
    Ok(text)
}

/// Starts the PostgreSQL image of the installation. Gives the address of its first database.
fn start_container() -> TestResult<(DatabaseServer, String)> {
    let compose = concat!(env!("CARGO_MANIFEST_DIR"), "/../deploy/compose.yaml");
    let compose = std::fs::read_to_string(compose)?;
    let image = compose
        .lines()
        .filter_map(|line| line.trim().strip_prefix("image: "))
        .find(|image| image.starts_with("postgres:"))
        .ok_or("deploy/compose.yaml names no PostgreSQL image")?;
    let password = format!("POSTGRES_PASSWORD={CONTAINER_PASSWORD}");
    let publish = ["--publish", "127.0.0.1::5432", "--env", &password];
    let id = docker(&[&["run", "--detach"], &publish[..], &[image]].concat())?;
    let server = DatabaseServer::Container(id.clone());
    let address = docker(&["port", &id, "5432/tcp"])?;
    let address = address.lines().next().ok_or("the container has no port")?;
    let url = format!("postgres://postgres:{CONTAINER_PASSWORD}@{address}/postgres");
    Ok((server, url))
}

/// Waits for the server, because the image starts PostgreSQL some seconds after the container.
async fn connect(url: &str) -> TestResult<PgConnection> {
    let begin = Instant::now();
    loop {
        match PgConnection::connect(url).await {
            Ok(connection) => return Ok(connection),
            Err(error) if begin.elapsed() > START_LIMIT => return Err(error.into()),
            Err(_) => sleep(Duration::from_millis(200)).await,
        }
    }
}

/// Runs the program until it ends. `settings` are its whole environment.
pub async fn run_to_the_end(arguments: &[&str], settings: &[(&str, &str)]) -> TestResult<Output> {
    let mut program = Command::new(env!("CARGO_BIN_EXE_fixes-server"))
        .args(arguments)
        .env_clear()
        .envs(settings.iter().copied())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let begin = Instant::now();
    while program.try_wait()?.is_none() {
        if begin.elapsed() > END_LIMIT {
            program.kill()?;
            let log = program.wait_with_output()?.stdout;
            let log = String::from_utf8_lossy(&log);
            return Err(format!("the program with {arguments:?} did not end:\n{log}").into());
        }
        sleep(Duration::from_millis(20)).await;
    }
    Ok(program.wait_with_output()?)
}

/// What the program wrote, for the message of a test that fails.
pub fn text_of(output: &Output) -> String {
    let log = String::from_utf8_lossy(&output.stdout);
    format!("{log}{}", String::from_utf8_lossy(&output.stderr))
}

pub fn ended_well(output: &Output) -> TestResult {
    match output.status.code() {
        Some(0) => Ok(()),
        code => Err(format!("the program ended with {code:?}:\n{}", text_of(output)).into()),
    }
}

/// The cause in the one error line of a log.
fn cause_of_the_stop(log: &str) -> TestResult<String> {
    let lines = log.lines().map(serde_json::from_str::<serde_json::Value>);
    let lines = lines.collect::<Result<Vec<_>, _>>()?;
    let errors: Vec<_> = lines
        .iter()
        .filter(|line| line["level"] == "ERROR")
        .collect();
    let [error] = errors[..] else {
        return Err(format!("not exactly one error line:\n{log}").into());
    };
    assert_eq!(error["message"], "Fixes stops", "{log}");
    assert!(!log.contains("Fixes listens"), "{log}");
    Ok(error["cause"].as_str().ok_or("no cause")?.to_owned())
}

/// One database that only this test uses. The program gets the two users and never the superuser.
pub struct Database {
    /// A superuser, for the setup and the checks of a test.
    pub superuser: PgPool,
    /// The address for the superuser, which a test gives to the program only as a wrong user.
    pub superuser_url: String,
    /// `DATABASE_URL` of `migrate`: the user that owns the database and each table of Fixes.
    pub owner_url: String,
    /// `DATABASE_URL` of `serve` and `FIXES_SERVER_DATABASE_URL` of `migrate`.
    pub server_url: String,
    pub name: String,
    /// The passwords of the owner and of the server's user, which no log may have.
    passwords: [String; 2],
    first_database: String,
    _server: DatabaseServer,
}

impl Database {
    /// `test` is a name of small letters and `_`, because the database and its users get it.
    pub async fn create(test: &str) -> TestResult<Self> {
        Self::create_with(test, "").await
    }

    /// The same with the locale C, where PostgreSQL knows only the small and capital letters of ASCII.
    pub async fn create_with_locale_c(test: &str) -> TestResult<Self> {
        let options = "TEMPLATE template0 ENCODING 'UTF8' LOCALE_PROVIDER libc LOCALE 'C'";
        Self::create_with(test, options).await
    }

    /// `options` are the ones of `CREATE DATABASE`.
    pub async fn create_with(test: &str, options: &str) -> TestResult<Self> {
        let (server, first_database) = match std::env::var("FIXES_TEST_DATABASE_URL") {
            Ok(url) if !url.is_empty() => (DatabaseServer::Given, url),
            _ => start_container()?,
        };
        let moment = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("fixes_test_{test}_{moment:x}");
        let mut superuser_url = Url::parse(&first_database)?;
        superuser_url.set_path(&name);
        let mut made = Self {
            superuser: PgPool::connect_lazy(superuser_url.as_str())?,
            superuser_url: superuser_url.into(),
            owner_url: String::new(),
            server_url: String::new(),
            name,
            passwords: [(); 2].map(|()| Uuid::now_v7().to_string()),
            first_database,
            _server: server,
        };
        // Users belong to the whole PostgreSQL server, so their names come from the name of the database.
        let mut connection = connect(&made.first_database).await?;
        made.owner_url = made
            .new_user(&mut connection, "owner", &made.passwords[0])
            .await?;
        made.server_url = made
            .new_user(&mut connection, "server", &made.passwords[1])
            .await?;
        let (name, owner) = (&made.name, made.owner());
        let database = format!("CREATE DATABASE {name} OWNER {owner} {options}");
        sqlx::query(AssertSqlSafe(database))
            .execute(&mut connection)
            .await?;
        connection.close().await?;
        Ok(made)
    }

    async fn new_user(
        &self,
        connection: &mut PgConnection,
        kind: &str,
        password: &str,
    ) -> TestResult<String> {
        let user = format!("{}_{kind}", self.name);
        assert!(user.len() <= NAME_LIMIT, "{user} is too long");
        let role = format!(r#"CREATE ROLE "{user}" LOGIN PASSWORD '{password}'"#);
        sqlx::query(AssertSqlSafe(role)).execute(connection).await?;
        let mut url = Url::parse(&self.superuser_url)?;
        let is_set = url.set_username(&user).is_ok() && url.set_password(Some(password)).is_ok();
        assert!(is_set, "the address of the database cannot name a user");
        Ok(url.into())
    }

    /// The address of one more user of this database, which has no right until the test gives one.
    pub async fn add_user(&self, kind: &str) -> TestResult<String> {
        let mut connection = self.superuser.acquire().await?;
        self.new_user(&mut connection, kind, &self.passwords[1])
            .await
    }

    pub fn assert_no_password_in(&self, log: &str) {
        let mut passwords = self.passwords.iter();
        let is_absent = passwords.all(|password| !log.contains(password.as_str()));
        assert!(is_absent, "the log has the password of a database user");
    }

    /// The cause in the one error line of a log, which has no password of a database user.
    pub fn cause_of_the_stop(&self, log: &str) -> TestResult<String> {
        self.assert_no_password_in(log);
        cause_of_the_stop(log)
    }

    /// The cause that a command gave when it ended with the exit code 1.
    pub fn refusal_of(&self, output: &Output) -> TestResult<String> {
        let text = text_of(output);
        assert_eq!(output.status.code(), Some(1), "{text}");
        self.cause_of_the_stop(&text)
    }

    /// The address of a user that nobody made.
    pub fn address_of_nobody(&self) -> String {
        self.server_url.replace("_server:", "_nobody:")
    }

    pub fn owner(&self) -> String {
        format!("{}_owner", self.name)
    }

    pub fn server_user(&self) -> String {
        format!("{}_server", self.name)
    }

    /// `migrate` as an install on Kubernetes runs it: as the owner, with the address of the server's user.
    pub async fn migrate(&self) -> TestResult<Output> {
        self.migrate_as(&self.owner_url, &self.server_url).await
    }

    pub async fn migrate_as(&self, owner: &str, server_user: &str) -> TestResult<Output> {
        let settings = [
            ("DATABASE_URL", owner),
            ("FIXES_SERVER_DATABASE_URL", server_user),
            ("RUST_LOG", USUAL_LOG),
        ];
        run_to_the_end(&["migrate"], &settings).await
    }

    /// Removes the database and each user of it, which a test that fails keeps for the search.
    pub async fn remove(&self) -> TestResult {
        self.superuser.close().await;
        let mut connection = connect(&self.first_database).await?;
        let database = format!("DROP DATABASE {}", self.name);
        sqlx::query(AssertSqlSafe(database))
            .execute(&mut connection)
            .await?;
        let users = "SELECT rolname::text FROM pg_roles WHERE starts_with(rolname, $1)";
        let users: Vec<String> = sqlx::query_scalar(users)
            .bind(format!("{}_", self.name))
            .fetch_all(&mut connection)
            .await?;
        assert!(users.len() >= 2, "{users:?}");
        for user in users {
            sqlx::query(AssertSqlSafe(format!(r#"DROP ROLE "{user}""#)))
                .execute(&mut connection)
                .await?;
        }
        Ok(connection.close().await?)
    }
}
