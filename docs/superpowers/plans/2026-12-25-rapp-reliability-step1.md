# 可靠性第 1 步 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 做第 1 步的七件（A 名单不清空、B 升级不经过 Host、C 卡住告警、D 体检、E 技能自动更新、F 中心服务备份、G 终端里的 AI 工具找得到 Host），都不靠大模型。

**这一轮只做 A、B、C，顺序 A → B → C**（东家 12-25 交办）。D–G 在本计划里只列任务和边界，下一轮开工前再按当时的代码细化成和 A–C 一样的步骤。

**Architecture:** 全在每台的 `rapp-service` 里改，不加进程、不改协议格式。A 改中心服务名单的去留（`sink.rs`）和中继推名单的时机（`rust/relay`）；B 把有 Host 的设备的升级从「叫醒 Host」改成本机服务自己装，清单加两个可以没有的字段；C 用终端状态里现成的 `since` 算这一轮多久了。

**Tech Stack:** Rust（tokio、serde_json）、curl（升级下载）、shell（打包脚本）。

**Spec:** `docs/superpowers/specs/2026-12-19-rapp-reliability-step1-design.md`（上游决定：`2026-12-19-rapp-reliability-decisions.md`）。执行的人两份都读，本计划只记规格没定、要在这里定的事。

**分支：** `feat/reliability-1`（worktree）。动了 Rust，要过 Windows 门禁，**不合 main**；A、B、C 做完打 Windows 包，见文末「收尾」。

## Global Constraints

- 每一条验收都用程序验，不启动真的 AI 工具；要 AI 工具的地方用 `rust/testkit/src/host_harness.rs` 的假程序（规格 §11.1）。
- 时间相关的测试用可控的时钟（`tokio::time::pause` 或注入 `now`），不真等。
- 不改协议格式。老中继、老设备照常工作：设备一侧的 A 要在老中继下单独成立（规格 §4.3）。
- 清单 `latest.json` 加的字段（`urls`、`host`）都可以没有；老版本只认 `url`，不受影响（规格 §5.3）。
- 没开 Host 组件的设备，升级行为和现在一样：现有的自动升级测试一个断言都不改（规格 §11.1 第 14 条）。
- 给人看的话（「需要你」、拒绝送话的原因）要三语、带代码，照 `2026-12-19-rapp-i18n-design.md` §2.3（`Said::coded`）；命令行输出这一期不翻译（§2.4）。字按 `CLAUDE.md`「写给用户看的文字」。
- 日志只记编号、原因、主机和端口，不记内容（规格 §4.1、§5.4）。
- 规格里标【我定的】的数字照抄，不改：3 次 × 30 秒、5 分钟、60 秒 / 10 分钟、3 次失败 / 24 小时、30 秒低于 50 KB/s、10 分钟、15 分钟、24 小时。
- 尽量不碰 `feat/rt-ring` 改的几处：`rust/service/src/chat/`、`rust/term/src/mask.rs`、`rust/canvas/src/derive/ring.rs`。C 要读 `chat/turns.rs` 只调用、不改。
- 每个 worktree 编到自己的 `rust/target`，不借 main 的。这台 Mac 是共用的：不并行跑重测试，长命令加 `nice -n 10`。
- 每件做完：`cargo test -p <改到的 crate>`、`cargo clippy --workspace --all-targets -- -D warnings`、Windows 交叉 clippy：`cargo clippy --target x86_64-pc-windows-gnu -p <改到的 crate>… --all-targets -- -D warnings`（`rapp-relay` 不在 Windows 门禁里，见 `scripts/check-windows.ps1` 的 `$excludes`）。

## Review Focus

1. **中心服务那台真的关了**：中继不报、自己试 3 次不通，要删掉；不能因为「另有出处」的判断写宽了永远留着（反目标第 1 条）。→ A1 `a_sink_heard_only_from_the_relay_is_dropped_after_three_misses`。
2. **名单抖动时各台换来换去**：正在用的那台还答 `health`，新出现一个编号更小的，不换；正在用的那台被删了，才换，并记一行。→ A3 `the_sink_in_use_is_kept_while_it_answers`。
3. **服务重启**：`state-sinks.json` 里的标记（中继给的、另有出处）重启后还在；老文件没有新字段也读得了。→ A1 `old_saved_files_still_load`。
4. **升级时有人正在打字**：60 秒内有按键就等，一直有按键到 10 分钟照装；读不到空闲时间不算在打字。→ B2 `a_host_device_waits_for_typing_to_stop_at_most_ten_minutes`。
5. **官网那份清单旧了**：官网的清单没有比本机新的版本时，还要问 GitHub，不能因为官网旧了就永远不升级。→ B1 `a_stale_first_manifest_does_not_hide_a_newer_one`。

---

## A：中心服务的名单不因一份空推送清空（R23，规格 §4）

### Task A1：名单里没有的不马上删，另有出处的不删

**Files:**
- Modify: `rust/service/src/sink.rs`

**Interfaces:**
- Produces:
  - `Saved` 加 `#[serde(default, skip_serializing_if = "Not::not")] other: bool`：这台的中心服务从中继以外的地方听说过（`StateSink`、分享列表）。
  - `Inner` 加 `other: BTreeSet<String>`、`unlisted: BTreeMap<String, u8>`（中继不报了、等着自己试的，值是连着不通的次数）。
  - `Sinks::relay_list(&self, list: &[(String, u16)], listed_hosts: &[String]) -> Vec<Say>`：中继以前报过、这次没有的：在 `other` 或 `listed_hosts`（`hosts.json` 里的编号）里的，只去掉中继标记，不删；其余的进 `unlisted`，不删。这次报了的从 `unlisted` 拿掉。返回值照旧是改了什么（这一步只会有 `on: true`）。
  - `Sinks::unlisted(&self) -> Vec<(String, u16)>`、`Sinks::probed(&self, id: &str, answered: bool) -> Option<u16>`：答了清零；不答加一，到 `PROBE_MISSES` 删掉并返回端口。
  - `pub const PROBE_EVERY: Duration = 30 s`、`pub const PROBE_MISSES: u8 = 3`。
  - `learn`、`change` 带出处的（`notice`、`shares`）同时记进 `other`；`forget` 把它从 `other`、`relayed`、`unlisted` 都拿掉。

- [ ] **Step 1: 写失败的测试**（`sink.rs` 的 `tests`）
  - `an_empty_relay_list_drops_nothing_at_once`：`relay_list(&[s("111111111", 8102)], &[])` 后 `relay_list(&[], &[])` 返回空，`remote()` 还有 111，`unlisted()` 是 `[s("111111111", 8102)]`。
  - `a_sink_heard_only_from_the_relay_is_dropped_after_three_misses`：同上，然后 `probed("111111111", false)` 两次都返回 None，第三次返回 `Some(8102)`，`remote()` 空了。
  - `an_answer_clears_the_misses`：不通、不通、通、不通、不通 → 还在。
  - `listed_again_is_no_longer_probed`：进了 `unlisted` 以后中继又报了它 → `unlisted()` 空。
  - `a_sink_with_another_source_is_kept`：先 `learn`（记进 `other`），再中继报、再中继不报 → 不进 `unlisted`，还在 `remote()`；`hosts.json` 里的编号同理（第二个参数）。
  - `old_saved_files_still_load`：写一份没有 `other` 字段的 `[{"id":"111111111","port":8102,"relay":true}]`，`load` 读得了；`learn` 过的重启后 `other` 还在。
  - 改掉现有的 `the_relay_list_adds_and_takes_back_only_its_own` 里「先别处听说、后中继报、中继不报就删」那一段：现在是留着（规格 §4.1「另有出处的不删」），在测试里写明这条改了、为什么。
- [ ] **Step 2: 跑测试，确认失败**：`cargo test -p rapp-service sink::`，新测试编不过或失败。
- [ ] **Step 3: 实现上面的 Interfaces**。`from_relay(state, list)` 把 `known_ids(&state.home).unwrap_or_default()` 作第二个参数传进去。
- [ ] **Step 4: 跑测试，确认通过**：`cargo test -p rapp-service sink::` 全过。
- [ ] **Step 5: 提交** `git commit -m "fix(sink): 中继名单里没有的中心服务先留着，另有出处的不删（可靠性 A1）"`

### Task A2：自己试，3 次不通才删；删和换都记原因

**Files:**
- Modify: `rust/service/src/sink.rs`、`rust/service/src/lib.rs`（或 `main` 里起任务的地方，照 `sink::spawn` 的起法）

**Interfaces:**
- Consumes: A1 的 `unlisted()`、`probed()`、`PROBE_EVERY`。
- Produces:
  - `pub(crate) async fn answers(state: &Arc<State>, id: &str, port: u16) -> bool`：`pipe::open(state, id, port)` 然后 `crate::outbox::send::connect`（它会问 `GET /v1/health` 并核对 `name == "rapp-state"`），整个最多 10 秒。
  - `pub fn spawn_probe(state: Arc<State>) -> JoinHandle<()>`：每 `PROBE_EVERY` 对 `unlisted()` 里的每一个一起试一次（`JoinSet`），按结果调 `probed`。被删的记 `state_sink {id, port, on:false, from:"relay", reason:"relay_gone_unreachable"}`。没有要试的就等 `subscribe()` 的变化，不空转。
  - 现有的删除都带上 `reason`：分享列表没了 → `unshared`；`StateSink on:false` → `told_off`；从 `hosts.json` 拿掉 → `taken_off`；送不到被回 `not shared`（`outbox` 的 `PumpEnd::Gone`）→ `unshared`。`logged` 多一个 `reason: Option<&str>` 参数。
  - 内部可测的部分写成 `async fn probe_round<F, Fut>(sinks: &Sinks, ask: F) -> Vec<(String, u16)>`（`ask(id, port) -> bool`），返回这一轮删掉的。

- [ ] **Step 1: 写失败的测试**
  - `probe_round_drops_after_three_rounds_without_an_answer`：`ask` 永远 false，三轮后返回 `[("111111111", 8102)]`，前两轮返回空。
  - `probe_round_keeps_one_that_answers`：`ask` 永远 true，十轮后还在。
  - `a_sink_in_hosts_json_is_never_probed`（规格 §11.1 第 3 条）：`relay_list` 第二个参数里有它，`probe_round` 的 `ask` 一次都没被调。
- [ ] **Step 2: 跑测试，确认失败**：`cargo test -p rapp-service sink::`。
- [ ] **Step 3: 实现**，并在服务启动处起 `spawn_probe`（prelogin 的只读实例不起）。
- [ ] **Step 4: 跑测试，确认通过**：`cargo test -p rapp-service`（整个 crate，确认 `logged` 改签名没弄坏别处）。
- [ ] **Step 5: 提交** `fix(sink): 中继不报的中心服务每 30 秒试一次，连着 3 次不通才删，删时记原因（可靠性 A2）`

### Task A3：正在用的那个只要还答就不换

**Files:**
- Modify: `rust/service/src/sink.rs`

**Interfaces:**
- Consumes: A2 的 `answers`。
- Produces:
  - `Inner` 加 `current: Option<Key>`，`Key` 是 `Local` 或 `Remote(String)`。`candidates` 不变（还是编号最小的在前）；`dest()` / `chosen()` 改成：`current` 还在候选里就返回它，否则返回第一个并把它记成 `current`。所有调 `dest` 的地方（outbox、who、center_doc、gather、own_name、companion）因此看到同一个，不用改它们。
  - `fn would_switch(&self, own_id) -> Option<(Key, Key)>`：编号最小的不是 `current` 时返回 (current, 最小的)。
  - 探测任务（A2 的 `spawn_probe`）每轮也看 `would_switch`：是 `Remote` 就 `answers` 一次，不答才 `switch_to(最小的)`；`Local` 一直算答（本机的由 companion 管）。`current` 被删了（`forget`、`probed` 删、`relay_list`）就自然落到最小的。
  - 每次换记 `state_sink_switch {from, to, reason}`，`reason` 是 `unreachable`（试了不答）或 `gone`（被删了）。
  - `ipc()` 每一项加 `relay: bool`（中继名单里有没有）和 `kept: bool`（在 `unlisted` 里、靠自己试留着的），给 D 的体检用。

- [ ] **Step 1: 写失败的测试**
  - `the_sink_in_use_is_kept_while_it_answers`（规格 §11.1 第 5 条）：只有 222 时 `dest` 是 222；再 `learn("111111111")`：`dest` 还是 222，`would_switch` 是 `Some((222, 111))`；`switch_to(111)` 以后是 111。
  - `a_sink_that_is_dropped_hands_over_to_the_smallest`：在用 222、还有 111，`forget("222222222")` → `dest` 是 111。
  - `ipc_says_which_are_on_the_relay_list`：`relay`、`kept` 两个字段的值。
  - 现有的 `the_smallest_id_wins` 要改：它先 learn 222 再 learn 111 并期望 111。改成先算一次 `dest` 之前就把两个都 learn 进去（没用过的时候照旧取最小的），在测试里写明为什么。
- [ ] **Step 2: 跑测试，确认失败**。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑测试，确认通过**：`cargo test -p rapp-service`。
- [ ] **Step 5: 提交** `fix(sink): 在用的中心服务还答就不换，换时记一行（可靠性 A3）`

### Task A4：每 5 分钟向中继再要一次名单

**Files:**
- Modify: `rust/service/src/relay_link.rs`

**Interfaces:**
- Produces: `const CENTER_AGAIN: Duration = 300 s`。`session` 的循环里多一个 `interval(CENTER_AGAIN)`（第一下跳过）：`said.is_some()` 时再 `say_center(state, conn, state.sinks.local())`。不改协议：`center` 本来就是「顺带要名单」（`say_center` 的注释）。老中继对重复的 `center` 不回名单，那就只是白发一次；新中继（A5）会回。

- [ ] **Step 1: 写失败的测试**：把「下一次再要的时刻」写成纯函数 `fn center_due(last: Instant, now: Instant) -> bool`，测 299 秒 false、300 秒 true。（整条连接的端到端在 A5 的中继测试里验。）
- [ ] **Step 2–4:** 跑失败 → 实现 → `cargo test -p rapp-service relay_link` 通过。
- [ ] **Step 5: 提交** `fix(relay-link): 每 5 分钟向中继再报一次 center，丢了的名单补得回来（可靠性 A4）`

### Task A5：中继这一侧：注册时不推少了的名单；重复的 center 回名单；推送失败重试

**Files:**
- Modify: `rust/relay/src/server.rs`
- Test: `rust/relay/tests/tenants.rs`（照现有的 `the_center_list_goes_to_those_that_asked`、`centers()` 帮手）
- Modify: `docs/superpowers/specs/2026-11-13-rapp-relay-design.md` §8（一句）

**Interfaces:**
- `register` 里：注册的这条连接还没发过 `center`（`on.centers` 里没有它的 key）就不调 `push_centers`。理由：这时候算出来的名单只会因为它「还没报」而少了它；它接着发 `center` 时会推。
- `Req::Center`：改成 `push_centers(&tenant, Some(peer.clone()))`，不管是不是第一次：名单没变时也回给这一个发问的。
- `push_centers` 和它用的推送：失败后隔 1 秒、3 秒、10 秒重试（`const PUSH_RETRY: [Duration; 3]`），三次都不成记一行 `Lvl::Warn` `push_failed {fp, error, tries: 4}`。重试前看这条连接是不是已经关了（关了就不试）；重试推的还是同一个 `seq`，设备只认更大的 `seq`，晚到的旧名单被它自己丢掉。

- [ ] **Step 1: 写失败的测试**（`tenants.rs`）
  - `a_reconnect_does_not_push_a_list_without_the_center`（规格 §11.1 第 6 条）：甲报 center、乙在听；甲开一条新连接注册（旧的还没断），乙在 2 秒内收不到少了甲的名单；甲在新连接上报 center 后，乙看到的名单里有甲。
  - `asking_again_gets_the_list_again`：同一条连接第二次发 `center`，它自己收到一份名单（`seq` 更大）。
  - 重试：把「下一次重试隔多久」写成 `fn retry_after(try_no: usize) -> Option<Duration>`，测 1/3/10 秒、第 4 次 None。（真把推送弄失败太难造，规格要的是行为，用这条加代码评审。）
- [ ] **Step 2–4:** 跑失败 → 实现 → `cargo test -p rapp-relay` 全过（`soak`、`bench` 这类慢测试照现有的 `#[ignore]` 不跑）。
- [ ] **Step 5:** relay 规格 §8 加一句：「`centers` 推送：注册时不推少了它自己的名单；同一条连接重复的 `center` 也回一份；推送失败隔 1、3、10 秒重试（可靠性第 1 步 A）。」
- [ ] **Step 6: 提交** `fix(relay): 注册时不推少了的中心服务名单，重复的 center 回名单，推送失败重试（可靠性 A5）`
- 中继镜像**不发布**：在报告里写明要重新发镜像、东家要重新部署（照 `docker/relay/README.md`）。

### Task A6：迷宫读不到职责时用本机 24 小时内的那份

**Files:**
- Modify: `rust/service/src/host/maze/run.rs`
- Modify: `docs/superpowers/specs/2026-12-20-rapp-host-roles-maze-design.md` §6

**Interfaces:**
- Produces: Host 目录下 `.rapp-host/maze-roles.json`：`{"at": <秒>, "pm": [项目…], "dreamer": bool}`（读到 `context` 时整份写，字段照 `run.rs` 里现成的「是不是项目经理、管哪些项目、是不是畅想家」）。`const ROLES_FRESH: u64 = 24 * 3600`。
  - `fn roles_fallback(saved: Option<SavedRoles>, now: u64) -> Option<Roles>`：`now - at <= ROLES_FRESH` 才用。
  - `owner-seen` 读不到时照现在的规矩（当东家在），不用旧数；这一条不改代码，只加测试钉住。

- [ ] **Step 1: 写失败的测试**（规格 §11.1 第 7 条）：`roles_are_kept_for_a_day`（23 小时用、25 小时不用、从没有过不用）；`a_read_writes_the_roles`（读到一次以后文件在、内容对）；`owner_seen_is_never_taken_from_an_old_read`。
- [ ] **Step 2–4:** 跑失败 → 实现 → `cargo test -p rapp-service maze` 通过。
- [ ] **Step 5:** 迷宫规格 §6 加一句：「读不到中心服务时：先用本机最近一次读到的职责（24 小时内，`.rapp-host/maze-roles.json`），再没有才不进迷宫。东家上次动静不用旧数。」
- [ ] **Step 6: 提交** `fix(maze): 读不到中心服务时用本机 24 小时内的职责（可靠性 A6）`

---

## B：例行升级不经过 Host（R22，规格 §5）

### Task B1：清单的 `urls`、`host`；换来源接着下；清单两处取；系统代理

**Files:**
- Modify: `rust/update/src/lib.rs`（`Manifest`、`Asset`、解析、`Cache`）、`rust/update/src/fetch.rs`（下载、取清单）
- Create: `rust/update/src/proxy.rs`（读系统代理）

**Interfaces:**
- Produces:
  - `Asset` 加 `urls: Vec<String>`：解析时先放 `url`，再放 `urls` 里不重复的；每个都要 `https://`（不是的丢掉，不让整份清单失败）。`Manifest` 加 `host: Option<String>`（去掉首尾空白，空串算没有，最多 200 字）。
  - `Cache` 记下 `host: Option<String>` 和它属于的 `host_version`，新版本起来以后 B2 要读。
  - `pub const MANIFEST_URLS: &[&str]`：先官网 `https://<官网域名>/update/latest.json`（域名照 `website/cloudflare.config.ts`；Windows 照现有的分开用 `update-windows` 那份，官网对应 `/update/windows/latest.json`），再 `DEFAULT_URL`。
  - `pub fn fetch_manifest_any(r, urls, cache_dir, platform, proxy, current) -> Result<Option<Manifest>, String>`：按先后取；取到一份**比 `current` 新**的就用；取到了但不比 `current` 新，记下来接着问下一个；都问完了返回最新的那份，都失败返回最后一个错误。
  - 下载：`download_with_proxy` 改成按 `asset.urls` 先后试；curl 加 `--speed-limit 51200 --speed-time 30` 和 `-C -`（接着 `.part` 下）；退出码 28（太慢、超时）或连不上就换下一个地址，`.part` 留着接着下；都不行这一轮失败（`Failure` 照旧），下一轮从头一个试。最后照旧核对 `sha256`，不对就删 `.part`。
  - `pub fn system_proxy(r: &dyn Runner) -> Option<String>`（`proxy.rs`）：macOS 跑 `scutil --proxy`，解析 `HTTPSEnable : 1`、`HTTPSProxy`、`HTTPSPort`（没有就看 HTTP 那三项，再没有看 `SOCKSEnable` → `socks5h://`）；Windows 跑 `reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings"`，看 `ProxyEnable 0x1` 和 `ProxyServer`（`host:port` 或 `https=host:port;…`）；Linux 读环境变量 `HTTPS_PROXY` / `https_proxy`。结果过一遍 `validate_proxy`。解析写成两个纯函数 `parse_scutil(out: &str)`、`parse_win_proxy(out: &str)`，好测。
  - 选代理：`rapp update proxy` 设过的优先；没设过用 `system_proxy`。在服务那一侧（B2）记一行 `update_proxy {from: "system"|"set", host, port}`。

- [ ] **Step 1: 写失败的测试**（`lib.rs`、`fetch.rs`、`proxy.rs` 的 tests，用现有的 `FakeRunner`）
  - `urls_are_tried_after_url_and_old_manifests_still_parse`：只有 `url` 的清单照旧；`urls` 里有 `http://` 的被丢掉。
  - `the_host_line_is_optional`：有、没有、空串三种。
  - `a_slow_first_source_hands_over_and_resumes`（规格 §11.1 第 11 条）：假 curl 对第一个地址退出 28 并写了一半 `.part`，第二个地址的调用带 `-C -`，最后 `sha256` 对。两个都 28：返回 `Failure`。
  - `a_stale_first_manifest_does_not_hide_a_newer_one`：官网的清单是本机版本，GitHub 的更新 → 用 GitHub 的；官网取不到 → 用 GitHub 的；官网更新 → 不问 GitHub（假 runner 只被调了一次）。
  - `scutil_output_gives_the_proxy`、`windows_proxy_settings_give_the_proxy`、`no_proxy_when_disabled`（规格 §11.1 第 13 条的「假的系统代理来源」）。
- [ ] **Step 2: 跑测试，确认失败**：`cargo test -p rapp-update`。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑测试，确认通过**：`cargo test -p rapp-update` 全过（现有测试不改断言）。
- [ ] **Step 5: 提交** `feat(update): 清单加 urls 和 host，慢了换来源接着下，清单先问官网，读系统代理（可靠性 B1）`

### Task B2：有 Host 的设备由本机服务自己装；装完告诉 Host；失败告诉东家

**Files:**
- Modify: `rust/service/src/update.rs`、`rust/service/src/host/component.rs`、`rust/patrol/src/round.rs`（只在要复用 `tell_version` 的记法时）

**Interfaces:**
- Consumes: B1 的 `fetch_manifest_any`、`system_proxy`、`Cache.host`。
- Produces:
  - `update.rs`：`host_waits(state)` 为真时，`run` 的 idle 那一下改走 `try_host(state, o)`：下载好（`ready`）就装，**不等「没人在用」**；只看打字：`fn typing(state, o) -> bool` = 最近 60 秒有远程操作（`state.activity.quiet_for(60 s)` 为假）或本机 HID 空闲不到 60 秒（读不到算没打字）。第一次因为打字没装时记下时刻，之后 10 分钟到了照装。装的路和 `rapp update --yes` 一样（`apply` 用的那段：关界面、换版本、重开界面）。常量 `HOST_TYPING_QUIET = 60 s`、`HOST_TYPING_MAX = 600 s`。
  - 失败计数：`UpdState` 加 `fails: u32`、`first_seen: Option<u64>`（这个 `latest` 第一次看到的时刻，存进 cache，重启不丢）。下载或安装失败 `fails += 1`；`fails >= 3` 或 `now - first_seen >= 24 h` 且还没装上：发一条「需要你」，键 `host-update-failed`，话「这台没能升级到 <版本>：<原因>」（带代码 `upd_host_failed`），同一个版本只发一次（记在 cache 的 `failed_told`）。装上了收回。发「需要你」的路用 Host 组件现在发提醒的那条（`component.rs` 的 `emit`）。
  - `component.rs`：`new_version` 不再排叫醒、不再调 `tell_version` 去叫 Host 运行 `rapp update`。改成 `after_upgrade`：本机服务起来以后，cache 里 `host_version == 正在跑的版本` 且 `host` 有字，用 `round::tell_version` 同样的记法（同一个版本只说一次）排一条叫醒：`巡检：已升级到 <版本>。要你做：<那句话>`。没有 `host` 什么都不说。
  - 没开 Host 组件的设备：`try_auto` 一行不改。

- [ ] **Step 1: 写失败的测试**（规格 §11.1 第 8、9、10、12、14 条）
  - `a_host_device_installs_without_waking_the_host`：`host_waits` 为真、清单没有 `host`：装了（用 `fake.rs` 的假 runner / 假 switcher 看到换版本被调了），Host 的叫醒队列（`round::wakes`）是空的。
  - `a_host_line_wakes_the_host_once`：cache 里有 `host`、版本对得上：排了一条，话里有那句；再来一次不排。
  - `a_host_device_waits_for_typing_to_stop_at_most_ten_minutes`：注入时钟和打字信号：30 秒前有按键不装；停了 60 秒装；一直有按键，第一次没装后 600 秒照装；读不到空闲时间照装。
  - `three_failures_tell_the_owner_once`：失败 3 次出一条，第 4 次不出；换了一个新版本又能出。
  - `a_day_without_installing_tells_the_owner`：`first_seen` 是 24 小时前、没失败过 → 出一条。
  - 不改现有的 `try_auto` 测试；跑一遍确认都过。
- [ ] **Step 2: 跑测试，确认失败**：`cargo test -p rapp-service update`、`cargo test -p rapp-service host::component`。
- [ ] **Step 3: 实现**。打字信号和时钟用参数传进纯函数 `fn host_install_now(ready_at: u64, typing: bool, first_waited: Option<u64>, now: u64) -> bool`，异步那一层只取值。
- [ ] **Step 4: 跑测试，确认通过**：`cargo test -p rapp-service`、`cargo test -p rapp-patrol`。
- [ ] **Step 5: 提交** `feat(update): 有 Host 的设备由本机服务自己装，装完按清单的 host 告诉 Host，装不上告诉东家（可靠性 B2）`

### Task B3：发版带 `host` 那句、官网放一份清单；技能和文档

**Files:**
- Modify: `scripts/lib/release.sh`（`write_manifest`）、`scripts/package-macos.sh`、`scripts/package-windows.ps1`（写清单的地方）
- Modify: `website/build.mjs`（有 `website/update/latest.json` 就原样拷进 `dist/update/`；Windows 那份同理）
- Modify: `integrations/host/rapp-host-patrol.md`、`rust/patrol/src/install.rs` 的 `SHIPPED`
- Modify: `docs/superpowers/specs/2026-12-10-rapp-host-cli-design.md`、`docs/superpowers/specs/2026-11-12-rapp-online-update-design.md`
- Modify: `CLAUDE.md`「发版 session」第 3、5 步各一句

**Interfaces:**
- 打包：环境变量 `RAPP_HOST_NOTE`（一句话）有值就写进清单的 `host`；没有就不写这个字段。`urls` 这一期只写 GitHub 一个（第二个存放处要东家开通，规格 §14），不写 `urls` 字段。
- 官网：发版第 5 步把 `dist/latest.json` 拷成 `website/update/latest.json` 再 build。没拷也不出事：客户端取不到官网的就问 GitHub（B1）。
- 巡检技能：「新版本发布了，运行 rapp update」那一段换成「升级由 rApp 自己做；收到『已升级到 …。要你做：…』才动手。你自己加过定时任务 `rapp-update` 的，删掉它（`rapp host cron rm`）。」改完 `SHIPPED` 加上新摘要（`the_skills_are_shipped` 会提醒）。

- [ ] **Step 1:** 跑 `website` 的测试（`cd website && node --test`）和 `scripts/test-package.sh` 里清单那一段（如果能单独跑），先看现状。
- [ ] **Step 2:** 加测试：`website/releases.test.mjs` 或新的 `build` 测试里一条「有 `update/latest.json` 就出现在 dist」；`release.sh` 的 `write_manifest` 有现成测试就加「有 `RAPP_HOST_NOTE` 时有 `host`」。
- [ ] **Step 3:** 实现；改技能、改 `SHIPPED`、改三份文档和 `CLAUDE.md`。
- [ ] **Step 4:** `cargo test -p rapp-patrol`、website 测试通过。
- [ ] **Step 5: 提交** `feat(release): 清单可以带给 Host 的一句话，官网放一份清单；巡检技能不再让 Host 运行 rapp update（可靠性 B3）`

---

## C：卡住告警（R24，规格 §6）

### Task C1：算「这一轮在干活多久、起因是哪句」；兜底 15 分钟；设置项

**Files:**
- Modify: `rust/service/src/host/plan.rs`、`rust/patrol/src/config.rs`

**Interfaces:**
- Produces:
  - `WAKE_WORKING_MAX` 改成 `15 * 60`；现有测试里 29/31 分钟的断言跟着改成 14/16 分钟（规格 §11.1 第 18 条）。
  - `pub fn working_for(row: &TermRow, now: u64) -> Option<u64>`：Host 终端 `ps.state == WORKING` 时 `now - since`，否则 None。
  - `rapp-host.json` 加 `"stuck_minutes": 10`（`config.rs`，可以没有，默认 10，0 是关；实现时从 `stuckMinutes` 改成下划线，和文件里 `every_minutes` 等别的键一致）。`rapp_patrol::config::Config` 里叫 `stuck_minutes: u64`（`HostCfg` 是组件自己的设置，不读这个文件）。
  - `pub(crate) fn turn_cause(state: &State, term: &str, since: u64) -> Option<String>`（放 `host/plan.rs` 旁边，或新文件 `host/stuck.rs`）：取终端历史里这一轮的输入，照圆桌用的同一份（调 `chat::turns` 现成的函数，不改 `chat/`），去掉来源标记，最多 60 个字（按字符数，超了截断加「…」）；密钥照终端历史现有的打码；取不到 None。

- [ ] **Step 1: 写失败的测试**：`working_for_counts_from_since`（在干活 660 秒 → `Some(660)`；空闲 → None）；`stuck_minutes_defaults_to_ten`（没写、写 0、写 25）；`the_cause_is_cut_at_sixty_chars`。
- [ ] **Step 2–4:** 跑失败 → 实现 → `cargo test -p rapp-service host::plan`、`cargo test -p rapp-patrol config` 通过。
- [ ] **Step 5: 提交** `feat(host): 算 Host 这一轮在干活多久和起因，叫醒兜底缩到 15 分钟（可靠性 C1）`

### Task C2：卡住了告诉东家一次，这一轮结束收回

**Files:**
- Modify: `rust/service/src/host/component.rs`

**Interfaces:**
- Consumes: C1 的 `working_for`、`turn_cause`、`stuck_minutes`。
- Produces:
  - 键 `const STUCK_KEY: &str = "host-stuck-turn"`（和 `host-say-stuck` 同一种发法，另起一个键）。
  - `fn stuck_notice(name: &str, mins: u64, cause: Option<&str>) -> Value`：level `ask`，话「<Host 名字> 这一轮已经 <N> 分钟了：<起因>」（没有起因就只到「分钟了」），代码 `host_stuck_turn`，参数 `name`、`mins`、`cause`。三语照三语规格加进 l10n 表。
  - 组件每次 `look`：`working_for >= stuck_minutes * 60` 且这一轮（按 `seq`）没发过 → 发；记下 `stuck_told: Option<u64 /*seq*/>`。状态号变了、或不再在干活 → 发 `clear` 收回，清掉记录。`stuck_minutes == 0` 不发。

- [ ] **Step 1: 写失败的测试**（规格 §11.1 第 15、16 条）：把判断写成纯函数 `fn stuck_step(told: Option<u64>, row: Option<&TermRow>, now: u64, minutes: u64) -> (Option<u64>, StuckSay)`（`StuckSay::{Nothing, Tell{mins}, Clear}`）：11 分钟 → Tell；同一 `seq` 再来 → Nothing；`seq` 变了 → Clear；`minutes = 0` → Nothing；`stuck_notice` 的文字和代码。
- [ ] **Step 2–4:** 跑失败 → 实现 → `cargo test -p rapp-service host::component` 通过。
- [ ] **Step 5: 提交** `feat(host): Host 一轮干太久提醒东家一次，这一轮结束收回（可靠性 C2）`

### Task C3：送话被拒时说清多久、起因

**Files:**
- Modify: `rust/service/src/host/send.rs`、`rust/cli/src/host.rs`
- Modify: `docs/superpowers/specs/2026-12-13-rapp-host-send-design.md` §4（一句）

**Interfaces:**
- Consumes: C1 的 `working_for`、`turn_cause`。
- Produces:
  - 因为 `WORKING` 被拒时，回复多 `working_secs: u64`、`working_on: Option<String>`（不管有没有超过 10 分钟都带）。
  - 命令行的话：「Host 在忙，现在不收：这一轮已经 <N> 分钟，起因是「<起因>」。加 --wait 秒 可以等它停下」。不到 1 分钟写「不到 1 分钟」；没有起因就去掉「，起因是…」。`--json` 原样带这两个字段。

- [ ] **Step 1: 写失败的测试**（规格 §11.1 第 17 条）：`send.rs` 里一条，Host 在干活 720 秒被拒，回复有 `working_secs: 720`、`working_on`；`cli/src/host.rs` 里一条，拼出来的话和上面一字不差。
- [ ] **Step 2–4:** 跑失败 → 实现 → `cargo test -p rapp-service host::send`、`cargo test -p rapp-cli host` 通过。
- [ ] **Step 5:** host-send 规格 §4 加一句：「因为在干活被拒时带 `working_secs`、`working_on`（可靠性第 1 步 C）。」
- [ ] **Step 6: 提交** `feat(host-send): 被拒时说 Host 这一轮多久了、起因是哪句（可靠性 C3）`

---

## D–G：下一轮（这一轮不做）

每件开工前，先按那时的代码把下面的提纲细化成 A–C 这样的步骤，写回本计划。

- **D 体检 `rapp doctor`**（规格 §7）：D1 `rust/cli/src/doctor.rs` 不做 IO 的判断函数 + 检查表（规格 §7.2 十一项）+ `--json` + 退出码 0/8/1/2；D2 `Ping` 回复加 `v`、`now`（`rust/service/src/peer.rs`）和 `--net`；IPC `state` 的 `relay`、`kept` 已由 A3 加好。验收规格 §11.1 第 19–25 条。
- **E 技能自动更新**（规格 §8）：E1 `rust/patrol/src/install.rs` 加「只换自己写的」入口和 `skills_state`，六种情况各一条测试；E2 本机服务启动、Host 组件打开、换 AI 程序时调；下一次叫醒捎一句；E3 `rapp host status` 的「技能」一段和 D 的 `host_skills` 一行。验收第 26–29 条。
- **F 中心服务备份**（规格 §9）：F1 `services/center` 的 `/v1/backup?tier=`、`/v1/backup/held`、`health.backup`、分档表和 `api/backup.md`；F2 本机服务定时取、留份数、两个开关；F3 `rapp center backup …`、`rapp center restore`（换 `store`）；F4 逐块核对恢复后补不补得回来，写回规格 §13。验收第 30–34 条。
- **G 找得到 Host**（规格 §10）：G1 先查五种工具的官方文档并上真机试（结论写回规格 §13）；G2 `rust/term/src/ai_start.rs` 的表、五个条件、`local/term.json` 的 `hostHint` 和自定义行；G3 `rapp --help` 头三行（1 秒）；G4 `integrations/` 两个说明文件。验收第 35–40 条。

## 收尾（A、B、C 做完）

- [ ] 全量：`cargo test --workspace --no-fail-fast`（`nice -n 10`）、`cargo clippy --workspace --all-targets -- -D warnings`、Windows 交叉 clippy。动了 Dart 才跑 `flutter analyze` + `flutter test`（A–C 预计不动）。
- [ ] `tasks/todo.md` 加一节「可靠性第 1 步（2026-12-19-rapp-reliability-step1-design.md）真机检查」：规格 §11.2 里 A、B、C 的三条；升级提醒 SF-261214-03 那一节的真机检查标成被 B 取代。
- [ ] Windows 包：照 `/Users/bruce/rapp/agent/250068177/crew/rt-metric-win/` 的样子（bundle + README + sha256），放 `crew/reliability-1-win/`；写不进放 `/Users/bruce/git/rapp/.crew-out/rel-1/`。
- [ ] 报告 `crew/rel-1-report.md`：做了什么、提交号、测试结果、碰没碰 `feat/rt-ring` 那几处、中继镜像要发、要东家定的事。
