# rapp-center prefs API

The settings every app shares (spec `2026-11-27-rapp-quick-row-design.md` §10.2, opened up by
`2026-12-02-rapp-center-sync-design.md` §6). JSON over HTTP/1.1 under the `/prefs` prefix; listed
in `GET /v1/routes` as `{"name":"prefs","kind":"builtin","v":1,"open":true,"projects":true,"by_name":"hfb-"}` (`by_name`: since 2026-12-30, the documents `all` leaves out, below). An app that does not
find it there (or gets 404 for `/v1/routes`) does not sync. Errors: `{"error": "..."}`.

`v` stays 1: apps from before only sync when it is 1, and the API is the same. `"open": true` says
any name of the right shape is a document; a service without it takes only `phrases`, `keys`,
`layout` and `stars` (and 404s the others), so an app that sees no `open` syncs only those.

**Documents**, each `{"at": <u64>, "data": <any JSON>}`, by name. A name is
`[a-z][a-z0-9-]{0,31}` and not `all`, `usage` or `store` (`store` would clash with that key in
`GET /prefs/v1/all`). Names in use:

| Name | data |
|---|---|
| `phrases` | the phrases and commands |
| `keys` | the key actions (apps from before) |
| `layout` | the keyboard layout, `{"rows": …}` |
| `stars` | starred item ids, in starring order |
| `panes` | the screen layouts (layout spec §6.11) |
| `projects` | projects and favourites (sync spec §7.3): `{"v":1,"items":{"p:<project id>":{"at","v":{"id","name",…}},…},"order":[key…],"order_at","gone","alias"}` |
| `apps` | my app settings |
| `context` | `{"v":1,"projects":{<project id>:{"repo":…}}}`, written by `rapp ctx` |
| `titles` | frequent titles (later) |

The service takes any other valid name the same way; it does not look inside `data`.

`workspace` is the old name of `projects`: the same document, with the same `at` and `base`. `all` has
it under both names, and each accepted PUT to either pushes `prefs.projects`, then `prefs.workspace`.
`"projects": true` on the route says so; an app that does not see it uses `workspace`. Versions
released from 2027-01-08 drop the old name (spec `2026-12-08-rapp-projects-json-design.md` §5).

`at` is the writer's own time in milliseconds; the service stores it and compares it with `base`
only, never with its own clock. The service does not look inside `data` (apps check it and treat a
bad one as missing). A missing document reads as `{"at":0,"data":null}`.

**Usage** is per device: each device replaces only its own `{"at", "data"}`.

Everything is kept for good: nothing expires, and there is no cleanup by the service. The number of
documents and their total size are not limited; only one request's `data` is (256 KiB). Its size
is in `GET /v1/health` (`size.prefs`).

## GET /prefs/v1/all

200 `{"store":"<16 lowercase hex>","<name>":{at,data},…,"usage":{"<device>":{at,data},…}}`.
A document that is not there is left out; so is every document whose name starts with `hfb-` (the pieces of the
Hosts' pictures, host-face spec 2026-12-30): those are read by name only, and the watch pushes nothing for them
(a service from before 2026-12-30 still lists and pushes them; apps ignore names they do not know); `usage` is left out when no device has any. A first
fetch on an empty service is just `{"store":"…"}`. Apps ignore names they do not know.

`store` is the service's identity, made at random the first time and kept in `prefs.json`. Without
a data directory it is new on every start (apps then treat it as a service they have never met).

## GET /prefs/v1/<name>

200 `{"at":…,"data":…}`, or `{"at":0,"data":null}` when it is not there. A `<name>` that is not a
valid name is 404.

## PUT /prefs/v1/<name>

Body `{"at": <u64>, "base": <u64>, "data": <any>}`; other fields are ignored. `base` is the `at`
the writer believes the service has (0 for none).

- 204: the stored `at` (0 when there is none) equals `base`; `{at, data}` is now stored.
- 409 with the stored document (`{"at":0,"data":null}` when there is none): `base` is stale.
  Nothing changes.
- 400 `{"error":"bad request"}`: not a JSON object, `at` or `base` missing or not a
  non-negative integer, or no `data`.
- 413 `{"error":"too large"}`: `data` is over 256 KiB serialized (or the body over 256 KiB + 4 KiB).
- 404 `{"error":"not found"}`: not a valid name.
- 500 `{"error":"save failed"}`: an `hfb-` document whose file could not be written; what was there stays. (204 for one
  means it is on disk.)

## PUT /prefs/v1/usage/<device>

Body `{"at": <u64>, "data": <any>}`. Replaces that device's usage whole, always (whatever its
`at`). `<device>` is not empty, has no `/` and is at most 128 characters.

- 204: stored.
- 400 `{"error":"bad request"}`: a bad `<device>`, or a body as above without `at` or `data`.
- 413 `{"error":"too large"}`: as above.

Usage is kept for good, like documents (it used to be dropped after 90 days without a write).

## Methods

`all` and the names answer GET; the names and `usage/<device>` answer PUT. Another method on a
known path: 405 `{"error":"method not allowed"}`. `/prefs/v1/usage` itself is 404.

## GET /v1/watch

The entry's one watch (`api/http.md`) also carries, after each accepted PUT (none for an `hfb-` document):

```
data: {"what":"prefs.<name>","doc":{"at":…,"data":…}}
data: {"what":"prefs.usage","device":"<device>","doc":{"at":…,"data":…}}
```

A refused PUT (409, 400, 413) pushes nothing. Apps that do not know a `what` (or a name) ignore it.
After a disconnect, fetch `GET /prefs/v1/all` again.

## On disk

With a data directory: `prefs.json` there (0600, written about a second after a change, via
`prefs.json.tmp`), `{"store":…,"docs":{"<name>":{at,data}},"usage":{"<device>":{at,data}}}`.
The projects are saved under both names, so the version before still finds them; at load the later
`at` counts. Files from before carry a `put_at` with each usage; it is ignored. At load a document whose name is
not valid is dropped (the rest loads). A file that cannot be read or parsed, or has no valid
`store`, is moved to `prefs.json.bad` and `prefs` starts empty with a new `store` (log
`load_failed`); the other builtins' files are not touched. Without a data directory nothing is
written.

Since 2026-12-31 each `hfb-` document is a file of its own, `prefs-pieces/<name>.json` (`{"at","data"}`), written before
the PUT is answered, so a changed setting does not write every picture again. A `prefs.json` from before has them in
`docs`: at load they move out. Both are in the light backup tier and in `size.prefs`.

Samples: `api/samples/prefs.ndjson` (a `GET /prefs/v1/all` reply with `panes` and `projects`,
then watch pushes).
