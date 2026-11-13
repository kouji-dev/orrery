//! What the supervisor talks to an extension through (decision 0066 §3).
//!
//! Messaging only: starting, containing and killing the process is a
//! launcher's job. JSON-RPC over a pipe is the first [`Connection`]; another
//! encoding is another impl, and nothing above this trait changes.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_jsonrpc::{Framing, Handler, Peer, RpcError};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// One live conversation with an extension: requests, notifications,
/// cancellation and its end.
#[async_trait]
pub trait Connection: Send + Sync {
    /// Call the far side. `cancel` belongs to this call alone: when it fires
    /// the far side is told and the call returns [`RpcError::Cancelled`].
    async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError>;

    /// [`call`](Self::call) with `params` serialised already (compact JSON).
    /// Default: parsed back and called; a JSON-RPC peer writes them in as they are.
    async fn call_serialized(
        &self,
        method: &str,
        params: &[u8],
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        let params = serde_json::from_slice(params)
            .map_err(|e| RpcError::internal(format!("params that are not JSON: {e}")))?;
        self.call(method, params, cancel).await
    }

    /// Tell the far side something. No answer, no waiting.
    fn notify(&self, method: &str, params: Value);

    /// Whether the connection is still there.
    fn is_connected(&self) -> bool;

    /// How many calls are waiting for an answer.
    fn in_flight(&self) -> usize;

    /// Resolves when the connection ends; at once if it already has.
    async fn closed(&self);

    /// End it from this side. Every pending call gets [`RpcError::Closed`].
    fn close(&self);

    /// The heartbeat: how long the far side took to answer, or
    /// [`RpcError::TimedOut`] when it did not within `timeout`.
    async fn ping(&self, timeout: Duration) -> Result<Duration, RpcError>;
}

#[async_trait]
impl Connection for Peer {
    async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        Peer::call(self, method, params, cancel).await
    }

    async fn call_serialized(
        &self,
        method: &str,
        params: &[u8],
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        Peer::call_serialized(self, method, params, cancel).await
    }

    fn notify(&self, method: &str, params: Value) {
        Peer::notify(self, method, params);
    }

    fn is_connected(&self) -> bool {
        Peer::is_connected(self)
    }

    fn in_flight(&self) -> usize {
        Peer::in_flight(self)
    }

    async fn closed(&self) {
        Peer::closed(self).await;
    }

    fn close(&self) {
        Peer::close(self);
    }

    async fn ping(&self, timeout: Duration) -> Result<Duration, RpcError> {
        Peer::ping(self, timeout).await
    }
}

/// Two peers joined by an in-memory pipe: the host end first, then the guest
/// end. No process, no pipe name, no node — for tests.
#[must_use]
pub fn in_memory_pair(host: Arc<dyn Handler>, guest: Arc<dyn Handler>) -> (Peer, Peer) {
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    (
        Peer::spawn(ar, aw, Framing::ContentLength, host),
        Peer::spawn(br, bw, Framing::ContentLength, guest),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use async_trait::async_trait;
    use orrery_jsonrpc::{Handler, NoHandler, RpcError};
    use parking_lot::Mutex;
    use serde_json::{Value, json};
    use tokio::sync::Notify;
    use tokio_util::sync::CancellationToken;

    use super::{Connection, in_memory_pair};

    /// Echoes requests and keeps notifications.
    #[derive(Default)]
    struct Echo {
        notes: Mutex<Vec<String>>,
        noted: Notify,
    }

    #[async_trait]
    impl Handler for Echo {
        async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
            Ok(json!({ "method": method, "params": params }))
        }

        async fn notify(&self, method: &str, _params: Value) {
            self.notes.lock().push(method.to_owned());
            self.noted.notify_one();
        }
    }

    /// Driven through `dyn Connection`, the way the supervisor will hold it.
    #[tokio::test]
    async fn a_call_and_a_notification_cross_an_in_memory_connection() {
        let guest = Arc::new(Echo::default());
        let (host, _guest_end) = in_memory_pair(Arc::new(NoHandler), guest.clone());
        let conn: &dyn Connection = &host;

        let reply = conn
            .call("tool/call", json!({ "x": 1 }), &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(reply["method"], "tool/call");
        assert_eq!(reply["params"]["x"], 1);
        assert_eq!(conn.in_flight(), 0);

        conn.notify("config/changed", json!({}));
        tokio::time::timeout(Duration::from_secs(5), guest.noted.notified())
            .await
            .expect("the notification arrives");
        assert_eq!(*guest.notes.lock(), vec!["config/changed".to_owned()]);
    }

    #[tokio::test]
    async fn closed_resolves_when_the_other_end_goes() {
        let (host, guest) = in_memory_pair(Arc::new(NoHandler), Arc::new(NoHandler));
        let conn: &dyn Connection = &host;
        assert!(conn.is_connected());

        guest.close();
        drop(guest);
        tokio::time::timeout(Duration::from_secs(5), conn.closed())
            .await
            .expect("closed resolves");
        assert!(!conn.is_connected());
        let err = conn
            .call("tool/call", json!({}), &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, RpcError::Closed), "{err:?}");
    }
}
