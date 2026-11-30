#!/bin/bash
# Needs sudo. Removes everything install.sh put down.
[ "$(id -u)" = 0 ] || { echo "run with sudo"; exit 1; }
launchctl bootout gui/${SUDO_UID:-501} /Library/LaunchAgents/com.rapp.probe.plist 2>/dev/null || true
rm -f /Library/LaunchAgents/com.rapp.probe.plist
rm -rf "/Library/Application Support/rapp-probe"
rm -rf /Library/Logs/rapp-probe
echo "removed, including /Library/Logs/rapp-probe. Aqua results in ~/Library/Logs/rapp-probe are yours to delete."
