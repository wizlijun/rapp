#!/bin/sh
# Remove rApp installed by install.sh: stop the service, remove its units, the programs and the rapp command. The data
# directory (~<账号>/rapp) stays; its place is printed. Terminals still open in tmux keep running until closed.
#   sudo ./uninstall.sh [--root <目录>]
set -eu
root=/opt/rapp
lib=/usr/local/lib/rapp
[ "${1:-}" = --root ] && root=${2:?--root 后面要写目录}
[ "$(id -u)" = 0 ] || { echo "要用 sudo 运行：sudo ./uninstall.sh" >&2; exit 1; }
user=""
if [ -f /etc/systemd/system/rapp.service ]; then
    user=$(sed -n 's/^User=//p' /etc/systemd/system/rapp.service | sed -n 1p)
    systemctl disable --now rapp.service >/dev/null 2>&1 || true
    rm -f /etc/systemd/system/rapp.service /etc/systemd/system/rapp-rollback.service
    systemctl daemon-reload
fi
[ -n "$user" ] || user=$(stat -c %U "$root" 2>/dev/null || true)
[ "$(readlink /usr/local/bin/rapp 2>/dev/null)" = "$root/current/rapp" ] && rm -f /usr/local/bin/rapp
rm -rf "$root" "$lib"
echo "rApp 删掉了。"
if [ -n "$user" ] && [ "$user" != root ]; then
    echo "数据目录留着：$(getent passwd "$user" | cut -d: -f6)/rapp（不要了就自己删）"
fi
