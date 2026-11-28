//! The log of a running job, as a terminal would show it: escape
//! sequences dropped, a carriage return rewriting the line (progress
//! bars), backspaces honoured. It also reads what the output says: the
//! step of the plan, a percentage, the phase (downloading, installing,
//! building) and whether the last line is a question waiting for an
//! answer.
use crate::plan::MARK;
use std::collections::VecDeque;

const MAX_LINES: usize = 5000;
/// The full text kept for the history log.
const MAX_LOG: usize = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Starting,
    Downloading,
    /// Packages are being unpacked or configured: stopping now can leave
    /// them half installed.
    Installing,
    /// An extra is being compiled.
    Building,
    Waiting,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Starting => "STARTING",
            Phase::Downloading => "DOWNLOADING",
            Phase::Installing => "INSTALLING",
            Phase::Building => "BUILDING",
            Phase::Waiting => "WAITING FOR YOU",
        }
    }
}

#[derive(Default)]
#[allow(clippy::enum_variant_names)]
enum Esc {
    #[default]
    None,
    Esc,
    Csi,
    Osc,
    OscEsc,
    Charset,
}

#[derive(Default)]
pub struct Console {
    pub lines: VecDeque<String>,
    cur: Vec<char>,
    col: usize,
    esc: Esc,
    utf8: Vec<u8>,
    /// (step, of, label) from the plan's marker lines.
    pub step: Option<(usize, usize, String)>,
    pub failed_step: Option<usize>,
    pub done: bool,
    pub percent: Option<u8>,
    pub phase: Phase,
    /// apt: how many packages it will set up, and how many it has.
    total: usize,
    set_up: usize,
    /// Every finished line, for the log file.
    pub log: String,
    /// Lines pushed since the last look (for scrolling).
    pub added: usize,
}

impl Console {
    pub fn new() -> Self {
        Self::default()
    }

    /// The line being written (no newline yet): a prompt, or a progress
    /// bar.
    pub fn current(&self) -> String {
        self.cur.iter().collect()
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        let mut buf = std::mem::take(&mut self.utf8);
        buf.extend_from_slice(bytes);
        let (text, rest) = match std::str::from_utf8(&buf) {
            Ok(s) => (s.to_string(), Vec::new()),
            Err(e) => {
                let good = e.valid_up_to();
                let cut = match e.error_len() {
                    // An invalid byte: skip it.
                    Some(n) => good + n,
                    // A sequence cut at the end: keep it for the next read.
                    None => good,
                };
                let s = String::from_utf8_lossy(&buf[..good]).into_owned();
                (s, buf[cut..].to_vec())
            }
        };
        self.utf8 = if rest.len() > 4 { Vec::new() } else { rest };
        for c in text.chars() {
            self.ch(c);
        }
        let cur = self.current();
        self.look(&cur, false);
    }

    fn ch(&mut self, c: char) {
        match self.esc {
            Esc::Esc => {
                self.esc = match c {
                    '[' => Esc::Csi,
                    ']' => Esc::Osc,
                    '(' | ')' | '*' | '+' => Esc::Charset,
                    _ => Esc::None,
                };
                return;
            }
            Esc::Csi => {
                if ('@'..='~').contains(&c) {
                    self.esc = Esc::None;
                    if c == 'K' {
                        // Erase to the end of the line.
                        self.cur.truncate(self.col);
                    }
                }
                return;
            }
            Esc::Osc => {
                if c == '\x07' {
                    self.esc = Esc::None;
                } else if c == '\x1b' {
                    self.esc = Esc::OscEsc;
                }
                return;
            }
            Esc::OscEsc => {
                self.esc = Esc::None;
                return;
            }
            Esc::Charset => {
                self.esc = Esc::None;
                return;
            }
            Esc::None => {}
        }
        match c {
            '\x1b' => self.esc = Esc::Esc,
            '\n' => self.newline(),
            '\r' => self.col = 0,
            '\x08' => self.col = self.col.saturating_sub(1),
            '\t' => {
                let n = 8 - self.col % 8;
                for _ in 0..n {
                    self.put(' ');
                }
            }
            c if (c as u32) < 0x20 || c == '\x7f' => {}
            c => self.put(c),
        }
    }

    fn put(&mut self, c: char) {
        if self.col < self.cur.len() {
            self.cur[self.col] = c;
        } else {
            while self.cur.len() < self.col {
                self.cur.push(' ');
            }
            self.cur.push(c);
        }
        self.col += 1;
    }

    fn newline(&mut self) {
        let line: String = self.cur.iter().collect::<String>().trim_end().to_string();
        self.cur.clear();
        self.col = 0;
        self.look(&line, true);
        if line.starts_with(MARK) {
            return;
        }
        if self.log.len() < MAX_LOG {
            self.log.push_str(&line);
            self.log.push('\n');
        }
        self.lines.push_back(line);
        self.added += 1;
        while self.lines.len() > MAX_LINES {
            self.lines.pop_front();
        }
    }

    /// A line for the log that did not come from the job.
    pub fn note(&mut self, s: &str) {
        for l in s.lines() {
            self.cur = l.chars().collect();
            self.col = self.cur.len();
            self.newline();
        }
    }

    /// Read what a line says.
    fn look(&mut self, line: &str, whole: bool) {
        let t = line.trim();
        if t.is_empty() {
            return;
        }
        if whole {
            if let Some(rest) = t.strip_prefix(MARK) {
                let w: Vec<&str> = rest.split_whitespace().collect();
                match w.first().copied() {
                    Some("step") => {
                        if let Some((a, b)) = w.get(1).and_then(|s| s.split_once('/')) {
                            self.step = Some((
                                a.parse().unwrap_or(1),
                                b.parse().unwrap_or(1),
                                w[2..].join(" "),
                            ));
                            self.percent = None;
                            self.phase = Phase::Starting;
                            self.total = 0;
                            self.set_up = 0;
                        }
                    }
                    Some("failed") => self.failed_step = w.get(1).and_then(|s| s.parse().ok()),
                    Some("done") => self.done = true,
                    _ => {}
                }
                return;
            }
            // apt's own summary: how many packages it will set up.
            if let Some(n) = apt_count(t) {
                self.total = n;
            }
            if t.starts_with("Setting up ") {
                self.set_up += 1;
                if let Some(p) = (self.set_up * 100).checked_div(self.total) {
                    self.percent = Some(p.min(100) as u8);
                }
            }
        }
        let low = t.to_ascii_lowercase();
        if t.starts_with("Get:")
            || low.starts_with("downloading")
            || low.contains(":: retrieving packages")
            || low.contains("[*] downloading")
        {
            self.phase = Phase::Downloading;
        }
        if t.starts_with("Unpacking ")
            || t.starts_with("Setting up ")
            || t.starts_with("Preparing to unpack")
            || low.contains("upgrading ") && t.starts_with('(')
            || low.contains("installing ") && t.starts_with('(')
            || low.contains(": unpacking")
            || low.contains(": configuring")
            || low.starts_with(":: processing package changes")
            || low.starts_with("updating nirux components")
            || low.starts_with("installing ")
        {
            self.phase = Phase::Installing;
        }
        if t.starts_with("Compiling ") || low.starts_with("building ") {
            self.phase = Phase::Building;
        }
        // pacman: "(12/312) upgrading foo".
        if let Some(p) = pacman_count(t) {
            self.percent = Some(p);
        }
        // apt with a progress bar, curl, cargo: the last "NN%".
        if !whole || t.starts_with("Progress:") {
            if let Some(p) = last_percent(t) {
                self.percent = Some(p);
            }
        }
    }

    /// The question the job waits for, if the line being written ends
    /// like one ("[sudo] password for niru: ", "Do you want to continue?
    /// [Y/n] "). The caller also checks that the output has paused.
    pub fn prompt(&self) -> Option<String> {
        let cur = self.current();
        let t = cur.trim_end();
        if t.is_empty() || t.starts_with(MARK) {
            return None;
        }
        let low = t.to_ascii_lowercase();
        let asks = t.ends_with(':')
            || t.ends_with('?')
            || t.ends_with(']')
            || t.ends_with('>')
            || low.ends_with("[y/n]")
            || low.contains("password");
        asks.then(|| t.to_string())
    }

    /// The prompt is for a password (asked without echo).
    pub fn wants_secret(&self) -> bool {
        self.prompt().is_some_and(|p| {
            p.to_ascii_lowercase().contains("password") || p.contains("passphrase")
        })
    }
}

/// "3 upgraded, 1 newly installed, 0 to remove and 12 not upgraded." -> 4.
fn apt_count(t: &str) -> Option<usize> {
    if !t.contains(" upgraded, ") || !t.contains(" newly installed") {
        return None;
    }
    let mut w = t.split_whitespace();
    let up: usize = w.next()?.parse().ok()?;
    let new: usize = t
        .split(", ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(up + new)
}

fn pacman_count(t: &str) -> Option<u8> {
    let rest = t.strip_prefix('(')?;
    let (inner, after) = rest.split_once(')')?;
    let (a, b) = inner.trim().split_once('/')?;
    let (a, b): (usize, usize) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    let after = after.to_ascii_lowercase();
    if b == 0
        || !(after.contains("upgrading")
            || after.contains("installing")
            || after.contains("reinstalling"))
    {
        return None;
    }
    Some(((a * 100) / b).min(100) as u8)
}

fn last_percent(t: &str) -> Option<u8> {
    let b = t.as_bytes();
    let mut i = t.rfind('%')?;
    loop {
        let mut j = i;
        while j > 0 && b[j - 1].is_ascii_digit() {
            j -= 1;
        }
        if j < i {
            let n: u32 = t[j..i].parse().ok()?;
            return (n <= 100).then_some(n as u8);
        }
        i = t[..i].rfind('%')?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_carriage_returns() {
        let mut c = Console::new();
        c.feed(b"\x1b[1mbold\x1b[0m line\n\x1b]0;title\x07next\r\x1b[Kfinal\n");
        assert_eq!(c.lines, ["bold line", "final"]);
        c.feed(b"progress  10%\rprogress  55%");
        assert_eq!(c.current(), "progress  55%");
        assert_eq!(c.percent, Some(55));
        c.feed(b"\n");
        assert_eq!(c.lines.back().unwrap(), "progress  55%");
        // A UTF-8 character cut between two reads.
        let s = "NIRUX… klar\n".as_bytes();
        c.feed(&s[..7]);
        c.feed(&s[7..]);
        assert_eq!(c.lines.back().unwrap(), "NIRUX… klar");
    }

    #[test]
    fn steps_phases_and_prompts() {
        let mut c = Console::new();
        c.feed(b"::nirustore:: step 1/2 Upgrade the packages\n$ sudo apt-get install\n");
        assert_eq!(c.step, Some((1, 2, "Upgrade the packages".into())));
        assert_eq!(c.lines, ["$ sudo apt-get install"]);
        c.feed(b"[sudo] password for niru: ");
        assert!(c.wants_secret());
        assert_eq!(c.prompt().as_deref(), Some("[sudo] password for niru:"));
        c.feed(b"\n2 upgraded, 1 newly installed, 0 to remove and 12 not upgraded.\nGet:1 http://x a\n");
        assert_eq!(c.phase, Phase::Downloading);
        c.feed(b"Do you want to continue? [Y/n] ");
        assert!(c.prompt().is_some());
        assert!(!c.wants_secret());
        c.feed(b"\nUnpacking a (2) ...\nSetting up a (2) ...\n");
        assert_eq!(c.phase, Phase::Installing);
        assert_eq!(c.percent, Some(33));
        c.feed(b"(3/4) upgrading mesa      [#####] 100%\n");
        assert_eq!(c.percent, Some(75));
        c.feed(b"   Compiling nirusys v0.1.0\n");
        assert_eq!(c.phase, Phase::Building);
        c.feed(b"::nirustore:: failed 2 100\n");
        assert_eq!(c.failed_step, Some(2));
        assert!(c.log.contains("Setting up a (2)"));
        assert!(!c.log.contains(MARK));
    }
}
