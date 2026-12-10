#!/bin/bash
# system-install.sh <app> <console user> [install level]
# The system-mode half of postinstall (macOS system service design §4, §9 steps 2–8); runs as root, called
# by postinstall only when SYSTEM_MODE=1. Puts in the root daemon (com.rapp.daemon) and the LoginWindow/Aqua
# agent (com.rapp.service), both from <app>/Contents/Resources/launchd/, in place of the per-user LaunchAgent.
# <console user> is `stat -f %Su /dev/console`; empty, root or loginwindow means nobody is at the screen, and
# then no owner is guessed (`sudo rapp owner <name>` sets it later) and no user domain is touched.
# [install level] is written last, and only when every step took; empty skips it.
# Tests: scripts/test-package.sh runs this under a fake root (RAPP_ROOT) with recording fakes on PATH.
set -eEuo pipefail
APP=$1
USER_NAME=${2-}
LEVEL=${3-}
R=${RAPP_ROOT:-}
DAEMON=com.rapp.daemon
LABEL=com.rapp.service
SRC=$APP/Contents/Resources/launchd
SUPPORT="$R/Library/Application Support/rapp"
LOGS=$R/Library/Logs/rapp
DAEMON_PLIST=$R/Library/LaunchDaemons/$DAEMON.plist
AGENT_PLIST=$R/Library/LaunchAgents/$LABEL.plist

say() { echo "rapp system-install: $*" >&2; }
die() {
    say "$*"
    exit 1
}
trap 'say "failed at line $LINENO; install level not written"' ERR

# root_dir <dir>: a real directory, root:wheel 0755. A symlink in its place is removed first: the daemon refuses
# anything but a real root-owned directory nobody else can write (svc-macos secure::trusted_dir).
root_dir() {
    if [ -L "$1" ] || { [ -e "$1" ] && [ ! -d "$1" ]; }; then rm -f "$1"; fi
    mkdir -p "$1"
    chown root:wheel "$1"
    chmod 0755 "$1"
}
# put_root <dst> <stdin: content>: <dst> becomes root:wheel 0644 with that content, swapped in whole.
put_root() {
    local tmp
    tmp="$(dirname "$1")/.$(basename "$1").tmp"
    rm -f "$tmp"
    cat >"$tmp"
    chown root:wheel "$tmp"
    chmod 0644 "$tmp"
    mv -f "$tmp" "$1"
}
# gone <domain/label>: boot the job out (fine when it is not loaded) and wait for it to leave (≤10 s): bootstrap
# right after bootout fails with "5: Input/output error" while the old one is still exiting.
gone() {
    local n=0
    launchctl bootout "$1" 2>/dev/null || true
    while launchctl print "$1" >/dev/null 2>&1 && [ $n -lt 20 ]; do
        sleep 0.5
        n=$((n + 1))
    done
}
# up <domain> <plist>: bootstrap, retried like the user-mode postinstall does.
up() {
    local _
    for _ in 1 2 3 4 5; do
        launchctl bootstrap "$1" "$2" && return 0
        sleep 1
    done
    say "launchctl bootstrap $1 $2 failed"
    return 1
}

[ -d "$APP" ] || die "no app at $APP"
# The lighter "follow the screen" install (screen-install.sh) refuses to sit beside this one; the same the other way.
if [ -e "$R/Library/LaunchDaemons/com.rapp.screen-daemon.plist" ]; then
    die "com.rapp.screen-daemon is installed (follow the screen); run sudo rapp screen uninstall first"
fi
for p in "$DAEMON" "$LABEL"; do
    [ -f "$SRC/$p.plist" ] || die "missing $SRC/$p.plist"
done

USER_ID=
# PERSON=1: the console user is a person (uid ≥ 501, the owner rule); only then is a gui domain touched.
PERSON=
case $USER_NAME in
'' | root | loginwindow) USER_NAME= ;;
*)
    USER_ID=$(id -u "$USER_NAME")
    case $USER_ID in
    '' | *[!0-9]*) die "no uid for $USER_NAME" ;;
    esac
    if [ "$USER_ID" -ge 501 ]; then PERSON=1; fi
    ;;
esac

# Support dir first: the owner and the level live there.
root_dir "$SUPPORT"
# A level left by an earlier install would tell the GUI all is well if this run fails part-way.
rm -f "$SUPPORT/install-level"

# §9 step 2: the app belongs to root and nobody else can write it (§8: the daemon runs programs from it).
chown -R root:wheel "$APP"
chmod -R go-w "$APP"

# Step 3: the owner, in the format svc-macos owner.rs reads. Only a person (uid ≥ 501) is an owner.
if [ -n "$PERSON" ]; then
    printf 'uid=%s\nname=%s\n' "$USER_ID" "$USER_NAME" | put_root "$SUPPORT/owner"
elif [ -n "$USER_NAME" ]; then
    say "$USER_NAME (uid $USER_ID) is not a person; owner not written, no gui domain touched"
fi

# Step 6 (before launchd opens daemon.log): the log dir.
root_dir "$LOGS"

# Step 4: stop what runs now — the old daemon, and the console user's agent in either form — and drop the old
# per-user plist from every local user's home, not only the console user's: a user-mode agent left in another
# home would start beside the system one at that user's next login.
gone "system/$DAEMON"
if [ -n "$PERSON" ]; then gone "gui/$USER_ID/$LABEL"; fi
while read -r name home; do
    [ -n "$name" ] && [ -n "$home" ] || continue
    uid=$(id -u "$name" 2>/dev/null) || continue
    case $uid in '' | *[!0-9]*) continue ;; esac
    [ "$uid" -ge 501 ] && [ -d "$home" ] || continue
    if [ -L "$home/Library" ] || [ -L "$home/Library/LaunchAgents" ]; then
        say "skipping $name: Library or LaunchAgents in $home is a symlink"
        continue
    fi
    old="$home/Library/LaunchAgents/$LABEL.plist"
    [ -e "$old" ] || [ -L "$old" ] || continue
    gone "gui/$uid/$LABEL"
    # No `rm` of a path the user can swap under us: find -P never follows a link, and deletes only a plain file
    # that user owns (numeric uid: find takes it as one when no account has that name).
    find -P "$home/Library/LaunchAgents" -maxdepth 1 -name "$LABEL.plist" -type f -user "$uid" -delete || true
    if [ -e "$old" ] || [ -L "$old" ]; then say "left $old: not a plain file $name owns"; fi
done < <(dscl . -list /Users NFSHomeDirectory || true)

# Step 5: both plists, then the daemon; the agent now for the person at the screen. The login-window copy is
# loaded by launchd itself the next time the login window comes up.
mkdir -p "$(dirname "$DAEMON_PLIST")" "$(dirname "$AGENT_PLIST")"
put_root "$DAEMON_PLIST" <"$SRC/$DAEMON.plist"
put_root "$AGENT_PLIST" <"$SRC/$LABEL.plist"
up system "$DAEMON_PLIST"
if [ -n "$PERSON" ]; then
    up "gui/$USER_ID" "$AGENT_PLIST"
    # Step 7: open the GUI (as user mode does). Not having it open is no reason to call the install failed.
    launchctl asuser "$USER_ID" sudo -u "$USER_NAME" open "$APP" || say "could not open the GUI"
fi

# Step 8: every step took.
if [ -n "$LEVEL" ]; then
    printf '%s\n' "$LEVEL" | put_root "$SUPPORT/install-level"
fi
exit 0
