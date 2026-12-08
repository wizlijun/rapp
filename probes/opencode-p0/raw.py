#!/usr/bin/env python3
"""raw.py NAME PATTERN: the screen rows holding PATTERN, with their SGR escapes (repr)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import probe
s, it = probe.view(probe.sock_of(sys.argv[1]))
rows = {}
for m in it:
    if m.get("t") == "screen":
        rows.update({i: t for i, t in m["lines"]})
        if not m.get("more"):
            break
for i, t in sorted(rows.items()):
    if sys.argv[2] in probe.strip(t):
        print(i, repr(t))
