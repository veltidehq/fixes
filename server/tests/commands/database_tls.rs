//! `sslmode=verify-full` and `sslrootcert` in a database address, as the guide of the Helm chart writes them.

#[path = "../company_authority/mod.rs"]
mod company_authority;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread;

use rustls::{ServerConnection, StreamOwned};

use super::{DATABASE, SERVER_ADDRESS, SERVER_USER, cause, run};
use crate::{PASSWORD, TestResult};
use company_authority::certificates;

/// A client asks for TLS with these 8 bytes. PostgreSQL answers `S`, and TLS begins.
const ASKS_FOR_TLS: [u8; 8] = [0, 0, 0, 8, 4, 210, 22, 47];

/// Runs `command` against a PostgreSQL that has TLS and ends after the first message. Gives the message and the cause.
fn first_message(
    command: &str,
    host: &str,
    authority: Option<&str>,
) -> TestResult<(Option<String>, String)> {
    let (certificate, tls) = certificates()?;
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("database-authority.pem");
    std::fs::write(&file, certificate)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let postgres = thread::spawn(move || -> std::io::Result<String> {
        let (mut stream, _) = listener.accept()?;
        let mut asked = [0; 8];
        stream.read_exact(&mut asked)?;
        assert_eq!(asked, ASKS_FOR_TLS);
        stream.write_all(b"S")?;
        let connection = ServerConnection::new(Arc::new(tls)).map_err(std::io::Error::other)?;
        let mut stream = StreamOwned::new(connection, stream);
        let mut message = [0; 1024];
        let length = stream.read(&mut message)?;
        Ok(String::from_utf8_lossy(&message[..length]).into_owned())
    });
    let authority = authority.map(|name| format!("&{name}={}", file.display()));
    let owner = format!(
        "postgres://fixes_owner:{PASSWORD}@{host}:{port}/fixes?sslmode=verify-full{}",
        authority.unwrap_or_default()
    );
    let settings = [("DATABASE_URL", &*owner), (SERVER_USER, SERVER_ADDRESS)];
    let stopped = run("database-tls", &[command], &settings)?;
    // Ends the wait of the stand-in when the program stopped before it connected.
    drop(TcpStream::connect(("127.0.0.1", port)));
    let received = postgres.join().map_err(|_| "the stand-in failed")?.ok();
    Ok((received, cause(&stopped)?))
}

#[test]
fn a_company_certificate_of_the_database_needs_its_file_and_the_right_host() -> TestResult {
    for command in ["migrate", "serve"] {
        let (received, cause) = first_message(command, "localhost", Some("sslrootcert"))?;
        let received = received.ok_or(format!("{command}: no message after TLS: {cause}"))?;
        assert!(received.contains("fixes_owner"), "{command}: {received:?}");

        for (case, host, authority) in [
            ("without the file", "localhost", None),
            ("another host", "127.0.0.1", Some("sslrootcert")),
        ] {
            let (received, cause) = first_message(command, host, authority)?;
            assert_eq!(
                received, None,
                "{command}, {case}: PostgreSQL got the name of the user"
            );
            assert!(cause.contains(DATABASE), "{command}, {case}: {cause}");
            assert!(cause.contains("certificate"), "{command}, {case}: {cause}");
        }
    }
    Ok(())
}
