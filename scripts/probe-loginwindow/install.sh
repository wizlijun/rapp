#!/bin/bash
# Needs sudo. Builds the probe and installs the LaunchAgent.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run with sudo"; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
DEST="/Library/Application Support/rapp-probe"
mkdir -p "$DEST" /Library/Logs/rapp-probe
swiftc -O -o "$DEST/probe" "$HERE/probe.swift"
chown -R root:wheel "$DEST"; chmod 755 "$DEST" "$DEST/probe"
install -m 0644 -o root -g wheel "$HERE/com.rapp.probe.plist" /Library/LaunchAgents/com.rapp.probe.plist
chown root:wheel /Library/Logs/rapp-probe
chmod 700 /Library/Logs/rapp-probe
echo "installed. Switch user to the login window; logs in /Library/Logs/rapp-probe"
