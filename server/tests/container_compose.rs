//! Starts the Compose file of the installation and watches the traffic of the server. It runs only in CI.

use std::error::Error;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const ADDRESS: &str = "127.0.0.1:8080";
const DATABASE_PORT: u16 = 5432;
const LOOKUP_PORT: u16 = 53;
const SERVER_PORT: u16 = 8080;
const PASSWORD: &str = "do-not-log-me/?#";
const COMPOSE_FILE: &str = "deploy/compose.yaml";
const ENCRYPTION_KEY: &str = "FIXES_ENCRYPTION_KEY";
/// 32 zero bytes in base64.
const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
/// Fixes calls the provider only at a sign-in, so this one does not need to exist.
const SIGN_IN: [(&str, &str); 5] = [
    ("FIXES_URL", "https://fixes.example"),
    ("FIXES_OIDC_ISSUER", "https://accounts.example"),
    ("FIXES_OIDC_CLIENT_ID", "fixes"),
    ("FIXES_OIDC_CLIENT_SECRET", PASSWORD),
    ("FIXES_FIRST_ADMIN", "ada@example.com"),
];

fn compose(arguments: &[&str]) -> TestResult<String> {
    docker_compose(
        &[COMPOSE_FILE, "server/tests/compose.watch.yaml"],
        &SIGN_IN,
        arguments,
    )
}

fn docker_compose(
    files: &[&str],
    settings: &[(&str, &str)],
    arguments: &[&str],
) -> TestResult<String> {
    let output = Command::new("docker")
        // A project name of its own, so that the test never removes the data of a real installation.
        .args(["compose", "--project-name", "fixes-test"])
        .args(files.iter().flat_map(|file| ["--file", file]))
        .args(arguments)
        .env("FIXES_DATABASE_PASSWORD", PASSWORD)
        .env(ENCRYPTION_KEY, KEY)
        .envs(settings.iter().copied())
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return Err(format!("docker compose {arguments:?} failed:\n{text}{errors}").into());
    }
    Ok(text)
}

/// Removes the containers and the volume, also after a failure.
struct Installation;

impl Drop for Installation {
    fn drop(&mut self) {
        // nextest shows this output only when the test fails.
        match compose(&["logs"]) {
            Ok(logs) => println!("{logs}"),
            Err(error) => println!("no logs: {error}"),
        }
        if let Err(error) = compose(&["down", "--volumes", "--remove-orphans"]) {
            println!("the containers are still there: {error}");
        }
    }
}

fn get(path: &str) -> TestResult<(u16, String)> {
    let mut stream = TcpStream::connect(ADDRESS)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {ADDRESS}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let (head, body) = response.split_once("\r\n\r\n").ok_or("no HTTP response")?;
    let status = head.split(' ').nth(1).ok_or("no HTTP status")?.parse()?;
    Ok((status, body.to_owned()))
}

fn wait_until_ready() -> TestResult {
    let begin = Instant::now();
    loop {
        let answer = get("/readyz");
        if let Ok((200, body)) = &answer {
            assert_eq!(body, r#"{"status":"ready"}"#);
            return Ok(());
        }
        if begin.elapsed() > Duration::from_secs(60) {
            return Err(format!("not ready after 60 s: {answer:?}").into());
        }
        sleep(Duration::from_millis(500));
    }
}

fn assert_web_interface_opens() -> TestResult {
    let (status, page) = get("/")?;
    assert_eq!(status, 200);
    assert!(page.contains("content-security-policy"), "{page}");
    assert_eq!(get("/projects/x")?, (200, page.clone()));

    let script = page
        .split('"')
        .find(|text| text.starts_with("/_app/") && text.ends_with(".js"))
        .ok_or("the page has no script")?;
    assert_eq!(get(script)?.0, 200);
    assert_eq!(get("/_app/immutable/old.js")?.0, 404);
    // An unknown path gives the page with 200, so the status alone proves nothing here.
    let (status, theme) = get("/theme.js")?;
    assert_eq!(status, 200);
    assert!(theme.contains("fixes-theme"), "{theme}");
    Ok(())
}

/// The image has the certificates that the client of the provider needs; without them the server stops.
fn assert_sign_in_is_set_up() -> TestResult {
    let (status, body) = get("/api/v1/people/me")?;
    assert_eq!(status, 401, "{body}");
    assert!(body.contains(r#""code":"signed_out""#), "{body}");
    Ok(())
}

fn assert_migrations_ran_first() -> TestResult {
    let query = "SELECT count(*) FROM pg_namespace WHERE nspname = 'access'";
    let psql = ["psql", "--username=fixes", "--tuples-only", "--no-align"];
    let mut arguments = vec!["exec", "-T", "db"];
    arguments.extend(psql);
    arguments.extend(["--command", query]);
    assert_eq!(compose(&arguments)?.trim(), "1");

    let log = compose(&["logs", "--no-log-prefix", "server"])?;
    let migrated = log.find("database migrations are applied");
    assert!(
        migrated.is_some() && migrated < log.find("Fixes listens"),
        "{log}"
    );
    Ok(())
}

fn assert_ready_follows_the_database() -> TestResult {
    compose(&["stop", "db"])?;
    let begin = Instant::now();
    let (status, body) = get("/readyz")?;
    assert!(
        begin.elapsed() < Duration::from_secs(3),
        "{:?}",
        begin.elapsed()
    );
    assert_eq!(status, 503);
    assert!(body.contains(r#""code":"not_ready""#), "{body}");
    assert_eq!(get("/healthz")?.0, 200);

    let log = compose(&["logs", "--no-log-prefix", "server"])?;
    let warning = log
        .lines()
        .find(|line| line.contains("the database does not answer"))
        .ok_or("the log does not say that the database is away")?;
    let warning: serde_json::Value = serde_json::from_str(warning)?;
    assert_ne!(warning["cause"].as_str().unwrap_or_default(), "");
    assert!(!log.contains(PASSWORD), "{log}");

    // NOTE: Only some CI runs showed this lookup at the name server of the host, so this asks in each run.
    let ask = "while nslookup db; do sleep 0.2; done";
    compose(&["exec", "-T", "watch", "timeout", "20", "sh", "-c", ask])?;

    compose(&["start", "db"])?;
    wait_until_ready()
}

/// The server must not wait for a client that never completes its request, until the engine kills it.
fn assert_stops_cleanly() -> TestResult {
    let mut unfinished = TcpStream::connect(ADDRESS)?;
    unfinished.write_all(b"GET /healthz HTTP/1.1\r\n")?;
    compose(&["stop", "server"])?;
    let state = compose(&["ps", "--all", "--format", "{{.ExitCode}}", "server"])?;
    assert_eq!(state.trim(), "0");
    let log = compose(&["logs", "--no-log-prefix", "server"])?;
    assert!(log.contains("Fixes stopped"), "{log}");
    Ok(())
}

#[derive(Debug, PartialEq)]
struct Packet {
    to: IpAddr,
    port: u16,
    opens_connection: bool,
    asks_for_database: bool,
}

impl Packet {
    fn is_expected(&self) -> bool {
        // NOTE: Docker sends the name `db` to the name server of the host while the database is stopped.
        if self.port == LOOKUP_PORT {
            return self.asks_for_database;
        }
        let known_port = [DATABASE_PORT, SERVER_PORT].contains(&self.port);
        is_local(self.to) && (known_port || !self.opens_connection)
    }
}

/// Reads lines such as `12:00:00.1 eth0  Out IP 172.18.0.3.41 > 172.18.0.2.5432: Flags [S], seq 1`.
/// `None` means that a packet has another form, so that no packet passes without a check.
fn packets(capture: &str) -> Option<Vec<Packet>> {
    capture
        .lines()
        .filter(|line| line.starts_with(|first: char| first.is_ascii_digit()))
        .filter(|line| line.contains(" IP ") || line.contains(" IP6 "))
        .map(|line| {
            let (to, content) = line.split_once(" > ")?.1.split_once(": ")?;
            let (to, port) = to.rsplit_once('.')?;
            Some(Packet {
                to: to.parse().ok()?,
                port: port.parse().ok()?,
                opens_connection: content.starts_with("Flags [S"),
                asks_for_database: content.contains(" A? db. (")
                    || content.contains(" AAAA? db. ("),
            })
        })
        .collect()
}

fn is_local(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => address.is_private() || address.is_loopback(),
        IpAddr::V6(address) => address.is_unique_local() || address.is_loopback(),
    }
}

fn assert_only_expected_traffic() -> TestResult {
    let capture = compose(&["logs", "--no-log-prefix", "watch"])?;
    let packets = packets(&capture).ok_or_else(|| format!("unknown packet in:\n{capture}"))?;
    // Without the database connection in it, the capture did not work and proves nothing.
    assert!(
        packets.iter().any(|packet| packet.port == DATABASE_PORT),
        "{capture}"
    );
    for packet in packets {
        assert!(packet.is_expected(), "{packet:?}\n{capture}");
    }
    assert!(!capture.to_lowercase().contains("veltide"), "{capture}");
    Ok(())
}

#[test]
fn container_compose_starts_fixes() -> TestResult {
    let _installation = Installation;
    compose(&["up", "--build", "--detach"])?;
    wait_until_ready()?;
    assert_web_interface_opens()?;
    assert_sign_in_is_set_up()?;
    assert_migrations_ran_first()?;
    assert_ready_follows_the_database()?;
    assert_stops_cleanly()?;
    assert_only_expected_traffic()
}

/// The other test replaces the ports, so this one reads the file that an Admin uses.
#[test]
fn container_compose_publishes_only_the_interface_on_this_machine() -> TestResult {
    let config = docker_compose(&[COMPOSE_FILE], &[], &["config", "--format", "json"])?;
    let config: serde_json::Value = serde_json::from_str(&config)?;
    let ports = config["services"]["server"]["ports"]
        .as_array()
        .ok_or("the server has no port")?;
    assert_eq!(ports.len(), 1, "{ports:?}");
    assert_eq!(ports[0]["host_ip"], "127.0.0.1");
    assert_eq!(ports[0]["published"], "8080");
    assert!(config["services"]["db"]["ports"].is_null());
    Ok(())
}

#[test]
fn container_compose_gives_the_sign_in_settings_to_the_server() -> TestResult {
    let read = |settings: &[(&str, &str)]| -> TestResult<serde_json::Value> {
        let config = docker_compose(&[COMPOSE_FILE], settings, &["config", "--format", "json"])?;
        let config: serde_json::Value = serde_json::from_str(&config)?;
        Ok(config["services"]["server"]["environment"].clone())
    };
    let (set, default) = (read(&SIGN_IN)?, read(&[])?);
    for (name, value) in SIGN_IN {
        assert_eq!(set[name], value);
        let expected = match name {
            "FIXES_URL" => "http://127.0.0.1:8080",
            _ => "",
        };
        assert_eq!(default[name], expected, "{name}");
    }
    Ok(())
}

/// Compose stops with a message, and does not start a server that stops again and again.
#[test]
fn container_compose_needs_the_encryption_key() -> TestResult {
    let config = ["config", "--format", "json"];
    let good = docker_compose(&[COMPOSE_FILE], &[], &config)?;
    let good: serde_json::Value = serde_json::from_str(&good)?;
    assert_eq!(
        good["services"]["server"]["environment"][ENCRYPTION_KEY],
        KEY
    );
    let refused = docker_compose(&[COMPOSE_FILE], &[(ENCRYPTION_KEY, "")], &config);
    let message = refused.err().ok_or("Compose started without a key")?;
    assert!(message.to_string().contains(ENCRYPTION_KEY), "{message}");
    Ok(())
}

#[test]
fn each_captured_packet_is_checked() {
    let capture = "tcpdump: listening on any\n\
        12:00:00.1 eth0  Out IP 172.18.0.3.41 > 172.18.0.2.5432: Flags [S], seq 1\n\
        E..<..@.@.  > payload: text\n\
        12:00:00.2 lo    In  IP 127.0.0.1.42 > 127.0.0.11.53: 1+ A? db. (20)\n\
        12:00:00.3 eth0  Out IP6 2001:db8::3.43 > 2001:db8::2.443: Flags [SEW], seq 1\n\
        12:00:00.4 eth0  Out IP 172.18.0.3.44 > 168.63.129.16.53: 2+ [1au] AAAA? db. (31)\n\
        12:00:00.5 eth0  Out IP 172.18.0.3.45 > 168.63.129.16.53: 3+ [1au] A? db.example.com. (43)\n\
        12:00:00.6 eth0  Out IP 172.18.0.3.46 > 10.0.0.2.53: 4+ A? example.com. (29)\n\
        12:00:00.7 eth0  Out IP 172.18.0.3.47 > 168.63.129.16.53: Flags [S], seq 1\n\
        12:00:00.8 eth0  Out IP 172.18.0.3.48 > 168.63.129.16.123: NTPv4, Client, length 48\n\
        12:00:00.9 eth0  Out IP 172.18.0.3.49 > 172.18.0.2.443: Flags [S], seq 1\n\
        12:00:01.0 eth0  Out IP6 fd00::3.50 > fd00::2.443: Flags [SEW], seq 1\n\
        12:00:01.1 eth0  In  IP 168.63.129.16.53 > 172.18.0.3.44: 2 NXDomain 0/1/1 (106)\n";
    let expected: Vec<_> = packets(capture)
        .unwrap_or_default()
        .iter()
        .map(Packet::is_expected)
        .collect();
    assert_eq!(
        expected,
        [
            true, true, false, true, false, false, false, false, false, false, true
        ]
    );
    assert_eq!(
        packets("12:00:00.4 eth0  Out IP 10.0.0.3 > 8.8.8.8: udp"),
        None
    );
}
