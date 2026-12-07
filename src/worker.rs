//! Everything slower than a frame runs on its own short-lived thread: each
//! part of a check, GitHub, a search, release notes, a terminal the user
//! watches. The window is woken when an answer is ready and never waits.
use crate::gui::shell::Waker;
use nirustore::model::{Distro, Item, Part, PartData};
use nirustore::sys::Sys;
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub enum Resp {
    Part(Part, Box<PartData>),
    /// GitHub answered about the newest NIRUX release (or did not).
    Net(Result<String, String>),
    Search(u64, Vec<Item>),
    Notes(String, String),
    /// `nirux fleet --json` answered (Fleet view).
    Fleet(Result<nirustore::fleet::Fleet, String>),
    /// A terminal running a plan was closed.
    TerminalDone(Option<i32>),
}

#[derive(Clone)]
pub struct Worker {
    pub tx: Sender<Resp>,
    pub waker: Waker,
    pub sys: Arc<dyn Sys>,
}

impl Worker {
    fn go(&self, name: &str, f: impl FnOnce(&dyn Sys) -> Resp + Send + 'static) {
        let tx = self.tx.clone();
        let waker = self.waker;
        let sys = self.sys.clone();
        let _ = std::thread::Builder::new()
            .name(format!("nirustore-{name}"))
            .spawn(move || {
                let r = f(sys.as_ref());
                let _ = tx.send(r);
                waker.wake();
            });
    }

    pub fn part(&self, distro: Distro, p: Part) {
        self.go("check", move |s| {
            Resp::Part(p, Box::new(nirustore::check::part(s, distro, p)))
        });
    }

    pub fn latest(&self, installed: Option<String>) {
        self.go("github", move |s| {
            Resp::Net(nirustore::nirux::fetch_latest(
                s,
                &nirustore::paths::cache_dir(),
                installed.as_deref(),
            ))
        });
    }

    pub fn search(&self, seq: u64, distro: Distro, query: String) {
        self.go("search", move |s| {
            let mut v = nirustore::distro::search(s, distro, &query);
            v.extend(nirustore::flatpak::search(s, &query));
            Resp::Search(seq, v)
        });
    }

    pub fn notes(&self, distro: Distro, it: Item) {
        self.go("notes", move |s| {
            Resp::Notes(it.id(), nirustore::notes::fetch(s, distro, &it))
        });
    }

    pub fn fleet(&self) {
        self.go("fleet", |s| Resp::Fleet(nirustore::fleet::fetch(s)));
    }

    pub fn terminal(&self, argv: Vec<String>) {
        self.go("terminal", move |_| {
            let code = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .status()
                .ok()
                .and_then(|s| s.code());
            Resp::TerminalDone(code)
        });
    }
}

/// The user's terminal from NIRUWM's `terminal` setting, as NIRUSETTINGS
/// finds it, else the common ones.
pub fn user_terminal() -> Vec<String> {
    let cfg = nirustore::paths::config_home().join("niruwm/config.toml");
    if let Some(v) = std::fs::read_to_string(cfg)
        .ok()
        .and_then(|t| t.parse::<toml::Value>().ok())
    {
        let t = match v.get("terminal") {
            Some(toml::Value::String(s)) => s.split_whitespace().map(str::to_string).collect(),
            Some(toml::Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        };
        if !t.is_empty() {
            return t;
        }
    }
    for t in ["niruterm", "kitty", "x-terminal-emulator", "xterm"] {
        if nirustore::paths::which(t).is_some() {
            return vec![t.to_string()];
        }
    }
    vec!["xterm".into()]
}

/// A terminal command line that runs `script` and waits for Enter (kitty
/// takes the program as its trailing arguments, the others want -e).
/// (From NIRUSETTINGS.)
pub fn terminal_command(terminal: &[String], script: &str) -> Option<Vec<String>> {
    let (program, rest) = terminal.split_first()?;
    let mut out = vec![program.clone()];
    out.extend(rest.iter().cloned());
    let name = std::path::Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(program);
    let has_exec = rest.iter().any(|a| a == "-e" || a == "--");
    if name != "kitty" && !has_exec {
        out.push("-e".into());
    }
    out.extend([
        "sh".into(),
        "-c".into(),
        format!("{script}\nprintf '\\nPress Enter to close. '; read _"),
    ]);
    Some(out)
}
