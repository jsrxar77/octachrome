#!/usr/bin/env bash
# Install Octachrome, or bring an installed one up to date. The same command does both:
#
#   curl -fsSL https://raw.githubusercontent.com/jsrxar77/octachrome/main/scripts/install.sh | bash
#
# (or `scripts/install.sh` from a clone). It works on macOS (Apple Silicon or Intel) and on Linux
# (Debian, Ubuntu, Raspberry Pi OS, Fedora), and does six steps, each one only if it is needed:
#
#   1. system tools   macOS: Apple's command line tools (a C++ compiler and git).
#                     Linux: build-essential, libasound2-dev, pkg-config, git, curl (sudo, only if one is missing).
#   2. Rust           installs it with rustup, or brings it up to date.
#   3. the source     clones it to ~/octachrome, or updates the clone it already uses (only a clean `main`).
#   4. build          compiles Octachrome (release). The first time takes a few minutes.
#   5. the command    puts `octachrome` in ~/.cargo/bin. Linux: also the udev rule, so the MK3 works without root.
#   6. check          plays two seconds on a simulated MK3 and looks at the sound it made.
#
# Then `octachrome` plays on the MK3 and `octachrome -h` lists the rest. Run it again at any time: it picks up
# where it stopped and does only what is missing. OCTACHROME_DIR=<dir> chooses where the clone goes, and
# OCTACHROME_REPO=<url> clones another repository (a fork).
#
# Everything in one function, so that a download cut halfway runs nothing.
main() {
  set -euo pipefail
  local repo="${OCTACHROME_REPO:-https://github.com/jsrxar77/octachrome.git}"
  # n and name are global: the EXIT trap reads them after main has returned.
  total=6 n=0 name=""
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"

  say()  { printf '   %s\n' "$*"; }
  step() { n=$((n + 1)); name="$1"; printf '\n\033[1m[%d/%d] %s\033[0m\n' "$n" "$total" "$1"; }
  die()  { printf '\n\033[31m%s\033[0m\n' "$*" >&2; exit 1; }
  trap 'rc=$?; [ $rc -ne 0 ] && [ -n "$name" ] && printf "\n\033[31mStep %d of %d (%s) did not finish.\033[0m The reason is above.\nOnce it is fixed, run the same command again: it goes on from there.\n" "$n" "$total" "$name" >&2' EXIT

  local path_before="$PATH" sudo="" pw=""
  [ "$(id -u)" -ne 0 ] && sudo="sudo" && pw=" (asks for your password)"
  # A package manager's output only when it fails.
  quietly() { local out; out="$(mktemp)"; if "$@" >"$out" 2>&1; then rm -f "$out"; else cat "$out" >&2; rm -f "$out"; return 1; fi; }

  printf '\033[1mOctachrome installer\033[0m (%s %s)\n' "$os" "$arch"
  case "$os" in
    Darwin|Linux) ;;
    *) die "Octachrome builds on macOS and Linux; this is $os." ;;
  esac

  # Which clone: the one asked for, the one this script lives in, the one installed before, the
  # current folder if it is one, or a new one in ~/octachrome.
  is_clone() { [ -f "$1/Cargo.toml" ] && [ -f "$1/scripts/run.sh" ] && grep -q 'crates/octachrome' "$1/Cargo.toml"; }
  local cargo_home="${CARGO_HOME:-$HOME/.cargo}"
  local cmd="$cargo_home/bin/octachrome"
  local self="${BASH_SOURCE[0]:-}" dir="" here prev=""
  [ -f "$cmd" ] && prev="$(sed -n 's/^# octachrome-clone: //p' "$cmd" 2>/dev/null || true)"
  if [ -n "${OCTACHROME_DIR:-}" ]; then
    dir="$OCTACHROME_DIR"
  elif [ -n "$self" ] && [ -f "$self" ] && here="$(cd "$(dirname "$self")/.." && pwd)" && is_clone "$here"; then
    dir="$here"
  elif [ -n "$prev" ] && is_clone "$prev"; then
    dir="$prev"
  elif is_clone "$PWD"; then
    dir="$PWD"
  else
    dir="$HOME/octachrome"
  fi

  # 1 ─────────────────────────────────────────────────────────────────────────
  step "System tools"
  if [ "$os" = Darwin ]; then
    if xcode-select -p >/dev/null 2>&1; then
      say "Apple's command line tools: already there ($(xcode-select -p))"
    else
      say "Installing Apple's command line tools: a window opens; press Install and wait (about 5 minutes)."
      xcode-select --install >/dev/null 2>&1 || true
      local waited=0
      until xcode-select -p >/dev/null 2>&1; do
        [ $waited -ge 3600 ] && die "The command line tools are still not installed after an hour. Install them with: xcode-select --install"
        sleep 10; waited=$((waited + 10))
        [ $((waited % 60)) -eq 0 ] && say "still waiting for the command line tools ($((waited / 60)) min)"
      done
      say "Apple's command line tools: installed"
    fi
    command -v c++ >/dev/null && command -v git >/dev/null || die "c++ or git is missing although the command line tools are installed. Reinstall them: sudo rm -rf /Library/Developer/CommandLineTools && xcode-select --install"
  else
    local need=() p
    if command -v apt-get >/dev/null 2>&1; then
      for p in build-essential libasound2-dev pkg-config git curl ca-certificates; do
        dpkg -s "$p" >/dev/null 2>&1 || need+=("$p")
      done
      if [ ${#need[@]} -gt 0 ]; then
        say "installing ${need[*]}$pw"
        quietly $sudo apt-get update
        quietly $sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y "${need[@]}"
      fi
    elif command -v dnf >/dev/null 2>&1; then
      for p in gcc-c++ make alsa-lib-devel pkgconf-pkg-config git curl; do
        rpm -q "$p" >/dev/null 2>&1 || need+=("$p")
      done
      if [ ${#need[@]} -gt 0 ]; then
        say "installing ${need[*]}$pw"
        quietly $sudo dnf install -y "${need[@]}"
      fi
    else
      for p in c++ git curl pkg-config; do command -v "$p" >/dev/null 2>&1 || need+=("$p"); done
      pkg-config --exists alsa 2>/dev/null || need+=("ALSA development files")
      [ ${#need[@]} -eq 0 ] || die "Install these with your package manager and run this again: ${need[*]}"
    fi
    say "c++, git, curl and the ALSA headers: ready"
  fi

  # 2 ─────────────────────────────────────────────────────────────────────────
  step "Rust"
  # shellcheck disable=SC1091
  [ -f "$cargo_home/env" ] && . "$cargo_home/env"
  if command -v rustup >/dev/null 2>&1; then
    rustup update stable --no-self-update >/dev/null 2>&1 || say "rustup could not update stable now (offline?): using the one there is"
    say "already there: $(rustc +stable --version 2>/dev/null || rustc --version)"
  elif command -v cargo >/dev/null 2>&1; then
    say "using the Rust that is installed without rustup: $(cargo --version)"
  else
    say "installing it with rustup (https://rustup.rs)"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable >/dev/null
    # shellcheck disable=SC1091
    . "$cargo_home/env"
    say "installed: $(rustc --version)"
  fi

  # 3 ─────────────────────────────────────────────────────────────────────────
  step "The source"
  if is_clone "$dir"; then
    local branch dirty before after
    branch="$(git -C "$dir" rev-parse --abbrev-ref HEAD 2>/dev/null || echo '?')"
    dirty="$(git -C "$dir" status --porcelain --untracked-files=no 2>/dev/null || echo x)"
    if [ "$branch" != main ]; then
      say "$dir is on branch $branch: left as it is"
    elif [ -n "$dirty" ]; then
      say "$dir has changes of its own: left as it is"
    else
      before="$(git -C "$dir" rev-parse --short HEAD)"
      if git -C "$dir" pull --ff-only -q origin main 2>/dev/null; then
        after="$(git -C "$dir" rev-parse --short HEAD)"
        if [ "$before" = "$after" ]; then say "$dir is up to date ($after)"; else say "$dir updated: $before → $after"; fi
      else
        say "$dir could not be updated (offline, or commits of its own): left at $before"
      fi
    fi
  elif [ -e "$dir" ] && [ -n "$(ls -A "$dir" 2>/dev/null)" ]; then
    die "$dir exists and is not Octachrome. Move it, or choose another place: OCTACHROME_DIR=<dir>"
  else
    say "cloning into $dir"
    git clone -q "$repo" "$dir"
    say "cloned ($(git -C "$dir" rev-parse --short HEAD))"
  fi

  # 4 ─────────────────────────────────────────────────────────────────────────
  step "Build"
  "$dir/scripts/run.sh" build

  # 5 ─────────────────────────────────────────────────────────────────────────
  step "The octachrome command"
  mkdir -p "$(dirname "$cmd")"
  if [ -f "$cmd" ] && ! grep -q '^# octachrome-clone: ' "$cmd"; then
    say "replacing the $cmd that was there (it was not made by this installer)"
  fi
  cat > "$cmd" <<EOF
#!/usr/bin/env bash
# The octachrome command, made by Octachrome's scripts/install.sh. It runs scripts/run.sh of this clone
# (octachrome -h for what it does). To update: run the installer again.
# octachrome-clone: $dir
exec "$dir/scripts/run.sh" "\$@"
EOF
  chmod +x "$cmd"
  say "$cmd → $dir"
  if [ "$os" = Linux ]; then
    local rule=/etc/udev/rules.d/99-maschine-mk3.rules
    if ! command -v udevadm >/dev/null 2>&1; then
      say "no udev on this system (a container?): no rule for the MK3, so only root can use it"
    elif cmp -s "$dir/deploy/99-maschine-mk3.rules" "$rule"; then
      say "udev rule for the MK3: already there"
    else
      say "installing the udev rule for the MK3$pw"
      $sudo install -D -m 0644 "$dir/deploy/99-maschine-mk3.rules" "$rule"
      { $sudo udevadm control --reload-rules && $sudo udevadm trigger; } 2>/dev/null || true
    fi
    if [ "$(id -u)" -ne 0 ] && command -v udevadm >/dev/null 2>&1 && ! id -nG | tr ' ' '\n' | grep -qx plugdev; then
      getent group plugdev >/dev/null || $sudo groupadd plugdev
      $sudo usermod -aG plugdev "$(id -un)"
      say "added $(id -un) to the plugdev group: log out and in once for the MK3 to answer without root"
    fi
  fi

  # 6 ─────────────────────────────────────────────────────────────────────────
  step "Check"
  local tmp
  tmp="$(mktemp -d)"
  "$cmd" sim -s 2 -o "$tmp" >/dev/null
  local size
  size="$(wc -c < "$tmp/out.wav" 2>/dev/null || echo 0)"
  rm -rf "$tmp"
  [ "$size" -gt 100000 ] || die "The simulated MK3 made no sound (out.wav: $size bytes)."
  say "a simulated MK3 played two seconds: the engine, the instruments and the screens work"

  trap - EXIT
  printf '\n\033[32m\033[1mOctachrome is installed: %d of %d steps done.\033[0m  (%s)\n\n' "$n" "$total" "$dir"
  case ":$path_before:" in
    *":$cargo_home/bin:"*) ;;
    *) printf 'Open a new terminal first (or run: . "%s/env") so that it finds the octachrome command.\n\n' "$cargo_home" ;;
  esac
  cat <<'EOF'
  octachrome               play: plug the MK3 straight into the computer first
  octachrome sim -s 8      no MK3 at hand: 8 seconds on a simulated one, in out/out.wav
  octachrome hw-test       check the MK3: a rainbow on the pads and a frame on both screens
  octachrome -h            everything else

To update, run the same install command again. The manual: https://jsrxar77.github.io/octachrome/manual.html
EOF
}

main "$@"
