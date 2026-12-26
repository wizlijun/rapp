#!/usr/bin/env python3
"""sample.py NAME OUT.json: the session's screen as gui/test/term/reflow_samples holds one ({cols, rows, alt, hist,
lines: [[text with SGR, wrapped], ...]}). The probe's own directory is replaced by as many characters of a made-up one."""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import probe
s, it = probe.view(probe.sock_of(sys.argv[1]))
rows = {}
for m in it:
    if m.get("t") == "screen":
        rows.update({i: t for i, t in m["lines"]})
        if not m.get("more"):
            break
wrapped = set(m.get("wrapped") or [])
root = os.path.realpath(probe.ROOT)
fake = ("/Users/me/" + "demo-" * 40)[: len(root)]
lines = [[rows.get(i, "").replace(root, fake), i in wrapped] for i in range(m["rows"])]
json.dump({"cols": m["cols"], "rows": m["rows"], "alt": m["alt"], "hist": m.get("hist") or 0, "lines": lines},
          open(sys.argv[2], "w"), ensure_ascii=False)
