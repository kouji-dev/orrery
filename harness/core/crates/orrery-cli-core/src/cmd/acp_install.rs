//! `orrery install acp:<id>`: an agent from the ACP registry, as a provider
//! of kind `agent` (decision 0126 §1, plan 51 B1).
//!
//! The registry entry says how the agent starts (`npx`, `uvx`, or a binary
//! archive). This writes a package for it (the `acp` extension's program, an
//! `agent.json` naming the agent, and an `orrery.toml` providing `<id>`) and
//! installs that package the way `orrery install <path>` installs any folder:
//! the same grants, consent card, receipt and `orrery remove <id>`.
//!
//! `--index <file>` reads another registry (a local copy, a test fixture). A
//! local registry may also name a `local` command, which the public one never
//! does: for agents in development and for tests.

use std::path::{Path, PathBuf};

use orrery_registry::{Http, Reply};
use serde_json::{Value, json};

use crate::args::{Cli, Layer};
use crate::exit::{Exit, fail_with};
use crate::style::Report;

/// The public ACP registry.
pub const REGISTRY: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

/// The `acp` extension's program, which every agent package runs.
const PROGRAM: &str = "orrery-ext-acp";

/// How an agent starts.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Launch {
    pub command: String,
    pub args: Vec<String>,
    pub env: serde_json::Map<String, Value>,
    /// A binary to fetch into the package first: its URL and its SHA-256.
    pub download: Option<(String, Option<String>)>,
}

/// Where a downloaded agent goes inside its package.
const AGENT_DIR: &str = "agent";

/// This machine as the registry names platforms: `windows-x86_64`.
fn platform() -> String {
    let os = match <orrery_platform::Os as orrery_platform::Target>::NAME {
        "macos" => "darwin",
        other => other,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

/// `orrery install acp:<id>`.
pub fn install(
    cli: &Cli,
    id: &str,
    to: Option<Layer>,
    yes: bool,
    force: bool,
    index: Option<&Path>,
) -> ! {
    let (from, local) = match index {
        Some(path) => (path.display().to_string(), true),
        None => (REGISTRY.to_owned(), false),
    };
    let text = registry_text(&from, local).unwrap_or_else(|why| {
        fail_with(
            Exit::Kernel,
            &Report::failure(format!("could not read the ACP registry at {from}: {why}")).step(
                "try again when online, or read a copy",
                "orrery install acp:<id> --index <registry.json>",
            ),
        )
    });
    let doc: Value = serde_json::from_str(&text).unwrap_or_else(|e| {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("{from} is not an ACP registry: {e}")),
        )
    });
    let Some(entry) = doc["agents"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id))
    else {
        let known: Vec<&str> = doc["agents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["id"].as_str())
            .collect();
        fail_with(
            Exit::Usage,
            &Report::failure(format!("no agent `{id}` in {from}"))
                .note(format!("it lists: {}", known.join(", ")))
                .step("install one of them", "orrery install acp:<id>"),
        );
    };
    if orrery_proto::ExtId::new(id).is_err() {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{id}` cannot be an extension id: lowercase words joined by `-`"
            )),
        );
    }
    let launch = launch_of(entry, local)
        .unwrap_or_else(|why| fail_with(Exit::Usage, &Report::failure(format!("`{id}`: {why}"))));
    let registry_id = id;
    let id = &installed_id(id);
    if id != registry_id {
        Report::warning(format!(
            "`{registry_id}` is one of Orrery's own extensions: this agent is installed as `{id}`"
        ))
        .note(format!("pick it with `--provider {id}`"))
        .eprint();
    }
    let program = program(cli).unwrap_or_else(|| {
        fail_with(
            Exit::Usage,
            &Report::failure("the ACP extension is not installed: it runs every ACP agent")
                .step("install it", "orrery install acp")
                .step(
                    "then this agent",
                    format!("orrery install acp:{registry_id}"),
                ),
        )
    });
    let dir = std::env::temp_dir().join(format!("orrery-acp-{id}-{}", std::process::id()));
    if let Err(why) = write_package(&dir, id, entry, &launch, &program) {
        fail_with(
            Exit::Kernel,
            &Report::failure(format!("could not write the package for `{id}`: {why}")),
        );
    }
    let name = entry["name"].as_str().unwrap_or(id);
    Report::warning(format!(
        "{name} runs its own model and its own tools with your rights: Orrery polices only the file reads, writes and permission requests it hands to Orrery"
    ))
    .note(format!("it starts as `{}`", line(&launch)))
    .eprint();
    crate::cmd::install::install(cli, &dir.display().to_string(), to, false, yes, force, None)
}

/// The extension id an ACP agent installs as: its registry id, unless that is
/// one of Orrery's own (`gemini`), which a look-alike may never take: then
/// `<id>-acp`, so both can be installed and neither is mistaken for the other.
pub(crate) fn installed_id(registry_id: &str) -> String {
    if crate::cmd::install::is_builtin(registry_id) {
        format!("{registry_id}-acp")
    } else {
        registry_id.to_owned()
    }
}

fn line(launch: &Launch) -> String {
    std::iter::once(launch.command.as_str())
        .chain(launch.args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

fn registry_text(from: &str, local: bool) -> Result<String, String> {
    if local {
        return std::fs::read_to_string(from).map_err(|e| e.to_string());
    }
    match crate::cmd::install::Https.get(from, None)? {
        Reply::Body { bytes, .. } => String::from_utf8(bytes).map_err(|e| e.to_string()),
        Reply::NotModified => Err("the server answered 304 to a plain request".to_owned()),
    }
}

/// How the entry starts: `npx` (through `pnpm dlx` when pnpm is there),
/// `uvx`, or, from a local registry only, a `local` command.
pub(crate) fn launch_of(entry: &Value, local: bool) -> Result<Launch, String> {
    let d = &entry["distribution"];
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned))
            .collect()
    };
    let env = |v: &Value| v["env"].as_object().cloned().unwrap_or_default();
    if local && let Some(l) = d.get("local") {
        let command = l["cmd"].as_str().ok_or("its `local` names no `cmd`")?;
        return Ok(Launch {
            command: command.to_owned(),
            args: strings(&l["args"]),
            env: env(l),
            download: None,
        });
    }
    if let Some(n) = d.get("npx") {
        let package = n["package"].as_str().ok_or("its `npx` names no package")?;
        let (command, mut args) = if on_path("pnpm") {
            (
                "pnpm".to_owned(),
                vec!["dlx".to_owned(), package.to_owned()],
            )
        } else {
            (
                "npx".to_owned(),
                vec!["--yes".to_owned(), package.to_owned()],
            )
        };
        args.extend(strings(&n["args"]));
        return Ok(Launch {
            command,
            args,
            env: env(n),
            download: None,
        });
    }
    if let Some(u) = d.get("uvx") {
        let package = u["package"].as_str().ok_or("its `uvx` names no package")?;
        let mut args = vec![package.to_owned()];
        args.extend(strings(&u["args"]));
        return Ok(Launch {
            command: "uvx".to_owned(),
            args,
            env: env(u),
            download: None,
        });
    }
    if let Some(b) = d.get("binary") {
        let here = platform();
        let Some(build) = b.get(&here) else {
            let known: Vec<&str> = b
                .as_object()
                .map(|m| m.keys().map(String::as_str).collect())
                .unwrap_or_default();
            return Err(format!(
                "it has no build for {here} (it has: {})",
                known.join(", ")
            ));
        };
        let archive = build["archive"]
            .as_str()
            .ok_or("its binary names no `archive`")?;
        let file = archive.rsplit('/').next().unwrap_or_default();
        if [".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".tar.zst"]
            .iter()
            .any(|ext| file.ends_with(ext))
        {
            return Err(format!(
                "its {here} build is {file}, and Orrery unpacks .zip, .tar and .tar.gz only: unpack it yourself, then add it from a local registry file under `local`"
            ));
        }
        let cmd = build["cmd"].as_str().ok_or("its binary names no `cmd`")?;
        let cmd = cmd
            .trim_start_matches("./")
            .trim_start_matches(".\\")
            .replace('\\', "/");
        return Ok(Launch {
            command: format!("{AGENT_DIR}/{cmd}"),
            args: strings(&build["args"]),
            env: env(build),
            download: Some((
                archive.to_owned(),
                build["sha256"].as_str().map(str::to_owned),
            )),
        });
    }
    Err("its registry entry names no way to start it".to_owned())
}

fn on_path(program: &str) -> bool {
    let exts: Vec<String> = <orrery_platform::Os as orrery_platform::Shell>::exe_extensions();
    std::env::var_os("PATH").is_some_and(|dirs| {
        std::env::split_paths(&dirs).any(|dir| {
            exts.iter()
                .any(|ext| dir.join(format!("{program}{ext}")).is_file())
        })
    })
}

/// The `acp` extension's program: installed (user, then workspace layer), or
/// staged where this build keeps its extensions.
fn program(cli: &Cli) -> Option<PathBuf> {
    let exe = format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX);
    let mut dirs = Vec::new();
    if let Some(user) = orrery_config::layer::user_dir() {
        dirs.push(user.join("extensions").join("acp"));
    }
    if let Some(ws) = &cli.workspace {
        dirs.push(ws.join(".orrery").join("extensions").join("acp"));
    }
    for source in crate::cmd::install::extension_sources(cli).unwrap_or_default() {
        dirs.push(source.join("acp"));
    }
    // The test-only shipped folder (decision 0069).
    if let Some(shipped) = std::env::var_os("ORRERY_SHIPPED_DIR").filter(|d| !d.is_empty()) {
        dirs.push(PathBuf::from(shipped).join("acp"));
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// A listing description inside the rules: one sentence, 20 to 140
/// characters, a capital first and a full stop last.
pub(crate) fn description_of(entry: &Value) -> String {
    let name = entry["name"].as_str().unwrap_or("This agent");
    let raw = entry["description"].as_str().unwrap_or_default().trim();
    let first = raw
        .split(". ")
        .next()
        .unwrap_or_default()
        .trim_end_matches('.');
    let mut d: String = first.replace('`', "").chars().take(120).collect();
    if d.chars().count() < 20 {
        d = format!("{name}, an ACP agent, in Orrery's chat");
    }
    let mut chars = d.chars();
    let d = match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => d,
    };
    format!("{}.", d.trim_end())
}

fn title_of(entry: &Value, id: &str) -> String {
    let t: String = entry["name"]
        .as_str()
        .unwrap_or(id)
        .chars()
        .take(32)
        .collect();
    let t = t.trim_end_matches('.').trim().to_owned();
    if t.chars().count() < 2 {
        id.to_owned()
    } else {
        t
    }
}

fn toml_str(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

/// The package's `orrery.toml`.
pub(crate) fn manifest(id: &str, entry: &Value, launch: &Launch) -> String {
    let version = entry["version"]
        .as_str()
        .filter(|v| v.split('.').count() == 3 && v.split('.').all(|n| n.parse::<u64>().is_ok()))
        .unwrap_or("0.0.0");
    let program = Path::new(&launch.command)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&launch.command)
        .to_owned();
    // The registry's id: `gemini` installs as `gemini-acp`.
    let source = entry["id"].as_str().unwrap_or(id);
    format!(
        r#"# Written by `orrery install acp:{source}` (decision 0126): the ACP agent
# `{source}`, run by the `acp` extension's program as the provider `{id}`.
api = "orrery-ext/1"
runtime = "process"

[extension]
id = {id_s}
version = {version_s}

[provides]
providers = [{id_s}]

# The agent's own launcher, and the files it may ask Orrery to read or write.
[requires]
spawn = [{program_s}]
read = ["$WORKSPACE/**"]
write = ["$WORKSPACE/**"]

[process]
command = "./{PROGRAM}"
channel = "pipe"

[listing]
title = {title_s}
description = {desc_s}
"#,
        id_s = toml_str(id),
        version_s = toml_str(version),
        program_s = toml_str(&program),
        title_s = toml_str(&title_of(entry, id)),
        desc_s = toml_str(&description_of(entry)),
    )
}

fn write_package(
    dir: &Path,
    id: &str,
    entry: &Value,
    launch: &Launch,
    program: &Path,
) -> std::io::Result<()> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    std::fs::create_dir_all(dir)?;
    if let Some((url, sha256)) = &launch.download {
        fetch_binary(&dir.join(AGENT_DIR), url, sha256.as_deref())
            .map_err(std::io::Error::other)?;
    }
    std::fs::write(dir.join("orrery.toml"), manifest(id, entry, launch))?;
    let spec = json!({
        "id": id,
        "title": title_of(entry, id),
        "command": launch.command,
        "args": launch.args,
        "env": launch.env,
    });
    std::fs::write(
        dir.join("agent.json"),
        serde_json::to_string_pretty(&spec).unwrap_or_default(),
    )?;
    let exe = format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX);
    std::fs::copy(program, dir.join(exe))?;
    Ok(())
}

/// Download a binary agent into `into`, check its SHA-256 when the
/// registry gives one, and unpack it when it is a zip.
fn fetch_binary(into: &Path, url: &str, sha256: Option<&str>) -> Result<(), String> {
    use sha2::Digest;
    let bytes = match crate::cmd::install::Https.get(url, None)? {
        Reply::Body { bytes, .. } => bytes,
        Reply::NotModified => return Err(format!("{url} answered 304 to a plain request")),
    };
    if let Some(want) = sha256 {
        let got = hex_of(&sha2::Sha256::digest(&bytes));
        if !got.eq_ignore_ascii_case(want) {
            return Err(format!(
                "{url} does not match the registry's SHA-256 ({got}, not {want})"
            ));
        }
    }
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    if url.ends_with(".zip") {
        return orrery_registry::unpack_zip(&bytes, into);
    }
    if [".tar", ".tar.gz", ".tgz"]
        .iter()
        .any(|ext| url.ends_with(ext))
    {
        return orrery_registry::unpack_tar(&bytes, into);
    }
    let name = url
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("agent");
    let path = into.join(name);
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    let _ = <orrery_platform::Os as orrery_platform::Files>::set_executable(&path);
    Ok(())
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npx_uvx_and_local_entries_start_their_way() {
        let uvx = json!({ "distribution": { "uvx": { "package": "fast-agent-acp==0.10.1", "args": ["-x"] } } });
        let l = launch_of(&uvx, false).expect("uvx");
        assert_eq!(
            (l.command.as_str(), l.args),
            (
                "uvx",
                vec!["fast-agent-acp==0.10.1".to_owned(), "-x".to_owned()]
            )
        );
        let npx = json!({ "distribution": { "npx": { "package": "pi-acp@0.0.34" } } });
        let l = launch_of(&npx, false).expect("npx");
        assert!(l.args.contains(&"pi-acp@0.0.34".to_owned()));
        let local = json!({ "distribution": { "local": { "cmd": "/x/agent", "args": [] } } });
        assert!(
            launch_of(&local, false).is_err(),
            "the public registry cannot name a local command"
        );
        assert_eq!(launch_of(&local, true).expect("local").command, "/x/agent");
        let none = json!({ "distribution": { "binary": {} } });
        assert!(
            launch_of(&none, false)
                .unwrap_err()
                .contains("no build for")
        );
        let here = platform();
        let zip = json!({ "distribution": { "binary": { here.clone(): {
            "archive": "https://x/mytool.zip", "cmd": "./mytool-package\\mytool.exe", "args": ["acp"], "sha256": "ab" } } } });
        let l = launch_of(&zip, false).expect("a zip");
        assert_eq!(l.command, "agent/mytool-package/mytool.exe");
        assert_eq!(
            l.download,
            Some(("https://x/mytool.zip".to_owned(), Some("ab".to_owned())))
        );
        let bz2 = json!({ "distribution": { "binary": { here.clone(): {
            "archive": "https://x/mytool.tar.bz2", "cmd": "./mytool" } } } });
        assert!(
            launch_of(&bz2, false)
                .unwrap_err()
                .contains(".zip, .tar and .tar.gz only")
        );
        let tgz = json!({ "distribution": { "binary": { here: {
            "archive": "https://x/mytool.tar.gz", "cmd": "./mytool" } } } });
        assert!(launch_of(&tgz, false).unwrap().command.ends_with("/mytool"));
    }

    /// An agent named like one of Orrery's own installs beside it, never as it.
    #[test]
    fn an_agent_named_like_one_of_ours_installs_under_its_own_id() {
        assert_eq!(installed_id("gemini"), "gemini-acp");
        assert_eq!(installed_id("claude-code"), "claude-code-acp");
        assert_eq!(installed_id("mytool"), "mytool");
    }

    #[test]
    fn the_manifest_passes_the_listing_rules_and_parses() {
        let entry = json!({ "id": "pi-acp", "name": "pi ACP", "version": "0.0.34",
            "description": "ACP adapter for pi coding agent" });
        let launch = Launch {
            command: "npx".into(),
            args: vec![],
            env: Default::default(),
            download: None,
        };
        let text = manifest("pi-acp", &entry, &launch);
        let parsed = orrery_ext_api::ExtensionManifest::from_toml_str(&text, "orrery.toml")
            .expect("it parses");
        let (title, description) = (
            parsed.listing.title.expect("a title"),
            parsed.listing.description.expect("a description"),
        );
        let problems = orrery_ext_api::manifest::listing_problems(&title, &description);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            description_of(&json!({ "name": "X", "description": "short" })),
            "X, an ACP agent, in Orrery's chat."
        );
    }
}
