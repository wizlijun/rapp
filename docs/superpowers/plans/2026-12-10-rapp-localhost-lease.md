# 临时借端口 (localhost lease) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tapping a link to another device's own loopback (`http://localhost:53428/?key=…`) in that device's session temporarily shares that port with the tapping device, maps it on the same port number here (another number only when taken), and opens the (rarely rewritten) URL.

**Architecture:** A lease is an ordinary share with an optional `lease` field (`Op::Share`), allowed to the calling device only, swept by the sharer when its terminal ends or after 2 h without a forward. The visitor side (shared by service and hub, in `rapp-ports`) checks the sharer can lease, asks, and places a lease map that may sit on the same port number outside 28000–28999 and is never written to `maps.json`. The app detects loopback URLs, calls `lease` on its service (computer) or hub (phone/tablet) and opens the result via `openLink`.

**Tech Stack:** Rust (tokio, serde_json; crates rapp-net, rapp-service, rapp-ports, rapp-hub, rapp-cli, rapp-testkit), Flutter/Dart (gui/).

**Spec:** `docs/superpowers/specs/2026-12-10-rapp-localhost-lease-design.md` (context: `2026-11-16-rapp-port-sharing-global-ports-design.md`, `2026-11-20-rapp-app-port-maps-design.md`; browser entry: `2026-12-09-rapp-built-in-browser-design.md` §16 on feat/web-browser).

## Global Constraints

- Work only in `/Users/bruce/git/rapp/.worktrees/port-lease` on `feat/port-lease`. Never read `docs/archives/`.
- User-facing text: Chinese, short, interface words (CLAUDE.md「写给用户看的文字」).
- The tapped URL (and its `?key=` token) never reaches Rust, any log, trace or `debugPrint`. Rust gets only device, port, proto, term id; its lease log fields are `port`, `lease: true`, `why` — never the term id.
- No version bumps, tags, pushes, releases.
- Shared loaded Mac: prefix heavy commands with `nice -n 19`, at most 1–2 heavy jobs at once. PATH: `export PATH=$HOME/.cargo/bin:/Users/bruce/development/flutter/bin:$PATH`.
- Do not change code under `cfg(windows)`. Tests that use real temp paths or real ports: `#[cfg(unix)]` where the module isn't already unix-only.
- Do not touch `gui/android/` or `rust/android-ffi/` (see Rulings 9); if a task ends up touching them, run `scripts/build-android.sh debug` before merge.
- `rust/host-core` does not mirror share ops (no `share`/`list_shares` in it): no host-core change.
- Commit after each task; messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Order: Tasks 1–10 need nothing from feat/web-browser. Task 11 starts only after the controller has merged feat/web-browser into main and main into this branch; until then the browser spec's transitional notice「这个地址在〈设备名〉上」stays.

## Rulings

1. **Can-lease check before any change (refines spec §3).** The visitor first sends `list_shares`; a new sharer's reply carries top-level `"lease": true`. Without it → `old version`, nothing is sent that changes the sharer. (An old sharer ignores `lease`: a `share` would narrow an existing share and the rollback unshare delete it.) The spec's echo check stays as a second guard (missing echo → `unshare` + `old version`). *Cost if wrong:* one extra round trip per tap.
2. **A port already offered to this device** (found in that `list_shares` reply, ordinary or temporary) is used as is, no share request — also works without key trust. *Cost:* none.
3. **Lease allow = the caller.** The sharer ignores `allow` in a lease request and uses the connection's fingerprint. *Cost:* nobody can lease for a third device (spec §6 excludes it anyway).
4. **Lease on an existing share (spec §8.4):** temporary → `let_in` the caller, lease unchanged, nothing cut; ordinary and for everyone / for the caller → reply with `"lease": false`, nothing changed (normally caught by ruling 2); ordinary not for the caller → error `not allowed`, nothing changed.
5. **Ordinary share requests keep `lease` as is** (`Patch.lease: None` = keep). A temp share never turns permanent; the user stops it with 停. *Cost:* someone re-sharing a temp port expecting permanence still sees「临时」.
6. **Sweep rides the existing `forward_sum` tick** (`SUM_EVERY` = 600 s, `lib.rs::spawn_forward_sums`) and every `sharing::table` read. *Cost:* a lease may outlive its terminal by ≤10 min.
7. **Terminal liveness** = `rapp_term::pty::local::scan_told` over `home/term` with `local::token` (as `ai_usage::terms`; never starts the worker), ids by `rapp_term::serve::pty_id`. Unknown (`silent > 0`, `refused`, `closed > 0`, or no token — `local::token` makes one when missing, so only when `home/term` does not exist or cannot be written) counts as alive; a test home with `home/term` and no terminals ends every term lease on the first sweep. The app sends `term` only for pty terminals (`isPtyTerm`). *Cost:* such a lease waits for the idle rule.
8. **Idle clock is in memory** (`Forwards`), counted per port over all devices, from the last forward end, else from lease creation/`let_in`, else from service start. *Cost:* a restart restarts the 2 h.
9. **hub-ffi / android-ffi need no code.** Both forward any hub command line (`rapp_hub_send`), so `lease`/`unlease` reach the hub unchanged. No build-android needed. *Cost if wrong:* none (a command the hub doesn't know answers `unknown cmd`).
10. **Lease maps:** in-memory mark per (device, port); first try the same number, else the normal rules with the share's number; once listening a lease map never moves (a moved port would break the page that's open); not saved; dropped by `keep` like any map. Refreshes (hub 60 s ask, service `hosts`/`shares`) re-mark from `list_shares` items `"lease": true`, so a restart loses it only until the next one. *Cost:* none.
11. **`unlease` = `Op::Unshare { port, lease: true }`:** on a temp share, takes the caller off (`let_out`; gone when last); on an ordinary share, `was: false`, untouched. An old sharer reads it as a plain unshare — exactly the rollback. The app never calls it today (rollback is inside `lease`).
12. **A temp share still gets a share number** (28000 range, `numbers::pick`): the visitor's fallback. Counts in the 64 limit (spec §9.4).
13. **URL rewrite:** host `0.0.0.0`/`::` → `localhost`; `localhost`, `*.localhost`, `127.x`, `::1` kept; port replaced only when it differs. Path, query, fragment untouched. No port → 80/443 by scheme. *Cost:* `*.localhost` may not resolve in iOS WebView.
14. **`to` = this device** in IPC `lease` → `{"ok":true,"port":P,"local":P,"temp":false}`, nothing done (the app doesn't call it then anyway).
15. **Desktop opens wherever `openLink` opens** (spec §8.1 says system browser on computers; Task 11 does not override feat/web-browser's per-platform choice). *Cost:* a computer may open it in the built-in window.

## Review Focus

1. Second device taps the same link while the first is using it → first keeps its connection (Task 4 test `a_second_visitor_joins_without_cutting_the_first`).
2. The `?key=` token leaking into a log → the lease API never receives the URL (Task 10 test `the lease api never sees the url`).
3. Same number taken on the visitor (sharer and visitor on one PC, or a dev server here) → fallback number and a rewritten URL that still carries the token (Task 7 `a_taken_number_falls_back_to_the_range`, Task 10 rewrite tests).
4. Old sharer → nothing on it changes, app says「对方版本太旧」(Task 6 `capable`/`echoed` tests; Task 10 words).
5. An ordinary share of the same port not for the visitor is never narrowed or removed (Task 4 `an_ordinary_share_for_others_is_left_alone`).

---

### Task 1: Wire fields on `Op::Share` and `Op::Unshare`

**Files:** Modify `rust/net/src/msg.rs` (Share ~183, Unshare ~195, tests ~360); every construction/match of `Op::Share {` / `Op::Unshare {` (`rg -n 'Op::(Share|Unshare) \{' rust`: share_cmds.rs, sharing.rs, companion.rs, peer.rs, ipc.rs, testkit).

**Interfaces — Produces:**
- `Op::Share { ports: Value, note: Option<String>, allow: Value, proto: Option<String>, lease: Option<Value> }` — `lease` raw JSON, `#[serde(default, skip_serializing_if = "Option::is_none")]` (a bad one is answered `bad lease` by sharing.rs).
- `Op::Unshare { port: Value, lease: bool }` — `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`.

- [ ] **Step 1: Failing test** `share_lease_is_written_only_when_given` in msg.rs tests:
  - `Op::Share{ports:json!([53428]),note:None,allow:Value::Null,proto:Some("http".into()),lease:Some(json!({"term":"term:pty:a"}))}` ⇄ `{"op":"share","ports":[53428],"proto":"http","lease":{"term":"term:pty:a"}}` (both directions).
  - lease `None` → no `lease` key; `{"op":"share","ports":[1],"lease":5}` still parses.
  - `Op::Unshare{port:json!(8000),lease:false}` → `{"op":"unshare","port":8000}`; `lease:true` → `{"op":"unshare","port":8000,"lease":true}`.
- [ ] **Step 2:** `cd rust && nice -n 19 cargo test -p rapp-net share_lease` → FAIL (no field).
- [ ] **Step 3:** Add the fields; fix existing tests and every site (`lease: None` / `lease: false`; pattern matches add `lease` or `..`). Behaviour unchanged in this task.
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-net && nice -n 19 cargo build --workspace` → PASS / builds.
- [ ] **Step 5:** Commit `feat(net): lease fields on share and unshare`.

### Task 2: `Share.lease` in the share table

**Files:** Modify `rust/service/src/shares.rs`.

**Interfaces — Produces:**
- `pub struct Lease { pub term: Option<String> }` (Debug, Clone, PartialEq, Default, Serialize, Deserialize; `term` skipped when None).
- `Share.lease: Option<Lease>` `#[serde(default, skip_serializing_if = "Option::is_none")]`; `Share::new` → None; `pub fn temp(&self) -> bool`.
- `Patch.lease: Option<Lease>`: Some sets it, None keeps what the share has (Ruling 5).
- `pub const TERM_MAX: usize = 200` (bytes of `Lease.term`).

- [ ] **Step 1: Failing tests:**
  - `a_lease_is_saved_and_read_back`: `share_all(&[53428], &Patch{allow:Some(vec![fp(1)]), lease:Some(Lease{term:Some("term:pty:a".into())}), ..}, &lowest)` → file text contains `"lease":{"term":"term:pty:a"}`; reload `get(53428).unwrap().lease` == same; `temp()` true; `local == Some(29000)`.
  - `sharing_again_keeps_the_lease`: after the above, `share_all(&[53428], &Patch{note:Some("x".into()),..})` → lease unchanged.
  - `let_in_keeps_the_lease`: `let_in(&[53428], &fp(2), &lowest)` → allow `[fp(1), fp(2)]`, lease unchanged.
  - existing `an_old_file_loads_and_writes_back_unchanged`: also assert text lacks `lease`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service shares::` → FAIL.
- [ ] **Step 3:** Implement; `share_all` applies `patch.lease` when Some.
- [ ] **Step 4:** Same command → PASS.
- [ ] **Step 5:** Commit `feat(service): shares carry an optional lease`.

### Task 3: Per-port idle time in `Forwards`

**Files:** Modify `rust/service/src/forward.rs` (`Forwards`, `ForwardGuard`, `serve_forward` ~189, tests ~310).

**Interfaces — Produces:**
- `Forwards::enter(&self, fp: &Fp, port: u16) -> Option<ForwardGuard<'_>>` (guard remembers `port`; drop lowers the port's count and stamps its last end).
- `Forwards::touch(&self, port: u16)` — counts as "a forward just ended" (lease made / joined).
- `Forwards::idle_at(&self, port: u16, now: Instant) -> Option<Duration>` — None while one of the port's forwards is open; else `now - (last end or touch of port, else Forwards::new time)`. `Forwards::idle(port)` = `idle_at(port, Instant::now())`.

- [ ] **Step 1: Failing test** `idle_counts_from_the_last_forward_of_the_port`: `let f = Forwards::new(); let t0 = Instant::now();` `idle_at(9, t0 + 5s) >= 5s` (from new); `let g = f.enter(&A, 9)` → `idle_at(9, …) == None` and `idle_at(10, …)` is Some; a second guard of B on 9, drop A's → still None; drop B's → `idle_at(9, Instant::now() + 7s)` in `7s..8s`; `f.touch(9)` resets it the same way. Keep the 256-per-peer test (now `enter(&A, 1)`).
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service forward::` → FAIL.
- [ ] **Step 3:** Implement (one `Mutex<HashMap<u16,(usize, Option<Instant>)>>` beside `live`, plus `born: Instant`); `serve_forward` passes `port`.
- [ ] **Step 4:** Same → PASS.
- [ ] **Step 5:** Commit `feat(service): forwards know how long a port has been idle`.

### Task 4: Sharer answers lease requests

**Files:** Modify `rust/service/src/sharing.rs` (`answer`, new `lease`/`unlease`), `rust/service/src/forward.rs` (`serve_list`, `listed`). Create `rust/testkit/tests/share_lease.rs`. Update exact `list_shares` equalities in testkit (`rg -n 'list_shares' rust/testkit/tests`, e.g. share_set.rs `shares_is_the_whole_table_and_known_is_paired_json`).

**Interfaces — Consumes:** Task 1 fields, Task 2 `Lease`/`Patch.lease`, Task 3 `touch`.
**Produces (wire):**
- `list_shares` reply: top-level `"lease": true`; a temp item adds `"lease": true`.
- `shares` (whole table) items: `"lease": true` when temp.
- `share` with `lease`: exactly one port (else `bad port`); `lease` must be an object whose optional `term` is a string ≤ `TERM_MAX` (else `bad lease`); reply `{"ok":true,"shared":[{port, proto, proto_auto, local?, warn?, "lease": <the share's lease object, {} without term> | false}]}` per Ruling 4.
- `unshare` with `lease:true`: Ruling 11, reply `{"ok":true,"was":bool}` (true when the caller was taken off).
- `pub fn lease(state: &State, port: u16, lease: Lease, proto: Option<Proto>, fp: &Fp, by: &By) -> Result<Share, String>` (returns the share as it now is; `Share.lease == None` ⇒ echo `false`); `pub fn unlease(state: &State, port: u16, fp: &Fp, by: &By) -> Result<bool, String>`.
- Log: `share` event gets `"lease": true` for temp shares (no term).

- [ ] **Step 1: Failing testkit tests** in share_lease.rs (helpers from `common::sharing`: `start_sharing`, `sharing`, `visitor`, `ask`, `forward`, `echo`; ports 5301–5320):
  - `a_lease_shares_with_the_caller_only`: b asks `{"op":"share","ports":[5301],"proto":"http","allow":["<fp 9>"],"lease":{"term":"term:pty:a"}}` → `shared[0].lease == {"term":"term:pty:a"}`, `proto == "http"`, `proto_auto == false`; shares.json item `allow == [b fp]` and has `lease`; `list_shares` from b → top `lease == true`, item `lease == true`; `shares` item `lease == true`. Log `share` line has `lease: true` and its text does not contain `term:pty:a`.
  - `a_second_visitor_joins_without_cutting_the_first`: echo port leased by b; b opens `forward` and echoes; c leases same port → `lease` echoed, allow `[b, c]`; b's open forward still echoes `b"again"`.
  - `an_open_share_is_used_as_is`: `sharing([{port:5303}])`, lease → `shared[0].lease == false`, shares.json unchanged (byte-equal before/after).
  - `an_ordinary_share_for_others_is_left_alone`: `[{port:5304, allow:[fp 7]}]` → `{"ok":false,"error":"not allowed"}`, file byte-equal.
  - `bad_leases`: `lease:5` → `bad lease`; `{"term":5}` → `bad lease`; term of 201 `a` → `bad lease`; ports `[5305,5306]` with lease → `bad port`.
  - `unlease_takes_only_the_caller_off_a_temp_share`: b and c on a temp 5307; b `unshare{lease:true}` → `was:true`, allow `[c]`; c → `was:true`, share gone; on ordinary `[{port:5308}]` → `was:false`, share still there.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-testkit --test share_lease` → FAIL.
- [ ] **Step 3:** Implement in `answer`: `Op::Share { lease: Some(v), .. }` → parse, then `lease(...)` with `peer.fp` (admit already passed); new share via `share_all` with `Patch{allow:Some(vec![fp]), proto, lease:Some(..), note:None, raw:None}`, temp existing via `shares.let_in`; `state.forwards.touch(port)` after both; `sync_own`; reply goes through `settled` like a plain share. `Op::Unshare { lease: true }` → `unlease` (guard `Share.temp()`, then `let_out`).
- [ ] **Step 4:** Same → PASS; also `nice -n 19 cargo test -p rapp-testkit --test share_set --test share_kind --test share_numbers` → PASS.
- [ ] **Step 5:** Commit `feat(service): answer lease requests on the sharer`.

### Task 5: Sharer sweeps ended and idle leases

**Files:** Modify `rust/service/src/sharing.rs`, `rust/service/src/lib.rs` (`spawn_forward_sums` ~766).

**Interfaces — Produces:**
- `pub const LEASE_IDLE: Duration = Duration::from_secs(2 * 60 * 60)`.
- `pub fn over(shares: &[Share], live: Option<&[String]>, idle: &dyn Fn(u16) -> Option<Duration>) -> Vec<(u16, &'static str)>` — temp shares only; `"ended"` when `live` is Some and lacks `lease.term`; else `"idle"` when `idle(port) >= LEASE_IDLE`.
- `async fn live_terms(state: &State) -> Option<Vec<String>>` (Ruling 7).
- `pub async fn sweep(state: &State)` — skips the scan when no temp share has a term; each over one → `unshare(state, &json!(port), &By::Local)` and log `lease_end {port, why}`. Called after `forward_log.flush()` on each tick and at the start of `table`.

- [ ] **Step 1: Failing unit test** `leases_end_with_their_term_or_after_two_idle_hours` (sharing.rs tests), shares: A temp term `term:pty:a` port 1; B temp no term port 2; C ordinary port 3; idle fn: 1→1 s, 2→`LEASE_IDLE`, 3→10 h:
  - `over(&s, Some(&["term:pty:b".into()]), &idle)` == `[(1,"ended"),(2,"idle")]`.
  - `over(&s, None, &idle)` == `[(2,"idle")]`.
  - `live` contains `term:pty:a`, idle 2 → `LEASE_IDLE - 1s` → `[]`; idle 2 → None (forward open) → `[]`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service sharing::` → FAIL.
- [ ] **Step 3:** Implement `over`, `live_terms`, `sweep`; hook both call sites.
- [ ] **Step 4:** Same → PASS; `nice -n 19 cargo test -p rapp-testkit --test share_lease --test share_set` → PASS.
- [ ] **Step 5:** Commit `feat(service): temporary shares end with their terminal or after 2 idle hours`.

### Task 6: Lease maps and the asking side in `rapp-ports`

**Files:** Modify `rust/ports/src/maps.rs`, `rust/ports/src/ask.rs`, `rust/ports/src/carry.rs`, `rust/ports/src/lib.rs` (exports).

**Interfaces — Produces:**
- `Maps` gains in-memory `leases: Mutex<HashSet<(String, u16)>>`; `pub fn set_lease(&self, id: &str, port: u16, on: bool)`; `pub fn set_leases(&self, id: &str, ports: &[u16])` (replaces that device's marks); `pub fn is_lease(&self, id: &str, port: u16) -> bool`. `keep`/`keep_devices` drop marks of maps they drop. `save` leaves marked maps out.
- `place` for a marked (id, port), before the usual rules: (a) the map exists and listens → keep its port, whatever it is; (b) else `port` itself when it is not in `mine`, no other map has it, and `listen(port)` succeeds — may be outside the range; `wanted` stored as `honoured(wanted)`; (c) else the usual rules. `honoured` itself unchanged.
- carry.rs: `pub fn leased(items: &[Value]) -> Vec<u16>` — ports of items with `"lease": true`.
- ask.rs: `pub struct Leased { pub port: u16, pub number: Option<u16>, pub temp: bool }`; `pub fn capable(reply: &Value) -> bool` (`reply["lease"] == true`); `pub fn echoed(entry: &Value) -> Option<bool>` (object → Some(true), `false` → Some(false), missing/other → None);
  `pub async fn lease(way: &Way<'_>, id: &str, port: u16, proto: &str, term: Option<&str>) -> Result<Leased, PipeErr>` — Rulings 1–2: `ListShares` → not `capable` ⇒ `Old`; port listed ⇒ `Leased{number: number(item), temp: item.lease==true}`; else `Op::Share{ports:[port], proto:Some(proto), lease:Some({"term"?}), note:None, allow:Null}`; refusal ⇒ `reply_err`; `echoed` None ⇒ send `Op::Unshare{port, lease:true}` (result ignored) and `Old`.
  `pub async fn unlease(way: &Way<'_>, id: &str, port: u16) -> Result<bool, PipeErr>`.
- `pub async fn place_lease<F>(maps: &Maps, id: &str, leased: &Leased, avoid: &[u16], mine: &[u16], serve: &F) -> Option<u16>` (carry.rs): `set_lease(id, port, leased.temp)` then `ensure_all(maps, id, &[(port, number)], …)`.

- [ ] **Step 1: Failing unit tests** (maps.rs tests, range `(29760, 10)`, lease port `29795`, `quiet()` serve):
  - `a_lease_map_takes_the_same_number_and_is_not_saved`: `set_lease("1",29795,true); ensure("1",29795,Some(29761),&[],&[],&s)` == `Some(29795)`; `connects(29795)`; `maps.json` has no item with port 29795 (absent or empty); an ordinary map ensured after is saved.
  - `a_lease_map_falls_back_when_its_number_is_taken`: a std listener on 29796; lease ensure `wanted Some(29762)` → `Some(29762)`.
  - `a_lease_map_stays_where_it_was_placed`: after fallback, drop the blocker, ensure again → still `Some(29762)`.
  - `a_lease_number_this_device_shares_is_not_taken`: `mine=[29797]`, lease port 29797 → a range number.
  - `keep_drops_lease_marks`: `keep("1", &[])` → `!is_lease("1",29795)`, 29795 closed (`until`).
  - ask.rs: `capable_and_echoed`: `capable(&json!({"ok":true,"lease":true,"shares":[]}))`; `!capable(&json!({"ok":true,"shares":[]}))`; `echoed(&json!({"port":1,"lease":{}}))==Some(true)`; `…"lease":false…==Some(false)`; `echoed(&json!({"port":1}))==None`.
  - carry.rs: `leased_ports`: `leased(&[json!({"port":1,"lease":true}), json!({"port":2})]) == [1]`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-ports` → FAIL.
- [ ] **Step 3:** Implement (`lease`/`unlease` are tested end to end in Tasks 7–8).
- [ ] **Step 4:** Same → PASS.
- [ ] **Step 5:** Commit `feat(ports): lease maps on the same number, not saved`.

### Task 7: Desktop service: IPC `lease`/`unlease` and lease-aware refreshes

**Files:** Modify `rust/service/src/pipe.rs`, `rust/service/src/share_cmds.rs`, `rust/service/src/ipc.rs` (dispatch ~175, `reached` ~800), `rust/service/src/maps.rs`. Tests in `rust/testkit/tests/share_lease.rs`.

**Interfaces — Consumes:** Task 6. **Produces:**
- `pipe::lease(state, name, port, proto, term) -> Result<Leased, PipeErr>`, `pipe::unlease(state, name, port) -> Result<bool, PipeErr>` (Way built as in `pipe::ask`).
- `maps::place_lease(state, id, &Leased) -> Option<u16>` (avoid/mine as `maps::ensure_all`).
- IPC `{"cmd":"lease","to","port","proto":"http"|"https","term"?}` → `{"ok":true,"port","local","temp"}`; errors: `bad port`, `bad proto`, `unknown name`, the `PipeErr::as_str` (`old version`, `offline`, `not supported`, `policy`, `not allowed`, `limit`, …), `no local port`; whole ask bounded by `HOSTS_WAIT` (→ `offline`). `to` = this device → Ruling 14.
- IPC `{"cmd":"unlease","to","port"}` → `{"ok":true,"was"}`; also drops the local map (`set_lease(..,false)` + remove that map).
- `reached` (ipc.rs) and `shares` with `to` (share_cmds.rs) call `state.maps.set_leases(id, &leased(items))` before `ensure_all`; for an item with `lease: true` pass `wanted = None` to `told` and add `"lease": true` to the row.

- [ ] **Step 1: Failing testkit tests** (`a_and_b_key` pattern, b range (29400,10)):
  - `b_leases_on_the_same_number`: nothing on 5311; `b_ipc({cmd:lease,to:a.id,port:5311,proto:http,term:"term:pty:a"})` == `{"ok":true,"port":5311,"local":5311,"temp":true}`; a's shares.json allow == [b fp]; b's maps.json has no port 5311; `b_ipc({cmd:hosts})` row for 5311 has `local 5311`, `lease true`, no `wanted`.
  - `a_taken_number_falls_back_to_the_range`: echo port E (listening on this machine) → `local` in `29400..29410`, `temp true`; bytes through `local` echo.
  - `a_port_already_offered_is_used_without_sharing`: a shares 5312 for everyone → `temp false`; a's shares.json byte-equal before/after.
  - `b_unleases`: after the first test, `{cmd:unlease,to:a.id,port:5311}` → `{"ok":true,"was":true}`; a no longer has 5311; 5311 no longer accepts on b (`until`).
  - `lease_to_this_device_is_a_no_op` → `{"ok":true,"port":5313,"local":5313,"temp":false}`, no shares.json written. `bad proto` for `proto:"ssh"`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-testkit --test share_lease` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same → PASS; `nice -n 19 cargo test -p rapp-service` → PASS.
- [ ] **Step 5:** Commit `feat(service): lease a port of another device from the local IPC`.

### Task 8: Hub `lease`/`unlease` (iOS, Android)

**Files:** Modify `rust/hub/src/ports.rs`, `rust/hub/src/lib.rs` (dispatch ~600). Tests in `rust/testkit/tests/hub_ports.rs`. No change in `rust/hub-ffi`, `rust/android-ffi` (Ruling 9).

**Interfaces — Consumes:** Task 6. **Produces:**
- `HubPorts::lease(self: &Arc<Self>, id: &str, port: u16, proto: &str, term: Option<&str>) -> Result<(u16, bool), PipeErr>` (local here, temp) — Way as in `HubPorts::open`; refused while quiet (`in the background`); avoid = all `seen` numbers, mine `[]`; `None` local → `PipeErr::Other("no local port")`. `HubPorts::unlease(&self, id, port) -> Result<bool, PipeErr>`.
- `ask_all` calls `self.maps.set_leases(&id, &rapp_ports::leased(&items))` before `ensure_all`.
- Hub commands: `{"cmd":"lease","id","port","proto","term"?}` → event `{"event":"lease","id","port","local","temp"}` then `ports.tell(hub)` (the `ports` event at once, no 60 s wait); `{"cmd":"unlease","id","port"}` → `{"event":"unlease","id","port","was"}`. Errors `bail!("{}", e.as_str())`; no map ports (desktop hub) → `bail!("no ports")`.

- [ ] **Step 1: Failing testkit tests** (`a_sharing_echo`, `hub_home_knowing`, `Hub::start_with_ports`):
  - `a_hub_leases_on_the_same_number_at_once`: a has no share; nothing on 5321; send lease → event `{"event":"lease","id":a.id,"port":5321,"local":5321,"temp":true}`; a `ports` event follows within 2 s containing `{"id":a.id,"port":5321,"local":5321}`; hub `maps.json` has no 5321.
  - `a_hub_lease_of_a_listening_port_falls_back_and_carries`: echo port (taken here) → `local` in the hub range; `through(local, b"hi") == b"hi"`.
  - `a_desktop_hub_cannot_lease`: `Hub::start` → error carrying `no ports`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-testkit --test hub_ports` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same → PASS; `nice -n 19 cargo test -p rapp-hub` → PASS.
- [ ] **Step 5:** Commit `feat(hub): lease a port of another device and map it at once`.

### Task 9: 「临时」 in the share panel and `rapp share`

**Files:** Modify `rust/service/src/share_cmds.rs` (local `shares` row), `rust/cli/src/say.rs` (`table`), `gui/lib/shares.dart`, `gui/lib/ui/shares_section.dart`; tests `gui/test/shares_test.dart`, `gui/test/ui/shares_section_test.dart`.

**Produces:** local IPC `shares` row `"lease": true` for temp; `say::table` port cell `"{port} 临时"`; Dart `ShareRow.temp` (`m['lease'] == true`); the panel row shows `Text('临时', key: Key('share-temp-$port'))` in `t.muted` after the port; 停 unchanged.

- [ ] **Step 1: Failing tests:** say.rs `table_marks_temporary_shares` (row `{"port":53428,"addr":"http://localhost:28005","listening":true,"lease":true}` → its line starts `53428 临时`); shares_test.dart `'lease makes a row temporary'` (true / absent → false); shares_section_test.dart `'a temporary share says 临时'` (key `share-temp-53428` with text 临时; an ordinary row has none).
- [ ] **Step 2:** `cd rust && nice -n 19 cargo test -p rapp-cli say::`; `cd gui && nice -n 19 flutter test test/shares_test.dart test/ui/shares_section_test.dart` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same → PASS; `nice -n 19 cargo clippy --workspace -- -D warnings` clean.
- [ ] **Step 5:** Commit `feat: 临时 marks temporary shares in the panel and rapp share`.

### Task 10: App-side lease helpers (before feat/web-browser)

**Files:** Create `gui/lib/term/lease.dart`, `gui/test/term/lease_test.dart`. Modify `gui/lib/service_client.dart`, `gui/lib/hub_client.dart`, `gui/lib/term/open_file.dart` (FileOpener field only), `gui/lib/ui/main_state.dart` (pass `term`).

**Produces:**
- `class LoopbackLink { final Uri uri; final int port; final String proto; }`; `LoopbackLink? loopbackOf(String url)` — http/https only; host via `InternetAddress.tryParse(host)` (`isLoopback`, or `== InternetAddress.anyIPv4/anyIPv6`) or `localhost`/`*.localhost` (any case); no IP lists.
- `String rewritten(LoopbackLink l, int local)` (Ruling 13).
- `abstract class LeaseApi { Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term}); }`; `ServiceLeases(ServiceMonitor)` (IPC `lease`, `to`) in service_client.dart; `HubLeases(HubClient)` (`_request({'cmd':'lease','id':…}, 'lease')`) in hub_client.dart; `LeaseApi? leaseApiFor({HubClient? hub, ServiceMonitor? monitor})` chosen like `filesApiFor`.
- `String leaseWords(String why, String deviceName)`: `old version`/`unknown op`/`unknown cmd` → `对方版本太旧`; `not supported`/`policy` → `'$deviceName 没允许这台设备分享端口'`; `not allowed` → `这个端口已经分享了，但没给这台设备`; `offline` → `连不上对方`; `limit` → `对方分享的端口已经满了`; else `没有借到端口`.
- `Future<({String? url, String? notice})> leaseLink(LeaseApi api, {required String url, required String device, required String deviceName, String? term})` — not loopback → `(url, null)`, api not called; ok → rewritten url, notice `'已临时分享 $port → $local'` only when they differ; error → `(null, leaseWords(..))`. Never logs the url.
- `FileOpener.term` (`String?`): `r.app` / `term` in main_state when `isPtyTerm`.

- [ ] **Step 1: Failing tests** (lease_test.dart):
  - loopback: `http://localhost:53428/?key=abc` (53428, http), `http://127.1.2.3:9`, `http://[::1]:8080`, `http://0.0.0.0:8080`, `https://app.LOCALHOST:3000`, `http://localhost` (80), `https://localhost` (443); not: `http://192.168.1.5:3000`, `http://localhost.example.com`, `ws://localhost:1`, `file:///x`, `not a url`.
  - rewrite: `http://localhost:53428/a?key=abc#x` @28005 → `http://localhost:28005/a?key=abc#x`; @53428 → unchanged; `http://0.0.0.0:8080/` @8080 → `http://localhost:8080/`; `http://[::1]:8080/` @28001 → `http://[::1]:28001/`.
  - `leaseLink` (fake api): 28005 → rewritten + `已临时分享 53428 → 28005`; 53428 → same url, no notice; throws `ServiceException('old version')` → url null, `对方版本太旧`; `not supported` with `mini` → `mini 没允许这台设备分享端口`; non-loopback → fake not called.
  - `'the lease api never sees the url'`: the fake records its arguments; none contains `key=` or `abc`; `term` passes through.
- [ ] **Step 2:** `cd gui && nice -n 19 flutter test test/term/lease_test.dart` → FAIL.
- [ ] **Step 3:** Implement. `openTarget` behaviour unchanged.
- [ ] **Step 4:** Same → PASS; `nice -n 19 flutter analyze` clean.
- [ ] **Step 5:** Commit `feat(app): lease helpers for links to another device's localhost`.

### Task 11: Tapped loopback link → lease → `openLink` (after feat/web-browser)

**Precondition:** starts only after the controller has merged feat/web-browser into main and main into this branch (`git log --oneline | rg web-browser` shows the merge; `rg -n 'openLink' gui/lib` finds it). Until then the transitional notice stays.

**Files:** Modify the file defining `openLink(context, url, {device})` (find via `rg -n 'Future<void> openLink|void openLink' gui/lib`) and the transitional notice (`rg -n '这个地址在' gui/lib`); `gui/lib/term/open_file.dart` (`openTarget` `UrlTarget` case). Test next to openLink's existing tests.

**Interfaces — Consumes:** Task 10 `leaseLink`, `LeaseApi`, `FileOpener.term`; feat/web-browser `openLink`. **Produces:** `openLink(context, url, {String? device, String? term})` (adds `term`).

- [ ] **Step 1: Failing widget tests** (fake `LeaseApi` injected the way openLink gets its other dependencies):
  - `'a localhost link from another device is leased and opened'`: device ≠ this device, url `http://localhost:53428/?key=abc`, fake → local 53428 → the browser opens exactly that url; no notice.
  - `'a rewritten link says so'`: fake → 28005 → opens `http://localhost:28005/?key=abc`; shows `已临时分享 53428 → 28005`.
  - `'a refused lease opens nothing and says why'`: `old version` → nothing opened; `对方版本太旧` shown.
  - `'a link in a session on this device opens as is'`: fake not called.
  - `'the transitional notice is gone'`: `find.textContaining('这里打不开')` finds nothing.
- [ ] **Step 2:** `cd gui && nice -n 19 flutter test <that test file>` → FAIL.
- [ ] **Step 3:** Replace the transitional notice with `leaseLink` (device ≠ `data.deviceId()`; deviceName as the notice used); `openTarget` `UrlTarget` → `openLink(context, url, device: opener?.device, term: opener?.term)`. Phone/tablet stay in the built-in browser (spec §8.1).
- [ ] **Step 4:** Same → PASS; `nice -n 19 flutter analyze && nice -n 19 flutter test` → PASS.
- [ ] **Step 5:** Commit `feat(app): 点别的设备上的 localhost 链接先临时借端口`.

### Task 12: `tasks/todo.md` — 临时借端口

**Files:** Modify `tasks/todo.md` (append a section; no other edits).

- [ ] **Step 1:** Add `## 临时借端口` with one line on what merged (commit of Task 11) and these real-device checks (each `- [ ]`):
  1. Mac 终端里起 `python3 -m http.server 53428`；iPhone Duo 上点 `http://localhost:53428/` → 内置浏览器里打开，网址不变；Mac 的分享面板出现 53428「临时」。
  2. 带 `?key=` 的链接（如 Jupyter）：手机上能登进去；Mac 和手机的日志里搜不到 key。
  3. Mac 自己也占着 53428 时，从另一台电脑点：换成 28xxx，提示「已临时分享 53428 → 28xxx」，页面能开。
  4. 第二台设备点同一个链接：两台都能用，第一台的页面不断。
  5. 关掉那个终端：10 分钟内分享消失；不关、不访问：2 小时后消失；面板上点「停」立刻消失。
  6. 那个端口已经普通分享给所有设备：点链接直接用，面板上不出现「临时」。只给别的设备时：提示「这个端口已经分享了，但没给这台设备」。
  7. 对方不是用钥匙信任的：提示「〈设备名〉没允许这台设备分享端口」。对方是老版本：提示「对方版本太旧」，对方的分享表不变。
  8. 安卓平板同第 1 条；手机/平板切到后台再回来，页面还能继续用。
  9. 会话在本机时点 localhost 链接：照原样打开，不借。
  10. Windows 被分享方（门禁过后）：第 1、5 条。
- [ ] **Step 2:** Commit `docs(todo): 临时借端口的真机检查`.
