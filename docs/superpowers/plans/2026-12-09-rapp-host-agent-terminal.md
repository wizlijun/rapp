# Host Agent 终端 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (\`- [ ]\`) syntax for tracking.

**Goal:** \`host\` 组件改 3 处（定时送的话由用户写、删掉确认框提醒、Host 标记），配置从版本 1 升到 2，巡检和派活写成 2 个 skill。

**Architecture:** 组件框架加一个通用的「启动时升级存着的配置」钩子，\`host\` 用它把 \`patrol_minutes\` 转成 \`say\`。\`plan.rs\` 去掉 \`blocked\` 和 \`About::Question\`，送的字取自 \`cfg.say\`。标记由组件通过已有的本机 rapp-term 连接告诉 rapp-term（新请求 \`mark_host\`），rapp-term 在它给出的每种终端行里带 \`host_agent: true\`，所以本机、别的设备、\`rapp term ls --json\` 都看得到。

**Tech Stack:** Rust（rapp-service、rapp-term、testkit）、Flutter（gui）、Markdown skill。

**Spec:** \`docs/superpowers/specs/2026-12-09-rapp-host-agent-terminal-design.md\`（下称「规格」），它修改 \`2026-12-07-rapp-host-component-design.md\`（「旧规格」）。

## Global Constraints

- 只合并到本机 \`main\`；不改版本号、不打 tag、不推送（CLAUDE.md）。
- 这台 Mac 是共用的：\`cargo\` 一律 \`nice -n 19\`、\`CARGO_BUILD_JOBS=2\`，一次只跑一组测试。
- \`rust/service/src/host/\` 里除了升级的代码（\`upgrade.rs\`）和它的测试，不出现「巡检」和 \`host-blocked\`（规格 §7.9）。
- \`say.text\` 不进日志；目录和启动命令照旧不进日志。
- 通知 \`key\`：\`host-say-stuck\`；文字：\`<终端名> 的定时送话停了，输入框里可能有没发出去的字，请去看一下\`。
- 组件状态里的原因只把「巡检」换成「定时送话」：\`看不到 Host 的状态，没有定时送话\`、\`Host 的输入框里有没发出去的字，定时送话先停了\`。
- 3 份 skill 文件里不出现某个用户的名字、目录、设备号。

## 和规格不同的 1 处

规格 §4.3、§8.4 写的是行里的 \`host: true\`。rapp-term 的终端行（\`rust/term/src/list.rs\` 的 \`TermRow\`）已经有一个 \`host\` 字段（tmux 的远端主机，pty 行恒为 \`null\`），手机和电脑都按字符串读它。同名会冲突，所以字段叫 **\`host_agent: true\`**，只在为真时出现。规格 §8 写明了「不同意就改」，这一处在规格 §8.4 后面注明。

## Review Focus

1. 升级时 \`components.json\` 坏了（读不出）：不升级、不写文件，组件照旧用默认值的规矩（\`a_broken_file_runs_the_defaults\`）。→ Task 1 测试 \`a_broken_file_is_not_upgraded\`。
2. 升级之后用户用旧的 \`rev\` 存配置：被拒为 \`stale\`，不会悄悄把 \`say\` 冲掉。→ Task 1 测试 \`an_upgrade_bumps_rev\`。
3. 关着、没有配置的 Host 后来被打开（只开开关、不给配置）：没有 \`say\`，不会被当成「开着从没存过」再升级一次。→ Task 1 测试 \`switching_on_stamps_the_version\` + Task 3 端到端。
4. 别的设备的 rapp-term 行带 \`host_agent\`，而别的设备是旧版本：旧版本不认识这个字段，照常显示（Dart 解析只多读一个可选布尔）。→ Task 5 \`termListFromJson\` 测试：缺字段为 false。
5. rapp-term 重启（服务重启）后标记丢了：组件下一次看到行里没有 \`host_agent\` 就重新标。→ Task 4 测试 \`the_mark_comes_back_after_rapp_term_forgets\`。

---

### Task 1: 组件框架的配置升级

**Files:**
- Modify: \`rust/service/src/components/file.rs\`（\`Entry\` 加 \`version\`）
- Modify: \`rust/service/src/components/mod.rs\`（trait 加 \`upgrade\`，\`start_all\` 先升级，\`set\` 盖版本号）
- Test: \`rust/service/src/components/tests.rs\`、\`file.rs\` 里的测试

**Interfaces:**
- Produces:
  - \`Entry { on, rev, config, version: Option<u64> }\`，存在条目的 \`"config_version"\` 键；\`None\` 时 \`save\` 删掉这个键。
  - \`pub enum Upgrade { Keep, Replace(Value), Fail(String) }\`（\`components/mod.rs\`）。
  - \`Component::upgrade(&self, from: u32, config: &Value, on: bool) -> Upgrade\`，默认 \`Upgrade::Keep\`。

- [ ] **Step 1: 写失败的测试**（\`tests.rs\` 里加一个 \`config_version: 2\` 的测试组件，\`upgrade\` 把 \`{"old":n}\` 换成 \`{"new":n}\`，\`{"old":"x"}\` 返回 \`Fail\`，\`Null\` 且 \`on\` 时换成 \`{"new":0}\`）
  - \`an_old_entry_is_upgraded_once_at_start\`：文件里 \`{"on":true,"rev":3,"config":{"old":1}}\` → \`start_all\` 后文件里是 \`{"config":{"new":1},"rev":4,"config_version":2}\`，组件拿到的 \`ctx.config\` 是 \`{"new":1}\`；再 \`start_all\` 一次（新注册表读同一个文件）\`upgrade\` 不再被调用（计数器为 1）。
  - \`an_upgrade_bumps_rev\`：升级后用 \`rev: 3\` 去 \`set\` 配置 → \`stale\`。
  - \`a_failed_upgrade_leaves_the_file_and_shows_bad_config\`：\`{"old":"x"}\` → 文件字节不变，日志有 \`component_upgrade_failed\`，组件 \`ctx.bad_config()\` 为真。
  - \`keep_writes_nothing\`：没有条目、或 \`{"on":false}\` 无配置 → 文件不被创建/不变。
  - \`switching_on_stamps_the_version\`：\`set(on: true)\` 之后条目里有 \`"config_version":2\`；\`set\` 存配置同样盖上。
  - \`a_broken_file_is_not_upgraded\`：文件是 \`{\` → \`upgrade\` 没被调用，文件不变。
  - \`file.rs\`：\`version_round_trips\`（\`Some(2)\` 存取一致，\`None\` 不写键）。
- [ ] **Step 2: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-service --lib components\`，新测试编译失败。
- [ ] **Step 3: 实现**
  - \`start_all\` 里先对每个 \`supported\` 且 \`spec.config_version > 0\` 的组件：文件没坏时取条目，\`from = entry.version.unwrap_or(1)\`（以前所有带配置的组件都是 1），\`from < spec.config_version\` 才调 \`upgrade(from, &entry.config, entry.on.unwrap_or(default_on))\`。
  - \`Replace(v)\`：存 \`config = v, rev + 1, version = Some(spec)\`，日志 \`component_upgraded {id, from, to}\`。存失败照 \`Fail\` 处理。
  - \`Keep\`：不写文件。\`Fail(why)\`：不写，日志 \`component_upgrade_failed {id, err}\`（\`why\` 不含配置内容）。
  - \`set\` 每次存条目都把 \`version\` 设成 \`Some(spec.config_version)\`（为 0 的组件设 \`None\`）。
- [ ] **Step 4: 跑测试，确认通过**：同上命令，全部 \`ok\`。
- [ ] **Step 5: 提交** \`feat(components): 启动时升级存着的配置，存配置时记下版本\`

### Task 2: \`plan.rs\` 换成 \`say\`，去掉确认框提醒

**Files:**
- Modify: \`rust/service/src/host/plan.rs\`
- Create: \`rust/service/src/host/upgrade.rs\`（只放升级；「巡检」只在这里出现）
- Modify: \`rust/service/src/host/mod.rs\`

**Interfaces:**
- Produces:
  - \`pub struct Say { pub every: u64 /* 秒 */, pub text: String }\`；\`HostCfg { dir, start, name, say: Option<Say> }\`（去掉 \`patrol\`、\`blocked\`）。
  - \`Action::Remind { term: String }\`（只剩输入框那一种）；\`Action::Push { term, seq }\` 不变，送的字由组件取 \`cfg.say\`。
  - \`About\` 删掉；\`Mem::reminded(&mut self)\` 无参数。
  - \`pub const OLD_PATROL: &str = "巡检"\` 和 \`pub fn upgrade(from: u32, config: &Value, on: bool) -> Upgrade\`（\`upgrade.rs\`）。

- [ ] **Step 1: 改测试**
  - \`cfg_of(json!({"patrol_minutes": n}))\` 全部换成 \`cfg_of(json!({"say": {"every_minutes": n, "text": "x"}}))\`；原来 \`patrol_minutes: 0\` 的换成不写 \`say\`。
  - \`blocked_minutes\` 和 \`remind(since)\` 相关的行删掉；那几行的期望改成「不发 Remind」。
  - 新测试 \`no_say_no_push\`：\`cfg()\`（Null）下 Host 空闲 2 小时，\`next\` 里没有 \`Push\`，也没有 \`Clear\`（启动时那一次只在配了 \`say\` 时发）。
  - 新测试 \`a_question_sends_no_ask\`：配了 \`say\`，Host 停在 \`blocked\` 1 小时，\`next\` 里没有任何 \`Remind\`，也没有 \`Push\`。
  - \`parse\` 测试：\`say.text\` 为 \`""\`、3001 字节、含 \`\n\` 被拒；\`every_minutes\` 为 0、\`1.5\`、\`"1"\` 被拒；\`say\` 缺任一字段被拒；3000 字节通过；\`{"patrol_minutes":15}\` 的错误含 \`say\`，\`{"blocked_minutes":2}\` 的错误含 \`removed\`。
  - \`upgrade.rs\` 测试覆盖规格 §6 的 5 种：\`{"patrol_minutes":5,"blocked_minutes":2,"name":"n"}\` → \`Replace({"name":"n","say":{"every_minutes":5,"text":"巡检"}})\`；没有 \`patrol_minutes\` → 15；\`0\` → 没有 \`say\`；\`Null\` + on → \`Replace({"say":{"every_minutes":15,"text":"巡检"}})\`；\`Null\` + off → \`Keep\`；\`{"patrol_minutes":-1}\` 或非对象 → \`Fail\`；转出来的配置能被 \`HostCfg::parse\` 读。
- [ ] **Step 2: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-service --lib host\`。
- [ ] **Step 3: 实现**
  - \`parse\`：\`"say"\` 读成 \`Say\`（\`every_minutes\` 是 ≥1 的整数，乘 \`minute\`；\`text\` 非空、≤ \`rapp_term::pty::reply::MAX_TEXT\`（3000）字节、无控制字符）。\`"patrol_minutes"\` → \`Err("patrol_minutes is gone: write say, as {\"every_minutes\": 15, \"text\": \"...\"}")\`；\`"blocked_minutes"\` → \`Err("blocked_minutes is gone: the reminder at a question was removed; a question shows under 需要你 as any terminal's does")\`。
  - \`next\`：\`over\` 只剩 \`Some(()) => !held_up\`、\`None => may_stand && cfg.say.is_some()\`；去掉 \`question\` 的提醒；\`at_host\` 用 \`cfg.say.as_ref().map(|s| s.every)\` 取代 \`cfg.patrol\`（\`None\` 就不送）。\`Mem\` 去掉 \`question\`。\`question()\` 函数若无他用一并删掉。
  - \`NO_STATUS\`、\`UNSENT_INPUT\` 换成 Global Constraints 里的字。
  - \`upgrade.rs\`：照上面测试；旧配置先用 1 版的字段规矩检查（\`patrol_minutes\`/\`blocked_minutes\` 是非负整数，其余字段原样保留），不过就 \`Fail\`。
- [ ] **Step 4: 跑测试，确认通过**：同上。
- [ ] **Step 5: 提交** \`feat(host): 定时送的话由用户写，去掉停在确认框的提醒\`

### Task 3: 组件接上新配置和升级

**Files:**
- Modify: \`rust/service/src/host/component.rs\`
- Test: \`rust/testkit/tests/host_component.rs\`

**Interfaces:**
- Consumes: Task 1 的 \`Upgrade\`/\`Component::upgrade\`，Task 2 的 \`HostCfg.say\`、\`Action::Remind { term }\`、\`upgrade::upgrade\`。
- Produces: \`SPEC.config_version = 2\`；\`KEY = "host-say-stuck"\`；\`HostComponent.old_key: AtomicBool\`（升级过、旧 key 还没清）。

- [ ] **Step 1: 改端到端测试**
  - \`settings()\` 换成 \`{"start": [...], "say": {"every_minutes": 2, "text": "巡检"}}\`（测试里的字仍可以是「巡检」，测试不在 \`host/\` 里）。
  - 删掉停在确认框发 \`ask\` 的断言，改成 \`a_question_sends_nothing\`：Host 停在确认框 3 个「分钟」，中心服务没收到任何 \`ask\`，也没有定时送话进去。
  - 输入框那条：\`key\` 是 \`host-say-stuck\`，文字是 \`host 的定时送话停了，输入框里可能有没发出去的字，请去看一下\`；删字后收到 \`clear\`。
  - 新 \`an_old_config_is_upgraded_and_runs_as_before\`：\`saved(root, {"start": [...], "patrol_minutes": 2, "blocked_minutes": 1})\` 后启动 → 照常收到「巡检」；\`components.json\` 里 \`config\` 有 \`say: {every_minutes: 2, text: "巡检"}\`、没有 \`patrol_minutes\`/\`blocked_minutes\`、\`config_version\` 是 2；中心服务收到 1 次 \`{"level":"clear","key":"host-blocked"}\`；重启服务后配置字节不变、不再清 \`host-blocked\`。
  - 新 \`without_say_nothing_is_sent\`：配置没有 \`say\`，Host 被启动，等 3 个「分钟」\`got\` 为空；杀掉 Host 进程后照样再启动。
  - \`set\` 带 \`patrol_minutes\` 或 \`blocked_minutes\` → \`bad config: ...\`，提示里分别含 \`say\` 和 \`removed\`。
  - 组件条目的 \`desc\`、\`config_version: 2\` 跟着改。
- [ ] **Step 2: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-testkit --test host_component\`。
- [ ] **Step 3: 实现**
  - \`desc\`: \`开机后让这台电脑的 Host 回到岗位，按你写的时间给它送一句话\`。删 \`PATROL\` 常量，送 \`cfg.say.text\`（\`Push\` 和 \`push_to_empty_box\` 两处）。
  - \`upgrade\` 调 \`upgrade::upgrade\`；不是 \`Fail\` 时把 \`old_key\` 设为 true。
  - \`run\` 开头：\`old_key\` 为真就发 \`{"level":"clear","text":""}\`，\`key\` 用 \`upgrade::OLD_KEY\`（\`"host-blocked"\`，放在 \`upgrade.rs\`）；\`emit\` 返回 true 才把 \`old_key\` 置回 false（没连上中心服务就下次再发）。
  - \`Remind\` 的文字：\`format!("{} 的定时送话停了，输入框里可能有没发出去的字，请去看一下", name)\`。
- [ ] **Step 4: 跑测试，确认通过**：同上，再跑 \`nice -n 19 cargo test -p rapp-service --lib host\`。
- [ ] **Step 5: 确认 \`rg -n '巡检|host-blocked' rust/service/src/host/\` 只命中 \`upgrade.rs\`。**
- [ ] **Step 6: 提交** \`feat(host): 组件用 say，配置升到第 2 版，升级后清一次旧提醒\`

### Task 4: Host 标记走 rapp-term 的终端行

**Files:**
- Modify: \`rust/term/src/list.rs\`（\`TermRow.host_agent\`）、\`rust/term/src/serve.rs\`（\`Req::MarkHost\`、\`status_rows\`、\`named\`）、\`rust/term/src/serve/commands.rs\`（\`told\`）
- Modify: \`rust/service/src/term_cmd/far.rs\`（\`ROW\` 加 \`"host_agent"\`）
- Modify: \`rust/service/src/host/component.rs\`、\`plan.rs\`（\`TermRow.host_agent\`）
- Test: \`rust/term/tests/serve.rs\`、\`rust/testkit/tests/host_component.rs\`

**Interfaces:**
- Produces:
  - rapp-term 请求 \`{"op":"mark_host","term":"term:pty:<key>"|null}\` → \`{"ok":true}\`。服务端 \`Worker\` 里存一个 \`Mutex<Option<String>>\`（pty id），不落盘。
  - 每种行（\`status_rows\` 的 \`TermRow\`、\`told\`、\`named\`）在 id 等于标记时带 \`"host_agent": true\`，否则没有这个键。
  - \`plan::TermRow.host_agent: bool\`（\`#[serde(default)]\`）。

- [ ] **Step 1: 写失败的测试**
  - \`serve.rs\`：\`mark_host_puts_host_agent_on_that_row_only\`：2 个终端，标第 1 个 → \`list\`、\`told\`、\`named\` 里只有它有 \`host_agent: true\`；\`term: null\` → 都没有；标一个不存在的 id 也回 \`ok\`、没有行带标记。另加 \`watch\` 在标记变了之后发出新的一版行。
  - \`far.rs\`：已有的行过滤测试里加 \`host_agent\`，别的设备看得到。
  - \`host_component.rs\`：\`the_host_is_marked_while_the_component_is_on\`：组件开着 → 别的设备 \`list_terms\` 里 \`host\` 那一行 \`host_agent == true\`、另开的普通终端没有；关掉组件 → 没有任何行带标记、终端还在。
  - \`the_mark_comes_back_after_rapp_term_forgets\`：直接给 rapp-term 发 \`mark_host null\`，下一次 tick 后标记回来。
- [ ] **Step 2: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-term --test serve mark_host\`；testkit 同 Task 3 命令。
- [ ] **Step 3: 实现**
  - rapp-term：\`Req::MarkHost { term: Option<String> }\` 与 \`Named\` 同样只要 \`cfg\` 可用；确认服务转给别的设备的请求白名单（\`rust/service/src/term.rs\` 的 \`Op\`）里没有它，别的设备发不进来。
  - 组件：每次 \`look\` 之后，\`want\` = 恰好 1 个同名行时它的 id，否则 \`None\`；行里 \`host_agent\` 和 \`want\` 不一致就发 \`mark_host\`。\`run\` 结束（关掉、改配置、服务停）时发一次 \`mark_host null\`（和 \`clear\` 一样，限时 \`LAST_REPLY\`）。失败只记日志 \`host_mark\`，不影响别的动作。
- [ ] **Step 4: 跑测试，确认通过**：同上，加 \`nice -n 19 cargo test -p rapp-service --lib term_cmd\`。
- [ ] **Step 5: 提交** \`feat(host): 组件开着时 Host 终端的行带 host_agent 标记\`

### Task 5: 电脑和手机上显示「Host」

**Files:**
- Modify: \`gui/lib/hub_client.dart\`（\`TermRow.hostAgent\`）
- Modify: \`gui/lib/ui/local_terms.dart\`（电脑的终端列表行）
- Modify: \`gui/lib/phone/home_model.dart\`、\`gui/lib/phone/widgets.dart\`（手机首页卡片）
- Test: \`gui/test/\` 下已有的 \`hub_client\`、\`local_terms\`、\`home_model\` 测试文件

**Interfaces:**
- Produces: \`TermRow.hostAgent\`（\`bool\`，默认 false，读 \`r['host_agent'] == true\`）；\`HomeItem\`/\`WorkRow\`/\`DoneRow\` 加 \`hostAgent\`（默认 false）；公共小部件 \`HostBadge\`（\`gui/lib/ui/host_badge.dart\`）：圆角小框，字「Host」，和状态字同字号、\`t.muted\` 颜色描边，放在名字右边，名字放不下时名字先省略、标记不省略。

- [ ] **Step 1: 写失败的测试**：\`termListFromJson\` 读到 \`host_agent: true\` → \`hostAgent\` 为真，缺字段 → false；local_terms 的 widget 测试：带标记的行里找得到文字「Host」、别的行找不到；home_model 从终端行带出 \`hostAgent\`；手机卡片 widget 测试同上。
- [ ] **Step 2: 跑测试，确认失败**：\`cd gui && nice -n 19 ~/development/flutter/bin/flutter test <这几个文件>\`。
- [ ] **Step 3: 实现**：照 Interfaces；不改排序和任何点按行为。
- [ ] **Step 4: 跑测试，确认通过**：同上，再 \`flutter analyze\`。
- [ ] **Step 5: 提交** \`feat(gui): Host 终端在电脑列表和手机卡片上有「Host」标记\`

### Task 6: 巡检、派活 2 个 skill 和说明文件

**Files:**
- Create: \`integrations/claude-code/rapp-host-patrol/SKILL.md\`
- Create: \`integrations/claude-code/rapp-host-dispatch/SKILL.md\`
- Create: \`integrations/AGENTS-host.md\`

- [ ] **Step 1: 写 \`rapp-host-patrol\`**：front matter \`name: rapp-host-patrol\`，\`description\` 写明「收到『巡检』或用户在 Host 组件的定时送话里写的那句话时用」；正文是规格 §4.4 的 5 件事和 2 条不许做的；按 \`rapp-files\` 的写法：短句、命令放代码块、末尾「规则」（只在 \`RAPP_TERM\` 有值时用）和「安装（可选，rapp 不会替你装）」：复制到 Host 目录下的 \`.claude/skills/\`，不放进 \`~/.claude/skills/\`。
- [ ] **Step 2: 写 \`rapp-host-dispatch\`**：一圈 6 步（\`open\` 记编号 → \`send\` 任务写明「做完用 \`rapp res add\` 交出结果」→ \`wait --after <状态号>\` → \`read\` → 判断，没做完再 \`send\` → \`rapp res ls\`/\`rapp res get\` 取结果、\`end\` 收回）；写明之后一律用编号；退出码 4 = 停在确认框，只有自己开的才带 \`--answer\`；同时开着的不超过 8 个。命令和退出码先用 \`rapp term --help\`、\`rapp res --help\` 和 \`docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md\` 核对一遍。
- [ ] **Step 3: 写 \`AGENTS-host.md\`**：2 段内容合一份，照 \`integrations/AGENTS-files.md\` 的样子，安装一节写「放进 Host 目录下的 AGENTS.md」。
- [ ] **Step 4: 核对**：\`rg -n 'bruce|taichi|250068177|/Users/' integrations/\` 在这 3 份里没有命中；2 个 skill 和 \`AGENTS-host.md\` 的命令逐条一致。
- [ ] **Step 5: 实跑（规格 §7.10、§7.11）**：建临时目录，装上 skill，在 rapp 的终端里起 Claude Code 送「巡检」，看它跑了 \`rapp term ls\` 并一句话结束；再交一件「另开终端生成写着 ok 的文件交回来」的活，看它开、送、等、取、收。结果写进 \`tasks/todo.md\`；跑不了就写明没跑。
- [ ] **Step 6: 提交** \`feat(integrations): Host 的巡检、派活 skill 和 AGENTS-host.md\`

### Task 7: 文档、全量验证、合并

**Files:**
- Modify: \`docs/superpowers/specs/2026-12-07-rapp-host-component-design.md\`（开头一行指向新规格改的 3 处）
- Modify: \`docs/superpowers/specs/2026-12-09-rapp-host-agent-terminal-design.md\`（§8.4 注明字段名 \`host_agent\` 和原因）
- Modify: \`tasks/todo.md\`（实机检查：规格 §7 第 1–8 条；第 10、11 条的结果）
- \`2026-11-13-rapp-config-reference.md\` 没有列 \`host\` 的字段（已查），不改。

- [ ] **Step 1: 改文档。**
- [ ] **Step 2: 全量**：\`nice -n 19 cargo clippy --workspace --all-targets -- -D warnings\`；\`nice -n 19 cargo test -p rapp-service -p rapp-term -p rapp-testkit --no-fail-fast\`；\`flutter analyze\` + 改过的 \`flutter test\`。失败的先在 main 上对照，是旧问题就写明。
- [ ] **Step 3: 合并**：分支上 \`git merge main\`，再验 Step 2 里受影响的部分；main 上 \`git merge --no-ff feat/host-agent-terminal -m "merge: Host Agent 终端：定时送的话由用户写、去掉确认框提醒、Host 标记、巡检和派活 skill（feat/host-agent-terminal）"\`；删掉 worktree 和分支。
