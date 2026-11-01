//! `tools/hide` and `tools/show` (decision 0082 §1), over the session's
//! [`Hides`](orrery_tools::Hides).

use orrery_ext_api::facades::ToolsFacade;

use super::{HostFacades, ext_id};

#[async_trait::async_trait]
impl ToolsFacade for HostFacades {
    async fn hide(&self, ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        self.deps
            .hides
            .hide(&ext_id(ext)?, &tools)
            .map_err(|e| format!("`tools/hide`: {e}"))?;
        Ok(self.visible())
    }

    async fn show(&self, ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        self.deps
            .hides
            .show(&ext_id(ext)?, &tools)
            .map_err(|e| format!("`tools/show`: {e}"))?;
        Ok(self.visible())
    }
}

impl HostFacades {
    /// The registry's tools no extension hides now.
    fn visible(&self) -> Vec<String> {
        let registry = self.deps.kernel.registry();
        registry
            .entries()
            .filter(|e| !self.deps.hides.hidden(&e.r#ref))
            .map(|e| e.r#ref.to_string())
            .collect()
    }
}
