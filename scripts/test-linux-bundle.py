#!/usr/bin/env python3
"""Smoke-test assembled Linux workers, global share numbers and the CLI in isolation.

Does not launch the GUI, install a service, contact a relay or use saved devices.
"""
import base64
import http.client
import json
import os
import queue
from pathlib import Path
import re
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import zlib

repo = Path(__file__).resolve().parents[1]
bundle = Path(sys.argv[1] if len(sys.argv) > 1 else repo / 'gui/build/linux/x64/release/bundle').resolve()
version = tomllib.loads((repo / 'rust/Cargo.toml').read_text())['workspace']['package']['version']
protocol_source = (repo / 'rust/client-core/src/protocol.rs').read_text()
protocol = re.search(r'^pub const VERSION: u8 = (\d+);$', protocol_source, re.MULTILINE)
assert protocol, 'client protocol version declaration not found'
for name in ['rapp', 'rapp-gui', 'rapp-cli', 'rapp-client', 'rapp-session', 'rapp-host', 'rapp-service', 'rapp-hub', 'rapp-term', 'rapp-center', 'rapp-speech']:
    assert (bundle / name).is_file() and os.access(bundle / name, os.X_OK), name
assert subprocess.check_output([bundle / 'rapp', '--version'], text=True).strip() == f'rapp {version}'
assert json.loads(subprocess.check_output([bundle / 'rapp-client', 'version', '--json'], text=True)) == {
    'version': version, 'protocol': int(protocol[1]),
}


assert json.loads(subprocess.check_output([bundle / 'rapp-speech', '--version'], text=True)) == {
    'version': version, 'backend': 'whisper.cpp', 'local': True,
}


class Echo(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(3)
        try:
            while data := self.request.recv(65536):
                self.request.sendall(data)
        except OSError:
            pass  # Protocol probes may close without reading the echoed handshake.


class EchoServer(socketserver.ThreadingTCPServer):
    daemon_threads = True


def sockets_of(pid):
    """Only this test's service sockets; never infer listeners from other processes."""
    inodes = set()
    for fd in Path(f'/proc/{pid}/fd').iterdir():
        try:
            target = os.readlink(fd)
        except OSError:
            continue
        if target.startswith('socket:['):
            inodes.add(target[8:-1])
    rows = []
    for kind in ['tcp', 'tcp6', 'udp', 'udp6']:
        table = Path(f'/proc/{pid}/net/{kind}')
        if not table.exists() and kind.endswith('6'):
            continue  # A kernel without IPv6 has no tcp6/udp6 table.
        for line in table.read_text().splitlines()[1:]:
            fields = line.split()
            if fields[9] in inodes:
                address, port = fields[1].split(':')
                rows.append((kind, address, int(port, 16), fields[3]))
    return rows


with tempfile.TemporaryDirectory(prefix='rapp-bundle-') as td, EchoServer(('127.0.0.1', 0), Echo) as shared:
    root = Path(td)
    local = root / 'local'
    local.mkdir(mode=0o700)
    # The OS picks a non-default port. A bind race fails the test; it never falls
    # back to the user's service port.
    with socket.socket() as reserve:
        reserve.bind(('127.0.0.1', 0))
        ipc_port = reserve.getsockname()[1]
    bundle_key = 'rapp' + base64.b32encode(os.urandom(16)).decode('ascii').lower().rstrip('=')
    (local / 'service.json').write_text(json.dumps({
        'id': '987654321', 'name': 'Linux bundle test', 'password': 'test-only',
        'key': bundle_key,
        'port': 0, 'ipc_port': ipc_port, 'auto_lock': False, 'check_updates': False,
    }))
    env = {**os.environ, 'RAPP_HOME': str(root), 'RAPP_LOCAL': str(local),
           'RAPP_BIN_DIR': str(bundle), 'RAPP_LOG_DIR': str(root / 'logs'),
           'RAPP_GUI': str(root / 'no-gui'), 'PATH': '/usr/bin:/bin'}
    port = shared.server_address[1]
    echo_thread = threading.Thread(target=shared.serve_forever, kwargs={'poll_interval': .05}, daemon=True)
    echo_thread.start()

    def cli(*args):
        return subprocess.check_output([bundle / 'rapp', *args], env=env, text=True, stderr=subprocess.STDOUT, timeout=15)

    def ipc(command):
        with socket.create_connection(('127.0.0.1', ipc_port), timeout=2) as connection:
            connection.sendall((json.dumps({'token': (local / 'ipc.token').read_text().strip()}) + '\n' +
                                json.dumps(command) + '\n').encode())
            with connection.makefile('rb') as lines:
                return json.loads(lines.readline())

    def row():
        reply = ipc({'cmd': 'shares'})
        assert reply['ok'], reply
        return next(s for s in reply['shares'] if s['port'] == port)

    try:
        with (root / 'stderr.log').open('w') as log:
            process = subprocess.Popen([bundle / 'rapp-service'], env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log)
            try:
                status = None
                end = time.monotonic() + 15
                while time.monotonic() < end:
                    assert process.poll() is None, 'bundled service exited before readiness'
                    try:
                        status = ipc({'cmd': 'status'})
                        if status.get('ok'):
                            break
                    except (OSError, ValueError):
                        pass
                    time.sleep(.1)
                assert status and status.get('ok'), 'bundled service did not become ready'
                has_apps = status['permissions'].get('applications') is True
                assert status['capabilities'] == {'graphical': True, 'desktop': True, 'applications': has_apps, 'installed': has_apps, 'clip_set': True, 'terminal': True, 'ports': True, 'reply': True, 'res': True, 'term_cmd': True}, status['capabilities']
                assert status['permissions']['platform'] == 'linux', status['permissions']
                # Exercise the real hub -> QUIC service path: device-password login & rotation (0.15.83),
                # capability/OS advertisement, and live Linux desktop capture when screen_recording is ready.
                # Only capture is requested: no input, clipboard operation or screen lock.
                visitor = root / 'visitor'
                (visitor / 'local').mkdir(parents=True, mode=0o700)
                (visitor / 'local' / 'service.json').write_text(json.dumps({'key': bundle_key}))
                hub_env = {**env, 'RAPP_HOME': str(visitor), 'RAPP_LOCAL': str(visitor / 'local')}
                hub = subprocess.Popen([bundle / 'rapp-hub'], env=hub_env, stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, stderr=log, text=True)
                events = queue.Queue()
                def read_events():
                    for line in hub.stdout:
                        events.put(json.loads(line))
                threading.Thread(target=read_events, daemon=True).start()
                def ask(command, expect_error=False):
                    req = time.monotonic_ns()
                    hub.stdin.write(json.dumps({**command, 'req': req}) + '\n')
                    hub.stdin.flush()
                    deadline = time.monotonic() + 15
                    while True:
                        event = events.get(timeout=max(.001, deadline - time.monotonic()))
                        if event.get('req') == req:
                            if not expect_error:
                                assert event['event'] != 'error', event
                            return event
                try:
                    host = status['id']
                    ask({'cmd': 'add_host', 'id': f'{host}@127.0.0.1:{status["port"]}', 'password': 'test-only'})
                    paired_file = local / 'paired.json'
                    assert paired_file.is_file() and (paired_file.stat().st_mode & 0o777) == 0o600, paired_file
                    apps = ask({'cmd': 'apps', 'id': host})
                    expected_os = 'omarchy' if Path('/usr/share/omarchy/shell').exists() else 'linux'
                    assert apps.get('os') == expected_os, apps
                    assert apps['capabilities']['applications'] is has_apps, apps
                    assert apps['capabilities']['installed'] is has_apps, apps
                    if status['permissions']['screen_recording']:
                        assert any(a['app'] == 'desktop:' and a['displays'] for a in apps['apps']), apps
                        opened = ask({'cmd': 'open', 'id': host, 'app': 'desktop:', 'embed': True})
                        with socket.create_connection(('127.0.0.1', opened['port']), timeout=10) as view:
                            def string(value):
                                value = value.encode()
                                return struct.pack('<H', len(value)) + value
                            # Embedded Swift and Rust clients leave the app empty:
                            # the authenticated tunnel is already bound to desktop:.
                            hello = bytes([int(protocol[1])]) + string(opened['token']) + string('') + struct.pack('<BBf', 2, 5, 1.)
                            view.sendall(bytes([1]) + struct.pack('<I', len(hello)) + hello)
                            stream = view.makefile('rb')
                            saw_ready = False
                            locked = False
                            for _ in range(20):
                                header = stream.read(5)
                                assert len(header) == 5, 'desktop worker disconnected'
                                kind, size = header[0], struct.unpack('<I', header[1:])[0]
                                assert size <= 64 * 1024 * 1024
                                payload = stream.read(size)
                                assert len(payload) == size
                                assert kind != 3, payload
                                if kind == 2:
                                    saw_ready = True
                                if kind == 34 and payload == b'\x01':
                                    assert saw_ready, 'screen lock arrived before Ready'
                                    locked = True
                                    break
                                if kind == 4:
                                    assert payload[21] & 7 == 7, 'first picture must be a full frame'
                                    tiles = zlib.decompressobj().decompress(payload[22:])
                                    assert struct.unpack('<H', tiles[:2])[0] > 0
                                    break
                            else:
                                raise AssertionError('no desktop frame through the hub/service')
                        if locked:
                            print('PASS bundled hub -> service -> desktop worker over QUIC (screen locked; frame withheld)')
                        else:
                            print('PASS bundled hub -> service -> desktop capture over QUIC')
                    # Rotating the host password clears paired.json and requires login_host with the new password.
                    assert ipc({'cmd': 'set_password', 'password': 'rotated-pw'}).get('ok') is True
                    refused = ask({'cmd': 'apps', 'id': host}, expect_error=True)
                    assert refused['event'] == 'error' and 'password' in refused.get('error', '').lower(), refused
                    bad_login = ask({'cmd': 'login_host', 'id': host, 'password': 'test-only'}, expect_error=True)
                    assert bad_login['event'] == 'error', bad_login
                    ask({'cmd': 'login_host', 'id': host, 'password': 'rotated-pw'})
                    apps2 = ask({'cmd': 'apps', 'id': host})
                    assert apps2.get('os') == expected_os, apps2
                    print('PASS bundled hub -> service device-password pairing and rotation')
                finally:
                    hub.stdin.close()
                    try:
                        hub.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        hub.kill()
                        hub.wait(timeout=5)
                cli('hosts')
                upd_status = json.loads(cli('update', 'status', '--json'))
                assert upd_status['ok'] is True and upd_status['state'] == 'off' and upd_status['current'] == version, upd_status
                upd_apply = subprocess.run([bundle / 'rapp', 'update', '--json'],
                    env=env, text=True, capture_output=True, timeout=15)
                assert upd_apply.returncode == 7, upd_apply
                upd_err = json.loads(upd_apply.stdout)
                assert upd_err['ok'] is False and upd_err['error'] == 'not_launchd', upd_err
                assert upd_err['page'] == 'https://github.com/wizlijun/rapp/releases', upd_err
                lbl0 = ipc({'cmd': 'labels'})
                assert lbl0 == {'ok': True, 'rev': 0, 'labels': {}}, lbl0
                lbl_set = ipc({'cmd': 'set_label', 'app': 'term:pty:linux1', 'title': 'Linux 后端', 'note': '仅存本机加密表'})
                assert lbl_set == {'ok': True, 'rev': 1}, lbl_set
                assert (local / 'labels.json').stat().st_mode & 0o777 == 0o600
                lbl1 = ipc({'cmd': 'labels'})
                assert lbl1['rev'] == 1 and lbl1['labels']['term:pty:linux1']['title'] == 'Linux 后端', lbl1
                lbl_rst = ipc({'cmd': 'reset_label', 'app': 'term:pty:linux1'})
                assert lbl_rst == {'ok': True, 'rev': 2}, lbl_rst
                assert ipc({'cmd': 'labels'})['labels'] == {}
                assert cli('term', 'restore', '--list') == '没有可以恢复的终端\n'
                assert cli('term', 'restore') == '没有可以恢复的终端\n'
                assert cli('term', 'restore', '--forget') == '已清掉 0 个\n'
                saved_dir = local / 'term' / 'saved'
                saved_dir.mkdir(parents=True, mode=0o700, exist_ok=True)
                btime = next(int(l.split()[1]) for l in Path('/proc/stat').read_text().splitlines() if l.startswith('btime '))
                now_ts = int(time.time())
                saved_ts = btime - 60 if now_ts - (btime - 60) <= 29 * 86400 else now_ts - 3600
                snap_key = '00000000000000a1'
                snap_file = saved_dir / f'{snap_key}.json'
                snap_file.write_text(json.dumps({
                    'v': 1, 'key': snap_key, 'name': 'linux-snap', 'named': True,
                    'shell': '/bin/sh', 'cwd': str(root), 'prog': 'claude', 'cmd': 'claude -c',
                    'started': saved_ts - 10, 'saved': saved_ts,
                }))
                snap_file.chmod(0o600)
                term_saved = ipc({'cmd': 'term_saved'})
                assert term_saved['ok'] is True and len(term_saved['saved']) == 1, term_saved
                assert term_saved['saved'][0]['key'] == snap_key and term_saved['saved'][0]['boot'] is (saved_ts < btime), term_saved
                assert term_saved['saved'][0]['cwd'] == str(root) and term_saved['saved'][0]['prog'] == 'claude', term_saved
                listed = cli('term', 'restore', '--list')
                assert 'linux-snap' in listed and 'claude' in listed and str(root) in listed, listed
                assert cli('term', 'restore', '--forget') == '已清掉 1 个\n'
                assert snap_file.exists() and json.loads(snap_file.read_text()).get('cleared') is True
                assert cli('term', 'restore', '--list') == '没有可以恢复的终端\n'
                hist_out = cli('term', 'hist')
                assert snap_key in hist_out and 'linux-snap' in hist_out, hist_out
                assert cli('term', 'restore', '--forget', snap_key) == '已删掉 1 份\n'
                assert not snap_file.exists()
                center0 = cli('center')
                state0 = cli('state')
                assert center0 == state0 and '中心服务：没开' in center0, (center0, state0)
                assert ipc({'cmd': 'state'})['url'] is None
                center_on = cli('center', 'on')
                assert '已打开中心服务' in center_on, center_on
                # Background outbox heartbeat can land right between `cli('center')` and `cli('state')`;
                # retry briefly so the alias equality check observes a stable snapshot.
                center1 = state1 = ''
                for _ in range(20):
                    center1 = cli('center')
                    state1 = cli('state')
                    if center1 == state1 and '中心服务：开着' in center1:
                        break
                    time.sleep(0.1)
                assert center1 == state1 and '中心服务：开着' in center1, (center1, state1)
                st_ipc = ipc({'cmd': 'state'})
                assert st_ipc['running'] is True and st_ipc['url'] == 'http://127.0.0.1:8102', st_ipc
                svcs_cfg = json.loads((local / 'services.json').read_text())
                assert svcs_cfg.get('center', {}).get('on') is True and 'state' not in svcs_cfg, svcs_cfg
                assert (local / 'center').is_dir(), list(local.iterdir())
                sse = http.client.HTTPConnection('127.0.0.1', 8102, timeout=3)
                try:
                    sse.request('GET', '/v1/watch', headers={'Accept': 'text/event-stream'})
                    resp = sse.getresponse()
                    assert resp.status == 200, resp.status
                    hello_line = resp.readline().decode('utf-8').strip()
                    assert hello_line.startswith('data:') and json.loads(hello_line[5:].strip()) == {'what': 'hello'}, hello_line
                finally:
                    sse.close()
                desk_http = http.client.HTTPConnection('127.0.0.1', 8102, timeout=3)
                try:
                    desk_http.request('GET', '/v1/health')
                    health_resp = desk_http.getresponse()
                    health_json = json.loads(health_resp.read().decode('utf-8'))
                    health_size = health_json.pop('size', None)
                    assert health_resp.status == 200 and health_json == {
                        'name': 'rapp-state', 'service': 'rapp-center', 'v': 2, 'routes': True,
                    }, (health_resp.status, health_json)
                    assert isinstance(health_size, dict) and sorted(health_size.keys()) == [
                        'devices', 'gather', 'inputs', 'pins', 'pos', 'prefs', 'rules', 'state', 'who',
                    ], health_size
                    desk_http.request('GET', '/v1/routes')
                    routes_resp = desk_http.getresponse()
                    routes_json = json.loads(routes_resp.read().decode('utf-8'))
                    assert routes_resp.status == 200 and routes_json == {
                        'routes': [
                            {'name': 'state', 'kind': 'builtin', 'v': 1},
                            {'name': 'prefs', 'kind': 'builtin', 'v': 1, 'open': True, 'projects': True},
                            {'name': 'devices', 'kind': 'builtin', 'v': 1},
                            {'name': 'inputs', 'kind': 'builtin', 'v': 1},
                            {'name': 'gather', 'kind': 'builtin', 'v': 1},
                            {'name': 'pins', 'kind': 'builtin', 'v': 1},
                            {'name': 'rules', 'kind': 'builtin', 'v': 1},
                            {'name': 'pos', 'kind': 'builtin', 'v': 1},
                            {'name': 'who', 'kind': 'builtin', 'v': 1},
                        ],
                    }, (routes_resp.status, routes_json)
                    dev_put = json.dumps({'name': 'Omarchy Test', 'at': 1700000000002})
                    desk_http.request('PUT', '/devices/v1/name/123456789', body=dev_put, headers={'Content-Type': 'application/json'})
                    dev_put_resp = desk_http.getresponse()
                    dev_put_resp.read()
                    assert dev_put_resp.status == 204, dev_put_resp.status
                    desk_http.request('GET', '/devices/v1/all')
                    dev_all_resp = desk_http.getresponse()
                    dev_all = json.loads(dev_all_resp.read().decode('utf-8'))
                    assert dev_all_resp.status == 200 and dev_all.get('devices', {}).get('123456789') == {
                        'name': 'Omarchy Test', 'at': 1700000000002,
                    }, (dev_all_resp.status, dev_all)
                    desk_http.request('GET', '/prefs/v1/all')
                    prefs_all_resp = desk_http.getresponse()
                    prefs_all = json.loads(prefs_all_resp.read().decode('utf-8'))
                    assert prefs_all_resp.status == 200 and len(prefs_all.get('store', '')) == 16, (prefs_all_resp.status, prefs_all)
                    stars_put = json.dumps({'at': 1700000000001, 'base': 0, 'data': ['k:search']})
                    desk_http.request('PUT', '/prefs/v1/stars', body=stars_put, headers={'Content-Type': 'application/json'})
                    stars_put_resp = desk_http.getresponse()
                    stars_put_resp.read()
                    assert stars_put_resp.status == 204, stars_put_resp.status
                    desk_http.request('GET', '/prefs/v1/stars')
                    stars_get_resp = desk_http.getresponse()
                    stars_doc = json.loads(stars_get_resp.read().decode('utf-8'))
                    assert stars_get_resp.status == 200 and stars_doc == {'at': 1700000000001, 'data': ['k:search']}, stars_doc
                    desk_http.request('PUT', '/prefs/v1/stars', body=stars_put, headers={'Content-Type': 'application/json'})
                    stars_conflict_resp = desk_http.getresponse()
                    stars_conflict_doc = json.loads(stars_conflict_resp.read().decode('utf-8'))
                    assert stars_conflict_resp.status == 409 and stars_conflict_doc == stars_doc, (stars_conflict_resp.status, stars_conflict_doc)
                    center_prefs = cli('center', 'prefs')
                    assert 'stars' in center_prefs, center_prefs
                    prefs_file = local / 'center' / 'prefs.json'
                    prefs_deadline = time.monotonic() + 3
                    while not prefs_file.is_file() and time.monotonic() < prefs_deadline:
                        time.sleep(.1)
                    assert prefs_file.is_file() and (prefs_file.stat().st_mode & 0o777) == 0o600, prefs_file
                    desk_body = json.dumps({
                        'device': 'linux-box',
                        'sessions': [{'id': '123456789', 'app': 'term:pty:t1', 'name': 'claude'}],
                    })
                    desk_http.request('PUT', '/state/v1/desk/linuxfp1', body=desk_body, headers={'Content-Type': 'application/json'})
                    desk_resp = desk_http.getresponse()
                    desk_resp.read()
                    assert desk_resp.status == 204, desk_resp.status
                    desk_http.request('GET', '/v1/state')
                    state_resp = desk_http.getresponse()
                    state_snap = json.loads(state_resp.read().decode('utf-8'))
                    assert state_resp.status == 200, state_resp.status
                    desk_http.request('GET', '/state/v1/state')
                    alias_resp = desk_http.getresponse()
                    alias_snap = json.loads(alias_resp.read().decode('utf-8'))
                    def _stable_state(snap):
                        # rapp-service's background outbox may deliver its initial device heartbeat
                        # between GET /v1/state and GET /state/v1/state; compare the alias schema and
                        # non-heartbeat sections deterministically.
                        return {
                            'keys': sorted(snap.keys()),
                            'desks': snap.get('desks'),
                            'needs': snap.get('needs'),
                            'queued': snap.get('queued'),
                        }
                    assert alias_resp.status == 200 and _stable_state(alias_snap) == _stable_state(state_snap), (alias_resp.status, state_snap, alias_snap)
                    assert any(
                        d.get('fp') == 'linuxfp1'
                        and d.get('device') == 'linux-box'
                        and d.get('sessions') == [{'id': '123456789', 'app': 'term:pty:t1', 'name': 'claude'}]
                        for d in state_snap.get('desks', [])
                    ), state_snap
                    emitted = json.loads(cli('emit', 'done', 'bundle emit smoke', '--key', 'smoke', '--json'))
                    assert emitted == {'sink': True, 'why': 'queued'}, emitted
                    cleared = json.loads(cli('emit', 'clear', '', '--key', 'smoke', '--json'))
                    assert cleared == {'sink': True, 'why': 'queued'}, cleared
                    who_scan = json.loads(cli('who', 'scan', '--json'))
                    assert who_scan.get('ok') is True and who_scan.get('supported') is True and isinstance(who_scan.get('ports'), list), who_scan
                finally:
                    desk_http.close()
                front_res = ipc({'cmd': 'term_front', 'term': 'term:pty:missing'})
                assert front_res.get('ok') is False and front_res.get('error') != 'unknown cmd', front_res
                assert ipc({'cmd': 'set_no_lock', 'on': True}).get('ok') is True
                assert ipc({'cmd': 'status'}).get('no_lock') is True
                assert ipc({'cmd': 'set_no_lock', 'on': False}).get('ok') is True
                st_after_nl = ipc({'cmd': 'status'})
                assert st_after_nl.get('no_lock') is False and st_after_nl.get('no_lock_held') is False, st_after_nl
                st_off_ipc = ipc({'cmd': 'state', 'on': False})
                assert st_off_ipc.get('on') is False and st_off_ipc.get('running') is False, st_off_ipc
                st_on_ipc = ipc({'cmd': 'state', 'on': True})
                assert st_on_ipc.get('on') is True and st_on_ipc.get('running') is True, st_on_ipc
                state_off = cli('state', 'off')
                assert '已关掉中心服务' in state_off, state_off
                assert ipc({'cmd': 'state'})['url'] is None
                assert not ipc({'cmd': 'shares'})['shares'], 'center/state off left a share behind'
                load_end = time.monotonic() + 8
                load_json = None
                while time.monotonic() < load_end:
                    load_json = json.loads(cli('load', '--json'))
                    assert load_json['ok'] is True, load_json
                    if 'load' in load_json['devices'][0]:
                        break
                    time.sleep(.2)
                assert load_json and 'load' in load_json['devices'][0], load_json
                local_load = load_json['devices'][0]['load']
                assert local_load['term'] is True and local_load['items']['mem']['total'] > 0, local_load
                assert len(local_load['disks']) >= 1, local_load
                picked = json.loads(cli('load', 'pick', '--json'))
                assert picked['ok'] is True and picked['id'] == status['id'], picked
                comps = json.loads(cli('components', '--json'))
                assert comps['ok'] is True, comps
                comp_ids = {c['id']: c for c in comps['components']}
                assert 'load' in comp_ids and comp_ids['load']['on'] is True, comps
                assert 'ai_usage' in comp_ids and comp_ids['ai_usage']['on'] is False, comps
                assert 'host' in comp_ids and comp_ids['host']['on'] is False, comps
                assert (local / 'ipc.sock').exists(), 'bundled service did not expose local/ipc.sock'
                connect_str = cli('connect').strip()
                assert connect_str.startswith('rapp-connect:'), connect_str
                comp_on = json.loads(cli('components', 'on', 'ai_usage', '--json'))
                assert comp_on['ok'] is True and comp_on['component']['id'] == 'ai_usage' and comp_on['component']['on'] is True, comp_on
                tokens_res = json.loads(cli('tokens', '--json'))
                assert tokens_res['ok'] is True, tokens_res
                comp_off = json.loads(cli('components', 'off', 'ai_usage', '--json'))
                assert comp_off['ok'] is True and comp_off['component']['id'] == 'ai_usage' and comp_off['component']['on'] is False, comp_off
                svc_log = (root / 'logs' / 'service.log').read_text()
                assert 'Linux 后端' not in svc_log and '仅存本机加密表' not in svc_log, svc_log
                assert 'linux-snap' not in svc_log and snap_key not in svc_log and str(root) not in svc_log, svc_log
                cli('share', str(port), '--note', 'bundle smoke')
                item = row()
                number = item['local']
                assert 28000 <= number <= 28999, item
                assert item['proto'] == 'tcp' and item['proto_auto'] is True, item
                assert item['addr'] == f'tcp://localhost:{number}', item
                assert item['addr'] in cli('share'), 'CLI omitted the shared address'
                sockets = sockets_of(process.pid)
                listeners = [s for s in sockets if s[0].startswith('tcp') and s[3] == '0A']
                loopbacks = {'0100007F', '00000000000000000000000001000000'}
                assert listeners and all(s[1] in loopbacks for s in listeners), listeners
                assert not any(s[0].startswith('udp') and s[2] == number for s in sockets), sockets
                addresses = ['127.0.0.1']
                if any(s[0] == 'tcp6' and s[2] == number for s in listeners):
                    addresses.append('::1')
                for address in addresses:
                    with socket.create_connection((address, number), timeout=3) as connection:
                        payload = b'Linux share-number loopback\n'
                        connection.sendall(payload)
                        connection.shutdown(socket.SHUT_WR)
                        with connection.makefile('rb') as stream:
                            assert stream.read() == payload, address
                cli('share', str(port), '--proto', 'ssh')
                item = row()
                assert item['local'] == number and item['proto_auto'] is False, item
                assert item['addr'] == f'ssh -p {number} localhost', item
                cli('share', str(port), '--proto', 'tcp')
                assert row()['local'] == number, 'changing the protocol renumbered the share'
                unsupported = subprocess.run([bundle / 'rapp', 'share', str(port), '--proto', 'udp'],
                    env=env, text=True, capture_output=True, timeout=15)
                assert unsupported.returncode == 2, unsupported
                assert row()['proto'] == 'tcp', 'unsupported UDP changed the share'
                cli('unshare', str(port))
                assert not ipc({'cmd': 'shares'})['shares'], 'CLI unshare did not persist'
                assert f'localhost:{number}' not in cli('share'), 'CLI retained the removed address'
                end = time.monotonic() + 3
                while any(s[0].startswith('tcp') and s[2] == number and s[3] == '0A' for s in sockets_of(process.pid)):
                    assert time.monotonic() < end, 'unshare did not close the share-number listeners'
                    time.sleep(.02)
            finally:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)
            assert process.returncode == 0, f'bundled service shutdown: {process.returncode}'
    finally:
        shared.shutdown()
        echo_thread.join(timeout=2)
print('PASS bundle versions/protocol, private service capabilities, CLI protocols, TCP loopback share numbers and listener cleanup')
