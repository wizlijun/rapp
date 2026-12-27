# Program-status recordings

Recorded terminal output (`*.bin`) and the byte count of each read at recording
time (`*.reads`, whitespace-separated decimals), copied from gascity
`internal/runtime/programstatus/testdata/`, commit
`0997336456fe67f0315d9e41dabc7167e74c2fa9`.

`opencode-turns` is our own recording: OpenCode 2.4.5 at 80x24, 2026-12-08, recorded with `probes/opencode-p0/rec.py` and cut by
`trim.py` to the reads that hold a report and one on each side.

gascity is MIT licensed. Copyright (c) 2026 Gas City Contributors.

`gemini-turns`, `gemini-w60` and `gemini-w40` are ours too: Gemini CLI 0.74.1 at 100x32, 60x30 and 40x24, 2026-12-27,
driven against a stand-in model and recorded on pipes with `probes/gemini-p0/drive.mjs`; `onlcr.py` made every NL the CR NL
a pty would have given, and `cut.py` took out of `gemini-turns` a stretch of only redrawing.
