//! From what the person asked for to the commands that do it. NIRUSTORE
//! never installs anything itself: it hands the work to NIRUX
//! (`nirux update-reboot --no-power --yes`, `nirux update`, `nirux extras
//! install|uninstall`, `nirux rollback`), to the distro's package manager
//! through `sudo` (the way NIRUX's own update does it), and to `flatpak`.
//! The commands run in a terminal NIRUSTORE owns (`crate::pty`), so sudo
//! asks for the password there and the package manager's own questions
//! stay visible; or, when asked, in the user's terminal.
use crate::model::{Distro, Item, Source, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Power {
    #[default]
    None,
    Reboot,
    Shutdown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Everything: system packages, NIRUX, the selected extras, Flatpak.
    UpdateAll(Power),
    /// These updates only.
    Update(Vec<Item>),
    Install(Item),
    Remove(Item),
    /// `nirux rollback`: back to the previous program generation.
    Rollback,
    /// Debian: `apt-get update`, so the lists are fresh.
    RefreshLists,
}

/// What the computer has, for choosing commands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ctx {
    pub distro: Distro,
    pub nirux: bool,
    pub flatpak: bool,
    /// Flatpak apps with updates (they join "update all").
    pub flatpak_updates: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub label: String,
    pub argv: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plan {
    pub title: String,
    pub steps: Vec<Step>,
    /// What the person should know before it runs.
    pub notes: Vec<String>,
    /// Something in it asks sudo (the password is typed in the window).
    pub root: bool,
    /// Why it cannot run, when it cannot.
    pub refused: Option<String>,
    /// The package manager asks its own questions (install, remove).
    pub interactive: bool,
}

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn step(label: &str, argv: Vec<String>) -> Step {
    Step {
        label: label.to_string(),
        argv,
    }
}

/// The distro's full upgrade, as `nirux update-reboot` runs it.
fn system_upgrade(d: Distro) -> Vec<Step> {
    match d {
        Distro::Debian => vec![
            step(
                "Refresh the package lists",
                v(&["sudo", "apt-get", "update"]),
            ),
            step(
                "Upgrade the system packages",
                v(&["sudo", "apt-get", "-y", "full-upgrade"]),
            ),
        ],
        Distro::Arch => vec![step(
            "Upgrade the system packages",
            v(&["sudo", "pacman", "-Syu", "--noconfirm"]),
        )],
        Distro::Void => vec![step(
            "Upgrade the system packages",
            v(&["sudo", "xbps-install", "-Suy"]),
        )],
        Distro::Unknown => Vec::new(),
    }
}

pub fn plan(a: &Action, ctx: &Ctx) -> Plan {
    let mut p = Plan::default();
    match a {
        Action::UpdateAll(power) => {
            p.title = match power {
                Power::None => "Update everything".into(),
                Power::Reboot => "Update everything, then restart".into(),
                Power::Shutdown => "Update everything, then shut down".into(),
            };
            if ctx.flatpak && ctx.flatpak_updates > 0 {
                p.steps.push(step(
                    "Update the Flatpak apps",
                    v(&["flatpak", "update", "-y", "--noninteractive"]),
                ));
            }
            if ctx.nirux {
                let mut argv = match power {
                    Power::Shutdown => v(&["nirux", "update-shutdown"]),
                    _ => v(&["nirux", "update-reboot"]),
                };
                if *power == Power::None {
                    argv.push("--no-power".into());
                }
                argv.push("--yes".into());
                p.steps.push(step(
                    "System packages, NIRUX and the selected extras (nirux)",
                    argv,
                ));
                p.notes.push(
                    "NIRUX updates the system packages, then itself, then the selected extras, and stops at the first failure".into(),
                );
                if *power != Power::None {
                    p.notes.push(format!(
                        "The computer {} only when every step succeeded",
                        if *power == Power::Reboot {
                            "restarts"
                        } else {
                            "shuts down"
                        }
                    ));
                }
            } else {
                if *power != Power::None {
                    p.refused = Some("Restart and shut down after an update need NIRUX".into());
                    return p;
                }
                p.steps.extend(system_upgrade(ctx.distro));
            }
            if p.steps.is_empty() {
                p.refused = Some("Nothing here knows how to update this system".into());
            }
            p.root = ctx.nirux || ctx.distro != Distro::Unknown;
        }
        Action::Update(items) => {
            p.title = if items.len() == 1 {
                format!("Update {}", items[0].title)
            } else {
                format!("Update {} items", items.len())
            };
            let nirux_first = items.iter().any(|i| {
                i.source == Source::Nirux || i.tags.iter().any(|t| matches!(t, Tag::WithNirux(_)))
            });
            if nirux_first {
                if !ctx.nirux {
                    p.refused = Some("NIRUX is not installed".into());
                    return p;
                }
                p.steps.push(step("Update NIRUX", v(&["nirux", "update"])));
                p.root = true;
                p.notes.push(
                    "NIRUX updates as one release: every core program at the versions it pins"
                        .into(),
                );
            }
            let extras: Vec<String> = items
                .iter()
                .filter(|i| i.source == Source::Extra)
                .map(|i| i.name.clone())
                .collect();
            if !extras.is_empty() {
                if !ctx.nirux {
                    p.refused = Some("The extras need NIRUX".into());
                    return p;
                }
                let mut argv = v(&["nirux", "extras", "install"]);
                argv.extend(extras.iter().cloned());
                p.steps
                    .push(step("Update the extras (nirux extras install)", argv));
                p.notes.push("An extra's installer builds it from source and may ask for your password for packages it needs".into());
                if items.iter().any(|i| i.has(&Tag::NotSelected)) {
                    p.notes
                        .push("Installing an extra selects it, so later updates include it".into());
                }
            }
            let sys: Vec<String> = items
                .iter()
                .filter(|i| i.source == Source::System)
                .map(|i| i.name.clone())
                .collect();
            if !sys.is_empty() {
                p.root = true;
                match ctx.distro {
                    Distro::Debian => {
                        let mut argv = v(&["sudo", "apt-get", "install", "--only-upgrade", "-y"]);
                        argv.extend(sys);
                        p.steps.push(step("Upgrade the packages", argv));
                    }
                    Distro::Arch => {
                        p.steps.push(step(
                            "Upgrade every package (Arch)",
                            v(&["sudo", "pacman", "-Syu", "--noconfirm"]),
                        ));
                        p.notes.push(
                            "Arch does not support partial upgrades: this upgrades every package"
                                .into(),
                        );
                    }
                    Distro::Void => {
                        let mut argv = v(&["sudo", "xbps-install", "-Suy"]);
                        argv.extend(sys);
                        p.steps.push(step("Upgrade the packages", argv));
                    }
                    Distro::Unknown => {
                        p.refused = Some("No supported package manager".into());
                        return p;
                    }
                }
            }
            let flat: Vec<String> = items
                .iter()
                .filter(|i| i.source == Source::Flatpak)
                .map(|i| i.name.clone())
                .collect();
            if !flat.is_empty() {
                let mut argv = v(&["flatpak", "update", "-y", "--noninteractive"]);
                argv.extend(flat);
                p.steps.push(step("Update the Flatpak apps", argv));
            }
            if p.steps.is_empty() {
                p.refused = Some("Nothing to update".into());
            }
        }
        Action::Install(it) => {
            p.title = format!("Install {}", it.title);
            p.interactive = true;
            match it.source {
                Source::Extra => {
                    if !ctx.nirux {
                        p.refused = Some("Install NIRUX first: the extras need it".into());
                        return p;
                    }
                    p.interactive = false;
                    p.steps.push(step(
                        &format!("Install {} (nirux extras install)", it.title),
                        v(&["nirux", "extras", "install", &it.name]),
                    ));
                    p.notes.push("NIRUX downloads the pinned source, checks its SHA-256 and runs its installer; it may ask for your password for packages the extra needs".into());
                    if it.name == "niruamp" {
                        p.notes
                            .push("NIRUAMP needs NPLAY: NIRUX installs it first".into());
                    }
                }
                Source::System => {
                    p.root = true;
                    let argv = match ctx.distro {
                        Distro::Debian => v(&["sudo", "apt-get", "install", &it.name]),
                        Distro::Arch => v(&["sudo", "pacman", "-S", "--needed", &it.name]),
                        Distro::Void => v(&["sudo", "xbps-install", "-S", &it.name]),
                        Distro::Unknown => {
                            p.refused = Some("No supported package manager".into());
                            return p;
                        }
                    };
                    p.steps.push(step(&format!("Install {}", it.name), argv));
                    p.notes.push("The package manager lists what else it installs and asks before it starts: answer in the window".into());
                }
                Source::Flatpak => {
                    let remote = if it.origin.is_empty() {
                        "flathub"
                    } else {
                        &it.origin
                    };
                    p.steps.push(step(
                        &format!("Install {}", it.title),
                        v(&["flatpak", "install", remote, &it.name]),
                    ));
                }
                Source::Nirux => {
                    p.refused = Some("NIRUX itself is installed with its installer".into());
                }
            }
        }
        Action::Remove(it) => {
            p.title = format!("Remove {}", it.title);
            p.interactive = true;
            match it.source {
                Source::Extra => {
                    p.interactive = false;
                    p.steps.push(step(
                        &format!("Remove {} (its own uninstaller)", it.title),
                        v(&["nirux", "extras", "uninstall", &it.name]),
                    ));
                    p.notes.push(
                        "The uninstaller keeps your files and settings; it is no longer updated"
                            .into(),
                    );
                }
                Source::System => {
                    p.root = true;
                    let argv = match ctx.distro {
                        Distro::Debian => v(&["sudo", "apt-get", "remove", &it.name]),
                        Distro::Arch => v(&["sudo", "pacman", "-Rs", &it.name]),
                        Distro::Void => v(&["sudo", "xbps-remove", "-R", &it.name]),
                        Distro::Unknown => {
                            p.refused = Some("No supported package manager".into());
                            return p;
                        }
                    };
                    p.steps.push(step(&format!("Remove {}", it.name), argv));
                    p.notes.push("The package manager lists everything it would remove and asks first: read it before you answer".into());
                }
                Source::Flatpak => {
                    p.steps.push(step(
                        &format!("Remove {}", it.title),
                        v(&["flatpak", "uninstall", &it.name]),
                    ));
                }
                Source::Nirux => {
                    p.refused = Some(
                        "This is part of NIRUX: nirux uninstall removes the whole suite (in a terminal)"
                            .into(),
                    );
                }
            }
        }
        Action::Rollback => {
            p.title = "Roll back NIRUX".into();
            if !ctx.nirux {
                p.refused = Some("NIRUX is not installed".into());
                return p;
            }
            p.steps.push(step(
                "Switch to the previous generation (nirux rollback)",
                v(&["nirux", "rollback"]),
            ));
            p.notes.push("Programs only: not system packages and not your settings (a snapshot restores those). Log out and in afterwards".into());
        }
        Action::RefreshLists => {
            p.title = "Refresh the package lists".into();
            p.root = true;
            match ctx.distro {
                Distro::Debian => p
                    .steps
                    .push(step("apt-get update", v(&["sudo", "apt-get", "update"]))),
                _ => p.refused = Some("The lists are refreshed by every check here".into()),
            }
        }
    }
    if p.root && p.refused.is_none() {
        p.notes.push(
            "sudo asks for your password in this window; it is passed to sudo and never stored"
                .into(),
        );
    }
    p
}

/// Quote one word for sh.
pub fn quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:+,@%".contains(c))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn command_line(argv: &[String]) -> String {
    argv.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

/// The marker lines the window reads (and does not show).
pub const MARK: &str = "::nirustore::";

/// A shell script that runs the steps in order, says which step runs, and
/// stops at the first failure with its exit status.
pub fn script(p: &Plan) -> String {
    let n = p.steps.len();
    let mut s = String::from("#!/bin/sh\n");
    for (i, st) in p.steps.iter().enumerate() {
        s.push_str(&format!(
            "printf '%s step {}/{n} %s\\n' '{MARK}' {}\n",
            i + 1,
            quote(&st.label)
        ));
        s.push_str(&format!(
            "printf '$ %s\\n' {}\n",
            quote(&command_line(&st.argv))
        ));
        s.push_str(&format!(
            "{} || {{ st=$?; printf '%s failed {} %s\\n' '{MARK}' \"$st\"; exit \"$st\"; }}\n",
            command_line(&st.argv),
            i + 1
        ));
    }
    s.push_str(&format!("printf '%s done\\n' '{MARK}'\n"));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(d: Distro, nirux: bool) -> Ctx {
        Ctx {
            distro: d,
            nirux,
            flatpak: true,
            flatpak_updates: 1,
        }
    }

    fn sys_item(name: &str) -> Item {
        let mut i = Item::new(Source::System, name);
        i.candidate = Some("2".into());
        i
    }

    #[test]
    fn update_all_goes_through_nirux() {
        let p = plan(&Action::UpdateAll(Power::None), &ctx(Distro::Debian, true));
        let cmds: Vec<String> = p.steps.iter().map(|s| command_line(&s.argv)).collect();
        assert_eq!(
            cmds,
            [
                "flatpak update -y --noninteractive",
                "nirux update-reboot --no-power --yes"
            ]
        );
        assert!(p.root);
        let p = plan(
            &Action::UpdateAll(Power::Shutdown),
            &ctx(Distro::Arch, true),
        );
        assert_eq!(
            command_line(&p.steps[1].argv),
            "nirux update-shutdown --yes"
        );
        // Without NIRUX: the package manager itself, no power action.
        let p = plan(&Action::UpdateAll(Power::None), &ctx(Distro::Debian, false));
        assert_eq!(command_line(&p.steps[1].argv), "sudo apt-get update");
        assert_eq!(
            command_line(&p.steps[2].argv),
            "sudo apt-get -y full-upgrade"
        );
        assert!(
            plan(&Action::UpdateAll(Power::Reboot), &ctx(Distro::Void, false))
                .refused
                .is_some()
        );
    }

    #[test]
    fn per_item_updates_per_distro() {
        let items = vec![sys_item("mpv"), sys_item("vim")];
        let p = plan(&Action::Update(items.clone()), &ctx(Distro::Debian, true));
        assert_eq!(
            command_line(&p.steps[0].argv),
            "sudo apt-get install --only-upgrade -y mpv vim"
        );
        let p = plan(&Action::Update(items.clone()), &ctx(Distro::Arch, true));
        assert_eq!(
            command_line(&p.steps[0].argv),
            "sudo pacman -Syu --noconfirm"
        );
        assert!(p.notes[0].contains("partial upgrades"));
        let p = plan(&Action::Update(items), &ctx(Distro::Void, true));
        assert_eq!(
            command_line(&p.steps[0].argv),
            "sudo xbps-install -Suy mpv vim"
        );
        // An extra whose new pin comes with the next NIRUX: NIRUX first.
        let mut e = Item::new(Source::Extra, "nirusys");
        e.tags.push(Tag::WithNirux("0.12.394".into()));
        let p = plan(&Action::Update(vec![e]), &ctx(Distro::Void, true));
        let cmds: Vec<String> = p.steps.iter().map(|s| command_line(&s.argv)).collect();
        assert_eq!(cmds, ["nirux update", "nirux extras install nirusys"]);
    }

    #[test]
    fn install_and_remove() {
        let p = plan(&Action::Install(sys_item("mpv")), &ctx(Distro::Arch, true));
        assert_eq!(
            command_line(&p.steps[0].argv),
            "sudo pacman -S --needed mpv"
        );
        assert!(p.interactive);
        let p = plan(&Action::Remove(sys_item("mpv")), &ctx(Distro::Void, true));
        assert_eq!(command_line(&p.steps[0].argv), "sudo xbps-remove -R mpv");
        let e = Item::new(Source::Extra, "nirusys");
        let p = plan(&Action::Install(e.clone()), &ctx(Distro::Debian, false));
        assert!(p.refused.is_some());
        let p = plan(&Action::Remove(e), &ctx(Distro::Debian, true));
        assert_eq!(
            command_line(&p.steps[0].argv),
            "nirux extras uninstall nirusys"
        );
        assert!(!p.root);
        let c = Item::new(Source::Nirux, "niruwm");
        assert!(plan(&Action::Remove(c), &ctx(Distro::Debian, true))
            .refused
            .is_some());
    }

    #[test]
    fn the_script_quotes_and_marks() {
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(quote("--only-upgrade"), "--only-upgrade");
        let p = plan(&Action::Rollback, &ctx(Distro::Debian, true));
        let s = script(&p);
        assert!(s.contains("nirux rollback || { st=$?;"));
        assert!(s.contains("step 1/1"));
        // The script itself runs in sh: check it with a stand-in.
        let mut p = Plan::default();
        p.steps.push(step("one", v(&["true"])));
        p.steps.push(step("two's", v(&["sh", "-c", "exit 3"])));
        p.steps.push(step("never", v(&["echo", "no"])));
        let o = crate::sys::run(
            &["sh", "-c", &script(&p)],
            &[],
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        assert!(!o.ok);
        assert!(o.stdout.contains("::nirustore:: step 2/3 two's"));
        assert!(o.stdout.contains("::nirustore:: failed 2 3"));
        assert!(!o.stdout.contains("step 3/3"));
    }
}
