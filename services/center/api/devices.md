# rapp-center devices API

Each device's name, by its id (spec `2026-12-02-rapp-device-id-and-name-design.md` §5). JSON over
HTTP/1.1 under the `/devices` prefix; listed in `GET /v1/routes` as
`{"name":"devices","kind":"builtin","v":1}`. An app that does not find it there does not change
or sync names. Errors: `{"error": "..."}`.

A device's id is 9 digits, the first not 0. A **name** is 1 to 64 characters after the white space
at both ends is cut off, with no control character (no newline, no tab). The service keeps the
trimmed name. `api/samples/device-names.json` lists cases (`in`, and `out` = the kept name, or
`null` for refused); `rapp_center::devices::clean_name` and the apps are tested against it.

`at` is the writer's own time in milliseconds; the service stores it and does not compare it with
its clock.

## GET /devices/v1/all

200 `{"devices":{"<id>":{"name":"…","at":<u64>},…}}`. `{"devices":{}}` when there are none.

## PUT /devices/v1/name/<id>

Body `{"name": "<string>", "at": <u64>}`; other fields are ignored. Replaces that device's name
whatever its `at`, and records when the service received it.

- 204: stored. The change is pushed on `GET /v1/watch` only when the name differs from the one
  kept; the same name again just renews it.
- 400 `{"error":"bad request"}`: `<id>` is not 9 digits starting with 1 to 9, the body is not a
  JSON object, `at` is missing or not a non-negative integer, or `name` is missing, not a string
  or not a valid name.
- 413 `{"error":"too large"}`: the body is over 4096 bytes.
- 405: another method. 404: another path.

A name not written again for 90 days (by the service's clock) is dropped without a push. Devices
write their own name again when they connect and once a day, so a device in use does not expire.

## Watch

`{"what":"devices.name","id":"<id>","doc":{"name":"…","at":<u64>}}`

Sample: `api/samples/devices.ndjson` (the first line is `GET /devices/v1/all`, then pushes).

## File

`devices.json` in the data directory: `{"devices":{"<id>":{"name","at","put_at"}}}`, `put_at` in Unix
seconds. A file that cannot be parsed is moved to `devices.json.bad` and only this block starts
empty.
