//! The command while it serves: what it writes down, and how it ends.
#![cfg(unix)]

mod support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use support::{Database, SQLITE_TABLES};

const TOKEN: &str = "a-random-secret-of-at-least-32-characters";

/// The command serving `database`, and the address it printed.
struct Running {
    child: Child,
    address: String,
    config: std::path::PathBuf,
}

impl Running {
    fn start(name: &str, database: &Database) -> Self {
        let config =
            std::env::temp_dir().join(format!("opengrid-serve-{}-{name}.json", std::process::id()));
        std::fs::write(
            &config,
            r#"{
                "listen": "127.0.0.1:0",
                "tokens": [{ "env": "OPENGRID_TOKEN", "context": {} }],
                "sources": [{
                    "name": "orders",
                    "database": "sqlite",
                    "connection": "OPENGRID_DATABASE_URL",
                    "table": "orders",
                    "schema": { "fields": [{ "name": "id", "type": "int64", "nullable": false }] }
                }]
            }"#,
        )
        .expect("the configuration");
        let mut child = Command::new(env!("CARGO_BIN_EXE_opengrid-server"))
            .arg("--config")
            .arg(&config)
            .env("OPENGRID_DATABASE_URL", database.connection())
            .env("OPENGRID_TOKEN", TOKEN)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("starts");
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().expect("stdout"))
            .read_line(&mut line)
            .expect("the address");
        let address = line
            .split("http://")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .unwrap_or_else(|| panic!("no address in {line:?}"))
            .to_owned();
        Self {
            child,
            address,
            config,
        }
    }

    /// Sends a request and reads until `needle` has come.
    fn ask(&self, head: &str, body: &str, needle: &str) -> (TcpStream, String) {
        let mut stream = TcpStream::connect(&self.address).expect("connects");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        write!(
            stream,
            "{head} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {TOKEN}\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.address,
            body.len()
        )
        .unwrap();
        let mut seen = String::new();
        let mut buffer = [0u8; 1024];
        while !seen.contains(needle) {
            let read = stream.read(&mut buffer).expect("an answer");
            assert!(read > 0, "ended before {needle:?}: {seen}");
            seen.push_str(&String::from_utf8_lossy(&buffer[..read]));
        }
        (stream, seen)
    }

    fn signal(&self, name: &str) {
        let sent = Command::new("kill")
            .args([name, &self.child.id().to_string()])
            .status()
            .expect("kill runs");
        assert!(sent.success());
    }

    /// Whether the command ends by itself within ten seconds, and how.
    fn ends(&mut self) -> Option<std::process::ExitStatus> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().expect("waits") {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.config);
    }
}

/// Issue #743: the caller gets a reference, and the operator finds the cause
/// under it.
#[test]
fn a_backend_failure_is_on_stderr_under_its_reference() {
    let database = Database::new("reported", SQLITE_TABLES);
    let mut server = Running::start("reported", &database);
    opengrid_connector_sqlite::Connection::open(&database.path)
        .expect("the file")
        .execute_batch("DROP TABLE orders")
        .expect("dropped");
    let (_, answer) = server.ask(
        "POST /query/orders",
        r#"{"source":"orders","select":["id"]}"#,
        "(reference og-",
    );
    assert!(answer.contains("502"), "{answer}");
    assert!(!answer.contains("no such table"), "{answer}");
    let reference = answer
        .split("(reference ")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("a reference")
        .to_owned();

    server.signal("-TERM");
    assert!(server.ends().is_some(), "the command did not end");
    let mut written = String::new();
    server
        .child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut written)
        .unwrap();
    let line = written
        .lines()
        .find(|line| line.contains(&reference))
        .unwrap_or_else(|| panic!("no {reference} in {written:?}"));
    assert!(line.starts_with("backend (reference og-"), "{line}");
    assert!(line.contains("no such table"), "{line}");
    assert!(!written.contains(TOKEN), "{written}");
}

/// Issue #744: a `/watch` stream has no end of its own, and a graceful
/// shutdown waits for every answer.
#[test]
fn one_signal_ends_the_command_while_a_page_watches() {
    for signal in ["-INT", "-TERM"] {
        let name = format!("watched{signal}");
        let database = Database::new(&name, SQLITE_TABLES);
        let mut server = Running::start(&name, &database);
        let (mut stream, _) = server.ask("GET /watch/orders", "", ": ready");
        server.signal(signal);
        let status = server
            .ends()
            .unwrap_or_else(|| panic!("{signal} did not end the command"));
        assert!(status.success(), "{signal}: {status}");
        // The stream ended as a whole body: the page asks again, no error.
        let mut rest = String::new();
        stream.read_to_string(&mut rest).expect("a clean end");
        assert!(rest.ends_with("0\r\n\r\n"), "{rest:?}");
    }
}
