//! SMTP for sign-in mail (`SMTP_URL`, `SMTP_FROM`), through lettre.
//!
//! `SMTP_URL` is lettre's URL form: `smtps://user:pass@smtp.example.com`
//! (implicit TLS, 465), `smtp://user:pass@smtp.example.com?tls=required`
//! (STARTTLS, 587), or `smtp://localhost:1025` (a local catcher, no TLS).
//! The URL holds a password, so it is never logged; only its host is.

use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use lettre::address::Envelope;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::integrations::Mailer;

pub struct SmtpMailer<T> {
    transport: T,
    from: Mailbox,
}

impl SmtpMailer<AsyncSmtpTransport<Tokio1Executor>> {
    pub fn from_url(url: &str, from: &str) -> Result<Self, String> {
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
            .map_err(|e| format!("SMTP_URL is not a valid SMTP URL ({e}); see cloud/README.md"))?
            .timeout(Some(Duration::from_secs(20)))
            .build();
        Self::new(transport, from)
    }
}

impl<T> SmtpMailer<T> {
    pub fn new(transport: T, from: &str) -> Result<Self, String> {
        let from = from.parse::<Mailbox>().map_err(|e| {
            format!("SMTP_FROM `{from}` is not an address like `Orrery <login@example.com>`: {e}")
        })?;
        Ok(Self { transport, from })
    }
}

/// The host of an SMTP URL, for the log (never the credentials).
pub fn smtp_host(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let rest = rest.rsplit_once('@').map(|(_, h)| h).unwrap_or(rest);
    rest.split(['/', '?'])
        .next()
        .unwrap_or_default()
        .to_string()
}

pub fn build_message(
    from: &Mailbox,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<Message, String> {
    let to: Mailbox = to
        .parse()
        .map_err(|e| format!("`{to}` is not a mail address: {e}"))?;
    Message::builder()
        .from(from.clone())
        .to(to)
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .body(body.to_string())
        .map_err(|e| format!("build mail: {e}"))
}

#[async_trait]
impl<T> Mailer for SmtpMailer<T>
where
    T: AsyncTransport + Send + Sync,
    T::Error: std::fmt::Display,
    T::Ok: Send,
{
    async fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), String> {
        let msg = build_message(&self.from, to, subject, body)?;
        self.transport
            .send(msg)
            .await
            .map(|_| ())
            .map_err(|e| format!("smtp: {e}"))
    }
}

/// No mail sender: email sign-in answers with how to turn it on.
pub struct NoMailer;

#[async_trait]
impl Mailer for NoMailer {
    async fn send(&self, _to: &str, _subject: &str, _body: &str) -> Result<(), String> {
        Err("email sign-in is off on this server: set SMTP_URL and SMTP_FROM, or sign in with GitHub".into())
    }
}

/// A transport that records what it would have sent, as raw RFC 5322 text.
/// Clones share one record, so a test keeps a clone and reads it.
#[derive(Clone, Default)]
pub struct RecordingTransport {
    pub sent: std::sync::Arc<Mutex<Vec<(Envelope, String)>>>,
}

#[async_trait]
impl AsyncTransport for RecordingTransport {
    type Ok = ();
    type Error = std::io::Error;
    async fn send_raw(&self, envelope: &Envelope, email: &[u8]) -> Result<(), Self::Error> {
        self.sent.lock().unwrap_or_else(|p| p.into_inner()).push((
            envelope.clone(),
            String::from_utf8_lossy(email).into_owned(),
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_hides_credentials() {
        assert_eq!(
            smtp_host("smtps://u:p%40ss@smtp.example.com:465"),
            "smtp.example.com:465"
        );
        assert_eq!(
            smtp_host("smtp://localhost:1025?tls=none"),
            "localhost:1025"
        );
    }

    #[tokio::test]
    async fn smtp_url_parses_and_bad_from_is_refused() {
        assert!(
            SmtpMailer::from_url("smtp://localhost:1025", "Orrery <login@example.com>").is_ok()
        );
        assert!(SmtpMailer::from_url("smtp://localhost:1025", "not an address").is_err());
    }
}
