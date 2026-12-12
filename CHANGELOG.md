# Changelog

# NIRUSTORE 0.3.0 (2026-12-12)

Nirufont via NIRUKIT 0.11.0; old fonts remain the fallback. The text is
drawn in Nirufont Mono (NIRUKIT's font pattern: Nirufont Mono,
JetBrainsMono Nerd Font, JetBrains Mono, DejaVu Sans Mono) when Nirufont
is installed; without it the app looks as before. A `font_path` the user
set still wins.

# NIRUSTORE 0.2.0 (2026-12-07)

The suite's key standard and look from NIRUKIT 0.6.0 (`nirukit::keys`,
`nirukit::look`); needs NIRUKIT 0.6.0.

- `?` and `F1` open a help overlay with every key, drawn from the same key
  table the keys are dispatched from. `?` used to put a one-line summary in
  the status line (the footer still shows the hints of the view). Where
  text is typed (Run, the search field) `?` types and F1 shows the keys.
  `Esc`, `?`, `F1` or a click outside closes the overlay.
- `Ctrl+F` focuses the filter, like `/`; `Ctrl+W` quits, like `Ctrl+Q`.
- All earlier keys keep working (F5 and Ctrl+R, Tab, `1` to `5` and
  Alt+`1` to `5`, `u`, Delete and `x`, `c`, Ctrl+N and F2, Esc). As
  before, Ctrl and Alt do not change a key (Ctrl+Tab is Tab, Ctrl+2
  switches to Store, Ctrl+Down moves) and Shift does not change an arrow
  key.
- HiDPI: text, rows, the header, tabs, the search field and the Update
  all button follow the suite's scale (`NIRU_UI_SCALE`, `ui_scale` in
  `~/.config/niruwm/appearance.toml`, else `Xft.dpi`); at scale 1 nothing
  changes.
- A job that cannot start reads "Could not start the job: REASON".
- New **Fleet** view (`6`, or `nirustore fleet`, and a desktop action): the
  NIRUX machines of the tailnet as `nirux fleet --json` reports them, a row
  each: online or offline, the suite version (behind marked with the
  latest release), health, what NPLAY plays, and LOCKED and RELOGIN tags.
  The details show the session, uptime, last update, disk, failed units and,
  for an offline host, the version it was last seen with. The fleet is asked
  on a worker thread only when the view opens (and again with F5), so a
  normal start costs nothing more; `/` filters the hosts. Without NIRUX, or
  with a NIRUX too old for `nirux fleet --json`, the view says so. The newer
  fields (`playing`, `session_seconds`, `session_ok_seconds_ago`, `lan`) are
  optional, so older NIRUX versions still show the rest.
- The tabs narrow when six do not fit the window; the existing keys and
  views are unchanged (`5` is still Run while a job is shown).

# NIRUSTORE 0.1.4

- Built on NIRUKIT 0.5.0 (was 0.1.0), the shared toolkit of the NIRUX GUI apps.
- Releases also publish the program, its desktop entry and icon as separate assets
  with `SHA256SUMS` over every asset and a `nirux-app` descriptor, so
  NIRUX can stage the app into a program generation and update it with
  zstd deltas. The prebuilt bundle and its `.sha256` are still published
  for older NIRUX installers; `tools/bundle.sh` builds and checks both and
  packs the bundle with normalised file modes.

# NIRUSTORE 0.1.3

- The window toolkit (canvas, text, pixel font, theme, window and event
  loop) now comes from NIRUKIT 0.1.0, the crate shared by the NIRUX GUI
  apps, instead of a copy of its own. A fix there reaches every app at
  once. The window looks the same pixel for pixel (checked with golden
  images in three themes).

# NIRUSTORE 0.1.2

Notes for every version.

- Release notes ("c") also cover versions whose GitHub release was cleaned
  up: NIRUX repositories keep only their two newest releases, so versions in
  between are described by their release commits ("1.2.3: what changed").
- The tests no longer read the NIRUX caches of the machine they run on.

# NIRUSTORE 0.1.1

Prebuilt.

- Every release now carries a prebuilt x86_64 Linux bundle,
  `nirustore-VERSION-x86_64-linux.tar.gz` with its `.sha256`. It is built on
  Debian 12 and needs glibc 2.36 or newer (Debian 12 and 13, Arch, Void
  glibc). NIRUX installs it in seconds instead of building with cargo.
- `./install.sh --prebuilt DIR` installs an unpacked bundle after checking
  every file against its MANIFEST, with the same files and steps as before.
  Plain `./install.sh` still builds from source.
- `tools/bundle.sh` makes the bundle; the release workflow runs it for
  every tag.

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
