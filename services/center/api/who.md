# rapp-center who API

The directory: what each Host takes on and which services run on its device (spec
`2026-12-14-rapp-who-directory-design.md` §5, §6). JSON over HTTP/1.1 under the `/who` prefix; listed
in `GET /v1/routes` as `{"name":"who","kind":"builtin","v":1}`. A service without it (older) has no
directory. Errors: `{"error": "..."}`: 400 bad request, 404 not found, 405 method not allowed, 409
(below), 413 too large, 500 save failed (a write to the data directory failed, or its history could
not be read at start; nothing was taken).

An **entry** is one JSON object by `id`:

- `host:<device>`: a Host, one per device (spec §5.1).
- `svc:<device>:<name>`: a service on that device (spec §5.2).

`<device>` is the 9-digit device number; `<name>` is 1–40 of `a-z`, `0-9` and `-`, not starting with
`-`. An `id` in a path may be URL-encoded (`host%3A250068177`).

Each write is a new **version** of the entry: `v` goes up by 1 from the id's last version, a delete
included (written again after a delete, it goes on from the delete's `v`). The service stamps `at`
(when it received it, milliseconds) and `by` (the record's `device`). Every version is kept in the
history; the table holds the newest of each id that is not deleted.

What the service checks on a write: the `id` is one of the two shapes, the body is an object, its
`device` is the id's device, a service's `name` is the id's name, and the sizes. Field contents are
the CLI's to check (`rapp who`), so a new field needs no change here.

Sizes: an entry (the request body) at most 16 KiB; at most 2000 entries in the table. Kept for good.
The size is in `GET /v1/health` (`size.who`).

## GET /who/v1/all

200 `{"store":"<16 hex>","seq":n,"entries":{"<id>":{"v":n,"at":ms,"rec":{…}}},"seen":{"<id>":{"state":"up|down","at":ms}}}`.

- `seq`: the highest line number of the history so far (versions and flips share it).
- `entries`: deleted entries are not there.
- `seen`: the last report of each entry that has one (`POST /who/v1/seen`). A service with none has
  never been checked.

## PUT /who/v1/entry/<id>[?base=<v>]

Body: the whole record.

- 200 `{"v":n}`: kept as version `n`. Pushes `{"what":"who.changed","id":"<id>","v":n}`.
- 409 `{"v":<the version there; 0 when there is none>}`: `base` was given and is not the version
  there (`base=0`: there should be none yet). Nothing changes. Whoever reads, changes and writes back
  sends `base`, and on 409 reads again and tries once more.
- 400: bad `id`, not an object, `device` or `name` not the id's, `base` not a non-negative integer.
- 413 `{"error":"too large"}`: body over 16 KiB. 413 `{"error":"too many entries"}`: a new id while
  the table has 2000 (a change to one there is still taken).

## DELETE /who/v1/entry/<id>[?base=<v>]

- 200 `{"v":n}`: a version `n` that says it is gone (`rec: null` in the history); it leaves the table
  and its `seen`. Pushes `who.changed` as above.
- 404: no such entry in the table. 409 `{"v":…}`: as for PUT. 400: bad `id` or `base`.

## GET /who/v1/log[?id=<id>][&since=<ms>]

200 `{"items":[…]}`: the history, the newest first (by `seq`), at most 500. With `id` only that
entry's; with `since` only lines whose `at` is later. An item is

- a version: `{"seq":n,"id":"<id>","v":n,"at":ms,"by":"<device>","rec":{…}}` (`rec: null` for a
  delete);
- a flip: `{"seq":n,"id":"<id>","seen":"up|down","at":ms}`.

`since` goes by `at`, which is not the order of the lines: a version's `at` is when the center
service received it, a flip's is the reported check time (brought back to the center service's
time at the latest, below). It is for "what changed since about then", not for syncing: whoever
keeps up with the history goes by `seq`.

400: `id` not an id, `since` not a non-negative integer.

## POST /who/v1/seen

Body `{"items":[{"id":"<id>","state":"up|down","at":ms}]}`: the device that runs them says what its
checks found (`at`: when it checked). Only the reports change, never a version.

- Only services report: an id not in the table, or a `host:` id, is left alone.
- `at` is first brought back to the center service's own time when it is later (`min(at, now)`),
  so a clock that runs ahead cannot hold off the reports after it. Then a report older than the
  one there is left alone.
- A **flip** is an entry's first report, or a state other than its last: it is a line of the history.
  Reports that do not flip only move `at`.
- 200 `{"flipped":[{"id":"<id>","state":"up|down"}]}`: this request's flips, in order. When there are
  any, pushes `{"what":"who.seen","ids":["<id>",…]}`.
- 400: no `items` array, or an item without a string `id`, `state` `up` or `down`, or `at` a
  non-negative integer.
- 500 `{"error":"save failed"}`: nothing changed (see On disk).

## Methods

`all` and `log` answer GET; `seen` POST; `entry/<id>` PUT and DELETE. Another method is 405, another
path 404.

## On disk

With a data directory: `who/` (0700), and in it (0600):

- `meta.json`: `{"store":…}`.
- `log.ndjson`: the history, one line per version or flip, appended as each comes (before it is
  answered). Read from the start at load: the newest version of each id is the table. A line that
  cannot be read is skipped (log `load_skipped` with the count only); a last line cut off by a crash
  is ended first, so what is written next starts a line of its own. A file that is there but cannot
  be read at all (log `load_failed` with the error kind) leaves the table empty and every write
  (PUT, DELETE, `seen`) refused with 500 until a restart reads it: starting over would give its
  versions and `seq` again.
- `seen.json`: `{"<id>":{"state","at"}}`, the last reports, written about a second after they
  change (via `seen.json.tmp`). It may be behind the log's flips: at load, for each id the newer
  `at` of the two counts. One that cannot be read or parsed is moved to `seen.json.bad` (log
  `load_failed`); the flips in the log still give each state.

Without a data directory nothing is written and `store` is new on every start.

The log has the kind of change only (`{"event":"who","op":"put"}` or `"op":"delete"`), never a
record.

Samples: `api/samples/who.ndjson` (`all`, the whole `log`, the two pushes, a `seen` reply, a 409
body).
