//! `ui/notify` and `ui/status` (decision 0083 §2–3): the host's own toast and
//! status line, labelled with the extension, drawn by the client's
//! [`UiPort`](super::UiPort).

use orrery_ext_api::facades::UiFacade;
use orrery_ext_api::wire::{NotifyLevel, UiNotifyParams, UiStatusParams};

use super::HostFacades;

#[async_trait::async_trait]
impl UiFacade for HostFacades {
    async fn notify(&self, ext: &str, params: UiNotifyParams) -> Result<(), String> {
        match self.ports.ui() {
            Some(ui) => ui.notify(ext, params.level, &params.text),
            // No client: stderr, which a script reads beside the json stream.
            None => eprintln!("{ext}: {}{}", level_word(params.level), params.text),
        }
        Ok(())
    }

    async fn status(&self, ext: &str, params: UiStatusParams) -> Result<(), String> {
        // No client, no status line: latest-only state with nobody to read it.
        if let Some(ui) = self.ports.ui() {
            ui.status(ext, &params.key, params.text.as_deref());
        }
        Ok(())
    }
}

fn level_word(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::Warn => "warning: ",
        NotifyLevel::Error => "error: ",
        _ => "",
    }
}
