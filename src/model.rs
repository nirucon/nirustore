//! What the window shows: items from five sources, each with its installed
//! and newer version, and the state of one check of the system.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where an item comes from, in the order the window lists them.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum Source {
    /// The NIRUX core suite (one release, `nirux update`).
    #[default]
    Nirux,
    /// An optional NIRUX extra (`nirux extras`).
    Extra,
    /// A package of the distribution (apt, pacman, xbps).
    System,
    /// A Flatpak application.
    Flatpak,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Nirux => "NIRUX",
            Source::Extra => "Extras",
            Source::System => "System packages",
            Source::Flatpak => "Flatpak",
        }
    }
    pub const ALL: [Source; 4] = [
        Source::Nirux,
        Source::Extra,
        Source::System,
        Source::Flatpak,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tag {
    /// A kernel: a restart is needed afterwards.
    Kernel,
    /// From a security pocket (Debian/Ubuntu `-security`).
    Security,
    /// Held back by Ubuntu's phased rollout.
    Phased,
    /// Kept back by the package manager (a dependency change).
    Held,
    /// Ignored in pacman.conf.
    Ignored,
    /// This version arrives with a newer NIRUX release.
    WithNirux(String),
    /// A NIRUX extra installed but not selected for updates.
    NotSelected,
    /// NIRUX is not installed on this computer.
    NeedsNirux,
}

impl Tag {
    pub fn label(&self) -> String {
        match self {
            Tag::Kernel => "KERNEL".into(),
            Tag::Security => "SECURITY".into(),
            Tag::Phased => "PHASED".into(),
            Tag::Held => "KEPT BACK".into(),
            Tag::Ignored => "IGNORED".into(),
            Tag::WithNirux(v) => format!("WITH NIRUX {v}"),
            Tag::NotSelected => "NOT SELECTED".into(),
            Tag::NeedsNirux => "NEEDS NIRUX".into(),
        }
    }
    /// Shown, but not part of "update all" (the package manager will not
    /// install it today).
    pub fn holds(&self) -> bool {
        matches!(
            self,
            Tag::Phased | Tag::Held | Tag::Ignored | Tag::NotSelected | Tag::NeedsNirux
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub source: Source,
    /// The package, component, extra or application id.
    pub name: String,
    /// What people call it ("NIRUSYS", "Firefox").
    pub title: String,
    pub summary: String,
    pub installed: Option<String>,
    /// The newer version, when there is one.
    pub candidate: Option<String>,
    /// Download size of the update, or the installed size.
    pub size: Option<u64>,
    /// The repository, pocket or remote.
    pub origin: String,
    pub tags: Vec<Tag>,
    /// alpha, beta, stable (extras).
    pub status: String,
    /// The GitHub repository of a NIRUX item, for its release notes.
    pub repo: Option<String>,
    /// More lines for the details pane (what a NIRUX release changes).
    #[serde(default)]
    pub details: Vec<String>,
}

impl Item {
    pub fn new(source: Source, name: &str) -> Self {
        Item {
            source,
            name: name.to_string(),
            title: name.to_string(),
            ..Default::default()
        }
    }
    pub fn id(&self) -> String {
        format!("{:?}:{}", self.source, self.name)
    }
    pub fn has(&self, t: &Tag) -> bool {
        self.tags.contains(t)
    }
    /// Part of "update all".
    pub fn actionable(&self) -> bool {
        self.candidate.is_some() && !self.tags.iter().any(Tag::holds)
    }
    pub fn version_line(&self) -> String {
        match (&self.installed, &self.candidate) {
            (Some(i), Some(c)) => format!("{i} -> {c}"),
            (None, Some(c)) => c.clone(),
            (Some(i), None) => i.clone(),
            (None, None) => String::new(),
        }
    }
}

/// The parts of a check. Each runs on its own thread and replaces its own
/// part of the snapshot when it answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Part {
    /// Distro package updates.
    System,
    /// Manually installed distro packages.
    Installed,
    /// The NIRUX suite, its extras and the nightly update.
    Nirux,
    Flatpak,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::System, Part::Installed, Part::Nirux, Part::Flatpak];
    pub fn label(self) -> &'static str {
        match self {
            Part::System => "PACKAGES",
            Part::Installed => "INSTALLED",
            Part::Nirux => "NIRUX",
            Part::Flatpak => "FLATPAK",
        }
    }
}

/// The nightly update (`nirux autoupdate`), read from its files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Autoupdate {
    pub enabled: bool,
    pub window: String,
    /// The summary line of the last report.
    pub last: Option<String>,
    pub last_ok: bool,
}

/// NIRUX itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NiruxInfo {
    /// The `nirux` command exists.
    pub present: bool,
    pub installed: Option<String>,
    pub latest: Option<String>,
    /// The generation `nirux rollback` returns to.
    pub previous: Option<String>,
    /// Component versions of the active generation.
    pub components: Vec<(String, String)>,
    /// What `nirux status` lists as waiting for `nirux update`.
    pub pending: Vec<String>,
    pub autoupdate: Option<Autoupdate>,
    /// Summary lines of the nightly update's reports, newest first.
    pub reports: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartData {
    pub updates: Vec<Item>,
    pub installed: Vec<Item>,
    /// Everything that can be installed (the extras).
    pub catalog: Vec<Item>,
    /// Sentences for the summary ("12 updates are phased by Ubuntu").
    pub notes: Vec<String>,
    /// Unix seconds.
    pub checked: u64,
    pub ok: bool,
    /// Why it failed, or where the answer came from.
    pub message: String,
    pub reboot: Option<String>,
    /// Seconds since the package lists were refreshed.
    pub lists_age: Option<u64>,
    pub nirux: Option<NiruxInfo>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Distro {
    /// Debian, Ubuntu and their relatives: apt.
    Debian,
    /// Arch and its relatives: pacman.
    Arch,
    /// Void: xbps.
    Void,
    #[default]
    Unknown,
}

impl Distro {
    pub fn manager(self) -> &'static str {
        match self {
            Distro::Debian => "apt",
            Distro::Arch => "pacman",
            Distro::Void => "xbps",
            Distro::Unknown => "none",
        }
    }
}

/// Everything known about this computer: what the cache held at start,
/// then each part as it answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub distro: Distro,
    pub os_name: String,
    pub parts: BTreeMap<Part, PartData>,
}

impl Snapshot {
    pub fn part(&self, p: Part) -> Option<&PartData> {
        self.parts.get(&p)
    }
    pub fn nirux(&self) -> NiruxInfo {
        self.part(Part::Nirux)
            .and_then(|d| d.nirux.clone())
            .unwrap_or_default()
    }
    /// Every update, NIRUX first, then extras, system packages, Flatpak.
    pub fn updates(&self) -> Vec<Item> {
        let mut v: Vec<Item> = self
            .parts
            .values()
            .flat_map(|d| d.updates.iter().cloned())
            .collect();
        v.sort_by(|a, b| (a.source, &a.name).cmp(&(b.source, &b.name)));
        v
    }
    pub fn installed(&self) -> Vec<Item> {
        let mut v: Vec<Item> = self
            .parts
            .values()
            .flat_map(|d| d.installed.iter().cloned())
            .collect();
        v.sort_by(|a, b| (a.source, &a.name).cmp(&(b.source, &b.name)));
        v
    }
    pub fn catalog(&self) -> Vec<Item> {
        self.parts
            .values()
            .flat_map(|d| d.catalog.iter().cloned())
            .collect()
    }
    pub fn reboot(&self) -> Option<String> {
        self.parts.values().find_map(|d| d.reboot.clone())
    }
    pub fn notes(&self) -> Vec<String> {
        self.parts
            .values()
            .flat_map(|d| d.notes.iter().cloned())
            .collect()
    }
    /// The oldest check of any part (unix seconds).
    pub fn checked(&self) -> Option<u64> {
        self.parts
            .values()
            .map(|d| d.checked)
            .filter(|c| *c > 0)
            .min()
    }
}

/// The numbers at the top of the Updates view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub total: usize,
    pub actionable: usize,
    pub held: usize,
    pub bytes: u64,
    pub by_source: Vec<(Source, usize)>,
    pub kernel: bool,
    pub security: usize,
}

pub fn summarise(items: &[Item]) -> Summary {
    let mut s = Summary {
        total: items.len(),
        ..Default::default()
    };
    for src in Source::ALL {
        let n = items.iter().filter(|i| i.source == src).count();
        if n > 0 {
            s.by_source.push((src, n));
        }
    }
    for i in items {
        if i.actionable() {
            s.actionable += 1;
            s.bytes += i.size.unwrap_or(0);
        } else {
            s.held += 1;
        }
        s.kernel |= i.has(&Tag::Kernel) && i.actionable();
        if i.has(&Tag::Security) {
            s.security += 1;
        }
    }
    s
}

/// One sentence for the top of the window: "21 updates: NIRUX 0.12.393,
/// 2 extras, 17 system packages (12 phased) · 6.2 MB".
pub fn headline(s: &Summary, items: &[Item]) -> String {
    if s.total == 0 {
        return "Everything is up to date".into();
    }
    let mut parts = Vec::new();
    for (src, n) in &s.by_source {
        let held = items
            .iter()
            .filter(|i| i.source == *src && !i.actionable())
            .count();
        let text = match src {
            Source::Nirux => match items
                .iter()
                .find(|i| i.source == Source::Nirux && i.name == "nirux")
            {
                Some(i) => format!("NIRUX {}", i.candidate.clone().unwrap_or_default()),
                None => format!("{n} NIRUX"),
            },
            Source::Extra => plural(*n, "extra", "extras"),
            Source::System => plural(*n, "system package", "system packages"),
            Source::Flatpak => plural(*n, "Flatpak app", "Flatpak apps"),
        };
        if held > 0 && *src == Source::System {
            parts.push(format!("{text} ({held} held back)"));
        } else {
            parts.push(text);
        }
    }
    let mut out = format!(
        "{}: {}",
        plural(s.total, "update", "updates"),
        parts.join(", ")
    );
    if s.bytes > 0 {
        out.push_str(&format!(
            " · {} to download",
            crate::version::human_size(s.bytes)
        ));
    }
    out
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(src: Source, name: &str, size: u64, tags: Vec<Tag>) -> Item {
        Item {
            source: src,
            name: name.into(),
            installed: Some("1".into()),
            candidate: Some("2".into()),
            size: Some(size),
            tags,
            ..Default::default()
        }
    }

    #[test]
    fn summary_counts_what_will_install() {
        let v = vec![
            item(
                Source::System,
                "linux-image-generic",
                1_000_000,
                vec![Tag::Kernel],
            ),
            item(Source::System, "mesa", 5_000_000, vec![Tag::Phased]),
            item(Source::Extra, "nirusys", 0, vec![]),
        ];
        let s = summarise(&v);
        assert_eq!(s.total, 3);
        assert_eq!(s.actionable, 2);
        assert_eq!(s.held, 1);
        assert_eq!(s.bytes, 1_000_000);
        assert!(s.kernel);
        let h = headline(&s, &v);
        assert_eq!(
            h,
            "3 updates: 1 extra, 2 system packages (1 held back) · 1.0 MB to download"
        );
        assert_eq!(headline(&summarise(&[]), &[]), "Everything is up to date");
    }
}
