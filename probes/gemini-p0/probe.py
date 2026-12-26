#!/usr/bin/env python3
"""Gemini CLI P0: drive Gemini CLI inside `rapp-term run` and record what rapp sees (from probes/opencode-p0/probe.py).

Gemini talks to probes/gemini-p0/fake.mjs (PROBE_ENV sets GEMINI_CLI_HOME, GOOGLE_GEMINI_BASE_URL, GEMINI_API_KEY=fake).

The outer window is a pane on a private tmux server (`-L rapp-oc`), so it answers the program's terminal queries the
way a real window does; `rapp-term run` inside it answers the OSC 7501 probe itself. Everything lives under
$PROBE_ROOT: the term directory (not the user's), one work directory per session, the logs, and Gemini's own home
(GEMINI_CLI_HOME), so the user's ~/.gemini is not touched. PROBE_SIZE=120x40 sets the window.

  probe.py start NAME -- CMD...     open a session running CMD in rapp's terminal, and a status monitor
  probe.py ps NAME                  the session's `status` (what `rapp-term serve` would list), ps included
  probe.py screen NAME [--hist N]   the screen (and N rows of scrollback) from the text terminal protocol
  probe.py keys NAME KEY...         keys by rapp's wire names (Enter, Esc, Down, 1, Shift-Tab, ...)
  probe.py text NAME TEXT [--enter] a bracketed paste, as the console sends it
  probe.py reports NAME             every OSC 7501 report the program wrote, decoded, with the monitor's times
  probe.py wait NAME STATE [SECS]   wait until ps.state is STATE (or `kind:STATE`), print the status
  probe.py stop NAME                kill the session
"""
import base64
import json
import os
import socket
import subprocess
import sys
import time

ROOT = os.environ["PROBE_ROOT"]
TERM_DIR = f"{ROOT}/term"
RUN = os.environ.get("PROBE_RUN", "/Applications/rapp.app/Contents/MacOS/rapp-term")
TMUX = ["tmux", "-L", "rapp-gm"]
COLS, ROWS = map(int, os.environ.get("PROBE_SIZE", "120x40").split("x"))
XDG = [f"XDG_{k.upper()}_HOME={ROOT}/{k}" for k in ("config", "data", "state", "cache")]
# Extra `K=V` for the program, from PROBE_ENV (space separated).
EXTRA_ENV = os.environ.get("PROBE_ENV", "").split()


def tmux(*a, check=True):
    return subprocess.run(TMUX + list(a), check=check, capture_output=True, text=True).stdout


def token():
    with open(f"{TERM_DIR}/pty.token") as f:
        return f.read().strip()


def sock_of(name):
    """The socket of the run named NAME: asks every socket under pty/ for its status."""
    for f in sorted(os.listdir(f"{TERM_DIR}/pty")):
        if not f.endswith(".sock"):
            continue
        p = f"{TERM_DIR}/pty/{f}"
        try:
            st = status(p)
        except OSError:
            continue
        if st.get("name") == name:
            return p
    raise SystemExit(f"no run named {name}")


def connect(path, op, extra=None):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(path)
    req = {"op": op, "v": 2}
    req.update(extra or {})
    s.sendall((json.dumps(req) + "\n" + token() + "\n").encode())
    return s


def lines_of(s):
    buf = b""
    while True:
        try:
            chunk = s.recv(65536)
        except socket.timeout:
            return
        if not chunk:
            return
        buf += chunk
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            yield json.loads(line)


def status(path):
    s = connect(path, "status")
    try:
        for m in lines_of(s):
            return m
    finally:
        s.close()
    return {}


def view(path):
    """A view connection with the screen at the window's own size and `fit` off: it never asks for a resize."""
    s = connect(path, "view")
    it = lines_of(s)
    for m in it:
        if m.get("t") == "panes":
            p = m["panes"][0]
            s.sendall((json.dumps({"t": "view", "pane": "%0", "cols": p["cols"], "rows": p["rows"], "fit": False}) + "\n").encode())
            break
    return s, it


def send(s, m):
    s.sendall((json.dumps(m) + "\n").encode())


def cmd_start(name, argv):
    os.makedirs(f"{TERM_DIR}", exist_ok=True)
    os.chmod(TERM_DIR, 0o700)
    ws = f"{ROOT}/ws/{name}"
    logs = f"{ROOT}/logs/{name}"
    os.makedirs(ws, exist_ok=True)
    os.makedirs(logs, exist_ok=True)
    inner = " ".join(
        ["env", "-i", f"HOME={os.environ['HOME']}", f"USER={os.environ.get('USER','')}", f"LOGNAME={os.environ.get('USER','')}",
         "SHELL=/bin/zsh", f"PATH={os.environ['HOME']}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
         "LANG=en_US.UTF-8", "TERM=xterm-256color", "COLORTERM=truecolor"] + XDG + EXTRA_ENV + [RUN, "run", "--dir", TERM_DIR, "--cwd", ws, "--name", name, "--"]
        + [q(a) for a in argv]
    )
    tmux("new-session", "-d", "-s", name, "-x", str(COLS), "-y", str(ROWS), "-c", ws, inner)
    tmux("pipe-pane", "-o", "-t", name, f"cat >> {logs}/raw.bin")
    # The monitor: polls `status` every 100 ms and logs each change of `ps`.
    subprocess.Popen(
        [sys.executable, os.path.abspath(__file__), "_monitor", name],
        stdout=open(f"{logs}/monitor.err", "a"), stderr=subprocess.STDOUT, start_new_session=True,
    )
    print(f"started {name} in {ws}")


def q(a):
    return "'" + a.replace("'", "'\\''") + "'"


def cmd_monitor(name):
    logs = f"{ROOT}/logs/{name}"
    path = None
    for _ in range(100):
        try:
            path = sock_of(name)
            break
        except SystemExit:
            time.sleep(0.1)
    if not path:
        return
    last = object()
    with open(f"{logs}/ps.ndjson", "a") as out:
        while True:
            try:
                st = status(path)
            except OSError:
                break
            ps = st.get("ps")
            if ps != last:
                out.write(json.dumps({"at": round(time.time(), 2), "ps": ps}, ensure_ascii=False) + "\n")
                out.flush()
                last = ps
            time.sleep(0.1)


def cmd_ps(name):
    print(json.dumps(status(sock_of(name)), ensure_ascii=False, indent=1))


def cmd_screen(name, hist=0):
    s, it = view(sock_of(name))
    rows = {}
    meta = None
    for m in it:
        if m.get("t") == "screen":
            if m.get("full"):
                rows = {}
            for i, t in m["lines"]:
                rows[i] = t
            meta = m
            if not m.get("more"):
                break
    if hist:
        send(s, {"t": "history", "pane": "%0", "before": 0, "lines": hist})
        for m in it:
            if m.get("t") == "history":
                for l in m["lines"]:
                    print("H|" + strip(l))
                print(f"-- history hist={m.get('hist')} wrapped={m.get('wrapped')}")
                break
    s.close()
    for i in range(meta["rows"]):
        print(f"{i:02d}|" + strip(rows.get(i, "")))
    print(f"-- cursor=({meta['cx']},{meta['cy']}) alt={meta['alt']} hist={meta.get('hist')} wrapped={meta.get('wrapped')}")


def strip(t):
    """Screen rows carry SGR escapes; the plain text is enough here."""
    out, i = [], 0
    while i < len(t):
        if t[i] == "\x1b":
            j = i + 1
            if j < len(t) and t[j] == "[":
                j += 1
                while j < len(t) and not ("@" <= t[j] <= "~"):
                    j += 1
                i = j + 1
                continue
            if j < len(t) and t[j] == "]":
                k = t.find("\x1b\\", j)
                b = t.find("\x07", j)
                ends = [x for x in (k + 2 if k >= 0 else -1, b + 1 if b >= 0 else -1) if x > 0]
                i = min(ends) if ends else len(t)
                continue
        out.append(t[i])
        i += 1
    return "".join(out).rstrip()


def cmd_keys(name, keys):
    s, it = view(sock_of(name))
    next(it, None)  # keys sent before the first screen can be lost
    for k in keys:
        # One message per key with a gap, as a person taps them.
        send(s, {"t": "keys", "pane": "%0", "keys": [k]})
        time.sleep(0.15)
    time.sleep(0.2)
    s.close()
    print(f"[{time.time():.2f}] sent {keys}")


def cmd_text(name, text, enter):
    s, it = view(sock_of(name))
    send(s, {"t": "text", "pane": "%0", "data": text, "enter": enter})
    for m in it:
        if m.get("t") == "pasted":
            print(m)
            break
    s.close()


def cmd_reports(name):
    raw = open(f"{ROOT}/logs/{name}/raw.bin", "rb").read()
    i = 0
    while True:
        i = raw.find(b"\x1b]7501;", i)
        if i < 0:
            break
        j = i + 7
        while j < len(raw) and raw[j] not in (7, 0x1b):
            j += 1
        body = raw[i + 7 : j].decode("utf-8", "replace")
        end = "BEL" if j < len(raw) and raw[j] == 7 else "ST"
        print(json.dumps(decode(body) | {"_end": end}, ensure_ascii=False))
        i = j


def decode(body):
    if body.startswith("?"):
        return {"_probe": body}
    out = {}
    import re
    for part in re.split("[;:]", body):
        if "=" in part:
            k, v = part.split("=", 1)
            if k in ("msg", "title"):
                try:
                    v = base64.b64decode(v + "=" * (-len(v) % 4)).decode("utf-8", "replace")
                except Exception:
                    v = "<bad b64>" + v
            out[k] = v
        else:
            out[part] = True
    return out


def cmd_wait(name, want, secs):
    path = sock_of(name)
    t0 = time.time()
    while time.time() - t0 < secs:
        ps = status(path).get("ps") or {}
        got = ps.get("state")
        if ":" in want:
            k, st = want.split(":", 1)
            ok = got == st and ps.get("kind") == k
        else:
            ok = got == want
        if ok:
            print(f"after {time.time() - t0:.1f}s: {json.dumps(ps, ensure_ascii=False)}")
            return
        time.sleep(0.2)
    print(f"timeout; ps={json.dumps(status(path).get('ps'), ensure_ascii=False)}")


def main():
    a = sys.argv[1:]
    if not a:
        print(__doc__)
        return
    c, name = a[0], a[1]
    if c == "start":
        cmd_start(name, a[a.index("--") + 1 :])
    elif c == "_monitor":
        cmd_monitor(name)
    elif c == "ps":
        cmd_ps(name)
    elif c == "screen":
        cmd_screen(name, int(a[a.index("--hist") + 1]) if "--hist" in a else 0)
    elif c == "keys":
        cmd_keys(name, a[2:])
    elif c == "text":
        cmd_text(name, a[2], "--enter" in a)
    elif c == "reports":
        cmd_reports(name)
    elif c == "wait":
        cmd_wait(name, a[2], float(a[3]) if len(a) > 3 else 60)
    elif c == "stop":
        tmux("kill-session", "-t", name, check=False)


if __name__ == "__main__":
    main()