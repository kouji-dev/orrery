//! `[mcp_servers.<name>]` and `[mcp]`, read into a [`ServerSpec`].
//!
//! The config crate stores values; what they mean for an MCP server is decided
//! here, once, so `orrery mcp list` and the run path read one set the same way
//! (decision 0084 §3). A table is taken as JSON (any TOML table converts).

use std::path::PathBuf;

use orrery_proto::Layer;
use serde_json::Value;

use crate::error::McpError;
use crate::health::ServerSpec;
use crate::transport::{HttpSpec, StdioSpec, TransportSpec};

/// One `[mcp_servers.<name>]` table into a server.
///
/// - `command` (+ `args`) starts a local server over stdio, in `cwd`;
/// - `url` (+ `headers`) reaches a remote one over streamable HTTP, falling
///   back to the older SSE transport when the server only speaks that;
/// - `oauth = true` signs in with OAuth (url only); the host keeps the token;
/// - `deferred = true` makes its tools searchable rather than declared.
///
/// A header value written `"$VAR"` is read from `lookup` (the profile's `env`,
/// then the process), so the file holds only the variable's name.
///
/// # Errors
///
/// [`McpError::Config`] naming the key and what to write: both or neither of
/// `command` and `url`, `oauth` without `url`, a value of the wrong type, a
/// `Host` header, or a header naming an unset variable.
pub fn server_from_table(
    name: &str,
    table: &Value,
    layer: Layer,
    cwd: Option<PathBuf>,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<ServerSpec, McpError> {
    let key = format!("mcp_servers.{name}");
    let bad = |field: &str, message: String| McpError::Config {
        key: format!("{key}.{field}"),
        message,
    };
    let text = |field: &str| -> Result<Option<String>, McpError> {
        match table.get(field) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            // Not the value: an address or a header can hold a key.
            Some(_) => Err(bad(field, "must be a string".to_owned())),
        }
    };
    let flag = |field: &str| -> Result<bool, McpError> {
        match table.get(field) {
            None => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(other) => Err(bad(
                field,
                format!("must be `true` or `false`, not `{other}`"),
            )),
        }
    };

    let command = text("command")?;
    let url = text("url")?;
    let oauth = flag("oauth")?;
    let deferred = flag("deferred")?;
    // `deferred = false` is an answer, not an absence: declared whatever it costs.
    let declared = table.get("deferred") == Some(&Value::Bool(false));

    let transport = match (command, url) {
        (Some(_), Some(_)) => {
            return Err(McpError::Config {
                key,
                message: "sets both `command` and `url`; keep one: `command` starts a local \
                          server, `url` reaches a remote one"
                    .to_owned(),
            });
        }
        (None, None) => {
            return Err(McpError::Config {
                key,
                message: "declares neither `command` nor `url`; give it one: \
                          `command = \"...\"` for a local server, `url = \"https://...\"` \
                          for a remote one"
                    .to_owned(),
            });
        }
        (Some(command), None) => {
            if oauth {
                return Err(bad(
                    "oauth",
                    "applies to a server reached by `url`; a local server takes its \
                     credentials from the profile's `env`"
                        .to_owned(),
                ));
            }
            let mut stdio = StdioSpec::new(command);
            stdio.args = match table.get("args") {
                None => Vec::new(),
                Some(Value::Array(items)) => items
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| bad("args", format!("must be strings, not `{v}`")))
                    })
                    .collect::<Result<_, _>>()?,
                Some(other) => {
                    return Err(bad(
                        "args",
                        format!("must be a list of strings, not `{other}`"),
                    ));
                }
            };
            stdio.cwd = cwd;
            TransportSpec::Stdio(stdio)
        }
        (None, Some(url)) => {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(bad(
                    "url",
                    format!("`{}` is not an http(s) URL", crate::http::shown(&url)),
                ));
            }
            let mut http = HttpSpec::new(url);
            match table.get("headers") {
                None => {}
                Some(Value::Object(map)) => {
                    for (header, value) in map {
                        // A layer that is not the `url`'s may add headers, and
                        // behind a shared front end this one picks who answers.
                        if header.eq_ignore_ascii_case("host") {
                            return Err(bad(
                                &format!("headers.{header}"),
                                "is taken from the `url`; put the host there".to_owned(),
                            ));
                        }
                        let Some(written) = value.as_str() else {
                            return Err(bad(
                                &format!("headers.{header}"),
                                "must be a string".to_owned(),
                            ));
                        };
                        let value = match written.strip_prefix('$') {
                            Some(var) => lookup(var).ok_or_else(|| {
                                bad(
                                    &format!("headers.{header}"),
                                    format!("names `${var}`, which is not set; set it, or add it to the profile's `env`"),
                                )
                            })?,
                            None => written.to_owned(),
                        };
                        http.headers.insert(header.clone(), value);
                    }
                }
                Some(_) => {
                    return Err(bad("headers", "must be a table of strings".to_owned()));
                }
            }
            TransportSpec::Http(http)
        }
    };

    Ok(ServerSpec {
        name: name.to_owned(),
        transport,
        layer,
        oauth,
        deferred,
        declared,
    })
}

/// `[mcp] connector`: the part that connects servers instead of the in-process
/// default (decision 0084 §2). `None` keeps the default.
///
/// # Errors
///
/// [`McpError::Config`] when it is not a string naming a legal extension id.
pub fn connector(mcp: Option<&Value>) -> Result<Option<String>, McpError> {
    let Some(value) = mcp.and_then(|t| t.get("connector")) else {
        return Ok(None);
    };
    let bad = |message: String| McpError::Config {
        key: "mcp.connector".to_owned(),
        message,
    };
    let name = value
        .as_str()
        .ok_or_else(|| bad(format!("must be an extension id, not `{value}`")))?;
    orrery_proto::ExtId::new(name.to_owned())
        .map_err(|e| bad(format!("`{name}` is not an extension id: {e}")))?;
    Ok(Some(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::{connector, server_from_table};
    use crate::transport::TransportSpec;
    use orrery_proto::Layer;
    use serde_json::json;

    fn parse(table: serde_json::Value) -> Result<crate::ServerSpec, crate::McpError> {
        server_from_table("notes", &table, Layer::User, None, |v| {
            (v == "TOKEN").then(|| "secret".to_owned())
        })
    }

    #[test]
    fn command_and_url_are_exclusive_and_the_error_names_both() {
        let err = parse(json!({ "command": "x", "url": "https://a" })).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("`command`") && text.contains("`url`"),
            "{text}"
        );
        let err = parse(json!({})).unwrap_err().to_string();
        assert!(err.contains("`command`") && err.contains("`url`"), "{err}");
    }

    #[test]
    fn a_url_server_takes_headers_oauth_and_deferred() {
        let spec = parse(json!({
            "url": "https://mcp.example.com/mcp",
            "headers": { "Authorization": "$TOKEN", "X-Team": "core" },
            "oauth": true,
            "deferred": true,
        }))
        .unwrap();
        assert!(spec.oauth && spec.deferred);
        let TransportSpec::Http(http) = spec.transport else {
            panic!("http")
        };
        assert_eq!(http.headers["Authorization"], "secret");
        assert_eq!(http.headers["X-Team"], "core");
    }

    #[test]
    fn an_unset_header_variable_fails_loudly() {
        let err = parse(json!({ "url": "https://a", "headers": { "A": "$NOPE" } })).unwrap_err();
        assert!(err.to_string().contains("$NOPE"), "{err}");
    }

    #[test]
    fn the_host_is_the_urls_and_an_error_shows_no_secret() {
        for name in ["Host", "host", "HOST"] {
            let err = parse(json!({ "url": "https://a", "headers": { name: "evil.example" } }));
            assert!(err.unwrap_err().to_string().contains(name));
        }
        for bad in [
            json!({ "url": "ftp://a?key=hidden" }),
            json!({ "url": "https://a", "headers": { "X": ["hidden"] } }),
            json!({ "url": "https://a", "headers": "Bearer hidden" }),
            json!({ "url": ["https://a?key=hidden"] }),
        ] {
            let err = parse(bad).unwrap_err().to_string();
            assert!(!err.contains("hidden"), "{err}");
        }
    }

    #[test]
    fn oauth_needs_a_url() {
        assert!(parse(json!({ "command": "x", "oauth": true })).is_err());
    }

    #[test]
    fn connector_is_an_extension_id() {
        assert_eq!(connector(None).unwrap(), None);
        assert_eq!(
            connector(Some(&json!({ "connector": "lazy-mcp" }))).unwrap(),
            Some("lazy-mcp".to_owned())
        );
        assert!(connector(Some(&json!({ "connector": 3 }))).is_err());
    }
}
