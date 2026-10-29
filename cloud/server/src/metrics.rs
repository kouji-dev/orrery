//! Server metrics: `GET /metrics`, Prometheus text format.
//!
//! Counters live in memory, per process (one server is the deployment, like
//! the rate limiter): requests by method, *route template* and status (never
//! a raw path, which can hold a magic-link token), pushes sent and failed,
//! relay hints sent and failed. Gauges are read from the database at each
//! scrape: machines by presence, sessions by state, node commands pending,
//! instances by state.
//!
//! # Who may read it
//!
//! A bearer equal to `CLOUD_METRICS_TOKEN`, or a request straight from
//! loopback (no `X-Forwarded-For` / `Forwarded`: a request Caddy forwarded
//! comes from loopback too, and is refused). Neither: 401 saying how.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use async_trait::async_trait;

use crate::integrations::{PushError, PushSender, PushTarget, RelayHint};

type RequestKey = (String, String, u16);

pub struct Metrics {
    started: Instant,
    requests: Mutex<BTreeMap<RequestKey, u64>>,
    /// Requests refused by a limit: (reason, group or setting).
    refused: Mutex<BTreeMap<(String, String), u64>>,
    pub push_sent: AtomicU64,
    pub push_failed: AtomicU64,
    pub hints_sent: AtomicU64,
    pub hints_failed: AtomicU64,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            requests: Mutex::new(BTreeMap::new()),
            refused: Mutex::new(BTreeMap::new()),
            push_sent: AtomicU64::new(0),
            push_failed: AtomicU64::new(0),
            hints_sent: AtomicU64::new(0),
            hints_failed: AtomicU64::new(0),
        }
    }
}

/// What the database says at scrape time.
#[derive(Default)]
pub struct Gauges {
    pub machines: BTreeMap<&'static str, i64>,
    pub sessions: BTreeMap<String, i64>,
    pub instances: BTreeMap<String, i64>,
    pub commands_pending: i64,
}

impl Metrics {
    /// One request done. `route` is the matched template (or a fixed word).
    pub fn request(&self, method: &str, route: &str, status: u16) {
        let mut m = self.requests.lock().unwrap_or_else(|p| p.into_inner());
        *m.entry((method.to_string(), route.to_string(), status))
            .or_insert(0) += 1;
    }

    /// One request refused by a limit (`rate_limited` by group, `too_large` by setting),
    /// or `dropped` (answered as usual, nothing done: magic links over the per-email bucket).
    pub fn refused(&self, reason: &str, what: &str) {
        let mut m = self.refused.lock().unwrap_or_else(|p| p.into_inner());
        *m.entry((reason.to_string(), what.to_string())).or_insert(0) += 1;
    }

    /// The Prometheus text exposition.
    pub fn render(&self, g: &Gauges) -> String {
        let mut out = String::new();
        let line = |out: &mut String, help: &str, kind: &str, name: &str| {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} {kind}");
        };
        line(
            &mut out,
            "Build of this server.",
            "gauge",
            "orrery_cloud_build_info",
        );
        let _ = writeln!(
            out,
            "orrery_cloud_build_info{{version=\"{}\"}} 1",
            env!("CARGO_PKG_VERSION")
        );
        line(
            &mut out,
            "Seconds since the server started.",
            "gauge",
            "orrery_cloud_uptime_seconds",
        );
        let _ = writeln!(
            out,
            "orrery_cloud_uptime_seconds {}",
            self.started.elapsed().as_secs()
        );
        line(
            &mut out,
            "Requests by method, route template and status.",
            "counter",
            "orrery_cloud_http_requests_total",
        );
        for ((method, route, status), n) in self
            .requests
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
        {
            let _ = writeln!(
                out,
                "orrery_cloud_http_requests_total{{method=\"{}\",route=\"{}\",status=\"{status}\"}} {n}",
                esc(method),
                esc(route)
            );
        }
        line(
            &mut out,
            "Requests refused by a rate or body limit, by reason and limit.",
            "counter",
            "orrery_cloud_limited_total",
        );
        for ((reason, what), n) in self
            .refused
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
        {
            let _ = writeln!(
                out,
                "orrery_cloud_limited_total{{reason=\"{}\",limit=\"{}\"}} {n}",
                esc(reason),
                esc(what)
            );
        }
        line(
            &mut out,
            "Machines by presence.",
            "gauge",
            "orrery_cloud_machines",
        );
        for p in ["online", "needs", "offline"] {
            let n = g.machines.get(p).copied().unwrap_or(0);
            let _ = writeln!(out, "orrery_cloud_machines{{presence=\"{p}\"}} {n}");
        }
        line(
            &mut out,
            "Sessions by state, as nodes report them.",
            "gauge",
            "orrery_cloud_sessions",
        );
        for s in ["running", "waiting", "idle", "done", "failed", "hibernated"] {
            let n = g.sessions.get(s).copied().unwrap_or(0);
            let _ = writeln!(out, "orrery_cloud_sessions{{state=\"{s}\"}} {n}");
        }
        line(
            &mut out,
            "Cloud instances by state.",
            "gauge",
            "orrery_cloud_instances",
        );
        for (s, n) in &g.instances {
            let _ = writeln!(out, "orrery_cloud_instances{{state=\"{}\"}} {n}", esc(s));
        }
        line(
            &mut out,
            "Node commands queued and not yet picked up.",
            "gauge",
            "orrery_cloud_node_commands_pending",
        );
        let _ = writeln!(
            out,
            "orrery_cloud_node_commands_pending {}",
            g.commands_pending
        );
        line(
            &mut out,
            "Web Push deliveries by result.",
            "counter",
            "orrery_cloud_push_total",
        );
        let _ = writeln!(
            out,
            "orrery_cloud_push_total{{result=\"sent\"}} {}\norrery_cloud_push_total{{result=\"failed\"}} {}",
            self.push_sent.load(Ordering::Relaxed),
            self.push_failed.load(Ordering::Relaxed)
        );
        line(
            &mut out,
            "Relay hints (wake a node) by result.",
            "counter",
            "orrery_cloud_relay_hints_total",
        );
        let _ = writeln!(
            out,
            "orrery_cloud_relay_hints_total{{result=\"sent\"}} {}\norrery_cloud_relay_hints_total{{result=\"failed\"}} {}",
            self.hints_sent.load(Ordering::Relaxed),
            self.hints_failed.load(Ordering::Relaxed)
        );
        out
    }
}

/// A label value: `\`, `"` and newlines escaped.
fn esc(v: &str) -> String {
    v.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// Counts what the push sender does.
pub struct CountedPush {
    pub inner: Arc<dyn PushSender>,
    pub metrics: Arc<Metrics>,
}

#[async_trait]
impl PushSender for CountedPush {
    fn public_key(&self) -> Option<String> {
        self.inner.public_key()
    }
    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), PushError> {
        let r = self.inner.send(target, payload).await;
        let c = if r.is_ok() {
            &self.metrics.push_sent
        } else {
            &self.metrics.push_failed
        };
        c.fetch_add(1, Ordering::Relaxed);
        r
    }
}

/// Counts relay hints.
pub struct CountedHint {
    pub inner: Arc<dyn RelayHint>,
    pub metrics: Arc<Metrics>,
}

#[async_trait]
impl RelayHint for CountedHint {
    async fn hint(&self, machine_id: &str, what: &str) -> Result<(), String> {
        let r = self.inner.hint(machine_id, what).await;
        let c = if r.is_ok() {
            &self.metrics.hints_sent
        } else {
            &self.metrics.hints_failed
        };
        c.fetch_add(1, Ordering::Relaxed);
        r
    }

    async fn revoke(&self, target: &crate::integrations::RevokeTarget) -> Result<(), String> {
        self.inner.revoke(target).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_format_has_types_and_escaped_labels() {
        let m = Metrics::default();
        m.request("GET", "/api/v1/machines/:id", 200);
        m.request("GET", "/api/v1/machines/:id", 200);
        m.request("GET", "we\"ird", 404);
        let text = m.render(&Gauges::default());
        assert!(text.contains("# TYPE orrery_cloud_http_requests_total counter"));
        assert!(text.contains(
            "orrery_cloud_http_requests_total{method=\"GET\",route=\"/api/v1/machines/:id\",status=\"200\"} 2"
        ));
        assert!(text.contains("route=\"we\\\"ird\""));
        assert!(text.contains("orrery_cloud_sessions{state=\"running\"} 0"));
    }
}
