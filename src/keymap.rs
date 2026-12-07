//! NIRUSTORE's keys: one table for what a key does and for the help
//! overlay (`?`, `F1`), so the two cannot drift apart. The suite's standard
//! keys come first; the keys NIRUSTORE had before stay as aliases.
use nirukit::keys::{Keymap, Standard};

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
            "Check everything again, GitHub too",
        )
        .bind("Tab", K::NextView, "The next view")
        .bind("Shift+Tab", K::PrevView, "The view before")
        .bind(
            "1, ~2, ~3, ~4, ~5, ~Alt+1, ~Alt+2, ~Alt+3, ~Alt+4, ~Alt+5",
            K::View,
            "A view: 1 Updates, 2 Store, 3 Installed, 4 History, 5 Run",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_table_is_sound() {
        let t = table();
        assert!(t.problems().is_empty(), "{:?}", t.problems());
        assert_eq!(t.keys_for(K::Find), "/, Ctrl+F");
    }
}
