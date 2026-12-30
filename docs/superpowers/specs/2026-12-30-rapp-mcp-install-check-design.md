# rapp mcp：装进 Claude 应用（install / check / uninstall / config）最终规格

- **状态**：最终稿。东家 2026-12-30 14:05 选定方案 1（rapp 自己改 Claude 的配置），14:10 要求“严谨一些，给出最终 spec”。
- **来源**：issue `RAPP-261230-04`。写的人：Claude（rapp 项目对话）。
- **和一期的关系**：接在 `docs/superpowers/specs/2026-12-29-rapp-mcp-design.md`（下称“一期规格”）后面。只换掉它的 §7「装进 Claude 应用」，并在 §3.1 加一行启动记号（本文 §11）。4 个工具、身份、边界（一期 §4–§6）一个字不动。
- **进仓库**：实现的人把本文放到 `docs/superpowers/specs/2026-12-30-rapp-mcp-install-check-design.md`，和代码同一个分支提交。
- **读法**：带编号的句子（R、P、T、V）是要求，写“必须”“不得”的都有测试或核对步骤对应。§16 是东家没逐条确认的，§17 是留给实现的人定的。

## 1. 目的

东家装 `rapp mcp` 时要三件事：

1. 装一步就好，不手工改 JSON。
2. 马上知道通没通。
3. 不通时知道卡在哪一步、下一步做什么。

**成功标准**（对应 §15 的验收）：在一台装了 Claude 桌面版和 rApp 的 Mac 上，东家在自己的终端里跑 `rapp mcp install`，重开 Claude，跑 `rapp mcp check` 得到全 ✓；任何一步不对时，check 有一行 ✗ 或 !，后面写着要做的那一件事。

## 2. 范围

### 2.1 做

| 命令 | 一句话 |
|---|---|
| `rapp mcp install [--dry-run]` | 往 Claude 的配置里加上或改对 `mcpServers.rapp` |
| `rapp mcp uninstall [--dry-run]` | 只拿掉 `mcpServers.rapp` |
| `rapp mcp check [--json]` | 六项检查，只读 |
| `rapp mcp config [--all]` | 打印手工粘贴用的那一段，不写文件 |
| `rapp mcp` | 服务本身；只加一行 stderr 启动记号 |

### 2.2 不做

- `.mcpb` 安装包。
- Claude Code 命令行（`claude mcp add`）。
- Claude 的 `Claude-3p` 那一套目录（第三方部署版）。
- `rapp doctor` 里加 Claude 应用一项。
- 替东家退出或重开 Claude。
- install / uninstall 的 `--json`。

### 2.3 做坏了的样子（功能都在也算失败）

- A1：装完以后 Claude 的配置不是合法 JSON，或者里面别的 MCP 少了、变了。
- A2：Host 或它开的程序把 rapp 装进了东家的 Claude。
- A3：任何输出里出现了配置中别的 MCP 的内容（它们的 `env` 里常有密钥）。
- A4：check 全 ✓ 但 Claude 里没有工具，而且没告诉东家接着看哪儿。
- A5：check 卡住不回。

## 3. 办法的取舍

| 办法 | 取舍 | 结论 |
|---|---|---|
| 1. rapp 自己改配置（`install`） | 两个系统今天都能做；要保证不弄坏别人的文件 | **东家选定** |
| 2. 双击 `.mcpb` | 由 Claude 自己的安装页确认，最干净；清单规范没说包能不能指向包外已装的程序，没验证；每次发版多一个文件 | 不做 |
| 3. 继续手工粘，只改说明 | 最省事；少一个逗号整个文件作废的风险还在 | 留作 `config`，不是主路 |

方案 1 推翻一期 §7 里“rapp 不替你改这个文件”那一句。

## 4. 事实

### 4.1 核对过的

| # | 事实 | 出处 |
|---|---|---|
| F1 | Claude 桌面版的配置：macOS `~/Library/Application Support/Claude/claude_desktop_config.json`，Windows 文档写 `%APPDATA%\Claude\claude_desktop_config.json`；本机 MCP 在 `mcpServers.<名字>` 下，有 `command`、`args`、`env` | modelcontextprotocol.io/docs/develop/connect-local-servers |
| F2 | 改完配置要完全退出 Claude 再打开 | 同上 |
| F3 | Claude 起本机 MCP 时只带一小部分环境变量；要别的写在那一项的 `env` 里 | modelcontextprotocol.io/docs/tools/debugging |
| F4 | 日志：macOS `~/Library/Logs/Claude`；`mcp.log` 记连接，`mcp-server-<名字>.log` 记那个服务的 stderr | 同 F1；support.claude.com/en/articles/10949351 |
| F5 | Windows 的日志目录两处文档说法不一：`%APPDATA%\Claude\logs`（MCP 文档）和 `%LOCALAPPDATA%\Claude\logs`（Claude 帮助） | 同 F4 |
| F6 | Claude 里看本机 MCP 状态：输入框的「+」›「Connectors」；或设置里“Desktop app › Extensions › Manage › Local MCP servers”（旧版是“Developer”） | support.claude.com/en/articles/10949351 |
| F7 | `mcp` 子命令从 v0.15.296 起才有 | `git tag --contains 97228c66c` |
| F8 | 现在的解析：`rapp mcp` → `Cmd::Mcp{config:false}`，`rapp mcp config` → `Cmd::Mcp{config:true}` | `rust/cli/src/args.rs:333,487-488` |
| F9 | 现在的打印：`config_text`、`snippet`、`mac_command`、`windows_command` | `rust/cli/src/mcp.rs:543-592` |
| F10 | `rapp mcp` 启动先 `risk_check`；外部风险卡片里 stderr 写「外部风险卡片不能做这件事」，退出码 6，stdout 不写；服务没开照样起，工具回 `not_running` | `rust/cli/src/mcp.rs:86-95`、`ipc.rs:96-123`、`tests/mcp.rs` |
| F11 | “只有东家能做”的现成办法：读 `local/owner.token`，Host 的沙箱打不开它 | `rust/cli/src/ipc.rs:30-48` |
| F12 | rapp 找数据目录：`RAPP_HOME`，没有就读平台配置目录里的指针文件；`RAPP_LOCAL` 可以单独指 `local/` | `rust/net/src/config.rs:30-42`、`rust/cli/src/ipc.rs:23-28` |
| F13 | 这个工作区编出来的 `serde_json` 开的特性是 `default`、`raw_value`、`std`，**没有** `preserve_order` | `rust/target/debug/.fingerprint/serde_json-*` |
| F14 | `rapp doctor` 的级别、记号、退出码：✓ ! ✗ ?；0 / 8 / 1 / 2；`Check{id,level,what,why,code,args}` | `rust/cli/src/doctor.rs:1-92` |

### 4.2 没核对的（合并前按 §14 核对）

| # | 没核对的事 | 影响 |
|---|---|---|
| U1 | Windows 上从官网或商店装的 Claude 是 MSIX 包，实际读的配置在 `%LOCALAPPDATA%\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Roaming\Claude\`，「编辑配置」按钮打开的却是 `%APPDATA%\Claude\` 那一份。只有公开的问题单这么说（github.com/anthropics/claude-code/issues/26073 等） | §6.1 的目标文件 |
| U2 | Windows 上日志到底在哪个目录（F5） | §9.6 |
| U3 | Claude 写进 `mcp-server-rapp.log` 的每一行是什么格式 | §9.6 只按子串找，不依赖格式 |
| U4 | Claude 自己会不会在运行中或退出时重写配置文件 | §9.4 的误报，见 §9.4 末 |
| U5 | 东家这台 Mac 这一次卡在哪一步 | §15 第一步就是查它 |

## 5. 命令行和退出码

### 5.1 解析（改 `rust/cli/src/args.rs`）

```
rapp mcp                         服务（不变）
rapp mcp config [--all]
rapp mcp install [--dry-run]
rapp mcp uninstall [--dry-run]
rapp mcp check [--json]
```

- R5.1：`mcp` 后面别的词、别的开关、开关配错了子命令，一律是用法不对，退出码 2，不做任何事。
- R5.2：`Cmd::Mcp { config: bool }` 改成带子命令的形状；怎么写由实现的人定，上面五行是全部合法输入。

### 5.2 退出码

| 码 | 含义 | 哪些命令 |
|---|---|---|
| 0 | 做成了；或本来就是那样（已经装好、本来没装）；check 没有 ✗ 也没有 ! | 全部 |
| 1 | 没做成：有东西坏了或不让做；check 有 ✗ | 全部 |
| 2 | 用法不对 | 全部 |
| 6 | 在外部风险卡片里 | 全部（现成行为） |
| 8 | check 没有 ✗，有 ! | check |

### 5.3 输出去哪

- R5.3：结果写 stdout，没做成的原因写 stderr。`check --json` 的 stdout 只有一个 JSON 对象。
- R5.4：路径给人看时，家目录写成 `~`（Windows 写 `%USERPROFILE%` 之下的实际路径，不缩写）。

## 6. 公共部分

### 6.1 目标文件

“目标”是 Claude 可能读的配置文件。先得出候选，再留下**所在目录存在**的那些。

| 系统 | 候选（按顺序） |
|---|---|
| macOS | `<家>/Library/Application Support/Claude/claude_desktop_config.json` |
| Windows | ① `%LOCALAPPDATA%\Packages\<名字以 Claude_ 开头的目录>\LocalCache\Roaming\Claude\claude_desktop_config.json`（每个这样的目录一个）② `%APPDATA%\Claude\claude_desktop_config.json` |
| 别的 | 没有 |

- R6.1：家目录用 `rapp_net::config::user_home()`；取不到（没设或不是绝对路径）当作没有目标。
- R6.2：Windows 上目标可能不止一个。install / uninstall 对每个目标各做一遍；check 对每个各查一遍。理由：从外面看不出 Claude 读的是哪一份（U1），多写的那一份没有害处。
- R6.3：目标是符号链接时，对它指向的真实文件操作，链接本身不动。
- R6.4：没有目标时：install / uninstall 说 `M-NO-CLAUDE`，退出码 1；check 的第 3 项是 ✗（§9.3）。

### 6.2 要写的那一项

```json
"rapp": {
  "command": "<程序的绝对路径>",
  "args": ["mcp"]
}
```

- R6.5 `command`：macOS 上 `/usr/local/bin/rapp` 存在就用它，否则用这个程序自己的路径（`current_exe`）；Windows 上 `C:\Program Files\rapp\bin\rapp.exe` 存在就用它，否则用这个程序自己的路径。也就是现在 `mac_command()` / `windows_command()` 在本系统上的结果。取不到自己的路径时不写，说 `M-NO-SELF`，退出码 1。
- R6.6 `env`：跑 install 的环境里 `RAPP_HOME`、`RAPP_LOCAL` 哪个非空，就把它（转成绝对路径）写进 `env`，并打印 `M-ENV`。两个都没设就不写 `env`。理由：F3、F12。
- R6.7：`args` 恒为 `["mcp"]`。

### 6.3 两个判定

**“一样”**（install 用，决定要不要写）：已有的 `rapp` 是对象，且 `command` 等于 R6.5 的值，`args` 等于 `["mcp"]`，且 R6.6 要写的每个 `env` 键都已是那个值。别的键不看。

**“能用”**（check 用）：`rapp` 是对象；`command` 是字符串、绝对路径、指向一个存在的普通文件（Unix 上还要有执行位）；`args` 等于 `["mcp"]`。不要求 `command` 等于 R6.5 的值：东家可以指向另一份 rapp。

### 6.4 谁能跑

- R6.8：外部风险卡片里，这几个命令和别的命令一样退出码 6（一期 §6、F10），不写任何文件。install、uninstall、check 开头走现成的 `risk_check`；config 照它现在的规矩。
- R6.9：install 和 uninstall（含 `--dry-run`）只有东家能跑。判定照 F11：读得到非空的 `local/owner.token` 才往下做；读不到按 `with_owner_in` 的三种情况回话，话用 `M-OWNER-ONLY` / `M-OWNER-OLD`，退出码 1。令牌只用来证明“是东家的终端”，不发给任何地方，不打印。
- R6.10：check 和 config 谁都能跑。check 读不到某个文件（没权限，多半在沙箱里）时，那一项记 ?，不算坏（§9）。

### 6.5 不泄露（对应 A3）

- P1：任何命令的任何输出（stdout、stderr、`--json`）不得含有配置里别的项的任何值。只可以出现：别的项的**个数**和**名字**。
- P2：`owner.token`、`ipc.token` 不得出现在任何输出里。
- P3：check 只读 `mcp-server-rapp.log` 这一个日志文件，只读末尾 64 KiB。

## 7. `rapp mcp install [--dry-run]`

对 §6.1 的每个目标，按下面的步骤做。一个目标没做成，别的目标照做；只要有一个没做成，最后退出码 1。

### 7.1 步骤

1. **读**：读出原文件的全部字节，记下它的修改时间和长度。文件不在：当作内容是 `{}`，转第 5 步（这时没有原文件，第 9 步不备份）。读不了（别的错误）：`M-READ-FAIL`，这个目标没做成。
2. **去掉 BOM**：开头是 UTF-8 BOM 就去掉再解析；写回时不带 BOM。
3. **空**：全是空白，按 `{}` 处理。
4. **解析**：按严格 JSON 解析（不认注释，不认多余的逗号）。失败：`M-BAD-JSON`（带行、列），不写。
5. **看形状**，下面任何一条成立都不写，说对应的话：
   - 最外层不是对象：`M-NOT-OBJECT`。
   - 最外层有两个 `mcpServers`，或 `mcpServers` 里有两个 `rapp`：`M-DUP-KEY`。
   - `mcpServers` 在，但不是对象：`M-SERVERS-NOT-OBJECT`。
6. **算出新内容**：

   | 现状 | 新内容 | 说 |
   |---|---|---|
   | 没有 `mcpServers` | 在最外层末尾加 `mcpServers`，里面只有 `rapp` | `M-ADD` |
   | 有 `mcpServers`，没有 `rapp` | 在 `mcpServers` 末尾加 `rapp` | `M-ADD` |
   | 有 `rapp`，“一样”（§6.3） | 不变 | `M-SAME` |
   | 有 `rapp`，是对象，不“一样” | 把 `command`、`args` 和 R6.6 的 `env` 键设成要写的值；这一项里别的键、`env` 里别的键不动；`env` 在但不是对象就整个换成 R6.6 的对象 | `M-FIX`（带旧的和新的 `command`） |
   | 有 `rapp`，不是对象 | 整项换成 §6.2 | `M-FIX` |

7. **不变就停**：新内容和原内容一样，不备份，不写。
8. **`--dry-run` 到此为止**：前面该说的照说，末尾说 `M-DRY`，不备份，不写。
9. **备份**：原文件存在时，把第 1 步读到的字节原样写到同目录的 `claude_desktop_config.json.rapp-backup`（盖掉上一份；权限同原文件）。备份写不成：`M-BACKUP-FAIL`，不往下做。
10. **写临时文件**：把新内容写到同目录的临时文件，落盘，权限设成原文件的（新建时 Unix 上是 `0600`）。写不成：`M-WRITE-FAIL`。
11. **改名之前再看一眼**：原文件的修改时间或长度和第 1 步记下的不一样（第 1 步时不在、现在在了也算），说 `M-RACED`，不写。
12. **改名**：把临时文件改名盖过原文件。改不成：`M-WRITE-FAIL`。
13. **写完核对**：重新读、重新解析，`rapp` 必须“一样”（§6.3）。不对：用备份盖回去（原来没有文件就删掉新文件），说 `M-VERIFY-FAIL`。
14. 第 10–13 步任何一步失败，都必须删掉临时文件；第 12 步之前失败的，原文件一个字节不变。

### 7.2 写出来的文件（对应 A1）

- R7.1：是合法的严格 JSON，UTF-8，不带 BOM，换行是 `\n`，末尾有且只有一个换行。
- R7.2：最外层和 `mcpServers` 这两层重新排版：两格缩进，一键一行。**其余所有的值原文逐字节照抄**（不重排键、不改数字和转义的写法、不动里面的空白）。
- R7.3：最外层的键、`mcpServers` 里的键，顺序和原来一样；新加的排在末尾。
- R7.4：不得为了保住顺序给整个工作区的 `serde_json` 打开 `preserve_order`（F13）：那会改掉工作区里所有 JSON 输出的键序。

### 7.3 做完以后说什么

所有目标处理完以后：

- 至少一个目标真改了（`M-ADD` 或 `M-FIX`）：
  - Claude 正开着（§9.4 的取法）：`M-RESTART-RUNNING`。
  - 没开着：`M-RESTART-CLOSED`。
  - 看不出来：`M-RESTART-UNKNOWN`。
  - 然后 `M-NEXT-CHECK`。
- 全是 `M-SAME`：`M-NEXT-CHECK`。
- `--dry-run`：只有 `M-DRY`。

### 7.4 样子

```
要改的文件：~/Library/Application Support/Claude/claude_desktop_config.json
加一项 rapp：/usr/local/bin/rapp mcp
里面原有的 1 项（notemd）不动。
改之前的样子存成了同目录的 claude_desktop_config.json.rapp-backup

加好了。
Claude 正开着：按 ⌘Q 完全退出，再打开。只关窗口不算，它只在启动时读这个文件。
重开以后运行 rapp mcp check。
```

## 8. `rapp mcp uninstall [--dry-run]`

- R8.1：步骤和 §7.1 相同，只有第 6 步不同：有 `rapp` 就整项删掉（`M-REMOVE`）；没有就不变（`M-NOT-THERE`）。删掉以后 `mcpServers` 空了也留着空对象。
- R8.2：文件不在、目标的目录不在：`M-NOT-THERE`，退出码 0。
- R8.3：真删了以后说 `M-RESTART-*`（同 §7.3），不说 `M-NEXT-CHECK`。
- R8.4：§7.2 全部适用。

## 9. `rapp mcp check [--json]`

### 9.0 总则

- R9.1：只读。不写任何文件，不改任何设置，不对任何 Host 说话。
- R9.2：六项按顺序打印，一项一行（第 3、6 项在 Windows 上目标不止一个时，每个目标一行）。格式照 `rapp doctor`：`<记号> <发现了什么>`，不好的在后面接 ` → <怎么办>`。
- R9.3：级别 ok（✓）、warn（!）、fail（✗）、skip（?）。skip 的意思是“没查出来”或“现在没东西可查”，不算要做的事。
- R9.4：整条命令最多 25 秒（对应 A5）：从开始算起设一个总期限，到期还没查完的项记 ?「没查完」，照常打印结尾。各项自己的时限见各节。
- R9.5：每一项的判断写成不做 IO 的函数，吃收集到的东西，吐一个 `Check`（照 doctor 的写法，F14）。
- R9.6：最后空一行，再写结尾：
  - ✗ 和 ! 加起来是 0：`M-ALL-GOOD`（两行）。
  - 否则：`M-STEPS`（N = ✗ 和 ! 的个数）。
- R9.7 `--json`：`{"ok": <没有 ✗ 也没有 !>, "version": "<rapp 版本>", "steps": <N>, "checks": [{"id", "level", "what", "why", "fix", "args"}]}`；`fix` 没有时是 `null`。字段含义同 doctor 的 `Check`。

### 9.1 第 1 项 `program`：这个 rapp

- 总是 ✓：`rapp <版本>，<这个程序的路径>`。

### 9.2 第 2 项 `service`：本机服务

- 问一次 `risk_check`，等 5 秒。
- 有回答：✓ `本机服务在运行`。
- 没连上：✗ `本机的 rApp 服务没有在运行` → 用 doctor 的 `doc_service_down` 那句话。

### 9.3 第 3 项 `config`：Claude 的配置

对每个目标得出一个状态，取第一个成立的：

| 状态 | 条件 | 级别 | 发现了什么 | 怎么办 |
|---|---|---|---|---|
| C0 | 没有目标 | ✗ | 没找到 Claude 桌面版 | 先装 Claude 桌面版并打开一次，再运行 rapp mcp install |
| C1 | 文件读不了（没权限） | ? | 这个终端读不了 Claude 的配置（可能在沙箱里） | 在自己的终端里运行 rapp mcp check |
| C2 | 不是合法 JSON，或形状不对（§7.1 第 5 步的三条） | ✗ | Claude 的配置第 L 行第 C 列不是合法的 JSON（或对应的形状问题） | 改对这个文件；同目录有 .rapp-backup 的话可以拿它换回去 |
| C3 | 文件不在，或没有 `mcpServers.rapp` | ✗ | Claude 的配置里没有 rapp | rapp mcp install |
| C4 | 有 `rapp`，不“能用”（§6.3） | ✗ | Claude 的配置里 rapp 指的程序不在 / 不能执行 / 参数不是 mcp（哪条不对写哪条） | rapp mcp install |
| C5 | “能用”，但那个程序太旧 | ✗ | 装在 <路径> 的 rapp 是 <版本>，还没有 mcp | 升级 rApp，再运行 rapp mcp install |
| C6 | 都对 | ✓ | Claude 的配置里有 rapp：<command> | |

- R9.8 C5 怎么查：`command` 和这个程序是同一个文件就不查。否则跑 `<command> --version`，等 3 秒，输出应是 `rapp X.Y.Z`；比 `0.15.296` 小就是 C5（F7）。跑不起来、超时、输出认不出：! `看不出 <路径> 是哪个版本` → rapp mcp install。
- R9.9：整项的级别取各目标里最差的（✗ 比 ! 差，! 比 ? 差，? 比 ✓ 差）。

### 9.4 第 4 项 `restart`：改完以后 Claude 重开过没有

要三个时间：`Tc` 是各目标配置文件修改时间里最晚的；`Tp` 是 Claude 主进程的启动时间；`Tm` 是日志里 rapp 最近一次启动记号上的时间（§9.6、§11，没有就是空）。

- Claude 主进程：macOS 上可执行文件路径以 `/Claude.app/Contents/MacOS/Claude` 结尾的进程；Windows 上映像名是 `Claude.exe` 的进程。有好几个时取启动最早的那个。

| 条件（取第一个成立的） | 级别 | 发现了什么 | 怎么办 |
|---|---|---|---|
| 第 3 项不是 ✓ | ? | 先把上一项弄好 | |
| `Tm` 不空且 `Tm ≥ Tc` | ✓ | 配置改了以后，Claude 起过 rapp（HH:MM） | |
| Claude 没在运行 | ? | Claude 没开着；打开它就会读新配置 | |
| 取不到 `Tp` | ? | 看不出 Claude 是什么时候开的 | |
| `Tp < Tc` | ! | Claude 还没重开（配置 HH:MM 改的，Claude 是 HH:MM 开的） | `M-QUIT` |
| `Tp ≥ Tc` | ✓ | 配置改了以后 Claude 重开过 | |

- R9.10：时间按本机时区写成 `HH:MM`；不是今天的写成 `MM-DD HH:MM`。
- 已知的误报（U4）：别的程序（含 Claude 自己）在 Claude 启动以后又改过这个文件，这一项会报 !。所以它只是 !，不是 ✗；重开一次就消掉。

### 9.5 第 5 项 `trial`：照 Claude 的方式起一次

- **用哪一项起**：第 3 项是 ✓ 时，用第一个 ✓ 的目标里的 `command`、`args`、`env`。否则用 §6.2 那一项（install 将要写的），并在这一行开头加「（按将要装的那一项）」。
- **环境**（F3）：先清空，再只放下面这些，然后放那一项的 `env`。当前目录设成根目录（Windows 上是 `%SystemRoot%`）。

  | 系统 | 放进去的变量 |
  |---|---|
  | macOS / Linux | `HOME`、`USER`、`LOGNAME`、`TMPDIR`（有的话）、`PATH=/usr/bin:/bin:/usr/sbin:/sbin` |
  | Windows | `SystemRoot`、`USERPROFILE`、`USERNAME`、`APPDATA`、`LOCALAPPDATA`、`TEMP`、`TMP`、`PATH=%SystemRoot%\System32` |

  `RAPP_TERM`、`RAPP_HOME`、`RAPP_LOCAL` 不放（除非在那一项的 `env` 里）。
- **对话**：依次发 `initialize`（`protocolVersion` 用 `mcp.rs` 里 `PROTOCOLS` 最新的那个）、`notifications/initialized`、`tools/list`、`tools/call`（`name: "hosts"`，`arguments: {}`），收齐三个应答后关掉 stdin，等它退出。
- **时限**：从起进程到它退出，一共 15 秒。到时没完就杀掉它。
- **不得**调用 `say`、`read`、`wait`。

| 结果（取第一个成立的） | 级别 | 发现了什么 | 怎么办 |
|---|---|---|---|
| 起不了进程 | ✗ | 起不来：<系统给的原因> | rapp mcp install |
| 没答 `initialize` 就退出，退出码 6 | ✗ | 起不来：这个终端在外部风险卡片里 | 换到自己的终端里运行 rapp mcp check |
| 没答 `initialize` 就退出，别的退出码 | ✗ | 起不来：退出码 N，<它写在 stderr 的第一行，最多 200 字> | 升级 rApp；还不行把这一行交给项目经理 |
| stdout 上有一行不是 JSON | ✗ | 它在协议的通道上写了别的东西：<那一行，最多 200 字> | 同上 |
| 15 秒没完 | ✗ | 15 秒没回完 | 过一会儿再运行 rapp mcp check；还这样把这一行交给项目经理 |
| `hosts` 回 `isError`，`error` 是 `not_running` | ✗ | 起来了，但连不上本机服务 | 看第 2 项；第 2 项是 ✓ 的话，是 Claude 起它时找不到数据目录：在设了 RAPP_HOME 的终端里重新运行 rapp mcp install |
| `hosts` 回别的 `isError` | ! | 起来了，hosts 没查成：<它回的那句话> | 过一会儿再运行 rapp mcp check |
| 都成 | ✓ | 试跑通了：N 个工具，看到 M 位 Host | |

### 9.6 第 6 项 `log`：Claude 的日志

- **日志文件**：下面的目录里第一个有 `mcp-server-rapp.log` 的（F4、F5、U2）。

  | 系统 | 目录（按顺序） |
  |---|---|
  | macOS | `<家>/Library/Logs/Claude` |
  | Windows | ① `%LOCALAPPDATA%\Packages\<Claude_ 开头的目录>\LocalCache\Roaming\Claude\logs` ② `%APPDATA%\Claude\logs` ③ `%LOCALAPPDATA%\Claude\logs` |

- 只读末尾 64 KiB（P3）。按 UTF-8 读，坏字节换成替代符。
- **启动记号**：含子串 `rapp-mcp start ` 的行（§11）。取最后一个。`Tm` 是它的 `at=`，`Vm` 是它的 `version=`。
- **这一次的行**：最后一个启动记号之后的非空行。
- **像报错的行**：不分大小写，含下面任何一个子串的行：`error`、`failed`、`unexpectedly`、`disconnected`、`enoent`、`eacces`、`外部风险`。不依赖 Claude 每行的格式（U3）。

| 条件（取第一个成立的） | 级别 | 发现了什么 | 怎么办 |
|---|---|---|---|
| 目录或文件读不了（没权限） | ? | 这个终端读不了 Claude 的日志（可能在沙箱里） | 在自己的终端里运行 rapp mcp check |
| 文件不在，且第 4 项是 ✓（靠 `Tp ≥ Tc` 得的） | ! | Claude 重开过，却没有起 rapp：它读的可能不是这份配置 | `M-LOOK-IN-CLAUDE` |
| 文件不在 | ? | Claude 还没起过 rapp | |
| 没有启动记号 | ! | Claude 试过起 rapp，日志里没有 rapp 的启动记号。最后几行：（照抄末尾最多 3 个非空行，每行最多 200 字） | 运行 rapp mcp install，重开 Claude |
| “这一次的行”里有像报错的行 | ! | Claude 上次 HH:MM 起了 rapp（<Vm>），之后日志里有：（照抄最后最多 3 个像报错的行，每行最多 200 字） | `M-LOOK-IN-CLAUDE` |
| 其余 | ✓ | Claude 上次 HH:MM 起了 rapp（<Vm>），没有报错 | |

- R9.11：照抄的行各占一行，缩进两格，接在这一项下面。
- R9.12：`Vm` 和这个程序的版本不一样时，在「发现了什么」末尾加「；现在这个是 <版本>，重开 Claude 就换成新的」。不改级别。

### 9.7 结尾和样子

没装之前：

```
✓ rapp 0.15.301，/usr/local/bin/rapp
✓ 本机服务在运行
✗ Claude 的配置里没有 rapp → rapp mcp install
? 先把上一项弄好
✓ （按将要装的那一项）试跑通了：4 个工具，看到 7 位 Host
? Claude 还没起过 rapp

还差 1 步。
```

装了还没重开：

```
✓ rapp 0.15.301，/usr/local/bin/rapp
✓ 本机服务在运行
✓ Claude 的配置里有 rapp：/usr/local/bin/rapp
! Claude 还没重开（配置 13:05 改的，Claude 是 09:12 开的）→ 按 ⌘Q 完全退出 Claude，再打开
✓ 试跑通了：4 个工具，看到 7 位 Host
? Claude 还没起过 rapp

还差 1 步。
```

都好：

```
✓ rapp 0.15.301，/usr/local/bin/rapp
✓ 本机服务在运行
✓ Claude 的配置里有 rapp：/usr/local/bin/rapp
✓ 配置改了以后，Claude 起过 rapp（13:20）
✓ 试跑通了：4 个工具，看到 7 位 Host
✓ Claude 上次 13:20 起了 rapp（0.15.301），没有报错

都好了。在 Claude 里新开一个对话，说“列出我的 Host”。
Claude 里还是没有：在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态。
```

## 10. `rapp mcp config [--all]`

- R10.1：不写任何文件（不变）。谁都能跑。
- R10.2：默认只打印本系统的一段；`--all` 打印 macOS 和 Windows 两段（现在的行为）。别的系统上默认也打印两段。
- R10.3：那一段 JSON 就是 §6.2（含 R6.6 的 `env`），外面包一层 `{"mcpServers": {…}}`。
- R10.4：每一段按这个顺序：`M-CONFIG-HEAD`、`M-CONFIG-WHERE`、那段 JSON、`M-CONFIG-MERGE`、`M-CONFIG-RESTART`；全部段落之后是 `M-CONFIG-INSTALL`、`M-CONFIG-CHECK`。`--all` 时 `M-CONFIG-HEAD` 只在最前面出一次。
- R10.5：Windows 那一段的 `M-CONFIG-WHERE` 两处都写（§6.1 的 ①②），后面跟 `M-CONFIG-WIN`。

## 11. `rapp mcp` 的启动记号

- R11.1：`risk_check` 过了以后、开始读 stdin 之前，往 **stderr** 写一行：

  ```
  rapp-mcp start version=<版本> service=<up|down> at=<UTC 时间，RFC 3339，到秒，以 Z 结尾>
  ```

  例：`rapp-mcp start version=0.15.301 service=up at=2026-12-30T05:10:00Z`
- R11.2：`service` 是 `risk_check` 有没有连上服务。
- R11.3：stdout 仍然只有协议消息（一期 §3.1，不变）。
- R11.4：这一行的写法是机器认的记号，不翻译，以后不改键名；要加东西只在末尾加 `键=值`。

## 12. 话（照抄，改一句要同时改测试）

给人看的话按仓库 `CLAUDE.md`「写给用户看的文字」写：不用行话，一句一件事，事实照抄。

| 编号 | 话 |
|---|---|
| M-NO-CLAUDE | `没找到 Claude 桌面版（<目录> 不在）。先装 Claude 桌面版并打开一次。` |
| M-NO-SELF | `找不到 rapp 自己装在哪。重新安装 rApp 再试。` |
| M-OWNER-ONLY | `这件事只能你自己在终端里做：它往你的 Claude 应用里装东西，Host 和它开的程序不能碰` |
| M-OWNER-OLD | `先升级本机的 rApp 服务`（现成的 `OWNER_OLD_SERVICE`） |
| M-FILE | `要改的文件：<路径>` |
| M-ENV | `Claude 起 rapp 时不带这个终端里的设置，所以把 <键>=<值> 也写进去。` |
| M-ADD | `加一项 rapp：<command> mcp` |
| M-FIX | `把 rapp 这一项改对：<旧 command 或“（不是一项设置）”> → <新 command> mcp` |
| M-SAME | `已经装好了：<路径> 里有 rapp，指向 <command>。` |
| M-OTHERS | `里面原有的 <N> 项（<名字，顿号隔开>）不动。`（N 为 0 时不说；名字超过 5 个写前 5 个加“等”） |
| M-BACKUP | `改之前的样子存成了同目录的 claude_desktop_config.json.rapp-backup` |
| M-DONE-ADD | `加好了。` |
| M-DONE-FIX | `改好了。` |
| M-REMOVE | `拿掉 rapp 这一项。` |
| M-DONE-REMOVE | `拿掉了。` |
| M-NOT-THERE | `本来就没装：<路径> 里没有 rapp。` |
| M-DRY | `只是看看，什么都没改。` |
| M-RESTART-RUNNING | macOS：`Claude 正开着：按 ⌘Q 完全退出，再打开。只关窗口不算，它只在启动时读这个文件。` Windows：`Claude 正开着：在托盘的 Claude 图标上点右键选“退出”，再打开。只关窗口不算，它只在启动时读这个文件。` |
| M-RESTART-CLOSED | `Claude 没开着。下次打开就生效。` |
| M-RESTART-UNKNOWN | `Claude 开着的话：完全退出，再打开。它只在启动时读这个文件。` |
| M-QUIT | macOS：`按 ⌘Q 完全退出 Claude，再打开` Windows：`在托盘的 Claude 图标上点右键选“退出”，再打开` |
| M-NEXT-CHECK | `重开以后运行 rapp mcp check。`（全是 M-SAME 时：`运行 rapp mcp check 看通没通。`） |
| M-READ-FAIL | `读不了 <路径>：<系统给的原因>` |
| M-BAD-JSON | `<路径> 第 <L> 行第 <C> 列不是合法的 JSON，没有改。先把它改对，再运行 rapp mcp install。` |
| M-NOT-OBJECT | `<路径> 最外层不是一组设置（应该以 { 开头），没有改。` |
| M-DUP-KEY | `<路径> 里有两个 <键>，没有改。留一个，再运行 rapp mcp install。` |
| M-SERVERS-NOT-OBJECT | `<路径> 里的 mcpServers 不是一组设置，没有改。` |
| M-BACKUP-FAIL | `备份写不进 <路径>：<原因>。没有改。` |
| M-RACED | `<路径> 刚被别的程序改了，没有改。再运行一次 rapp mcp install。` |
| M-WRITE-FAIL | `写不进 <路径>：<原因>。原来的文件没动。` |
| M-VERIFY-FAIL | `写进去以后对不上，已经换回原来的样子。把这一行交给项目经理。` |
| M-ALL-GOOD | 第一行：`都好了。在 Claude 里新开一个对话，说“列出我的 Host”。` 第二行：`Claude 里还是没有：在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态。` |
| M-STEPS | `还差 <N> 步。` |
| M-LOOK-IN-CLAUDE | `在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态` |
| M-CONFIG-HEAD | `rapp <版本>，<这个程序的路径>` |
| M-CONFIG-WHERE | `把下面这段加进 Claude 应用的配置文件：<路径>` |
| M-CONFIG-MERGE | `文件里已经有 "mcpServers" 的，只把其中的 "rapp" 一项加进去，别的不动。` |
| M-CONFIG-RESTART | `改完要完全退出 Claude 再打开，它只在启动时读这个文件。` |
| M-CONFIG-WIN | `从官网或商店装的 Claude 读的是第一处；两处都有就两处都加。` |
| M-CONFIG-INSTALL | `不想手工改：rapp mcp install` |
| M-CONFIG-CHECK | `装好后：rapp mcp check` |

install 一个目标的打印顺序：`M-FILE`、（`M-ENV`）、`M-ADD` 或 `M-FIX` 或 `M-SAME`、（`M-OTHERS`）、（`M-BACKUP`）、空行、`M-DONE-ADD` 或 `M-DONE-FIX`（`M-SAME` 和 `--dry-run` 时没有这两行）。uninstall：`M-FILE`、`M-REMOVE` 或 `M-NOT-THERE`、（`M-OTHERS`）、（`M-BACKUP`）、空行、`M-DONE-REMOVE`。

## 13. 测试

每条对应上面的要求。文件系统用临时目录当家目录；不碰真的 Claude 配置。

### 13.1 install / uninstall（`rust/cli/src/mcp.rs` 单元测试 + `rust/cli/tests/mcp.rs` 真跑）

| # | 测什么 | 对应 |
|---|---|---|
| T1 | 目标目录不在：不建目录、不写文件，`M-NO-CLAUDE`，退出码 1 | R6.4 |
| T2 | 文件不在：新建，内容只有 `rapp`；Unix 上权限 `0600`；没有备份文件 | §7.1-1、10 |
| T3 | 空文件、只有空白的文件：同 T2，但有备份 | §7.1-3、9 |
| T4 | 有别的项（`notemd`，带 `env`）：加在末尾；别的项原文逐字节相同；最外层和 `mcpServers` 的键序不变；输出里没有 `notemd` 的任何值，只有它的名字 | R7.2、R7.3、P1 |
| T5 | 别的值里有：大整数 `12345678901234567890`、`1.0`、`"\u00e9"`、键序倒着的嵌套对象、多余的空白。写完这些片段逐字节不变 | R7.2 |
| T6 | 已经“一样”：文件字节不变，修改时间不变，没有新备份，`M-SAME`，退出码 0 | §7.1-7 |
| T7 | `rapp` 的 `command` 是旧路径，且这一项里有别的键 `"x": 1`、`env` 里有别的键：`command` 改对，`x` 和别的 `env` 键还在 | §7.1-6 |
| T8 | `rapp` 不是对象（字符串）：整项换掉 | §7.1-6 |
| T9 | 坏 JSON（少逗号、带注释、末尾多逗号各一条）：文件字节不变，没有备份，`M-BAD-JSON` 带对的行列，退出码 1 | §7.1-4 |
| T10 | 最外层是数组；`mcpServers` 是字符串；两个 `mcpServers`；两个 `rapp`：都不写，各说各的话 | §7.1-5 |
| T11 | 带 BOM：能装；写出来不带 BOM | §7.1-2、R7.1 |
| T12 | 备份和原文件字节相同；第二次真改时盖掉上一份 | §7.1-9 |
| T13 | 目标是符号链接：链接还在，指向的文件改了 | R6.3 |
| T14 | 写到一半失败（目录只读）：原文件字节不变，目录里没有临时文件，`M-WRITE-FAIL`，退出码 1 | §7.1-10、14 |
| T15 | 读完以后文件被改（判断函数吃“先后两次的时间和长度”）：`M-RACED`，不写 | §7.1-11 |
| T16 | `--dry-run`：T2、T4、T7 的情形下文件和目录都不变，末尾 `M-DRY` | §7.1-8 |
| T17 | 环境里有 `RAPP_HOME`（相对路径）：`env.RAPP_HOME` 是绝对路径，说了 `M-ENV`；没设就没有 `env` | R6.6 |
| T18 | 读不到 `owner.token`（没权限）：不写，`M-OWNER-ONLY`，退出码 1；文件不在：`M-OWNER-OLD`。`--dry-run` 也一样 | R6.9 |
| T19 | 外部风险卡片（假 service 回 `risk card`）：install、uninstall、check 都退出码 6，不写任何文件 | R6.8 |
| T20 | uninstall：有就删，别的项逐字节不变；删完 `mcpServers` 是 `{}`；没有就 `M-NOT-THERE`、退出码 0、文件不变 | §8 |
| T21 | 任何输出里都没有 `owner.token`、`ipc.token` 的内容 | P2 |
| T22 | Windows 两个目标都在：两个都装；一个坏 JSON 时另一个照装，退出码 1 | R6.2 |

### 13.2 check

| # | 测什么 | 对应 |
|---|---|---|
| T30 | 六项的判断函数各自的每一行表格：给定收集到的东西，得出对的级别、话、怎么办 | §9.1–§9.6、R9.5 |
| T31 | 第 3 项不是 ✓ 时第 4 项是 ?；第 5 项用将要装的那一项，行首有「（按将要装的那一项）」 | §9.4、§9.5 |
| T32 | 试跑真跑一遍（对 TCP 上的假 service）：✓，工具数和 Host 数对；只问了 `risk_check` 和 `chat_ls`，没有 `host_send`、`term_read` | §9.5 |
| T33 | 试跑的子进程环境：父进程设了 `RAPP_TERM`、`RAPP_LOCAL`，子进程里没有（除非在那一项的 `env` 里） | §9.5 |
| T34 | 试跑对一个不退出的假程序：15 秒内杀掉，✗「15 秒没回完」；整条命令 25 秒内结束 | R9.4 |
| T35 | 试跑对一个往 stdout 写杂话的假程序、一个立刻退出码 3 的假程序：各得对的那一行 | §9.5 |
| T36 | 日志：只有旧记号、有新记号且之后干净、有新记号且之后有 `Server disconnected`、没有记号、文件不在、超过 64 KiB（记号在末尾 64 KiB 之内 / 之外） | §9.6 |
| T37 | `Tm ≥ Tc` 时第 4 项是 ✓，不看进程 | §9.4 |
| T38 | 退出码：全 ✓/? → 0；有 ! 无 ✗ → 8；有 ✗ → 1 | §5.2 |
| T39 | `--json`：stdout 是一个 JSON 对象，字段齐；和不带 `--json` 时的级别一致 | R9.7 |
| T40 | check 前后，临时家目录里所有文件的字节和修改时间不变 | R9.1 |
| T41 | 配置里别的项的 `env` 值不出现在 check 的任何输出里 | P1 |

### 13.3 config、启动记号、解析

| # | 测什么 | 对应 |
|---|---|---|
| T50 | `rapp mcp config` 只有本系统一段；`--all` 两段；都不写文件。原来的 `config_prints_both_and_changes_nothing`、`config_has_a_piece_for_each_and_writes_nothing` 跟着改 | §10 |
| T51 | `rapp mcp` 起来后 stderr 第一行匹配 `^rapp-mcp start version=\S+ service=(up|down) at=\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$`；stdout 每行仍是 JSON；没有 service 时是 `service=down` | §11 |
| T52 | 解析：§5.1 的五行各自解析对；`mcp foo`、`mcp install --json`、`mcp check --dry-run`、`mcp config install` 都是用法不对 | R5.1 |

### 13.4 门禁

- 这些代码两个系统共用：过 macOS 的门禁；有 `cfg(windows)` 的部分在 Windows 机器上过 `scripts/check-windows.ps1` 再合并（仓库 `CLAUDE.md`）。
- 一期规格 §7、§8 里和本文冲突的句子同一个分支里改掉。

## 14. 合并前要核对的（各记一行结果在本文末尾）

| # | 核对什么 | 怎么核对 | 结果不同怎么办 |
|---|---|---|---|
| V1 | Windows 上 Claude 实际读哪一份配置（U1） | 在 Windows 机器上：只往 ① 写，重开 Claude 看有没有 rapp；再只往 ② 写，同样看 | 改 §6.1 的候选和顺序、§10 的说明 |
| V2 | Windows 上 `mcp-server-rapp.log` 在哪（U2） | V1 通了以后在三个目录里找 | 改 §9.6 的目录表 |
| V3 | Claude 确实把 `rapp mcp` 的 stderr 收进 `mcp-server-rapp.log`，启动记号那一行找得到（U3） | 这台 Mac 上装好重开，看日志 | 找不到：第 4、6 项里用到 `Tm` 的行去掉，只留进程时间那一条路 |
| V4 | 两个系统上取 Claude 主进程启动时间的办法在沙箱外能用 | 实现时试 | 取不到的系统上第 4 项恒为 ?，不报错 |
| V5 | Windows 上完全退出 Claude 的说法对不对（`M-QUIT`） | 在 Windows 机器上看 | 改 §12 的话 |

## 15. 验收（东家这台 Mac）

1. 升到带这几个命令的版本。先跑 `rapp mcp check`，把六行原样报给东家：这就是 12-30 这一次卡在哪的答案（U5）。
2. 东家在自己的终端里跑 `rapp mcp install`。配置里原有的 `notemd` 一项前后一字不差。
3. ⌘Q 退出 Claude，再打开。
4. `rapp mcp check` 六行全 ✓，退出码 0。
5. 在 Claude 里新开对话说“列出我的 Host”，回出各位 Host，和 `rapp chat ls` 看到的一样。
6. 这条 rapp 项目对话里的 Claude 调一次 `hosts` 通了，再对太一 `say` 一句，太一的终端里看到话尾带「（来自 Claude 应用）」。
7. 让太一在它的终端里跑 `rapp mcp install`：不写，回 `M-OWNER-ONLY`。

## 16. Claude 替东家定的（没逐条确认，不对就改）

1. install 不问“确定吗”，先打印要改什么再直接改；有 `--dry-run`。
2. install / uninstall 只有东家能跑；check / config 谁都能跑（太一可以替东家查）。
3. 备份只留一份，名字 `claude_desktop_config.json.rapp-backup`。
4. 加了 `uninstall`。
5. `rapp` 这一项已经在、但指的路径不同时，install 直接改成本机的路径，不问。
6. 试跑会真的问一次“有哪几位 Host”，不对任何 Host 说话。
7. check 会把 Claude 日志里 rapp 那一份的最后几行照抄到终端（最多 3 行，每行 200 字）。
8. Windows 上两处配置都写。
9. 第 4 项（重开过没有）只报 !，不报 ✗。

## 17. 留给实现的人

- `Cmd::Mcp` 改成什么形状；代码拆几个文件（建议：改配置的、检查的各一个模块，`mcp.rs` 只留服务）。
- 保住“原文照抄”和键序用什么办法。一条走得通的路：`raw_value` 已经开着（F13），最外层和 `mcpServers` 解析成「键 + `RawValue`」的有序列表，只动 `rapp` 那一个。
- 临时文件叫什么；Windows 上“改名盖过去”用哪个调用。
- Claude 主进程的启动时间怎么取（`libc`、`windows-sys` 都已经是依赖；要加 `windows-sys` 的特性就加）。
- 版本号怎么比（三段数字）。

## 18. 核对记录

（V1–V5 的结果、日期、在哪台机器上，一条一行，实现的人填。）
