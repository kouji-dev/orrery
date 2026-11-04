//! The real terminal's input as a [`ReplySource`]: raw bytes from stdin with a
//! deadline, so the probe can read the terminal's answers before the client
//! starts reading keys. The OS side (poll on Unix, console input records with
//! virtual-terminal input on Windows) is `orrery_platform::StdinReplies`. When
//! stdin is not a terminal nothing ever arrives, and the probe settles on "no
//! image protocol".

use std::io;
use std::time::Duration;

use crate::detect::ReplySource;

/// Reads the terminal's replies from stdin. Create it after raw mode is on and
/// drop it before the key reader starts: on Windows it switches the console to
/// virtual-terminal input for its lifetime and, on drop, restores the mode and
/// discards whatever reply bytes are left unread.
pub struct StdinReplies(orrery_platform::StdinReplies);

impl StdinReplies {
    #[must_use]
    pub fn new() -> Self {
        Self(orrery_platform::StdinReplies::new())
    }
}

impl Default for StdinReplies {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplySource for StdinReplies {
    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        self.0.read_timeout(buf, timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under a test harness stdin is not a terminal: nothing arrives and the
    /// call returns by its deadline instead of blocking.
    #[test]
    fn a_stdin_that_is_not_a_terminal_answers_nothing_in_time() {
        let mut s = StdinReplies::new();
        let mut buf = [0u8; 16];
        let t = std::time::Instant::now();
        let n = s
            .read_timeout(&mut buf, Duration::from_millis(30))
            .unwrap_or(0);
        assert!(t.elapsed() < Duration::from_secs(2));
        // Not asserting 0: a developer's terminal may be sending bytes. It is
        // enough that the call is bounded.
        assert!(n <= buf.len());
    }
}
