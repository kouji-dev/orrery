//! A Messages API on loopback for the tests that run the real `claude`: it costs nothing and nothing leaves this
//! machine. The desktop app's and the CLI's tests take it by its path.
//!
//! Limits: a body is read by its `content-length`; every other address than `/v1/messages` answers 404.

#![allow(dead_code)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// The key to give the program. The mock says when another one came ([`Mock::keys`]): a developer's own never may.
pub const KEY: &str = "sk-ant-api03-a-dummy-key-of-the-tests";

pub enum Reply {
    Text(&'static str),
    Tool(&'static str, Value),
}

pub struct Mock {
    pub url: String,
    seen: Arc<Mutex<Vec<(bool, Value)>>>,
}

impl Mock {
    /// Answers every request with what `reply` makes of its body.
    pub fn new(reply: fn(&Value) -> Reply) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let kept = Arc::clone(&kept);
                std::thread::spawn(move || answer(stream, reply, &kept));
            }
        });
        Self { url, seen }
    }

    /// The bodies of the requests so far.
    pub fn seen(&self) -> Vec<Value> {
        let seen = self.seen.lock().unwrap();
        seen.iter().map(|(_, body)| body.clone()).collect()
    }

    /// Whether every request came with [`KEY`].
    pub fn keys(&self) -> bool {
        self.seen.lock().unwrap().iter().all(|(ours, _)| *ours)
    }
}

/// The last message of the person in `body`, as JSON text.
pub fn last_user(body: &Value) -> String {
    let all = body["messages"].as_array();
    let last = all.and_then(|m| m.iter().rev().find(|m| m["role"] == "user"));
    last.map(|m| m["content"].to_string()).unwrap_or_default()
}

fn answer(
    stream: TcpStream,
    reply: fn(&Value) -> Reply,
    kept: &Mutex<Vec<(bool, Value)>>,
) -> Option<()> {
    let mut from = BufReader::new(stream.try_clone().ok()?);
    let mut to = stream;
    let (mut head, mut line) = (Vec::new(), String::new());
    while from.read_line(&mut line).ok()? > 2 {
        head.push(std::mem::take(&mut line));
    }
    let header = |name: &str| {
        head.iter().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
        })
    };
    let len = header("content-length").and_then(|v| v.parse().ok());
    let mut body = vec![0; len.unwrap_or(0)];
    from.read_exact(&mut body).ok()?;
    if !head.first()?.starts_with("POST /v1/messages?")
        && !head[0].starts_with("POST /v1/messages ")
    {
        let none = b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
        return to.write_all(none).ok();
    }
    let body: Value = serde_json::from_slice(&body).ok()?;
    let sse = events(&reply(&body));
    let ours = header("x-api-key").as_deref() == Some(KEY);
    kept.lock().unwrap().push((ours, body));
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close";
    write!(to, "{head}\r\ncontent-length: {}\r\n\r\n{sse}", sse.len()).ok()
}

fn events(reply: &Reply) -> String {
    // Each its own id: Claude Code drops a message whose id it has seen.
    static IDS: AtomicUsize = AtomicUsize::new(0);
    let n = IDS.fetch_add(1, Ordering::Relaxed);
    let (id, call) = (format!("msg_mock{n}"), format!("toolu_mock{n}"));
    let (block, delta, stop) = match reply {
        Reply::Text(text) => (
            json!({ "type": "text", "text": "" }),
            json!({ "type": "text_delta", "text": text }),
            "end_turn",
        ),
        Reply::Tool(name, input) => (
            json!({ "type": "tool_use", "id": call, "name": name, "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": input.to_string() }),
            "tool_use",
        ),
    };
    let usage = json!({ "input_tokens": 120, "output_tokens": 1, "cache_read_input_tokens": 30, "cache_creation_input_tokens": 6 });
    [
        ("message_start", json!({ "message": { "id": id, "type": "message", "role": "assistant", "model": "claude-haiku-5-5", "content": [], "stop_reason": null, "usage": usage } })),
        ("content_block_start", json!({ "index": 0, "content_block": block })),
        ("content_block_delta", json!({ "index": 0, "delta": delta })),
        ("content_block_stop", json!({ "index": 0 })),
        ("message_delta", json!({ "delta": { "stop_reason": stop }, "usage": { "output_tokens": 14 } })),
        ("message_stop", json!({})),
    ]
    .into_iter()
    .map(|(name, mut data)| {
        data["type"] = json!(name);
        format!("event: {name}\ndata: {data}\n\n")
    })
    .collect()
}
