# Host 入职定制（rapp 这一头）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 东家在圆桌里对一位 Host 发起入职：rApp 生成任务单发给这位 Host；声音候选进中心服务（和身份卡放一起）；东家挑脸挑声音；挑完、把关一过就封存。

**Architecture:** 纯逻辑在 `rapp-patrol`（WAV 校验、声音一节的每一步、任务单模板、入职状态推算、把关后自动封存）。服务在 `rust/service/src/host/`：声音的存取挂在现有的 `host_face` IPC 上（新文件 `face_voice.rs`），入职是新的 `host_onboard*` IPC（新文件 `onboard.rs`），补送和 60 分钟提醒挂在 Host 组件每次 look 里。命令行在 `rust/cli/src/face.rs`（voices、pick --voice、--backfill-locked）和新文件 `rust/cli/src/onboard.rs`。

**Tech Stack:** Rust（tokio、serde_json），中心服务文档（`center_doc`），测试用进程内的真 `rapp_center`（照 `face_tests.rs`）。

**Spec:** `docs/superpowers/specs/2026-12-31-rapp-host-onboard-design.md`；附录 `2026-12-31-rapp-tts-card-voice-addendum.md`；圆桌 `~/git/rapp-roundtable/docs/superpowers/specs/2026-12-31-rapp-roundtable-onboard-design.md` §7（只读）。核对结果和定下的做法在 `/Users/bruce/rapp/agent/250068177/crew/host-onboard-report.md`。

## Global Constraints

- 只有东家：`host_onboard_start`、`host_onboard_again`、`host_face_pick`（含 `voice: true`）进 `ipc::OWNER_ONLY`；Host 终端里退出 5，外部风险卡片里退出 6（现成的 `risk_card`）。命令行的 `pick`/`seal` 不放宽。
- 退出码照 `rapp host face` 现成的：0；1 没做成；2 用法不对；4 中心服务连不上/没接；5 不是东家；6 外部风险卡片。
- 中心服务连不上：`start`、`again`、`voices`、`pick` 什么都不写、什么都不送（T13）。
- 声音候选（R3.3）：WAV、PCM、单声道、16 位、3–15 秒、不超过 1 MB（照 rt-data 的 `VOICE_MAX`，不是规格的 2 MB）；一轮 1 到 5 段，合计不超过 5 MB。
- 只收名录里登记了 `svc:<交的那台>:tts` 的那台交的声音（R3.4），否则 `not_voice_maker`。
- 参考句：`你好，我是<名字>。今天的活我接了，做完第一时间告诉你。有拿不准的地方，我会先来问。`
- 送给 Host 的话：`入职：东家给你发了入职任务单。运行 rapp host onboard task 读它，照 rapp-host-face 技能做。`；再来三个：`入职：东家要<长相|声音>再来三个：<话>`（没写话就到「再来三个」为止）。
- 60 分钟提醒：`入职任务单发出去 60 分钟了，<名字>还没有回话。`，key `onboard:<设备号>`，只记一次。
- 东家补充的话最多 500 字（规格 §12.1 U5）。
- 补录（太一 12-31 定）：`rapp host face voices <设备> ref.wav --text … --desc … --backfill-locked [--note …]`；设备号只在 183996212、250068177、297283213、343758121、462920235、537063009、785642303；第一批 2026-12-30T21:40:00+09:00（537063009、250068177、183996212，wx-1798634098-915336），第二批 2026-12-30T21:50:00+09:00（297283213、343758121、462920235、785642303，wx-1798634827-036936）；只在 2027-01-15T00:00:00+09:00 以前；每位一次；记 `picked.by = "owner"`、`source = "从 rapp-tts 原来的锁定补录"`、`wx`；写一条审计。
- 用户看得到的字照 CLAUDE.md「写给用户看的文字」；代码注释英文，照仓库的写法。

## 定下的存法（报告里写了为什么）

- **声音挂在卡上，照 rt-data 的存法**（太一 12-31 定，换到 rt-data 进 main 之后）：候选这一轮是卡的 `voice_round` = `{version, description, text, candidates, candidates_at, candidates_by, picked, history}`，录音的文件表是 `host-voice-<卡号>`（`{"v":1,"id","files":{"v1".."v5"}}`）；东家挑定的那一段就是 rt-data 的 `card.voice = {sha256, mime, size, at, by: "owner"}`，卡的文件表 `host-face-<卡号>` 里的 `voice` 指向候选同样的切块（不重传），换下来的进 `voice-old`。切块照旧是 `hfb-<sha 前 16>-<k>`，没有任何文件表再提到的才清掉。要先有卡（补录也是）。`show`、`get` 另给顶层 `voice`（规格 §3 的形状），不并进 `card.voice`。
- 上限：一段 1 MB；一轮 5 MB（`voice::ROUND_MAX`），不算进卡的 3 MB；挑定的那一段算进卡的 `FILES_MAX`（3 MB，`voice-old` 不算），超了回 `too_big`。
- 入职记录：中心服务文档 `host-onboard`：`{"v":1,"tasks":{"<设备号>": rec}}`，`rec = {"state":"queued|sent","want":["face","voice"],"note","task","at","by","pending":[{"line","claimed_at_ms"?}…],"sent_at","reminded","again":{"face":at,"voice":at}}`。`waiting_owner`、`done` 不存，读的时候推算。
- 送话：`start`/`again` 先读中心服务（连不上就停），再当场送一次（本机走 `send::here_unless`，别的设备走 `rapp chat say --owner` 那条路，`From::Desk`），送到（或「可能送到了」）记 `sent`，没送到把那一句放进 `pending`、记 `queued`。Host 那台的组件每分钟看一次自己的记录，有 `pending` 就 `deliver`，送到一条删一条（T3：只送一次）。

## Review Focus

- 补录绕过「只有东家能挑」：第八个设备号、非 tts 设备、补第二次、过期、交多段，都拒且卡没变 → Task 2 测试 `backfill_only_once_and_only_the_seven`。
- 新一轮声音候选把挑定的那段或历史的切块清掉了 → Task 2 测试 `a_new_round_keeps_the_picked_and_history_pieces`。
- Host 重新起草把 `voices` 冲掉 → Task 1 测试 `draft_keeps_the_voices`。
- 「再来三个」以后旧候选还让状态停在 `waiting_owner` → Task 1 测试 `again_hides_the_old_candidates`。
- `onboard show` 对一台不在线的设备卡住圆桌（每 10 秒问一次）→ Task 3 测试 `show_with_the_device_away_is_quick`（对端调用各自限时 4 秒，并发）。

---

### Task 1: 纯逻辑（rapp-patrol）

**Files:**
- Create: `rust/patrol/src/face/voice.rs`（`pub mod voice;` 写在 `face.rs`），`rust/patrol/src/onboard.rs`（`lib.rs` 加 `pub mod onboard;`）
- Modify: `rust/patrol/src/face.rs`（`review_into` 通过后自动封存；`draft_into` 保住 `voices`）
- Test: `rust/patrol/src/face/tests.rs`，`voice.rs`/`onboard.rs` 各自的 `#[cfg(test)] mod tests`

**Interfaces（Produces）:**
- `face::voice::wav_info(b: &[u8]) -> Result<Wav, String>`，`pub struct Wav { pub seconds: f64, pub sample_rate: u32 }`；错误是给人看的一句（「只收单声道」「要 3 到 15 秒：现在 2.1 秒」…）。`VOICE_MAX: usize = 2 << 20`，`VOICES_MAX: usize = 5`。
- `face::voice::voice_of(doc: &Value, device: &str) -> Option<Value>`；`face::voice::put_voice(doc: &Value, device: &str, v: &Value) -> Value`。
- `face::voice::voices_into(before: Option<Value>, cands: &[(String /*sha*/, Wav, Value /*meta*/)], text: &str, desc: &str, me: &str, now: &str) -> Result<Value, Fail>`：新一轮；`before` 是 `picked` 时 `version+1`、原来挑定的 `{version, sha256, at}` 进 `history`；`candidates_at = now`。
- `face::voice::pick_voice_into(v: Value, n: usize, now: &str) -> Result<Value, Fail>`：`candidates`/`picked` 才能挑；`picked = {n, sha256, at, by: "owner"}`。
- `face::voice::backfill_into(before: Option<Value>, sha: &str, w: &Wav, text, desc, device, me, now: chrono::DateTime<FixedOffset>, note: Option<&str>) -> Result<Value, Fail>`；`BACKFILL: [(&str /*device*/, &str /*at*/, &str /*wx*/); 7]`；`BACKFILL_UNTIL: &str = "2027-01-15T00:00:00+09:00"`；拒的码：`backfill_device`、`backfill_done`（声音定过一次就算：有 picked、history 非空、version > 1）、`backfill_closed`。`voices_into` 多一个 `asked_again: Option<&str>`：已挑定的声音只有东家「再来三个」的时间比 picked.at 新才收新一轮，否则 `voice_picked`。
- `face::voice::status(v: Option<&Value>) -> &'static str`：`none|candidates|picked`。
- `face::seal_into` 不变；新 `face::review_into` 通过且 `card.picked` 是对象时接着封存，`sealed = {at, by: "owner", via: "pick"}`，历史行 `by: "owner"`。
- `onboard::want_of(card: Option<&Value>, only: Option<&str>) -> Vec<&'static str>`（卡 `sealed` 只要 `voice`）。
- `onboard::task_md(name, device, at, params: &Value, note: Option<&str>, want: &[&str]) -> String`（R5.3 原文）。
- `onboard::state_of(rec: Option<&Value>, card: Option<&Value>, voice: Option<&Value>) -> &'static str`：`none|queued|sent|waiting_owner|done`；某一半的候选早于 `rec.again.<半>` 不算候选。
- `onboard::needs_nudge(rec: &Value, card, voice, now_ms: u64, host_spoke_since_sent: bool) -> bool`（60 分钟、没提醒过、要的某一半没有候选也没挑、Host 没说过）。
- `onboard::NOTE_MAX = 500`、`START_LINE`、`again_line(which, words)`、`nudge_line(name)`、`ref_text(name)`。

- [ ] **Step 1: 写失败的测试**：`wav_checks`（立体声、8 位、2 秒、16 秒、>2 MB、不是 RIFF 都拒；3.0 和 15.0 秒收）；`voice_rounds`（T6：挑、再一轮 version 2、history 里有第一轮挑的 sha）；`pick_voice_needs_candidates`；`backfill_only_once_and_only_the_seven`（第八个号 `backfill_device`、已有 picked `backfill_done`、2027-01-15T00:00+09:00 当时及以后 `backfill_closed`、七个各自的时间和 wx 对）；`review_pass_seals_after_pick`（T9：`via: "pick"`；没过还是 `picked`）；`draft_keeps_the_voices`；`sealed_wants_only_the_voice`（T4，含 `--only face`）；`task_has_everything`（T2：名字、设备号、职责、补充、参考句；没服务写「没有记录」；`--only` 只留一项）；`states_walk`（T7）；`again_hides_the_old_candidates`；`nudge_once`（T8）。
- [ ] **Step 2:** `cargo test -p rapp-patrol face onboard` 失败。
- [ ] **Step 3:** 实现；`face/tests.rs` 里现有的 `review` 测试跟着改成自动封存。
- [ ] **Step 4:** `cargo test -p rapp-patrol` 全过。
- [ ] **Step 5:** 提交 `feat(patrol): 声音一节、WAV 校验、任务单和入职状态、把关过了自动封存（host-onboard）`

### Task 2: 服务：声音的存取（`host_face` 的 voices / pick voice / get / show / 补录）

**Files:**
- Create: `rust/service/src/host/face_voice.rs`（`host/mod.rs` 注册），测试 `rust/service/src/host/face_voice_tests.rs`
- Modify: `rust/service/src/host/face.rs`（`run` 分派 `voices`；`pick` 带 `voice: true` 走声音；`get`、`show` 并上声音；没卡有声音也能 `get`）

**Interfaces:**
- IPC `{"cmd":"host_face","op":"voices","device","files":[{"data"}],"text","desc","meta":[…]|null,"backfill":bool,"note"}` → `{"ok":true,"voice":…,"center":true}`；错：`not_voice_maker`、`not_wav`（带 `message`）、`too_big`、`usage`、`backfill_*`、`no_center`、`center_down`。
- IPC `{"cmd":"host_face_pick","device","n","voice":true}` → `{"ok":true,"voice":…}`。
- `get` 回的 `files` 里多 `v1`…`v5`、`voice`（`mime: "audio/wav"`），外加 `"voice": <声音一节>`；`show` 的 `card.voice`；没卡有声音时 `show` 回 `{"ok":true,"card":null,"voice":…}`。
- `pub(crate) async fn is_voice_maker(c: &mut Conn, device: &str) -> Result<bool, &'static str>`（读 `/who/v1/all`，看 `svc:<device>:tts`）。
- `pub(crate) fn voices_doc(doc: &Value) -> &Value`：给 `chat ls`、`onboard` 用。
- 挑了以后调 Task 3 的 `onboard::after_pick(state, device)`（R8.4）；Task 2 先留一个空的钩子，Task 3 填。

- [ ] **Step 1: 写失败的测试**（真中心服务 + 在名录里放一条 `svc:<号>:tts`）：`voices_only_from_the_tts_device`（T12）；`voices_check_the_wav`（T5）；`a_second_round_drops_the_first`（T5，第一轮没挑的切块清掉）；`a_new_round_keeps_the_picked_and_history_pieces`（T6，旧的录音 `get` 还取得到）；`pick_voice`；`backfill_only_once_and_only_the_seven`（服务这层：非 tts 拒、第八个号拒、两次拒；写了审计事件 `host_voice_backfill`）；`center_down_writes_nothing`（T13：voices、pick）。
- [ ] **Step 2:** `cargo test -p rapp-service face_voice` 失败。
- [ ] **Step 3:** 实现。审计：`state.log.event(Lvl::Info, "host_voice_backfill", {device, by, sha256, at, wx, note})`（在 `ipc` 那层写，`run` 回结果里带 `backfilled`）。
- [ ] **Step 4:** `cargo test -p rapp-service host::face` 全过。
- [ ] **Step 5:** 提交 `feat(service): 声音候选存进中心服务、东家挑声音、七位补录（host-onboard）`

### Task 3: 服务：入职（`host_onboard*`、补送、60 分钟、chat ls、R8.4）

**Files:**
- Create: `rust/service/src/host/onboard.rs`，测试 `rust/service/src/host/onboard_tests.rs`
- Modify: `rust/service/src/ipc.rs`（`OWNER_ONLY` 加 `host_onboard_start`、`host_onboard_again`；分派 `host_onboard*`），`rust/service/src/host/component.rs`（look 里每 60 秒 `onboard::tick`），`rust/service/src/chat/mod.rs`（`with_faces` 加 `voice`、`onboard`）

**Interfaces:**
- IPC `host_onboard` `op: show` `{device}` → R4.1 的形状；`op: task` → `{"ok":true,"task": markdown,"state"}`（只给本机的 Host；没有就 `no_task`）。
- IPC `host_onboard_start` `{device, note?, only?}`、`host_onboard_again` `{device, which, words?}` → `{"ok":true,"task":{state,…}}`；错：`no_center`、`center_down`、`usage`、`no_task`（again 前没 start）、`not_wanted`。
- `params`：`since`、`call`（对端 `host_profile`），`soul`（`host_get` 里不是 null 的各项）、`harness`（`host_get`），`duties: [{id, does}]`、`services: [{name,title,does}]`、`scope`（名录），`bearing`（卡）。没有的不给键。对端调用各自 4 秒、并发。
- `pub(crate) async fn tick(state: &Arc<State>, deliver: impl AsyncFnMut(&str) -> Delivered)`（组件给 `deliver`）：补送 `pending`、60 分钟提醒（`emit` level `ask`，`session` 是 Host 的终端）。
- `pub(crate) async fn after_pick(state, device)`：推算是 `done` 就把最新那条 `onboard:<号>` 的 ask 记成已处理（`PUT /v1/seen {"eid","handled":true}`）。
- `chat ls` 每位 `face.voice`（`none|candidates|picked`）、`face.onboard`（只在有记录时）；没卡的：有记录或有声音才有 `face`，只带这两项（R7.1）。

- [ ] **Step 1: 写失败的测试**：`start_writes_the_task_and_sends_once`（T2）；`away_host_is_queued_then_sent_once`（T3，tick 两次只送一次）；`sealed_card_only_voice`（T4）；`show_leaves_out_what_is_not_kept`（T10：没有 `intro`、`mcp` 键，对端不在时没有 `since`/`soul`）；`show_with_the_device_away_is_quick`；`chat_ls_voice_and_onboard`（T11）；`nudge_after_an_hour_once`（T8）；`center_down_start_writes_nothing`（T13）；`after_pick_marks_the_ask_when_done`。
- [ ] **Step 2:** `cargo test -p rapp-service onboard` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `cargo test -p rapp-service` 相关的过；`cargo clippy -p rapp-service --all-targets -- -D warnings`。
- [ ] **Step 5:** 提交 `feat(service): 入职任务单、补送、60 分钟提醒、chat ls 带声音和入职状态（host-onboard）`

### Task 4: 命令行

**Files:**
- Modify: `rust/cli/src/face.rs`（`Cmd::Voices{on, files, text, desc, meta, backfill, note}`、`Cmd::Pick{…, voice: bool}`（`--voice` 时 1 到 5）、`get` 写 `.wav`、新错码的话）
- Create: `rust/cli/src/onboard.rs`；Modify: `rust/cli/src/host.rs`（`onboard` 动词、`VERBS`）、帮助文字
- Modify: `rust/testkit/tests/owner_only.rs`（`host_onboard_start`、`host_onboard_again`、`host_face_pick` 带 `voice`：Host 那样拿不到东家凭据 → `owner only`、CLI 退出 5，T1）

- [ ] **Step 1: 写失败的测试**：`voices_parse`（少 `--text`/`--desc`、6 段、`--backfill-locked` 带两段都是用法错）；`pick_voice_parse`；`onboard_parse`（`start` 的 `--note`/`--note-file`/`--only face|voice`、`again` 的 `face|voice`、补充超 500 字）；`onboard_and_voice_pick_take_the_owners_token`（退出 5）。
- [ ] **Step 2:** `cargo test -p rapp-cli face onboard` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `cargo test -p rapp-cli`；`owner_only` 写成给 zsh-3 的沙箱外命令。
- [ ] **Step 5:** 提交 `feat(cli): rapp host onboard、face voices、pick --voice、--backfill-locked（host-onboard）`

### Task 5: 技能和 SHIPPED

**Files:** `integrations/host/rapp-host-face.md`（§6 两段原文），`rust/patrol/src/install.rs`（`SHIPPED` 加新摘要、长度 +1；技能测试的必有词加 `rapp host onboard task`、`定声请求：`、`rapp host face voices`、`只接受“按描述造”`）

- [ ] **Step 1:** 改技能；`cargo test -p rapp-patrol the_skills_are_shipped` 失败，把它打印的摘要加进 `SHIPPED`。
- [ ] **Step 2:** `cargo test -p rapp-patrol` 全过。
- [ ] **Step 3:** 提交 `feat(skill): rapp-host-face 加入职和定声两段（host-onboard）`

### Task 6: 门禁和报告

- [ ] `cargo clippy --workspace --all-targets -- -D warnings`；Windows 交叉 clippy（排除表照 `scripts/check-windows.ps1`）；edge 组合 `cargo check`；`cargo test -p rapp-patrol -p rapp-service -p rapp-cli`；`flutter analyze`。
- [ ] 跑不了的写成给 zsh-3 的命令；写报告。
