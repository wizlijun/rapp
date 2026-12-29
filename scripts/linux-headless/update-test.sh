#!/bin/bash
# Inside a systemd container (scripts/test-linux-headless-update.sh): install version N with its systemd units, open a
# terminal in tmux with a process running, upgrade to N+1 from a local https update site (rapp update) and check the
# terminal is still there; then offer a broken N+2 (says its version, crashes on start) and check systemd puts N+1
# back by itself and the service says so. Needs /pkg/{OLD,NEW,BAD=version} from the outer script.
set -euo pipefail
say() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*" >&2; journalctl -u rapp -u rapp-rollback --no-pager | tail -40 >&2 || true; exit 1; }
export DEBIAN_FRONTEND=noninteractive
say "$(. /etc/os-release && echo "$PRETTY_NAME") $(uname -m)，systemd $(systemctl --version | sed -n 1p | awk '{print $2}')"
useradd -m -s /bin/bash unitree
as() { runuser -u unitree -- env HOME=/home/unitree USER=unitree LANG=C.UTF-8 PATH=/usr/local/bin:/usr/bin:/bin "$@"; }
wait_up() { for _ in $(seq 1 150); do as rapp update status >/dev/null 2>&1 && return 0; sleep 0.2; done; fail "service not up"; }

say "本地的 https 更新站 updates.test"
site=/srv/site; mkdir -p "$site" /srv/ca
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=rapp test CA" -keyout /srv/ca/ca.key -out /srv/ca/ca.crt 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj "/CN=updates.test" -keyout /srv/ca/site.key -out /srv/ca/site.csr 2>/dev/null
printf 'subjectAltName=DNS:updates.test\n' > /srv/ca/ext
openssl x509 -req -in /srv/ca/site.csr -CA /srv/ca/ca.crt -CAkey /srv/ca/ca.key -CAcreateserial -days 2 -extfile /srv/ca/ext -out /srv/ca/site.crt 2>/dev/null
cp /srv/ca/ca.crt /usr/local/share/ca-certificates/rapp-test.crt && update-ca-certificates >/dev/null
echo "127.0.0.1 updates.test" >> /etc/hosts
cat > /srv/serve.py <<'PY'
import http.server, ssl, functools
h = functools.partial(http.server.SimpleHTTPRequestHandler, directory="/srv/site")
s = http.server.ThreadingHTTPServer(("127.0.0.1", 443), h)
c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain("/srv/ca/site.crt", "/srv/ca/site.key")
s.socket = c.wrap_socket(s.socket, server_side=True)
s.serve_forever()
PY
systemd-run --unit=fake-site python3 /srv/serve.py >/dev/null
offer() { # <版本> <包>
    cp "$2" "$site/"
    local f; f=$(basename "$2")
    python3 - "$1" "$f" "$site" <<'PY'
import hashlib, json, os, sys
v, f, site = sys.argv[1:]
p = os.path.join(site, f)
doc = {"version": v, "notes": "test", "assets": {
    "macos-arm64": {"url": "https://updates.test/rapp-%s-macos-arm64.zip" % v, "sha256": "0" * 64, "size": 1},
    "linux-arm64-headless": {"url": "https://updates.test/" + f, "sha256": hashlib.sha256(open(p, "rb").read()).hexdigest(), "size": os.path.getsize(p)}}}
open(os.path.join(site, "latest.json"), "w").write(json.dumps(doc, indent=1))
PY
    echo "latest.json 现在是 $1"
}
# curl comes with install.sh below; python checks the site (and the test CA) here.
probe='import urllib.request; print("https://updates.test 可以连：", urllib.request.urlopen("https://updates.test/").status)'
for _ in $(seq 1 50); do python3 -c "$probe" >/dev/null 2>&1 && break; sleep 0.2; done
python3 -c "$probe"

say "装 ${OLD}（带 systemd 单元）"
mkdir -p /tmp/old && tar -xzf "/pkg/rapp-$OLD-linux-arm64-headless.tar.gz" -C /tmp/old
/tmp/old/rapp-$OLD-linux-arm64-headless/install.sh --user unitree
systemctl is-enabled rapp.service
systemctl show rapp.service -p User -p KillMode -p Restart -p StartLimitBurst -p StartLimitIntervalUSec -p OnFailure
wait_up
echo 'upd-Passw0rd' | as rapp password set --stdin
# The test's update site, and no automatic install while this test drives the updates.
python3 - <<'PY'
import json
p = "/home/unitree/rapp/local/service.json"
c = json.load(open(p)); c["update_url"] = "https://updates.test/latest.json"; c["auto_update"] = False
json.dump(c, open(p, "w"))
PY
systemctl restart rapp.service
wait_up
as rapp update status

say "开一个终端，里面跑着 sleep"
as rapp term open --name keep --cwd /home/unitree
session=$(as tmux -L rapp ls -F '#{session_name}' | grep '^rapp-' | sed -n 1p)
[ -n "$session" ] || fail "no tmux session"
# Typed into the window (rapp term send of a shell command would wait for the owner's yes in rApp).
keys() { as tmux -L rapp send-keys -t "$session" -l "$1" && as tmux -L rapp send-keys -t "$session" Enter; }
keys 'sleep 7777 & echo started-$((6*7))'
for _ in $(seq 1 50); do as rapp term read keep --lines 20 | grep started-42 >/dev/null && break; sleep 0.2; done
sleep_pid=$(pgrep -f 'sleep 7777' | sed -n 1p); run_pid=$(pgrep -f 'rapp-term run' | sed -n 1p)
[ -n "$sleep_pid" ] && [ -n "$run_pid" ] || fail "no terminal"
echo "sleep 的进程 ${sleep_pid}，rapp-term run 的进程 $run_pid"
svc_pid=$(systemctl show -p MainPID --value rapp.service)

say "在线升级 $OLD → ${NEW}（rapp update）"
offer "$NEW" "/pkg/rapp-$NEW-linux-arm64-headless.tar.gz"
as rapp update --yes --timeout 600
echo "current → $(readlink /opt/rapp/current)，previous → $(readlink /opt/rapp/previous)"
[ "$(readlink /opt/rapp/current)" = "$NEW" ] && [ "$(readlink /opt/rapp/previous)" = "$OLD" ] || fail "links"
[ "$(systemctl show -p MainPID --value rapp.service)" != "$svc_pid" ] || fail "the service did not restart"
as rapp update status
kill -0 "$sleep_pid" && echo "sleep $sleep_pid 还在" || fail "the sleep in the terminal was killed"
kill -0 "$run_pid" && echo "rapp-term run $run_pid 还在" || fail "the terminal was killed"
as tmux -L rapp ls
keys 'echo after-$((6*7))'
for _ in $(seq 1 50); do as rapp term read keep --lines 20 | grep after-42 >/dev/null && break; sleep 0.2; done
as rapp term read keep --lines 4 | grep after-42 || fail "the terminal does not answer after the upgrade"

say "坏版本 ${BAD}：报得出版本号，一跑就崩"
mkdir -p /tmp/bad && tar -xzf "/pkg/rapp-$NEW-linux-arm64-headless.tar.gz" -C /tmp/bad
mv "/tmp/bad/rapp-$NEW-linux-arm64-headless" "/tmp/bad/rapp-$BAD-linux-arm64-headless"
printf '#!/bin/sh\n[ "$1" = --version ] && { echo "rapp-service %s"; exit 0; }\necho "rapp-service %s: crash on purpose" >&2\nexit 1\n' "$BAD" "$BAD" \
    > "/tmp/bad/rapp-$BAD-linux-arm64-headless/rapp-service"
tar -czf "/tmp/rapp-$BAD-linux-arm64-headless.tar.gz" -C /tmp/bad "rapp-$BAD-linux-arm64-headless"
offer "$BAD" "/tmp/rapp-$BAD-linux-arm64-headless.tar.gz"
as rapp update --yes --timeout 60 || echo "（rapp update 退出码 $?：新版本起不来，这一步本来就等不到）"

say "等 systemd 自动退回"
for _ in $(seq 1 120); do
    [ "$(readlink /opt/rapp/current)" = "$NEW" ] && systemctl is-active -q rapp.service && break
    sleep 1
done
echo "current → $(readlink /opt/rapp/current)，previous → $(readlink /opt/rapp/previous)，rolled-back：$(cat /opt/rapp/rolled-back)"
[ "$(readlink /opt/rapp/current)" = "$NEW" ] || fail "not rolled back"
[ "$(cat /opt/rapp/rolled-back)" = "$BAD" ] || fail "rolled-back"
journalctl -u rapp -u rapp-rollback --no-pager -o cat | grep -E "crash on purpose|Start request repeated|rapp-rollback|Failed with result" | tail -12
wait_up
as rapp update status || true
as rapp update status --json | grep '新版本没能启动，已回到上一版' >/dev/null || fail "the service does not say it was put back"
# rapp doctor says it too (Linux alignment check #6: the headless package's system_checks).
{ as rapp doctor || true; } | grep '新版本起不来，自动退回了上一版' >/dev/null || fail "rapp doctor does not say it was put back"
kill -0 "$sleep_pid" && echo "sleep $sleep_pid 还在" || fail "the sleep in the terminal was killed"
keys 'echo still-$((6*7))'
for _ in $(seq 1 50); do as rapp term read keep --lines 20 | grep still-42 >/dev/null && break; sleep 0.2; done
as rapp term read keep --lines 4 | grep still-42 || fail "the terminal does not answer after the rollback"
say "PASS"
