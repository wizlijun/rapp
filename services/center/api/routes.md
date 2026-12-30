# rapp-center routes

## GET /v1/routes

200:

```
{"routes":[{"name":"state","kind":"builtin","v":1},{"name":"prefs","kind":"builtin","v":1,"open":true,"projects":true,"by_name":"hfb-"},
  {"name":"devices","kind":"builtin","v":1},{"name":"inputs","kind":"builtin","v":1},
  {"name":"gather","kind":"builtin","v":1},{"name":"pins","kind":"builtin","v":1},
  {"name":"rules","kind":"builtin","v":1},{"name":"pos","kind":"builtin","v":1},
  {"name":"who","kind":"builtin","v":1}]}
```

- `name`: the prefix. A builtin answers under `/<name>/v1/…`; `state` also answers at the root
  (`/v1/…`, `api/http.md`). `prefs` is the shared settings documents (`api/prefs.md`),
  `devices` each device's name by id (`api/devices.md`), `inputs` the input history
  (`api/inputs.md`), `gather` the project data (`api/gather.md`), `pins` the pinned texts
  (`api/pins.md`), `rules` the state rules with their history (`api/rules.md`), `pos` the
  location log (`api/pos.md`), `who` the directory of what each Host takes on and which services
  run on its device (`api/who.md`).
- `kind`: `builtin`, a part of `rapp-center` itself (the only kind for now).
- `v`: the version of that builtin's API.
- A builtin may add fields of its own, which apps that do not know them ignore: `prefs` has
  `"open": true` (any document name is taken, `api/prefs.md`) and `"projects": true` (`projects` and
  `workspace` are one document, same file) and `"by_name": "hfb-"` (`all` leaves out the documents whose names start with it, since 2026-12-30).

Another method: 405 `{"error":"method not allowed"}`.

## Paths

In this order, the first that matches:

| Path | Goes to |
|---|---|
| `/v1/health`, `/v1/routes`, `/v1/watch` | the entry itself; GET only |
| any other `/v1/…` | the `state` builtin, as it is |
| `/<name>/v1/…`, `<name>` a listed builtin | that builtin, as `/v1/…` |
| anything else | 404 `{"error":"not found"}` |

The prefix is the first path segment, compared as it is: case matters and paths are not
normalised (`/STATE/v1/state` and `//v1/state` are 404). A builtin answers 404 to what it does
not know, the entry's paths included (`/state/v1/watch` is 404).

A prefix is lowercase letters, digits and `-`, and never `v1`.

## Adding a builtin

A new module under `src/`, one line in `builtin::table`, and its API in `api/`. It keeps either one
file in the data directory (`Disk::File`, saved whole by the entry about a second after a change)
or a directory of its own (`Disk::Dir`, which it reads at start and writes itself, atomically or
append-only). Its size shows in `GET /v1/health`.
