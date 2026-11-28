//! Running the checks and keeping their answers. Each part of the snapshot
//! is checked on its own thread, all at once; the last answers are kept in
//! `~/.cache/nirustore/state.json`, so the window starts with them and
//! replaces each part as its new answer arrives.
use crate::model::{Distro, Part, PartData, Snapshot};
use crate::paths;
use crate::sys::Sys;
use std::sync::Arc;

pub const CACHE_VERSION: u32 = 1;
/// How long the newest NIRUX release is trusted before GitHub is asked.
pub const LATEST_MAX_AGE: u64 = 3600;

pub fn cache_file() -> std::path::PathBuf {
    paths::cache_dir().join("state.json")
}

pub fn load_cache() -> Option<Snapshot> {
    let t = std::fs::read_to_string(cache_file()).ok()?;
    let s: Snapshot = serde_json::from_str(&t).ok()?;
    (s.version == CACHE_VERSION).then_some(s)
}

pub fn save_cache(s: &Snapshot) {
    let mut s = s.clone();
    s.version = CACHE_VERSION;
    if let Ok(t) = serde_json::to_vec(&s) {
        let _ = paths::write_atomic(&cache_file(), &t);
    }
}

/// Check one part.
pub fn part(sys: &dyn Sys, distro: Distro, p: Part) -> PartData {
    let cache = paths::cache_dir();
    match p {
        Part::System => crate::distro::check_updates(sys, distro, &cache.join("pacman-db")),
        Part::Installed => crate::distro::check_installed(sys, distro),
        Part::Nirux => crate::nirux::check(sys, &cache),
        Part::Flatpak => crate::flatpak::check(sys),
    }
}

/// Seconds since GitHub was last asked for the newest NIRUX release.
pub fn latest_age() -> Option<u64> {
    let m = std::fs::metadata(paths::cache_dir().join("latest.json"))
        .ok()?
        .modified()
        .ok()?;
    std::time::SystemTime::now()
        .duration_since(m)
        .ok()
        .map(|d| d.as_secs())
}

/// Every part, in parallel, and GitHub when `net` (and the answer is
/// older than an hour or `force`). Used by `nirustore --check`.
pub fn all(sys: Arc<dyn Sys>, net: bool, force: bool) -> Snapshot {
    let (distro, os_name) = crate::distro::detect(sys.as_ref());
    if net && (force || latest_age().is_none_or(|a| a > LATEST_MAX_AGE)) && sys.has("curl") {
        let installed = crate::nirux::check(sys.as_ref(), &paths::cache_dir())
            .nirux
            .and_then(|n| n.installed);
        let _ = crate::nirux::fetch_latest(sys.as_ref(), &paths::cache_dir(), installed.as_deref());
    }
    let handles: Vec<_> = Part::ALL
        .iter()
        .map(|&p| {
            let sys = sys.clone();
            std::thread::spawn(move || (p, part(sys.as_ref(), distro, p)))
        })
        .collect();
    let mut s = Snapshot {
        version: CACHE_VERSION,
        distro,
        os_name,
        ..Default::default()
    };
    for h in handles {
        if let Ok((p, d)) = h.join() {
            s.parts.insert(p, d);
        }
    }
    s
}
