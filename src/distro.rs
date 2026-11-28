//! The three distributions NIRUX supports, as NIRUX itself tells them
//! apart (`distro` in nirux's `src/00-core.sh`): Debian and Ubuntu (apt),
//! Arch (pacman) and Void (xbps). Everything here only reads: the update
//! lists come from commands that need no root (`apt list --upgradable`,
//! `checkupdates` with a private database, `xbps-install -Mun`), and the
//! installs go through `crate::plan`.
use crate::model::{Distro, Item, PartData, Source, Tag};
use crate::paths;
use crate::sys::Sys;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

const QUICK: Duration = Duration::from_secs(20);
/// `checkupdates` and `xbps-install -M` download the package database.
const NET: Duration = Duration::from_secs(90);

/// The distribution and its name for people ("Ubuntu 24.04.3 LTS").
/// `NIRUSTORE_DISTRO` overrides the detection (tests, demos).
pub fn detect(sys: &dyn Sys) -> (Distro, String) {
    let release = sys
        .read(&paths::system("/etc/os-release"))
        .unwrap_or_default();
    let field = |k: &str| {
        release.lines().find_map(|l| {
            l.strip_prefix(&format!("{k}="))
                .map(|v| v.trim().trim_matches('"').to_string())
        })
    };
    let pretty = field("PRETTY_NAME").or_else(|| field("NAME"));
    if let Some(d) = sys.env("NIRUSTORE_DISTRO") {
        let d = match d.as_str() {
            "arch" => Distro::Arch,
            "void" => Distro::Void,
            "debian" | "ubuntu" => Distro::Debian,
            _ => Distro::Unknown,
        };
        let name = match d {
            Distro::Arch => "Arch Linux",
            Distro::Void => "Void Linux",
            Distro::Debian => "Debian GNU/Linux",
            Distro::Unknown => "Unknown",
        };
        return (d, name.to_string());
    }
    let id = field("ID").unwrap_or_default();
    let like = format!(" {} ", field("ID_LIKE").unwrap_or_default());
    let d = match id.as_str() {
        "void" => Distro::Void,
        "arch" | "endeavouros" | "manjaro" | "cachyos" | "omarchy" => Distro::Arch,
        "debian" | "ubuntu" | "linuxmint" | "pop" => Distro::Debian,
        _ if like.contains(" arch ") => Distro::Arch,
        _ if like.contains(" debian ") || like.contains(" ubuntu ") => Distro::Debian,
        _ if sys.exists(&paths::system("/etc/void-release")) => Distro::Void,
        _ if sys.exists(&paths::system("/etc/arch-release")) => Distro::Arch,
        _ if sys.exists(&paths::system("/etc/debian_version")) => Distro::Debian,
        _ => Distro::Unknown,
    };
    let name = pretty.unwrap_or_else(|| {
        match d {
            Distro::Debian => "Debian",
            Distro::Arch => "Arch Linux",
            Distro::Void => "Void Linux",
            Distro::Unknown => "Unknown system",
        }
        .to_string()
    });
    (d, name)
}

/// A package whose update needs a restart.
pub fn is_kernel(d: Distro, name: &str) -> bool {
    match d {
        Distro::Debian => {
            name.starts_with("linux-image-")
                || name.starts_with("linux-signed-image")
                || name.starts_with("linux-generic")
        }
        Distro::Arch => matches!(
            name,
            "linux" | "linux-lts" | "linux-zen" | "linux-hardened" | "linux-rt" | "linux-rt-lts"
        ),
        Distro::Void => {
            name == "linux"
                || name == "linux-lts"
                || name == "linux-mainline"
                || (name.starts_with("linux")
                    && name[5..].chars().all(|c| c.is_ascii_digit() || c == '.')
                    && name.len() > 5)
        }
        Distro::Unknown => false,
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn args(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

// ── Debian and Ubuntu ────────────────────────────────────────────────────

/// `apt list --upgradable`:
/// `name/pocket new arch [upgradable from: old]`.
pub fn parse_apt_upgradable(text: &str) -> Vec<Item> {
    // The native architecture is the most common one listed ("all" aside);
    // a foreign one (i386 next to amd64 for Wine and Steam) is named
    // `name:arch`, as apt itself does, so the same package is not listed
    // twice and the plan updates the right one.
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for line in text.lines() {
        if let Some((head, _)) = line.split_once("[upgradable from: ") {
            if let Some(a) = head.split_whitespace().nth(2).filter(|a| *a != "all") {
                match counts.iter_mut().find(|c| c.0 == a) {
                    Some(c) => c.1 += 1,
                    None => counts.push((a, 1)),
                }
            }
        }
    }
    let native = counts.iter().max_by_key(|c| c.1).map(|c| c.0).unwrap_or("");
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.split_once("[upgradable from: ") else {
            continue;
        };
        let old = rest.1.trim_end().trim_end_matches(']').to_string();
        let mut w = rest.0.split_whitespace();
        let (Some(np), Some(new)) = (w.next(), w.next()) else {
            continue;
        };
        let (name, pocket) = np.split_once('/').unwrap_or((np, ""));
        let arch = w.next().unwrap_or("");
        let name = if arch.is_empty() || arch == "all" || arch == native {
            name.to_string()
        } else {
            format!("{name}:{arch}")
        };
        let mut it = Item::new(Source::System, &name);
        it.installed = Some(old);
        it.candidate = Some(new.to_string());
        it.origin = pocket.split(',').next().unwrap_or("").to_string();
        if pocket.split(',').any(|p| p.ends_with("-security")) {
            it.tags.push(Tag::Security);
        }
        out.push(it);
    }
    out
}

/// What `apt-get -s dist-upgrade` says it would do: the upgrades deferred by
/// phasing, the ones kept back, and the new packages pulled in.
#[derive(Debug, Default, PartialEq)]
pub struct AptPlan {
    pub phased: Vec<String>,
    pub kept: Vec<String>,
    pub new: Vec<String>,
}

pub fn parse_apt_simulation(text: &str) -> AptPlan {
    let mut p = AptPlan::default();
    let mut list: Option<usize> = None;
    for line in text.lines() {
        if line.starts_with("The following upgrades have been deferred due to phasing") {
            list = Some(0);
            continue;
        }
        if line.starts_with("The following packages have been kept back") {
            list = Some(1);
            continue;
        }
        if line.starts_with(' ') {
            if let Some(l) = list {
                let names = line.split_whitespace().map(str::to_string);
                if l == 0 {
                    p.phased.extend(names);
                } else {
                    p.kept.extend(names);
                }
            }
            continue;
        }
        list = None;
        // "Inst name (new ...)" without "[old]" is a new package.
        if let Some(rest) = line.strip_prefix("Inst ") {
            let mut w = rest.split_whitespace();
            let name = w.next().unwrap_or_default();
            if w.next().is_some_and(|x| x.starts_with('(')) {
                p.new.push(name.to_string());
            }
        }
    }
    p
}

/// `apt-get --print-uris -qq dist-upgrade`: `'URL' name_ver_arch.deb SIZE
/// MD5Sum:..` -> name -> bytes. Packages already downloaded are not listed.
pub fn parse_apt_uris(text: &str) -> HashMap<String, u64> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() < 3 || !w[0].starts_with('\'') {
            continue;
        }
        let name = w[1].split('_').next().unwrap_or_default();
        if let Ok(n) = w[2].parse::<u64>() {
            *out.entry(name.to_string()).or_insert(0) += n;
        }
    }
    out
}

/// `NAME<TAB>SUMMARY` lines.
pub fn parse_tabbed_summaries(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (n, s) = l.split_once('\t')?;
            Some((n.trim().to_string(), s.trim().to_string()))
        })
        .collect()
}

/// `dpkg-query -W -f '${db:Status-Abbrev}\t${Package}\t${Version}\t${Installed-Size}\t${binary:Summary}\n'`,
/// installed packages only, those in `only` when given.
pub fn parse_dpkg_installed(text: &str, only: Option<&HashSet<String>>) -> Vec<Item> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 5 || !f[0].starts_with("ii") {
            continue;
        }
        let name = f[1].split(':').next().unwrap_or(f[1]);
        if only.is_some_and(|o| !o.contains(name)) {
            continue;
        }
        let mut it = Item::new(Source::System, name);
        it.installed = Some(f[2].to_string());
        it.size = f[3].trim().parse::<u64>().ok().map(|k| k * 1024);
        it.summary = f[4].to_string();
        out.push(it);
    }
    out
}

/// `apt-cache search`: `name - summary`.
pub fn parse_apt_search(text: &str) -> Vec<Item> {
    text.lines()
        .filter_map(|l| {
            let (n, s) = l.split_once(" - ")?;
            let mut it = Item::new(Source::System, n.trim());
            it.summary = s.trim().to_string();
            Some(it)
        })
        .collect()
}

fn debian_updates(sys: &dyn Sys) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    let Some(o) = sys.run(&["apt", "list", "--upgradable"], QUICK) else {
        d.message = "apt list --upgradable did not answer".into();
        return d;
    };
    let mut items = parse_apt_upgradable(&o.stdout);
    let sim = sys
        .run(
            &["apt-get", "-s", "-o", "Debug::NoLocking=1", "dist-upgrade"],
            QUICK,
        )
        .map(|o| parse_apt_simulation(&o.stdout))
        .unwrap_or_default();
    let sizes = sys
        .run(
            &[
                "apt-get",
                "--print-uris",
                "-qq",
                "-y",
                "-o",
                "Debug::NoLocking=1",
                "dist-upgrade",
            ],
            QUICK,
        )
        .map(|o| parse_apt_uris(&o.stdout))
        .unwrap_or_default();
    let names: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
    let summaries = if names.is_empty() {
        HashMap::new()
    } else {
        let mut argv = vec![
            "dpkg-query".to_string(),
            "-W".into(),
            "-f=${Package}\t${binary:Summary}\n".into(),
        ];
        argv.extend(names.iter().cloned());
        sys.run(&args(&argv), QUICK)
            .map(|o| parse_tabbed_summaries(&o.stdout))
            .unwrap_or_default()
    };
    for it in &mut items {
        if sim.phased.contains(&it.name) {
            it.tags.push(Tag::Phased);
        } else if sim.kept.contains(&it.name) {
            it.tags.push(Tag::Held);
        }
        if is_kernel(Distro::Debian, &it.name) {
            it.tags.push(Tag::Kernel);
        }
        it.size = sizes.get(&it.name).copied();
        if let Some(s) = summaries.get(&it.name) {
            it.summary = s.clone();
        }
    }
    let phased = items.iter().filter(|i| i.has(&Tag::Phased)).count();
    if phased > 0 {
        d.notes.push(format!(
            "{} phased: Ubuntu rolls {} out gradually, apt installs {} when this computer's turn comes",
            crate::model::plural(phased, "update is", "updates are"),
            if phased == 1 { "it" } else { "them" },
            if phased == 1 { "it" } else { "them" },
        ));
    }
    let kept = items.iter().filter(|i| i.has(&Tag::Held)).count();
    if kept > 0 {
        d.notes.push(format!(
            "{} kept back by apt (a full upgrade installs {})",
            crate::model::plural(kept, "package is", "packages are"),
            if kept == 1 { "it" } else { "them" }
        ));
    }
    if !sim.new.is_empty() {
        d.notes.push(format!(
            "The upgrade also installs {}: {}",
            crate::model::plural(sim.new.len(), "new package", "new packages"),
            sim.new.join(", ")
        ));
    }
    d.lists_age = lists_age(sys);
    d.reboot = reboot_debian(sys);
    d.updates = items;
    d.ok = true;
    d.message = "apt list --upgradable".into();
    d
}

/// How old apt's package lists are: the newest of apt's own stamps and the
/// lists folder.
fn lists_age(sys: &dyn Sys) -> Option<u64> {
    let newest = [
        "/var/lib/apt/periodic/update-success-stamp",
        "/var/lib/apt/periodic/update-stamp",
        "/var/lib/apt/lists",
    ]
    .iter()
    .filter_map(|p| sys.mtime(&paths::system(p)))
    .max()?;
    std::time::SystemTime::now()
        .duration_since(newest)
        .ok()
        .map(|d| d.as_secs())
}

fn reboot_debian(sys: &dyn Sys) -> Option<String> {
    let flag = paths::system("/var/run/reboot-required");
    if !sys.exists(&flag) {
        return None;
    }
    let pkgs: Vec<String> = sys
        .read(&paths::system("/var/run/reboot-required.pkgs"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    Some(if pkgs.is_empty() {
        "A restart is needed to finish an earlier update".into()
    } else {
        format!(
            "A restart is needed to finish an earlier update ({})",
            pkgs.join(", ")
        )
    })
}

/// The kernel that runs was replaced (Arch, Void): its modules are gone.
fn reboot_modules(sys: &dyn Sys) -> Option<String> {
    let rel = sys.run(&["uname", "-r"], Duration::from_secs(2))?.stdout;
    let rel = rel.trim();
    if rel.is_empty() || !sys.exists(&paths::system("/usr/lib/modules")) {
        return None;
    }
    (!sys.exists(&paths::system(&format!("/usr/lib/modules/{rel}"))))
        .then(|| format!("The running kernel {rel} was replaced: restart to use the new one"))
}

fn debian_installed(sys: &dyn Sys) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    let manual: HashSet<String> = sys
        .run(&["apt-mark", "showmanual"], QUICK)
        .map(|o| o.stdout.lines().map(|l| l.trim().to_string()).collect())
        .unwrap_or_default();
    let Some(o) = sys.run(
        &[
            "dpkg-query",
            "-W",
            "-f=${db:Status-Abbrev}\t${Package}\t${Version}\t${Installed-Size}\t${binary:Summary}\n",
        ],
        QUICK,
    ) else {
        d.message = "dpkg-query did not answer".into();
        return d;
    };
    let only = (!manual.is_empty()).then_some(&manual);
    d.installed = parse_dpkg_installed(&o.stdout, only);
    d.ok = true;
    d.message = if manual.is_empty() {
        "dpkg-query".into()
    } else {
        "apt-mark showmanual".into()
    };
    d
}

// ── Arch ─────────────────────────────────────────────────────────────────

/// `checkupdates` / `pacman -Qu`: `name old -> new [ignored]`.
pub fn parse_pacman_updates(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() < 4 || w[2] != "->" {
            continue;
        }
        let mut it = Item::new(Source::System, w[0]);
        it.installed = Some(w[1].to_string());
        it.candidate = Some(w[3].to_string());
        if line.contains("[ignored]") {
            it.tags.push(Tag::Ignored);
        }
        if is_kernel(Distro::Arch, w[0]) {
            it.tags.push(Tag::Kernel);
        }
        out.push(it);
    }
    out
}

/// `pacman -Si` / `-Qi` records: `Key : Value`, a blank line between
/// packages. Continuation lines (long dependency lists) are skipped.
pub fn parse_pacman_records(text: &str) -> Vec<HashMap<String, String>> {
    let mut out = Vec::new();
    let mut cur: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if line.starts_with(' ') {
            continue;
        }
        if let Some((k, v)) = line.split_once(" : ").or_else(|| line.split_once(':')) {
            cur.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `pacman -Ss`: `repo/name version [installed]` and an indented summary.
pub fn parse_pacman_search(text: &str) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for line in text.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = out.last_mut() {
                if last.summary.is_empty() {
                    last.summary = line.trim().to_string();
                }
            }
            continue;
        }
        let mut w = line.split_whitespace();
        let (Some(rn), Some(ver)) = (w.next(), w.next()) else {
            continue;
        };
        let (repo, name) = rn.split_once('/').unwrap_or(("", rn));
        let mut it = Item::new(Source::System, name);
        it.origin = repo.to_string();
        it.candidate = Some(ver.to_string());
        if let Some(i) = line.find("[installed") {
            let inner = &line[i + 1..line[i..].find(']').map_or(line.len(), |e| i + e)];
            it.installed = Some(inner.strip_prefix("installed: ").unwrap_or(ver).to_string());
        }
        out.push(it);
    }
    out
}

fn arch_updates(sys: &dyn Sys, db: &Path) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    let dbs = db.to_string_lossy().into_owned();
    let (text, from) = if sys.has("checkupdates") {
        let env = format!("CHECKUPDATES_DB={dbs}");
        match sys.run(&["env", &env, "checkupdates", "--nocolor"], NET) {
            // 0: updates, 2: none, 1: the sync failed.
            Some(o) if o.ok || o.stderr.trim().is_empty() => (o.stdout, "checkupdates"),
            Some(o) => {
                d.message = format!("checkupdates failed: {}", o.stderr.trim());
                return d;
            }
            None => {
                d.message = "checkupdates did not answer".into();
                return d;
            }
        }
    } else {
        match sys.run(&["pacman", "-Qu"], QUICK) {
            Some(o) => (
                o.stdout,
                "pacman -Qu (install pacman-contrib for fresh answers)",
            ),
            None => {
                d.message = "pacman -Qu did not answer".into();
                return d;
            }
        }
    };
    let mut items = parse_pacman_updates(&text);
    if !items.is_empty() {
        let mut argv: Vec<String> = vec!["pacman".into(), "-Si".into()];
        if from == "checkupdates" {
            argv.push("--dbpath".into());
            argv.push(dbs.clone());
        }
        argv.extend(items.iter().map(|i| i.name.clone()));
        let recs = sys
            .run(&args(&argv), QUICK)
            .map(|o| parse_pacman_records(&o.stdout))
            .unwrap_or_default();
        for it in &mut items {
            if let Some(r) = recs.iter().find(|r| r.get("Name") == Some(&it.name)) {
                it.summary = r.get("Description").cloned().unwrap_or_default();
                it.origin = r.get("Repository").cloned().unwrap_or_default();
                it.size = r
                    .get("Download Size")
                    .and_then(|s| crate::version::parse_size(s));
            }
        }
    }
    d.notes.push(
        "Arch updates every package together (pacman -Syu); partial upgrades are not supported"
            .into(),
    );
    d.reboot = reboot_modules(sys);
    d.updates = items;
    d.ok = true;
    d.message = from.into();
    d
}

fn arch_installed(sys: &dyn Sys) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    let Some(o) = sys.run(&["pacman", "-Qei"], QUICK) else {
        d.message = "pacman -Qei did not answer".into();
        return d;
    };
    d.installed = parse_pacman_records(&o.stdout)
        .into_iter()
        .filter_map(|r| {
            let mut it = Item::new(Source::System, r.get("Name")?);
            it.installed = r.get("Version").cloned();
            it.summary = r.get("Description").cloned().unwrap_or_default();
            it.size = r
                .get("Installed Size")
                .and_then(|s| crate::version::parse_size(s));
            Some(it)
        })
        .collect();
    d.ok = true;
    d.message = "pacman -Qe".into();
    d
}

// ── Void ─────────────────────────────────────────────────────────────────

/// `mpv-0.39.0_1` -> (`mpv`, `0.39.0_1`).
pub fn split_pkgver(s: &str) -> (String, String) {
    match s.rfind('-') {
        Some(i) if i > 0 => (s[..i].to_string(), s[i + 1..].to_string()),
        _ => (s.to_string(), String::new()),
    }
}

/// `xbps-query -l`: `ii pkgver summary` -> name -> (version, summary).
pub fn parse_xbps_list(text: &str) -> HashMap<String, (String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (state, rest) = l.split_once(' ')?;
            if state != "ii" {
                return None;
            }
            let rest = rest.trim_start();
            let (pv, summary) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let (n, v) = split_pkgver(pv);
            Some((n, (v, summary.trim().to_string())))
        })
        .collect()
}

/// `xbps-install -Mun`: `pkgver action arch repository installed-size
/// download-size`.
pub fn parse_xbps_dry(text: &str, installed: &HashMap<String, (String, String)>) -> Vec<Item> {
    let mut out = Vec::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() < 4 || w[1] != "update" {
            continue;
        }
        let (name, ver) = split_pkgver(w[0]);
        let mut it = Item::new(Source::System, &name);
        it.candidate = Some(ver);
        if let Some((v, s)) = installed.get(&name) {
            it.installed = Some(v.clone());
            it.summary = s.clone();
        }
        it.origin = w[3].rsplit('/').next().unwrap_or(w[3]).to_string();
        it.size = w.get(5).and_then(|s| s.parse().ok());
        if is_kernel(Distro::Void, &name) {
            it.tags.push(Tag::Kernel);
        }
        out.push(it);
    }
    out
}

/// `xbps-query -Rs`: `[*] pkgver summary` (`[*]` installed, `[-]` not).
pub fn parse_xbps_search(text: &str) -> Vec<Item> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let inst = l.starts_with("[*]");
            let rest = l.get(3..)?.trim_start();
            let (pv, summary) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let (n, v) = split_pkgver(pv);
            let mut it = Item::new(Source::System, &n);
            it.summary = summary.trim().to_string();
            it.candidate = Some(v.clone());
            if inst {
                it.installed = Some(v);
            }
            Some(it)
        })
        .collect()
}

fn void_updates(sys: &dyn Sys) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    let installed = sys
        .run(&["xbps-query", "-l"], QUICK)
        .map(|o| parse_xbps_list(&o.stdout))
        .unwrap_or_default();
    let (o, from) = match sys.run(&["xbps-install", "-Mun"], NET) {
        Some(o) if o.ok || o.stderr.trim().is_empty() => (o, "xbps-install -Mun"),
        _ => match sys.run(&["xbps-install", "-un"], QUICK) {
            Some(o) => (o, "xbps-install -un"),
            None => {
                d.message = "xbps-install -un did not answer".into();
                return d;
            }
        },
    };
    d.updates = parse_xbps_dry(&o.stdout, &installed);
    d.reboot = reboot_modules(sys);
    d.ok = true;
    d.message = from.into();
    d
}

fn void_installed(sys: &dyn Sys) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    let Some(all) = sys.run(&["xbps-query", "-l"], QUICK) else {
        d.message = "xbps-query -l did not answer".into();
        return d;
    };
    let all = parse_xbps_list(&all.stdout);
    let manual: Vec<String> = sys
        .run(&["xbps-query", "-m"], QUICK)
        .map(|o| {
            o.stdout
                .lines()
                .map(|l| split_pkgver(l.trim()).0)
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut names: Vec<&String> = if manual.is_empty() {
        all.keys().collect()
    } else {
        manual.iter().collect()
    };
    names.sort();
    d.installed = names
        .into_iter()
        .map(|n| {
            let mut it = Item::new(Source::System, n);
            if let Some((v, s)) = all.get(n) {
                it.installed = Some(v.clone());
                it.summary = s.clone();
            }
            it
        })
        .collect();
    d.ok = true;
    d.message = "xbps-query -m".into();
    d
}

// ── For every distribution ───────────────────────────────────────────────

/// The distro's package updates. `db` is a private pacman database for
/// `checkupdates` (Arch only).
pub fn check_updates(sys: &dyn Sys, d: Distro, db: &Path) -> PartData {
    match d {
        Distro::Debian => debian_updates(sys),
        Distro::Arch => arch_updates(sys, db),
        Distro::Void => void_updates(sys),
        Distro::Unknown => PartData {
            checked: now(),
            message: "no supported package manager (NIRUX supports Debian, Ubuntu, Arch and Void)"
                .into(),
            ..Default::default()
        },
    }
}

/// The packages installed on purpose (not as dependencies).
pub fn check_installed(sys: &dyn Sys, d: Distro) -> PartData {
    match d {
        Distro::Debian => debian_installed(sys),
        Distro::Arch => arch_installed(sys),
        Distro::Void => void_installed(sys),
        Distro::Unknown => PartData {
            checked: now(),
            ..Default::default()
        },
    }
}

/// The words of a search, safe to hand to a package manager's pattern.
pub fn search_words(q: &str) -> Vec<String> {
    q.split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
                .collect::<String>()
                .trim_start_matches('-')
                .to_ascii_lowercase()
        })
        .filter(|w| w.len() >= 2)
        .take(4)
        .collect()
}

/// Search the distro's repositories (read-only, no root).
pub fn search(sys: &dyn Sys, d: Distro, query: &str) -> Vec<Item> {
    let words = search_words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let mut out = match d {
        Distro::Debian => {
            let mut argv = vec!["apt-cache".to_string(), "search".into()];
            argv.extend(words.iter().cloned());
            let mut found = sys
                .run(&args(&argv), QUICK)
                .map(|o| parse_apt_search(&o.stdout))
                .unwrap_or_default();
            crate::fuzzy::rank(&mut found, query, 120);
            // Which of them are installed, and at which version.
            if !found.is_empty() {
                let mut q = vec![
                    "dpkg-query".to_string(),
                    "-W".into(),
                    "-f=${db:Status-Abbrev}\t${Package}\t${Version}\n".into(),
                ];
                q.extend(found.iter().map(|i| i.name.clone()));
                if let Some(o) = sys.run(&args(&q), QUICK) {
                    for l in o.stdout.lines() {
                        let f: Vec<&str> = l.split('\t').collect();
                        if f.len() == 3 && f[0].starts_with("ii") {
                            if let Some(it) = found.iter_mut().find(|i| i.name == f[1]) {
                                it.installed = Some(f[2].to_string());
                            }
                        }
                    }
                }
            }
            return found;
        }
        Distro::Arch => {
            let mut argv = vec!["pacman".to_string(), "-Ss".into()];
            argv.extend(words.iter().cloned());
            sys.run(&args(&argv), QUICK)
                .map(|o| parse_pacman_search(&o.stdout))
                .unwrap_or_default()
        }
        Distro::Void => {
            let found = sys
                .run(&["xbps-query", "-Rs", &words[0]], QUICK)
                .map(|o| parse_xbps_search(&o.stdout))
                .unwrap_or_default();
            found
                .into_iter()
                .filter(|i| {
                    let hay = format!("{} {}", i.name, i.summary).to_ascii_lowercase();
                    words.iter().all(|w| hay.contains(w.as_str()))
                })
                .collect()
        }
        Distro::Unknown => Vec::new(),
    };
    crate::fuzzy::rank(&mut out, query, 120);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{FakeSys, Output};

    const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

    fn fix(p: &str) -> String {
        std::fs::read_to_string(format!("{FIX}/{p}")).unwrap()
    }

    #[test]
    fn detects_the_three_families() {
        let s = FakeSys::new().file(
            "/etc/os-release",
            "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nPRETTY_NAME=\"Ubuntu 24.04.3 LTS\"\n",
        );
        assert_eq!(detect(&s), (Distro::Debian, "Ubuntu 24.04.3 LTS".into()));
        let s = FakeSys::new().file("/etc/os-release", "ID=endeavouros\nID_LIKE=arch\n");
        assert_eq!(detect(&s).0, Distro::Arch);
        let s = FakeSys::new().file("/etc/os-release", "ID=\"void\"\n");
        assert_eq!(detect(&s).0, Distro::Void);
        let s = FakeSys::new().var("NIRUSTORE_DISTRO", "arch");
        assert_eq!(detect(&s).0, Distro::Arch);
        assert_eq!(detect(&FakeSys::new()).0, Distro::Unknown);
    }

    #[test]
    fn kernels() {
        assert!(is_kernel(Distro::Debian, "linux-image-6.8.0-149-generic"));
        assert!(is_kernel(Distro::Debian, "linux-generic"));
        assert!(!is_kernel(Distro::Debian, "linux-firmware"));
        assert!(is_kernel(Distro::Arch, "linux-lts"));
        assert!(!is_kernel(Distro::Arch, "linux-firmware"));
        assert!(is_kernel(Distro::Void, "linux6.12"));
        assert!(!is_kernel(Distro::Void, "linux-firmware"));
    }

    /// Recorded on Ubuntu 24.04 (yggdrasil), read-only, with one
    /// third-party package renamed to example-tool.
    #[test]
    fn debian_recorded_outputs() {
        let s = FakeSys::new()
            .cmd(
                "apt list --upgradable",
                Output::ok(&fix("debian/apt-list-upgradable.txt")),
            )
            .cmd(
                "apt-get -s -o Debug::NoLocking=1 dist-upgrade",
                Output::ok(&fix("debian/apt-get-s-dist-upgrade.txt")),
            )
            .cmd(
                "apt-get --print-uris -qq -y -o Debug::NoLocking=1 dist-upgrade",
                Output::ok(&fix("debian/apt-print-uris.txt")),
            )
            .file(
                "/var/run/reboot-required",
                "*** System restart required ***\n",
            )
            .file(
                "/var/run/reboot-required.pkgs",
                "linux-image-6.8.0-149-generic\nlinux-base\n",
            );
        let d = check_updates(&s, Distro::Debian, Path::new("/x"));
        assert!(d.ok);
        assert_eq!(d.updates.len(), 16);
        let phased = d.updates.iter().filter(|i| i.has(&Tag::Phased)).count();
        assert_eq!(phased, 12);
        let actionable: Vec<&str> = d
            .updates
            .iter()
            .filter(|i| i.actionable())
            .map(|i| i.name.as_str())
            .collect();
        assert_eq!(
            actionable,
            [
                "example-tool",
                "distro-info",
                "libsqlite3-0",
                "python3-distro-info"
            ]
        );
        let tool = d.updates.iter().find(|i| i.name == "example-tool").unwrap();
        assert_eq!(tool.size, Some(4_594_772));
        assert_eq!(tool.installed.as_deref(), Some("0.0.36"));
        assert_eq!(tool.candidate.as_deref(), Some("0.0.38"));
        assert_eq!(tool.origin, "noble");
        assert!(d.notes[0].starts_with("12 updates are phased"));
        assert!(d.reboot.unwrap().contains("linux-image-6.8.0-149-generic"));
    }

    #[test]
    fn debian_security_and_new_packages() {
        let items = parse_apt_upgradable(
            "Listing...\nlibc6/noble-updates,noble-security 2.39-0ubuntu8.6 amd64 [upgradable from: 2.39-0ubuntu8.5]\n",
        );
        assert!(items[0].has(&Tag::Security));
        let p = parse_apt_simulation("The following packages have been kept back:\n  foo bar\n0 upgraded\nInst newdep (1.0 Ubuntu:24.04/noble [amd64])\nInst libc6 [2.39-0ubuntu8.5] (2.39-0ubuntu8.6 Ubuntu [amd64])\n");
        assert_eq!(p.kept, ["foo", "bar"]);
        assert_eq!(p.new, ["newdep"]);
    }

    #[test]
    fn debian_installed_and_search() {
        let s = FakeSys::new()
            .cmd(
                "apt-mark showmanual",
                Output::ok(&fix("debian/apt-mark-showmanual.txt")),
            )
            .cmd(
                "dpkg-query -W -f=${db:Status-Abbrev}\t${Package}\t${Version}\t${Installed-Size}\t${binary:Summary}\n",
                Output::ok(&fix("debian/dpkg-query.txt")),
            );
        let d = check_installed(&s, Distro::Debian);
        assert!(d.ok);
        let names: Vec<&str> = d.installed.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["acpid", "bash"]);
        assert_eq!(d.installed[0].size, Some(125 * 1024));
        let found = parse_apt_search(&fix("debian/apt-cache-search-mpv.txt"));
        assert!(found.len() > 10);
        assert!(found.iter().all(|i| !i.summary.is_empty()));
    }

    #[test]
    fn arch_outputs() {
        let s = FakeSys::new()
            .program("checkupdates")
            .cmd(
                "env CHECKUPDATES_DB=/c/db checkupdates --nocolor",
                Output::ok(&fix("arch/checkupdates.txt")),
            )
            .cmd(
                "pacman -Si --dbpath /c/db linux mesa vim",
                Output::ok(&fix("arch/pacman-Si.txt")),
            )
            .cmd("uname -r", Output::ok("6.12.1-arch1-1\n"))
            .file("/usr/lib/modules/6.12.2-arch1-1/vmlinuz", "");
        let d = check_updates(&s, Distro::Arch, Path::new("/c/db"));
        assert!(d.ok, "{}", d.message);
        assert_eq!(d.updates.len(), 3);
        let linux = &d.updates[0];
        assert!(linux.has(&Tag::Kernel));
        assert_eq!(linux.summary, "The Linux kernel and modules");
        assert_eq!(linux.size, Some(146_800_640));
        assert_eq!(linux.origin, "core");
        assert!(d.updates[2].has(&Tag::Ignored));
        // The running 6.12.1 lost its modules: restart.
        assert!(d.reboot.unwrap().contains("6.12.1-arch1-1"));
        let found = parse_pacman_search(&fix("arch/pacman-Ss.txt"));
        assert_eq!(found[0].name, "mpv");
        assert_eq!(found[0].installed.as_deref(), Some("1:0.38.0-1"));
        assert_eq!(
            found[0].summary,
            "a free, open source, and cross-platform media player"
        );
        assert_eq!(found[1].installed, None);
        let recs = parse_pacman_records(&fix("arch/pacman-Qei.txt"));
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[1].get("Name").map(String::as_str), Some("vim"));
    }

    #[test]
    fn void_outputs() {
        let s = FakeSys::new()
            .cmd("xbps-query -l", Output::ok(&fix("void/xbps-query-l.txt")))
            .cmd(
                "xbps-install -Mun",
                Output::ok(&fix("void/xbps-install-Mun.txt")),
            )
            .cmd("xbps-query -m", Output::ok("mpv-0.38.0_1\nvim-9.1.0_1\n"))
            .cmd("uname -r", Output::ok("6.12.1_1\n"))
            .file("/usr/lib/modules/6.12.1_1/modules.dep", "");
        let d = check_updates(&s, Distro::Void, Path::new("/x"));
        assert!(d.ok);
        assert_eq!(d.updates.len(), 2);
        assert_eq!(d.updates[0].name, "linux6.12");
        assert!(d.updates[0].has(&Tag::Kernel));
        assert_eq!(d.updates[0].installed.as_deref(), Some("6.12.1_1"));
        assert_eq!(d.updates[0].size, Some(120_000_000));
        assert_eq!(
            d.updates[1].summary,
            "Video player based on MPlayer/mplayer2"
        );
        assert_eq!(d.reboot, None);
        let i = check_installed(&s, Distro::Void);
        assert_eq!(i.installed.len(), 2);
        assert_eq!(i.installed[1].installed.as_deref(), Some("9.1.0_1"));
        let found = parse_xbps_search(&fix("void/xbps-query-Rs.txt"));
        assert_eq!(found[0].name, "mpv");
        assert!(found[0].installed.is_some());
        assert!(found[1].installed.is_none());
        assert_eq!(
            split_pkgver("font-awesome6-6.5.1_1"),
            ("font-awesome6".into(), "6.5.1_1".into())
        );
    }

    #[test]
    fn search_words_are_safe() {
        assert_eq!(
            search_words("Video  player; rm -rf"),
            ["video", "player", "rm", "rf"]
        );
        assert!(search_words("a").is_empty());
    }

    #[test]
    fn foreign_architectures_are_named_apart() {
        let items = parse_apt_upgradable(
            "Listing...\nlibzstd1/stable-security 1.5.7+dfsg-1+deb13u1 amd64 [upgradable from: 1.5.7+dfsg-1]\nlibzstd1/stable-security 1.5.7+dfsg-1+deb13u1 i386 [upgradable from: 1.5.7+dfsg-1]\nzstd/stable-security 1.5.7+dfsg-1+deb13u1 amd64 [upgradable from: 1.5.7+dfsg-1]\n",
        );
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["libzstd1", "libzstd1:i386", "zstd"]);
    }
}
