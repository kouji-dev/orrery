//! Decision 0032 §4: core's brief prompt states a budget only when the
//! producer asked for one, and never picks one on its own.

use orrery_agents::DEFAULT_BRIEF_PROMPT;

#[test]
fn the_core_brief_prompt_states_a_budget_only_when_asked() {
    assert!(
        DEFAULT_BRIEF_PROMPT.contains("never pick a limit on your own"),
        "{DEFAULT_BRIEF_PROMPT}"
    );
    assert!(
        DEFAULT_BRIEF_PROMPT.contains("Only when the task or the spawn call asked"),
        "{DEFAULT_BRIEF_PROMPT}"
    );
    assert!(
        DEFAULT_BRIEF_PROMPT.contains("16 turns"),
        "{DEFAULT_BRIEF_PROMPT}"
    );
    assert!(
        !DEFAULT_BRIEF_PROMPT.contains("If the task needs a different allowance"),
        "the old invitation to pick one is gone: {DEFAULT_BRIEF_PROMPT}"
    );
}
