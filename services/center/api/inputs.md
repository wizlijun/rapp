# rapp-center inputs API

The input history of every device (spec `2026-12-02-rapp-center-sync-design.md` §7.0, §7.6).
JSON over HTTP/1.1 under the `/inputs` prefix; listed in `GET /v1/routes` as
`{"name":"inputs","kind":"builtin","v":1}`. A service without it (older) keeps the history on each
device only. Errors: `{"error": "..."}`: 400 bad request, 404 not found, 405 method not allowed, 413
too large, 500 save failed (a write to the data directory failed; nothing was taken).

A **record** is a JSON object with a string `id` (not empty), in the format of the input history
spec. The service reads only `id` and `ts`; the rest is kept as it is (keys may come back in
another order). Each record taken gets the next `seq` (1, 2, …, over the whole service, never given
twice). The same `id` again replaces the record: the new one gets a new `seq`, and the old one is
no longer given by `since`.

A record's **month** is the first 7 characters of its `ts` when they are `YYYY-MM`; otherwise the
month (UTC) the service received it.

Kept for good: nothing is deleted by the service, only by `drop`, which apps call when the user
asks. Sizes are in `GET /v1/health` (`size.inputs`) and `GET /inputs/v1/months`.

## POST /inputs/v1/add

Body `{"records":[…]}`, at most 2000 records and 4 MiB.

- 200 `{"seq": <the last seq given>}` (with no records: the highest seq so far).
- 400: not an object, no `records` array, or a record that is not an object with a non-empty
  string `id`. Nothing of the batch is taken.
- 413: more than 2000 records, or a body over 4 MiB.

Pushes `{"what":"inputs.added","seq":<n>}` when it took any.

## GET /inputs/v1/since?seq=<n>&limit=<m>

The records with `seq > n` that still count, by `seq` ascending, at most `m` (default 1000, at
most 5000; more is taken as 5000). `seq` defaults to 0.

200 `{"store":"<16 hex>","seq":<n>,"more":<bool>,"records":[{"seq":n,"rec":{…}}]}`: `seq` is the
last record's, or the highest seq given so far when there are none; `more`: there are more after.
An app keeps `seq` and asks from there; a different `store` means another service (start from 0).

400: `seq` or `limit` not a non-negative integer, or `limit=0`.

## POST /inputs/v1/drop

Body `{"before":"YYYY-MM"}`. Deletes every month before it: its records and its file. Only when the
user asks (a cleanup page).

- 200 `{"dropped": <records that went>}`.
- 400: `before` missing or not `YYYY-MM`.

Pushes `{"what":"inputs.dropped","before":"YYYY-MM"}`; apps delete the same months of their own.

## GET /inputs/v1/months

200 `{"months":[{"month":"YYYY-MM","count":n,"bytes":n}]}`, oldest first: the records that count
in each month and its bytes (the file's size, with the old lines of replaced records; without a data
directory, the records' lines). A month whose records were all replaced later shows `count: 0`
while its file is there.

## Methods

`add` and `drop` answer POST, `since` and `months` GET; another method is 405, another path 404.

## On disk

With a data directory: `inputs/` (0700) there. `inputs/<YYYY-MM>.ndjson` (0600), one line
`{"seq":n,"rec":{…}}` per record taken, only appended; replaced records' old lines stay.
`inputs/meta.json` (0600, written via a tmp file) holds `{"store":…}`, and after a `drop` also
`"seq"`, the highest seq given, so seqs go on past what was dropped. At start every month file is
read and the newest line of each `id` counts; a line that cannot be read is skipped (log
`load_skipped` with the count), and a last line cut off by a crash is ended with a newline. A
`meta.json` that cannot be read is moved to `meta.json.bad` and a new `store` is made. Without a
data directory everything is in memory and `store` is new on every start.

The log has counts only (`{"event":"inputs","added":n}`), never records.

Samples: `api/samples/inputs.ndjson` (`since`, `months`, two pushes, a `drop` reply).
