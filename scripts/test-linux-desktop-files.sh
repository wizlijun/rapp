#!/usr/bin/env bash
# Checks of the Omarchy/Arch desktop package's own files that need no Linux (linux-parity, 2026-12-31): what the
# PKGBUILD that scripts/package-linux.sh writes depends on, what the bundle holds. The real package is built on an
# x86_64 Arch machine (scripts/package-linux.sh) and checked there by scripts/test-linux-bundle.py.
#   scripts/test-linux-desktop-files.sh
set -euo pipefail
cd "$(dirname "$0")/.."
p=scripts/package-linux.sh
fails=0
check() { # <what> <command…>
    local what=$1
    shift
    if "$@" >/dev/null 2>&1; then echo "ok   $what"; else echo "FAIL $what"; fails=$((fails + 1)); fi
}
# The PKGBUILD's depends=(…) line.
depends() { grep -E '^depends=\(' "$p" | grep -qF -- "'$1'"; }

check "package-linux.sh parses" bash -n "$p"
# 2. Claude Code's sandbox on Linux runs on bubblewrap (bwrap) and socat: without them the Host is not started.
check "the package depends on bubblewrap" depends bubblewrap
check "the package depends on socat" depends socat

# 10. Pictures and videos are previewed with ffmpeg and ffprobe on Linux (res/preview.rs): offered with the package.
check "the package offers ffmpeg for previews" grep -qF "'ffmpeg: " "$p"

# 7. The round table's window comes in the package when RAPP_ROUNDTABLE_DIR names the round table's public Linux build:
#    checked like the Mac's (roundtable_app_check), put where rApp looks (<bundle>/roundtable/rapp-roundtable), and then
#    WebKitGTK and GStreamer's audio are dependencies (the round table speaks through Web Audio).
check "package-linux.sh reads RAPP_ROUNDTABLE_DIR" grep -qF 'RAPP_ROUNDTABLE_DIR' "$p"
check "package-linux.sh checks it first" grep -qF 'roundtable_dir_check "$rt_dir"' "$p"
check "package-linux.sh puts it where rApp looks" grep -qF 'cp -a "$rt_dir/." "$stage/roundtable/"' "$p"
check "with it, WebKitGTK and GStreamer's audio are dependencies" grep -qF "rt_depends=\" 'webkit2gtk-4.1' 'gst-plugins-base' 'gst-plugins-good'\"" "$p"
check "with it, gst-libav is offered for the TV's videos" grep -qF "gst-libav: " "$p"
# shellcheck source=lib/roundtable-linux.sh
. scripts/lib/roundtable-linux.sh
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
sha() { if command -v sha256sum >/dev/null; then sha256sum | cut -d' ' -f1; else shasum -a 256 | cut -d' ' -f1; fi; }
mkrt() {
    RT=$T/rt/roundtable
    rm -rf "$T/rt" && mkdir -p "$RT/default" "$RT/theme"
    printf '#!/bin/sh\n' >"$RT/rapp-roundtable" && chmod +x "$RT/rapp-roundtable"
    echo '{"public": true, "version": "0.3.20", "commit": "64726c3"}' >"$RT/rapp-public.json"
    printf idle >"$RT/default/idle.webp"
    printf bg >"$RT/theme/table-bg.webp"
    printf '{\n  "default/idle.webp": "%s",\n  "theme/table-bg.webp": "%s"\n}\n' "$(printf idle | sha)" "$(printf bg | sha)" >"$T/rt/art.json"
    ROUNDTABLE_ART=$T/rt/art.json
    echo licence >"$RT/LICENSE-PICTURES.md"
}
eq() { [ "$1" = "$2" ]; }
not() { ! "$@"; }
mkrt
check "roundtable/the public build passes and says its version" eq "$(roundtable_dir_check "$RT" 2>/dev/null)" 0.3.20
check "roundtable/a trailing slash is the same folder" eq "$(roundtable_dir_check "$RT/" 2>/dev/null)" 0.3.20
mkrt && rm "$RT/rapp-roundtable"
check "roundtable/no program is refused" not roundtable_dir_check "$RT" 2>/dev/null
mkrt && echo '{"public": false}' >"$RT/rapp-public.json"
check "roundtable/a build that is not the public one is refused" not roundtable_dir_check "$RT" 2>/dev/null
mkrt && printf other >"$RT/theme/table-bg.webp"
check "roundtable/a picture not on the list is refused" not roundtable_dir_check "$RT" 2>/dev/null
mkrt && printf x >"$RT/theme/mine.png"
check "roundtable/an unlisted picture is refused" not roundtable_dir_check "$RT" 2>/dev/null
mkrt && rm "$RT/LICENSE-PICTURES.md"
check "roundtable/pictures without their licence are refused" not roundtable_dir_check "$RT" 2>/dev/null
mkrt && rm "$RT/theme/table-bg.webp"
check "roundtable/an older build with fewer pictures passes" eq "$(roundtable_dir_check "$RT" 2>/dev/null)" 0.3.20

echo
if [ "$fails" -gt 0 ]; then echo "$fails failed"; exit 1; fi
echo "all passed"
