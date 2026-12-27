#!/usr/bin/env python3
"""oscs.py IN.bin: every OSC the program wrote (number, text), in order, with its byte offset; runs of the same one once."""
import re, sys
d = open(sys.argv[1], "rb").read()
last = None
for m in re.finditer(rb"\x1b\]([0-9]+(?:;[0-9]+)?);([^\x07\x1b]*)(?:\x07|\x1b\\)", d):
    k = (m.group(1), m.group(2))
    if k != last:
        print(m.start(), m.group(1).decode(), repr(m.group(2).decode("utf8", "replace").rstrip()))
    last = k
