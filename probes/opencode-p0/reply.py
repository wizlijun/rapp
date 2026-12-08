#!/usr/bin/env python3
"""reply.py NAME JSON: one `reply` request, as the Host component and the phone cards send it."""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import probe
s = probe.connect(probe.sock_of(sys.argv[1]), "reply", {"reply": json.loads(sys.argv[2])})
print(next(probe.lines_of(s), None))
