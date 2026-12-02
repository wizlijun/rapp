# rapp-center rules API

The state rules every app shares, every version kept (spec `2026-12-02-rapp-center-sync-design.md`
§7.0, §7.5). JSON over HTTP/1.1 under the `/rules` prefix; listed in `GET /v1/routes` as
`{"name":"rules","kind":"builtin","v":1}`. A service without it (older) keeps rules on each device
only. Errors: `{"error": "..."}`: 400 bad request, 404 not found, 405 method not allowed, 413 too
large, 500 save failed (a write to the data directory failed; nothing was taken).

A **pack** is one rule file, by `name` (its file name without `.json`). Each write is a
**version**: `{"at": n, "device": "<id>", "text": "<the file as it is>"}`, or a removal
`{"at": n, "device": "<id>", "deleted": true}`. `at` is the writer's own time in milliseconds,
`device` the writer's id (any string; apps send their 9-digit id).

The **current** version is the one with the highest `at`; for the same `at`, the larger `device`
(compared as strings). Not the last one received: a version made offline and sent late only goes
into the history. A pack whose current version is a removal is gone. Restoring an old version is
writing it again as a new version (with a new `at`).

A `name` in a path is URL-encoded; decoded it is not empty, has no `/` or `\`, does not start
with `.`, has no control character, is at most 200 characters and at most 120 bytes in UTF-8 (its
directory is the name in hex, which must fit a file name). A `device` has the same rules, at most
128 bytes. Otherwise 400.

Kept for good: only the history cleanup below deletes versions, and never the current one. A
request body is at most 2 MiB. The size is in `GET /v1/health` (`size.rules`).

## GET /rules/v1/all

200 `{"store":"<16 hex>","packs":{"<name>":{"at","device","text"}},"gone":{"<name>":{"at","device"}}}`:
the current version of each pack, in `packs`, or in `gone` when it is a removal.

## PUT /rules/v1/pack/<name>

Body `{"at": <u64>, "device": "<id>", "text": "<string>"}`. Always kept as a new version; the same
`at` and `device` again replaces that version.

- 200 `{"current": <the current version's at>}`. Pushes `{"what":"rules.pack","name":"<name>"}`
  only when the current version changed.
- 400: bad `name`, not an object, `at` not a non-negative integer, bad `device`, or `text`
  not a string. 413: body over 2 MiB.

## DELETE /rules/v1/pack/<name>?at=<n>&device=<id>

Keeps a removal version, as above (200 `{"current": …}`, the same push). 400 without `at` or
`device`.

## GET /rules/v1/pack/<name>/history

200 `{"versions":[{"at","device","size","deleted"}]}`, the newest first (by `at`, then
`device`); `size` is the text's bytes (0 for a removal). 404 for a pack there is none of.

## GET /rules/v1/pack/<name>/v/<at>?device=<id>

200 that version, `{"at","device","text"}` or `{"at","device","deleted":true}`; 404 when there is
no such version. 400 when `<at>` is not a number or there is no `device`.

## DELETE /rules/v1/pack/<name>/history?before=<at>

Deletes the versions with `at < before`, except the current one. Only when the user asks (a
cleanup page). 200 `{"dropped": n}`; 404 for a pack there is none of; 400 without `before`. No push
(the current version does not change).

## Methods

`all` answers GET; `pack/<name>` PUT and DELETE; `pack/<name>/history` GET and DELETE;
`pack/<name>/v/<at>` GET. Another method is 405, another path 404.

## On disk

With a data directory: `rules/` (0700) there, `rules/<name in lowercase hex>/<at>-<device>.json`
per version (directories 0700, files 0600, each written via a tmp file and renamed), holding the
version as above. `rules/meta.json` holds `{"store":…}`. At start every version file is read; one
that cannot be read, or whose content does not match its file name, is skipped (log
`load_skipped` with the count). Without a data directory everything is in memory and `store` is
new on every start.

The log has the kind of change and counts only (`{"event":"rules","op":"put","current_changed":true}`),
never names or texts.

Samples: `api/samples/rules.ndjson` (`all`, the history of its pack, each version of it, a push).
