//! What NIRUSTORE has run: one JSON line per job in
//! `~/.local/state/nirustore/history.jsonl` and the job's log beside it
//! (`logs/`, the newest 30 kept).
use crate::paths;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

const KEEP_LOGS: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix seconds when it started.
    pub at: u64,
    pub title: String,
    pub commands: Vec<String>,
    /// Exit code; None when it was stopped by a signal.
    pub code: Option<i32>,
    pub secs: u64,
    pub summary: String,
    /// The log file's name in `logs/`.
    pub log: String,
}

impl Entry {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

pub fn dir() -> PathBuf {
    paths::state_dir()
}

pub fn append(e: &Entry, log_text: &str) -> std::io::Result<()> {
    let d = dir();
    std::fs::create_dir_all(d.join("logs"))?;
    if !e.log.is_empty() {
        std::fs::write(d.join("logs").join(&e.log), log_text)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(d.join("history.jsonl"))?;
    writeln!(f, "{}", serde_json::to_string(e).unwrap_or_default())?;
    prune(&d.join("logs"));
    Ok(())
}

fn prune(logs: &std::path::Path) {
    let mut v: Vec<PathBuf> = std::fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .collect();
    v.sort();
    if v.len() > KEEP_LOGS {
        for p in &v[..v.len() - KEEP_LOGS] {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// The history, newest first, at most `max`.
pub fn load(max: usize) -> Vec<Entry> {
    let t = std::fs::read_to_string(dir().join("history.jsonl")).unwrap_or_default();
    let mut v: Vec<Entry> = t
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    v.reverse();
    v.truncate(max);
    v
}

pub fn read_log(name: &str) -> Option<String> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    std::fs::read_to_string(dir().join("logs").join(name)).ok()
}

/// "20261128-140212.log" for a start time (UTC).
pub fn log_name(at: u64) -> String {
    format!("{}.log", stamp(at).replace([':', ' ', '-'], ""))
}

/// "2026-11-28 14:02" in local time.
pub fn stamp(at: u64) -> String {
    let t = at as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// "14:02" today, "28 Nov 14:02" before.
pub fn short(at: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let s = stamp(at);
    if stamp(now)[..10] == s[..10] {
        s[11..16].to_string()
    } else {
        const M: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let mon: usize = s[5..7].parse().unwrap_or(1);
        format!(
            "{} {} {}",
            s[8..10].trim_start_matches('0'),
            M[mon.clamp(1, 12) - 1],
            &s[11..16]
        )
    }
}

/// "3 min 12 s", "45 s".
pub fn duration(secs: u64) -> String {
    if secs >= 3600 {
        format!("{} h {} min", secs / 3600, secs % 3600 / 60)
    } else if secs >= 60 {
        format!("{} min {} s", secs / 60, secs % 60)
    } else {
        format!("{secs} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(duration(192), "3 min 12 s");
        assert_eq!(duration(45), "45 s");
        assert_eq!(log_name(0).len(), "19700101000000.log".len());
        assert_eq!(stamp(0).len(), 19);
    }
}
