# NIRUSTORE

The update centre and app store of the NIRUX desktop: one retro window for
everything that can be updated or installed on a NIRUX computer. The
system packages of Debian, Ubuntu, Arch and Void, the NIRUX suite, the
NIRUX extras and Flatpak apps, in one list, with one big **Update all**.
In the live NIRUX theme colours with pixel-font headings and faint
scanlines, keyboard first, and fast.

**Status: alpha** · Part of the [NIRUX](https://github.com/nirucon/nirux) suite · [MIT License](LICENSE)

![NIRUSTORE](docs/screenshots/updates.png)

More screenshots: [the store](docs/screenshots/store.png),
[the fleet](docs/screenshots/fleet.png),
[search across every source](docs/screenshots/search.png),
[installed](docs/screenshots/installed.png),
[the plan before anything runs](docs/screenshots/confirm.png),
[the password, asked in the window](docs/screenshots/password.png),
[the result](docs/screenshots/done.png),
[history](docs/screenshots/history.png),
in [Carl Larsson](docs/screenshots/updates-niru-carl-larsson.png) and
[Nord](docs/screenshots/updates-niru-nord.png). They are taken by the GUI
test in a private X server with recorded package lists, so no real host
data is shown and nothing is installed.

## About

A NIRUX computer gets its software from four places: the distribution's
package manager, NIRUX itself (`nirux update`), the NIRUX extras
(`nirux extras`) and, on some computers, Flatpak. Each has its own
commands and its own idea of what is new. NIRUSTORE puts them in one
window: what can be updated, with sizes and what it means (a kernel, a
security fix, a phased Ubuntu update, an extra whose next version comes
with the next NIRUX release), what can be installed, and what is
installed.

It does not install anything itself. Every change goes through the tools
that already do it well, and NIRUSTORE shows the exact commands before
they run:

| What | How |
|---|---|
| Update all | `nirux update-reboot --no-power --yes`: system packages, then NIRUX, then the selected extras, stopping at the first failure (and `flatpak update` when there are Flatpak apps) |
| Update all, then restart or shut down | `nirux update-reboot --yes`, `nirux update-shutdown --yes` |
| The NIRUX release | `nirux update` |
| An extra (install or update) | `nirux extras install NAME` (the pinned, checksummed source) |
| Remove an extra | `nirux extras uninstall NAME` (its own uninstaller, your files stay) |
| Roll back NIRUX | `nirux rollback` |
| Some system packages (Debian, Ubuntu) | `sudo apt-get install --only-upgrade -y NAME...` |
| Some system packages (Arch) | `sudo pacman -Syu`: Arch does not support partial upgrades, and NIRUSTORE says so |
| Some system packages (Void) | `sudo xbps-install -Suy NAME...` |
| Install or remove a package | `apt-get install/remove`, `pacman -S --needed`/`-Rs`, `xbps-install -S`/`xbps-remove -R`, with the package manager's own question |
| Flatpak | `flatpak update`, `flatpak install`, `flatpak uninstall` |
| Without NIRUX | the distro's own full upgrade (`apt-get update` + `full-upgrade`, `pacman -Syu`, `xbps-install -Suy`) |

It is an optional NIRUX extra and draws its own window on X11 with the
toolkit of NIRUSETTINGS (x11rb, its own canvas, MIT-SHM, the 8x8 pixel font
from NIRUSID). It takes about 5.5 MB of memory, shows its first frame in
15 to 40 ms and uses no CPU at all while you are not touching it.

## Features

- **Instant start.** The last known state is kept in
  `~/.cache/nirustore/state.json` and shown in the first frame; every part
  (packages, installed, NIRUX, Flatpak) is checked again at once, each on
  its own thread, and replaces its part of the list when it answers. The
  window never waits for a package manager.
- **Updates**, grouped by source with counts and download sizes, and a
  summary at the top: "20 updates: NIRUX 0.12.394, 2 extras, 16 system
  packages (12 held back), 1 Flatpak app · 85.5 MB to download", a
  warning when a kernel or an earlier update needs a restart, and the state
  of the nightly update (`nirux autoupdate`).
- **Honest lists.** Ubuntu's phased updates, packages apt keeps back,
  pacman's ignored packages and extras that are installed but not
  selected are shown and marked, and left out of "update all", because the
  package manager would not install them today. An extra whose next pin
  arrives with the next NIRUX release says so (`WITH NIRUX 0.12.394`).
- **What a NIRUX release changes**, before you install it: the components
  that move (`niruwm 0.37.19 -> 0.37.20`) from the new release's manifest.
- **Release notes on demand** (`c`): the GitHub releases of a NIRUX
  component or extra between your version and the new one, or
  `apt-get changelog` for a Debian package. Fetched only when asked, kept
  in the cache.
- **Store**: the NIRUX extras with their descriptions (from the installed
  manual) and status, and type-to-search across the extras, the distro's
  repositories and Flatpak at once, fuzzy ("nsy" finds NIRUSYS), results
  as you type.
- **Installed**: NIRUX and its components, the extras, the packages you
  installed on purpose (`apt-mark showmanual`, `pacman -Qe`,
  `xbps-query -m`) and Flatpak apps; roll back NIRUX from here.
- **The run, in the window.** The commands run in a terminal NIRUSTORE
  owns: the log is shown live, with the step, a progress bar (apt's and
  pacman's own counts) and the phase (downloading, installing, building).
  When sudo or the package manager asks something, an answer line opens;
  a password is typed masked and goes straight to sudo through the
  terminal: never into a file, an argument or the environment. `t` runs
  the same plan in your own terminal instead.
- **Safe stop.** Ctrl+C stops a job the way a terminal does. While
  packages are being unpacked it asks twice, and closing the window while
  an update runs is refused once with an explanation.
- **What changed**: after a run the lists are checked again and compared:
  "Done in 3 min 12 s. Updated: NIRUX 0.12.393 -> 0.12.394, 4 system
  packages, nirusys 0.1.0", with `r` to roll NIRUX back and the restart
  hint when one is needed.
- **Fleet**: the NIRUX machines on your Tailscale network (from
  `nirux fleet --json`): online, locked, suite version and whether it is
  behind, health and what NPLAY plays on each. Asked only when the view
  opens; F5 asks again.
- **History**: every run with its commands, result, time and full log, and
  the reports of NIRUX's nightly update.
- **The live NIRUX theme**, exactly as NIRUSETTINGS follows it, and it
  recolours when the theme changes.
- **One window**: a second start raises the first (`nirustore --updates`
  opens it on the Updates view, for the bar and the launcher).

## Requirements

- X11 (any window manager; NIRUWM for the live theme)
- Debian, Ubuntu, Arch or Void (the distributions NIRUX supports)
- NIRUX for the suite and the extras; without it NIRUSTORE handles the
  system packages and Flatpak
- To build: Rust 1.85 or newer and a C compiler (`install.sh` installs them
  when missing)
- Optional: `checkupdates` (pacman-contrib, which NIRUX installs on Arch)
  for fresh Arch answers without root, `curl` for the newest NIRUX release
  and release notes, `flatpak`, `fc-match` to find the theme font

## Installation

NIRUX installs the prebuilt bundle from the GitHub release
(`nirustore-VERSION-x86_64-linux.tar.gz`, checked against the SHA-256 that
NIRUX pins): no cargo and no build, a few seconds. To install a
downloaded bundle yourself, unpack it and run
`./install.sh --prebuilt .` in its folder. The steps below build from
source.

Every release also publishes the program, its desktop entry and icon as separate
assets, a `nirux-app` file that tells NIRUX what each one is, and
`SHA256SUMS` over all assets. Newer NIRUX versions install these into a
program generation and update them with small deltas; the bundle stays for
older ones.

### With NIRUX

```sh
nirux extras install nirustore
nirux extras update            # later, for the extras you selected
```

NIRUX downloads the pinned source of a NIRUSTORE release, verifies it and
runs its `install.sh`, which builds it on the computer.

### Standalone

```sh
git clone https://github.com/nirucon/nirustore
cd nirustore
./install.sh                   # asks before installing build packages
./install.sh --yes             # installs them without asking
./install.sh --no-deps         # never installs system packages
```

`install.sh` installs the missing build packages (`cargo gcc` on Debian
and Ubuntu, `rust gcc` on Arch, `cargo gcc` on Void) with `sudo` after
asking, builds with `cargo build --release --locked` and installs
`~/.local/bin/nirustore`, its icon and
`~/.local/share/applications/nirustore.desktop` (with actions for Updates,
Store, Installed and Fleet). NIRUSTORE itself never runs as root.

## Usage

```sh
nirustore                      # the window, on Updates
nirustore --updates            # the same, also when it is already open
nirustore store                # open at a view: updates, store, installed, history, fleet
nirustore --check              # check and print what can be updated
nirustore --check --json       # the same as JSON (exit 10: updates waiting)
nirustore --check --offline    # without asking GitHub
```

### Keys

| Key | What it does |
|---|---|
| Tab, Shift+Tab, `1` to `6` | the views: Updates, Store, Installed, History, Run, Fleet |
| Up, Down, PageUp, PageDown, Home, End | move |
| Return | update the item (or the marked ones, or a group); install in Store |
| Space | mark an update; fold a group |
| Left, Right | fold and open a group |
| `u` | update all (with `r` or `s` in the plan: then restart or shut down) |
| Delete, `x` | remove (Store, Installed) |
| `c`, Ctrl+N, F2 | release notes or changelog of the selected item |
| `/`, Ctrl+F | filter Updates or Installed; in Store just type |
| F5, Ctrl+R | check everything again, GitHub too (in Fleet: ask the fleet again) |
| Ctrl+C | stop the running job (twice while packages install) |
| `?`, F1 | every key, in a help overlay (Esc closes it) |
| Ctrl+Q, Ctrl+W | quit |

In the plan: Return runs it, `t` runs it in your terminal, Esc cancels. In
Run: type an answer and Return sends it, PageUp and PageDown scroll the
log, `z` folds the steps, Return or Esc goes back when it is done.

Mouse: click a view, a row, the **Update all** button or the plan's
buttons; click a selected row to act on it; the wheel scrolls the list,
the details and the log.

## How it reads the system

Nothing is read with root, and nothing that only reads changes anything:

| | Debian, Ubuntu | Arch | Void |
|---|---|---|---|
| Updates | `apt list --upgradable` | `checkupdates` with a private database in `~/.cache/nirustore/pacman-db` (else `pacman -Qu`) | `xbps-install -Mun` (the repository index in memory) |
| Held back | `apt-get -s dist-upgrade` (phasing, kept back, new packages) | `[ignored]` | |
| Sizes | `apt-get --print-uris` | `pacman -Si` | the dry run |
| Restart needed | `/var/run/reboot-required` | the running kernel's modules are gone | the same |
| Installed | `apt-mark showmanual`, `dpkg-query` | `pacman -Qei` | `xbps-query -m`, `-l` |
| Search | `apt-cache search` | `pacman -Ss` | `xbps-query -Rs` |

NIRUX: the active generation's manifest in `~/.local/share/nirux/current`
(the release and each component), the `previous` generation,
`nirux extras list`, the manual's extras table, what waits in
`pending-system` and `wanted-packages`, `/etc/nirux/autoupdate.conf` and
the nightly reports in `/var/lib/nirux/autoupdate/`. The newest release
comes from NIRUX's and NIRUBAR's own caches or, at most once an hour, from
GitHub; when it is newer, its manifest and its extras pins are fetched once
and kept.

## Files and paths

| Path | What |
|---|---|
| `~/.cache/nirustore/state.json` | the last known state, shown at start |
| `~/.cache/nirustore/latest.json`, `manifest-*`, `extras-*.txt` | the newest NIRUX release, its manifest and extras pins |
| `~/.cache/nirustore/notes/` | release notes already fetched |
| `~/.cache/nirustore/pacman-db/` | the private database of `checkupdates` (Arch) |
| `~/.local/state/nirustore/history.jsonl` | every run: what, when, the commands, the result |
| `~/.local/state/nirustore/logs/` | the logs of the newest 30 runs |

`NIRUSTORE_ROOT` moves the system files it reads under another folder and
`NIRUSTORE_DISTRO` (debian, arch, void) overrides the detection (tests),
`NIRUSTORE_OFFLINE=1` never asks GitHub, `NIRUSTORE_TRACE=1` prints what
happens, `NIRUSTORE_TIMING=1` the time to the first frame.

## How it works

One thread draws; every check, search and download runs on a short-lived
thread and wakes the window through an eventfd. The window sleeps in
`poll()` with no timer at all while nothing happens: a spinner turns only
while something is checked, the clock of a run ticks once a second only
while it runs. The picture is drawn in tiles straight into a MIT-SHM
segment.

The checks are written against one small trait (`Sys`: run a read-only
command, read a file), so the tests run them on recorded outputs of all
three distributions. A plan is a list of steps that becomes one shell
script with marker lines; it runs in a pseudo-terminal NIRUSTORE owns, so
sudo, apt and pacman see a real terminal, and Ctrl+C reaches them even
when they run as root.

## Performance

Measured by `tests/xvfb.sh` in a private Xvfb (release build, 1200x760):

| | |
|---|---|
| first frame | 15 to 40 ms (the cached state, before any check answers) |
| memory | about 5.5 MB resident |
| CPU while idle | 0.00 % |
| binary | 1.7 MB |
| a full check (`--check --offline`, Ubuntu 24.04) | about 1.4 s, all of it in apt, off the window's thread |

## Testing

```sh
cargo test                     # parsers on recorded outputs, plans, terminal, console
sh tests/xvfb.sh target/release/nirustore 95
NIRUSTORE_SHOTS=docs/screenshots sh tests/xvfb.sh target/release/nirustore 95
```

The unit tests check the parsers of all three distributions on recorded
outputs (Debian and Ubuntu ones recorded on a real Ubuntu 24.04, read
only), the NIRUX state with and without a newer release, the plans for
every action on every distribution, the fuzzy search, the console (escape
codes, progress, prompts) and a real pseudo-terminal with a hidden answer
and Ctrl+C. `tests/xvfb.sh` drives the window in a private X server with
HOME and every XDG folder in a temporary directory and stand-ins for
nirux, sudo, apt, flatpak and curl, through a whole "update all" with the
password typed in the window, and checks that the password is written
nowhere.

## Uninstall

```sh
./uninstall.sh                 # the program, desktop entry and icon
./uninstall.sh --purge         # also its cache and history
```

## Status, disclaimer and how it's made

**Status: alpha.** It passes its tests; it has not yet updated a real
NIRUX computer of mine.

NIRUX and every niru* project are made by me, Nicklas Rudolfsson
([@nirucon](https://github.com/nirucon)), for me. They are tailored to my own
needs, preferences and workflows, on my own machines. If they fit yours too,
that's a nice bonus.

- **Free and open source.** Anyone is free to use, study, change and share
  it under the [MIT License](LICENSE).
- **No guarantees.** There is no warranty of any kind. Use it at your own
  risk, read what you install and keep backups of anything that matters.
- **How it's made.** Some of these projects I built from scratch by hand. In
  more recent releases I have used Claude, Anthropic's AI, to do much of the
  heavy lifting under my direction: I decide what to build and how it should
  behave, and I test it on my own machines. It saves me a lot of time, and
  the result is quite OK.
- **Alpha, beta, dev, and maybe forever.** Most things here are alpha, beta
  or dev, and may stay that way. Maybe one day there will be a real stable
  release, but given how fast development moves, and how I am as a person,
  maybe never :)

| Label | Meaning |
|---|---|
| dev | Under active construction; may not build, install or work yet. |
| alpha | Works on my machines, but incomplete or rough; expect breaking changes. |
| beta | In daily use on my machines and mostly complete; rough edges remain. |

## License

MIT License, see [LICENSE](LICENSE). Copyright (c) 2026 Nicklas Rudolfsson.

The window toolkit comes from NIRUSETTINGS and NIRUSYS, the pixel font from
NIRUSID, all made for NIRUX. The icon is made for NIRUSTORE.
