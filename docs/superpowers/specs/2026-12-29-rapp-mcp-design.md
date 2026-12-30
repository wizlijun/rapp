# rapp mcp：Claude 应用和 Host 通话、派活（第一期）

日期：2026-12-29 · 状态：第一期实现在 `feat/rapp-mcp` · 来由：RAPP-261229-01（Claude 应用给不了本机 Host 发话），东家 11:19 定方向「用 MCP，尽量不动用 computer use」。

## 1. 要解决的事

Claude 应用（桌面版）里的对话要给各位 Host 派活、读回话。它的命令行是一台 Linux 小虚拟机，跑不了 macOS 的 `rapp`，也连不到本机的 `ipc.sock`；操作 rApp 窗口又只能给别的设备发话，还会换掉东家正在看的会话。

Claude 应用会在 Mac 本机起它配置里登记的 MCP 服务（stdio），对话里的 Claude 直接调用。所以 rApp 自带一个 MCP 服务 `rapp mcp`，跑在 Mac 上，用本机 rApp 自己的身份走本机 IPC，不要求虚拟机里有任何登录态。

## 2. 第一期的范围

- 新命令 `rapp mcp`：stdio 上的 MCP 服务，只有 4 个工具：`hosts`、`say`、`read`、`wait`（§4）。
- 新命令 `rapp mcp config`：打印给 Claude 应用粘贴的配置片段，macOS、Windows 各一份（§7）。
- service 加一种来源「Claude 应用」：话尾写「（来自 Claude 应用）」，审计记 `via: "mcp"`（§5）。
- 边界写死、有测试（§6）。

不在第一期：给任意终端发一句、读 Host 的聊天记录（`chat_log`）、交文件（`res put`）、东家收窄范围或一键关掉的开关、`say` 排队后等它送出。

## 3. 结构

```mermaid
flowchart LR
  subgraph Mac["东家的 Mac"]
    CA["Claude 应用<br/>（对话里的 Claude）"] -- "stdio：JSON-RPC 2.0<br/>一行一条" --> MCP["rapp mcp"]
    MCP -- "本机 IPC（ipc.sock / 127.0.0.1）<br/>chat_ls · host_send · term_read · term_find / term_watch" --> SVC["rapp-service"]
    SVC --> HT["本机 Host 的终端"]
    SVC --> AUD[("local/audit/<日期>.jsonl<br/>via: mcp")]
  end
  SVC -- "Op::TermCmd host_send<br/>args.from = mcp" --> FAR["别的设备的 rapp-service"]
  FAR --> FHT["那台的 Host 终端"]
```

- `rapp mcp` 是 `rapp-cli` 里的一个模块（`rust/cli/src/mcp.rs`），不拉新依赖，协议手写。
- 工具通过一个 `Ipc` 接口问 service：正式的是本机 IPC（`Local`），测试里是桩（§8）。`Local` 只放行 `chat_ls`、`host_send`、`term_read` 三种命令；`wait` 直接用 `rapp term wait` 的同一段代码（`term::wait_until`，它问的是 `term_find` 和 `term_watch`）。

### 3.1 协议

- 遵循 MCP **2025-11-25**。客户端在 `initialize` 里要 2025-06-18、2025-03-26 或 2024-11-05，就用它要的那一版回（这里用到的部分各版一样）；要别的，回 2025-11-25。
- 传输：stdio，一行一条 JSON-RPC 2.0 消息；stdout 上只有协议消息，说明和错误写 stderr。客户端关掉 stdin 就退出（还在做的工具调用最多再等 5 秒）。
- 方法：`initialize`、`ping`、`tools/list`、`tools/call`。通知（`notifications/initialized`、`notifications/cancelled` 等）收下不回；客户端发来的应答不理。
- `initialize` 回：`capabilities: {"tools": {"listChanged": false}}`，`serverInfo: {"name": "rapp", "title": "rApp", "version": <rapp 版本>}`，`instructions` 一段话说清 4 个工具和不能做的事。
- 错误码（JSON-RPC 2.0）：

| 情形 | code |
|---|---|
| 不是 JSON | -32700 |
| 不是对象（含批量数组，2025-06-18 起没有批量）、`jsonrpc` 不是 "2.0"、`id` 不是字符串或整数、`method` 不是字符串、一行超过 1 MiB | -32600 |
| 不认识的方法 | -32601 |
| `params` 不是对象、`tools/call` 没写 `name`、不认识的工具、`arguments` 不是对象 | -32602 |

- 工具参数不对（多了参数、数字越界）、做不成（Host 在忙、不在线）都不是协议错误：`tools/call` 照常回，结果里 `isError: true`，让对话里的 Claude 看得懂、能改了再试（§4.5）。
- 同时最多 8 个工具调用；再多的马上回 `isError`，`error: "busy"`。

## 4. 四个工具

每个工具都回 `content`（一段给模型读的中文）和 `structuredContent`（同样的事，JSON）。参数表里没有的参数一律拒绝（`inputSchema` 写了 `additionalProperties: false`，代码里也查）。`to` 在三个工具里一样：设备号、设备名或 Host 的名字（`hosts` 列出的）；先按设备号找，再按名字找（英文不分大小写）；不写就是这台电脑的 Host。名字对上不止一位时要写设备号。

### 4.1 hosts

- 参数：无。
- 做法：`chat_ls`（`rapp chat ls` 的同一条）。
- 回：`{"hosts": [{"name", "device", "device_name", "here", "status", "online", "term", "ask", "error"}]}`。`status` 是 `needs_you` / `news` / `working` / `idle` / `offline`；`online` = 不是 `offline` 且没有 `error`；`ask` 是它在等东家定的那句话。
- 文字：一位一行，「森·太一（这台电脑） 设备号 250068177：空着」。

### 4.2 say

- 参数：`to?`、`text`（必填）、`wait?`（0–600 秒）。
- 做法：`host_send`，和 `rapp host send [--on 设备] [--wait 秒]` 一样：`{"cmd": "host_send", "device": <设备号或 null>, "text": …, "from": "mcp"}`。本机和别的设备一个办法；不写 `to` 时不先列 Host。
- `wait`：Host 刚启动、在忙、在等人回答、有人在打字、状态刚变、排队满了，就每 2 秒再问一次（带 `again: true`，审计只记新的结果），直到送出或时间到；别的原因马上回。
- 回：`{"ok": true, "device", "device_name", "name", "term", "seq", "how", "queued", "pos"}`。`seq` 是这句话送进去时 Host 终端的状态号，给 `wait` 的 `after` 用。有人正在 Host 的终端里打字时这句话排队（`queued: true`，`pos` 第几个），空下来就送，最多等 30 分钟；第一期不等它送出。
- 一句话的长度和 `rapp host send` 一样：文字本身超过 3000 字节就不送；连同句尾来源超过 3000 字节由 service 拒绝（`too long`）。

### 4.3 read

- 参数：`to?`、`lines?`（1–500，默认 60）。
- 做法：先 `chat_ls` 找到那位 Host 的终端（`term`），再 `term_read` 那个终端最近 N 行。只读 Host 的终端：终端号只从 `chat_ls` 来，参数里不收终端。
- Host 不在线（没有终端）就不读，回 `error: "offline"`。
- 回：`{"ok": true, "host", "term", "lines", "text"}`；控制字符去掉。

### 4.4 wait

- 参数：`to?`、`timeout?`（1–600 秒，默认 60）、`after?`（状态号）。
- 做法：和 `rapp term wait <Host 的终端> [--after N] [--timeout 秒]` 是同一段代码。终端同样只从 `chat_ls` 来。
- 回：`{"ok": true, "host", "term", "state", "seq"}`。时间到了还在干活，`state` 是 `working`，不算错误，文字说「还在干活：60 秒到了。可以再等一次」。终端没了是错误 `gone`。
- Claude 应用对一次工具调用等多久有它自己的上限；等得久的，宁可多调几次短的 `wait`。

### 4.5 做不成时

`isError: true`，`structuredContent` 是 `{"ok": false, "error": <代号>, "message": <一句中文>}`。代号和 `rapp host send`、`rapp term` 的一样（`no host`、`working`、`blocked`、`typed`、`too long`、`offline`、`not_running` …），另加 `usage`（参数不对）、`not found` / `ambiguous`（`to` 对不上）。说法照 `rapp host send`，只把「加 --wait 秒」换成「带上 wait（秒）」，「没有在岗的 Host」不再叫人用 `rapp term send`。

## 5. 身份：「来自 Claude 应用」

- service 的 `host::send::From` 加一种 `Mcp { device }`。IPC 的 `host_send` 带 `"from": "mcp"`、又不在 rApp 终端里调（找不到调用者的终端）时，就是它。
- 话尾：本机 `（来自 Claude 应用）`；别的设备上 `（来自 <那台给这台起的名字> 的 Claude 应用）`。不写「不用回话」：Claude 会用 `read` 读回话，Host 照常在终端里回。
- 不冒充本机命令行：没有 `from` 的还是「来自本机命令行，不用回话」。
- 在 rApp 终端里跑的 `rapp mcp`（比如某个终端里的 Claude Code 把它配成了 MCP）：话尾写那个终端，照旧是 `From::Term`，不写成 Claude 应用。
- 东家从配对的手机发的话（`From::Owner`）不受影响。

### 5.1 跨设备

`far::host_send` 在 `Op::TermCmd` 的 `args` 里加 `"from": "mcp"`（只在没有调用者终端时）。那台设备 `host_send_here` 看到它，就用 `From::Mcp { device: Some(<名字>) }`。旧版本的设备不认识这个字段，照旧写「来自 X 的命令行，不用回话」。

### 5.2 审计

照现有 `host_send` 的写法记一行（几点、发给谁、原话带来源、结果），只是 `via` 和 `who` 都是 `mcp`（`rapp_net::audit::via::MCP`、`who::MCP`）。发话这台记一行；别的设备收话那台也记一行。`rapp audit` 显示成「Claude 应用｜Claude 应用给 Host 送话」。`wait` 期间重试只在结果变了时记（和 `--wait` 一样）。

## 6. 边界（硬的，有测试）

| 不能做的 | 怎么做到 |
|---|---|
| 往 shell 送命令、`term send` 到非 Host 终端 | 没有这样的工具；说话只走 `host_send`，它只送进 Host 的终端；`Local` 只放行 `chat_ls`、`host_send`、`term_read`，别的命令回 `not allowed`，不发给 service |
| 答确认框 | `host_send` 本来就送不进在等人回答的 Host（`blocked`）；`host_send` 里只有 `cmd`、`device`、`text`、`from`、`again`，不带 `keys`、`allow_once`、`deny`、`answer`、`caller`；工具参数里有这些就拒绝 |
| 开终端 | 没有这样的工具，不发 `term_open` / `term_open_cmd` |
| 外部风险卡片里跑 `rapp mcp` | 启动时先 `risk_check`，卡片里退出码 6、stdout 什么都不写；service 的卡片关口（`origin::allowed`）也不放行带 `from` 的 `host_send`，所以就算绕过启动检查也送不出去 |
| 一句话超长 | 和 `rapp host send` 同一个上限（3000 字节，连同来源） |
| 读别的终端 | `read` / `wait` 的终端只从 `chat_ls` 的 Host 行来 |
| 替东家改 Claude 应用的配置 | `rapp mcp config` 只打印，不写文件 |

## 7. 装进 Claude 应用

**已被 `docs/superpowers/specs/2026-12-30-rapp-mcp-install-check-design.md` 换掉**（东家 2026-12-30 选定：rapp 自己改 Claude 的配置）。现在是：`rapp mcp install [--dry-run]` 只加 `mcpServers.rapp` 一项、改前留 `.rapp-backup`；`rapp mcp check [--json]` 六项检查；`rapp mcp uninstall`；`rapp mcp config [--all]` 打印手工粘贴用的那一段（默认只打本系统的）。下面是第一期的原文，留作对照：

`rapp mcp config` 打印两段，东家自己粘进 Claude 应用的配置文件（Claude → 设置 → 开发者 → 编辑配置），然后完全退出 Claude 再打开：

- macOS：`~/Library/Application Support/Claude/claude_desktop_config.json`，命令是 `/usr/local/bin/rapp`（pkg 装的链接；没有就用这个程序自己的路径）。
- Windows：`%APPDATA%\Claude\claude_desktop_config.json`，命令是 `C:\Program Files\rapp\bin\rapp.exe`（升级不挪位置；没有就用这个程序自己的路径）。

```json
{
  "mcpServers": {
    "rapp": {
      "command": "/usr/local/bin/rapp",
      "args": ["mcp"]
    }
  }
}
```

文件里已经有 `mcpServers` 的，只加 `rapp` 这一项。Claude 应用只在启动时读这个文件。

## 8. 测试

- `rust/cli/src/mcp.rs` 单元测试：`initialize`（版本协商）、`tools/list`（正好 4 个、schema 不收多余参数）、错误码、`ping` 和通知、整个 `serve` 循环；4 个工具各自对 IPC 桩的请求和回答；边界：每个工具塞 `term`、`keys`、`allow_once`、`answer`、`caller`、`device` 都被拒且什么都没问、所有调用只问 `ASKS` 里的命令、`host_send` 只带那 5 个键、只读/只等 Host 的终端、长度上限；`rapp mcp config` 的那段能解析回 JSON（install/check 的测试见 2026-12-30 规格 §13）。
- `rust/cli/tests/mcp.rs`：真跑 `rapp-cli mcp`，对一个 TCP 上的假 service：一整轮对话、stdout 每行都是 JSON；外部风险卡片里退出 6 且 stdout 为空；没有 service 时工具回 `not_running`；`rapp mcp config` 不写文件；stderr 第一行是启动记号（2026-12-30 规格 §11）。
- service：`From::Mcp` 的话尾和长度上限、往返存取；IPC 带 `from: mcp` 的话审计记成 `via mcp`；跨设备时 `from` 跟着走、对方记成「来自 X 的 Claude 应用」；卡片关口不放行带 `from` 的 `host_send`。
- `rapp audit` 的显示、`rapp help` 里有 `rapp mcp` 和它的四个子命令。

## 9. 以后

- 东家收窄范围、一键关掉（比如 `rapp mcp` 只许对哪几位说话）。
- 给某个终端发一句（要先定它和「一句话进不了确认框」怎么一起守住）。
- `chat_log` 读回话（比读一屏准）、`res put` 交文件、`say` 排队后等它送出。
