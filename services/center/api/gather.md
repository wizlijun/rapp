# rapp-center gather API

The project data service (spec `2026-12-13-rapp-project-canvas-design.md` §5–§6; schema
`2026-12-13-rapp-project-canvas-schema/record.schema.json` and `gather.openapi.yaml`). It takes
records, keeps them for good, gives them back by sequence number and says when new ones arrived. It
pulls from no outside system and does not read what a record means beyond checking it.

JSON over HTTP/1.1 under the `/gather` prefix; listed in `GET /v1/routes` as
`{"name":"gather","kind":"builtin","v":1}`. A service without it (older) cannot take records: the
devices keep them until one that has it is there. Errors: `{"error": "..."}`: 400 bad request, 404
not found, 405 method not allowed, 413 too large, 500 save failed (a write to the data directory
failed; nothing was taken).

A **record** is a JSON object that fits `record.schema.json` (record-1): `id` (1–128 characters),
`at` (Unix seconds, an integer ≥ 0), `scope` (a project id or `free`, 1–64), `layer` (`project`
or `personal`; only `personal` when `scope` is `free`), `by` (`device` not empty, `who` one of
`host`, `person`, `program`); a card also has `kind` and `title` and no `link`, a link has
`link.from`, `link.to` and `link.rel`. Lengths count Unicode characters, not bytes. The check is
the `rapp-gather` crate's, the same the devices and the `rapp gather` commands use. Every other key
is kept as it is (keys may come back in another order). A `seq` the client sent is dropped, not
refused: `seq` is the service's.

Each record taken gets the next `seq` (1, 2, …, never given twice). The same `id` again replaces
the record: the new one gets a new `seq`, and the old one is no longer given by `since`.

A record's **month** is the UTC month of its `at` (`2026-12-01T00:50+08:00` is `2026-11`).

Kept for good: nothing is deleted by the service, only by `drop`, which apps call when the user
asks and confirms. Sizes are in `GET /v1/health` (`size.gather`) and `GET /gather/v1/months`.

## POST /gather/v1/add

Body `{"records":[…]}`, at most 2000 records and 4 MiB.

- 200 `{"seq": <the last seq given>}` (with no records: the highest seq so far).
- 400 `{"error":"bad request"}`: not an object, or no `records` array.
- 400 `{"error":"第 <n> 条（id <id>）：<why>"}`: record `n` (from 1) is not an object or does not
  fit record-1; `（id <id>）` only when it has a string `id`; `<why>` is one sentence for people.
  Nothing of the batch is taken.
- 413: more than 2000 records, or a body over 4 MiB.

Pushes `{"what":"gather.added","seq":<n>}` when it took any; no content, read it with `since`.

## GET /gather/v1/since?seq=<n>&limit=<m>&scope=<s>

The records with `seq > n` that still count, by `seq` ascending, at most `m` (default 1000, at
most 5000; more is taken as 5000). `seq` defaults to 0. With `scope`, only the records of that
`scope` (a project id or `free`); without it, or empty, every scope.

200 `{"store":"<16 hex>","seq":<n>,"more":<bool>,"records":[{"seq":n,…}]}`: each record is given
flat, as it was taken, with the service's `seq` in it (not wrapped as `inputs` does). `seq` is the
last record's, or the highest seq given so far when there are none (with `scope`, the highest of
any scope); `more`: there are more after. An app keeps `seq` and asks from there; a different
`store` means another service (start from 0).

400: `seq` or `limit` not a non-negative integer, `limit=0`, or `scope` not decodable.

## POST /gather/v1/drop

Body `{"before":"YYYY-MM"}`. Deletes every month before it: its records and its file. Only when the
user asks and confirms.

- 200 `{"dropped": <records that went>}`.
- 400: `before` missing or not `YYYY-MM`.

Pushes `{"what":"gather.dropped","before":"YYYY-MM"}`.

## GET /gather/v1/months

200 `{"months":[{"month":"YYYY-MM","count":n,"bytes":n}]}`, oldest first: the records that count
in each month and its bytes (the file's size, with the old lines of replaced records; without a data
directory, the records' lines). A month whose records were all replaced later shows `count: 0`
while its file is there.

## Methods

`add` and `drop` answer POST, `since` and `months` GET; another method is 405, another path 404.

## On disk

As `inputs` (`api/inputs.md`), in `gather/` (0700) of the data directory:
`gather/<YYYY-MM>.ndjson` (0600), one line `{"seq":n,"rec":{…}}` per record taken, only appended;
`gather/meta.json` holds `{"store":…}` (and after a `drop`, `"seq"`). At start every month file is
read, the newest line of each `id` counts and its `scope` is what `since?scope=` picks it by.
Without a data directory everything is in memory and `store` is new on every start.

The log has counts only (`{"event":"gather","added":n}`, `{"event":"gather","dropped":n}`), never
records.

Samples: `api/samples/gather.ndjson` (`since`, `months`, two pushes).
