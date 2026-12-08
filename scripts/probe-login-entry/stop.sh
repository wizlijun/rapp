#!/bin/bash
# sudo scripts/probe-login-entry/stop.sh      stops the probe, copies its results to out/ and removes it
[ "$(id -u)" = 0 ] || { echo "用 sudo 运行"; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
for uid in $(dscl . -list /Users UniqueID | awk '$2 >= 501 { print $2 }'); do
  launchctl bootout "gui/$uid/com.rapp.loginentry" 2>/dev/null
done
rm -f /Library/LaunchAgents/com.rapp.loginentry.plist
OUT="$HERE/out/$(date +%m%d-%H%M%S)"   # one directory a run: a later run must not write over an earlier one
mkdir -p "$OUT"
if cp -R /Library/Logs/rapp-login-entry/. "$OUT/"; then rm -rf /Library/Logs/rapp-login-entry; fi
chown -R "${SUDO_UID:-0}:${SUDO_GID:-0}" "$HERE/out"
if [ -n "${SUDO_USER:-}" ]; then
  MAIN="$(dscl . -read "/Users/$SUDO_USER" NFSHomeDirectory | awk '{ print $2 }')/Library/Logs/rapp-login-entry/main.jsonl"
  sudo -u "$SUDO_USER" mv "$MAIN" "$OUT/" 2>/dev/null || true
fi
rm -rf "/Library/Application Support/rapp-login-entry"
echo "停了。结果在 $OUT。「辅助功能」和「录屏与系统录音」里的 probe 可以删掉。"
