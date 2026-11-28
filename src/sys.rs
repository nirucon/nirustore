//! What NIRUSTORE asks the system, behind one trait: run a read-only
//! command, read a file, look for a program. The checks are written against
//! `Sys`, so the tests run them on recorded command outputs (`FakeSys`)
//! instead of this computer's package manager. Nothing here changes the
//! system: installs and updates go through `crate::plan` and the terminal
//! of `crate::pty`, never through `Sys`.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(stdout: &str) -> Self {
        Output {
            ok: true,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }
    pub fn failed(stderr: &str) -> Self {
        Output {
            ok: false,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }
}

pub trait Sys: Send + Sync {
    /// Run `argv` (in the C locale) with a time limit. `None`: it could not
    /// start or ran over.
    fn run(&self, argv: &[&str], limit: Duration) -> Option<Output>;
    fn read(&self, path: &Path) -> Option<String>;
    fn has(&self, program: &str) -> bool;
    fn exists(&self, path: &Path) -> bool;
    fn mtime(&self, path: &Path) -> Option<SystemTime>;
    fn read_link(&self, path: &Path) -> Option<PathBuf>;
    /// File names in a directory, sorted.
    fn list(&self, dir: &Path) -> Vec<String>;
    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }
}

/// The real system.
pub struct RealSys;

impl Sys for RealSys {
    fn run(&self, argv: &[&str], limit: Duration) -> Option<Output> {
        run(argv, &[("LC_ALL", "C"), ("LANG", "C")], limit)
    }
    fn read(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    fn has(&self, program: &str) -> bool {
        crate::paths::which(program).is_some()
    }
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn mtime(&self, path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).ok()?.modified().ok()
    }
    fn read_link(&self, path: &Path) -> Option<PathBuf> {
        std::fs::read_link(path).ok()
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

/// Run a command with a time limit, reading both streams on their own
/// threads so a full pipe never stalls it. (From NIRUSETTINGS.)
pub fn run(argv: &[&str], env: &[(&str, &str)], limit: Duration) -> Option<Output> {
    let (prog, args) = argv.split_first()?;
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let mut err = child.stderr.take()?;
    let t_out = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = out.read_to_end(&mut s);
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = err.read_to_end(&mut s);
        s
    });
    let start = Instant::now();
    let mut nap = Duration::from_millis(1);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() < limit => {
                std::thread::sleep(nap);
                nap = (nap * 2).min(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let so = t_out.join().unwrap_or_default();
    let se = t_err.join().unwrap_or_default();
    Some(Output {
        ok: status.success(),
        stdout: String::from_utf8_lossy(&so).into_owned(),
        stderr: String::from_utf8_lossy(&se).into_owned(),
    })
}

/// Recorded answers for the tests: command lines (joined by spaces) and
/// file contents. A command it does not know fails to start, like a
/// missing program.
#[derive(Default)]
pub struct FakeSys {
    pub commands: HashMap<String, Output>,
    pub files: HashMap<PathBuf, String>,
    pub links: HashMap<PathBuf, PathBuf>,
    pub programs: Vec<String>,
    pub vars: HashMap<String, String>,
    /// Every command asked, in order.
    pub asked: std::sync::Mutex<Vec<String>>,
}

impl FakeSys {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cmd(mut self, argv: &str, out: Output) -> Self {
        if let Some(p) = argv.split_whitespace().next() {
            if !self.programs.iter().any(|q| q == p) {
                self.programs.push(p.to_string());
            }
        }
        self.commands.insert(argv.to_string(), out);
        self
    }
    pub fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(PathBuf::from(path), text.to_string());
        self
    }
    pub fn link(mut self, path: &str, target: &str) -> Self {
        self.links
            .insert(PathBuf::from(path), PathBuf::from(target));
        self
    }
    pub fn program(mut self, name: &str) -> Self {
        self.programs.push(name.to_string());
        self
    }
    pub fn var(mut self, k: &str, v: &str) -> Self {
        self.vars.insert(k.into(), v.into());
        self
    }
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().map(|a| a.clone()).unwrap_or_default()
    }
}

impl Sys for FakeSys {
    fn run(&self, argv: &[&str], _limit: Duration) -> Option<Output> {
        let key = argv.join(" ");
        if let Ok(mut a) = self.asked.lock() {
            a.push(key.clone());
        }
        self.commands.get(&key).cloned()
    }
    fn read(&self, path: &Path) -> Option<String> {
        self.files.get(path).cloned()
    }
    fn has(&self, program: &str) -> bool {
        self.programs.iter().any(|p| p == program)
    }
    fn exists(&self, path: &Path) -> bool {
        self.files.contains_key(path)
            || self.links.contains_key(path)
            || self.files.keys().any(|f| f.starts_with(path))
    }
    fn mtime(&self, path: &Path) -> Option<SystemTime> {
        self.exists(path)
            .then(|| SystemTime::now() - Duration::from_secs(3600))
    }
    fn read_link(&self, path: &Path) -> Option<PathBuf> {
        self.links.get(path).cloned()
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = self
            .files
            .keys()
            .filter(|f| f.parent() == Some(dir))
            .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        v.sort();
        v.dedup();
        v
    }
    fn env(&self, name: &str) -> Option<String> {
        self.vars.get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_run_captures_and_times_out() {
        let o = run(
            &["sh", "-c", "echo hi; echo err >&2"],
            &[],
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(o.ok);
        assert_eq!(o.stdout, "hi\n");
        assert_eq!(o.stderr, "err\n");
        assert!(run(&["sleep", "5"], &[], Duration::from_millis(50)).is_none());
        assert!(run(&["/nonexistent/program"], &[], Duration::from_secs(1)).is_none());
    }

    #[test]
    fn fake_answers_what_it_was_given() {
        let f = FakeSys::new()
            .cmd("apt list --upgradable", Output::ok("Listing...\n"))
            .file("/etc/os-release", "ID=debian\n");
        assert!(f.has("apt"));
        assert!(!f.has("pacman"));
        assert_eq!(
            f.run(&["apt", "list", "--upgradable"], Duration::ZERO)
                .unwrap()
                .stdout,
            "Listing...\n"
        );
        assert!(f.run(&["pacman", "-Qu"], Duration::ZERO).is_none());
        assert_eq!(f.asked().len(), 2);
        assert!(f.exists(Path::new("/etc")));
        assert_eq!(f.list(Path::new("/etc")), vec!["os-release".to_string()]);
    }
}
