//! The NIRUX extras: what each one is (the table in the manual's Extras
//! chapter, read from the installed manual when it is there), what NIRUX
//! pins (`extras_table` in nirux's `src/32-extras.sh`) and what is installed
//! (`nirux extras list`).

/// One extra as the catalogue describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub pinned: String,
    pub description: String,
    pub status: String,
}

/// The manual's table as of NIRUX 0.12.393, for a computer without the
/// manual (or NIRUX).
const BUILTIN: &[(&str, &str, &str)] = &[
    ("nirunote", "Minimal Markdown editor and viewer", "beta"),
    ("nirupres", "Presentation studio", "beta"),
    ("nplay", "Terminal music, radio and podcast player; also fully standalone", "beta"),
    ("niruamp", "Graphical frontend for NPLAY with three retro skins (Classic, Phosphor, Hi-Fi Deck) and a levelled spectrum (requires NPLAY)", "alpha"),
    ("niruflow", "Local maintenance and automation", "alpha"),
    ("nirusec", "Firewall, ports, updates, firmware and security overview", "alpha"),
    ("nirugame", "Steam games, ROMs from your folders and RetroArch, and native games, with box art and optional SID music", "alpha"),
    ("niruremote", "Graphical remote desktop over Tailscale and SSH", "alpha"),
    ("nirudictate", "Local speech-to-text dictation, voice commands, and voice messages to opencode", "alpha"),
    ("docker-stacks", "Docker Compose stacks, containers, images, volumes and networks in the terminal", "beta"),
    ("niruprodrive", "Proton Drive backups per computer, sending, fetching and links, with a tray cloud", "alpha"),
    ("nirutoday", "Today at a glance in a teletext look: SMHI weather, Sveriges Radio news, VMA, electricity price, name day and calendar", "alpha"),
    ("nirusid", "SID music player with HVSC lengths and STIL, raster bars and a chip view; the default player for .sid files", "alpha"),
    ("nirusys", "Retro system monitor: CPU, memory, disks, network, GPU, sensors, battery, processes and system panels with phosphor graphs, 24-hour history and alerts", "alpha"),
    ("nirusettings", "The NIRUX settings in one retro window: theme, window manager, bar, lock screen, screensaver, sounds, key bindings, extras and updates", "alpha"),
    ("nirux-thegame", "NIRUX, the game: an original C64-style shooter in eight sectors, starring the silent guardian NIRUX, with SID-style music", "alpha"),
    ("nirux-ii", "NIRUX II, Night of the Daemons: a gothic C64-style action platformer in seven stages", "alpha"),
    ("nirux-audio", "Audio plugins for REAPER and every Linux DAW (CLAP, VST3, LV2) with the NIRUX look", "alpha"),
    ("nirustore", "The NIRUX update centre and app store: system packages, the suite, extras and Flatpak in one retro window", "alpha"),
];

pub fn builtin() -> Vec<Entry> {
    BUILTIN
        .iter()
        .map(|(n, d, s)| Entry {
            name: n.to_string(),
            pinned: String::new(),
            description: d.to_string(),
            status: s.to_string(),
        })
        .collect()
}

/// The table of the manual's Extras chapter:
/// `| [name](#anchor) | 1.0.0 | What it is | beta |`.
pub fn parse_manual(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("| [") {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() < 4 {
            continue;
        }
        let name = cells[0]
            .trim_start_matches('[')
            .split(']')
            .next()
            .unwrap_or_default();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        out.push(Entry {
            name: name.to_string(),
            pinned: cells[1].to_string(),
            description: cells[2].to_string(),
            status: cells[3].to_string(),
        });
    }
    out
}

/// `extras_table` from nirux's source (`name repo version sha256` lines
/// inside the heredoc): name -> (repo, version).
pub fn parse_extras_table(src: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in src.lines() {
        if line.starts_with("extras_table()") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line.trim() == "EOF" || line.starts_with('}') {
            if !out.is_empty() {
                break;
            }
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() == 4 && w[3].len() == 64 && crate::version::valid(w[2]) {
            out.push((w[0].to_string(), w[1].to_string(), w[2].to_string()));
        }
    }
    out
}

/// One row of `nirux extras list`.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub name: String,
    pub pinned: String,
    pub installed: Option<String>,
    pub selected: bool,
}

/// `nirux extras list`: `NAME PINNED INSTALLED SELECTED`, `-` for none.
pub fn parse_list(text: &str) -> Vec<Listed> {
    text.lines()
        .filter(|l| !l.starts_with("NAME"))
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            if w.len() < 4 {
                return None;
            }
            Some(Listed {
                name: w[0].to_string(),
                pinned: w[1].to_string(),
                installed: (w[2] != "-").then(|| w[2].to_string()),
                selected: w[3] == "yes",
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_table() {
        let t = "| Extra | Pinned | What it is | Status |\n|---|---|---|---|\n| [nirunote](#nirunote-markdown-editor) | 1.0.0 | Minimal Markdown editor and viewer | beta |\n| [nirux-ii](#x) | 0.2.0 | NIRUX II - Night | alpha |\n";
        let e = parse_manual(t);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].name, "nirunote");
        assert_eq!(e[0].pinned, "1.0.0");
        assert_eq!(e[1].status, "alpha");
        assert!(builtin().len() >= 18);
    }

    #[test]
    fn extras_table_from_the_source() {
        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/nirux/32-extras.sh"
        ))
        .unwrap();
        let t = parse_extras_table(&src);
        assert_eq!(t.len(), 18);
        assert_eq!(t[0], ("nirunote".into(), "nirunote".into(), "1.0.0".into()));
        assert!(t.iter().any(|(n, _, v)| n == "nirusys" && v == "0.1.0"));
    }

    #[test]
    fn extras_list() {
        let l = parse_list("NAME         PINNED    INSTALLED    SELECTED\nnirusys      0.1.0     0.1.0        yes\nnirux-thegame 0.3.0     -            no\n");
        assert_eq!(l.len(), 2);
        assert!(l[0].selected);
        assert_eq!(l[1].name, "nirux-thegame");
        assert_eq!(l[1].installed, None);
    }
}
