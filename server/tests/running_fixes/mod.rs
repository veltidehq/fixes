//! Starts the real program with a database of its own, and talks to it as a browser does.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};
use url::Url;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const START_LIMIT: Duration = Duration::from_secs(60);
const ANSWER_LIMIT: Duration = Duration::from_secs(20);
const CONTAINER_PASSWORD: &str = "fixes-test";
/// The largest name and value of one cookie that each browser keeps.
const COOKIE_LIMIT: usize = 4096;
const ENCRYPTION_KEY: &str = "FIXES_ENCRYPTION_KEY";
/// Also the debug lines of Fixes itself, which must not have a person either.
const USUAL_LOG: &str = "info,fixes_server=debug";

/// The encryption key of each install of a test: 32 bytes in base64, which no log may have.
pub fn encryption_key() -> String {
    STANDARD.encode(b"a-test-key-of-Fixes-do-not-use!!")
}

/// Another good encryption key, as an install has it after somebody replaced the first one.
pub fn other_encryption_key() -> String {
    STANDARD.encode(b"another-test-key-of-Fixes-no-use")
}

/// The sign-in settings of an install.
pub struct SignIn<'a> {
    pub issuer: &'a str,
    pub client_id: &'a str,
    pub client_secret: &'a str,
    pub first_admin: &'a str,
}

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

fn free_port() -> TestResult<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// The real program, the database that only this test uses, and the log of the program.
pub struct Fixes {
    program: Child,
    /// The settings of the start, for a later start with the same database and address.
    command: Command,
    log: PathBuf,
    /// The address at which the program listens, which is also `FIXES_URL`.
    pub url: String,
    pub database: PgPool,
    /// The first database of the server, and the name of the one that this test made.
    made_in: (String, String),
    _server: DatabaseServer,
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
        let (server, first_database) = match std::env::var("FIXES_TEST_DATABASE_URL") {
            Ok(url) if !url.is_empty() => (DatabaseServer::Given, url),
            _ => start_container()?,
        };
        let moment = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("fixes_test_{test}_{moment:x}");
        let mut connection = connect(&first_database).await?;
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .execute(&mut connection)
            .await?;
        connection.close().await?;
        let mut database = Url::parse(&first_database)?;
        database.set_path(&name);

        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&name);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("index.html"), "<h1>Fixes</h1>")?;
        let log = folder.join("log.jsonl");
        let output = File::create(&log)?;
        let address = format!("127.0.0.1:{}", free_port()?);
        let url = format!("http://{address}");

        let mut program = Command::new(env!("CARGO_BIN_EXE_fixes-server"));
        program
            .env_clear()
            .env("DATABASE_URL", database.as_str())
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
            database: PgPool::connect_lazy(database.as_str())?,
            made_in: (first_database, name),
            _server: server,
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

    pub async fn start_again_with_encryption_key(&mut self, key: &str) -> TestResult {
        self.start_again_with(&[(ENCRYPTION_KEY, key)]).await
    }

    /// Stops the program and starts it with more or other settings. The database, the address and the log stay.
    pub async fn start_again_with(&mut self, settings: &[(&str, &str)]) -> TestResult {
        let sent = Command::new("kill")
            .arg(self.program.id().to_string())
            .status()?;
        assert!(sent.success(), "the program got no stop signal");
        self.program.wait()?;
        self.program = self.command.envs(settings.iter().copied()).spawn()?;
        self.wait_until_ready().await
    }

    /// The log of the program until now, for a test that searches it and then ends as each other test.
    pub fn log_so_far(&self) -> TestResult<String> {
        Ok(std::fs::read_to_string(&self.log)?)
    }

    /// A browser without cookies.
    pub fn browser(&self) -> Browser {
        Browser {
            url: self.url.clone(),
            cookies: BTreeMap::new(),
            cookie_values: Vec::new(),
        }
    }

    /// The number that one SQL question gives, for example a count of rows.
    pub async fn number(&self, question: &'static str) -> TestResult<i64> {
        Ok(sqlx::query_scalar(question)
            .fetch_one(&self.database)
            .await?)
    }

    /// Stops the program and gives its log. Removes the database, which a test that fails keeps for the search.
    pub async fn stop(mut self) -> TestResult<String> {
        self.database.close().await;
        let sent = Command::new("kill")
            .arg(self.program.id().to_string())
            .status()?;
        assert!(sent.success(), "the program got no stop signal");
        self.program.wait()?;
        let (first_database, name) = &self.made_in;
        let mut connection = connect(first_database).await?;
        sqlx::query(AssertSqlSafe(format!("DROP DATABASE {name}")))
            .execute(&mut connection)
            .await?;
        connection.close().await?;
        let log = std::fs::read_to_string(&self.log)?;
        assert!(log.contains("Fixes listens"), "the log is not complete");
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

/// Keeps cookies and sends them back, as a browser does. It follows no redirect.
pub struct Browser {
    url: String,
    pub cookies: BTreeMap<String, String>,
    /// Each cookie value that the program sent, also the ones that it cleared later.
    pub cookie_values: Vec<String>,
}

impl Browser {
    pub async fn get(&mut self, path: &str) -> TestResult<Answer> {
        self.send("GET", path, None).await
    }

    /// A request with the `Origin` that a browser adds to a request that is not a GET.
    pub async fn send(
        &mut self,
        method: &str,
        path: &str,
        origin: Option<&str>,
    ) -> TestResult<Answer> {
        self.send_body(method, path, origin, None).await
    }

    /// A request from a page of Fixes with a JSON body.
    pub async fn send_json(&mut self, method: &str, path: &str, body: &str) -> TestResult<Answer> {
        let (origin, content) = (self.url.clone(), ("application/json", body));
        self.send_body(method, path, Some(&origin), Some(content))
            .await
    }

    /// `content` is the `Content-Type`, which a request can leave out, and the body.
    pub async fn send_body(
        &mut self,
        method: &str,
        path: &str,
        origin: Option<&str>,
        content: Option<(&str, &str)>,
    ) -> TestResult<Answer> {
        let address = self.url.trim_start_matches("http://");
        let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\n");
        if let Some((content_type, body)) = content {
            if !content_type.is_empty() {
                request += &format!("Content-Type: {content_type}\r\n");
            }
            request += &format!("Content-Length: {}\r\n", body.len());
        }
        if let Some(origin) = origin {
            request += &format!("Origin: {origin}\r\n");
        }
        if !self.cookies.is_empty() {
            let cookies: Vec<_> = self.cookies.iter().collect();
            let cookies = cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"));
            request += &format!("Cookie: {}\r\n", cookies.collect::<Vec<_>>().join("; "));
        }
        request += "Connection: close\r\n\r\n";
        request += content.map_or("", |(_, body)| body);

        let mut stream = TcpStream::connect(address).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut response = String::new();
        timeout(ANSWER_LIMIT, stream.read_to_string(&mut response)).await??;
        let answer = Answer::read(&response)?;
        for cookie in answer.headers("set-cookie") {
            let (pair, attributes) = cookie.split_once(';').unwrap_or((cookie, ""));
            let (name, value) = pair.split_once('=').ok_or("a cookie without a value")?;
            if pair.len() > COOKIE_LIMIT {
                return Err(format!("a browser drops {name}: {} bytes", pair.len()).into());
            }
            let has = |wanted| attributes.split(';').any(|one| one.trim() == wanted);
            if name.starts_with("__Host-") && !(has("Secure") && has("Path=/")) {
                return Err(format!("a browser refuses {name}: {attributes}").into());
            }
            if value.is_empty() || attributes.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
                self.cookie_values.push(value.to_owned());
            }
        }
        Ok(answer)
    }
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    headers: Vec<(String, String)>,
    pub body: String,
}

impl Answer {
    fn read(response: &str) -> TestResult<Self> {
        let (head, body) = response.split_once("\r\n\r\n").ok_or("no HTTP response")?;
        let mut lines = head.split("\r\n");
        let status = lines.next().and_then(|line| line.split(' ').nth(1));
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        Ok(Self {
            status: status.ok_or("no HTTP status")?.parse()?,
            headers,
            body: body.to_owned(),
        })
    }

    /// Each value of the header `name`, which is in small letters.
    pub fn headers(&self, name: &str) -> Vec<&str> {
        let named = self.headers.iter().filter(|(header, _)| header == name);
        named.map(|(_, value)| value.as_str()).collect()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers(name).first().copied()
    }

    /// The whole `Set-Cookie` value of the cookie `name`.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        let mut cookies = self.headers("set-cookie").into_iter();
        cookies.find(|cookie| cookie.starts_with(&format!("{name}=")))
    }

    pub fn json(&self) -> TestResult<Value> {
        Ok(serde_json::from_str(&self.body)?)
    }
}
