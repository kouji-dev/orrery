//! Every chord of the desktop's presets (`desktop/ui/keys.ts`, VS Code and IntelliJ) is one the window can spell:
//! the key press that makes it on a US keyboard, named as the window's `key_down` names it (a named key by
//! `vk_name`; a character as `ToUnicode` types it with ctrl and alt taken out and shift left in), then `chord_name`.
//! A preset chord the window cannot spell never reaches the shell while a view or a terminal has the keys.

use std::sync::LazyLock;

use orrery_app::window::{chord_name, vk_name};

/// Read when it runs: `include_str!` would build this program again for each change of a chord.
static KEYS_TS: LazyLock<String> = LazyLock::new(|| {
    let repo = orrery_app::bundles::checkout(env!("CARGO_MANIFEST_DIR")).unwrap();
    std::fs::read_to_string(repo.join("harness/clients/desktop/ui/keys.ts")).unwrap()
});

/// The chords of both presets, `alt+${n}` written out.
fn preset_chords() -> Vec<String> {
    let start = KEYS_TS.find("const VSCODE").expect("keys.ts has VSCODE");
    let end = KEYS_TS
        .find("export const PRESETS")
        .expect("keys.ts has PRESETS");
    let mut out: Vec<String> = KEYS_TS[start..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|s| ["ctrl+", "alt+", "shift+"].iter().any(|m| s.starts_with(m)))
        .map(|s| s.replace("\\\\", "\\"))
        .collect();
    assert!(
        KEYS_TS[start..end].contains("`alt+${n}`"),
        "keys.ts no longer spells tab-N as alt+${{n}}: update this test"
    );
    out.extend((1..=9).map(|n| format!("alt+{n}")));
    out.sort();
    out.dedup();
    out
}

/// What the window's `chord_name` makes of the key press that `chord` asks for.
fn spelled(chord: &str) -> String {
    let parts: Vec<&str> = chord.split('+').collect();
    let (mods, key) = parts.split_at(parts.len() - 1);
    let (ctrl, alt, shift) = (
        mods.contains(&"ctrl"),
        mods.contains(&"alt"),
        mods.contains(&"shift"),
    );
    let vk = match key[0] {
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "enter" => Some(0x0D),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        f if f.len() > 1 && f.starts_with('f') => f[1..].parse::<u16>().ok().map(|n| 0x6F + n),
        _ => None,
    };
    let name = match vk {
        Some(vk) => vk_name(vk).expect("a named key"),
        None => {
            // The window reads the key without shift (`key_named(.., false)`): the key itself, on any layout.
            key[0].chars().next().unwrap().to_string()
        }
    };
    chord_name(&name, ctrl, alt, shift)
}

/// A chord with shift on a key that is not a letter: `ToUnicode` types the shifted character.
fn shifted_symbol(chord: &str) -> bool {
    let key = chord.rsplit('+').next().unwrap();
    chord.contains("shift+") && key.len() == 1 && !key.chars().all(|c| c.is_ascii_alphabetic())
}

#[test]
fn the_presets_are_read_from_keys_ts() {
    let all = preset_chords();
    for c in [
        "ctrl+p",
        "ctrl+shift+p",
        "ctrl+shift+a",
        "ctrl+w",
        "ctrl+f",
        "ctrl+\\",
        "ctrl+,",
        "ctrl+enter",
        "ctrl+pagedown",
        "alt+9",
        "alt+n",
        "alt+shift+left",
        "alt+shift+right",
    ] {
        assert!(all.iter().any(|x| x == c), "{c} is not among {all:?}");
    }
}

#[test]
fn ctrl_w_closes_in_every_preset_and_a_terminal_keeps_it_by_default() {
    // IntelliJ took VS Code's ctrl+w over its own ctrl+f4 (one chord per command), Orrery's names VS Code's.
    assert!(
        !KEYS_TS.contains("\"ctrl+f4\""),
        "a preset still binds ctrl+f4"
    );
    assert!(
        KEYS_TS.contains("close: \"ctrl+w\"") && KEYS_TS.contains("close: VSCODE.close"),
        "close is not ctrl+w in every preset"
    );
    assert!(
        KEYS_TS.contains("export const TERMINAL_DEFAULT = [\"close\", \"sidebar\"];"),
        "unset [keys] terminal no longer leaves close and sidebar to a terminal"
    );
    assert_eq!(spelled("ctrl+w"), "ctrl+w");
}

#[test]
fn every_preset_chord_the_window_spells_as_the_preset_does() {
    let wrong: Vec<(String, String)> = preset_chords()
        .into_iter()
        .filter(|c| !shifted_symbol(c))
        .map(|c| (spelled(&c), c))
        .filter(|(got, c)| got != c)
        .collect();
    assert!(
        wrong.is_empty(),
        "the window spells these otherwise (got, preset): {wrong:?}"
    );
}

#[test]
fn a_preset_chord_with_shift_on_a_symbol_reaches_the_shell() {
    let wrong: Vec<(String, String)> = preset_chords()
        .into_iter()
        .filter(|c| shifted_symbol(c))
        .map(|c| (spelled(&c), c))
        .filter(|(got, c)| got != c)
        .collect();
    assert!(
        wrong.is_empty(),
        "the window spells these otherwise (got, preset): {wrong:?}"
    );
}

#[test]
fn a_bound_minus_chord_reaches_the_shell() {
    assert_eq!(chord_name("-", true, false, false), "ctrl+-");
}
