//! What a server's tools are, known without a handshake (decision 0084 §7).
//!
//! As the offers cache does for an extension: a server's `tools/list` answer
//! is kept at `<dir>/mcp.<name>-<hash>.json`, the hash being blake3 over how
//! the server is reached (its command, arguments, directory and environment,
//! or its URL and headers) and whether it signs in. A lazy server registers its
//! tools from the entry and is connected only when one is called; a changed
//! declaration has another hash, so its tools are asked for again. The cache
//! is best effort: an entry that cannot be read is a miss.

use std::path::{Path, PathBuf};

use crate::client::McpTool;
use crate::health::ServerSpec;

/// The on-disk tool-metadata cache. The harness puts it under its state
/// directory (`<state>/cache/mcp-tools`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCache {
    dir: PathBuf,
}

impl ToolCache {
    /// A cache in `dir`. Nothing is created until something is stored.
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Where it lives.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The hash an entry is keyed by. Header values and environment are hashed,
    /// never written.
    #[must_use]
    pub fn key(spec: &ServerSpec) -> String {
        let described = format!("{}\0{:?}\0{}", spec.name, spec.transport, spec.oauth);
        blake3::hash(described.as_bytes()).to_hex().to_string()
    }

    fn entry(&self, spec: &ServerSpec) -> PathBuf {
        self.dir
            .join(format!("mcp.{}-{}.json", spec.name, Self::key(spec)))
    }

    /// The tools kept for this declaration, if any.
    #[must_use]
    pub fn load(&self, spec: &ServerSpec) -> Option<Vec<McpTool>> {
        let text = std::fs::read_to_string(self.entry(spec)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Keep what the server just listed, replacing entries of older
    /// declarations of the same server.
    ///
    /// # Errors
    ///
    /// When the directory or the file cannot be written.
    pub fn store(&self, spec: &ServerSpec, tools: &[McpTool]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let entry = self.entry(spec);
        let prefix = format!("mcp.{}-", spec.name);
        if let Ok(old) = std::fs::read_dir(&self.dir) {
            for file in old.flatten() {
                let name = file.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(&prefix) && file.path() != entry {
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }
        let text = serde_json::to_string(tools).map_err(std::io::Error::other)?;
        let partial = entry.with_extension("json.part");
        std::fs::write(&partial, text)?;
        std::fs::rename(partial, entry)
    }
}

#[cfg(test)]
mod tests {
    use super::ToolCache;
    use crate::client::McpTool;
    use crate::health::ServerSpec;
    use crate::transport::{HttpSpec, StdioSpec};
    use orrery_proto::Layer;

    #[test]
    fn an_entry_is_read_back_and_a_changed_declaration_misses() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ToolCache::new(dir.path());
        let spec = ServerSpec::stdio("notes", StdioSpec::new("notes-mcp"), Layer::User);
        assert_eq!(cache.load(&spec), None);

        let tools = vec![McpTool {
            name: "echo".into(),
            description: "says it back".into(),
            input_schema: serde_json::json!({ "type": "object" }),
        }];
        cache.store(&spec, &tools).unwrap();
        assert_eq!(cache.load(&spec), Some(tools.clone()));

        let changed = ServerSpec::stdio(
            "notes",
            StdioSpec::new("notes-mcp").arg("--v2"),
            Layer::User,
        );
        assert_eq!(cache.load(&changed), None);
        cache.store(&changed, &tools).unwrap();
        // The older declaration's entry is gone.
        assert_eq!(cache.load(&spec), None);

        let http = ServerSpec::http("notes", HttpSpec::new("https://m/mcp"), Layer::User);
        assert_ne!(ToolCache::key(&http), ToolCache::key(&spec));
    }
}
