//! Decision 0032 §4: the brief writer states a budget only when the producer
//! asked for one, and never picks one on its own.

use orrery_ext_subagents::BRIEF_PROMPT;

#[test]
fn the_brief_prompt_states_a_budget_only_when_asked() {
    assert!(
        BRIEF_PROMPT.contains("Never pick a limit on your"),
        "{BRIEF_PROMPT}"
    );
    assert!(
        BRIEF_PROMPT.contains("Only when the task or the spawn call asks"),
        "{BRIEF_PROMPT}"
    );
    assert!(
        BRIEF_PROMPT.contains("When no limit was asked for, write no budget"),
        "{BRIEF_PROMPT}"
    );
    assert!(
        BRIEF_PROMPT.contains("budget: max_turns="),
        "the line's form is still given: {BRIEF_PROMPT}"
    );
    assert!(
        !BRIEF_PROMPT.contains("If the task needs more or"),
        "the old invitation to pick one is gone: {BRIEF_PROMPT}"
    );
}
