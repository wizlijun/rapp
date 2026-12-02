#!/usr/bin/env python3
"""Real voices (voice-ready design §3.4, docs/superpowers/specs/2026-12-02-rapp-voice-ready-design.md): compares two
wxasr builds on recordings the app kept in a wx-capture folder.

    real.py <wx-capture dir> <model dir> <old wxasr> <new wxasr>

The app writes index.tsv lines "<file>\t<what it heard>"; add a third column with what was really said. Lines
without it are skipped. The recordings are decoded as they were captured, before any trimming."""
import os, re, subprocess, sys

from eval import dist, strip


def decode(binary, model, files):
    out = subprocess.run([binary, model, *files], capture_output=True, text=True, check=True).stdout
    hyp = {}
    for line in out.splitlines():
        m = re.match(r"^(\S+) audio [\d.]+s \d+ms\t(.*)$", line)
        if m:
            hyp[m.group(1)] = m.group(2)
    return hyp


def main():
    cap, model, old_bin, new_bin = sys.argv[1:5]
    rows = []
    for line in open(os.path.join(cap, "index.tsv"), encoding="utf-8"):
        parts = line.rstrip("\n").split("\t")
        if len(parts) >= 3 and parts[2].strip():
            rows.append((parts[0], parts[2].strip()))
    if not rows:
        sys.exit("no line in index.tsv has a third column (what was really said)")
    files = [os.path.join(cap, f) for f, _ in rows]
    old, new = decode(old_bin, model, files), decode(new_bin, model, files)
    eo = en = n = xo = xn = 0
    for f, truth in rows:
        stem, ref = f[:-4], strip(truth)
        do, dn = dist(ref, strip(old.get(stem, ""))), dist(ref, strip(new.get(stem, "")))
        eo, en, n, xo, xn = eo + do, en + dn, n + len(ref), xo + (do == 0), xn + (dn == 0)
        if do != dn:
            print(f"{f}\t{truth}\told: {old.get(stem, '')}\tnew: {new.get(stem, '')}")
    print(f"{len(rows)} recordings: CER {100 * eo / n:.1f}% → {100 * en / n:.1f}%, "
          f"all right {100 * xo / len(rows):.0f}% → {100 * xn / len(rows):.0f}%")


if __name__ == "__main__":
    main()
