//! One connection to a node, as JSON texts: a WebSocket, or the stdin and stdout of a program that carries the same
//! protocol a line each (`ssh <address> orrery node --stdio`).
//!
//! It names no session, so the node may put it on its first one: that session's AG-UI frames are dropped here. What is
//! left, replies and `terminal.*` frames, comes in one bounded channel in the order the node sent it: a reader that is
//! slow makes the node wait, and the node then sends a new screen in place of what waited (`terminal.resync`).

use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::stream::BoxStream;
use futures_util::{SinkExt as _, StreamExt as _};
use orrery_proto::terminal::{TERMINAL_PREFIX, TerminalFrame};
use orrery_transport::TransportError;
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe::HelloAck;
use orrery_transport::listener::ws::{self, REPLY_WAIT};
use orrery_transport::reply::Reply;
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::mpsc;

/// Frames and replies that wait to be read.
const INBOX: usize = 256;
/// Requests that wait to be sent.
const OUTBOX: usize = 64;
/// The longest line a program may send.
const LINE_MAX: u64 = 64 * 1024 * 1024;
/// An SSH connection, and a node that starts there first.
const CHILD_WAIT: Duration = Duration::from_secs(60);

/// What carries the texts.
pub enum Carrier {
    Socket { url: String, token: Option<String> },
    Child(std::process::Command),
}

/// Why there is no answer.
#[derive(Debug)]
pub enum NoAnswer {
    /// The node said no, in words that say what to do.
    Refused(String),
    /// It was not reached, or the connection went.
    Lost(String),
}

/// What the node sent.
#[derive(Debug)]
pub enum Incoming {
    /// A frame to the subscription `sub`.
    Frame { sub: u64, frame: TerminalFrame },
    /// The answer to the request `id`.
    Reply {
        id: String,
        answer: Result<Value, String>,
    },
}

pub struct Line {
    pub out: mpsc::Sender<String>,
    pub inbox: mpsc::Receiver<Incoming>,
    asked: u64,
    /// The last line the program wrote on stderr.
    said: Arc<Mutex<String>>,
    /// Ended with the line.
    _child: Option<tokio::process::Child>,
}

impl Line {
    /// Connect and say hello.
    pub async fn open(carrier: Carrier) -> Result<Self, NoAnswer> {
        let (out, requests) = mpsc::channel::<String>(OUTBOX);
        let said = Arc::new(Mutex::new(String::new()));
        let wait = match carrier {
            Carrier::Socket { .. } => REPLY_WAIT,
            Carrier::Child(_) => CHILD_WAIT,
        };
        let hello =
            serde_json::to_string(&Hello::default()).map_err(|e| NoAnswer::Lost(e.to_string()))?;
        let opening = async {
            let (mut texts, child) = match carrier {
                Carrier::Socket { url, token } => {
                    (socket(&url, token.as_deref(), requests).await?, None)
                }
                Carrier::Child(command) => {
                    let (texts, child) = program(command, requests, &said)?;
                    (texts, Some(child))
                }
            };
            let _ = out.send(hello).await;
            loop {
                let Some(text) = texts.next().await else {
                    return Err(NoAnswer::Lost(lost(&said)));
                };
                // A login shell may greet before the node speaks.
                let Ok(ack) = serde_json::from_str::<HelloAck>(&text) else {
                    continue;
                };
                return match ack.refused {
                    Some(why) => Err(NoAnswer::Refused(why)),
                    None => Ok((texts, child)),
                };
            }
        };
        let (mut texts, child) =
            tokio::time::timeout(wait, opening)
                .await
                .unwrap_or_else(|_| {
                    let why = format!("no answer within {} s", wait.as_secs());
                    Err(NoAnswer::Lost(why))
                })?;
        let (tx, inbox) = mpsc::channel(INBOX);
        tokio::spawn(async move {
            while let Some(text) = texts.next().await {
                if let Some(read) = incoming(&text)
                    && tx.send(read).await.is_err()
                {
                    return;
                }
            }
        });
        Ok(Self {
            out,
            inbox,
            asked: 0,
            said,
            _child: child,
        })
    }

    /// An id for the next request.
    pub fn id(&mut self) -> String {
        self.asked += 1;
        format!("attach-{}", self.asked)
    }

    /// Send `request` and wait for its answer. Frames that come before it are dropped: only for a line that streams
    /// no terminal yet.
    pub async fn ask(&mut self, mut request: Value) -> Result<Value, NoAnswer> {
        let wanted = self.id();
        request["id"] = wanted.as_str().into();
        if self.out.send(request.to_string()).await.is_err() {
            return Err(NoAnswer::Lost(self.lost()));
        }
        let answer = async {
            while let Some(read) = self.inbox.recv().await {
                if let Incoming::Reply { id, answer } = read
                    && id == wanted
                {
                    return Some(answer);
                }
            }
            None
        };
        match tokio::time::timeout(REPLY_WAIT, answer).await {
            Ok(Some(answer)) => answer.map_err(NoAnswer::Refused),
            Ok(None) => Err(NoAnswer::Lost(self.lost())),
            Err(_) => Err(NoAnswer::Lost(format!(
                "no answer within {} s",
                REPLY_WAIT.as_secs()
            ))),
        }
    }

    /// Why the connection went.
    pub fn lost(&self) -> String {
        lost(&self.said)
    }
}

fn lost(said: &Mutex<String>) -> String {
    let said = said.lock().expect("stderr").clone();
    if said.is_empty() {
        "the connection closed".to_owned()
    } else {
        said
    }
}

/// A text as what the loop reads; `None` for the AG-UI frames and what is not read.
fn incoming(text: &str) -> Option<Incoming> {
    let value: Value = serde_json::from_str(text).ok()?;
    let t = value.get("t")?.as_str()?;
    if t.starts_with(TERMINAL_PREFIX) {
        let sub = value.get("sub")?.as_u64()?;
        let frame = serde_json::from_value(value).ok()?;
        return Some(Incoming::Frame { sub, frame });
    }
    let reply: Reply = serde_json::from_value(value).ok()?;
    Some(Incoming::Reply {
        id: reply.req_id?,
        answer: if reply.ok {
            Ok(reply.value.unwrap_or_default())
        } else {
            Err(reply.error.unwrap_or_else(|| "refused".to_owned()))
        },
    })
}

async fn socket(
    url: &str,
    token: Option<&str>,
    mut requests: mpsc::Receiver<String>,
) -> Result<BoxStream<'static, String>, NoAnswer> {
    let socket = ws::open(url, token).await.map_err(|e| match e {
        TransportError::Refused(why) => NoAnswer::Refused(why),
        e => NoAnswer::Lost(e.to_string()),
    })?;
    let (mut sink, stream) = socket.split();
    tokio::spawn(async move {
        while let Some(text) = requests.recv().await {
            if sink.send(text.into()).await.is_err() {
                return;
            }
        }
        let _ = sink.close().await;
    });
    Ok(stream
        .take_while(|m| std::future::ready(m.as_ref().is_ok_and(|m| !m.is_close())))
        .filter_map(|m| {
            let text = m.ok().filter(|m| m.is_text() || m.is_binary());
            std::future::ready(text.and_then(|m| Some(m.into_text().ok()?.to_string())))
        })
        .boxed())
}

fn program(
    command: std::process::Command,
    mut requests: mpsc::Receiver<String>,
    said: &Arc<Mutex<String>>,
) -> Result<(BoxStream<'static, String>, tokio::process::Child), NoAnswer> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = tokio::process::Command::from(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            NoAnswer::Lost(format!(
                "`{name}` could not be started ({e}): install the OpenSSH client, then try again"
            ))
        })?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(NoAnswer::Lost(format!("`{name}` started with no pipes")));
    };
    tokio::spawn(async move {
        while let Some(mut text) = requests.recv().await {
            text.push('\n');
            if stdin.write_all(text.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                return;
            }
        }
    });
    let said = Arc::clone(said);
    let (heard, mut done) = mpsc::channel::<()>(1);
    tokio::spawn(async move {
        let mut lines = lines(tokio::io::BufReader::new(stderr));
        while let Some(line) = lines.next().await {
            if let Some(line) = orrery_proto::terminal::plain_line(&line, 300) {
                *said.lock().expect("stderr") = line;
            }
        }
        drop(heard);
    });
    // The program's last words come before its end is told, not after.
    let end = futures_util::stream::once(async move {
        let _ = tokio::time::timeout(Duration::from_secs(1), done.recv()).await;
    });
    let texts = lines(tokio::io::BufReader::new(stdout))
        .chain(end.filter_map(|()| std::future::ready(None::<String>)))
        .boxed();
    Ok((texts, child))
}

/// Each line of `from`, until it ends or one is longer than [`LINE_MAX`].
fn lines(from: impl AsyncBufRead + Unpin + Send + 'static) -> BoxStream<'static, String> {
    futures_util::stream::unfold(from, |mut from| async move {
        let mut line = Vec::new();
        let read = (&mut from)
            .take(LINE_MAX)
            .read_until(b'\n', &mut line)
            .await;
        match read {
            Ok(n) if n > 0 && line.last() == Some(&b'\n') => {
                Some((String::from_utf8_lossy(&line).into_owned(), from))
            }
            _ => None,
        }
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_replies_and_terminal_frames_are_read() {
        let agui = r#"{"seq":4,"type":"RUN_STARTED","threadId":"t","runId":"r"}"#;
        for dropped in [agui, "Welcome to box", "{}", r#"{"t":"view.event"}"#] {
            assert!(incoming(dropped).is_none(), "{dropped}");
        }
        let frame = incoming(
            r#"{"t":"terminal.output","terminal":"t-01","sub":7,"seq":42,"data":"aGk="}"#,
        );
        assert!(matches!(
            frame,
            Some(Incoming::Frame {
                sub: 7,
                frame: TerminalFrame::Output { seq: 42, .. }
            })
        ));
        let refused = incoming(r#"{"t":"reply","reqId":"attach-1","ok":false,"error":"no"}"#);
        assert!(matches!(
            refused,
            Some(Incoming::Reply { id, answer: Err(why) }) if id == "attach-1" && why == "no"
        ));
    }
}
