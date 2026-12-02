# rapp-center pins API

The pinned texts every app shares (spec `2026-12-02-rapp-center-sync-design.md` §7.0, §7.7). JSON
over HTTP/1.1 under the `/pins` prefix; listed in `GET /v1/routes` as
`{"name":"pins","kind":"builtin","v":1}`. A service without it (older) keeps pins on each device
only. Errors: `{"error": "..."}`: 400 bad request, 404 not found, 405 method not allowed, 413 too
large.

An **item** is `{"at": <u64>, "text": "…"}` by `id` (the pin's file name stem,
`YYYYMMDD-HHMMSS-<title>`). `at` is the writer's own time in milliseconds. A later `at` wins; a
removal is kept in `gone` (`id` → `at`) for good, so an older copy on a device that was away
cannot bring it back. A change later than the removal brings it back (`gone` stays).

An `id` in a path is URL-encoded; decoded it is not empty, has no `/` or `\`, does not start
with `.`, has no control character and is at most 200 characters. Otherwise 400.

Kept for good; a request body is at most 2 MiB. The size is in `GET /v1/health` (`size.pins`).

## GET /pins/v1/all

200 `{"store":"<16 hex>","items":{"<id>":{"at":n}},"gone":{"<id>":n}}`, without the texts.

## GET /pins/v1/item/<id>

200 `{"at":n,"text":"…"}`; 404 when there is none (also when removed).

## PUT /pins/v1/item/<id>

Body `{"at": <u64>, "text": "<string>"}`.

- 204: `at` is later than the item there and than `gone[id]`; stored. Pushes
  `{"what":"pins.item","id":"<id>","at":n}`.
- 409 `{"at": <the item's>}` or `{"gone": <the removal's>}`: not later. Nothing changes.
- 400: not an object, `at` not a non-negative integer, or `text` not a string. 413: body over 2 MiB.

## DELETE /pins/v1/item/<id>?at=<n>

- 204: `n` is later than the item there (and than an earlier removal): the text goes and
  `gone[id] = n`. Also when there is no item (another device may still have it). Pushes
  `{"what":"pins.gone","id":"<id>","at":n}`.
- 409 `{"at": …}` or `{"gone": …}`: not later.
- 400: no `at`, or not a non-negative integer.

## Methods

`all` answers GET; `item/<id>` GET, PUT and DELETE. Another method is 405, another path 404.

## On disk

With a data directory: `pins.json` there (0600, written about a second after a change, via
`pins.json.tmp`), `{"store":…,"items":{"<id>":{"at","text"}},"gone":{"<id>":n}}`. At load an id
that is not valid is dropped. A file that cannot be read or parsed is moved to `pins.json.bad` and
only this block starts empty with a new `store` (log `load_failed`). Without a data directory
nothing is written and `store` is new on every start.

The log has the kind of change only (`{"event":"pins","op":"put"}`): ids carry titles, so they are
not logged, nor texts.

Samples: `api/samples/pins.ndjson` (`all`, an item, two pushes).
