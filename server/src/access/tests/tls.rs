//! TLS to the identity provider: it starts at once, and only a trusted certificate passes.

use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::PrivatePkcs8KeyDer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::timeout;

use super::{TestResult, start_failure};

#[tokio::test]
async fn an_https_provider_gets_tls_from_the_first_byte() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("https://localhost:{}", listener.local_addr()?.port());
    let first_byte = async {
        let (mut stream, _) = listener.accept().await?;
        let first_byte = stream.read_u8().await?;
        stream.write_all(b"this is not TLS").await?;
        std::io::Result::Ok(first_byte)
    };
    // Without a limit, a client that never connects would keep the test open.
    let both = async { tokio::join!(start_failure(&issuer), first_byte) };
    let (failure, first_byte) = timeout(Duration::from_secs(20), both).await?;
    assert_eq!(first_byte?, 0x16, "a TLS handshake");
    assert_eq!(failure?, "provider: certificate_or_tls");
    Ok(())
}

/// A TLS server with a certificate that it signed itself. Says if the client accepted the certificate.
#[tokio::test]
async fn a_certificate_that_nobody_trusts_stops_the_sign_in() -> TestResult {
    let own = rcgen::generate_simple_self_signed(["localhost".to_owned()])?;
    let key = PrivatePkcs8KeyDer::from(own.signing_key.serialize_der());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![own.cert.der().clone()], key.into())?;
    let mut tls = rustls::ServerConnection::new(Arc::new(server))?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("https://localhost:{}", listener.local_addr()?.port());
    // A task, so that a client that never connects does not keep the test open.
    let accepted = tokio::spawn(async move {
        let (stream, _) = listener.accept().await?;
        let mut stream = stream.into_std()?;
        stream.set_nonblocking(false)?;
        let handshake = move || {
            while tls.is_handshaking() {
                if tls.complete_io(&mut stream).is_err() {
                    return false;
                }
            }
            true
        };
        let accepted = tokio::task::spawn_blocking(handshake).await;
        accepted.map_err(std::io::Error::other)
    });
    assert_eq!(
        start_failure(&issuer).await?,
        "provider: certificate_or_tls"
    );
    assert!(!accepted.await??, "the client accepted the certificate");
    Ok(())
}
