//! `/ui` (decision 0088 §1, plan 41 W2.3): what is placed, and the person's
//! moves, hides and saves, each written as `[ui.placements."<id>"] placement`
//! in the user layer (decision 0003), and applied to this session at once.
//! `/ext restart <id>`: what a `stopped` surface tells the person to run
//! (decision 0089 §2).

use orrery_proto::Placement;

use super::{FlowError, Flows};

/// What `/ui` was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum UiAction {
    /// No arguments: the list.
    List,
    /// `move <id> <placement>`.
    Move(String, Placement),
    /// `hide <id>`: `placement = "hidden"`.
    Hide(String),
    /// `save <id>`: its placement now, as config.
    Save(String),
}

const USAGE: &str = "`/ui` lists what is placed; `/ui move <id> <placement>`, `/ui hide <id>` or `/ui save <id>` writes `[ui.placements.\"<id>\"]`";

/// Read `/ui`'s arguments.
pub(super) fn parse(arg: Option<&str>) -> Result<UiAction, String> {
    let words: Vec<&str> = arg.unwrap_or_default().split_whitespace().collect();
    let names = || Placement::ALL.map(Placement::as_str).join(", ");
    match words.as_slice() {
        [] => Ok(UiAction::List),
        ["move", id, to] => Placement::parse(to)
            .map(|p| UiAction::Move((*id).to_owned(), p))
            .ok_or_else(|| format!("`{to}` is not a placement: use one of {}", names())),
        ["move", ..] => Err(format!(
            "`/ui move <id> <placement>`, the placement one of {}",
            names()
        )),
        ["hide", id] => Ok(UiAction::Hide((*id).to_owned())),
        ["save", id] => Ok(UiAction::Save((*id).to_owned())),
        _ => Err(USAGE.to_owned()),
    }
}

/// The config key `/ui` writes for `id`.
pub(super) fn key(id: &str) -> Result<String, String> {
    if id.contains('"') {
        return Err(format!(
            "`{id}`: an id with a `\"` cannot be a config key; the owner shows it under another id"
        ));
    }
    Ok(format!("ui.placements.\"{id}\".placement"))
}

impl Flows {
    /// `/ui [move <id> <placement> | hide <id> | save <id>]`.
    pub(super) async fn ui(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let placed = self.publisher.placements();
        let (id, to) = match parse(arg).map_err(FlowError::Said)? {
            UiAction::List => return Ok(list(&placed)),
            UiAction::Move(id, to) => (id, to),
            UiAction::Hide(id) => (id, Placement::Hidden),
            UiAction::Save(id) => {
                let Some(now) = placed.iter().find(|p| p.id == id).map(|p| p.placement) else {
                    return Err(FlowError::Said(format!(
                        "nothing is placed under `{id}`: `/ui` lists the ids; `/ui move {id} <placement>` writes one ahead of time"
                    )));
                };
                (id, now)
            }
        };
        let key = key(&id).map_err(FlowError::Said)?;
        let mut user = self.config.user_config()?;
        user.set_key(&key, &format!("\"{to}\""))?;
        user.save()?;
        self.publisher.move_placement(&id, to);
        let now = if placed.iter().any(|p| p.id == id) {
            ""
        } else {
            " Nothing is placed under it yet."
        };
        Ok(format!(
            "`{id}` goes to **{to}** (`[ui.placements.\"{id}\"] placement` in `{}`).{now} Remove the key to give its owner the choice back.\n",
            user.path().display()
        ))
    }
}

const EXT_USAGE: &str =
    "`/ext restart <id>` restarts a stopped extension; `orrery ext list` names the ids";

/// Read `/ext`'s arguments: the id to restart.
pub(super) fn parse_ext(arg: Option<&str>) -> Result<String, String> {
    match arg
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["restart", id] => Ok((*id).to_owned()),
        _ => Err(EXT_USAGE.to_owned()),
    }
}

impl Flows {
    /// `/ext restart <id>`: stop the extension's process, forget its crashes,
    /// start it again. Its `Restarted` life event flips what it placed back
    /// to live (`follow_life`).
    pub(super) async fn ext(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let id = parse_ext(arg).map_err(FlowError::Said)?;
        match self.switcher.harness().restart_extension(&id).await {
            Some(Ok(())) => Ok(format!(
                "`{id}` restarted; what it placed is live again.
"
            )),
            Some(Err(why)) => Err(FlowError::Said(format!(
                "`{id}` did not come back up: {why}. `orrery ext show {id}` has its output; fix it, then `/ext restart {id}` again"
            ))),
            None => Err(FlowError::Said(format!(
                "`{id}` is not a process extension loaded in this session: `orrery ext list` names the extensions and their ids. A linked extension runs in the harness and has no process to restart"
            ))),
        }
    }
}

/// The list: id, placement, owner, state.
fn list(placed: &[orrery_proto::Placed]) -> String {
    if placed.is_empty() {
        return format!("Nothing is placed. {USAGE}.\n");
    }
    let mut out = String::from("| id | placement | owner | state |\n|---|---|---|---|\n");
    for p in placed {
        let state = match p.state {
            orrery_proto::PlacedState::Live => "live",
            orrery_proto::PlacedState::Loading => "loading",
            orrery_proto::PlacedState::Stopped => "stopped",
            _ => "?",
        };
        out.push_str(&format!(
            "| `{}` | {} | {} | {state} |\n",
            p.id, p.placement, p.owner
        ));
    }
    out.push_str(&format!("\n{USAGE}.\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_forms_parse_and_a_mistake_says_the_fix() {
        assert_eq!(parse(None), Ok(UiAction::List));
        assert_eq!(
            parse(Some("move ci.watch pane.left")),
            Ok(UiAction::Move("ci.watch".into(), Placement::PaneLeft))
        );
        assert_eq!(parse(Some("hide ci")), Ok(UiAction::Hide("ci".into())));
        assert_eq!(parse(Some("save ci")), Ok(UiAction::Save("ci".into())));
        let wrong = parse(Some("move ci sideways")).unwrap_err();
        assert!(
            wrong.contains("pane.left") && wrong.contains("hidden"),
            "{wrong}"
        );
        assert!(parse(Some("drop ci")).unwrap_err().contains("/ui move"));
    }

    /// The key `/ui` writes is the one the config reader takes: the file alone
    /// reproduces the move.
    #[test]
    fn the_written_key_is_read_back_as_the_placement() {
        let dir = tempfile::tempdir().unwrap();
        let mut user =
            orrery_config::edit::UserConfig::open(dir.path().join("config.toml")).unwrap();
        user.set_key(&key("ci.watch").unwrap(), "\"band\"").unwrap();
        user.save().unwrap();
        let text = std::fs::read_to_string(user.path()).unwrap();
        assert!(
            text.contains("[ui.placements.\"ci.watch\"]") && text.contains("placement = \"band\""),
            "{text}"
        );
        assert!(key("a\"b").is_err());
    }

    #[test]
    fn ext_takes_restart_and_an_id_and_anything_else_says_the_usage() {
        assert_eq!(parse_ext(Some("restart ci-watch")), Ok("ci-watch".into()));
        for wrong in [None, Some("restart"), Some("stop ci"), Some("restart a b")] {
            let said = parse_ext(wrong).unwrap_err();
            assert!(
                said.contains("/ext restart <id>") && said.contains("orrery ext list"),
                "{said}"
            );
        }
    }

    #[test]
    fn the_list_names_id_placement_owner_and_state() {
        let placed = orrery_proto::Placed {
            matches: None,
            id: "ci".into(),
            placement: Placement::PaneRight,
            owner: "ext:ci-watch".into(),
            title: None,
            state: orrery_proto::PlacedState::Stopped,
            fallback: None,
        };
        let out = list(&[placed]);
        assert!(
            out.contains("| `ci` | pane.right | ext:ci-watch | stopped |"),
            "{out}"
        );
        assert!(list(&[]).starts_with("Nothing is placed"));
    }
}
