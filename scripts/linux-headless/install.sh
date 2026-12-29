#!/bin/sh
# Install or upgrade rApp on a Linux machine with no screen (headless design §2):
#   sudo ./install.sh [--user <account>] [--no-systemd] [--root <dir>]
# The programs go to <root>/<version>/ (/opt/rapp by default) with <root>/current pointing at them; the service runs
# as <account> (default: the one that ran sudo), never as root. Running it again reinstalls or upgrades; the data
# directory (~<account>/rapp) is never touched. --no-systemd (containers, tests) installs no unit: start
# <root>/current/rapp-service as that account yourself. --root is for tests.
set -eu
# What it prints is for the person installing: LC_ALL / LC_MESSAGES / LANG pick 中文 (zh*), 日本語 (ja*) or English.
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in zh*) lang=zh ;; ja*) lang=ja ;; *) lang=en ;; esac
# t <English> <中文> <日本語>: the one in this language.
t() { case $lang in zh) printf '%s' "$2" ;; ja) printf '%s' "$3" ;; *) printf '%s' "$1" ;; esac; }
die() { echo "install.sh: $*" >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
user=${SUDO_USER:-}
systemd=1
root=/opt/rapp
lib=/usr/local/lib/rapp
while [ $# -gt 0 ]; do
    case "$1" in
    --user)
        [ -n "${2:-}" ] || die "$(t "--user needs an account name" "--user 后面要写账号" "--user のあとにアカウント名を書いてください")"
        user=$2; shift 2 ;;
    --no-systemd) systemd=0; shift ;;
    --root)
        [ -n "${2:-}" ] || die "$(t "--root needs a folder" "--root 后面要写目录" "--root のあとにフォルダーを書いてください")"
        root=$2; shift 2 ;;
    *) echo "$(t "Unknown option: $1" "不认识的参数：$1" "知らないオプションです: $1")" >&2; exit 2 ;;
    esac
done
[ "$(id -u)" = 0 ] || die "$(t "Run it with sudo: sudo ./install.sh" "要用 sudo 运行：sudo ./install.sh" "sudo で実行してください: sudo ./install.sh")"
[ -n "$user" ] || die "$(t "Say which account runs it: sudo ./install.sh --user <account>" "要写运行账号：sudo ./install.sh --user <账号>" "実行するアカウントを指定してください: sudo ./install.sh --user <アカウント>")"
id -u "$user" >/dev/null 2>&1 || die "$(t "No such account: $user" "没有这个账号：$user" "このアカウントはありません: $user")"
[ "$user" != root ] && [ "$(id -u "$user" 2>/dev/null || echo 0)" != 0 ] || die "$(t "root can't run the service. Use a regular account: --user <account>" "不能用 root 当运行账号，换一个普通账号：--user <账号>" "root では動かせません。普通のアカウントを指定してください: --user <アカウント>")"
group=$(id -gn "$user")
home=$(getent passwd "$user" | cut -d: -f6)
[ -n "$home" ] || die "$(t "Can't find the home folder of $user" "找不到 $user 的家目录" "$user のホームフォルダーが見つかりません")"
[ "$(uname -m)" = aarch64 ] || die "$(t "This package is only for ARM64 (aarch64) machines. This one is $(uname -m)" "这个包只给 ARM64（aarch64）的机器用，这台是 $(uname -m)" "このパッケージは ARM64（aarch64）のマシン専用です。このマシンは $(uname -m) です")"
name=$(basename "$here")
version=${name#rapp-}
version=${version%-linux-arm64-headless}
case "$version" in
*[!0-9.]* | "" | .* | *.) die "$(t "The package folder has the wrong name: ${name} (it should be rapp-<version>-linux-arm64-headless)" "包的目录名不对：${name}（要是 rapp-<版本>-linux-arm64-headless）" "パッケージのフォルダー名が違います: ${name}（rapp-<バージョン>-linux-arm64-headless のはずです）")" ;;
esac
for p in rapp-service rapp-term rapp-cli rapp-center rapp rollback.sh rapp.service rapp-rollback.service; do
    [ -f "$here/$p" ] || die "$(t "$p is missing from the package" "包里少了 $p" "パッケージに $p がありません")"
done

# tmux is the terminal window here (design §3); curl and tar fetch and unpack new versions; Claude Code's sandbox (the
# Host's and its crews') runs on bubblewrap and socat, and without them it runs with none. <program>:<package>.
missing=""
for t in tmux:tmux curl:curl tar:tar bwrap:bubblewrap socat:socat; do
    command -v "${t%%:*}" >/dev/null 2>&1 || missing="$missing ${t#*:}"
done
if [ -n "$missing" ]; then
    command -v apt-get >/dev/null 2>&1 || die "$(t "Missing:${missing}. This machine has no apt-get, so install them yourself first" "缺${missing}，这台没有 apt-get，先自己装上" "足りないもの:${missing}。apt-get がないので、先に自分でインストールしてください")"
    echo "$(t "Installing${missing}…" "安装${missing}…" "インストール中:${missing}…")"
    DEBIAN_FRONTEND=noninteractive apt-get install -y$missing >/dev/null 2>&1 || {
        apt-get update >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y$missing >/dev/null
    } || die "$(t "Couldn't install${missing}. Connect to the internet and run it again" "装不上${missing}：联网以后再运行一次" "インストールできませんでした:${missing}。ネットにつないでから、もう一度実行してください")"
fi

mkdir -p "$root"
dest="$root/$version"
rm -rf "$root/.install-$version"
mkdir "$root/.install-$version"
for p in rapp-service rapp-term rapp-cli rapp-center rapp; do install -m 0755 "$here/$p" "$root/.install-$version/$p"; done
for p in LICENSE README.txt BUILD-INFO.json; do [ -f "$here/$p" ] && install -m 0644 "$here/$p" "$root/.install-$version/$p"; done
"$root/.install-$version/rapp-service" --version >/dev/null || die "$(t "rapp-service doesn't start on this machine" "rapp-service 在这台上起不来" "rapp-service がこのマシンで起動しません")"
rm -rf "$dest"
mv "$root/.install-$version" "$dest"
old=$(readlink "$root/current" 2>/dev/null || true)
if [ -n "$old" ] && [ "$old" != "$version" ]; then
    ln -sfn "$old" "$root/.previous.new" && mv -Tf "$root/.previous.new" "$root/previous"
fi
ln -sfn "$version" "$root/.current.new" && mv -Tf "$root/.current.new" "$root/current"
rm -f "$root/rolled-back"
# Only the current and previous versions stay.
prev=$(readlink "$root/previous" 2>/dev/null || true)
for d in "$root"/*; do
    b=$(basename "$d")
    case "$b" in current | previous | rolled-back) continue ;; esac
    [ -d "$d" ] && [ "$b" != "$version" ] && [ "$b" != "$prev" ] && rm -rf "$d"
done
# The service updates itself: the account must own what it replaces.
chown -R "$user:$group" "$root"
mkdir -p /usr/local/bin
ln -sfn "$root/current/rapp" /usr/local/bin/rapp

if [ "$systemd" = 1 ]; then
    command -v systemctl >/dev/null 2>&1 || die "$(t "This machine has no systemd. Install again with --no-systemd, then start the service yourself" "这台没有 systemd：加 --no-systemd 再装，然后自己起服务" "このマシンには systemd がありません。--no-systemd を付けてもう一度インストールし、サービスは自分で起動してください")"
    # rollback.sh is run by systemd: root's, outside the directory the service account can write.
    install -d -m 0755 "$lib"
    install -m 0755 -o root -g root "$here/rollback.sh" "$lib/rollback.sh"
    # What the service prints goes to the log rApp reads from afar (launchd.log). systemd opens it as root: it is made
    # the account's first, so the service can still trim it. Folders that are there already are left as they are.
    log="$home/.local/state/rapp/launchd.log"
    for p in .local .local/state .local/state/rapp; do
        [ -d "$home/$p" ] || { mkdir -m 0700 "$home/$p" && chown "$user:$group" "$home/$p"; }
    done
    touch "$log" && chown "$user:$group" "$log" && chmod 0600 "$log"
    sed -e "s|@USER@|$user|g" -e "s|@ROOT@|$root|g" -e "s|@LOG@|$log|g" "$here/rapp.service" > /etc/systemd/system/rapp.service
    sed -e "s|@USER@|$user|g" -e "s|@ROOT@|$root|g" -e "s|@LIB@|$lib|g" "$here/rapp-rollback.service" > /etc/systemd/system/rapp-rollback.service
    systemctl daemon-reload
    systemctl reset-failed rapp.service 2>/dev/null || true
    systemctl enable rapp.service >/dev/null 2>&1
    systemctl restart rapp.service
    t "Installed rApp ${version}. The service rapp.service is running and starts when the machine boots." "装好了：rApp ${version}，服务 rapp.service 已经起来，开机自动起。" "rApp ${version} をインストールしました。サービス rapp.service は起動済みで、マシンの起動時にも自動で立ち上がります。"
    echo
else
    t "Installed rApp ${version} (no systemd unit). To start the service: sudo -u $user $root/current/rapp-service" "装好了：rApp ${version}（没装 systemd 单元）。起服务：sudo -u $user $root/current/rapp-service" "rApp ${version} をインストールしました（systemd ユニットなし）。サービスの起動: sudo -u $user $root/current/rapp-service"
    echo
fi
echo
t "Next (run these as $user, without sudo):
  1. rapp password set          set the device password
  2. rapp relay set <host:port> <key>   only if the Mac is on another network
  3. rapp connect               prints the connect string: paste it into \"Add device\" in rApp on the Mac
Data folder: $home/rapp" "下一步（用 $user 运行，不要加 sudo）：
  1. rapp password set          设被控端密码
  2. rapp relay set <地址:端口> <key>   和 Mac 不在同一个网里时才要
  3. rapp connect               打出连接串，贴到 Mac 上 rApp 的「添加设备」
数据目录：$home/rapp" "次に（$user で実行。sudo は付けない）:
  1. rapp password set          デバイスのパスワードを設定
  2. rapp relay set <アドレス:ポート> <key>   Mac と別のネットワークにあるときだけ
  3. rapp connect               接続文字列を表示。Mac の rApp の「デバイスを追加」に貼り付け
データフォルダー: $home/rapp"
echo
