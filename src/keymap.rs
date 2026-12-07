//! NIRUSTORE's keys: one table for what a key does and for the help
//! overlay (`?`, `F1`), so the two cannot drift apart. The suite's standard
//! keys come first; the keys NIRUSTORE had before stay as aliases.
use nirukit::keys::{Keymap, Standard};
use nirukit::shell::KeyEv;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    Help,
    Close,
    Quit,
    Find,
    Refresh,
    NextView,
    PrevView,
    View,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Fold,
    Unfold,
    Act,
    Mark,
    UpdateAll,
    Remove,
    Notes,
}

pub fn table() -> Keymap<K> {
    Keymap::new()
        .standard(Standard {
            help: K::Help,
            close: K::Close,
            quit: Some(K::Quit),
            close_window: None,
            find: Some(K::Find),
        })
        .bind(
            "F5, Ctrl+R",
            K::Refresh,
            "Check everything again, GitHub too (in Fleet: ask the fleet again)",
        )
        .bind("Tab", K::NextView, "The next view")
        .bind("Shift+Tab", K::PrevView, "The view before")
        .bind(
            "1, ~2, ~3, ~4, ~5, ~6, ~Alt+1, ~Alt+2, ~Alt+3, ~Alt+4, ~Alt+5, ~Alt+6",
            K::View,
            "A view: 1 Updates, 2 Store, 3 Installed, 4 History, 5 Run, 6 Fleet",
        )
        .section("Lists")
        .bind("Up", K::Up, "Move up")
        .bind("Down", K::Down, "Move down")
        .bind("PgUp", K::PageUp, "Up a page")
        .bind("PgDn", K::PageDown, "Down a page")
        .bind("Home", K::Home, "To the first")
        .bind("End", K::End, "To the last")
        .bind("Left", K::Fold, "Fold a group")
        .bind("Right", K::Unfold, "Open a group")
        .bind(
            "Enter, ~KP_Enter",
            K::Act,
            "Update the item (or the marked ones, or a group); install in Store",
        )
        .bind("Space", K::Mark, "Mark an update; fold a group")
        .bind(
            "u, ~U",
            K::UpdateAll,
            "Update all (then r or s in the plan: restart or shut down)",
        )
        .bind(
            "Delete, x",
            K::Remove,
            "Remove (Store, Installed; x in Installed)",
        )
        .bind(
            "c, Ctrl+N, F2",
            K::Notes,
            "Release notes or changelog of the selected item",
        )
}

/// What a key does, as NIRUSTORE has always read it: the table first;
/// then, as before the table, Ctrl and Alt do not change a key (Ctrl+Down
/// moves like Down, Ctrl+Tab is Tab, Ctrl+2 is 2, Ctrl+C is c); then a named
/// key with Shift is the key without it (Shift+Down, Shift+Enter).
pub fn lookup(map: &Keymap<K>, k: &KeyEv) -> Option<K> {
    if let Some(a) = map.lookup(k) {
        return Some(a);
    }
    if k.logo {
        return None;
    }
    let mut bare = k.clone();
    bare.ctrl = false;
    bare.alt = false;
    if let Some(a) = map.lookup(&bare) {
        return Some(a);
    }
    if k.ch.is_none() && bare.shift && bare.sym != 0xfe20 {
        bare.shift = false;
        return map.lookup(&bare);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_table_is_sound() {
        let t = table();
        assert!(t.problems().is_empty(), "{:?}", t.problems());
        assert_eq!(t.keys_for(K::Find), "/, Ctrl+F");
    }

    fn ev(sym: u32, ctrl: bool, alt: bool, shift: bool) -> KeyEv {
        KeyEv {
            sym,
            ctrl,
            shift,
            alt,
            logo: false,
            base: sym,
            ch: nirukit::shell::keysym_char(sym),
        }
    }

    #[test]
    fn modifiers_do_not_change_a_key_as_before() {
        let t = table();
        // Ctrl+Tab is Tab, Ctrl+Shift+Tab (ISO_Left_Tab) the view before.
        assert_eq!(
            lookup(&t, &ev(0xff09, true, false, false)),
            Some(K::NextView)
        );
        assert_eq!(
            lookup(&t, &ev(0xfe20, true, false, true)),
            Some(K::PrevView)
        );
        assert_eq!(
            lookup(&t, &ev(0xff09, true, false, true)),
            Some(K::PrevView)
        );
        // Ctrl with a digit switches views, as Alt and the bare digit do.
        assert_eq!(
            lookup(&t, &ev('3' as u32, true, false, false)),
            Some(K::View)
        );
        // Arrows with Shift, Ctrl or Alt move like the bare arrows.
        assert_eq!(lookup(&t, &ev(0xff54, false, false, true)), Some(K::Down));
        assert_eq!(lookup(&t, &ev(0xff52, true, false, false)), Some(K::Up));
        assert_eq!(lookup(&t, &ev(0xff51, false, true, false)), Some(K::Fold));
        assert_eq!(lookup(&t, &ev(0xff53, true, false, true)), Some(K::Unfold));
        assert_eq!(
            lookup(&t, &ev(0xff56, false, false, true)),
            Some(K::PageDown)
        );
        assert_eq!(lookup(&t, &ev(0xff0d, true, false, false)), Some(K::Act));
        assert_eq!(lookup(&t, &ev(0xff1b, false, false, true)), Some(K::Close));
        // Letters with Ctrl act as the letter (Ctrl+C notes, Ctrl+U update all).
        assert_eq!(
            lookup(&t, &ev('c' as u32, true, false, false)),
            Some(K::Notes)
        );
        assert_eq!(
            lookup(&t, &ev('u' as u32, true, false, false)),
            Some(K::UpdateAll)
        );
        // The standard keys still win.
        assert_eq!(
            lookup(&t, &ev('q' as u32, true, false, false)),
            Some(K::Quit)
        );
        assert_eq!(
            lookup(&t, &ev('r' as u32, true, false, false)),
            Some(K::Refresh)
        );
    }
}
