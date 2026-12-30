# rapp view：让别的程序用 rApp 的阅读页、查看器打开文件和网址（rapp-view）

日期：2026-12-29　分支：`feat/rapp-view`

## 1. 为什么、做多少

东家 12-29（经老布转）：圆桌 app 里有文档链接时，希望点开就能看，用 rApp 现有的阅读页和浏览器打开；圆桌 app 自己保持轻量。圆桌开发 zsh-5 选了命令行入口：圆桌点链接就跑 `rapp view <那个>`。

这一期做：

- `rapp view <目标> [--no-start] [--json]`，只在这台电脑上（没有 `--on`）。
- 文件照 rApp 打开本机文件的现有规则走（`openCopy`）：Markdown 和文字进阅读页（0.15.294 起电脑也用阅读页；没有阅读页的地方用 Flutter 查看器），图片进查看器，别的交给系统的默认程序。
- 网址交给浏览器。**电脑上的浏览器就是系统浏览器**：内置浏览器规格 §17.2 定过电脑上网页归系统浏览器，SF-261228-01 也照这条做，所以这里不另做一个电脑上的网页窗口。手机、平板上没有命令行，不涉及。
- 在 rApp 窗口里打开的（阅读页、查看器），窗口会到前面来；交给系统的，rApp 不抢前台。

## 2. 命令

```
rapp view <文件或网址> [--no-start] [--json] [--from <设备>]
```

- `--from <设备>`（rt-doc-open）：目标是那台设备的 Host 在话里写的路径，按那台算（§4.2）；只给东家本人的圆桌窗口用。

- 目标：`rapp://` 地址（会话交出的文件，§4.1，rt-docs 12-30）、`http(s)://` 网址、`file://` 网址（`file:///绝对路径` 或 `file://localhost/绝对路径`，`%xx` 会解开，`?`、`#` 后面丢掉）、绝对路径、`~/` 开头的路径。相对路径也收：命令行按自己所在的目录补成绝对路径再交给服务（服务不知道命令在哪里跑）。
- `--` 之后都当目标（文件名以 `-` 开头时用）。
- `--no-start`：rApp 窗口没开就直接报 8，不去打开它。
- 写 `--on` 报写法不对（2）。

## 3. 流程

```mermaid
sequenceDiagram
    participant P as 圆桌（别的程序）
    participant C as rapp view
    participant S as rapp-service
    participant G as rApp 窗口
    P->>C: rapp view ~/a.md --json
    C->>S: {"cmd":"view","target":"/Users/x/a.md"}
    S->>S: 检查目标（§4）
    alt 没有窗口在收
        S-->>C: {"ok":false,"code":"no_window"}
        C->>C: 打开 rApp（Mac: open -b，Windows: rapp-gui.exe）
        C->>S: 同一条，加 "wait_gui_ms":30000
        S->>S: 等窗口订阅（最多 30 秒）
    end
    S->>G: {"event":"view","id":7,"kind":"file","path":"/Users/x/a.md"}
    G->>G: 窗口到前面，开阅读页
    G->>S: {"cmd":"view_done","id":7,"ok":true,"shown":"reader"}
    S-->>C: {"ok":true,"kind":"file","path":…,"shown":"reader"}
    C->>C: Mac：open -b 把窗口带到前面
    C-->>P: 退出码 0 + JSON
```

IPC（本机）：

| 方向 | 内容 |
|---|---|
| 命令行 → 服务 | `{"cmd":"view","target":"<字符串>","wait_gui_ms":<毫秒，可选，最多 60000>}` |
| 窗口 → 服务 | `{"cmd":"subscribe","views":true}`，要带东家的口令（第一行的 `owner` 或命令里的 `owner`）；没带口令的照常订阅 `changed`，但收不到 view |
| 服务 → 窗口 | `{"event":"view","id":N,"kind":"file","path":"<真实路径>"}` 或 `{"event":"view","id":N,"kind":"url","url":"<网址>"}` |
| 窗口 → 服务 | `{"cmd":"view_done","id":N,"ok":true,"shown":"reader|viewer|browser|system|folder","locked":true?}` 或 `{"cmd":"view_done","id":N,"ok":false,"code":"not_found|unsupported|failed"}`；也要东家口令，没有就是 `owner only` |

- 服务把 view 发给所有带 views 订阅的连接（实际就是这台电脑的 rApp 主窗口；连接管理器 `--cm` 不收），取第一个回话。
- 窗口 15 秒内不回话：`timeout`。
- 窗口在 rApp 里打开的，开了页面就回话，不等页面关掉。

## 4. 服务怎么检查目标

顺序（`rust/service/src/view.rs` 的 `check`）：

1. 空的：写法不对。
2. 看开头的 scheme（`字母[字母数字+.-]*:`，单个字母后面跟 `\\` 或 `/` 的是 Windows 盘符，不算）：
   - `http`、`https`（大小写都行）：`//` 后面要有东西、不以 `/` 开头，不能有空白和控制字符，不超过 8192 字节。照原样交给窗口。
   - `file`：按 §2 取出路径；主机不是空也不是 `localhost`、`%` 解不开、解出 NUL：写法不对。
   - 别的（`javascript:`、`data:`、`rapp-copy:`、`ftp:`、`mailto:`……）：不支持的类型，`why: "scheme"`。
3. `~` 和 `~/…` 换成这个用户的家目录；`~别人` 写法不对。不是绝对路径：写法不对。
4. 解开链接（canonicalize）。解不开：落在不给开的地方算 `denied`，否则 `not_found`（不给开的地方不告诉有没有这个文件）。
5. 不给开的地方：照 rApp 现有读文件的规则 `res::check::denied`（数据目录的 `local/`、`~/.ssh`、`~/.gnupg`、`~/.aws`、`~/.rapp`，按名字、按解开后的路径、按 inode 都比），再加服务自己的目录（不管它叫什么）。
6. 文件夹：不支持，`why: "folder"`；不是普通文件或路径不是 UTF-8：`why: "not_file"`。
7. 能运行的（和「在远端打开」同一张表 `res::there::RUNS`，Windows 多一张；Unix 上有执行位的也算）：不支持，`why: "runnable"`。rApp 平时点到这种文件只在文件夹里显示，这里干脆不打开。

窗口那边再查一遍：网址只认 http、https；文件不在了报 `not_found`；能运行的报 `unsupported`。

### 4.1 `rapp://` 地址（rt-docs，12-30）

`rapp://<设备>/<会话>/<路径>` 是某个终端会话交出的文件（会话资源规格 §4.1），圆桌桌上的纸（圆桌规格 §8.2）就用它。

1. 地址拆不开：写法不对（2）。
2. 先等窗口（同上，`wait_gui_ms`），没有窗口就报 8，什么也不取、也不算看过。
3. 像 rApp 的文件列表那样取：IPC `res_get` `{"addr", "ui": true, "refs": true}`。本机的直接用原文件；别的设备的先取到本机的 `<数据目录>/files/from/<设备>/…`，文档里引用的图片也一起取。取的这一下就是「人点的」，文件所在的设备把它记成东家看过（`res-lists.json` 的 `opened`）。
4. 取不到：不在那个会话交出的单子里、已经不在了、会话已经结束 → `not_found`（4）；不给开的地方 → `denied`（7）；那台设备连不上 → `offline`（10）；别的 → `failed`（1）。
5. 取到的是文件夹、不是普通文件、能运行的：同 §4 第 6、7 条。
6. 交给窗口：`{"event":"view","kind":"file","path":"<本机路径>","addr":"<地址>"}`；成功的回答和 JSON 多一个 `addr`。

用本机路径打开的文件，如果是哪个会话交出的，也算东家看过。

### 4.2 `--from <设备>`：Host 在话里写的路径（rt-doc-open，12-30）

圆桌说话框里 Host 回答的路径做成了链接；Host 的文件在它自己那台电脑上，写的常是相对路径、`~/` 或 Windows 路径。`rapp view --from <设备> <原样的路径>` 去那台取，不要求 Host 先 `res add`。

1. **只给东家**：命令行带上 `owner.token`（和 `rapp chat say --owner` 同一份）；服务见 `from` 没有东家口令就回 `denied`（7）「只有东家本人在圆桌窗口里点，才能打开 Host 说的文件」。Host、小弟的沙箱读不到 `owner.token`，所以它们不能借这条路读别的 Host 的文件。
2. `http(s)` 网址、`rapp://` 地址照旧（`from` 不管）；`file://` 当路径。命令行不拿自己的目录补相对路径，原样交给服务。
3. 设备不认识 → 写法不对（2）；那台连不上 → `offline`（10），话里带设备名；那台没有 Host、Host 终端关了 → `not_found`（4）。
4. 先等窗口（同 §4.1）。
5. 问那台（本机就直接问自己）`res_find` `{term: 那台 Host 的终端, path: 原样的路径}`（设备之间的新请求，会话资源规格 §4.2 的一员）。那台这样查：
   - **先看说没说过**：那个会话的时间线（`rapp chat log` 读的那一段：这个终端，Host 的话再加它前几个终端）里，程序的回答或东家自己的话里有这个路径，前后不是别的路径字符（`a.md` 不算 `/x/a.md`、`a.md.bak` 的一段）；或者屏幕、最近 2000 行历史里写着它（和终端页点路径一样）；或者本来就在单子上。别的 Host、小弟发来的话里写的不算。都没有 → `not handed over`。
   - **再找**：绝对路径照用；`~/` 按那台的家目录；相对路径按屏幕上找路径的规矩（会话资源规格 SF-261213-30：程序的目录、shell 的目录、终端打开时的目录、往上到仓库根、最后 Host 目录）；Windows 路径按 Windows 的写法（`\\?\C:\…` 去掉前缀）。找不到 → `gone`；在不给开的地方（含找不到但会落在那种地方的）→ `denied`。res/check.rs 的规矩一条不放宽。
   - 找到就放进那个会话的单子（当作屏幕上找到的，等人点），回 `{ok, path, addr, dir?}`。
6. 是文件夹 → `unsupported`/`folder`（5）；否则按 §4.1 的第 3 步起取来、交给窗口：算人点的，那台记成东家看过。
7. 失败的话：说过的话里没有 → `denied`「在 <设备> 的 Host 说过的话里找不到这个文件，不给打开」；`gone` → `not_found`「<设备> 上没有这个文件，可能已经删了或挪走了」；那台的 rApp 太旧（不认 `res_find`）→ `unsupported`，`why` 是 `old`，「<设备> 上的 rApp 太旧，先升级它才能打开这个文件」。

手机、平板的圆桌（rt 桥 `view {target, device}`）同样：先在那个会话的单子里找，找不到就经 hub 发 `res_find`，找到后照文件列表那样打开（文件夹开文件夹页）。rt 桥现在也收相对路径和 `\\?\C:\…`，相对路径必须带 `device`。

## 5. 退出码和 --json（写死）

| 退出码 | `error` | 什么时候 |
|---|---|---|
| 0 | — | 打开了 |
| 1 | `failed` | 别的失败：窗口没能打开它、服务太旧（`先升级本机的 rApp 服务`） |
| 2 | `usage` | 写法不对：没写目标、多写了、不认识的选项、`--on`、`~别人`、file:// 写错 |
| 3 | `not_running` | 本机的 rApp 服务没在运行 |
| 4 | `not_found` | 没有这个文件 |
| 5 | `unsupported` | 不支持的类型；`why` 是 `scheme`、`folder`、`not_file`、`runnable`、`old`（`--from` 的那台太旧，§4.2）之一（窗口报的没有 `why`） |
| 6 | `risk card` | 在标了「外部风险」的终端里跑（所有 rapp 命令一样，注意中间是空格） |
| 7 | `denied` | 在不给开的地方 |
| 8 | `no_window` | rApp 窗口没开（`--no-start`，或者打开 rApp 没成功） |
| 9 | `timeout` | 窗口（或服务）没有回话 |
| 10 | `offline` | `rapp://` 地址或 `--from` 的那台设备连不上，取不到文件（§4.1、§4.2） |

成功的 JSON（一行）：

```json
{"ok":true,"kind":"file","path":"/Users/x/notes/a.md","shown":"reader"}
{"ok":true,"kind":"file","path":"/Users/x/a.png","shown":"viewer","started":true}
{"ok":true,"kind":"file","path":"/Users/x/a.pdf","shown":"system"}
{"ok":true,"kind":"url","url":"https://example.com/a","shown":"system"}
{"ok":true,"kind":"file","path":"/Users/x/a.md","shown":"reader","locked":true}
{"ok":true,"kind":"file","path":"/Users/x/rapp/files/from/297283213/Users/b/周报.md","addr":"rapp://297283213/term:pty:1798438389T00/Users/b/%E5%91%A8%E6%8A%A5.md","shown":"reader"}
```

- `path` 是解开链接以后的真实路径。
- `shown`：`reader` 阅读页、`viewer` 查看器（都在 rApp 窗口里）、`system` 交给系统的默认程序或系统浏览器、`folder` 没有程序能开，在文件夹里显示了、`browser` 手机平板的内置浏览器（电脑上不会出现）。
- `started`：这次是 `rapp view` 把 rApp 打开的。
- `locked`：rApp 锁着（应用锁），页面开在锁屏后面，解锁就能看到。

失败的 JSON：`{"ok":false,"error":"<上表的代号>","message":"<中文>"}`，`unsupported` 多一个 `why`，打开过 rApp 的多一个 `"started":true`。写法不对（2）是命令行自己查出来的，和别的 rapp 命令同一个样子，多一个 `"page":null`；服务查出来的写法不对没有 `page`。不带 `--json` 时成功一行写 stdout，失败一行写 stderr。

## 6. 窗口这一边

- `ServiceMonitor.takeViews(show)`：主窗口起来（`runApp` 之后）才调。调了以后订阅带 `views` 和东家口令；断了重连时也带。`--cm` 不调，所以连接管理器不收。
- `showAsked`（`gui/lib/view/view_ask.dart`）：
  - 文件：先按 `shownKindOf` 算出 `shown`（和 `openCopy` 同一套判断）。在窗口里显示的：先把窗口带到前面（托盘「显示」那一步），再 `openCopy(view: openView)`，页面开在根 navigator 上（和点终端里的文件一样，叠在全景、会话上面），开了就回话。交给系统的：等 `openCopy` 跑完，没有程序能开、显示在文件夹里的回 `folder`，别的失败回 `failed`。
  - 网址：`openLink`。电脑上它交给系统浏览器，窗口不动。
- 应用锁锁着：照常打开（锁屏盖在所有页面上面），回 `locked`。

## 7. 安全

- 只认 http、https、file；别的 scheme 全拒（服务、窗口各查一遍）。
- 本机文件照 `res::check::denied` 的范围，再加服务自己的目录；不给开的地方连「有没有这个文件」都不说。
- 能运行的文件、文件夹不打开。
- 外部风险卡片：IPC 关口（`origin::gate`）只放行 `host_send`，`view` 和 `view_done` 都被拒，命令行退出 6。
- 只有东家口令的连接（rApp 自己的窗口）能收 view、能回 `view_done`：Host 沙箱和它开的程序只读得到 `ipc.token`，冒充不了窗口，也看不到别人让 rApp 开了什么。
- 能读到 `ipc.token` 的本机程序都能让 rApp 打开一个允许范围内的文件或网址。这和它自己 `open` 一下差不多，不另设门槛。
- 日志只记种类和结果代号，不记路径和网址。

## 8. 各平台

| | 文件 | 网址 | 窗口到前面 | rApp 没开 |
|---|---|---|---|---|
| macOS | 阅读页（WKWebView）/ 查看器 / 默认程序 | 系统浏览器 | 窗口自己 `show`+`focus`；macOS 不让后台程序自己抢前台，所以命令行在窗口回话后再跑一次 `open -b com.rapphub.rapp`（等于点 Dock 图标） | 命令行 `open -b com.rapphub.rapp`，等窗口订阅 |
| Windows | 阅读页（WebView2，0.15.294）/ 没有 WebView2 用查看器 / 默认程序 | 系统浏览器 | 命令行先 `AllowSetForegroundWindow(ASFW_ANY)`，窗口再 `show`+`focus` | 命令行按 `rapp` 不带参数时的办法找 `rapp-gui.exe` 启动 |
| Linux | 没有阅读页，Markdown 和文字用 Flutter 查看器；图片查看器；别的 `xdg-open` | 系统浏览器（`xdg-open`） | 窗口自己 `show`+`focus`，桌面环境让不让到前面不保证 | **不自动打开**：报 8「这台电脑上要先自己打开 rApp」。无界面 Linux 包没有窗口，总是 8 |

沙箱里（比如 Host 的沙箱）`open` 跑不了：窗口照样打开页面，只是可能不到前面；rApp 没开时报 8。

## 9. 替东家定的

1. 电脑上的网址交给系统浏览器，不做电脑上的内置网页窗口（§1）。要做的话是另一件事。
2. rApp 没开就替用户打开（Mac、Windows），`--no-start` 可以不开；Linux 不开。
3. 收相对路径（按命令所在目录补全）。
4. 能运行的文件、文件夹直接拒，不像点终端里的文件那样在文件夹里显示。
5. HTML 文件在电脑上交给系统浏览器（照 SF-261228-01 的规则）。

## 10. 测试

- `rust/cli/src/view.rs`：参数、相对路径补全、退出码表、回话怎么变成退出码和那一行字、只有在窗口里显示的才带窗口到前面、`rapp --help` 里有这条。
- `rust/service/src/view.rs`：网址、拒掉的 scheme、路径和 file:// 网址、不在和不是文件、不给开的地方（含链接进 `local/`、服务自己的目录）、转交和回话、窗口不回话、窗口晚到。
- `rust/service/src/origin.rs`：外部风险卡片拒 `view`、`view_done`。
- `rust/testkit/tests/view.rs`：真服务里，没窗口报 `no_window`；只有 `ipc.token` 的连接收不到 view、回不了 `view_done`；窗口收到目标、回话成为命令行的回复；只回一次；拒掉的目标窗口听不到；窗口晚到也等。
- `gui/test/view/view_ask_test.dart`（widget）：Markdown 进阅读页、窗口到前面；没有阅读页用查看器；图片；应用锁；交给系统、显示在文件夹、失败；网址交给系统浏览器、窗口不动；拒掉的网址、不在的文件、能运行的文件。
- `gui/test/service_client_test.dart`：`takeViews` 以后带 views 和东家口令订阅，收到 view 交给窗口，回 `view_done`；窗口出错回 `failed`；重连时照样订阅。

## 11. 留给以后

- 电脑上的内置网页窗口（如果东家要）。
- `--on` 别的设备：先在那台设备上取文件，再在这里打开。
- Linux 上自动打开 rApp。
