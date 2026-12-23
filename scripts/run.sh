#!/usr/bin/env bash
# Start Octachrome on the Maschine MK3 with one command, from anywhere. `scripts/install.sh` installs
# this script as the `octachrome` command, so everything below works as `octachrome …` too.
#
#   octachrome                       build if anything changed, free the MK3, play
#   octachrome -l                    also print every control event (is PLAY arriving?)
#   octachrome -s                    also print how much the screens send each second
#   octachrome -r                    reset the MK3 on the USB bus first (a stuck device)
#   octachrome -t matte              anything else goes to `octachrome run` (a theme, --script f.ocs)
#   octachrome sim [-s 8] [-o out]   no MK3: a simulated one plays, out/out.wav and screen captures
#   octachrome sim --script f.ocs    the same with your own script
#   octachrome hw-test               with the MK3: a rainbow on the pads, a frame on both screens, every event printed
#   octachrome usb-reset             reset a stuck MK3
#   octachrome build                 only build
#
# To play, it closes what gets in the way of the MK3 (a previous octachrome, and NI's background
# services, which hold the screens), waits for the MK3 to appear on USB, and starts. Ctrl-C closes
# Octachrome. To get NI's software back afterwards, open Native Access or Maschine again.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
bin="$root/target/release/octachrome"

log=0 stats=0 reset=0
# Our options come first; everything after them (-t chrome, --script f) goes to octachrome.
while [ $# -gt 0 ]; do
  case "$1" in
    -l) log=1; shift ;;
    -s) stats=1; shift ;;
    -r) reset=1; shift ;;
    -h|--help) awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"; exit 0 ;;
    *) break ;;
  esac
done

# What to do: play (the default), a command that needs no MK3, or one that needs it free.
mode=play
case "${1:-}" in
  run) shift ;;
  build) mode=build; shift ;;
  sim|help) mode=plain ;;
  hw-test|calib|usb-reset) mode=device ;;
esac

# Rust: rustup puts it here, and a fresh terminal may not have it on the PATH.
# shellcheck disable=SC1091
[ -f "${CARGO_HOME:-$HOME/.cargo}/env" ] && . "${CARGO_HOME:-$HOME/.cargo}/env"
if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found. Install Octachrome with scripts/install.sh (it installs Rust too)." >&2
  exit 1
fi

step() { [ "$mode" = plain ] || printf '\n== %s\n' "$1"; }

# A 64-bit ARM Linux builds for its own processor: .cargo/config.toml asks for the Pi 5's, which a
# Pi 4 (or another board) cannot run. (Cross-compiling for the Pi is scripts/build-pi.sh.)
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = aarch64 ] && [ -z "${RUSTFLAGS:-}" ]; then
  export RUSTFLAGS="-C target-cpu=native"
fi

# Which code plays: the clone as it is. A clean main is brought up to GitHub's main first; any other branch, or local
# changes, are said out loud, so that an old branch is never taken for what is on GitHub (2026-12-17: a clone left on
# a work branch played code of the morning all afternoon).
if [ "$mode" != plain ] && git -C "$root" rev-parse --git-dir >/dev/null 2>&1; then
  branch="$(git -C "$root" rev-parse --abbrev-ref HEAD)"
  git -C "$root" -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=5 fetch -q origin main 2>/dev/null || true
  if [ "$branch" = main ] && [ -z "$(git -C "$root" status --porcelain --untracked-files=no)" ]; then
    git -C "$root" merge -q --ff-only origin/main 2>/dev/null || true
  fi
  behind="$(git -C "$root" rev-list --count HEAD..origin/main 2>/dev/null || echo '?')"
  step "Code: $branch, $(git -C "$root" log -1 --format='%h of %cd' --date=format:'%Y-%m-%d %H:%M')"
  if [ "$branch" != main ] || [ "$behind" != 0 ]; then
    echo "   WARNING: this is not GitHub's main (branch $branch, $behind commits behind it): what plays is not what is published." >&2
    echo "   To play main: git -C \"$root\" switch main && git -C \"$root\" pull --ff-only" >&2
  elif [ -n "$(git -C "$root" status --porcelain --untracked-files=no)" ]; then
    echo "   with local changes (git -C \"$root\" status)" >&2
  fi
fi

step "Building"
quiet=--quiet
[ "$mode" = build ] && quiet=
# Cargo runs from the clone, so that its rust-toolchain.toml applies.
(cd "$root" && cargo build --release -p octachrome $quiet) || { echo "the build failed (the reason is above)" >&2; exit 1; }
[ "$mode" = build ] && { echo "built: $bin"; exit 0; }
[ "$mode" = plain ] && exec "$bin" "$@"

step "Freeing the MK3"
if pgrep -x octachrome >/dev/null 2>&1; then
  echo "closing a running octachrome"
  pkill -x octachrome || true
  sleep 1
fi
ni="NIHardwareAgent NIHostIntegrationAgent NTKDaemon"
for p in $ni; do
  if pgrep -x "$p" >/dev/null 2>&1; then
    echo "closing $p (it holds the MK3's screens)"
    pkill -x "$p" || true
  fi
done

if [ "$reset" = 1 ]; then
  step "Resetting the MK3 on USB"
  "$bin" usb-reset || echo "reset failed (is the MK3 plugged in?)" >&2
fi

# macOS: wait for the MK3 to be on the bus (it takes a few seconds after a reset).
if command -v ioreg >/dev/null 2>&1; then
  step "Waiting for the MK3"
  for _ in $(seq 1 15); do
    ioreg -p IOUSB -l -w0 2>/dev/null | grep -q "Maschine MK3@" && break
    sleep 1
  done
  if ioreg -p IOUSB -l -w0 2>/dev/null | grep -q "Maschine MK3@"; then
    echo "found it"
  else
    echo "no Maschine MK3 on USB. Plug it in (straight into the Mac, if you can) and run this again." >&2
    exit 1
  fi
fi

[ "$mode" = device ] && exec "$bin" "$@"

step "Starting Octachrome (Ctrl-C to close)"
[ "$log" = 1 ] && export OCTACHROME_LOG_EVENTS=1
[ "$stats" = 1 ] && export OCTACHROME_DISPLAY_STATS=1
exec "$bin" run "$@"
