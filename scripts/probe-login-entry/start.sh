#!/bin/bash
# sudo scripts/probe-login-entry/start.sh [second account] [--host]     from the main account's Terminal, at the machine
# Installs the probe for 30 minutes and asks for the second account's password. It does not touch the screen:
# the agent in the main account does, after you tell it to start.
set -euo pipefail
[ "$(id -u)" = 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != root ] || { echo "在主账号的终端里用 sudo 运行"; exit 1; }
HOST=false
TARGET=rapptest
for a in "$@"; do
  case "$a" in
    --host) HOST=true ;;   # also run the signed /Applications/rapp.app rapp-host in whichever session is on the screen
    -*) echo "不认识 $a"; exit 1 ;;
    *) TARGET="$a" ;;
  esac
done
TARGET_UID="$(id -u "$TARGET")"
[ "$TARGET_UID" -ge 501 ] && [ "$TARGET_UID" != "$SUDO_UID" ] || { echo "要写另一个普通账户的名字"; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
DEST="/Library/Application Support/rapp-login-entry"
LOGS=/Library/Logs/rapp-login-entry
PLIST=/Library/LaunchAgents/com.rapp.loginentry.plist
PROBE="$DEST/probe"
UHOME="$(dscl . -read "/Users/$SUDO_USER" NFSHomeDirectory | awk '{ print $2 }')"

mkdir -p "$DEST" "$LOGS/shots" "$LOGS/target"
chown root:wheel "$DEST"; chmod 755 "$DEST"
chown root:admin "$LOGS" "$LOGS/shots"; chmod 751 "$LOGS"; chmod 750 "$LOGS/shots"
chown "$TARGET_UID:admin" "$LOGS/target"; chmod 750 "$LOGS/target"

# Built and signed as you. Rebuilt only when the source changed, so what you allowed stays allowed.
if [ ! -x "$PROBE" ] || [ "$HERE/probe.swift" -nt "$PROBE" ]; then
  TMP="$(sudo -u "$SUDO_USER" mktemp -d)"
  sudo -u "$SUDO_USER" swiftc -swift-version 5 -O -o "$TMP/probe" "$HERE/probe.swift"
  ID="$(sudo -u "$SUDO_USER" security find-identity -v -p codesigning | awk '/Apple Development/ { print $2; exit }')"
  sudo -u "$SUDO_USER" codesign --force -i com.rapp.loginentry -s "${ID:--}" "$TMP/probe"
  install -m 0755 -o root -g wheel "$TMP/probe" "$PROBE"
  rm -rf "$TMP"
fi
cat > "$DEST/config.json" <<EOF
{"main_uid":$SUDO_UID,"target_uid":$TARGET_UID,"target_name":"$TARGET","until":$(($(date +%s) + 1800)),"socket":"$UHOME/Library/Logs/rapp-login-entry/ctl.sock","host":$HOST}
EOF
chmod 644 "$DEST/config.json"
install -m 0644 -o root -g wheel "$HERE/com.rapp.loginentry.plist" "$PLIST"
for uid in "$SUDO_UID" "$TARGET_UID"; do
  launchctl print "gui/$uid" >/dev/null 2>&1 || continue   # not logged in: started at login
  launchctl bootout "gui/$uid/com.rapp.loginentry" 2>/dev/null || true
  sleep 1
  launchctl bootstrap "gui/$uid" "$PLIST"
done
sleep 2
ST="$(sudo -u "$SUDO_USER" "$PROBE" ctl '{"cmd":"status"}')"
case "$ST" in *'"ok":true'*) ;; *) echo "测试程序没起来：$ST"; exit 1 ;; esac
case "$ST" in
  *'"post":true'*'"screen":true'*) ;;
  *) echo "还差授权。到 系统设置 → 隐私与安全性，在「辅助功能」和「录屏与系统录音」里各点 +，按 ⌘⇧G 输入："
     echo "  $PROBE"
     echo "加好后再运行一次这条命令。"
     exit 1 ;;
esac
sudo -u "$SUDO_USER" "$PROBE" set-password
echo "准备好了，30 分钟内有效。屏幕还没动。现在告诉代理“开始”。"
