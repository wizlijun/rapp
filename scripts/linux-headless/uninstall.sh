#!/bin/sh
# Remove rApp installed by install.sh: stop the service, remove its units, the programs and the rapp command. The data
# directory (~<account>/rapp) stays; its place is printed. Terminals still open in tmux keep running until closed.
#   sudo ./uninstall.sh [--root <dir>]
set -eu
# What it prints is for the person at the machine: LC_ALL / LC_MESSAGES / LANG pick 中文 (zh*), 日本語 (ja*) or English.
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in zh*) lang=zh ;; ja*) lang=ja ;; *) lang=en ;; esac
# t <English> <中文> <日本語>: the one in this language.
t() { case $lang in zh) printf '%s' "$2" ;; ja) printf '%s' "$3" ;; *) printf '%s' "$1" ;; esac; }
die() { echo "uninstall.sh: $*" >&2; exit 1; }
root=/opt/rapp
lib=/usr/local/lib/rapp
if [ "${1:-}" = --root ]; then
    [ -n "${2:-}" ] || die "$(t "--root needs a folder" "--root 后面要写目录" "--root のあとにフォルダーを書いてください")"
    root=$2
fi
[ "$(id -u)" = 0 ] || { echo "$(t "Run it with sudo: sudo ./uninstall.sh" "要用 sudo 运行：sudo ./uninstall.sh" "sudo で実行してください: sudo ./uninstall.sh")" >&2; exit 1; }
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
echo "$(t "rApp is removed." "rApp 删掉了。" "rApp を削除しました。")"
if [ -n "$user" ] && [ "$user" != root ]; then
    data="$(getent passwd "$user" | cut -d: -f6)/rapp"
    echo "$(t "The data folder stays: $data (delete it yourself if you don't need it)" "数据目录留着：$data（不要了就自己删）" "データフォルダーは残してあります: $data（いらなければ自分で削除してください）")"
fi
