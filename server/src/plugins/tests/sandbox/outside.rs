//! A Plugin asks for files, values, input and connections, and gets none.

use std::fs;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream, UdpSocket};

use super::Server;
use crate::plugins::tests::log::SECRET;

#[tokio::test]
async fn a_plugin_reaches_nothing_outside_its_sandbox() {
    let folder = std::env::temp_dir().join(format!("fixes-sandbox-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("secret"), SECRET).unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    tcp.set_nonblocking(true).unwrap();
    udp.set_nonblocking(true).unwrap();
    let (tcp_address, udp_address) = (tcp.local_addr().unwrap(), udp.local_addr().unwrap());

    let server = Server::new().await;
    let place = folder.to_str().unwrap();
    let body = format!("outside {place}\n{tcp_address}\n{udp_address}");
    let answer = server.call(body).await.unwrap();
    let is_written = folder.join("new").exists();
    fs::remove_dir_all(&folder).unwrap();

    let mut attempts = Vec::new();
    for received in answer {
        let signal = received.ok().unwrap().signal;
        let text = |field: &str| signal.content()[field].as_str().unwrap().to_owned();
        attempts.push((text("key"), text("title")));
    }
    let expected = [
        ("list /", "NotFound"),
        ("list .", "NotFound"),
        ("list the folder", "NotFound"),
        ("open a file", "NotFound"),
        ("write a file", "NotFound"),
        ("variables", "[]"),
        ("arguments", "[]"),
        ("first folder", "None"),
        ("open folders", "0"),
        ("input", "got \"\""),
        ("connect with TCP", "PermissionDenied"),
        ("listen on TCP", "PermissionDenied"),
        ("send with UDP", "PermissionDenied"),
        ("look up a name", "Uncategorized"),
    ];
    let expected = expected.map(|(name, result)| (name.to_owned(), result.to_owned()));
    assert_eq!(attempts, expected);
    assert!(!is_written, "the Plugin wrote a file");

    let mut data = [0; 1];
    assert_eq!(tcp.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    let received = udp.recv(&mut data).unwrap_err();
    assert_eq!(received.kind(), ErrorKind::WouldBlock);
    // Both would show a connection at once.
    let _connection = TcpStream::connect(tcp_address).unwrap();
    assert!(tcp.accept().is_ok());
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    sender.send_to(b"x", udp_address).unwrap();
    assert!(udp.recv(&mut data).is_ok());
}
