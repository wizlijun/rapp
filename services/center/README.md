# rapp-center（中心服务）

The center service: one port on each device for every builtin service rApp's devices share.
Listens on 127.0.0.1 only (default port 8102), no auth.

The entry answers `/v1/health`, `/v1/routes` and `/v1/watch` itself and hands every other path
to a builtin: `/<name>/v1/…` goes to builtin `<name>`. Today there are nine: `state` (the state
queue: what each device's sessions are doing, the events queue and "needs you"), whose old paths
at the root (`/v1/state`, `/v1/queue`, …) stay for good; `prefs` (the settings documents the
apps share); `devices` (each device's name by id); `inputs` (every device's input history);
`gather` (the project data: records the devices push, by project); `pins` (the pinned texts); `rules` (the state rules, every version kept); `pos` (the location log); `who` (the directory: what each Host takes on and which services run on its device, every version kept). Each builtin keeps its
own file or directory in the data directory. Adding one: a module under `src/`, a line in
`builtin::table`, its API in `api/`.

    cargo run -p rapp-center -- --data ./data

Options: `--port N`, `--data DIR` (omit for memory only), `--keep-days N` (default 7), `--keep-events N` (default 1000).

The HTTP API is described in `api/http.md` (state and `/v1/health`), `api/backup.md` (backups: the two tiers, the stream, restore), `api/prefs.md`, `api/devices.md`, `api/inputs.md`, `api/gather.md`, `api/pins.md`, `api/rules.md`, `api/pos.md`, `api/who.md` and `api/routes.md` (the entry and its prefixes).

## On disk

With `--data DIR` each builtin has its own file there; the state queue lives in `DIR/state.json` (file 0600, directory 0700, created on first save). It is loaded at start, then re-limited to this run's `--keep-days` / `--keep-events` and expired. After a change it is saved at most once a second (written to `state.json.tmp`, then renamed). A file that cannot be read or parsed is moved to `state.json.bad` and the service starts empty (log `load_failed` with the error kind only). Save errors are logged as `save_failed` and do not stop the service. The quick-area settings live in `DIR/prefs.json` the same way (`api/prefs.md`); a bad one is moved to `prefs.json.bad` without touching `state.json`. The device names live in `DIR/devices.json` the same way (`api/devices.md`); a bad one is moved to `devices.json.bad` without touching the other files. The pinned texts live in `DIR/pins.json` the same way (`api/pins.md`). The input history, the project data and the state rules have a directory each, `DIR/inputs/` and `DIR/gather/` (append-only month files) and `DIR/rules/` (one file per version), written as each change comes (`api/inputs.md`, `api/gather.md`, `api/rules.md`). The directory has `DIR/who/`: an append-only `log.ndjson` with every version and every up/down flip, and `seen.json` with the last reports, written about a second after they change (`api/who.md`). The shared data (`prefs`, `inputs`, `gather`, `pins`, `rules`, `who`) is kept for good: the service never deletes it by itself; `GET /v1/health` says how much each builtin takes. Without `--data` nothing is created or written.

## Backups

`GET /v1/backup?tier=light|full` streams a tier's files; the devices fetch it themselves (light on every computer by default, full only on the center's device and where the owner turned it on) and say so with `POST /v1/backup/held`. `rapp-center restore --from <snapshot> --data DIR` puts a snapshot back: the old `DIR` is renamed aside, every builtin gets a new store. Both in `api/backup.md`.
