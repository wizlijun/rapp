#!/bin/sh
# Install or upgrade rApp on a Linux machine with no screen (headless design §2):
#   sudo ./install.sh [--user <账号>] [--no-systemd] [--root <目录>]
# The programs go to <root>/<version>/ (/opt/rapp by default) with <root>/current pointing at them; the service runs
# as <账号> (default: the one that ran sudo), never as root. Running it again reinstalls or upgrades; the data
# directory (~<账号>/rapp) is never touched. --no-systemd (containers, tests) installs no unit: start
# <root>/current/rapp-service as that account yourself. --root is for tests.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
user=${SUDO_USER:-}
systemd=1
root=/opt/rapp
lib=/usr/local/lib/rapp
while [ $# -gt 0 ]; do
    case "$1" in
    --user) user=${2:?--user 后面要写账号}; shift 2 ;;
    --no-systemd) systemd=0; shift ;;
    --root) root=${2:?--root 后面要写目录}; shift 2 ;;
    *) echo "不认识的参数：$1" >&2; exit 2 ;;
    esac
done
die() { echo "install.sh: $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || die "要用 sudo 运行：sudo ./install.sh"
[ -n "$user" ] || die "要写运行账号：sudo ./install.sh --user <账号>"
id -u "$user" >/dev/null 2>&1 || die "没有这个账号：$user"
[ "$user" != root ] && [ "$(id -u "$user" 2>/dev/null || echo 0)" != 0 ] || die "不能用 root 当运行账号，换一个普通账号：--user <账号>"
group=$(id -gn "$user")
home=$(getent passwd "$user" | cut -d: -f6)
[ -n "$home" ] || die "找不到 $user 的家目录"
[ "$(uname -m)" = aarch64 ] || die "这个包只给 ARM64（aarch64）的机器用，这台是 $(uname -m)"
name=$(basename "$here")
version=${name#rapp-}
version=${version%-linux-arm64-headless}
case "$version" in
*[!0-9.]* | "" | .* | *.) die "包的目录名不对：${name}（要是 rapp-<版本>-linux-arm64-headless）" ;;
esac
for p in rapp-service rapp-term rapp-cli rapp rollback.sh rapp.service rapp-rollback.service; do
    [ -f "$here/$p" ] || die "包里少了 $p"
done

# tmux is the terminal window here (design §3); curl and tar fetch and unpack new versions.
missing=""
for t in tmux curl tar; do command -v "$t" >/dev/null 2>&1 || missing="$missing $t"; done
if [ -n "$missing" ]; then
    command -v apt-get >/dev/null 2>&1 || die "缺${missing}，这台没有 apt-get，先自己装上"
    echo "安装${missing}…"
    DEBIAN_FRONTEND=noninteractive apt-get install -y$missing >/dev/null 2>&1 || {
        apt-get update >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y$missing >/dev/null
    } || die "装不上${missing}：联网以后再运行一次"
fi

mkdir -p "$root"
dest="$root/$version"
rm -rf "$root/.install-$version"
mkdir "$root/.install-$version"
for p in rapp-service rapp-term rapp-cli rapp; do install -m 0755 "$here/$p" "$root/.install-$version/$p"; done
for p in LICENSE README.txt BUILD-INFO.json; do [ -f "$here/$p" ] && install -m 0644 "$here/$p" "$root/.install-$version/$p"; done
"$root/.install-$version/rapp-service" --version >/dev/null || die "rapp-service 在这台上起不来"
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
    command -v systemctl >/dev/null 2>&1 || die "这台没有 systemd：加 --no-systemd 再装，然后自己起服务"
    # rollback.sh is run by systemd: root's, outside the directory the service account can write.
    install -d -m 0755 "$lib"
    install -m 0755 -o root -g root "$here/rollback.sh" "$lib/rollback.sh"
    sed -e "s|@USER@|$user|g" -e "s|@ROOT@|$root|g" "$here/rapp.service" > /etc/systemd/system/rapp.service
    sed -e "s|@USER@|$user|g" -e "s|@ROOT@|$root|g" -e "s|@LIB@|$lib|g" "$here/rapp-rollback.service" > /etc/systemd/system/rapp-rollback.service
    systemctl daemon-reload
    systemctl reset-failed rapp.service 2>/dev/null || true
    systemctl enable rapp.service >/dev/null 2>&1
    systemctl restart rapp.service
    echo "装好了：rApp ${version}，服务 rapp.service 已经起来，开机自动起。"
else
    echo "装好了：rApp ${version}（没装 systemd 单元）。起服务：sudo -u $user $root/current/rapp-service"
fi
cat <<EOF

下一步（用 $user 运行，不要加 sudo）：
  1. rapp password set          设被控端密码
  2. rapp relay set <地址:端口> <key>   和 Mac 不在同一个网里时才要
  3. rapp connect               打出连接串，贴到 Mac 上 rApp 的「添加设备」
数据目录：$home/rapp
EOF
