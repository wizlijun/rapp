# rapp-center pos API

The location log of every device (spec `2026-12-14-rapp-pos-report-design.md` §10). JSON over
HTTP/1.1 under the `/pos` prefix; listed in `GET /v1/routes` as
`{"name":"pos","kind":"builtin","v":1}`. A service without it (older) takes nothing: apps keep
their records queued and tell the user to update the service. Errors: `{"error": "..."}`: 400 bad
request, 404 not found, 405 method not allowed, 413 too large, 500 save failed (a write to the data
directory failed; nothing was taken).

A **record** is a JSON object, one location of one device at one time (spec §7.1):

```
{"id":"537063009-1765675812000","ts":"2026-12-14T09:30:12+08:00","at":1765675812000,
 "device":"537063009","os":"ios",
 "place":{"country":"中国","province":"湖北省","city":"武汉市","poi":"光谷软件园"},
 "addr":"中国-湖北省-武汉市 光谷软件园","lat":30.50762,"lon":114.41956,"acc":65}
```

The service checks only that it has a non-empty string `id`, a string `ts`, a `device` of 9 digits
(the first not 0) and numbers `lat` and `lon`; the rest is kept as it is (keys may come back in
another order). `place` and `addr` are left out when the device found no place name.

Each record taken gets the next `seq` (1, 2, …, over the whole service, never given twice), in the
order the service receives them. A record sent again later (offline, then sent when the device is
back) may have a `ts` earlier than records before it: to read the log by time, sort by `ts`. An
`id` the service already has is skipped: the record kept is the first one, never replaced.

A record's **month** is the first 7 characters of its `ts` when they are `YYYY-MM`; otherwise the
month (UTC) the service received it.

Kept for good: nothing is deleted, there is no `drop` yet. Sizes are in `GET /v1/health`
(`size.pos`) and `GET /pos/v1/months`.

## POST /pos/v1/add

Body `{"records":[…]}`, at most 500 records and 2 MiB.

- 200 `{"seq": <the highest seq so far>, "added": <records taken>}`. Records whose `id` is known
  (or came earlier in the same batch) are not taken and do not count in `added`.
- 400: not an object, no `records` array, more than 500 records, or a record that is not what is
  described above. Nothing of the batch is taken.
- 413: a body over 2 MiB.

Pushes `{"what":"pos.added","seq":<n>}` when it took any (the records are not in the push).

## GET /pos/v1/since?seq=<n>&limit=<m>

The records with `seq > n`, by `seq` ascending, at most `m` (default 1000, at most 5000; more is
taken as 5000). `seq` defaults to 0.

200 `{"store":"<16 hex>","seq":<n>,"more":<bool>,"records":[{"seq":n,"got":<unix seconds>,"rec":{…}}]}`:
`got` is when the service received the record; `seq` is the last record's, or the highest seq given
so far when there are none; `more`: there are more after. A different `store` means another
service (start from 0); an app that sends records asks with a large `seq` and `limit=1` to learn
the `store`.

400: `seq` or `limit` not a non-negative integer, or `limit=0`.

## GET /pos/v1/months

200 `{"months":[{"month":"YYYY-MM","count":n,"bytes":n}]}`, oldest first: the records in each
month and its bytes (the file's size; without a data directory, the records' lines).

## Methods

`add` answers POST, `since` and `months` GET; another method is 405, another path 404.

## On disk

With a data directory: `pos/` (0700) there. `pos/<YYYY-MM>.ndjson` (0600), one line
`{"seq":n,"got":<unix seconds>,"rec":{…}}` per record taken, only appended. `pos/meta.json` (0600,
written via a tmp file) holds `{"store":…}`. At start every month file is read to know the `id`s
and the highest `seq`; a line that cannot be read is skipped (log `load_skipped` with the count),
and a last line cut off by a crash is ended with a newline. A `meta.json` that cannot be read is
moved to `meta.json.bad` and a new `store` is made. Without a data directory everything is in
memory and `store` is new on every start.

The log has counts only (`{"event":"pos","added":n}`), never a place, an address or coordinates.

Samples: `api/samples/pos.ndjson` (`since`, `months`, an `add` reply, a push).
