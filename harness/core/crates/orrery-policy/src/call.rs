//! What is being asked for, in the shape a rule can match.

use std::collections::BTreeMap;
use std::path::Path;

use orrery_proto::{Aspect, CallId};

use crate::r#match::{key, real_path, slashed};
use crate::parse::aspect_word;

/// One thing a subject wants to do, before anything has decided about it.
///
/// Deliberately flat and owned: [`crate::PolicyEngine::check`] is a sync, pure
/// `fn`, so it can never fetch anything it was not handed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCall {
    /// The call this belongs to, so a token can be tied to it and revoked with it.
    pub call: CallId,
    /// What is being asked for.
    pub aspect: Aspect,
    /// The main target: a tool id, a path, a host, a command, a memory scope.
    pub target: String,
    /// The tool's own specifier, when there is one — the command line of a
    /// `shell.exec`, say.
    pub specifier: Option<String>,
    /// Named inputs a `param:` term can match.
    pub params: BTreeMap<String, String>,
    /// For a command: whether it runs in a folder outside the workspace ([`Self::in_folder`]). An allow then covers it only
    /// when it names the folder or allows every command.
    pub elsewhere: bool,
    /// For a command: the folder of the workspace it runs in, when that is not where the session works: from there, or in full
    /// when it is not below it. The same line can do something else there.
    pub below: Option<String>,
}

/// The input a command's folder is matched as: `spawn(git *, param:cwd=../other)`.
pub(crate) const CWD: &str = "cwd";

impl PendingCall {
    /// A call with an aspect and a target.
    #[must_use]
    pub fn new(aspect: Aspect, target: impl Into<String>) -> Self {
        Self {
            call: CallId::new(),
            aspect,
            target: target.into(),
            specifier: None,
            params: BTreeMap::new(),
            elsewhere: false,
            below: None,
        }
    }

    /// Tie this to an existing call, so its token is revoked with the call.
    #[must_use]
    pub fn in_call(mut self, call: CallId) -> Self {
        self.call = call;
        self
    }

    /// Add the tool's own specifier.
    #[must_use]
    pub fn with_specifier(mut self, specifier: impl Into<String>) -> Self {
        self.specifier = Some(specifier.into());
        self
    }

    /// Add a named input.
    #[must_use]
    pub fn with_param(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.insert(key.into(), value.into());
        self
    }

    /// Say which folder a command runs in: `folder`, as [`real_path`] gave it, and whether that is below one of `roots`. The
    /// last one is where the session works.
    #[must_use]
    pub fn in_folder(mut self, folder: &Path, roots: &[&Path]) -> Self {
        let (here, shown) = (key(folder), slashed(folder));
        let roots: Vec<String> = roots
            .iter()
            .map(|root| key(&real_path(&root.to_string_lossy(), Path::new(""))))
            .collect();
        let below = |root: &String| Path::new(&here).strip_prefix(root).ok();
        self.elsewhere = !roots.iter().any(|root| below(root).is_some());
        self.below = match roots.last().and_then(below) {
            _ if self.elsewhere => None,
            None => Some(shown.clone()),
            Some(rest) => match rest.components().count() {
                0 => None,
                // Its own capitals, which the key does not have.
                deep => {
                    let mut names: Vec<_> = shown.rsplit('/').take(deep).collect();
                    names.reverse();
                    Some(names.join("/"))
                }
            },
        };
        self.with_param(CWD, shown)
    }

    /// Its folder, when that is outside the workspace: what a person has to see beside the command.
    pub(crate) fn outside(&self) -> Option<&str> {
        self.params
            .get(CWD)
            .filter(|_| self.elsewhere)
            .map(String::as_str)
    }

    /// Its folder as words for a person, on one line: "in `<folder>`, outside the workspace: ", "in `<folder>`: " for one in
    /// it, or nothing.
    pub(crate) fn place(&self) -> String {
        let plain = |f: &str| f.replace(|c: char| c.is_control() || c == '`', "?");
        match (self.outside(), &self.below) {
            (Some(f), _) => format!("in `{}`, outside the workspace: ", plain(f)),
            (None, Some(f)) => format!("in `{}`: ", plain(f)),
            (None, None) => String::new(),
        }
    }

    /// Calling a namespaced tool.
    #[must_use]
    pub fn tool(id: impl Into<String>) -> Self {
        Self::new(Aspect::Tool, id)
    }

    /// Reading a path.
    #[must_use]
    pub fn read(path: impl Into<String>) -> Self {
        Self::new(Aspect::Read, path)
    }

    /// Writing a path.
    #[must_use]
    pub fn write(path: impl Into<String>) -> Self {
        Self::new(Aspect::Write, path)
    }

    /// Creating a process.
    #[must_use]
    pub fn spawn(command: impl Into<String>) -> Self {
        Self::new(Aspect::Spawn, command)
    }

    /// Reaching a host.
    #[must_use]
    pub fn net(domain: impl Into<String>) -> Self {
        Self::new(Aspect::Net, domain)
    }

    /// Using a named credential. The **name**: there is never a value here.
    #[must_use]
    pub fn creds(name: impl Into<String>) -> Self {
        Self::new(Aspect::Creds, name)
    }

    /// The rule-grammar form, which is what an audit record and an explanation
    /// both print: `write(./src/main.rs)`.
    #[must_use]
    pub fn match_text(&self) -> String {
        let word = aspect_word(self.aspect);
        match &self.specifier {
            Some(spec) => format!("{word}({}: {spec})", self.target),
            None => format!("{word}({})", self.target),
        }
    }
}

impl PendingCall {
    /// What the audit keeps of this call. A command line can carry a secret
    /// (`curl -H "Authorization: Bearer …"`), so for `spawn` it keeps the
    /// program and a digest of the whole line: `spawn(curl … blake3:…)`.
    /// The digest still tells two runs of one line apart.
    #[must_use]
    pub fn audit_text(&self) -> String {
        if self.aspect != Aspect::Spawn {
            return self.match_text();
        }
        let program = self.target.split_whitespace().next().unwrap_or_default();
        let digest = orrery_audit::Digest::of_bytes(self.target.as_bytes());
        let place = self
            .outside()
            .or(self.below.as_deref())
            .map_or_else(String::new, |f| format!(" in {f}"));
        format!("spawn({program} … {digest}){place}")
    }
}

impl std::fmt::Display for PendingCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.match_text())
    }
}
