//! NIRUX itself: the installed release (the active generation in
//! `~/.local/share/nirux`), the newest release (NIRUX's and NIRUBAR's own
//! caches, or GitHub), what a newer release changes (its manifest and its
//! extras pins), the extras (`nirux extras list`), what waits for a
//! `nirux update` and the nightly update's state and reports. All of it is
//! read without root.
use crate::catalog;
use crate::model::{Autoupdate, Item, NiruxInfo, PartData, Source, Tag};
use crate::paths;
use crate::sys::Sys;
use crate::version;
use std::path::Path;
use std::time::Duration;

const REPO_URL: &str = "https://github.com/nirucon/nirux";
const API: &str = "https://api.github.com/repos/nirucon";

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `name version` lines of a manifest, without `schema` and `suite`.
pub fn parse_manifest(text: &str) -> (Option<String>, Vec<(String, String)>) {
    let mut suite = None;
    let mut comps = Vec::new();
    for l in text.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() != 2 {
            continue;
        }
        match w[0] {
            "schema" => {}
            "suite" => suite = Some(w[1].to_string()),
            n => comps.push((n.to_string(), w[1].to_string())),
        }
    }
    (suite, comps)
}

/// What a newer release changes: `niruwm 0.37.18 -> 0.37.19`, new and
/// removed components.
pub fn component_changes(old: &[(String, String)], new: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (n, v) in new {
        match old.iter().find(|(o, _)| o == n) {
            Some((_, ov)) if ov != v => out.push(format!("{n} {ov} -> {v}")),
            Some(_) => {}
            None => out.push(format!("{n} {v} (new)")),
        }
    }
    for (n, v) in old {
        if !new.iter().any(|(m, _)| m == n) {
            out.push(format!("{n} {v} (removed)"));
        }
    }
    out
}

/// `key=value` lines (`/etc/nirux/autoupdate.conf`).
fn conf(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

/// The nightly update: settings and the last report's summary line
/// ("NIRUX nightly update: host · 2026-11-28 03:12 · updated · OK").
pub fn autoupdate(sys: &dyn Sys) -> Option<Autoupdate> {
    let c = sys.read(&paths::system("/etc/nirux/autoupdate.conf"));
    let helper = sys.exists(&paths::system("/usr/libexec/nirux-autoupdate"));
    if c.is_none() && !helper {
        return None;
    }
    let c = c.unwrap_or_default();
    let last = sys
        .read(&paths::system("/var/lib/nirux/autoupdate/latest"))
        .and_then(|t| t.lines().next().map(str::to_string));
    Some(Autoupdate {
        enabled: conf(&c, "enabled").as_deref() != Some("no"),
        window: conf(&c, "window").unwrap_or_else(|| "03:00-05:00".into()),
        last_ok: last.as_deref().is_some_and(|l| l.ends_with("OK")),
        last,
    })
}

/// The nightly reports, newest first: (file name, summary line).
pub fn reports(sys: &dyn Sys) -> Vec<(String, String)> {
    let dir = paths::system("/var/lib/nirux/autoupdate");
    let mut v: Vec<(String, String)> = sys
        .list(&dir)
        .into_iter()
        .filter(|n| n.starts_with("report-") && n.ends_with(".txt"))
        .filter_map(|n| {
            let first = sys.read(&dir.join(&n))?.lines().next()?.to_string();
            Some((n, first))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

/// The newest release any cache knows: ours (GitHub, see `fetch_latest`),
/// NIRUX's `nirux update-check` and NIRUBAR's update module.
pub fn cached_latest(sys: &dyn Sys, cache: &Path) -> Option<String> {
    let ch = paths::cache_home();
    let mut found: Vec<String> = Vec::new();
    if let Some(t) = sys.read(&cache.join("latest.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
            if let Some(s) = v.get("version").and_then(|s| s.as_str()) {
                found.push(s.to_string());
            }
        }
    }
    for p in [
        ch.join("nirux/latest-release"),
        ch.join("nirubar/nirux-update"),
    ] {
        if let Some(v) = sys.read(&p).and_then(|t| version::parse(&t)) {
            found.push(v);
        }
    }
    found
        .into_iter()
        .filter(|v| version::valid(v))
        .reduce(|a, b| if version::older(&a, &b) { b } else { a })
}

/// Read everything about NIRUX. `cache` is NIRUSTORE's cache folder
/// (the newest release, its manifest and its extras pins).
pub fn check(sys: &dyn Sys, cache: &Path) -> PartData {
    let mut d = PartData {
        checked: now(),
        ok: true,
        ..Default::default()
    };
    let state = paths::nirux_state();
    let mut info = NiruxInfo {
        present: sys.has("nirux"),
        ..Default::default()
    };
    // The active generation: its manifest names the suite and every
    // component; the link name starts with the version.
    let gen_name = |link: &str| {
        sys.read_link(&state.join(link)).and_then(|t| {
            let n = t.file_name()?.to_string_lossy().into_owned();
            let v = n.split('-').next().unwrap_or_default().to_string();
            version::valid(&v).then_some(v)
        })
    };
    if let Some(m) = sys.read(&state.join("current/manifest")) {
        let (suite, comps) = parse_manifest(&m);
        info.installed = suite;
        info.components = comps;
    }
    if info.installed.is_none() {
        info.installed = gen_name("current");
    }
    if info.installed.is_none() && info.present {
        info.installed = sys
            .run(&["nirux", "--version"], Duration::from_secs(5))
            .and_then(|o| version::parse(&o.stdout));
    }
    info.previous = gen_name("previous");
    info.latest = cached_latest(sys, cache);
    let pending: Vec<String> = sys
        .read(&state.join("wanted-packages"))
        .map(|t| {
            let names: Vec<&str> = t.split_whitespace().collect();
            if names.is_empty() {
                Vec::new()
            } else {
                vec![format!("install packages: {}", names.join(" "))]
            }
        })
        .unwrap_or_default()
        .into_iter()
        .chain(
            sys.read(&state.join("pending-system"))
                .unwrap_or_default()
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string),
        )
        .collect();
    info.pending = pending;
    info.autoupdate = autoupdate(sys);
    info.reports = reports(sys);

    // The suite.
    let newer = match (&info.installed, &info.latest) {
        (Some(i), Some(l)) => version::older(i, l).then(|| l.clone()),
        _ => None,
    };
    let latest_manifest = newer
        .as_ref()
        .and_then(|v| sys.read(&cache.join(format!("manifest-{v}"))))
        .map(|t| parse_manifest(&t).1);
    if let Some(inst) = &info.installed {
        let mut it = Item::new(Source::Nirux, "nirux");
        it.title = "NIRUX".into();
        it.summary = format!(
            "The NIRUX desktop: {} core programs",
            info.components.len().max(1)
        );
        it.installed = Some(inst.clone());
        it.repo = Some("nirux".into());
        it.origin = REPO_URL.trim_start_matches("https://").into();
        it.details = info
            .components
            .iter()
            .map(|(n, v)| format!("{n} {v}"))
            .collect();
        d.installed.push(it.clone());
        for (n, v) in &info.components {
            let mut c = Item::new(Source::Nirux, n);
            c.title = n.to_uppercase();
            c.summary = format!("Part of NIRUX {inst}");
            c.installed = Some(v.clone());
            c.repo = Some(n.clone());
            d.installed.push(c);
        }
        if let Some(v) = &newer {
            it.candidate = Some(v.clone());
            it.details = match &latest_manifest {
                Some(m) => {
                    let ch = component_changes(&info.components, m);
                    it.summary = if ch.is_empty() {
                        "A new NIRUX release (the installer and its integration)".into()
                    } else {
                        format!(
                            "A new NIRUX release: {}",
                            crate::model::plural(
                                ch.len(),
                                "component changes",
                                "components change"
                            )
                        )
                    };
                    ch
                }
                None => {
                    it.summary = "A new NIRUX release".into();
                    Vec::new()
                }
            };
            it.details.push(
                "Helium, LocalSend and OpenCode follow their upstream releases with it".into(),
            );
            d.updates.push(it);
        }
    }
    if !info.pending.is_empty() {
        let mut it = Item::new(Source::Nirux, "nirux-pending");
        it.title = "NIRUX: finish the nightly update".into();
        it.summary = format!(
            "{} the nightly update could not make without your password",
            crate::model::plural(info.pending.len(), "system change", "system changes")
        );
        it.candidate = info.installed.clone();
        it.installed = info.installed.clone();
        it.details = info.pending.clone();
        d.updates.push(it);
    }

    // The extras.
    let manual = sys
        .read(&state.join("current/manual/12-extras.md"))
        .map(|t| catalog::parse_manual(&t))
        .filter(|v| !v.is_empty());
    let described = manual.unwrap_or_else(catalog::builtin);
    let future: Vec<(String, String, String)> = newer
        .as_ref()
        .and_then(|v| sys.read(&cache.join(format!("extras-{v}.txt"))))
        .map(|t| catalog::parse_extras_table(&format!("extras_table() {{\n{t}\nEOF\n")))
        .unwrap_or_default();
    let listed = if info.present {
        match sys.run(&["nirux", "extras", "list"], Duration::from_secs(40)) {
            Some(o) if o.ok => Some(catalog::parse_list(&o.stdout)),
            _ => {
                d.message = "nirux extras list did not answer".into();
                None
            }
        }
    } else {
        None
    };
    let describe = |it: &mut Item| {
        if let Some(e) = described.iter().find(|e| e.name == it.name) {
            it.summary = e.description.clone();
            it.status = e.status.clone();
        } else {
            it.summary = "A NIRUX extra".into();
        }
        it.title = it.name.to_uppercase();
        it.repo = Some(it.name.clone());
    };
    match listed {
        Some(list) => {
            for l in list {
                let mut it = Item::new(Source::Extra, &l.name);
                describe(&mut it);
                it.installed = l.installed.clone();
                it.candidate = Some(l.pinned.clone());
                if !l.selected && l.installed.is_some() {
                    it.tags.push(Tag::NotSelected);
                }
                // The pin of the newer NIRUX release, when it moves.
                let next = future
                    .iter()
                    .find(|(n, _, _)| *n == l.name)
                    .map(|(_, _, v)| v.clone())
                    .filter(|v| version::older(&l.pinned, v));
                if let Some(inst) = &l.installed {
                    let mut up = it.clone();
                    up.candidate = match (&next, inst == &l.pinned) {
                        (Some(v), _) => {
                            if let Some(n) = &newer {
                                up.tags.push(Tag::WithNirux(n.clone()));
                            }
                            Some(v.clone())
                        }
                        (None, false) => Some(l.pinned.clone()),
                        (None, true) => None,
                    };
                    let mut shown = it.clone();
                    shown.candidate = up.candidate.clone();
                    shown.tags = up.tags.clone();
                    d.installed.push(shown);
                    if up.candidate.is_some() {
                        d.updates.push(up);
                    }
                }
                d.catalog.push(it);
            }
        }
        None => {
            for e in &described {
                let mut it = Item::new(Source::Extra, &e.name);
                describe(&mut it);
                if !e.pinned.is_empty() {
                    it.candidate = Some(e.pinned.clone());
                }
                if !info.present {
                    it.tags.push(Tag::NeedsNirux);
                }
                d.catalog.push(it);
            }
        }
    }
    if !info.present {
        d.notes.push(format!(
            "NIRUX is not installed here: the extras need it ({REPO_URL})"
        ));
    }
    if d.message.is_empty() {
        d.message = if info.present {
            "nirux extras list".into()
        } else {
            "nirux is not installed".into()
        };
    }
    d.nirux = Some(info);
    d
}

/// Ask GitHub for the newest NIRUX release and, when it is newer than
/// `installed`, fetch its manifest and its extras pins into `cache`.
/// Returns a line for the log.
pub fn fetch_latest(
    sys: &dyn Sys,
    cache: &Path,
    installed: Option<&str>,
) -> Result<String, String> {
    let url = format!("{API}/nirux/releases/latest");
    let body = curl(sys, &url, true).ok_or("GitHub did not answer")?;
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|_| "GitHub sent no release".to_string())?;
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .map(|t| t.trim_start_matches('v').to_string())
        .filter(|t| version::valid(t))
        .ok_or("no tag in the latest release")?;
    let _ = std::fs::create_dir_all(cache);
    let _ = paths::write_atomic(
        &cache.join("latest.json"),
        serde_json::json!({"version": tag, "checked": now()})
            .to_string()
            .as_bytes(),
    );
    if installed.is_some_and(|i| !version::older(i, &tag)) {
        return Ok(format!("NIRUX {tag} is the newest release"));
    }
    let mf = cache.join(format!("manifest-{tag}"));
    if !mf.exists() {
        if let Some(m) = curl(
            sys,
            &format!("{REPO_URL}/releases/download/v{tag}/manifest"),
            false,
        ) {
            if parse_manifest(&m).0.as_deref() == Some(tag.as_str()) {
                let _ = paths::write_atomic(&mf, m.as_bytes());
            }
        }
    }
    let ef = cache.join(format!("extras-{tag}.txt"));
    if !ef.exists() {
        let raw =
            format!("https://raw.githubusercontent.com/nirucon/nirux/v{tag}/src/32-extras.sh");
        if let Some(src) = curl(sys, &raw, false) {
            let rows: Vec<String> = catalog::parse_extras_table(&src)
                .into_iter()
                .map(|(n, r, v)| format!("{n} {r} {v} {}", "0".repeat(64)))
                .collect();
            if !rows.is_empty() {
                let _ = paths::write_atomic(&ef, rows.join("\n").as_bytes());
            }
        }
    }
    Ok(format!("NIRUX {tag} is out"))
}

/// GET a URL with curl (no root, a time limit, GitHub's JSON when asked).
pub fn curl(sys: &dyn Sys, url: &str, json: bool) -> Option<String> {
    let mut argv = vec!["curl", "-fsSL", "--max-time", "12", "--retry", "1"];
    if json {
        argv.extend(["-H", "Accept: application/vnd.github+json"]);
    }
    argv.push(url);
    let o = sys.run(&argv, Duration::from_secs(30))?;
    (o.ok && !o.stdout.trim().is_empty()).then_some(o.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{FakeSys, Output};

    const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/nirux");

    fn home(p: &str) -> String {
        paths::home().join(p).to_string_lossy().into_owned()
    }

    fn base() -> FakeSys {
        let manifest = std::fs::read_to_string(format!("{FIX}/manifest")).unwrap();
        let manual = std::fs::read_to_string(format!("{FIX}/12-extras.md")).unwrap();
        FakeSys::new()
            .program("nirux")
            .file(&home(".local/share/nirux/current/manifest"), &manifest)
            .file(&home(".local/share/nirux/current/manual/12-extras.md"), &manual)
            .link(
                &home(".local/share/nirux/previous"),
                &home(".local/share/nirux/generations/0.12.392-Ab12Cd"),
            )
            .cmd(
                "nirux extras list",
                Output::ok("NAME         PINNED    INSTALLED    SELECTED\nnirunote     1.0.0     1.0.0        yes\nnirusys      0.1.0     0.0.9        yes\nniruamp      0.7.1     0.7.0        no\nnplay        2.0.2     -            no\n"),
            )
    }

    #[test]
    fn current_release_and_extras() {
        let s = base();
        let d = check(&s, Path::new("/cache"));
        let n = d.nirux.clone().unwrap();
        assert_eq!(n.installed.as_deref(), Some("0.12.393"));
        assert_eq!(n.previous.as_deref(), Some("0.12.392"));
        assert_eq!(n.components.len(), 22);
        // nirusys is behind its pin and selected; niruamp is behind but
        // not selected (nirux extras update leaves it).
        let ups: Vec<&str> = d.updates.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(ups, ["nirusys", "niruamp"]);
        assert!(d.updates[0].actionable());
        assert!(!d.updates[1].actionable());
        assert_eq!(d.catalog.len(), 4);
        assert_eq!(d.catalog[0].summary, "Minimal Markdown editor and viewer");
        assert_eq!(d.catalog[0].status, "beta");
        // The suite, its 22 components and three installed extras.
        assert_eq!(d.installed.len(), 1 + 22 + 3);
    }

    #[test]
    fn a_newer_release_with_its_manifest_and_pins() {
        let mut manifest = std::fs::read_to_string(format!("{FIX}/manifest")).unwrap();
        manifest = manifest
            .replace("suite 0.12.393", "suite 0.12.394")
            .replace("niruwm 0.37.19", "niruwm 0.37.20");
        let s = base()
            .file(
                "/cache/latest.json",
                "{\"version\":\"0.12.394\",\"checked\":1}",
            )
            .file(&home(".cache/nirubar/nirux-update"), "0.12.390\n")
            .file("/cache/manifest-0.12.394", &manifest)
            .file(
                "/cache/extras-0.12.394.txt",
                &format!("nirunote nirunote 1.1.0 {}", "0".repeat(64)),
            )
            .file(
                &home(".local/share/nirux/pending-system"),
                "update /etc/sudoers.d/nirux\n",
            );
        let d = check(&s, Path::new("/cache"));
        let suite = d.updates.iter().find(|i| i.name == "nirux").unwrap();
        assert_eq!(suite.version_line(), "0.12.393 -> 0.12.394");
        assert_eq!(suite.details[0], "niruwm 0.37.19 -> 0.37.20");
        let note = d.updates.iter().find(|i| i.name == "nirunote").unwrap();
        assert_eq!(note.candidate.as_deref(), Some("1.1.0"));
        assert!(note.has(&Tag::WithNirux("0.12.394".into())));
        let pend = d
            .updates
            .iter()
            .find(|i| i.name == "nirux-pending")
            .unwrap();
        assert_eq!(pend.details, ["update /etc/sudoers.d/nirux"]);
    }

    #[test]
    fn without_nirux_the_catalogue_still_shows() {
        let d = check(&FakeSys::new(), Path::new("/cache"));
        assert!(d.updates.is_empty());
        assert!(d.catalog.len() >= 18);
        assert!(d.catalog.iter().all(|i| i.has(&Tag::NeedsNirux)));
        assert!(d.notes[0].starts_with("NIRUX is not installed"));
    }

    #[test]
    fn nightly_update_state() {
        let s = FakeSys::new()
            .file(
                "/etc/nirux/autoupdate.conf",
                "enabled=yes\nuser=me\nwindow=02:00-04:00\n",
            )
            .file(
                "/var/lib/nirux/autoupdate/latest",
                "NIRUX nightly update: host · 2026-11-28 03:12 · updated · OK\nmore\n",
            )
            .file(
                "/var/lib/nirux/autoupdate/report-20261127-031000.txt",
                "NIRUX nightly update: host · 2026-11-27 03:10 · nothing new · OK\n",
            )
            .file(
                "/var/lib/nirux/autoupdate/report-20261128-031200.txt",
                "NIRUX nightly update: host · 2026-11-28 03:12 · updated · 1 warning\n",
            );
        let a = autoupdate(&s).unwrap();
        assert!(a.enabled);
        assert_eq!(a.window, "02:00-04:00");
        assert!(a.last_ok);
        let r = reports(&s);
        assert_eq!(r.len(), 2);
        assert!(r[0].0.contains("20261128"));
        assert!(autoupdate(&FakeSys::new()).is_none());
    }

    #[test]
    fn latest_from_github() {
        let dir = std::env::temp_dir().join(format!("nirustore-latest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let manifest = std::fs::read_to_string(format!("{FIX}/manifest"))
            .unwrap()
            .replace("suite 0.12.393", "suite 0.12.394");
        let extras = std::fs::read_to_string(format!("{FIX}/32-extras.sh")).unwrap();
        let s = FakeSys::new()
            .cmd(
                "curl -fsSL --max-time 12 --retry 1 -H Accept: application/vnd.github+json https://api.github.com/repos/nirucon/nirux/releases/latest",
                Output::ok("{\"tag_name\":\"v0.12.394\",\"body\":\"x\"}"),
            )
            .cmd(
                "curl -fsSL --max-time 12 --retry 1 https://github.com/nirucon/nirux/releases/download/v0.12.394/manifest",
                Output::ok(&manifest),
            )
            .cmd(
                "curl -fsSL --max-time 12 --retry 1 https://raw.githubusercontent.com/nirucon/nirux/v0.12.394/src/32-extras.sh",
                Output::ok(&extras),
            );
        let r = fetch_latest(&s, &dir, Some("0.12.393")).unwrap();
        assert_eq!(r, "NIRUX 0.12.394 is out");
        assert!(dir.join("manifest-0.12.394").exists());
        let t = std::fs::read_to_string(dir.join("extras-0.12.394.txt")).unwrap();
        assert_eq!(t.lines().count(), 18);
        // What fetch_latest wrote, read without this machine's own caches.
        let latest = std::fs::read_to_string(dir.join("latest.json")).unwrap();
        let only_this = FakeSys::new().file(dir.join("latest.json").to_str().unwrap(), &latest);
        assert_eq!(cached_latest(&only_this, &dir).as_deref(), Some("0.12.394"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
