//! Where narration goes: stderr, until a client owns the terminal.
//!
//! A line on stderr while a TUI is drawing lands in the middle of its screen
//! and is never cleared (the footer was torn by a renderer's warning). So the
//! moment a client is handed the terminal, logs go to
//! `~/.orrery/logs/orrery.log` instead — or nowhere, if that cannot be opened.
//! Never back over the screen.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::fmt::MakeWriter;

enum Target {
    Stderr,
    File(File),
    Dropped,
}

static TARGET: Mutex<Target> = Mutex::new(Target::Stderr);

/// Install the subscriber. `RUST_LOG` still wins when it is set, because a
/// person debugging one module should not have to discover that `-vv` is the
/// only dial.
pub fn install(verbosity: u8) {
    use tracing_subscriber::EnvFilter;
    let level = match verbosity {
        0 => "warn",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };
    // The rasteriser warns when a dash hides the whole path, which the mark's
    // animations do on purpose (a stroke drawing itself in starts empty).
    let default = format!("{level},tiny_skia=error,usvg=error,resvg=error");
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(Sinks)
        .try_init();
}

/// The terminal now belongs to a client: from here on, logs go to the log file
/// under `~/.orrery/logs/`. Returns its path, or `None` when it could not be
/// opened — logs are then dropped, never drawn over the screen.
pub fn divert() -> Option<PathBuf> {
    let path = orrery_config::layer::user_dir()?
        .join("logs")
        .join("orrery.log");
    divert_to(&path).then_some(path)
}

/// [`divert`] to a given file; `false` when it could not be opened.
pub fn divert_to(path: &Path) -> bool {
    let opened = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| OpenOptions::new().create(true).append(true).open(path));
    let mut target = TARGET
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match opened {
        Ok(file) => {
            *target = Target::File(file);
            true
        }
        Err(_) => {
            *target = Target::Dropped;
            false
        }
    }
}

struct Sinks;

impl<'a> MakeWriter<'a> for Sinks {
    type Writer = Sink;
    fn make_writer(&'a self) -> Sink {
        Sink
    }
}

struct Sink;

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut target = TARGET
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &mut *target {
            Target::Stderr => io::stderr().write(buf),
            Target::File(file) => file.write(buf),
            Target::Dropped => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut target = TARGET
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &mut *target {
            Target::Stderr => io::stderr().flush(),
            Target::File(file) => file.flush(),
            Target::Dropped => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_diverted_logs_go_to_the_file_not_the_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("orrery.log");
        assert!(divert_to(&path));
        Sink.write_all(b"a warning\n").unwrap();
        Sink.flush().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a warning\n");
    }
}
