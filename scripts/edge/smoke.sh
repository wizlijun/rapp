#!/bin/sh
# Smoke test of the JetKVM package (rapp-edge design §3, acceptance): the programs start, `rapp password set --stdin`,
# `rapp connect` prints a string, a terminal opens in tmux, is typed into and read back, and outlives a restart of the
# service. Runs in an ARMv7 BusyBox/uClibc container (scripts/test-edge.sh) or on the JetKVM itself, in the unpacked
# package. Everything goes under a temporary directory with its own tmux server; on the JetKVM stop rApp first
# (/userdata/init.d/S95rapp stop): only one rapp-service runs at a time.
#   sh smoke.sh            exit 0 when every step passed
here=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d /tmp/rapp-smoke.XXXXXX)
export RAPP_HOME="$T/data" RAPP_LOG_DIR="$T/log" RAPP_BIN_DIR="$here" HOME="$T/home" TMUX_TMPDIR="$T/tmux"
export PATH="$here:$PATH"
mkdir -p "$HOME" "$TMUX_TMPDIR"
failed=0
svc=

ok() { echo "ok    $*"; }
bad() {
    echo "FAIL  $*"
    failed=1
}
cleanup() {
    [ -n "$svc" ] && kill "$svc" 2>/dev/null
    tmux kill-server 2>/dev/null
    sleep 1
}
rss() { # VmRSS of pid $1, in kB
    awk '/^VmRSS:/ { print $2 }' "/proc/$1/status" 2>/dev/null
}
start_service() {
    "$here/rapp-service" >>"$T/service.out" 2>&1 </dev/null &
    svc=$!
    i=0
    while [ $i -lt 60 ]; do
        [ -s "$RAPP_HOME/local/ipc.token" ] && "$here/rapp-cli" relay >/dev/null 2>&1 && return 0
        sleep 1
        i=$((i + 1))
    done
    return 1
}

echo "== $(uname -a)"
for p in rapp-service rapp-cli; do
    v=$("$here/$p" --version 2>&1) && ok "$p --version: $v" || bad "$p --version: $v"
done
# rapp-term takes subcommands only: its version is `rapp-term version`.
v=$("$here/rapp-term" version 2>&1) && ok "rapp-term version: $v" || bad "rapp-term version: $v"
v=$("$here/tmux" -V 2>&1) && ok "tmux -V: $v" || bad "tmux -V: $v"

if start_service; then ok "rapp-service is up (pid $svc)"; else
    bad "rapp-service did not come up in 60 s"
    tail -20 "$T/service.out" "$T/log/service.log" 2>/dev/null
    cleanup
    exit 1
fi

r=$(printf 'smoke-password-1\n' | "$here/rapp-cli" password set --stdin 2>&1) && ok "rapp password set --stdin: $r" || bad "rapp password set --stdin: $r"
r=$("$here/rapp-cli" connect 2>/dev/null) && [ -n "$r" ] && ok "rapp connect printed a string (${#r} characters)" || bad "rapp connect: $r"
r=$("$here/rapp-cli" relay 2>&1) && ok "rapp relay: $(echo "$r" | head -1)" || bad "rapp relay: $r"
r=$("$here/rapp-cli" share 2>&1) && ok "rapp share (list): $(echo "$r" | head -1)" || bad "rapp share: $r"

r=$("$here/rapp-cli" term open --name smoke --json 2>&1) && ok "rapp term open: $r" || bad "rapp term open: $r"
sleep 3
s=$(tmux ls 2>/dev/null | head -1)
[ -n "$s" ] && ok "tmux has the terminal: $s" || bad "no tmux session"
# Typed straight into its tmux window, as a person at the JetKVM would: rApp's gate for commands from programs is not
# what this checks.
session=${s%%:*}
[ -n "$session" ] && tmux send-keys -t "$session" 'echo smoke-$((6*7))' Enter
sleep 3
r=$("$here/rapp-cli" term read smoke 2>&1)
case $r in
*smoke-42*) ok "rapp term read shows what was typed" ;;
*) bad "rapp term read: $r" ;;
esac
r=$("$here/rapp-cli" term ls 2>&1) && ok "rapp term ls: $(echo "$r" | grep -c smoke) line(s) named smoke" || bad "rapp term ls: $r"

kb=$(rss "$svc")
echo "      rapp-service VmRSS: ${kb:-?} kB"
for p in $(ps -o pid,args 2>/dev/null | awk '/rapp-term/ && !/awk/ { print $1 }'); do
    echo "      rapp-term (pid $p) VmRSS: $(rss "$p") kB"
done
p=$(ps -o pid,args 2>/dev/null | awk '/tmux/ && !/awk/ { print $1; exit }')
[ -n "$p" ] && echo "      tmux (pid $p) VmRSS: $(rss "$p") kB"

kill "$svc"
wait "$svc" 2>/dev/null
svc=
s2=$(tmux ls 2>/dev/null | head -1)
[ -n "$s2" ] && ok "the terminal outlives the service: $s2" || bad "the terminal went with the service"
if start_service; then ok "rapp-service is up again"; else bad "rapp-service did not come up again"; fi
sleep 3
r=$("$here/rapp-cli" term read smoke 2>&1)
case $r in
*smoke-42*) ok "the terminal is found again after the restart" ;;
*) bad "after the restart, rapp term read: $r" ;;
esac

cleanup
if [ $failed = 0 ]; then
    echo "== all passed"
    rm -rf "$T"
else
    echo "== something failed; the logs are in $T"
    tail -30 "$T/service.out" "$T/log/service.log" 2>/dev/null
fi
exit $failed
