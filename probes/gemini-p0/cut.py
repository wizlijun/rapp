#!/usr/bin/env python3
"""cut.py IN OUT UPTO [FROM]: the reads of IN.bin up to the one that holds byte UPTO, and those from the one that holds
byte FROM to the end (a long stretch in between that is only redrawing goes). Offsets as oscs.py prints them."""
import sys
src, dst, upto = sys.argv[1], sys.argv[2], int(sys.argv[3])
frm = int(sys.argv[4]) if len(sys.argv) > 4 else None
data, reads = open(src + ".bin", "rb").read(), [int(x) for x in open(src + ".reads").read().split()]
keep, at = [], 0
for n in reads:
    if at <= upto or (frm is not None and at + n > frm):
        keep.append(data[at:at + n])
    at += n
open(dst + ".bin", "wb").write(b"".join(keep))
open(dst + ".reads", "w").write("\n".join(str(len(p)) for p in keep) + "\n")
print(len(reads), "->", len(keep), sum(map(len, keep)), "bytes")
