# Task 4 report — service requests host_get / host_set / host_init (+ hub)

Commit: 0eab7d1d feat(host): 服务加 host_get / host_set / host_init，别的设备也能设置和上岗

## What was implemented

- **rust/net/src/msg.rs**: `Op::HostGet`, `Op::HostSet { rev, set, call, avatar, install }` (all optional; all-None = `{"op":"host_set"}`), `Op::HostInit { dir, harness, name, since, call?, avatar? }`.
- **rust/service/src/host/settings.rs** (new):
  - Directory = Host component's configured `dir`, else `<data root>/agent/<device id>` (works with the component off); none → `no host dir`.
  - `host_get` → `{"ok":true,"dir","config"|null,"rev"|null,"harnesses"}`; harnesses found with the existing `ai_usage::config::on_path`.
  - `host_set`: avatar (base64 → `edit::save_avatar`, sets `set.profile.avatar`, taking the current profile when `set` has none) → `set` via `edit::set` (needs `rev`; `stale` reply carries `rev` + `config`) and/or `call` via `edit::set_call` → `install` via `install::install`. Reply `{"ok":true,"rev"}`. Logged as `host_set` with `keys` and `result` (ok/stale/failed), never values.
  - `host_init`: steps `dir` (all input checked first: harness, absolute dir, name ≤40, profile via `Profile::parse` incl. since ≤ today, avatar base64; then create_dir_all), `config` (no file → `round::init` with the terminals from `term_rows`, then profile call/avatar + `refresh_rules` so it wakes nobody; file with a profile → note 「已有档案，没改」; file without → profile written), `docs` (`scaffold` + `round::refresh_rules` for the new docs), `skills` (`install::install`), `component` (`state.components.set("host", on, {dir, start:[harness], name, patrol:true} + existing say, rev)`). Stops at the first failed step. Logged as `host_init` with ok + failed step name.
  - Greet file `.rapp-host/greet` is written at the end of the `config` step (that is where the effective `profile.call` is known), text 「你刚上岗。读 MISSION.md、CORE.md、SOUL.md，然后用你自己的口吻跟<称呼或东家>打个招呼，一两句就好」.
  - Peer requests: `admit` (key-trusted only), refusal logged `host_get_refused` / `host_set_refused` / `host_init_refused`. File work runs via `off_thread_for(READ_WAIT, …)` (one call per step), `SLOW` on timeout.
- **service/peer.rs**: dispatch; new `read_request` reads the request line up to `PROFILE_LINE` and refuses anything longer than `MAX_LINE` unless it is `host_set`/`host_init`. Used by `serve_request` (direct + channel substreams) and `relay_link::serve_relayed`.
- **service/ipc.rs**: `host_get|host_set|host_init` (fields as in the request), with `device` → `host_settings_at` via `at_device` (like `host_profile_at`, adds `device`/`device_name`). New events added to `in_history` (访问记录).
- **service/host/component.rs**: `told(state, wait)` lifted from the patrol (patrol now calls it); `term_rows(state) -> Vec<rapp_patrol::terms::Row>` (5 s wait, empty when rapp-term is off). Greet: `greet_due` flag per run; when `mem.present() == Some(true)` and not held back by the allow-all check, reads the file off-thread, sends it with `reply` at the Host terminal's status seq (`plan::greet_to`: the one named terminal, status not `blocked`), records it with `mem.pushed`, deletes the file only after an Ok send. No file → done for this run.
- **service/host/plan.rs**: `greet_to`.
- **rust/patrol/src/edit.rs** (Task 3 file): edits now `lock_wait(3 s)` instead of `lock()`. Found by the e2e test: with the component on, its books/patrol hold the lock and `host_set` failed with 「另一轮巡检正在跑」.
- **rust/hub/src/host_settings.rs** (new) + lib.rs: `{"cmd":"host_get"|"host_set"|"host_init","id",…}` → event of the same name with `id`, `ok` removed (as `host_profile`); failure words reuse `host_profile::failure` (made `pub(crate)`). A refused reply that is really an answer (`error == "stale"`, or has `steps`) is passed on as the event instead of an error.

## Tests

- net: `host_get_roundtrip`, `host_set_roundtrip`, `host_init_roundtrip`.
- settings.rs: `get_without_config`, `set_then_get_rev_matches`, `set_stale_reply`, `set_avatar_call_and_install`, `init_never_overwrites`, `init_fresh_dir` (also checks no rule change pending after init), `init_bad_harness` (+ relative dir, future since), `ipc_commands_are_the_requests`.
- plan.rs: `the_greeting_goes_to_the_one_host_not_at_a_question`. peer.rs: `only_the_host_settings_carry_an_avatar`.
- hub: `failures_in_the_words_of_the_gui`, `the_fields_go_along_and_the_reply_is_an_event`.
- testkit components.rs: `host_settings_take_a_trusted_device_and_put_a_host_to_work` (password-auth device refused for all three + refused events logged; IPC host_get empty → host_init into the default dir → steps, component on with expected config on macOS/Windows → host_get profile → host_set → rev matches → same again stale; host_set log has keys only).
- testkit host_component.rs: `greet_sent_once_when_present` (real rapp-term pty).

### TDD evidence
- RED (settings): core fns stubbed with `todo!("red")`; `nice -n 19 cargo test -p rapp-service --lib host::settings` → 7 failed (panicked at the stubs), 1 passed (op_of). Expected: no implementation.
- GREEN: same command after implementation → first run found a real bug (init_fresh_dir: profile write after round::init left 「rapp-host.json 被改了」 pending) → fixed with refresh_rules → `host::` 81 passed.
- RED (component): greet call disabled → `cargo test -p rapp-testkit --test host_component greet_sent_once_when_present` FAILED (「never: the greeting」); restored → ok (14.7 s).
- e2e first run failed with 「另一轮巡检正在跑」 → edit.rs lock_wait fix → passes.
- msg round-trip tests were written together with the variants (no separate RED run).

### Gate (all with nice -n 19, PATH=$HOME/.cargo/bin)
- `cargo test -p rapp-net -p rapp-service -p rapp-hub -p rapp-patrol` → all ok (service lib 624 passed, 1 ignored; net 151; patrol 84; hub 89).
- `cargo test -p rapp-testkit --test components --test host_component` → 11 passed, 26 passed.
- `cargo clippy -p rapp-net -p rapp-service -p rapp-hub -p rapp-patrol -p rapp-testkit --all-targets -- -D warnings` → clean. `cargo check --workspace --all-targets` → clean.

## Files
- new: rust/service/src/host/settings.rs, rust/hub/src/host_settings.rs
- changed: rust/net/src/msg.rs, rust/service/src/{peer.rs, ipc.rs, relay_link.rs}, rust/service/src/host/{mod.rs, serve.rs, component.rs, plan.rs}, rust/hub/src/{lib.rs, host_profile.rs}, rust/patrol/src/edit.rs, rust/testkit/tests/{components.rs, host_component.rs}

## Deviations / concerns
1. `term_rows` returns `Vec<rapp_patrol::terms::Row>` (what `round::init` takes), lifted from the patrol's `told` request, not from `Host::terms` (that one asks rapp-term for the Host's own terminals only, as `plan::TermRow`).
2. The greet file is written in the `config` step (not the component step) so it uses the profile's effective call and is covered by the unit tests. It is written on every host_init, also for an existing Host whose profile was kept. Greeting text has no spaces around the 称呼 (「跟峻哥打个招呼」).
3. Terminal `name` in the component config = the Host's name when it is a valid terminal name (`session_name`), else the existing config's name / default.
4. edit.rs (Task 3) changed from `lock()` to `lock_wait(3 s)`.
5. `read_request` reads up to 1 MiB before it knows the op, also for a guest; other ops are still refused above 64 KiB (memory per stream bounded at 1 MiB).
6. IPC with `device` uses `at_device`'s 6 s wait (HOSTS_WAIT), same as host_profile_at; a slow remote host_init via CLI could answer `offline` while it still finishes. The hub path has the usual 20 s.
7. host_init on a non-macOS/Windows device stops at the `component` step with `unsupported` (files are done).

## Fix report (review findings 1, 2)

Changes: patrol/edit.rs gains `avatar_name(bytes)` (checks size and format, writes nothing); `save_avatar` uses it. service/host/settings.rs `set_at` now checks the avatar, sets `profile.avatar` and runs `edit::set` (rev, keys, whole-result validation) first, and saves the picture only after that succeeds. A stale or bad `host_set` with an avatar leaves rapp-host.json and both avatar files as they were.
Tests: `set_stale_or_bad_with_avatar_writes_nothing` (stale / bad key / invalid result, old avatar.jpg kept, no avatar.png); `peer::read_request_tests::an_avatar_sized_host_set_is_accepted` (~700 KB host_set line read whole and parsed as Op::HostSet; no peer-level harness exists in testkit, so done at the service reader).
RED: with the old order (save_avatar first) temporarily restored, the new settings test panicked at settings.rs:510 (FAILED, 1 failed). The test was written after the fix and then checked against the old order. GREEN: after restoring, rapp-service 627 passed, rapp-patrol 89 passed, rapp-testkit components 11 passed and host_component 26 passed; clippy -D warnings on rapp-service and rapp-patrol clean.
Commands: nice -n 19 cargo test -p rapp-service -p rapp-patrol; cargo test -p rapp-testkit --test components --test host_component; cargo clippy -p rapp-service -p rapp-patrol --all-targets -- -D warnings.
