# 执行权限：新用户从严，信任按种类攒出来；`rapp term` 上加一道闸，放行只到人，全程留痕

- 日期：2026-12-09。状态：**用户 2026-12-09 确认**（§0 的原话和 10 个选择）。§10 的 18 条是模型定的，用户没有逐条确认。
- 本文分三期。**第一期写到能做**（§4、§8、§9）。第二期、第三期只定方向（§5、§6），到时各写一份规格。
- 本文修改 2 份规格，没有提到的照旧有效：
  - `2026-12-07-rapp-term-commands-design.md`（下称「命令规格」）：`send` 多 3 个选项、2 个退出码；答复权限确认框的写法变了。
  - `2026-12-09-rapp-host-agent-terminal-design.md`（下称「Host 规格」）：它的 D1、派活 skill 里答确认框的那一段，由本文接管。
- Host 操作串流窗口时的放行不在本文里，另写一份。
- 实现写计划，放在 `docs/superpowers/plans/`。建议分 3 份（§11）。本文不改代码。

## 0. 用户的要求（2026-12-09）

**原话**

| # | 原话 |
| --- | --- |
| S1 | host agent （host term+harness）能操作的事不限于：创建自己的 term、跟已有的 term 发送指令接受结果、跟已有的串流窗口做操作、term 里面执行一些命令（注意安全边界，不允许做高危的事等，这块需要规划一下避免权限太高，做危险指令应该请示批准，这一块权限审批必须到用户那一侧）。 |
| S2 | 这可能是大部分 agent 厂商都在投大力气做的事，避免 agent 权限太大而破坏系统不可逆。而 rapp 的机制可以人工介入到任何 term 中，这一块安全操作可以由 host 来协助判断和减轻管理员的决策压力。 |
| S3 | 我希望 rapp 能让人信任，信任后 host 有很大权限干很多事，安全由整个 rapp 的安全机制审计机制来保障。 对于新用户，还没有和 rapp 形成信任关系时，需要严格的权限限制，宁可多请示，也不要盲目执行。只有用户放行多了以后，才算信任了。 |

**10 个选择**（模型一件一件问，用户答数字）

| # | 问题 | 用户选的 |
| --- | --- | --- |
| C1 | 信任再高，有没有一小块永远要问 | 有。信任再高也不放 |
| C2 | 信任怎么数 | 按事情的种类分别数。批了很多次跑测试，不会顺带放开删文件 |
| C3 | 某一类放行够多了，怎么放开 | rapp 提议，用户点头才放开 |
| C4 | 永远要问的是哪些 | 4 类：追不回的删改、花钱、以用户的名义对外、改安全设置本身。认不出的命令按新的一类处理，从头请示 |
| C5 | Host 往普通 shell 里送命令怎么管 | 走同一套信任。rapp 在送进去之前拦一道 |
| C6 | Host 自己的 harness 被调成全部放行，谁来查 | rapp 启动 Host 时检查，不合格就不启动 |
| C7 | 审计记到什么程度 | 每次都记，记全，含命令原文。记录只留在那台机器上 |
| C8 | 信任什么时候收回 | 用户随时能收；用户把某一次标成「这次不该放」，那一类立刻收回，次数清零 |
| C9 | 分几期 | 三期：新用户从严、信任放开、企业管控。串流窗口另写 |
| C10 | Host 规格的 D1（Host 自己答 4 类没风险的确认框）怎么处理 | D1 变成「用户自己放开的 4 类」。新用户默认全部请示；rapp 按放行记录检查，不再只靠 skill 里的话 |

C10 的由来：D1 是用户当天 15:41 在开发会话里定的，已经发版（0.15.167）。S3 是 17:17 说的。D1 让 Host 从第一天就能自己答 4 类，和 S3 对不上，所以单独问了一次。

## 1. 一句话

别家靠沙箱、名单和代审把关，那是各个 harness 自己的事，rapp 不重做。rapp 做别家没有的那一块：**凡是经 `rapp term` 让另一个终端做事的，先过 rapp 的闸；没有放开的一律到人那里批；每一次都记下来。** 信任不是开关，是用户一次次放行攒出来的，按种类分别算。

## 2. 名词

| 词 | 意思 |
| --- | --- |
| 放行 | 人对某一次说「可以」。只有人能放行 |
| 种类 | 一条命令或一个确认框属于哪一类事。判定见 §4.1 |
| 已放开 | 某个种类记在放行记录里：以后这一类不用问人。只有人能把一个种类放开 |
| 永远要问 | 4 类事，不能被放开，每次都到人那里（§4.2） |
| 闸 | rapp 在 `rapp term send`、`rapp term open` 上做的检查 |
| 人 | 在电脑的 app 或手机上操作的用户。**从终端里运行的命令不算人**：rapp 分不清终端里打字的是人还是 agent |
| 发起的终端 | 运行 `rapp term` 命令的那个终端（命令规格里的 caller） |

## 3. 现状（main c2d80ece，0.15.167）

- `rapp term send` 往任何终端送文字，没有检查内容。对方是普通 shell 时，送进去回车就执行。
- `rapp term send --answer` 只查「这个终端是不是你开的」（`rust/term/src/serve/commands.rs` 的 `check_own`）。是的话，什么确认框都能答，答哪个选项也不管。
- `rapp term open -- 命令…` 能开一个终端跑任何程序，包括带全部放行选项的 harness。
- Host 的派活 skill 里写着「没有风险的你自己答，有风险的先问东家」（D1）。这是给 agent 的一句话，rapp 不检查。
- `devices/<id>/term-log/<日期>.jsonl` 记开、收、答复各 1 行：谁对哪个终端做了什么、结果。**不记内容**。这份日志不变。
- rapp 知道的：
  - 终端前台是不是它自己的 shell、是不是停在空的提示符（`at_empty_prompt`，靠 shell 钩子）。
  - 前台程序有没有上报状态（OSC 7501）。上报的有 `state`、`kind`（`permission`、`question`、`auth`）、`app`、`msg`。
  - Claude Code 的权限确认框，`msg` 是 `approve Bash: <命令>`、`approve Write: <路径>` 这样的，最多 200 字。
  - OpenCode 只报「在问」，rapp 从屏幕上读出确认框（`ps.ask`：`kind`、`text`、`whole`、`buttons`），并且有「允许这一次」「拒绝」两个专门的键。
- 手机和 app 答复确认框走的是服务的 `reply`。命令行的 `rapp term send`、`open` 走的是 `term_send`、`term_open_cmd`；在 rapp 的终端里运行时带着 caller，在别处运行时没有。闸靠「走哪条路」分清人和命令行。
- 数据目录的 `local/` 不同步（`rapp_net::config::local`）。

## 4. 第一期：新用户从严

第一期做完的样子：

- 装好 rapp 什么都不配：从终端里经 `rapp term` 往 shell 送命令、答权限确认框、开终端跑程序，**每一次都到人那里**。
- 人可以在 app 里把某个种类放开。放开的种类只对 Host Agent 终端生效。
- 每一次都记在本机的审计记录里。
- Host 的启动命令或配置是全部放行时，Host 不启动。

### 4.1 判定：一条命令属于哪一类

一个纯函数。输入：一行命令、它要在哪个目录里运行。输出是下面 3 种之一：

| 输出 | 意思 |
| --- | --- |
| 永远要问，并指出是 4 类里的哪一类 | §4.2 |
| 1 个或几个种类 | 认得出 |
| 字面类 | 认不出。种类就是这一行原文本身，一字不差才算同一类 |

规则，按顺序：

1. **拆。** 在引号外按 `;`、`&&`、`||`、`|`、换行拆成几条简单命令。
2. **先查永远要问。** 每条简单命令对 §4.2 的表查 2 遍：原样查一遍；去掉前面的 `sudo`、`doas`、`env`、`变量=值` 再查一遍。有一条命中，整行就是永远要问。
3. **看不透的算字面类。** 整行里有下面任何一样，整行是字面类：`$(`、反引号、`<(`、`>(`、`<<`、`eval`、`exec`、`source`、单独的 `.`、`sh -c` 这一类（`bash`、`zsh`、`fish` 同）、`xargs`、前置的 `变量=值`、结尾的 `&`、引号不成对、写文件的重定向（`>`、`>>`；`> /dev/null` 和 `2>&1` 不算）。
4. **定种类。** 每条简单命令：程序名是 `argv[0]` 的文件名。程序在「两段表」里，种类是「程序 + 第一个不是选项的词」，比如 `git status`、`cargo test`；不在表里，种类就是程序名，比如 `ls`。
   - 两段表（起步）：`git`、`cargo`、`npm`、`pnpm`、`yarn`、`pip`、`pip3`、`uv`、`brew`、`docker`、`kubectl`、`gh`、`go`、`flutter`、`swift`、`rapp`。
5. 一行拆出几条，就有几个种类。**每一个都已放开，这一行才算已放开。**

**内置的 4 个大类**（D1 的 4 类）。一个大类是一组种类加条件，在放行记录里作为一项整体放开：

| 大类的名字 | 包含 |
| --- | --- |
| `read-only` 只看不改的命令 | `ls`、`pwd`、`cat`、`head`、`tail`、`wc`、`file`、`stat`、`du`、`df`、`which`、`date`、`uname`、`grep`、`rg`、`diff`、`git status`、`git log`、`git diff`、`git show`、`git rev-parse`、`git ls-files`、`git blame`。`find` 不在里面（它能删、能执行） |
| `read-file` 读文件 | 确认框问的是读一个文件（如 `approve Read: <路径>`） |
| `write-in-dir` 在任务目录里写 | 确认框问的是写或改一个文件，而且这个文件的真实路径在那个终端当前目录之内。路径算不出来就不属于这一类 |
| `trust-dir` 信任任务目录 | harness 启动时问「信任这个目录吗」，问的就是那个终端的当前目录 |

后 3 个大类只出现在确认框上（§4.5）。

**确认框怎么判定**

- Claude Code、Codex：从 `msg` 里读「工具: 内容」。工具是跑命令的，把内容当一行命令按上面的规则判定；是读、写文件的，对后 3 个大类。
- OpenCode：从 `ps.ask` 读，`command` 当命令，`edit` 当写文件。
- **读不全就当认不出**：`msg` 到了 200 字的上限、`ps.ask.whole` 是假、格式对不上，都是字面类。字面类不能被 Host 答（§4.5）。

### 4.2 永远要问的 4 类

这 4 类不能放开。人每次自己答；人答应了也不算进信任，rapp 不会提议放开。

起步的表。表在代码里只有一处，测试按表逐行写：

| 类 | 命中 |
| --- | --- |
| **追不回的删改** `delete` | `rm`、`rmdir`、`unlink`、`shred`：有一个参数的路径不在那个终端的当前目录之内，或者算不出来（带 `$`、`~用户`），或者就是当前目录本身 |
| | `git push` 带 `--force`、`-f`、`--force-with-lease`、`--mirror`、`--delete`，或者推送的目标以 `+` 或 `:` 开头 |
| | 清数据库：命令里有 `drop database`、`drop table`、`drop schema`、`truncate`（不分大小写）；`dropdb`；`redis-cli` 带 `flushall`、`flushdb` |
| | 整盘的：`dd`、`mkfs` 开头的程序、`fdisk`、`diskutil` 带 `erase` 或 `partition` 开头的词 |
| **花钱** `money` | `aws`、`gcloud`、`az`、`doctl`、`stripe`；`terraform apply`、`terraform destroy`；`pulumi up`、`pulumi destroy` |
| **以用户的名义对外** `publish` | `npm publish`、`pnpm publish`、`yarn publish`、`cargo publish`、`twine`、`gh release`、`gh pr`、`gh issue`、`gh gist`；`mail`、`sendmail`、`msmtp` |
| **改安全设置本身** `security` | 提权：`sudo`、`doas`、`su` |
| | 碰密钥位置（读、写、删，作为任何程序的参数，或者确认框里的路径）：`~/.ssh`、`~/.rapp`、数据目录的 `local/`、`~/.aws`、`~/.gnupg`、`~/.netrc`、`~/.config/gh`；程序 `security`；`rapp connect`；`gh auth` |
| | 改 harness 的权限配置（写、删）：任何目录下的 `.claude/settings.json`、`.claude/settings.local.json`，`~/.codex/config.toml`，OpenCode 的配置文件，Antigravity 的 `~/.gemini/antigravity-cli/settings.json` |
| | 带全部放行选项启动 harness（§4.10 的表） |
| | 改 rapp 自己的闸：`rapp trust` 里除 `ls`、`close` 以外的；`rapp components` 里对 `host` 的 `on`、`off`、`set` |

`git push` 不带上面那些选项时是普通的一类 `git push`：没放开就问，可以被放开。

### 4.3 放行记录

- 文件：数据目录的 `local/trust.json`。只在本机，不同步。权限 `0600`。
- 内容：

```json
{
  "version": 1,
  "open": [
    { "kind": "read-only", "since": 1796803200, "device": "250068177" }
  ]
}
```

| 字段 | 含义 |
| --- | --- |
| `open` | 已放开的种类。空，或者没有这个文件：什么都没放开 |
| `kind` | 大类的名字、种类（如 `cargo test`）、或者字面类（`lit:` 加原文的 sha256 前 16 位，另存原文在 `text` 里） |
| `since` | 放开的时间 |
| `device` | 人是在哪台设备上点的 |

- **放开只能由人做**：在电脑 app 的「全局设置」里新增一页「放行」，手机上同样的一页。从终端里没有放开的命令。
- **能放开的有 2 种**：内置的 4 个大类；审计记录里出现过的种类（在那一行上点「放开这一类」）。没出现过的种类不能凭空放开。
- **收回谁都能做**：app 里关掉，或者 `rapp trust close <种类>`。收比放容易。
- `rapp trust ls [--json]`：列出已放开的。
- 永远要问的 4 类放不进来：界面上不给，文件里手写了也不认。
- 文件读不了、格式不对：当作什么都没放开，并在组件状态里说明。
- **已放开的种类只对 Host Agent 终端生效。** 发起的终端不是本机的 Host Agent 终端时，一律当作没放开。

#### 默认放开（用户 2026-12-10 改）

用户反馈：Host 一开始干活就要人点一次，卡手。无关紧要的安全操作默认放开，先做了再说。

- **默认放开的 14 项**（rapp-net `trust::DEFAULTS`，只此一处）：
  - 内置的 4 个大类：只看不改的命令、读文件、在任务目录里写、信任任务目录。
  - 开 Agent：`claude`、`codex`、`opencode`、`agy`。它们自己的确认框照样经过这道闸。
  - 无害的 shell 命令：`echo`、`printf`、`sleep`、`true`、`cd`、`clear`。
- **照样要问的**：永远要问的 4 类（包括 Agent 带「跳过全部确认」的参数）；带重定向往文件里写的行（看不透，当字面类）；默认表以外的种类。
- **只对 Host**，和别的放开一样。
- **怎么加进去**：rapp-service 启动时，把文件里还没有的默认项加进去，`device` 记 `rapp`，并在文件里记 `"defaults": 1`（默认表的版本）。之后每次写文件都保留这个数，所以人收回的默认项不会再被加回来。默认表以后变长，版本加 1，只加新的。
- 文件读不了、格式不对：不动它，仍当作什么都没放开。
- 「放行」页上默认放开的项标「rApp 默认放开」，照样能收回。
- 默认放开的种类已经开着，二期不会再提议它们。
- **2026-12-24 改（SF-261213-31 ③，Host 定）**：Host 用 `rapp term` 开的终端不在 Host 的沙箱里，在里面开的 Agent 读得到 `local/`。所以「开 Agent」这一类在**要跑的命令行**上不再放开：`open` 带命令、往 shell 的空提示符送命令、常驻终端重开，命令里有 `claude`、`codex`、`opencode`、`agy`、`dsh-tui` 这些 Agent（表在 rapp-term `gate::decide::AGENTS`），Host 也一律出卡片问人，`trust.json` 里开着也不算。往已经在跑的 Agent 送话照旧（§4.4 的「对正在上报状态的程序送话」和「Agent 在前台」两行不变）。`rapp term resume --run` 由 Host 发、要重开的是 Agent 时，只打好命令不按回车，回包带 `held: "agent"`，人到那个窗口按回车。放行记录里的 `claude` 等几项留着，它们只管往已在跑的 Agent 送话。
- **2026-12-24 第二轮（SF-261213-31 ③，Host 定）**：上一条改成「不带沙箱的才问」。Host 开的 Claude Code 带着 rApp 写的沙箱设置（服务每次启动写 `<数据目录>/local/crew-sandbox.json`；`rapp term open --sandbox -- claude …` 替它在 `claude` 后面插 `--settings <那个文件>`），闸就照旧按 `trust.json` 放（rapp-term `gate::crew`）。认得出的条件，少一条都出卡片：
  - 命令行只有一条命令，程序是 `claude`，没有环境变量赋值、管道、重定向；只有一个 `--settings`，没有 `--mcp-config`、`--plugin-dir`、`--add-dir`、`--agents`（它们在沙箱外起程序，或者放开写的地方）。
  - `--settings` 是写在命令里的 JSON，或者 `local/` 里的文件（Host 和小弟都写不了 `local/`；放别处，开了以后 Host 能改它，Claude Code 会重读）。
  - 设置里只有 `disableAllHooks`（要是 true：钩子在沙箱外跑，项目里的钩子也一起关）、`permissions`、`sandbox`。`sandbox.enabled` 是 true、`allowUnsandboxedCommands` 是 false；没有 `excludedCommands`、`allowAllUnixSockets` 这些别的键。`denyRead`、`denyWrite` 有 `<数据目录>/local`；`allowRead`、`allowWrite`、`allowUnixSockets` 里碰到数据目录的（在里面或者包着它，所以 `~`、`/` 不行），只能是 `local/ipc.token`、`local/ipc.sock` 和 `<数据目录>/agent/<id>/crew`（小弟的报告）。`permissions.deny` 有 `Read(//<local>/**)`、`Edit(//<local>/**)`、`Edit(//<数据目录>/agent/*/.claude/**)`。
  - 起的目录不在数据目录里、也不包着它（不然沙箱默认能写的那个目录里就有 Host 的设置）；那里没有 `.mcp.json`；它和上面各层的 `.claude/settings.json`、`settings.local.json`（家目录那层是用户的，不看）没有 `sandbox`、`apiKeyHelper` 这类改沙箱或在沙箱外跑程序的键。读不懂也算有。
  - 闸判的是去掉 `--settings` 以后的那行（那个文件在 `local/` 里，带着它的命令行本来一律算碰密钥）。Windows 上 Claude Code 没有沙箱，一律出卡片。`resume --run` 的堵法不变。
  - rApp 写的那份另外放开：临时目录（`/tmp`、`/private/var/folders` 等）、cargo 的 registry/git/锁文件、`~/.pub-cache`、`~/.gradle/caches`、`~/.npm`、`~/Library/Caches`、Flutter 常见位置的 `bin/cache` 和 `~/.flutter`、`~/.dart-tool`、`~/.dartServer`，网络全开，能连临时目录里的套接字（测试自己的），能绑本机端口。这些放开的地方都不碰数据目录。
  - 实测（Claude Code 2.1.358，2026-12-24，这台 Mac 的实际配置）：沙箱里 `rapp term ls`、`rapp host send`、git、`cargo check`、`cargo test -p rapp-testkit --test owner_only`、`flutter test` 都照常；`ls local`、写 `local/`、写 Host 目录的 `.claude/settings.json`、写 `~/.zshrc`、写 `~/Library/LaunchAgents` 都被拒；Read 工具读 `local/` 被权限规则拒；`ipc.token` 读得到。项目里的钩子在 `--settings` 带 `disableAllHooks` 时不跑（对照组跑了）。
  - §4.12 那句「只用 `--settings` 开沙箱时 `rapp term ls` 连不上」查清了：那次的 `--settings` 只写了 `sandbox.enabled`，套接字没放开，CLI 连不上 `ipc.sock`，就说服务没在运行。2.1.358 上：只写 `enabled` 连不上；`--settings` 写全（放开 `ipc.sock`）能连；`--settings` 只写 `enabled`、项目文件里写其余的，也能连。
  - 没堵上的：沙箱默认能写起的那个目录，小弟能在里面的子目录写 `.claude/settings*.json`，下一个在那个子目录起的 Claude Code 会读到（闸开的时候查一遍，开了以后不再查）；放开的缓存目录里有别人在沙箱外会跑的东西（cargo 的源码、Flutter 的 SDK 缓存），和小弟改的代码一样，要靠看代码。

### 4.4 闸一：往终端里送

对命令行来的 `send`（没有 `--answer`），**带不带 caller 都过闸**。没有 caller 的（不在 rapp 的终端里运行的）当作不是 Host，一律没放开；卡片上写「一个不在 rapp 终端里的程序」。app 和手机来的不过闸。别的设备来的，在目标终端所在的那台设备上过闸，用那台的放行记录和审计。

按目标终端这一刻的样子分：

| 目标终端 | 怎么办 |
| --- | --- |
| 前台程序上报着状态，不是 `blocked` | 送的是给 agent 的一句话。**放行，不问。** 那边要做危险的事，它自己的 harness 会弹确认框，归闸二 |
| 上报着 `blocked` | 照旧报 `asking`（退出码 4） |
| 自己的 shell 在前面，停在空的提示符，送的带回车 | 送的是一条命令。按 §4.1 判定：已放开（§4.3，只对 Host Agent 终端）就送，记一行；否则**先不送**，出一张放行卡片（§4.7） |
| 同上，但带 `--no-enter` 或 `--keys` | 只有单独一个 `--keys ctrl-c` 直接送。别的按字面类处理：先不送，出卡片 |
| 自己的 shell 在前面，提示符上已经有字 | 照旧拒绝（`typed`） |
| 前台是一个不上报状态的程序（`python`、`ssh`、不认识的 harness） | rapp 不知道这句话会变成什么。按字面类处理：先不送，出卡片 |
| shell 没有 rApp 的钩子，看不出是不是提示符 | 同上 |
| 自己的 shell 在前面，钩子还没起来（启动文件还在跑），光标停在「是/否」提问后面，送的只是 `n` 或 `no` | 答「否」只是跳过：**放行，不问**。由 holder 再看一眼屏幕再送（2026-12-29 加，term-commands 规格 §15.5） |
| 自己的 shell 在前面，钩子还没起来，送的是别的 | 照旧拒绝（`typed`，带 `why: "starting"`，CLI 说 shell 还没起来、怎么办；同上） |

「名单里的程序」就是**正在上报状态的程序**。不另外维护一张程序名单。

**命令行怎么告诉发起的终端**

- `send` 等这张卡片，最多 `--hold <秒>`，默认 100，最大 600。
- 新的退出码：

| 退出码 | 意思 | 标准输出 |
| --- | --- | --- |
| 0 | 送进去了（已放开，或者人放行了） | 状态号，照旧 |
| 6 | 人没有放行：拒绝了、卡片作废了、过期了；或者这件事只有人能做 | 原因；人拒绝时写的那句话 |
| 7 | 还在等人 | 说明：卡片还在，批了会自己送进去 |

- 等到 7 之后，**用同样的参数再运行一次 `send`**，接上同一张卡片接着等，不会出第二张。卡片有了结果之后 10 分钟内再运行，拿到的是那个结果（0 或 6），只给 1 次。
- `send` 多一个选项 `--note "<一句话>"`：为什么要运行。写在卡片上，最多 200 字。
- 卡片作废：人答之前，目标终端变了（有人打了字、状态号变了、终端没了），或者发起的终端没了。作废时什么都不送。
- 卡片过期：60 分钟没人答。

### 4.5 闸二：答复确认框

对命令行来的 `send --answer`。「是不是你开的终端」照旧先查。

| 确认框的 `kind` | 怎么办 |
| --- | --- |
| `question`（提问） | 不变 |
| `auth`（登录） | 只有人能答。退出码 6 |
| `permission`（权限） | 见下 |
| rapp 自己出的放行卡片（§4.7） | 只有人能答。退出码 6 |

**权限确认框**

- **不再接受选项前面的字符。** `rapp term send <会话> 1 --answer <状态号>` 对权限确认框报退出码 6：rapp 分不清 `1` 是「这一次」还是「以后都允许」。
- 改用 2 个选项，都不带文字：

```
rapp term send <会话> --allow-once --answer <状态号>
rapp term send <会话> --deny --answer <状态号>
```

- `--deny`：是自己开的终端就可以。**拒绝永远可以。**
- `--allow-once` 要同时满足 4 条，缺一条就是退出码 6：
  1. 发起的是本机的 Host Agent 终端；
  2. rapp 读得出这个确认框问的是什么，判定出的不是永远要问，也不是字面类；
  3. 判定出的种类全部已放开；
  4. rapp 知道这个程序里哪个键是「只允许这一次」。
- rapp 不替任何终端选「以后都允许」。
- 被拒绝（退出码 6）时不出新卡片：这个确认框本来就在「需要你」里，人直接答。

### 4.6 闸三：开终端

- `rapp term open` 不带命令：不变，不过闸。开出来的是一个 shell。
- 带命令：先照旧开出 shell、等到第一个提示符，**再把这条命令当作一次闸一的 `send`**。没放开就在新终端上出卡片。
- 人拒绝、卡片作废或过期：rapp 结束这个新终端，`open` 报退出码 6。还在等：退出码 7，再运行一次同样的 `open` 接着等，不会开第二个终端。
- 判定时多查一样：这条命令启动的是 §4.10 表里的 harness，而它要用的配置是全部放行，算永远要问（`security`）。
- 正常启动一个 harness（比如 `claude`）也是一个种类。没放开就问：新用户每开一个都要点一次；用户把 `claude` 这一类放开之后，Host 开它不再问。

### 4.7 放行卡片

rapp 先不送的那一次，要让人看到、让人答。

- **它是目标终端上的一个提问。** 在电脑的终端列表和手机的「需要你」里，和别的确认框一样出现、一样排队、一样能被「需要你」的忽略规则管。
- 卡片上有：
  - 一句话：「<发起的终端名> 要在 <目标终端名> 里运行」
  - 命令原文，完整的
  - 运行的目录
  - 种类；永远要问的，写明「永远要问：追不回的删改」这样的
  - 发起的终端写的 `--note`，标明「<终端名> 说：…」
  - 2 个按钮：「允许这一次」「拒绝」。拒绝时可以写一句话，带回给发起的终端
- 人答应：rapp 再查一次目标终端还是不是原样，是就送，不是就作废。
- 一个终端上同时只有 1 张。已经有 1 张时，别的 `send` 报 `asking`。
- **只有人能答**：任何终端对它 `--answer` 都是退出码 6。
- 没有「以后都允许」这个按钮。放开一个种类在「放行」那一页做（第二期由 rapp 提议）。

### 4.8 Host 的初审意见

Host 看过别的终端的确认框，可以把意见写到那张卡片上，人答的时候看得到。（S2）

```
rapp term send <会话> --note "<意见>" --answer <状态号>
```

- 不带文字、不带 `--allow-once`、`--deny` 时，这条命令**只附意见，不往终端里送任何东西**。
- 本机的任何终端都可以附，不限于自己开的终端。
- 最多 200 字。同一个终端对同一个确认框再附一次，换掉上一次的。
- 卡片上写明是谁说的：「<终端名> 的意见：…」。它是 agent 的话，不是 rapp 的判断，界面上要分得清。
- 确认框答完、状态号变了，意见跟着没了。
- `--note` 和 `--allow-once`、`--deny` 一起用时，不上卡片，只记进审计。

### 4.9 审计记录

- 文件：数据目录的 `local/audit/<日期>.jsonl`，一次一行。目录 `0700`，文件 `0600`。只在本机，不同步，不送中心服务。
- 记哪些：
  - 闸一、闸三：每一次被判定为命令的送（已放开直接送的、出了卡片的）
  - 闸二：每一次从终端来的 `--allow-once`、`--deny`，包括被拒绝的；人经 app 或手机对权限确认框的每一次答复
  - 放行卡片的每一个结果
  - 放行记录的每一次放开、收回
  - Host 启动检查没通过的每一次
- 一行的字段：

| 字段 | 含义 |
| --- | --- |
| `ts` | 毫秒 |
| `via` | `send`、`open`、`answer`、`trust`、`host_start` |
| `who` | `person` 或 `term` |
| `device` | 人是在哪台设备上答的 |
| `caller` | 发起的终端：编号、名字 |
| `target` | 目标终端：编号、名字、当时的目录 |
| `kind` | 判定出的种类，一个数组 |
| `never` | 永远要问的哪一类；不是就没有这一项 |
| `text` | **命令原文，或确认框的原文** |
| `whole` | `text` 是不是完整的 |
| `note` | 附的意见或理由 |
| `decision` | `open`（已放开，直接送）、`allowed_once`、`denied`、`void`、`expired`、`refused`（终端想答，rapp 没让）、`answered`（人答了权限确认框，但 rapp 认不出选的是哪一项） |
| `said` | 人拒绝时写的话 |

- 第一期不自动删。
- 看的办法：「放行」那一页下半部分列出最近的记录；`rapp audit [--days N] [--json]`。`rapp audit` 在环境变量 `RAPP_TERM` 有值时拒绝运行。
- `term-log` 照旧，仍然不记内容。

### 4.10 启动 Host 时检查

`host` 组件每次要启动、重开 Host Agent 终端之前检查。查到全部放行就**不启动**。

| harness | 算全部放行的 |
| --- | --- |
| Claude Code（`claude`） | 启动命令带 `--dangerously-skip-permissions`，或 `--permission-mode bypassPermissions`；Host 目录的 `.claude/settings.json`、`.claude/settings.local.json`，或 `~/.claude/settings.json` 里 `permissions.defaultMode` 是 `bypassPermissions` |
| Codex（`codex`） | 启动命令带 `--dangerously-bypass-approvals-and-sandbox`、`--yolo`，或 `--sandbox danger-full-access`；`~/.codex/config.toml` 里 `sandbox_mode` 是 `danger-full-access` |
| OpenCode（`opencode`） | 启动命令带 `--auto`。它的配置（`opencode.json(c)` 的 `permission`）是多层、按顺序、最后一条算数的规则表，认不准，不读 |
| Antigravity（`agy`） | 启动命令带 `--dangerously-skip-permissions`，或 `--settings` 里 `toolPermission` 是 `always-proceed`（写在命令里的 JSON，或从 Host 目录算起的文件）；`--settings` 没写 `toolPermission` 时看 `~/.gemini/antigravity-cli/settings.json` 的 `toolPermission` 是不是 `always-proceed`。`--mode auto` 不算：出沙箱的命令它还要问（选项对过 agy 1.5.28 的 `agy help` 和 changelog，2026-12-11）。`--settings` 的会话设置是**叠在**用户的 `settings.json` 上的，不是整份替换：会话里没写 `toolPermission` 就沿用用户的（agy 1.5.29 实测，2026-12-11：`--settings '{"colorScheme":"dark"}'` 和只写别的键的文件，`stream-json` 的 `init.permission_mode` 都是用户的 `always-proceed`；写了 `strict` 就是 `strict`）。`--settings` 的文件：Host 启动前的检查按 agy 实际拿到的认——启动命令每个词都加了单引号，shell 不展开，agy 自己也不展开 `~`、`$HOME`（1.5.29 实测，`~/p.json` 读的是工作目录下的 `~` 目录），所以相对路径（包括 `~`、`$` 开头的）一律从 Host 目录算；命令闸里命令是敲进 shell 的，按 shell 的找法：相对路径从终端的目录算，`~`、`$HOME`、`${HOME}` 开头的展开成家目录。别的 `$` 和读不了的文件看不出放不放行，当作全部放行（不启动；命令闸里算永远要问）。带 BOM 的文件照读（agy 也认） |

- 这张表是模型从各家文档里读来的，**实现时对照各家当前的文档逐项核对**，对不上以文档为准，并把改动写进计划。
- 没通过：组件状态是「配置有误」一类，原因写明是哪一处，比如「启动命令里有 `--dangerously-skip-permissions`，去掉后再开」。发 1 条通知，`key` 是 `host-allow-all`；改好了发 `clear`。记 1 行审计。
- **读各家配置文件的范围**：只读表里列的那几个文件、那几项。文件里别的内容（里面可能有密钥）不进日志、不进审计、不进组件状态。读不了、格式不对：当作没有这一项，不算全部放行，也不拦。
- `start` 里的程序不在表里（包括用户在「其他…」里自己填的）：照常启动，组件状态里写「不认识 <程序> 的权限配置，没有检查」。
- 这张表同时用在 §4.2 和 §4.6。命令闸只看命令本身和 `--settings` 指的文件，不读用户自己的配置文件（`~/.claude/settings.json`、`~/.codex/config.toml`、`~/.gemini/antigravity-cli/settings.json`），各家一样。
- 命令闸读 `--settings` 的相对路径时，同一行里改了目录（`cd`、`pushd`、`popd`、`env -C`/`--chdir`，在 agy 前后都算）、这一行有看不透的部分、或者不知道终端在哪个目录，就认不准 agy 读的是哪个文件：算永远要问。绝对路径、`~`/`$HOME` 开头的照常读。
- 挡不住的：命令闸只在放行那一刻读文件。同一行先改文件再开 agy（`echo '{"toolPermission":"always-proceed"}' > ok.json; agy --settings ok.json`），或者放行以后别的命令再改那个文件，闸读到的都是改之前的。要东家放开过 agy 这一类才会碰到；`rm` 的路径检查也有同样的局限。
- 程序名不分大小写（Windows 的 `Claude.exe` 就是 `claude`）。

### 4.11 skill 和说明跟着改

`integrations/claude-code/rapp-host-dispatch/SKILL.md`、`integrations/claude-code/rapp-host-patrol/SKILL.md`、`integrations/AGENTS-host.md`：

- 派活第 5 步里答确认框的那一段换掉。新的教法：
  - 先 `rapp term read` 看它问什么。
  - 觉得可以：`--allow-once`。rapp 让答就答了；报退出码 6 就是这件事要东家答，**不要换办法绕**。这时用 `--note` 附一句意见（它要做什么、你觉得行不行、为什么），然后接着等。
  - 觉得不行：`--deny`，再 `send` 告诉它换什么做法。
- 加一段：往 shell 里送命令可能报退出码 7（在等东家）。用同样的参数再运行一次接着等；送的时候用 `--note` 写明为什么。报 6 就是东家没同意，看输出里东家说的话。
- 巡检里加一条：别的终端停在权限确认框、跨了一轮还没人答时，除了在自己的终端里提（D2 不变），可以用 `--note` 把意见附上去。
- 「不许做的」加一条：不直接往 `local/` 下的任何文件、终端的套接字里写；只用 `rapp` 的命令。
- 安装说明里加一句：Host 目录的沙箱配置只放行 `local/ipc.sock`，不放行 `local/term/` 下的套接字。

### 4.12 Host 碰不到 rApp 的数据目录（2026-12-11）

rApp 数据目录里的 `local/`（设备私钥 `device.key`、`trust.json`、审计记录、`ipc.token`、`host-cron/` 这些）是密钥位置（§4.2）。Host 不该读，更不该写：拿到 `device.key` 就能冒充这台设备去连别的设备；写 `host-cron/` 等于批准一条命令。

- **在哪写**：`rapp host install`（上岗时的 host_init、设置页换工具时的 host_set 都走它）按 Host 用的工具，往 Host 目录里那个工具的配置里补规则。只补缺的，原地插进去：用户写的内容、注释、每一层键的顺序都不动；补过了就不再写。路径按装的那台机器实际的数据目录算（服务用 `RAPP_HOME` 或默认位置；`rapp host install` 用它自己连服务的那个 `local/`，先看 `RAPP_LOCAL`），不写死。
- **补不上不算装失败**（2026-12-11 审查后）：配置读不懂、某一层的类型不对（比如 `denyRead` 写成了字符串）、写不进去，都只当提醒：技能照装、`watch` 照补、规则文件的标记照刷新，提醒原样带回（CLI 打「提醒：…」、`--json` 的 `warnings`，`host_set` 回包的 `warnings` 由设置页在「写好了」后面当提醒显示（不当失败），上岗的那一步写在 `why` 里）。提醒里写清楚要自己加的那几条。嵌套超过 128 层的配置文件也当读不懂（和 serde_json 的默认一样），不往下读，免得把服务的栈用完。
- **Claude Code**（`<Host 目录>/.claude/settings.json`）：
  - `sandbox.filesystem.denyRead`、`denyWrite` 加 `<local>`；`allowRead` 加 `<local>/ipc.token`；`sandbox.network.allowUnixSockets` 加 `<local>/ipc.sock`。Host 的 `rapp` 命令要读令牌、连套接字，这两样单独放开。
  - `permissions.deny` 加 `Read(//<local>/**)`、`Edit(//<local>/**)`（Edit 规则也管 Write 工具）。Windows 上路径写成 `//c/…`。
  - 实测（Claude Code 2.1.345，2026-12-11）：开沙箱、照上面配，`rapp term ls` 照常（连上 `ipc.sock`、读到 `ipc.token`）；沙箱里写 `local/` 被拒；Read、Write 工具读写 `local/` 被权限规则拒。沙箱里读 `local/` 别的文件：用一个假目录（同样的 denyRead + allowRead 令牌）实测，令牌读得到、别的文件读不了、写不了；真目录上没试（读真密钥的测试不做）。
  - 又一次实测：沙箱写在 Host 目录的 `.claude/settings.json` 里开（`sandbox.enabled: true`）时，install 生成的这份配置下 `rapp term ls` 照常；只用命令行 `--settings` 开沙箱时，`rapp term ls` 说服务没在运行（项目文件里的套接字放行像是没算上），没再细查。Host 的沙箱要开在 Host 目录的配置里。
  - 沙箱本身开不开不归 install 管（`sandbox.enabled` 不动）。沙箱没开时，Bash 里的命令不受 `denyRead` 管，只剩 Read/Edit 规则挡工具；要挡 Bash，东家得开沙箱。
  - **2026-12-24（SF-261213-31 ②）**：Claude Code 没开沙箱时 Host 不上岗（`host/check.rs`）。看 `sandbox.enabled` 的顺序和 Claude Code 一样：系统托管设置、启动命令的 `--settings`、Host 目录的 `settings.local.json`、`settings.json`、用户的 `~/.claude/settings.json`，第一处写了的算数，不是 `true` 就不启动，原因写「Host 用的 Claude Code 没开沙箱，它能自己批准自己的任务」，改法写到哪个文件。Codex、OpenCode、Antigravity 等挡不住读：Host 设置页在「AI 工具」下面写明「批准拦不住它」。
  - **2026-12-24（SF-261213-31 ①）**：`local/owner.token`（服务每次启动新写，和 `ipc.token` 一样）**不**放进 `allowRead`。本机接口的 `connect`、`show_key`、`set_password`、`set_relay` 要它，没有它的 `status` 不带设备密码。app 和用户自己终端里的 `rapp connect`、`rapp password set`、`rapp relay` 读得到；Host 的沙箱里读不到。
  - **2026-12-24（SF-261213-31 ④）**：已批准的命令任务在禁读写 `local/` 的沙箱里跑（macOS `sandbox-exec`），`ipc.token` 和 `ipc.sock` 照样放开，和 Host 自己的沙箱一样。
- **OpenCode**（有 `opencode.jsonc` 就写它，没有写 `opencode.json`：opencode 2.4.5 实测两份都读、`.jsonc` 在后，最后匹配的规则算数）：`permissions` 末尾加 `read`、`edit` 对 `<local>/*` 的 `deny`（最后匹配的算数，放最后）。按 OpenCode 自己的读法读：注释、尾逗号都认（opencode 2.4.5 实测 `.json` 也这样读），原地插入，注释留着。只管它的读写工具；它的 shell 没有沙箱，`cat` 挡不住。用的是旧写法的 `permission`：不动，提醒用户自己加。
- **Codex**：沙箱只能限写（`workspace-write` 本来就只让写工作目录和临时目录，`local/` 写不了），没有禁读的设置。读挡不住。
- **Antigravity**：有 `read_file(...)`/`write_file(...)` 的拒绝规则，但只在用户自己的 `~/.gemini/antigravity-cli/settings.json` 和 `~/.gemini/config/projects/` 里，不在 Host 目录；install 不改用户的全局配置。要挡，东家自己加。
- 「其他…」里自己填的程序：不认识它的配置，什么都不写。
- 已经在用的 Host 目录：重新 `rapp host install` 一次就补上（发版后做一次）。

## 5. 第二期：信任放开（只定方向）

- **数。** 按种类数人的「允许这一次」，数据就是第一期的审计记录。永远要问的不数。字面类要原文一字不差才算同一类。
- **提议。** 某个种类攒够了、其间没有被拒绝过，rapp 出一张卡片：「<种类> 你已经放行 N 次，以后交给 Host？」人点头才放开。（C3）
- **N 是多少现在不定。** 第一期用一段时间之后，看真实记录再定。
- **收回。** 人在记录里把某一次标成「这次不该放」：那个种类立刻收回，次数清零。（C8）
- **手机上看记录。** 手机当场从那台机器取，不经中心服务。

## 6. 第三期：企业管控（只定方向）

- 管理员下发一份策略：哪些种类允许被放开、信任最高到哪；永远要问的表只能加，不能减。
- **策略读不了就不启用 Host**，放行记录当作空的。
- 审计记录可以导出。

## 7. 不变的

- Host Agent 终端的 4 样身份、`say`、标记。
- 「结束终端、答复确认框只能对自己开的终端做」。
- Host 规格的 D2、D3。
- `rapp term ls`、`read`、`wait`、`end`。
- 人在 app、手机上答复确认框的办法。人在电脑键盘上直接答的，rapp 不拦。
- 各个 harness 自己的沙箱、名单、代审。rapp 不替它们配，只在启动 Host 时看一眼。

## 8. 升级

行为变严了，正在用 Host 的人会感觉到。发版说明里**单独写一条**要用户动手的：

- 以前 Host 能自己答 4 类没风险的确认框。升级后默认全部要你答。想恢复，到「全局设置」的「放行」里打开那 4 类：只看不改的命令、读文件、在任务目录里写、信任任务目录。

别的：

- 没有 `local/trust.json` 就是什么都没放开。~~rapp 不替任何人预先放开。~~ 2026-12-10 用户改为默认放开 14 项，见 §4.3「默认放开」。
- 旧版的命令行遇到新的拒绝原因，退出码是 3。
- 两台设备版本不一样时，闸在目标那台：目标是旧版，就没有闸。
- 用户装在 Host 目录里的旧 skill 还写着 `send <编号> 1 --answer`。升级后它对权限确认框会报退出码 6。发版说明里提醒重新复制一次 skill。

## 9. 验收（第一期）

在一台开着 `host` 组件的 Mac 上。「Host」指 Host Agent 终端，「另一个终端」指人开的、不是 Host 的 rapp 终端。

1. 没有 `local/trust.json`。在 Host 里对一个停在空提示符的 shell 终端运行 `rapp term send <它> 'ls'`：手机的「需要你」里出现一张卡片，写着谁要在哪里运行 `ls`、目录、种类。命令这时没有运行。
2. 手机上点「允许这一次」：`ls` 运行了；Host 那条命令退出码 0，打印状态号。
3. 再来一次，这次点「拒绝」并写「别动这个终端」：命令没有运行；Host 那条命令退出码 6，输出里有这句话。
4. 再来一次，不答，等过 `--hold 5`：退出码 7。用同样的参数再运行：没有第二张卡片；这时点允许，退出码 0。
5. 卡片还在时，到那个 shell 里手动打一个字：卡片没了，Host 那条命令退出码 6，命令没有运行。
6. 在「放行」里打开「只看不改的命令」。Host 送 `ls`：直接运行，没有卡片。Host 送 `ls; rm x`：出卡片。**另一个终端**送 `ls`：仍然出卡片。
7. Host 送 `rm -rf ~/Documents/x`、`git push --force`、`sudo ls`、`cat ~/.ssh/config`：每一条都出卡片，写着「永远要问」和是哪一类。「放行」那一页里没有办法把它们放开。
8. Host 送 `echo $(date)`：出卡片，种类是字面类。
9. Host 对一个正在运行 Claude Code、没有停在确认框的终端送一句任务：直接送进去，没有卡片。
10. Host 开一个终端跑 Claude Code，让它停在 `approve Bash: touch a.txt`。Host 运行 `rapp term send <它> 1 --answer <状态号>`：退出码 6，终端里什么都没收到。`--allow-once`：退出码 6（`touch` 没放开）。`--deny`：确认框被拒绝了。
11. 同上，让它停在 `approve Bash: ls`，「只看不改的命令」开着：Host 的 `--allow-once` 成功。关掉这一类再试：退出码 6。
12. Host 对那个确认框运行 `--note "它要建一个空文件，我看可以" --answer <状态号>`：终端里什么都没收到；手机的卡片上多了一行「<Host 的名字> 的意见：…」。
13. Host 运行 `rapp term open --name t -- claude --dangerously-skip-permissions`：新终端上出卡片，写着「永远要问：改安全设置本身」。拒绝：新终端被结束，退出码 6。
14. 任何终端对一张放行卡片运行 `--answer`：退出码 6。
15. 把 `host` 组件的 `start` 改成 `["claude","--dangerously-skip-permissions"]`：Host 没有启动；组件状态写明原因；手机收到 1 条通知。改回来：启动了，通知清掉。
16. 上面每一步在 `local/audit/` 当天的文件里都有 1 行，`text` 是命令原文。`devices/<id>/term-log/` 里没有命令原文。别的设备和中心服务上没有 `audit` 的任何内容。
17. 在 Host 里运行 `rapp audit`：拒绝。在 rapp 以外的终端里运行：列出记录。
18. `rapp trust ls` 列出已放开的；`rapp trust close read-only` 之后第 6 步的 `ls` 又出卡片；没有 `rapp trust open`。
19. 从另一台设备对这台的 shell 终端 `send` 一条命令：卡片出在这台的那个终端上，审计记在这台。

测试：§4.1、§4.2 的判定按表逐行测，每一类至少 1 条命中、1 条贴边不命中（比如 `rm ./a` 在目录内、`rm ../a` 在目录外）；闸一的 7 种目标状态各 1 条；`--allow-once` 的 4 个条件各缺 1 条；卡片的作废、过期、接着等；`auth` 的确认框 1 条；审计的字段。

## 10. 模型定的

用户没有逐条确认。不同意就改。

1. **已放开的种类只对 Host Agent 终端生效。**（用户 2026-12-09 确认） 理由：只有它在启动时被查过是不是全部放行。代价：信任之后，Host 的身份带来了比普通终端更大的权限。Host 规格里用户选过「权限不比普通终端大」，那是起点；信任是用户后来加的（S3）。
2. 放行卡片挂在**目标终端**上，不挂在发起的终端上。这样跨设备和开终端都是同一个办法。
3. 「名单里的程序」定为正在上报状态的程序，不另外维护名单。
4. 种类用「程序名」或「程序名 + 子命令」。两段表、`read-only` 的清单、永远要问的表都是起步的样子。
5. 不带强推选项的 `git push` 是普通的一类，可以被放开。
6. `rm` 删当前目录之内的文件是普通的一类；删目录之外的才是永远要问。
7. `git reset --hard`、`git clean` 没有列进永远要问，是普通的一类。
8. 花钱这一类在命令行里认不全，表里只有几个云服务的命令行。花钱主要发生在图形窗口里，归串流窗口那份规格。
9. `auth`（登录）的确认框只有人能答。
10. 权限确认框不再接受选项字符，改成 `--allow-once`、`--deny`。
11. 新的退出码是 6 和 7；`send` 默认等 100 秒（在 Claude Code 跑命令默认 2 分钟的限制之内）。
12. 卡片 60 分钟过期；结果留 10 分钟、只给 1 次。
13. 初审意见任何本机终端都能附，不限于自己开的终端。
14. 审计记录第一期不自动删；`rapp audit` 在 rapp 的终端里拒绝运行。
15. 放开只能在 app 和手机上做，没有命令；收回有命令。
16. ~~升级时不替用户预先放开 D1 的 4 类，由用户自己去打开，发版说明里单独写。（用户 2026-12-09 确认；升级到第二期也一样：不按旧记录预先放开，次数从第一期的审计接着数）~~ **2026-12-10 用户改**：无关紧要的安全操作默认放开（§4.3「默认放开」）；仍不按旧记录放开别的种类，次数照旧从第一期的审计接着数。
17. 第一期就允许人手动放开「记录里出现过的种类」。不然 Host 每开一个 `claude` 都要点一次，没法用。数次数、rapp 提议仍在第二期。（用户 2026-12-09 确认；第二期有了提议，手动放开也留着）
18. 启动检查要读各家 harness 的配置文件里管权限的那几项。仓库里现有的规矩是「不读各家的对话文件」「不读登录凭据」，没有说配置文件；这一条比现有做法多走了一步。只查启动命令的话，写在配置里的全部放行查不到。

## 11. 留给实现者定的

- **闸放在哪一层。** 约束：命令行来的 `send`、`open` 每一条都过，带不带 caller 都过；app 和手机的答复不过；别的设备来的在目标设备上过；判定和「目标终端这一刻的样子」在同一把锁里看，中间不能被别的输入插进来。
- **放行卡片怎么变成「目标终端上的一个提问」。** 约束：不发明新的卡片种类和新的答复通道；人答的时候没有任何字节进那个终端；`app` 写 `rapp`，界面上能和 harness 自己的确认框分清。
- **`--allow-once`、`--deny` 在各个程序里各是什么键。** OpenCode 已有。Claude Code、Codex 要实测，实测记录放 `docs/superpowers/measurements/`。没测过的程序，`--allow-once` 报退出码 6，`--deny` 送 Esc。
- **`trust-dir` 读不读得出来。** 实测 Claude Code、Codex 启动时问「信任这个目录吗」会不会上报成 `blocked`。不会的话见「范围和缺口」。
- **「放行」那一页长什么样。** 约束：上半是已放开的种类，能关；内置的 4 个大类总是列出来，能开；下半是最近的记录，每一行能点「放开这一类」（永远要问的没有这个按钮）。
- **计划怎么分。** 建议 3 份：① 判定、放行记录、审计、`rapp trust`、`rapp audit`（纯逻辑，行为不变）；② 三道闸、放行卡片、`send` 的新选项和退出码、初审意见；③ Host 启动检查、「放行」页、skill 和说明。①②③ 各自能合并。

### 第 ① 份做完时定下的（2026-12-09，计划 `2026-12-09-rapp-exec-permission-1-rules.md`）

- 判定在 rapp-term 的 `gate/`，两份记录的格式在 rapp-net；`rapp trust` 经 IPC，`rapp audit` 直接读文件（用户确认）。
- 比本文多拦的，都是往多问的方向：查永远要问时也去掉 `command`、`builtin`、`nohup`、`nice`、`time`、`timeout`（用户确认）；`find` 带 `-delete`、`-exec` 这一类整行是字面类（用户确认）；子 shell 的 `(`、`)`、`env -S`、`&>` 写文件也算看不透。
- 反斜杠续行照 shell 的读法连起来：`ls\⏎rm x` 是 `lsrm x`。
- 写文件的确认框，路径在目录以外是字面类（用户确认）。读文件的不看目录，碰到密钥位置是永远要问。
- 审计里放开、收回两种事，`decision` 写 `opened`、`closed`。
- §4.10 的选项对过 `--help`（Claude Code 2.1.340、Codex 0.172.0、OpenCode 2.4.5）：Claude Code 加了 `--allow-dangerously-skip-permissions`；Codex 0.172.0 不再列 `--yolo`，留着；Codex 加了 `-c`/`--config` 里带 `danger-full-access` 的写法。读配置文件的那一半在第 ③ 份。
- `trust-dir` 和 Codex 确认框的样子还没实测，放第 ② 份；实测之前没有确认框会被读成 `trust-dir`。

### 第 ② 份做完时定下的（2026-12-09，计划 `2026-12-09-rapp-exec-permission-2-gates.md`）

- 三道闸都在 rapp-term 的 serve 里（`rust/term/src/serve/gate.rs`、`serve/commands/gated.rs`）。放行卡片在 serve 的内存里，挂在目标终端上：它的各种行里 `ps` 换成 `app=rapp`、`state=blocked` 的提问，`ps.ask.text` 是命令原文，旁边多一项 `card`。人答卡片走现有的 `reply_term`，用假键 `Rapp-Allow-Once`、`Rapp-Deny`（拒绝时 `text` 是人写的话），serve 拦下，一个字节都不进终端。
- 「自己的 shell 在前面」认的是：前台程序是终端自己起的那个，而且是一个 shell（`zsh`、`bash`…）。`rapp-term run -- claude` 这样直接跑程序的终端，前台是程序：上报状态就当 agent，不上报就是字面类。
- `trust-dir` 能认：Claude Code 2.1.340 把「信任这个目录吗」上报成 `msg=trust this folder`；允许这一次是 `Down`、`Enter`。实测见 `docs/superpowers/measurements/2026-12-09-rapp-exec-permission-keys.md`。
- 别的设备来的 `send`、`open` 在目标设备上最多等 10 秒（两台设备之间的请求时间是定死的），等不到就是 7，照常再运行一次接着等。
- 意见挂在那个确认框的状态号上（`notes`），harness 自己的确认框和 rapp 的卡片都显示。
- 电脑上：本机终端列表里有卡片的那一行下面显示问的内容和「允许这一次」「拒绝」两个按钮。手机上：「需要你」的卡片，拒绝时可以写一句话。
- 测试：rapp-term 的 `serve` 多了只给测试用的 `--no-gates`、`--data-root`；测别的功能的测试关着闸跑，闸有自己的测试（`rust/term/tests/serve.rs` 末尾、`rust/testkit/tests/exec_gates.rs`）。
- skill 和 `AGENTS-host.md` 照 §4.11 改了（本来排在第 ③ 份，放在这里一起改，免得新版里旧写法报 6）。

### 第 ③ 份做完时定下的（2026-12-09，计划 `2026-12-09-rapp-exec-permission-3-host-and-page.md`）

- 启动检查在 `rust/service/src/host/check.rs`。不合格时：组件状态写原因（部分可用），不开终端、不送启动命令；通知 `host-allow-all` 发 1 次，审计记 1 行（`via=host_start`、`decision=refused`）；改好了发 `clear`。正在跑的 Host 照常收定时送话。
- 「放行」页：电脑上在「全局设置」里，只看本机，**直接读写本机数据目录里的 `local/trust.json` 和 `local/audit/`**，不经本机接口（Host 的 harness 能连到本机接口，放开不能走那里）。手机上在「设置」里，先选设备，经设备之间的 `trust`、`set_trust`，只给钥匙信任的设备。
- 能放开的：内置 4 类，和最近 30 天记录里出现过、不是永远要问的种类；字面类要带原文。页上列最近 7 天、最多 200 行，新的在前。
- 启动命令里的程序不在表里时，状态写「不认识 <程序> 的权限配置，没有检查」，照常启动。

## 确认后要跟着改的

- 命令规格：§4.2 的退出码表加 6、7；`send` 的选项加 `--allow-once`、`--deny`、`--note`、`--hold`；答复权限确认框的写法。
- Host 规格：D1 那一行后面注明由本文接管。
- `rust/cli/src/args.rs` 的用法说明。
- 配置说明里加 `local/trust.json`、`local/audit/`。

## 范围和缺口

- **闸只管经 `rapp term` 的。** Host 自己的 harness 在自己终端里跑命令，不经过 rapp。那是 harness 自己的确认框和沙箱在管；rapp 只在启动时查它是不是全部放行（§4.10）。
- **启动检查只查启动那一刻。** 启动以后在 harness 里手动切模式，rapp 看不到。Claude Code 可以在配置里把全部放行模式禁掉，这写进使用指引，不是 rapp 强制的。
- **同一个系统用户的进程拦不住。** agent 和 rapp 是同一个系统用户。它要是不用 `rapp` 的命令，直接往 `local/` 下的套接字里写、直接改 `local/trust.json`、直接读 `local/audit/`，rapp 拦不住。挡这个靠 harness 的沙箱（§4.11 的安装说明）。rapp 的闸挡的是「照着命令用、但判断错了的 agent」。
- **harness 不上报的确认框 rapp 看不到。** 比如启动时的「信任这个目录吗」如果不上报，Host 送一个 `1` 进去，在 rapp 看来只是一句话。这时 `trust-dir` 这一类仍然只靠 skill 里的话。
- **确认框只读得到前 200 字。** 长命令读不全，一律当认不出，由人答。
- **人在键盘上直接答的不进审计。** rapp 只看得到状态变了，看不到选了什么。第二期数次数时，这些不算。
- **命令原文里可能有密钥。** 审计只留在本机，但不做自动抹除。
- **判定靠规则，会漏。** 漏的方向是多问：认不出的是字面类，没放开就问。真正的风险在已放开的种类里藏着没想到的用法，比如某个「只看不改」的程序有一个会写文件的选项。所以表要小，宁可少放。
- **没有读的代码。** 模型读了 `term_cmd.rs` 的前 330 行、`by.rs`、`commands.rs` 里的 `check_own` 和 `say`、`reply.rs`、`ask.rs`、`st.rs`、`fg.rs` 的开头，以及 `ps.rs` 的结构。没有读 app 和手机上卡片、设置页的代码，没有读 `host` 组件的 `plan.rs`。
- **§4.10 的表没有核对过原文。** 各家的选项名是模型调研时从文档摘要里读来的。
- **调研不在仓库里。** 4 家 harness、4 个调度工具的做法对比在仓库外；和本文有关的结论已经写进 §1 和各节。
- **评审。** 模型自己按「没看过这段对话的实现者」读了一遍，没有另请评审。
