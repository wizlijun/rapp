#!/usr/bin/env bash
# Checks of the headless Linux package's own files that need no Docker (Linux alignment check, 2026-12-29): what
# install.sh installs and writes, what the systemd unit says, what the package holds. The real install, in containers,
# is scripts/test-linux-headless.sh (smoke.sh) and scripts/test-linux-headless-update.sh (update-test.sh).
#   scripts/test-linux-headless-files.sh
set -euo pipefail
cd "$(dirname "$0")/.."
d=scripts/linux-headless
fails=0
check() { # <what> <command…>
    local what=$1
    shift
    if "$@" >/dev/null 2>&1; then echo "ok   $what"; else echo "FAIL $what"; fails=$((fails + 1)); fi
}
has() { grep -qF -- "$2" "$1"; }

check "install.sh parses" sh -n "$d/install.sh"
# 1. Claude Code's sandbox on Linux runs on bubblewrap (bwrap) and socat: installed with tmux, curl and tar.
check "install.sh installs bubblewrap for bwrap" has "$d/install.sh" "bwrap:bubblewrap"
check "install.sh installs socat" has "$d/install.sh" "socat:socat"
# 5. A Raspberry Pi has no clock of its own: the service starts once the time is set (or given up on).
check "rapp.service wants time-sync.target" grep -qE '^Wants=.*time-sync[.]target' "$d/rapp.service"
check "rapp.service starts after time-sync.target" grep -qE '^After=.*time-sync[.]target' "$d/rapp.service"
# 6. What the service prints goes to the log rApp reads from afar (launchd.log), not only to journald.
check "rapp.service appends stdout to the log" grep -qx 'StandardOutput=append:@LOG@' "$d/rapp.service"
check "rapp.service appends stderr to the log" grep -qx 'StandardError=append:@LOG@' "$d/rapp.service"
check "install.sh fills in the log" has "$d/install.sh" '-e "s|@LOG@|$log|g"'
check "install.sh makes the log the account's" has "$d/install.sh" 'chown "$user:$group" "$log"'
# 8. The center service (rapp-center) comes in the package: built, put in, installed, and checked like the others.
check "the package builds rapp-center" grep -qE 'cargo build .*-p rapp-center' scripts/package-linux-headless.sh
check "the package puts rapp-center in" grep -qE 'for p in rapp-service rapp-term rapp-cli rapp-center; do cp' scripts/package-linux-headless.sh
check "the package checks rapp-center links no graphics library" grep -qF '"$stage"/rapp-center | grep NEEDED' scripts/package-linux-headless.sh
check "install.sh wants rapp-center in the package" grep -qE '^for p in rapp-service rapp-term rapp-cli rapp-center rapp rollback.sh' "$d/install.sh"
check "install.sh installs rapp-center" grep -qE '^for p in rapp-service rapp-term rapp-cli rapp-center rapp; do install' "$d/install.sh"

echo
if [ "$fails" -gt 0 ]; then echo "$fails failed"; exit 1; fi
echo "all passed"
