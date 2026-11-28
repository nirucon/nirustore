# Changelog

# NIRUSTORE 0.1.0

The first release: the update centre and app store of the NIRUX desktop.

- **One window, four views**: Updates, Store, Installed and History, and
  Run while a job runs. The last known state is shown in the first frame
  (`~/.cache/nirustore/state.json`); packages, installed packages, NIRUX
  and Flatpak are checked again at once, each on its own thread.
- **Every source in one list**: the system packages of Debian, Ubuntu,
  Arch and Void, the NIRUX release, the NIRUX extras and Flatpak apps,
  grouped, with download sizes, a summary and one **Update all**
  (`nirux update-reboot --no-power --yes`, then restart or shut down if
  asked). Without NIRUX, the distro's own full upgrade.
- **Read without root**: `apt list --upgradable` and `apt-get -s`,
  `checkupdates` with a private database, `xbps-install -Mun`.
- **Marked honestly**: kernels (restart afterwards), security updates,
  Ubuntu's phased updates, packages apt keeps back, pacman's ignored
  packages, extras not selected for updates, and extras whose next pin
  comes with the next NIRUX release. A restart left by an earlier update is
  shown.
- **What a NIRUX release changes** (its manifest) and **release notes on
  demand** (GitHub releases between two versions, `apt-get changelog`).
- **Store**: the NIRUX extras with descriptions and status, and fuzzy
  type-to-search across the extras, the distro's repositories and Flatpak.
- **Installed**: NIRUX and its components, the extras, the packages
  installed on purpose and Flatpak apps; remove, and roll NIRUX back.
- **Runs in the window**: the plan's commands are shown first, then run in
  a pseudo-terminal NIRUSTORE owns, with a live log, steps, progress and
  phase. sudo's password and the package manager's questions are answered
  in the window; the password goes only to the terminal. `t` runs the plan
  in your own terminal instead. Ctrl+C stops a job (twice while packages
  install); closing during an update is refused once.
- **After a run**: what changed, the rollback and restart hints, and the
  history with every log; the nightly update's reports too.
- `nirustore --updates` opens on the Updates view (a second start raises
  the first), `nirustore --check [--json] [--offline]` prints what can be
  updated.
- The live NIRUX theme, MIT-SHM tiles, no timer while idle: about 5.5 MB of
  memory and 15 to 40 ms to the first frame.
