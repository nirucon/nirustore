//! The window's state: four views over one snapshot of the computer
//! (Updates, Store, Installed, History), the job that runs (Run), the NIRUX
//! machines of the tailnet (Fleet, asked only when opened), the search, the
//! confirmation of a plan and the keys and mouse.
use crate::gui::canvas::Rect;
use crate::gui::shell::{App, Frame, KeyEv, Mouse, Redraw};
use crate::gui::text::{Size, Text};
use crate::gui::theme::Theme;
use crate::keymap::{self, K};
use crate::worker::{Resp, Worker};
use nirukit::keys::{Help, Keymap};
use nirustore::console::{Console, Phase};
use nirustore::history;
use nirustore::model::{self, Item, Part, Snapshot, Source};
use nirustore::plan::{self, Action, Ctx, Plan, Power};
use nirustore::pty;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const BLINK: Duration = Duration::from_millis(530);
const SPIN: Duration = Duration::from_millis(140);
const DEBOUNCE: Duration = Duration::from_millis(180);
/// Output that pauses this long on a question is a prompt.
const PROMPT_PAUSE: Duration = Duration::from_millis(220);

pub fn trace(s: &str) {
    if crate::gui::shell::trace_on() {
        eprintln!("trace|{s}");
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Updates,
    Store,
    Installed,
    History,
    Run,
    Fleet,
}

impl View {
    /// In key order: 1 to 6 (5, Run, only while there is a job).
    pub const ALL: [View; 6] = [
        View::Updates,
        View::Store,
        View::Installed,
        View::History,
        View::Run,
        View::Fleet,
    ];
    pub fn label(self) -> &'static str {
        match self {
            View::Updates => "UPDATES",
            View::Store => "STORE",
            View::Installed => "INSTALLED",
            View::History => "HISTORY",
            View::Run => "RUN",
            View::Fleet => "FLEET",
        }
    }
    pub fn index(self) -> usize {
        View::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }
    pub fn parse(s: &str) -> Option<View> {
        match s.trim_start_matches("--") {
            "updates" | "update" | "1" => Some(View::Updates),
            "store" | "search" | "2" => Some(View::Store),
            "installed" | "3" => Some(View::Installed),
            "history" | "4" => Some(View::History),
            "fleet" | "6" => Some(View::Fleet),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Ok,
    Warn,
    Err,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Colors {
    pub bg: u32,
    pub panel: u32,
    pub field: u32,
    pub fg: u32,
    pub muted: u32,
    pub dim: u32,
    pub line: u32,
    pub border: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub sel: u32,
    pub ok: u32,
    pub warn: u32,
    pub err: u32,
    pub light: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub header: Rect,
    pub search: Rect,
    pub tabs: Rect,
    pub list: Rect,
    pub detail: Rect,
    pub foot: Rect,
    /// The rows of the list panel (below its summary block).
    pub rows: Rect,
    pub row_h: i32,
    pub visible: usize,
    /// The summary block at the top of the Updates list.
    pub hero: Rect,
    pub update_all: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// A group heading: its label, the source, and a right-aligned note.
    Head(String, String),
    Item(usize),
    Note(String),
    /// Roll back NIRUX (Installed view).
    Rollback(String),
    /// A run of NIRUSTORE (History view).
    Hist(usize),
    /// A nightly update report (History view).
    Report(usize),
    /// A machine of the fleet (Fleet view).
    Host(usize),
}

impl Row {
    pub fn selectable(&self) -> bool {
        !matches!(self, Row::Note(_))
    }
}

pub struct Confirm {
    pub action: Action,
    pub plan: Plan,
}

pub struct JobState {
    pub job: Option<pty::Job>,
    pub rx: Option<Receiver<pty::Event>>,
    pub console: Console,
    pub plan: Plan,
    pub started: Instant,
    pub started_unix: u64,
    pub ended: Option<(Option<i32>, Option<i32>, Duration)>,
    pub input: String,
    pub last_output: Instant,
    /// The question waiting for an answer, and whether it is a password.
    pub prompt: Option<(String, bool)>,
    pub cancel_armed: Option<Instant>,
    /// The updates before it ran, to say what changed.
    pub before: Vec<Item>,
    pub nirux_before: Option<String>,
    pub result: Option<String>,
    pub hints: Vec<String>,
    /// Lines scrolled up from the end of the log.
    pub scroll: usize,
    /// Ran in the user's terminal: no log here.
    pub external: bool,
    /// An old run's log, opened from the history.
    pub replay: bool,
    pub written: bool,
    /// The prompt just answered: not asked again until new output.
    pub answered: Option<String>,
    /// The elapsed seconds last drawn.
    pub drawn_secs: u64,
}

impl JobState {
    pub fn running(&self) -> bool {
        self.ended.is_none() && !self.replay
    }
}

pub struct StoreApp {
    /// The keys and the help overlay drawn from them.
    pub keymap: Keymap<K>,
    pub help: Help,
    pub snap: Snapshot,
    pub worker: Worker,
    rx: Receiver<Resp>,
    pub view: View,
    pub sel: [usize; 6],
    pub top: [usize; 6],
    pub rows: Vec<Row>,
    /// The items the rows of the current view point at.
    pub items: Vec<Item>,
    pub query: String,
    pub search_focus: bool,
    pub store_results: Vec<Item>,
    store_seq: u64,
    store_due: Option<Instant>,
    pub store_loading: bool,
    pub store_query_done: String,
    pub marks: HashSet<String>,
    pub collapsed: HashSet<String>,
    pub checking: HashSet<Part>,
    pub net_checking: bool,
    pub spin: usize,
    spin_at: Option<Instant>,
    pub notes: HashMap<String, String>,
    pub notes_loading: HashSet<String>,
    pub detail_scroll: usize,
    pub confirm: Option<Confirm>,
    pub job: Option<JobState>,
    pub history: Vec<history::Entry>,
    /// The last answer of `nirux fleet --json`, and when it came.
    pub fleet: Option<Result<nirustore::fleet::Fleet, String>>,
    pub fleet_at: Option<u64>,
    pub fleet_loading: bool,
    pub status: (String, Tone),
    pub l: Layout,
    pub c: Colors,
    pub body: Size,
    pub small: Size,
    theme_key: (String, u32, u32, f32),
    pub theme_name: String,
    pub hover: Option<usize>,
    pub hover_tab: Option<usize>,
    pub blink: bool,
    blink_at: Option<Instant>,
    has_focus: bool,
    quit: bool,
    quit_armed: Option<Instant>,
    title: String,
    pub checked_at: Option<u64>,
    after_job_refresh: bool,
    pub zoom_log: bool,
    reset_sel: bool,
}

impl StoreApp {
    pub fn new(sys: std::sync::Arc<dyn nirustore::sys::Sys>, view: View) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = Worker {
            tx,
            waker: crate::gui::shell::waker(),
            sys: sys.clone(),
        };
        let (distro, os_name) = nirustore::distro::detect(sys.as_ref());
        let mut snap = nirustore::check::load_cache().unwrap_or_default();
        if snap.distro != distro {
            snap = Snapshot::default();
        }
        snap.distro = distro;
        snap.os_name = os_name;
        let mut collapsed = HashSet::new();
        collapsed.insert("NIRUX COMPONENTS".to_string());
        let mut a = StoreApp {
            checked_at: snap.checked(),
            snap,
            worker,
            rx,
            view,
            sel: [0; 6],
            top: [0; 6],
            rows: Vec::new(),
            items: Vec::new(),
            query: String::new(),
            search_focus: view == View::Store,
            store_results: Vec::new(),
            store_seq: 0,
            store_due: None,
            store_loading: false,
            store_query_done: String::new(),
            marks: HashSet::new(),
            collapsed,
            checking: HashSet::new(),
            net_checking: false,
            spin: 0,
            spin_at: None,
            notes: HashMap::new(),
            notes_loading: HashSet::new(),
            detail_scroll: 0,
            confirm: None,
            job: None,
            history: history::load(200),
            fleet: None,
            fleet_at: None,
            fleet_loading: false,
            status: (String::new(), Tone::Info),
            l: Layout::default(),
            c: Colors::default(),
            body: Size {
                px: 14.0,
                ascent: 11,
                height: 17,
            },
            small: Size {
                px: 12.0,
                ascent: 10,
                height: 15,
            },
            theme_key: (String::new(), 0, 0, 0.0),
            theme_name: String::new(),
            hover: None,
            hover_tab: None,
            blink: true,
            blink_at: None,
            has_focus: true,
            quit: false,
            keymap: keymap::table(),
            help: Help::default(),
            quit_armed: None,
            title: "NIRUSTORE".into(),
            after_job_refresh: false,
            zoom_log: false,
            reset_sel: false,
        };
        a.status = match a.checked_at {
            Some(t) => (
                format!(
                    "Showing what was known at {}; checking again…",
                    history::short(t)
                ),
                Tone::Info,
            ),
            None => ("Checking this computer…".into(), Tone::Info),
        };
        a.rebuild();
        a.refresh(false);
        if view == View::Fleet {
            a.ask_fleet();
        }
        a
    }

    /// Ask `nirux fleet --json` on a worker thread (Fleet view only).
    pub fn ask_fleet(&mut self) {
        if self.fleet_loading {
            return;
        }
        self.fleet_loading = true;
        self.spin_at = Some(Instant::now() + SPIN);
        trace("fleet|start");
        self.worker.fleet();
        self.rebuild();
    }

    /// The tabs shown, in order: Run only while there is a job.
    pub fn tab_views(&self) -> Vec<View> {
        View::ALL
            .into_iter()
            .filter(|v| *v != View::Run || self.job.is_some())
            .collect()
    }

    pub fn ctx(&self) -> Ctx {
        let n = self.snap.nirux();
        Ctx {
            distro: self.snap.distro,
            nirux: n.present,
            flatpak: self.worker.sys.has("flatpak"),
            flatpak_updates: self
                .snap
                .updates()
                .iter()
                .filter(|i| i.source == Source::Flatpak)
                .count(),
        }
    }

    // ── Checking ──────────────────────────────────────────────────────

    /// Check every part again; GitHub too when `force` or the last answer
    /// is older than an hour.
    pub fn refresh(&mut self, force: bool) {
        if self.job.as_ref().is_some_and(|j| j.running()) {
            self.say("Not while a job runs.", Tone::Warn);
            return;
        }
        for p in Part::ALL {
            if self.checking.insert(p) {
                self.worker.part(self.snap.distro, p);
            }
        }
        let stale =
            nirustore::check::latest_age().is_none_or(|a| a > nirustore::check::LATEST_MAX_AGE);
        if (force || stale)
            && !self.net_checking
            && self.worker.sys.has("curl")
            && std::env::var_os("NIRUSTORE_OFFLINE").is_none()
        {
            self.net_checking = true;
            self.worker.latest(self.snap.nirux().installed);
        }
        self.spin_at = Some(Instant::now() + SPIN);
        trace("refresh|start");
    }

    pub fn busy(&self) -> bool {
        !self.checking.is_empty() || self.net_checking
    }

    fn got_part(&mut self, p: Part, d: model::PartData) {
        self.checking.remove(&p);
        trace(&format!(
            "part|{p:?}|ok|{}|updates|{}|installed|{}|{}",
            d.ok,
            d.updates.len(),
            d.installed.len(),
            d.message
        ));
        match self.snap.parts.get_mut(&p) {
            Some(old) if !d.ok && old.ok => {
                old.ok = false;
                old.message = d.message;
            }
            _ => {
                self.snap.parts.insert(p, d);
            }
        }
        if !self.busy() {
            self.checks_done();
        }
        self.rebuild();
    }

    fn checks_done(&mut self) {
        nirustore::check::save_cache(&self.snap);
        self.checked_at = Some(now_unix());
        let ups = self.snap.updates();
        let s = model::summarise(&ups);
        let failed: Vec<&str> = self
            .snap
            .parts
            .iter()
            .filter(|(_, d)| !d.ok)
            .map(|(p, _)| p.label())
            .collect();
        if self
            .job
            .as_ref()
            .is_some_and(|j| j.ended.is_some() && !j.written)
        {
            self.finish_job();
        } else if !failed.is_empty() {
            self.say(
                &format!(
                    "Checked; no answer from {}",
                    failed.join(", ").to_lowercase()
                ),
                Tone::Warn,
            );
        } else {
            self.say(
                &model::headline(&s, &ups),
                if s.total > 0 { Tone::Info } else { Tone::Ok },
            );
        }
        trace(&format!("refresh|done|updates|{}", ups.len()));
    }

    // ── Rows ──────────────────────────────────────────────────────────

    /// Build the rows of the current view from the snapshot.
    pub fn rebuild(&mut self) {
        let keep = if std::mem::take(&mut self.reset_sel) {
            None
        } else {
            self.selected_key()
        };
        self.rows.clear();
        self.items.clear();
        let q = self.query.trim().to_string();
        match self.view {
            View::Updates => {
                let mut ups = self.snap.updates();
                if !q.is_empty() {
                    nirustore::fuzzy::rank(&mut ups, &q, 10_000);
                    ups.sort_by_key(|i| i.source);
                }
                if ups.is_empty() {
                    self.rows.push(Row::Note(if q.is_empty() {
                        if self.busy() && self.checked_at.is_none() {
                            "Checking…".into()
                        } else {
                            "Nothing to update. Everything is current.".into()
                        }
                    } else {
                        format!("No update matches \"{q}\"")
                    }));
                }
                self.group(ups, true);
            }
            View::Store => {
                let mut cat = self.snap.catalog();
                if q.is_empty() {
                    self.items = cat;
                    if !self.items.is_empty() {
                        self.rows.push(Row::Head(
                            "NIRUX EXTRAS".into(),
                            format!("{} AVAILABLE", self.items.len()),
                        ));
                    }
                    for i in 0..self.items.len() {
                        self.rows.push(Row::Item(i));
                    }
                    self.rows.push(Row::Note(format!(
                        "Type to search the extras, {} packages{}",
                        self.snap.distro.manager(),
                        if self.worker.sys.has("flatpak") {
                            " and Flatpak"
                        } else {
                            ""
                        }
                    )));
                } else {
                    nirustore::fuzzy::rank(&mut cat, &q, 50);
                    let mut all = cat;
                    if self.store_query_done == q {
                        all.extend(self.store_results.iter().cloned());
                    }
                    let any = !all.is_empty();
                    self.group(all, false);
                    if self.store_loading {
                        self.rows.push(Row::Note(format!(
                            "Searching the {} packages…",
                            self.snap.distro.manager()
                        )));
                    } else if !any {
                        self.rows
                            .push(Row::Note(format!("Nothing found for \"{q}\"")));
                    }
                }
            }
            View::Installed => {
                let mut inst = self.snap.installed();
                if !q.is_empty() {
                    nirustore::fuzzy::rank(&mut inst, &q, 10_000);
                    inst.sort_by_key(|i| i.source);
                }
                let n = self.snap.nirux();
                let (suite, rest): (Vec<Item>, Vec<Item>) =
                    inst.into_iter().partition(|i| i.source == Source::Nirux);
                let (main, comps): (Vec<Item>, Vec<Item>) =
                    suite.into_iter().partition(|i| i.name == "nirux");
                if !main.is_empty() || n.previous.is_some() {
                    self.rows.push(Row::Head("NIRUX".into(), String::new()));
                    for it in main {
                        self.items.push(it);
                        self.rows.push(Row::Item(self.items.len() - 1));
                    }
                    if let Some(p) = &n.previous {
                        if q.is_empty() {
                            self.rows.push(Row::Rollback(p.clone()));
                        }
                    }
                }
                if !comps.is_empty() {
                    let label = "NIRUX COMPONENTS".to_string();
                    let shut = self.collapsed.contains(&label) && q.is_empty();
                    self.rows.push(Row::Head(
                        label,
                        format!(
                            "{}{}",
                            comps.len(),
                            if shut { " · RIGHT OPENS" } else { "" }
                        ),
                    ));
                    for it in comps {
                        self.items.push(it);
                        if !shut {
                            self.rows.push(Row::Item(self.items.len() - 1));
                        }
                    }
                }
                self.group(rest, false);
                if self.rows.is_empty() {
                    self.rows.push(Row::Note(if q.is_empty() {
                        "Nothing known yet.".into()
                    } else {
                        format!("Nothing installed matches \"{q}\"")
                    }));
                }
            }
            View::History => {
                if !self.history.is_empty() {
                    self.rows.push(Row::Head(
                        "NIRUSTORE".into(),
                        format!("{} RUNS", self.history.len()),
                    ));
                    for i in 0..self.history.len() {
                        self.rows.push(Row::Hist(i));
                    }
                }
                let rep = self.snap.nirux().reports;
                if !rep.is_empty() {
                    self.rows.push(Row::Head(
                        "NIGHTLY UPDATE".into(),
                        format!("{} REPORTS", rep.len()),
                    ));
                    for i in 0..rep.len() {
                        self.rows.push(Row::Report(i));
                    }
                }
                if self.rows.is_empty() {
                    self.rows.push(Row::Note("Nothing has run yet.".into()));
                }
            }
            View::Run => {}
            View::Fleet => self.fleet_rows(&q),
        }
        // Keep the selection on the same item.
        let v = self.view.index();
        let mut found = false;
        if let Some(k) = keep {
            if let Some(i) =
                (0..self.rows.len()).find(|&i| self.row_key(i).as_deref() == Some(k.as_str()))
            {
                self.sel[v] = i;
                found = true;
            }
        }
        if !found && !matches!(self.rows.get(self.sel[v]), Some(Row::Item(_))) {
            self.sel[v] = usize::MAX;
        }
        if self.sel[v] >= self.rows.len()
            || !self.rows.get(self.sel[v]).is_some_and(Row::selectable)
        {
            self.sel[v] = (0..self.rows.len())
                .find(|&i| self.rows[i].selectable() && matches!(self.rows[i], Row::Item(_)))
                .or_else(|| (0..self.rows.len()).find(|&i| self.rows[i].selectable()))
                .unwrap_or(0);
        }
        self.scroll_to_sel();
        let n = self.snap.updates().len();
        self.title = if n > 0 {
            format!("NIRUSTORE · {}", model::plural(n, "update", "updates"))
        } else {
            "NIRUSTORE".into()
        };
    }

    fn fleet_rows(&mut self, q: &str) {
        let q = q.to_lowercase();
        match &self.fleet {
            None => self
                .rows
                .push(Row::Note("Asking the fleet (nirux fleet)…".into())),
            Some(Err(e)) => self.rows.push(Row::Note(e.clone())),
            Some(Ok(f)) => {
                let shown: Vec<usize> = (0..f.hosts.len())
                    .filter(|&i| q.is_empty() || f.hosts[i].name.to_lowercase().contains(&q))
                    .collect();
                let mut note = format!("{} ONLINE", f.online());
                if f.behind() > 0 {
                    note.push_str(&format!(" · {} BEHIND", f.behind()));
                }
                if let Some(l) = &f.latest {
                    note.push_str(&format!(" · LATEST {l}"));
                }
                self.rows.push(Row::Head("NIRUX MACHINES".into(), note));
                let none = shown.is_empty();
                for i in shown {
                    self.rows.push(Row::Host(i));
                }
                if none {
                    self.rows.push(Row::Note(if q.is_empty() {
                        "No NIRUX hosts found.".into()
                    } else {
                        format!("No host matches \"{q}\"")
                    }));
                }
                if let Some(n) = &f.note {
                    self.rows.push(Row::Note(format!("Note: {n}")));
                }
                if f.latest.is_none() {
                    self.rows.push(Row::Note(
                        "Latest release unknown (GitHub could not be reached).".into(),
                    ));
                }
            }
        }
    }

    /// Items grouped by source with a heading each.
    fn group(&mut self, items: Vec<Item>, updates: bool) {
        for src in Source::ALL {
            let g: Vec<Item> = items.iter().filter(|i| i.source == src).cloned().collect();
            if g.is_empty() {
                continue;
            }
            let label = match src {
                Source::System => format!(
                    "SYSTEM PACKAGES · {}",
                    self.snap.distro.manager().to_uppercase()
                ),
                Source::Extra => {
                    if self.view == View::Store {
                        "NIRUX EXTRAS".into()
                    } else {
                        "EXTRAS".into()
                    }
                }
                s => s.label().to_uppercase(),
            };
            let note = if updates {
                let held = g.iter().filter(|i| !i.actionable()).count();
                let bytes: u64 = g
                    .iter()
                    .filter(|i| i.actionable())
                    .filter_map(|i| i.size)
                    .sum();
                let mut n = format!("{}", g.len());
                if held > 0 {
                    n.push_str(&format!(" · {held} HELD"));
                }
                if bytes > 0 {
                    n.push_str(&format!(
                        " · {}",
                        nirustore::version::human_size(bytes).to_uppercase()
                    ));
                }
                n
            } else {
                format!("{}", g.len())
            };
            let shut = self.collapsed.contains(&label) && self.query.is_empty();
            self.rows.push(Row::Head(
                label,
                if shut {
                    format!("{note} · RIGHT OPENS")
                } else {
                    note
                },
            ));
            for it in g {
                self.items.push(it);
                if !shut {
                    self.rows.push(Row::Item(self.items.len() - 1));
                }
            }
        }
    }

    fn row_key(&self, i: usize) -> Option<String> {
        match self.rows.get(i)? {
            Row::Item(k) => self.items.get(*k).map(Item::id),
            Row::Head(l, _) => Some(format!("head:{l}")),
            Row::Rollback(_) => Some("rollback".into()),
            Row::Hist(k) => Some(format!("hist:{k}")),
            Row::Report(k) => Some(format!("report:{k}")),
            Row::Host(k) => match &self.fleet {
                Some(Ok(f)) => f.hosts.get(*k).map(|h| format!("host:{}", h.name)),
                _ => None,
            },
            Row::Note(_) => None,
        }
    }

    fn selected_key(&self) -> Option<String> {
        self.row_key(self.sel[self.view.index()])
    }

    pub fn selected_item(&self) -> Option<&Item> {
        match self.rows.get(self.sel[self.view.index()])? {
            Row::Item(k) => self.items.get(*k),
            _ => None,
        }
    }

    pub fn sel(&self) -> usize {
        self.sel[self.view.index()]
    }

    pub fn top(&self) -> usize {
        self.top[self.view.index()]
    }

    pub fn scroll_to_sel(&mut self) {
        let v = self.view.index();
        let vis = self.l.visible.max(1);
        if self.sel[v] < self.top[v] {
            self.top[v] = self.sel[v];
        }
        if self.sel[v] >= self.top[v] + vis {
            self.top[v] = self.sel[v] + 1 - vis;
        }
        // Show the heading of the selected item's group too.
        if self.sel[v] > 0
            && self.top[v] == self.sel[v]
            && matches!(self.rows.get(self.sel[v] - 1), Some(Row::Head(..)))
        {
            self.top[v] -= 1;
        }
        let max_top = self.rows.len().saturating_sub(vis);
        self.top[v] = self.top[v].min(max_top);
    }

    fn move_sel(&mut self, d: i32) {
        let v = self.view.index();
        let n = self.rows.len() as i32;
        if n == 0 {
            return;
        }
        let mut i = self.sel[v] as i32;
        let step = d.signum();
        let mut left = d.abs();
        while left > 0 {
            let mut j = i + step;
            while j >= 0 && j < n && !self.rows[j as usize].selectable() {
                j += step;
            }
            if j < 0 || j >= n {
                break;
            }
            i = j;
            left -= 1;
        }
        if i != self.sel[v] as i32 {
            self.sel[v] = i as usize;
            self.detail_scroll = 0;
            self.scroll_to_sel();
            if let Some(k) = self.selected_key() {
                trace(&format!("select|{k}"));
            }
        }
    }

    pub fn set_view(&mut self, v: View) {
        if v == View::Run && self.job.is_none() {
            return;
        }
        if self.view != v {
            self.view = v;
            self.query.clear();
            self.search_focus = v == View::Store;
            self.detail_scroll = 0;
            self.blink_at = self.search_focus.then(|| Instant::now() + BLINK);
            self.blink = true;
            trace(&format!("view|{}", v.label().to_lowercase()));
        }
        if v == View::Fleet && self.fleet.is_none() && !self.fleet_loading {
            self.ask_fleet();
        }
        self.relayout();
        self.rebuild();
    }

    pub fn say(&mut self, s: &str, t: Tone) {
        self.status = (s.to_string(), t);
        trace(&format!("status|{s}"));
    }

    // ── Search ────────────────────────────────────────────────────────

    fn query_changed(&mut self) {
        self.detail_scroll = 0;
        if self.view == View::Store {
            let q = self.query.trim().to_string();
            if nirustore::distro::search_words(&q).is_empty() {
                self.store_results.clear();
                self.store_loading = false;
                self.store_query_done = q;
                self.store_due = None;
            } else {
                self.store_loading = true;
                self.store_due = Some(Instant::now() + DEBOUNCE);
            }
        }
        self.sel[self.view.index()] = 0;
        self.reset_sel = true;
        self.rebuild();
    }

    fn start_search(&mut self) {
        self.store_due = None;
        self.store_seq += 1;
        let q = self.query.trim().to_string();
        trace(&format!("search|start|{q}"));
        self.worker.search(self.store_seq, self.snap.distro, q);
    }

    // ── Actions ───────────────────────────────────────────────────────

    /// What Enter does on the selected row.
    pub fn default_action(&self) -> Option<Action> {
        let row = self.rows.get(self.sel())?.clone();
        match row {
            Row::Rollback(_) => Some(Action::Rollback),
            Row::Head(label, _) if self.view == View::Updates => {
                let src = Source::ALL.into_iter().find(|s| {
                    label.starts_with(&s.label().to_uppercase())
                        || (*s == Source::Extra && label == "EXTRAS")
                })?;
                let items: Vec<Item> = self
                    .snap
                    .updates()
                    .into_iter()
                    .filter(|i| i.source == src && i.actionable())
                    .collect();
                (!items.is_empty()).then_some(Action::Update(items))
            }
            Row::Item(k) => {
                let it = self.items.get(k)?.clone();
                match self.view {
                    View::Updates => {
                        let marked: Vec<Item> = self
                            .snap
                            .updates()
                            .into_iter()
                            .filter(|i| self.marks.contains(&i.id()))
                            .collect();
                        if !marked.is_empty() {
                            Some(Action::Update(marked))
                        } else {
                            Some(Action::Update(vec![it]))
                        }
                    }
                    _ => {
                        if it.installed.is_none() {
                            Some(Action::Install(it))
                        } else if self.update_for(&it).is_some() {
                            Some(Action::Update(vec![self.update_for(&it)?]))
                        } else {
                            None
                        }
                    }
                }
            }
            _ => None,
        }
    }

    /// The pending update of an item, when there is one.
    pub fn update_for(&self, it: &Item) -> Option<Item> {
        self.snap.updates().into_iter().find(|u| u.id() == it.id())
    }

    /// Show the plan for an action and wait for Enter.
    pub fn ask(&mut self, a: Action) {
        if self.job.as_ref().is_some_and(|j| j.running()) {
            self.say(
                "A job is running; wait for it, or stop it with Ctrl+C in Run.",
                Tone::Warn,
            );
            return;
        }
        let p = plan::plan(&a, &self.ctx());
        if let Some(why) = &p.refused {
            let why = why.clone();
            self.say(&why, Tone::Warn);
            return;
        }
        trace(&format!("confirm|{}", p.title));
        self.confirm = Some(Confirm { action: a, plan: p });
    }

    fn confirm_key(&mut self, k: &KeyEv) {
        let Some(cf) = self.confirm.take() else {
            return;
        };
        let enter = matches!(k.sym, 0xff0d | 0xff8d) || k.ch == Some('y');
        match (k.ch, enter) {
            (_, true) => self.run(cf.plan, false),
            (Some('t'), _) => self.run(cf.plan, true),
            (Some('r'), _) | (Some('s'), _)
                if matches!(cf.action, Action::UpdateAll(_)) && self.ctx().nirux =>
            {
                let power = if k.ch == Some('r') {
                    Power::Reboot
                } else {
                    Power::Shutdown
                };
                self.ask(Action::UpdateAll(power));
            }
            _ => self.say("Cancelled.", Tone::Info),
        }
    }

    /// Start a plan in NIRUSTORE's terminal, or in the user's.
    pub fn run(&mut self, p: Plan, external: bool) {
        let script = plan::script(&p);
        let before = self.snap.updates();
        let mut js = JobState {
            job: None,
            rx: None,
            console: Console::new(),
            plan: p.clone(),
            started: Instant::now(),
            started_unix: now_unix(),
            ended: None,
            input: String::new(),
            last_output: Instant::now(),
            prompt: None,
            cancel_armed: None,
            before,
            nirux_before: self.snap.nirux().installed,
            result: None,
            hints: Vec::new(),
            scroll: 0,
            external,
            replay: false,
            written: false,
            answered: None,
            drawn_secs: 0,
        };
        if external {
            let term = crate::worker::user_terminal();
            let Some(argv) = crate::worker::terminal_command(&term, &script) else {
                self.say("No terminal found.", Tone::Err);
                return;
            };
            trace(&format!("terminal|{}", argv[0]));
            js.console.note(&format!(
                "Running in your terminal ({}). This window refreshes when it closes.",
                argv[0]
            ));
            for s in &p.steps {
                js.console
                    .note(&format!("$ {}", plan::command_line(&s.argv)));
            }
            self.worker.terminal(argv);
        } else {
            let (tx, rx) = std::sync::mpsc::channel();
            let waker = self.worker.waker;
            let (cols, rows) = self.term_size();
            match pty::spawn(&script, cols, rows, &[], tx, move || waker.wake()) {
                Ok(j) => {
                    trace(&format!("job|start|{}|pid|{}", p.title, j.pid));
                    js.job = Some(j);
                    js.rx = Some(rx);
                }
                Err(e) => {
                    self.say(
                        &nirukit::look::could_not("start the job", &e.to_string()),
                        Tone::Err,
                    );
                    return;
                }
            }
        }
        self.job = Some(js);
        self.marks.clear();
        self.view = View::Run;
        self.relayout();
        self.say(&format!("Running: {}", p.title), Tone::Info);
        self.rebuild();
    }

    /// Columns and rows of the log, for the terminal size.
    pub fn term_size(&self) -> (u16, u16) {
        let cw = (self.small.px * 0.6).max(6.0);
        let cols = ((self.l.w - 60) as f32 / cw) as i32;
        let rows = (self.l.list.h - 120) / (self.small.height + 2);
        (cols.clamp(60, 240) as u16, rows.clamp(10, 100) as u16)
    }

    fn job_event(&mut self, ev: pty::Event) {
        let Some(js) = self.job.as_mut() else { return };
        match ev {
            pty::Event::Output(b) => {
                js.console.feed(&b);
                js.last_output = Instant::now();
                js.prompt = None;
                js.answered = None;
            }
            pty::Event::Exit { code, signal } => {
                js.ended = Some((code, signal, js.started.elapsed()));
                js.prompt = None;
                js.input.clear();
                js.job = None;
                trace(&format!(
                    "job|exit|{}|signal|{}",
                    code.unwrap_or(-1),
                    signal.unwrap_or(0)
                ));
                self.after_job();
            }
        }
    }

    /// A job ended: check again, then say what changed.
    fn after_job(&mut self) {
        let Some(js) = self.job.as_mut() else { return };
        let (code, _, took) = js.ended.unwrap_or((None, None, Duration::ZERO));
        let ok = code == Some(0);
        js.result = Some(if js.external {
            "The terminal was closed. Checking what changed…".into()
        } else if ok {
            format!(
                "Finished in {}. Checking what changed…",
                history::duration(took.as_secs())
            )
        } else {
            match js.console.failed_step {
                Some(n) => format!(
                    "Stopped at step {n} of {} (exit {}) after {}. Nothing after it ran.",
                    js.plan.steps.len(),
                    code.map(|c| c.to_string())
                        .unwrap_or_else(|| "signal".into()),
                    history::duration(took.as_secs())
                ),
                None => format!(
                    "Stopped (exit {}) after {}.",
                    code.map(|c| c.to_string())
                        .unwrap_or_else(|| "signal".into()),
                    history::duration(took.as_secs())
                ),
            }
        });
        let tone = if ok || js.external {
            Tone::Ok
        } else {
            Tone::Err
        };
        let r = js.result.clone().unwrap_or_default();
        self.say(&r, tone);
        self.after_job_refresh = true;
        self.refresh(false);
    }

    /// The checks after a job answered: compare, write the history.
    fn finish_job(&mut self) {
        let after = self.snap.updates();
        let n = self.snap.nirux();
        let reboot = self.snap.reboot();
        let installed = self.snap.installed();
        let Some(js) = self.job.as_mut() else { return };
        let (code, _, took) = js.ended.unwrap_or((None, None, Duration::ZERO));
        let done: Vec<&Item> = js
            .before
            .iter()
            .filter(|b| {
                !after
                    .iter()
                    .any(|a| a.id() == b.id() && a.candidate == b.candidate)
            })
            .collect();
        let mut parts = Vec::new();
        if let (Some(a), Some(b)) = (&js.nirux_before, &n.installed) {
            if a != b {
                parts.push(format!("NIRUX {a} -> {b}"));
            }
        }
        let sys = done.iter().filter(|i| i.source == Source::System).count();
        if sys > 0 {
            parts.push(model::plural(sys, "system package", "system packages"));
        }
        for i in done.iter().filter(|i| i.source == Source::Extra) {
            let now = installed
                .iter()
                .find(|x| x.id() == i.id())
                .and_then(|x| x.installed.clone())
                .or_else(|| i.candidate.clone())
                .unwrap_or_default();
            parts.push(format!("{} {now}", i.name));
        }
        let fl = done.iter().filter(|i| i.source == Source::Flatpak).count();
        if fl > 0 {
            parts.push(model::plural(fl, "Flatpak app", "Flatpak apps"));
        }
        let ok = code == Some(0);
        let head = if js.external {
            "Ran in a terminal.".to_string()
        } else if ok {
            format!("Done in {}.", history::duration(took.as_secs()))
        } else {
            js.result
                .clone()
                .unwrap_or_default()
                .replace(" Checking what changed…", "")
        };
        let changed = if parts.is_empty() {
            if ok && js.plan.title.starts_with("Update") {
                " Nothing changed in the lists.".to_string()
            } else {
                String::new()
            }
        } else {
            format!(" Updated: {}.", parts.join(", "))
        };
        let left = after.iter().filter(|i| i.actionable()).count();
        let mut summary = format!("{head}{changed}");
        if left > 0 && js.plan.title.starts_with("Update everything") {
            summary.push_str(&format!(
                " {} still waiting.",
                model::plural(left, "update is", "updates are")
            ));
        }
        js.hints.clear();
        if js.nirux_before != n.installed && n.previous.is_some() {
            js.hints.push("If the desktop misbehaves: r rolls NIRUX back to the previous generation (nirux rollback)".into());
        }
        if let Some(r) = reboot {
            js.hints.push(r);
        }
        if !ok && !js.external {
            js.hints
                .push("The log above shows why; it is also in the history (4)".into());
        }
        js.result = Some(summary.clone());
        js.written = true;
        let log = history::log_name(js.started_unix);
        let e = history::Entry {
            at: js.started_unix,
            title: js.plan.title.clone(),
            commands: js
                .plan
                .steps
                .iter()
                .map(|s| plan::command_line(&s.argv))
                .collect(),
            code: if js.external { Some(0) } else { code },
            secs: took.as_secs(),
            summary: summary.clone(),
            log: if js.external { String::new() } else { log },
        };
        let text = js.console.log.clone();
        let _ = history::append(&e, &text);
        self.history = history::load(200);
        self.after_job_refresh = false;
        trace(&format!("job|summary|{summary}"));
        self.say(&summary, if ok { Tone::Ok } else { Tone::Err });
    }

    /// Open an old run's log.
    fn replay(&mut self, i: usize) {
        let Some(e) = self.history.get(i).cloned() else {
            return;
        };
        if self.job.as_ref().is_some_and(|j| j.running()) {
            self.say("A job is running.", Tone::Warn);
            return;
        }
        let mut c = Console::new();
        match history::read_log(&e.log) {
            Some(t) => c.note(&t),
            None => c.note("No log was kept for this run (it ran in a terminal)."),
        }
        let p = Plan {
            title: e.title.clone(),
            steps: e
                .commands
                .iter()
                .map(|s| plan::Step {
                    label: s.clone(),
                    argv: vec![s.clone()],
                })
                .collect(),
            ..Default::default()
        };
        self.job = Some(JobState {
            job: None,
            rx: None,
            console: c,
            plan: p,
            started: Instant::now(),
            started_unix: e.at,
            ended: Some((e.code, None, Duration::from_secs(e.secs))),
            input: String::new(),
            last_output: Instant::now(),
            prompt: None,
            cancel_armed: None,
            before: Vec::new(),
            nirux_before: None,
            result: Some(e.summary.clone()),
            hints: vec![format!("From the history: {}", history::stamp(e.at))],
            scroll: 0,
            external: false,
            replay: true,
            written: true,
            answered: None,
            drawn_secs: 0,
        });
        self.set_view(View::Run);
    }

    fn report(&mut self, i: usize) {
        let rep = self.snap.nirux().reports;
        let Some((name, _)) = rep.get(i) else { return };
        let path = nirustore::paths::system("/var/lib/nirux/autoupdate").join(name);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|_| "The report cannot be read.".into());
        let mut c = Console::new();
        c.note(&text);
        self.job = Some(JobState {
            job: None,
            rx: None,
            console: c,
            plan: Plan {
                title: "Nightly update report".into(),
                ..Default::default()
            },
            started: Instant::now(),
            started_unix: now_unix(),
            ended: Some((Some(0), None, Duration::ZERO)),
            input: String::new(),
            last_output: Instant::now(),
            prompt: None,
            cancel_armed: None,
            before: Vec::new(),
            nirux_before: None,
            result: text.lines().next().map(str::to_string),
            hints: vec![path.display().to_string()],
            scroll: 0,
            external: false,
            replay: true,
            written: true,
            answered: None,
            drawn_secs: 0,
        });
        self.set_view(View::Run);
    }

    fn cancel_job(&mut self) {
        let Some(js) = self.job.as_mut() else { return };
        let Some(job) = js.job.as_ref() else {
            if js.external {
                self.say("It runs in your terminal: stop it there.", Tone::Warn);
            }
            return;
        };
        let risky = js.console.phase == Phase::Installing;
        let armed = js.cancel_armed.is_some_and(|t| t > Instant::now());
        if risky && !armed {
            js.cancel_armed = Some(Instant::now() + Duration::from_secs(4));
            self.say(
                "Packages are being installed: stopping now can leave them half done. Ctrl+C again to stop anyway.",
                Tone::Warn,
            );
            return;
        }
        job.interrupt();
        js.cancel_armed = None;
        trace("job|interrupt");
        self.say(
            "Asked it to stop (Ctrl+C). If it keeps running, press Ctrl+C again.",
            Tone::Warn,
        );
    }

    fn run_key(&mut self, k: &KeyEv) -> bool {
        let Some(js) = self.job.as_mut() else {
            return false;
        };
        let page = (self.l.list.h / (self.small.height + 2)).max(4) as usize;
        match k.sym {
            0xff55 => {
                js.scroll = (js.scroll + page).min(js.console.lines.len());
                return true;
            }
            0xff56 => {
                js.scroll = js.scroll.saturating_sub(page);
                return true;
            }
            _ => {}
        }
        if k.ctrl && k.ch == Some('c') {
            self.cancel_job();
            return true;
        }
        if !js.running() {
            if k.ch == Some('r')
                && !js.hints.is_empty()
                && js.hints[0].starts_with("If the desktop")
            {
                self.ask(Action::Rollback);
                return true;
            }
            if k.ch == Some('z') {
                self.zoom_log = !self.zoom_log;
                return true;
            }
            if matches!(k.sym, 0xff0d | 0xff8d | 0xff1b) {
                self.set_view(View::Updates);
                return true;
            }
            return false;
        }
        let Some(job) = js.job.as_ref() else {
            return false;
        };
        match k.sym {
            0xff0d | 0xff8d => {
                let mut s = std::mem::take(&mut js.input);
                s.push('\n');
                job.write(s.as_bytes());
                // Forget the typed text at once (a password).
                unsafe {
                    for b in s.as_bytes_mut() {
                        std::ptr::write_volatile(b, 0);
                    }
                }
                js.prompt = None;
                js.answered = Some(js.console.current());
                trace("job|answered");
                true
            }
            0xff08 => {
                js.input.pop();
                true
            }
            0xff1b => {
                js.input.clear();
                true
            }
            _ => match k.ch {
                Some(c) if !k.ctrl && !k.alt && !k.logo => {
                    js.input.push(c);
                    true
                }
                _ => false,
            },
        }
    }

    fn search_key(&mut self, k: &KeyEv) -> bool {
        match k.sym {
            0xff1b => {
                if self.query.is_empty() {
                    self.search_focus = false;
                } else {
                    self.query.clear();
                    self.query_changed();
                }
                true
            }
            0xff08 => {
                if k.ctrl {
                    let t = self.query.trim_end().rfind(' ').map(|i| i + 1).unwrap_or(0);
                    self.query.truncate(t);
                } else {
                    self.query.pop();
                }
                self.query_changed();
                true
            }
            _ => match k.ch {
                Some(c) if !k.ctrl && !k.alt && !k.logo && (c != ' ' || !self.query.is_empty()) => {
                    self.query.push(c);
                    self.blink = true;
                    self.blink_at = Some(Instant::now() + BLINK);
                    self.query_changed();
                    true
                }
                _ => false,
            },
        }
    }

    fn toggle_group(&mut self, open: Option<bool>) -> bool {
        let Some(Row::Head(label, _)) = self.rows.get(self.sel()).cloned() else {
            return false;
        };
        let shut = self.collapsed.contains(&label);
        let want_shut = match open {
            Some(o) => !o,
            None => !shut,
        };
        if want_shut {
            self.collapsed.insert(label);
        } else {
            self.collapsed.remove(&label);
        }
        self.rebuild();
        true
    }

    fn help(&self) -> &'static str {
        match self.view {
            View::Updates => "↑↓ move · Space marks · Return updates (the marked) · u updates everything · c notes · / filters · F5 checks again · Tab views",
            View::Store => "Type to search · ↑↓ move · Return installs or updates · Delete removes · Ctrl+N notes · Esc clears · Tab views",
            View::Installed => "↑↓ move · Return updates · Delete removes · ←→ fold · c notes · / filters · Tab views",
            View::History => "↑↓ move · Return opens the log · Tab views",
            View::Run => "Type answers, Return sends · Ctrl+C stops · PgUp/PgDn scroll · Return or Esc goes back when done",
            View::Fleet => "↑↓ move · F5 asks the fleet again · / filters · Tab views",
        }
    }

    pub fn help_line(&self) -> &'static str {
        self.help()
    }

    pub fn request_notes(&mut self) {
        let Some(it) = self.selected_item().cloned() else {
            return;
        };
        let id = it.id();
        if self.notes.contains_key(&id) || !self.notes_loading.insert(id.clone()) {
            return;
        }
        trace(&format!("notes|start|{id}"));
        let it = self.update_for(&it).unwrap_or(it);
        self.worker.notes(self.snap.distro, it);
    }

    // ── Mouse helpers ────────────────────────────────────────────────

    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        let r = self.l.rows;
        if !r.contains(x, y) || self.view == View::Run {
            return None;
        }
        let i = self.top() + ((y - r.y) / self.l.row_h) as usize;
        (i < self.rows.len() && i < self.top() + self.l.visible).then_some(i)
    }

    pub fn tab_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.l.tabs.contains(x, y) {
            return None;
        }
        let tabs = self.tab_views();
        let w = crate::draw::tab_width(tabs.len(), self.l.tabs.w);
        let i = ((x - self.l.tabs.x) / w) as usize;
        tabs.get(i).map(|v| v.index())
    }

    /// The confirmation box (and its three buttons).
    pub fn confirm_rect(&self) -> Rect {
        let n = self
            .confirm
            .as_ref()
            .map(|c| c.plan.steps.len() * 2 + c.plan.notes.len() * 2)
            .unwrap_or(4) as i32;
        let h = (n * (self.small.height + 3) + 150).min(self.l.h - 80);
        let w = (self.l.w * 2 / 3).clamp(480, (self.l.w - 40).max(480));
        Rect::new((self.l.w - w) / 2, (self.l.h - h) / 2, w, h)
    }

    pub fn confirm_buttons(&self) -> [Rect; 3] {
        let r = self.confirm_rect();
        let y = r.bottom() - 40;
        let bw = 150;
        [
            Rect::new(r.x + 16, y, bw, 26),
            Rect::new(r.x + 16 + bw + 10, y, bw + 30, 26),
            Rect::new(r.right() - 16 - 110, y, 110, 26),
        ]
    }

    fn layout(&mut self, w: i32, h: i32) {
        let body_h = self.body.height;
        let px = nirukit::look::px;
        let header_h = px(44);
        let tabs_h = px(26);
        let foot_h = body_h * 2 + self.small.height + px(22);
        let gap = px(8);
        let l = &mut self.l;
        l.w = w;
        l.h = h;
        l.header = Rect::new(0, 0, w, header_h);
        let sw = (w / 3).clamp(px(180), px(360));
        l.search = Rect::new(w - sw - px(14), px(10), sw, px(24));
        l.tabs = Rect::new(gap + 4, header_h + 6, w - 2 * gap - 8, tabs_h);
        let top = l.tabs.bottom() + 6;
        let bh = h - top - foot_h - gap;
        let detail_w = if w >= px(900) {
            (w * 37 / 100).clamp(px(300), px(520))
        } else {
            0
        };
        l.list = Rect::new(
            gap + 4,
            top,
            w - 2 * gap - 8 - if detail_w > 0 { detail_w + gap } else { 0 },
            bh,
        );
        l.detail = Rect::new(l.list.right() + gap, top, detail_w, bh);
        l.foot = Rect::new(gap + 4, h - foot_h - 2, w - 2 * gap - 8, foot_h - 4);
        l.row_h = (body_h + px(9)).max(px(20));
        let hero_h = if self.view == View::Updates {
            body_h * 2 + self.small.height * 3 + 30
        } else {
            0
        };
        l.hero = Rect::new(l.list.x + 2, l.list.y + 24, l.list.w - 4, hero_h);
        l.update_all = Rect::new(
            l.hero.right() - px(186),
            l.hero.y + px(8),
            px(176),
            body_h * 2 + px(6),
        );
        let rows_y = l.list.y + 26 + hero_h + if hero_h > 0 { 4 } else { 0 };
        l.rows = Rect::new(
            l.list.x + 2,
            rows_y,
            l.list.w - 4,
            l.list.bottom() - rows_y - 4,
        );
        l.visible = (l.rows.h / l.row_h).max(1) as usize;
    }

    fn relayout(&mut self) {
        let (w, h) = (self.l.w, self.l.h);
        if w > 0 {
            self.layout(w, h);
            self.scroll_to_sel();
        }
    }

    pub fn running_job(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.running())
    }
}

impl App for StoreApp {
    fn paint(&mut self, f: &mut Frame) {
        crate::draw::paint(self, f);
        let area = Rect::new(0, 0, self.l.w, self.l.h);
        self.help.paint(f, area, "NIRUSTORE keys", &self.keymap);
    }

    fn dirty(&mut self, _out: &mut Vec<Rect>) {}

    fn resize(&mut self, w: i32, h: i32) {
        self.layout(w, h);
        self.scroll_to_sel();
        if let Some(j) = self.job.as_ref().and_then(|j| j.job.as_ref()) {
            let (c, r) = self.term_size();
            j.resize(c, r);
        }
    }

    fn prepare(&mut self, text: &mut Text, theme: &Theme) {
        let key = (
            theme.name.clone(),
            theme.palette.background,
            theme.palette.accent,
            theme.font_px,
        );
        if key != self.theme_key {
            self.c = crate::draw::colors(&theme.palette);
            // HiDPI: the same sizes times the suite's scale (1 on a normal
            // screen, so nothing changes there).
            let s = nirukit::look::scale();
            let px = theme.font_px.round().clamp(11.0, 22.0);
            self.body = text.size((px * s).round());
            self.small = text.size(((px - 2.0).max(10.0) * s).round());
            self.theme_key = key;
            self.theme_name = theme.name.clone();
            trace(&format!("theme|{}", theme.name));
            self.relayout();
        }
    }

    fn key(&mut self, k: &KeyEv) -> Redraw {
        // The help overlay holds every key while it is open.
        if self.help.key(k) {
            return Redraw::Full;
        }
        if self.confirm.is_some() {
            self.confirm_key(k);
            return Redraw::Full;
        }
        let act = keymap::lookup(&self.keymap, k);
        // Keys that work everywhere. `?` types where text is typed (Run,
        // the search field); F1 always shows the keys.
        let typing = self.view == View::Run || self.search_focus;
        if act == Some(K::Help) && (k.ch != Some('?') || !typing) {
            self.help.show();
            trace("help|open");
            return Redraw::Full;
        }
        match act {
            Some(K::Quit) => {
                if self.close_requested() {
                    self.quit = true;
                }
                return Redraw::Full;
            }
            Some(K::Refresh) => {
                if self.view == View::Fleet {
                    self.ask_fleet();
                } else {
                    self.refresh(true);
                }
                return Redraw::Full;
            }
            Some(K::NextView | K::PrevView) => {
                let tabs = self.tab_views();
                let n = tabs.len();
                let i = tabs.iter().position(|v| *v == self.view).unwrap_or(0);
                let next = if act == Some(K::PrevView) {
                    (i + n - 1) % n
                } else {
                    (i + 1) % n
                };
                self.set_view(tabs[next]);
                self.relayout();
                return Redraw::Full;
            }
            _ => {}
        }
        let nav = matches!(
            act,
            Some(K::Up | K::Down | K::PageUp | K::PageDown | K::Act | K::Home | K::End)
        ) || (act == Some(K::Remove) && k.ch.is_none())
            || k.sym == 0xff9f;
        if self.view == View::Run {
            if self.run_key(k) {
                self.relayout();
                return Redraw::Full;
            }
        } else if self.search_focus && !nav {
            if act == Some(K::Notes) && k.ch != Some('c') {
                self.request_notes();
                return Redraw::Full;
            }
            if self.search_key(k) {
                return Redraw::Full;
            }
        }
        if act == Some(K::View) {
            let d = k.ch.and_then(|c| c.to_digit(10)).unwrap_or(1) as usize;
            if !self.search_focus && self.view != View::Run || k.alt {
                self.set_view(View::ALL[d - 1]);
                self.relayout();
                return Redraw::Full;
            }
        }
        // In Store, letters type into the search (but not the few keys
        // that act there: ?, /, c).
        let store_typing = self.view == View::Store
            && !k.ctrl
            && !k.alt
            && k.ch
                .is_some_and(|c| c != ' ' && !matches!(c, '?' | '/' | 'c'));
        match act {
            Some(K::Up) => self.move_sel(-1),
            Some(K::Down) => self.move_sel(1),
            Some(K::PageUp) => self.move_sel(-(self.l.visible as i32 - 1).max(1)),
            Some(K::PageDown) => self.move_sel((self.l.visible as i32 - 1).max(1)),
            Some(K::Home) => {
                self.sel[self.view.index()] = 0;
                self.move_sel(1);
                self.move_sel(-1);
            }
            Some(K::End) => {
                self.sel[self.view.index()] = self.rows.len().saturating_sub(1);
                self.move_sel(-1);
                self.move_sel(1);
            }
            Some(K::Fold) => {
                self.toggle_group(Some(false));
            }
            Some(K::Unfold) => {
                self.toggle_group(Some(true));
            }
            Some(K::Act) => match self.rows.get(self.sel()).cloned() {
                Some(Row::Hist(i)) => self.replay(i),
                Some(Row::Report(i)) => self.report(i),
                Some(Row::Host(_)) => self.say("F5 asks the fleet again.", Tone::Info),
                Some(Row::Head(..)) if self.view == View::Fleet => {}
                Some(Row::Head(..)) if self.view != View::Updates => {
                    self.toggle_group(None);
                }
                _ => match self.default_action() {
                    Some(a) => self.ask(a),
                    None if matches!(self.rows.get(self.sel()), Some(Row::Head(..))) => self.say(
                        "Nothing in this group can be installed now (held back or not selected).",
                        Tone::Info,
                    ),
                    None => self.say(
                        "Installed and current: nothing to do. Delete removes it.",
                        Tone::Info,
                    ),
                },
            },
            // Delete (and the keypad's) removes in Store and Installed;
            // x only in Installed (in Store it is typed).
            Some(K::Remove) if k.ch.is_none() || self.view == View::Installed => {
                if let Some(it) = self.selected_item().cloned() {
                    if it.installed.is_some() && self.view != View::Updates {
                        self.ask(Action::Remove(it));
                    } else if k.ch.is_none() {
                        self.say("Not installed.", Tone::Info);
                    }
                }
            }
            None if k.sym == 0xff9f => {
                if let Some(it) = self.selected_item().cloned() {
                    if it.installed.is_some() && self.view != View::Updates {
                        self.ask(Action::Remove(it));
                    } else {
                        self.say("Not installed.", Tone::Info);
                    }
                }
            }
            Some(K::Notes) => self.request_notes(),
            Some(K::Find) => {
                self.search_focus = true;
                self.blink = true;
                self.blink_at = Some(Instant::now() + BLINK);
            }
            Some(K::UpdateAll) if self.view == View::Updates => {
                if self.snap.updates().iter().any(|i| i.actionable()) || self.ctx().nirux {
                    self.ask(Action::UpdateAll(Power::None));
                } else {
                    self.say("Nothing to update.", Tone::Ok);
                }
            }
            Some(K::Mark) if self.view == View::Updates => {
                if let Some(it) = self.selected_item().cloned() {
                    let id = it.id();
                    if !self.marks.remove(&id) {
                        self.marks.insert(id);
                    }
                    let n = self.marks.len();
                    self.say(
                        &if n == 0 {
                            "No marks.".to_string()
                        } else {
                            format!("{} marked: Return updates them.", n)
                        },
                        Tone::Info,
                    );
                    self.move_sel(1);
                } else {
                    self.toggle_group(None);
                }
            }
            Some(K::Mark) => {
                self.toggle_group(None);
            }
            _ if store_typing => {
                self.search_focus = true;
                self.search_key(k);
            }
            Some(K::Close) => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.query_changed();
                } else {
                    self.search_focus = false;
                }
            }
            _ => {}
        }
        Redraw::Full
    }

    fn mouse(&mut self, m: Mouse) -> Redraw {
        if matches!(m, Mouse::Press { .. }) && self.help.mouse(m) {
            return Redraw::Full;
        }
        match m {
            Mouse::Motion { x, y } => {
                let h = self.row_at(x, y).filter(|&i| self.rows[i].selectable());
                let t = self.tab_at(x, y);
                if h != self.hover || t != self.hover_tab {
                    self.hover = h;
                    self.hover_tab = t;
                    return Redraw::Full;
                }
                Redraw::None
            }
            Mouse::Leave => {
                self.hover = None;
                self.hover_tab = None;
                Redraw::Full
            }
            Mouse::Press { x, y, button } => {
                if self.confirm.is_some() {
                    if button != 1 {
                        return Redraw::None;
                    }
                    let b = self.confirm_buttons();
                    let k = |sym: u32, ch: Option<char>| KeyEv {
                        sym,
                        ctrl: false,
                        shift: false,
                        alt: false,
                        logo: false,
                        base: sym,
                        ch,
                    };
                    if b[0].contains(x, y) {
                        self.confirm_key(&k(0xff0d, None));
                    } else if b[1].contains(x, y) {
                        self.confirm_key(&k('t' as u32, Some('t')));
                    } else if b[2].contains(x, y) || !self.confirm_rect().contains(x, y) {
                        self.confirm_key(&k(0xff1b, None));
                    }
                    return Redraw::Full;
                }
                let v = self.view.index();
                if button == 4 || button == 5 {
                    let d: i32 = if button == 4 { -3 } else { 3 };
                    if self.view == View::Run {
                        if let Some(js) = self.job.as_mut() {
                            js.scroll = if d < 0 {
                                (js.scroll + 3).min(js.console.lines.len())
                            } else {
                                js.scroll.saturating_sub(3)
                            };
                        }
                    } else if self.l.detail.contains(x, y) {
                        self.detail_scroll = (self.detail_scroll as i32 + d).max(0) as usize;
                    } else {
                        let max_top = self.rows.len().saturating_sub(self.l.visible);
                        self.top[v] = (self.top[v] as i32 + d).clamp(0, max_top as i32) as usize;
                    }
                    return Redraw::Full;
                }
                if button != 1 {
                    return Redraw::None;
                }
                if let Some(t) = self.tab_at(x, y) {
                    self.set_view(View::ALL[t]);
                    self.relayout();
                    return Redraw::Full;
                }
                if self.l.search.contains(x, y) {
                    self.search_focus = true;
                    self.blink_at = Some(Instant::now() + BLINK);
                    return Redraw::Full;
                }
                if self.view == View::Updates && self.l.update_all.contains(x, y) {
                    self.ask(Action::UpdateAll(Power::None));
                    return Redraw::Full;
                }
                if let Some(i) = self.row_at(x, y) {
                    if !self.rows[i].selectable() {
                        return Redraw::None;
                    }
                    if self.sel[v] == i {
                        let enter = KeyEv {
                            sym: 0xff0d,
                            ctrl: false,
                            shift: false,
                            alt: false,
                            logo: false,
                            base: 0xff0d,
                            ch: None,
                        };
                        return self.key(&enter);
                    }
                    self.sel[v] = i;
                    self.detail_scroll = 0;
                    return Redraw::Full;
                }
                Redraw::None
            }
        }
    }

    fn poll(&mut self) -> Redraw {
        let mut r = Redraw::None;
        while let Ok(m) = self.rx.try_recv() {
            r = Redraw::Full;
            match m {
                Resp::Part(p, d) => self.got_part(p, *d),
                Resp::Net(res) => {
                    self.net_checking = false;
                    match res {
                        Ok(s) => {
                            trace(&format!("net|{s}"));
                            if self.checking.insert(Part::Nirux) {
                                self.worker.part(self.snap.distro, Part::Nirux);
                            }
                        }
                        Err(e) => {
                            trace(&format!("net|failed|{e}"));
                            if !self.busy() {
                                self.say(&format!("GitHub: {e}"), Tone::Warn);
                            }
                        }
                    }
                }
                Resp::Search(seq, items) => {
                    if seq == self.store_seq {
                        self.store_loading = self.store_due.is_some();
                        self.store_results = items;
                        self.store_query_done = self.query.trim().to_string();
                        trace(&format!("search|done|{}", self.store_results.len()));
                        if self.view == View::Store {
                            self.rebuild();
                        }
                    }
                }
                Resp::Notes(id, text) => {
                    self.notes_loading.remove(&id);
                    trace(&format!("notes|done|{id}|{}", text.lines().count()));
                    self.notes.insert(id, text);
                }
                Resp::Fleet(res) => {
                    self.fleet_loading = false;
                    match &res {
                        Ok(f) => trace(&format!("fleet|done|{}", f.hosts.len())),
                        Err(e) => trace(&format!("fleet|failed|{e}")),
                    }
                    // A failed refresh keeps the last good answer on screen.
                    match (res, &self.fleet) {
                        (Err(e), Some(Ok(_))) => self.say(&e, Tone::Warn),
                        (res, _) => {
                            self.fleet = Some(res);
                            self.fleet_at = Some(now_unix());
                        }
                    }
                    if self.view == View::Fleet {
                        self.rebuild();
                    }
                }
                Resp::TerminalDone(code) => {
                    if let Some(js) = self.job.as_mut() {
                        js.ended = Some((code, None, js.started.elapsed()));
                    }
                    trace("terminal|closed");
                    self.after_job();
                }
            }
        }
        let mut evs = Vec::new();
        if let Some(rx) = self.job.as_ref().and_then(|j| j.rx.as_ref()) {
            while let Ok(e) = rx.try_recv() {
                evs.push(e);
            }
        }
        if !evs.is_empty() {
            r = Redraw::Full;
        }
        for e in evs {
            self.job_event(e);
        }
        r
    }

    fn next_tick(&self) -> Option<Instant> {
        let mut t: Vec<Instant> = Vec::new();
        if self.search_focus && self.has_focus && self.view != View::Run {
            t.extend(self.blink_at);
        }
        if self.busy() || self.store_loading || self.fleet_loading || !self.notes_loading.is_empty()
        {
            t.extend(self.spin_at.or(Some(Instant::now() + SPIN)));
        }
        t.extend(self.store_due);
        if let Some(js) = &self.job {
            if js.running() {
                // The elapsed time, and a question that has paused.
                t.push(js.started + Duration::from_secs(js.started.elapsed().as_secs() + 1));
                if js.prompt.is_none() && js.answered.is_none() && !js.console.current().is_empty()
                {
                    t.push(js.last_output + PROMPT_PAUSE);
                }
            }
            t.extend(js.cancel_armed);
        }
        t.extend(self.quit_armed);
        t.into_iter().min()
    }

    fn tick(&mut self) -> Redraw {
        let now = Instant::now();
        let mut r = Redraw::None;
        if self.blink_at.is_some_and(|t| t <= now) {
            if self.search_focus {
                self.blink = !self.blink;
                self.blink_at = Some(now + BLINK);
                r = Redraw::Full;
            } else {
                self.blink_at = None;
            }
        }
        if self.spin_at.is_none_or(|t| t <= now) {
            if self.busy()
                || self.store_loading
                || self.fleet_loading
                || !self.notes_loading.is_empty()
            {
                self.spin = self.spin.wrapping_add(1);
                self.spin_at = Some(now + SPIN);
                r = Redraw::Full;
            } else {
                self.spin_at = None;
            }
        }
        if self.store_due.is_some_and(|t| t <= now) {
            self.start_search();
            r = Redraw::Full;
        }
        if let Some(js) = self.job.as_mut() {
            if js.running() {
                let secs = js.started.elapsed().as_secs();
                if secs != js.drawn_secs {
                    js.drawn_secs = secs;
                    r = Redraw::Full;
                }
                if js.prompt.is_none()
                    && now >= js.last_output + PROMPT_PAUSE
                    && js.answered.is_none()
                {
                    if let Some(p) = js.console.prompt() {
                        let secret = js.console.wants_secret()
                            || js.job.as_ref().is_some_and(|j| j.echo_off());
                        trace(&format!(
                            "prompt|{}|{}",
                            if secret { "secret" } else { "text" },
                            p
                        ));
                        js.prompt = Some((p, secret));
                        r = Redraw::Full;
                        js.console.phase = if js.console.phase == Phase::Installing {
                            Phase::Installing
                        } else {
                            Phase::Waiting
                        };
                    }
                }
            }
            if js.cancel_armed.is_some_and(|t| t <= now) {
                js.cancel_armed = None;
                r = Redraw::Full;
            }
        }
        if self.quit_armed.is_some_and(|t| t <= now) {
            self.quit_armed = None;
        }
        r
    }

    fn visible(&mut self, _v: bool) {}

    fn title(&self) -> &str {
        &self.title
    }

    fn wants_quit(&self) -> bool {
        self.quit
    }

    fn close_requested(&mut self) -> bool {
        if !self.running_job() {
            return true;
        }
        if self.quit_armed.is_some_and(|t| t > Instant::now()) {
            return true;
        }
        self.quit_armed = Some(Instant::now() + Duration::from_secs(5));
        self.say(
            "An update is running: closing now stops it and can leave packages half installed. Close again within 5 s to do it anyway.",
            Tone::Warn,
        );
        trace("close|refused");
        false
    }

    fn quit(&mut self) {
        if let Some(js) = &self.job {
            if js.ended.is_some() && !js.written {
                self.finish_job();
            }
        }
    }

    fn request(&mut self, what: &str) -> Redraw {
        if let Some(v) = View::parse(what) {
            self.set_view(v);
            self.relayout();
        }
        Redraw::Full
    }

    fn focused(&mut self, on: bool) -> Redraw {
        self.has_focus = on;
        if on && self.search_focus {
            self.blink_at = Some(Instant::now() + BLINK);
        }
        Redraw::None
    }
}
