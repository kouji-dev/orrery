//! A provider's endpoint beyond its base URL: the `headers` and `query` tables a
//! gateway needs on every request (decisions 0109, 0112).
//!
//! ```toml
//! [providers.work]
//! headers = { "x-team" = "infra", "Ocp-Apim-Subscription-Key" = "$APIM_KEY" }
//! query = { "api-version" = "2025-01-01" }
//! ```
//!
//! Read once, by the host, when the provider is built. A `"$VAR"` that is not
//! set fails there, naming the key, rather than on the first turn. A provider
//! in its own process never sees these values: its settings arrive without the
//! two tables ([`without_tables`]) and the host adds them to each request, as it
//! adds the key. An extension process has a cleared environment anyway, so a
//! `"$VAR"` could not be read there.

use orrery_provider::ProviderError;

use crate::def::ProviderSettings;

/// The tables this module reads, each `<table>.<name>` in the settings.
const TABLES: [&str; 2] = ["headers", "query"];

/// Headers a config may not set: a provider sends these itself, and a second
/// copy would go out beside its own. Each names what to use instead.
const REFUSED: &[(&str, &str)] = &[
    (
        "x-api-key",
        "the key is set with `apiKey`, which the provider signs with",
    ),
    (
        "authorization",
        "the key is set with `apiKey`, which the provider signs with",
    ),
    (
        "anthropic-version",
        "the API version is fixed by the provider",
    ),
    (
        "anthropic-beta",
        "the betas are set with `compat.anthropic-beta`",
    ),
    ("accept", "the provider sets `accept` on each request"),
    (
        "content-type",
        "the provider sets `content-type` on each request",
    ),
];

/// The headers and query pairs every request carries.
///
/// Values are resolved: a `"$VAR"` is the variable's value, read when this was
/// built, and a literal is kept as written. `Debug` shows the names only,
/// because a value can be a secret.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Extra {
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
}

impl std::fmt::Debug for Extra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names = |pairs: &[(String, String)]| -> Vec<String> {
            pairs.iter().map(|(k, _)| k.clone()).collect()
        };
        f.debug_struct("Extra")
            .field("headers", &names(&self.headers))
            .field("query", &names(&self.query))
            .finish()
    }
}

impl Extra {
    /// The `headers` and `query` tables of `settings`.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a refused or malformed header name, a
    /// value a header cannot carry, a `!command`, or a `"$VAR"` that is not set.
    /// Each names the key and the fix.
    pub fn from_settings(settings: &ProviderSettings) -> Result<Self, ProviderError> {
        Ok(Self {
            headers: pairs(settings, "headers", true)?,
            query: pairs(settings, "query", false)?,
        })
    }

    /// Whether there is nothing to add.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() && self.query.is_empty()
    }

    /// `url` with the query appended, `?` or `&` as the URL needs.
    #[must_use]
    pub fn append_query(&self, url: &str) -> String {
        if self.query.is_empty() {
            return url.to_owned();
        }
        let joined = self
            .query
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        let sep = if url.contains('?') { '&' } else { '?' };
        format!("{url}{sep}{joined}")
    }

    /// The headers every request adds.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }
}

/// `settings` without the `headers` and `query` tables: what a provider in its
/// own process is handed, so their values stay on the host.
#[must_use]
pub fn without_tables(settings: &ProviderSettings) -> ProviderSettings {
    settings
        .iter()
        .filter(|(key, _)| {
            !TABLES.iter().any(|table| {
                key.strip_prefix(table)
                    .is_some_and(|rest| rest.starts_with('.'))
            })
        })
        .collect()
}

/// The entries of one table of `settings`, as `(name, value)`. A dotted name can
/// arrive quoted; the quotes are taken off here.
#[must_use]
pub fn entries<'a>(settings: &'a ProviderSettings, table: &str) -> Vec<(String, &'a str)> {
    let prefix = format!("{table}.");
    settings
        .iter()
        .filter_map(|(key, value)| {
            key.strip_prefix(&prefix)
                .map(|name| (name.trim_matches('"').to_owned(), value))
        })
        .collect()
}

fn pairs(
    settings: &ProviderSettings,
    table: &str,
    is_header: bool,
) -> Result<Vec<(String, String)>, ProviderError> {
    let mut out = Vec::new();
    for (name, raw) in entries(settings, table) {
        let key = format!("{table}.{name}");
        if is_header {
            if let Some((_, why)) = REFUSED
                .iter()
                .find(|(refused, _)| refused.eq_ignore_ascii_case(&name))
            {
                return Err(ProviderError::BadRequest(format!(
                    "`{key}` is refused: {why}. Remove it from [providers.<name>.headers]"
                )));
            }
            if !is_header_name(&name) {
                return Err(ProviderError::BadRequest(format!(
                    "`{key}` is not a header name: use letters, digits and dashes, like `x-team`"
                )));
            }
        }
        let value = resolve(&key, raw)?;
        if is_header && !is_header_value(&value) {
            return Err(ProviderError::BadRequest(format!(
                "the value of `{key}` holds a character a header cannot carry: remove the line break or control character"
            )));
        }
        out.push((name, value));
    }
    Ok(out)
}

/// `url`'s origin as it is compared and stored: `scheme://host[:port]`, lower
/// case. `None` for anything without a scheme and a host.
///
/// Parsed as the HTTP client parses it, so `http://evil.com\@localhost/` is
/// `evil.com`, where the request would really go. A default port is left out.
#[must_use]
pub fn origin_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    parsed.host_str().filter(|h| !h.is_empty())?;
    Some(parsed.origin().ascii_serialization())
}

/// `url`'s host, lower case, as the HTTP client will connect to it. `None`
/// when it does not parse or has no host.
#[must_use]
pub fn host_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    let host = parsed.host_str()?;
    // `[::1]` as `::1`, as a `net(domain: ...)` rule writes it.
    Some(
        host.trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase(),
    )
}

/// Whether `origin` is this machine: a key sent there stays here, so it asks
/// nobody. Exactly `localhost`, `127.0.0.1` and `[::1]`.
#[must_use]
pub fn is_this_machine(origin: &str) -> bool {
    let host = origin.split_once("://").map_or(origin, |(_, h)| h);
    let host = match host.strip_prefix('[') {
        Some(v6) => return v6.split(']').next() == Some("::1"),
        None => host.split(':').next().unwrap_or(host),
    };
    host == "localhost" || host == "127.0.0.1"
}

/// RFC 9110's `token`.
fn is_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

/// No control character but a tab: a line break would start another header.
fn is_header_value(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b == b'\t' || (b >= 0x20 && b != 0x7f))
}

/// A literal, or the value of a `"$VAR"`, read now.
fn resolve(key: &str, raw: &str) -> Result<String, ProviderError> {
    let raw = raw.trim();
    if raw.starts_with('!') {
        return Err(ProviderError::BadRequest(format!(
            "`{key}` runs a command, which is not supported: write the value, or \"$VAR\" to read it from an environment variable"
        )));
    }
    let Some(var) = raw.strip_prefix('$') else {
        return Ok(raw.to_owned());
    };
    let var = var.trim_matches(|c| c == '{' || c == '}');
    match std::env::var(var) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(ProviderError::BadRequest(format!(
            "`{key} = \"${var}\"` names a variable that is not set here: set {var} where Orrery starts, then start it again"
        ))),
    }
}

/// Percent-encodes a query name or value (RFC 3986 unreserved characters pass).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_what_a_query_cannot_carry_raw() {
        assert_eq!(encode("2025-01-01"), "2025-01-01");
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }

    #[test]
    fn appends_with_the_right_separator() {
        let extra = Extra {
            headers: Vec::new(),
            query: vec![("api-version".to_owned(), "2025-01-01".to_owned())],
        };
        assert_eq!(
            extra.append_query("https://h/v1/messages"),
            "https://h/v1/messages?api-version=2025-01-01"
        );
        assert_eq!(
            extra.append_query("https://h/v1/models?limit=1000"),
            "https://h/v1/models?limit=1000&api-version=2025-01-01"
        );
    }

    /// The host checked is the host the client connects to.
    #[test]
    fn a_backslash_before_an_at_sign_is_read_as_the_client_reads_it() {
        let tricky = "http://evil.com\\@localhost/";
        assert_eq!(origin_of(tricky).as_deref(), Some("http://evil.com"));
        assert_eq!(host_of(tricky).as_deref(), Some("evil.com"));
        assert_eq!(
            host_of("http://user@LOCALHOST:9/x").as_deref(),
            Some("localhost")
        );
        assert_eq!(host_of("http://[::1]:9/").as_deref(), Some("::1"));
        assert_eq!(host_of("not a url"), None);
        assert!(!is_this_machine(&origin_of(tricky).unwrap()));
    }

    #[test]
    fn an_origin_is_scheme_host_and_port_and_only_this_machine_is_exempt() {
        assert_eq!(
            origin_of("HTTPS://Gateway.Example.com:8443/anthropic?x=1").as_deref(),
            Some("https://gateway.example.com:8443")
        );
        assert_eq!(origin_of("gateway.example.com"), None);
        for here in ["http://localhost:9", "http://127.0.0.1:9", "http://[::1]:9"] {
            assert!(is_this_machine(here), "{here}");
        }
        for away in [
            "https://localhost.evil.example",
            "http://127.0.0.2:9",
            "https://api.anthropic.com",
        ] {
            assert!(!is_this_machine(away), "{away}");
        }
    }

    #[test]
    fn a_process_is_handed_neither_table() {
        let settings = ProviderSettings::new()
            .with("base_url", "https://g")
            .with("headers.x-team", "infra")
            .with("query.api-version", "1")
            .with("compat.cache_control", "false")
            .with("headers_note", "kept: not the table");
        let keys: Vec<String> = without_tables(&settings)
            .iter()
            .map(|(k, _)| k.to_owned())
            .collect();
        assert_eq!(keys, ["base_url", "compat.cache_control", "headers_note"]);
    }

    #[test]
    fn a_header_name_keeps_its_case_and_a_refused_one_names_the_fix() {
        let extra = Extra::from_settings(
            &ProviderSettings::new().with("headers.Ocp-Apim-Subscription-Key", "k"),
        )
        .expect("builds");
        assert_eq!(extra.headers()[0].0, "Ocp-Apim-Subscription-Key");
        for name in ["X-API-KEY", "authorization", "Anthropic-Version"] {
            let err =
                Extra::from_settings(&ProviderSettings::new().with(format!("headers.{name}"), "x"))
                    .expect_err("refused")
                    .to_string();
            assert!(
                err.contains(&format!("headers.{name}")) && err.contains("refused"),
                "{err}"
            );
        }
    }

    #[test]
    fn a_command_a_bad_value_and_an_unset_variable_fail_at_build_naming_the_key() {
        let err = |table_key: &str, value: &str| {
            Extra::from_settings(&ProviderSettings::new().with(table_key, value))
                .expect_err("refused")
                .to_string()
        };
        assert!(err("headers.x-a", "!cat key").contains("not supported"));
        assert!(err("headers.x-a", "a\r\nInjected: 1").contains("cannot carry"));
        assert!(err("headers.x y", "v").contains("not a header name"));
        let unset = err("query.key", "$ORRERY_TEST_SURELY_UNSET_VAR");
        assert!(
            unset.contains("query.key") && unset.contains("ORRERY_TEST_SURELY_UNSET_VAR"),
            "{unset}"
        );
    }
}
