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
