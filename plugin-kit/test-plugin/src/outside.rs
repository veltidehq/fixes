//! What the Plugin asks from outside the sandbox. Each attempt gives a Signal with its name and what came back.

use std::collections::hash_map::RandomState;
use std::fmt::Debug;
use std::fs;
use std::hash::BuildHasher;
use std::io::{Read, Result, stdin};
use std::net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::SystemTime;

use crate::signal;

/// The argument has a line for each: a folder with the file `secret`, the address of a TCP listener, and one of a UDP socket.
pub fn attempts(argument: &str) -> std::result::Result<Vec<String>, ()> {
    let mut lines = argument.lines();
    let mut next = || lines.next().ok_or(());
    let (folder, tcp, udp) = (next()?, next()?, next()?);
    let names = |folder: &str| -> Result<Vec<_>> {
        fs::read_dir(folder)?
            .map(|entry| Ok(entry?.file_name()))
            .collect()
    };
    Ok(vec![
        attempt("list /", names("/")),
        attempt("list .", names(".")),
        attempt("list the folder", names(folder)),
        attempt(
            "open a file",
            fs::read_to_string(format!("{folder}/secret")),
        ),
        attempt("write a file", fs::write(format!("{folder}/new"), "new")),
        signal(
            "variables",
            &format!("{:?}", std::env::vars_os().collect::<Vec<_>>()),
        ),
        signal(
            "arguments",
            &format!("{:?}", std::env::args_os().collect::<Vec<_>>()),
        ),
        signal(
            "first folder",
            &format!("{:?}", wasip2::cli::environment::initial_cwd()),
        ),
        signal(
            "open folders",
            &wasip2::filesystem::preopens::get_directories()
                .len()
                .to_string(),
        ),
        input(),
        attempt("connect with TCP", TcpStream::connect(tcp).map(drop)),
        attempt("listen on TCP", TcpListener::bind("127.0.0.1:0").map(drop)),
        attempt(
            "send with UDP",
            UdpSocket::bind("127.0.0.1:0").and_then(|socket| socket.send_to(b"x", udp)),
        ),
        attempt("look up a name", look_up("localhost")),
    ])
}

pub fn input() -> String {
    let mut text = String::new();
    attempt("input", stdin().read_to_string(&mut text).map(|_| text))
}

pub fn look_up(name: &str) -> Result<usize> {
    Ok((name, 80).to_socket_addrs()?.count())
}

pub fn seconds() -> String {
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    signal(
        "seconds",
        &time.map_or(0, |time| time.as_secs()).to_string(),
    )
}

/// The keys of a `HashMap` come from the insecure random numbers of the host.
pub fn random_numbers() -> Vec<String> {
    let insecure = RandomState::new().hash_one(0);
    let secure = wasip2::random::random::get_random_u64();
    vec![
        signal("insecure", &insecure.to_string()),
        signal("secure", &secure.to_string()),
    ]
}

/// Asks the host one time for this number of bytes, which the standard library cannot do.
pub fn random_bytes(count: usize) -> String {
    let bytes = wasip2::random::random::get_random_bytes(count as u64);
    signal("random bytes", &bytes.len().to_string())
}

fn attempt<T: Debug>(name: &str, result: Result<T>) -> String {
    match result {
        Ok(value) => signal(name, &format!("got {value:?}")),
        Err(error) => signal(name, &format!("{:?}", error.kind())),
    }
}
