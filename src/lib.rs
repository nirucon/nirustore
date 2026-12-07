//! NIRUSTORE library: what can be updated and installed on this computer
//! (the distro's packages, the NIRUX suite and its extras, Flatpak), the
//! commands that do it, and the terminal they run in. The window lives in
//! the binary (`src/main.rs`, `src/app.rs`, `src/draw.rs`, `src/gui`).
pub mod catalog;
pub mod check;
pub mod console;
pub mod distro;
pub mod flatpak;
pub mod fleet;
pub mod fuzzy;
pub mod history;
pub mod model;
pub mod nirux;
pub mod notes;
pub mod paths;
pub mod plan;
pub mod pty;
pub mod sys;
pub mod version;
