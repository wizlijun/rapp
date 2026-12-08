#!/usr/bin/env python3
"""gap.py NAME TEXT MS...: paste TEXT, wait MS, press Enter, on one connection; does a slash command run?
Prints, per gap, whether the prompt still holds TEXT 900 ms later."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import probe
name, text = sys.argv[1], sys.argv[2]
path = probe.sock_of(name)


def rows():
    s, it = probe.view(path)
    r = {}
    for m in it:
        if m.get("t") == "screen":
            r.update({i: t for i, t in m["lines"]})
            if not m.get("more"):
                break
    s.close()
    return [probe.strip(r.get(i, "")) for i in range(len(r))]


def keys(*ks):
    s, it = probe.view(path)
    next(it, None)
    for k in ks:
        probe.send(s, {"t": "keys", "pane": "%0", "keys": [k]})
        time.sleep(0.25)
    s.close()


for ms in map(int, sys.argv[3:]):
    s, it = probe.view(path)
    next(it, None)
    probe.send(s, {"t": "text", "pane": "%0", "data": text, "enter": ms < 0})
    if ms >= 0:
        for m in it:
            if m.get("t") == "pasted":
                break
        time.sleep(ms / 1000)
        probe.send(s, {"t": "keys", "pane": "%0", "keys": ["Enter"]})
    time.sleep(0.9)
    s.close()
    stuck = any(l.strip().startswith("┃") and l.strip(" ┃") == text for l in rows()[-8:])
    print(ms, "stuck" if stuck else "ran", flush=True)
    if stuck:
        keys("Esc", "Ctrl-c")
    else:
        keys("Esc")
    time.sleep(0.4)
