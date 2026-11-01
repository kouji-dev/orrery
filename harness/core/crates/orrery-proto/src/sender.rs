//! Who sent a request (harness decision 0058).
//!
//! Every connection gets a [`ConnId`] when it is let in, and every control
//! request is handled with the [`Sender`] of the connection that carried it:
//! the name its `Hello` gave, the elements it draws, the grants it holds and,
//! through the relay, the account's user. A flow's question carries the
//! [`Requester`] that asked for it, so a client tells its own question from
//! somebody else's.

use serde::{Deserialize, Serialize};

/// One connection to a node, numbered when it was let in.
///
/// `0` is the in-process client (bare `orrery`'s own screen, `run -p`);
/// `1` is every `POST /control` that names no subscription. Wire
/// connections count from `2`.
#[derive(
    Copy,
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct ConnId(pub u64);

impl ConnId {
    /// The in-process client: the kernel's own screen, `run -p`.
    pub const LOCAL: Self = Self(0);
    /// A `POST /control` that names no `GET /events` subscription.
    pub const ANONYMOUS: Self = Self(1);
    /// The first number a wire connection gets.
    pub const FIRST: u64 = 2;
}

impl std::fmt::Display for ConnId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The element a client must draw, and the grant it must hold, to answer a
/// consent prompt (decision 0041 §2).
pub const CONSENT: &str = "consent";

/// Who sent one control request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Sender {
    /// The connection it came on.
    pub conn: ConnId,
    /// What the client calls itself (its `Hello`'s `client`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// The element ids it draws.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draws: Vec<String>,
    /// The client grants it holds (`draw`, `consent`, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grants: Vec<String>,
    /// The account's user, when the relay carried it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The account, when the relay carried it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Sender {
    /// The in-process client: linked code, which draws consent and holds
    /// the grant (the client host has already checked a linked renderer).
    #[must_use]
    pub fn local() -> Self {
        Self {
            conn: ConnId::LOCAL,
            client: Some("orrery".to_owned()),
            draws: vec![CONSENT.to_owned()],
            grants: vec!["draw".to_owned(), CONSENT.to_owned()],
            user: None,
            account: None,
        }
    }

    /// A request that names no connection: it draws nothing and holds no
    /// grant.
    #[must_use]
    pub fn anonymous() -> Self {
        Self {
            conn: ConnId::ANONYMOUS,
            ..Self::default()
        }
    }

    /// What a flow's question says about who asked.
    #[must_use]
    pub fn requester(&self) -> Requester {
        Requester {
            conn: self.conn,
            client: self.client.clone(),
        }
    }

    /// Whether this sender may answer consent: it draws the `consent`
    /// element **and** holds the `consent` grant. The refusal names both.
    ///
    /// # Errors
    ///
    /// The sentence saying what it lacks and what answering needs.
    pub fn may_answer_consent(&self) -> Result<(), String> {
        let draws = self.draws.iter().any(|d| d == CONSENT);
        let holds = self.grants.iter().any(|g| g == CONSENT);
        if draws && holds {
            return Ok(());
        }
        let name = self.client.as_deref().unwrap_or("this client");
        let lacks = match (draws, holds) {
            (false, false) => "draws no `consent` element and holds no `consent` grant",
            (false, true) => "draws no `consent` element",
            _ => "does not hold the `consent` grant",
        };
        Err(format!(
            "{name} {lacks}: answering consent needs both — draw the `consent` element (declare it in the Hello's `draws`) and hold the `consent` grant (`[grants] client`, not refused by a managed layer)"
        ))
    }

    /// The sender a forwarding connection (the node's bridge to a container)
    /// names: who it is, as said, but never more than the connection itself
    /// may — draws and grants are the two's intersection.
    #[must_use]
    pub fn forwarded(&self, named: Sender) -> Sender {
        let keep = |mine: &[String], theirs: Vec<String>| {
            theirs
                .into_iter()
                .filter(|x| mine.contains(x))
                .collect::<Vec<_>>()
        };
        Sender {
            draws: keep(&self.draws, named.draws),
            grants: keep(&self.grants, named.grants),
            ..named
        }
    }
}

/// Who a flow's question belongs to: the connection that sent the `command`
/// (decision 0058 §5). A client whose own connection is another draws the
/// question read-only, as "<client> is choosing…".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Requester {
    /// The connection that asked.
    pub conn: ConnId,
    /// What that client calls itself, for the read-only line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_needs_the_element_and_the_grant() {
        assert!(Sender::local().may_answer_consent().is_ok());
        let why = Sender::anonymous().may_answer_consent().unwrap_err();
        assert!(
            why.contains("`consent` element") && why.contains("`consent` grant"),
            "{why}"
        );
        let drawn = Sender {
            draws: vec![CONSENT.into()],
            ..Sender::anonymous()
        };
        assert!(
            drawn
                .may_answer_consent()
                .unwrap_err()
                .contains("does not hold")
        );
    }

    #[test]
    fn a_forwarded_sender_never_holds_more_than_its_carrier() {
        let carrier = Sender {
            draws: vec![CONSENT.into()],
            grants: vec!["draw".into()],
            ..Sender::anonymous()
        };
        let named = Sender {
            conn: ConnId(9),
            draws: vec![CONSENT.into()],
            grants: vec![CONSENT.into(), "draw".into()],
            ..Sender::default()
        };
        let got = carrier.forwarded(named);
        assert_eq!(got.conn, ConnId(9));
        assert_eq!(got.grants, vec!["draw".to_owned()]);
        assert!(got.may_answer_consent().is_err());
    }

    #[test]
    fn a_requester_is_a_number_and_a_name_on_the_wire() {
        let r = Sender {
            conn: ConnId(4),
            client: Some("ink".into()),
            ..Sender::default()
        }
        .requester();
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            serde_json::json!({ "conn": 4, "client": "ink" })
        );
    }
}
