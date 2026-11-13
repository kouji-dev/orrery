//! `/handoff [<machine>] [include | skip]`: move this session to another
//! machine on the account, with its uncommitted work (platform decision
//! 0014 §9). The flow is `orrery-node`'s (`flows/handoff.rs`), beside the move
//! it asks for; a build without the `cloud` feature refuses it here.

use super::{FlowError, Flows};

impl Flows {
    pub(super) async fn handoff(&self, arg: Option<&str>) -> Result<String, FlowError> {
        #[cfg(not(feature = "cloud"))]
        {
            let _ = arg;
            Err(FlowError::Said(
                "this `orrery` was built without the `cloud` feature: `/handoff` moves a session between machines on Orrery Cloud (harness decision 0059)".to_owned(),
            ))
        }
        #[cfg(feature = "cloud")]
        {
            (crate::cmd::cluster::hooks().handoff)(self, arg).await
        }
    }
}
