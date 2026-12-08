#!/usr/bin/env python3
"""trim.py IN OUT [WORD=SAME_LENGTH...]: keep the reads of IN.bin that hold an OSC 7501, and one on each side; a full-screen program's other
reads are only drawing. Each WORD is replaced by as many other bytes."""
import sys
src, dst = sys.argv[1], sys.argv[2]
data, reads = open(src + ".bin", "rb").read(), [int(x) for x in open(src + ".reads").read().split()]
parts, at = [], 0
for n in reads:
    parts.append(data[at:at + n])
    at += n
hit = {i for i, p in enumerate(parts) if b"\x1b]7501;" in p}
keep = [p for i, p in enumerate(parts) if {i - 1, i, i + 1} & hit]
for pair in sys.argv[3:]:
    a, b = (x.encode() for x in pair.split("=", 1))
    assert len(a) == len(b), pair
    keep = [p.replace(a, b) for p in keep]
open(dst + ".bin", "wb").write(b"".join(keep))
open(dst + ".reads", "w").write("\n".join(str(len(p)) for p in keep) + "\n")
print(len(parts), "->", len(keep), sum(map(len, keep)), "bytes;", b"".join(keep).count(b"\x1b]7501;"), "of", data.count(b"\x1b]7501;"), "reports")
