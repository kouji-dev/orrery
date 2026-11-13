//! What an agent says it offers between turns: its commands and its model
//! choice (ACP's `available_commands_update` and `configOptions`). Kept as it
//! arrives, so a turn and the model picker read it.

use agent_client_protocol::v1::schema::{
    AvailableCommand, AvailableCommandInput, SessionConfigKind, SessionConfigOption,
    SessionConfigOptionCategory, SessionConfigSelectOptions, SessionUpdate,
};
use orrery_provider::{AgentCommand, ModelInfo};

/// The agent's offers, as last said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offers {
    /// Its commands.
    pub commands: Vec<AgentCommand>,
    /// Its `configOptions`.
    pub options: Vec<SessionConfigOption>,
}

/// Its commands as Orrery's.
#[must_use]
pub fn commands_of(listed: &[AvailableCommand]) -> Vec<AgentCommand> {
    listed
        .iter()
        .map(|c| AgentCommand {
            name: c.name.trim_start_matches('/').to_owned(),
            description: c.description.clone(),
            hint: match &c.input {
                Some(AvailableCommandInput::Unstructured(i)) => Some(i.hint.clone()),
                _ => None,
            },
        })
        .collect()
}

impl Offers {
    /// Take in one `session/update`, if it is one of these. Whether it was.
    pub fn update(&mut self, update: &SessionUpdate) -> bool {
        match update {
            SessionUpdate::AvailableCommandsUpdate(u) => {
                self.commands = commands_of(&u.available_commands);
                true
            }
            SessionUpdate::ConfigOptionUpdate(u) => {
                self.options.clone_from(&u.config_options);
                true
            }
            _ => false,
        }
    }

    fn model_option(&self) -> Option<&SessionConfigOption> {
        self.options
            .iter()
            .find(|o| o.category == Some(SessionConfigOptionCategory::Model))
            .or_else(|| self.options.iter().find(|o| o.id.to_string() == "model"))
    }

    /// The models it offers, and the one in use.
    #[must_use]
    pub fn models(&self) -> (Vec<ModelInfo>, Option<String>) {
        let Some(SessionConfigKind::Select(select)) = self.model_option().map(|o| &o.kind) else {
            return (Vec::new(), None);
        };
        let flat: Vec<_> = match &select.options {
            SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect(),
            SessionConfigSelectOptions::Grouped(groups) => {
                groups.iter().flat_map(|g| g.options.iter()).collect()
            }
            _ => Vec::new(),
        };
        let models = flat
            .into_iter()
            .map(|o| ModelInfo {
                id: o.value.to_string(),
                label: Some(o.name.clone()),
                context_window: None,
                max_output: None,
            })
            .collect();
        (models, Some(select.current_value.to_string()))
    }

    /// The option to set for another model, if it takes one.
    #[must_use]
    pub fn model_setting(&self) -> Option<String> {
        self.model_option()
            .filter(|o| matches!(o.kind, SessionConfigKind::Select(_)))
            .map(|o| o.id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn options(value: serde_json::Value) -> Vec<SessionConfigOption> {
        serde_json::from_value(value).expect("config options")
    }

    #[test]
    fn config_options_name_the_models_and_how_to_pick_one() {
        let offers = Offers {
            options: options(json!([
                { "id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": "ask", "options": [] },
                { "id": "llm", "name": "Model", "category": "model", "type": "select", "currentValue": "fast", "options": [
                    { "group": "small", "name": "Small ones", "options": [{ "value": "fast", "name": "Fast" }] },
                    { "group": "big", "name": "Big ones", "options": [{ "value": "large", "name": "Large" }] },
                ] },
            ])),
            ..Offers::default()
        };
        let (models, current) = offers.models();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["fast", "large"]);
        assert_eq!(current.as_deref(), Some("fast"));
        assert_eq!(offers.model_setting().as_deref(), Some("llm"));
        assert_eq!(Offers::default().model_setting(), None);
    }

    #[test]
    fn commands_arrive_in_an_update() {
        let mut offers = Offers::default();
        let update: SessionUpdate = serde_json::from_value(json!({
            "sessionUpdate": "available_commands_update", "availableCommands": [
            { "name": "review", "description": "Review the diff", "input": { "hint": "<branch>" } } ] }))
        .expect("update");
        assert!(offers.update(&update));
        assert_eq!(offers.commands[0].hint.as_deref(), Some("<branch>"));
    }
}
