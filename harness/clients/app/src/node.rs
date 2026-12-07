//! The connection to this machine's node (decision 0145, plan 53 wire): the
//! node's WebSocket, a `Hello` in and a `HelloAck` out as `orrery attach`
//! speaks, then one JSON object per message both ways. Replies (`t: reply`)
//! answer requests by id; every other message (`terminal.output`,
//! `terminal.exit`, `view.changed`, AG-UI frames) goes to the listener.
//!
//! Another machine's node speaks the same wire over `ssh <host> orrery node
//! --stdio` ([`Node::lines`], `machines.rs`): one JSON object per line.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader},
    sync::{mpsc, oneshot},
};
use tokio_tungstenite::tungstenite::Message;

/// What a request got back when it was not carried out: the reply as the
/// node wrote it (`error`, `refused: { why, fix }`, `code`).
pub type Refusal = Value;

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>;
/// Everything that is not a reply, as it arrived.
pub type Listener = Arc<dyn Fn(Value) + Send + Sync>;

/// A connected node. Cheap to clone.
#[derive(Clone)]
pub struct Node {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
    next: Arc<AtomicU64>,
}

impl Node {
    /// Connect to `url` (`ws://host:port/ws`), say hello, and hand every
    /// non-reply message to `listen`.
    ///
    /// # Errors
    ///
    /// The node refused the client or could not be reached, in words that say
    /// what to do.
    pub async fn connect(url: &str, token: Option<&str>, listen: Listener) -> Result<Self, String> {
        let socket = orrery_transport::listener::ws::open(url, token)
            .await
            .map_err(|e| {
                format!("could not reach the node at {url} ({e}): start it with `orrery node up`")
            })?;
        let (mut sink, mut stream) = socket.split();
        let hello = orrery_transport::frame::Hello {
            client: Some("orrery-app".to_owned()),
            token: token.map(str::to_owned),
            ..Default::default()
        };
        let hello = serde_json::to_string(&hello).map_err(|e| e.to_string())?;
        sink.send(Message::Text(hello))
            .await
            .map_err(|e| e.to_string())?;
        let ack = loop {
            match stream.next().await {
                Some(Ok(Message::Text(text))) => break text,
                Some(Ok(Message::Binary(bytes))) => {
                    break String::from_utf8_lossy(&bytes).into_owned();
                }
                Some(Ok(Message::Close(_))) | None => {
                    return Err("the node closed the connection before answering: is it the same version as this app? `orrery node status`".into());
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(format!("the node's connection failed: {e}")),
            }
        };
        let ack: orrery_transport::listener::pipe::HelloAck = serde_json::from_str(&ack)
            .map_err(|e| format!("the node answered something else than a HelloAck ({e})"))?;
        if let Some(why) = ack.refused {
            return Err(why);
        }
        // The socket's text, as lines on the shared path below.
        let (in_tx, in_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(message) = stream.next().await {
                let text = match message {
                    Ok(Message::Text(text)) => text,
                    Ok(Message::Binary(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
                    Ok(Message::Close(_)) | Err(_) => break,
                    Ok(_) => continue,
                };
                if in_tx.send(text).is_err() {
                    break;
                }
            }
        });
        let (out, mut rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(text) = rx.recv().await {
                if sink.send(Message::Text(text)).await.is_err() {
                    return;
                }
            }
            let _ = sink.send(Message::Close(None)).await;
        });
        Ok(Self::over(in_rx, out, listen))
    }

    /// The same wire over a pair of byte streams, one JSON object per line
    /// (`orrery node --stdio`, decision 0146 §5): a `Hello` out, the
    /// `HelloAck` in, then requests and frames as on the WebSocket.
    ///
    /// # Errors
    ///
    /// The other side closed before its `HelloAck`, or refused the client.
    pub async fn lines<R, W>(reader: R, mut writer: W, listen: Listener) -> Result<Self, String>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let hello = orrery_transport::frame::Hello {
            client: Some("orrery-app".to_owned()),
            ..Default::default()
        };
        let mut hello = serde_json::to_string(&hello).map_err(|e| e.to_string())?;
        hello.push('\n');
        writer
            .write_all(hello.as_bytes())
            .await
            .map_err(|e| format!("could not write to the connection: {e}"))?;
        writer.flush().await.map_err(|e| e.to_string())?;
        let mut lines = BufReader::new(reader).lines();
        let ack = loop {
            match lines.next_line().await {
                Ok(Some(line)) if line.trim().is_empty() => {}
                Ok(Some(line)) => break line,
                Ok(None) | Err(_) => {
                    return Err("the connection closed before the node answered".into());
                }
            }
        };
        let ack: orrery_transport::listener::pipe::HelloAck =
            serde_json::from_str(&ack).map_err(|e| {
                format!(
                    "the other side answered something else than a HelloAck ({e}): `{}`",
                    ack.chars().take(200).collect::<String>()
                )
            })?;
        if let Some(why) = ack.refused {
            return Err(why);
        }
        let (in_tx, in_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                if !line.trim().is_empty() && in_tx.send(line).is_err() {
                    break;
                }
            }
        });
        let (out, mut rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(mut text) = rx.recv().await {
                text.push('\n');
                if writer.write_all(text.as_bytes()).await.is_err() || writer.flush().await.is_err()
                {
                    return;
                }
            }
        });
        Ok(Self::over(in_rx, out, listen))
    }

    /// Replies to their requests, everything else to `listen`, whatever
    /// carries the messages; `node.lost` once they stop.
    fn over(
        mut incoming: mpsc::UnboundedReceiver<String>,
        out: mpsc::UnboundedSender<String>,
        listen: Listener,
    ) -> Self {
        let pending: Pending = Arc::default();
        let replies = Arc::clone(&pending);
        tokio::spawn(async move {
            while let Some(text) = incoming.recv().await {
                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if value["t"] == "reply" {
                    let id = value["reqId"]
                        .as_str()
                        .or_else(|| value["id"].as_str())
                        .unwrap_or_default();
                    if let Some(waiter) = replies.lock().expect("pending").remove(id) {
                        let _ = waiter.send(value);
                    }
                } else {
                    listen(value);
                }
            }
            // Everybody still waiting hears that the node went.
            replies.lock().expect("pending").clear();
            listen(json!({ "t": "node.lost" }));
        });
        Self {
            out,
            pending,
            next: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Send `request` and wait for nothing: what is typed. The node answers one connection's requests in the
    /// order sent, so keys stay in order; its reply (and a refusal, an exited terminal's) is dropped. Waiting for
    /// each reply before the next key held a burst back by a round trip a key.
    pub fn post(&self, request: &Value) {
        let _ = self.out.send(request.to_string());
    }

    /// Send `request` (an object with `t`; its `id` is set here) and wait for
    /// its reply: the reply's `value`, or the whole reply when it was not
    /// carried out.
    ///
    /// # Errors
    ///
    /// The reply (`ok: false`), or a made-up one when the node went.
    pub async fn request(&self, mut request: Value) -> Result<Value, Refusal> {
        let id = format!("app-{}", self.next.fetch_add(1, Ordering::Relaxed));
        if let Some(o) = request.as_object_mut() {
            o.insert("id".into(), Value::String(id.clone()));
        } else {
            return Err(json!({ "error": "a request is a JSON object with `t`" }));
        }
        let (tx, rx) = oneshot::channel();
        self.pending.lock().expect("pending").insert(id.clone(), tx);
        if self.out.send(request.to_string()).is_err() {
            self.pending.lock().expect("pending").remove(&id);
            return Err(lost());
        }
        let reply = match tokio::time::timeout(Duration::from_secs(30), rx).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => return Err(lost()),
            Err(_) => {
                self.pending.lock().expect("pending").remove(&id);
                return Err(
                    json!({ "error": "the node did not answer within 30 s: `orrery node status` says whether it runs" }),
                );
            }
        };
        if reply["ok"] == true {
            Ok(reply.get("value").cloned().unwrap_or(Value::Null))
        } else {
            Err(reply)
        }
    }
}

fn lost() -> Value {
    json!({ "error": "not connected: the node went away; start it again with `orrery node up`" })
}

/// This machine's node, reached as the app starts: `--node` as given, else the one `node.json` records, started
/// when none runs or the recorded one is gone. `step` hears each step as it begins (`service`, `starting` only when
/// a node is started, `connecting`): the desktop's boot screen shows them.
///
/// # Errors
///
/// No node could be found, started or reached, or it refused the client, in its own words with what to do.
pub async fn reach(
    given: Option<&str>,
    token: Option<&str>,
    listen: Listener,
    step: impl Fn(&str),
) -> Result<Node, String> {
    step("service");
    let url = match given {
        Some(given) => ws_url(given)?,
        None => {
            let dir = orrery_config::layer::user_dir()
                .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
                .join("node");
            match recorded(&dir) {
                Some(url) => url,
                None => {
                    step("starting");
                    start(None).await?
                }
            }
        }
    };
    step("connecting");
    match Node::connect(&url, token, Arc::clone(&listen)).await {
        // The record of a node that is gone (the computer restarted, the node crashed): start one.
        Err(why) if given.is_none() => {
            step("starting");
            match start(Some(&url)).await {
                Ok(url) => {
                    crate::log::info("node", &format!("started a node at {url}"));
                    step("connecting");
                    Node::connect(&url, token, listen).await
                }
                // Nothing new was recorded: the node is there and refused us, so its own words stand.
                Err(_) => Err(why),
            }
        }
        other => other.inspect(|_| crate::log::info("node", &format!("connected to {url}"))),
    }
}

/// The node's WebSocket for this machine: `--node` as given, else the one
/// `<home>/node/node.json` names, starting the node first when none runs
/// (as `orrery attach` reaches it, decision 0146).
///
/// # Errors
///
/// No node could be found or started, with the command that fixes it.
pub async fn address(given: Option<&str>) -> Result<String, String> {
    if let Some(given) = given {
        return ws_url(given);
    }
    let dir = orrery_config::layer::user_dir()
        .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
        .join("node");
    if let Some(url) = recorded(&dir) {
        return Ok(url);
    }
    start(None).await
}

/// Starts this machine's node (`orrery node up`) and waits for the address it records. `stale` is an address
/// that answered nothing (the record of a node that is gone): only another one is taken.
///
/// # Errors
///
/// No node could be started, with the command that fixes it.
pub async fn start(stale: Option<&str>) -> Result<String, String> {
    let dir = orrery_config::layer::user_dir()
        .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
        .join("node");
    let orrery = harness_bin();
    let mut up = tokio::process::Command::new(&orrery);
    up.args(["node", "up"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // No console window flashes up over the app (window mode) while it runs.
    #[cfg(windows)]
    up.creation_flags(0x0800_0000);
    if let Err(e) = up.status().await {
        return Err(format!(
            "no node runs and `{}` could not start one ({e}): run `orrery node up`, or pass `--node <url>`",
            orrery.display()
        ));
    }
    for _ in 0..50 {
        if let Some(url) = recorded(&dir).filter(|url| Some(url.as_str()) != stale) {
            return Ok(url);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Err("the node did not start within 10 s: `orrery node status` says why".into())
}

/// The `http` a node's `node.json` records, as its WebSocket.
fn recorded(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("node.json")).ok()?;
    let file: Value = serde_json::from_str(&text).ok()?;
    ws_url(file["http"].as_str()?).ok()
}

/// `http://a:1` -> `ws://a:1/ws`; a `ws://` URL is kept as given.
fn ws_url(given: &str) -> Result<String, String> {
    let (scheme, rest) = given.split_once("://").ok_or_else(|| {
        format!("`{given}` is not a node address: `http://127.0.0.1:<port>` or `ws://…/ws`")
    })?;
    let scheme = match scheme {
        "http" | "ws" => "ws",
        "https" | "wss" => "wss",
        other => {
            return Err(format!(
                "`{other}://` is not a node address: use http(s):// or ws(s)://"
            ));
        }
    };
    let rest = rest.trim_end_matches('/');
    Ok(if rest.contains('/') {
        format!("{scheme}://{rest}")
    } else {
        format!("{scheme}://{rest}/ws")
    })
}

/// The harness: `ORRERY_HARNESS_BIN` (what `orrery --ade` passes), else
/// `orrery` beside this binary, else the one on `PATH`.
pub fn harness_bin() -> PathBuf {
    if let Some(bin) = std::env::var_os("ORRERY_HARNESS_BIN").filter(|b| !b.is_empty()) {
        return PathBuf::from(bin);
    }
    let name = if cfg!(windows) {
        "orrery.exe"
    } else {
        "orrery"
    };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(name)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("orrery"))
}

#[cfg(test)]
mod tests {
    use super::ws_url;

    #[test]
    fn a_node_address_becomes_its_websocket() {
        assert_eq!(
            ws_url("http://127.0.0.1:7400").unwrap(),
            "ws://127.0.0.1:7400/ws"
        );
        assert_eq!(ws_url("https://box:1/").unwrap(), "wss://box:1/ws");
        assert_eq!(ws_url("ws://a:2/ws").unwrap(), "ws://a:2/ws");
        assert!(ws_url("pipe:x").is_err());
        assert!(ws_url("ftp://x").is_err());
    }

    /// A fake node on the other end of a pipe, as `orrery node --stdio` is:
    /// the hello first, a reply by `reqId`, a frame, then it hangs up.
    #[tokio::test]
    async fn the_wire_over_lines_says_hello_first_and_hears_replies_by_req_id() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

        let (app_side, node_side) = tokio::io::duplex(4096);
        let (app_r, app_w) = tokio::io::split(app_side);
        let (node_r, mut node_w) = tokio::io::split(node_side);
        let fake = tokio::spawn(async move {
            let mut lines = BufReader::new(node_r).lines();
            let hello: serde_json::Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(hello["client"], "orrery-app");
            node_w
                .write_all(b"{\"format\":\"json\",\"protocol\":\"1.0\"}\n")
                .await
                .unwrap();
            let ask: serde_json::Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(ask["t"], "terminal.list");
            let reply = serde_json::json!({ "t": "reply", "reqId": ask["id"], "ok": true, "value": { "terminals": [] } });
            node_w
                .write_all(
                    format!(
                        "{{\"t\":\"terminal.exit\",\"terminal\":\"t-01\",\"code\":0}}\n{reply}\n"
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            // Hanging up is the connection lost.
        });
        let heard = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&heard);
        let node = super::Node::lines(
            app_r,
            app_w,
            Arc::new(move |f| {
                log.lock()
                    .unwrap()
                    .push(f["t"].as_str().unwrap_or("").to_owned())
            }),
        )
        .await
        .unwrap();
        let value = node
            .request(serde_json::json!({ "t": "terminal.list" }))
            .await
            .unwrap();
        assert_eq!(value, serde_json::json!({ "terminals": [] }));
        fake.await.unwrap();
        for _ in 0..50 {
            if heard.lock().unwrap().iter().any(|t| t == "node.lost") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(*heard.lock().unwrap(), ["terminal.exit", "node.lost"]);
    }
}
