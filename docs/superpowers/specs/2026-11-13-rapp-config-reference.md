# rapp：配置规范总览（给 agent 自动改配置用）

日期：2026-11-13。状态：**现行**（用户 2026-11-13：「系统中所有类似个性化配置的地方，都作成文档规格现行，为 agent 自动做而友好。」）

这份是 rapp 所有可配置处的**唯一清单**：文件、环境变量、命令行参数。每一处写明：在哪、谁读、字段和取值、谁来改、改完怎么生效、有没有机密。agent 要改 rapp 的任何配置，先查这里；查不到的就是不该改的。

- 每个字段的来历以代码为准，表里给了代码位置。代码改了字段，**同一个提交里**改这份文档（§9）。
- 某一类配置有自己的编写规范时，这里只给入口，细则看那份：app 配置 → 《app 配置编写规范》（`2026-11-13-rapp-app-profile-authoring.md`）。

## 0. agent 改配置的通用规则

1. **先分清能不能改。** 每个文件标了「谁来改」：
   - **GUI**：优先让用户在 GUI 里改；agent 要改，就用 GUI 背后的同一条路（IPC 或 hub 命令），不直接写文件。
   - **手改**：agent 可以直接改文件，按 §0.3 的步骤。
   - **程序自管**：程序自己写的状态，**不要改**，只能读来排查问题。
2. **机密字段不打印、不编、不外传。** 标了「机密」的字段（口令、密钥、token、哈希），agent 读文件时不把值写进输出、日志、提交、对话；要新值时让程序生成，或者让用户自己填。这类字段的取值规则照写在表里，值不写。
3. **手改文件的步骤：**
   1. 先停掉读写这个文件的程序（表里的「谁读」），否则它下次保存会盖掉你的改动；
   2. 先备份成 `<文件>.bak`；
   3. 只改要改的字段，其余原样保留（未知字段也保留）；
   4. 用 `python3 -m json.tool <文件> >/dev/null` 确认 JSON 能解析；
   5. 权限保持 `0600`（`chmod 600`）；Windows 上没有权限位，在 `local\` 里改的文件跟着目录的访问列表走，不用管；
   6. 再启动那个程序，看日志里没有报错。
4. **数据根目录**（下称 `$ROOT`，规格《数据目录》）：所有 rapp 数据都在这一个目录下。找法按顺序：环境变量 `RAPP_HOME` → 指针文件 `<旧配置目录>/data-root`（一行绝对路径）→ `~/rapp`（Windows `%USERPROFILE%\rapp`）。代码：`rust/net/src/config.rs:23-38`、`gui/lib/paths.dart:50-56`、`Sources/RappCore/DataPaths.swift:3-9`。
   - **旧配置目录**：macOS `~/Library/Application Support/rapp`，Linux `$XDG_CONFIG_HOME/rapp`（默认 `~/.config/rapp`），Windows `%APPDATA%\rapp`（`rust/net/src/config.rs:50-63`）。现在只用来放 `data-root` 指针，和作搬家的来源（只复制，旧文件原样留着）。
   - **目录树**：

     ```
     $ROOT/
       README.md
       shared/            所有设备共用：apps.json  workspace.json  state_rules/*.json（“我的”状态规则包）
       devices/<id>/      每台设备一份，只由这台设备写：device.json  gui.json  inputs/<日期>.jsonl（写作面板发出去的话，《输入记录》§4、§5.1）  term-log/<日期>.jsonl（`rapp term` 的留痕，不同步，§3）  res-log/<日期>.jsonl（会话资源的留痕，只在本机；路径进这里、不进运行日志）
       agent/             用户和 agent 的内容，rapp 不动，也不同步
       clipboard/         钉住的文字条目，一条一个 .md
       files/             二进制，rapp 不同步：transfers/（收发的文件）  clipboard/（钉住的图片和文件）  from/<设备id>/（`rapp res get` 取来的，按对方的路径放；别的设备 `rapp res put` 送来的在 <发送方编号>/<年月日>/；没取完的是 .rapp-part；rapp 不清理）
       local/             本机私有，不同步，0700：service.json  hosts.json  shares.json  maps.json  ipc.token  ports.json（macOS）  update.json  llm.json  drafts/（没发出去的草稿，《输入记录》§5.2）  ……（§3）
     ```
   - **不再用 git**（《中心服务同步》`2026-12-02-rapp-center-sync-design.md` §7.8）：rapp 不建仓库、不提交、不推拉，新数据目录不写 `.gitignore`；已有的 `.git`、`.gitignore` 原样留着，rapp 不碰。设备之间的同步走中心服务（同步清单见那份规格 §5）；`agent/`、`files/` 不由 rapp 同步。下文零星的「进 git / 不进 git」只剩历史意义。
   - **机密只在 `local/`**。rapp 自己不往 `shared/`、`devices/`、`agent/`、`clipboard/` 里写口令、key、secret、token；agent 往这些目录写东西时也一样。例外是用户自己的话：`devices/<id>/inputs/` 里是写作面板发出去的原话，rapp 保证不了里面没有密钥，可能含私事，和钉住的剪贴板同样对待（《输入记录》§8）。
   - 路径函数：Rust `local`/`shared`/`device`/`files`（`rust/net/src/config.rs:79-93`），Dart `DataDir`（`gui/lib/paths.dart:60-72`）。
   - 文件先写临时文件再改名；机密文件权限 `0600`。Windows 上的“私有”（`local\`、日志目录、机密文件）是关掉继承、只给本人、SYSTEM 和 Administrators（`rust/net/src/private.rs`，Windows 设计 §13.2）；Windows 上各样东西放在哪见 Windows 设计 §13.1。
5. **试验用临时目录。** 在自己机器上验证配置时，设 `RAPP_HOME=<临时目录>`（它优先于指针，所有数据都落在那里），不碰用户真实的 `~/rapp` 和旧配置目录。设了 `RAPP_HOME` 后日志在 `$RAPP_HOME/local/logs`，不用另设。

## 1. 一览

| 文件 / 设置 | 在哪一侧 | 谁来改 | 机密 | 细则 |
|---|---|---|---|---|
| `$ROOT/local/service.json` | A（B 上的 hub 也读其中 relay/key） | GUI + 手改（部分字段） | 有 | §2.1 |
| `$ROOT/local/hosts.json` | B | GUI（经 hub） | 有 | §2.2 |
| `$ROOT/shared/workspace.json` | B | GUI，可手改 | 无 | §2.3 |
| `$ROOT/devices/<id>/gui.json` | B | GUI，可手改 | 无 | §2.4 |
| `$ROOT/shared/apps.json` | B | GUI，可手改 | 无 | §2.5 |
| `$ROOT/shared/state_rules/*.json` | B | 用户或 agent 手放 | 无 | §2.5 |
| `$ROOT/local/term.json` | A | GUI 经 IPC 改开关，可手改 | 无 | §2.10 |
| `$ROOT/local/shares.json` | A（分享方） | `rapp share` / `rapp unshare`（经 IPC），可手改 | 无 | §2.11 |
| `$ROOT/local/services.json` | A | `rapp center on\|off`（经 IPC），可手改 | 无 | §2.12 |
| `$ROOT/local/state.json` | B（GUI） | GUI 设置里的「中心服务」，可手改 | 无（手填的地址可能是内网地址） | §2.15 |
| `$ROOT/local/state-sinks.json` | A | 程序自管（rapp-service 写） | 无 | §2.13 |
| `$ROOT/local/center/state.json` | A（开了中心服务的设备） | 程序自管（rapp-center 写） | 有（命令和路径） | §2.14 |
| `$ROOT/devices/<id>/device.json` | A / B | 程序自管（rapp-service 写，没有机密） | 无 | §2.6 |
| `<旧配置目录>/data-root` | A / B | GUI「更改位置…」写，可手改 | 无 | §2.7 |
| `$ROOT/clipboard/`、`$ROOT/files/clipboard/` | B | GUI 写，可手删 | 无（用户钉住的内容可能含私事） | §2.8 |
| `$ROOT/agent/` | — | 用户和 agent，rapp 不动 | 不放机密 | §2.9 |
| 程序自管的状态（`$ROOT/local/` 等） | A / B | 程序自管 | 部分有 | §3 |
| macOS 开机自启 | A | 安装包 / GUI | 无 | §4 |
| 新 relay（Docker） | relay | 运维手改 `config.json` 或环境变量 | 有（数据卷里的密钥） | §5.1 |
| 旧 relay（VPS，迁移结束后删除） | relay | 运维手改 | 有 | §5.2 |
| 环境变量 | 各侧 | 启动方 | 部分有 | §6 |
| 命令行参数 | 各程序 | 启动方 | 部分有 | §7 |
| 打包发布 | 构建机 | 发布脚本 | 有（签名身份） | §8 |

## 2. 用户可以改的配置

### 2.1 `$ROOT/local/service.json`（A 的主配置）

谁读：`rapp-service`，启动时读一次（`rust/service/src/config.rs:44`）；B 上的 `rapp-hub` 读其中的 `relay` 和 `key`（`rust/hub/src/lib.rs:72`）。第一次启动时自动补齐 `id`、`secret`、`password`、`name`。机密只在 `local/`，权限 `0600`，不进 git。旧版的 `service.json` 在旧配置目录里，第一次启动时复制过来（旧的留着）。

| 字段 | 类型 | 没写时 | 取值 | 谁改 | 机密 |
|---|---|---|---|---|---|
| `relay` | 字符串 | 不用中继 | 中继地址 `主机:端口`（端口一般 22026） | GUI（IPC `set_relay`） | |
| `key` | 字符串 | 无 | 和中继的 `--key` 一致 | GUI（IPC `set_relay`） | **机密** |
| `id` | 字符串 | 随机 9 位数字 | 9 位数字；改了就是另一台设备 | 不改 | |
| `secret` | 字符串 | 随机 32 位十六进制 | 设备在中继上的身份凭据 | 不改 | **机密** |
| `name` | 字符串 | 本机主机名 | 给人看的设备名 | 手改 | |
| `password` | 字符串 | 随机 | 连这台 A 用的口令（明文存放，GUI 要显示，规格 D8） | GUI（IPC `set_password`） | **机密** |
| `port` | 整数 | 22028（UDP） | 1–65535；0 = 系统分。macOS 上被占（这台 Mac 上别的账户的 rApp 在用）会和 `ipc_port` 成对往后挪 2、4…30，实际值见 `local/ports.json`（§3） | 手改 | |
| `ipc_port` | 整数 | 22029（TCP，只听 127.0.0.1） | 1–65535；改了 GUI 要能找到它。macOS 上被占会和 `port` 成对顺移，实际值见 `local/ports.json` | 手改 | |
| `update_url` | 字符串 | 内置的 `latest.json` 地址 | 只收 `https://`；**Windows 上不读此字段**（改读注册表覆盖值：系统服务方式 `HKLM\Software\rapp\UpdateUrl`，仅 SYSTEM 和管理员可写；用户方式 `HKCU\Software\rapp\UpdateUrl`） | 手改（macOS/Linux）；Windows 改注册表 | |
| `auto_lock` | 布尔 | `true` | 远程 App / 桌面全部关闭 10 秒后自动锁定 A | 仅本机 GUI（IPC `set_auto_lock`；B 不能改） | |
| `auto_update` | 布尔 | `true` | 没人用时自己装新版；Windows 系统服务方式下也管**登录前自动升级**（`rapp-svc` 登录前只读这一个布尔值，文件上限 64 KiB，读不到按 `true`） | GUI（IPC `set_update`） | |
| `check_updates` | 布尔 | `true` | 定时检查更新 | GUI（IPC `set_update`） | |
| `forward_log` | 字符串 | 合并 | 端口分享的访问记录怎么写（`rust/service/src/config.rs:41-43`）：`each` 每条转发连接各记一行 `forward_open` 和 `forward`；其他值（默认 `summary`）按「来访设备 + 端口」合并，第一条立刻记，其余每 10 分钟一行 `forward_sum`。事件见可观测性规格 §4.1 | 手改 | |

生效：手改后要重启 `rapp-service`。macOS：`launchctl kickstart -k gui/$(id -u)/com.rapp.service`（这会断开正在连着的会话，先问用户）。

### 2.2 `$ROOT/local/hosts.json`（B 存下的 A 列表）

谁读写：`rapp-hub`（`rust/hub/src/hosts.rs:24`），GUI 通过 hub 的 `add_host`、`remove_host` 改（`rust/hub/src/lib.rs:174-203`）。

格式：数组，每项 `{"id": 字符串, "name": 字符串, "password": 字符串, "lan": [字符串]}`。`lan` 是 A 的局域网地址 `ip:端口`，没有时是 `[]`。没有中继时，在 GUI 里用 `id@ip` 的形式添加 A，hub 会把地址记进 `lan`。

| 字段 | 机密 |
|---|---|
| `password` | **机密**（明文，规格 D8） |

agent 规则：**不直接改这个文件**。加、删设备走 GUI 的设备页或 hub 的 `add_host` / `remove_host`；口令由用户自己填。

### 2.3 `$ROOT/shared/workspace.json`（常用和项目）

谁读写：GUI，启动时读（`gui/lib/ui/workspace_store.dart:107`），每次改动都写（`:125`）。在 `shared/` 里，各设备共用，进 git。读不出来时改名为 `workspace.json.bad`，从空白开始，提示「项目和常用没有读到，已从空白开始」。

```json
{
  "version": 1,
  "favorites": [{"device": "123456789", "bundle": "com.apple.Terminal", "name": "终端"}],
  "projects": [{"id": "p1", "name": "rapp", "members": [
    {"device": "123456789", "bundle": "com.apple.Terminal", "name": "终端", "task": "跑测试"}], "pinned": false}]
}
```

| 字段 | 含义 |
|---|---|
| `device` | A 的设备 id（9 位数字，同 `service.json` 的 `id`） |
| `bundle` | app 标识（macOS bundle id / Windows exe / Omarchy class） |
| `name` | 存下时 app 的显示名 |
| `task` | 用户自己写的备注（界面上叫「备注」，键仍是 `task`），可以空 |
| `pinned` | 项目是否固定，固定的排在前面（项目页、全景、分组）；可省略，缺了当 `false`。旧版 rapp 重写 `workspace.json` 时会丢掉这个字段（固定的项目变回不固定） |

生效：先退出 GUI 再手改，改完重新打开。没有机密。旧位置是旧 GUI 配置目录，会被复制过来。

### 2.4 `$ROOT/devices/<id>/gui.json`（界面偏好）

谁读写：GUI（`gui/lib/ui/prefs.dart:14,33`）。每台设备一份，`<id>` 是这台的设备 id（`local/service.json` 的 `id`）；还不知道 id 时不保存改动（`gui/lib/ui/main_state.dart:1101`），启动时从 `local/gui.json` 读（有的话，`gui/lib/main.dart:64`）。

| 字段 | 取值 | 没写时 |
|---|---|---|
| `theme` | `matrix`、`westworld`、`avatar`（其他值按 `matrix`） | `matrix` |
| `start_fullscreen` | 布尔：启动时全屏沉浸 | `true` |
| `auto_save_traffic` | 布尔：网络差时自动省流量（设置面板的开关）。`false` 时 A 始终用用户选的档位，不自动降 | `true` |
| `first` | `device`、`project`（其他值按 `device`）：设备在前还是项目在前，决定左侧面板标签、全景两排和启动时会话列表分组的顺序；改它不改当前的分组。侧面板下拉「设备在前 / 项目在前」 | `device` |
| `term_open`（程序里叫 `termOpen`） | 对象：`{"<被控端设备 id>": "text" \| "pixels"}`。点设备面板里“终端”那一项时怎么打开：`text`（界面上叫「文本」）开最近有动静的文本终端，`pixels`（「画面」）开被控端终端 app 的画面会话。每台被控端各记一个；别的值载入时丢掉（`gui/lib/ui/prefs.dart`） | `{}`（每台都是 `text`） |
| `term_app`（程序里叫 `termApp`） | 对象：`{"<被控端设备 id>": "<终端 app 名>"}`。在这台被控端上新开文本终端时用哪个终端 app；值不是字符串的载入时丢掉。记的 app 不在该设备的启动器列表里时，用列表里的第一个（《终端入口整理》§2.3） | `{}`（每台用列表里第一个） |
| `input_history`（程序里叫 `inputHistory`） | 布尔：输入记录总开关。`false` 时写作面板发出去的话不再写进 `devices/<id>/inputs/`；草稿照样在本机保存（《输入记录》§8） | `true` |

生效：退出 GUI 再改，重新打开生效；`auto_save_traffic` 在设置面板里改，马上告诉已开的会话。没有机密。

### 2.5 `$ROOT/shared/apps.json`（我的 app 配置）

格式和取值见《app 配置设计》§2，怎么写见《app 配置编写规范》。内置的一份在 `gui/assets/app_profiles.json`（随 GUI 发布，只在仓库里改；启动时由 `gui/lib/main.dart:82` 读出来）。没有机密。

`stateRules`（没写或 `null` = 自动按 `ids` 挑包；`"off"` = 不用规则；其他字符串 = 指定的包名）：改了马上重发给已开的 app 会话，不用重连；终端和桌面会话从不发。规则包有两层：内置的在 `gui/assets/state_rules.json`（只在仓库里改），“我的”在 `<数据目录>/shared/state_rules/*.json`（`$ROOT/shared/` 下，进 git，没有机密，一个文件一包，手放）。同名时 `rev` 大的赢，一样大算“我的”；支持 `extends` 和补丁；读不了的文件被跳过，在配置页数着。规则的写法见《状态规则》`2026-11-25-rapp-app-state-rules-design.md`。

`focusPane`（布尔，没写时 `true`）：`false` 时这个 app 选了「智能」预设也不按焦点分区，整窗保持彩色（配置页开关「智能时按焦点分区」；见《智能预设与焦点面板》）。

其中 `recordInput`（布尔，没写时 `true`）管输入记录：`false` 时，发给这个 app 的话不进 `devices/<id>/inputs/`，草稿照样在本机保存和恢复。密码管理器、网银这类 app 可以设成 `false`。取值见《app 配置设计》§2，规则见《输入记录》§8。

`composerAt`（没写时底部居中、离底 8）是 app 窗口上写作面板的位置，`{"x": 0.5, "bottom": 8}` 这样的形状（和 `input` 一样）：用户拖动面板、松手时写一次；双击拖柄或设置页「回到默认」删掉。见《浮动写作面板》（`2026-11-15-rapp-floating-composer-design.md`）。

谁读写：GUI，启动时读一次（`AppProfileStore.load`，`gui/lib/ui/app_profile_store.dart:57`），每次改动都写（`同文件:194`，临时文件 + 改名）。读不出来时改名为 `apps.json.bad`，从空白开始，提示「app 配置没有读到，已从空白开始」。GUI 里改它的入口：标签右键、串流菜单、设备页 ⋯、本机页「app 配置」。

生效：在 GUI 里改，马上对已开的会话生效（窗口规则、输入区、发送后）；画面（串流档位）只对新开的会话生效，已开的会话保持自己的选择（R10）。手改文件要退出 GUI 再改、重新打开才生效（同 §2.3）。

### 2.6 `$ROOT/devices/<id>/device.json`（这台设备是什么）

程序自管，**不要改**，只读。rapp-service 写（`rust/service/src/data.rs:373-383`），内容 `{"id","name","os","version"}`，给别的设备和 agent 看这台是什么。没有口令和地址，没有机密。内容没变就不重写。

### 2.7 `<旧配置目录>/data-root`（数据根目录指针）

一行绝对路径，指向 `$ROOT`。GUI 设置页「数据目录」的「更改位置…」写它（`gui/lib/data_relocate.dart:37-64`），「改回默认」删它；读它的代码见 §0.4。手改也行：只写一行绝对路径（不是绝对路径就当没有）。`RAPP_HOME` 设了就优先于它。改完要重启 `rapp-service`（先问用户）。它必须在 `$ROOT` 外面，所以放在旧配置目录里。没有机密。

### 2.8 `$ROOT/clipboard/` 和 `$ROOT/files/clipboard/`（钉住的剪贴板）

只有用户在 GUI 里「钉住」的条目才写盘，没钉住的只在内存里。文字：`clipboard/<时间>-<短标题>.md`，一条一个；图片和文件：`files/clipboard/`。GUI 启动时读回来（`gui/lib/ui/pin_files.dart:37`），取消钉住就删这条的文件（`:77`）。agent 手删文件 = 取消钉住，下次 GUI 启动时生效。不要往里写机密，不要把内容或标题抄进日志。

### 2.9 `$ROOT/agent/`（agent 的上下文）

用户和 agent 的目录，进 git，rapp 只建目录和 `agent/README.md`（指向这份文档），里面的内容不动。agent 可以在这里放自己的笔记和上下文，但不放机密。

### 2.10 `$ROOT/local/term.json`（终端会话）

谁读写：`rapp-service` 和它拉起的 `rapp-term serve`；`rapp-term run` 启动时读（`rust/term/src/config.rs`）。权限 `0600`（`rapp_net::config::write_json`），不进 git，没有机密。

| 字段 | 类型 | 没写时 | 取值 | 谁改 |
|---|---|---|---|---|
| `allow` | 布尔 | `true` | `false` 时不起 `rapp-term`，所有终端请求回 `terminal sessions are off` | GUI（IPC `set_term`；开关只能经本机 IPC 改，不是设备请求） |
| `programStatus` | 布尔 | `true` | `false` 时 `rapp-term run` 不答 OSC 7501 探测、不解析程序状态，伪终端两个方向的字节和以前逐字节相同 | 手改（《程序状态规格》§5.9） |
| `programResume` | 布尔 | `true` | `false` 时 `rapp-term run` 不给程序发 `OSC7577_TOKEN`（外面带进来的也去掉），不收 OSC 7577 的恢复命令；快照里没有 `resume`，以前存下的也不用。Windows 上还不起作用 | 手改（`2026-12-08-rapp-osc-7501-7577-design.md` §6.10） |
| `shellHook` | 布尔 | `true` | `false` 时 `rapp-term run` 起 shell 不装钩子 | 手改（`2026-11-26-rapp-term-restore-design.md` §4.2） |
| `history` | 布尔 | `true` | `false` 时终端不记时间线（你说过的话、程序每次停下的那一屏），也不记起因；编号、门牌和怎么结束的照旧。开着的终端每秒看一次，文件坏了就保持原来的；开终端时文件就是坏的，先不记，改好再记。Windows 上还不起作用 | GUI（IPC `set_term`；`2026-12-08-rapp-session-history-design.md` §5.7） |
| `apps` | 字符串数组 | 没排过 | 终端 app 的先后，排在最前又装着的那个用来新开终端；不是文字的项跳过 | GUI（IPC 或设备请求 `set_term_apps`；`2026-12-08-rapp-term-app-order-design.md`） |

`programStatus`、`programResume`、`shellHook` 只在 `rapp-term run` 启动时读一次，之后改文件对已开的会话不生效，要重开会话；文件坏了（读不出、不是这个格式）时 `run` 按默认 `true` 算（服务那一头对终端请求的处理仍照下面写的）。老版本留下的 `tmux` 和 `targets` 读的时候忽略，不报错（2026-11-16 起，见《终端入口整理》§6）。文件不存在就是默认值（允许）。生效：除了上面三个，每次用时现读，不用重启。坏了的文件（读不出、不是这个格式、超出上面的限制）rapp 不改，所有终端会话请求都回 `term.json is invalid`；改好就恢复。

agent 规则：要关终端会话让用户在 GUI 里关。

### 2.11 `$ROOT/local/shares.json`（分享的端口）

谁读写：`rapp-service`。启动时读一次（`rust/service/src/shares.rs:65`，`rust/service/src/lib.rs:121-124`）；IPC 的 `share`、`unshare`（命令行 `rapp share`、`rapp unshare`）在内存里改完，整份写回（`rapp_net::config::write_json`：0600，先写临时文件再改名，`rust/service/src/shares.rs:161`）。不进 git。没有机密：`allow` 里是对方的设备指纹，不是 key。规格：《端口分享设计》§6、§14.1。

（实现注，2026-11-16）`shares.json` 也可能是别的设备写进来的：持同一把 key 的设备发来设备请求 `share`、`unshare`（面板里"替另一台设备开关端口"），本机服务照本机 IPC 同一段代码（`rust/service/src/sharing.rs`）改表、整份写回，写法和上面一样。区别：对方给的 `allow` 只收 64 位十六进制的完整指纹（名字或前缀回 `bad allow`），不能改 `raw`。旧的 `rapp share --allow` 收名字、存指纹这一点不变。每次改表记一行 `share` 或 `unshare`，用 `by` 区分是本机（`local`）还是哪台设备（指纹前 8 位）（《可观测性》§事件表）。

格式：数组，按端口排好，每项一个分享的端口。没有这个文件就是什么都不分享。

```json
[{"port": 22}, {"port": 11434, "note": "模型", "allow": ["<64 位十六进制的设备指纹>"]}]
```

| 字段 | 类型 | 没写时 | 取值 |
|---|---|---|---|
| `port` | 整数 | 必填 | 1–65535；一个端口只有一项。分享的是这台设备自己的 `127.0.0.1:端口`（连不上再试 `[::1]`），别的地址不连 |
| `note` | 字符串 | 空 | 备注，`list_shares` 原样给对方看 |
| `allow` | 数组 | `[]` | 空：所有持同一把 key 的设备。否则只给这些设备：每项是对方设备指纹，64 位十六进制。`rapp share --allow` 收名字或指纹前缀，存下来的是指纹 |
| `raw` | 布尔 | `false` | 原样转发，不做 HTTP 适配（规格 §10.4）。这一版只存不用 |
| `open_web` | 布尔 | `false` | 放开公网网页（规格 §10.3）。这一版只存不用 |

限制：最多 64 项。手写超过 64 项的表照样读进来，但只能替换已有的，不能再加（`share` 回 `limit`）。

读不懂（不是 JSON、不是数组、端口超范围、指纹不是 64 位十六进制、有不认识的字段）：服务照常启动，分享表当作空的，`service.log` 记一行 `shares_unreadable`（warn，`err` 是解析错误）。不认识的字段也算读不懂：拼错的 `alow` 要是被悄悄丢掉，这个端口就给了所有设备（`rust/service/src/shares.rs:20-23`）。文件原样留着；第一次真的写分享表时（`share`，或者 `unshare` 删掉了一项），先把它改名成 `shares.json.bad`（盖掉以前的），再写新表（§3）。

生效：`share`、`unshare` 马上生效，不用重启；取消分享、改了 `allow` 的端口，正在转发的连接马上断开。手改要先停 `rapp-service`（§0.3），改完再启动；服务开着时它下次写表会盖掉你的改动。

agent 规则：加、删分享走 `rapp share` / `rapp unshare`（或 IPC 的 `share`、`unshare`），不直接改文件。分享 22、3389、5900、数据库、Docker 接口、本机代理这类端口前，先问用户。

### 2.12 `$ROOT/local/services.json`（附带服务的开关和配置）

谁读写：`rapp-service`（`rust/service/src/companion.rs`，`ServiceCfg`）。启动时读，开了的附带服务就拉起；IPC 的 `service`（命令行 `rapp center on|off`，`rapp state` 是旧名，照样认）先改这个文件、再起停程序，改的时候别的条目和字段原样保留。不进 git，没有机密。规格：《rapp-state 设计》§7、《rapp-center 设计》。

格式：对象，键是服务名，现在只有一个 `center`（`rapp-center`，中心服务）。旧版写的键是 `state`：只有 `state` 时照样认；开、关时写成 `center` 并去掉 `state`。没有这个文件，或两个键都没有，就是关。

```json
{"center": {"on": true, "port": 8102, "store": "disk", "keep_days": 7, "keep_events": 1000}}
```

| 字段 | 类型 | 没写时 | 取值 |
|---|---|---|---|
| `on` | 布尔 | 必填（项里只有它必须有） | `true`：`rapp-service` 起 `rapp-center`，通过健康检查后把它的端口分享出去（`kind: "state"`）；`false`：停掉，并撤掉这条分享 |
| `port` | 整数 | `8102` | `rapp-center` 监听的端口（本机 `127.0.0.1`）。macOS 上被别的账户的中心服务占着会顺移到下一个，最多到 8117，起来后写回这里（`service.log` 记 `center_port_shifted`）；占着的是本账户自己的进程就照旧报「端口被占用」，不挪 |
| `store` | 字符串 | 存盘（数据放 `local/center/`） | `"memory"`：不存盘，不传 `--data` |
| `keep_days` | 整数 | `7` | 事件保留天数（`--keep-days`） |
| `keep_events` | 整数 | `1000` | 队列最多留多少条（`--keep-events`） |

读不懂（不是 JSON 对象，或 `center`／`state` 项不是上面的形状）：`service.log` 记一行 `services_json_invalid`（warn），当作全关。文件原样留着。起不来或中途退出：按退避重试，稳定跑 60 秒后退避重新计。

生效：`rapp center on|off` 马上生效。手改要先停 `rapp-service`（§0.3）。

agent 规则：开、关走 `rapp center on|off`，不直接改文件。

### 2.13 `$ROOT/local/state-sinks.json`（已知的别的设备的中心服务）

谁读写：`rapp-service`（`rust/service/src/sink.rs`，`Sinks`）。收到别的设备的 `StateSink` 请求、或看到分享表里有 `kind: "state"` 的项时记下来；忘掉时删掉。格式：数组，每项一台设备：`[{"id": "<设备 ID>", "port": 8102}]`；relay 推来的名单里记下的那项多一个 `"relay": true`，relay 的名单里没了它就忘掉。没有这个文件就是一台都不知道。读不懂时当作空，下一次改变就覆盖它。本机自己的中心服务不记在这里。规格：《rapp-state 设计》§7.2。

agent 规则：程序自管，不要改。

### 2.14 `$ROOT/local/center/state.json`（中心服务里状态队列的数据）

谁读写：`rapp-center`（`services/center/src/disk.rs`）。路径来自 `rapp-service` 传的 `--data <local>/center`；旧版的 `local/state/` 在第一次起服务前自动改名搬过来（`local/center/` 已经有了就不动旧的；搬不动就接着用旧目录，`service.log` 记一行）。这个目录里每块内置能力一个文件，状态队列是 `state.json`（`companion.rs` 的 `args`；`store` 为 `"memory"` 时不传，也就没有这个文件）。目录 0700，文件 0600，先写 `state.json.tmp` 再改名盖过去。内容是 `Store` 的序列化：各设备的会话快照、事件队列、去重用的收件记录、`keep_days`、`keep_events`。里面有各设备上程序的状态、命令和路径，算有机密。读不懂的文件改名成 `state.json.bad`，从空开始。规格：《rapp-state 设计》§7、§17 第 1 条，《rapp-center 设计》。

agent 规则：程序自管，不要改；要清空就停服务后删这个目录。

### 2.15 `$ROOT/local/state.json`（GUI 怎么找中心服务）

谁读写：GUI（`gui/lib/state/state_config.dart`，`StateConfig`）。设置里的「中心服务」块改它，用 `writePrivate` 写，文件 0600。三种写法：`{"mode":"auto"}`（自动找：本机有就用本机的，分享表里有 `kind: "state"` 的项就用那个）、`{"mode":"off"}`（不连）、`{"mode":"manual","url":"http://主机:端口"}`（手填，必须以 `http://` 或 `https://` 开头）。缺文件、读不懂、`mode` 不认识都当作 `auto`；`manual` 没有合法的 `url` 时按「没找到」处理。和 §2.14（服务自己的数据）不是一回事。规格：《rapp-state 设计》、`docs/superpowers/plans` 里 P2 计划。

生效：GUI 里改马上重连；手改要重启 GUI。

agent 规则：可以改，但要先关 GUI（GUI 退出时不回写这个文件，但开着时设置页会覆盖）。

## 3. 程序自管的状态（不要改）

| 文件 | 在哪 | 是什么 | 机密 |
|---|---|---|---|
| `$ROOT/local/ipc.token` | A、B | GUI 连本机 service 用的 token，每次启动重新生成（`rust/service/src/lib.rs:105`） | **机密** |
| `$ROOT/local/ports.json` | A（macOS） | `{"port": UDP 端口, "ipc_port": 本机接口端口}`：服务这次实际绑上的两个端口，0600，先写临时文件再改名（`rust/service/src/ports.rs`，多账户设计 §3.2）。默认端口被占时两个成对往后挪（第 k 组是 `port+2k`、`ipc_port+2k`，k = 0…15），下次启动先试这里记的那组。GUI、`rapp-cli`、`measure-forward` 先读它的 `ipc_port` 找本机接口；旧的或别的账户的端口连不上、口令不对，都按服务没在运行处理。登录前实例只读不写。Windows、Linux 不写 | |
| `$ROOT/local/term/` | A | 文本终端（`rapp-term run`）的本机状态，目录 0700（`rust/term/src/pty/local.rs` `ensure_dirs`）。`pty/<pid>.sock`：每个在跑的 `run` 一个 unix socket，`run` 退出时删，`serve` 扫到连不上的旧 socket 也会删；`pty/.lock`：`run` 挑名字时的文件锁；`launch/<ticket>.command`：`serve` 为“新开文本终端”写的临时脚本（0700），等到 `run` 出现就删，10 秒没等到就先留着，下次 `open` 时删掉超过 5 分钟的（`rust/term/src/serve.rs` `sweep_launch`）；`pty.token`：本机 socket 的固定 token，0600，第一次用到时生成，之后不换（`run` 要活过服务重启）；文件是空的或不足 32 个字符、又已经超过 1 秒没改过，算是写到一半崩了留下的，重新生成。只防同机的其他用户。`saved/<key>.json`：每个终端的快照，也是它的门牌，目录 0700、文件 0600；里面有目录、上次的命令、程序自己报的恢复命令 `resume`（`2026-11-26-rapp-term-restore-design.md` §4.3）、起因 `first` 和怎么结束的 `end`。恢复终端用它，`rapp term hist` 也用它：终端结束后留着，超过 5000 份删最旧的；Windows 上只用来恢复，结束时删。`hist/<key>.jsonl`：终端的时间线，一行一件事，只在末尾加，最多 20 MB，权限同上（《会话编号、终端历史》§5）；里面有用户说过的话、跑过的命令、程序每次停下时的那一屏。和门牌一起删。关掉「记录终端历史」时，以及在 Windows 上，文件还在，只用来占编号，不再写新的。`hist/.last`：上一个发出去的编号，没有它就看文件名发号。都只在本机，不同步 | token 是**机密**。`hist/` 和 `saved/` 里有用户说过的话、命令和屏幕内容，打码只是尽力，也当作**机密** |
| `$ROOT/local/trust.json` | A | 放行记录：放开给 Host Agent 终端、以后不用问人的种类（执行权限规格 §4.3）。`{"version":1,"open":[{"kind","since","device","text?"}]}`，0600，整份写回。只有人能在 app 的「放行」页放开（第 ③ 份做）；`rapp trust close` 经 IPC 收回。读不了、格式不对当作什么都没放开。不同步 | 无 |
| `$ROOT/local/audit/<日期>.jsonl` | A | 审计记录：终端经 `rapp term` 做的每一件事、权限确认框的每一次答复、放行记录的每一次放开和收回，一行一次，**含命令原文**（执行权限规格 §4.9）。目录 0700、文件 0600，按本地日期分文件，不自动删。不同步，不送中心服务，IPC 上不能读；`rapp audit` 直接读文件，在 rApp 的终端里拒绝运行 | 可能有（命令原文里的密钥） |
| `$ROOT/devices/<id>/term-log/<日期>.jsonl` | A | `rapp term` 的 `open`、`end`、`send --answer` 各留一行（`rust/service/src/term_cmd.rs`，《终端命令》§5.4）：`{"ts":毫秒,"op":"open\|end\|answer","caller":{"dev","term"}或 null,"term":"term:pty:…"或 null,"result":"ok\|错误代号\|failed"}`。日期是本地日期，只在末尾加行；目录 0700，文件 0600。没有送的文字、启动命令、目录和屏幕内容。只在本机，不同步；rapp 不读它，也不清理，可以删 | |
| `$ROOT/local/maps.json` | B（访问方） | 别的设备分享的端口在本机用哪个本机端口：`[{"id","port","local"}]`，`localhost:<local>` 就是设备 `id` 的 `port`（`rust/service/src/maps.rs`，《用本机端口访问》§3）。服务启动时读、照着监听；面板读分享表或 `rapp hosts` 时增删，整份写回（0600）。读不懂时当作空的（`service.log` 记 `maps_unreadable`），下次写时盖掉，后果只是地址重新分配。删掉这个文件也只是这样 | |
| `$ROOT/local/res-lists.json` | A | 会话资源的交出清单：`{"lists":{"<会话编号>":[{path,how,by,at,seen,ok}]}}`（`rust/service/src/res/grants.rs`，《会话资源》§4.1）。服务启动时读，清单每变一次整份写回（0600，先写临时文件再改名），所以更新、重启服务后清单还在。只有编号不会重用的会话（rApp 自己的终端，`term:pty:` 加 13 位编号，旧的是 16 位十六进制）在里面；tmux 之类的编号会重用，它们的清单只在内存里。会话结束，它的那一份从文件里去掉。读不懂时当作没有清单（`service.log` 记 `res_lists_unreadable`，不带路径），下次写时盖掉；写不进去记 `res_lists_failed`。删掉它，后果只是程序要重新 `rapp res add` | 有文件路径，没有内容 |
| `$ROOT/local/shares.json.bad` | A | `shares.json` 读不懂时，第一次写分享表前把它原样改名到这里，盖掉以前的（`rust/service/src/shares.rs:161-166`）。rapp 不读它；要找回原来的内容，从这里抄回 `shares.json`（§2.11） | |
| `$ROOT/local/update.json` | A | 最近查到的版本、上次检查时间、用户按过「不装」的版本（`rust/service/src/update.rs:133`）。「不装」走 IPC `update_dismiss` | |
| `$ROOT/local/update-applied.json` | A | 上次升级的记录，用于回滚和授权提示（`rust/update/src/apply.rs:10`） | |
| `$ROOT/local/previous/` | A | 升级前的旧版，用于回滚（`rust/service/src/update.rs:136`） | |
| `$ROOT/local/last-dr` | A | 上次运行时的签名要求（一个字符串），升级时对照用（`rust/service/src/update.rs:242`） | |
| `$ROOT/local/llm.json` | B | 全局设置「LLM 接入点」：`{"url","key"}`，虚拟网里 rapp-llm 网关的地址（如 `localhost:28001`，没写协议时当 `http://`）和它的 key（`gui/lib/llm_api.dart`）。GUI 在离开输入框、按回车或「测试」时整份写回（0600）。读不懂时当作没设置。「测试」带 key 请求 `GET /v1/apps` | key 是**机密** |
| `$ROOT/local/sync.json` | A | **不再写**（2026-12-02，中心服务同步规格 §7.8），已有的留着、没人读。以前是 rapp-service 写的 git 状态：`git`（`missing`、`local`、`synced`、`conflict`、`error`）、`last_commit`、`last_sync`、`error`（不含远端地址里的口令） | |
| `$ROOT/local/migrated-from` | A、B | 搬家时写的旧目录路径，只是记录（`rust/net/src/datadir.rs:12`） | |
| `$ROOT/local/project_positions.json` | B | 每个项目上次停在哪个会话、什么时候离开的：`{"version":1,"projects":{"<id>":{"last":"<会话键>","left_at":"<UTC 时间>"}}}`。不同步；已删项目的条目在启动和搬数据目录时丢掉（`gui/lib/ui/project_positions.dart`） | |
| `$ROOT/local/pin-hint-shown` | B | 钉住的提示（「固定的条目会同步到你所有的设备；取消固定后各台都会删掉」）已经显示过的标记，没有内容（`gui/lib/ui/pin_files.dart:10`）。删掉它，下次钉住时会再提示 | |
| `~/Library/Caches/rapp/update` | A（macOS） | 升级包下载缓存 | |
| `%LOCALAPPDATA%\rapp\update`（没有 `LOCALAPPDATA` 时 `%USERPROFILE%\AppData\Local\rapp\update`）；装成系统服务时 `%ProgramData%\rapp\update`（没有 `ProgramData` 时 `C:\ProgramData\rapp\update`） | A（Windows） | 升级包下载缓存与登录前检查缓存 `prelogin-update.json`（`rust/service/src/supervise.rs` 的 `update_cache_dir_from`、`rust/svc-windows/src/update.rs`）。卸载时删除 | |
| `<安装目录>\current`、`<安装目录>\switch.json` | A（Windows） | 当前版本目录名（一行 `app-<版本>`）与切换状态（`previous`、`failed`，仅 `rapp-svc` 原子写，`rust/svc-windows/src/switch.rs`）。安装参数 `/MODE=system\|user`、`/OWNER=<账户>`（静默装系统服务时必填） | |
| `HKLM\Software\rapp`（系统方式）/`HKCU\Software\rapp`（用户方式） | A（Windows） | 系统方式：`Mode`、`Owner`（SID）、`ClaimUntil`、`SasPolicyBefore`、`UpdateUrl`（仅 SYSTEM 和管理员可写）；用户方式：`UpdateUrl`（可选覆盖清单地址）。卸载时删除 | |
| `$ROOT/local/permission-guide-shown` | A | 授权引导已经显示过的标记，没有内容（`gui/lib/pages/permissions_panel.dart:140`）。删掉它，下次启动会再引导一次 | |
| 日志 `service.log`、`hub.log`、`launchd.log` | A、B | 目录：`RAPP_LOG_DIR`，否则设了 `RAPP_HOME` 时 `$RAPP_HOME/local/logs`，否则 macOS `~/Library/Logs/rapp`、Linux `$XDG_STATE_HOME/rapp`、Windows `%LOCALAPPDATA%\rapp\logs`（没有 `LOCALAPPDATA` 时 `%USERPROFILE%\AppData\Local\rapp\logs`，两个都没有时当前目录下的 `rapp\logs`；Windows 上日志目录只给本人、SYSTEM 和管理员）（`rust/net/src/log.rs` 的 `log_dir_from`）。日志不跟着指针搬，不进 git。内容规则见可观测性规格：不记口令、token、剪贴板和打字内容 | |

## 4. macOS 开机自启：`~/Library/LaunchAgents/com.rapp.service.plist`

两处会写：安装包（`scripts/pkg/postinstall`）和 GUI（`gui/lib/service_control.dart:76`，app 挪了位置时重写）。内容：Label `com.rapp.service`；运行 `rapp-service`；日志到 `launchd.log`；`RunAtLoad`、`KeepAlive` 都是 `true`。GUI 写的版本在设了 `RAPP_HOME` 时会把它带进去。

agent 规则：不手改；要换启动参数就改上面两处模板，**两处一起改**。

## 5. 中继（VPS）

### 5.1 新 relay（`rapp-relay2`，Docker 镜像）

规格：《rapp relay 设计》（`2026-11-13-rapp-relay-design.md`）§10、§12。代码：`rust/relay2/src/config.rs`。什么都不配也能跑：启动容器、挂上数据卷、放行端口即可。没有任何机密通过配置传给 relay（key 由 relay 自己生成，用 `key` 命令显示一次）。

**配置项。** 来源三个，后面盖过前面：默认值 → 数据卷里的 `config.json`（可以没有）→ 环境变量。改了要重启才生效。文件里嵌套写（`{"audit":{"keep_days":7},"limits":{"max_conns":100}}`），环境变量是扁平的。

| 配置项 | 环境变量 | 默认 | 意思 |
|---|---|---|---|
| `listen` | `RAPP_RELAY_LISTEN` | `0.0.0.0:22026` | 监听的地址和端口（UDP） |
| `tcp` | `RAPP_RELAY_TCP` | `0.0.0.0:22026` | TCP 端口：激活入口和 TCP 中继（多用户规格 §8.6、§8.9）；`off` 不听 |
| `tcp_relay` | `RAPP_RELAY_TCP_RELAY` | `true` | TCP 端口上是否接 TCP 中继（`on`/`off`/`true`/`false`/`1`/`0`）；关掉时只剩激活入口 |
| `activate.ttl_hours` | `RAPP_RELAY_ACTIVATE_TTL_HOURS` | `24` | 激活链接多少小时内有效（1–720） |
| `activate.allow` | `RAPP_RELAY_ACTIVATE_ALLOW`（逗号分隔） | 空（谁都能连） | 激活入口只放行这些 CIDR |
| —（只有环境变量） | `RAPP_RELAY_ADMIN` | 无 | 升级时把单 key 的数据搬到这个用户 id 下（64 位小写十六进制，`rapprelay-admin hash <邮箱>` 算出）；格式不对拒绝启动；搬完以后不再起作用 |
| `enroll` | `RAPP_RELAY_ENROLL` | `open` | `open` 接受新设备入网；`closed` 不接受 |
| `log` | `RAPP_RELAY_LOG` | `info` | 运行日志的级别：`info` 或 `debug` |
| `audit.keep_days` | `RAPP_RELAY_AUDIT_KEEP_DAYS` | `180` | 审计日志留多少天 |
| `audit.max_mb` | `RAPP_RELAY_AUDIT_MAX_MB` | `256` | 审计日志总共最多占多少 MB |
| `audit.required` | `RAPP_RELAY_AUDIT_REQUIRED` | `false` | 审计写不进去时，是否拒绝新的入网、牵线和中继（环境变量取 `true`/`false`/`1`/`0`） |
| `metrics` | `RAPP_RELAY_METRICS` | 关 | 指标接口的地址，如 `127.0.0.1:9116`。只收本机回环地址，别的地址拒绝启动 |
| `limits.max_conns` | `RAPP_RELAY_LIMIT_MAX_CONNS` | `4096` | 总连接数 |
| `limits.max_conns_per_ip` | `RAPP_RELAY_LIMIT_MAX_CONNS_PER_IP` | `16` | 每个来源地址的连接数 |
| `limits.max_streams` | `RAPP_RELAY_LIMIT_MAX_STREAMS` | `128` | 每条连接的并发流；最多 `2048`（TCP 中继给 yamux 两倍的流、每条 256 KiB 窗口，超过它的 1 GiB 就会在第一条 TCP 连接上崩溃，所以拒绝启动） |
| `limits.max_relayed_per_device` | `RAPP_RELAY_LIMIT_MAX_RELAYED_PER_DEVICE` | `99` | 每台设备同时被中继的流 |
| `limits.max_devices` | `RAPP_RELAY_LIMIT_MAX_DEVICES` | `10000` | 入网设备数（所有用户合计） |
| `limits.max_devices_per_tenant` | `RAPP_RELAY_LIMIT_MAX_DEVICES_PER_TENANT` | `64` | 每个用户的入网设备数，只在新入网时查；单 key 升级上来的 relay 也算 |
| `limits.max_tenants` | `RAPP_RELAY_LIMIT_MAX_TENANTS` | `5000` | 用户数（`tenant_invite` 超了回 `limit`） |
| `limits.unenrolled_idle_secs` | `RAPP_RELAY_LIMIT_UNENROLLED_IDLE_SECS` | `10` | 没入网的连接，连上以后多少秒内没入网就断；入网失败（口令错、锁定、限速等）也立刻断开这条连接，要重试得重新连 |
| `limits.enroll_per_ip_per_min` | `RAPP_RELAY_LIMIT_ENROLL_PER_IP_PER_MIN` | `10` | 没入网的连接，每个来源地址每分钟几次 |
| `limits.max_line` | `RAPP_RELAY_LIMIT_MAX_LINE` | `8192` | 一行请求最长多少字节（规格 §9.2 的 8 KiB） |
| `limits.request_timeout_secs` | `RAPP_RELAY_LIMIT_REQUEST_TIMEOUT_SECS` | `10` | 请求行多少秒内要收完，超时重置这条流 |
| `limits.lock_after` | `RAPP_RELAY_LIMIT_LOCK_AFTER` | `5` | 入网失败、`connect` 失败连续几次以后开始退避 |
| `limits.lock_max_secs` | `RAPP_RELAY_LIMIT_LOCK_MAX_SECS` | `300` | 退避最长等多少秒（第 n 次失败等 `min(2^(n-lock_after), lock_max_secs)` 秒） |
| `limits.connect_per_target_per_min` | `RAPP_RELAY_LIMIT_CONNECT_PER_TARGET_PER_MIN` | `60` | 每个目标 ID 每分钟最多被请求牵线几次，超了回 `limit`，不锁 |
| `limits.register_per_min` | `RAPP_RELAY_LIMIT_REGISTER_PER_MIN` | `30` | 每台设备（按指纹）每分钟最多 `register` 几次，超了回 `limit`，不锁。每次换 ID 都要重写这个用户的设备文件，不限的话一台设备来回换 ID 就能拖慢整个 relay |
| `limits.relay_bps_per_stream` | `RAPP_RELAY_LIMIT_RELAY_BPS_PER_STREAM` | `0` | 每条中继流的带宽上限，字节/秒；`0` 不限 |
| `limits.relay_bps_total` | `RAPP_RELAY_LIMIT_RELAY_BPS_TOTAL` | `0` | 中继总带宽上限，字节/秒；`0` 不限 |

规则：

- 配置里出现不认识的项，或者值不合法：relay 拒绝启动，并说明是哪一项。写错一个字不会被悄悄忽略。除 `lock_after`、`lock_max_secs`、`relay_bps_per_stream`、`relay_bps_total`（`0` 表示不限或不退避）以外，数字限额都不能小于 `1`。
- 启动时把生效的配置记一行，运行日志和审计日志（`relay_start`）各一份。
- 命令行参数只有 `--data`（数据目录，默认 `/data`）和子命令：`key`、`rotate-key`、`devices`、`revoke <ID|指纹>`、`unbind <ID>`、`enroll open|closed`、`audit [--since <N>d|<N>h] [--id <ID>] [--event <名字>] [--tenant <用户 id>|relay]`、`api`（管理 API，一行请求一行回复，`rapprelay-admin` 经 ssh + `docker exec -i` 调用；协议见 `rust/relay/api/admin.md`）、`check`、`--version`。不带子命令就是运行 relay。`key`、`rotate-key` 只管 `users/default`（单 key 的用户）；按邮箱开通的用户用 `rapprelay-admin`。
- `enroll open|closed` 命令立刻生效，并且只把 `enroll` 这一项写进 `<数据目录>/config.json`（文件里其余的项不动；没有文件就新建，权限 0600），所以重启后还在。如果 relay 是带着环境变量 `RAPP_RELAY_ENROLL` 启动的，重启后环境变量会盖过它，命令会打印一行警告。写文件失败时，开关已经生效，回复是 `applied but not saved: <原因>`。`revoke` 也一样：登记簿写不进去（比如磁盘满）时，吊销照样生效、设备被断开，回复是 `applied but not saved: <原因>`，审计里那行 `revoke` 带 `saved: false`，relay 停止时会再写一次。

**数据卷 `/data`**（规格 §10.2）。文件 0600，目录 0700。备份整个数据卷；最要紧的是 `relay.key` 和 `users/`。多用户以后（2026-12-03 规格 §8.1）每个用户一个目录，旧数据卷升级时自动搬进来（同规格 §14）。

| 文件 | 是什么 | 丢了会怎样 | 机密 |
|---|---|---|---|
| `relay.key`、`relay.crt` | relay 自己的密钥和证书 | 所有设备上的 key 都对不上了，要换 key | **机密**（`relay.key`） |
| `users/<用户 id 或 default>/join` | 这个用户 key 的入网口令哈希 | 这个用户没法入网新设备，重置即可；已入网的不受影响 | **机密**（哈希） |
| `users/<…>/activation` | 未激活时的激活记录（激活 id、封装钥匙、过期时间） | 激活链接失效，重发即可 | **机密** |
| `users/<…>/devices.json` | 这个用户的登记簿：指纹、ID、入网时间、是否吊销 | 这些设备要重新入网；ID 的归属丢失 | |
| `users/<…>/audit/` | 这个用户的审计日志 | 同 `audit/` | |
| `revoked.json` | 全局吊销名单（指纹、时间） | 吊销过的设备能拿 key 重新入网 | |
| `removed/` | 删掉的用户目录，过保留期自动清掉 | — | |
| `config.json` | 配置（可以没有） | 回到默认值 | |
| `audit/` | relay 自己的审计日志，`YYYY-MM-DD.jsonl`，一天一个 | 审计记录没了，不影响运行 | |
| `admin.sock` | 管理命令用的套接字 | 重启后重建 | |

agent 规则：不改 `relay.key`、`users/` 里的任何文件、`revoked.json`（程序自管；要吊销、解绑用 `revoke`、`unbind` 命令）；`config.json` 可以手改，改前停 relay，改后启动，看运行日志里有没有报哪一项不合法（不合法会拒绝启动）。

**Docker 部署**（规格 §12；文件在 `docker/relay/`，构建用 `scripts/build-relay-image.sh`）。发布物只有一个 Docker 镜像：

| 项 | 定法 |
|---|---|
| 基础镜像 | `alpine:3.23.8`，固定到多架构索引摘要 `sha256:469c9ea4…9971eb2`；编译阶段 `rust:1.99.1-alpine3.23` |
| 镜像里有什么 | Alpine 的基础层，加 `/usr/local/bin/rapp-relay` 一个静态链接的程序（`cargo --profile relay`）。不装任何别的包 |
| 架构 | 同一个镜像标签下带 x86_64 和 arm64 两种（`--multi`）。本机（arm64）已构建并通过冒烟检查 |
| 怎么构建 | 多阶段：第一阶段编译，第二阶段只把程序拷进干净的 Alpine |
| 大小 | arm64 实测：镜像 5,756,325 字节，`docker save \| gzip` 后 5,742,894 字节（目标 10 MB 以内） |
| 运行身份 | uid 10001；compose 里根文件系统只读、`cap_drop: [ALL]`、`no-new-privileges` |
| 数据 | 只挂一个卷 `/data`（镜像里属 10001，权限 0700） |
| 网络 | 主机网络模式。relay 靠"看到的对端地址"做限速和打洞，别的网络模式可能把地址改写掉。来源地址要在 Linux VPS 上实测（待做） |
| 健康检查 | 镜像自带，每 30 秒跑一次 `rapp-relay check` |
| 升级 | `docker compose pull && docker compose up -d` |
| 镜像标签 | 每个版本一个固定标签，另有跟随小版本的标签。compose 示例里写固定标签 |
| 发布到哪里 | `ghcr.io/wizlijun/rapp-relay` |

relay 只能跑在 Linux 主机上（Mac 和 Windows 上的 Docker 在虚拟机里，看不到真实来源地址）。开发和测试时可以直接运行编译出来的程序，那不是发布物。

**日志和审计**：运行日志写标准错误，由 Docker 收集（`relay_start`、`stats` 等事件，见可观测性规格 §4.2）；审计日志写 `/data/audit/`，同时带标记写一份到标准错误，事件表见规格 §11.1。

### 5.2 旧 relay，迁移结束后删除

两个 relay 并行到设备迁移完（规格 §13.2）；下面这些在那之后一起删。

| 东西 | 位置 | 内容 | 机密 |
|---|---|---|---|
| systemd 单元 | `/etc/systemd/system/rapp-relay.service`（模板 `scripts/rapp-relay.service`） | 从 `/etc/rapp-relay.env` 读 `RAPP_RELAY_KEY`；运行 `rapp-relay --key ${RAPP_RELAY_KEY} --listen 0.0.0.0:22026 --db /var/lib/rapp-relay/relay.json`；`DynamicUser`；总是重启 | |
| `/etc/rapp-relay.env` | VPS | 一行 `RAPP_RELAY_KEY=…`，和各设备 `service.json` 的 `key` 一致 | **机密** |
| `relay.json` | `/var/lib/rapp-relay/` | 中继自管：每个设备 id 的 `secret_hash`、`pw_salt`、`pw_hash`、`name`（`rust/relay/src/db.rs`）。不要改 | **机密**（哈希） |

中继是唯一的门禁（规格 D8），改它前先问用户；登录 VPS 也要用户同意。升级中继用 `scripts/upgrade-relay.sh`。改 key 后，所有设备的 `key` 都要跟着改，否则都连不上。

## 6. 环境变量

| 变量 | 哪一侧 | 含义 | 没设时 | 机密 |
|---|---|---|---|---|
| `RAPP_HOME` | A、B、GUI | 数据根目录 `$ROOT`，优先于指针文件（`rust/net/src/config.rs:30`） | 指针文件，再 `~/rapp`（§0.4） | |
| `RAPP_LOG_DIR` | A、B、GUI | 日志目录 | 见 §3 日志 | |
| `RAPP_BIN_DIR` | A、B、GUI | 辅助程序（rapp-host、rapp-client 等）所在目录 | 当前程序所在目录，再找 PATH | |
| `RAPP_GUI` | A | `--cm` 连接窗口用的 GUI 路径 | 无 | |
| `RAPP_DAEMON_SOCK` | A（macOS，测试） | `rapp-daemon` 的本机 socket：`rapp-service` 报到（`hello`）和登录前实例的 `spawn-host` 都连它（`rust/svc-macos/src/paths.rs` 的 `sock_path`）。只给测试用 | `/var/run/rapp/daemon.sock` | |
| `RAPP_FORCE_PATH` | B | 强制走 `relay`、`direct` 或 `lan` | 自动选 | |
| `RAPP_DOWNLOADS` | A、B（A：`rapp-host` 收上传；B：GUI 嵌入会话下载，`gui/macos/Runner/SessionPlugin.swift:47`） | 收发文件的目录（`Sources/RappCore/DataPaths.swift:18-21`） | `$ROOT/files/transfers`（旧版是 `~/Downloads/rapp`，那里的文件不会搬） | |
| `RAPP_TOKEN` | 内部 | service / hub 传给子进程的会话 token，不要自己设 | — | **机密** |
| `RAPP_LOCAL` | A、B（测试） | `rapp-cli` 和 `measure-forward` 直接把它当 `local/`，去那里找 `ipc.token` 和本机接口端口：先读 `ports.json` 的 `ipc_port`，再 `service.json` 的，再 22029（`rust/cli/src/ipc.rs`、`rust/testkit/src/bin/measure_forward.rs`）。服务不看它 | `$ROOT/local` | |
| `RAPP_RELAY_KEY` | VPS（旧 relay，迁移结束后删除） | 中继密钥，见 §5.2 | — | **机密** |
| `RAPP_RELAY_*` | 新 relay | 配置项的环境变量形式，全表见 §5.1 | 见 §5.1 | 无（没有机密经环境变量传入） |

## 7. 命令行参数

| 程序 | 参数 | 谁来传 |
|---|---|---|
| `rapp-relay`（旧 relay，迁移结束后删除） | `--key`（必填，机密）、`--listen`（默认 `0.0.0.0:22026`）、`--db`（默认 `relay.json`）、`--debug`、`--version` | systemd 单元（§5.2） |
| `rapp-relay2`（新 relay） | `--data <目录>`（默认 `/data`）；子命令见 §5.1 | Docker / 运维 |
| `rapp-state` | `--port <端口>`、`--data <目录>`（不给就只放内存）、`--keep-days <天>`、`--keep-events <条>`；由 `rapp-service` 按 §2.12 拉起 | rapp-service |
| `rapp-service`、`rapp-hub` | `rapp-hub` 不收参数（给了就以退出码 2 退出）；只看 §6 的环境变量。`rapp-service` 手动启动、用户方式都不带参数；系统方式（Windows 的 `rapp-svc`、macOS 的 `rapp-daemon`）带下面这些，顺序不限，别的参数以退出码 2 退出：`--resident <system\|user>`（声明常驻方式；仅在传入时于对端 `list_apps` 回复和本机 IPC `status` 中附加 `"resident"` 字段；Windows 上 `resident != system` 时自动锁屏视为关）、`--prelogin`（登录前桌面专用实例：固定能力为 `graphical`/`desktop` 开、`applications`/`terminal`/`ports` 关，并附加 `"prelogin": true`；只读数据根，macOS 上读 `local/service.json`、设备身份、`paired.json` 等都不跟随符号链接，数据根或 `local/` 本身是符号链接就不启动；macOS 上用密码登录的设备只在本进程内记住，不写 `paired.json`；不自我升级；Linux 上以退出码 2 退出）、`--occupied`（只和 `--prelogin` 一起：屏幕前是别的用户）。只在 Windows：`--supervised`（由 `rapp-svc` 拉起，标准输入是监督程序的管道，读到结尾就停；手动启动不带它，标准输入不读）。macOS 上带 `--resident system` 而不带 `--prelogin` 时，启动先向 `rapp-daemon` 报到（`hello`；没有 daemon、2 秒内连不上、连上后 10 秒内没回音或被拒都照常启动），这条连接一直开到进程退出（`rust/service/src/supervise.rs`、`rust/service/src/daemon_link.rs`、`rust/service/src/prelogin.rs`、`rust/service/src/workers.rs`、`rust/service/src/peer.rs`、`rust/service/src/state.rs`） | launchd / GUI；Windows 上 `rapp-svc`；macOS 系统方式下 `rapp-daemon` |
| `rapp-host` | `serve --app <标识> --token-env <变量> --port <端口>（默认 47800，0=随机）--bind <地址> --json`；`list-apps`；`check [--prompt]`；`version [--json]` | rapp-service（`Sources/RappCore/WorkerCLI.swift:97`） |
| `rapp-client`（Swift、GTK） | `[connect] rapp://… [--token-env <变量>] [--json]`；`version [--json]` | rapp-hub |
| `rapp-session` | 不收参数，从标准输入读 JSON 命令 | GUI |
| `rapp-cli` | `share [端口…] [--allow 设备,设备] [--raw] [--note 备注]`（不带端口：列出本机的分享）；`unshare <端口>`；`hosts`；`pipe <名字> <端口>`；`center`（看中心服务）、`center on|off`（在这台上开、关中心服务，写 `services.json`，§2.12；`state` 是旧名，照样认）（`rust/cli/src/args.rs`）。只和本机 `rapp-service` 的 IPC 说话。参数不对退出码 2，服务没在运行或命令失败退出码 1 | 用户；`~/.ssh/config` 的 `ProxyCommand rapp pipe %h %p`（端口分享规格 §9.4）。用户面对的名字是 `rapp`，怎么落到它上面归打包 |

agent 规则：`rapp-host`、`rapp-client`、`rapp-session` 是由上面的程序拉起的，一般不用手动跑；测试时只用自己起的实例，端口用临时端口，不用 47800、21116–21119、22026–22029；macOS 上 22028–22059、8102–8117 也不用（被占时 rApp 会顺移到这些端口）。

## 8. 打包发布（构建机）

安装包里的程序：`rapp-service`、`rapp-hub`、`rapp-term`、`rapp-state`、`rapp-cli`（macOS 放在 `rapp.app/Contents/MacOS/`，签名标识 `com.rapp.state` 等；Linux 同样随包）。`rapp-state` 由 `rapp-service` 在 `services.json` 打开时拉起，不单独启动。

| 设置 | 含义 | 机密 |
|---|---|---|
| `RAPP_SIGN_APP` | 给 app 签名的身份名 | 身份名本身不是机密；签名用的私钥在钥匙串里，不导出 |
| `RAPP_SIGN_PKG` | 给 pkg 签名的身份名 | 同上 |
| `RAPP_NOTARY_PROFILE` | 公证用的钥匙串配置名，默认 `rapp-notary` | 同上 |
| `RAPP_ALLOW_ADHOC` | 允许不签名（ad-hoc）打包 | |
| `RAPP_RELEASE_BASE` | `latest.json` 里下载地址的前缀 | |
| `RAPP_RELEASE_NOTES` | 写进 `latest.json` 的更新说明 | |
| `RAPP_VERSION`（Linux `--dart-define`） | 版本标签，默认「开发版」 | |

`dist/latest.json`（升级清单，`scripts/package-macos.sh` 生成）：`version`（必填）、`published_at`、`notes`、`assets["macos-arm64"] = {url（只收 https）, sha256（64 位十六进制）, size（大于 0）}`。由脚本生成，不手写。

测试专用的变量（`RAPP_E2E_BUNDLE`、`RAPP_FIXTURE_TOKEN`、`RAPP_BENCH_*`）只在 `scripts/*.py` 里用，不算配置。

## 9. 维护这份文档

- 加、改、删任何配置文件的字段、环境变量、命令行参数时，在**同一个提交**里改这份文档对应的表；代码评审时没改文档算没做完。
- 新加一类用户会改的配置（像 app 配置这样），除了在这里登记一行，还要写一份它自己的编写规范：值不值得配、取值怎么选、格式、例子、自查表——照《app 配置编写规范》的写法。
- 表里的代码位置写到文件和行号；行号漂了就顺手更新。
