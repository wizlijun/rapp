#!/bin/bash
# Needs sudo. Removes everything install.sh put down.
[ "$(id -u)" = 0 ] || { echo "run with sudo"; exit 1; }
launchctl bootout gui/501 /Library/LaunchAgents/com.rapp.probe.plist 2>/dev/null || true
rm -f /Library/LaunchAgents/com.rapp.probe.plist
rm -rf "/Library/Application Support/rapp-probe"
echo "removed. Logs kept in /Library/Logs/rapp-probe (delete by hand if unwanted)"
