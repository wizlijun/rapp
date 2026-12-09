#!/bin/bash
# screen-install.sh install|uninstall <app> <owner name>
# The "follow the screen" half of rApp (login-window spec): a screen-only root daemon (com.rapp.screen-daemon) and
# one hand per session (com.rapp.screen-agent, loaded for the login window and every GUI login). Lighter than the
# full system mode of system-install.sh, and refuses to sit beside it. Runs as root; `sudo rapp screen install`
# calls it with SUDO_USER as <owner name>. Plists come from <app>/Contents/Resources/launchd/.
# The app becomes root's (the root jobs run programs from it); from then on the screen-only daemon swaps updates in
# for the owner's service, and the pkg's postinstall keeps it root's and runs this again. Uninstall gives the app back
# to the owner, unless full system mode (which also needs it root's) is installed.
# Tests: scripts/test-package.sh runs this under a fake root (RAPP_ROOT) with recording fakes on PATH.
set -eEuo pipefail
ACTION=${1-}
APP=${2-}
USER_NAME=${3-}
R=${RAPP_ROOT:-}
DAEMON=com.rapp.screen-daemon
AGENT=com.rapp.screen-agent
FULL=com.rapp.daemon
HAND_PATTERN='rapp-daemon agent --hand-only'
SRC=$APP/Contents/Resources/launchd
SUPPORT="$R/Library/Application Support/rapp"
LOGS=$R/Library/Logs/rapp
DAEMON_PLIST=$R/Library/LaunchDaemons/$DAEMON.plist
AGENT_PLIST=$R/Library/LaunchAgents/$AGENT.plist
FULL_PLIST=$R/Library/LaunchDaemons/$FULL.plist

say() { echo "rapp screen-install: $*" >&2; }
die() {
    say "$*"
    exit 1
}

root_dir() {
    if [ -L "$1" ] || { [ -e "$1" ] && [ ! -d "$1" ]; }; then rm -f "$1"; fi
    mkdir -p "$1"
    chown root:wheel "$1"
    chmod 0755 "$1"
}
put_root() {
    local tmp
    tmp="$(dirname "$1")/.$(basename "$1").tmp"
    rm -f "$tmp"
    cat >"$tmp"
    chown root:wheel "$tmp"
    chmod 0644 "$tmp"
    mv -f "$tmp" "$1"
}
gone() {
    local n=0
    launchctl bootout "$1" 2>/dev/null || true
    while launchctl print "$1" >/dev/null 2>&1 && [ $n -lt 20 ]; do
        sleep 0.5
        n=$((n + 1))
    done
}
up() {
    local _
    for _ in 1 2 3 4 5; do
        launchctl bootstrap "$1" "$2" && return 0
        sleep 1
    done
    say "launchctl bootstrap $1 $2 failed"
    return 1
}
# logged_in: the uid of every GUI login (one loginwindow process each), people only.
logged_in() {
    ps -axo uid=,comm= | awk '$1 >= 501 && $2 ~ /\/loginwindow$/ {print $1}' | sort -u
}

case $ACTION in
install)
    [ -d "$APP" ] || die "no app at $APP"
    for p in "$DAEMON" "$AGENT"; do
        [ -f "$SRC/$p.plist" ] || die "missing $SRC/$p.plist"
    done
    if [ -e "$FULL_PLIST" ]; then die "$FULL is installed (full system mode); nothing to add"; fi
    case $USER_NAME in
    '' | root | loginwindow) die "no owner: run it as sudo rapp screen install from the owner's account" ;;
    esac
    USER_ID=$(id -u "$USER_NAME" 2>/dev/null) || die "no uid for $USER_NAME"
    case $USER_ID in
    '' | *[!0-9]*) die "no uid for $USER_NAME" ;;
    esac
    [ "$USER_ID" -ge 501 ] || die "$USER_NAME (uid $USER_ID) is not a person; the owner must be uid 501 or more"

    root_dir "$SUPPORT"
    root_dir "$LOGS"
    chown -R root:wheel "$APP"
    chmod -R go-w "$APP"
    printf 'uid=%s\nname=%s\n' "$USER_ID" "$USER_NAME" | put_root "$SUPPORT/owner"

    mkdir -p "$(dirname "$DAEMON_PLIST")" "$(dirname "$AGENT_PLIST")"
    gone "system/$DAEMON"
    put_root "$DAEMON_PLIST" <"$SRC/$DAEMON.plist"
    put_root "$AGENT_PLIST" <"$SRC/$AGENT.plist"
    # The login window's agent belongs to no gui/<uid> domain, so bootout cannot reach it: stop it by name and
    # launchd starts it again from the new plist (KeepAlive on a non-zero exit).
    pkill -f "$HAND_PATTERN" || true
    up system "$DAEMON_PLIST"
    # The login window loads the agent by itself; everyone logged in now gets it here.
    for uid in $(logged_in); do
        gone "gui/$uid/$AGENT"
        up "gui/$uid" "$AGENT_PLIST"
    done
    ;;
uninstall)
    gone "system/$DAEMON"
    for uid in $(logged_in); do gone "gui/$uid/$AGENT"; done
    # The login window's agent has no gui/<uid> domain; stop it by name (plist gone, so it stays down).
    pkill -f "$HAND_PATTERN" || true
    rm -f "$DAEMON_PLIST" "$AGENT_PLIST"
    # The owner file is shared with full system mode: keep it, and the app root's, while that is installed.
    if [ ! -e "$FULL_PLIST" ]; then
        # Nothing root runs from the app any more: hand it back so the owner's service updates it again by itself.
        owner_name=$(sed -n 's/^name=//p' "$SUPPORT/owner" 2>/dev/null | head -1 || true)
        if [ -n "$owner_name" ] && [ -d "$APP" ] && id -u "$owner_name" >/dev/null 2>&1; then
            chown -R "$owner_name":staff "$APP" || say "could not give $APP back to $owner_name"
        fi
        rm -f "$SUPPORT/owner"
    fi
    ;;
*)
    die "usage: screen-install.sh install|uninstall <app> <owner name>"
    ;;
esac
exit 0
