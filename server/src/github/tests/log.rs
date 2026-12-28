//! Keeps each log line of a test, and proves that no line has a credential or a text of GitHub.

use std::io::Write;
use std::sync::{Arc, Mutex};

use tracing_subscriber::util::SubscriberInitExt;

/// NOTE: `agent` has one too, because a module may not call the tests of `access`.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// Each level of each library, because a library can log the address or the headers of a request.
    pub fn everything(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        // NOTE: this `set_default` also takes the lines of the crate `log`, as `init` in `main.rs` does.
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish()
            .set_default()
    }

    /// Fails when the log has one of the texts, also as the numbers of its bytes.
    pub fn assert_has_none_of(&self, texts: &[&str]) {
        let log = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("TRACE"), "the log has no line of this level");
        // The message gives only the position, because CodeQL refuses a secret in the output of a test too.
        for (position, text) in texts.iter().enumerate() {
            assert!(text.len() >= 8, "text {position} is too short");
            let bytes = format!("{:?}", text.as_bytes());
            let is_absent = !log.contains(text) && !log.contains(bytes.trim_matches(['[', ']']));
            assert!(is_absent, "the log has text {position}");
        }
    }
}

impl Write for Log {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(text);
        Ok(text.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
