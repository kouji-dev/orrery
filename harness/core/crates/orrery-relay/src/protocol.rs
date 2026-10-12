//! The envelope on a node's one socket to the relay (`/node`).
//!
//! A node carries many clients over one socket, so each client's messages
//! travel in an envelope naming its channel. The body is the client's
//! message exactly as it was sent (a `Hello`, a request, a frame, a reply):
//! the relay never parses a body past the first `Hello`, and changes nothing
//! in one but that `Hello`'s `token` (harness decision 0045).
//!
//! ```text
//! relay → node   {"t":"challenge","nonce":"…"}
//! node  → relay  {"t":"auth","signature":"<base64 ed25519 over orrery-relay:<machine>:<nonce>>"}
//! relay → node   {"t":"welcome","machine_id":"…"}
//! relay → node   {"t":"open","ch":7,"session":"…"}         a client connected
//! both ways      {"t":"data","ch":7,"body":"<the message>"}
//! both ways      {"t":"close","ch":7}                       either side hung up
//! relay → node   {"t":"hint","what":"config"}               fetch /node/config now
//! ```

use serde::{Deserialize, Serialize};

/// Relay to node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToNode {
    /// Prove you hold the key you paired with.
    Challenge {
        /// What to sign, with the machine id ([`crate::challenge_message`]).
        nonce: String,
    },
    /// The node is in; clients may reach it now.
    Welcome {
        /// The machine the node's token names.
        machine_id: String,
    },
    /// A client connected to one of this node's sessions.
    Open {
        /// Its channel.
        ch: u64,
        /// The session its path named, when it named one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    /// One message from a client.
    Data {
        /// Its channel.
        ch: u64,
        /// The message, unchanged.
        body: String,
    },
    /// The client hung up.
    Close {
        /// Its channel.
        ch: u64,
    },
    /// Something changed in the control plane the node should fetch.
    Hint {
        /// What: `config`.
        what: String,
    },
}

/// Node to relay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToRelay {
    /// The answer to the challenge.
    Auth {
        /// base64 (standard) of the Ed25519 signature.
        signature: String,
    },
    /// One message to a client.
    Data {
        /// Its channel.
        ch: u64,
        /// The message, unchanged.
        body: String,
    },
    /// The node is done with a client: refused it, or the session ended.
    Close {
        /// Its channel.
        ch: u64,
    },
}
