#!/bin/bash
# Remove what rapp-<version>.pkg installed, either way it was installed: the per-user LaunchAgent (user mode) or
# the root daemon and the LoginWindow/Aqua agent (system mode, macOS system service design §9), /Applications/rapp.app,
# the `rapp` command link, the install level, and system mode's owner, update-url, previous/, cache/ and
# /Library/Logs/rapp/. Safe to run twice.
# Keeps ~/rapp (the data dir: ID, password, saved hosts, shared files) and
# ~/Library/Application Support/rapp (old config, data-root pointer);
# delete those by hand for a clean slate. Run as yourself; asks for sudo once.
# RAPP_ROOT (tests only, scripts/test-package.sh) puts every system path under a fake root.
set -u
R=${RAPP_ROOT:-}
LABEL=com.rapp.service
DAEMON=com.rapp.daemon
SUPPORT="$R/Library/Application Support/rapp"
# System mode: the daemon first, then the agent of everyone logged in (one loginwindow process per GUI login).
sudo launchctl bootout "system/$DAEMON" 2>/dev/null || true
for uid in $(ps -axo uid=,comm= | awk '$1 != 0 && $2 ~ /\/loginwindow$/ {print $1}' | sort -u); do
    sudo launchctl bootout "gui/$uid/$LABEL" 2>/dev/null || true
done
sudo rm -f "$R/Library/LaunchDaemons/$DAEMON.plist" "$R/Library/LaunchAgents/$LABEL.plist"
# The follow-the-screen parts (sudo rapp screen install): same shape, lighter.
sudo launchctl bootout "system/com.rapp.screen-daemon" 2>/dev/null || true
for uid in $(ps -axo uid=,comm= | awk '$1 != 0 && $2 ~ /\/loginwindow$/ {print $1}' | sort -u); do
    sudo launchctl bootout "gui/$uid/com.rapp.screen-agent" 2>/dev/null || true
done
sudo rm -f "$R/Library/LaunchDaemons/com.rapp.screen-daemon.plist" "$R/Library/LaunchAgents/com.rapp.screen-agent.plist"
# User mode.
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
rm -f "$HOME/Library/LaunchAgents/$LABEL.plist"
pkill -x rapp 2>/dev/null || true
sudo rm -rf "$R/Applications/rapp.app"
# A login-window helper still running from the removed app (its plist is gone, so nothing restarts it for long).
sudo pkill -x rapp-daemon 2>/dev/null || true
case "$(readlink "$R/usr/local/bin/rapp" 2>/dev/null)" in
    */rapp.app/Contents/MacOS/rapp-cli) sudo rm -f "$R/usr/local/bin/rapp" ;;
esac
sudo rm -f "$SUPPORT/install-level" "$SUPPORT/owner" "$SUPPORT/update-url"
sudo rm -rf "$SUPPORT/previous" "$SUPPORT/cache" "$R/Library/Logs/rapp"
sudo rmdir "$SUPPORT" 2>/dev/null || true
sudo pkgutil --forget com.rapp.pkg >/dev/null 2>&1 || true
echo "rapp removed (kept $HOME/rapp and $HOME/Library/Application Support/rapp)"
