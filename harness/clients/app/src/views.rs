//! Extensions' views in the terminal (decisions 0142, 0147): each in an
//! `AppView` of its own (its own QuickJS VM, its own host channel), drawn
//! into the block the shell laid out for it.
//!
//! A linked view (`orrery ext dev`) is read again when a file of its folder
//! changes; a save that does not compile keeps the last good view running and
//! says why in its block.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};

use nsh_engine::HostChannel;
use nsh_platform_tui::{AppOptions, AppView, TerminalCapabilities};
use serde_json::{Value, json};

use crate::{host::Core, layout::AdeConfig};

/// What a view's block shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Ready,
    /// It never loaded, or its VM stopped: the block says why, with Reload.
    Stopped(String),
    /// A save that did not compile; the last good view still runs.
    Stale(String),
    /// A machine call it did not declare: nothing ran (decision 0143 §3).
    Refused(Value),
}

pub struct View {
    pub key: String,
    pub ext: String,
    pub surface: String,
    pub title: String,
    pub place: String,
    pub order: usize,
    pub dev: bool,
    dir: PathBuf,
    entry: String,
    pub app: AppView,
    pub channel: HostChannel,
    pub status: Status,
    /// Set by the VM's error callback, read on the UI thread.
    failed: Rc<RefCell<Option<String>>>,
    stamp: Option<SystemTime>,
    loaded: bool,
    /// A bundle of it has run: a failed reload keeps it.
    good: bool,
}

/// Every view of every installed extension.
pub struct Views {
    pub list: Vec<View>,
    caps: TerminalCapabilities,
    last_poll: Instant,
}

impl Views {
    pub fn new(caps: TerminalCapabilities) -> Self {
        Self {
            list: Vec::new(),
            caps,
            last_poll: Instant::now(),
        }
    }

    /// Reads the installed extensions again: new views start, gone ones stop,
    /// the rest keep running.
    pub fn rescan(&mut self, core: &Core, config: &AdeConfig) {
        let (installed, _) = crate::extensions::scan(&core.workspace);
        let mut next = Vec::new();
        for ext in &installed {
            for (surface, decl) in &ext.manifest.views {
                let key = format!("{}:{surface}", ext.id);
                let (place, order) = config.place(&key, decl.place.as_str());
                let title = decl
                    .title
                    .clone()
                    .unwrap_or_else(|| crate::extensions::title_case(surface));
                if let Some(pos) = self.list.iter().position(|v| v.key == key) {
                    let mut view = self.list.remove(pos);
                    (view.place, view.order, view.title) = (place, order, title);
                    next.push(view);
                    continue;
                }
                let channel = HostChannel::new();
                core.serve_view(&channel, &key, &ext.id, surface);
                let mut options = AppOptions::default();
                options.capabilities = self.caps.clone();
                options.host = channel.clone();
                let mut app = AppView::new(options);
                let failed = Rc::new(RefCell::new(None));
                let sink = Rc::clone(&failed);
                app.on_app_error(move |e| *sink.borrow_mut() = Some(e.to_string()));
                next.push(View {
                    key,
                    ext: ext.id.clone(),
                    surface: surface.clone(),
                    title,
                    place,
                    order,
                    dev: ext.dev,
                    dir: ext.dir.clone(),
                    entry: decl.entry.clone(),
                    app,
                    channel,
                    status: Status::Ready,
                    failed,
                    stamp: None,
                    loaded: false,
                    good: false,
                });
            }
        }
        for mut gone in std::mem::take(&mut self.list) {
            gone.app.stop();
        }
        next.sort_by(|a, b| {
            (a.place.as_str(), a.order, a.key.as_str()).cmp(&(
                b.place.as_str(),
                b.order,
                b.key.as_str(),
            ))
        });
        let mut shared = core.shared.lock().expect("shared");
        shared.channels = next
            .iter()
            .map(|v| (v.key.clone(), v.channel.clone()))
            .collect();
        drop(shared);
        self.list = next;
    }

    /// Loads what has not loaded, reloads what was asked for or (linked)
    /// changed on disk, and takes in errors and refusals. True when the list
    /// the shell shows changed.
    pub fn tick(&mut self, core: &Core) -> bool {
        let (reload, refused) = {
            let mut s = core.shared.lock().expect("shared");
            (
                std::mem::take(&mut s.reload),
                std::mem::take(&mut s.refused),
            )
        };
        let poll = self.last_poll.elapsed() >= Duration::from_millis(500);
        if poll {
            self.last_poll = Instant::now();
        }
        let mut changed = false;
        for view in &mut self.list {
            let before = view.status.clone();
            // shortcut: a linked folder is polled for its newest change every
            // 500 ms; switch to a file watcher if folders get large.
            let stamp = (poll && view.dev).then(|| newest(&view.dir)).flatten();
            let edited = stamp.is_some() && stamp != view.stamp;
            if !view.loaded || reload.contains(&view.key) || edited {
                view.stamp = stamp.or(view.stamp).or_else(|| newest(&view.dir));
                view.load();
            }
            if let Some(why) = view.failed.borrow_mut().take() {
                view.status = Status::Stopped(why);
            }
            if let Some((_, r)) = refused.iter().rev().find(|(k, _)| *k == view.key) {
                view.status = Status::Refused(r.clone());
            }
            changed |= view.status != before;
        }
        changed
    }

    /// The views as the shell lists them.
    pub fn describe(&self) -> Value {
        Value::Array(
            self.list
                .iter()
                .map(|v| {
                    let (state, detail) = match &v.status {
                        Status::Ready => ("ready", Value::Null),
                        Status::Stopped(why) => ("stopped", json!(why)),
                        Status::Stale(why) => ("stale", json!(why)),
                        Status::Refused(r) => ("refused", r.clone()),
                    };
                    json!({
                        "key": v.key, "ext": v.ext, "surface": v.surface, "title": v.title,
                        "place": v.place, "dev": v.dev, "state": state, "detail": detail,
                    })
                })
                .collect(),
        )
    }
}

impl View {
    fn load(&mut self) {
        self.loaded = true;
        match crate::bundles::view(&self.dir, &self.entry) {
            Ok(bundle) => match self.app.load(bundle) {
                Ok(()) => {
                    self.status = Status::Ready;
                    self.good = true;
                }
                Err(e) => {
                    self.status = Status::Stopped(format!("{} could not start: {e}", self.key))
                }
            },
            // The last good one keeps running (decision 0147 §2).
            Err(why) if self.good => {
                self.status = Status::Stale(why);
            }
            Err(why) => self.status = Status::Stopped(why),
        }
    }
}

/// The newest modification under `dir`, `node_modules` and dot folders aside.
fn newest(dir: &Path) -> Option<SystemTime> {
    let mut best = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let Ok(meta) = e.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = meta.modified() {
                best = best.max(Some(m));
            }
        }
    }
    best
}
