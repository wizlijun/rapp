# rapp-center backup API

Backups of the center service's data (reliability step 1 spec §9, §9.8). Every computer keeps a copy
of the light tier by default; the full tier only on the center's own device and where the owner
turned it on. The devices fetch the copies themselves; the service only gives the stream and keeps
what they say they hold.

## Tiers

Which builtin is in which tier is a table in `src/backup.rs` (`TIERS`):

| Builtin | Tier |
| --- | --- |
| `state` | none: each device's outbox rebuilds it |
| `prefs`, `devices`, `rules`, `who` | light |
| `inputs`, `pins`, `gather`, `pos` | full |
| a builtin not in the table | full |

`full` holds the light builtins too.

## GET /v1/backup?tier=light|full

200 `content-type: application/x-rapp-backup`, a stream:

```
{"backup":1,"tier":"light","store":"<store>"}
{"path":"prefs.json","bytes":103}
<103 bytes>
{"path":"rules/meta.json","bytes":28}
<28 bytes>
{"end":true,"files":2,"bytes":131,"sha256":"<hex>"}
```

- Each line is one JSON object followed by `\n`. A file is its line, then exactly `bytes` bytes, then
  `\n`. Key order within a line is not fixed.
- `store`: the `prefs` builtin's store, which apps know the service by.
- The builtins come in the order of the table, each one's files sorted by path. `path` is relative
  to the data directory, with `/`. Files ending in `.tmp` or `.bad` are left out.
- An append-only `.ndjson` file is cut after its last full line: a line being written is left out.
- A file gone while the stream is read is left out.
- `sha256`: of every byte of the stream before the end line. A reader that gets no end line, or a
  sum that does not match, throws the copy away.
- The service reads one file at a time while it goes on serving; it does not stop.

Errors: 400 `{"error":"bad tier"}` (no `tier`, or not one of the two); 409
`{"error":"no data directory"}` (started without `--data`); 405 for another method.

Sample: `samples/backup-light.stream` (`tests/backup.rs` writes it again with
`-- --ignored write_the_sample`).

## POST /v1/backup/held

A device says it holds a copy. Body `{"device":"<id>","name"?:"<device name>","tier":"light|full","at":<unix>,"bytes":<n>}`.
`device` is a name as the builtins take it (not empty, no `/`, at most 200 characters); `name` is cut
to 200 characters.

- 204: kept. One per device and tier, the latest replacing the one before; a `full` one is also kept
  as a `light` one. At most 64 (the oldest go).
- 400 `{"error":"bad request"}`: not JSON, or a field missing or of the wrong type.
- 405 for another method.

Kept in `DIR/backup-held.json` (in no tier); in memory without `--data`.

## In GET /v1/health

`"backup":{"store":"<store>","tiers":{"light":n,"full":n},"held":[{"device","name"?,"tier","at","bytes"}]}`

`tiers`: the bytes each tier takes now, the same sums as `size`; a device compares it with the copy it
took last and skips a tier that did not change. `held` is sorted by device, then tier. Older services
have no `backup` and cannot be backed up this way.

## Restore

`rapp-center restore --from <snapshot> --data <dir>`, with the service stopped:

1. `<dir>`, when it has anything in it, is renamed to `<dir>.replaced-<UTC time>` beside it (`-2`,
   `-3`… when taken). Nothing is deleted.
2. The snapshot is copied in: directories 0700, files 0600; `backup.json` at its top (the manifest
   the device wrote) and links are left out.
3. Every builtin with a `store` gets a new one: `store` in `prefs.json` and `pins.json`, and in
   `meta.json` of `inputs/`, `gather/`, `pos/`, `rules/`, `who/`; every other field (`seq` too)
   stays. Each app then takes it as another center and hands in what it holds.
4. One JSON line on stdout: `{"ok":true,"replaced":"<path>"|null,"store":"<prefs store>"|null,"stores":{"<builtin>":"<store>",…}}`, exit 0.

A snapshot directory without any builtin's file or directory is refused: exit 1 and
`{"ok":false,"error":"…"}` on stderr, `<dir>` untouched. A copy that fails half way is undone. Bad
arguments: exit 2.
