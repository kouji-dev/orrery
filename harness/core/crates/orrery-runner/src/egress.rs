//! What a session may reach by name: the egress gate (platform plan 17,
//! `docs/limits.md` §5), for `session.network = "trusted"` or a host list.
//!
//! The session's network is internal: it has no route out and no DNS, so
//! nothing in it can go around the gate. The gate is one more container of the
//! session (this program, [`run`]), on that network and on one with a way out:
//!
//! - an HTTP proxy at `orrery-egress:3128`: `CONNECT` and plain `http://`
//!   requests, to the hosts of the list only. It resolves the name itself and
//!   connects only to a public address: loopback, private, link-local and the
//!   metadata address are refused whatever the list says;
//! - the way in: the session's published ports, passed on to it (Docker
//!   publishes none from an internal network).
//!
//! Each refused host is one line on its output, which the node puts in the
//! session's log ([`crate::session_runner::SessionRunner::refused`]).
//!
//! Limits: only HTTP and HTTPS through the proxy variables, so `ssh` remotes
//! and tools that ignore them fail; the TLS server name is not compared with
//! the host asked for (domain fronting); an allowed host that stores what it
//! is sent (a git host) can be sent the session's data.

use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orrery_config::session::NetworkPolicy;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};

/// The gate's name: its sidecar name, its name on the session's network, and
/// the network with a way out every gate is on.
pub const NAME: &str = "orrery-egress";
/// That network's host interface: `orr-` as the session bridges, so the
/// instance firewall covers it too.
pub const BRIDGE: &str = "orr-egress";
/// The port the proxy listens on.
pub const PROXY_PORT: u16 = 3128;
/// The variable holding the gate's [`Gate`], as JSON: set, `orrery node run`
/// is a gate and not a node.
pub const GATE_ENV: &str = "ORRERY_EGRESS_GATE";
/// What a refusal's line starts with.
const REFUSED: &str = "refused ";

/// The most distinct hosts a gate reports, so its log is bounded.
const MAX_REPORTED: usize = 1000;
/// The most connections a gate holds at once.
const MAX_CONNECTIONS: usize = 1024;
/// The longest request head read.
const MAX_HEAD: usize = 32 * 1024;
const HEAD_WAIT: Duration = Duration::from_secs(30);
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// `"trusted"`: git hosts, package registries, toolchain downloads and the
/// model providers' APIs. The node adds the hosts of the configured
/// providers' `baseUrl`. A `*.` entry is every name under it, not itself.
pub const TRUSTED: &[&str] = &[
    // git hosts
    "github.com",
    "*.github.com",
    "*.githubusercontent.com",
    "ghcr.io",
    "gitlab.com",
    "bitbucket.org",
    "api.bitbucket.org",
    "codeberg.org",
    // JavaScript
    "registry.npmjs.org",
    "registry.yarnpkg.com",
    "nodejs.org",
    "cdn.playwright.dev",
    // Python
    "pypi.org",
    "files.pythonhosted.org",
    // Rust
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "static.rust-lang.org",
    // Go
    "proxy.golang.org",
    "sum.golang.org",
    "go.dev",
    "dl.google.com",
    // JVM
    "repo.maven.apache.org",
    "repo1.maven.org",
    "maven.google.com",
    "plugins.gradle.org",
    "plugins-artifacts.gradle.org",
    "services.gradle.org",
    "downloads.gradle.org",
    "api.adoptium.net",
    "download.java.net",
    // Ruby, PHP, .NET, Elixir
    "rubygems.org",
    "index.rubygems.org",
    "packagist.org",
    "repo.packagist.org",
    "api.nuget.org",
    "builds.dotnet.microsoft.com",
    "hex.pm",
    "repo.hex.pm",
    "builds.hex.pm",
    // toolchains (mise) and Debian/Ubuntu packages
    "mise.jdx.dev",
    "mise-versions.jdx.dev",
    "deb.debian.org",
    "security.debian.org",
    "archive.ubuntu.com",
    "security.ubuntu.com",
    // model providers, and their sign-in
    "api.anthropic.com",
    "console.anthropic.com",
    "api.openai.com",
    "auth.openai.com",
    "generativelanguage.googleapis.com",
    "oauth2.googleapis.com",
    "openrouter.ai",
    "api.groq.com",
    "api.mistral.ai",
    "api.deepseek.com",
    "api.x.ai",
];

/// The hosts `policy` lets through a gate; `None`: no gate (`open` needs
/// none, `none` has no way out at all). `"trusted"` in a list is [`TRUSTED`].
#[must_use]
pub fn allowed(policy: &NetworkPolicy) -> Option<Vec<String>> {
    let trusted = || TRUSTED.iter().map(|h| (*h).to_owned());
    match policy {
        NetworkPolicy::Open | NetworkPolicy::None => None,
        NetworkPolicy::Trusted => Some(trusted().collect()),
        NetworkPolicy::Hosts(list) => Some(
            list.iter()
                .flat_map(|h| match h.as_str() {
                    "trusted" => trusted().collect(),
                    h => vec![h.trim_end_matches('.').to_ascii_lowercase()],
                })
                .collect(),
        ),
    }
}

/// `policy` with `hosts` let through as well; `open` and `none` unchanged.
#[must_use]
pub fn with_hosts(policy: &NetworkPolicy, hosts: Vec<String>) -> NetworkPolicy {
    let mut list = match policy {
        NetworkPolicy::Trusted => vec!["trusted".to_owned()],
        NetworkPolicy::Hosts(list) => list.clone(),
        other => return other.clone(),
    };
    for h in hosts {
        if !list.contains(&h) {
            list.push(h);
        }
    }
    if list == ["trusted"] {
        return NetworkPolicy::Trusted;
    }
    NetworkPolicy::Hosts(list)
}

/// The variables that send a session's programs to the gate.
#[must_use]
pub fn session_env() -> Vec<String> {
    let proxy = format!("http://{NAME}:{PROXY_PORT}");
    let direct = "localhost,127.0.0.1,::1";
    let mut env = Vec::new();
    for (name, value) in [
        ("HTTP_PROXY", proxy.as_str()),
        ("HTTPS_PROXY", &proxy),
        ("NO_PROXY", direct),
    ] {
        env.push(format!("{name}={value}"));
        env.push(format!("{}={value}", name.to_ascii_lowercase()));
    }
    env.push("NODE_USE_ENV_PROXY=1".to_owned());
    // The JVM reads no proxy variable.
    env.push(format!(
        "JAVA_TOOL_OPTIONS=-Dhttp.proxyHost={NAME} -Dhttp.proxyPort={PROXY_PORT} -Dhttps.proxyHost={NAME} -Dhttps.proxyPort={PROXY_PORT} -Dhttp.nonProxyHosts=localhost|127.* -Daether.connector.http.useSystemProperties=true"
    ));
    env
}

/// [`session_env`]'s variables, empty: what a filtered session's cache layer
/// is committed with. A commit keeps the container's environment, and a later
/// `open` session on that layer has no gate to send its programs to.
#[must_use]
pub fn cleared_env() -> Vec<String> {
    session_env()
        .iter()
        .filter_map(|v| v.split_once('='))
        .map(|(name, _)| format!("{name}="))
        .collect()
}

/// What a gate does, carried in [`GATE_ENV`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    /// The hosts let through.
    pub allow: Vec<String>,
    /// The session container's name: where `ports` are passed on to.
    pub session: String,
    /// The session's published ports.
    pub ports: Vec<u16>,
}

/// The hosts a gate's output says it refused.
#[must_use]
pub fn refused_in(log: &str) -> Vec<String> {
    log.lines()
        .filter_map(|l| l.trim().strip_prefix(REFUSED))
        .map(str::to_owned)
        .collect()
}

/// Whether `ip` is a public address. Everything else (loopback, private,
/// link-local with the metadata address, carrier NAT, reserved, multicast,
/// and an IPv6 address carrying an IPv4 one) is never connected to.
#[must_use]
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return is_public_v4(v4);
            }
            let s = ip.segments();
            // Global unicast is 2000::/3; 6to4, Teredo and documentation out.
            s[0] & 0xe000 == 0x2000
                && s[0] != 0x2002
                && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0x0db8))
        }
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_documentation()
        || a == 0
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19)))
}

/// Whether `host` (lowercase, no final dot) is one of `allow`.
fn listed(allow: &[String], host: &str) -> bool {
    allow.iter().any(|entry| match entry.strip_prefix('*') {
        // `*.x.org` keeps its dot: `evilx.org` is not under it.
        Some(suffix) => {
            suffix.starts_with('.') && host.len() > suffix.len() && host.ends_with(suffix)
        }
        None => entry == host,
    })
}

/// One request head, read off a client.
#[derive(Debug, PartialEq, Eq)]
struct Head {
    host: String,
    port: u16,
    /// What to send upstream first; `None`: a `CONNECT` tunnel.
    forward: Option<Vec<u8>>,
}

/// Read `CONNECT host:port` or an absolute-form `http://` request.
fn parse_head(head: &str) -> Result<Head, &'static str> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version)) = (first.next(), first.next(), first.next())
    else {
        return Err("not an HTTP request");
    };
    let (authority, path, default) = if method == "CONNECT" {
        (target, None, 443)
    } else {
        let rest = target
            .strip_prefix("http://")
            .ok_or("not a proxy request: send CONNECT or an absolute http:// address")?;
        let at = rest.find(['/', '?']).unwrap_or(rest.len());
        (&rest[..at], Some(&rest[at..]), 80)
    };
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, rest) = v6.split_once(']').ok_or("not a host")?;
            (host, rest.strip_prefix(':'))
        }
        None => match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    let port = port.map_or(Ok(default), |p| p.parse().map_err(|_| "not a port"))?;
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':');
    if host.is_empty() || host.len() > 253 || !host.chars().all(plain) {
        return Err("not a host");
    }
    let forward = path.map(|path| {
        let slash = if path.starts_with('/') { "" } else { "/" };
        // One request per connection, and `Host` is the host that was checked.
        let mut out = format!(
            "{method} {slash}{path} {version}\r\nHost: {authority}\r\nConnection: close\r\n"
        );
        for line in lines.filter(|l| !l.is_empty()) {
            let name = line.split(':').next().unwrap_or_default();
            let name = name.trim().to_ascii_lowercase();
            if !matches!(name.as_str(), "host" | "connection" | "keep-alive")
                && !name.starts_with("proxy-")
            {
                out.push_str(line);
                out.push_str("\r\n");
            }
        }
        out.push_str("\r\n");
        out.into_bytes()
    });
    Ok(Head {
        host,
        port,
        forward,
    })
}

struct Rules {
    allow: Vec<String>,
    /// [`is_public`]; a test's own server is on loopback.
    reachable: fn(IpAddr) -> bool,
    reported: Mutex<HashSet<String>>,
}

impl Rules {
    fn new(allow: Vec<String>, reachable: fn(IpAddr) -> bool) -> Self {
        Self {
            allow,
            reachable,
            reported: Mutex::default(),
        }
    }

    /// The first refusal of `host` prints its line; said once, and never more
    /// than [`MAX_REPORTED`] of them.
    fn report(&self, host: &str) -> bool {
        let mut seen = self.reported.lock().expect("reported");
        let new = seen.len() < MAX_REPORTED && seen.insert(host.to_owned());
        if new {
            println!("{REFUSED}{host}");
        }
        new
    }

    /// Where to connect for `head`, or why not (after reporting it).
    async fn route(&self, head: &Head) -> Result<Vec<SocketAddr>, (u16, String)> {
        let host = &head.host;
        if !listed(&self.allow, host) {
            self.report(host);
            return Err((
                403,
                format!(
                    "Orrery: this session may not reach {host}.\nfix: add it to session.network on the machine, e.g. network = [\"trusted\", \"{host}\"], and start a new session\n"
                ),
            ));
        }
        let found: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), head.port))
            .await
            .map_err(|e| (502, format!("Orrery: {host} did not resolve: {e}\n")))?
            .collect();
        let public: Vec<SocketAddr> = found
            .into_iter()
            .filter(|a| (self.reachable)(a.ip()))
            .collect();
        if public.is_empty() {
            self.report(host);
            return Err((
                403,
                format!(
                    "Orrery: {host} is a private address; a session on a filtered network reaches public ones only.\nfix: set session.network = \"open\" on the machine, and start a new session\n"
                ),
            ));
        }
        Ok(public)
    }
}

async fn read_head(client: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(at + 4);
            let head = String::from_utf8(buf).map_err(|_| io::ErrorKind::InvalidData)?;
            return Ok((head, rest));
        }
        if buf.len() > MAX_HEAD {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match client.read(&mut chunk).await? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

async fn answer(client: &mut TcpStream, status: u16, text: &str) -> io::Result<()> {
    let reason = match status {
        400 => "Bad Request",
        403 => "Forbidden",
        _ => "Bad Gateway",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    client.write_all(head.as_bytes()).await?;
    client.shutdown().await
}

async fn proxy(mut client: TcpStream, rules: &Rules) -> io::Result<()> {
    let (head, rest) = tokio::time::timeout(HEAD_WAIT, read_head(&mut client))
        .await
        .map_err(|_| io::ErrorKind::TimedOut)??;
    let head = match parse_head(&head) {
        Ok(head) => head,
        Err(why) => return answer(&mut client, 400, &format!("Orrery: {why}\n")).await,
    };
    let addrs = match rules.route(&head).await {
        Ok(addrs) => addrs,
        Err((status, why)) => return answer(&mut client, status, &why).await,
    };
    // The checked addresses, never the name again: a second lookup could differ.
    let up = tokio::time::timeout(CONNECT_WAIT, TcpStream::connect(addrs.as_slice())).await;
    let mut up = match up {
        Ok(Ok(up)) => up,
        Ok(Err(e)) => {
            let why = format!("Orrery: {} did not answer: {e}\n", head.host);
            return answer(&mut client, 502, &why).await;
        }
        Err(_) => {
            let why = format!("Orrery: {} did not answer in time\n", head.host);
            return answer(&mut client, 502, &why).await;
        }
    };
    match &head.forward {
        None => {
            client
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await?;
        }
        Some(first) => up.write_all(first).await?,
    }
    up.write_all(&rest).await?;
    copy_bidirectional(&mut client, &mut up).await?;
    Ok(())
}

async fn serve_proxy(listener: TcpListener, rules: Arc<Rules>) -> io::Result<()> {
    let room = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        let permit = Arc::clone(&room).acquire_owned().await;
        let (client, _) = accept(&listener).await;
        let rules = Arc::clone(&rules);
        tokio::spawn(async move {
            let _permit = permit;
            let _ = proxy(client, &rules).await;
        });
    }
}

/// Pass connections to `listener` on to `to`.
async fn forward(listener: TcpListener, to: String) -> io::Result<()> {
    loop {
        let (mut client, _) = accept(&listener).await;
        let to = to.clone();
        tokio::spawn(async move {
            if let Ok(mut up) = TcpStream::connect(to).await {
                let _ = copy_bidirectional(&mut client, &mut up).await;
            }
        });
    }
}

/// The next connection; an accept that fails (no file left) waits and retries.
async fn accept(listener: &TcpListener) -> (TcpStream, SocketAddr) {
    loop {
        match listener.accept().await {
            Ok(got) => return got,
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

/// Be the gate described by `json` ([`GATE_ENV`]), until killed.
///
/// # Errors
///
/// The description does not read, or a port cannot be listened on.
pub fn run(json: &str) -> Result<(), String> {
    let gate: Gate =
        serde_json::from_str(json).map_err(|e| format!("{GATE_ENV} does not read: {e}"))?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        // Name lookups: few enough for the container's process limit.
        .max_blocking_threads(16)
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime: {e}"))?;
    rt.block_on(async {
        let listen = |port: u16| async move {
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
                .await
                .map_err(|e| format!("could not listen on {port}: {e}"))
        };
        for port in &gate.ports {
            let to = format!("{}:{port}", gate.session);
            tokio::spawn(forward(listen(*port).await?, to));
        }
        let rules = Arc::new(Rules::new(gate.allow.clone(), is_public));
        serve_proxy(listen(PROXY_PORT).await?, rules)
            .await
            .map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(hosts: &[&str]) -> Vec<String> {
        hosts.iter().map(|h| (*h).to_owned()).collect()
    }

    #[test]
    fn open_and_none_need_no_gate_and_trusted_expands_in_a_list() {
        assert_eq!(allowed(&NetworkPolicy::Open), None);
        assert_eq!(allowed(&NetworkPolicy::None), None);
        let trusted = allowed(&NetworkPolicy::Trusted).unwrap();
        assert!(listed(&trusted, "api.github.com") && listed(&trusted, "registry.npmjs.org"));
        assert!(!listed(&trusted, "example.com"));
        let more = allowed(&NetworkPolicy::Hosts(list(&["trusted", "Example.com."]))).unwrap();
        assert!(listed(&more, "example.com") && listed(&more, "pypi.org"));
        let only = allowed(&NetworkPolicy::Hosts(list(&["example.com"]))).unwrap();
        assert!(!listed(&only, "pypi.org"));
    }

    #[test]
    fn a_host_is_matched_whole_and_a_star_only_below_its_dot() {
        let allow = list(&["example.com", "*.corp.org"]);
        assert!(listed(&allow, "example.com"));
        assert!(!listed(&allow, "a.example.com"));
        assert!(!listed(&allow, "notexample.com"));
        assert!(!listed(&allow, "example.com.evil.net"));
        assert!(listed(&allow, "a.b.corp.org"));
        assert!(!listed(&allow, "corp.org"));
        assert!(!listed(&allow, "evilcorp.org"));
        assert!(!listed(&list(&["*"]), "example.com"), "no catch-all");
    }

    #[test]
    fn a_cache_layer_keeps_no_way_to_a_gate() {
        let (set, cleared) = (session_env(), cleared_env());
        assert_eq!(set.len(), cleared.len());
        for (set, cleared) in set.iter().zip(&cleared) {
            assert!(cleared.ends_with('=') && set.starts_with(cleared), "{set}");
        }
        assert!(cleared.contains(&"HTTPS_PROXY=".to_owned()), "{cleared:?}");
    }

    #[test]
    fn a_providers_host_joins_the_list_and_open_stays_open() {
        let more = with_hosts(&NetworkPolicy::Trusted, list(&["llm.example.com"]));
        assert_eq!(more.as_key(), "trusted,llm.example.com");
        assert_eq!(
            with_hosts(&NetworkPolicy::Trusted, Vec::new()),
            NetworkPolicy::Trusted
        );
        assert_eq!(
            with_hosts(&NetworkPolicy::Open, list(&["x.org"])),
            NetworkPolicy::Open
        );
        assert_eq!(
            with_hosts(&NetworkPolicy::None, list(&["x.org"])),
            NetworkPolicy::None
        );
    }

    #[test]
    fn the_metadata_address_and_private_ranges_are_never_public() {
        for ip in [
            "169.254.169.254",
            "127.0.0.1",
            "0.0.0.0",
            "10.0.0.1",
            "172.17.0.1",
            "192.168.1.1",
            "100.64.0.1",
            "192.0.0.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd00:ec2::254",
            "ff02::1",
            "::ffff:169.254.169.254",
            "::ffff:10.0.0.1",
            "64:ff9b::a9fe:a9fe",
            "2002:a9fe:a9fe::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "140.82.121.4", "100.128.0.1", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn a_request_head_names_one_host() {
        let head = parse_head("CONNECT GitHub.com.:443 HTTP/1.1\r\nHost: evil\r\n\r\n").unwrap();
        assert_eq!((head.host.as_str(), head.port), ("github.com", 443));
        assert_eq!(head.forward, None);
        let head = parse_head(
            "GET http://example.com/a?b HTTP/1.1\r\nHost: evil.org\r\nProxy-Authorization: x\r\nConnection: keep-alive\r\nAccept: */*\r\n\r\n",
        )
        .unwrap();
        assert_eq!((head.host.as_str(), head.port), ("example.com", 80));
        assert_eq!(
            String::from_utf8(head.forward.unwrap()).unwrap(),
            "GET /a?b HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\nAccept: */*\r\n\r\n"
        );
        assert_eq!(
            parse_head("CONNECT [::1]:443 HTTP/1.1\r\n\r\n")
                .unwrap()
                .host,
            "::1"
        );
        for bad in [
            "",
            "GET / HTTP/1.1\r\n\r\n",
            "GET https://example.com/ HTTP/1.1\r\n\r\n",
            "CONNECT a@b:443 HTTP/1.1\r\n\r\n",
            "CONNECT example.com:x HTTP/1.1\r\n\r\n",
            "CONNECT :443 HTTP/1.1\r\n\r\n",
        ] {
            assert!(parse_head(bad).is_err(), "{bad:?}");
        }
    }

    /// A proxy with `rules` on loopback.
    async fn proxy_with(rules: Rules) -> (SocketAddr, Arc<Rules>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let rules = Arc::new(rules);
        tokio::spawn(serve_proxy(listener, Arc::clone(&rules)));
        (at, rules)
    }

    async fn say(at: SocketAddr, text: &str) -> String {
        let mut c = TcpStream::connect(at).await.unwrap();
        c.write_all(text.as_bytes()).await.unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn a_host_off_the_list_is_refused_and_reported_once() {
        let (at, rules) = proxy_with(Rules::new(list(&["example.com"]), is_public)).await;
        for _ in 0..2 {
            let said = say(at, "CONNECT evil.example.net:443 HTTP/1.1\r\n\r\n").await;
            assert!(said.starts_with("HTTP/1.1 403"), "{said}");
            assert!(said.contains("session.network"), "names the fix: {said}");
        }
        let seen = rules.reported.lock().unwrap().clone();
        assert_eq!(seen, HashSet::from(["evil.example.net".to_owned()]));
        assert!(!rules.report("evil.example.net"), "once");
    }

    #[tokio::test]
    async fn the_metadata_address_is_refused_even_when_listed() {
        let allow = list(&["169.254.169.254", "127.0.0.1"]);
        let (at, rules) = proxy_with(Rules::new(allow, is_public)).await;
        for host in ["169.254.169.254", "127.0.0.1"] {
            let said = say(at, &format!("GET http://{host}/ HTTP/1.1\r\n\r\n")).await;
            assert!(said.starts_with("HTTP/1.1 403"), "{said}");
            assert!(said.contains("\"open\""), "names the fix: {said}");
        }
        assert_eq!(rules.reported.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_listed_host_is_tunnelled_and_the_way_in_is_passed_on() {
        // An echo server stands in for both the host and the session.
        let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let echo_at = echo.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (mut c, _) = echo.accept().await.unwrap();
                tokio::spawn(async move {
                    let (mut r, mut w) = c.split();
                    let _ = tokio::io::copy(&mut r, &mut w).await;
                });
            }
        });
        let (at, _) = proxy_with(Rules::new(list(&["127.0.0.1"]), |_| true)).await;
        let mut c = TcpStream::connect(at).await.unwrap();
        c.write_all(format!("CONNECT {echo_at} HTTP/1.1\r\n\r\nping").as_bytes())
            .await
            .unwrap();
        c.shutdown().await.unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).await.unwrap();
        assert!(
            out.starts_with("HTTP/1.1 200") && out.ends_with("ping"),
            "{out}"
        );

        let inbound = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let inbound_at = inbound.local_addr().unwrap();
        tokio::spawn(forward(inbound, echo_at.to_string()));
        let mut c = TcpStream::connect(inbound_at).await.unwrap();
        c.write_all(b"pong").await.unwrap();
        c.shutdown().await.unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).await.unwrap();
        assert_eq!(out, "pong");
    }

    #[test]
    fn refusals_are_read_back_from_the_log() {
        assert_eq!(
            refused_in("starting\nrefused evil.org\nrefused 10.0.0.1\n"),
            ["evil.org", "10.0.0.1"]
        );
    }

    #[test]
    fn a_gate_reads_what_the_runner_writes() {
        let gate = Gate {
            allow: list(&["github.com"]),
            session: "orrery-s1".into(),
            ports: vec![7700],
        };
        let json = serde_json::to_string(&gate).unwrap();
        assert_eq!(serde_json::from_str::<Gate>(&json).unwrap(), gate);
        assert!(run("nonsense").unwrap_err().contains(GATE_ENV));
    }
}
