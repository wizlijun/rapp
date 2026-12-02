#!/usr/bin/env python3
"""Compares two wxasr builds on the corpus gen.py made, press by press (short-utterance design,
docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md §3).

    eval.py <corpus dir> <model dir> <old wxasr> <new wxasr>

Each condition stages every file as a press would record it (wxasr's LEAD_MS, TAIL_MS, CUT_END_MS, NOISE, GAIN_DB)
and prints the character error rate (CER) and exact-match rate of the short phrases for voices 0-4 (dev: the
constants were chosen on them) and 5-8 (test), the long sentences' CER, and the change in short-phrase CER with a
95 % paired bootstrap interval. Punctuation is ignored. Build wxasr with
\`cargo build --release -p rapp-speech-wx --features tool --bin wxasr\`."""
import json, os, random, re, subprocess, sys

CONDITIONS = [(f"lead {l} ms, tail {t} ms", {"LEAD_MS": l, "TAIL_MS": t}) for l in (0, 150, 400, 1000) for t in (0, 250)] + [
    ("lead 400 ms, released 50 ms early", {"LEAD_MS": 400, "CUT_END_MS": 50}),
    ("lead 400 ms, noisy room (-50 dBFS)", {"LEAD_MS": 400, "NOISE": 100}),
    ("lead 400 ms, quiet voice (-40 dBFS)", {"LEAD_MS": 400, "GAIN_DB": -20}),
]
BASE = {"NOISE": 30, "GAIN_DB": -10}  # speech about -30 dBFS over a -61 dBFS room


def strip(s):
    return re.sub(r"[，。？！、,.?!\s]", "", s)


def dist(a, b):
    d = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        p, d[0] = d[0], i
        for j, y in enumerate(b, 1):
            p, d[j] = d[j], min(d[j] + 1, d[j - 1] + 1, p + (x != y))
    return d[-1]


def run(binary, model, corpus, items, env):
    files = [os.path.join(corpus, i["name"] + ".sp.wav") for i in items]
    e = dict(os.environ, **{k: str(v) for k, v in env.items()})
    out = subprocess.run([binary, model, *files], env=e, capture_output=True, text=True, check=True).stdout
    hyp = {}
    for line in out.splitlines():
        m = re.match(r"^(\S+)\.sp audio [\d.]+s \d+ms\t(.*)$", line)
        if m:
            hyp[m.group(1)] = m.group(2)
    return {i["name"]: (dist(strip(i["text"]), strip(hyp.get(i["name"], ""))), len(strip(i["text"]))) for i in items}


def cer(r, names):
    e = sum(r[n][0] for n in names)
    return 100 * e / sum(r[n][1] for n in names), 100 * sum(r[n][0] == 0 for n in names) / len(names)


def boot(old, new, names, rounds=2000):
    rnd = random.Random(1)
    diffs = []
    for _ in range(rounds):
        s = [rnd.choice(names) for _ in names]
        diffs.append(100 * sum(new[n][0] - old[n][0] for n in s) / sum(old[n][1] for n in s))
    diffs.sort()
    return 100 * sum(new[n][0] - old[n][0] for n in names) / sum(old[n][1] for n in names), diffs[rounds // 40], diffs[-rounds // 40]


def main():
    corpus, model, old_bin, new_bin = sys.argv[1:5]
    items = json.load(open(os.path.join(corpus, "items.json")))
    dev = [i["name"] for i in items if i["kind"] == "s" and i["voice"] < 5]
    test = [i["name"] for i in items if i["kind"] == "s" and i["voice"] >= 5]
    long = [i["name"] for i in items if i["kind"] == "l"]
    print("condition | short CER dev old→new | test old→new | exact dev | exact test | ΔCER short [95% CI] | long CER")
    for label, c in CONDITIONS:
        env = dict(BASE, **c)
        old, new = run(old_bin, model, corpus, items, env), run(new_bin, model, corpus, items, env)
        (do, xdo), (dn, xdn) = cer(old, dev), cer(new, dev)
        (to, xto), (tn, xtn) = cer(old, test), cer(new, test)
        d, lo, hi = boot(old, new, dev + test)
        print(f"{label} | {do:.1f}→{dn:.1f} | {to:.1f}→{tn:.1f} | {xdo:.0f}%→{xdn:.0f}% | {xto:.0f}%→{xtn:.0f}% | "
              f"{d:+.1f} [{lo:+.1f}, {hi:+.1f}] | {cer(old, long)[0]:.1f}→{cer(new, long)[0]:.1f}")


if __name__ == "__main__":
    main()
