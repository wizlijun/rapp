# 安全巡检第 2 期（sec-patrol-p2）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (\`- [ ]\`) syntax for tracking.

**Goal:** 让「安全巡检」在每台电脑上记 30 天的安全事件账，由一台拿租约的电脑定时汇总中继摘要和各台的发现，套齐第 4 节的规则、学基线、认名单，在「全局设置 → 安全巡检」页和早报那一行呈现，「高」推锁屏只给件数。

**Architecture:** 纯逻辑全进 \`rust/sec\`（事件格式、六档、各条规则、基线、名单、发现簿），可单测。\`rapp-service\` 的 \`sec\` 模块管文件、日志旁边的记账钩子、两个新的设备间请求（\`sec_findings\`、\`sec_scan\`，外加给手机看和点按钮的 \`sec_ls\`、\`sec_act\`）、时间表、中心服务上的租约、emit 和推送。CLI 和 GUI 只调 IPC（手机经 hub）。

**Tech Stack:** Rust（tokio、serde_json）、Flutter/Dart、Cloudflare Worker（website/push-api.mjs，只改代码不部署）。

**Spec:** \`docs/superpowers/specs/2026-12-28-rapp-security-patrol-design.md\`（以 main 这份为准）；第 1 期报告 \`/Users/bruce/rapp/agent/250068177/crew/sec-patrol-p1-report.md\`；任务单 \`/Users/bruce/rapp/agent/250068177/crew/sec-patrol-p2-task.md\`。

## Global Constraints

- 拍板：Q1 B（app 里吊销放第 4 期；这期「吊销这台」只弹说明加命令）；Q3 A（只比 IP 前两段，IPv6 前 48 位）；Q4 A（「高」推锁屏，只显示「安全巡检：有 N 件要你看」，这期做）；Q5 A（不做运营者全站巡检）。
- 发现里的 IP、设备名、fp 只在本机（本机 IPC、本机终端、东家 rApp 的安全巡检页）。**不进**中心服务、emit 正文、推送、大群、圆桌、who、chat note。emit 和推送只带件数和程度。
- 程度三级：高 / 中 / 低（常量 \`rapp_sec::finding::{HIGH, MEDIUM, LOW}\`）。
- 存储都在汇总那台本机 \`<RAPP_HOME>/local/sec/\`：\`events-YYYY-MM-DD.jsonl\`（30 天，单天 2 MB，超了只计数）、\`findings.jsonl\`（90 天）、\`baseline.json\`、\`allow.json\`、\`schedule.json\`、\`sent.json\`、\`status.json\`。
- 时间表默认：每 15 分钟问中继摘要；每 6 小时向各台收 \`sec_findings\`；每天 08:30（本机本地时间）出早报那一节。不走 \`rapp host cron\`。
- 租约：中心服务 prefs 文档 \`sec\`，\`data = {"lease": {"device": <编号>, "until": <unix 秒>}, "counts": {"high": n, "medium": n, "low": n}}\`，用 base + 409 写；\`until = now + 3 × 15 分钟\`。只有拿着租约的那台写发现、emit、推送。
- 推送去重：\`local/sec/sent.json\`，同一条发现处理前 24 小时最多再提醒一次。
- emit：「高」 \`level=ask\`，键 \`sec-<发现编号>\`，正文 \`安全巡检：有 N 件要你看（高）\`；没 Host 时早报键 \`sec-daily\`；引擎连续两个周期失败键 \`sec-down\`，正文 \`安全巡检停了\`。
- 早报那一行：\`安全巡检：昨天 H 件高、M 件中、L 件低\`。「昨天」按汇总那台本地时间。
- 基线学 14 天；预学覆盖不满 14 天时基线规则只记「低」，标 \`hint = "还在熟悉"\`。「正常」默认 90 天；「是我加的」永久；「30 天别报」只是不提醒，照样记。
- IPC 会改东西的 \`sec_on\`、\`sec_off\`、\`sec_ok\`、\`sec_quiet\`、\`sec_mine\` 进 \`OWNER_ONLY\`。
- 设备间新请求只给配对过、用钥匙信任的设备（有 fp、不是访客、不是公开电脑）：不进 \`guest_may\`。
- 写给用户看的字照 CLAUDE.md「写给用户看的文字」：短句、用界面上的词、不露行话。GUI 新字中英日三份。
- Mermaid：flowchart TD，标签加双引号，标签里不放双引号和竖线，换行用 \`<br/>\`，不用 classDef。
- cargo 一律 \`nice -n 19\`、\`-j 4\`；worktree 自己的 \`rust/target\`。
- 不推送、不发版、不部署中继或网站、不 ssh；不读 \`~/.rapp\`、\`/Users/bruce/rapp/local/\`。

## Review Focus

1. **每 15 分钟一次扫描、窗口 24 小时互相重叠**：同一件事重复出现，发现簿要按固定编号合并，次数不能翻倍，也不能每轮都当「新」推一次。→ Task 5 \`overlapping_scans_do_not_double_count\`、Task 9 \`ten_quiet_rounds_send_nothing\`。
2. **事件账被攻击者刷爆**（同一 IP 每秒猜一次密码）：单天 2 MB 封顶、只计数，service 不慢、磁盘不涨。→ Task 7 \`ledger_caps_a_day_at_2mb\`。
3. **设备名是一句指令或几 KB 长**：账里、\`sec_findings\` 回复里截到 64 字；GUI 原样当字显示。→ Task 3 \`names_are_cut_to_64\`、Task 7 同。
4. **中心服务不在 / 两台都开了开关**：退回「谁开谁汇总」，页面提示「X 和 Y 都在查，关掉一台」；租约 409 冲突不崩。→ Task 9 \`no_center_both_on_is_said\`、\`lease_conflict_retries\`。
5. **汇总那台问别的电脑时它关机、老版本不认识 \`sec_findings\`**：照常出结果，coverage 写「X 没查到（关机了 / 还没升级）」。→ Task 9 \`old_peer_is_in_coverage\`。

---

## 文件结构

\`\`\`mermaid
flowchart TD
  E["rust/sec/src/event.rs<br/>事件格式和六档"] --> L["rust/sec/src/local.rs<br/>本机规则 L7 A4 和小时计数"]
  E --> F["rust/sec/src/family.rs<br/>全家规则 L6 L8 A1 A2 A7"]
  B["rust/sec/src/baseline.rs<br/>allow.rs"] --> F
  R["rust/sec/src/rules.rs<br/>中继摘要规则 L3 L5 A5 A6"] --> K
  L --> K["rust/sec/src/book.rs<br/>发现簿 合并 升级"]
  F --> K
  K --> S["rust/service/src/sec/<br/>ledger engine sched notify ops"]
  S --> C["rust/cli/src/sec.rs"]
  S --> H["rust/hub 转发 sec_ls sec_scan sec_act"]
  H --> G["gui 安全巡检页"]
  S --> G
\`\`\`

| 文件 | 职责 |
|---|---|
| \`rust/sec/src/event.rs\`（新） | 安全事件一行的格式 \`Event\`、六档 \`Tier\` 和 \`tier_of(op)\`、名字截断 |
| \`rust/sec/src/local.rs\`（新） | 一台电脑自己的账 → \`Local { findings, counts }\`（L7、A4，加按小时的计数） |
| \`rust/sec/src/baseline.rs\`（新） | 基线：每台 fp8 的 IP 段、7×24 格、用过的档、连过的编号；学、问「学够了没」 |
| \`rust/sec/src/allow.rs\`（新） | 「正常 / 30 天别报 / 是我加的」名单 |
| \`rust/sec/src/family.rs\`（新） | 全家的计数 + 基线 + 名单 → L6、L8、A1、A2、A7 |
| \`rust/sec/src/rules.rs\`（改） | 摘要规则补 L3、L5、A5、A6 |
| \`rust/sec/src/book.rs\`（新） | 发现簿：固定编号、跨零点 2 小时内同一条、次数和最后时间、「低」三段升「中」、状态 |
| \`rust/sec/src/finding.rs\`（改） | \`Finding\` 加 \`scope\`、\`note\`、\`segs\`、\`quiet_until\`；\`daily_line\` |
| \`rust/relay/src/server.rs\`（改） | 换家时关掉同一 fp 的旧连接；\`audit_digest\` 按登记里的当前家 |
| \`rust/service/src/sec/\`（\`sec.rs\` 改成目录） | \`mod.rs\` IPC；\`ledger.rs\` 记账；\`engine.rs\` 收证据跑规则；\`sched.rs\` 时间表和租约；\`notify.rs\` emit、推送、早报；\`ops.rs\` 设备间请求 |
| \`rust/net/src/msg.rs\`（改） | \`Op::SecFindings\`、\`SecScan\`、\`SecLs\`、\`SecAct\` |
| \`rust/hub/src/\`（改） | 手机的 \`sec_ls\`、\`sec_scan\`、\`sec_act\` 命令 |
| \`rust/cli/src/sec.rs\`（改） | \`rapp sec on/off/status/ls/show/ok/quiet/mine\` |
| \`rust/svc-windows/\`（改，cfg(windows)） | 登录前那份账：\`%ProgramData%\\rapp\\sec\`、读权限 |
| \`rust/push\`、\`website/push-api.mjs\`、\`gui/darwin/Localizable.xcstrings\` | 推送 \`k: "sec"\` 和锁屏那句话 |
| \`gui/lib/pages/sec_page.dart\`（新）等 | 安全巡检页、详情、历史、我说过正常的；早报那一行 |

---

## 数据约定（各任务共用，JSON 字段名不许改）

**事件账一行**（\`rapp_sec::event::Event\`，serde，缺省字段不写）：
\`{"t":"2026-12-30T01:02:03Z","ev":"trust","fp8":"90b4b70c","peer":"27.38.1.2:5000","path":"relay","id":"938893344","name":"iPhoneDuo","tier":"term","op":"open_term","result":"refused","reason":"bad password","port":3000,"n":1,"src":"prelogin"}\`
- \`ev\` 取值：\`trust\`、\`password_locked\`、\`password_changed\`、\`session_start\`、\`forward_open\`、\`forward_refused\`、\`share\`、\`relay_revoked\`、\`relay_bad_key\`、\`request\`。
- \`tier\` 取值（\`Tier\` 的 serde 名）：\`list\`、\`term\`、\`screen\`、\`forward\`、\`files\`、\`settings\`。
- \`src\`：缺省是用户那份；Windows 登录前那份写 \`prelogin\`。

**计数**（\`rapp_sec::local::Count\`）：\`{"hour":"2026-12-30T01:00:00Z","fp8":"90b4b70c","ip2":"27.38.x.x","kind":"term","result":"ok","n":3,"name":"iPhoneDuo"}\`；\`kind\` 是档名，或事件名（\`trust\`、\`forward_refused\`、\`logs\`…）。\`fp8\` 没有时写 \`""\`。

**一台的回答**（\`rapp_sec::local::Local\`）：\`{"device":"123456789","findings":[Finding…],"counts":[Count…],"coverage":[…]}\`。

**发现**：第 1 期 \`Finding\` 不变，加 \`"scope"\`（IP 段或档名，名单按它认）、\`"note"\`、\`"segs"\`（同一天里出现的段数）、\`"quiet_until"\`（RFC 3339，「30 天别报」到期）。\`state\` 取 \`新\`、\`已看\`、\`正常\`、\`已处理\`。

**名单一条**（\`rapp_sec::allow::Item\`）：\`{"rule":"L8","fp8":"90b4b70c","scope":"27.38.x.x","why":"ok","at":1798..,"until":1806..}\`；\`why\` 取 \`ok\`（正常，默认 90 天）、\`mine\`（是我加的，\`until\` 为空即永久，\`rule\` 写 \`*\`）。「30 天别报」不进名单，写在发现的 \`quiet_until\` 上。

**状态**（IPC \`sec_status\`、\`sec_ls\` 里的 \`status\`）：
\`{"on":true,"me":true,"summarizer":{"device":"123456789","name":"Brece M4"},"both":["Brece M4","PodcastMan"],"last":{"digest":"…","collect":"…","daily":"…"},"fails":0,"coverage":["…"],"yesterday":{"high":0,"medium":2,"low":5},"open":{"high":1,"medium":2,"low":5},"learning":true}\`
- \`summarizer\` 为 \`null\`：谁也没在查。\`both\` 只在没有中心服务、自己开着又见到别人也开着时有。

**IPC 命令**（本机，\`{"cmd":…}\`）：
| cmd | 参数 | 回 | 要 owner.token |
|---|---|---|---|
| \`sec_status\` | — | 状态 | 否 |
| \`sec_ls\` | \`level?\`、\`days?\`（默认 7，最多 90）、\`device?\` | \`{findings, allow, status}\` | 否 |
| \`sec_show\` | \`id\` | \`{finding}\` | 否 |
| \`sec_scan\` | \`since?\`（分钟）、\`device?\` | \`{report, status}\`（汇总那台：跑全套；第 1 期只问中继的行为保留在 \`relay_only: true\`） | 否 |
| \`sec_on\` | \`every_h?\`（收各台的间隔，默认 6）、\`daily?\`（\`HH:MM\`）、\`take?\`（抢租约） | 状态；别人拿着租约且没 \`take\` 时回 \`{ok:false,error:"held",summarizer:{…}}\` | 是 |
| \`sec_off\` | — | 状态 | 是 |
| \`sec_ok\` | \`id\`、\`days?\`（默认 90） | \`{finding}\` | 是 |
| \`sec_quiet\` | \`id\` | \`{finding}\` | 是 |
| \`sec_mine\` | \`fp8\` | \`{}\` | 是 |
| \`sec_act\` | \`device\`、\`id\`、\`act\`（\`ok\`/\`quiet\`/\`mine\`/\`seen\`） | 转给汇总那台 | 是 |

**设备间请求**（\`rapp_net::msg::Op\`，serde \`tag = "op"\`、snake_case）：
- \`SecFindings { since: u32 }\`（分钟，1–43200）→ \`{ok, local: Local}\`
- \`SecScan\` → 汇总那台：\`{ok, report, status}\`；不是：\`{ok:false, error:"not_summarizer", summarizer:{device,name}}\`；正在跑：\`{ok:false,error:"busy"}\`
- \`SecLs { days: Option<u32> }\` → \`{ok, findings, allow, status}\`
- \`SecAct { id: String, act: String, days: Option<u32> }\` → \`{ok, finding?}\`

**hub 命令**（手机）：\`{"cmd":"sec_ls","id":<设备>,"days"?}\` → 事件 \`sec_ls\`；\`sec_scan\`、\`sec_act {id, fid, act, days?}\` 同理。

---

## Task 1：事件格式和六档（rust/sec）

**Files:**
- Create: \`rust/sec/src/event.rs\`
- Modify: \`rust/sec/src/lib.rs\`（\`pub mod event; pub use event::{Event, Tier, tier_of};\`）

**Interfaces:**
- Produces: \`pub struct Event\`（字段见「数据约定」，全部 \`Option\` 除 \`t\`、\`ev\`；\`n: u64\` 默认 1）；\`#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)] #[serde(rename_all = "snake_case")] pub enum Tier { List, Term, Screen, Forward, Files, Settings }\`；\`pub fn tier_of(op: &str) -> Tier\`（op 是 \`Op\` 的 snake_case 名）；\`pub const NAME_MAX: usize = 64; pub fn cut(s: &str) -> String\`（按字符截到 64）；\`pub fn parse_lines(text: &str) -> Vec<Event>\`（坏行跳过）。

- [ ] **Step 1: 写失败的测试** \`event::tests\`：
  - \`tiers_follow_the_table\`：\`tier_of("open_term") == Term\`、\`"term_cmd"\`、\`"reply_term"\`、\`"adopt_term"\`、\`"resume_term"\`、\`"restore_terms"\`、\`"peek"\`、\`"open"\`、\`"app_cmd"\` 都是 Term；\`"watch_screen"\`、\`"hand_over"\`、\`"kvm_udp"\`、\`"no_lock"\` 是 Screen；\`"forward"\`、\`"mux"\`、\`"share"\` 是 Forward；\`"res_get"\`（任何 \`res_\` 开头）、\`"doc_read"\`（任何 \`doc_\` 开头）、\`"project_file"\`、\`"canvas_files"\`、\`"logs"\`、\`"auth_get"\`、\`"host_get"\` 是 Files；\`"set_trust"\`、\`"trust"\`、\`"set_approve"\`、\`"set_service"\`、\`"set_component"\`、\`"host_set"\`、\`"host_init"\`、\`"host_cron"\`、\`"host_act"\` 是 Settings；\`"ping"\`、\`"list_apps"\`、\`"no_such_op"\` 是 List。对照表在规格 §4.6；Op 的真名以 \`rust/net/src/msg.rs\` 为准，对照表里写的名字在 msg.rs 里找不到的，按最接近的真名写，并在测试里注一句。
  - \`names_are_cut_to_64\`：\`cut(&"忽".repeat(100)).chars().count() == 64\`；短的不变。
  - \`event_round_trips_and_skips_bad_lines\`：一行完整 JSON 读回相等；\`parse_lines("x\n{}\n" + 好行)\` 只得 1 条（缺 \`t\` 或 \`ev\` 的不要）。
- [ ] **Step 2:** \`cd rust && nice -n 19 cargo test -j 4 -p rapp-sec event\` → 编译失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同一命令 → 全过。
- [ ] **Step 5: Commit** \`feat(sec): 安全事件账的格式和六档对照\`

## Task 2：中继摘要的其余规则 L3 L5 A5 A6（rust/sec/rules.rs）

**Files:** Modify \`rust/sec/src/rules.rs\`；Test \`rust/sec/tests/today.rs\`（加用例，或新开 \`rust/sec/tests/digest_rules.rs\`）

**Interfaces:**
- Consumes: 第 1 期 \`Digest\`（\`enrolls[].result\`、\`revoked[]\`、\`groups\` 里 \`ev = "device_moved"\`（result \`moved\`）和 \`ev = "register"\`（result \`id taken\`，\`to\` 是那个编号））。
- Produces: \`scan()\` 的结果里多出这几条规则的发现（一台设备仍合成一条，标题按最严重的那条）。

规则（规格 §4.1、§4.2 原样）：
- **L3**：\`enrolls\` 里 \`result == "key changed"\`，同一 fp 一天（UTC 日）3 次 → 低；同一 fp 连着两天都有 → 中。fix：「这台还拿着旧 key，在它上面重新输入入网 key」。
- **L5**：\`revoked\` 里同一 fp 一天 1 次 → 中；一天超过 10 次 → 高。fix：「它还开着，在那台设备上退出 rApp 或卸载」。
- **A5**：\`device_moved\` 一组有一次就报 → 中。fix：「是你拿另一家的 key 入的网就不用管」。
- **A6**：\`register\` 结果 \`id taken\` 且 \`to\` 是 \`devices\` 里本家在册的编号 → 中。fix：「这台需要重新生成编号」。

- [ ] **Step 1: 写失败的测试**（每条一个会报、一个不该报；照第 1 期 \`today.rs\` 的造数据方式用 \`Tally::add\` 造行）：
  - \`l3_three_wrong_keys_a_day_is_low\`：3 次 → 1 条，rule 含 L3，level 低；2 次 → 无。
  - \`l3_two_days_running_is_medium\`：前一天 1 次、今天 1 次（窗口 48 小时）→ 中。
  - \`l5_revoked_back_once_is_medium_eleven_is_high\`；同一 fp 0 次 → 无。
  - \`a5_moved_is_medium\`。
  - \`a6_id_taken_of_ours_is_medium\`；\`to\` 不在 \`devices\` 里 → 无。
- [ ] **Step 2:** \`nice -n 19 cargo test -j 4 -p rapp-sec\` → 新测试失败。
- [ ] **Step 3:** 在 \`scan()\` 里按 \`Case\` 合并加这四条；\`level_of\` 加上 L3（按次数）、L5（按次数）、A5、A6 的程度；标题和 fix 写在 \`device_finding\` 的 match 里。
- [ ] **Step 4:** 全过，第 1 期 27 个测试照过。
- [ ] **Step 5: Commit** \`feat(sec): 摘要规则补 L3 L5 A5 A6\`

## Task 3：一台电脑自己的账 → 发现和计数（rust/sec/local.rs）

**Files:** Create \`rust/sec/src/local.rs\`；Modify \`lib.rs\`、\`finding.rs\`

**Interfaces:**
- Consumes: Task 1 \`Event\`、\`Tier\`。
- Produces:
  - \`pub struct Count { pub hour: String, pub fp8: String, pub ip2: String, pub kind: String, pub result: String, pub n: u64, #[serde(default, skip_serializing_if="Option::is_none")] pub name: Option<String> }\`
  - \`pub struct Local { #[serde(default)] pub device: Option<String>, pub findings: Vec<Finding>, pub counts: Vec<Count>, #[serde(default)] pub coverage: Vec<String> }\`
  - \`pub fn local(events: &[Event], since: u64, source: &str) -> Local\`
  - \`Finding\` 新字段（\`#[serde(default, skip_serializing_if…)]\`）：\`scope: Option<String>\`、\`note: Option<String>\`、\`segs: u32\`（默认 0 不写）、\`quiet_until: Option<String>\`。改了以后第 1 期构造 \`Finding\` 的地方补默认值。

规则（规格 §4.1 L7、§4.2 A4）：
- **L7**：\`trust\` refused \`reason == "bad password"\` 同一 fp8（没有就按 IP）10 分钟内 3 次 → 中；\`password_locked\` 一次 → 高；\`password_changed\` 一次 → 中，标题「设备密码改过了，是你改的吗？」。同一 fp8 随后有 \`trust\` \`result == "logged_in"\` → 把那条「3 次错」降成低。
- **A4**：\`forward_refused\` \`reason == "not allowed"\`，同一 fp8 同一端口一天 1 次 → 中；fix 给出加名单的命令 \`rapp share <端口> --allow <fp8>\`（以 \`rust/cli\` 里真实的 share 子命令写法为准）。
- **计数**：除了上面两条，所有事件按（整点小时，fp8，ip2（从 \`peer\` 取，\`rapp_sec::digest::{ip_of, ip2}\`），kind，result）累加 \`n\`；\`kind\`：\`request\` 用 \`tier\` 的名字（\`logs\` 请求 kind 写 \`logs\`），其余用 \`ev\`；\`trust\` 的 result 写 \`refused:<reason>\` 或成功的 result。\`name\` 取该组最后一条的名字，经 \`cut\`。
- 发现编号用 \`finding_id(rule, fp8 或 ip2, UTC 日)\`；\`evidence[0].source = source\`。

- [ ] **Step 1: 写失败的测试**（\`local::tests\`）：
  - \`l7_three_bad_passwords_in_ten_minutes_is_medium\`；两次 → 无；隔 11 分钟的三次 → 无。
  - \`l7_then_logged_in_is_low\`。
  - \`l7_locked_is_high_changed_is_medium\`。
  - \`a4_not_allowed_forward_is_medium_once_a_day\`：同 fp 同端口一天 5 行 → 1 条中，count 5；别的 reason → 无。
  - \`counts_group_by_hour_peer_range_and_tier\`：两个 \`request\` tier=term 同一小时同一段 → 一组 n=2；\`logs\` 单独一组。
  - \`names_are_cut_to_64\`：一个 200 字的设备名进计数后 64 字。
- [ ] **Step 2:** 跑 → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 跑 → 全过。
- [ ] **Step 5: Commit** \`feat(sec): 一台电脑的账算成发现和计数（L7 A4）\`

## Task 4：基线、名单、全家规则 L6 L8 A1 A2 A7（rust/sec）

**Files:** Create \`rust/sec/src/baseline.rs\`、\`allow.rs\`、\`family.rs\`；Test 各自 \`mod tests\` + \`rust/sec/tests/family.rs\`

**Interfaces:**
- Consumes: Task 3 \`Count\`、\`Local\`；第 1 期 \`Digest\`。
- Produces:
  - \`pub const LEARN_SECS: u64 = 14 * 86_400;\`
  - \`pub struct Baseline { pub devices: BTreeMap<String, Seen>, pub from: u64 }\`；\`pub struct Seen { pub ip2: BTreeSet<String>, pub hours: BTreeSet<u8> /* 0..168：周几×24+小时，汇总那台本地时间 */, pub tiers: BTreeSet<Tier>, pub ids: BTreeSet<String>, pub first: u64, #[serde(default)] pub mine: bool }\`
  - \`impl Baseline { pub fn learn(&mut self, counts: &[Count], d: Option<&Digest>, tz_min: i32, skip: &BTreeSet<String> /* fp8：吊销的、未处理的高 */); pub fn ready(&self, now: u64) -> bool /* now - from >= LEARN_SECS */; pub fn mine(&mut self, fp8: &str, now: u64) }\`。\`mine()\` 把这台标成认得的，以后它也照 14 天学（验收第 9 条）：设 \`first = now\`，基线规则对这台在 \`now - first < LEARN_SECS\` 时只记低。
  - \`pub struct Allow { pub items: Vec<Item> }\`；\`pub struct Item { pub rule: String, pub fp8: String, pub scope: Option<String>, pub why: String, pub at: u64, pub until: Option<u64> }\`
  - \`impl Allow { pub fn ok(&mut self, f: &Finding, days: u32, now: u64); pub fn mine(&mut self, fp8: &str, now: u64); pub fn covers(&self, f: &Finding, now: u64) -> bool; pub fn expiring(&self, now: u64) -> Vec<&Item> /* 7 天内到期 */; pub fn prune(&mut self, now: u64) }\`。\`covers\`：同 \`rule\`（或 \`*\`）、同 fp8、\`scope\` 相同（条目 scope 为空则不比），未过期。
  - \`pub struct Quiet { pub from_h: u8, pub to_h: u8 }\`（默认 1..6）
  - \`pub fn family(locals: &[Local], d: Option<&Digest>, base: &Baseline, now: u64, tz_min: i32, quiet: Quiet) -> Vec<Finding>\`

规则（规格 §4.1、§4.2 原样；基线没学够时 L8、A1、A2 只记低且 \`hint = "还在熟悉"\`）：
- **L6**：各台计数里 \`kind = trust\`、result 是 \`refused:not trusted\`、\`refused:host key mismatch\`、\`refused:password required\`、\`refused:bad password\`（\`timeout\`、\`tls handshake eof\` 不算），同一 ip2 1 小时内 3 次 → 低；1 小时 10 次以上，或者打到 3 台以上设备（\`Local.device\` 不同）→ 中。这个 fp8 在摘要 \`enrolls\` 里入网成功过，或者 24 小时内有它的 \`trust\` 成功 → 不报。scope = ip2。
- **L8**：某个 fp8 的 ip2（各台计数 + 摘要 groups 的 ip）不在它的基线 ip2 里 → 低；同时这台有 A2 或 A3 → 高。scope = ip2。
- **A1**：\`kind\` 是 \`session_start\`、\`forward_open\` 或 \`files\` 档的计数落在安静时段（学够了：这台基线 \`hours\` 里没有这一格）→ 低；同时 L8 → 中。
- **A2**：这台 fp8 的计数出现基线 \`tiers\` 里没有的档（\`list\` 不算）→ 中；同时 L8 → 高。scope = 档名。
- **A7**：\`kind = logs\` 同一 fp8 1 小时内在 3 台以上设备（不同 \`Local.device\`）→ 中。
- 每台设备照第 1 期合并成一条（\`rule\` 列表）；同一台和摘要规则的合并在 Task 9 引擎里做（把两边发现按 \`subject.fp8\` 合并：rule 合集、程度取高、编号按最严重规则，同级取编号字母序小的）。为此在 \`finding.rs\` 加 \`pub fn merge(a: Finding, b: Finding) -> Finding\`。

- [ ] **Step 1: 写失败的测试**：
  - \`l6_three_from_one_range_is_low_noise_is_not\`：3 条 \`refused:bad password\` 同段同小时 → 低；3 条 \`refused:timeout\` → 无。
  - \`l6_three_devices_is_medium\`；\`l6_paired_within_a_day_is_dropped\`。
  - \`l8_new_range_is_low_and_ok_keeps_it_quiet_90_days\`（验收第 8 条）：基线有 \`27.38.x.x\`，来了 \`112.97.x.x\` → 低；\`Allow::ok\` 之后同段 89 天内 \`covers\` 为真，91 天后为假；换 \`113.1.x.x\` → 照报。
  - \`l8_with_a2_is_high\`。
  - \`a1_night_visit_is_low_learning\`：没学够、03:00 一次 \`session_start\` → 低，hint 还在熟悉。
  - \`a2_new_tier_is_medium_after_learning\`：学够 14 天、只 list 过，今天 term → 中。
  - \`mine_learns_for_14_days_before_a2\`（验收第 9 条）：\`base.mine(fp8, now)\` 后第 1 天 term → 低（还在熟悉）；第 15 天之前学进去的档不报，新档 → 中。
  - \`a7_logs_of_three_devices_in_an_hour_is_medium\`；两台 → 无。
  - \`baseline_skips_revoked_and_open_highs\`。
  - \`merge_takes_the_worst_level_and_its_id\`。
- [ ] **Step 2:** 跑 → 失败。
- [ ] **Step 3:** 实现。周几小时格按 \`tz_min\` 换成本地时间；\`time.rs\` 补 \`pub fn week_hour(secs: u64, tz_min: i32) -> u8\`。
- [ ] **Step 4:** \`nice -n 19 cargo test -j 4 -p rapp-sec\` 全过。
- [ ] **Step 5: Commit** \`feat(sec): 基线、正常名单和全家规则 L6 L8 A1 A2 A7\`

## Task 5：发现簿（rust/sec/book.rs）

**Files:** Create \`rust/sec/src/book.rs\`；Modify \`finding.rs\`（\`daily_line\`）

**Interfaces:**
- Produces:
  - \`pub const SAME_GAP: u64 = 2 * 3600; pub const KEEP_DAYS: u64 = 90;\`
  - \`pub struct Book { pub findings: Vec<Finding> }\`；\`impl Book { pub fn parse(text: &str) -> Book; pub fn text(&self) -> String /* 一行一条 */; pub fn merge(&mut self, found: Vec<Finding>, now: u64) -> Merged; pub fn get(&self, id: &str) -> Option<&Finding>; pub fn set_state(&mut self, id: &str, state: &str) -> Option<&Finding>; pub fn quiet(&mut self, id: &str, now: u64) -> Option<&Finding> /* quiet_until = now + 30 天 */; pub fn counts_on(&self, day_start: u64, day_end: u64) -> Counts; pub fn open(&self) -> Counts; pub fn prune(&mut self, now: u64) }\`
  - \`pub struct Merged { pub new: Vec<String>, pub raised: Vec<String> /* 程度升高了的 */ }\`
  - \`#[derive(Serialize, Default)] pub struct Counts { pub high: u32, pub medium: u32, pub low: u32 }\`
  - \`pub fn daily_line(c: &Counts) -> String\` → \`安全巡检：昨天 {high} 件高、{medium} 件中、{low} 件低\`

合并规则（规格 §4.4）：
- 同 \`id\` → 同一条。不同 \`id\` 但「主规则 + 主体（fp8 或 ip2）」相同、且新的 \`first\` 和旧的 \`last\` 间隔不到 2 小时 → 也是同一条，保留旧编号（跨零点）。
- 同一条：\`last = max\`；新的 \`first <= 旧 last\`（窗口重叠）时 \`count = max(旧, 新)\`，否则 \`count = 旧 + 新\`，\`segs += 1\`（新 first 比旧 last 晚 2 小时以上才算新的一段）；程度取高；\`rule\` 合集；\`evidence\` 按来源去重相加；\`state\`：旧的是 \`正常\` 或 \`已处理\`、新的程度又升高 → 回到 \`新\`，否则不动；\`note\` 留旧的。
- 「低」同一天 \`segs >= 3\` → 中（记进 \`raised\`）。
- \`new\`：簿里原来没有的编号。

- [ ] **Step 1: 写失败的测试**（\`book::tests\`）：
  - \`overlapping_scans_do_not_double_count\`：同一条 count 5 合两次 → 5，\`new\` 第二次为空。
  - \`across_midnight_within_two_hours_is_one\`：23:30 的一条、次日 00:40 又来（编号的日期不同）→ 一条、旧编号。
  - \`three_hours_apart_is_a_new_one\`。
  - \`low_three_segments_a_day_is_medium\`。
  - \`ok_stays_ok_unless_it_gets_worse\`。
  - \`daily_line_reads\`：\`daily_line(&Counts{high:0,medium:2,low:5}) == "安全巡检：昨天 0 件高、2 件中、5 件低"\`。
  - \`prune_keeps_90_days\`；\`parse_skips_bad_lines\`。
- [ ] **Step 2–4:** 跑失败 → 实现 → 全过。
- [ ] **Step 5: Commit** \`feat(sec): 发现簿：固定编号、跨零点合并、低三段升中\`

## Task 6：中继：换家后同一 fp 的旧连接（rust/relay）

**Files:** Modify \`rust/relay/src/server.rs\`（\`moved()\` 约 852 行、\`audit_digest()\` 约 613 行）；Test \`rust/relay/tests/digest.rs\`

- [ ] **Step 1: 写失败的测试** \`moved_device_old_connection_is_closed_and_reads_no_old_digest\`：A 家设备 X 开两条连接（照 \`digest.rs\` 现有的起中继、入网方式）；X 用第二条连接拿 B 家的 key enroll（换到 B 家）；断言第一条连接被关掉（读到关闭，或者再发 \`audit_digest\` 失败），而且在它被关之前/之外发的 \`audit_digest\` 回复里没有 A 家任何 fp。
- [ ] **Step 2:** \`nice -n 19 cargo test -j 4 -p rapp-relay --test digest\` → 失败。
- [ ] **Step 3:** 两处都改（规格只要求一处，两处一起更稳）：
  - \`moved()\`：同一 fp、\`tenant() == from\` 的别的连接，用 \`push_revoked\` 同样的方式关掉（关闭原因 \`moved\`；看 \`revoke()\` 约 785 行怎么关）。
  - \`audit_digest()\`：tenant 取登记里这台 fp 当前的家（\`registry\` 查 fp）；和 \`peer.tenant()\` 不一样时回 \`err("moved")\`。
- [ ] **Step 4:** \`-p rapp-relay\` 全过（第 1 期 205 个照过）。
- [ ] **Step 5: Commit** \`fix(relay): 设备换家时关掉它在旧家的连接，摘要按当前的家\`

## Task 7：service 记账（ledger）和补 fp

**Files:**
- 把 \`rust/service/src/sec.rs\` 挪成 \`rust/service/src/sec/mod.rs\`（内容不变），Create \`rust/service/src/sec/ledger.rs\`
- Modify 记账点：\`peer.rs\`（:88 trust refused、:152 password_locked、:167 trust ok、:514 \`log_request\`、:591/:620 session）、\`term.rs\`（:615/:643 session）、\`ipc.rs\`（:846 password_changed）、\`forward_log.rs\`（:78 forward_open、:125 forward_refused）、\`sharing.rs\`（:103/:309/:326 share）、\`relay_link.rs\`（:106 被中继吊销、:114 key changed、:131 bad key、:459 中继转来的 trust refused）

**Interfaces:**
- Produces:
  - \`pub struct Ledger\`（在 \`State\` 上：\`state.sec_ledger\`），\`impl Ledger { pub fn new(dir: PathBuf) -> Ledger; pub fn add(&self, e: Event); pub fn read(&self, since: u64) -> Vec<Event> }\`
  - \`pub fn dir(home: &Path) -> PathBuf\`：环境变量 \`RAPP_SEC_EVENTS_DIR\` 有就用它，否则 \`<home>/local/sec\`。
  - \`pub const DAY_MAX: u64 = 2 * 1024 * 1024; pub const KEEP_DAYS: u64 = 30; pub const LOGS_EVERY: u64 = 600;\`
  - \`pub fn event_of(peer: &Peer, ev: &str) -> Event\`（填 fp8、peer、path、id、name（\`cut\`））

做法：
- 只在 \`log.event\` 旁边加一行 \`state.sec_ledger.add(…)\`，不解析 service.log（规格 §7.2.1）。
- \`log_request\`：从 \`what["op"]\` 算 \`tier_of\`；\`Tier::List\` 不记；另外 peer.rs \`Op::Logs\` 成功的那一支也调一次（kind \`logs\`，同一 fp8 读这台 10 分钟只记一条）。
- 补 fp（规格 §7.2.2）：被拒的 \`trust\`（peer.fp 已有值时）、\`request\`、\`session_start/end\` 的 service.log 行加 \`"fp8"\`。
- 写盘：按 UTC 日一个文件，追加；超过 \`DAY_MAX\` 后只在内存里计数，下一次写进当天文件末尾一行 \`{"t":…,"ev":"dropped","n":N}\`（跨天或进程退出前补写一次即可）。删 30 天以前的文件（每天第一次写时顺手删）。文件 0600。写失败不影响服务。
- 测试里 service 的 home 在临时目录，账跟着走。

- [ ] **Step 1: 写失败的测试**（\`sec::ledger::tests\`）：
  - \`ledger_writes_one_file_a_day_and_reads_back\`
  - \`ledger_caps_a_day_at_2mb\`：写 3 MB 的事件，文件不超过 \`DAY_MAX + 1 行\`，读回最后一行是 \`dropped\`。
  - \`ledger_drops_files_older_than_30_days\`
  - \`logs_reads_are_kept_once_per_ten_minutes\`
  - \`list_requests_are_not_kept\`：\`tier_of("list_apps")\` 的不记，\`open_term\` 记。
  - \`names_are_cut_to_64\`
- [ ] **Step 2:** \`nice -n 19 cargo test -j 4 -p rapp-service --lib sec::\` → 失败。
- [ ] **Step 3:** 实现 \`Ledger\` 并把各记账点接上。
- [ ] **Step 4:** \`-p rapp-service --lib\` 全过；\`cargo clippy -p rapp-service --all-targets -- -D warnings\` 干净。testkit 里断言 service.log 原样字段的测试先 \`rg -n '"trust"|session_start|"request"' rust/testkit/tests\` 看有没有受新字段 \`fp8\` 影响的，有就照新行为改（第 1 期漏过这一步）。
- [ ] **Step 5: Commit** \`feat(service): 安全事件账（30 天）和被拒的 trust、request、session 补 fp8\`

## Task 8：设备间请求和 hub 命令

**Files:** Modify \`rust/net/src/msg.rs\`（Op）、\`rust/service/src/peer.rs\`（\`serve_value\` 分派）、Create \`rust/service/src/sec/ops.rs\`、Modify \`rust/hub/src/lib.rs\`（命令分派，照 \`host_get\` 的写法）、\`rust/conn\`（如果出站调用要加函数，照 \`host_get\` 用的那个）

**Interfaces:**
- Consumes: Task 3 \`Local\`、\`rapp_sec::local::local\`；Task 7 \`Ledger::read\`。
- Produces（Task 9 填真逻辑，这里先接通）：
  - \`Op::SecFindings { since: u32 }\`、\`Op::SecScan\`、\`Op::SecLs { #[serde(default)] days: Option<u32> }\`、\`Op::SecAct { id: String, act: String, #[serde(default)] days: Option<u32> }\`
  - \`pub async fn request(state: &Arc<State>, peer: &Peer, op: Op) -> Value\`（ops.rs）：先过门（有 fp、\`!still_guest\`，公开电脑在 \`serve_value\` 开头已经挡掉），不过就记 \`sec_refused {reason}\` 并回 \`err("not allowed")\`。\`SecFindings\` 这一期就做完：\`local(&ledger.read(now - since*60), …)\` 加 \`device = 本机编号\`。另外三条调 Task 9 的 \`engine::scan_for_peer\`、\`engine::ls\`、\`engine::act\`（这一步先回 \`err("not yet")\`，Task 9 补）。
  - 这四个 op 不进 \`guest_may\`。
  - hub：\`sec_ls {id, days?}\`、\`sec_scan {id}\`、\`sec_act {id, fid, act, days?}\`，回事件同名，内容是那台的原样回答。
- [ ] **Step 1: 写失败的测试**：msg.rs 往返测试四个 op 的 JSON 名（\`{"op":"sec_findings","since":60}\` 等）；\`sec::ops::tests::guests_and_unkeyed_are_refused\`、\`sec_findings_answers_counts_of_the_ledger\`；hub 有现成命令测试的地方照着加 \`sec_ls_is_passed_on\`。
- [ ] **Step 2–4:** \`-p rapp-net -p rapp-service -p rapp-hub\` 失败 → 实现 → 全过。
- [ ] **Step 5: Commit** \`feat(sec): 设备间请求 sec_findings、sec_scan、sec_ls、sec_act，手机经 hub 转\`

## Task 9：引擎、时间表、租约、IPC

**Files:** Create \`rust/service/src/sec/engine.rs\`、\`sched.rs\`；Modify \`sec/mod.rs\`、\`ipc.rs\`（命令分派、\`OWNER_ONLY\` 加 5 条）、\`lib.rs\`（\`tasks.extend\` 里加 \`sec::sched::spawn(state.clone())\`，约 775–802 行）

**Interfaces:**
- Consumes: Task 2–5 全部；Task 8 的 op；\`center_doc::{get_doc, edit_doc}\`；\`at_device_for\`（ipc.rs，问别的设备，照 \`host_settings_at\`）。
- Produces:
  - \`pub struct Schedule { pub on: bool, pub every_h: u32, pub daily: String /* "08:30" */ }\`（\`schedule.json\`）
  - \`pub const TICK_SECS: u64 = 900;\`（测试用环境变量 \`RAPP_SEC_TICK\` 改，秒）
  - \`pub async fn run(state: &Arc<State>, why: Run) -> Result<Report, String>\`，\`enum Run { Tick, Collect, Now }\`：问中继摘要（第 1 期 \`fetch\`）→ 本机 \`local()\` → \`Collect\`/\`Now\` 时向本家其他电脑（\`crate::pipe::known_hosts\` 里的电脑，手机不问）并发发 \`SecFindings { since: 上次收到现在 }\`，每台 20 秒，失败写进 coverage（「X 没查到（连不上）」，回 \`unknown op\`/\`bad request\` 的写「X 还没升级」）→ \`scan\` + \`family\` + 按 fp8 \`merge\` → 去掉 \`Allow::covers\` 的 → \`Book::merge\` → 存 → \`baseline.learn\` → 交给 Task 10 的 \`notify::after(state, &merged, &book)\`。只有一个在跑（\`busy\`）。连着两次失败计进 \`status.fails\`。
  - \`pub async fn status(state) -> Value\`（形状见「数据约定」）；\`ls\`、\`show\`、\`act\`（\`ok\` → \`Allow::ok\` + 状态「正常」 + 基线学进去；\`quiet\` → \`Book::quiet\`；\`mine\` → \`Allow::mine\` + \`Baseline::mine\`；\`seen\` → 「已看」）。
  - \`scan_for_peer\`：自己是汇总那台就 \`run(Now)\`，否则 \`not_summarizer\`。
  - 租约（规格 §5.4）：每次 \`Tick\` 先看 prefs \`sec\`：没有、过期、是自己 → 写成自己（\`until = now + 3*TICK\`，\`counts = book.open()\`）；别人的且没过期 → 这一轮不汇总，只答 \`sec_findings\`。409 重试一次再不行就这一轮不汇总。\`sec_on {take:true}\` 直接写成自己。没有中心服务（\`has_center\` 为假）→ 开了开关就汇总；\`status.both\` 列出也在查的（问 \`known_hosts\` 里各台 \`SecLs\` 的 \`status.on\`，每 6 小时一次即可）。
  - IPC 分派：\`sec_status\`、\`sec_ls\`、\`sec_show\`、\`sec_scan\`（保留第 1 期 \`since\` 校验；汇总那台跑全套，不是的回第 1 期的只问中继的报告并带 \`relay_only: true\`）、\`sec_on\`、\`sec_off\`、\`sec_ok\`、\`sec_quiet\`、\`sec_mine\`、\`sec_act\`；带 \`device\` 的转给那台（Op）。\`OWNER_ONLY\` 加 \`sec_on\`、\`sec_off\`、\`sec_ok\`、\`sec_quiet\`、\`sec_mine\`、\`sec_act\`（数组长度跟着改）。
  - 开通（\`sec_on\` 从关到开）时（规格 §4.3、§4.5）：摘要里此刻在册的设备全部 \`Baseline::mine\` 不重设 \`first\`（只标认得的），再拿已有数据预学一遍：中继摘要 48 小时、本机账 30 天、各台 \`SecFindings { since: 30 天 }\`；\`Baseline.from\` 取这些数据里最早的时间。测试 \`turning_on_prelearns_and_knows_the_family\`。
  - 时间表：\`spawn\` 每 \`TICK\` 醒一次；没开就睡；开了跑 \`Tick\`；距上次 \`Collect\` 满 \`every_h\` 跑 \`Collect\`；过了今天的 \`daily\` 时刻、今天还没出 → \`notify::daily\`。
- [ ] **Step 1: 写失败的测试**（\`sec::engine::tests\`，用假中继摘要和假的别台回答；能纯函数测的抽成纯函数测）：
  - \`ten_quiet_rounds_send_nothing\`（验收第 5 条）：10 轮没新发现 → outbox emit 0 次，推送 0 次。
  - \`lease_is_taken_renewed_and_left_to_the_holder\`；\`lease_conflict_retries\`；\`expired_lease_is_taken_after_three_ticks\`（验收第 11 条的单元版）。
  - \`no_center_both_on_is_said\`。
  - \`old_peer_is_in_coverage\`；\`old_relay_still_runs\`（验收第 12 条：中继回 \`bad request\`，别的照跑，coverage 含「中继还没升级」）。
  - \`allowed_findings_are_left_out\`；\`ok_learns_the_scope\`。
  - IPC：\`owner_only_lists_the_sec_commands\`（\`OWNER_ONLY\` 含那 6 条）。
- [ ] **Step 2–4:** \`-p rapp-service --lib sec::\` 失败 → 实现 → 全过；clippy 干净。
- [ ] **Step 5: Commit** \`feat(service): 安全巡检引擎、时间表和租约\`

## Task 10：呈现出去：emit、推送锁屏、早报那一行

**Files:** Create \`rust/service/src/sec/notify.rs\`；Modify \`rust/service/src/push.rs\`（加 \`pub(crate) async fn send_sec(state: &State, n: u32)\`）、\`website/push-api.mjs\` + \`website/push-api.test.mjs\`、\`gui/darwin/Localizable.xcstrings\`、Host 日报：\`rust/patrol/src/round.rs\`（\`daily_text\` 接受一行附加文字）和调它的 \`rust/service/src/host/component.rs\`

**Interfaces:**
- Consumes: Task 5 \`Merged\`、\`Book::open\`、\`counts_on\`、\`daily_line\`。
- Produces:
  - \`pub async fn after(state: &Arc<State>, m: &Merged, book: &Book)\`：新的或升到「高」的（没被 \`quiet_until\` 挡住、24 小时内没提醒过——\`sent.json\` \`{id: unix 秒}\`）→ 每条 \`outbox.emit({"t":"emit","src":"sec","level":"ask","key":"sec-<id>","text":"安全巡检：有 N 件要你看（高）"})\`，N = \`book.open().high\`；再 \`push::send_sec(state, N)\` 一次。「中」不推（第 3 期小弟建议推时再说）。
  - \`pub async fn down(state)\`：\`status.fails\` 到 2 时 emit \`{"level":"ask","key":"sec-down","text":"安全巡检停了"}\` 一次；恢复后 emit \`{"level":"clear","key":"sec-down"}\`。
  - \`pub async fn daily(state, book)\`：本机有 Host（看 \`host/component.rs\` 怎么判断 Host 开着）→ 不发，留给 Host 日报；没有 → emit \`{"level":"info","key":"sec-daily","text": daily_line(昨天)}\`。
  - 名单快到期（规格 §4.3）：\`Allow::expiring\` 非空时早报那一行后面加「有 N 条你说过正常的快到期了，去安全巡检页看看」。测试 \`daily_asks_about_expiring\`。
  - \`pub fn daily_for_host(state: &State) -> Option<String>\`：汇总那台、开着 → \`daily_line(昨天)\`；Host 日报在 \`daily_text\` 结果后面另起一行加上（不经 IPC：同一个进程，直接调；和规格「sec status --json」不一样，记进「和规格的差别」）。
  - 推送：\`send_sec\` 对每台登记的手机发 \`{"ticket","n","k":"sec","c": "<reg.c>-sec"}\`（不带 \`r\`），守安静时段（\`rapp_push::in_quiet\`）。网关 \`onlyKeys\` 允许 \`k\`，\`k === "sec"\` 时 \`loc-key\` 用 \`PUSH_SEC_ONE\`（n=1）/\`PUSH_SEC\`（\`loc-args [n]\`），\`thread-id\` \`sec\`；\`k\` 别的值回 400。Localizable 三种语言：\`PUSH_SEC_ONE\` = 「安全巡检：有 1 件要你看」/ "Security check: 1 thing needs you" / 日文；\`PUSH_SEC\` = 「安全巡检：有 %@ 件要你看」/ "Security check: %@ things need you"。
  - 安卓：先看 hub 里安卓的本地提醒是怎么弹的（\`rust/hub\` 里 push / notify 相关）。能用同一个通道按件数弹就做；要大改就不做，写进报告「第 3 期要接的」。
- [ ] **Step 1: 写失败的测试**：
  - \`emit_has_no_ip_name_or_id\`（验收第 6 条的单元版）：一条 L4 高（带 IP \`112.97.3.4\`、名字 \`MacBook-Air\`、编号 \`512345678\`）过 \`after\`，outbox 里正文不匹配 \`\\d+\\.\\d+\\.\\d+\\.\\d+\`、不含名字、不含编号；键是 \`sec-<id>\`。
  - \`reminded_at_most_once_a_day\`；\`quiet_for_30_days_is_not_reminded\`。
  - \`down_after_two_fails_and_cleared\`。
  - \`daily_without_host_emits_sec_daily\`；patrol：\`daily_text_carries_the_sec_line\`。
  - 推送：\`push::tests::sec_body_has_only_count_and_kind\`（body 的键正好是 \`ticket\`、\`n\`、\`k\`、\`c\`）。
  - 网关：\`push-api.test.mjs\` 加 \`k=sec 用安全巡检那句\`、\`k 是别的值回 400\`；\`cd website && node --test push-api.test.mjs\`。
- [ ] **Step 2–4:** 失败 → 实现 → \`-p rapp-service -p rapp-patrol -p rapp-push\` 和 node 测试全过。
- [ ] **Step 5: Commit** \`feat(sec): 高的推出去只带件数，锁屏推送，早报那一行\`

## Task 11：CLI

**Files:** Modify \`rust/cli/src/sec.rs\`（和 \`main.rs\` 的子命令表）；Test \`rust/cli/tests/sec_scan.rs\`（加）或 \`sec.rs\` 里单测

**Interfaces:** 调 Task 9 的 IPC；会改东西的几条带 owner.token（看 CLI 里 \`set_password\` 那几条怎么带）。
- \`rapp sec on [--every 6h] [--daily 08:30] [--take]\`：回 \`held\` 时说「现在是 X 在查。要换到这台，加 --take」。
- \`rapp sec off\`、\`rapp sec status [--json]\`（「谁在汇总、上次什么时候跑的、哪一项没查全」）、\`rapp sec ls [--level 高|中|低] [--days 7] [--json]\`、\`rapp sec show <编号>\`（第 1 期 \`Report::text\` 那种全文）、\`rapp sec ok <编号> [--days 90]\`、\`rapp sec quiet <编号>\`、\`rapp sec mine <fp前8位>\`。
- [ ] **Step 1:** 参数解析的单测（\`--every 6h\` → 6；\`--daily 8:30\` 不收，要 \`08:30\`；\`--level\` 只收三个字）。
- [ ] **Step 2–4:** \`-p rapp-cli\` 失败 → 实现 → 全过。
- [ ] **Step 5: Commit** \`feat(cli): rapp sec on/off/status/ls/show/ok/quiet/mine\`

## Task 12：Windows 登录前那份账（cfg(windows)）

**Files:** \`rust/svc-windows/src/service.rs\`（\`prelogin_env\` 约 77–91 行加 \`RAPP_SEC_EVENTS_DIR=%ProgramData%\\rapp\\sec\`）、\`rust/svc-windows/src/guard.rs\` 或新文件（建目录、设权限）、\`rust/service/src/sec/ledger.rs\`（\`#[cfg(windows)] pub fn prelogin_dir() -> Option<PathBuf>\`；用户这边答 \`sec_findings\`、跑 \`local()\` 时把那边的账也读进来，事件 \`src = "prelogin"\`，发现的 evidence source 写「登录前那份账」）

- 权限（规格 §7.2.7，Host 小弟定的）：目录 SY、BA 完全控制，机主用户只读。svc-windows 里找它知道的机主用户 SID（看 \`settings.rs\`、\`system.rs\` 里有没有登记的机主或控制台用户）；找不到就只给 SY、BA，用户这边读不了时 coverage 写「登录前那份账读不到」，不报错。用 \`rapp_net::win::set_private\` 或 \`guard.rs\` 的 SDDL 写法。
- [ ] **Step 1:** 能在 Mac 上跑的单测：\`ledger::tests::prelogin_events_are_read_with_their_source\`（用临时目录代替 ProgramData，函数参数注入路径，不靠 cfg）。
- [ ] **Step 2–4:** 失败 → 实现 → 过；**Windows 交叉 clippy**：\`nice -n 19 cargo clippy -j 4 --target x86_64-pc-windows-gnu -p rapp-svc-windows -p rapp-service -p rapp-sec -p rapp-net -p rapp-hub -p rapp-cli -p rapp-testkit --all-targets -- -D warnings\` 干净（包名以 Cargo.toml 为准）。
- [ ] **Step 5: Commit** \`feat(svc-windows): 登录前那份安全事件账，机主能读\`

## Task 13：GUI

**Files:**
- Create \`gui/lib/pages/sec_page.dart\`（列表 + 开关 + 现在查一次 + 早报那一行）、\`gui/lib/pages/sec_detail.dart\`（详情 + 按钮 + 吊销说明）、\`gui/lib/pages/sec_model.dart\`（JSON → Dart，纯的）
- Modify \`gui/lib/service_client.dart\`（\`secStatus/secLs/secShow/secScan/secOn/secOff/secAct\`，走 \`_remoteRequest\`，带 \`device\` 时转给那台）、\`gui/lib/hub_client.dart\`（\`secLs/secScan/secAct\` 走 \`_request\`）、\`gui/lib/ui/side_panel.dart\`（「全局设置」里加一行「安全巡检」，key \`sec-settings\`，照「放行」那一行）、\`gui/lib/phone/settings_page.dart\`（手机加同一行）、\`gui/lib/l10n/pages/pages_{en,zh,ja}.arb\` + \`scripts/gen-l10n.sh pages\`
- 「编号不在了」（规格 §7.3.3、§7.5）：手机设备列表里，hub 说过 \`this ID is gone\`（\`Drop.idGone\`）的主机，那一行显示「这个 ID 已经不在了」和两个按钮「删掉」「重新添加」（删掉走现成的 \`removeHost\`，重新添加打开现成的加设备表单并带上名字）。\`add_device_form.dart:138\`：只走局域网、填了地址的主机关机时不说「没有这个 ID」，说「连不上：对方可能关机了」——先看加设备时 hub 回的是哪句，按回的字分。
- Tests: \`gui/test/pages/sec_page_test.dart\`、\`sec_model_test.dart\`、\`gui/test/ui/sec_side_panel_test.dart\`、改 \`add_device_form\` / 设备列表的现有测试

页面（规格 §5.2、§6.4、§6.5；字照 CLAUDE.md）：
- 顶上：开关「定时巡检」(Scheduled check)；别人在查时开关下写「现在是 X 在查」，打开会先问「现在是 X 在查，换到这台吗？」（对应 \`sec_on {take:true}\`）；\`both\` 非空写「X 和 Y 都在查，关掉一台」。按钮「现在查一次」(Check now)，跑着时转圈，回来后列表刷新；\`not_summarizer\` 时提示「这台不在查。在 X 上查」。手机上没有开关，只能看和「现在查一次」（发给汇总那台）。
- 早报那一行：\`status.yesterday\` → 「安全巡检：昨天 0 件高、2 件中、5 件低」；\`learning\` 时后面加「还在熟悉你的设备」。
- 「没查全」：\`status.coverage\` 每条一行，灰字。
- 列表：未处理的在上，每行：程度小标（高红、中橙、低灰，用主题里现有的警示色）、标题、时间（本地）、设备名。点开详情。下面两个折叠：「历史」(History，90 天全部)、「我说过正常的」(Marked normal，名单，每条带到期日)。
- 详情：照规格草图一、二：标题、hint、谁 / 从哪（完整 IP）/ 连了谁 / 几次 / 后果 / 怎么办；按钮按 \`finding.actions\`：「正常」(Normal) → \`ok\`；「30 天别报」(Quiet 30 days) → \`quiet\`；「是我加的」(I added it) → \`mine\`；「吊销这台」(Revoke) → 只弹说明（Q1）：「这台要在中继那边吊销。把下面这条命令交给中继管理员：」+ 可复制的 \`rapp-relay revoke <fp>\` +「以后能在这里直接吊销」；「稍后再说」→ \`seen\`。打开详情时把「新」标成「已看」。
- 设备名一律当普通文字显示（不解析）。

- [ ] **Step 1: 写失败的测试**：
  - \`sec_model_test.dart\`：一份 \`sec_ls\` JSON（按「数据约定」造）读成模型，字段齐；缺字段不崩。
  - \`sec_page_test.dart\`（照 \`ai_usage_test.dart\` 的 pump 方式，假客户端）：显示早报那一行原文；高在中前面；点一条进详情、详情有完整 IP；点「吊销这台」弹出的说明里有 \`rapp-relay revoke\`，且没有发出任何吊销请求；点「正常」发出 \`act: ok\`；\`both\` 时有「都在查」；手机模式没有开关。
  - \`sec_side_panel_test.dart\`：「全局设置」里点 \`sec-settings\` 打开安全巡检页（照 \`trust_devices_side_panel_test.dart\`）。
  - 设备列表 \`idGone\` 那一行有「删掉」「重新添加」；加设备表单按回的字分清「没有这个 ID」和「可能关机了」。
- [ ] **Step 2:** \`cd gui && ~/development/flutter/bin/flutter test test/pages/sec_page_test.dart …\` → 失败。
- [ ] **Step 3:** 实现；新字加进 \`pages\` 三个 arb，\`scripts/gen-l10n.sh pages\`。
- [ ] **Step 4:** \`flutter analyze\` 没有问题；\`flutter test\` 全量过。没动 \`gui/android/\` 就不跑 build-android（动了就跑 \`scripts/build-android.sh debug\`）。
- [ ] **Step 5: Commit** \`feat(gui): 全局设置里的安全巡检页，早报那一行，手机上「编号不在了」\`

## Task 14：验收测试、截图、全量门禁、交付

**Files:** Create \`rust/testkit/tests/sec_patrol.rs\`；\`gui/test/pages/sec_shots_test.dart\`；报告、Windows 包

- [ ] **Step 1: testkit 验收**（照第 1 期 \`rust/testkit/tests/sec_scan.rs\` 起中继和设备的方式；\`RAPP_SEC_TICK\` 调成 1–2 秒）：
  - \`new_device_is_high_within_a_tick_and_the_center_has_no_ip\`（验收第 6 条）：开了巡检，第二台新设备入网 → 一个周期内 \`sec_ls\` 有一条高；中心服务 events 里的 emit 原文不匹配 IP 正则、没有设备名、没有编号。
  - \`findings_never_reach_who_group_or_round_table\`（验收第 7 条）：跑完以后中心服务 who、chat、events 全文里找不到这条发现的 IP、fp8、设备名。
  - \`two_summarizers_one_writes_and_the_other_takes_over\`（验收第 11 条）：两台都开，同一周期只有一台的 \`findings.jsonl\` 有内容、emit 只一份；停掉拿租约的那台，3 个周期后另一台拿到租约。
  - \`a_wrong_password_on_one_computer_shows_on_the_summarizer\`：B 上 3 次错密码 → A \`Collect\` 后有 L7，evidence 来源是 B。
  - \`old_relay_scan_still_finishes\`（验收第 12 条的集成版，若第 1 期已有就不重复）。
  - \`sec_on_wants_the_owner\`：不带 owner.token → \`owner only\`。
- [ ] **Step 2: 截图**：\`sec_shots_test.dart\`（照 \`diag_shots_test.dart\`，\`--dart-define=RAPP_SHOTS_DIR=…\`），假数据：今天那件事（中，草图一）、新设备入网（高，草图二）、几条低；深（\`RappTheme.matrix\`）浅（\`RappTheme.paper\`）各一张安全巡检页、各一张早报那一行（手机首页那张消息卡，正文是 \`daily_line\` 的字，复用 \`phone/widgets.dart\` 的消息卡）。输出到 \`/Users/bruce/rapp/agent/250068177/crew/sec-patrol-p2-shots/\`。用 \`sips -g pixelWidth -g pixelHeight\` 查尺寸，主会话不打开图片。
- [ ] **Step 3: 全量门禁（Mac）**：
  - \`cd rust && nice -n 19 cargo clippy -j 4 --workspace --all-targets -- -D warnings\`
  - Windows 交叉 clippy（Task 12 那条）
  - \`nice -n 19 cargo test -j 4 --workspace --no-fail-fast\`（含 testkit 全量；沙箱里起不来终端的那些记下名字和命令给 zsh-3）
  - \`cd gui && flutter analyze && flutter test\`
  - \`cd website && node --test push-api.test.mjs\`
- [ ] **Step 4: Windows 包**：\`git bundle create /Users/bruce/rapp/agent/250068177/crew/sec-patrol-p2-win/sec-patrol-p2.bundle main..feat/sec-patrol-p2\`，\`git bundle verify\`，写 \`.sha256\` 和 \`README.md\`（Windows 上要跑的专项命令：svc-windows 和 service 的测试、Windows 门禁 \`scripts/check-windows.ps1\`、人工验收第 16 条的步骤）。
- [ ] **Step 5: 报告** \`/Users/bruce/rapp/agent/250068177/crew/sec-patrol-p2-report.md\`：提交表、和规格不一样的地方、测试数字、要 zsh-3 沙箱外跑的命令、截图位置、第 3 期要接的东西、顺带发现的问题。

---

## 和规格的差别（做的过程中往下记）

- 早报那一行：Host 日报在同一进程里直接调 \`sec::notify::daily_for_host\`，不经 IPC \`sec status --json\`。
- 手机看列表和点按钮：规格只写了 \`sec_findings\`、\`sec_scan\`，这期多加 \`sec_ls\`、\`sec_act\` 两个设备间请求，门和 \`sec_findings\` 一样。
- 「30 天别报」不进名单，记在发现上（\`quiet_until\`）：照样记、详情看得到，只是不提醒。

- 账的目录：`state.home` 本来就是 `<RAPP_HOME>/local`，所以是 `<home>/sec`（就是规格的 local/sec）。登录前的服务：有 `RAPP_SEC_EVENTS_DIR` 才记（Windows `%ProgramData%\rapp\sec`，macOS `/Library/Application Support/rapp/sec`，都只给机主读），没有就一条不记，不碰机主的数据目录。
- 中继：换家时旧连接用关闭码 0、原因 `moved` 关掉（不是 `revoked`，这台没被吊销）；`audit_digest` 发现连接的家和登记里的不一样回 `moved`。
- 一台电脑一天一条发现（同一台的 L7、A4 合成一条）；A4 的修法连带列出这个端口原有的名单，不然 `--allow` 会把名单换掉。
- 「正常」按规则各记范围（`Finding.scopes`）；「是我加的」只盖 L4，不盖 A2（否则验收第 9 条不成立）。
- A1：学够以后也只看安静时段里这台没出现过的那一格；只算成功的请求，失败的请求不学、也不报 A2/A1/A7。
- L7：同一台 2 小时内的错密码算一串，跨零点也算；整串之后都登录成功才降成低。
- 发现簿按小时记次数（`Finding.by_hour`），同一小时取大、合计；分段由规则按时间算。同一台、同一天、有共同规则的就是同一条（编号不同也算），取编号小的。
- 账只记 `session_start`（`session_end` 只在 service.log 补 fp8）；被中继吊销记 `relay_revoked`，key 换了和 key 错都记 `relay_bad_key`（带原因）。
- 账满了（单天 2 MB）：被拒的 trust 每台每小时前 20 条照记，以后合成一行；成功登录、会话、转发、密码锁定这些另有 512 KB 留着；没记的条数进 coverage。
- emit 的键是每条发现一个随机代号 `sec-<代号>`（存在 sent.json），不是发现编号：编号是没加盐的哈希，中心服务能倒推出 IP 段或 fp8。点了「正常 / 是我加的 / 30 天别报」就 emit `clear` 收回。
- 租约：中心服务一时不答，按上次读到的租约；只有确实没有中心服务才「谁开谁汇总」。prefs 文档 `sec` 另记 `daily`（当天早报谁发过），换人不重发。
- 别的电脑回的 `sec_findings` 不照单全收：状态归新、去掉 quiet_until 和 note、程度只认高中低、字截短、30 天外的计数丢掉；回复约 900 KB 封顶，先丢低的。`sec_ls` 同样封顶，回 `cut`。
- Schedule 多一个 `since`（开通的时刻），开通前就在册的设备算认得的。「是我加的」顺带把这条标成「已处理」。
- GUI：多一个 `gui/lib/pages/sec_source.dart`（本机 / 手机两种数据源）；加设备的新字放在 `ui_a`；「重新添加」带上编号（表单没有名字栏）。
- 安卓锁屏：没做。安卓的提醒是 hub 看会话列表、Dart 弹本地通知，要让 hub 去问汇总那台、加一种提醒、加 Dart 和文案、点开进安全巡检页，留到第 3 期。iOS 推送点开没有 `r`，就是打开 app。
