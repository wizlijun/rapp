# Host 设置页、上岗引导、「超过 5 个终端」提醒 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the Host its own settings page (identity band + tabs + flat 5-step sliders), a 3-step 上岗 flow, and a 「需要你」 reminder when one device has 6+ working text terminals — editable from any key-trusted device.

**Architecture:** Three new service requests on the Host's device (`host_get` / `host_set` / `host_init`) follow the existing `host_profile` chain exactly (`msg.rs` Op → `peer.rs` → `ipc.rs` local + `_at` device → hub command → Dart clients → `MainState`). The file work lives in `rapp-patrol` (pure, testable); the service only wires it. The GUI keeps a draft model (`host_settings_model.dart`) that writes two parts: component settings via the existing `set_component`, `rapp-host.json` via `host_set`.

**Tech Stack:** Rust (rapp-patrol, rapp-service, rapp-net, rapp-hub), Flutter/Dart (gui/).

**Spec:** `docs/superpowers/specs/2026-12-10-rapp-host-settings-design.md` (第一版, commit 62c62815). Mocks: `docs/superpowers/specs/2026-12-10-rapp-host-settings-mocks/`. Task 1 also implements §4.1 and part of §4.2/§4.4 of `docs/superpowers/specs/2026-12-10-rapp-host-english-names-design.md` (spec §9b). Names: `docs/superpowers/specs/2026-12-10-rapp-host-glossary.md`.

**Throwaway reference:** the mock widget `.worktrees/spike-host-settings/gui/lib/ui/host_settings_mock.dart` (branch `spike/host-settings-mock`, never merged) draws the approved look. Copy layout numbers from it; do not import it.

## Global Constraints

- Builds and tests run with `nice -n 19`, at most 1–2 at a time. Flutter is `/Users/bruce/development/flutter/bin/flutter` (not on PATH). No Android builds, no emulators.
- Work in a worktree under `.worktrees/` on branch `feat/host-settings`. Never bump versions, tag, push or deploy. Finish = merge to local main with `merge: Host 设置页、上岗引导、超过 5 个终端提醒（feat/host-settings）`.
- No `cfg(windows)` code. Paths via `Path`. Directory comparisons ignore a trailing separator.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Gate before each task's commit: `cargo test -p <crates touched>` + `cargo clippy -p <crates> -- -D warnings`; Dart: `flutter analyze` + the touched tests. Final task runs the full `cargo test --workspace --no-fail-fast` and `flutter test`.
- New Host file names (spec ①): `MISSION.md CORE.md SOUL.md PATROL.md ASK.md STATUS.md LESSONS.md RECORD.md`, dirs `crew/ lab/ log/`; log `log/patrol.md`.
- Default `watch` (exact order): `PATROL.md, MISSION.md, CORE.md, SOUL.md, CLAUDE.md, AGENTS.md, .claude/settings.json, .claude/skills, rapp-host.json`.
- `profile.call`: text, at most 20 chars, no control characters; Host never writes it.
- UI words are Chinese only (glossary 中文 column); messages to the Host use file names.
- Type scale (spec §3.4): every readable line = theme text size (`Theme.of(context).textTheme.bodyLarge`, 15 on iPad); exceptions only: name 22, big numbers 40 (mono), English tags 12 (mono, letterSpacing ≈1.3–1.6).
- Slider (spec §3.4): track 8, knob ring Ø28 stroke 5, notch radius 4.5, row 48 tall, label column 140, word column 110, whole row hit-testable, snaps to 5 stops; **left = cautious, right = active** for every slider; no 保守/主动 legend.
- Rows: switch rows 52, list rows 56. Identity band 132 tall in landscape; ring avatar box 128 with avatar 78. Portrait/landscape split at width 1000.
- Colours only from `RappTokens` (`t.on` for the slider, `t.accent` for 写入, `t.warn` for 待定 > 0).

## Review Focus

1. **A hand-edited `rapp-host.json` with keys/formatting the page does not know** → `host_set` keeps every untouched top-level key, its position and its text; only the sent keys change. (Task 3 test `set_keeps_other_keys_and_order`.)
2. **A value off the 5 stops** (`every_minutes: 20`, `blocked_rounds: 4`) → knob at nearest stop, word shows real value + 「（自定）」, and writing other fields leaves it unchanged. (Task 6 test `off_stop_value_survives_untouched`.)
3. **Two devices write in turn** → the second gets `stale`, the page swaps in the fresh base and re-applies its own edits; nothing silently overwritten. (Task 3 `stale_rev_refused`, Task 6 `stale_rebases_draft`.)
4. **上岗 in a directory that already is a Host dir** (old Chinese names, existing profile) → no file overwritten; profile untouched and reported 「已有档案，没改」; config keeps old names that exist. (Task 1 `init_keeps_old_names`, Task 4 `init_never_overwrites`.)
5. **Terminal count hovering 5↔6, or terminals that print without working (`tail -f`)** → no flicker (1-minute hold), and only `ps.state == 'working'` counts. (Task 9 tests.)

---

### Task 1: New Host file names + old-name fallback (spec ① §4.1, §4.2 without the reminder, §4.4 first bullet)

**Files:**
- Create: `rust/patrol/src/names.rs`
- Modify: `rust/patrol/src/config.rs` (defaults, `file`), `rust/patrol/src/sent.rs` (`OLD_FILES`), `rust/patrol/src/round.rs` (wake wording, `init`), `rust/patrol/src/lib.rs`, `rust/cli/src/host.rs` + `rust/cli/src/args.rs` (output words), `integrations/host/rapp-host-patrol.md`, `integrations/host/rapp-host-dispatch.md`
- Test: in-file `#[cfg(test)]` of each

**Interfaces:**
- Produces: `names::DOCS: [(&str /*new*/, &str /*old*/); 8]` in spec ① §2 order (MISSION/角色说明 … RECORD/责任账); `names::LOG: (&str, &str) = ("log/patrol.md", "实验/巡检日志.md")`; `names::old_of(new: &str) -> Option<&'static str>`.
- Produces: `Config::file(&self, dir, name)` unchanged signature, new behaviour: when `name` is the **default** (`Config::default()`'s value) and that file is absent while `names::old_of` exists in `dir`, return the old path. Explicitly written names are used as written. Same fallback for each default `watch` entry via `Config::watch_paths(&self, dir) -> Vec<String>` (callers of `cfg.watch` in `rules::marks` use it).

- [ ] **Step 1: Failing tests** in `config.rs`:
  - `defaults_are_english`: `Config::default().files` == `ASK.md`/`STATUS.md`/`log/patrol.md`; `watch` equals the Global Constraints list.
  - `default_falls_back_to_old_file`: temp dir with only `等你定.md` → `cfg.file(dir, &cfg.files.decide)` ends with `等你定.md`; add `ASK.md` → ends with `ASK.md`.
  - `written_name_is_used_as_written`: config with `"files": {"decide": "等你定.md"}` and both files present → `等你定.md`.
  - in `round.rs` `init_keeps_old_names`: dir with `等你定.md` and `巡检清单.md`, no config → after `init` the written `rapp-host.json` has `files.decide == "等你定.md"`, `watch` contains `巡检清单.md` instead of `PATROL.md`, other defaults English.
  - `wake_words_use_the_file_in_use`: answered item reason reads `ASK.md 第 1 条有了答复：` with the English default and `等你定.md 第 1 条有了答复：` when the old file is in use.
  - in `sent.rs`: `OLD_FILES` == `["lab/sent.md", "实验/已发.md", "已发.md"]`.
- [ ] **Step 2:** Run `cd rust && nice -n 19 cargo test -p rapp-patrol` → the new tests fail.
- [ ] **Step 3:** Implement. Existing tests that assert Chinese defaults are updated to the English ones (not deleted). Wake/log wording per spec ① §4.4 first bullet: 「<file> 第 N 条有了答复」「<file> 没有待定的事」「Host 的规则文件被改了：<file> 被改了」, `<file>` = the name actually in use. CLI words per §4.4: 「待定（ASK.md）」「现状（STATUS.md）」. Skill docs: every old name → new name, 「派活」→「派船员（crew/）」; add the line 「Host 不运行 rapp host rename，提给东家」 only if the skill mentions renaming (it does not yet: skip). No reminder to run `rapp host rename` (that command is not in this plan).
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-patrol -p rapp-cli && nice -n 19 cargo clippy -p rapp-patrol -p rapp-cli -- -D warnings` → pass.
- [ ] **Step 5:** Commit `feat(host): 默认用英文文件名，旧中文名照常读`.

### Task 2: `profile.call` + scaffold docs

**Files:**
- Create: `rust/patrol/src/scaffold.rs`, `integrations/host/docs/{MISSION,CORE,SOUL,PATROL,ASK,STATUS,LESSONS,RECORD}.md` (templates)
- Modify: `rust/patrol/src/profile.rs`, `rust/patrol/src/summary.rs`, `rust/cli/src/host.rs` (profile text), `integrations/host/rapp-host-patrol.md`, `rust/patrol/src/lib.rs`

**Interfaces:**
- Consumes: `names::DOCS` (Task 1).
- Produces: `Profile.call: Option<String>`, `profile::CALL_MAX: usize = 20`; `summary::build` output gains `"call": <string|null>` at top level; `scaffold::scaffold(dir: &Path) -> Result<Vec<PathBuf>, String>` (files written).

- [ ] **Step 1: Failing tests:**
  - `profile.rs` `call_parsed_and_limited`: `{"call":"峻哥"}` → `Some("峻哥")`; 21 chars → Err containing `profile.call 最多 20 个字`; `"a\nb"` → Err.
  - `summary.rs` `summary_has_call`: config with call → `v["call"] == "峻哥"`; without → `null`.
  - `scaffold.rs` `scaffold_writes_missing_only`: empty dir → 8 files with new names, each non-empty and starting with `# `; dir with `脾气.md` and `CORE.md` (custom text) → `SOUL.md` not written (old exists), `CORE.md` byte-identical, the other 6 written; returns exactly those 6.
- [ ] **Step 2:** Run → fail.
- [ ] **Step 3:** Implement. Templates are 3–6 lines each in Chinese, telling the Host what the file is for (MISSION 使命; CORE 责任当根、最重要的几件事; SOUL 做事的倾向，东家在灵魂矩阵里调; PATROL 每轮巡检看什么; ASK 要问东家的事，一条一个 `##`; STATUS 现在怎么样; LESSONS 学到的; RECORD 做过什么). Embed with `include_str!`; write with `store::write_atomic`. CLI `rapp host profile` text adds a line 「称呼东家：<call>」 (without call: 「称呼东家：东家」). Skill `rapp-host-patrol.md`: 「称呼东家用 `rapp host profile` 里的称呼；没写就叫东家。称呼是东家定的，不要改。」
- [ ] **Step 4:** Tests + clippy for `rapp-patrol rapp-cli` → pass.
- [ ] **Step 5:** Commit `feat(host): 档案加称呼；上岗用的 8 个说明文件模板`.

### Task 2b: Template rules (spec §5 「样板里写的规矩」)

**Files:**
- Modify: `integrations/host/docs/{MISSION,CORE,LESSONS,RECORD,ASK}.md`, `integrations/host/rapp-host-dispatch.md`, `integrations/host/rapp-host-patrol.md`; tests in `rust/patrol/src/scaffold.rs` if they pin template text.

- [ ] **Step 1:** Write the rules from spec §5 「样板里写的规矩」 into the templates and the two skills, one or two lines each, in the same voice as the existing text (short Chinese sentences, file names as in the glossary). CORE.md gets the three bottom lines and a 「## 东家的习惯」 section with one example line per Always / Never / Prefer that the owner replaces. Dispatch skill: the 4-line task brief and 4-line report formats under `crew/<名>-task.md` / `crew/<名>-report.md`, and 「船员说做完不算，看证据」. Patrol skill: 被叫醒先读 STATUS.md 和 ASK.md; 改规矩先写进 ASK.md. Keep each template under 20 lines.
- [ ] **Step 2:** Add a scaffold test `templates_carry_the_rules`: CORE.md contains 「东家的习惯」 and 「先写进 ASK.md」; LESSONS.md contains 「30 条」; the dispatch skill contains 「怎样算做完」 and 「看证据」. Run `nice -n 19 cargo test -p rapp-patrol -p rapp-cli` + clippy → pass.
- [ ] **Step 3:** Commit `feat(host): 样板写进派船员格式、经验上限、底线和东家的习惯`.

### Task 3: `rapp-host.json` edits that keep the rest (`edit.rs`)

**Files:**
- Create: `rust/patrol/src/edit.rs`
- Modify: `rust/patrol/Cargo.toml` (`serde_json` feature `raw_value`; `indexmap` workspace dep if present in `Cargo.lock`, else add `indexmap = { version = "2", features = ["serde"] }`), `rust/patrol/src/lib.rs`

**Interfaces:**
- Produces:
  - `edit::rev(dir: &Path) -> Result<String, String>` = `profile::tag(bytes of rapp-host.json)`; missing file → Err(`NO_CONFIG`).
  - `edit::KEYS: [&str; 5] = ["every_minutes", "report", "blocked_rounds", "watch", "profile"]`
  - `pub enum Set { Done { rev: String }, Stale { rev: String, config: Value } }`
  - `edit::set(dir: &Path, rev: &str, set: &Value, today: NaiveDate) -> Result<Set, String>`
  - `edit::set_call(dir: &Path, call: &str, today: NaiveDate) -> Result<String /*new rev*/, String>` — no rev check; empty `call` removes the key.
  - `edit::save_avatar(dir: &Path, bytes: &[u8]) -> Result<String /*"avatar.png"|"avatar.jpg"*/, String>` — PNG/JPEG magic only, ≤ `AVATAR_MAX`.

- [ ] **Step 1: Failing tests** (fixture written by hand, 2-space indent, top-level keys in this order: `version, files, every_minutes, watch, report, max_events`; `files` written on one line `{"decide": "ASK.md", "status": "STATUS.md", "log": "log/patrol.md"}`):
  - `set_keeps_other_keys_and_order`: `set(dir, rev, {"every_minutes":30,"report":{…daily:false…}})` → file's top-level key order unchanged; `files` and `max_events` text byte-identical to before (compare the substrings); `every_minutes` == 30.
  - `stale_rev_refused`: wrong rev → `Set::Stale` with current rev and parsed config; file unchanged.
  - `unknown_key_refused`: `{"files":{}}` → Err containing `files`.
  - `invalid_result_refused`: `{"every_minutes":0}` → Err (whatever `Config::parse_at` says), file unchanged.
  - `set_call_only_touches_call`: profile `{name, since}` → after `set_call("峻哥")` profile has the three keys, `name`/`since` text unchanged; `set_call("")` removes `call`; a profile-less file gets `"profile": {"call": …}` appended last.
  - `avatar_magic_and_size`: PNG bytes → `"avatar.png"` written; 600 KB → Err; text bytes → Err.
- [ ] **Step 2:** Run → fail.
- [ ] **Step 3:** Implement: parse top level as `IndexMap<String, Box<RawValue>>`, replace only sent keys (new key appended at the end), check the whole result with `Config::parse_at(&Value, today)` before writing, write with `serde_json::to_string_pretty` + `\n` via `store::write_atomic`, under `Store::of(dir).lock()` (same lock as the patrol).
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-patrol && nice -n 19 cargo clippy -p rapp-patrol -- -D warnings`; then `nice -n 19 cargo test --workspace --no-fail-fast` once (the `raw_value` feature unifies across the workspace) → pass.
- [ ] **Step 5:** Commit `feat(host): 改 rapp-host.json 只动改的那几项`.

### Task 4: Service requests `host_get` / `host_set` / `host_init` (+ hub)

**Files:**
- Create: `rust/service/src/host/settings.rs`, `rust/hub/src/host_settings.rs`
- Modify: `rust/net/src/msg.rs`, `rust/service/src/peer.rs`, `rust/service/src/ipc.rs`, `rust/service/src/host/mod.rs`, `rust/service/src/host/component.rs` (greet + lift term rows), `rust/hub/src/lib.rs`
- Test: in-file tests; `rust/testkit/tests/components.rs` (one end-to-end per op, as `host_profile` has)

**Interfaces:**
- Consumes: `edit::*` (Task 3), `scaffold::scaffold` (Task 2), `round::init`, `install::install`, `profile::tag`.
- Produces (wire, all key-trusted only like `HostProfile`; older devices answer `unknown op` → `old version`):
  - `Op::HostGet` → `{"ok":true, "dir", "config": <rapp-host.json as Value|null>, "rev": <string|null>, "harnesses": ["claude"?, "codex"?]}`. `config`/`rev` null when the dir has no `rapp-host.json`. Works with the component off (reads the component's configured `dir`, else the default dir).
  - `Op::HostSet { rev: Option<String>, set: Option<Value>, call: Option<String>, avatar: Option<String /*base64*/>, install: Option<String /*claude|codex*/> }` → `{"ok":true,"rev"}` or `{"error":"stale","rev","config"}` or `{"error": why}`. Order: avatar (sets `set.profile.avatar`), set (needs rev) or call, install.
  - `Op::HostInit { dir: String, harness: String, name: String, since: String, call: Option<String>, avatar: Option<String> }` → `{"ok":bool, "steps":[{"step":"dir"|"config"|"docs"|"skills"|"component","ok":bool,"why"?:string,"note"?:string}]}`; stops at the first failed step.
  - IPC: `{"cmd":"host_get"|"host_set"|"host_init", …same fields, "device"?}` (with `device` → `at_device` exactly like `host_profile_at`).
  - Hub: `{"cmd":"host_get"|"host_set"|"host_init","id",…}` answered as events of the same name with `id` (mirror `hub/src/host_profile.rs`, same `failure` words).
  - `host::component::term_rows(state) -> Vec<TermRow>` (lifted from `Host::terms` so `host_init` can snapshot terminals for `round::init`).
  - Greet: `host_init` writes `.rapp-host/greet` with the line 「你刚上岗。读 MISSION.md、CORE.md、SOUL.md，然后用你自己的口吻跟 <称呼或「东家」> 打个招呼，一两句就好」; the component, the first time `self.mem.present()` is true and the file exists, sends it through `send` (as `say` does) and deletes it only after a successful send.

- [ ] **Step 1: Failing tests:**
  - msg round-trips: `host_get_roundtrip`, `host_set_roundtrip` (all-None serialises to `{"op":"host_set"}`), `host_init_roundtrip`.
  - `settings.rs`: `get_without_config` (empty dir → `config: null, rev: null`); `set_then_get_rev_matches`; `set_stale_reply` (`error == "stale"` with `config`); `init_never_overwrites` (dir with `rapp-host.json` having a profile and a custom `CORE.md` → steps all ok, `config` step note == 「已有档案，没改」, both files byte-identical); `init_fresh_dir` (non-existent dir → created, config has `profile {name, since, call}`, 8 docs, `.claude/skills` written for `claude`, `.rapp-host/greet` exists); `init_bad_harness` (`"agy"` → first step fails with why).
  - `peer`: a non-key-trusted caller is refused for all three (follow the existing `host_profile` refusal test).
  - hub: `host_settings` failure words + event shape (mirror `host_profile.rs` tests).
  - component: `greet_sent_once_when_present` (existing component test harness).
- [ ] **Step 2:** Run → fail.
- [ ] **Step 3:** Implement. Requests that carry an avatar can exceed `MAX_LINE`: read `host_set`/`host_init` requests with `PROFILE_LINE` wherever the op line is read (peer and IPC), as the `host_profile` reply does. File work runs on `super::component::off_thread_for(READ_WAIT, …)` like `serve.rs`. `harnesses`: program found on `PATH` (reuse an existing which-helper in the service if there is one; else a small one in `settings.rs`). Component step of `host_init` goes through the same in-process path `set_component` uses (`state.components`), config `{dir, start:[harness], name, patrol:true}` plus the existing `say` if any, `on: true`. Log each request like `host_profile_refused` / a `host_set` info event with the keys changed (never values).
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-net -p rapp-service -p rapp-hub -p rapp-testkit --test components` + clippy → pass.
- [ ] **Step 5:** Commit `feat(host): 服务加 host_get / host_set / host_init，别的设备也能设置和上岗`.

### Task 5: Dart clients + settings draft model

**Files:**
- Create: `gui/lib/host_settings_model.dart`, `gui/test/host_settings_model_test.dart`
- Modify: `gui/lib/service_client.dart`, `gui/lib/hub_client.dart`, `gui/lib/ui/main_state.dart` (routing, like `_hostProfile` at ~1502)

**Interfaces:**
- Consumes: Task 4 wire shapes; `ComponentsSource.set` (components_page.dart); `HostProfiles`.
- Produces:
  - `ServiceClient.hostGet({String? device})`, `hostSet(Map<String,dynamic> body, {String? device})`, `hostInit(Map<String,dynamic> body, {String? device})`; `HubClient.hostGet(String id)`, `hostSet(String id, Map body)`, `hostInit(String id, Map body)`; `MainState.hostGet(String deviceId)`, `hostSet(String deviceId, Map body)`, `hostInit(String deviceId, Map body)` (all `Future<Map<String, dynamic>>`, throw with the reply's error).
  - `class Stops { const Stops(this.values, this.words); final List<int> values; final List<String> words; ({int index, bool custom}) place(int v); }` — nearest index (ties → lower index), `custom` when not exact.
  - `const frequencyStops = Stops([60,30,15,10,5], ['60 分钟一轮','30 分钟一轮','15 分钟一轮','10 分钟一轮','5 分钟一轮'])`; `const promptStops = Stops([5,3,2,1,0], ['等 5 轮','等 3 轮','等 2 轮','等 1 轮','马上报'])` (values are `blocked_rounds`).
  - `enum HostTool { claude, codex, custom }`; `HostTool toolOf(List<String> start)`; `List<String>? startFor(HostTool to, List<String> current)` → new default when `current` is exactly `['claude']` or `['codex']`, else null (keep, show 「启动命令是你自己写的，没改」).
  - `class HostSettingsDraft extends ChangeNotifier` built from `(Map component config, int componentRev, Map? hostConfig, String? hostRev)`: getters/setters per field (`frequencyIndex`, `promptIndex`, `report{bad,recovered,status,decide,daily}`, `patrol`, `say`, `dir`, `start`, `termName`, `watch`, `name`, `call`, `since`, `versions`), `int get changes` (count of changed fields, for 「改了 N 处」), `void revert()`, `({Map<String,dynamic>? component, Map<String,dynamic>? hostSet}) pending()` (only the parts that changed; `hostSet.set` holds only changed top-level keys), `void rebase({Map? hostConfig, String? hostRev, Map? component, int? componentRev})` (keep own edits on the new base).
  - `Future<String?> writeDraft(HostSettingsDraft d, {required ComponentsSource comps, required Future<Map<String,dynamic>> Function(Map) hostSet})` → null on success, else the Chinese reason naming the part that failed (「组件设置没写成：…」/「rapp-host.json 没写成：…」); on stale it rebases and returns 「已被别处改过，已换成最新的，你的改动还在，再点一次写入」.

- [ ] **Step 1: Failing tests** (`host_settings_model_test.dart`):
  - `stops_place`: `frequencyStops.place(15) == (index: 2, custom: false)`; `place(20) == (index: 2, custom: true)`; `promptStops.place(4) == (index: 0, custom: true)` (4 is nearer 5 than 3? equal distance → lower index 0); `promptStops.place(0).index == 4`.
  - `off_stop_value_survives_untouched`: config `every_minutes: 20`, change only `report.daily` → `pending().hostSet!['set']` has key `report` only.
  - `changes_counts_fields`: move frequency + toggle daily → `changes == 2`; `revert()` → 0.
  - `tool_of_and_switch`: `toolOf(['claude','--model','x']) == claude`; `startFor(codex, ['claude']) == ['codex']`; `startFor(codex, ['claude','--model','x']) == null`; `toolOf(['bash']) == custom`.
  - `stale_rebases_draft`: fake `hostSet` returns stale with a config where `watch` changed; draft had changed `every_minutes` → after `writeDraft` the draft's base `watch` is the new one, `every_minutes` edit still pending, return text as above.
  - `one_part_fails`: component set throws → return starts with 「组件设置没写成」 and the host part was still written once.
- [ ] **Step 2:** `cd gui && nice -n 19 /Users/bruce/development/flutter/bin/flutter test test/host_settings_model_test.dart` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Test + `flutter analyze` → pass.
- [ ] **Step 5:** Commit `feat(gui): Host 设置的草稿和写入`.

### Task 6: Maze default avatar + flat 5-step slider widget

**Files:**
- Create: `gui/lib/ui/step_slider.dart`, `gui/test/ui/step_slider_test.dart`
- Modify: `gui/lib/ui/host_avatar.dart`, its test (if any; else `gui/test/ui/host_avatar_test.dart`)

**Interfaces:**
- Produces: `StepSlider({required String label, required String en, required int index /*0..4*/, required String word, bool custom = false, ValueChanged<int>? onChanged})` — row 48 tall, label column 140 (label at theme size, `en` mono 12), track, 18 gap, word column 110 right-aligned in `t.on` (word + 「（自定）」 when `custom`). Drag snaps on release to the nearest of 5 stops; tap anywhere on the row's track area jumps. Semantics: slider with value = word, increase/decrease actions.
- Produces: `HostAvatar({required String name, String? id, Uint8List? bytes, required double size})`. Without bytes (or when the image fails to decode) it paints the **maze** (spec §3.7): `CustomPaint` with the `_Maze` painter below, seeded by `id ?? name` (callers that know the Host's device id pass it: the profile page passes the device it was opened for, the settings page / 上岗 pass the target device id). Transparent background, lines and dot in `t.on`, soft halo except under Ink (`t.on == white`). No name-hash colour, no initial letter. `initialOf` / `avatarHue` are deleted if nothing else uses them.
- Reference painter (from the spike the user approved; port it as is, only renaming to fit the file):

```dart
/// FNV-1a 32 of the UTF-8 bytes.
int _fnv(String s) {
  var h = 0x811c9dc5;
  for (final b in utf8.encode(s)) {
    h = ((h ^ b) * 0x01000193) & 0xffffffff;
  }
  return h;
}

/// xorshift32 seeded by the id's hash: the same id always draws the same picture.
class _Rng {
  _Rng(String id) : _s = _fnv(id) == 0 ? 1 : _fnv(id);
  int _s;
  int next() {
    _s ^= (_s << 13) & 0xffffffff;
    _s ^= _s >> 17;
    _s ^= (_s << 5) & 0xffffffff;
    _s &= 0xffffffff;
    return _s;
  }

  int i(int n) => next() % n;
  double d() => next() / 0x100000000;
  bool b() => next() & 1 == 1;
}


abstract class _Base extends CustomPainter {
  _Base(this.t, this.name, this.id);
  final RappTokens t;
  final String name, id;

  /// Ink is for e-ink screens: crisp, no halo.
  bool get glows => t.on != const Color(0xFFFFFFFF);
  Color a(double alpha) => t.on.withValues(alpha: alpha);

  Paint line(double w, Color c) => Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = w
    ..color = c
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  Paint fill(Color c) => Paint()..color = c;

  /// Draws [draw] twice: a soft halo (not on Ink), then the crisp line.
  void lit(Canvas c, double size, Paint p, void Function(Paint) draw) {
    if (glows) {
      draw(Paint()
        ..style = p.style
        ..strokeWidth = p.strokeWidth
        ..strokeCap = p.strokeCap
        ..strokeJoin = p.strokeJoin
        ..color = p.color.withValues(alpha: p.color.a * .55)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, (size / 40).clamp(.8, 3.0)));
    }
    draw(p);
  }

  @override
  bool shouldRepaint(covariant _Base o) => o.t != t || o.name != name || o.id != id;
}

class _Maze extends _Base {
  _Maze(super.t, super.name, super.id);
  @override
  void paint(Canvas c, Size s) {
    final z = s.width, r = z / 2, o = s.center(Offset.zero);
    final rng = _Rng(id);
    final small = z < 30;
    final rings = z >= 100 ? 5 : z >= 40 ? 4 : 2;
    final w = small ? 1.3 : (z / 64).clamp(1.0, 2.0);
    final outer = r - w / 2 - (small ? .3 : z * .02);
    final inner = small ? r * .42 : r * .28;
    final step = rings == 1 ? 0.0 : (outer - inner) / (rings - 1);
    final radii = [for (var i = 0; i < rings; i++) outer - i * step];
    final opens = <List<double>>[];
    for (var i = 0; i < rings; i++) {
      final n = i == 0 || small ? 1 : 1 + rng.i(2);
      final first = rng.d() * 2 * math.pi;
      opens.add([for (var k = 0; k < n; k++) first + k * (math.pi * (.7 + rng.d() * .6))]);
    }
    for (var i = 0; i < rings; i++) {
      final rr = radii[i];
      final gap = (small ? 3.4 : step * 1.3) / rr; // the opening, about one corridor wide
      final cuts = [...opens[i]]..sort();
      final rect = Rect.fromCircle(center: o, radius: rr);
      final col = i == 0 ? a(small ? .8 : .6) : a(.9);
      for (var k = 0; k < cuts.length; k++) {
        final from = cuts[k] + gap / 2;
        final to = (k + 1 < cuts.length ? cuts[k + 1] : cuts[0] + 2 * math.pi) - gap / 2;
        if (to > from) lit(c, z, line(w, col), (p) => c.drawArc(rect, from, to - from, false, p));
      }
      // walls to the next ring in, at their own angles
      if (!small && i + 1 < rings) {
        for (var k = 0, n = 2 + rng.i(2); k < n; k++) {
          final ang = rng.d() * 2 * math.pi;
          final d = Offset(math.cos(ang), math.sin(ang));
          lit(c, z, line(w, a(.9)), (p) => c.drawLine(o + d * radii[i + 1], o + d * rr, p));
        }
      }
    }
    lit(c, z, fill(t.on), (p) => c.drawCircle(o, small ? 1.8 : (z * .045).clamp(2.0, 6.0), p));
  }
}
```

- [ ] **Step 1: Failing tests:**
  - `tap_jumps_to_nearest_stop`: 600-wide row, tap at 80 % of the track → `onChanged(3)`.
  - `drag_snaps_on_release`: drag from index 0 to 55 % → one `onChanged(2)` after release (none mid-drag, or the last one equals 2 — pick: report on release only).
  - `custom_word_marked`: `custom: true, word: '20 分钟一轮'` shows 「20 分钟一轮（自定）」.
  - `row_is_48_tall`.
  - `default_avatar_is_a_themed_maze`: without bytes, `HostAvatar` builds a `CustomPaint` whose painter is the maze painter; its tokens are the current theme's (Hologram vs Terminal → `painter.t.on` differs); no `Text` descendant.
  - `maze_seed_is_id`: same `id`, different `name` → painters compare equal for `shouldRepaint` purposes except name (i.e. the seed used is the id: expose the seed as a getter and assert `seed == id`); `id: null` → seed == name.
  - `maze_rings_by_size`: a pure helper `mazeRings(size)` returns 5 for 128, 4 for 56, 2 for 22.
- [ ] **Step 2–4:** Run → fail; implement (painter numbers from Global Constraints); run + analyze → pass.
- [ ] **Step 5:** Commit `feat(gui): 平的 5 档滑块；默认头像换成迷宫`.

### Task 7: The settings page + its entries

**Files:**
- Create: `gui/lib/ui/host_settings_page.dart`, `gui/test/ui/host_settings_page_test.dart`
- Modify: `gui/lib/ui/host_badge.dart` (tap → settings page), `gui/lib/ui/components_page.dart` (Host row 「设置 ›」), `gui/lib/ui/host_profile_page.dart` (unchanged content; reachable from settings)

**Interfaces:**
- Consumes: Tasks 5 and 6; `HostProfiles` for band numbers; `componentsSourceOf(state, id)`.
- Produces: `HostSettingsPage(String deviceId)`; `Future<void> openHostSettings(BuildContext, String deviceId)` (opens 上岗 (Task 8) instead when `host_get` says no config and the component is off).

Layout (spec §3, mock `landscape-patrol.png` / `portrait-*.png`): top bar (back, 「Host」, segmented tabs 44 tall, 「改了 N 处」 in `t.warn` + 「还原」 when `changes > 0`, 「写入」 FilledButton 96×46, accent when dirty, disabled otherwise) → identity band → tab body → status bar 36 tall (「上一轮巡检 N 分钟前 · 下一轮 N 分钟后」, right 「Host 不能改这一页 · 写入后下一轮生效」). Identity band (spec §3.1, from `HostProfiles.profileOf(deviceId)`): ring box 128 (ticks lit for today's on-duty share, `HOST ID <设备号>` along the upper-left arc in mono 12) around `HostAvatar` 78; name 22, 「第 N 版 · <模型> · <设备名>」, chips 「● 在岗/离岗」「叫你 <称呼>」; 4 vitals (入职 DAY 天, 今天工时 WORK h, 用满率 LOAD %, 待定 ASK 件 in `t.warn` when > 0) as mono 40 numbers, 「—」 when null; 14-day bars + 「14 天在岗 · 平均 N%」 on the right; portrait puts the vitals on a second line. Tabs: landscape `['巡检','岗位']`, portrait `['档案','巡检','岗位']` (灵魂矩阵 is spec ③; not shown). Card tap lands on 档案 in portrait, 巡检 in landscape.
- 巡检: head 「巡检回路 PATROL LOOP」 with the component `patrol` switch at its right; `StepSlider('巡检频率','FREQUENCY',…)`, `StepSlider('卡住就报','PROMPTNESS',…)`; head 「叫醒与汇报 REPORTS」 + 5 switch rows: 出事「坏了、卡住，马上叫醒 Host」, 恢复「好了也说一声」, 现状「每轮巡检记一句」, 待定有了答复「你答了 ASK.md 里的事」 (use the file in use), 日报「每天一份日报」; right column (portrait: below) 「定时送话 SCHEDULE」 with one row 「每 N 分钟 · <text>」 (tap → edit both; empty text clears `say`), no 「＋ 加一条」.
- 岗位: rows Host 目录 / AI 工具 (choices from `harnesses`; `custom` shows 「自定」) / 启动命令 / 终端名; note 「改了目录或 AI 工具，Host 的终端会重开一次」; right column 「盯着的文件 WATCH」 chips (each removable) + 「＋ 加一个」. Changing the tool sets `install` in the host part of the write. A new dir without `rapp-host.json` → on 写入 call `hostInit` (current profile) instead of `hostSet`.
- 档案 (portrait): 身份 rows (名字/头像, 它叫你 with checkbox 「所有 Host 都这么叫我」 default on, 入职, 版本 + 「＋ 升一版」); 工作量 rows (这一期工时, 这一期成本, 累计工时) read-only, tap → `HostProfilePage(deviceId)`. Landscape: tapping the band's name opens `HostProfilePage`.
- 它叫你 with the box on: `hostSet({call})` to every device whose Host component is on; failures are kept in `MainState` (in memory) and retried when that device comes online.
- Leaving with `changes > 0`: dialog 「有 N 处没写入，丢掉吗？」 [留下] [丢掉].
- Old service (`old version`): rapp-host.json fields disabled + one line 「这台设备的 rApp 版本太旧，升级后才能在这里改」; component fields still editable.

- [ ] **Step 1: Failing widget tests** (iOS platform, `textSize: 15`, Hologram; fake `MainState` pieces as existing page tests do):
  - `landscape_fits_without_scroll` and `portrait_fits_without_scroll`: surface 1194×834 and 834×1194 (set `tester.view.physicalSize` + `devicePixelRatio = 1`), every tab → no overflow exception, no `Scrollable` with `maxScrollExtent > 0`.
  - `write_disabled_until_change`; `change_shows_count_and_writes_two_parts` (drag 巡检频率 + toggle 日报 → 「改了 2 处」; 写入 → fake `hostSet` got `set` with `every_minutes` and `report` only; component set not called).
  - `leave_with_changes_asks`.
  - `old_service_greys_host_fields`.
  - `badge_opens_settings` (host_badge) and `components_host_row_has_settings`.
- [ ] **Step 2–4:** fail → implement → `flutter test test/ui/host_settings_page_test.dart test/ui/host_badge_test.dart` (+ components page test) + analyze → pass.
- [ ] **Step 5:** Commit `feat(gui): Host 设置页`.

### Task 8: 上岗 flow (3 steps)

**Files:**
- Create: `gui/lib/ui/host_onboard.dart`, `gui/test/ui/host_onboard_test.dart`

**Interfaces:**
- Consumes: `MainState.hostGet/hostInit`, `HostAvatar`, `StepSlider`, `frequencyStops`.
- Produces: `Future<bool> openHostOnboard(BuildContext, String deviceId)` — dialog on desktop (width ≥ 1000 and not phone form), full page otherwise; true when 上岗 succeeded (caller then opens `HostSettingsPage` with the hint 「上岗了，Host 正在启动」).

Steps (spec §5): 1 它叫什么 — avatar picker (optional), 名字 default 「Host」 ≤ 40, 它叫你 default = the `call` of any Host profile already loaded in `HostProfiles` (else empty → Host says 东家). 2 在哪儿上岗 — 目录 default `~/rapp/agent/<设备号>` or `host_get`'s `dir` when it has a config, AI 工具 from `harnesses` (none → 「这台设备上没找到 Claude Code 或 Codex」 and 下一步 disabled), 巡检频率 StepSlider default index 2. 3 上岗 — 入职 default today, 第 1 版, the line 「rApp 会：建目录和 8 个说明文件、装 Host 的技能、打开 Host 组件、开出它的终端」, button 「上岗 ›」. Result: list of steps with ✓/✗ and `why`; on failure 「再试一次」 re-sends. The chosen frequency goes in as a `hostSet` after a successful init (rev from a fresh `hostGet`).

- [ ] **Step 1: Failing tests:** `defaults_filled` (name 「Host」, call from a loaded profile 「峻哥」, dir from host_get), `no_harness_blocks_next`, `init_body_and_steps_shown` (fake `hostInit` receives `{dir, harness:'claude', name, since:<today>, call:'峻哥'}`; a failed `skills` step shows its why and 「再试一次」), `fits_phone_and_ipad` (390×844 scroll allowed; 834×1194 no overflow).
- [ ] **Step 2–4:** fail → implement → test + analyze → pass.
- [ ] **Step 5:** Commit `feat(gui): Host 上岗三步`.

### Task 9: 「超过 5 个终端」 reminder

**Files:**
- Modify: `gui/lib/ui/main_state.dart` (`NeedKind.hostSuggest`, `_allNeeds`), `gui/lib/ui/needs_you.dart` (row buttons), `gui/lib/phone/home_model.dart` (+ its card), every exhaustive `switch (n.kind)`
- Test: `gui/test/ui/host_suggest_test.dart`

**Interfaces:**
- Consumes: `_termListOf(device)` (main_state ~3377), `componentsSourceOf`/component lists (`hub.components[id]`, `monitor.components`), `ignoreNeed`, `openHostOnboard` (Task 8).
- Produces: `int workingTerms(TermList? l)` = count of `!r.dead && r.ps?.state == 'working'`; `const hostSuggestAt = 6`; `const hostSuggestHold = Duration(minutes: 1)`; need key/target `'hostsuggest\n<device>'`, `sit` the same, constant rank so one ✕ lasts.

Rules (spec §4): device online, its component list has an item `host` that is not `unsupported` and is off, `workingTerms >= 6` continuously for `hostSuggestHold` (track first-seen per device; reset when it drops below 6). Text 「这台 <设备名> 上有 N 个终端在干活 · 让 Host 帮你盯着？」. Buttons: 「不用」 → `ignoreNeed(n, via: 'x')` (persists + syncs); 「设置 Host ›」 → `openHostOnboard`. Phone home: same card, 「知道了」 = 不用, tap = 设置 Host.

- [ ] **Step 1: Failing tests** (clock injected the way other need tests do): `six_working_after_a_minute` (6 working at t0 → none at t0+59 s, one at t0+60 s); `five_or_blocked_or_idle_dont_count` (5 working + 3 `blocked`/`idle` → none); `drop_resets_hold` (6 → 5 at +30 s → 6 again → appears 60 s after the second rise); `host_on_or_unsupported_no_need`; `no_thanks_is_permanent` (after 不用, still none with 10 working, also after a restart of the quiet store); `phone_card_present`.
- [ ] **Step 2–4:** fail → implement → `flutter test test/ui/host_suggest_test.dart` + the existing needs tests + analyze → pass.
- [ ] **Step 5:** Commit `feat(gui): 一台设备超过 5 个终端在干活，提醒开 Host`.

### Task 10: Full gate, todo, merge prep

**Files:**
- Modify: `tasks/todo.md` (device checks: spec §9 items 1–12 on this Mac, iPad and phone; Windows gate on the Windows machine; this Mac's Host dir still on Chinese names until `rapp host rename` exists)

- [ ] **Step 1:** `cd rust && nice -n 19 cargo test --workspace --no-fail-fast` and `nice -n 19 cargo clippy --workspace -- -D warnings` → pass.
- [ ] **Step 2:** `cd gui && nice -n 19 /Users/bruce/development/flutter/bin/flutter analyze && nice -n 19 /Users/bruce/development/flutter/bin/flutter test` → pass.
- [ ] **Step 3:** Update `tasks/todo.md`; commit `docs(todo): Host 设置页的真机验收`.
