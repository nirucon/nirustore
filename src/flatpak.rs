//! Flatpak, when it is installed. NIRUX does not install Flatpak itself,
//! but a computer that has it gets its apps in the same lists. Every
//! command here reads; `flatpak update` and friends go through the plan.
use crate::model::{Item, PartData, Source};
use crate::sys::Sys;
use crate::version::parse_size;
use std::time::Duration;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Tab-separated columns, as flatpak prints them without a terminal.
fn rows(text: &str, n: usize) -> Vec<Vec<String>> {
    text.lines()
        .map(|l| {
            l.split('\t')
                .map(|c| c.trim().to_string())
                .collect::<Vec<_>>()
        })
        .filter(|c| c.len() >= n && !c[1].is_empty())
        .collect()
}

/// `flatpak list --app --columns=name,application,version,size,origin`.
pub fn parse_list(text: &str) -> Vec<Item> {
    rows(text, 4)
        .into_iter()
        .map(|c| {
            let mut it = Item::new(Source::Flatpak, &c[1]);
            it.title = c[0].clone();
            it.installed = Some(c[2].clone()).filter(|v| !v.is_empty());
            it.size = parse_size(&c[3]);
            it.origin = c.get(4).cloned().unwrap_or_default();
            it
        })
        .collect()
}

/// `flatpak remote-ls --updates --app --columns=name,application,version,download-size`.
pub fn parse_updates(text: &str, installed: &[Item]) -> Vec<Item> {
    rows(text, 3)
        .into_iter()
        .map(|c| {
            let mut it = Item::new(Source::Flatpak, &c[1]);
            it.title = c[0].clone();
            it.candidate = Some(if c[2].is_empty() {
                "newer".into()
            } else {
                c[2].clone()
            });
            it.size = c.get(3).and_then(|s| parse_size(s));
            if let Some(i) = installed.iter().find(|i| i.name == it.name) {
                it.installed = i.installed.clone();
                it.origin = i.origin.clone();
            }
            it
        })
        .collect()
}

/// `flatpak search --columns=name,application,version,remotes,description`.
pub fn parse_search(text: &str) -> Vec<Item> {
    rows(text, 4)
        .into_iter()
        .map(|c| {
            let mut it = Item::new(Source::Flatpak, &c[1]);
            it.title = c[0].clone();
            it.candidate = Some(c[2].clone()).filter(|v| !v.is_empty());
            it.origin = c[3].split(',').next().unwrap_or_default().to_string();
            it.summary = c.get(4).cloned().unwrap_or_default();
            it
        })
        .collect()
}

pub fn check(sys: &dyn Sys) -> PartData {
    let mut d = PartData {
        checked: now(),
        ..Default::default()
    };
    if !sys.has("flatpak") {
        d.ok = true;
        d.message = "Flatpak is not installed".into();
        return d;
    }
    let installed = sys
        .run(
            &[
                "flatpak",
                "list",
                "--app",
                "--columns=name,application,version,size,origin",
            ],
            Duration::from_secs(20),
        )
        .map(|o| parse_list(&o.stdout))
        .unwrap_or_default();
    match sys.run(
        &[
            "flatpak",
            "remote-ls",
            "--updates",
            "--app",
            "--columns=name,application,version,download-size",
        ],
        Duration::from_secs(60),
    ) {
        Some(o) if o.ok => {
            d.updates = parse_updates(&o.stdout, &installed);
            d.ok = true;
            d.message = "flatpak remote-ls --updates".into();
        }
        _ => d.message = "flatpak remote-ls --updates failed".into(),
    }
    d.installed = installed;
    d
}

pub fn search(sys: &dyn Sys, query: &str) -> Vec<Item> {
    let words = crate::distro::search_words(query);
    if words.is_empty() || !sys.has("flatpak") {
        return Vec::new();
    }
    let mut argv = vec![
        "flatpak".to_string(),
        "search".into(),
        "--columns=name,application,version,remotes,description".into(),
    ];
    argv.push(words.join(" "));
    let a: Vec<&str> = argv.iter().map(String::as_str).collect();
    let mut found = sys
        .run(&a, Duration::from_secs(20))
        .map(|o| parse_search(&o.stdout))
        .unwrap_or_default();
    crate::fuzzy::rank(&mut found, query, 40);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{FakeSys, Output};

    #[test]
    fn lists_updates_and_search() {
        let s = FakeSys::new()
            .cmd(
                "flatpak list --app --columns=name,application,version,size,origin",
                Output::ok("Firefox\torg.mozilla.firefox\t133.0\t250.1 MB\tflathub\nGIMP\torg.gimp.GIMP\t2.10.38\t320.0 MB\tflathub\n"),
            )
            .cmd(
                "flatpak remote-ls --updates --app --columns=name,application,version,download-size",
                Output::ok("Firefox\torg.mozilla.firefox\t133.0.3\t80.2 MB\n"),
            );
        let d = check(&s);
        assert!(d.ok);
        assert_eq!(d.installed.len(), 2);
        assert_eq!(d.updates.len(), 1);
        let f = &d.updates[0];
        assert_eq!(f.title, "Firefox");
        assert_eq!(f.version_line(), "133.0 -> 133.0.3");
        assert_eq!(f.size, Some(80_200_000));
        assert_eq!(f.origin, "flathub");
        let found = parse_search("Celluloid\tio.github.celluloid_player.Celluloid\t0.27\tflathub\tPlay videos with mpv\n");
        assert_eq!(found[0].summary, "Play videos with mpv");
        assert!(check(&FakeSys::new()).ok);
    }
}
