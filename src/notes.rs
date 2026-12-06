//! Release notes, fetched only when asked for ("c" in the window): the
//! GitHub releases of a NIRUX repository between the installed and the new
//! version, or `apt-get changelog` for a Debian package. Answers are kept
//! in `~/.cache/nirustore/notes`.
use crate::model::{Distro, Item, Source};
use crate::paths;
use crate::sys::Sys;
use crate::version;
use std::time::Duration;

/// Markdown to plain lines for the details pane.
pub fn plain(md: &str) -> String {
    let mut out = Vec::new();
    for l in md.lines() {
        let t = l.trim_end();
        let t = t.trim_start_matches('#').trim_start();
        let t = t.replace("**", "").replace('`', "");
        let t = match t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            Some(r) => format!("• {r}"),
            None => t,
        };
        if t.is_empty() && out.last().is_some_and(|l: &String| l.is_empty()) {
            continue;
        }
        out.push(t);
    }
    out.join("\n").trim().to_string()
}

/// The GitHub releases JSON: (version, date, body) newer than `from` and
/// not newer than `to`, newest first.
pub fn pick_releases(json: &str, from: Option<&str>, to: &str) -> Vec<(String, String, String)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    let mut out: Vec<(String, String, String)> = arr
        .iter()
        .filter_map(|r| {
            let tag = r
                .get("tag_name")?
                .as_str()?
                .trim_start_matches('v')
                .to_string();
            if !version::valid(&tag) || version::older(to, &tag) {
                return None;
            }
            if from.is_some_and(|f| !version::older(f, &tag)) {
                return None;
            }
            let date = r
                .get("published_at")
                .and_then(|d| d.as_str())
                .map(|d| d.chars().take(10).collect())
                .unwrap_or_default();
            let body = r
                .get("body")
                .and_then(|b| b.as_str())
                .unwrap_or("")
                .to_string();
            Some((tag, date, body))
        })
        .collect();
    out.sort_by(|a, b| {
        if version::older(&a.0, &b.0) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Less
        }
    });
    out
}

/// The version a commit message announces: "1.2.3: what changed" or
/// "NAME 1.2.3: what changed", with the summary.
fn commit_version(subject: &str) -> Option<(&str, &str)> {
    let (head, summary) = subject.split_once(": ")?;
    let version = head.rsplit(' ').next()?;
    let named = head.len() > version.len();
    if !version::valid(version)
        || (named
            && !head[..head.len() - version.len()]
                .trim()
                .bytes()
                .all(|b| b.is_ascii_uppercase()))
    {
        return None;
    }
    Some((version, summary))
}

/// The GitHub commits JSON: (version, date, body) for release commits newer
/// than `from` and not newer than `to`, newest first. Several commits for one
/// version become one entry. Each repository keeps only its two newest
/// releases, so the commit log is where older versions are described.
pub fn pick_commits(json: &str, from: Option<&str>, to: &str) -> Vec<(String, String, String)> {
    let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String, String)> = Vec::new();
    for c in &arr {
        let Some(message) = c.pointer("/commit/message").and_then(|m| m.as_str()) else {
            continue;
        };
        let (subject, rest) = message.split_once('\n').unwrap_or((message, ""));
        let Some((tag, summary)) = commit_version(subject.trim()) else {
            continue;
        };
        if version::older(to, tag) || from.is_some_and(|f| !version::older(f, tag)) {
            continue;
        }
        let mut body = format!("- {summary}");
        let rest = rest.trim();
        if !rest.is_empty() {
            body.push_str("\n\n");
            body.push_str(rest);
        }
        if let Some(entry) = out.iter_mut().find(|e| e.0 == tag) {
            // Newest first: an earlier commit of the same version goes after.
            entry.2.push('\n');
            entry.2.push_str(&body);
            continue;
        }
        let date = c
            .pointer("/commit/committer/date")
            .and_then(|d| d.as_str())
            .map(|d| d.chars().take(10).collect())
            .unwrap_or_default();
        out.push((tag.to_string(), date, body));
    }
    out.sort_by(|a, b| {
        if version::older(&a.0, &b.0) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Less
        }
    });
    out
}

/// The notes for an item, or why there are none.
pub fn fetch(sys: &dyn Sys, distro: Distro, it: &Item) -> String {
    match it.source {
        Source::Nirux | Source::Extra => {
            let repo = it.repo.clone().unwrap_or_else(|| it.name.clone());
            let to = it
                .candidate
                .clone()
                .or_else(|| it.installed.clone())
                .unwrap_or_default();
            if !version::valid(&to) {
                return "No version to show notes for.".into();
            }
            let from = it
                .installed
                .clone()
                .filter(|i| it.candidate.is_some() && i != &to);
            let key = format!("{repo}-{}-{to}.txt", from.clone().unwrap_or_default());
            let file = paths::cache_dir().join("notes").join(&key);
            if let Ok(t) = std::fs::read_to_string(&file) {
                return t;
            }
            let url = format!("https://api.github.com/repos/nirucon/{repo}/releases?per_page=10");
            let Some(json) = crate::nirux::curl(sys, &url, true) else {
                return format!(
                    "GitHub did not answer. The notes are at https://github.com/nirucon/{repo}/releases"
                );
            };
            let mut rel = pick_releases(&json, from.as_deref(), &to);
            // Only the two newest releases are kept: versions in between are
            // described by their release commits.
            let url = format!("https://api.github.com/repos/nirucon/{repo}/commits?per_page=100");
            if let Some(json) = crate::nirux::curl(sys, &url, true) {
                for c in pick_commits(&json, from.as_deref(), &to) {
                    if !rel.iter().any(|r| r.0 == c.0) {
                        rel.push(c);
                    }
                }
                rel.sort_by(|a, b| {
                    if version::older(&a.0, &b.0) {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Less
                    }
                });
            }
            if rel.is_empty() {
                return format!(
                    "No release notes for {to}. See https://github.com/nirucon/{repo}/blob/main/CHANGELOG.md"
                );
            }
            let mut text = String::new();
            for (v, date, body) in rel.iter().take(12) {
                text.push_str(&format!("{} {v}  {date}\n", repo.to_uppercase()));
                text.push_str(&plain(body));
                text.push_str("\n\n");
            }
            let text = text.trim_end().to_string();
            let _ = paths::write_atomic(&file, text.as_bytes());
            text
        }
        Source::System => match distro {
            Distro::Debian => {
                match sys.run(&["apt-get", "changelog", &it.name], Duration::from_secs(25)) {
                    Some(o) if o.ok && !o.stdout.trim().is_empty() => {
                        o.stdout.lines().take(60).collect::<Vec<_>>().join("\n")
                    }
                    _ => "apt-get changelog has no notes for this package.".into(),
                }
            }
            Distro::Arch => format!(
                "pacman keeps no changelogs. See https://archlinux.org/packages/?q={}",
                it.name
            ),
            Distro::Void => format!(
                "xbps keeps no changelogs. See https://github.com/void-linux/void-packages/commits/master/srcpkgs/{}",
                it.name
            ),
            Distro::Unknown => String::new(),
        },
        Source::Flatpak => format!("Flatpak shows no changelog here. See https://flathub.org/apps/{}", it.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_in_range() {
        let json = r###"[{"tag_name":"v0.1.2","published_at":"2026-11-27T10:00:00Z","body":"## Fixed\n- **a** bug"},
                      {"tag_name":"v0.1.1","published_at":"2026-11-20T10:00:00Z","body":"one"},
                      {"tag_name":"v0.1.0","body":"old"},
                      {"tag_name":"v0.2.0","body":"future"}]"###;
        let r = pick_releases(json, Some("0.1.0"), "0.1.2");
        let v: Vec<&str> = r.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(v, ["0.1.2", "0.1.1"]);
        assert_eq!(r[0].1, "2026-11-27");
        assert_eq!(plain(&r[0].2), "Fixed\n• a bug");
    }

    #[test]
    fn release_commits_describe_pruned_versions() {
        let json = r###"[
          {"commit":{"message":"0.38.1: install.sh carries the version","committer":{"date":"2026-12-06T12:00:00Z"}}},
          {"commit":{"message":"test: cleanup","committer":{"date":"2026-12-06T11:00:00Z"}}},
          {"commit":{"message":"0.38.1: bars survive screen events\n\nLonger text.","committer":{"date":"2026-12-06T10:00:00Z"}}},
          {"commit":{"message":"NIRUWM 0.38.0: studio mode","committer":{"date":"2026-11-29T10:00:00Z"}}},
          {"commit":{"message":"Fix: 1.0 is not a version here","committer":{"date":"2026-11-28T10:00:00Z"}}},
          {"commit":{"message":"0.37.19: older","committer":{"date":"2026-11-20T10:00:00Z"}}}]"###;
        let r = pick_commits(json, Some("0.37.19"), "0.38.1");
        let v: Vec<&str> = r.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(v, ["0.38.1", "0.38.0"]);
        assert_eq!(r[0].1, "2026-12-06");
        assert_eq!(
            r[0].2,
            "- install.sh carries the version\n- bars survive screen events\n\nLonger text."
        );
        assert_eq!(r[1].2, "- studio mode");
        assert!(pick_commits("not json", None, "1.0.0").is_empty());
    }
}
