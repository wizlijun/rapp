#!/bin/bash
# The smoke test of the headless package inside one container (headless design §6), run by
# scripts/test-linux-headless.sh as root in linux/arm64 ubuntu:20.04 and ubuntu:22.04. No systemd in a container:
# install.sh --no-systemd, and the service is started (and restarted) by hand. Needs $PKG in /pkg.
set -euo pipefail
say() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*" >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
say "$(. /etc/os-release && echo "$PRETTY_NAME") $(uname -m), glibc $(ldd --version | sed -n 1p | awk '{print $NF}')"
apt-get update -qq >/dev/null
apt-get install -y -qq binutils file procps >/dev/null
useradd -m -s /bin/bash unitree
mkdir -p /tmp/pkg && tar -xzf "/pkg/$PKG" -C /tmp/pkg
d=$(ls -d /tmp/pkg/rapp-*)

say "1. 四个程序不链图形库"
for p in rapp-service rapp-term rapp-cli rapp-center; do
    echo "$p: $(file -b "$d/$p" | cut -d, -f1-2)"
    readelf -d "$d/$p" | awk '/NEEDED/{print "    " $NF}'
done
if readelf -d "$d"/rapp-service "$d"/rapp-term "$d"/rapp-cli "$d"/rapp-center | grep NEEDED | grep -Ei 'gtk|gdk|wayland|x11|xcb|webkit|egl'; then
    fail "linked a graphics library"
fi
echo "没有 gtk / wayland / X11 / webkit"

say "2. install.sh --no-systemd，不带界面起服务"
"$d/install.sh" --user unitree --no-systemd
ls -l /opt/rapp /usr/local/bin/rapp
command -v bwrap >/dev/null && command -v socat >/dev/null || fail "install.sh did not install bubblewrap and socat"
echo "bwrap、socat 装上了"
as() { runuser -u unitree -- env HOME=/home/unitree USER=unitree LANG=C.UTF-8 PATH=/usr/local/bin:/usr/bin:/bin "$@"; }
start_svc() {
    runuser -u unitree -- env HOME=/home/unitree USER=unitree INVOCATION_ID=smoke \
        setsid /opt/rapp/current/rapp-service >>/tmp/rapp-service.log 2>&1 </dev/null &
    for _ in $(seq 1 150); do as rapp update status >/dev/null 2>&1 && return 0; sleep 0.2; done
    cat /tmp/rapp-service.log
    fail "the service did not come up"
}
start_svc
echo "服务进程：$(pgrep -a -x rapp-service)"
[ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] && echo "没有 DISPLAY / WAYLAND_DISPLAY"
as rapp update status

say "3. rapp password set --stdin，rapp connect"
echo 'smoke-Passw0rd' | as rapp password set --stdin
as rapp connect

say "   rapp relay set / rapp relay / rapp relay off"
key="rapp$(head -c16 /dev/urandom | base32 | tr -d '=' | tr 'A-Z' 'a-z')"
as rapp relay
as rapp relay set 127.0.0.1:9 "$key"
as rapp relay
if as rapp relay set 127.0.0.1:9 not-a-key; then fail "a bad key was taken"; fi
as rapp relay off
as rapp relay

say "4. 经 tmux 开一个终端，打字回显"
as rapp term open --name smoke --cwd /home/unitree
# rApp's tmux server is its own (tmux -L rapp): the account's default one has none of them.
as tmux -L rapp ls
if as tmux ls 2>/dev/null | grep '^rapp-'; then fail "a terminal in the default tmux server"; fi
# The session is named after the terminal (rapp-<name>-<ticket>) once its holder is up.
for _ in $(seq 1 25); do as tmux -L rapp ls -F '#{session_name}' | grep '^rapp-smoke-' >/dev/null && break; sleep 0.2; done
session=$(as tmux -L rapp ls -F '#{session_name}' | grep '^rapp-smoke-' | sed -n 1p)
[ -n "$session" ] || fail "no tmux session named after the terminal: $(as tmux -L rapp ls -F '#{session_name}' | tr '\n' ' ')"
# Typing into the window, as a person at this machine would: tmux sends the keys to its pane, rapp-term run passes them
# to the shell, and rApp reads the screen back. (`rapp term send` of a shell command waits for the owner's yes in
# rApp: that is checked at the end.)
keys() { as tmux -L rapp send-keys -t "$session" -l "$1" && as tmux -L rapp send-keys -t "$session" Enter; }
read_until() { # <名字> <要找的字>
    for _ in $(seq 1 50); do
        if as rapp term read "$1" --lines 20 | grep -- "$2" >/dev/null; then as rapp term read "$1" --lines 6; return 0; fi
        sleep 0.2
    done
    as rapp term read "$1" --lines 20 || true
    fail "no $2 in $1"
}
# What the shell prints is ok-42; the typed line shows ok-$((6*7)): the 42 can only come from the shell.
keys 'echo ok-$((6*7))'
read_until smoke 'ok-42'
# What a terminal app gives (Linux alignment check #12); the service here runs with no LANG at all.
keys 'echo "env-$TERM-$COLORTERM-$LANG"'
read_until smoke 'env-xterm-256color-truecolor-C.UTF-8'

say "   重启服务进程，终端还在、还能读写"
term_pid=$(pgrep -f 'rapp-term run' | sed -n 1p)
pkill -TERM -x rapp-service
for _ in $(seq 1 50); do pgrep -x rapp-service >/dev/null || break; sleep 0.2; done
pgrep -x rapp-service >/dev/null && fail "the service did not stop"
echo "服务停了；终端进程 $term_pid 还在：$(ps -o pid=,comm= -p "$term_pid")"
start_svc
as tmux -L rapp ls
keys 'echo again-$((6*7))'
read_until smoke 'again-42'
[ "$(pgrep -f 'rapp-term run' | sed -n 1p)" = "$term_pid" ] || fail "the terminal process changed"

say "   rapp term send 往 shell 送命令：照旧要东家在 rApp 里点允许"
set +e
as rapp term send smoke 'echo from-send' --hold 2
rc=$?
set -e
echo "退出码 ${rc}（7 = 还在等东家点允许，6 = 没同意）"
[ "$rc" = 7 ] || [ "$rc" = 6 ] || fail "the gate did not ask"
say "PASS $(. /etc/os-release && echo "$PRETTY_NAME")"
