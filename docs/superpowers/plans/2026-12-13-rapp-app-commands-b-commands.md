# rapp app 命令层：服务、命令行、东家点头、记录 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development。所有子 agent 一律用 Opus。

**Goal:** 在任何一台设备的 rApp 终端里，能用 `rapp app ls/send/wait/read` 操作某台 Mac 上的 Claude、Antigravity、Grok Bot；每次发话前东家点过头（Host 可以按 app 一次放行）；发起和目标两台设备都有记录。

**Architecture:** 目标设备的服务拉起 `rapp-host app`（执行层，已合并），并记着「发出去还没取走」的那一句。发起设备的服务负责转发、请东家点头、记录。东家点头用现有的终端确认卡片：`rapp-term` 加一个 `ask` 操作，卡片挂在调用方的终端上，答了不往任何终端打字。命令行只解析、分段轮询、打印。

**Tech Stack:** Rust（rapp-cli、rapp-service、rapp-net、rapp-conn、rapp-term、rapp-testkit）；Flutter（卡片按钮文字、放行页）。

**Spec:** `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（**0.1 优先**，再看 §6.1、6.9、6.10）。执行层的接口见 `docs/superpowers/plans/2026-12-12-rapp-app-commands-a-exec.md` Task 4 和 `Sources/RappCore/AppActions/AppRequest.swift`；真机验收见 `…-a-acceptance.md`。参照现有的 `rapp term`：CLI `rust/cli/src/term.rs`；服务 `rust/service/src/term_cmd.rs`、`term_cmd/far.rs`；卡片 `rust/term/src/serve/commands/gated.rs`、`serve/gate.rs`；放行 `rust/net/src/trust.rs`、`rust/service/src/trust_cmd.rs`；拉起被控端 `rust/service/src/workers.rs`（`host_command`）。

## 执行层给的接口（照用，不改）

`rapp-host app` 从标准输入读一个 JSON，标准输出一行 JSON，退出码分情况。
- 请求：`{"verb":"ls"}`；`{"verb":"send","app","text","chat"}`；`{"verb":"wait","app","text","chat","seconds"}`（默认 20，上限 600）；`{"verb":"read","app","text","chat","seconds","minimizeAfter"}`（默认 15，上限 60）。`wait`、`read` 要的 `text` 是发出去的原文，`chat` 是 `send` 回来的 `title`。
- 成功：`send` 回 `id,title,wasMinimized,version,tested`（可能带 `restored`）；`wait` 回 `state`（`done`/`received`）；`read` 回 `reply,state`；`ls` 回 `apps[{id,name,running,version,tested,chat,minimized,busy,confirmEach}]` 和 `trusted`。还原过窗口的回话带 `restored:true`。
- 失败：`{"ok":false,"error","detail"}`。`not_running`/`no_window` 1，`usage`/`refused` 2，`permission`/`locked`/`lock`/`no_actions` 3，`human` 10，`busy` 11，`no_app` 12，`step` 13（带 `step`、`result`），`chat` 14，`switched`/`foreign` 15，`timeout` 16。

## Global Constraints

- 只做规格 0.1「提供」的部分。命令写法和 `rapp term` 一致：`<会话>` 是 `[<设备>/]<app>`，`<app>` 认名字或 id（规则同 `AppProfile.matches`：不分大小写、去空格和连字符；等于 id、名字或名字的第一个词）。
- 只有 macOS 能当目标；任何平台都能发起。对端版本旧回「那台设备要先升级 rApp」。
- 命令行退出码：0 成功；1 app 没在运行或没有窗口；2 用法不对或这句话不能发（含看不见的控制字符，`refused`）；3 其他（连不上、旧版本、没权限、锁屏、不支持、卡片被别的请求替掉 `void`、目标设备不接受没配钥匙的设备发话 `not_key_trusted`、待取记录读不出来 `pending_unreadable`）；4 不知道发出去没有（含对端回了不认识的 code）；5 不是在 rApp 的终端里运行（send/wait/read）；6 东家没同意（只有真的点了拒绝）；7 还在等东家，或卡片过期了（`expired`，同样的参数再运行一次重新请）；10 有人在用；11 在忙（含「上一句还没取走」）；12 没有这个 app；13 某一步核对不过；14 对话对不上，或者还没发过话；15 对话被切走或多了别人的话；16 超时，还没说完。
- 没点头就什么都不发。旧版 `rapp-term`、确认卡片关着、卡片发不出，一律当没点头。批准的是哪段字，就只发哪段字。
- 发出的全文、取回的全文只进记录文件（目录 0700、文件 0600），不进服务日志和访问记录。
- `send` 失败不重发；超时、连接断了一律回「不知道发出去没有」（退出码 4）。
- 给人看的话用中文大白话。
- 共用的 Mac：`nice -n 19`，不并行压。不改版本号、不打 tag、不 push。所有子 agent 用 Opus。
- 在 `.worktrees/app-cmd`（分支 `feat/app-cmd`）里做。

## Review Focus

1. 东家还没点头，调用方把 `send` 的文字改了再跑：旧的批准不能用在新文字上。→ Task 1、5。
2. `send` 发出去了但回话丢了（超时、对端掉线）：不自动重发，报「不知道发出去没有」。→ Task 4、6。
3. 发出去的结果没人 `read`：这个 app 不能永远「在忙」（30 分钟后放开）。→ Task 4。
4. 服务重启后，之前那次 `send` 还能 `wait`/`read`。→ Task 4。
5. 目标设备是旧版本、不是 Mac、没有 `rapp-host`：说清楚原因，不当成功。→ Task 4、6。

---

### Task 1: `rapp-term` 的 `ask` 操作

**Files:** Modify `rust/term/src/serve.rs`（新请求和分发）、`rust/term/src/serve/gate.rs`、`rust/term/src/serve/commands/gated.rs`、`rust/net/src/audit.rs`（新 `via`：`app`）、`rust/cli/src/audit.rs`（`via_word`）；测试放在这些文件现有的测试旁（`rust/term/tests/serve.rs` 等）。

**Interfaces (Produces):** serve 协议新操作

```
{"op":"ask","caller":<和 send 一样的写法>,"key":"app:<目标设备id>/<app id>","grant":true|false,
 "title":"…","allow":"允许使用"|"允许发送","text":"<全文>","hold":<秒>}
→ {"ok":true} | {"error":"waiting"|"denied"|"asking"|"no caller"|"too long"}
```

`denied` 带 `why`：`denied`（点了拒绝）、`void`（卡片没了或被替掉）、`expired`（过期）、`off`（卡片开关关着）。

行为：
- 卡片挂在调用方终端上（目标就是调用方终端），走现有的 `Gate`、窗口 y/n、电脑和手机的按钮、`reply`。
- 这类卡不因调用方终端的状态或输入变化而作废，只在终端没了或过期时作废。
- 点允许：直接定案为允许，**不往任何终端打字**。
- 复用旧卡的条件：调用方、`key`、全文都相同；字改了就出新卡。但旧卡还有调用方连着在等时，新的不同请求回 `asking`，旧卡不动。
- 等卡的命令只认自己开始等的那张卡（按卡号）；同一终端换上的别的卡对它来说就是 `void`，别的卡被允许也不会让它通过。
- 审计里 `via` = `app` 的行（出卡的和放行不出卡的）都不记全文：全文只在服务的记录文件里。
- `grant` 为真且调用方是本机的 Host（判定照现有「放开的种类只对 Host 生效」）：放行里已有 `key` → 立刻 `ok`，不出卡；出卡后被允许 → 当场写进放行。调用方不是 Host：当作 `grant` 为假。
- `grant` 为假的卡，记录不进「允许满几次就提议放开」（照 `Never::Publish` 那样标）。
- 卡片开关关着 → `denied`。`text` 超过 8192 字节 → `too long`，不截断。
- 卡片视图带 `allow` 字段（按钮文字）。审计记 `via` = `app`，不记全文以外的新东西。
- `hold` 的含义、超时回 `waiting`、重跑找回原卡，都和 `send` 的卡一样。

测试（每条一个）：调用方状态变了卡不作废；允许后没有终端收到输入；字改了是新卡；Host 有放行时不出卡；非 Host 有放行照样出卡；Host 允许 `grant` 卡后放行里有了这个 `key`；超长被拒；开关关着被拒；`grant` 为假的允许不进提议；终端没了卡作废。

### Task 2: 按钮文字和放行页

**Files:** Modify `gui/lib/hub_client.dart`（`TermCard` 加 `allow`）、`gui/lib/ui/rapp_card.dart`、`gui/lib/phone/reply_model.dart` 和手机上显示卡片按钮的地方、`gui/lib/pages/trust_page.dart`（`_label`）；Flutter 测试。

- `allow` 非空就当「允许」按钮的文字，否则照旧「允许这一次」。
- 放行页：`app:<设备id>/<app id>` 显示成「让 Host 用 <设备名> 上的 <app 名>」。app 名：`claude-desktop` → Claude，`antigravity-app` → Antigravity，`grok-bot` → Grok Bot，其他照写 id；设备名查不到就写 id。「收回」照现有逻辑。
- 测试：两种按钮文字；放行页三种 app 名和未知 id；设备名查不到。`flutter analyze` 无新问题。

### Task 3: 协议

**Files:** Modify `rust/net/src/msg.rs`（`Op::AppCmd { verb: String, args: serde_json::Value }`；`once()` 在 `verb == "send"` 时为真）、`rust/conn/src/dial.rs`（`reply_wait`：`AppCmd` 40 秒；`reply_limit`：同 `TermCmd`）；两处现有测试旁加测试（往返编解码、`once`、等待时间）。

### Task 4: 服务：执行、转发、在忙、记录

**Files:** Create `rust/service/src/app_cmd.rs`（带单元测试）；Modify `rust/service/src/workers.rs`（`run_app`）、`rust/service/src/ipc.rs`（`app_ls|app_send|app_wait|app_read`）、`rust/service/src/peer.rs`（`Op::AppCmd` 分发，和 `TermCmd` 一样只认放行的设备）、`rust/service/src/lib.rs`；`rust/testkit/src/bin/fake-rapp-host.rs`（`app` 分支：读标准输入、记下请求、按标记文件回一行 JSON 和退出码）。

**Interfaces (Produces):**
- `workers::run_app(state, request: &Value, wait: Duration) -> Result<(Value, i32)>`：用 `host_command` 拉起 `rapp-host app`，请求写进标准输入后关上，读第一行 JSON 和退出码；超时杀进程；请求和回话都不进日志。
- IPC：`{"cmd":"app_ls","device"}`、`{"cmd":"app_send","device","caller","app","text","chat","hold"}`、`{"cmd":"app_wait","device","caller","app","seconds"}`、`{"cmd":"app_read","device","caller","app"}`。回话 = 执行层那行 JSON 加 `code`（命令行退出码）；转发来的再带 `device`、`device_name`。

目标设备上（`app_cmd::local`）：
- 不是 macOS、找不到 `rapp-host`、登录窗口模式 → `{error:"unsupported", code:3}`。
- 先用 `ls` 把名字换成 id（同 `matches` 规则）：找不到 → 12。
- 待取记录 `local/app-pending.json`（0600），按 app id：`{text, chat, minimize, caller, origin, at}`。读写在进程内按 app 互斥。
- `send`：有待取记录且不到 30 分钟 → `{error:"busy", code:11, detail:"上一句还没取走"}`。否则调执行层（等 60 秒）；成功后写待取记录（`chat` = 回来的 `title`，`minimize` = `wasMinimized`）。
- `wait`：没有待取记录 → `{error:"chat", code:14, detail:"还没发过话"}`。调执行层 `wait`，`seconds` 取请求的值、不超过 20；回话带 `restored` 就把待取记录的 `minimize` 设为真。回 `state`，**不带正文**。
- `read`：没有待取记录 → 14。用待取记录调执行层 `read`（`minimizeAfter` = `minimize`）；成功才删待取记录。
- 执行层的退出码原样当 `code`（0/1/2/3/10–16）；进程起不来、超时、输出不是 JSON → `{error:"host", code:3}`。

发起设备上：本机直接走上面；别的设备用 `Op::AppCmd`，回话只挑认得的字段重建（照 `far::anew`）；`send` 不重发，超时或断开 → `{error:"unsure", code:4}`；`send` 的回话带了不认识的 code → 也是 4；对端回 `unknown op` → `{error:"old", code:3}`；连不上 → `{error:"offline", code:3}`；对端回 `not key-trusted` → `{error:"not_key_trusted", code:3}`。

目标设备上，`send` 只接受配好钥匙的设备（照 `Op::Trust`、`Op::HostAct`：`admit`），否则回 `{"error":"not key-trusted"}`、什么都不做；`ls`、`wait`、`read` 照旧。`send` 一要拉起 `rapp-host`，就先删掉这个 app 留着的已取回复（不管结果）。待取记录文件在但读不出来 → `send` 回 `{error:"pending_unreadable", code:3}`，不发。

记录：两边各写 `local/app-log/<日期>.jsonl`（目录 0700、文件 0600），每行：时间、调用方终端、发起设备、目标设备、app、对话名、动作（`send`/`read`）、发出的全文、取回的全文、结果码、批准方式（Task 5 填）。写记录时删掉 30 天前的文件。`ls`、`wait` 不记。

测试（假 `rapp-host`；跨设备照 `term_cmd/far.rs` 现有的 `Fake`/`meet` 办法）：每条规则一个；「服务重启后 `read` 还能取」；「发送超时回 4、假 host 只收到一次 send」；「记录里有全文，服务日志里没有」；「30 分钟后的待取记录不挡 `send`」；「对端旧版本 → old」；「非 Mac → unsupported」。

### Task 5: 服务：发话前请东家点头

**Files:** Modify `rust/service/src/app_cmd.rs` 和测试。

`app_send` 在**发起设备**上的顺序：
1. 没有 `caller` → code 5。
2. 问目标设备 `ls`，按名字或 id 找到 app：找不到 → 12；没在运行 → 1。
3. 调本机 `rapp-term` 的 `ask`：`key` = `app:<目标设备id>/<app id>`；`grant` = `!confirmEach`；`title` = 「Host 要往 <设备名> 的 <app 名>（对话「<对话名>」）发一句话」（调用方不是 Host 时把「Host」换成终端名）；`allow` = `grant` ? 「允许使用」 : 「允许发送」；`text` = 要发的全文；`hold` 照命令给的（默认 100）。
4. `denied`（`why` 是 `denied`）→ 6；`why` 是 `expired` → 7（`expired`）；`why` 是 `void` → 3（`void`）；`why` 是 `off` → 6；`waiting` → 7；`asking` → 11；`too long` → 2；其他错误（含旧版不认识 `ask`）→ 3，不发。出卡以前，文字里有看不见的字符（双向控制符、零宽字符、其他 Cf 字符，软连字符除外；以及换行、制表符以外的控制字符）→ 2（`refused`）。
5. 只有 `ok` 才发，发的就是给 `ask` 的那段字节。记录里写批准方式：`trusted`（放行里有，没出卡）、`approved`（点了允许）。

`ls`、`wait`、`read` 不出卡。测试：每个分支一个；「`confirmEach` 的 app 即使 Host 有放行也出卡」（假 serve 记下收到的 `grant`）；「没点头时目标设备没收到 send」；「批准后改了字再跑会出新卡」。

### Task 6: 命令行

**Files:** Create `rust/cli/src/app.rs`、`rust/testkit/tests/app_cmds.rs`；Modify `rust/cli/src/args.rs`（帮助和 `app`）、`rust/cli/src/main.rs`。

```
rapp app ls [设备] [--json]                                      列出能操作的图形 app 和它现在的对话
rapp app send [设备/]<app> --chat <对话名> [--hold 秒] [--json] [--] <文字>
rapp app wait [设备/]<app> [--timeout 秒] [--json]                等上一句说完（默认 600 秒）
rapp app read [设备/]<app> [--json]                               取回复
```

- `--` 之后都当文字；文字也可以是最后一个参数。`send` 的调用方取 `RAPP_TERM`。
- 退出码用回话里的 `code`。`wait` 一段一段问（每段 20 秒）：回 16 且总时间没到就再问；其他照出。
- 打印：回复正文经 `say::plain` 逐行处理（保留换行）；失败打印 `detail`，跨设备的前面加设备名。
- 帮助里写：发话前要东家在卡片上点头；退出码 7 时用同样的参数再运行一次接着等。
- 测试：解析的每种写法；端到端（假 `rapp-host`、真服务、真 `rapp-term`，照 `rust/testkit/tests/term_cmds.rs`）：`ls`；不在终端里 `send` → 5；点了允许后 `send`→`wait`→`read` 拿到正文、再 `read` → 14；拒绝 → 6 且假 host 没收到 send；第二次 `send` → 11。

### Task 7: 真机验收（主会话做）

在本机 rApp 的一个终端里（装好的版本要等发版后才有这些命令，所以先用本分支编出来的 `rapp`、服务和 `rapp-host` 在一个临时数据目录里起一个服务；做不到就等合并发版后用装好的 rApp 做）：
- 三个 app 各一轮 `send → wait → read`，第一次出卡、点允许（由我在窗口里按 y）；Host 放行后的第二次不出卡；Grok Bot 每次都出卡。
- 拒绝 → 6，app 里什么都没多；改字重跑出新卡。
- 发完不取，再发 → 11；取完再发正常。
- 两台设备上的记录各有一份全文；服务日志里没有全文。
- 结果写进 `docs/superpowers/specs/2026-12-12-rapp-app-commands-b-acceptance.md`。
