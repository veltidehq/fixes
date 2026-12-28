//! Starts the real program as an install on Kubernetes does: `migrate` as the owner, then `serve` as the server's user.

mod browser;
mod database;

use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sqlx::postgres::PgPool;
use tokio::time::sleep;

pub use browser::{Answer, Browser};
use database::text_of;
pub use database::{Database, ended_well};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const START_LIMIT: Duration = Duration::from_secs(60);
/// The program itself stops after 5 s at the latest.
const STOP_LIMIT: Duration = Duration::from_secs(30);
const ENCRYPTION_KEY: &str = "FIXES_ENCRYPTION_KEY";
/// Also the debug lines of Fixes itself, which must not have a person either.
pub const USUAL_LOG: &str = "info,fixes_server=debug";

/// The encryption key of each install of a test: 32 bytes in base64, which no log may have.
pub fn encryption_key() -> String {
    STANDARD.encode(b"a-test-key-of-Fixes-do-not-use!!")
}

/// Another good encryption key, as an install has it after somebody replaced the first one.
pub fn other_encryption_key() -> String {
    STANDARD.encode(b"another-test-key-of-Fixes-no-use")
}

/// How an install starts the program.
enum Start {
    /// On Kubernetes: `migrate` as the owner, then `serve` as the server's user.
    TwoUsers,
    /// With Compose: no command, and the owner does both.
    OneUser,
}

/// The sign-in settings of an install.
pub struct SignIn<'a> {
    pub issuer: &'a str,
    pub client_id: &'a str,
    pub client_secret: &'a str,
    pub first_admin: &'a str,
}

/// An address of this machine that nothing uses now. nextest runs each test in a process, which gets its own 4 ports.
/// NOTE: never port 0: Linux can give such a port (32768 or higher) to another connection before Fixes takes it.
pub fn free_address() -> TestResult<String> {
    static TAKEN: AtomicU16 = AtomicU16::new(0);
    let first = 10_000 + u16::try_from(std::process::id() % 5_000)? * 4;
    loop {
        let port = first + TAKEN.fetch_add(1, Ordering::Relaxed);
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(format!("127.0.0.1:{port}"));
        }
    }
}

/// The real program, the database that only this test uses, and the log of the program.
pub struct Fixes {
    program: Child,
    /// The settings of the start, for a later start with the same database and address.
    command: Command,
    /// The file with the log, for a test that reads it while another step has the program.
    pub log: PathBuf,
    /// The address at which the program listens, which is also `FIXES_URL`.
    pub url: String,
    /// A superuser, for the setup and the checks of a test. The program is the server's user.
    pub database: PgPool,
    /// The database that this test made, with its two users.
    pub made: Database,
}

impl Fixes {
    /// `test` is a name of small letters and `_`, because the database gets it.
    pub async fn start(test: &str, sign_in: Option<&SignIn<'_>>) -> TestResult<Self> {
        Self::start_with_log(test, sign_in, USUAL_LOG).await
    }

    /// `levels` is the value of `RUST_LOG`, for a test that reads the log of each level.
    pub async fn start_with_log(
        test: &str,
        sign_in: Option<&SignIn<'_>>,
        levels: &str,
    ) -> TestResult<Self> {
        let made = Database::create(test).await?;
        Self::start_with_database(made, Start::TwoUsers, sign_in, levels).await
    }

    /// Starts on a database that a test prepared, as a new version does after an upgrade.
    pub async fn start_on(made: Database, sign_in: Option<&SignIn<'_>>) -> TestResult<Self> {
        Self::start_with_database(made, Start::TwoUsers, sign_in, USUAL_LOG).await
    }

    /// The same as `start_on`, for an install with Compose.
    pub async fn start_with_one_user_on(made: Database) -> TestResult<Self> {
        Self::start_with_database(made, Start::OneUser, None, USUAL_LOG).await
    }

    async fn start_with_database(
        made: Database,
        start: Start,
        sign_in: Option<&SignIn<'_>>,
        levels: &str,
    ) -> TestResult<Self> {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&made.name);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("index.html"), "<h1>Fixes</h1>")?;
        let log = folder.join("log.jsonl");
        // NOTE: each write goes to the end, because `migrate` and each start of `serve` write to this file.
        let output = OpenOptions::new().create(true).append(true).open(&log)?;
        let mut program = Command::new(env!("CARGO_BIN_EXE_fixes-server"));
        let database = match start {
            Start::TwoUsers => {
                migrate(&made, &output).await?;
                program.arg("serve");
                &made.server_url
            }
            Start::OneUser => &made.owner_url,
        };
        let address = free_address()?;
        let url = format!("http://{address}");

        program
            .env_clear()
            .env("DATABASE_URL", database)
            .env("FIXES_LISTEN", &address)
            .env("FIXES_URL", &url)
            .env("FIXES_WEB_DIR", &folder)
            .env(ENCRYPTION_KEY, encryption_key())
            .env("RUST_LOG", levels)
            // Also the standard error, where a panic writes.
            .stderr(output.try_clone()?)
            .stdout(output);
        if let Some(sign_in) = sign_in {
            program
                .env("FIXES_OIDC_ISSUER", sign_in.issuer)
                .env("FIXES_OIDC_CLIENT_ID", sign_in.client_id)
                .env("FIXES_OIDC_CLIENT_SECRET", sign_in.client_secret)
                .env("FIXES_FIRST_ADMIN", sign_in.first_admin);
        }
        let mut fixes = Self {
            program: program.spawn()?,
            command: program,
            log,
            url,
            database: made.superuser.clone(),
            made,
        };
        fixes.wait_until_ready().await?;
        Ok(fixes)
    }

    async fn wait_until_ready(&mut self) -> TestResult {
        let begin = Instant::now();
        loop {
            let is_ready =
                matches!(self.browser().get("/readyz").await, Ok(answer) if answer.status == 200);
            // First, because after a port collision the program of another test answers.
            if let Some(status) = self.program.try_wait()? {
                return Err(format!("the program stopped at the start: {status}").into());
            }
            if is_ready {
                return Ok(());
            }
            if begin.elapsed() > START_LIMIT {
                return Err("the program is not ready in time".into());
            }
            sleep(Duration::from_millis(50)).await;
        }
    }

    /// Sends the stop signal, when the program still runs, and waits for its end.
    async fn end_program(&mut self) -> TestResult {
        if self.program.try_wait()?.is_none() {
            let sent = Command::new("kill")
                .arg(self.program.id().to_string())
                .status()?;
            assert!(sent.success(), "the program got no stop signal");
            // Without `wait`, so that the stand-ins of the test can answer the program until its end.
            let begin = Instant::now();
            while self.program.try_wait()?.is_none() {
                if begin.elapsed() > STOP_LIMIT {
                    return Err("the program does not stop".into());
                }
                sleep(Duration::from_millis(20)).await;
            }
        }
        Ok(())
    }

    pub async fn start_again_with_encryption_key(&mut self, key: &str) -> TestResult {
        self.start_again_with(&[(ENCRYPTION_KEY, key)]).await
    }

    /// Stops the program and starts it with more or other settings. The database, the address and the log stay.
    pub async fn start_again_with(&mut self, settings: &[(&str, &str)]) -> TestResult {
        self.end_program().await?;
        self.program = self.command.envs(settings.iter().copied()).spawn()?;
        self.wait_until_ready().await
    }

    /// The same as `start_again_with`, for a start that must stop. Gives the cause that its one error line names.
    pub async fn start_again_refused(&mut self, settings: &[(&str, &str)]) -> TestResult<String> {
        self.end_program().await?;
        let before = self.log_so_far()?.len();
        self.program = self.command.envs(settings.iter().copied()).spawn()?;
        let begin = Instant::now();
        let status = loop {
            if let Some(status) = self.program.try_wait()? {
                break status;
            }
            if begin.elapsed() > START_LIMIT / 2 {
                return Err("the program did not stop".into());
            }
            sleep(Duration::from_millis(20)).await;
        };
        let log = self.log_so_far()?;
        assert_eq!(status.code(), Some(1), "{}", &log[before..]);
        self.made.cause_of_the_stop(&log[before..])
    }

    /// An upgrade as the chart does it: the old version stops, `migrate` runs, then the server starts.
    pub async fn upgrade(&mut self) -> TestResult {
        self.end_program().await?;
        migrate(
            &self.made,
            &OpenOptions::new().append(true).open(&self.log)?,
        )
        .await?;
        self.program = self.command.spawn()?;
        self.wait_until_ready().await
    }

    /// The log of the program until now, for a test that searches it and then ends as each other test.
    pub fn log_so_far(&self) -> TestResult<String> {
        Ok(std::fs::read_to_string(&self.log)?)
    }

    /// A browser without cookies.
    pub fn browser(&self) -> Browser {
        Browser::at(&self.url)
    }

    /// The number that one SQL question gives, for example a count of rows.
    pub async fn number(&self, question: &'static str) -> TestResult<i64> {
        Ok(sqlx::query_scalar(question)
            .fetch_one(&self.database)
            .await?)
    }

    /// Stops the program and gives its log. Removes the database, which a test that fails keeps for the search.
    pub async fn stop(mut self) -> TestResult<String> {
        self.end_program().await?;
        self.made.remove().await?;
        let log = std::fs::read_to_string(&self.log)?;
        assert!(log.contains("Fixes listens"), "the log is not complete");
        self.made.assert_no_password_in(&log);
        Ok(log)
    }

    /// Stops the program and fails when its log has one of the secrets.
    pub async fn stop_without_a_secret_in_the_log(self, secrets: &[String]) -> TestResult {
        let log = self.stop().await?;
        assert!(!secrets.is_empty(), "the test names no secret");
        // The messages give only the position, because CodeQL refuses a secret in the output of a test too.
        for (position, secret) in secrets.iter().enumerate() {
            assert!(secret.len() >= 8, "secret {position} is too short");
            assert!(
                !log.contains(secret.as_str()),
                "the log has secret {position}"
            );
        }
        Ok(())
    }
}

/// Runs `migrate` to its end and puts what it wrote into the log of the install.
async fn migrate(made: &Database, mut log: &File) -> TestResult {
    let migrated = made.migrate().await?;
    log.write_all(text_of(&migrated).as_bytes())?;
    ended_well(&migrated)
}

impl Drop for Fixes {
    fn drop(&mut self) {
        if let Err(error) = self.program.kill().and_then(|()| self.program.wait()) {
            println!("the program is still there: {error}");
        }
        // nextest shows this output only when the test fails.
        match std::fs::read_to_string(&self.log) {
            Ok(log) => println!("{log}"),
            Err(error) => println!("no log: {error}"),
        }
    }
}
