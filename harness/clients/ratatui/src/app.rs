//! The client itself: the store, the split screen and the event loop.
//!
//! # What this crate is not allowed to do
//!
//! Decoding, `seq` tracking and store mutation live in `orrery-client`. Nothing
//! here parses an AG-UI event: [`App::apply`] hands the frame to
//! [`SurfaceStore`] and reacts to the [`StoreChange`]s that come back. If a
//! future change tempts somebody to read `frame.event` here, it belongs in the
//! SDK instead — that is what keeps five renderers agreeing.
//!
//! # The loop
//!
//! Frames in, [`Outgoing`] out, one draw per frame budget rather than one per
//! frame. A settled turn is printed into scrollback exactly once, by id, and
//! [`App::printed`] is what makes "exactly once" checkable.

use std::collections::{HashMap, HashSet};

use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_agui::Frame;
use orrery_client::{ClientError, PromptView, StoreChange, SurfaceStore, TurnView};

use crate::composer::{Action, CommandSpec, Composer};
use crate::event::{FrameSource, Outgoing};
use crate::footer::Footer;
use crate::live::{Head, LiveRegion, Pin, Thought};
use crate::scrollback::Scrollback;
use crate::theme::Theme;
use crate::widgets;
use crate::widgets::pixel::AgentState;

mod data;
mod ext;
mod fullscreen;
mod keys;
mod placed;
mod screen;
mod session;

pub use keys::Effect;

pub use screen::Overlay;

/// How long a batch of appends is allowed to accumulate before a redraw.
///
/// A thousand `TEXT_MESSAGE_CONTENT` deltas in a second must cost one frame,
/// not a thousand: the terminal is the slow part, and redrawing per delta is
/// how a TUI ends up slower than `cat`.
pub const FRAME_BUDGET: std::time::Duration = std::time::Duration::from_millis(33);

/// Restores the terminal on the way out, panic or not.
///
/// A `Drop` and not a line at the end of `run`: a panic in a widget must not
/// leave somebody's shell in raw mode with no echo. The closure is whatever
/// undoes the setup, so the test can assert the guard fires without a tty.
pub struct RestoreGuard<F: FnMut()> {
    restore: F,
}

impl<F: FnMut()> RestoreGuard<F> {
    /// Arm it.
    pub fn new(restore: F) -> Self {
        Self { restore }
    }
}

impl<F: FnMut()> Drop for RestoreGuard<F> {
    fn drop(&mut self) {
        (self.restore)();
    }
}

/// The client.
pub struct App {
    store: SurfaceStore,
    width: u16,
    theme: Theme,
    live: LiveRegion,
    footer: Footer,
    composer: Composer,
    /// Settled turns already printed into scrollback, in the order they went.
    printed: Vec<String>,
    /// When each prompt was raised, on this client's clock.
    raised: HashMap<String, u64>,
    /// The clock. Driven by the loop in the binary and by the tests directly,
    /// so a deadline test does not have to sleep.
    now_ms: u64,
    running: bool,
    dirty: bool,
    draws: u64,
    /// The question the cursor belongs to, so a new one starts at its default.
    asked: Option<String>,
    /// A form being answered field by field in the composer.
    form: Option<FormState>,
    /// What has been typed at a list of choices: it moves the cursor, and
    /// never reaches the input box.
    jump: String,
    /// What was typed, waiting for the run it starts, oldest first.
    typed: std::collections::VecDeque<String>,
    /// The line each run was started by, by run id: echoed above the run.
    prompts: HashMap<String, String>,
    /// When the live run started, on this client's clock: what the spinner
    /// counts from.
    started_ms: u64,
    /// The model the session talks to, as the host last said it.
    model: Option<String>,
    /// What was sent while a run was live, waiting for it to end: a prompt or a
    /// command typed mid-turn is queued, never refused.
    queued: std::collections::VecDeque<(Outgoing, String)>,
    /// The banner while its mark traces itself, before it settles into
    /// scrollback: its run, what it says, and when it opened.
    intro: Option<(String, serde_json::Value, u64)>,
    /// The commands the host can run, as it published them.
    commands: Vec<CommandSpec>,
    /// The theme extension's `current`, as this client's watch on it last
    /// heard (decision 0016): `light` or `dark`, `None` when no theme
    /// extension is declared.
    ext_theme: Option<String>,
    /// Whether a banner has been seen: only the first one plays.
    greeted: bool,
    /// How the last prompt ended, shown for one play of its state after it
    /// settles, with the turn held live until it has played.
    ended: Option<Ended>,
    /// Fullscreen: rows up from the bottom the thread is scrolled; 0 follows.
    scroll: u16,
    /// Fullscreen: the thread's height the last time it was measured while
    /// scrolled up, so the view can hold its place as content grows.
    last_total: Option<u32>,
    /// Fullscreen: the agent's state as last declared, and when it moved.
    status_seen: Option<(orrery_proto::AgentState, String)>,
    /// See `status_seen`.
    status_at: u64,
    /// Fullscreen: when the document arrived - the banner's opening.
    ui_at: Option<u64>,
    /// Fullscreen: the thread's height at the last draw, for paging.
    thread_rows: u16,
    /// Fullscreen: where this client has moved a list's cursor, by node id.
    node_cursor: HashMap<String, String>,
    /// Fullscreen: the `/extensions` search as typed here, sent whole on
    /// every key so fast typing loses nothing; `None` when no search is on.
    ext_query: Option<String>,
    /// Fullscreen: where `/extensions` has the keys (decision 0107 §3):
    /// `search`, `filters` or `list`.
    ext_focus: &'static str,
    /// Fullscreen: the `/extensions` rows marked with Space, by id, in order.
    ext_marked: Vec<String>,
    /// Fullscreen: each catalog component's local state (the focused control,
    /// the selected tab, open, a list's cursor), by node id. Never sent
    /// (decision 0092 §6).
    catalog_views: orrery_cells::catalog::Views,
    /// The `/data` carrier: the state root components' data pointers resolve
    /// against (decision 0092 §4).
    data_root: serde_json::Value,
    /// Each component node's last data that bound, with when (`now_ms`).
    data_good: std::collections::BTreeMap<String, (serde_json::Value, u64)>,
    /// The last `prompt.stage` put in the composer, by its `seq`: each is put
    /// there once (decision 0124 §7).
    staged_seq: u64,
    /// Whether this client may take the whole screen when the host declares
    /// it. Not when it is watching a session or has no terminal: those write
    /// the transcript out, whatever layout a person at a keyboard would get.
    may_fill: bool,
    /// Where typing goes, as the last draw placed it: the terminal's cursor
    /// (decision 0004). `None` when the keys go somewhere else.
    caret: Option<ratatui::layout::Position>,
    /// Turns whose reasoning a person opened (decision 0005). View state, like
    /// the scroll offset: never sent to the host.
    open_thoughts: HashSet<String>,
    /// When this client saw each turn's reasoning start and end, on its own
    /// clock: what `Thinking… Ns` counts while the host's times are not in.
    thought_clock: HashMap<String, (u64, Option<u64>)>,
    /// Fullscreen: the screen row each visible folded reasoning line is on,
    /// and its turn, as the last draw placed them: what a click is matched to.
    thought_rows: Vec<(u16, String)>,
    /// Where each foldable block's header landed — an attached agent's
    /// result — with the surface its fold is kept under, for a click.
    fold_rows: Vec<(u16, String)>,
    /// Where each running task's `✕` landed in the tasks list — row, column,
    /// task id — for a click on it (decision 0027).
    stop_rows: Vec<(u16, u16, String)>,
    /// Where the task indicator landed in the footer — row, first column,
    /// width — for a click on it (decision 0031 §3).
    indicator_at: Option<(u16, u16, u16)>,
    /// Fullscreen: the task indicator has focus (decision 0031 §2): ↓ from
    /// the input put it there, ↑ gives it back.
    indicator_focus: bool,
    /// Fullscreen: the view switcher has focus, its cursor on this view
    /// (decision 0031 §4): reached like the indicator, ←→ move, Enter
    /// switches.
    switcher_focus: Option<usize>,
    /// The thread's scrollbar as last drawn, for a click or a drag on it.
    bar: Option<Bar>,
    /// A row of the scrollbar to jump to, applied where the thread's whole
    /// height is known: the next draw.
    bar_jump: Option<u16>,
    /// Whether the left button went down on the scrollbar and is still held.
    bar_drag: bool,
    /// Fullscreen: whether the pinned turn was on screen at the last draw. A
    /// tick that only moves the pin redraws nothing when it is not.
    pin_visible: bool,
    /// What was queued while a turn ran that was then stopped: kept in the
    /// composer, not sent on its own (decision 0005).
    kept: Option<String>,
    /// The palette the elements are drawn in (decision 0007).
    theme_kind: crate::paint::ThemeKind,
    /// Whether the person named the palette to start in (`ORRERY_THEME`):
    /// then the theme extension's first value does not override it, only
    /// its later changes do (decision 0017).
    theme_named: bool,
    /// Fullscreen: a settled turn's rows, kept between frames.
    rows: screen::RowCache,
    /// Fullscreen: the banner as last drawn, for its logo block.
    banner_items: Option<Vec<orrery_cells::Item>>,
    /// Fullscreen: the turn selected (its prompt banded, its actions shown).
    selected_turn: Option<usize>,
    /// Fullscreen: tool calls opened past their preview (ctrl+o on one).
    expanded_tools: HashSet<String>,
    /// Fullscreen: the keys go to the thread (scrolling), not the input.
    thread_focus: bool,
    /// Fullscreen: the placed surface with the keys (F6), plan 41.
    pane_focus: Option<orrery_proto::NodeId>,
    /// Fullscreen: each pane's scroll, left then right, kept while focus moves.
    pane_scroll: [usize; 2],
    /// Fullscreen: the tab each pane showed last, left then right.
    pane_tab: [Option<orrery_proto::NodeId>; 2],
    /// Fullscreen: placed surfaces dismissed for this session (x on one).
    dismissed: HashSet<orrery_proto::NodeId>,
    /// Fullscreen: panes hidden for this session, left then right (`ctrl+p`); their mods keep running.
    panes_hidden: [bool; 2],
    /// Fullscreen: what F6 cycles through, as last drawn: id and region
    /// (0 left pane, 1 right pane, 2 band).
    placed_order: Vec<(orrery_proto::NodeId, u8)>,
    /// Fullscreen: an overlay this client opened (help, the theme picker).
    overlay: Option<screen::Overlay>,
    /// Fullscreen: the command under the cursor in the slash popup.
    slash_at: usize,
    /// When ctrl+c was pressed on an empty input: pressed again within two
    /// seconds, it quits.
    armed_at: Option<u64>,
    /// Fullscreen: thread items that arrived while scrolled up.
    new_count: usize,
    /// Fullscreen: how many thread items there were when the count began.
    seen_items: usize,
    /// The consent bar shows the whole request (`e`).
    explain: bool,
    /// The consent bar's cursor.
    consent_at: usize,
    /// The question that was given the keys: with Tab, or by moving its cursor.
    given: Option<String>,
    /// How much of the question's request was shown: no key allows what never was on screen.
    request: screen::Request,
    /// The question whose whole request a screen reader was told.
    told: Option<String>,
    /// The question on screen, and since when.
    on_screen: (Option<String>, u64),
    /// When a key or a paste last went anywhere but to the consent bar.
    other_key: u64,
    /// What is wrong with what was typed (a paste too big).
    input_error: Option<String>,
    /// What the terminal should do outside the screen: copy, title, bell.
    effects: Vec<keys::Effect>,
    /// Whether the window has focus.
    focused: bool,
    /// The status record last sent, and how the last prompt's run ended, as one (decision 0205).
    said: (&'static str, Option<String>),
    outcome: &'static str,
    /// Toasts on the row above the input: text, kind, when (element L2·30).
    toasts: Vec<(String, String, u64)>,
    /// When this client saw each tool call start and settle, on its own
    /// clock: the duration on the call's row.
    tool_clock: HashMap<String, (u64, Option<u64>)>,
    /// A big paste shown as a chip: the text and how many lines.
    paste_chip: Option<(String, usize)>,
    /// A container session's setup, folded from its `orrery.session.setup`
    /// events (decision 0046 §3): the store does not keep it.
    setup: orrery_cells::session::SetupView,
    /// This client's own connection (decision 0058 §5): a question another
    /// connection asked is drawn read-only.
    own: orrery_proto::ConnId,
    /// Extension segments seen (decision 0076), in the order they opened.
    segments: Vec<ext::Segment>,
    /// Which segment each message or call belongs to, by id.
    segment_of: HashMap<String, String>,
    /// When this client first saw each host notice (decision 0083 §2).
    notice_seen: HashMap<String, u64>,
    /// Notices this client let expire.
    notice_gone: HashSet<String>,
    /// `[ui] motion = "reduced"`: marks hold their settled frame, the clock redraws once a second.
    reduced_motion: bool,
    /// `[ui] screenReader`: inline, mono, and a state change is one new line of text.
    screen_reader: bool,
    /// The state line a screen reader was last given.
    announced: Option<String>,
    /// Screen reader: turns whose prompt is already in scrollback.
    echoed: HashSet<String>,
}

/// The largest paste the input takes (element L1·8).
const PASTE_LIMIT: usize = 1_000_000;

/// The status record of a program that waits for a prompt (OSC 7501).
const IDLE: &str = "state=idle:app=orrery";
const WORKING: &str = "state=working:app=orrery";

/// `line` runs no model: a panel, or a command's own words. A skill loaded by name is a prompt.
fn is_command(line: &str) -> bool {
    line.starts_with('/') && !line.starts_with("/skill:") && !line.starts_with("/mods:create")
}

/// How long nobody typed before a question that appeared takes the keys.
const QUIET_MS: u64 = 500;
/// A paste longer than this many lines shows as a chip.
const PASTE_CHIP_LINES: usize = 20;

/// What the input box says when a message can be typed.
pub(crate) const PROMPT: &str = "Type a message, or / for commands";

/// A prompt's run that has just ended: which, done or error, what to say, and
/// when.
struct Ended {
    turn: String,
    state: AgentState,
    title: String,
    at: u64,
}

/// The spinner's frames, Claude Code's own: what a terminal without colour
/// gets in place of the pixel mark.
const SPINNER: &[&str] = &["·", "✢", "✳", "∗", "✻", "✽", "✻", "∗", "✳", "✢"];

/// What the status block shows: the agent's state, since when, its line, and
/// a dim line under it.
struct StatusView {
    state: AgentState,
    since: u64,
    title: String,
    detail: String,
}

/// How far into a form the person is, and what they typed so far.
#[derive(Clone, Debug, Default)]
struct FormState {
    id: String,
    at: usize,
    values: serde_json::Map<String, serde_json::Value>,
}

impl App {
    /// A client for a terminal this wide.
    #[must_use]
    pub fn new(width: u16) -> Self {
        Self {
            store: SurfaceStore::new(),
            width: width.max(1),
            theme: Theme::colour(),
            live: LiveRegion::default(),
            footer: Footer::new("execute"),
            composer: Composer::new(),
            printed: Vec::new(),
            raised: HashMap::new(),
            now_ms: 0,
            running: true,
            dirty: false,
            draws: 0,
            asked: None,
            form: None,
            jump: String::new(),
            typed: std::collections::VecDeque::new(),
            prompts: HashMap::new(),
            started_ms: 0,
            model: None,
            queued: std::collections::VecDeque::new(),
            intro: None,
            commands: Vec::new(),
            ext_theme: None,
            greeted: false,
            ended: None,
            scroll: 0,
            last_total: None,
            status_seen: None,
            status_at: 0,
            ui_at: None,
            thread_rows: 0,
            node_cursor: HashMap::new(),
            ext_query: None,
            ext_focus: "list",
            ext_marked: Vec::new(),
            catalog_views: orrery_cells::catalog::Views::new(),
            data_root: serde_json::Value::Object(serde_json::Map::new()),
            data_good: std::collections::BTreeMap::new(),
            staged_seq: 0,
            may_fill: true,
            caret: None,
            open_thoughts: HashSet::new(),
            thought_clock: HashMap::new(),
            thought_rows: Vec::new(),
            fold_rows: Vec::new(),
            stop_rows: Vec::new(),
            indicator_at: None,
            indicator_focus: false,
            switcher_focus: None,
            bar: None,
            bar_jump: None,
            bar_drag: false,
            pin_visible: true,
            kept: None,
            theme_kind: crate::paint::ThemeKind::Graphite,
            theme_named: false,
            rows: screen::RowCache::default(),
            banner_items: None,
            selected_turn: None,
            expanded_tools: HashSet::new(),
            thread_focus: false,
            pane_focus: None,
            pane_scroll: [0; 2],
            pane_tab: [None, None],
            dismissed: HashSet::new(),
            panes_hidden: [false; 2],
            placed_order: Vec::new(),
            overlay: None,
            slash_at: 0,
            armed_at: None,
            new_count: 0,
            seen_items: 0,
            explain: false,
            consent_at: 0,
            given: None,
            request: screen::Request::default(),
            told: None,
            on_screen: (None, 0),
            other_key: 0,
            input_error: None,
            effects: Vec::new(),
            focused: true,
            said: ("", None),
            outcome: IDLE,
            toasts: Vec::new(),
            tool_clock: HashMap::new(),
            paste_chip: None,
            setup: orrery_cells::session::SetupView::default(),
            own: orrery_proto::ConnId::LOCAL,
            segments: Vec::new(),
            segment_of: HashMap::new(),
            notice_seen: HashMap::new(),
            notice_gone: HashSet::new(),
            reduced_motion: false,
            screen_reader: false,
            announced: None,
            echoed: HashSet::new(),
        }
    }

    /// Reduced motion (`[ui] motion = "reduced"`): no animation, the clock redraws once a second.
    #[must_use]
    pub fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion |= reduced;
        self
    }

    /// Screen-reader mode (`[ui] screenReader`): reduced motion, mono, inline, and each
    /// state change said as one new line instead of a redrawn status row.
    #[must_use]
    pub fn with_screen_reader(self, on: bool) -> Self {
        if !on {
            return self;
        }
        let mut app = self
            .with_reduced_motion(true)
            .with_theme_kind(crate::paint::ThemeKind::Mono)
            .inline_only();
        app.screen_reader = true;
        app
    }

    /// Whether settled turns go to the terminal's scrollback rather than a fullscreen thread.
    #[must_use]
    pub fn is_inline(&self) -> bool {
        !self.may_fill
    }

    /// Say which connection this client is (the HelloAck's `conn`; `0`, the
    /// default, in-process): a question another one asked is theirs.
    #[must_use]
    pub fn with_conn(mut self, conn: orrery_proto::ConnId) -> Self {
        self.own = conn;
        self
    }

    /// What is drawn in place of the keys while the question on screen is
    /// another connection's (decision 0058 §5): `ink is choosing…`. `None`
    /// while it is this client's, or nobody's.
    #[must_use]
    pub fn choosing_elsewhere(&self) -> Option<String> {
        let requester = match self.asking_view() {
            Some(view) => view.requester,
            None => self.overlay_requester(),
        }?;
        (requester.conn != self.own).then(|| {
            let who = requester.client.as_deref().unwrap_or("another client");
            format!("{who} is choosing…")
        })
    }

    /// Draw the elements in this palette (decision 0007).
    #[must_use]
    pub fn with_theme_kind(mut self, kind: crate::paint::ThemeKind) -> Self {
        self.theme_kind = kind;
        if kind == crate::paint::ThemeKind::Mono {
            self.theme = Theme::monochrome();
        }
        self
    }

    /// Say the start palette was named by the person (`ORRERY_THEME`).
    #[must_use]
    pub fn with_theme_named(mut self, named: bool) -> Self {
        self.theme_named = named;
        self
    }

    /// The palette the elements are drawn in.
    #[must_use]
    pub fn theme_kind(&self) -> crate::paint::ThemeKind {
        self.kind()
    }

    /// Where the terminal's cursor goes after the last draw: in the input box,
    /// after what is typed (decision 0004). `None` while the keys answer
    /// something else — a list of choices, a node, a consent prompt — so no
    /// caret says typing goes where it does not.
    #[must_use]
    pub fn caret(&self) -> Option<ratatui::layout::Position> {
        self.caret
    }

    /// Never take the whole screen: write settled turns out as scrollback,
    /// whatever layout the host declares. For watching and for no terminal.
    #[must_use]
    pub fn inline_only(mut self) -> Self {
        self.may_fill = false;
        self
    }

    /// Use this palette. Monochrome is the degraded terminal.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// What it has understood so far.
    #[must_use]
    pub fn store(&self) -> &SurfaceStore {
        &self.store
    }

    /// The composer, for the key tests.
    #[must_use]
    pub fn composer(&self) -> &Composer {
        &self.composer
    }

    /// The composer, mutably.
    pub fn composer_mut(&mut self) -> &mut Composer {
        &mut self.composer
    }

    /// The live region's cursor state.
    pub fn live_mut(&mut self) -> &mut LiveRegion {
        &mut self.live
    }

    /// The footer.
    pub fn footer_mut(&mut self) -> &mut Footer {
        &mut self.footer
    }

    /// Whether the loop is still going.
    #[must_use]
    pub fn running(&self) -> bool {
        self.running
    }

    /// How many times the live region has been drawn. The frame-budget assert.
    #[must_use]
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// Which turns have gone into scrollback, oldest first.
    #[must_use]
    pub fn printed(&self) -> &[String] {
        &self.printed
    }

    /// Move the clock. Deadlines are measured against it, and so is the spinner.
    /// What it returns goes to the host: the notices whose time ran out,
    /// dismissed.
    pub fn advance(&mut self, ms: u64) -> Vec<Outgoing> {
        self.now_ms = self.now_ms.saturating_add(ms);
        // A toast leaving, or ctrl+c disarming, is a change on screen.
        let now = self.now_ms;
        // Reduced motion: nothing animates, so only a second's turn (an elapsed count) redraws.
        let tick = !self.reduced_motion || now / 1000 != now.saturating_sub(ms) / 1000;
        let before = self.toasts.len();
        self.toasts
            .retain(|(_, _, at)| now.saturating_sub(*at) < 3100);
        if before != self.toasts.len() || (tick && !self.toasts.is_empty()) {
            self.dirty = true;
        }
        if self
            .armed_at
            .is_some_and(|at| now.saturating_sub(at) >= 2000)
        {
            self.armed_at = None;
            self.dirty = true;
        }
        // Reduced, the tick that takes an ended turn down can be up to a second late.
        let take_down = if self.reduced_motion { 1100 } else { 100 };
        if tick
            && (self.prompt().is_some()
                || self.footer.in_turn
                || self.intro.is_some()
                // Only while its state plays, and one tick more to take it down:
                // an ended turn that sat there redrew the screen 20 times a second.
                || self
                    .ended
                    .as_ref()
                    .is_some_and(|e| now.saturating_sub(e.at) < e.state.cycle_ms() + take_down)
                || self.setup_moving())
        {
            self.dirty = true;
        }
        // Fullscreen moves while the agent's state is shown and while the
        // banner's mark traces itself — but only what is on screen moves: a
        // thread scrolled away from the pin has nothing to redraw on a tick.
        if self.fullscreen() {
            let moving = self.state_moving() && (self.scroll == 0 || self.pin_visible);
            let quiet = self.prompt().is_none() && self.ended.is_none() && self.intro.is_none();
            // The mark as an image moves at its state's fps, and only while
            // its box is on screen (nothing is placed once it scrolled away).
            let due = !self.reduced_motion && crate::marks::due(self.now_ms);
            if (tick && moving) || self.opening() || due {
                self.dirty = true;
            } else if quiet && self.scroll > 0 && !self.pin_visible {
                self.dirty = false;
            }
        }
        self.expire_notices()
    }

    /// Whether the run in flight is one input joins: the host says so on the
    /// run (`TurnMeta::steerable`, decision 0008). A flow's run is not.
    pub(crate) fn steerable(&self) -> bool {
        let Some(doc) = self.store.ui() else {
            return false;
        };
        self.store
            .state()
            .turns
            .iter()
            .filter(|t| !t.settled && t.id != orrery_client::DETACHED_TURN)
            .any(|t| doc.turns.get(&t.id).is_some_and(|m| m.steerable))
    }

    /// Whether anything runs that Esc would stop: a turn, a flow, a tool, or
    /// a message sent that has not started yet. Not one flag — a refused run
    /// settling must not make a running one look finished.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.footer.in_turn
            || !self.typed.is_empty()
            || self
                .store
                .state()
                .turns
                .iter()
                .any(|t| !t.settled && t.id != orrery_client::DETACHED_TURN)
    }

    /// The reasoning line a turn shows, folded or open, when it has any
    /// (decision 0005).
    #[must_use]
    pub fn thought(&self, turn: &TurnView) -> Option<Thought> {
        let r = turn.reasoning.as_ref()?;
        let open = self.open_thoughts.contains(&turn.id);
        let arrow = if open { "▾" } else { "▸" };
        let local = self.thought_clock.get(&turn.id).copied();
        let line = if r.complete {
            let ms = r.thought_ms().filter(|ms| *ms > 0).or_else(|| {
                let (start, end) = local?;
                Some(end?.saturating_sub(start))
            });
            match ms {
                Some(ms) if ms >= 1000 => {
                    format!("✻ Thought for {}s {arrow}", (ms + 500) / 1000)
                }
                _ => {
                    let n = r.text.trim().lines().count().max(1);
                    let s = if n == 1 { "" } else { "s" };
                    format!("✻ Thought ({n} line{s}) {arrow}")
                }
            }
        } else {
            let start = local.map_or(self.now_ms, |(start, _)| start);
            format!(
                "✻ Thinking… {}s {arrow}",
                self.now_ms.saturating_sub(start) / 1000
            )
        };
        Some(Thought {
            line,
            open: open.then(|| r.text.clone()),
        })
    }

    /// Open or fold one turn's reasoning.
    pub fn toggle_thought(&mut self, turn: &str) {
        if !self.open_thoughts.remove(turn) {
            self.open_thoughts.insert(turn.to_owned());
        }
        self.dirty = true;
    }

    /// Open or fold the last expandable item in the thread: a tool call's
    /// line, an attached agent's result, or reasoning — whichever comes last
    /// (decision 0024). In a turn the calls and results follow its
    /// reasoning, so the newest turn's last one of those wins, else its
    /// reasoning. Ctrl+O. `false` when there is none.
    pub fn toggle_newest_fold(&mut self) -> bool {
        // A compaction marker no turn has come after: it is the newest thing.
        let state = self.store.state();
        if let Some(id) = self
            .store
            .ui()
            .and_then(|doc| orrery_cells::from::newest_marker(doc, &state.turns))
            .map(str::to_owned)
        {
            self.toggle_fold(&id);
            return true;
        }
        let found = self.store.state().turns.iter().rev().find_map(|t| {
            if let Some(id) = t
                .surfaces
                .iter()
                .rev()
                .find(|s| foldable(&s.kind))
                .map(|s| s.id.clone())
            {
                return Some((Some(id), t.id.clone()));
            }
            t.reasoning.is_some().then(|| (None, t.id.clone()))
        });
        match found {
            Some((Some(surface), _)) => {
                self.toggle_fold(&surface);
                true
            }
            Some((None, turn)) => {
                self.toggle_thought(&turn);
                true
            }
            None => false,
        }
    }

    /// Open or fold one block, by the surface its fold is kept under.
    pub fn toggle_fold(&mut self, surface: &str) {
        if !self.expanded_tools.remove(surface) {
            self.expanded_tools.insert(surface.to_owned());
        }
        self.dirty = true;
    }

    /// Whether a block is open.
    #[must_use]
    pub fn is_open(&self, surface: &str) -> bool {
        self.expanded_tools.contains(surface)
    }

    /// Open or fold the newest reasoning. `false` when no turn has any.
    pub fn toggle_newest_thought(&mut self) -> bool {
        let Some(id) = self
            .store
            .state()
            .turns
            .iter()
            .rev()
            .find(|t| t.reasoning.is_some())
            .map(|t| t.id.clone())
        else {
            return false;
        };
        self.toggle_thought(&id);
        true
    }

    /// A left click at a screen cell: on a folded reasoning line it opens or
    /// folds it. `true` when it did.
    pub fn click(&mut self, col: u16, row: u16) -> bool {
        // The scrollbar: a click jumps there, and holding the button drags.
        if let Some(bar) = self.bar
            && bar.scrollable
            && col == bar.x
            && (bar.y..bar.y + bar.th).contains(&row)
        {
            self.bar_drag = true;
            self.bar_to(row - bar.y);
            return true;
        }
        if let Some(surface) = self
            .fold_rows
            .iter()
            .find(|(y, _)| *y == row)
            .map(|(_, s)| s.clone())
        {
            self.toggle_fold(&surface);
            return true;
        }
        let Some(turn) = self
            .thought_rows
            .iter()
            .find(|(y, _)| *y == row)
            .map(|(_, t)| t.clone())
        else {
            return false;
        };
        self.toggle_thought(&turn);
        true
    }

    /// A left click, and what it sends: on a running task's `✕` in the tasks
    /// list, the stop (decision 0027); anywhere else what [`App::click`] does.
    pub fn click_at(&mut self, col: u16, row: u16) -> Vec<Outgoing> {
        if let Some((_, _, id)) = self
            .stop_rows
            .iter()
            .find(|(y, x, _)| *y == row && (x.saturating_sub(1)..=x + 1).contains(&col))
        {
            return vec![fullscreen::stop_task(id)];
        }
        // A click on the task indicator opens the list (decision 0031 §3).
        if let Some((y, x, w)) = self.indicator_at
            && y == row
            && (x..x + w).contains(&col)
        {
            return self.open_tasks_list();
        }
        self.click(col, row);
        Vec::new()
    }

    /// The button moved while held: a drag that began on the scrollbar
    /// follows the pointer, clamped to the bar.
    pub fn drag(&mut self, _col: u16, row: u16) {
        if !self.bar_drag {
            return;
        }
        if let Some(bar) = self.bar {
            let at = row.clamp(bar.y, bar.y + bar.th.saturating_sub(1)) - bar.y;
            self.bar_to(at);
        }
    }

    /// The button came up: a drag ends.
    pub fn release(&mut self) {
        self.bar_drag = false;
    }

    /// Scroll so the thumb sits at `row` of the bar. Following the bottom,
    /// the thread's height is not known yet: scroll one row to learn it, and
    /// the draw that learns it lands the jump.
    fn bar_to(&mut self, row: u16) {
        self.bar_jump = Some(row);
        if self.scroll == 0 {
            self.scroll = 1;
        }
        self.dirty = true;
    }

    /// The thread's scrollbar as last drawn: its column, first row and
    /// height, when there is anything to scroll to.
    #[must_use]
    pub fn scrollbar(&self) -> Option<(u16, u16, u16)> {
        self.bar.filter(|b| b.scrollable).map(|b| (b.x, b.y, b.th))
    }

    /// The rows up from the bottom the thread is scrolled; 0 follows it.
    #[must_use]
    pub fn scroll_offset(&self) -> u16 {
        self.scroll
    }

    /// Whether any turn has reasoning to open: the footer says Ctrl+O then.
    fn has_thought(&self) -> bool {
        self.store
            .state()
            .turns
            .iter()
            .any(|t| t.reasoning.is_some())
    }

    /// The commands the input completes: the host's, then this client's own
    /// (`/theme`, `/cost`) unless the host runs them.
    pub(crate) fn all_commands(&self) -> Vec<CommandSpec> {
        let mut all = self.commands.clone();
        for (name, summary) in [
            ("/theme", "pick a theme · previews as you move"),
            ("/cost", "tokens and cost, per turn"),
        ] {
            if !all.iter().any(|c| c.name == name) {
                all.push(CommandSpec {
                    name: name.into(),
                    args: String::new(),
                    summary: summary.into(),
                });
            }
        }
        // Alphabetical. A command sorts before the longer ones it leads
        // (`/agents` before `/agents create`), so typing it whole and
        // pressing enter runs it.
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    /// Whether the host runs this command itself, so this client must not.
    fn host_runs(&self, name: &str) -> bool {
        self.commands.iter().any(|c| c.name == name)
    }

    /// The theme the theme extension says is in force, when one is declared.
    #[must_use]
    pub fn ext_theme(&self) -> Option<&str> {
        self.ext_theme.as_deref()
    }

    /// The theme extension's `current` changed: the host's `state.changed`
    /// for the watch this client made (decision 0016). `None` when no theme
    /// extension is declared.
    pub fn follow_ext_theme(&mut self, theme: Option<String>) {
        if theme == self.ext_theme {
            return;
        }
        let first = self.ext_theme.is_none();
        self.ext_theme = theme;
        // Decision 0017: `light` is paper, `dark` graphite. Only between the
        // two truecolor palettes: mono and ansi-16 are what this terminal
        // can do, or what the person picked, and stay. A start palette the
        // person named keeps the extension's first value from overriding it.
        use crate::paint::ThemeKind;
        let follows = matches!(self.theme_kind, ThemeKind::Graphite | ThemeKind::Paper);
        if follows && !(first && self.theme_named) {
            match self.ext_theme.as_deref() {
                Some("light") => self.theme_kind = ThemeKind::Paper,
                Some("dark") => self.theme_kind = ThemeKind::Graphite,
                _ => {}
            }
        }
        self.dirty = true;
    }

    /// Tell it which commands the host runs. The banner normally does.
    pub fn set_commands(&mut self, commands: Vec<CommandSpec>) {
        self.commands = commands;
        self.dirty = true;
    }

    /// What the line typed so far suggests: commands it could be, or the one
    /// it is and what that one takes.
    #[must_use]
    pub fn suggestions(&self) -> Vec<&CommandSpec> {
        crate::composer::suggest(self.composer.text(), &self.commands)
    }

    /// Whether something changed since the last draw.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The model the footer names, as the host last said it.
    #[must_use]
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// Re-wrap for a new width.
    ///
    /// Only the live region. What is already in scrollback belongs to the
    /// terminal, which reflows it — or does not — by its own rules; a client
    /// that tried to redraw it would fight the terminal and lose the selection.
    pub fn resize(&mut self, width: u16) {
        self.width = width.max(1);
        self.dirty = true;
    }

    /// How wide it thinks the terminal is.
    #[must_use]
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Apply one frame and say what the kernel should hear about it.
    pub fn apply(&mut self, frame: &Frame) -> Vec<Outgoing> {
        let mut out = Vec::new();
        self.note_setup(frame);
        self.note_segment(frame);
        let mut rebind = self.note_data(frame);
        for change in self.store.apply(frame) {
            match change {
                StoreChange::GapDetected { expected, .. } => {
                    // A hole is a reason to ask for the missing frames, not to
                    // throw the turn away: re-attach from the last seq we are
                    // sure of, which is the one before the expected.
                    out.push(Outgoing::Reattach {
                        since: expected.saturating_sub(1),
                    });
                }
                StoreChange::ReasoningChanged { turn } => {
                    let complete = self
                        .store
                        .turn(&turn)
                        .and_then(|t| t.reasoning.as_ref())
                        .is_some_and(|r| r.complete);
                    let now = self.now_ms;
                    let clock = self.thought_clock.entry(turn).or_insert((now, None));
                    clock.1 = if complete {
                        clock.1.or(Some(now))
                    } else {
                        None
                    };
                }
                StoreChange::TurnStarted { turn } => {
                    // The setup block has said what it had to (a failure stays).
                    self.setup.turn_started();
                    self.footer.in_turn = true;
                    self.started_ms = self.now_ms;
                    self.ended = None;
                    if let Some(line) = self.typed.pop_front() {
                        self.prompts.insert(turn, line);
                    }
                }
                StoreChange::TurnSettled { turn } => {
                    // A refused run settling says nothing about the one still
                    // running beside it.
                    self.footer.in_turn = self.store.state().turns.iter().any(|t| {
                        !t.settled && t.id != turn && t.id != orrery_client::DETACHED_TURN
                    });
                    self.note_ended(&turn);
                    self.notify_settled(&turn);
                    let stopped = self.store.turn(&turn).is_some_and(|t| t.cancelled);
                    if stopped {
                        // Stopped, not finished: what was queued behind it is
                        // kept in the composer, not sent on its own — a
                        // cancelled turn must not look like it kept going.
                        self.keep_queued();
                    } else if !self.footer.in_turn
                        && let Some((next, line)) = self.queued.pop_front()
                    {
                        // The next thing typed while it ran goes now, one at a
                        // time: it starts a run of its own, and whatever is
                        // left waits for that one.
                        self.typed.push_back(line);
                        out.push(next);
                    }
                }
                StoreChange::SurfaceChanged { turn, surface } => {
                    // A settled turn's rows are cached: a tool line cleared
                    // later changes where it is drawn.
                    if self.store.turn(&turn).is_some_and(|t| t.settled) {
                        self.rows_clear();
                    }
                    self.note_model(&turn, &surface);
                    self.note_tool(&turn, &surface);
                }
                StoreChange::UiChanged { .. } => {
                    rebind = true;
                    self.sync_ui();
                    self.note_notices();
                }
                // The host's animation definition (decision 0043): the mark
                // draws from it from the next frame.
                StoreChange::AnimChanged { id } => {
                    if let Some(def) = self.store.state().anims.get(&id) {
                        crate::marks::set_def(def.clone());
                        self.dirty = true;
                    }
                }
                // The change list redraws: `dirty` is set below, for every frame.
                StoreChange::ChangesUpdated => {}
                StoreChange::PromptRaised { prompt } => {
                    self.raised.insert(prompt, self.now_ms);
                }
                StoreChange::PromptResolved { prompt } => {
                    // Nobody answered in time: say what happened, in words
                    // that name the wait (plan 37).
                    let lapsed = self
                        .store
                        .state()
                        .turns
                        .iter()
                        .flat_map(|t| t.prompts.iter())
                        .find(|p| p.id == prompt)
                        .filter(|p| p.resolved.as_ref().is_some_and(|r| r.by == "fallback"))
                        .map(|p| p.deadline_ms);
                    if let Some(ms) = lapsed {
                        self.toasts.push((
                            format!("denied — no answer in {} s", ms.div_ceil(1000)),
                            "warning".into(),
                            self.now_ms,
                        ));
                    }
                }
                _ => {}
            }
        }
        // Another question on screen starts afresh: no keys, no cursor.
        let current = self.prompt().map(|p| p.id.clone());
        if current != self.on_screen.0 {
            self.on_screen = (current, self.now_ms);
            self.given = None;
            self.consent_at = 0;
            self.explain = false;
            if self.on_screen.0.is_some() {
                // Not the command: it can hold a secret, and a notification is kept.
                self.ring("Needs your approval");
            }
        }
        if rebind {
            self.rebind_data();
        }
        // History is keyed by the session's workspace, which the banner names.
        if self.composer.wants_workspace()
            && let Some(ws) = self.store.ui().and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    orrery_proto::NodeKind::Banner { workspace, .. } => Some(workspace.clone()),
                    _ => None,
                })
            })
        {
            self.composer.workspace_known(&ws);
        }
        self.take_staged();
        self.sync_asking();
        self.say_status();
        self.dirty = true;
        out
    }

    /// Tells the terminal what this program is doing when that changed, so a list of sessions shows it.
    fn say_status(&mut self) {
        const ASKS: &str = "state=blocked:app=orrery:kind=question";
        let (now, which) = if self.on_screen.0.is_some() {
            (
                "state=blocked:app=orrery:kind=permission",
                self.on_screen.0.clone(),
            )
        } else if self.asked.is_some() {
            // A panel the person opened, here or in another client, waits for nobody.
            let theirs = self.choosing_elsewhere().is_some()
                || self.asking_turn().is_none_or(|t| {
                    t.id == orrery_client::DETACHED_TURN
                        || self.prompts.get(&t.id).is_some_and(|l| is_command(l))
                });
            if theirs {
                (IDLE, None)
            } else {
                (ASKS, self.asked.clone())
            }
        } else if self.footer.in_turn {
            (WORKING, None)
        } else {
            (self.outcome, None)
        };
        if (now, &which) == (self.said.0, &self.said.1) {
            return;
        }
        // Only the last one of a batch: a replayed session flips it hundreds of times.
        self.effects
            .retain(|e| !matches!(e, keys::Effect::Status(_)));
        if which.is_some() {
            // The last one may have been a question too: without this the terminal hears nothing new.
            self.effects.push(keys::Effect::Status(WORKING));
        }
        self.said = (now, which);
        self.effects.push(keys::Effect::Status(now));
        if now == ASKS {
            self.ring("Asks you a question");
        }
    }

    /// The bell and a notification, while the window is away.
    fn ring(&mut self, body: &str) {
        if !self.focused {
            self.effects.push(keys::Effect::Bell);
            self.effects.push(keys::Effect::Notify(body.to_owned()));
        }
    }

    /// Text an extension staged (`prompt.stage`) goes in the composer once,
    /// replacing what is there; the person sends it.
    fn take_staged(&mut self) {
        let staged = self.store.ui().and_then(|doc| {
            doc.nodes.values().find_map(|n| match &n.kind {
                orrery_proto::NodeKind::Input {
                    staged: Some(s), ..
                } => Some(s.clone()),
                _ => None,
            })
        });
        if let Some(s) = staged.filter(|s| s.seq > self.staged_seq) {
            self.staged_seq = s.seq;
            // Emptied under a question, a message being typed would lose its keys to it.
            if s.text.trim().is_empty() && self.on_screen.0.is_some() {
                return;
            }
            self.composer.set_text(s.text);
        }
    }

    /// Everything queued behind a turn that was stopped goes back into the
    /// composer, to be sent — or not — by the person.
    fn keep_queued(&mut self) {
        if self.queued.is_empty() {
            return;
        }
        let lines: Vec<String> = self.queued.drain(..).map(|(_, line)| line).collect();
        let first = lines[0].clone();
        if self.composer.text().trim().is_empty() {
            self.composer.set_text(lines.join("\n"));
        }
        self.kept = Some(if lines.len() > 1 {
            format!("{first} (+{} more)", lines.len() - 1)
        } else {
            first
        });
    }

    /// The line under the thread for each queued message, or for what was
    /// kept after a stop.
    fn waiting_lines(&self) -> Vec<String> {
        if let Some(kept) = &self.kept {
            return vec![format!("  ⎿ kept: {kept} · enter to send")];
        }
        self.queued
            .iter()
            .take(3)
            .map(|(_, line)| format!("  ⎿ queued: {line}"))
            .collect()
    }

    /// The host says which model is in use on the banner and whenever it
    /// changes: both are custom surfaces whose payload carries `model`.
    fn note_model(&mut self, turn: &str, surface: &str) {
        let Some(view) = self
            .store
            .turn(turn)
            .and_then(|t| t.surfaces.iter().find(|s| s.id == surface))
        else {
            return;
        };
        if let orrery_proto::SurfaceKind::Custom { kind, payload, .. } = &view.kind {
            if kind == widgets::banner::KIND
                && let Some(specs) = payload.get("commands")
                && let Ok(specs) = serde_json::from_value::<Vec<CommandSpec>>(specs.clone())
            {
                self.commands = specs;
            }
            if kind == widgets::banner::KIND && !self.greeted {
                self.greeted = true;
                self.intro = Some((turn.to_owned(), payload.clone(), self.now_ms));
            }
            if (kind == widgets::banner::KIND || kind == widgets::banner::SESSION)
                && let Some(model) = payload.get("model")
            {
                self.model = model.as_str().map(str::to_owned);
            }
        }
    }

    /// Take a pasted block into the composer, whatever is being answered.
    pub fn paste(&mut self, text: &str) {
        self.given = None;
        self.other_key = self.now_ms;
        // A list of choices is answered with the cursor; a paste there would
        // wait in the input box and become the answer to the next question.
        if self.choosing_elsewhere().is_none()
            && matches!(
                self.asking().map(|(_, s)| s.kind),
                Some(orrery_proto::SurfaceKind::Question { ref choices, .. }) if !choices.is_empty()
            )
        {
            return;
        }
        self.dirty = true;
        // Over the limit: refused, and the input says what to do instead
        // (element L1·8).
        if text.len() > PASTE_LIMIT {
            self.input_error = Some(format!(
                "Paste is {:.1} MB, over the 1 MB limit. Save it to a file and @mention it.",
                text.len() as f64 / 1_000_000.0
            ));
            return;
        }
        self.input_error = None;
        // A big paste is kept whole and shown as a chip, so the box stays
        // small and what is typed around it stays readable.
        let lines = text.lines().count();
        if lines > PASTE_CHIP_LINES {
            self.paste_chip = Some((text.to_owned(), lines));
        }
        self.composer.paste(text);
    }

    /// The question or form the live run is waiting on, if any.
    ///
    /// A surface that is done, failed or cancelled is no longer asking,
    /// whatever its kind: a flow closes its question the moment it is answered
    /// or dismissed, and keys must stop going to it then.
    ///
    /// A question may also sit **inside a stack** — the trust prompt is the
    /// files it is about, then the question. The answer is addressed to the
    /// surface that was put up, the stack, because that is the id whoever asked
    /// is waiting on; the question inside it has none of its own.
    #[must_use]
    pub fn asking(&self) -> Option<(String, orrery_proto::Surface)> {
        let turn = self.asking_turn()?;
        turn.surfaces
            .iter()
            .filter(|s| {
                !matches!(
                    s.status,
                    Some(
                        orrery_proto::Status::Done
                            | orrery_proto::Status::Failed
                            | orrery_proto::Status::Cancelled
                    )
                )
            })
            .find_map(|view| {
                // Only what can ask is copied: the streaming answer was cloned whole per frame.
                let inner = match &view.kind {
                    orrery_proto::SurfaceKind::Question { .. }
                    | orrery_proto::SurfaceKind::Form { .. } => {
                        Some(crate::testing::as_surface(view))
                    }
                    orrery_proto::SurfaceKind::Stack {
                        children,
                        collapsed: false,
                        ..
                    } => children.iter().find_map(asked_in).cloned(),
                    _ => None,
                };
                inner.map(|inner| (view.id.clone(), inner))
            })
    }

    /// Where a question waits: the live run, else the newest unsettled turn.
    /// A host asks outside any run too (the `/extensions` batch's consent,
    /// decision 0107 §4): its surface lands in the store's detached turn,
    /// and its keys must reach it, or they go to whatever is behind it.
    fn asking_turn(&self) -> Option<&orrery_client::TurnView> {
        self.store
            .live()
            .or_else(|| self.store.state().turns.iter().rev().find(|t| !t.settled))
    }

    /// The surface the live run put up to ask, whole — a stack with its
    /// title, not only the question inside: what the dock draws (decision
    /// 0004).
    fn asking_view(&self) -> Option<orrery_client::SurfaceView> {
        let (id, _) = self.asking()?;
        self.asking_turn()?
            .surfaces
            .iter()
            .find(|s| s.id == id)
            .cloned()
    }

    /// Put the cursor on a new question's default, and forget a form that is
    /// no longer on screen.
    fn sync_asking(&mut self) {
        let asking = self.asking();
        let id = asking.as_ref().map(|(id, _)| id.clone());
        if self.form.as_ref().map(|f| &f.id) != id.as_ref() {
            self.form = None;
            self.live.field = 0;
        }
        if self.asked == id {
            return;
        }
        self.asked.clone_from(&id);
        self.jump.clear();
        let at = match asking.as_ref().map(|(_, s)| &s.kind) {
            // Somebody else's: no cursor on any choice.
            _ if self.choosing_elsewhere().is_some() => usize::MAX,
            Some(orrery_proto::SurfaceKind::Question {
                choices, default, ..
            }) => default
                .as_ref()
                .and_then(|d| choices.iter().position(|c| &c.value == d))
                .unwrap_or(0),
            _ => 0,
        };
        self.live.selection = widgets::question::Selection {
            at,
            picked: Vec::new(),
        };
    }

    /// What the toasts on screen say, oldest first.
    #[must_use]
    pub fn toast_texts(&self) -> Vec<String> {
        self.toasts
            .iter()
            .map(|(text, _, _)| text.clone())
            .collect()
    }

    /// The consent prompt awaiting an answer, if there is one.
    #[must_use]
    pub fn prompt(&self) -> Option<&PromptView> {
        self.store
            .state()
            .turns
            .iter()
            .flat_map(|t| t.prompts.iter())
            .find(|p| p.resolved.is_none())
    }

    /// What is left of a prompt's deadline.
    #[must_use]
    pub fn remaining_ms(&self, prompt: &PromptView) -> u64 {
        let raised = self.raised.get(&prompt.id).copied().unwrap_or(self.now_ms);
        prompt
            .deadline_ms
            .saturating_sub(self.now_ms.saturating_sub(raised))
    }

    /// Whether keys answer the question on screen. Not while someone types: a letter meant for
    /// the message would allow or deny for them. Tab gives the question the keys.
    fn bar_has_keys(&self) -> bool {
        let quiet = self.now_ms.saturating_sub(self.other_key) >= QUIET_MS;
        self.on_screen.0.is_some()
            && (self.given == self.on_screen.0 || (self.settled() && quiet && !self.typing()))
            && self
                .prompt()
                .is_some_and(|p| widgets::question::accepts_answer(p, self.remaining_ms(p)))
    }

    /// Whether the question has been on screen long enough for a key to be meant for it.
    fn settled(&self) -> bool {
        self.now_ms.saturating_sub(self.on_screen.1) >= QUIET_MS
    }

    /// Whether something is half written, in the message or in a search. The message counts under
    /// a list too: one that opens by itself in mid-word must not hand the question the next letter.
    fn typing(&self) -> bool {
        self.searching() || !self.composer.text().trim().is_empty()
    }

    /// Whether the question on screen still takes an answer, and has the keys rather than a message.
    fn answerable(&self) -> bool {
        self.prompt().is_some_and(|p| self.remaining_ms(p) > 0) && !self.bar_waits()
    }

    /// Whether the question waits beside a message being typed, and says how to get to it.
    fn bar_waits(&self) -> bool {
        self.on_screen.0.is_some() && self.given != self.on_screen.0 && self.typing()
    }

    /// Print every settled turn that has not been printed yet.
    ///
    /// Once, by id. A turn that is already in `printed` is skipped however many
    /// times the store reports it settled, which is what keeps a re-attach from
    /// duplicating the transcript.
    ///
    /// # Errors
    ///
    /// Whatever the terminal said.
    pub fn flush_scrollback(&mut self, sink: &mut dyn Scrollback) -> std::io::Result<()> {
        // Fullscreen keeps the transcript in its own thread; there is no
        // terminal scrollback to write to.
        if self.fullscreen() {
            return Ok(());
        }
        let width = sink.width().max(1);
        // The banner stays live while its mark traces itself, and goes to
        // scrollback, settled, when it has finished.
        let spinning = self
            .intro
            .as_ref()
            .filter(|_| !self.reduced_motion)
            .filter(|(_, _, start)| self.now_ms.saturating_sub(*start) < widgets::banner::INTRO_MS)
            .map(|(turn, _, _)| turn.clone());
        if spinning.is_none() {
            self.intro = None;
        }
        let pending: Vec<String> = self
            .store
            .settled()
            .map(|t| t.id.clone())
            .filter(|id| !self.printed.contains(id))
            // Everything after the banner waits for it, so the transcript
            // keeps its order.
            .take_while(|id| spinning.as_ref() != Some(id))
            // A turn stays live while its `done` or `error` plays, and so
            // does everything after it; a screen reader's goes out at once, so its `done` follows it.
            .take_while(|id| self.screen_reader || self.holding() != Some(id.as_str()))
            .collect();
        for id in pending {
            let Some(turn) = self.store.turn(&id).cloned() else {
                continue;
            };
            let turn = self.segmented(&turn).unwrap_or(turn);
            let prompt = self
                .prompts
                .remove(&id)
                .filter(|_| !self.echoed.contains(&id));
            // Scrollback is written once: the reasoning goes in folded.
            let thought = self.thought(&turn).map(|t| Thought { open: None, ..t });
            let head = Head {
                echo: prompt.as_deref(),
                thought: thought.as_ref(),
            };
            let height = Self::turn_height_with(&turn, head, width);
            let theme = self.theme;
            sink.insert_before(height, &mut |buf: &mut Buffer| {
                Self::draw_turn_with(&turn, head, buf, &theme);
            })?;
            self.printed.push(id);
        }
        if self.screen_reader {
            self.echo_live(sink, width)?;
            self.announce(sink)?;
            self.tell_request(sink, width)?;
        }
        Ok(())
    }

    /// Screen-reader mode: the running turn's prompt goes to scrollback as soon as the turn
    /// starts, so what is said about it (`thinking`) comes after its question, not before.
    fn echo_live(&mut self, sink: &mut dyn Scrollback, width: u16) -> std::io::Result<()> {
        let Some(live) = self.store.live().cloned() else {
            return Ok(());
        };
        if self.echoed.contains(&live.id) {
            return Ok(());
        }
        let Some(prompt) = self.prompts.get(&live.id).cloned() else {
            return Ok(());
        };
        // The turn's own head, drawn as the turn draws it, with nothing under it yet.
        let mut head_only = live;
        head_only.surfaces.clear();
        head_only.prompts.clear();
        head_only.reasoning = None;
        head_only.error = None;
        let head = Head {
            echo: Some(prompt.as_str()),
            thought: None,
        };
        let height = Self::turn_height_with(&head_only, head, width);
        let theme = self.theme;
        sink.insert_before(height, &mut |buf: &mut Buffer| {
            Self::draw_turn_with(&head_only, head, buf, &theme);
        })?;
        self.echoed.insert(head_only.id);
        Ok(())
    }

    /// Screen-reader mode: a changed state goes into scrollback as one plain line
    /// (`thinking`, `done · 4s`), which a reader says once, in place of the status row.
    fn announce(&mut self, sink: &mut dyn Scrollback) -> std::io::Result<()> {
        let Some(status) = self.status(self.asking().is_some()) else {
            self.announced = None;
            return Ok(());
        };
        // The running states' titles carry a ticking count: only their name is said.
        let line = match status.state {
            AgentState::Waiting | AgentState::Done | AgentState::Error => status.title,
            state => state.name().to_owned(),
        };
        if self.announced.as_deref() == Some(line.as_str()) {
            return Ok(());
        }
        let text = orrery_cells::printable_str(&line);
        self.announced = Some(line);
        sink.insert_before(1, &mut |buf: &mut Buffer| {
            let area = buf.area;
            buf.set_stringn(
                area.x,
                area.y,
                &text,
                usize::from(area.width),
                ratatui::style::Style::default(),
            );
        })
    }

    /// Screen-reader mode: a question's whole request goes to scrollback once, as plain lines. The bar
    /// is redrawn in place, which a reader may never say.
    fn tell_request(&mut self, sink: &mut dyn Scrollback, width: u16) -> std::io::Result<()> {
        let Some(prompt) = self.prompt().filter(|p| self.told.as_ref() != Some(&p.id)) else {
            return Ok(());
        };
        let rows = orrery_cells::request_rows(&prompt.reason, usize::from(width));
        self.told = Some(prompt.id.clone());
        for page in rows.chunks(200) {
            let height = u16::try_from(page.len()).unwrap_or(200);
            sink.insert_before(height, &mut |buf: &mut Buffer| {
                let area = buf.area;
                for (y, row) in (area.y..).zip(page) {
                    let style = ratatui::style::Style::default();
                    buf.set_stringn(area.x, y, row, usize::from(area.width), style);
                }
            })?;
        }
        Ok(())
    }

    /// The whole live area: surfaces, consent bar, composer, footer.
    ///
    /// Drawn only when something changed, so a thousand appends inside one
    /// frame budget cost one draw.
    pub fn draw_if_dirty(&mut self, buf: &mut Buffer) -> bool {
        if !self.dirty {
            return false;
        }
        self.draw(buf);
        true
    }

    /// Draw unconditionally. `^L`, and the first frame.
    pub fn draw(&mut self, buf: &mut Buffer) {
        // Components draw with this client's own view state; the one with the
        // keys draws its focus.
        let _views = orrery_cells::catalog::scope(
            self.catalog_views.clone(),
            self.pane_focus.as_ref().map(|id| id.as_str().to_owned()),
            self.data_scope(),
        );
        let area = buf.area;
        crate::marks::begin_frame();
        self.draws += 1;
        self.dirty = false;
        self.footer.thought = self.has_thought();
        if self.fullscreen() {
            self.draw_fullscreen(buf);
            return;
        }
        let suggestions: Vec<CommandSpec> = self.suggestions().into_iter().cloned().collect();
        // Suggestions take the footer's place, as many as fit in six rows.
        let hint_h = u16::try_from(suggestions.len().min(6)).unwrap_or(6);
        let footer_h = u16::from(hint_h == 0);
        let masked = self.answering_secret();
        let (label, hint) = self.input_words();
        let composer_h = self.composer.boxed_height_for(&crate::composer::Boxed {
            masked,
            hint: hint.as_deref(),
            ..Default::default()
        });
        let asking = self.asking();
        let mut waiting = self.waiting_lines();
        let mut notices = self.notice_texts();
        // The question first: what else is above the input gives its rows when the request needs them.
        let room = usize::from(area.height.saturating_sub(footer_h + composer_h + hint_h));
        let others = waiting.len() + notices.len();
        let consent = self.consent_rows(usize::from(area.width), room);
        if consent.len() + others > room && !consent.is_empty() {
            waiting.clear();
            notices.clear();
        }
        let consent_h = u16::try_from(consent.len()).unwrap_or(u16::MAX);
        let queued_h = u16::try_from(waiting.len() + notices.len()).unwrap_or(3);
        let chrome = footer_h
            .saturating_add(composer_h)
            .saturating_add(consent_h)
            .saturating_add(hint_h)
            .saturating_add(queued_h);
        let free = area.height.saturating_sub(chrome);
        // A cloud session's setup and changes, between the turn and the input.
        let session = self.session_rows(
            usize::from(area.width),
            Self::session_cap(usize::from(free)),
        );
        let session_h = u16::try_from(session.len()).unwrap_or(0);
        let live_h = free.saturating_sub(session_h);

        // The banner, while its mark traces itself, above whatever is live.
        let mut live_top = area.y;
        if let Some((_, payload, start)) = &self.intro {
            let h = widgets::banner::measure(payload, area.width).min(live_h);
            widgets::banner::render_at(
                payload,
                Some(self.now_ms.saturating_sub(*start)),
                Rect {
                    x: area.x,
                    y: area.y,
                    width: area.width,
                    height: h,
                },
                buf,
                &self.theme,
            );
            live_top = live_top.saturating_add(h);
        }
        // The turn in flight, or the one that just ended while its `done`
        // plays; the agent's state is pinned to its last element.
        let live = self
            .store
            .live()
            .or_else(|| self.holding().and_then(|id| self.store.turn(id)))
            // A screen reader's turn already in scrollback is not drawn again.
            .filter(|t| !self.printed.contains(&t.id))
            .cloned()
            .map(|t| self.segmented(&t).unwrap_or(t));
        let echo = live
            .as_ref()
            .filter(|t| !self.echoed.contains(&t.id))
            .and_then(|t| self.prompts.get(&t.id).cloned());
        let thought = live.as_ref().and_then(|t| self.thought(t));
        let live_area = Rect {
            x: area.x,
            y: live_top,
            width: area.width,
            height: live_h.saturating_sub(live_top - area.y),
        };
        // A screen reader is told the state as a new line (`announce`), never a redrawn row.
        let pin = self
            .status(asking.is_some())
            .filter(|_| !self.screen_reader)
            .map(|status| self.pin(status, live_area));
        self.live.render_pinned(
            live.as_ref(),
            Head {
                echo: echo.as_deref(),
                thought: thought.as_ref(),
            },
            pin.as_ref(),
            live_area,
            buf,
            &self.theme,
        );

        let row = |y: u16, h: u16| Rect {
            x: area.x,
            y,
            width: area.width,
            height: h,
        };
        let mut y = area.y.saturating_add(live_h);
        let paint = crate::paint::Paint::new(self.kind(), self.now_ms);
        for line in &session {
            paint.row(line, area.x, y, area.width, buf);
            y = y.saturating_add(1);
        }
        for line in &waiting {
            widgets::put(
                buf,
                row(y, 1),
                0,
                &widgets::elide(line, usize::from(area.width)),
                self.theme.muted(),
            );
            y = y.saturating_add(1);
        }
        for (line, style) in &notices {
            widgets::put(
                buf,
                row(y, 1),
                0,
                &widgets::elide(line, usize::from(area.width)),
                self.theme.text(*style),
            );
            y = y.saturating_add(1);
        }
        for line in &consent {
            paint.row(line, area.x, y, area.width, buf);
            y = y.saturating_add(1);
        }
        let placeholder = self.placeholder(asking.as_ref().map(|(_, s)| s));
        let boxed = crate::composer::Boxed {
            masked,
            placeholder,
            label: label.as_deref(),
            hint: hint.as_deref(),
        };
        let caret = self
            .composer
            .render_boxed(row(y, composer_h), buf, &self.theme, &boxed);
        self.caret = caret.filter(|_| self.shows_caret());
        y = y.saturating_add(composer_h);
        if hint_h > 0 {
            self.draw_suggestions(&suggestions, y, area, buf);
        } else {
            self.footer
                .render_with(row(y, footer_h), buf, &self.theme, self.model.as_deref());
        }
    }

    /// The commands the line typed so far could be, one per row from `y`.
    fn draw_suggestions(&self, suggestions: &[CommandSpec], y: u16, area: Rect, buf: &mut Buffer) {
        let width = suggestions
            .iter()
            .map(|s| s.usage().chars().count())
            .max()
            .unwrap_or(0)
            + 3;
        let one = suggestions.len() == 1;
        for (n, spec) in suggestions.iter().take(6).enumerate() {
            let line = format!("  {:<width$}{}", spec.usage(), spec.summary);
            let style = if n == 0 && !one {
                self.theme.accent()
            } else if one {
                self.theme.text(None)
            } else {
                self.theme.muted()
            };
            let n = u16::try_from(n).unwrap_or(0);
            widgets::put(
                buf,
                Rect {
                    x: area.x,
                    y: y + n,
                    width: area.width,
                    height: 1,
                },
                0,
                &widgets::elide(&line, usize::from(area.width)),
                style,
            );
        }
    }

    /// A tool call started or settled: when, on this client's clock.
    fn note_tool(&mut self, turn: &str, surface: &str) {
        let Some(view) = self
            .store
            .turn(turn)
            .and_then(|t| t.surfaces.iter().find(|s| s.id == surface))
        else {
            return;
        };
        let orrery_proto::SurfaceKind::Stack {
            title: Some(_),
            children,
            ..
        } = &view.kind
        else {
            return;
        };
        if !orrery_cells::from::is_tool_call(children) {
            return;
        }
        let now = self.now_ms;
        let clock = self
            .tool_clock
            .entry(surface.to_owned())
            .or_insert((now, None));
        let done = matches!(
            view.status,
            Some(
                orrery_proto::Status::Done
                    | orrery_proto::Status::Failed
                    | orrery_proto::Status::Cancelled
            )
        );
        if done && clock.1.is_none() {
            clock.1 = Some(now);
        }
    }

    /// A tool call's duration so far, as its row shows it.
    pub(crate) fn tool_dur(&self, surface: &str) -> Option<String> {
        let (start, end) = self.tool_clock.get(surface)?;
        Some(orrery_cells::from::dur(
            end.unwrap_or(self.now_ms).saturating_sub(*start),
        ))
    }

    /// A turn ended: the window title says how, and while the window is
    /// away the bell rings and the OS is told (element L2·36).
    fn notify_settled(&mut self, turn: &str) {
        let Some(line) = self.prompts.get(turn).cloned() else {
            self.outcome = IDLE;
            return;
        };
        if is_command(&line) {
            return;
        }
        let Some(view) = self.store.turn(turn) else {
            return;
        };
        let (glyph, word, body) = match (&view.error, view.cancelled) {
            (Some(e), _) => ("✗", "error", e.message.clone()),
            (None, true) => ("×", "interrupted", "Turn interrupted".to_owned()),
            (None, false) => (
                "✓",
                "done",
                format!("Turn done · {}", line.chars().take(40).collect::<String>()),
            ),
        };
        self.outcome = match word {
            "done" => "state=done:app=orrery",
            "error" => "state=error:app=orrery",
            _ => IDLE,
        };
        self.effects
            .push(keys::Effect::Title(format!("{glyph} orrery — {word}")));
        self.ring(&body);
    }

    /// Remember how a prompt's run ended, to show it once. The banner's run
    /// and a command's run say how they ended themselves; only a prompt gets
    /// `done` or `error` here.
    fn note_ended(&mut self, turn: &str) {
        let Some(line) = self.prompts.get(turn) else {
            return;
        };
        if line.starts_with('/') {
            return;
        }
        let Some(view) = self.store.turn(turn) else {
            return;
        };
        let secs = self.now_ms.saturating_sub(self.started_ms) / 1000;
        let (state, title) = match (&view.error, view.cancelled) {
            (Some(error), _) => (AgentState::Error, format!("error · {}", error.message)),
            (None, true) => (AgentState::Error, "interrupted".to_owned()),
            (None, false) => (AgentState::Done, format!("done · {secs}s")),
        };
        self.ended = Some(Ended {
            turn: turn.to_owned(),
            state,
            title,
            at: self.now_ms,
        });
    }

    /// The ended turn still held live while its state plays, if one is.
    fn holding(&self) -> Option<&str> {
        self.ended
            .as_ref()
            .filter(|e| self.now_ms.saturating_sub(e.at) < e.state.cycle_ms())
            .map(|e| e.turn.as_str())
    }

    /// What the agent is doing, as the design's states name it — with its
    /// line and the dim one under it — or nothing when there is nothing to
    /// say. Nothing while a question waits either: the question is what is on
    /// screen then.
    fn status(&self, asking: bool) -> Option<StatusView> {
        if !self.footer.in_turn {
            self.holding()?;
            let ended = self.ended.as_ref()?;
            return Some(StatusView {
                state: ended.state,
                since: ended.at,
                title: ended.title.clone(),
                detail: String::new(),
            });
        }
        // A question or form the turn ends on is waiting for a person, as much
        // as a consent prompt is.
        let open_question = self
            .store
            .live()
            .and_then(|t| t.surfaces.last())
            .is_some_and(|s| {
                !matches!(
                    s.status,
                    Some(
                        orrery_proto::Status::Done
                            | orrery_proto::Status::Failed
                            | orrery_proto::Status::Cancelled
                    )
                ) && matches!(
                    s.kind,
                    orrery_proto::SurfaceKind::Question { .. }
                        | orrery_proto::SurfaceKind::Form { .. }
                )
            });
        if asking || open_question {
            return Some(StatusView {
                state: AgentState::Waiting,
                since: self.started_ms,
                title: "needs your answer".to_owned(),
                detail: String::new(),
            });
        }
        let secs = self.now_ms.saturating_sub(self.started_ms) / 1000;
        let interrupt = "esc to interrupt".to_owned();
        if let Some(prompt) = self.prompt() {
            return Some(StatusView {
                state: AgentState::Waiting,
                since: self.raised.get(&prompt.id).copied().unwrap_or(self.now_ms),
                title: "needs approval".to_owned(),
                // What and the keys are on the consent bar under it.
                detail: String::new(),
            });
        }
        let live = self.store.live();
        // A tool call still running is the newest thing that is executing.
        let running = live.and_then(|t| {
            t.surfaces
                .iter()
                .rev()
                .find_map(|s| match (&s.status, &s.kind) {
                    (
                        Some(orrery_proto::Status::Running),
                        orrery_proto::SurfaceKind::Stack {
                            title: Some(name), ..
                        },
                    ) => Some(name.clone()),
                    _ => None,
                })
        });
        // The call itself, with its arguments, is the element beside the mark.
        if let Some(name) = running {
            return Some(StatusView {
                state: AgentState::Executing,
                since: self.started_ms,
                title: format!("running  {name} · {secs}s"),
                detail: interrupt,
            });
        }
        let command = live
            .and_then(|t| self.prompts.get(&t.id))
            .is_some_and(|line| line.starts_with('/'));
        Some(StatusView {
            state: if command {
                AgentState::Loading
            } else {
                AgentState::Thinking
            },
            since: self.started_ms,
            title: if command {
                format!("working · {secs}s")
            } else {
                format!("thinking · {secs}s")
            },
            detail: interrupt,
        })
    }

    /// The state as the live region pins it to the turn's last element: the
    /// 13 px mark, packed small, in the gutter. Without
    /// colour, or without the rows for the mark, a spinner glyph leads the
    /// words instead.
    fn pin(&self, status: StatusView, area: Rect) -> Pin {
        let style = match status.state {
            AgentState::Waiting => self.theme.text(Some(orrery_proto::TextStyle::Warning)),
            AgentState::Done => self.theme.text(Some(orrery_proto::TextStyle::Success)),
            AgentState::Error => self.theme.text(Some(orrery_proto::TextStyle::Error)),
            _ => self.theme.accent(),
        };
        let marked = self.theme.colour
            && area.height >= widgets::pixel::PIN_ROWS
            && area.width >= widgets::pixel::PIN_COLS + 24;
        let title = if marked {
            status.title
        } else {
            let glyph = match status.state {
                _ if !self.reduced_motion => {
                    SPINNER[usize::try_from(self.now_ms / 120).unwrap_or(0) % SPINNER.len()]
                }
                AgentState::Waiting => "!",
                AgentState::Done => "✓",
                AgentState::Error => "✗",
                _ => "✻",
            };
            format!("{glyph} {}", status.title)
        };
        // Reduced motion: a running state's first frame, `done` and `error` their last.
        let ms = match status.state {
            _ if !self.reduced_motion => self.now_ms.saturating_sub(status.since),
            AgentState::Done | AgentState::Error => status.state.cycle_ms(),
            _ => 0,
        };
        Pin {
            state: status.state,
            ms,
            title,
            detail: status.detail,
            style,
            marked,
        }
    }

    /// What the empty input box says, which is what the keys do right now.
    fn placeholder(&self, asking: Option<&orrery_proto::Surface>) -> &'static str {
        if self.answerable() {
            return self.request.hint().map_or(
                "answer above: y allow once · a always · n deny",
                |(_, say)| say,
            );
        }
        if self.choosing_elsewhere().is_some() {
            return "type to queue a message";
        }
        match asking.map(|s| &s.kind) {
            Some(orrery_proto::SurfaceKind::Question { choices, .. }) if !choices.is_empty() => {
                "↑↓ to choose · enter to select · esc to cancel"
            }
            Some(orrery_proto::SurfaceKind::Question { .. }) if self.input_multiline() => {
                "type your answer · enter to send · shift+enter for a new line"
            }
            Some(orrery_proto::SurfaceKind::Question { .. }) => {
                "type your answer · enter to send · esc to cancel"
            }
            Some(orrery_proto::SurfaceKind::Form { .. }) => {
                "type the value · enter for the next field · esc to cancel"
            }
            _ if self.busy() && self.steerable() => "type to steer · esc to interrupt",
            _ if self.busy() => "type to queue a message · esc to interrupt",
            _ => "Type a message, or / for commands",
        }
    }

    /// Feed one key.
    pub fn key(&mut self, key: KeyEvent) -> Vec<Outgoing> {
        let out = self.press(key);
        self.other_key = self.now_ms;
        out
    }

    fn press(&mut self, key: KeyEvent) -> Vec<Outgoing> {
        self.dirty = true;
        if let Some(out) = self.placed_key(key) {
            return out;
        }
        if let Some(out) = self.ext_key(key) {
            return out;
        }
        if let Some(out) = self.screen_key(key) {
            return out;
        }
        // Fullscreen scrolls its own thread: a page at a time, or to either
        // end. Before anything else, so a question on screen does not eat them.
        if self.fullscreen() {
            use crossterm::event::{KeyCode, KeyModifiers};
            let page = i32::from(self.thread_rows.saturating_sub(2).max(1));
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::PageUp => {
                    self.scroll_by(page);
                    self.thread_focus = true;
                    return Vec::new();
                }
                KeyCode::PageDown => {
                    self.scroll_by(-page);
                    return Vec::new();
                }
                KeyCode::Home if ctrl => {
                    self.scroll_by(i32::from(u16::MAX));
                    return Vec::new();
                }
                KeyCode::End if ctrl => {
                    self.follow();
                    return Vec::new();
                }
                _ => {}
            }
        }
        // Ctrl+O opens or folds the newest reasoning (decision 0005), whatever
        // else is on screen: it changes nothing but this client's view.
        if key.code == crossterm::event::KeyCode::Char('o')
            && key
                .modifiers
                .contains(crossterm::event::KeyModifiers::CONTROL)
        {
            self.toggle_newest_fold();
            return Vec::new();
        }
        // A question takes the keys only when nobody is typing, or once Tab gave them.
        if let Some(prompt) = self.prompt().cloned() {
            let remaining = self.remaining_ms(&prompt);
            if widgets::question::accepts_answer(&prompt, remaining) {
                // Stopping outranks answering (decision 0005): Esc denies and
                // stops, ^C stops. ^D leaves (decision 0028): the question
                // stays unanswered, and the host closes the run.
                let ctrl = key
                    .modifiers
                    .contains(crossterm::event::KeyModifiers::CONTROL);
                let deny = Outgoing::Consent {
                    prompt: prompt.id.clone(),
                    answer: orrery_proto::ConsentAnswerKind::Deny,
                };
                match key.code {
                    crossterm::event::KeyCode::Esc => return vec![deny, Outgoing::Cancel],
                    crossterm::event::KeyCode::Char('c') if ctrl => {
                        return vec![deny, Outgoing::Cancel];
                    }
                    crossterm::event::KeyCode::Char('d') if ctrl => {
                        self.running = false;
                        return vec![Outgoing::Exit];
                    }
                    crossterm::event::KeyCode::Tab
                        if self.settled() && !self.bar_has_keys() && !self.completing() =>
                    {
                        self.given = Some(prompt.id);
                        return Vec::new();
                    }
                    _ => {}
                }
            }
            if self.bar_has_keys() {
                use orrery_proto::ConsentAnswerKind::{AllowAlways, AllowOnce};
                let enter = key.code == crossterm::event::KeyCode::Enter && self.consent_at < 2;
                let allows = enter || matches!(consent_key(key), Some(AllowOnce | AllowAlways));
                // A yes counts only for a request shown to its end. The key does nothing, not even
                // turn the page: held down, it would reach the end and allow.
                if allows && !self.request.seen() {
                    self.given = Some(prompt.id);
                    return Vec::new();
                }
                if let Some(answer) = consent_key(key) {
                    self.consent_at = 0;
                    self.given = None;
                    self.explain = false;
                    return vec![Outgoing::Consent {
                        prompt: prompt.id,
                        answer,
                    }];
                }
                // ←→ move over the choices, enter takes the one under the
                // cursor, e says the reason in the folder's row, ↓↑ page a long request.
                match key.code {
                    crossterm::event::KeyCode::Down | crossterm::event::KeyCode::Up
                        if self.request.paged() =>
                    {
                        self.request
                            .turn(key.code == crossterm::event::KeyCode::Down);
                        self.given = Some(prompt.id);
                        return Vec::new();
                    }
                    crossterm::event::KeyCode::Left => {
                        self.consent_at = self.consent_at.checked_sub(1).unwrap_or(4);
                        self.given = Some(prompt.id);
                        return Vec::new();
                    }
                    crossterm::event::KeyCode::Right | crossterm::event::KeyCode::Tab => {
                        self.consent_at = (self.consent_at + 1) % 5;
                        self.given = Some(prompt.id);
                        return Vec::new();
                    }
                    crossterm::event::KeyCode::BackTab => {
                        self.given = None;
                        return Vec::new();
                    }
                    crossterm::event::KeyCode::Char('e') => {
                        self.explain = !self.explain;
                        self.given = Some(prompt.id);
                        return Vec::new();
                    }
                    crossterm::event::KeyCode::Enter => {
                        let answer = match self.consent_at {
                            0 => orrery_proto::ConsentAnswerKind::AllowOnce,
                            1 => orrery_proto::ConsentAnswerKind::AllowAlways,
                            3 => orrery_proto::ConsentAnswerKind::DenyAlways,
                            4 => {
                                self.explain = !self.explain;
                                self.given = Some(prompt.id);
                                return Vec::new();
                            }
                            _ => orrery_proto::ConsentAnswerKind::Deny,
                        };
                        self.consent_at = 0;
                        self.given = None;
                        self.explain = false;
                        return vec![Outgoing::Consent {
                            prompt: prompt.id,
                            answer,
                        }];
                    }
                    _ => {}
                }
                // A letter that is no answer starts a message. A list or a pane behind the
                // question never gets it: there it could remove or stop something.
                let letter = matches!(key.code, crossterm::event::KeyCode::Char(_))
                    && !key.modifiers.intersects(
                        crossterm::event::KeyModifiers::CONTROL
                            | crossterm::event::KeyModifiers::ALT,
                    );
                if !letter || !self.box_takes_typing() {
                    return Vec::new();
                }
                self.given = None;
            }
        }
        // The tasks list has the keys while it is open (decision 0027).
        if self.fullscreen()
            && let Some(out) = self.tasks_key(key)
        {
            return out;
        }
        // The task indicator, focused or reached from the input (decision
        // 0031 §2).
        if self.fullscreen()
            && let Some(out) = self.indicator_key(key)
        {
            return out;
        }
        // Somebody else's question (decision 0058 §5): no cursor to move, and
        // no Esc that would close it on their screen. Typing still queues.
        if self.choosing_elsewhere().is_some()
            && matches!(
                key.code,
                crossterm::event::KeyCode::Esc
                    | crossterm::event::KeyCode::Up
                    | crossterm::event::KeyCode::Down
            )
        {
            return Vec::new();
        }
        if let Some(out) = self.answer_key(key) {
            return out;
        }
        // An overlay element whose props fail draws its error; Esc closes it
        // and every other key goes on as if it were not there.
        if self.fullscreen()
            && key.code == crossterm::event::KeyCode::Esc
            && let Some(node) = self.failed_overlay()
        {
            return vec![crate::event::Outgoing::UiIntent {
                node,
                action: "close".to_owned(),
                value: serde_json::Value::Null,
            }];
        }
        // `/extensions` (decision 0100): its keys and its search, before the list's own keys.
        if self.fullscreen()
            && let Some(out) = self.extensions_key(key)
        {
            return out;
        }
        // A list or a button the host is waiting on takes ↑↓ and Enter.
        if self.fullscreen()
            && let Some(out) = self.node_key(key)
        {
            return out;
        }
        // Tab completes the command being typed, to the first that fits.
        if key.code == crossterm::event::KeyCode::Tab {
            let text = self.composer.text();
            if text.starts_with('/') && !text.contains(char::is_whitespace) {
                let first = self.suggestions().first().map(|s| s.name.clone());
                if let Some(first) = first {
                    self.composer.set_text(format!("{first} "));
                }
            }
            return Vec::new();
        }
        // Esc stops whatever runs, the way it does in Claude Code; `^C` does
        // too, and clears the line when nothing is.
        let busy = self.busy();
        if key.code == crossterm::event::KeyCode::Esc && busy {
            return vec![Outgoing::Cancel];
        }
        // Esc on an empty, idle prompt dismisses the newest notice (decision 0083 §2).
        if key.code == crossterm::event::KeyCode::Esc
            && self.composer.text().is_empty()
            && let Some(n) = self.notices().into_iter().next()
        {
            return vec![Outgoing::UiIntent {
                node: orrery_proto::ui::NOTICES.into(),
                action: "dismiss".into(),
                value: serde_json::Value::String(n.id),
            }];
        }
        let before = self.composer.text().to_owned();
        let secret = self.answering_secret()
            || (self.asking().is_none()
                && matches!(
                    self.input_node(),
                    Some((orrery_proto::InputMode::Secret, _))
                ));
        self.composer.set_secret(secret);
        let action = self.composer.key(key, busy);
        if self.composer.text().trim().is_empty() {
            self.kept = None;
        }
        match action {
            Action::None => Vec::new(),
            Action::Redraw => {
                self.dirty = true;
                Vec::new()
            }
            // ^D quits (decisions 0005, 0028). Leaving is not cancelling: no
            // cancel goes out, and the host closes what runs — it ends
            // `closed`, and `--continue` carries it on.
            Action::Send(Outgoing::Exit) => {
                self.running = false;
                vec![Outgoing::Exit]
            }
            // `/theme` and `/cost` are this client's: view state, and what
            // the host already counted per turn.
            // …unless an extension registered it, and the host runs it.
            Action::Send(Outgoing::Command { name, .. })
                if name == "theme" && self.fullscreen() && !self.host_runs("/theme") =>
            {
                self.open_theme_picker();
                Vec::new()
            }
            Action::Send(Outgoing::Command { name, .. })
                if name == "cost" && self.fullscreen() && !self.host_runs("/cost") =>
            {
                self.overlay = Some(screen::Overlay::Cost);
                Vec::new()
            }
            Action::Send(out) => {
                if !matches!(out, Outgoing::Submit(_) | Outgoing::Command { .. }) {
                    return vec![out];
                }
                let line = before.trim().to_owned();
                self.kept = None;
                // In an agent's view typing goes to that agent (decision 0031
                // §4): at once, busy or not, and not echoed in main's thread —
                // the host puts it in the agent's inbox and its view shows it.
                if matches!(out, Outgoing::Submit(_))
                    && self.fullscreen()
                    && self.agent_view().is_some()
                {
                    return vec![out];
                }
                // A prompt typed while the run works steers it: the host folds
                // it into the agent's next step and draws `↳ steer: …` where
                // it landed (decision 0008). Nothing is queued on this side.
                if self.footer.in_turn
                    && self.queued.is_empty()
                    && matches!(out, Outgoing::Submit(_))
                    && self.steerable()
                {
                    return vec![out];
                }
                // `/tasks`, `/ps` and a bare `/extensions` are host chrome, not a run
                // (decision 0027): they go at once, busy or not, and echo nothing. Kept
                // as an echo, the line waited for a run that never came: "Turn running".
                if matches!(&out, Outgoing::Command { name, args } if name == "tasks"
                    || name.starts_with("tasks ")
                    || name == "ps"
                    || (name == "extensions" && args.is_none()))
                {
                    return vec![out];
                }
                // A command typed while something runs waits its turn: it is
                // not input to the run.
                if self.footer.in_turn || !self.queued.is_empty() {
                    self.queued.push_back((out, line));
                    return Vec::new();
                }
                // The line becomes the echo above the run it starts.
                self.typed.push_back(line);
                vec![out]
            }
        }
    }

    /// Whether Tab has a command to complete.
    fn completing(&self) -> bool {
        let text = self.composer.text();
        text.starts_with('/')
            && !text.contains(char::is_whitespace)
            && self.box_takes_typing()
            && !self.suggestions().is_empty()
    }

    /// Whether the caret is drawn: from the first frame, a question with an empty message
    /// under it is drawn as the one that has the keys.
    fn shows_caret(&self) -> bool {
        self.takes_typing() && (self.on_screen.0.is_none() || self.bar_waits())
    }

    /// Put the cursor on the first choice whose label or value starts with
    /// what has been typed. Nothing matching leaves it where it is.
    fn jump_to(&mut self, choices: &[orrery_proto::Choice]) {
        if self.jump.is_empty() {
            return;
        }
        if let Some(at) = choices.iter().position(|c| {
            c.label.to_ascii_lowercase().starts_with(&self.jump)
                || c.value.to_ascii_lowercase().starts_with(&self.jump)
        }) {
            self.live.selection.at = at;
        }
    }

    /// Whether what is typed goes into the input box right now. Not while a
    /// consent prompt, a list of choices or a node the host waits on takes the
    /// keys, and not when the host disabled the box: a caret there would say
    /// typing goes where it does not.
    fn takes_typing(&self) -> bool {
        !self.bar_has_keys() && self.box_takes_typing()
    }

    /// [`takes_typing`](Self::takes_typing), were there no consent prompt.
    fn box_takes_typing(&self) -> bool {
        if self.choosing_elsewhere().is_some() {
            return true;
        }
        match self.asking().map(|(_, s)| s.kind) {
            Some(orrery_proto::SurfaceKind::Question { choices, .. }) => choices.is_empty(),
            Some(_) => true,
            None => {
                self.active_node().is_none()
                    && self.tasks_node().is_none()
                    && !matches!(
                        self.input_node(),
                        Some((orrery_proto::InputMode::Disabled, _))
                    )
            }
        }
    }

    /// What the input box is labelled with and the hint under it, as the host
    /// declared them (decision 0004). A form of more than one field that the
    /// host labelled as a whole is labelled with the field being typed.
    fn input_words(&self) -> (Option<String>, Option<String>) {
        // The host's words are for whoever is choosing; here, who that is.
        if let Some(line) = self.choosing_elsewhere() {
            return (None, Some(line));
        }
        let (label, hint) = self
            .store
            .ui()
            .and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    orrery_proto::NodeKind::Input { label, hint, .. } => {
                        Some((label.clone(), hint.clone()))
                    }
                    _ => None,
                })
            })
            .unwrap_or_default();
        let field = match self.asking().map(|(_, s)| s.kind) {
            Some(orrery_proto::SurfaceKind::Form { fields, .. }) if fields.len() > 1 => {
                let at = self.form.as_ref().map_or(0, |f| f.at);
                fields.get(at).map(|f| f.label.clone())
            }
            _ => None,
        };
        (field.or(label), hint)
    }

    /// Whether the composer is taking a secret: the form field being answered
    /// is one, so nothing typed may be drawn.
    fn answering_secret(&self) -> bool {
        let Some((_, surface)) = self
            .asking()
            .filter(|_| self.choosing_elsewhere().is_none())
        else {
            return false;
        };
        let orrery_proto::SurfaceKind::Form { fields, .. } = &surface.kind else {
            return false;
        };
        let at = self.form.as_ref().map_or(0, |f| f.at);
        fields
            .get(at)
            .is_some_and(|f| matches!(f.kind, orrery_proto::FieldKind::Secret {}))
    }

    /// Keys, when the live run is asking something.
    ///
    /// - A question with choices: arrows move, Enter picks.
    /// - A question with none: the composer is the answer, and Enter sends it.
    /// - A form: the composer answers one field at a time; Enter moves on, and
    ///   the last field sends them all. A secret field is typed masked and never
    ///   enters history.
    ///
    /// Esc dismisses any of them. Everything else falls through to the
    /// composer, which is where free answers are typed.
    fn answer_key(&mut self, key: KeyEvent) -> Option<Vec<Outgoing>> {
        use crossterm::event::{KeyCode, KeyModifiers};
        self.sync_asking();
        if self.choosing_elsewhere().is_some() {
            return None;
        }
        let (id, surface) = self.asking()?;
        if key.code == KeyCode::Esc {
            self.composer.take();
            return Some(vec![Outgoing::Cancel]);
        }
        let plain_enter = key.code == KeyCode::Enter
            && !key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
        match &surface.kind {
            orrery_proto::SurfaceKind::Question { choices, multi, .. } if !choices.is_empty() => {
                let last = choices.len().saturating_sub(1);
                match key.code {
                    KeyCode::Up => {
                        self.live.selection.at = self.live.selection.at.saturating_sub(1);
                        Some(Vec::new())
                    }
                    KeyCode::Down => {
                        self.live.selection.at = (self.live.selection.at + 1).min(last);
                        Some(Vec::new())
                    }
                    // Several may be picked: space ticks the one under the
                    // cursor (decision 0083 §1).
                    KeyCode::Char(' ') if *multi => {
                        if let Some(c) = choices.get(self.live.selection.at) {
                            let picked = &mut self.live.selection.picked;
                            match picked.iter().position(|v| v == &c.value) {
                                Some(i) => {
                                    picked.remove(i);
                                }
                                None => picked.push(c.value.clone()),
                            }
                        }
                        Some(Vec::new())
                    }
                    KeyCode::Enter => {
                        // Nothing ticked: the one under the cursor.
                        if *multi
                            && self.live.selection.picked.is_empty()
                            && let Some(c) = choices.get(self.live.selection.at)
                        {
                            self.live.selection.picked.push(c.value.clone());
                        }
                        let value = widgets::question::answer(&surface, &self.live.selection)?;
                        Some(vec![Outgoing::Intent { surface: id, value }])
                    }
                    // Typing jumps to the first choice that starts with it.
                    // It is not text for the input box: a word typed here used
                    // to wait there and become the answer to the next
                    // question — an endpoint of `hi`, a model called `hello`.
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        self.jump.push(c.to_ascii_lowercase());
                        self.jump_to(choices);
                        Some(Vec::new())
                    }
                    KeyCode::Backspace => {
                        self.jump.pop();
                        self.jump_to(choices);
                        Some(Vec::new())
                    }
                    _ => None,
                }
            }
            // A multiline answer, like the composer: Shift+Enter or
            // Alt+Enter adds a line, Enter sends it.
            orrery_proto::SurfaceKind::Question { .. }
                if key.code == KeyCode::Enter
                    && self.input_multiline()
                    && key
                        .modifiers
                        .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) =>
            {
                let text = format!("{}\n", self.composer.text());
                self.composer.set_text(text);
                Some(Vec::new())
            }
            orrery_proto::SurfaceKind::Question { .. } if plain_enter => {
                let text = self.composer.take();
                if text.trim().is_empty() {
                    return Some(Vec::new());
                }
                Some(vec![Outgoing::Intent {
                    surface: id,
                    value: serde_json::json!({ "text": text.trim() }),
                }])
            }
            orrery_proto::SurfaceKind::Form { fields, .. } if plain_enter => {
                let mut state =
                    self.form
                        .take()
                        .filter(|f| f.id == id)
                        .unwrap_or_else(|| FormState {
                            id: id.clone(),
                            ..FormState::default()
                        });
                let Some(field) = fields.get(state.at) else {
                    return Some(Vec::new());
                };
                let typed = self.composer.take();
                let value = match typed.trim() {
                    "" => field.default.clone().unwrap_or_default(),
                    typed => typed.to_owned(),
                };
                if field.required && value.is_empty() {
                    self.form = Some(state);
                    return Some(Vec::new());
                }
                state
                    .values
                    .insert(field.name.clone(), serde_json::Value::String(value));
                state.at += 1;
                if state.at < fields.len() {
                    self.live.field = state.at;
                    self.form = Some(state);
                    return Some(Vec::new());
                }
                self.live.field = 0;
                Some(vec![Outgoing::Intent {
                    surface: id,
                    value: serde_json::Value::Object(state.values),
                }])
            }
            _ => None,
        }
    }

    /// Run until the source ends or `^D`.
    ///
    /// # Errors
    ///
    /// The first transport error, or whatever the terminal said.
    pub async fn run(
        &mut self,
        source: &mut dyn FrameSource,
        sink: &mut dyn Scrollback,
    ) -> Result<(), ClientError> {
        while self.running {
            let Some(next) = source.next_frame().await else {
                break;
            };
            match next {
                Ok(frame) => {
                    self.apply(&frame);
                }
                // A gap is reported by the store as well, but a transport that
                // noticed first is still telling the truth: re-attach and keep
                // going rather than ending the session.
                Err(ClientError::Gap { .. }) => continue,
                Err(err) => return Err(err),
            }
            self.flush_scrollback(sink).map_err(ClientError::Io)?;
        }
        self.running = false;
        self.flush_scrollback(sink).map_err(ClientError::Io)?;
        Ok(())
    }

    /// How many rows a settled turn needs in scrollback.
    #[must_use]
    pub fn turn_height(turn: &TurnView, width: u16) -> u16 {
        Self::turn_height_with(turn, Head::default(), width)
    }

    /// The same, with the line that started it echoed above and its reasoning.
    #[must_use]
    pub fn turn_height_with<'a>(turn: &TurnView, head: impl Into<Head<'a>>, width: u16) -> u16 {
        LiveRegion::measure_with(Some(turn), head, width)
            .saturating_add(outcome_rows(turn, width))
            .max(1)
    }

    /// Draw a settled turn into a scrollback block.
    ///
    /// A cancelled turn and a finished one must not read the same: what is in
    /// scrollback is the transcript, and half an answer that looks whole is the
    /// worst thing a transcript can contain. So the outcome is spelled out
    /// underneath when there is one.
    pub fn draw_turn(turn: &TurnView, buf: &mut Buffer, theme: &Theme) {
        Self::draw_turn_with(turn, Head::default(), buf, theme);
    }

    /// The same, with the line that started it echoed above and its reasoning.
    pub fn draw_turn_with<'a>(
        turn: &TurnView,
        head: impl Into<Head<'a>>,
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        let area = buf.area;
        let tail = outcome_rows(turn, area.width);
        LiveRegion::default().render_with(
            Some(turn),
            head,
            Rect {
                height: area.height.saturating_sub(tail),
                ..area
            },
            buf,
            theme,
        );
        if let Some((text, style)) = outcome_line(turn) {
            let top = area.height.saturating_sub(tail);
            for (n, line) in widgets::wrap(&text, area.width.max(1)).iter().enumerate() {
                let row = top + u16::try_from(n).unwrap_or(0);
                widgets::put(buf, area, row, line, theme.text(Some(style)));
            }
        }
    }
}

/// The question or form a surface is asking, looking inside stacks.
fn asked_in(surface: &orrery_proto::Surface) -> Option<&orrery_proto::Surface> {
    match &surface.kind {
        orrery_proto::SurfaceKind::Question { .. } | orrery_proto::SurfaceKind::Form { .. } => {
            Some(surface)
        }
        orrery_proto::SurfaceKind::Stack {
            children,
            collapsed: false,
            ..
        } => children.iter().find_map(asked_in),
        _ => None,
    }
}

/// Rows the outcome line takes, wrapped at this width.
fn outcome_rows(turn: &TurnView, width: u16) -> u16 {
    outcome_line(turn).map_or(0, |(text, _)| {
        u16::try_from(widgets::wrap(&text, width.max(1)).len()).unwrap_or(1)
    })
}

/// The line a turn ends on, when it ended badly.
///
/// The message, in words. The code (`turn:flow`, `provider.needs-login`) is
/// for a script reading the event stream; a person reading a transcript needs
/// what happened and what to do, which is what every message here says.
fn outcome_line(turn: &TurnView) -> Option<(String, orrery_proto::TextStyle)> {
    if let Some(error) = &turn.error {
        return Some((
            format!("✗ {}", error.message),
            orrery_proto::TextStyle::Error,
        ));
    }
    if turn.cancelled {
        return Some(("⨯ interrupted".to_owned(), orrery_proto::TextStyle::Warning));
    }
    None
}

/// The consent bar's keys. Deliberately not the composer's.
fn consent_key(key: KeyEvent) -> Option<orrery_proto::ConsentAnswerKind> {
    // `^D` is not `d`: a chord answers nothing.
    if key
        .modifiers
        .intersects(crossterm::event::KeyModifiers::CONTROL | crossterm::event::KeyModifiers::ALT)
    {
        return None;
    }
    // The design's keys (element L1·7): y once, a always (scoped), n deny, d deny
    // always (plan 37).
    match key.code {
        crossterm::event::KeyCode::Char('y') => Some(orrery_proto::ConsentAnswerKind::AllowOnce),
        crossterm::event::KeyCode::Char('a') => Some(orrery_proto::ConsentAnswerKind::AllowAlways),
        crossterm::event::KeyCode::Char('n') => Some(orrery_proto::ConsentAnswerKind::Deny),
        crossterm::event::KeyCode::Char('d') => Some(orrery_proto::ConsentAnswerKind::DenyAlways),
        _ => None,
    }
}

/// The thread's scrollbar, as drawn: its column, first row, height, and
/// whether there is anything to scroll to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bar {
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) th: u16,
    pub(crate) scrollable: bool,
}

/// Whether a surface is, or holds, an attached agent's result block.
/// Whether a surface opens and folds: a tool call, or one holding an
/// attached agent's result (decision 0024).
pub(crate) fn foldable(kind: &orrery_proto::SurfaceKind) -> bool {
    holds_agent_result(kind)
        || matches!(kind, orrery_proto::SurfaceKind::Stack { title: Some(_), children, .. } if orrery_cells::from::is_tool_call(children))
}

pub(crate) fn holds_agent_result(kind: &orrery_proto::SurfaceKind) -> bool {
    match kind {
        orrery_proto::SurfaceKind::Custom { kind, .. } => {
            kind == orrery_cells::from::AGENT_RESULT_KIND
        }
        orrery_proto::SurfaceKind::Stack { children, .. } => {
            children.iter().any(|c| holds_agent_result(&c.kind))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn typed(app: &mut App, line: &str) -> Vec<Outgoing> {
        for c in line.chars() {
            let _ = app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
    }

    /// Audit item 111: `/extensions` and `/ps` open a screen and start no run, so nothing
    /// waits for one and the input never says "Turn running".
    #[test]
    fn a_screen_command_leaves_the_input_idle() {
        for line in ["/extensions", "/ps"] {
            let mut app = App::new(60);
            let out = typed(&mut app, line);
            assert!(
                matches!(out.as_slice(), [Outgoing::Command { .. }]),
                "{line} is sent: {out:?}"
            );
            assert!(!app.busy(), "{line} leaves the input idle");
        }
        let mut app = App::new(60);
        let _ = typed(&mut app, "/extensions reload");
        assert!(app.busy(), "a flow is a run: its line waits as its echo");
    }

    /// A declared screen with a turn running and its state `thinking`.
    fn running(mut app: App) -> App {
        let frame = |seq: u64, mut v: serde_json::Value| {
            v["seq"] = seq.into();
            serde_json::from_value::<Frame>(v).expect("a frame")
        };
        let ui = serde_json::json!({
            "root": "root",
            "nodes": {
                "root": { "type": "layout", "mode": "fullscreen",
                          "children": ["banner", "thread", "input", "footer"] },
                "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                            "workspace": "~/w", "trusted": true, "model": "local · m" },
                "thread": { "type": "thread" },
                "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
                "footer": { "type": "footer", "children": ["status"] },
                "status": { "type": "status", "state": "thinking", "title": "thinking" }
            }
        });
        app.apply(&frame(
            1,
            serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": ui } }),
        ));
        app.apply(&frame(
            2,
            serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r1" }),
        ));
        app
    }

    /// How many times ten seconds of 50 ms ticks redraw the screen.
    fn redraws_in_ten_seconds(app: &mut App) -> usize {
        // Drawing places marks in the process-wide mark state the `marks` tests configure.
        let _t = crate::marks::TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::marks::reset();
        let mut buf = Buffer::empty(Rect::new(0, 0, 60, 20));
        app.draw(&mut buf);
        (0..200)
            .filter(|_| {
                let _ = app.advance(50);
                app.draw_if_dirty(&mut buf)
            })
            .count()
    }

    /// Audit item 105: with reduced motion a running turn redraws once a second, for its
    /// elapsed count, and the banner has no intro; full motion still plays every tick.
    #[test]
    fn reduced_motion_redraws_a_running_turn_at_most_once_a_second() {
        let mut reduced = running(App::new(60).with_reduced_motion(true));
        let n = redraws_in_ten_seconds(&mut reduced);
        assert!((1..=10).contains(&n), "{n} redraws in 10 s");
        assert!(!reduced.opening());
        let mut full = running(App::new(60));
        assert!(
            redraws_in_ten_seconds(&mut full) > 100,
            "the default is unchanged"
        );
    }

    /// Audit item 105: the screen-reader key is mono, inline and reduced motion.
    #[test]
    fn the_screen_reader_is_mono_and_inline() {
        let app = running(App::new(60).with_screen_reader(true));
        assert_eq!(app.theme_kind(), crate::paint::ThemeKind::Mono);
        assert!(app.is_inline() && !app.fullscreen());
        assert!(app.reduced_motion);
        assert!(!App::new(60).is_inline(), "the default may take the screen");
    }

    /// Audit item 105: a screen reader is told a state change once, as one new line.
    #[test]
    fn the_screen_reader_hears_a_state_change_once() {
        let mut app = running(App::new(60).with_screen_reader(true));
        let mut sink = crate::scrollback::HeadlessScrollback::new(60);
        app.flush_scrollback(&mut sink).expect("flushes");
        let _ = app.advance(3000);
        app.flush_scrollback(&mut sink).expect("flushes");
        let said: Vec<&String> = sink
            .lines
            .iter()
            .filter(|l| l.trim() == "thinking")
            .collect();
        assert_eq!(said.len(), 1, "{:?}", sink.lines);
    }

    /// Audit item 105: a screen reader hears a turn in order: its prompt, `thinking`,
    /// the answer, then `done`, never the state before what it is about.
    #[test]
    fn the_screen_reader_hears_the_prompt_the_answer_then_done() {
        let frame = |seq: u64, mut v: serde_json::Value| {
            v["seq"] = seq.into();
            serde_json::from_value::<Frame>(v).expect("a frame")
        };
        let mut app = App::new(60).with_screen_reader(true);
        let mut sink = crate::scrollback::HeadlessScrollback::new(60);
        let _ = typed(&mut app, "hello there");
        app.apply(&frame(
            1,
            serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r1" }),
        ));
        app.flush_scrollback(&mut sink).expect("flushes");
        let _ = app.advance(1200);
        for (seq, v) in (2u64..).zip([
            serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": "m", "role": "assistant" }),
            serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m", "delta": "three crates" }),
            serde_json::json!({ "type": "TEXT_MESSAGE_END", "messageId": "m" }),
            serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": "r1" }),
        ]) {
            app.apply(&frame(seq, v));
        }
        app.flush_scrollback(&mut sink).expect("flushes");
        let at = |what: &str| {
            sink.lines
                .iter()
                .position(|l| l.contains(what))
                .unwrap_or_else(|| panic!("{what} in {:?}", sink.lines))
        };
        let (prompt, thinking, answer, done) = (
            at("hello there"),
            at("thinking"),
            at("three crates"),
            at("done ·"),
        );
        assert!(
            prompt < thinking && thinking < answer && answer < done,
            "{:?}",
            sink.lines
        );
        assert_eq!(
            sink.lines
                .iter()
                .filter(|l| l.contains("hello there"))
                .count(),
            1,
            "the prompt is said once: {:?}",
            sink.lines
        );
    }

    /// Audit item 95: a resize marks the screen for a redraw at the new width.
    #[test]
    fn a_resize_redraws() {
        let mut app = App::new(60);
        let mut buf = Buffer::empty(Rect::new(0, 0, 60, 10));
        app.draw(&mut buf);
        assert!(!app.is_dirty());
        app.resize(40);
        assert!(app.is_dirty());
        assert_eq!(app.width(), 40);
    }
}
