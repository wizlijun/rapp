#!/usr/bin/env python3
"""The packaged entry point preserves arguments and chooses GUI vs CLI, even via symlinks."""
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile

launcher = Path(__file__).resolve().parent / 'linux' / 'rapp'
with tempfile.TemporaryDirectory(prefix='rapp launcher ') as root:
    root = Path(root)
    bundle = root / "bundle ' with spaces"
    bundle.mkdir()
    shutil.copy2(launcher, bundle / 'rapp')
    for name in ('rapp-cli', 'rapp-gui'):
        target = bundle / name
        target.write_text('#!/usr/bin/env python3\nimport json, sys\nprint(json.dumps([sys.argv[0], *sys.argv[1:]]))\n')
        target.chmod(0o755)
    entry = root / 'rapp'
    entry.symlink_to(bundle / 'rapp')
    for args, binary in [([], 'rapp-gui'), (['--cm'], 'rapp-gui'), (['--help'], 'rapp-cli'), (['--version'], 'rapp-cli'),
                         (['share', '8000', '--note', "a ' $HOME ; $(false)"], 'rapp-cli'),
                         (['unshare', '8000'], 'rapp-cli'), (['hosts'], 'rapp-cli'),
                         (['connect'], 'rapp-cli'),
                         (['pipe', 'device', '22'], 'rapp-cli'),
                         (['term', 'restore'], 'rapp-cli'),
                         (['term', 'restore', '--list'], 'rapp-cli'),
                         (['term', 'restore', '--forget'], 'rapp-cli'),
                         (['term', 'restore', '1', 'rapp'], 'rapp-cli'),
                         (['term', 'ls', '--json'], 'rapp-cli'),
                         (['term', 'open', 'dev', '--dir', '/tmp'], 'rapp-cli'),
                         (['term', 'open', '--on', 'mac', '--cwd', '/tmp', '--hold', '30'], 'rapp-cli'),
                         (['term', 'send', 'dev', 'echo hi'], 'rapp-cli'),
                         (['term', 'send', 'mac/dev', '--', 'echo hi'], 'rapp-cli'),
                         (['term', 'send', 'dev', '--allow-once', '--answer', '3', '--note', 'ok'], 'rapp-cli'),
                         (['term', 'read', 'dev', '--json'], 'rapp-cli'),
                         (['term', 'wait', 'dev'], 'rapp-cli'),
                         (['term', 'end', 'dev'], 'rapp-cli'),
                         (['term', 'end', 'dev', '--used', '1,2', '--json'], 'rapp-cli'),
                         (['term', 'park', 'dev', '--force', '--json'], 'rapp-cli'),
                         (['term', 'resume', '1796734500T0A', '--run', '--json'], 'rapp-cli'),
                         (['term', 'hist', '--json'], 'rapp-cli'),
                         (['term', 'show', '1796734500T0A', '--json'], 'rapp-cli'),
                         (['app', 'ls', '--json'], 'rapp-cli'),
                         (['app', 'send', 'mac/claude', 'hello', '--json'], 'rapp-cli'),
                         (['app', 'wait', 'mac/claude', '--hold', '30', '--json'], 'rapp-cli'),
                         (['app', 'read', 'mac/claude', '--json'], 'rapp-cli'),
                         (['app', 'clear', 'mac/claude', '--json'], 'rapp-cli'),
                         (['app', 'key', 'mac/claude', 'enter', '--hold', '30', '--json'], 'rapp-cli'),
                         (['update'], 'rapp-cli'),
                         (['update', 'status', '--json'], 'rapp-cli'),
                         (['update', 'check', '--timeout', '5', '--json'], 'rapp-cli'),
                         (['update', 'rollback', '--json'], 'rapp-cli'),
                         (['center'], 'rapp-cli'),
                         (['center', 'on'], 'rapp-cli'),
                         (['center', 'off'], 'rapp-cli'),
                         (['center', 'prefs'], 'rapp-cli'),
                         (['state'], 'rapp-cli'),
                         (['state', 'on'], 'rapp-cli'),
                         (['state', 'off'], 'rapp-cli'),
                         (['load'], 'rapp-cli'),
                         (['load', '--top', '--json'], 'rapp-cli'),
                         (['load', 'pick', '--json'], 'rapp-cli'),
                         (['components', '--json'], 'rapp-cli'),
                         (['components', 'on', 'ai_usage', '--json'], 'rapp-cli'),
                         (['components', 'off', 'ai_usage', '--json'], 'rapp-cli'),
                         (['tokens', '--json'], 'rapp-cli'),
                         (['tokens', 'tasks', '--today', '--json'], 'rapp-cli'),
                         (['tokens', 'pick', '--json'], 'rapp-cli'),
                         (['statusline'], 'rapp-cli'),
                         (['statusline', '--agy'], 'rapp-cli'),
                         (['emit', 'done', 'build ok', '--key', 'k1', '--json'], 'rapp-cli'),
                         (['emit', 'info', 'check', '--strict'], 'rapp-cli'),
                         (['emit', 'clear', '', '--key', 'k1', '--json'], 'rapp-cli'),
                         (['res', 'add', 'a b.md'], 'rapp-cli'),
                         (['res', 'card', 'a b.md', '--json'], 'rapp-cli'),
                         (['res', 'toc', 'a b.md'], 'rapp-cli'),
                         (['res', 'ls', 'mac/term:pty:0123456789abcdef', '--json'], 'rapp-cli'),
                         (['res', 'get', 'rapp://123456789/term%3Apty%3Aa/tmp/a.md'], 'rapp-cli'),
                         (['res', 'put', 'a.png', '--to', 'mac/term:pty:a'], 'rapp-cli'),
                         (['res', 'link', 'a.md', '--json'], 'rapp-cli'),
                         (['ctx', 'ls', '--json'], 'rapp-cli'),
                         (['ctx', 'here', 'rapp'], 'rapp-cli'),
                         (['ctx', 'init', '--with', 'issues,wiki'], 'rapp-cli'),
                         (['ctx', 'speak', 'on'], 'rapp-cli'),
                         (['ctx', 'speak', 'off'], 'rapp-cli'),
                         (['auth', 'ls', '--log', '--json'], 'rapp-cli'),
                         (['auth', 'give', 'dev', '/tmp/pass', '--for', '3d', '--json'], 'rapp-cli'),
                         (['auth', 'take', 'dev', '--json'], 'rapp-cli'),
                         (['auth', 'run', '--', 'gh', 'auth', 'status'], 'rapp-cli'),
                         (['host', 'init', '--dir', '/tmp/host'], 'rapp-cli'),
                         (['host', 'status', '--json'], 'rapp-cli'),
                         (['host', 'diff', '--json'], 'rapp-cli'),
                         (['host', 'decide', '--json'], 'rapp-cli'),
                         (['host', 'rules', '--json'], 'rapp-cli'),
                         (['host', 'patrol', '--dry-run', '--json'], 'rapp-cli'),
                         (['host', 'emit', 'patrol', 'all clear', '--level', 'info'], 'rapp-cli'),
                         (['host', 'install', '--harness', 'agy', '--dir', '/tmp/host'], 'rapp-cli'),
                         (['host', 'rename', '--dir', '/tmp/host', '--json'], 'rapp-cli'),
                         (['host', 'cron', 'list', '--all', '--json'], 'rapp-cli'),
                         (['host', 'cron', 'add', '--name', 'check', '--every', '10m', '--message', 'ping'], 'rapp-cli'),
                         (['host', 'cron', 'status'], 'rapp-cli'),
                         (['host', 'profile', '--dir', '/tmp/host', '--json'], 'rapp-cli'),
                         (['host', 'lessons', '--dir', '/tmp/host', '--json'], 'rapp-cli'),
                         (['trust', 'ls', '--json'], 'rapp-cli'),
                         (['trust', 'close', 'git_push', '--json'], 'rapp-cli'),
                         (['audit'], 'rapp-cli'),
                         (['audit', '--days', '7', '--json'], 'rapp-cli'),
                         (['lock'], 'rapp-cli'),
                         (['lock', 'set'], 'rapp-cli'),
                         (['lock', 'off'], 'rapp-cli'),
                         (['lock', 'public', 'on'], 'rapp-cli'),
                         (['wipe', '--yes', '--json'], 'rapp-cli'),
                         (['diag', 'mac', '--json'], 'rapp-cli'),
                         (['diag', 'show', 'mac', '--json'], 'rapp-cli'),
                         (['diag', 'apply', '1', 'mac', '--yes', '--json'], 'rapp-cli'),
                         (['diag', 'log', 'mac', '--json'], 'rapp-cli'),
                         (['diag', 'prompt', '--reset', '--json'], 'rapp-cli'),
                         (['screen', 'status'], 'rapp-cli'),
                         (['owner'], 'rapp-cli'),
                         (['owner', 'alice'], 'rapp-cli')]:
        out = json.loads(subprocess.check_output([entry, *args], text=True))
        assert out == [str(bundle / binary), *args], out
print('PASS packaged GUI/CLI dispatch and literal argument preservation')
