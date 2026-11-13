//! A conversation sent as a chain of requests, each the one before plus what
//! was added since: what lets a provider in its own process be sent only the
//! new messages.
//!
//! The kernel knows it, from the rows it appended; a provider reads it with
//! [`Continuation::current`] while its `stream` is called. Nothing else
//! changes: a provider that ignores it is sent, and sees, every message.

/// Where a request stands in its chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Continuation {
    /// Names the chain. A new one starts at every request that is not the one
    /// before plus messages (a compaction, an edit, a new turn), so two chains
    /// never share a key.
    pub key: String,
    /// How many leading messages are the previous request's in this chain,
    /// exactly as it sent them; `None` on the chain's first request.
    pub base: Option<usize>,
}

impl Continuation {
    /// The continuation of the request being streamed, when the kernel set one.
    #[must_use]
    pub fn current() -> Option<Self> {
        CONTINUATION.try_with(Clone::clone).ok()
    }
}

tokio::task_local! {
    /// The continuation of the request a pass streams: scoped around the call
    /// to `Provider::stream` by the kernel.
    pub static CONTINUATION: Continuation;
}
