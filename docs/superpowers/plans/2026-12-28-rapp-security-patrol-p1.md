# 安全巡检第 1 期 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在汇总的那台电脑上打 `rapp sec scan`（或拿管理员导出的中继审计跑 `--relay-audit`），就能指认出 12-28 那种锁定事件：哪台设备、从哪个 IP、连了哪个不存在的编号、几次、锁了几波。

**Architecture:** 新 crate `rust/sec`（rapp-sec）放两块纯代码：把中继审计行算成「本家摘要」（`digest`），和在摘要上跑规则、合并成发现（`rules`、`finding`）。中继在内存里给每家留 48 小时的 `Tally`，用新请求 `audit_digest` 回本家摘要；service 的 sec 模块骨架经现有的出站中继连接问摘要、跑规则；CLI 的 `rapp sec scan` 走 IPC，`--relay-audit` 直接在 CLI 里读文件。hub 不再把 unknown id 改写成离线，并在连着两次 unknown id 后 1 小时内不经中继探测它。

**Tech Stack:** Rust（serde、serde_json、sha2），tokio，现有的 rapp-relay / rapp-conn / rapp-service / rapp-cli / rapp-hub。

**Spec:** `docs/superpowers/specs/2026-12-28-rapp-security-patrol-design.md`（东家 12-28 按推荐拍板 Q1–Q5）

## Global Constraints

- 第 1 期范围照规格第 9 节：中继 audit_digest + lockout/revoked 进本家审计 + Q2 选 A；hub 7.3 的 1～3（不含界面）；rust/sec；service sec 骨架只接中继摘要；CLI `rapp sec scan [--since] [--json] [--relay-audit <文件>]`；规则 L1、L2、L4、A3。
- 不做：吊销按钮（Q1，第 4 期）、锁屏推送（Q4）、IP 地区（Q3：只比 IP 前两段）、运营者全站巡检（Q5）、GUI、小弟、基线、时间表、租约、emit。
- 发现里的 IP、设备名、fp 只在本机输出（本机终端、本机 IPC）；不进中心服务、emit、大群、who。第 1 期没有任何往外送发现的代码。
- 兼容：老中继不认识 audit_digest（回 `bad request`）时 scan 照跑完，`coverage` 写「中继还没升级，查不到中继那边」，退出码 0。老设备连新中继不受影响（不发新请求就没有新行为；Q2 只是少锁了 IP）。
- audit_digest 参数：`since` 分钟数，最多 2880（48 小时）；`cursor` 可选。每台设备每分钟 2 次，超了回 `limit`。只回发起方自己这一家。
- 摘要分组：（10 分钟一格, 事件, 结果, fp, 公网 IP（去掉端口）, to）计数。
- 门槛：L1 同一 fp 连同一编号 unknown id / bad id 10 分钟内 5 次或触发 lockout；A3 同一 fp 10 分钟内 5 个以上不同编号失败；L2 有一次 lockout 或 locked… 就报；L4 有一台不认得的设备 enroll ok 就报。程度见规格 4.1、4.2。
- 锁了几波（4.7）：同一把钥匙上，后一条 lockout 落在前一次锁到期后 120 秒内算同一波。
- 发现编号（4.4）：sha256(「规则|主体|日期」) 的十六进制前 12 位；主体是 fp 前 8 位（没有就 IP 前两段）；日期是第一次出现的 UTC 日期；合并时用最严重的那条规则，一样严重取编号小的。
- 文档里的图用 Mermaid：flowchart TD，标签加双引号，标签里不放双引号和竖线，换行用 <br/>，不用 classDef。
- 每个 worktree 用自己的 rust/target。不改版本号，不推送，不发版。

## Review Focus

1. 导出文件里混着别家的行和中继级的行：只算本家；中继级 lockout 按 IP 和时间配本家 connect 的 from 才算本家（Task 2 `export_picks_only_this_tenant`）。
2. 导出文件里有坏行、空行、非 JSON：跳过，不报错（Task 2 `export_skips_junk_lines`）。
3. 摘要分页：组太多时 `truncated` + `cursor`，第二页接着给，不重复不丢（Task 1 `digest_pages_with_cursor`）。
4. 中继重启后摘要不丢：启动时从两天的本家审计重建（Task 3 `digest_survives_restart`）。
5. 手机醒来探测 6 台自家主机（offline / ok）不能触发 A3 或 L1（Task 2 `a3_ignores_wakeup_probes`）。

---

## 文件结构

| 文件 | 做什么 |
|---|---|
| `rust/sec/src/lib.rs` | 导出模块；`scan(&Digest, &Known) -> Report` |
| `rust/sec/src/time.rs` | RFC 3339 UTC 和秒数互转、10 分钟取整（不引 chrono） |
| `rust/sec/src/digest.rs` | `Digest`、`Group`、`Device`、`Enroll`、`Lockout`、`Revoked`；`Tally`（中继内存计数）；`from_export`（管理员导出） |
| `rust/sec/src/rules.rs` | L1、L2、L4、A3，锁定分波 |
| `rust/sec/src/finding.rs` | `Finding`、`Report`、编号、合并、文字输出 |
| `rust/sec/tests/today.rs` | 验收第 1 条、第 14 条 |
| `rust/wire/src/msg.rs` | `Req::AuditDigest { since, cursor }` |
| `rust/relay/src/audit.rs` | 本家行同时喂给 `Tally`；启动时重建；`digest()` |
| `rust/relay/src/server.rs` | 处理 audit_digest；lockout 和 revoked 进本家审计；Q2-A 只锁 fp 钥匙；features 加 `audit_digest` |
| `rust/relay/tests/digest.rs` | 验收第 4、15 条，限流、重启、兼容 |
| `rust/conn/src/relay.rs`、`rust/conn/src/dial.rs` | `RelayConn::audit_digest`、`Outbound::audit_digest`（回复上限 1 MiB） |
| `rust/service/src/sec.rs` | IPC `sec_scan`：问摘要、配本机的设备名、跑规则 |
| `rust/cli/src/sec.rs` | `rapp sec scan` 解析和输出；`--relay-audit` 本地跑 |
| `rust/hub/src/link.rs`（子 agent） | 规格 7.3 的 1～3 |

```mermaid
flowchart TD
  A["中继审计行<br/>本家 + 中继级"] --> T["Tally<br/>中继内存 48 小时"]
  T --> D["audit_digest 回复<br/>本家摘要"]
  X["管理员导出的文件"] --> E["from_export"]
  D --> R["rules: L1 L2 L4 A3"]
  E --> R
  R --> F["合并成发现<br/>编号 + 程度 + 后果"]
  F --> C["rapp sec scan<br/>本机终端或 --json"]
```

---

### Task 1: rust/sec 的摘要和 Tally

**Files:** Create `rust/sec/Cargo.toml`、`src/lib.rs`、`src/time.rs`、`src/digest.rs`；Modify `rust/Cargo.toml`（members 加 `sec`，workspace.dependencies 加 `rapp-sec = { path = "sec" }`）。

**Interfaces — Produces:**
- `time::parse(s: &str) -> Option<u64>`（秒）、`time::format(secs: u64) -> String`（`2026-12-28T06:10:00Z`）、`time::bucket(secs) -> u64`（向下取 600 秒整）
- `digest::ip_of(from: &str) -> String`（去端口，IPv6 去方括号）、`digest::ip2(ip) -> String`（IPv4 `27.38.x.x`；IPv6 前 3 组 + `::x`）
- `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)] struct Digest { groups: Vec<Group>, devices: Vec<Device>, enrolls: Vec<Enroll>, lockouts: Vec<Lockout>, revoked: Vec<Revoked>, cursor: Option<String>, truncated: bool }`
- `Group { t: String, ev: String, result: String, fp: String, ip: String, to: Option<String>, n: u64 }`；`Device { fp, id: Option<String>, enrolled_at: Option<String>, revoked: bool }`；`Enroll { t, fp, ip, result }`；`Lockout { t, kind: String /* fp|ip */, fp: Option<String>, ip: Option<String>, secs: u64 }`；`Revoked { t, fp, ip }`
- `Tally::default()`、`Tally::add(&mut self, line: &Value)`（认 register / connect / relayed / enroll / lockout / revoked / device_moved，别的忽略）、`Tally::prune(&mut self, now: u64)`（丢 48 小时前的）、`Tally::digest(&self, since: u64, cursor: Option<&str>, page: usize) -> Digest`（devices 由调用方填）
- `pub const KEEP_SECS: u64 = 172_800; pub const PAGE: usize = 2000;`

- [ ] 写测试：`time_round_trips`（`parse("2026-12-28T06:12:34.567Z") == Some(1798438354)`，format 回去；坏串 None）；`ip_of_strips_port`（`27.38.1.2:5000` → `27.38.1.2`，`[2408:8000::1]:5` → `2408:8000::1`）；`tally_groups_by_ten_minutes`（同一 fp 同一 to 在 06:12 和 06:19 各 1 条 unknown id → 一组 n=2，06:21 另一组）；`digest_pages_with_cursor`（2500 组，page=2000：第一页 2000 组 truncated、cursor 有值，第二页 500 组，两页合起来等于全部）；`tally_prunes_after_48h`。
- [ ] 跑 `cargo test -p rapp-sec` 看失败；实现；再跑通过。
- [ ] Commit：`feat(sec): 新 crate rapp-sec：中继审计算成本家摘要`

### Task 2: 规则、合并、导出文件

**Files:** Create `rust/sec/src/rules.rs`、`src/finding.rs`、`tests/today.rs`；Modify `src/digest.rs`（`from_export`）、`src/lib.rs`。

**Interfaces:**
- Consumes: Task 1 的 `Digest`。
- Produces:
  - `digest::from_export(lines: &[Value], tenant: Option<&str>) -> Result<(Digest, String), String>`：返回摘要和选中的租户。tenant 为 None 时文件里只有一家就用它，几家就报错「导出文件里有几家，用 --tenant 指定」。devices 由 register 行（结果 new / ok / replaced）得出 fp→id，enrolled_at 取这个 fp 第一次 enroll ok 的时间（文件里没有就 None）。中继级 lockout：key `fp:<fp>` 而 fp 属于本家 → kind fp；key `ip:<ip>` 或裸 IP，在前后 10 分钟内有本家 connect/relayed 从这个 IP 来 → kind ip；别的丢掉。
  - `struct Known { pub names: HashMap<String /*id*/, String>, pub mine: HashSet<String /*fp*/> , pub since: u64 }`：`mine` 是本机认得的 fp；另外 devices 里 enrolled_at 早于 `since`（或没有）、而且这次没在窗口里 enroll ok 的也算认得的。
  - `Finding`（规格 6.1，serde，字段：`id, rule: Vec<String>, level: String /*高|中|低*/, title, subject: Subject { id: Option<String>, name: Option<String>, fp8: Option<String>, mine: bool }, from: Option<From { ip, ip2 }>, target: Option<String>, count: u64, first: String, last: String, effect: Option<Effect { waves: u32, max_secs: u64, total_secs: u64, hit: Vec<Subject>, other_cause: bool }>, evidence: Vec<Evidence { source, date, n }>, fix: Option<String>, actions: Vec<String>, state: String /*新*/`）
  - `Report { findings: Vec<Finding>, coverage: Vec<String> }`；`pub fn scan(d: &Digest, k: &Known, source: &str) -> Report`；`Report::text(&self) -> String`（草图一的样子，完整 IP）
  - `rules::waves(lockouts: &[&Lockout]) -> Vec<Wave { start: u64, max_secs: u64, total_secs: u64 }>`
- 程度：L1 认得的 → 中，标题「多半是设置错了」，fix「在这台设备上打开设备列表，删掉这个编号，或者重新添加那台电脑」；不认得的 → 高。L2 锁 IP → 中，列出 locked 的其他自家设备，起因找得到就并进 L1；起因不是本家设备（同 IP 上有 locked 而没有本家 L1）→ 一条中，`effect.other_cause = true`，标题「同一个公网 IP 上别的连接出错（不是你家的设备）」。L4 → 高，actions 第一个「是我加的」。A3 → 高（扫编号），和同一 fp 的 L1 合并。

- [ ] 写测试（`tests/today.rs`）：`today_is_one_finding`——造本家导出：iPhoneDuo（id 938893344，fp 以 `9388` 开头的 64 位十六进制）先 register ok；从 27.38.10.20 连不存在的 `512345678`，06:12–08:03 分 4 段失败（每段 5 次 unknown id 后锁，再失败几次，锁翻倍），段与段之间 Brece M4 从同一 IP 连成功；中继级 lockout 的 key 是 `ip:27.38.10.20` 和 `fp:<duo>`；PodcastMan 在第 2 段里收到一次 `locked, retry in 2s`。断言：恰好 1 条发现，rule 含 L1 和 L2，level 中，subject.id 938893344，mine true，target 512345678，count 等于造的失败次数，effect.waves 4、max_secs 等于造的最长、hit 含 PodcastMan，fix 含「删掉这个编号」「重新添加」。
- [ ] 写测试：`l1_needs_five_in_ten_minutes`（4 次不报、5 次报）、`l1_stranger_is_high`、`l2_other_cause_is_not_ours`、`l4_new_device_is_high`、`l4_old_device_reenroll_not_reported`、`a3_scan_is_high`（5 个不同编号失败）、`a3_ignores_wakeup_probes`（6 台自家主机 offline/ok 不报）、`waves_count_by_120s_gap`、`finding_id_is_stable`（重跑同一份数据编号一样，12 位十六进制）、`export_picks_only_this_tenant`、`export_skips_junk_lines`。
- [ ] 跑失败、实现、跑通过：`cargo test -p rapp-sec`。
- [ ] Commit：`feat(sec): L1 L2 L4 A3 规则、分波、合并成发现`

### Task 3: 中继 audit_digest、本家审计、Q2-A

**Files:** Modify `rust/wire/src/msg.rs`、`rust/relay/Cargo.toml`、`src/audit.rs`、`src/server.rs`；Test `rust/relay/tests/digest.rs`，并改 `tests/introduce.rs`、`splice.rs`、`tenants.rs`、`admin.rs` 里对 IP 钥匙的断言。

**Interfaces:**
- `Req::AuditDigest { #[serde(default)] since: u32, #[serde(default)] cursor: Option<String> }`，线上 `{"op":"audit_digest","since":120}`。
- `Audit::digest(&self, tenant: &str, since_secs: u64, cursor: Option<&str>) -> Digest`；`Audit::record` 对有租户的行在限额判断之前先 `Tally::add`；`Audit::open` 用 `read_in` 读每家两天的审计重建。
- server：`Req::AuditDigest` 在 not enrolled 之后；since 0 或 > 2880 → `bad request`；`digest_rate: Rate::new(2)` 按 fp；devices 从 `registry.list_tenant` 填；回 `ok({"digest": …})`。
- `connect_failed(peer, …)`：锁上的那一刻，中继级 lockout 照写，再 `audit.user(tenant, "lockout", {"kind":"fp","fp":…,"secs":…}, true)`。
- Q2-A：`backoff_keys` 只剩 `fp:<fp>`（connect 和 relay 都只有已入网设备能发）；enroll 的 key 错照旧按 IP。
- revoked：`serve()` 拒绝被吊销设备时，查得到租户就 `audit.user(t, "revoked", {"fp","from"}, false)`，否则 `audit.event("revoked", …)`；同一 fp 60 秒内只写一条。
- enroll 回复 `features: ["audit_digest"]`。

- [ ] 写测试：`digest_counts_own_tenant_only`（两家各一台连不存在的编号；A 家的摘要里没有 B 家的 fp，groups 有 A 的那条 unknown id）——验收 15；`neighbours_are_not_locked`（同 IP 两台已入网设备，一台连 10 次不存在的编号，另一台照样连上自家设备，不收到 locked）——验收 4；`lockout_goes_into_the_tenant_audit`；`revoked_device_is_in_the_tenant_audit`；`digest_is_rate_limited`（第 3 次回 limit）；`digest_since_is_bounded`（0、2881 回 bad request）；`digest_survives_restart`；`unenrolled_cannot_ask`（not enrolled）；`enroll_says_audit_digest`。改 `hammering_connect_backs_off`：只剩 `fp:` 钥匙。
- [ ] 跑 `cargo test -p rapp-relay -p rapp-wire`，失败→实现→通过。
- [ ] Commit：`feat(relay): 本家摘要 audit_digest；lockout、revoked 进本家审计；已入网设备只锁自己的 fp`

### Task 4: 设备端问摘要（conn + service）

**Files:** Modify `rust/conn/src/relay.rs`、`rust/conn/src/dial.rs`、`rust/service/Cargo.toml`、`src/lib.rs`、`src/ipc.rs`；Create `rust/service/src/sec.rs`。

**Interfaces:**
- `RelayConn::audit_digest(&self, since_min: u32, cursor: Option<&str>) -> Result<Value>`（回复上限 1 MiB，`request_enrolling` 的同款重试）。
- `Outbound::audit_digest(&self, addr: &str, key: &Key, since_min: u32) -> Result<Digest, DigestError>`：取现有中继连接，翻完所有页（最多 10 页）；`DigestError::Old`（回 bad request）、`DigestError::Other(String)`。
- IPC `{"cmd":"sec_scan","since":<分钟>}` → `ok({"report": Report})`。中继没设 → coverage「没有设中继，查不到中继那边」；`Old` → 「中继还没升级，查不到中继那边」；别的错误 → 「中继没有回答：<原因>」。都回 ok，findings 可以为空。
- Known：`names` 取 `local/device-names.json` 和 hub 主机列表的名字；`mine` 取本机信任的设备 fp 和本机自己。
- [ ] 写测试（`service/src/sec.rs` 里，起一个真中继 + 两台设备的已有测试工具照着用）：`scan_reports_relay_findings`（一台设备连 5 次不存在的编号后 sec_scan 出 L1）、`old_relay_says_not_upgraded`（假中继对 audit_digest 回 bad request → coverage 里有「中继还没升级」，findings 为空）——验收 12。
- [ ] 跑 `cargo test -p rapp-conn -p rapp-service sec`，失败→实现→通过。
- [ ] Commit：`feat(service): sec 模块骨架：问中继本家摘要、跑规则`

### Task 5: CLI `rapp sec scan`

**Files:** Create `rust/cli/src/sec.rs`；Modify `rust/cli/src/args.rs`、`main.rs`、`Cargo.toml`（加 rapp-sec）。

**Interfaces:**
- `sec::parse(args: &[String]) -> Result<Scan, String>`；`Scan { since_min: Option<u32>, json: bool, relay_audit: Option<PathBuf>, tenant: Option<String> }`；`--since` 收 `30m`、`24h`、`2d`（最多 48h）；`--tenant` 只在 `--relay-audit` 时有用。
- `--relay-audit`：读 JSONL（管理员 `rapp-relay audit` 的输出，一行一条），`from_export` → `scan`；没给 --since 就看整个文件，给了就从现在往回算。不经 service。
- 否则走 IPC `sec_scan`（默认 24h）。`--json` 打印 `Report` 的 JSON；否则 `Report::text()`，没发现时打印「安全巡检：没有发现」和 coverage。
- [ ] 写测试：`parse_since_and_flags`；集成测试 `rust/cli/tests/sec_scan.rs`：`relay_audit_finds_today`（用 Task 2 同一份造出来的数据写文件，跑 `rapp-cli sec scan --relay-audit <f> --json`，断言同验收 1）。
- [ ] 跑 `cargo test -p rapp-cli sec`，失败→实现→通过。
- [ ] Commit：`feat(cli): rapp sec scan [--since] [--json] [--relay-audit]`

### Task 6: hub（子 agent 做）

规格 7.3 的 1～3：`unreached()` 遇 unknown id 返回 `unknown id: the relay doesn't know this ID`；探测/旁路时 unknown id 或 locked 记 route，同编号 10 分钟一次；连着两次 unknown id 后 1 小时内探测不经中继，手动连或到时才再试，只在内存。测试数假中继收到的 connect 次数（验收 3）。Commit：`fix(hub): 中继不认识的编号不再记成离线，连着两次就一小时不再经中继探测`

### Task 7: 收尾

- [ ] `cargo clippy --workspace --all-targets -- -D warnings`；Windows 交叉 clippy `--all-targets -D warnings`。
- [ ] 跑 rapp-relay、rapp-hub、rapp-sec、rapp-service、rapp-cli 的测试，记数字。
- [ ] Windows 包：`git bundle` + README（要跑的专项命令）+ sha256。
- [ ] 报告：做了什么、测试数字、沙箱外要跑的命令、中继要发新镜像才生效、东家做第 2 条人工验收的步骤、顺带发现的问题。

## 和规格的差别（第 1 期做完后记）

- 客户端不读 enroll 回复里的 `features`：已入网的设备握手时就算入网，多数连接根本不发 enroll。所以 service 直接发 audit_digest，回 `bad request` 就当老中继。中继照样在 features 里写上 `audit_digest`。
- 「10 分钟内」按 10 分钟一格、相邻两格合起来算，最长相当于 20 分钟。
- 发现编号的日期取这次窗口里第一次出现的 UTC 日期；规格 4.4「跨零点、间隔不到 2 小时算同一条」要等第 2 期有了发现记录（findings.jsonl）才做。
- 中继的摘要里，设备报的编号不是 9 位数字的一律记成 `<bad>`，`locked, retry in Ns` 一律记成 `locked`：防止一台设备用乱写的编号撑大中继内存。
- audit_digest 每台设备每分钟 2 次，只算第一页；翻后面的页不算。
- 审查后补的：A3 相邻两格按编号去重；新中继的导出里本家已经有 lockout 时，不再读中继级的同一条；入网 key 错锁的裸地址不算 connect 的 IP 锁。

## 验收对照

| 规格第 10 节 | 在哪 |
|---|---|
| 1 今天这件事 | `rust/sec/tests/today.rs::today_is_one_finding`、`rust/cli/tests/sec_scan.rs::relay_audit_finds_today` |
| 2 人工 | 报告里写东家导出步骤 |
| 3 hub | `rust/hub/tests/`（Task 6） |
| 4 Q2-A | `rust/relay/tests/digest.rs::neighbours_are_not_locked` |
| 5 不打扰 | 第 1 期没有 emit、host_send 的代码路径；`rust/service/src/sec.rs::scan_sends_nothing`：跑 10 轮 sec_scan，outbox 0 条 |
| 12 老中继 | `rust/service/src/sec.rs::old_relay_says_not_upgraded` |
| 14 规则（L1 L2 L4 A3） | `rust/sec/tests/today.rs` 各条正反例 |
| 15 隔离 | `rust/relay/tests/digest.rs::digest_counts_own_tenant_only` |
