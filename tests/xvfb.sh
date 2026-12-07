#!/bin/sh
# X11 end-to-end checks in a private Xvfb, with HOME and every XDG folder in
# a temporary directory and a fake system root (NIRUSTORE_ROOT), so no real
# configuration, package or account is ever touched. Stand-ins for nirux,
# sudo, apt, apt-get, apt-cache, apt-mark, dpkg-query, flatpak and curl
# answer with recorded outputs and log what they are asked; the sudo
# stand-in asks for a password with echo off, like the real one, and logs
# only its length. Nothing real is installed or updated.
#
# Checked: --version, --check, the first frame, memory and idle CPU, the
# cached start, the views, type-to-search across sources, release notes on
# demand, the fleet view (nirux fleet --json, only when opened),
# "update all" through nirux with the password typed in the window
# (and never written anywhere), the result and history, a refused close and
# a guarded Ctrl+C while packages install, a second start raising the
# first, and the live theme in three themes.
#
#   tests/xvfb.sh PATH/TO/nirustore [DISPLAY_NUMBER]
#
# With NIRUSTORE_SHOTS=DIR it also takes the README screenshots.
set -eu
BIN=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
HERE=$(cd "$(dirname "$0")/.." && pwd)
N=${2:-95}
D=:$N
SB=$(mktemp -d)
PIDS=""
cleanup() {
    if [ -n "${NIRUSTORE_TEST_LOG:-}" ] && [ -f "$SB/err" ]; then cp "$SB/err" "$NIRUSTORE_TEST_LOG"; fi
    for p in $PIDS; do kill "$p" 2>/dev/null || true; done
    rm -rf "$SB"
}
trap cleanup EXIT INT TERM
fail() { echo "FAIL: $*" >&2; tail -5 "$SB/calls.log" >&2 2>/dev/null; grep -v 'trace|frame\|trace|fps' "$SB/err" 2>/dev/null | tail -25 >&2 || true; exit 1; }

export HOME="$SB/home" XDG_CONFIG_HOME="$SB/config" XDG_DATA_HOME="$SB/data" \
    XDG_CACHE_HOME="$SB/cache" XDG_STATE_HOME="$SB/state" XDG_RUNTIME_DIR="$SB/run" \
    NIRUSTORE_ROOT="$SB/root" NIRUSTORE_OFFLINE=1
unset DBUS_SESSION_BUS_ADDRESS WAYLAND_DISPLAY NIRUX_PREFIX NIRUSTORE_DISTRO || true
F="$HERE/tests/fixtures"
S="$SB/st"
mkdir -p "$HOME" "$XDG_CONFIG_HOME/niruwm" "$XDG_CACHE_HOME/nirustore" "$XDG_STATE_HOME" \
    "$XDG_RUNTIME_DIR" "$SB/bin" "$S" "$SB/root/etc/nirux" "$SB/root/var/run" \
    "$SB/root/var/lib/nirux/autoupdate" "$SB/root/usr/libexec" \
    "$HOME/.local/share/nirux/generations/0.12.393-Xy" "$HOME/.local/share/nirux/generations/0.12.392-Ab"
chmod 700 "$XDG_RUNTIME_DIR"
printf 'theme = "niru-noir"\n' > "$XDG_CONFIG_HOME/niruwm/config.toml"
printf 'ID=debian\nPRETTY_NAME="Debian GNU/Linux 13 (trixie)"\n' > "$SB/root/etc/os-release"
G="$HOME/.local/share/nirux/generations/0.12.393-Xy"
cp "$F/nirux/manifest" "$G/manifest"
mkdir -p "$G/manual"; cp "$F/nirux/12-extras.md" "$G/manual/12-extras.md"
ln -s "$G" "$HOME/.local/share/nirux/current"
ln -s "$HOME/.local/share/nirux/generations/0.12.392-Ab" "$HOME/.local/share/nirux/previous"
printf 'enabled=yes\nuser=tester\nwindow=03:00-05:00\n' > "$SB/root/etc/nirux/autoupdate.conf"
: > "$SB/root/usr/libexec/nirux-autoupdate"
printf 'NIRUX nightly update: testhost · 2026-11-27 03:12 · updated · OK\n' > "$SB/root/var/lib/nirux/autoupdate/report-20261127-031200.txt"
printf 'NIRUX nightly update: testhost · 2026-11-28 03:09 · nothing new · OK\n' > "$SB/root/var/lib/nirux/autoupdate/report-20261128-030900.txt"
cp "$SB/root/var/lib/nirux/autoupdate/report-20261128-030900.txt" "$SB/root/var/lib/nirux/autoupdate/latest"
# The newest release, as GitHub answered earlier.
printf '{"version":"0.12.394","checked":1}' > "$XDG_CACHE_HOME/nirustore/latest.json"
sed 's/^suite .*/suite 0.12.394/; s/^niruwm .*/niruwm 0.37.20/; s/^nirubar .*/nirubar 0.35.1/' "$F/nirux/manifest" > "$XDG_CACHE_HOME/nirustore/manifest-0.12.394"
printf 'nirusys nirusys 0.1.2 %064d\n' 0 > "$XDG_CACHE_HOME/nirustore/extras-0.12.394.txt"
# The state the stand-ins read and the update changes.
cp "$F/debian/apt-list-upgradable.txt" "$S/upgradable"
cp "$F/debian/apt-get-s-dist-upgrade.txt" "$S/simulate"
printf 'NAME         PINNED    INSTALLED    SELECTED\nnirunote     1.0.0     1.0.0        yes\nnirusys      0.1.0     0.0.9        yes\nniruamp      0.7.1     0.7.0        no\nnplay        2.0.2     -            no\nnirusid      0.1.1     -            no\n' > "$S/extras"

stand() { # NAME BODY
    printf '#!/bin/sh\necho "$(basename "$0") $*" >> "%s/calls.log"\nS=%s\nF=%s\n%s\n' "$SB" "$S" "$F" "$2" > "$SB/bin/$1"
    chmod +x "$SB/bin/$1"
}
stand sudo 'printf "[sudo] password for tester: "; stty -echo; IFS= read -r p; stty echo; echo
echo "sudo got ${#p} chars" >> "$S/../calls.log"
[ "$p" = hunter2 ] || { echo "Sorry, try again."; exit 1; }
[ "$1" = -v ] && exit 0
exec "$@"'
stand apt 'case "$*" in "list --upgradable") cat "$S/upgradable" ;; esac'
stand apt-get 'case "$*" in
*"-s "*) cat "$S/simulate" ;;
*--print-uris*) cat "$F/debian/apt-print-uris.txt" ;;
*changelog*) printf "distro-info (1.7ubuntu0.1) noble; urgency=medium\n\n  * New upstream data.\n" ;;
"install --only-upgrade"*) echo "Reading package lists..."; echo "Unpacking a (2) ..."; sleep 30 ;;
*) echo "apt-get stand-in: $*" ;;
esac'
stand apt-cache 'cat "$F/debian/apt-cache-search-mpv.txt"; printf "mpv - video player based on MPlayer/mplayer2\n"'
stand apt-mark 'cat "$F/debian/apt-mark-showmanual.txt"'
stand dpkg-query 'case "$2" in
*Installed-Size*) cat "$F/debian/dpkg-query.txt" ;;
*Status-Abbrev*) printf "ii \tmpv\t0.37.0-2\n" ;;
*) shift 2; for n in "$@"; do printf "%s\tSummary of %s\n" "$n" "$n"; done ;;
esac'
stand flatpak 'case "$1" in
list) printf "Firefox\torg.mozilla.firefox\t133.0\t250.1 MB\tflathub\n" ;;
remote-ls) printf "Firefox\torg.mozilla.firefox\t133.0.3\t80.2 MB\n" ;;
search) printf "Celluloid\tio.github.celluloid_player.Celluloid\t0.27\tflathub\tPlay videos with mpv\n" ;;
update) echo "Updating org.mozilla.firefox"; echo "Updates complete." ;;
esac'
stand curl 'case "$*" in
*releases?per_page*) cat "$F/nirux/releases.json" ;;
*) exit 22 ;;
esac'
stand nirux 'case "$1 ${2:-}" in
"--version "*) echo "NIRUX 0.12.393" ;;
"extras list") cat "$S/extras" ;;
"update-reboot "*|"update-shutdown "*)
  sudo -v || { echo "nirux: sudo authentication failed" >&2; exit 1; }
  echo; echo "Updating system packages (debian)…"
  echo "2 upgraded, 0 newly installed, 0 to remove and 12 not upgraded."
  echo "Get:1 http://deb.example/debian trixie/main distro-info 1.7ubuntu0.1 [20 kB]"
  sleep 0.5; echo "Unpacking distro-info (1.7ubuntu0.1) ..."; echo "Setting up distro-info (1.7ubuntu0.1) ..."
  sleep 0.5; echo "Setting up libsqlite3-0 (3.45.1-1ubuntu2.9) ..."
  echo; echo "Updating NIRUX components…"; echo "Downloading nirux 0.12.394..."; sleep 0.5
  sed -i "s/^suite .*/suite 0.12.394/" "$HOME/.local/share/nirux/current/manifest"
  echo; echo "Updating selected NIRUX extras…"; echo "Installing nirusys 0.1.0 (the vendor installer may ask for confirmation)."
  echo "   Compiling nirusys v0.1.0"; sleep 0.5; echo "Installed nirusys 0.1.0"
  sed -i "s/^nirusys .*/nirusys      0.1.0     0.1.0        yes/" "$S/extras"
  grep -v -e distro-info -e libsqlite3 -e example-tool "$S/upgradable" > "$S/u2"; mv "$S/u2" "$S/upgradable"
  grep -v -e "^Inst" "$S/simulate" > "$S/s2"; mv "$S/s2" "$S/simulate"
  echo; echo "Updates completed. Power action skipped (--no-power)." ;;
"rollback "*) echo "switched" ;;
"fleet --json") sleep 0.5; cat "$F/nirux/fleet.json" ;;
esac'
export PATH="$SB/bin:$PATH"
[ "$(command -v sudo)" = "$SB/bin/sudo" ] || fail "the sudo stand-in is not first on PATH"
calls() { grep -c -- "$1" "$SB/calls.log" 2>/dev/null || true; }

# ── The command line ─────────────────────────────────────────────────
"$BIN" --version | grep -q '^NIRUSTORE 0\.' || fail "--version"
"$BIN" --help | grep -q -- '--updates' || fail "--help"
set +e; "$BIN" --check --offline > "$SB/check"; st=$?; set -e
[ "$st" = 10 ] || fail "--check exit $st"
grep -q '^NIRUX$' "$SB/check" || fail "--check has no NIRUX group"
grep -q 'nirux .*0.12.393 -> 0.12.394' "$SB/check" || fail "--check: no NIRUX update"
grep -q 'nirusys .*0.0.9 -> 0.1.2 .*WITH NIRUX 0.12.394' "$SB/check" || fail "--check: nirusys pin with the next NIRUX"
grep -q 'restart' "$SB/check" && fail "a restart without a flag file"
"$BIN" --check --offline --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["distro"]=="Debian" and len(d["updates"])>15, d' || fail "--check --json"
[ -f "$XDG_CACHE_HOME/nirustore/state.json" ] || fail "no cache written"
echo "command line ok"
: > "$SB/root/var/run/reboot-required"
printf 'linux-image-6.12.9-amd64\n' > "$SB/root/var/run/reboot-required.pkgs"

Xvfb "$D" -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 &
PIDS="$PIDS $!"
export DISPLAY="$D"
sleep 1

wait_for() { # PATTERN [TENTHS]
    n=0
    while ! grep -q -- "$1" "$SB/err" 2>/dev/null; do
        n=$((n + 1)); [ $n -lt "${2:-80}" ] || fail "no '$1'"; sleep 0.1
    done
}
count() { grep -c -- "$1" "$SB/err" 2>/dev/null || true; }
k() { xdotool key --delay 40 "$@"; sleep 0.25; }
typ() { xdotool type --delay 40 "$1"; sleep 0.3; }
ticks() { awk '{print $14+$15}' "/proc/$1/stat"; }

# ── The window ───────────────────────────────────────────────────────
NIRUSTORE_TIMING=1 NIRUSTORE_TRACE=1 "$BIN" 2>"$SB/err" &
A=$!
PIDS="$PIDS $A"
wait_for 'first frame after' 50
ms=$(sed -n 's/.*first frame after \([0-9.]*\) ms.*/\1/p' "$SB/err" | head -1)
[ "${ms%.*}" -lt 1000 ] || fail "first frame took $ms ms"
wait_for 'trace|refresh|done' 100
W=$(xdotool search --pid "$A" | head -1)
[ -n "$W" ] || fail "no window"
xdotool windowmove "$W" 0 0; xdotool windowsize "$W" 1200 760; sleep 0.5
xdotool windowfocus --sync "$W" 2>/dev/null || true
echo "first frame ${ms} ms"
sleep 2
a=$(ticks $A); t0=$(date +%s%N); sleep 5; b=$(ticks $A); t1=$(date +%s%N)
rss=$(awk '/VmRSS/ {print $2}' "/proc/$A/status")
hz=$(getconf CLK_TCK)
cpu=$(awk -v d=$((b - a)) -v hz="$hz" -v ns=$((t1 - t0)) 'BEGIN { printf "%.2f", d / hz / (ns / 1e9) * 100 }')
echo "idle: cpu ${cpu} % of one core, rss ${rss} kB"
[ "$rss" -lt 40000 ] || fail "memory $rss kB"
awk -v c="$cpu" 'BEGIN { exit !(c < 0.5) }' || fail "idle cpu $cpu %"
grep -q 'trace|part|Nirux|ok|true|updates|3' "$SB/err" || fail "NIRUX part: suite, nirusys and niruamp"
grep -q 'trace|part|Flatpak|ok|true|updates|1' "$SB/err" || fail "Flatpak part"

shot() { # NAME
    [ -n "${NIRUSTORE_SHOTS:-}" ] || return 0
    mkdir -p "$NIRUSTORE_SHOTS"
    eval "$(xwininfo -id "$W" | awk '/Absolute upper-left X:/ {print "X=" $4} /Absolute upper-left Y:/ {print "Y=" $4} /Width:/ {print "WW=" $2} /Height:/ {print "HH=" $2}')"
    sleep 0.6
    ffmpeg -loglevel error -y -f x11grab -draw_mouse 0 -video_size "${WW}x${HH}" -i "$D+$X,$Y" -frames:v 1 "$NIRUSTORE_SHOTS/$1.png"
}
xdotool mousemove 400 22

# Updates: the NIRUX release first; its notes on demand.
k c
wait_for 'trace|notes|done|Nirux:nirux|' 50
[ "$(calls 'curl')" -ge 1 ] || fail "no notes asked"
shot updates
# Store: the extras, then a search across extras, apt and Flatpak.
k 2
wait_for 'trace|view|store'
k Down Down Down
shot store
typ "mpv"
wait_for 'trace|search|done' 50
sleep 0.4
grep -q 'apt-cache search mpv' "$SB/calls.log" || fail "apt-cache not searched"
grep -q 'flatpak search' "$SB/calls.log" || fail "flatpak not searched"
k Down
shot search
k Escape Escape
# Installed.
k 3
wait_for 'trace|view|installed'
k Down Down Down
shot installed

# Fleet: asked only when the view opens, on a worker thread.
[ "$(calls 'nirux fleet')" = 0 ] || fail "the fleet was asked before its view opened"
k 6
wait_for 'trace|view|fleet'
wait_for 'trace|fleet|done|5' 50
[ "$(calls 'nirux fleet --json')" = 1 ] || fail "nirux fleet --json not asked once"
k Down
shot fleet
k F5
wait_for 'trace|fleet|start' 20
n=0; while [ "$(count 'trace|fleet|done|5')" -lt 2 ]; do n=$((n + 1)); [ $n -lt 50 ] || fail "F5 did not ask the fleet again"; sleep 0.1; done
[ "$(calls 'nirux fleet --json')" = 2 ] || fail "F5 in Fleet did not ask once more"
echo "fleet ok"

# Update all: the plan, then the password typed in the window.
k 1
wait_for 'trace|view|updates'
k u
wait_for 'trace|confirm|Update everything'
shot confirm
k Return
wait_for 'trace|job|start|Update everything'
wait_for 'trace|prompt|secret' 60
shot password
typ "hunter2"
k Return
wait_for 'trace|job|exit|0|' 100
wait_for 'trace|job|summary|Done in' 100
grep -q 'trace|job|summary|.*Updated: NIRUX 0.12.393 -> 0.12.394, 4 system packages, nirusys 0.1.0' "$SB/err" || fail "summary: $(grep 'job|summary' "$SB/err")"
grep -q 'sudo got 7 chars' "$SB/calls.log" || fail "the password did not reach sudo"
grep -q 'nirux update-reboot --no-power --yes' "$SB/calls.log" || fail "update-reboot not run"
grep -q 'flatpak update -y --noninteractive' "$SB/calls.log" || fail "flatpak not updated"
if grep -rq hunter2 "$SB/state" "$SB/cache" "$SB/err" "$SB/calls.log" 2>/dev/null; then fail "the password was written somewhere"; fi
[ -s "$XDG_STATE_HOME/nirustore/history.jsonl" ] || fail "no history"
ls "$XDG_STATE_HOME/nirustore/logs/"*.log >/dev/null 2>&1 || fail "no log kept"
shot done
echo "update all ok"
k Return
k 4
wait_for 'trace|view|history'
k Down
shot history

# A job that installs: a close is refused, Ctrl+C asks twice.
k 1
k slash; typ "snapd"
k Return
wait_for 'trace|confirm|Update snapd' 30
k Return
wait_for 'trace|prompt|secret' 60
typ "hunter2"; k Return
sleep 1.2
k ctrl+q
wait_for 'trace|close|refused'
kill -0 $A || fail "closed while a job ran"
k ctrl+c
wait_for 'Ctrl+C again to stop anyway'
k ctrl+c
wait_for 'trace|job|interrupt'
n=0; while [ "$(count 'trace|job|exit')" -lt 2 ]; do n=$((n + 1)); [ $n -lt 60 ] || fail "Ctrl+C did not stop the job"; sleep 0.1; done
grep -q 'trace|job|summary|Stopped' "$SB/err" || wait_for 'trace|job|summary|Stopped' 60
echo "guarded stop ok"
k Escape
k Escape

# A second start raises the first.
NIRUSTORE_TRACE=1 "$BIN" --updates 2>"$SB/err2" || true
grep -q 'trace|instance|raised' "$SB/err2" || fail "second start did not raise"

# The live theme, in two more themes.
for t in niru-carl-larsson niru-nord; do
    sed -i "s/^theme = .*/theme = \"$t\"/" "$XDG_CONFIG_HOME/niruwm/config.toml"
    wait_for "trace|theme|$t" 40
    k 1; k Home Down
    shot "updates-$t"
done
k 2; shot "store-niru-nord"
echo "themes ok"
k ctrl+q
n=0; while kill -0 $A 2>/dev/null && [ $n -lt 30 ]; do sleep 0.1; n=$((n + 1)); done
kill -0 $A 2>/dev/null && fail "Ctrl+Q did not quit"
echo "all GUI checks passed"
