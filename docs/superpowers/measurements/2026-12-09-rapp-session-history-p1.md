# 会话编号和终端历史 第 1 段：核对与实测

规格：`docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`。行号以加入本文的那个提交为准。

## 1 有没有地方靠终端编号保密（规格 §4 第 4 条）

2026-12-09，读代码核对，没有做攻击实验。

判断标准只有一条：**一个猜中了编号、但别的门都没过的人，能不能多做到任何一件事。**

### 结论

1. **`ticket()` 必须拆开，已拆。** 它原来和编号共用 `new_key`，现在用 `local::random16`。
2. **读屏幕、送字、结束、恢复、取送文件，都不靠编号保密。** 每个入口在看编号之前，先过了配对密码、IPC 口令、`pty.token` 或文件权限中的一道。过了门的人本来就能列出全部编号。
3. **中心服务有一处小的差别，要定一下接不接受**（见 1.4）。它不验来人，收任何 `session`。编号能猜以后，能连上它的人可以让一张假卡片指向一个它没有列出来的真终端。拿不到内容，也送不进字；要人自己点开。

### 1.1 几道门

| 门 | 谁过得了 | 证据 |
| --- | --- | --- |
| 配对密码 | 登录过的设备。只有中继密钥、没输过密码的设备是「访客」，只能 `ping`、`state_sink`、`list_shares`，和转发到中心服务的端口 | `rust/conn/src/hello.rs:150-178`，`rust/service/src/peer.rs:240-246`、`257-261` |
| IPC 口令 | 读得到 `local/ipc.token` 的程序，也就是同一个用户。每次启动重新生成，16 个随机字节 | `rust/service/src/ipc.rs:113-116`，`rust/service/src/lib.rs:390-391` |
| `rapp-term serve` 的口令 | 起它的服务，和服务放进来的设备。16 个随机字节 | `rust/term/src/serve.rs:425-428`，`rust/service/src/workers.rs:458` |
| `pty.token` | 读得到 `term/`（0700）里这个文件（0600）的程序。Windows 上是私有 ACL | `rust/term/src/pty/local.rs:389-401`，`rust/term/src/pty/local_unix.rs:17-25`、`41-44`，`rust/term/src/pty/local_win.rs:64-71`、`86-97` |

编号本来就不是秘密：`list_terms` 给登录过的设备全部编号，连同可以恢复的（`rust/service/src/term.rs:166`，`rust/term/src/serve.rs:607-631`）；`rapp term ls` 给本机程序全部编号，连同是谁开的（`rust/term/src/serve/commands.rs:174-196`）。

### 1.2 计划里列的几处

| 处 | 谁拿得出编号 | 拿出来得到什么 | 另外过了哪道门 | 结论 |
| --- | --- | --- | --- | --- |
| `serve.rs` `ticket()`（`rust/term/src/serve.rs:1678-1681`） | 不收编号，是和编号共用了生成函数 | 票据是 `launch/<票据>.command` 的文件名（`1136-1139`），也用来认出刚开的那个窗口（`1233`、`1328`） | 文件在 0700 的目录里，只新建不覆盖（`1685-1690`）；认窗口要先过 `pty.token` | **证实，已拆。** 就算票据可猜，外人也进不了这个目录；但它要的是「不重复、猜不出」，不该跟着编号变 |
| `commands.rs` `check_own`（`rust/term/src/serve/commands.rs:277-295`） | 本机程序，从 `RAPP_TERM` 自己报（`rust/cli/src/term.rs:511`，`rust/service/src/term_cmd.rs:95-102`） | 冒充开它的终端，就能 `end` 和 `send --answer` | IPC 口令。别的设备没有这几条请求（`rust/service/src/peer.rs:262-373`） | **证实。** 不用猜，`term ls` 就给出 `by`。命令规格 §5.3 已写明：防认错，不防蓄意伪造 |
| `ResList`、`ResGet`、`ResPut`（`rust/service/src/res/serve.rs:38-64`、`74-79`、`175-180`） | 别的设备 | 清单；清单里的文件；往会话里送一个文件 | 配对密码（`peer.rs:257-261` 在 `335` 之前），加上「允许终端」开关 | **证实。** 取文件还要路径在清单里、不在拒绝名单里（`rust/service/src/res/check.rs:55-76`） |
| `grants.rs` `random`（`rust/service/src/res/grants.rs:223-227`） | 不对外，收的是已经核对过的编号 | 决定清单存不存盘（`115`、`135`），会话缺席时等 60 秒还是马上删（`208-220`） | 无关 | **证实：要的是「不会再给别的会话」，不是保密。** 任务 3 必须让它认新格式，否则新终端的清单不存盘，终端一忙就丢 |

### 1.3 计划里没有读完的几处

| 处 | 谁拿得出编号 | 拿出来得到什么 | 另外过了哪道门 | 结论 |
| --- | --- | --- | --- | --- |
| `rapp://<设备>/term:pty:…/<路径>`，`rapp res get`（`rust/net/src/res_addr.rs:16-23`，`rust/service/src/res/fetch.rs:40-61`） | 本机程序 | 那个文件，或以前取过的那份 | IPC 口令。文件在别的设备上时，还要过那台的配对密码和上面的 `ResGet` | 地址不是凭据，只说明要哪一个 |
| 同一种地址，手机和平板（`rust/hub/src/res.rs:166-176`） | app 自己 | 同上 | 地址里的设备要和请求的设备一致，再过那台的配对密码 | 同上 |
| 从外面点一个 `rapp://` 链接 | 网页、终端里打印的字 | 什么都没有 | 没有这个入口 | 各平台的 plist、安卓清单、桌面文件里都没有登记 `rapp` 协议；终端里只认 `http(s)` 和设备报上来的文件（`gui/lib/term/term_select.dart:173-177`、`210-235`） |
| `open term:…`（`rust/service/src/peer.rs:339`，`rust/service/src/term.rs:419-449`） | 别的设备 | 看屏幕、打字 | 配对密码，加上「允许终端」 | 不靠编号 |
| `end_term`、`reply_term`、`rename_term`、`restore_terms`、`forget_terms`，`open_term` 的 `from` 和 `label_from`（`rust/service/src/term.rs:155-198`） | 别的设备 | 结束、送字、改名、恢复、删快照；在它旁边开；把它的标注挪过来 | 同上 | 不靠编号。`restore` 和 `forget` 不写编号就是全部（`rust/term/src/serve.rs:664`、`1079`） |
| 本机的 `term_open`、`term_front`、`term_restore`、`term_send`、`term_read`、`term_find`、`res_add`、`res_ls`、`res_put`（`rust/service/src/ipc.rs:216-269`） | 本机程序 | 对应的动作 | IPC 口令。`res_put` 送到别的设备，还要过那台的门 | 不靠编号 |
| 标注 `watch_labels`、`set_label`、`reset_label`（`rust/service/src/labels.rs:202-250`，`rust/service/src/peer.rs:336-338`） | 别的设备、本机程序 | 改一个会话的标题和备注 | 配对密码或 IPC 口令 | 读的时候总是给整张表（`labels.rs:129-132`），编号不挡任何东西 |
| `emit` 的 `session`（`rust/cli/src/emit.rs:61`，`rust/service/src/ipc.rs:785-798`） | 本机程序，自己报，不核对 | 一条消息挂在那个终端名下 | IPC 口令 | 不靠编号：同一个用户本来就列得出全部编号 |
| 输入历史，本机（`gui/lib/history/draft_store.dart:65-76`，`gui/lib/history/input_recorder.dart:514-521`） | 读得到文件的程序 | 草稿。文件名就是会话编号的 base64 | 文件权限 0600（`gui/lib/data_dir.dart:255-262`）；Windows 和手机靠系统 | 不靠文件名难猜 |
| 输入历史，中心服务（`services/center/src/inputs/mod.rs:205-215`、`298-314`） | 连得上中心服务的人 | 没有按会话取的接口，`since` 给全部 | 见 1.4 | 编号不挡任何东西。记录自己的 `id` 是另外的随机数（`gui/lib/history/record_id.dart`） |
| AI 用量里的 `term`（`rust/service/src/ai_usage/serve.rs:88-94`） | 不收编号，只给出 | 编号 | 配对密码或 IPC 口令 | 无关 |

### 1.4 中心服务：一处小的差别

- **门很低，这是原来就定的。** 它只听 127.0.0.1，不验来人（`services/center/README.md:4`，`services/center/src/entry.rs:194-212`）。连得上的有两种：这台机器上的任何程序，包括别的系统用户的；有中继密钥的访客（`rust/service/src/peer.rs:243`）。
- **它收任何 `session`。** `POST /v1/events` 只要求 `session` 不是空的（`services/center/src/state/event.rs:82-84`），发送方的指纹也是自己写的（`services/center/api/events.md`「Envelope」）。
- **它只列出一部分终端。** `GET /v1/state` 有的是报过程序状态的终端（`rust/service/src/outbox/diff.rs:43-44`）和各个 app 打开着的会话（`services/center/src/state/store.rs:365-366`）；输入历史里还有写过字的会话。一个普通 shell，没人从别处打开过、没写过字，就哪里都没有。

**所以编号能猜以后，多了这一件：** 造一条「在等你」，指向这样一个没列出来的真终端。以前造的假卡片只能指向列出来的终端，或者指向不存在的。

**它换不来什么：**

- 造的人看不到那个终端，也送不进字。点开走的是用户自己那条过了密码的连接（`gui/lib/ui/main_state.dart:1370-1378`）。
- 卡片上没有答复按钮。按钮要设备自己的清单里有这个终端（`gui/lib/phone/reply_model.dart:83-87`）；而有了那份清单，就不看中心服务报的终端了（`gui/lib/phone/home_model.dart:451`，`gui/lib/ui/main_state.dart:2630`）。
- `PUT /v1/seen` 只认已有的行（`services/center/src/state/store.rs:419-424`），猜中没列出来的也没用。

**看法：** 中心服务没有拿编号当凭据，这件事的根子是它不验来人，换不换编号都能造假卡片。建议接受，不挡任务 3。真要堵，就在中心服务这一头验发送方：由 `rapp-service` 转发时带上对方的指纹，中心服务只收和它一致的事件。那是另一件事，不该靠把编号弄得难猜来代替。

### 1.5 文件名、环境变量、命令行

| 处 | 带不带编号 | 谁碰得到 | 结论 |
| --- | --- | --- | --- |
| `pty/<进程号>.sock`，Windows 上是 `pty\<进程号>.port`（`rust/term/src/pty/local_unix.rs:62-68`，`rust/term/src/pty/local_win.rs:118-147`） | 不带 | 连上以后还要 `pty.token`。Windows 上是本机端口，别的用户连得上，过不了口令 | 无关 |
| `saved/<编号>.json` 和写它时的临时文件（`rust/term/src/pty/saved.rs:268-313`） | 带 | 目录 0700，文件 0600；Windows 是私有 ACL | 靠权限。`key_ok`（`97-99`）防的是 `../x` 这种文件名，不是保密；任务 3 放宽时仍要挡住 |
| `launch/<票据>.command`，`ended/<tty>`（`rust/term/src/serve.rs:1138`，`rust/term/src/pty/holder.rs:486-490`） | 文件名不带；恢复时内容里有 `--restore <编号>` | 目录 0700 | 无关 |
| `rapp-term run --restore <编号>`（`rust/term/src/unix_main.rs:144`，`rust/term/src/win_main.rs:143`，`rust/term/src/pty/holder.rs:192-212`） | 带 | 要读得到 `saved/`。编号正活着就当新终端开，抢不走。经 Windows 服务起的，只认机主（`rust/svc-windows/src/favours.rs:127-138`） | 靠权限 |
| `RAPP_TERM`（`rust/term/src/pty/holder.rs:346`、`519-522`） | 带 | 终端里的程序。读它的只有 `emit`、`res`、`term` 三个命令（`rust/cli/src/emit.rs:61`，`rust/cli/src/res.rs:203`，`rust/cli/src/term.rs:511`），都要再过 IPC 口令 | 是自报的身份，不是凭据 |
| `RAPP_TERM_BY`、`--by`（`rust/term/src/by.rs:6`、`36-38`，`rust/term/src/pty/holder.rs:225-227`） | 带开它的那个终端的编号 | 能以这个用户起 `rapp-term run` 的程序 | 同上 |
| `OSC7577_TOKEN`（`rust/term/src/pty/pr.rs:52-61`） | 不带 | 这一个才是秘密：32 个随机字节，自己生成 | 和编号无关，不受影响 |
| `term-log/`、`res-log/`（`rust/service/src/term_cmd.rs:147-176`，`rust/conn/src/res/log.rs:17-27`） | 内容里带 | 目录只给本用户，文件 0600 | 只是记录，没有入口读它来放行 |

系统临时目录里没有带编号的路径。

### 1.6 搜了什么

在 `rust/`、`gui/lib`、`Sources/`、`scripts/` 里搜，另外加了 `services/`（中心服务的代码在那里）。

| 词 | 结果 |
| --- | --- |
| `new_key` | 生成处 `rust/term/src/pty/local.rs:216`；用它的只有 `rust/term/src/pty/holder.rs:223`（拆开以前还有 `ticket()`）。`rust/relay/tests/`、`rust/testkit/tests/` 里的同名词是中继密钥 |
| `RAPP_TERM` | 见 1.5。其余是测试，和 `scripts/package-linux.sh:113` 的一句说明 |
| `term:pty` | 正式代码里只有 `rust/service/src/term_cmd.rs:101` 和 `rust/service/src/res/grants.rs:226` 按它判断格式；`gui/lib/demo/demo_term.dart:38` 是演示数据；其余是注释、测试和样本 |
| `meta.key` | `rust/term/src/pty/holder.rs:346`、`475`、`521`、`629`、`963`，`rust/term/src/pty/mod.rs:309`：环境变量、快照、状态。`gui/lib/history/input_recorder.dart:267-296` 是草稿的键 |
| `Caller` | `rust/term/src/by.rs:21` 的是终端，见 `check_own`。`rust/service/src/forward.rs:53` 的是设备指纹，同名不同物 |
| `key_ok` | `rust/term/src/pty/saved.rs:97`；用在快照的读写删、`--restore`、`rust/service/src/term_cmd.rs:101`。都是查格式 |
| `fn random` | `rust/service/src/res/grants.rs:225` 见 1.2；`rust/net/src/crypto.rs:16-35` 和 `rust/wire/src/key.rs:36` 生成口令、密码、设备编号、密钥，和终端编号无关 |

`Sources/` 里没有一处用到终端编号。

## 2 探查 P6：停下的那一屏里有没有问题或结论（规格 §7.3）

2026-12-09，macOS 27.0.1，装着的 rApp 0.15.159，窗口 120×30。没有编译。

### 结论

1. **屏幕这一头过了。** 到得了的每一种停法，那一屏里都有它问的问题，或者结论的最后一段。
2. **触发这一头有一个洞：opencode 停下时从来不报 `done` 和 `error`，报的是 `idle`。** 照 §5.3 现在的写法（只在 `blocked`、`done`、`error` 记），opencode 的回答和出错一条都记不到。要改 §5.3。
3. **用户刚说的话不一定在屏上。** 回答超过一屏时，claude 和 opencode 的屏上都没有了；codex 把它钉在第 1 行，还在。

### 2.1 怎么做的

- `rapp term open --name p6-… -- <程序>`，`send` 一句，`wait --after <状态号>`，返回以后在 0、300、1000 毫秒各 `read --json` 一次。0 毫秒从 `wait` 返回算起，不是从状态变化算起。每格 1 次。
- 启动参数只管这一次，不改各家的设置：

| 程序 | 怎么启动 |
| --- | --- |
| claude 2.1.339 | `--model haiku --permission-mode manual` |
| codex 0.172.0 | `-a on-request -s read-only -m gpt-6-luna`，目录信任和思考力度用 `-c` 给。「断网」和「模型不能用」两行没带 `-m`，用的是用户设置里的模型 |
| opencode 2.4.5 | `--standalone`；4 个 XDG 目录指到草稿目录，在那里把 `shell`、`edit` 设成 `ask` |

- 断网是带 `HTTPS_PROXY=http://127.0.0.1:9` 启动，再发一句。
- **opencode 有一部分用的是假模型。** 免费模型 Big Pickle 答了 1 次，第 2 次就到了当天的上限。长回答、确认框和接口出错，换成本机一个照着接口回话的小程序。界面是真的 opencode，话是假的。

### 2.2 结果

「一样」指 300 毫秒和 1000 毫秒的文字一样不一样。

| 程序 | 停法 | 报的状态 | 屏上的问题或结论 | 一样 | 用户刚说的话 |
| --- | --- | --- | --- | --- | --- |
| claude | 确认 `touch x` | `blocked` | 有：命令、`Do you want to proceed?`、4 个选项 | 不一样：`⏺` 在闪 | 在 |
| claude | 短回答 | `done` | 有 | 一样 | 在 |
| claude | 长回答（60 行） | `done` | 有最后一段 | 一样 | **不在** |
| claude | 断网 | `error`，约 3 分钟以后 | 有：`API Error: Connection refused …` | 一样 | 在 |
| codex | 确认 `touch x` | `blocked` | 有：命令、理由、3 个选项 | 一样 | 在 |
| codex | 短回答 | `done` | 有 | 一样 | 在 |
| codex | 长回答（60 行） | `done` | 有最后一段 | 一样 | 在，钉在第 1 行 |
| codex | 断网 | **一直 `working`**，看了 7 分钟 | 没有停，不算一格。屏上是 `Reconnecting... waiting for network` | － | 在 |
| codex | 模型不能用（用户设置里的那个，3 次） | `error` | 有：`The '…' model is not supported …` | 一样 | 在 |
| opencode | 确认 `touch x`（假模型） | `blocked` | 有：`Permission required`、命令、3 个按钮 | 不一样：转圈 | 在 |
| opencode | 短回答（Big Pickle 1 次，假模型 1 次） | **`idle`** | 有 | 一样 | 在 |
| opencode | 长回答（60 行，假模型） | **`idle`** | 有最后一段 | 一样 | **不在** |
| opencode | 断网 | **`idle`**，约 1 分半以后 | 有：`Error: ECONNREFUSED: Unable to connect. …` | 一样 | 在 |
| opencode | 接口回 400（假模型） | **`idle`** | 有：`Error: mock refused this request` | 一样 | 在 |
| opencode | 免费次数用完（Big Pickle） | **`idle`** | 有：`Free limit reached` 弹框 | 一样 | 不在：弹框出来以后，底下的汉字都成了空白 |

- 报不出 `error` 的：opencode 全部情形；codex 断网（这次看到的 7 分钟里）。按计划不算不过。
- 两处「不一样」只差一个动画字符，问题本身 0 毫秒就在。claude 的确认框里还有一个一直走的秒数。所以「等安静 300 毫秒」在确认框上可能等不到，要靠「最多 1 秒」那个上限，不能去掉。
- 拒绝确认以后（Esc），claude、codex、opencode 都报 `idle`。`touch x` 都没有执行。

### 2.3 顺带看到的

- **opencode 弹框时报的是 `idle`，`rapp term send` 照送。** 免费次数用完的弹框开着时，脚本送了下一句，回车按在了 `subscribe` 上，打开了 opencode 的登录页（等人在网页上确认）。脚本没有再按键，没有登录，看到以后结束了那个终端。`send` 挡得住 `blocked`，挡不住这一种。
- claude 第一次进一个目录要问信不信任。答了「信任」，`~/.claude.json` 里会多一条草稿目录 `p6/claude` 的记录。codex 的 `config.toml` 前后一致。

## 3 探查 P7：「`ECHO` 关而且 `ICANON` 开」判得准不准（规格 §7.3）

### 结论

1. **不该判成密码的，一格都没判错。** 这里只说 termios 这一条；加上看文字的规则以后会多判一些，见 3.3。
2. **本机的密码提示都判对了。**
3. **没过：ssh 那一头的密码提示全漏，自己打星号的也漏。** 这两种在本机这一侧是 `ECHO` 关、`ICANON` 也关，和普通的 shell 提示符一模一样。这两种看的都是替身。
4. **计划里建议的补法不够。** 它漏掉 `[sudo] password for bruce: `，这是 Linux 上 sudo 的字样。3.3 有一条更准的。

### 3.1 怎么做的

- `scripts/probe-session-history/termios.py` 开一个 pty，每 100 毫秒从主端看一次。
- 同样的命令又在一个 rApp 终端里各跑 1 次：用 `stty -a -f` 看里面那个 tty，用 `rapp term read --json` 取光标那一行和光标的位置。两边都看过的，结果一致。
- 没有在任何密码提示下输入过东西，看完就按 Ctrl-C。
- **「ssh 那一头」是替身。** `ssh -o BatchMode=yes 127.0.0.1 true` 没有现成的钥匙能登录，所以用 `script -q /dev/null <命令>`：它和 ssh 一样，把外面的 tty 设成原样透传，命令跑在里面另一个 pty 上。

### 3.2 计划里的表

| 应该判成密码 | `ECHO` / `ICANON` | 判成密码 | 光标那一行 |
| --- | --- | --- | --- |
| macOS `sudo -v` | 关 / 开 | 是 | `Password:` |
| Linux `sudo -v` | 没试：手边没有不用登录就能用的 Linux | － | － |
| `pwfeedback` 的 sudo | 没试真的：要改 `sudoers` | － | － |
| 　替身：关掉两项、自己打星号的小程序 | 关 / 关 | **否，漏** | `Password:****` |
| `ssh` 问登录密码 | 关 / 开 | 是 | `(bruce@127.0.0.1) Password:`；只用 password 方式时 `bruce@127.0.0.1's password: ` |
| `ssh-keygen -y` | 关 / 开 | 是 | `Enter passphrase for "k": ` |
| zsh `read -s`、bash `read -s` | 关 / 开 | 是 | 空的 |
| Python `getpass` | 关 / 开 | 是 | `Password: ` |
| **ssh 到另一台以后 `sudo`** | 没试真的：本机登不进，别的机器不登 | － | － |
| 　替身：`script` 里 `sudo -v` | 关 / 关 | **否，漏** | `Password:` |

| 不该判成密码 | `ECHO` / `ICANON` | 判成密码 | 光标前面的字 |
| --- | --- | --- | --- |
| zsh 提示符 | 关 / 关 | 否 | `➜  p7 ` |
| bash 提示符 | 关 / 关 | 否 | `bash-3.2$ ` |
| fish 提示符 | 没试：没装 | － | － |
| `cat` | 开 / 开 | 否 | 空的 |
| claude、codex、opencode 的输入框 | 关 / 关 | 否 | `❯`、`›`、`┃` |
| `vim`、`less` | 关 / 关 | 否 | 空的；`/etc/services` |
| ssh 到另一台以后的提示符 | 没试真的，原因同上 | － | － |
| 　替身：`script` 里的 zsh、bash | 关 / 关 | 否 | `主机名% `、`bash-3.2$ ` |

另外看过的本机提示，都是关 / 开，都判对：`curl -u`（`Enter host password for user 'bruce':`）、`git` 走 http（`Password for 'http://bruce@127.0.0.1:47613': `）、`openssl enc`（`enter aes-256-cbc encryption password:`）、`openssl genrsa`（`Enter pass phrase:`）、`zip -e`（`Enter password: `）。

### 3.3 加一条看文字的规则

三种写法，用同一批观察来判。每一种都和上面的 termios 规则合用，有一条成立就算在输密码。

- **甲（计划里的）：** 光标那一行以 password、passphrase、密码、口令、PIN 加冒号结尾。
- **乙：** 光标前面的字，去掉末尾的空格和星号以后，以冒号结尾，而且含有甲的词或 pass phrase。
- **丙：** `ECHO` 和 `ICANON` 都关，而且光标前面的字，去掉末尾的空格和星号以后，以 `:` 或 `：` 结尾，冒号前面至少 2 个字符。**不看词。**

termios 规则漏掉的这些：

| 光标那一行 | 来源 | 甲 | 乙 | 丙 |
| --- | --- | --- | --- | --- |
| `Password:` | 替身里真的 sudo | 是 | 是 | 是 |
| `(bruce@127.0.0.1) Password:` | 替身里真的 ssh | 是 | 是 | 是 |
| `[sudo] password for bruce: ` | 替身，字样用 `sudo -p` 给的 | **漏** | 是 | 是 |
| `Password for bruce:` | 同上 | **漏** | 是 | 是 |
| `Enter PIN: ` | 同上 | 是 | 是 | 是 |
| `Enter passphrase for "k": ` | 替身里真的 ssh-keygen | **漏** | 是 | 是 |
| 同上，路径长，折成 2 行，光标那一行只剩 `…/k": ` | 同上 | **漏** | **漏** | 是 |
| `Enter pass phrase:` | 替身里真的 openssl | **漏** | 是 | 是 |
| `Password:****`、`[sudo] password for bruce: ****` | 打星号的替身 | **漏** | 是 | 是 |
| `[sudo] bruce 的密码：` | 字样用 `sudo -p` 给的，没见过真的 | 是 | 是 | 是 |
| `[sudo] bruce のパスワード: `，德、法、俄语各 1 条 | 同上 | **漏** | **漏** | 是 |
| `Token: ` | 替身里 `read -s -p` | **漏** | **漏** | 是 |
| 空的 | 替身里 `read -s` | **漏** | **漏** | **漏** |

不该判成密码的：

| 情形 | 甲 | 乙 | 丙 |
| --- | --- | --- | --- |
| 3.2 右边那张表里看过的每一格 | 否 | 否 | 否 |
| `man ls`，光标那一行是 `:` | 否 | 否 | 否 |
| `vim` 里光标停在 `password:` 这一行（行首、行尾） | **误判** | 否 | 否 |
| `vim` 插入模式，光标在 `password:` 后面 | **误判** | **误判** | **误判** |
| `vim` 插入模式，光标在 `hi http:` 后面 | 否 | 否 | **误判** |
| zsh、bash 的命令行敲了 `echo http:`，没按回车，光标在冒号后面 | 否 | 否 | **误判** |
| 　替身：`script` 里的 zsh，同样敲 `echo http:` | 否 | 否 | **误判** |
| claude、codex、opencode 的输入框里已经有草稿 `reset the password:` | **误判** | **误判** | **误判** |

zsh、bash、`vim` 这几行都看了当时的标志位，是关 / 关。claude、codex、opencode 的草稿那一行没有单独看标志位，用的是同一个程序空输入框的（关 / 关）。

**建议用丙。** 判漏了，密码会进文件；判多了，只是少记一条输入。丙漏得最少，不用维护各种语言的词，折行也不怕。

丙仍然漏：

1. ssh 那一头没有提示字的 `read -s`（上表最后一行，替身里看到）。
2. 下面几种没有试，是从规则推出来的：提示不以冒号结尾；全屏程序自己画的密码框；打的不是星号；提示还没出来就先送了密码；命令和密码写在同一段 `Text` 里一起送。

丙会多判。凡是光标正好停在冒号后面，这时再送的一段就不记：

1. 看到的：zsh、bash 的命令行；`vim` 插入模式；claude、codex、opencode 输入框里的草稿。光标前面没有字，或者不以冒号结尾，就不会。
2. 推出来的：ssh 那一头问 `Username:` 之类，答的字不记；一段 `Text` 分几块写，前一块正好断在冒号后面，而且已经显示出来，整段不记。

### 3.4 还要用户或另一台机器才能看的

| 看什么 | 缺什么 |
| --- | --- |
| 真的 ssh 到另一台，在那边的提示符和 `sudo` | 一台能登录的机器，用户同意登录 |
| Linux 的 `sudo -v` | 一台 Linux |
| 开了 `pwfeedback` 的 sudo | 一台可以改 `sudoers`、或者已经开着它的机器 |
| fish 的提示符 | 一台装了 fish 的机器 |

都只看提示，不用输密码。
