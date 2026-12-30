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

echo
if [ "$fails" -gt 0 ]; then echo "$fails failed"; exit 1; fi
echo "all passed"
