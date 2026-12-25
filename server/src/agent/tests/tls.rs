//! An `https` endpoint gets the key only when its certificate is trusted.

use std::sync::Arc;

use rustls::pki_types::PrivatePkcs8KeyDer;
use tokio::net::TcpListener;

use super::*;

#[tokio::test]
async fn a_certificate_that_nobody_trusts_gets_no_key() {
    let own = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
    let key = PrivatePkcs8KeyDer::from(own.signing_key.serialize_der());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![own.cert.der().clone()], key.into())
        .unwrap();
    let mut tls = rustls::ServerConnection::new(Arc::new(server)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = stream.into_std().unwrap();
        stream.set_nonblocking(false).unwrap();
        let handshake = move || {
            while tls.is_handshaking() {
                if tls.complete_io(&mut stream).is_err() {
                    return false;
                }
            }
            true
        };
        tokio::task::spawn_blocking(handshake).await.unwrap()
    });
    let test = test(&format!("https://localhost:{port}/v1")).await;
    assert_eq!(test, failed(Reason::CertificateOrTls, None));
    // The key goes out only after the handshake.
    assert!(
        !accepted.await.unwrap(),
        "the client accepted the certificate"
    );
}
