#!/usr/bin/env bash
# Packs the macOS binary as Octachrome.app inside a DMG:
#   scripts/build-dmg.sh <octachrome binary> <output.dmg>
# The app opens a Terminal window with Octachrome in it, because that is where it says what happens and where Ctrl-C
# closes it. It is signed only for itself (no Apple developer account), so macOS asks the first time.
set -euo pipefail
bin="$1"; out="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
app="$work/dmg/Octachrome.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources" "$work/icon.iconset"

install -m 0755 "$bin" "$app/Resources/octachrome"
cat > "$app/MacOS/Octachrome" <<'SH'
#!/bin/bash
exec open -a Terminal "$(cd "$(dirname "$0")/../Resources" && pwd)/play.command"
SH
cat > "$app/Resources/play.command" <<'SH'
#!/bin/bash
# Only one program can hold the MK3: a previous Octachrome and NI's background services let go of it.
cd "$(dirname "$0")" || exit 1
for p in octachrome NIHardwareAgent NIHostIntegrationAgent NTKDaemon; do
  pkill -x "$p" && echo "closed $p (it holds the MK3)"
done
until ./octachrome run "$@"; do
  read -r -p "Plug the MK3 straight into the Mac and press Return (Ctrl-C ends). " || exit 1
done
SH
chmod 0755 "$app/MacOS/Octachrome" "$app/Resources/play.command"
cat > "$app/Info.plist" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Octachrome</string>
  <key>CFBundleIdentifier</key><string>app.octachrome</string>
  <key>CFBundleExecutable</key><string>Octachrome</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version%%-*}</string>
  <key>CFBundleVersion</key><string>${version%%-*}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
XML

# The icon: the brand mark (guide/brand/octachrome-mark.svg) on a black square, which sips can only draw from a square SVG.
python3 - "$root/guide/brand/octachrome-mark.svg" "$work/icon.svg" <<'PY'
import re, sys
mark = open(sys.argv[1]).read()
keys = "".join(re.findall(r"<rect x=[^>]*/>", mark))
open(sys.argv[2], "w").write(
    f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'
    f'<rect x="100" y="100" width="824" height="824" rx="185" fill="#000"/>'
    f'<g transform="translate(512 512) scale(2.9) translate(-119 -39)">{keys}</g></svg>')
PY
sips -s format png "$work/icon.svg" --out "$work/icon.png" >/dev/null
for s in 16 32 128 256 512; do
  sips -z $s $s "$work/icon.png" --out "$work/icon.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$work/icon.png" --out "$work/icon.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$work/icon.iconset" -o "$app/Resources/icon.icns"

codesign --force --deep --sign - "$work/dmg/Octachrome.app"
ln -s /Applications "$work/dmg/Applications"
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$work/dmg/"
hdiutil create -quiet -volname Octachrome -srcfolder "$work/dmg" -format UDZO -ov "$out"
echo "$out"
