//! The real terminal's input as a [`ReplySource`]: raw bytes from stdin with a
//! deadline, so the probe can read the terminal's answers before the client
//! starts reading keys. Windows (console input records with virtual-terminal
//! input on) and Unix (`poll` + `read` on fd 0). When stdin is not a terminal
//! nothing ever arrives, and the probe settles on "no image protocol".

use std::io;
use std::time::Duration;

use crate::detect::ReplySource;

/// Reads the terminal's replies from stdin. Create it after raw mode is on and
/// drop it before the key reader starts: on Windows it switches the console to
/// virtual-terminal input for its lifetime and, on drop, restores the mode and
/// discards whatever reply bytes are left unread.
pub struct StdinReplies {
    #[cfg(windows)]
    saved: Option<u32>,
}

#[cfg(unix)]
impl StdinReplies {
    #[must_use]
    pub fn new() -> Self {
        Self {}
    }
}

#[cfg(unix)]
impl ReplySource for StdinReplies {
    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        let mut fd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: `fd` is a valid pollfd and the count is 1.
        let ready = unsafe { libc::poll(&mut fd, 1, ms) };
        if ready < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted {
                Ok(0)
            } else {
                Err(e)
            };
        }
        if ready == 0 || fd.revents & libc::POLLIN == 0 {
            return Ok(0);
        }
        // SAFETY: `buf` is valid for `buf.len()` bytes.
        let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }
}

#[cfg(unix)]
impl Default for StdinReplies {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_INPUT, FlushConsoleInputBuffer, GetConsoleMode, GetStdHandle,
        INPUT_RECORD, KEY_EVENT, ReadConsoleInputW, STD_INPUT_HANDLE, SetConsoleMode,
    };
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    pub fn handle() -> Option<HANDLE> {
        // SAFETY: plain query.
        let h = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(h)
    }

    /// Switch to virtual-terminal input; the previous mode, or `None` when
    /// stdin is not a console.
    pub fn enter() -> Option<u32> {
        let h = handle()?;
        let mut mode = 0u32;
        // SAFETY: `mode` is a valid out pointer.
        if unsafe { GetConsoleMode(h, &mut mode) } == 0 {
            return None;
        }
        // SAFETY: plain call.
        unsafe { SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_INPUT) };
        Some(mode)
    }

    pub fn leave(mode: u32) {
        if let Some(h) = handle() {
            // SAFETY: plain calls.
            unsafe {
                FlushConsoleInputBuffer(h);
                SetConsoleMode(h, mode);
            }
        }
    }

    /// Wait up to `ms`, then take the characters of the key records waiting.
    pub fn read(buf: &mut [u8], ms: u32) -> usize {
        let Some(h) = handle() else { return 0 };
        // SAFETY: plain wait.
        if unsafe { WaitForSingleObject(h, ms) } != WAIT_OBJECT_0 {
            return 0;
        }
        // SAFETY: an all-zero INPUT_RECORD is a valid value.
        let mut recs: [INPUT_RECORD; 64] = unsafe { std::mem::zeroed() };
        let mut got = 0u32;
        // SAFETY: `recs` holds 64 records and `got` is a valid out pointer. The
        // wait said input is there, so this does not block.
        if unsafe { ReadConsoleInputW(h, recs.as_mut_ptr(), 64, &mut got) } == 0 {
            return 0;
        }
        let mut text = String::new();
        for r in &recs[..got as usize] {
            if u32::from(r.EventType) == KEY_EVENT {
                // SAFETY: EventType says the union holds a key event.
                let k = unsafe { r.Event.KeyEvent };
                // SAFETY: the character is a plain u16 in the union.
                let c = unsafe { k.uChar.UnicodeChar };
                if k.bKeyDown != 0 && c != 0 {
                    text.extend(char::from_u32(u32::from(c)));
                }
            }
        }
        let n = text.len().min(buf.len());
        buf[..n].copy_from_slice(&text.as_bytes()[..n]);
        n
    }
}

#[cfg(windows)]
impl StdinReplies {
    #[must_use]
    pub fn new() -> Self {
        Self {
            saved: win::enter(),
        }
    }
}

#[cfg(windows)]
impl Default for StdinReplies {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl Drop for StdinReplies {
    fn drop(&mut self) {
        if let Some(mode) = self.saved.take() {
            win::leave(mode);
        }
    }
}

#[cfg(windows)]
impl ReplySource for StdinReplies {
    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        if self.saved.is_none() {
            return Ok(0);
        }
        // The wait wakes for every console event (focus, resize), most of which
        // carry no character: keep waiting until bytes come or time is up.
        let end = std::time::Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Ok(0);
            }
            let n = win::read(buf, u32::try_from(left.as_millis()).unwrap_or(u32::MAX));
            if n > 0 {
                return Ok(n);
            }
        }
    }
}

#[cfg(not(any(unix, windows)))]
impl StdinReplies {
    #[must_use]
    pub fn new() -> Self {
        Self {}
    }
}

#[cfg(not(any(unix, windows)))]
impl ReplySource for StdinReplies {
    fn read_timeout(&mut self, _: &mut [u8], _: Duration) -> io::Result<usize> {
        Ok(0)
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
