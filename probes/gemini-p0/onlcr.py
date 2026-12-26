#!/usr/bin/env python3
"""onlcr.py IN OUT: what a terminal would have got: every NL of IN.bin as CR NL, as a pty's ONLCR makes it (drive.mjs
records on pipes, which do not). Each read stays one read; OUT.reads has the new byte counts."""
import sys
src, dst = sys.argv[1], sys.argv[2]
data, reads = open(src + ".bin", "rb").read(), [int(x) for x in open(src + ".reads").read().split()]
parts, at = [], 0
for n in reads:
    parts.append(data[at:at + n].replace(b"\n", b"\r\n"))
    at += n
assert at == len(data)
open(dst + ".bin", "wb").write(b"".join(parts))
open(dst + ".reads", "w").write("\n".join(str(len(p)) for p in parts) + "\n")
