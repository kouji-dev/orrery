//! Which client decides a terminal's size (decision 0166 §6): the last one
//! that typed. Another client's size is kept until it types, or until the one
//! that decides leaves (decision 0224).
//!
//! Knows nothing but sizes and who asked: `Id` is whatever names a client.

/// Columns and rows.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TerminalSize {
    /// Columns, at least 1.
    pub cols: u16,
    /// Rows, at least 1.
    pub rows: u16,
}

impl TerminalSize {
    /// `cols` x `rows`, each at least 1.
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: cols.max(1),
            rows: rows.max(1),
        }
    }
}

/// The size rule's state for one terminal.
pub struct SizeRule<Id> {
    current: TerminalSize,
    /// The client that typed last, or the one it left the size to.
    typist: Option<Id>,
    /// What each client asked for last.
    wanted: Vec<(Id, TerminalSize)>,
}

impl<Id: Copy + PartialEq> SizeRule<Id> {
    /// A terminal opened at `size`; nobody has typed.
    #[must_use]
    pub fn new(size: TerminalSize) -> Self {
        Self {
            current: size,
            typist: None,
            wanted: Vec::new(),
        }
    }

    /// The size now.
    #[must_use]
    pub fn current(&self) -> TerminalSize {
        self.current
    }

    /// `who` asks for `size` (`None`: a client outside the rule, applied at
    /// once). The new size when it changes now.
    pub fn ask(&mut self, who: Option<Id>, size: TerminalSize) -> Option<TerminalSize> {
        let Some(id) = who else {
            return self.set(size);
        };
        self.wanted.retain(|(w, _)| *w != id);
        self.wanted.push((id, size));
        if self.typist.is_none() || self.typist == Some(id) {
            self.set(size)
        } else {
            None
        }
    }

    /// `who` typed: it decides now. The new size when its own differs.
    pub fn typed(&mut self, who: Id) -> Option<TerminalSize> {
        self.typist = Some(who);
        let wanted = self
            .wanted
            .iter()
            .find(|(w, _)| *w == who)
            .map(|(_, s)| *s)?;
        self.set(wanted)
    }

    /// The client that decides now, if any does.
    #[must_use]
    pub fn typist(&self) -> Option<Id> {
        self.typist
    }

    /// `old` goes on as `new`: what it asked for and whether it decides stay.
    pub fn renewed(&mut self, old: Id, new: Id) {
        for (who, _) in &mut self.wanted {
            if *who == old {
                *who = new;
            }
        }
        if self.typist == Some(old) {
            self.typist = Some(new);
        }
    }

    /// `who` left: what it asked for is forgotten. When it decided, the client that asked last among those left decides
    /// now: its size, for the caller to ask for.
    pub fn gone(&mut self, who: Id) -> Option<TerminalSize> {
        self.wanted.retain(|(w, _)| *w != who);
        if self.typist != Some(who) {
            return None;
        }
        let next = self.wanted.last().copied();
        self.typist = next.map(|(id, _)| id);
        next.map(|(_, size)| size)
    }

    fn set(&mut self, size: TerminalSize) -> Option<TerminalSize> {
        (size != self.current).then(|| {
            self.current = size;
            size
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u8 = 1;
    const B: u8 = 2;

    fn s(cols: u16, rows: u16) -> TerminalSize {
        TerminalSize::new(cols, rows)
    }

    #[test]
    fn the_last_client_that_typed_decides() {
        let mut rule = SizeRule::new(s(80, 24));
        // Nobody typed yet: the first ask is taken.
        assert_eq!(rule.ask(Some(A), s(120, 40)), Some(s(120, 40)));
        assert_eq!(rule.typed(A), None, "its size already");
        // B's size waits until B types.
        assert_eq!(rule.ask(Some(B), s(60, 20)), None);
        assert_eq!(rule.current(), s(120, 40));
        assert_eq!(rule.typed(B), Some(s(60, 20)));
        // Now A's waits.
        assert_eq!(rule.ask(Some(A), s(100, 30)), None);
        assert_eq!(rule.typed(A), Some(s(100, 30)));
        assert_eq!(
            rule.ask(Some(A), s(100, 30)),
            None,
            "no change, nothing to say"
        );
    }

    #[test]
    fn who_leaves_gives_the_size_back() {
        const C: u8 = 3;
        let mut rule = SizeRule::new(s(80, 24));
        rule.ask(Some(A), s(160, 48));
        rule.ask(Some(C), s(100, 30));
        rule.ask(Some(B), s(60, 20));
        rule.typed(B);
        assert_eq!(rule.typist(), Some(B));
        // One that did not decide leaves: nothing moves.
        assert_eq!(rule.gone(C), None);
        assert_eq!(rule.current(), s(60, 20));
        // The same client under a new name still decides.
        rule.renewed(B, C);
        assert_eq!(rule.typist(), Some(C));
        assert_eq!(rule.gone(B), None);
        assert_eq!(rule.gone(C), Some(s(160, 48)), "the last other ask");
        assert_eq!(rule.typist(), Some(A), "it decides again");
        assert_eq!(rule.ask(None, s(160, 48)), Some(s(160, 48)));
        assert_eq!(
            rule.ask(Some(B), s(70, 20)),
            None,
            "a newcomer waits until it types"
        );
        rule.gone(B);
        assert_eq!(rule.gone(A), None, "nobody left to ask");
        assert_eq!(rule.typist(), None);
        assert_eq!(rule.current(), s(160, 48));
    }

    #[test]
    fn a_client_outside_the_rule_and_one_that_left() {
        let mut rule = SizeRule::new(s(80, 24));
        rule.ask(Some(A), s(90, 24));
        rule.typed(A);
        assert_eq!(
            rule.ask(None, s(70, 20)),
            Some(s(70, 20)),
            "applied at once"
        );
        rule.gone(A);
        assert_eq!(rule.typed(A), None, "forgotten");
        assert_eq!(rule.ask(Some(B), s(50, 10)), None, "A typed last");
        assert_eq!(s(0, 0), s(1, 1), "never zero");
    }
}
