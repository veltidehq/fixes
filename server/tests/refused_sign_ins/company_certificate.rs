//! A provider and a model endpoint with a certificate of the company: Fixes trusts them only through `SSL_CERT_FILE`
//! (Portfolio item 12).

#[path = "../company_authority/mod.rs"]
mod company_authority;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::json;

use crate::identity_provider::{CLIENT_ID, CLIENT_SECRET};
use crate::model_settings::{KEY, MODEL, outcome, test};
use crate::people_access::{end, signed_in};
use crate::running_fixes::{Fixes, SignIn};
use crate::{ADA, TestResult, failure, install, location};
use company_authority::certificates;

/// Answers each request with `body` until the test process ends. A client that refuses the certificate gets nothing.
fn serve(listener: TcpListener, tls: ServerConfig, issuer: &str) {
    let metadata = json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
    });
    let (metadata, keys) = (metadata.to_string(), json!({"keys": []}).to_string());
    let tls = Arc::new(tls);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let answered = stream.and_then(|stream| {
                let connection = ServerConnection::new(tls.clone());
                let connection = connection.map_err(std::io::Error::other)?;
                let mut stream = StreamOwned::new(connection, stream);
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte)?;
                    request.extend(byte);
                }
                let body = match request.starts_with(b"GET /keys ") {
                    true => &keys,
                    false => &metadata,
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )?;
                stream.conn.send_close_notify();
                stream.flush()
            });
            if let Err(error) = answered {
                println!("the provider gave no answer: {error}");
            }
        }
    });
}

#[tokio::test]
async fn container_a_company_certificate_needs_its_file() -> TestResult {
    let (authority, tls) = certificates()?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let issuer = format!("https://localhost:{}", listener.local_addr()?.port());
    serve(listener, tls, &issuer);
    let sign_in = SignIn {
        issuer: &issuer,
        client_id: CLIENT_ID,
        client_secret: CLIENT_SECRET,
        first_admin: "ada@example.com",
    };
    let mut fixes = Fixes::start("company_certificate", Some(&sign_in)).await?;
    let refused = fixes.browser().get("/sign-in").await?;
    assert_eq!(failure(&refused)?.0, "provider", "{refused:?}");
    assert!(fixes.log_so_far()?.contains("certificate_or_tls"));

    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}.pem", fixes.made.name));
    std::fs::write(&file, authority)?;
    let file = file.to_str().ok_or("the path of the file is not text")?;
    fixes.start_again_with(&[("SSL_CERT_FILE", file)]).await?;
    let accepted = fixes.browser().get("/sign-in").await?;
    assert_eq!(accepted.status, 303, "{accepted:?}");
    let to = location(&accepted)?;
    assert!(to.starts_with(&format!("{issuer}/authorize?")), "{to}");
    fixes.stop().await?;
    Ok(())
}

/// The model endpoint has an HTTP client of its own. The stand-in answers with a text that no model sends.
#[tokio::test]
async fn container_a_model_endpoint_with_a_company_certificate_needs_the_file() -> TestResult {
    let (authority, tls) = certificates()?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let endpoint = format!("https://localhost:{}", listener.local_addr()?.port());
    serve(listener, tls, &endpoint);
    let mut install = install("company_certificate_model", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let refused = test(&mut ada, &endpoint, MODEL, Some(KEY)).await?;
    let no_trust = (Some("certificate_or_tls".to_owned()), None);
    assert_eq!(outcome(&refused)?, no_trust);

    let file = format!("{}.pem", install.fixes.made.name);
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(file);
    std::fs::write(&file, authority)?;
    let file = file.to_str().ok_or("the path of the file is not text")?;
    let settings = [("SSL_CERT_FILE", file)];
    install.fixes.start_again_with(&settings).await?;
    let answered = test(&mut ada, &endpoint, MODEL, Some(KEY)).await?;
    // Only an answer of the endpoint gives a status.
    assert_eq!(outcome(&answered)?.1, Some(200), "{answered:?}");
    end(install, &[&ada], &[ADA]).await
}
