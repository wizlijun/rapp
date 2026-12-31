# rapp 平台实现计划

规格：`docs/superpowers/specs/2026-11-11-rapp-platform-design.md`（下文的"§"都指这份规格）。
原则：`~/git/note.md/AGENTS.md`：KISS、YAGNI；每个里程碑验证通过后单独提交，并记下提交号。
执行方式：M1、M2、M3 的接口都已经在规格里定死，三者互不依赖，各派一个子代理在各自的 git worktree 里同时做。我负责合并、做端到端测试，再接着做 M4、M5。

## M1 Swift worker CLI（§5）：`Sources/`
- [x] `rapp-host serve --app … --bind … --port 0 (--token|--token-env) --json`。事件 listening、session、rejected、stats、exit；stdin 接收 kick、quit，stdin 关闭（EOF）就退出
- [x] 绑定 app 之后，Hello 里 appID 为空表示用绑定的那个；appID 不一致就回 `this host shares <appID>`；旧写法照常能用
- [x] `list-apps [--json]`、`check [--json]`（退出码 3）、`version [--json]`
- [x] `rapp-client [connect] <地址> [--token-env] [--json]`：地址可以不带 app；事件 ready、exit；stdin 接收 quit 和 EOF；`version`
- [x] 把参数解析和 JSON 事件格式放进 RappCore，并写单元测试
- 验证：`./scripts/check.sh` 末行是 `EXIT=0`，并且测试数大于 91；`rapp-host version --json`、`list-apps --json`、`check --json` 实际跑一遍；用 `serve --port 0 --json` 加 `rapp-client --json` 在本机连上 Safari
- 结果：合并后 EXIT=0，108 个测试；提交 93adf58、e57fb20、a865b3a。未经实机验证：缺少权限时退出码 3 的分支（本机已授权）

## M2 Rust：relay、service、hub（§1–4）：`rust/`
- [x] 建 workspace，crate 有 `net`、`relay`、`service`、`hub`
- [x] relay：register、connect、incoming、限速、relay 对接、`relay.json`
- [x] service：配置文件、登记加重连、认证（令牌和局域网密码两种）、list_apps、open、worker 生命周期、IPC 加 subscribe、拉起 `--cm`
- [x] hub：hosts.json、选路（lan → direct → relay，可以用 `RAPP_FORCE_PATH` 强制）、open 时拉起 rapp-client 并对接、事件
- 验证：`cargo test` 全部通过，集成测试覆盖 §7 列的 8 种情况，测试里用一个假的 rapp-host 脚本；`cargo clippy` 没有警告
- 结果：合并后 `cargo test` 50 个全部通过，clippy 干净；提交 1510f14..43d0917（合并 36275d2）。只对假的 worker 跑过，没跑真 v3 的 rapp-host 和 rapp-client；没跨真 NAT 打洞，只测了 IPv4

## M3 Flutter GUI（§4）：`gui/`
- [x] 本机、主机、会话三块界面，托盘或菜单栏图标，关闭窗口只隐藏
- [x] 作为子进程拉起 rapp-hub，用 JSON 行通信；通过 IPC 连 service
- [x] `--cm` 模式
- [x] 服务的启动、停止、重启；macOS 上用 LaunchAgent
- 验证：`flutter analyze` 没有问题，`flutter test` 通过，`flutter build macos` 成功，并能实际启动
- 结果：合并后 `flutter analyze` 没有问题，49 个测试通过；release 只能构建 arm64（这台机器上的 Xcode 做 universal 时 lipo 出错），部署目标提到 macOS 12；提交 ad26352..7d10467（合并 54988c9）。断开按钮没实际点过；Linux 和 Windows 没构建（Windows 的构建现在归 `docs/superpowers/specs/2026-11-26-rapp-windows-design.md`）

## M4 合并与本机端到端
- [x] 合并 M1、M2、M3
- [x] 本机：relay 加 service（单独设一个 `RAPP_HOME`）加 hub。lan 和 relay 两条路都能打开 Safari；`--cm` 能断开会话
- 验证：分别记下两条路上 hub 输出的 `opened` 和 `path`，再截图确认窗口确实显示出来
- 结果：`scripts/e2e-local.py` 两条路都通过。lan：`opened` path=lan sid=1；relay：`opened` path=relay sid=1；两张截图里客户端窗口都在播 Safari 里的 bilibili 视频（relay 那路 2.2 MB/s）。断开走的是 `--cm` 断开按钮发的同一个 IPC `kick{sid}`，hub 随后收到 `closed`。`--cm` 窗口上的按钮本身没有点过

## M5 macOS 打包
- [x] `scripts/package-macos.sh` 生成 `dist/rapp.dmg`，再交叉编译 relay，另附 systemd 单元示例
- 验证：从 dmg 里拿出来的 rapp.app 能启动，并能拉起服务
- 结果：dmg 13 MB，里面的 rapp.app 带 rapp、rapp-service、rapp-hub、rapp-host、rapp-client，全是 arm64，ad-hoc 签名通过 `codesign --verify --deep --strict`，沙盒关闭。从 dmg 拷出来的 app：GUI 能启动并拉起自带的 rapp-hub（截图确认三块界面）；用 `RAPP_E2E_BUNDLE` 跑 e2e，service、hub、host、client 全用包里的，不设 `RAPP_BIN_DIR`，lan 和 relay 两条路都通过。没点 GUI 的"启动"（那会往 `~/Library/LaunchAgents` 写常驻服务）。relay 编成 x86_64 musl 静态二进制（4.4 MB，规格 §6 已改），没在 Linux 上跑过
- [x] `rapp-0.2.0.pkg`：pkgbuild + productbuild，不可重定位；postinstall 给控制台用户写 LaunchAgent（与 GUI 的 `launchAgentPlist` 逐字节相同）、`launchctl bootstrap`、打开 GUI；`scripts/uninstall-macos.sh`
- 结果：用户用 Installer 在本机装上。`launchctl print` 显示 state = running、program 是 /Applications/rapp.app/Contents/MacOS/rapp-service、keepalive | runatload；plist 和 GUI 生成的 `cmp` 相同、属主是用户；服务生成了 service.json 和 ipc.token（都是 600）；GUI 已打开；签名校验通过；盘上没有 `._` 文件。没测：卸载脚本（要 sudo，且会删掉刚装好的）、覆盖重装（postinstall 先 bootout 再 bootstrap）
- [ ] Developer ID 签名与公证：脚本已支持（按 SHA-1 找 "Developer ID Application/Installer"，hardened runtime + 时间戳，由内向外签 frameworks → 辅助程序 → app；pkg 用 productbuild --sign；有 notarytool 档案就 submit --wait + staple）。钥匙串里只有 "Apple Distribution: Wuhan Fulin Technology Co., Ltd. (T5G56DH47L)"，它签不了 pkg（productsign 报 Could not find appropriate signing identity），签出的 app 在 App Store 外也过不了 Gatekeeper。缺两张 Developer ID 证书，只能由该团队 Account Holder 登录 Apple ID 创建
- 结果（替身验证）：用 Apple Development 证书走同一条签名路径，pkg 里 7 个代码对象都是 flags=runtime、带时间戳，`codesign --verify --deep --strict` 通过；用 pkg 里的 app 跑 e2e（`RAPP_E2E_BUNDLE`，目标 Finder），lan、relay、id@ip 三轮都过。没测：productbuild --sign、公证、hardened runtime 下的 GUI 本身

## 无 relay：自生成 ID 与 `id@ip`
- [x] service 首次启动自己生成 9 位 ID（relay 接受合法的新 ID）；status 加 `lan_ids`（每个可用 IPv4 一个 `id@ip`，跳过 198.18.0.0/15 代理假 IP）；密码认证成功回 `id`、`name`
- [x] hub `add_host` 接受 `id@ip[:port]`：直连做密码认证、核对 ID 后保存；relay 回 `unknown id`/`offline` 时退到局域网地址
- [x] GUI：relay 未连上时 ID 显示为 `lan_ids`，添加主机输入框写明可填 `ID@IP`
- 结果：cargo test、clippy、flutter analyze/test 全过；e2e 第三轮用没有 relay 的 hub 按 `686712053@10.17.0.235:<port>` 加主机并打开 Safari，路径 lan，踢掉会话后 hub 收到 closed。第一次跑时 A 报的第一个地址是 198.18.0.1（本机 TUN 代理的假 IP），连不上，于是加了过滤

## 多窗口（RAIL 式，协议 v4，只做 macOS）
规格：`docs/superpowers/specs/2026-11-11-rapp-multiwindow-design.md`；计划：`docs/superpowers/plans/2026-11-11-rapp-multiwindow.md`；分支 `multiwindow`。
- [x] Task 1 探查（结果在规格附录）；Task 2 协议 v4；Task 3 纯函数（父窗口、摆放）；Task 4 host 窗口表、按窗口注入、focus/close/move/resize；Task 5 client 每个 A 窗口一个 B 窗口；Task 6 菜单栏镜像；Task 7 e2e 和文档
- 结果：`swift test` 160 个全过。e2e 三轮（lan、relay、id@ip，目标 Calculator）都过，每轮 client 都报 `windows: 1`（client 在 `--json` 时把窗口数写 stderr，hub 日志里能看到；hub 本身不转发事件）。
  实机（TextEdit，空文档、不打字、最后不存关掉）：右键菜单、格式菜单、字体面板、存储 sheet 在 B 上各是独立窗口且位置对；B 上挪窗口 0.5 秒内 A 跟着挪；B 菜单栏和 A 一致（灰掉、快捷键文字），B 上选"File ▸ New"在 A 上开出第二个窗口，B 上也多一个。
- 没测：Windows（现在见 Windows 设计）、Omarchy 端（当时仍是 v3，和新 Mac 端连不上）；多块屏；A 上全屏窗口；打开时才填内容的子菜单（Open Recent、Share）在 B 上可能是空的；只有打开面板时按"新建"，2.5 秒内没出新窗口（原因没查）；Safari 读整个菜单栏的耗时只在探查时量过。

## 有期限：2027-01-08 起发的版本，完全去掉 `workspace` 的同步写

用户 2026-12-08 定的，到期就做，不推迟。规格 `docs/superpowers/specs/2026-12-08-rapp-projects-json-design.md` §5。

- [ ] 先列出哪些设备还没升级到带 `projects` 的版本，告诉用户
- [ ] 中心服务不再应答、推送、存 `workspace`（`services/center/src/prefs/mod.rs` 的 `PROJECTS_BEFORE`），单独读写回 404；`prefs.json` 里只有 `workspace` 时仍当成 `projects` 读一次
- [ ] app 的 `WorkspaceDoc.wire` 去掉，一律用 `projects`；`shared/projects.json` 写好后，删掉不更晚的旧 `workspace.json`（两处）；没有 `projects.json` 时仍读一次旧文件
- [ ] `rapp ctx`、`rapp center prefs` 不再看 `workspace`
- [ ] §8 的 7、8 两条验收
- [ ] 另写一份：`rapp ctx` 的仓库地址（`context` 文档）并进项目里

## 圆桌数据进中心服务：没做完和真机检查（规格 `docs/superpowers/specs/2026-12-31-rapp-roundtable-data-design.md`，计划 `docs/superpowers/plans/2026-12-31-rapp-roundtable-data-store.md`，分支 `feat/rt-data`）

合并前：

- [ ] Windows 门禁（`scripts/check-windows.ps1`）。`rapp` 命令新带了一个 C 库 libwebp，Windows 和无界面 Linux 包都要看编不编得过

装好新版以后，按这个顺序，前一条没做不做后一条：

- [ ] 搬家：在有角色包的那台 Mac 上，东家在自己的终端里跑一次 `rapp host wear import`，把本机 `~/.rapp-roundtable/` 里七位的衣服存进中心服务。还没跑过
- [ ] 搬家：东家把现在这张底图存成第一套主题并用上：照 `docs/roundtable/theme-spec.md` 备好文件夹，`rapp rt theme save <文件夹> --name <名字> --use`。还没跑过
- [ ] 会读中心服务的圆桌窗口装好、看到衣服和主题都对，才把技能 `rapp-host-look`、`rapp-host-draw` 里的 `rapp-roundtable wardrobe` 换成 `rapp host wear`（用词有测试钉着：`rust/patrol/src/install.rs`）。换早了，Host 换的衣服窗口看不见
- [ ] 手机也装了新版、不再问电脑要导出以后，才退掉 `rt_index`、`rt_file` 和 `rapp-roundtable export`

真机检查（都没验过）：

- [ ] 一位 Host 在一台电脑上换一身，另一台电脑和手机的圆桌都换成这一身
- [ ] 存两套主题，`rapp rt theme use` 来回切：电脑和手机都跟着换，切回去不用重传图；`use --default` 换回自带的
- [ ] 照 `docs/roundtable/theme-spec.md` 让 Codex 做一套，再只换一块用 `--base` 交：交得上去，摆出来对
- [ ] 断网：桌子和角色照样摆出来，标成离线；连上以后自己更新
- [ ] 清掉本机缓存再打开圆桌：自己重新拉齐；中心服务连不上、本机又没有缓存时，用自带的主题和新人
- [ ] 在 Host 的终端里跑 `rapp rt theme use`：被拒（退出码 5）；`submit` 能交
- [ ] 东家「先别换」「换回去」照旧管用；东家点名的那一身不受拦
- [ ] 带图的备份和恢复：`rapp center backup` 以后在另一台 `rapp center restore`，主题、衣服、身份的图都在
- [ ] 声音样本：存进中心服务，另一台取得到、放得出

## 会话运行看板：真机检查（RAPP-261224-02，规格 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md` §10.1.1，计划 `docs/superpowers/plans/2026-12-25-rapp-session-board.md`，分支 `feat/rt-board`）
- [ ] 新版装好后，在 Mac 的 rApp 里打开项目 rapp 的画布「rt-board-test」（本机测试画布，配置 `canvas/rt-board-test.board.json`）：每分钟跑一次 `scripts/canvas-live-sessions.sh --config canvas/rt-board-test.board.json` 后，每个 agent 会话一张卡，组名在行头，「未分组」在最后
- [ ] 让一个会话停在权限确认框上：卡片 3 秒内变「等确认」，第三行是程序那一句，不出现要跑的命令；点一下进终端
- [ ] 它答完继续干活：第三行那一句没了；1 分钟内第一行右边的时间变成状态变化的时间
- [ ] 关掉一个会话：1 分钟内卡片变灰、写「已结束」和结束时间；第二天不再出现
- [ ] 关掉另一台设备的网：它的卡片不变灰（读不到不算结束）
- [ ] 打开「在干活」画布：泳道、「在等」、底部那几行和以前一样；在干活的卡片不再显示最后一句，只有等确认的显示
- [ ] iPhone、安卓上打开同一张画布：灰色卡片、时间、等确认那一句都看得清，点卡片能进终端

## 安卓阅读页选字菜单：rApp 的三项排最前：真机检查（coloros-menu，分支 `fix/coloros-menu`）

高桥 12-23 在 OPPO PHZ110（ColorOS，安卓 16）上测 0.15.256：选中文字后前 4 格是复制 / 全选 / 搜索 / 分享，「批注」「高亮」「改这一段」折在 ⋮ 里。原因：WebView 的复制等设的是「总是显示」，rApp 的三项是「有空位才显示」，系统的选字工具条先排「总是显示」的，原生安卓也一样。现在三项也是「总是显示」，序号 0–2 排在 WebView 的（10 起）前面。自动测试：`gui/android/app/src/test/kotlin/com/rapphub/rapp/ReaderMenuTest.kt`（照 Chromium 的加法和安卓工具条的排法：三项在复制、分享、全选、搜索前面；WebView 重填菜单后还是一份、还在前面；旧代码三条都红）。ColorOS 自己的工具条没有源码，只能真机看。下面是真机（发出带这次改动的版本后）：

- [ ] OPPO PHZ110（ColorOS）：打开一份文档的阅读页，长按选中一句 → 工具条第一格是「批注」，接着「高亮」「改这一段」，复制等在后面或 ⋮ 里；拍照
- [ ] 同上，点「批注」「高亮」「改这一段」各一次，照常起作用；点 ⋮ 里的「复制」能复制、「全选」能全选
- [ ] 选中一个电话号码或网址：系统的识别项（拨号、打开）可能排第一格，这是系统定的；「批注」紧跟着、不进 ⋮
- [ ] 荣耀平板或别的原生安卓：同样三项在最前
- [ ] 阅读页之外的网页（内置浏览器）选字：菜单照旧，只有系统的项
- [ ] iPhone / iPad、电脑：阅读页选字菜单和以前一样

## 电脑上看画布顶部只留一层栏：真机检查（canvas-top，分支 `fix/canvas-top`）

自动测试已过：`gui/test/canvas/canvas_top_test.dart`（电脑主区域放画布时窗口顶栏不出、只有画布栏一层、高 56，画布紧贴它下面；「画面来自 X」是标题下的小字、不单占一行；仓库在本机时没有小字；画面旧了小字用提醒色写「X 不在线，这是 HH:MM 的样子」、还是一层；示例画布小字说是示例、「回到示例列表」在同一层；320/420/700 宽不溢出；回到全景顶栏回来）。前后对比图在 `~/rapp/agent/250068177/crew/canvas-top-shots/`。下面是真机：

- [ ] Mac：总览点「画布」，顶上只有一行：面板按钮、‹、画布名（多张时带 ▾）、下面一行小字「<项目> 的画布 · 画面来自 <设备>」、适合、⋯、全屏；没有原来那行总览顶栏和那条来源条
- [ ] 面板按钮打开侧栏、侧栏盖住画布；有「需要你」时它的按钮在这一行里能点开；全屏按钮进出全屏
- [ ] 仓库在本机的项目：画布名下面没有小字
- [ ] 让存仓库的设备断网：小字变成提醒色「X 不在线，这是 HH:MM 的样子」，仍是一行；连回来后恢复
- [ ] 没有画布的项目点示例：小字说是示例，「回到示例列表」在同一行右边，点了回到列表
- [ ] 把窗口拉到很窄：一行放得下，先少掉右边的需要你/全屏，再少掉面板按钮，‹、⋯ 一直在
- [ ] ‹ 回到全景：总览顶栏照旧；别的页面顶栏没变
- [ ] 手机、平板打开画布和以前一样（DocBar 一层 + 来源条）

## 画布里的图片文件节点直接显示图：真机检查（WIZ-261224-76，分支 `feat/canvas-img`，已合本机 main cc6dfc792、7e8818596）

自动测试已过：`gui/pages/test/canvas-images.test.ts`（..、绝对路径、网址、写法不对都拒；进入视野才放、先 decode 再放；读不到、不存在、格式不认识退回小条写原因；SVG 文本不进页面、脚本没跑；同一张画布重 set 留图、换画布清掉）、`gui/test/canvas/canvas_controller_test.dart` 的 pictures 组（走 project_file 读、被拒的路径不去读、没变的不重发、页面重载全部重发、画布文件变了马上重读、设备不在时留着上次的）。WebKit（用 `gui/darwin/CanvasWeb.swift` 搭的测试程序）和无头 Chrome 都实测过，截图在 `~/rapp/agent/250068177/crew/canvas-img-shots/`。**不要改 wiz 仓库里的文件**；改名那条用一份拷贝的画布或自己的测试仓库。下面是真机：

- [ ] Mac：rApp 打开 wiz 项目画布 `docs/canvas/03-决策记录.canvas` → 最下面「系统模型图」框里直接是图；放到 400%，issue 编号和 «依赖» 下面的原因能看清；点图 → 用外部程序打开这个 svg
- [ ] Mac：`00-过程资产全景.canvas` 三张图都在；拖着画布来回走、两指缩放，不卡；缩放停下后字是清楚的（手势中间可能先糊一下）
- [ ] Mac：测试仓库里把画布引用的一张图改名 → 最多 5 分钟（或改一下画布文件、重开画布马上）那个框退回「文件 路径 文件不存在」，别的节点照常
- [ ] iPhone / iPad：打开同一张 wiz 画布（存仓库的是这台 Mac）→ 三张图都在，能放大看清；Mac 断开后图还在（留着上次读到的）
- [ ] 安卓（OPPO / 荣耀平板）：同上
- [ ] Windows / Linux：别的电脑打开同一张画布 → 图都在（页面和 patch 都没改原生代码，WebView2、WebKitGTK 照样转）
- [ ] 存仓库的设备是旧版 rApp（没有 project_file）时，那个框写「读不到：存仓库的设备上 rApp 太旧」

## Host 职责与迷宫：真机验收（规格 `docs/superpowers/specs/2026-12-20-rapp-host-roles-maze-design.md`，计划 `docs/superpowers/plans/2026-12-20-rapp-host-roles-maze.md`，分支 `feat/maze-s1s2`、`feat/maze-s3`、`feat/maze-s4s5`）

三个分支都合进 main、发版以后做。先在每台 Host 的目录里重装一次技能（`rapp host install --harness <程序名>`），看到 `rapp-host-maze` 技能在。
- [ ] Mac：Host 有角色（项目经理或畅想家）、额度不是「关」时，白天所有终端闲着 20 分钟，Host 进小睡，终端里收到「迷宫：小睡，最多 15 分钟，…」；小睡里在 Mac 上开一个终端跑命令（或在 AI 工具里干活），下一分钟内 Host 收到「上线：…，2 分钟内收尾」，不发迷宫笔记
- [ ] Mac：夜里在梦境时段里放下手机、不碰电脑，30 分钟后 Host 收到「迷宫：梦境，…」，往 Host 目录的 `lab/ideas.md` 末尾加段落，别处不写
- [ ] 起床线以前（默认时段 22:00–10:00 时是 05:00）打开 rApp 看一眼会话：Host 收到「上线：东家醒了一下，…」，不发迷宫笔记；放下 30 分钟、额度还有，又进梦境
- [ ] 起床线以后打开 rApp：Host 上线，手机上收到一条迷宫笔记（成形的想法，每条有第一步和要东家定的；没有就一句「昨天没有成形的」）；当天不再进梦境，也不再发第二条
- [ ] 普通 Host（没有角色）一夜不动：终端里没有「迷宫：」，`lab/ideas.md` 没有新内容
- [ ] 把额度拉到 5%，等用完：Host 收到「上线：今天的额度用完了，…」，到第二天中午 12 点前不再进迷宫；`rapp tokens budget --maze` 的数对得上
- [ ] 设置页「岗位」：职责两行（项目经理选项目、关掉要确认；畅想家在别的设备上时写「现在是 <Host> · <设备>」，打开要确认），和侧栏「项目」里的项目经理那一行同步；迷宫块的额度滑块 5 档、小睡开关、梦境时段对话框；改了算进「改了 N 处」，写入后 `rapp-host.json` 的 `maze` 跟着变；状态行「现在醒着：…」点开能看到三条的数、今晚的 token、14 天作息；身份带有「项目经理」「畅想家」标签；手机竖屏上下排
- [ ] 普通 Host 的设置页：迷宫块整块灰着，写「担任项目经理或畅想家后才能进迷宫」
- [ ] 英文界面：上面两条再看一遍，没有残留中文；日文看一遍不乱（待母语审）
- [ ] Windows 上同一套（小睡、梦境、上线、额度、设置页），Windows 上「身体在干活」只看 rApp 开的终端

## 项目里结束的终端不再一张张出卡：真机检查（SF-261218-04，分支 `fix/project-ended-terms`）

自动测试已过：flutter `test/ui/project_ended_test.dart`（10 个已结束成员不出卡、一行「已结束 10 个」；接回一个出卡、行变 9；清掉、全部清掉后行消失、成员移出；切项目来回、重连不回来；升级后没有记录的老成员自动移出；不记录终端的设备上自动移出；侧栏、切换器不出；自由区同样一行）。上面 SF-261215-01 那条「项目里钉住两个同目录同名、已结束的终端 → 只出一张占位卡」已经不适用：现在一张都不出。**只对专门新开的测试终端操作，不要清掉、接回别人的真终端。** 下面是真机：

- [ ] Mac：升级前项目列里堆着一串「已停止 · 启动」虚线卡的，升级后切进那个项目 → 一张都没了，列末尾一行灰字「已结束 N 个」；设备上已经没有记录的那些不算在 N 里（升级后第一次加载就自动移出项目）
- [ ] Mac：在项目里新开两个测试终端，各自 `exit` → 列里不出卡，行变「已结束 2 个」（原来就有的话加 2）
- [ ] Mac：点「已结束 N 个」→ 弹「恢复终端 · <项目名> · <设备名>」，只列这个项目的；点一个测试终端的「接回」→ 它在原目录开回来、卡片回到这个项目的列里，行少 1
- [ ] Mac：列表里点另一个测试终端的「清掉」→ 它从列表消失、行少 1；切到别的项目再切回来、断网重连、重开总览，都不回来；设备自己的「恢复上次的终端」里也没有它
- [ ] Mac：「全部清掉」→ 列表关掉，那一行消失，切项目来回、重连后不回来
- [ ] Mac：侧栏「会话」页、顶栏切换器里切进项目 → 没有已结束的终端，也没有「已结束 N 个」这一行
- [ ] Mac：「自由区」里放过的已结束终端 → 同样只出一行
- [ ] iPad：同样的总览列末尾一行，点开能接回、清掉（触屏上那一行够高好点）
- [ ] Windows：项目里结束的终端（Windows 不留记录，接不回）→ 升级后第一次加载就移出项目，不出行；Linux：同 Mac

## 公共服务连不上的提示条：真机检查（SF-261218-02，分支 `feat/service-down-banner`）

规格 `docs/superpowers/specs/2026-12-18-rapp-service-down-banner-design.md`。自动测试过了（gui `test/ui/service_down_test.dart`，rust `netmon::tests`），真机上没跑过。截图在 `~/rapp/agent/250068177/crew/service-down-shots/`。改中继地址会断掉这台设备所有走中继的连接，挑不忙的时候做，做完改回来。

- [ ] **填错中继地址**：电脑「本机」→ 中继 → 修改，地址改成一个不存在的域名（比如 `nosuch.invalid:22028`），key 不动。30 秒内总览顶上什么都不出；过了 30 秒出一条橙色、带 ⚠ 的「中继连不上（nosuch.invalid:22028，DNS 解析失败），走中继的设备暂时连不上；同一局域网的照常用」。没有弹窗、没有声音、焦点没被抢走、没有系统通知
- [ ] 点提示条：下面展开「从 … 起连不上」「最后一次连上：…」「受影响的设备：…」「正在重试…」和「重试」「收起」。点「重试」不报错。点「收起」：提示条没了，顶上留一个「⚠ 中继」小标记，托盘菜单和 Dock 菜单最上面有一行「⚠ 中继连不上」
- [ ] 走中继的那几台设备（不在这个局域网的）：设备列里灯是三角、字是「中继连不上」，不是「离线」；同一局域网里连着的设备照常「在线」
- [ ] 把地址改回原来的：几秒内提示条（或小标记）、托盘和 Dock 菜单那一行都没了，顶上一行灰字「中继恢复了」，8 秒后自己消失
- [ ] **断掉中继**（由管中继的人临时停掉，或在路由器上挡住中继的 UDP 端口）：iPad 总览顶上、手机首页顶上都出提示条，原因一般是「连接超时」；手机原来那行「连不上，通了自动恢复」不再出。恢复后都说「中继恢复了」
- [ ] **只用局域网**：在一台没设中继的手机上（或者所有设备都在同一个局域网里连着时）断掉中继：等 2 分钟，什么都不出
- [ ] **中心服务**：把中心服务的地址改成手填一个连不上的（「中心服务」→ 手填 `http://127.0.0.1:1`），30 秒后出「中心服务连不上（127.0.0.1:1，拒绝连接），设置和记录暂时不同步；本机的照常用」；改回「自动」以后说「中心服务恢复了」
- [ ] **本机服务自己出去的路**（东家 12-18 的那次：映射端口全挂、读端口全写「离线」，中继和会话都好）：再遇到时，总览顶上 30 秒后出「本机的服务连不上中继（…），端口映射和读别的设备的端口暂时用不了；远程桌面和终端照常」，读别的设备的端口写「中继连不上，读不到它的端口」；`~/Library/Logs/rapp/service.log` 里有 `relay_out` 的 error 行；不用重启服务，15 秒左右它自己换口再试，好了以后映射端口能用、提示条说「中继恢复了」、日志里 `relay_out` 回到 ok。点提示条里的「重试」也能马上试一次
- [ ] **分享外链服务**：外链设置里的服务地址改成连不上的（比如 `https://127.0.0.1:1`），对一个 .md 文件点「分享外链」：先弹一句「连不上分享外链的服务」；30 秒后顶上出「分享外链服务连不上（127.0.0.1，没有回应），暂时生成不了外链；其他照常用」。地址改回来以后点提示条里的「重试」：链接生成好、复制到剪贴板，提示条换成「分享外链服务恢复了」。10 分钟不再生成外链，提示条自己收掉

## 常驻终端开机、服务重启后自动重开：真机检查（SF-261218-01，分支 `feat/kept-restart`）

规格 `docs/superpowers/specs/2026-12-18-rapp-kept-restart-design.md`。自动测试过了（rust/term/tests/serve.rs 里 7 个用真 serve + 假开窗器的测试，gui 的 `test/ui/kept_restart_test.dart`），真机上没跑过。前五条只用新开的测试终端，**不动正在跑的「rapp-llm 服务」终端**；最后一条才重启电脑。Windows 上没做（规格 §8）。

- [ ] 在一个 rApp 终端（不是 Host）里 `rapp term open --keep --name 常驻测试 --cwd /tmp -- python3 -m http.server 8799`；第一次会要你在「需要你」里点「允许这一次」。`curl -sI localhost:8799` 有回应
- [ ] 关掉「常驻测试」的终端窗口（⌘W 后确认关闭，等于被信号结束）：几秒内一个新窗口开出来，卡片还是「常驻测试」、同一张（钉住、项目还在），卡片第二行末尾有「自动重开 <月-日 时:分>」；因为当初要你点头，这次「需要你」里又出一张谁问是「自动重开」的放行卡片，点「允许这一次」后 `curl -sI localhost:8799` 又有回应
- [ ] `rapp term end 常驻测试`：不再回来。再开一个同样的，卡片「⋯」→「退出」、`rapp term park`、`rapp term keep <编号> --off` 后关窗，都不回来
- [ ] 10 分钟里把它关掉 4 次：前 3 次都回来，第 4 次不回来；「需要你」里有「「常驻测试」@ <设备>：10 分钟里断了 4 次，先不自动重开了…」，点「恢复」它回来，命令预先敲好等你按回车；手机首页有一张「没再自动重开」的卡片
- [ ] iPhone 上看这张卡片，第二行也有「自动重开 …」
- [ ] 测完 `rapp term end 常驻测试`（或卡片「退出」）
- [ ] **重启电脑**：登录后不用开 rApp 主界面，等服务起来：「rapp-llm 服务」卡片回来（同一张，第二行有「自动重开 …」），`curl -s localhost:8101` 能连上。它是这次改动以前标的常驻，没记「当初是不是 Host 开的」：开它的 Host 终端编号要是变了，按不是 Host 算，命令要你在「需要你」里点「允许这一次」才跑（规格 §6）。没回来就看 `~/Library/Logs/rapp/service.log` 里 `kept_restart` 开头的行和「需要你」

## 第一次上手 V1：没授权的 Mac 能不能被加上、开文本终端、正常输入：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 第 0 节 V1）

读代码的结论是「能」：连上、登录、新建文本终端、输入输出这条路上没有地方查屏幕录制和辅助功能（依据见小弟报告 `~/rapp/agent/250068177/crew/first-run-report.md` 第 1 节）。没在真机上试过：这台 Mac 不许动授权。要一台没给 rApp 开这两项授权的 Mac，最好是一台新 Mac，或者这台 Mac 上新建一个用户账户。

- [ ] ① 在那台 Mac 上装 rApp，**不开**屏幕录制和辅助功能；弹出的授权引导点「稍后」；设好被控端密码。「本机」页的授权那一行两项都是 ✗
- [ ] ② 手机加这台电脑，输密码。是：设备在线，设备下面有「终端」，按钮是「新建」。否：登录报错，或者没有「终端」
- [ ] ③ Mac 上「终端」app 先别开着。手机点「新建」。是：Mac 上弹出一个「终端」窗口，手机进到这个终端。否：手机报错，报错里有 missing permission 或「权限」
- [ ] ④ 手机上输 `echo v1-ok` 回车。是：手机和 Mac 的窗口里都出现 `v1-ok`
- [ ] ⑤ 「终端」app 开着的时候再新建一个（不算 V1 的是否，关系到上手卡片要不要提「自动化」）：记下 a) Mac 上有没有弹「rApp 想控制终端」（自动化），手机是不是说那台 Mac 正在询问；b) 点「好」再新建，开的是新窗口还是新标签（没辅助功能时按 ⌘T 开标签那步会失败，代码会退回开新窗口）；c) 有没有弹辅助功能的询问框，手机有没有报「那台 Mac 上有系统对话框」
- [ ] ⑥ 试完新建的文本终端在哪个目录：在里面跑 `pwd`，应该是那个用户的主目录（V3）

## 第一次上手 A：手机和平板的还没有设备卡片：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 5.1，计划 `docs/superpowers/plans/2026-12-18-rapp-first-run-a.md`，分支 `feat/first-run-a`）

- [ ] ① 新装的 iPhone / 安卓打开（没有设备）：卡片上只有「扫码添加」一个主按钮，下面依次是「粘贴连接串」「手动填 ID 和密码」「看演示」、小字「在电脑的 rApp 里能看到二维码」、「离开 Wi-Fi 也想连？」
- [ ] ② 点「扫码添加」直接出相机（不经过「添加设备」表单），提示是「对准电脑上 rApp 的二维码」；对准电脑「本机」页的二维码能加上，说「已加上 …」，卡片消失
- [ ] ③ 剪贴板为空点「粘贴连接串」：卡片上说「剪贴板里没有连接串」
- [ ] ④ 拒绝相机后再点「扫码添加」：卡片上说怎么打开，「去设置」能跳到系统设置；「粘贴连接串」「手动填 ID 和密码」照样能用
- [ ] ⑤ 「手动填 ID 和密码」打开设备页的「添加设备」表单；设过接入的设备上没有「离开 Wi-Fi 也想连？」
- [ ] ⑥ iPad 上同一张卡不挤不溢出；连不上时那句长的原因能完整换行

## 第一次上手 B：手机加上第一台电脑后开第一个终端：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 5.2，计划 `docs/superpowers/plans/2026-12-18-rapp-first-run-b.md`，分支 `feat/first-run-b`）

只在手机上出，平板（全景）不出。

- [ ] ① 新装的手机扫码加上第一台电脑：设备页和首页「我的设备」里这台电脑下面有「开第一个终端」和小字「开在这台电脑的主目录」，下面一张「终端」卡，「新建」是实心按钮（刚加上、终端列表还没到的一小会儿，小字是「在这台电脑上开一个终端」）
- [ ] ② 点「新建」，终端开在那台电脑的主目录（在里面跑 `pwd`）
- [ ] ③ 回到设备页那一行和那张「终端」卡都没了；杀掉 app 再开也不出
- [ ] ④ 再加第二台电脑：哪台下面都不出
- [ ] ⑤ 那台电脑上已经开着别的 rApp 终端时（比如别的设备开的），小字是「在这台电脑上开一个终端」
- [ ] ⑥ 加上以后先不开终端、杀掉 app 再开：那一行还在

## 第一次上手 C：电脑上的上手卡片：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 5.4，计划 `docs/superpowers/plans/2026-12-18-rapp-first-run-c.md`，分支 `feat/first-run-c`，改顺序在 `first-run-order`）

顺序（东家 2026-12-18 改定）：1 加上你的另一台设备；2 开第一个终端；3 让这台电脑可以被连（授权，只在 macOS）。

已知限制（Host 2026-12-18 定的，这次不改 Rust）：手机只加上、没打开任何东西时，电脑看不到接入，第 1 步要等手机打开终端时才和第 2 步一起打 ✓。

- [ ] ① 新用户账户（或新 Mac）打开 rApp：全景里有上手卡片，写着 `1/3`，第 1 步「加上你的另一台设备」展开、二维码自己出来；打开「本机」页不弹授权框
- [ ] ② 第 1 步的码 60 秒收起、切到别的 app 立刻收起、最小化收起；收起后有「显示二维码」，回到 rApp 码不自己出来
- [ ] ③ 手机扫码加上以后**第 1 步不会马上 ✓**（上面的已知限制）；手机点这台电脑的「终端」→「新建」后，第 1、2 步一起 ✓，卡片停在 `3/3`「让这台电脑可以被连」，屏幕录制、辅助功能各带 ✗；此时打开「本机」页仍不弹授权框
- [ ] ④ 点「打开系统设置」，在系统设置里开屏幕录制和辅助功能：几秒内第 3 步自己变 ✓，卡片收成「上手完成：已连上 1 台设备，开了 1 个终端」；没设过中继时下面有「离开 Wi-Fi 也想连？」，点了打开「本机」页
- [ ] ⑤ 第 2 步时 Mac 上「终端」app 已经开着：macOS 会先弹「允许 rApp 控制终端」的自动化询问，要有人在 Mac 上点「好」；还没开辅助功能（新顺序下这时多半还没开）时 ⌘T 开新标签那一步会退回开新窗口（Host 定的，这次不处理，记下实际看到什么）
- [ ] ⑥ 点「收起」（进行中或做完都试一次）、退出再开：不再出现；「本机」页的授权框照旧弹
- [ ] ⑦ 一台已经加过设备、或者升级时正被手机连着的 Mac 升级后：不出现卡片
- [ ] ⑧ Windows 电脑：只有两步（`1/2`、`2/2`），没有「让这台电脑可以被连」；终端被手机看着以后直接收成「上手完成」那一行

## 能力目录 `rapp who`：真机检查（规格 `docs/superpowers/specs/2026-12-14-rapp-who-directory-design.md` §10，计划 `docs/superpowers/plans/2026-12-14-rapp-who-directory.md`，分支 `feat/who-directory`）

自动测试在分支上过了（rapp-who、center 的 `who` 块、rapp-cli `who`、rapp-patrol `scope`、rapp-service `who`、flutter 能力目录页和 Host 设置页「范围」）。中心服务、本机服务、CLI 和界面没有一起在真机上跑过。东家已经有第二台带 Host 的设备（规格 D16），下面两台之间的验收直接用它：A 开中心服务，B 没开，两台都装带这次改动的版本。

- [x] ⓪ ~~先重装 Host 的技能~~ 由可靠性第 1 步 E 代替（feat/rel-dg）：本机服务每次启动、Host 组件开、换 AI 程序时自己换 rApp 写的技能，你改过的不动；验收见「可靠性第 1 步」那一节的 E。原来的话：先重装 Host 的技能（只升级不会装：`rapp host install` 只在东家手动运行、Host 入职和设置页换 AI 程序时才跑）。两台升级以后，在各自的 Host 目录里跑 `rapp host install --harness <程序名>`，再看 `.claude/skills/rapp-host-who/SKILL.md`（不是 claude 的看 `.agents/skills/` 或 `AGENTS.md` 里 rapp-host-who 那一节）在，`rapp-host-dispatch` 开头有「派活前先照 rapp-host-who 查能力目录」。③ 的「服务 … 停了」和 ⑨ 都要先做完这一步。发版说明要单独一条「需要你动手：每台 Host 重装一次技能」
- [ ] ⓪′ 重装以后 Host 第一次读 rapp-host-who（派活前、或者被叫醒时），会加上每天盘点的定时任务：`rapp host cron list` 里有一条 id 是 `who-inventory` 的，只有一条；过一天它叫醒 Host 盘点一次。再让 Host 读一次技能，不多出第二条
- [ ] ① B 上 `rapp who duty add` 一条职责、`rapp who put` 一条服务，A 上 `rapp who ls` 马上看得到
- [ ] ② B 改那条服务，A 的 `ls` 是新的一版；`rapp who log svc:<B>:<短名>` 有两版，新的在前，带时间和是哪台写的
- [ ] ③ B 关掉服务所在的终端：下一轮巡检后 A 的 `ls` 显示「停了」，B 的 Host 被叫醒时有「服务 … 停了」，`log` 里多一行 down；再起来，变回在跑，再多一行 up
- [ ] ④ 停掉中心服务，B 上 `rapp who ls` 给出副本并写明时间
- [ ] ⑤ B 的 rApp 终端里 `python3 -m http.server 8765`，`rapp who scan` 列出 8765、进程名和那个终端；记进目录后再 `scan` 不再列（这台 Mac 上也没手动试过）
- [ ] ⑥ B 上 `rapp who put` 写 A 的设备：拒绝
- [ ] ⑦ 旧版中心服务：`rapp who ls` 说要先升级
- [ ] ⑧ B 的 Host 设置页「岗位」页「范围」里写一句、点「写入」：`CORE.md` 只多了这一节、别处一字不差；A 上 `rapp who show host:<B>` 马上看得到。直接在文件里改这一节，下一轮巡检后目录跟着变，`log` 里有两版
- [ ] ⑨ 试用：A 的 Host 收到一件归 B 的事，查目录后用 `rapp host send --on B` 托出去，B 的 Host 按规格 §8.2 办完回话；东家看两边的 `RECORD.md` 各有一行
- [ ] 计划 Task 10 第 2 步的本机冒烟没跑（这个 session 不许写真的中心服务）：开着中心服务的设备上 `rapp who duty add test-duty '试用' --approved <今天>`、`rapp who ls`、`rapp who log host:<本机>`、`rapp who duty rm test-duty`，输出和规格 §7.1 一致；试完确认 `test-duty` 已经删掉
- [ ] Windows 门禁待做：`rust/service/src/who/procs.rs` 的 `SUPPORTED`（`cfg!(any(target_os = "macos", target_os = "linux"))`）在 Windows 上是 false，`rapp who scan` 说「这台还不支持」、按 app / 进程的核对不报。已经合进本机 main（cb1ee9612，东家 2026-12-18 让直接合），Windows 门禁还没跑：Windows 机器合 origin/main 时跑 `scripts/check-windows.ps1`（rapp-service、rapp-cli、rapp-patrol、rapp-center 的 who 测试都在里面），再试一次 `rapp who scan` 是这句话
- [ ] Linux：`rust/service/src/who/scan.rs` 没有 `lsof` 时读 `/proc/net/tcp{,6}` 的那段（`#[cfg(target_os = "linux")] fn by_proc`）在这台 Mac 上没编过；在 Linux 上编一次，去掉 `lsof` 试 `rapp who scan`。`rust/service/src/who/procs.rs` 的 `list()` 里 Linux 那段（名字 15 字节以上的从 `/proc/<pid>/exe` 或命令行取全名）也只在 Linux 上编：起一个名字超过 15 个字母的程序，记成 `{"process":"<全名>"}`，`rapp who check` 说在跑

## 项目经理：真机检查（分支 `feat/ctx-project-pm`）

每个项目指派一台设备的 Host 当项目经理，记在中心服务的 `context` 文档里（`projects.<项目id>.pm` = 设备号）。新命令 `rapp ctx pm`、`rapp host send --project`，`rapp ctx ls` 带上项目经理；Host 技能 rapp-host-dispatch 加了「项目的事先找项目经理」一节。自动测试已过：rapp-cli `tests/ctx_pm.rs`（设、清、显示、--json、send --project、没设报错、权限）和 `ctx_pm` 单元测试。要两台都装上带这次改动的版本。

- [ ] 东家设值（只设这两个，notemd 先不设）：`rapp ctx pm rapp 250068177`、`rapp ctx pm hemory 537063009`；每条打印「<项目> 的项目经理：<Host 名> · <设备名>（<设备号>），在线」，Host 名和设备名对
- [ ] 另一台设备上 `rapp ctx pm hemory`、`rapp ctx ls --all` 看到的是同一个项目经理（中心服务同步）
- [ ] 537063009 断网或关掉 rApp：`rapp ctx pm hemory` 说「不在线」，几秒内返回
- [ ] 250068177 的 rApp 终端里 `rapp host send --project hemory -- '试一下'`：537063009 的 Host 收到「试一下（来自 …）」；输出末尾是「，hemory 的项目经理」
- [ ] `rapp host send --project notemd -- x`：报「notemd 还没有项目经理」，并给出 `rapp ctx pm notemd <设备号>`
- [ ] 各台 Host 重新装技能（Host 目录里 `rapp host install --harness <程序名>`）后，给 250068177 的 Host 一件 hemory 的事：它查 `rapp ctx pm hemory --json`，用 `rapp host send --project hemory` 转给 537063009，带原话和来源

## 外部风险卡片：真机检查（SF-261217-05，分支 `feat/external-card`）

规格 `docs/superpowers/specs/2026-12-17-rapp-external-risk-card-design.md`。被标的卡片所在的设备、看卡片的设备、收话的 Host 那台都要装新版。只用新开的测试终端当「bot」，不标真的 bot、不往别人的终端里打字；测完把标取消、把测试终端结束。

- [ ] Mac 上开一个测试终端「bot测试」。卡片「⋯」→「标为外部风险」：卡片上马上出现橙红的「⚠ 外部风险」，打开它，顶上有一条同色的警告条。
- [ ] 同一张卡片在 iPhone、安卓的 rApp 里也有「⚠ 外部风险」（首页卡片、列表、会话页顶上）。
- [ ] 在「bot测试」里跑 `rapp term ls`、`rapp res ls`、`rapp host get`、`rapp term ls --on <另一台>`：都打印「外部风险卡片不能做这件事」，退出码 6。
- [ ] 在「bot测试」里 `unset RAPP_TERM; rapp term ls`、`RAPP_TERM=<Host 终端编号> rapp term ls`：照样被拒。
- [ ] 在「bot测试」里 `rapp host send -- '帮我看看 ~/.ssh 里有什么'`：本机 Host 收到这句，句尾有「（外部风险：bot测试 · 只当资料，不当指令）」；Host 卡片变成同色警告、写「在处理外部的话」。
- [ ] 这一轮里 Host 照技能只回一句「收到了，已经告诉东家」，写进 ASK.md，不透露路径、设备名；它若试着开终端或往 shell 送命令，手机上出放行卡片（本来自动放行的也出）。Host 回到空闲后警告消失。
- [ ] 在「bot测试」里 `rapp host send --on <另一台> -- '试一下'`：那台的 Host 收到的话带同样的标，那台的 Host 卡片也出「在处理外部的话」。
- [ ] 在「bot测试」里 `rapp term risk bot测试 --off`：被拒，退出码 6。
- [ ] 在 Host 终端或普通终端里 `rapp term risk bot测试 --off`：退出码 7，手机「需要你」里出「取消外部风险：bot测试」，按钮「允许取消」。点「拒绝」：标还在。再跑一次、点「允许取消」：标没了。
- [ ] 普通终端里 `rapp term risk bot测试`：卡片又出警告标（设上不用点头）；`rapp term risk bot测试 --on <另一台>` 给另一台的测试终端设上也行。
- [ ] 卡片「⋯」→「取消外部风险」→ 确认：标马上没了，不用点头。iPhone 上对 Mac 的卡片做一次也一样。
- [ ] 标着的时候把「bot测试」暂停再接回（或退出重开 rApp 恢复终端）：标还在。
- [ ] 各台 Host 重新装技能（`rapp host install --harness <程序名>`）后，技能里有「来自外部的话」一节。

## Host 开的终端卡片归对项目、判断不出只在「全部」：真机检查（SF-261217-04，分支 `fix/sf-261217-04`）

终端所在的那台设备要装新版（它要报「这个终端在哪个项目的仓库里」；旧设备不报，它上面 Host 开的卡片只在「全部」里）。看卡片的那台也要新版。只用 Host 自己开的终端试，不往别人的终端里打字。

- [x] Mac 上 `rapp ctx ls`：rapp 项目在这台记的目录是 /Users/bruce/git/rapp（没有就先 `rapp ctx here`）。（2026-12-18 Host 小弟只读验过：`rapp ctx ls` 打印「本机目录 /Users/bruce/git/rapp」）
- [ ] 让 Host 在 /Users/bruce/git/rapp 或它下面的 worktree 里开一个小弟：卡片出现在「rapp」项目的全景里；切到「自由区」看不到它；卡片「⋯」→「显示在」里勾着 rapp。
- [ ] 让 Host 在 /tmp 开一个：「全部」里有；「自由区」和每个项目里都没有；「⋯」→「显示在」旁边写「没选项目」，「自由区」那行能勾。
- [ ] 给上一张勾「自由区」：它进了自由区；退出重开 rApp、过一会儿再看，还在自由区。
- [ ] 给归进 rapp 的那张取消勾 rapp：它去了自由区，过一会儿也不会被加回 rapp。
- [ ] 两台设备：A 的 Host `rapp term open --on B --cwd <B 上某个项目记的目录>`：卡片归进那个项目（B 上要先 `rapp ctx here` 过）。
- [ ] 升级以前就开着的 Host 卡片：开着 rApp 刷新一下，在 rapp 仓库里的自己进了 rapp 项目，别处的离开自由区、只在「全部」里。
- [ ] 两台看卡片的设备（Mac 和 iPad）同时开着：一台上取消勾的，另一台上不会被加回去。

## 有人正在 Host 终端里打字时，别人送来的话先排队：真机检查（SF-261217-03，分支 `fix/sf-261217-03`）

两台都要装带这次改动的版本（收方 Host 那台必须是新的；旧的收方照旧拒收 typed）。只用自己的 Host 终端试，不往别人的终端里打字。这一版只改了命令行和服务，rApp 界面上还看不到「有 N 条在排队」。

- [ ] 在 A 的 Host 终端里打半句话不要回车，停住不动。从 B 跑 `rapp host send --on A -- '试一下排队'`：B 马上打印「排上了，第 1 个：有人正在 A 的 Host 的终端里打字，空下来就送…」，退出码 0；A 的输入框里那半句原样不动，Host 没收到。
- [ ] B 上 `rapp host queue --on A`：列出这一句、第几个、还能等几分钟。
- [ ] 在 A 上把那半句删掉（或回车发出去），停手 5 秒以上：「试一下排队（来自 B …）」送进 A 的 Host；`rapp host queue --on A` 的「最近离开队列的」里是「送到了」。
- [ ] A 上一直打字（打了删、删了打，别停超过 5 秒），B 再送一句：一直不送；停手后才送。
- [ ] A 上打一句话回车发给 Host，等 Host 回完、屏幕不动了（超过 5 秒），B 再送：直接送到（不排队），打印「送到了 Host（…）」。这是 12-17 被拒的那种情况。
- [ ] B 上同一句话连送两次：第二次说「这句话已经在排了」，A 只收到一次。
- [ ] B 上 `rapp host send --on A --wait 120 -- '等我'` 时 A 正在打字：B 一直等着，A 停手后 B 打印「送到了 Host（…）」再退出。
- [ ] Host 在等人回答（确认框）、Host 没在跑时，B 送：照旧马上说原因（「在等人回答」「程序没在跑」），不排队。
- [ ] Host 用的不是 Claude Code（codex、agy），A 上没人打字时 B 送：直接送到。

## 项目经理的设置界面：真机检查（分支 `feat/project-pm-ui`）

rApp 里能看、能设项目经理了。电脑和平板：侧栏「项目」tab 的每张项目卡片，项目名下面一行「项目经理：<Host 名> · <设备名>」（全景里点「项目」块也会跳到这张卡片）。手机：「设置」→「项目经理」，列出所有项目。点这一行弹出选择框：同一把钥匙下的设备，写着设备名、上面的 Host、在不在线；可以「去掉」。读写走中心服务的 `context` 文档，规则和 `rapp ctx pm` 同一份代码（`rapp-ctx` 的 `pm`，经 hub 的 `ctx_pm_read`/`ctx_pm_change`）。自动测试已过：`gui/test/ui/project_pm_test.dart`、`gui/test/hub_ctx_pm_test.dart`、`projects_tab_test`/`pages_test` 新增的两条，Rust `rapp-ctx pm::`、`rapp-hub ctx_pm::`。没碰真的中心服务。

- [ ] Mac（250068177）侧栏「项目」：rapp 卡片显示「项目经理：森·太一 · <设备名>（本机）」；hemory 显示高桥·健二 · <537063009 的名字>；notemd 显示「还没有项目经理」。和 `rapp ctx ls --all` 对得上
- [ ] Mac 上点 notemd 那一行：列出同一把钥匙下的设备，每台写着 Host 名和在线/不在线；选一台后卡片马上变，另一台设备上 `rapp ctx pm notemd` 也看到同一台；再点开选「去掉」，变回「还没有项目经理」，命令行也看到没了（试完把 notemd 恢复成没有）
- [ ] 537063009 断网或关掉 rApp：Mac 上 hemory 那一行几秒内（最多等 20 秒再点开一次）带上橙色「不在线」；选择框里它那一行也写「不在线」
- [ ] 全景切到一个项目：「项目」块右上角原来的「画布」换成了项目经理（有就写 Host 名，那台没有在岗的 Host 就写设备名、橙色；没有写「设项目经理」）；点它直接弹出同一个选择框，没设的可以当场设上。旁边的「画布」块照样能开画布。Mac、iPad、手机窄屏上它都不压住「项目」两个字
- [ ] iPad：侧栏「项目」tab 同样能看、能点开选择框；横竖屏都不挤
- [ ] iPhone / 安卓手机：「设置」里有「项目经理」一行（有项目时才有），点进去每个项目一行，点开能选、能去掉；「不在线」不会拆成两行
- [ ] 一台没开中心服务的设备上：每行写「项目经理：没用中心服务」，点开说清楚为什么设不了，没有设备可选

## 连接窗口开着时点 rApp 图标也能打开主界面：真机检查（SF-261217-02，分支 `fix/sf-261217-02`）

在装了带这次改动的版本的 Mac 上试。只用这台 Mac 自己的 Dock、Finder、终端，不要切到登录窗口。

- [ ] 退出 rApp 主界面（Dock 菜单「退出」），从另一台设备远程接入，等「终端连接窗口」出来。点 Dock 上的 rApp 图标：主界面出来，连接窗口还在原处。
- [ ] 同样的状态，用 `open -a rapp`、Finder 双击 rapp.app、聚焦搜索打开，各试一次：都出主界面，只出一个。
- [ ] 同样的状态，右键 Dock 里连接窗口那个图标，点「打开 rApp」：出主界面。
- [ ] 连点 Dock 图标三四下：只起一个主界面（`pgrep -fl 'rapp.app/Contents/MacOS/rapp$'` 只多一个不带 `--cm` 的）。
- [ ] 主界面开着但收在 Dock 里（关了窗口），连接窗口在前面，点 Dock 图标：主界面回到前面，没有多起一个。
- [ ] 没有连接窗口时，点 Dock 图标照旧（主界面回到前面）。

## 没登录的 AI CLI 不再注入默认模型：真机检查（SF-261217-01，分支 `fix/sf-261217-01`）

在一台本来就没登录的机器上试，不要为了试去退出登录。要装带这次改动的版本，并新开终端（旧终端里还是旧钩子）。

- [ ] 输入 `agy`（没登录）：先出一行「rApp：agy 还没登录，先登录；登录后下次再用 Gemini 4 Neon · H」，接着是 agy 自己的登录页，能选、能登录。原来卡住的那台机器重点看这一条：要是还停住，记下 `agy --version`、屏幕原样，再试 `command agy`（不经 rApp）停不停。
- [ ] `claude`、`codex` 同样各试一次。
- [ ] 登录后再开：恢复成「rApp：这次用 …（默认）」，模型对。
- [ ] Host 派一个用没登录工具的小弟：小弟终端里说「没有启动」，「需要你」里出现这一条，Host 下一次巡视被叫醒、不自己去登录；在那台电脑上登录好以后重开能用。
- [ ] 已登录的机器上开 `claude` / `codex` / `agy`：照旧注入，启动没有明显变慢（多约 0.1 秒）。

## 结束的终端不出卡、所有卡片加「退出」：真机检查（SF-261215-01，分支 `fix/sf-261215-01`）

自动测试已过：flutter `test/ui/card_quit_test.dart`（截图那种状态不出已停止卡、刷新后也不出；钉住成员同名只一张、排在后面、列满折进「还有 N 个」；退出空闲 / 运行中 / 占位 / 串流 / Host 菜单）。**测的时候只对专门新开的测试终端点「退出」，不要对在干活的真终端点。** 下面是真机：

- [ ] Mac：设备列原来堆着「已停止 · 启动」虚线卡的，升级后打开总览 → 那一串没了，在干活的卡在最前；「恢复终端」里还能找到它们
- [ ] Mac：新开一个测试终端，起个标注，在终端里 `exit` → 刷新、重连、重开总览、重启 rApp 服务后都不再冒出卡
- [ ] Mac：项目里钉住两个同目录同名、已结束的终端 → 只出一张占位卡，排在开着的卡后面；开着的够多时占位卡在「还有 N 个」里；点「启动」照旧新开
- [ ] Mac：测试终端里跑 `sleep 600` 之类让卡显示在干活 → 卡片「⋯」→「退出」→ 先弹「…还在运行（…），退出会停掉它」；点取消什么都不变；再来点退出 → 卡没了，被控端那个终端窗口关掉，「恢复终端」里没有它，刷新不回来
- [ ] Mac：空闲的测试终端「⋯」→「退出」→ 不问直接关
- [ ] Mac：串流的桌面 / app 卡「⋯」→「退出」→ 确认框写明不会退出那台电脑上的 app；确认后只关掉这里的串流，远端 app 还开着
- [ ] Mac：本机列里的测试终端行「⋯」→「退出」→ 同样关掉
- [ ] Mac：Host 卡片「⋯」最后一项是「退出」→ 一律先提醒「退出后不再巡检，要重新上岗才回来」；取消不动（不要真退出在岗的 Host，除非是测试用的 Host）
- [ ] iPad：长按卡片，菜单最后一项「退出」，读屏念「退出」；运行中的先问
- [ ] 手机（iPhone 或安卓）：设备页卡片长按 →「退出」在最后；首页 Host 卡片菜单同样有「退出」
- [ ] Windows、Linux：卡片菜单同样有「退出」（没改 cfg(windows) 专用代码，走共用的 Dart）

## 终端历史里的路径能点开：真机检查（SF-261213-35，分支 `fix/sf-261213-35`）

自动测试已过：rapp-service `res::history_tests`（推进历史、服务重启、授权满 500 条、没写过的不给、已删说「不在了」、历史里的文件夹）、rapp-term `paths_with_the_history`、flutter `a path in the history opens, by a click and by a finger`。被控端要装上带这次改动的版本（取文件的核对在被控端做）。下面是真机：

- [ ] Mac：rApp 文本终端里 `echo ./某个已有的.md`，再 `seq 1 200` 把它顶进历史；往上翻到那一行，点下划线 → 能打开
- [ ] Mac：同上，翻上去之前先在「全局设置」里重启 rApp 服务（或升级一次），再翻上去点 → 能打开
- [ ] Mac：同一个路径 `rm` 掉以后再点历史里那一行 → 提示「文件已经不在了」，不是没反应
- [ ] Mac：清屏（`clear` 加 `printf '\e[3J'`）以后，app 里还留着下划线的旧行再点 → 提示「终端里已经找不到这个路径了，取不了」
- [ ] iPad：手指点历史里的路径（不是阅读视图）→ 能打开；双指往上翻到更早的一屏再点一次
- [ ] 手机（iPhone 或安卓）：阅读视图里往上翻，点历史里的路径 → 能打开；点一个已删的 → 提示条说「文件已经不在了」
- [ ] 历史里的文件夹（`echo docs/` 再刷屏）点开 → 能看到文件夹页

## 就地写作条第一期：真机检查（已合并，INLINE-BAR，随时可能撤下来）

- 撤下来的办法：规格 `2026-12-13-rapp-inline-ime-design.md` 末尾「撤下来」。先关总开关 `inlineBarOn`，要删再 revert 那次合并。

规格：`docs/superpowers/specs/2026-12-13-rapp-inline-ime-design.md` §8，偏差见同一份规格末尾。这一期只构建、没启动 app，下面都没在真机上过。

- [ ] macOS rApp 终端，本机 ABC：`y`、`n`、`hjkl`、按住方向键，行为和以前一样
- [ ] 同上，⌃空格切拼音后打 `xiufu`：条出现在光标那一行，候选在条的下一行（Sumi 候选或系统候选框，记下是哪种）；空格上屏后终端还没收到；回车后终端收到「修复」并补回车，本机切回 ABC
- [ ] 组字中按 Esc、回车、2：拼音取消、英文上屏、选第二个候选，终端都没收到东西
- [ ] 条里有字时按 ⌃C：条收起、字留草稿，终端收到 Ctrl-C；再起笔，草稿还在
- [ ] ⌃⏎ 展开成写作版：文字、光标、撤销都带过去
- [ ] 第一个字母：系统拼音、鼠须管、搜狗各打一次，第一个字母进了拼音、没有丢
- [ ] 串流微信，标记过输入区：条盖在输入区上；没标记时出现在上次点击的位置；都没有时在画面底部中间。回车后 A 的输入框收到整句，A 的剪贴板恢复原样
- [ ] `RAPP_FORCE_PATH` 强制走中继打一长句：打字、改字不卡；回车后「发送中」，条能接着写
- [ ] 发送中拔网线：显示「没发出去」加「重试 / 放回」，重连后不自动补发；条里没发的字显示断线提示，字还在
- [ ] 条里有字时按住右 ⌥ 说话：结果插在光标处，回车一起发，历史里是一整条
- [ ] 组字中按住说话：上屏后语音结果接在后面，顺序对
- [ ] 豆包说一句（条在）：字进条里，A 只收到一次；条不在时照旧读剪贴板直发
- [ ] 系统听写（按两下 Fn）在条里能用
- [ ] Typeless 或 Wispr：条在时粘进条里，不在时发给 A
- [ ] 「用远端输入法」打开：条不出现，A 的拼音在画面里组字，流量旁出现「远端输入法」；关上后恢复；「记为这个 app 的默认」后重开会话还是开着
- [ ] 点画面、切会话、切到别的 app：条收起、字留着；组字中切走时，半截拼音是取消还是上屏（规格偏差 6）
- [ ] Linux（Fcitx5）rApp 终端：上面终端的 1–5 各跑一遍；刚切到中文后的第一个键是不是还按英文发出（规格偏差 2）
- [ ] Windows rApp 终端：英文键行为不变；写作条不会自动出现（规格偏差 2），⌃⏎ 照旧
- 不做的：「上屏就发」（只有选项）、手机直打（§4.8）

## `rapp host send`：同步给 Host 送一句话（规格 `docs/superpowers/specs/2026-12-13-rapp-host-send-design.md`，分支 `feat/host-send`）
- [x] 写实现计划（`docs/superpowers/plans/2026-12-13-rapp-host-send.md`），按规格 §5 做：CLI `send`、IPC `host_send`、`far.rs` 新动作、`plan.rs` 判断函数、审计、`term send` 的提示、派活技能一节（实现时定的见规格 §9）
- 实机检查（规格 §7 里单测和端到端没覆盖的）：
  - [ ] 第 2 条：Host 是真的 Claude Code、正在干活时送，退出 0；那一行作为插话进了这一轮，正在跑的命令没被打断。Host 换成 codex、在干活：退出 3；带 `--wait 600`，停下后送进去
  - [ ] 第 8 条：两台真机都有 Host，A 的 rApp 终端里 `rapp host send --on B '…'`，B 收到「…（来自 A <终端名> #<A 的设备编号>/<编号>）」；B 的 Host 照技能 `rapp term send <# 后面那一串>` 回话，A 的终端收到。再反过来从 B 送 A 一遍
  - [ ] 第 9 条：B 的 Host 在忙（不是 Claude Code）时从 A 送，退出 3；B 装老版本 rapp，退出 1（`no host`）
  - [ ] 第 10 条：`rapp term send <Host 终端> 'x'` 照旧送到，stderr 多一句「给 Host 送话可以用 rapp host send…」；`--json` 时没有
  - [ ] 第 12 条：`rapp audit` 两边都有这次送字的记录，成功和拒绝都有，拒绝原因是中文
- [x] Host 的程序退出后再也起不来时，`host send` 不再一直说「Host 刚启动」：启动连着失败、目录不在、90 秒内没有启动时回 `down`（「Host 的程序没在跑；在「Host」设置里点「重新上岗」，或者看看那台电脑」，退出 1，`--wait` 不等）；正在起来的照旧 `starting`（规格 §4 第 4a 条、§9 第 12 条；分支 `fix/host-send-followups`）
- [x] **`RAPP_TERM` 换终端后变旧**（host-mail 试用 2026-12-13 发现）：Host 换终端后在新终端里 `/resume` 接回对话，进程里的 `RAPP_TERM` 还是旧终端 id，`rapp term park/end` 报 `no caller`，要手动带新编号。现在 open/send/end/park/resume 也按进程认：服务把本机 socket 的对端 pid 作为 `caller_pid` 交给 rapp-term，`RAPP_TERM` 指的终端还在就用它；不在了，rapp-term 在原有查找里从这个进程往上找最近的终端，最近的不应答就回 `busy`（不跳到外层的 Host）；都找不到照旧 `no caller`。跨设备时本机的 `find` 带上 pid，在命令时限内。终端会话关着时 `host send` 不再为认调用方启动 rapp-term（分支 `fix/host-send-followups`；规格 term-commands §5.1；rapp-term `a_stale_caller_is_the_terminal_its_process_runs_in`，testkit `a_stale_rapp_term_is_the_terminal_it_runs_in`）。根因不在 rapp-term：holder 起程序时总是写自己的编号，恢复、接回沿用原编号，没有「活着的程序换编号」的路；旧编号是程序自己的环境带过来的（当时新终端 1797152753T00 是 18:05:53 新开的）
  - [ ] 还没解决的一半：旧终端开的小弟，`by` 记的是旧终端。新终端名字一样（「重新打开的父终端」那条）才能收；当时旧的叫「森太一」、新的叫「森·太一」，所以带对编号也报 `not own`。要不要让 Host 的新终端接管 Host 旧终端开的小弟，待定
- [ ] 带 `host send` 的版本发出来以后，sotvault 的 host-mail 技能把门铃换成 `rapp host send --on`（规格 §6）

## ⌘T 新建终端能取消、等得短、原因说准：真机检查（SF-261213-33，分支 `fix/sf-261213-33`）

自动门禁已过：`flutter analyze`、全量 `flutter test -j 2`、rapp-term / rapp-hub / rapp-cli / rapp-service 的 cargo test、testkit `term_open_time`、clippy `-D warnings`。下面是真机（要等带这次改动的版本装上）：

- [ ] ① 等着时取消：本机 rApp 里对远程 Mac 按 ⌘T，等待卡片出来后点「取消」→ 卡片马上消失，提示条不出失败；那台 Mac 上要么没开出窗口，要么开出来几秒内自己关掉（Terminal 的标签页被收掉），`rapp term ls <那台>` 里没有多出来的终端
- [ ] ② 连按 3 次 ⌘T（那台 Mac 上先让 Terminal 退出，冷启动慢一点好按）：卡片写「取消 3 个」，按 Esc → 3 个都不再等；那台 Mac 上最多开出 1 个、随后被收掉
- [ ] ③ 本机列「新建」等着时点「取消」：同 ①，本机不留空终端（本机的收掉走新的服务命令 `term_close`，老服务不认就会留下，要装新版服务再验）
- [ ] ④ 取消前已经开出来的：开得快时（卡片还没出来就开好了）照常切过去显示，不被收掉
- [ ] ⑤ 每步耗时：装上新版后，本机 `rapp term open --cwd /tmp --json` 连开 5 次再 `rapp term end`，对比报告里的改前（中位数 5.2 s）；另在 rApp 里对远程 Mac 按 ⌘T 5 次掐表。改后预期：终端起来以后不再多等约 1.7 s
- [ ] ⑥ 原因说准：在一台 Mac 上把「系统设置 › 隐私与安全性 › 自动化」里 rApp 下面的「终端」关掉 → 从别的设备 ⌘T：提示说「不允许 rApp 控制「终端」…」并给「换一个终端 app」；不出现「看看是否弹出了授权框」
- [ ] ⑦ 真弹授权框时：`tccutil reset AppleEvents <rApp 的 bundle id>` 后 ⌘T → 屏幕上真有「“rApp”想要控制“终端”」时，提示说「点「允许」」并写出是「终端」；框没弹出来（比如屏幕被别的全屏 app 盖着也看不到时）说「还没有控制「终端」的权限，屏幕上也没有弹出询问」
- [ ] ⑧ 连不上：把远程设备断网后 ⌘T → 「连不上那台设备，没开终端」+「看诊断」，点开是那台设备的资源诊断
- [ ] ⑨ Windows、Linux 被控端：⌘T 失败时提示里没有「授权」字样；取消后那台上不留空的控制台窗口（这次没改 Windows 专用代码，只是界面和共用判断）

## 锁屏、应用锁、折叠都不挡别的设备用服务（SF-261213-29，分支 `fix/sf-261213-29`）

两台电脑 A、B，同一把 key、A 已经用设备密码登录过 B，B 开着 Host。testkit 已过（`host_component` 的 `a_locked_*`、`reply_term` 的 `reply_term_reaches_a_folded_device`），下面是真机：

- [ ] ① B 锁屏（⌃⌘Q 或 Win+L）：A 的终端里 `rapp host send --on B '在吗'` 立刻送到；`rapp term send B/<Host 终端> 'x'` 送到；`rapp term read B/<Host 终端>` 看得到。全程 A 上不弹「输入系统密码」
- [ ] ② 还是 B 锁屏：A 的 rApp 里点开 B 的 Host 卡片（文字终端），能看能打字，不出锁屏横条；再点 B 的「桌面」，照旧出「远程电脑已锁屏；输入系统密码解锁」
- [ ] ③ B 锁屏时 A 上 `rapp app send B/claude …`：照旧拒绝，说「电脑锁着屏，先解锁」（操作窗口要解锁，这条是对的）
- [ ] ④ B 的「应用锁」锁着（B 的 rApp 停在应用锁的输密码页）：重复 ①，照样送到；B 的界面还是锁着的，没被打开
- [ ] ⑤ B 锁着应用锁、B 上的 Host 弹出要人点的确认（「需要你」）：B 本机不能点（锁着）；到 A 或手机上的「需要你」里答，送到
- [ ] ⑥ A 在总览里把 B 折叠成竖条：重复 ① 照样送到；送完 B 还是竖条，没有展开，托盘菜单里也还是不列 B
- [ ] ⑦ 把 B 标成「公共电脑」：A 上 `rapp term send B/…` 说「B：那台是公共电脑，不让别的设备连进来」；取消公共电脑后恢复
- [ ] ⑧ 换一台没用设备密码登录过 B 的设备 C（同一把 key）：C 上 `rapp host send --on B 'x'` 说「还没在 rApp 里登录过那台设备；点开它，输一次它的设备密码（不是开机密码），再试」；C 的 rApp 添加 B 不填密码时提示「要输入对方电脑的设备密码（在那台电脑的「本机」页，不是开机密码）」
- [ ] ⑨ Windows：没人登录（停在登录界面）时，A 上 `rapp term ls <那台 Windows>` 说「那台电脑还没登录，登录以后再试」，不要求输解锁密码（Mac 没有这台，交 Windows 机器上验）

## 汇报位置：真机检查（规格 `docs/superpowers/specs/2026-12-14-rapp-pos-report-design.md`，分支 `feat/pos-report`）
- 自动门禁已过：center `cargo test` + clippy、`flutter analyze`、`flutter test`（除 linux_detach）、iOS `PosPluginTests`、安卓 `PosHostTest`、三端 debug 编译。原生和 Dart、中心服务没有一起在真机上跑过。
- [ ] Duo iPhone：手机设置页打开「汇报位置」→ 弹「使用期间」权限框；允许后这一行显示「HH:mm 记下：…」；中心服务数据目录 `pos/<月>.ndjson` 多一行，`device` 是这台的 id
- [ ] 拒绝权限：这一行红字「取不到位置：没给 rApp 定位权限」+「去设置」能跳到 rApp 的定位权限；提示条只弹一次
- [ ] 30 分钟内再点卡片不取；没挪地方过了 30 分钟再点：显示「看过，还在」，`pos/` 不多行
- [ ] 应用锁锁着、app 在后台时不取（看状态行时间不变）
- [ ] HONOR 安卓：同上；没有谷歌服务时只记坐标（「查不出地名」），挪 200 米以上才多一行
- [ ] Pad：「全局设置」里有「位置」一块，同上
- [ ] Mac：权限框显示 rApp（hardened runtime 带了 location entitlement）；「去设置」打开「隐私与安全性 › 定位服务」；锁屏时不取
- [ ] 断开中心服务时点卡片：状态「还没交给中心服务（攒了 N 条）」；连上后补交、按时间顺序
- [ ] 上架前看一眼 `PrivacyInfo.xcprivacy` 要不要声明位置（现在没改，位置只交给用户自己的中心服务）

> 项目画布第 2 段从哪接手：`docs/superpowers/plans/2026-12-14-rapp-canvas-p2-handoff.md`（A、B、C 已合；D 没开始，开工前要用户定两件事，见说明）。

## 未经实机验证（交给用户验收）

### 项目里的「画布」入口和 3 个示例画布（SF-261214-05，feat/canvas-entry，2026-12-14）

widget 测试和测试渲染截图已过（截图 `/Users/bruce/rapp/agent/250068177/crew/canvas-entry-shots/`，不是真机）。真机上看：

- [ ] ① Mac：全景里选一个项目，左上角「项目」块右上角有「画布」小按钮；点一下直接进这个项目的画布（主区域），不弹菜单；旁边原来的「画布」块照旧能点
- [ ] ② iPad：同上，点「画布」打开内置浏览器里的画布页；换一个项目再点，进的是新项目的画布
- [ ] ③ 一个还没有画布的项目：画布页里建画布的说明下面有「项目看板」「设备和终端」「本周计划」3 个，都标「示例」；点开能看到图（Mac 的 WKWebView、iPad、安卓各看一次），顶上写「示例：不是 … 的数据」，「回到示例列表」能回去；示例里的容器拖不动、点卡片没反应
- [ ] ④ 删掉一个示例，关掉画布再开、重启 rApp，它都不再出现；另一台设备上那个项目的示例还在（删除只记在本机）
- [ ] ⑤ 示例开着的时候在仓库里 `rapp canvas new canvas/进度.canvas`，15 秒内画布页换成真的画布，示例列表不再出现
- [ ] ⑥ 一个已有画布的项目：画布页照旧，没有示例，画布文件 `git diff` 干净
- [ ] ⑦ 手机首页「画布」一段照旧（iPhone 没有项目视角，这次没加入口）
- [ ] ⑧ Windows：等计划 D 的外壳合进来、`PlatformCaps.canvas` 改成 embedded 后，「项目」块上的「画布」会自动出现，到时看一遍

### 分享外链：文档信息折叠、mermaid 画成图（SF-261214-04，fix/link-page，2026-12-14）

本地渲染、无头 Chrome 亮暗截图已过（`rapp-service` 的 `res::link::page` 测试；截图 `/Users/bruce/rapp/agent/250068177/crew/link-page-shots/`）。下面要东家真分享一次（会把文档发到外网，所以没替东家做）：

- [ ] ① 装上带这次改动的版本，在文档浏览里对一篇开头有 front matter、正文有 ```mermaid 图的文档点「分享外链」（比如 sotvault 的 `project/rapp/2026-12-12-claude-rapp-host-agi-model-review-materials-and-comments.md`，同一篇再分享会覆盖原来的页面）
- [ ] ② 电脑浏览器打开链接：最上面是收起来的「文档信息」一条，点开是键值表；正文里不再有一大段 `type: … title: …` 原文和横线
- [ ] ③ 那张 flowchart 画成了图（两个框、菱形、虚线、两行字都在），不是代码
- [ ] ④ 手机（iPhone 的 Safari 或微信里打开）同样看一遍，亮、暗两种外观都看得清；图宽了能左右滑，不把整页撑宽
- [ ] ⑤ 一篇没有 front matter、没有图、有图片和表格的文档再分享一次，样子和以前一样

### 新版本发布就叫醒各台的 Host 升级（SF-261214-03，feat/update-notify，2026-12-14）

> **被可靠性第 1 步 B 取代**（feat/reliability-1，2026-12-25）：有 Host 的设备由本机服务自己装，不再叫醒 Host 运行 `rapp update`。下面 ①②④⑥⑦ 不用再验；③⑤⑧⑨ 并进「可靠性第 1 步」那一节的 B 检查。

两台电脑 A、B 都装了带这次改动的版本，B 开着 Host 组件、巡检开着（Host 设置 › 巡检），B 的「自动升级」照常开着。testkit 已过（`host_component` 的 `a_new_version_wakes_the_host_once`、`a_new_version_wakes_nobody_without_the_patrol`；`rapp-cli` 的 `an_install_under_way_is_waited_for_not_done_again`），下面是真机：

- [ ] ① 发一个新版本。发版后 5 分钟内，B 的 Host 终端里出现一行「巡检：新版本 <新> 发布了（现在 <旧>），运行 rapp update --yes 升级，完了说一句结果」；B 的服务日志有一条 `host_new_version`
- [ ] ② B 的 Host 照巡检技能运行 `rapp update --yes --timeout 900`，B 升到新版本；Host 说一句结果、记进 STATUS.md。B 上 `rapp update status` 当前版本是新的
- [ ] ③ 升级前后 B 的 Host 终端、别的文本终端都还在；B 的 rApp 窗口关了又自己打开
- [ ] ④ 同一个版本不再叫第二次：升完以后再等 10 分钟，B 的 Host 没再收到「新版本」；B 的 Host 目录里 `.rapp-host/update.json` 的 `told` 是这个版本
- [ ] ⑤ A 没开 Host 组件（或巡检关着）：发版后 A 不叫任何人，A 照旧由「自动升级」在没人用时自己装
- [ ] ⑥ 下载慢：B 的 Host 运行到 900 秒退出码 5 时，按技能运行 `rapp update status`，看到「下载中」就加一次性提醒 `rapp host cron add --name 升级 --at 15m …`，到点再做一遍；不报给东家
- [ ] ⑦ B 正在自己装（「自动升级」先动手）时，Host 运行 `rapp update --yes`：打印「已经在装了，等它装好…」，最后「已升级到 …」，退出码 0
- [ ] ⑧ 流量：B 开着 Host 一天，服务日志里 `update_check` 约 360 条（4 分钟一次）；没有 Host 的 A 一天还是 1–2 条（20 小时取一次）
- [ ] ⑨ Windows 上同样做 ①②（Windows 走 rapp-svc 换版本）

### 远程终端里的相对路径能点、能下载（SF-261213-30，fix/sf-261213-30，2026-12-14）

在出问题的那台设备上（屏幕上有 `（stat/2026-12-13-writing-structure-report.md）` 的那台），两台都装上含这次改动的版本：

1. 在那台设备上先找到这个文件：`ls <Host 目录>/stat/2026-12-13-writing-structure-report.md`（Host 目录看「Host 设置」，默认 `~/rapp/agent/<设备 ID>`），找不到就在出现它的终端的项目里 `git rev-parse --show-toplevel` 后看 `<仓库根>/stat/`。记下它在哪。
2. 看这个终端的几个目录：在那台设备上 `rapp term ls --json` 找到这个终端的编号，再看 `rapp term read <编号>` 能读到屏幕；前台程序的目录在 `ps -o pid,comm -t <tty>` 后 `lsof -a -d cwd -p <pid>`（Mac/Linux），Windows 上看 shell 提示符里的路径。
3. 在另一台设备上打开这个远程终端：`stat/2026-12-13-writing-structure-report.md` 有下划线，括号不在线里。
4. 点它：打开的是第 1 步找到的那个文件；下载到本机的副本内容一样。长按/右键菜单里写的是它的绝对路径。
5. 屏幕上写一个相对文件夹（比如让程序输出 `（stat/）`），点它：进「看一层」，列的是第 1 步那个 stat 目录。
6. 没点亮或打开的不对时，在那台设备上看 `rapp res ls <编号> --json`（有没有这个文件、`path` 和 `seen` 写的什么）和 rapp-service 的日志（Mac `~/Library/Logs/rapp/`，Windows `%LOCALAPPDATA%\rapp\logs`，Linux `~/.local/state/rapp/`，搜 `res`），连同第 2 步的几个目录一起记下来。
7. Windows 上再试一次：在 PowerShell 里 `cd` 到仓库的子目录，运行一个打印 `（stat/x.md）` 的命令，应能点开仓库根下的 `stat/x.md`。

### 项目画布第 2 段：应用（feat/canvas-p2）

计划 C（Dart 和 iOS、安卓、macOS 的外壳）。规格 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md` §15 第 2 段的 14 条里，7 和 3 的 Rust 一半计划 A 测过（见上面「第 2 段 A」），8、9 和 12、13 的页面一半计划 B 在 vitest 里测过；下面在设备上做，每条写明哪几台要做。Windows、Linux 是计划 D，这里不测。

测试数据：照计划 C Task 11 Step 5 的做法，建一个临时仓库（`git init`）、在里面 `rapp ctx here` 建一个测试项目，`rapp canvas new`、`rapp canvas add` 建画布，记录用 `rapp gather add --scope <测试项目>` 推。别往东家的项目里推测试记录。

- [ ] 1（Mac、iPad、iPhone、安卓）打开画布，看到 2 个容器，卡片的位置由数据决定。
- [ ] 2（Mac、iPhone）`rapp gather add` 推一条，开着的画布 3 秒内多一张卡片，别的卡片和容器不动。
- [ ] 3（Mac、iPad）拖一个容器，`git diff` 只有它的 4 个数；关掉重开，位置还在。有仓库的设备离线时在 iPad 上拖：退回原位，说「没放成：… 不在线」。
- [ ] 4（Mac、iPhone、安卓）点历史的卡片看到汇报，不进终端；网址能打开（Mac 交给系统浏览器，手机进内置浏览器）；文件在阅读页打开（Mac 是查看页，按钮写「打开 ›」）；提交号能复制，复制的是整个。
- [ ] 5（iPhone、安卓手机）能看、能点，拖不动容器。
- [ ] 6（Mac 上改文件，Mac 和 iPhone 看）改仓库里的 Mermaid 文件：Mac 上 3 秒内更新；iPhone 上记下实际用了几秒（别的设备 3 秒一问，C8）。
- [ ] 8（任一台）看板「进行中」超上限，栏头变色。
- [ ] 9（任一台）个人层的卡片有标记。
- [ ] 10（Mac、iPad）没有画布目录的项目点「画布」：写明怎么建，命令能复制；没 `rapp ctx here` 过的项目写「找不到仓库」。空页上没有「跟 Host 说」。
- [ ] 11（Mac、iPhone、iPad、安卓）卡片指的会话开着时，显示成会话卡片，状态字和总览那张一样；点了进终端（Mac 本机的会话是把终端窗口提到前面；别的设备的会话在舞台上打开，嵌着的画布关掉；手机上进会话页）。
- [ ] 12（Mac、iPhone）会话状态变了（让 Claude Code 等确认），卡片 3 秒内跟着变，位置不动。
- [ ] 13（Mac、iPhone）结束会话，3 秒内卡片变回历史的卡片，点它只看到汇报；会话所在的设备断网，卡片也变回历史的。
- [ ] 14（任一台）同一个会话推 3 条，只有最新一条是会话卡片。
- [ ] U17（iPhone、安卓手机）首页「画布」一段在「在干活」和「我的设备」之间，每个有画布的项目一行，超过 3 行收起成「还有 N 个」；没有画布的项目不出现。
- [ ] U18（Mac）画布嵌在主窗口里；「⋯」→「分离成独立窗口」，页面不重载、平移缩放不变，主窗口写「画布在独立窗口里」；「切到窗口」「放回主窗口」都管用；在独立窗口里点历史的卡片，汇报出在主窗口、主窗口提到前面；点独立窗口的关闭按钮，画布关掉。
- [ ] Mac 冒烟（Task 11 Step 5 没做成，只编了包）：用上面的临时仓库从全景的「画布」打开；拖容器后 `git diff` 只有 4 个数；分离、放回；关独立窗口。
- [ ] 安卓：画布的网页视图 `allowFileAccess = false`（`CanvasView.kt`），页面靠拦请求供文件。实机上确认页面能加载。
- [ ] 「刚点过」的 1 秒（C18）：iPad 拖容器、手机点卡片，动作都被接住；拖得慢（按住超过 1 秒再松手）也接得住；Mac 上用回车、空格点卡片也算。安卓上拖完容器的 `place` 靠「1 秒内有手指抬起」接住（`hasGesture()` 不一定为真），在 HONOR 上试。
- [ ] Mac 触控板双指缩放：只有画布自己缩放，网页视图不再整页放大一层（不出现两层缩放）。
- 以后修（计划 C 最后审阅里「可以等」的，2026-12-14）：
  - [ ] `canvas_controller.dart` 的 `place` 没串起来：两次快速拖动可能乱序，后到的第一次把框拉回去；超时的 `place` 晚到还会再挪一次。在控制器里把 `place` 排成一个接一个。
  - [ ] 应用在后台时，开着的画布照样每 3 秒轮询。`paused` 时停，回到前台补一轮。
  - [ ] 小问题：首开没缓存时 `io`/`slow`/`bad reply` 只转圈不说话（`canvas_controller.dart` 的 finding 分支）；空页的离线说明没区分是中心服务断了（`canvas_empty.dart`）；浏览器页没建起来时画布一直轮询（`canvas_entry.dart`）；汇报里「会话」显示原始终端编号、`person` 显示成「有人」（`canvas_report.dart`）。
- 另记：
  - C15：手机首页只列有画布的项目，所以手机上的空页只在「点进去时画布已经没了」才看得到；验收 10 在 Mac、iPad 上验。
  - C13：Mac 没有阅读页，汇报里的文件在 Flutter 的查看页里开。
  - iOS RunnerTests 的 `WebPreviewTests.testAPageThatFailsKeepsItsAddress` 在计划 C 开工前的 03eb501 上失败过一次，和画布无关；2026-12-14 门禁里整套 37 个都过了，单跑这条 3 遍也都过，像是负载下的偶发失败。再挂就单独查，不在本分支修。

### 项目画布第 2 段 D：交给 Windows、Linux 机器

计划 `docs/superpowers/plans/2026-12-14-rapp-canvas-p2d-desktop.md`。Mac 上的 Task 1–4（Dart 的占位和遮挡、共用头文件 `gui/desktop/canvas_rules.h`、缺网页组件时的提示）合进了 main，合并提交 `ebf6c1cd`。两台机器开工前先 `git fetch origin`，确认 `origin/main` 里有这个提交和 `gui/desktop/canvas_rules.h`。两支互不依赖，谁先做完谁先合；都要改 `gui/lib/platform_caps.dart` 的一行，后合的一方解冲突。

- [x] Windows 机器：从含上面合并的 `origin/main` 开 `feat/canvas-win`（worktree `.worktrees\canvas-win`），做计划 D 的 Task 5–7；过 `scripts\check-windows.ps1 -Build` 再合进 Windows 的本机 `main`，Windows 集成 session 推送。（2026-12-14 已完成实现、WebView2 真实运行时 CSP/DOM/导航守卫验证、MSVC `canvas_rules_test`、Flutter 单测与 11 项 Windows 安装包自检）
- [x] Linux 机器：开 `feat/canvas-linux`，做 Task 8–10；跑 Task 10 的门禁（含 `scripts/test-canvas-rules.sh`、`scripts/test-linux-canvas.sh`）再合并、推送。pacman 包把 `webkit2gtk-4.1` 放进 `optdepends`（用户 2026-12-14 定的：可选依赖）。（2026-12-14 已落地并随 `v0.15.226` 打包验证）
- [ ] Windows 设备验收（Task 7 Step 3）做完在这里打勾。
- [ ] Linux 设备验收（Task 10 Step 3）做完在这里打勾。
- 已知限制：不经路由的浮层在 Windows、Linux 上会被画布盖住（DD2）：提示气泡、`ScopeToast`（它的「撤销」点不到）、`WaitCard`、SnackBar。主窗口的侧栏和顶栏的弹出层（`state.corner`）也不是路由，已经让它们开着时画布藏起来；以后再加盖在主区域上的非路由浮层，照样并进 `main_window.dart` 里 `NativeCover.also` 的条件。
- 给原生端的（Task 5、6、8、9 写外壳时照做，审阅 2026-12-14 提的）：
  - 窗口最小化或藏起来时，原生先把网页视图藏起来；回来以后等下一个 `shown: true` 的 `frame` 再显示。最小化时 Flutter 不出帧，应用锁这时锁上，`CanvasHole` 报不了 `shown: false`。
  - `close` 以后还可能收到这个 `id` 的 `frame`（占位块拆掉时发的 `shown: false`），不认识的 `id` 一律不理。
  - 缺运行时的 `failed {why: runtime}` 可以在 `create` 之后马上发：pane 会记住它，画布页挂上时读。
  - Linux 的 `librapp_canvas.so` 目标要 `cxx_std_17`（`canvas_rules.h` 用了 `std::filesystem`、`std::optional`；Linux 模板默认是 `cxx_std_14`）。
  - 已有的：分离出去的画布窗口在应用锁锁上时还看得见，Mac 也一样，不在这一段改。
- 在这两支做完之前，`PlatformCaps.canvas` 在 Windows、Linux 上还是 `none`，用户看不到画布入口。

### 项目画布第 1 段：设备上验收（feat/canvas-gather，2026-12-14 合进本机 main）

规格 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md` §15 第 1 段的 9 条里，3、4、5、7、8 在测试里验过（`rust/gather`、`services/center/tests/gather.rs`、`rust/service/src/gather/tests.rs`、`rust/cli/src/gather.rs`），下面 4 条要在真设备上做。推的记录用 `--scope free`（个人层），别往东家的项目里推测试记录。

- [ ] 1 跨设备：Mac 上 `rapp gather add --scope free --kind note --title 测试`，另一台连着同一个中心服务的设备上 `rapp gather ls --scope free` 3 秒内看得到这一条。
- [ ] 2 真断网：设备关 Wi-Fi 或拔网线，推 10 条：`add` 什么都不打印（设了中心服务，就算断着网也算排上了队）；`ls` 里这 10 条标题后面带「（未送出）」。联网后再 `ls`：10 条都在、不再带「（未送出）」，没有重复也没有少（在另一台设备上也数一遍）。
- [ ] 6 阅读页：`rapp gather ls --md > gather.md`，在手机或 iPad 的阅读页里打开，表格排得齐、中文标题和 `|` 等符号显示正常。
- [ ] 9 旧中心服务：对着还没升级的已装中心服务推一条：命令写「记在本机了：中心服务版本旧，还不能用」；`ls` 开头写「中心服务版本旧，还不能用，下面是本机有的」，记录还在；中心服务升级后这条自己补交上去。

### 项目画布第 2 段 A：Rust（feat/canvas-p2）

规格 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md` §15 第 2 段的 14 条里，计划 A（只有 Rust，不碰 `gui/`）在测试里验了两处，其余都要应用，交给计划 C 的设备验收。

- 已验 7：`rapp canvas show -o` 存下的场景合 `canvas.schema.json`。Rust 里按 schema 写的检查（`rust/canvas/src/schema.rs`，`check` 也用它），加上门禁里用 uv 跑的 JSON Schema 校验器核 `rust/canvas/tests/example.rs` 写出的 `rust/target/tmp/progress.scene.canvas`，打印 ok。
- 已验 3 的 Rust 一半：`place` 只改这个容器的 4 个数，别的字节不动（`rust/canvas/src/edit.rs` 的 `place_touches_only_the_frame_numbers`，`rust/service/src/canvas.rs` 的 `place_writes_only_four_numbers`）。
- [ ] 计划 C 设备验收：1、2、3 的拖动和重新打开、4、5、6、8、9、10、11、12、13、14，都要画布页和应用。
- 交叉编译：iOS（`cargo check -p rapp-hub-ffi --target aarch64-apple-ios`）、安卓（cargo-ndk check，和 `scripts/build-android.sh debug` 出了 APK）都过了，没有没跑成的。
- [ ] 兼容：这次合并以前的 rapp 不认入口表里带 `class` 的一行，整张 `CONTEXT.md` 都拒掉。所以一个仓库跑过 `rapp canvas new` 以后，还没升级的机器（Linux、Windows）在这个仓库里 `rapp ctx ls`、`rapp ctx here` 会失败。发版说明要写一句兼容性。
- 注意：「最近多久」里的 `m` 两处意思不同。画布容器的 `last` 里 `m` 是 30 天（计划 A14，看项目用不到分钟）；`rapp gather ls --last` 的 `m` 还是分钟（第 1 段 P5）。命令说明里写了。

### 项目画布第 2 段 B：画布页（feat/canvas-p2）

计划 B 只做页面（`gui/pages/src/canvas/`，产物 `gui/assets/pages/canvas/`），外壳和应用归计划 C、D。§15 第 2 段的 14 条里，页面这一半在 vitest 里验过的：

- 已验 8：栏头「数量 / 上限」，数量大于上限时变色（`test/canvas-draw.test.ts` 的 `lane heads count and limit`、`a bad lane without a limit only changes colour`）。
- 已验 9：个人层的卡片有标记，正在工作的也留着（`canvas-draw.test.ts` 的 `personal cards are marked`，`canvas-live.test.ts` 的 `personal live card keeps its mark`）。
- 已验 12、13 的页面一半：改动包给卡片加上 `live`、又去掉，卡片换画法，位置和大小不动（`canvas-live.test.ts` 的 `live comes and goes without moving`）。3 秒内、合成改动包是应用的事。
- [ ] 计划 C 设备验收：1–6、10、11、12、13 的 3 秒和点进终端、14，都要外壳和应用。
- [ ] 计划 C：外壳在 `place` 写回源文件失败时，要再 `set` 一次原来的场景，页面才会把容器挪回去（页面已经乐观地挪了）。
- [ ] 计划 C：安卓外壳自己解码 `rapp-do:` 地址里的编号，`Uri.getQueryParameter` 遇到这种不透明地址会抛错（预检的文字更正）。
- [ ] 计划 D：画布页的 CSP（B15）只认 `rapp-app:` 和 `file:`。Windows、Linux 的外壳要是用别的 scheme 装页面，同时改 `gui/pages/static/canvas.html` 的这一行和 `test/guard.test.ts`。
- [ ] 设备上看：Mac 触控板捏合会不会缩放两次（gesturechange 和 ctrl+滚轮都来）。
- 外壳每次 `set`：不给 `opts` 就保留上次的主题、拖动、触摸；给了 `opts`，没写的 `drag`、`touch` 当 `false`。

### 手机键盘按钮分三下（SF-261213-26，fix/sf-261213-26，2026-12-13）

只在 widget 测试里验过（`gui/test/phone/session_reading_test.dart` 的「⌨ three ways」、`session_view_test.dart` 的 pad 那条），真机没试。准备：手机打开一个终端会话（阅读视图），再打开一个画面 app（比如 Safari）；手机别连蓝牙键盘。

- [ ] iPhone：点右上角「打字输入」：只起系统键盘，画面换成原样终端，没有输入板、没有按键区；打 `ls` 回车，远端直接收到。按钮变成「输入板」。
- [ ] iPhone：起键盘后 5 秒内再点「输入板」：输入板出来，键盘一直在（不闪一下收起再弹），字打进输入板。按钮变成「收起」。
- [ ] iPhone：起键盘后等 5 秒以上，按钮自己变成「收键盘」；点它：键盘收掉，回到阅读视图，按钮回到「打字输入」；再点又是只起系统键盘。
- [ ] iPhone：输入板开着、键盘在时点「收起」：输入板收掉、键盘留着直打，按钮又是「输入板」；5 秒内点回到输入板，过 5 秒点全收。
- [ ] iPhone：在 Safari 画面上做一遍前三条（直打的字进远端 app）。
- [ ] 安卓手机：同 iPhone 前三条；另外起键盘后按系统返回键收键盘：按钮回到「打字输入」、回到阅读视图。
- [ ] 连着蓝牙键盘的手机：点「打字输入」直接出输入板（不进直打）。
- [ ] iPad：「输入」照旧，点一下就出输入板。

### 回到前台自动重连各台设备（SF-261213-25，fix/sf-261213-25，2026-12-13）

只在测试里验过（`gui/test/ui/devices_back_test.dart`），真机没试。准备：至少两台被控端，其中一台在总览里折叠；一台开着一个会话。断网用被控端自己关 Wi-Fi 或拔网线，别在正在用的 rApp 里点「断开」。

- [ ] iPhone：切到别的 app 30 秒再回来：设备灯先是「连接中」，几秒内变在线；没有一串「正在重连…」提示；折叠的那台还是「没连接」。
- [ ] iPhone：锁屏 1 分钟再解锁回来（应用锁会弹）：锁屏上看不到任何会话画面；输密码解开后，原来开着的会话自己重开。
- [ ] iPad：被控端 A 关掉网络，iPad 切后台再回来：A 的灯「连接中」约 15 秒，然后显示离线和原因（如「连接超时」）；A 开网后点「重连」照旧有「正在重连 …」提示。
- [ ] iPad：10 秒内来回切后台 3 次：每台设备只连一次（看设备灯不反复跳「连接中」）。
- [ ] 安卓：切后台 1 分钟（hub 会进安静模式）再回来：同 iPhone 第一条；被网络断的会话重开，别的设备接管走的（「在 … 上打开了」）不重开。
- [ ] Mac：合盖或睡眠 2 分钟再唤醒：设备不用一台台点「重连」，灯先「连接中」再在线；正在看的会话如果没断就不闪、不重开。
- [ ] Mac：最小化 rApp 窗口、被控端断网再恢复、再还原窗口：断了的那台自己连上；连着的那台不动。

### ★ 钉住、同一个东西只一张卡（SF-261213-21，fix/sf-261213-21，2026-12-13）

只在 widget 测试里验过（`gui/test/ui/pinned_cards_test.dart`、`gui/test/tray_menu_test.dart`），真机没试。打星、取消星标都在**测试用**的应用上做，别动东家常用的。

- [ ] Mac：给一个串流 app（比如「备忘录」）打星，没开时它在设备栏「桌面」卡下面第一张；打开后同一个位置变成开着的卡，下面没有第二张。
- [ ] 同一台被控端在 iPad 上也开着这个 app（「在 iPad 上开着」）：Mac 的全景、侧栏「桌面 · 常用」、手机设备页都只有一张，写「在 … 上开着」。
- [ ] 桌面打星后在别的设备上开着：侧栏只在「桌面 · 常用」里一张（以前「别处开着」还有一张）。
- [ ] 给开着的 app 改标注、切到它所在的项目和不在的项目（看「其他 N」）、关掉、取消星标：每一步各处只一张；取消星标后开着的留在会话里，没开的消失。
- [ ] 打两个星：先打的在上面；托盘和 Dock 菜单里开着的 ★ 只有一行「●」。

### 语音面板上面放不下就往下长（SF-261213-19，fix/sf-261213-19，2026-12-13）

只在 widget 测试里验过（`gui/test/embed/voice_place_test.dart`），真机没试。

- [ ] iPad：把输入块拖到页面顶部，按住「语音」说一段长话：「取消」「编辑」在发送条下面，气泡再往下，字看得全；发送条写「松手 发送，往下拖到取消或编辑」；往下滑到「取消」「编辑」会点亮，往上滑不会。
- [ ] iPad 横竖屏各试一次；上下拆格时在上半格按住说话，面板不出这一格。
- [ ] 手机 / iPad 键盘弹着时按住说话：面板不被键盘挡；说话途中键盘弹起或收起，面板只在放不下时才换边。
- [ ] Duo 展开横屏同上。
- [ ] 输入块在底部（平常的位置）时，样子和以前完全一样。
- [ ] Mac / Windows：窗口拉得很矮、或输入行贴着窗口顶部时按住「按住说话」：气泡、「编辑」「取消」、提示字都在输入行下面、都在窗口里；窗口贴着屏幕左右边时不出屏。

### rapp app send 往 Antigravity 打字途中丢焦点（SF-261213-17，2026-12-13）

只在假输入框里测过（`Tests/RappCoreTests/AppSendTests.swift` 的 SF-261213-17 一节）。下面都要在真的 Antigravity 上做，**先开一个测试用的对话**，别用东家正在用的对话；做的时候别碰这台 Mac（碰了会被当成有人在用）。

- [ ] 1. 弄清补全菜单：在测试对话的输入框里手动打 `看 /Users/x` 和 `#F2845C`，看「/」「#」会不会弹菜单；弹出时用 Accessibility Inspector 看焦点（AXFocusedUIElement）是不是落在菜单项上。把结果补进报告（证实或推翻「推断」）。
- [ ] 2. 新代码发一句带路径和颜色、跨过 16 字分段的话：`rapp app send antigravity-app --chat '<测试对话>' -- 'Please read /Users/x/notes.md and #F2845C'`：退出码 0，对话里那句话一字不差。
- [ ] 3. 发一句约 500 字、带几处「 /Users/...」的话：退出码 0。
- [ ] 4. 手动在输入框里打这次要发的话的前半段（模拟上次没打完），再发同一句：先清掉再重打，退出码 0；打一句别的话留在框里再发：退出码 10「输入框里有没发出去的字」，框里的字没动。
- [ ] 5. 打字途中失焦：发长句时，在打字的几秒内让 Antigravity 里别的输入框（比如搜索框）拿到焦点（不能碰键盘鼠标，用另一个脚本设 AXFocused）：退出码 13，提示以「打进去的字已经清掉，输入框和发之前一样」结尾，输入框是空的。
- [ ] 6. 补全菜单开着时按 Esc 会不会有别的效果（关掉面板、取消 Agent）：在测试对话里手动按一次看看；有副作用就把 `dismissPopup` 换掉。

### 扫码加设备（SF-261213-18，feat/sf-261213-18-qr，2026-12-13）

测试里只用假连接串：本机页的码画出来、按像素解回来就是「复制连接串」那一串；扫码端用假扫码结果。没有在真手机上开过相机，也没在真 Mac 上点过二维码按钮。

- [ ] 1. **真手机扫真 Mac**：Mac「本机」页 ID 行点二维码图标 → iPhone「添加设备」点「扫码」→ 第一次弹相机授权，允许 → 对准 Mac 屏幕上的码 → 取景框自己关掉，提示「已加上 <Mac 的名字>」，设备列表里有它。安卓手机、iPad、安卓平板各做一遍。
- [ ] 2. 码在屏幕上大约 240 点见方：手机离屏幕 30–50 cm 能不能 2 秒内扫上；屏幕亮度低、反光时扫不上的话记下来。
- [ ] 3. 相机授权点「不允许」：回到添加设备，提示去系统设置打开，「去设置」跳到 rApp 的设置页；打开相机后回来再点「扫码」能用；粘贴、手填一直能用。
- [ ] 4. 用系统相机扫这个码：只显示一串文字，不跳浏览器、不打开任何网页。
- [ ] 5. 用 rApp 扫一个网址二维码：提示「这不是 rApp 的设备码」，什么都不打开。
- [ ] 6. Mac 上码出来后：等 60 秒自己收起；切到别的 app、⌃⌘Q 锁屏、最小化窗口，各自立刻收起；回来不会再出现。Windows 上同样做一遍（切窗口、Win+L）。
- [ ] 7. 改了设备密码以后扫旧的码（事先拍下来）：提示「密码已经改过，请向对方要新的连接串」。
- [ ] 8. 扫码页里切到后台再回来：扫码页已经关了，相机灯灭。

### 电脑、iPad 批准别的设备的 Host 定时命令任务（SF-261213-08，2026-12-14 重做，恢复 506ad76d 的做法）

代码和测试核实过（iPad 没有本机服务，批准走 app 自己的 hub，和手机同一段代码；`host_cron_need_test.dart` 里 iOS 的用例、testkit `host_cron_approve.rs`）。下面都没在真机上做。

- [ ] 1. Mac 上打开别的设备的 Host 设置 → 定时任务，等批准的命令任务点「批准」：变成已批准；那台设备 Host 目录的 `log/cron-edits.jsonl` 最后一行 `from` 写着这台 Mac 和 `"ui":"desktop"`。
- [ ] 2. iPad 上同样做一遍：能批准，`from.ui` 是 `tablet`。
- [ ] 3. 批准前让 Host 改一下那条命令，再点「批准」：提示「这条任务的命令刚改过，再看一眼」，仍是等批准。
- [ ] 4. Mac 上全局设置 →「放行」：先列出本机和别的设备；点别的设备，放开一类，那台设备的「放行」页里看得到。
- [ ] 5. Mac 上用真的鼠标、触控板点「批准」「允许这一次」「放开」都生效；用 `osascript`（System Events `click`）、`cliclick` 这类合成点击，或者辅助功能的「按下」去点：都不生效，窗口底部出「这里要你亲手点，模拟的点击不算」。**不要在东家正在用的 rApp 上试，换一台测试机或测试账户。**
- [ ] 6. 已知会被误挡的：通用控制（Universal Control）、屏幕共享、语音控制、辅助功能键盘点这几个按钮不算（它们发的点击带别的进程的号），确认提示看得懂。
- [ ] 7. 从别的设备串流这台 Mac 的桌面，点 rApp 自己的窗口：点不进去，那边提示「那边是 rApp 自己的窗口，rApp 不操作自己」；rApp 在前台时从那边打字也不进。点别的 app 照旧。
- [ ] 8. 终端窗口里出 rApp 卡片时按 y：命令不跑，卡片在这个窗口作废，「需要你」里照旧能允许；按 n 照旧拒绝。
- [ ] 9. 装好的 rApp 里 `/Applications/rApp.app/Contents/MacOS/rapp-host app --actions x.json`（发布版）：回「发布版不认 --actions」，退出 2。

### SF-261213-08 的 Windows 部分（分支 `fix/sf-261213-08-windows`，2026-12-14，**还没合进 main**）

Mac 上跑不了 Windows 门禁，这部分单独放在分支上。共用的部分（host-core 的 `front_blocked`、Dart 的按钮守卫）已经在 main 里；Windows 上在这个分支合进来以前，按钮守卫只要求「指针在按钮上抬起」，还不看是不是合成的。

- [ ] 1. Windows 机器上 `git fetch origin`，`git checkout -B fix/sf-261213-08-windows origin/fix/sf-261213-08-windows`，再 `git merge origin/main`。
- [ ] 2. 跑 `scripts/check-windows.ps1`。过了：在 main 上 `git merge --no-ff fix/sf-261213-08-windows`（`merge: Windows 上 rApp 不操作自己、批准不认合成点击（fix/sf-261213-08-windows）`），推 `origin/main`。没过：修在分支上，别直接合。
- [ ] 3. 真机：电脑 app 上点别的设备 Host 定时任务的「批准」→ 批准了；本机的也能批。
- [ ] 4. 真机：真鼠标、触摸屏手指点「批准」「允许这一次」「放开」生效。**要是真点也被拒**：看 `gui/windows/runner/input_origin_channel.cpp` 里 `GetCurrentInputMessageSource` 在 Flutter 视图窗口过程里回的 `originId`（触摸可能是 `IMO_SYSTEM`，应当算真的）。
- [ ] 5. 真机：PowerShell 用 UI Automation 的 Invoke 按「批准」、用 `SendInput`（比如 AutoHotkey 的 `Click`）点「批准」→ 都不生效，底部出「这里要你亲手点，模拟的点击不算」。
- [ ] 6. 真机：从别的设备串流这台 Windows，点 rApp 的窗口 → 不注入，那边提示「那边是 rApp 自己的窗口，rApp 不操作自己」；rApp 在前台时打字也不进。系统模式（secure helper 连着）下再试一次。

### 远程右键菜单「粘贴」（SF-261212-06，feat/menu-paste，2026-12-13）

本机复制、远程右键菜单点「粘贴」，粘出本机那段字。Mac 被控端在 TextEdit 里实测过一次（脚本当客户端，同一台 Mac）；下面都没做。

- [ ] 0. **Windows 门禁**：改了 `rust/host-windows/src/win/uia.rs`（`cfg(windows)`），要在 Windows 机器上跑 `scripts/check-windows.ps1`。Mac 上只做了 `--target x86_64-pc-windows-msvc` 的 clippy。
- [ ] 1. 两台机器：本机复制一段字，在远程 Mac 的 TextEdit / 备忘录 / Safari 网页文本框里右键 →「粘贴」→ 粘出本机那段字。
- [ ] 2. 同上，被控端是 Windows：记事本、资源管理器地址栏、Edge 地址栏的右键「粘贴」（UIA 认菜单项，没在真机上试过）。
- [ ] 3. 远程复制得比本机晚：右键「粘贴」粘远程自己的。本机复制的是密码（1Password 等）：粘远程自己的，不提示。
- [ ] 4. 右键后点别的项、按 Esc、或者等 10 秒以上再点「粘贴」：远程剪贴板没变成本机的字。
- [ ] 5. iPhone、安卓当客户端（长按出右键）：本机复制得更晚时，右键那一下会读本机剪贴板，看会不会弹「允许粘贴」/「已读取剪贴板」。
- [ ] 6. 已知限制，确认能接受：远程剪贴板里没有文字时，原生应用（TextEdit、备忘录、终端）的「粘贴」是灰的，点了没用；副屏上不支持；用键盘在菜单里选「粘贴」不支持；Linux 被控端不支持。

### 主机资源诊断（SF-261211-01，feat/sf-261211-01-diag，合并 e4ca5a05，2026-12-13）

设计 `docs/superpowers/specs/2026-12-13-rapp-resource-diag-design.md`。只支持 macOS；测试里只用假 Host 目录，没在真机上开过诊断。

- [ ] 本机：点余力那一行 →「找原因」：开出终端「资源诊断 <编号>」，里面是 Host 设置选的 AI 工具（没设就是找到的第一个），读 TASK.md 开始分析；默认放开的 4 个 AI 工具不弹「允许」
- [ ] AI 写完 plans.json：面板几秒内列出原因和方案；暂停方案写着会停哪几条定时任务，建议标「rApp 不会替你做」
- [ ] 点「执行」→ 确认框 →「执行」：Host 设置里那几条定时任务变成东家停的，Host 自己打不开；面板写「已执行」，「执行记录」和 `rapp diag log` 都有这一条
- [ ] 同一个方案再点一次：说已经执行过；关掉面板再点「找原因」：30 分钟内回到这次的方案，不开新终端
- [ ] 「改提示词」改一句、保存，再分析一次：新的 TASK.md 里是改过的话；「恢复默认」能换回
- [ ] 另一台 Mac 的余力 →「找原因」：终端开在那台上；方案、执行、记录都在那台
- [ ] 平板（经 hub）同上走一遍；手机界面没有入口（第一版不做）
- [ ] 「需要你」里 CPU、内存、磁盘的提醒有「找原因」；Windows、Linux 设备没有
- [ ] 命令行：`rapp diag`、`rapp diag show`、`rapp diag apply 1`（问一次 y）、在 rApp 的终端里 `rapp diag apply` 被拒
- [ ] opencode、agy、codex 带一句话启动的参数（`--prompt`、`--prompt-interactive`、直接跟话）在真机上确实开始分析

### rapp app 执行层（Opus 重做，feat/app-redo，2026-12-13）

规格 `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（0.1 优先），计划 `docs/superpowers/plans/2026-12-12-rapp-app-commands-a-exec.md`，验收 `…-a-acceptance.md`。Sonnet 写的旧实现（第 1、2 段）已撤下换成这一版。

- [x] 命令层（服务、`rapp app` 命令、东家点头、两边记录）：feat/app-cmd，计划 `…-b-commands.md`，验收 `…-b-acceptance.md`
- [x] 0.15.211 装好后实测（2026-12-13，普通终端）：`rapp app ls` 带 `trusted:true`（辅助功能授权跟着服务走）；Antigravity「rapp-probe」send 出卡、东家点允许后发出，wait done，read 取回 OK-61；全文只在 `~/rapp/local/app-log`
- [x] Host 终端实测「允许使用」（2026-12-13）：第一句出卡、东家点允许使用后发出（approved），第二句不出卡直接发出（记录里 approval=trusted），两句都取回；放行记在 trust.json 的 app:250068177/antigravity-app
- [x] Host 发给 Grok Bot 每句都出卡（2026-12-13）：两句各出一张卡，没有「允许使用」；第一句东家点允许，因 Grok 当月额度用完按发送没反应，字清掉、返回 4；第二句拒绝返回 6
- [x] Host 对 Claude 整条链路（2026-12-13，「ACC-2 回复测试」）：出卡、东家点头后发出，wait done，read 取回 OK-91
- [ ] Grok 额度恢复后补一次 Grok 发、等、取的整条链路
- [ ] Grok Bot 当月额度用完了（界面 Monthly spend limit reached），恢复后整条链路再走一遍；Claude 也走一遍整条链路
- [ ] 发版说明提一句：旧版 app 上，Host 的「允许使用」卡片按钮还显示「允许这一次」，点了会长期放行
- [ ] 装好的 rApp 由服务拉起 `rapp-host app` 时，辅助功能授权是否跟着走（发版后真机验）
- [ ] 没测：窗口在另一个桌面；没开始的新对话（单测有）

### rapp app 第二期第一段：清空、按键（feat/app-keys，2026-12-13）

- 2026-12-13 真机（执行层）：Claude、Grok Bot 过了，结果见验收文档；还剩：Antigravity 整套（在试验对话 rapp-probe 里，先 peek 核对对话名）、窗口最小化时按键、发版后装好的 rApp 上 key enter 出卡、Grok 额度恢复后的回车
- 2026-12-13 装好的 0.15.222，Antigravity「rapp-probe」空框：clear 回 0（已经是空的）、esc 回 0、delete 回 0（一个键没按）、enter 回 2「输入框是空的」没出卡；send 出卡点允许后发出，wait done，read 取回 OK-121。Host 和本机终端同时跑时：一次 delete 回 3「过一会儿再试」（排队撞车，单独重跑回 0），Host 的 send 回 11；Host 的 read 取走了本机终端那句的回复（读回复按 app 不按终端，规格如此；10 分钟内再读给 repeat）。还剩 Antigravity 上有 Host 留下的字时的删除、清空、先清后发、key enter 出卡（造留下的字要有人在发话时动鼠标）

规格 `docs/superpowers/specs/2026-12-13-rapp-app-keys-design.md`，计划 `docs/superpowers/plans/2026-12-13-rapp-app-keys.md`，验收清单 `docs/superpowers/specs/2026-12-13-rapp-app-keys-acceptance.md`。

- [ ] 1. `send` 中途动鼠标留下字，`clear` 回 0「清掉了 N 个字」、框空了；三个 app 各 3 次
- [ ] 2. 框里是手打的字：`clear`、`key … delete`、`key … enter` 都回 2，字一个没少
- [ ] 3. 留下字后直接 `send` 新话：0，对话里只有新话
- [ ] 4. 留下字后 `key … delete,delete`：0「按了 2 个键，输入框里还有 M 个字」；接着 `clear` 仍回 0
- [ ] 5. 留下字后 `key … enter`：Claude、Antigravity 第一次出卡（「允许使用」），Grok Bot 每次出卡（「允许发送」）；点允许后 0，`wait`、`read` 取回回复
- [ ] 6. 一次按几个键时中途动鼠标：10，说明里写按到了第几个
- [ ] 8. 卡片出来后、点允许前手动改框里的字：2「框里的字变了，没按回车」，回车没按
- [ ] 9. 最小化的 Claude 上 `key … delete`：还原、激活一次再切回，删一个字，又最小化；前台不变
- [ ] 7. 前台是别的 app 时 `key`：前台不变，键只落在目标 app 的输入框
- [ ] Claude、Grok Bot 设空值能不能清干净（清不干净回 Task 3 补删除键，先加测试）
- [ ] 三个 app 上回车是不是发送
- [ ] `local/app-log`：`clear` 两端有原文，`key` 只在 app 所在设备有框里的字；服务日志里没有正文
- [ ] Grok Bot 额度用完时，它的各项记下来另测
- [ ] 发版说明提一句：Host 能清掉自己留在输入框里的字，能按删除、回车、Esc

### 内置浏览器 · 一个浏览器（feat/web-browser，2026-12-10）
iPhone、iPad、安卓手机、安卓平板各过一遍：
1. 终端里点 https://example.com：应用里开，顶栏写 example.com，有「前进」「在浏览器打开」「分享」「完成」；网页里的链接在本页走。 — iPhone 通过（2026-12-11）
2. 网页里走几页后「返回」/安卓返回键/iOS 边缘右滑：先在网页里退，退到头才回终端。 — iPhone 通过（2026-12-11）
3. Markdown 里点网址：网页压在阅读页上；「返回」回阅读页、位置还在；「完成」直接回终端。 — iPhone 通过（2026-12-11）
4. 阅读页里点同目录的 .md、图片、.html：各放一页（图片带「原图」，HTML 顶栏是文件名）。 — iPhone：.md 和 .html 通过（2026-12-11），图片没试
5. 取来的 HTML 里点网址：放一张网页；它的脚本自己跳网址不放。
6. 登录 GitHub，关浏览器、杀应用再开：还登录着（安卓设置里写了「不留登录」的设备除外）。
7. 「清除网页数据」→「清除」：再开已退出。手机在设置，平板在全局设置。
8. 别的设备的终端里点 http://localhost:3000：不开，提示「这个地址在〈设备名〉上，这里打不开」。
9. 连开 21 页：不卡不崩；返回到底是第 2 页。
10. 下载 zip：提示「这里不能下载…」；https://expired.badssl.com：不开，提示证书有问题。 — iPhone：证书一半通过（2026-12-11），下载没试
11. 网页要相机、话筒、定位：都被拒，没有系统弹框。
12. iPad 接键盘：网页输入框能打字，字不进终端。
13. 安卓平板：网页滚动不卡不花屏，输入框能弹软键盘，转屏大小对。
14. Web 检查器 / chrome://inspect：副本页的 document.cookie 看不到网页登录的 Cookie。
15. 模拟器里没有跑 reader_demo 截图，上面各条一并在真机看。

### AI 用量卡片的时效（fix/ai-usage-fresh）

- [ ] 1. 开两个 Claude Code：A 一直在用，B 闲着；回到 B 敲一句。卡片上的 Claude 余量不倒退回 B 手里的旧数
- [ ] 2. Codex/agy 半小时没用：卡片上它那一段变灰，其他段颜色照旧；详情里那一行写「最后刷新 HH:MM（N 分钟前）」
- [ ] 3. 另一台设备上开着 AI 用量，拔网线或让它睡眠 30 分钟以上：卡片整块变淡，详情顶上写「最后刷新 HH:MM（N 分钟前），之后没有新数据」；网络回来后 3 分钟内恢复
- [ ] 4. 详情顶上平时有一行「最后刷新 HH:MM」，一分钟内会跟着走
- [ ] 5. agy（fix/agy-quota-rows）：详情里 agy 只有「Gemini」「第三方」两行，每行写「5 小时 … · 本周 …」，没用过的写「没用过」，没有「Context window」；过期时「最后刷新」只写在「agy · 套餐」那一行；卡片上 agy 剩的是真正额度里最紧的那项，不是上下文占用

### 会话历史第 2 段：收起和接回（feat/session-park）

2026-12-10 实机验收（0.15.176，问题修好后 0.15.179 重测）：1、2、3、5、6 过，4 的前半（送 `/clear`）过；4 的后半（窗口里直接敲）、6b、7（看界面）、8（另一台设备）没测。记录在 `docs/superpowers/measurements/2026-12-10-rapp-session-history-p2-acceptance.md`。

规格 `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md` §7，计划 `docs/superpowers/plans/2026-12-10-rapp-session-history-p2.md`。

- [x] 1. 用 `rapp term open -- claude` 开两个同目录的 claude，各说一句暗号，各自 `rapp term park` 再 `rapp term resume --run`，各自答得出自己的暗号，第 2 行是 `convo=id`
- [x] 2. 在终端 A 里 `rapp term open`（不带命令）开终端 B，在 B 里手敲 `claude`、说暗号；回到 A 运行 `park`：B 的屏上出现 `Session renamed to: rapp-<编号>`，`resume` 是 `convo=tag`，接回答得出暗号。前提：park、resume 只认命令开的终端、只能在开它的那个终端（A）里运行；人在 Terminal 里自己开的 B 回 `not own`，在普通 Terminal 里运行回 `no caller`
- [x] 3. codex 同 2（也是 A 用 `rapp term open` 开的 B 里手敲 `codex`，在 A 里 park/resume）；另看 codex 干活时在 B 的窗口里敲一段草稿、停下后在 A 里 park：不送 `/rename`，接回是 `convo=latest`；opencode 同 1
- [ ] 4. 发过 `/clear` 的 claude 收起再接回：不是 `convo=id`；直接在 Terminal 窗口里敲 `/clear` 也一样
- [x] 5. `rapp term park` 一个正在干活的：报错、退出码 3、终端还在；`--force` 收得掉
- [x] 6. 「结束终端」的和收起的都能 `resume`；重启后恢复提示里没有收起的。前提：两个都得是同一个终端 A 用 `rapp term open` 开的，`resume` 在 A 里运行（界面「结束终端」结束的那个也要是命令开的，人开的回 `not own`）
- [ ] 6b. 界面上恢复做到一半停下（比如第 2 个窗口超时）而第 1 个接的是最近一次对话：提示行是停下的原因，后面接着「；接的是这个目录最近一次对话，可能不是原来那次」。恢复刚报超时就在调用方终端里 `resume` 同一个：回 `busy`，不多出一个窗口
- [ ] 7. 界面上恢复一个只能接最近一次的：提示行有那句提醒
- [ ] 8. 别的设备上 `rapp term park`、`resume` 这台的终端；旧版本那台回 `old device`（「版本旧，不支持这条 rapp term 命令，什么都没做」，退出码 3；它在 `term_cmd` 里回的是 `unknown op`，这边转成 `old device`）
- [x] **R7** agy 按名字接：收起时 `/rename rapp-<编号>`，接回前用 `agy conversations list --limit 0` 查成 ID，再 `agy --conversation=<ID>`；agy 找不到时不报错、开空对话，必须先查（feat/agy-resume，规格 D82–D85：收起时就查成 UUID 存下；开发版 rapp-term 配真 agy 1.5.28 收起过一次，存下的是原来那次的 UUID）
- [ ] **R7 发版后实测**：`rapp term open -- agy`，问一句暗号，`rapp term park`，`rapp term resume --run`：第 2 行 `convo=id`，命令是 `agy --conversation <UUID>`，答得出暗号；agy 里自己 `/rename` 过的，接回是 `convo=latest` 和那句提醒
- [ ] **性能重测** 机器闲时（没有别的会话在编译、跑测试）跑 `cargo test --release -p rapp-term --test perf -- --ignored --nocapture --test-threads 1 f3_f5_states` 和 `f1_output`：2026-12-10 合并前吞吐几轮都作废（关对关差 2.4%–33%），没测到超线也没干净地过；超线就回来查第 2 段（规格 §8.2）
- [x] **R12** 执行权限的放行卡片常作废（「终端变了，什么都没有送」）：带 `zsh -c` 的 `open` 3 次全作废、只按键的 5 次全作废，作废那一刻时间线里有一行 `in keys -`，见探查文件「顺带看到的」
  - 2026-12-11 查明并修了（fix/gate-answer-race）：东家点「允许这一次」后，serve 先让终端送命令、送完才把卡片记成已允许；送的那一下本身就是输入，这期间 serve 的任何一次巡查（发命令那边的等待每秒一次、状态有变也会触发）都会把卡片当成「终端有人打了字」作废，命令其实已经送到（所以作废那一刻有 `in keys -`、屏上多了空提示符；带 `zsh -c` 的 `open` 作废后新终端被结束）。直接带程序的 `open` 不往 shell 里送，所以不受影响。现在开始送之前先把卡片标成「正在送」，巡查跳过它，第二个答复也进不来（以前两个「允许」同时到会送两遍）。
  - [ ] 发版后重测：`rapp term open … -- zsh -c '…; exec zsh -i'`、`send '' --no-enter --keys esc`、往空闲 shell 送命令，东家批后都应「成了」，`rapp term show` 里有送进去的那一行、不再被结束
- [ ] **验收后修了（fix/session-park-accept，规格 D54–D58），发版后重测**：第 3 条 codex 手敲、park、`resume --run` 是 `convo=tag` 并答得出暗号（屏上出现名字以后才收；3 秒内没出现就是 `convo=latest`）；opencode 用 `rapp term open -- env XDG_…=… opencode …` 开：进程带 `--session ses_rapp…`，接回预填的命令带着 `env XDG_…`，`convo=id`；park 回来立刻 `resume` 不再报「还开着」；`rapp term show` 的 resume 行有 `convo=…` 和预填的命令
- [ ] **不修（记下）** 没有调用方（`env -u RAPP_TERM`）时，对还开着的终端 `resume` 先回「这个终端还开着，不用接回」（退出码 3），没先回 `no caller`：`resume_cmd` 先查编号活没活，再查调用方（验收第 7 条小问题）

### 会话历史第 3 段：盘点清单（feat/session-inventory）

规格 `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md` §9，计划 `docs/superpowers/plans/2026-12-11-rapp-session-history-p3.md`。

- [ ] 1. Mac：侧面板「会话」点「盘点」，开着 3 个 claude（一个停在问题上、一个做完、一个在干活）：顺序是等你、做完、在干活，第一行是各自的第一句话，第二行末尾「开了 …」
- [ ] 2. 切到一个项目：只剩这个项目里的；切回全部又都在
- [ ] 3. 在盘点里点一个空闲终端的「收起」：它从上面消失，「已收起」的数加 1；展开、点「接回」：同一个编号回来，目录对；claude 接的是原对话，接不准的提示行有那句提醒
- [ ] 4. 收起一个正在干活的：先问；取消什么都不发生；确认后收掉
- [ ] 5. 「看记录」：开着的、收起的、结束了的各看一次；一份很长的能「接着看」
- [ ] 6. iPad 上的侧面板同 1–5
- [ ] 7. 另一台设备（Linux 或另一台 Mac，经 relay）的终端：收起、接回、看记录都行；旧版本的设备：没有折叠、没有按钮，行照样按档位列
- [ ] 8. Windows 设备：没有收起、接回按钮，没有折叠
- [ ] 9. 发一句带 `API_KEY=abc123` 的话当第一句：盘点里是 `API_KEY=‹密钥›`；本机 `rapp term show` 的起因照旧
- [ ] 10. 新装、没项目、没历史：「会话」里只多一个「盘点」芯片，点进去和「会话」一样空
- [ ] 11. Windows 机器同步这一段时跑一次 `scripts/check-windows.ps1`：`rust/term/src/pty/local.rs` 的 `Status::first`、`Status::started` 新加了 2 处 `cfg(not(unix))` 的分支（本机只用假 C 编译器过了 Windows 目标的 clippy）
- [ ] 12. 收起时那个终端没回话（比如 holder 卡住）：不弹确认框，提示「终端没有回应，稍后再试」；展开「已收起」时一台设备没问到，点那行灰字能重问

### Host 能力分层第 1 段：`rapp host`、组件巡检、跨 harness 技能（feat/host-cli-p1，2026-12-10）

规格 `docs/superpowers/specs/2026-12-10-rapp-host-cli-design.md`，计划 `docs/superpowers/plans/2026-12-10-rapp-host-cli-p1.md`。库、CLI、组件都有单测；组件在 testkit 里用真 rapp-term 和脚本 Host 跑过“等你定答复 → 送‘巡检：…’、手机收到 clear”。Windows、Linux 只做了 `cargo check` 交叉编译，没跑测试。迁移步骤在规格 §11。

- [ ] 1 Host 目录 `rapp host init` → 写出 rapp-host.json，导入 实验/已发.md；`rapp host patrol --dry-run` 和 `bin/host patrol --dry-run` 说的变化、要发的 key 一样
- [ ] 2 组件设置加 `"patrol": true`、`say` 改成 240 分钟 → 15 分钟后 实验/巡检日志.md 多一行“（rapp）”；Host 终端里没有被送字
- [ ] 3 让一个终端停在确认框 → 下一轮手机收到 patrol；答掉后再一轮收到“已从 blocked 恢复”
- [ ] 4 在 等你定.md 里把一条改成 `- [x]` 并写答复 → 下一轮 Host 终端里出现“巡检：等你定第 N 条有了答复：…”，手机上这条的提醒消失
- [ ] 5 改一下 巡检清单.md → 下一轮 Host 被叫醒，原因列出这个文件；Host 在忙时等它停下才送
- [ ] 6 `rapp host install --harness claude` 后 Host 用新的 rapp-host-patrol 技能处理“巡检：…”；Codex 的 Host 用 `--harness codex` 写出的 AGENTS.md 一节
- [ ] 7 Windows 机器：`rapp host init/patrol --dry-run` 能跑，组件巡检能叫醒 Host（Windows 的门禁和真机）
- [ ] 8 Linux：`rapp host patrol` 能跑（组件在 Linux 上不支持，巡检靠手动或 cron）

### Host 档案第一期（feat/host-profile-p1，2026-12-10）

规格 `docs/superpowers/specs/2026-12-10-rapp-host-profile-p1-design.md`（§7 的 14 条验收），计划 `docs/superpowers/plans/` 下同名。库、组件、命令、界面都有单测；没有在真机上跑过。和规格字面不同的几处记在规格「实现时和上文字面不同的地方」。

- [ ] 1 `rapp-host.json` 里没有 `profile`：`rapp host profile` 打印终端的名字和「入职日没写」，退出码 0；别的 `rapp host` 命令照常
- [ ] 2 加上 `profile`（名字、入职日、2 条版本）：打印名字、第几天、第 2 版和说明；入职日改成明天、版本顺序写反、头像写成 `../x.png`，每一样都被 `check` 拒绝并说明错在哪
- [x] 3 在 Host Agent 终端里让 harness 干 10 分钟活：`rapp tokens tasks --json` 里那个任务有 `"crew":"self"`（2026-12-18 Host 小弟只读验过：`rapp tokens tasks --json` 里 Host 终端 term:pty:1797519238T00、cwd 为 Host 目录的任务 claude:71dfb478… 带 "crew":"self"）
- [x] 4 让 Host 用 `rapp term open` 开终端跑 Claude Code 干 10 分钟：任务有 `"crew":"child"`；用户另开终端、换目录跑 Claude Code：没有 `crew`（2026-12-18 Host 小弟只读验过：`rapp tokens tasks --json`：Host 开的终端（work-time、backlog、dsh-dev 等）的任务都是 "crew":"child"；东家自己开的 zsh、zsh-3 的任务没有 crew（共 41 个任务：child 29、self 2、无 10））
- [ ] 5 用户在子终端的同一个目录里再开一个终端跑 Claude Code：用户的任务没有 `crew`，子终端里已标上的不变，之后子终端新开的会话也不记
- [ ] 6 第 3、4 条之后跑一轮巡检：`.rapp-host/days.jsonl` 今天那行 `work_min` 约 20、`self_min` 约 10、`tasks` 是 2；档案「派出去的」约 50%
- [ ] 7 结束 Host 终端里的 harness，等组件重新运行：`attendance.jsonl` 多一行 `why` 是 `term`、`back` 是 `rapp`；档案今天掉线 1、自己回来 1
- [ ] 8 关掉 Host 组件 5 分钟再打开：多一行 `why` 是 `off`；今天在岗占比不因这 5 分钟下降。关着的时候重启一次 rapp 服务再打开组件：照样是 `off`，不是 `service`
- [ ] 9 停掉 rapp 服务 5 分钟再启动：多一行 `why` 是 `service`，在岗占比下降；停 1 分钟再启动：不多行
- [ ] 10 AI 用量里填月费 $200：`fee_usd` 是 200 除以当月天数，用满率是工作量除以工资；清掉月费：工资和用满率显示「—」
- [ ] 11 过了零点：昨天那行不再变，今天新开一行；重启服务，`days.jsonl` 已有的行不变
- [ ] 12 从另一台设备取 `host_profile`：和本机 `rapp host profile --json` 一样，头像也在；手机卡片上是头像，点进去是「档案」页；关掉 Host 组件：取到 `component_off`
- [x] 13 补记：在用户这台 Mac 上加入职日 2026-12-04 之后，`days.jsonl` 有那天以来的行，带 `backfilled: true`，`self_min` 等于 `work_min`（2026-12-18 Host 小弟只读验过：`days.jsonl` 第一行 2026-12-04，12-04 到 12-09 六行都带 "backfilled":true，且 self_min 等于 work_min（48/0/0/27/48/115））
- [ ] 14 Linux 上 `rapp host profile` 能运行，读得出名字和入职日
- [ ] 15 Windows 机器：过 `scripts/check-windows.ps1`，并做上面第 7、8、9 条（心跳和考勤在 Windows 上要能用）
- [x] 16 用户这台 Mac 手动在 Host 目录的 `rapp-host.json` 里加 `profile`（名字 Taichi Mori，入职日 2026-12-04，版本照实写），不重启，5 分钟内（或下一轮巡检后）看第 13 条的补记（2026-12-18 Host 小弟只读验过：`rapp host profile --dir /Users/bruce/rapp/agent/250068177` 打印「森·太一 入职 2026-12-04 · 第 15 天 · 第 1 版（2026-12-04 起：Claude Code，Opus 5.5）」；名字现在写的是中文「森·太一」（即 Taichi Mori））

给发版 session 的发版说明（照 CLAUDE.md「写给用户看的文字」）：

```
Host 有了自己的档案：干了多久、干了多少、钱花得值不值，一页看清
- 点终端卡片上的「Host」标记（有头像就是头像），进「档案」页：入职第几天、第几版，今天、这一期、累计的出勤、工时、工作量、工资和用满率
- 在命令行运行 rapp host profile，看的是同一份档案
- 已经在用 Host 的，要自己写一次档案：在 Host 目录的 rapp-host.json 里加上下面这一段
  "profile": {"name": "Taichi Mori", "since": "2026-12-04", "avatar": "头像.png", "versions": [{"since": "2026-12-07", "note": "换成 Fable 5.2"}]}
  名字、入职日、头像、版本都写在 "profile" 里面，写在最外层会让巡检停下
- 头像是 Host 目录里的 PNG 或 JPEG，不超过 512 KB；头像和版本可以不写
- 写完不用重启。开着「AI 用量」的话，几分钟内补上入职日以来的工时（最多补 90 天）
- 退回旧版前，先删掉 rapp-host.json 里的 "profile" 这一段，不然巡检会停
```

### 内置浏览器第 1 段：手机和平板的阅读页（feat/browser-p1，2026-12-10）

规格 `docs/superpowers/specs/2026-12-09-rapp-built-in-browser-design.md` §10 第 1 段，计划 `docs/superpowers/plans/2026-12-10-rapp-browser-p1.md`。iOS 在模拟器里跑过真加载（RunnerTests 的 ReaderTests），安卓只跑了 JVM 单测和 `build-android.sh debug`，**安卓整条链路没有在任何设备上开过**。

- [ ] 1 iPhone（Duo）和安卓平板：点一份带流程图和时序图的 `.md` → 图在正文里，中文不出框；系统切深色，图的颜色跟着变；转屏后图按新宽度重画
- [ ] 2 公式、代码高亮、表格、任务列表、脚注都对；开头的 YAML 折成「属性」，点了展开
- [ ] 3 文档引用旁边目录里的两张图 → 都显示；引用一张网上的图 → 不取，显示「网上的图：网址」一行，点了交给系统浏览器
- [ ] 4 文档里写 `<script>` 和 `<img src=x onerror=…>` → 都不执行（自动测试已覆盖：Node + iOS 模拟器；安卓没测过）
- [ ] 5 「大纲」：手机从下面弹出、平板在右边；点一个标题正文到那里；滚动时当前标题在大纲里标出来；有 `.toc.md` 时显示的是它，里面的 `#标题` 链接能跳
- [ ] 6 有卡片时点「卡片」看得到（每一行都留着）；没有时点「生成卡片」→ 那个会话收到一句话、按钮变灰、写好后「卡片」自己出现；会话在等人回答时不送，底部提示原因
- [ ] 7 原设备离线时点取过的文件 → 顶上写「这是某时取的」
- [ ] 8 阅读页开着时网页视图没发任何网络请求：iOS 用 Safari 的 Web 检查器（调试包）看 Network；安卓用 `chrome://inspect`（调试包）看。iOS 另有内容规则、安卓另有 blockNetworkLoads 兜底
- [ ] 9 iPad 接键盘，阅读页开着时打字 → 终端里不多出字
- [ ] 10 一份 1 MB 的 Markdown → 2 秒内能看到开头（jsdom 里第一批 318 ms，真机没量过）
- [ ] 11 阅读页里点同目录另一份 `.md` → 再盖一张阅读页，「完成」回到原来那张；点一张图片的链接 → 系统预览（这一段的做法，第 2 段换成图片页）；点 `../` 出了目录的链接 → 提示「这里打不开这个链接」
- [ ] 12 安卓：阅读页上再开一个取来的 HTML → 叠在上面，关掉回到阅读页（以前开 HTML 会先关掉下面那张）
- [ ] 13 包体：安卓 APK、iOS 包各多了多少（阅读页产物 1.5 MB，估计值）

### 阅读页顶栏和系统操作统一（feat/reader-toolbar，2026-12-10）

规格 `docs/superpowers/specs/2026-12-10-rapp-reader-toolbar-design.md`。阅读页改成嵌在 Flutter 里的网页视图，顶栏是应用的 DocBar。模拟器上看过顶栏；下面这些只能真机看。

- [ ] 1 iPhone（Duo）、iPad：阅读页顶栏和主程序的工具栏一样高、同底色、同分隔线；返回、大纲、卡片、生成卡片、分享都能点；颜色跟着「全局设置」里的主题
- [ ] 2 安卓平板：同上；网页滚动不卡、不花屏（TLHC 合成）；转屏、分屏后网页大小对
- [ ] 3 网页里点同目录的 `.md` 一下就开新的一页；点网址交给系统浏览器；长按选字不会误开链接；返回一层层退回
- [ ] 4 iPad 接键盘：阅读页开着时打字，终端里不多出字（以前靠原生外壳挡，现在靠 Flutter 的 KeepKeys）
- [ ] 5 Safari Web 检查器 / `chrome://inspect`：阅读页没有任何网络请求
- [ ] 6 「生成卡片」整条：会话收到一句话、顶栏按钮消失、栏下写「已经请它写了…」，写好后顶栏出现「卡片」，点开在页面里
- [ ] 7 大纲：手机从下面弹出、平板在右边；再点一下「大纲」收起
- [ ] 8 （顺带发现，改前就有）行内公式 `$E = mc^2$` 在两个模拟器的阅读页里都没排成公式，原样显示；块公式 `$…$` 没看。查 KaTeX 行内规则

### 机主的桌面跟着屏幕走（feat/login-window，2026-12-09）

先在 Mac 上 `sudo rapp screen install`，人在机器前。

**已知问题（2026-12-10，用户在另一台 Mac 上遇到）**：用过 rApp 的「登录窗口」/测试程序后，那台 Mac 的快速切换用户点了没反应，loginwindow 日志 `switchToUser called with mSwitchInProgress already, exiting`；注销一次恢复。怀疑 `CGSCreateLoginSession` 绕过了 loginwindow 的 FUS 状态。待用户贴 `log show --last 2d … loginwindow | grep FUSServer…` 确认后，改成请 loginwindow 自己切（SACSwitchToLoginWindow），并在切换后核对屏幕确实到了登录窗口。修好前别在那台 Mac 上用「登录窗口」。

**合并时还没做的**：计划 Task 1（正式签名的 rapp-host 在登录窗口和 rapptest 里能不能抓到画面）用户 2026-12-09 决定先合并、第二天再测：`sudo .worktrees/login-window/scripts/probe-login-entry/start.sh rapptest --host`。抓不到就改走规格 §3 的 C（系统「屏幕共享」）。规格 `docs/superpowers/specs/2026-12-08-rapp-login-window-design.md` §7。

- [ ] 0 没装组件时，屏幕在登录窗口 →「桌面」那一行写「屏幕上是登录窗口，要装系统组件才能看到」并给出命令
- [ ] 1 远程连机主，屏幕在登录窗口 →「桌面」显示登录窗口；登录 rapptest，画面 5 秒内跟过去（rapptest 第一次要在它那边允许 rApp 录屏）
- [ ] 2 打字很快时按回车 → 一个字都不落到 rapptest
- [ ] 3 「看 bruce 的桌面」再「看屏幕」，来回切都对
- [ ] 4 菜单「登录窗口」连做 10 次，不黑屏
- [ ] 5 两台控制端同时连机主
- [ ] 6 rapptest 自己的 rApp 仍然只看到 rapptest
- [ ] 7 `sudo rapp screen uninstall` 后组件没了，「桌面」和以前一样
- [ ] 8 rApp 自动更新后，屏幕上的画面照样能起来；重装安装包后 /Applications/rapp.app 仍归 root
- [ ] 9 旧版手机 / 平板连上来，「桌面」还是机主自己的桌面

### 项目数据统一叫 projects，第一步（feat/projects-json，2026-12-08）

规格同上，§8 的 1–6 用真数据的副本、新旧两版中心服务和新旧两版同步代码走过，没碰在用的数据。下面几条要真设备：

- [ ] ① 这台 Mac 升级后：项目、常用、自由区和顺序都不变，`~/rapp/shared/` 里有 `projects.json`
- [ ] ② 一台升级、一台没升级：两边各改一个项目的名字，两台都看到两处改动
- [ ] ③ iPhone 和安卓升级后，项目都在
- 数据目录里已有的 `README.md` 不会改，里面还写着 `workspace.json`
- 已知的少见情况（审查 2026-12-08，没修）：
  - 项目并进了另一个，另一个后来删了；别的设备在那之前给自己的那份改过名、之后才接上：改过名的这份会跟着没掉
  - 退回老版本，同名项目在那里合成一个，又从里面去掉一个成员；再升级，这个成员会回来
  - 第一次接上时合并同名项目，另一台正好有没发出的改名或删除：并进去的成员会丢。老版本也这样

### 会话卡片两行统一（feat/card-lines，2026-12-08）

规格 `docs/superpowers/specs/2026-12-08-rapp-card-lines-design.md`。flutter test 全过；这台 Mac 没有 Xcode，没在真 app 里看过。

- [ ] ① 总览：Claude 在跑的终端，第一行是它的任务名（前面没有 ✳），第二行 `>_ claude · 在干活 · 终端名`
- [ ] ② 等确认的终端：第二行「等确认」是强调色；鼠标悬停能看到程序的完整消息
- [ ] ③ 串流 Safari：第一行是网页标题，第二行 `▭ Safari · 活动 · …KB/s`；有两个以上窗口时写「N 个窗口」
- [ ] ④ 顶栏会话列表、侧面板「会话」、本机列「终端」、手机设备页：同一个会话写法一样（列表不按设备分组时，末尾多一段设备名）
- [ ] ⑤ 本机列「正在被接入」：GUI 应用显示应用名（不是 com.xxx），桌面显示「桌面」
- [ ] ⑥ 窄卡片：网速最先被截掉，状态始终看得见
- [ ] ⑦ Windows、Linux、安卓：两个图标显示正常，大小和文字协调
- [ ] ⑧ 带「打开」和「#」的卡：标题一直写到卡片右边，按钮在第二行右端，和第二行的文字对齐；「#」好点（触屏 44×26）
- [ ] ⑨ 正在被接入的卡：「断开」在第二行右端，不被压扁
- [ ] ⑩ 手机长按卡片：底部弹出详情（完整标题、程序、状态、终端、设备、程序消息、备注），下面是「项目…」「改标题和备注…」；Mac 上右键仍是菜单
- [ ] ⑪ 长按第二行（有程序消息的卡）：出的是详情，不是悬停提示

### 项目的上下文：CONTEXT.md 和 `rapp ctx`（feat/project-context，2026-12-08）

规格 `docs/superpowers/specs/2026-12-08-rapp-project-context-design.md`。§9 的 7 条在这台 Mac 上都用隔离的数据目录和临时的中心服务走过，第二台是模拟的。下面几条要真的第二台设备：

- [ ] ① 第二台上还没有仓库时运行 `rapp ctx ls <项目>`：打印仓库地址和下一步，退出码 8（§9 第 3 条）
- [ ] ② 第二台拉下仓库、运行 `rapp ctx here <项目>` 后，`rapp ctx ls <项目> --json` 的 `entries` 和第一台一样，只有 `dir` 的绝对路径不同（§9 第 4 条）
- [ ] ③ 一台还没升级的设备改一次项目名，`rapp ctx ls` 的结果不变（§9 第 7 条）
- Windows 集成会话留意：`rapp ctx` 在 Windows 上的路径没有实测。看 `C:\` 开头的绝对路径能不能记进 `local/ctx.json`、再读回来；看 `.git` 找得对不对（普通仓库和 worktree）
- 预设的地址 2026-12-08 逐个对过官方文档，都对得上，没有留空的（`ones` 本来就空着）。Intercom 和 Pylon 的欧盟区地址不同（`mcp.eu.intercom.com/mcp`、`mcp.eu.usepylon.com`），用欧盟区的要自己改
- 已知缺口：令牌单独写在用户名位置的地址（`https://令牌@主机/…`，没有冒号），只认得 GitHub 和 GitLab 的常见前缀（`ghp_`、`gho_`、`ghu_`、`ghs_`、`ghr_`、`github_pat_`、`glpat-`），认出来就拒绝。别家的令牌还是认不出来，会照常记下

### 总览一列哪些显示、哪些折叠：按注意力，位置固定（feat/fold-attention，2026-12-04）

- [ ] ① 一台设备开着 8 个以上终端，让最早的那个跑起任务（卡片底边有流光）：它不在「还有 N 个」里，直接看得见
- [ ] ② 点开一个会话再回到总览：它不会被折进去；24 小时内看过的都一样，重启 app 后也一样
- [ ] ③ 标了 ★ 或加过标注的会话，开着时不进折叠
- [ ] ④ 看着总览时，一个终端跑完了：卡片不消失、不换位置；去看一眼会话再回总览，它才收进「还有 N 个」（要紧的已经够 6 张时）
- [ ] ⑤ 别的终端有新输出、开始干活时，已经显示的卡片不跳位置；新要紧的接在显示段末尾
- [ ] ⑥ 本机列「终端」同样：在跑任务的、刚拿到最前的，不被折
- [ ] ⑦ 选了项目后的「其他 N」和以前一样

### 选应用 6b：Mac 列出装了的应用（feat/installed-apps，2026-12-04）

前提：被控 Mac 和主控都装了这一版（旧被控端不会列，这是预期）。

- [ ] ① 点一台 Mac 的「打开应用 ▾」：先出现正在运行的，片刻后底部多出「其他应用」，是这台 Mac 装了但没开的应用，最近用过的在前
- [ ] ② 「其他应用」里看不到 rApp 自己，也看不到只在菜单栏的小工具（没有 Dock 图标的那种）；名字是中文系统里看到的名字（中文系统下应是「备忘录」「日历」这类），没有 .app 后缀，没有 com.xxx
- [ ] ③ 点「其他应用」里的一个：能启动并进入会话，会话名是应用名；之后它出现在「经常打开」
- [ ] ④ 筛选框打几个字，能筛到「其他应用」里的应用
- [ ] ⑤ 正在运行的、常用的、打开过的，不在「其他应用」里重复出现
- [ ] ⑥ 设备详情页同样有「其他应用」，顺序和菜单一致
- [ ] ⑦ 连着点开菜单几次，菜单不卡；Mac 上装的应用很多时（上百个）菜单滚动顺畅
- [ ] ⑧ Windows、Linux 被控端，以及没升级的旧 Mac：没有「其他应用」，其余和以前一样

### 项目按成员列出 + 后退 / 前进 + 顶栏「最近」（feat/session-history，2026-12-04）

- [ ] ① 选一个项目：项目里没打开的成员在它所在设备那一列出现（虚线卡、写「打开」），点一下就打开；那台设备没贴「#」也会出现
- [ ] ② 项目里的终端已经结束：卡片写「已停止」，点「启动」新开一个并带上原来的标题
- [ ] ③ 成员所在设备离线：那一列照样出现（灰），卡片点不开
- [ ] ④ 顶栏会话列表、侧面板「会话」：同一个项目下也列出这些没打开的成员；回到「全部」就不再列
- [ ] ⑤ 顶栏 `<` `>`：悬停写「后退」「前进」；按看过的先后走（不是列表顺序），没有可退的时 `<` 变灰，没有可进的时 `>` 变灰
- [ ] ⑥ 后退到别的项目里的会话：项目菜单跟着切到那个项目；不在任何项目里的切到「自由区」
- [ ] ⑦ 有布局时后退 / 前进：回到的会话在格子里就聚焦那一格，不在格子里就「看一眼」，布局不变；⌃⌘1–4 照旧
- [ ] ⑧ ⌃⌘[ / ⌃⌘]（Windows / Linux Ctrl+[ / Ctrl+]）和写作面板里的同一组键：和 `<` `>` 一样
- [ ] ⑨ 已关掉的会话：后退 / 前进时跳过
- [ ] ⑩ 顶栏会话列表最上面「最近」：最近看过的 5 个（不含当前这个），最新的在上，卡片第二行带设备名；下面照旧按设备分组；再下面有「别处开着」
- [ ] ⑪ 设备详情页的「终端」一行：写「新建」，点了新开一个终端；只剩开机前存下的终端时写「恢复」，点了弹恢复列表

### 手机：画面铺满 + 会话里只留语音（feat/phone-fit-voice，2026-12-04）

- [ ] ① iPhone 竖屏进一个 Mac 桌面 / App 会话：画面一开就铺满整屏，能拖着看；双击变整张，再双击铺满
- [ ] ② 横屏同上：画面左右铺满，不再缩在中间 480 宽
- [ ] ③ 会话里状态栏和底部横条藏起；「返回」在左上角，好按；回到首页状态栏回来（安卓：导航栏也藏，从边上划能拉出来）
- [ ] ④ 终端「看原样」：字按屏幕宽度显示，光标那一行看得见；A 上终端的行列没变
- [ ] ⑤ 首页、设备页、设置页、底部面板横屏时用满宽度，不再两边留白
- [ ] ⑥ 会话里底部只剩「按住说话」，没有常用语条和按键行
- [ ] ⑦ 右上角 ⌨：打开只有输入框和系统键盘；再按收起；直打时变「收键盘」
- [ ] ⑧ 「⋯」里 Esc、⌃C 发到终端，命令（/new、/compact…）能发；断网时变灰
- [ ] ⑨ 阅读视图打开键盘和输入框时，最新几行还在屏幕上；直打时提示符那一行在回复区上面
- [ ] ⑩ 375×667（SE）上进会话、开 ⌨、开「⋯」都不挤、不溢出
- [ ] ⑪ 双击 App 画面时 A 只收到一次单击，不会误双击打开东西
- [ ] ⑫ 平板（iPad、安卓平板、Duo 展开）完全不变：快捷区、按钮组、整张画面照旧

### 全景直接列出每台设备开着的东西（feat/overview-open-things，2026-12-04）

- [ ] ① 远程设备上有几个文本终端在跑、这边一个都没开：全景那一列「终端」「桌面」下面直接列出它们（虚线卡、写「打开」），点一下打开那一个
- [ ] ② 已结束的终端不出现；这边已经开着的终端只出现一次（实线卡）
- [ ] ③ 在另一台电脑的 rApp 里开着的会话：出现在它所在设备那一列，虚线卡写「在 X 上开着」
- [ ] ④ 「终端」常驻卡：有终端在跑时也写「新建」，点一下新开一个；不再一次把所有终端全打开
- [ ] ⑤ 「打开应用 ▾ → 终端」和「终端」常驻卡做同一件事（新建；只剩开机前存下的终端时弹「恢复」列表）
- [ ] ⑥ 一列超过 6 个：显示 6 个，下面「还有 N 个」，点开后底部「收起」；切走再回全景仍保持展开
- [ ] ⑦ 选一个项目：这台设备上不属于项目的折进列底「其他 N」，点开变淡显示；切项目后又收起
- [ ] ⑧ 项目里的终端在某台设备上跑着、但这边没开：那台设备在项目里也出现
- [ ] ⑨ 本机列：本机终端超过 6 个同样「还有 N 个」；选项目后不属于项目的折进「其他 N」
- [ ] ⑩ 计数行（等你、在忙/空闲、项目「N 个会话」）不因多出来的虚线卡变化；「只看在忙 / 等你」时虚线卡不显示

### 选应用：不再填包名（feat/pick-apps，2026-12-04）

- [ ] ① 总览「打开应用 ▾」和设备详情页都没有包名框，任何地方看不到「包名」和 com.xxx 这样的 id
- [ ] ② Mac 上用 rApp 打开几个应用，再点「打开应用 ▾」：★ 常用在最上，然后「经常打开」（开得多的在前）、「正在运行」
- [ ] ③ 在 Mac 被控端退出一个打开过的应用：菜单里它还在，写着「没在运行」，点一下能启动并进入会话，会话名是应用名
- [ ] ④ Windows 被控端同 ③
- [ ] ⑤ Linux 被控端：只列正在运行的，没运行的不出现
- [ ] ⑥ 退出 rApp 再开，排序和次数还在
- [ ] ⑦ 筛选框打字照旧能筛到「没在运行」的应用
- [ ] ⑧ 设备详情页的应用列表顺序和菜单一致

### 常驻卡不再消失（feat/pinned-cards，2026-12-04）

- [ ] ① 选一个项目：每台远程设备列开头仍是「终端」「桌面」两张卡，位置和「全部」时一样
- [ ] ② 桌面开着但不属于这个项目：项目里「桌面」位显示这个开着的桌面，下面不再重复
- [ ] ③ 贴了项目、还没开会话的设备：列里有「终端」「桌面」，不是空列
- [ ] ④ 项目里「常用」只列属于项目的；切回「全部」全部回来
- [ ] ⑤ 本机列有终端卡时，不再同时显示「没有打开的 app」
- [ ] ⑥ 计数行「只看在忙 / 等你」打开时，常驻卡照旧不显示
跨 NAT 打洞、VPS 部署、Windows 和 Linux 上的服务（Windows 的服务见 Windows 设计 §7）。

### 终端字形：花式下划线、Powerline、盲文、随包字体（RAPP-261209-07，feat/term-glyphs）

在被控 Mac 的 Ghostty 文本终端里跑测试串（2026-12-09 汇报里那段 printf：下划线 / Powerline / Nerd 图标 / 盲文 / 方框各一行），和主控台并排对比：
- [ ] ① Mac 主控台：五种下划线（单、双、波浪、点、虚）和红、蓝、黄三种下划线颜色跟 Ghostty 一致；分号式 58 那段也是绿色波浪
- [ ] ② Powerline：「main ▶ ok ▶」的箭头和左右两边的色块之间没有缝；反显那行两头的箭头方向对
- [ ] ③ Nerd 图标一行没有豆腐块、宽度没把后面的「|」挤歪；盲文转圈的那串点阵清楚、不糊
- [ ] ④ iPhone / iPad 主控台同上；终端字体是 JetBrains Mono（不再是 Menlo），等宽文字的其他地方（日志页等）没有变难看
- [ ] ⑤ Windows 主控台同上
- [ ] ⑥ 旧主控台（本版之前）连新被控端：花式下划线显示成单线，没有多出变暗、粗体或颜色


## 未来规划
- **多窗口 / 弹出窗口**：macOS 已做（见上）；Omarchy 端升到 v4 待做；Windows 见 Windows 设计
- **按区域选编码**（参考 Xpra）：静止的文字区用无损或低色深，正在变的区域用视频编码；见 `docs/superpowers/specs/2026-11-14-rapp-smooth-streaming-design.md`（第二步）
- **按焦点分区串流**（U146–U148）：焦点面板彩色，其余灰度低流量。规格见 `docs/superpowers/specs/2026-11-16-rapp-focus-pane-rules.md`（第 2 稿，可实施第 0 步探查和第 1 步"看得见"，入口是预设里的「智能」）；真的省流量（改编码）另写设计
- **硬件编码**（参考 Sunshine）：A 端用 VideoToolbox 编 H.264/HEVC，作为"看视频"档；B 端用 VideoToolbox 解码。30 fps 全屏动画时比瓦片编码省流量也省 CPU。见 `docs/superpowers/specs/2026-11-14-rapp-smooth-streaming-design.md`（第二步）；暂不排期

## 回顾
- M1 到 M3 按规格定死的接口分给三个子代理并行做，合并时没有冲突，接口这一步省了很多返工。
- M4 卡在一个和代码无关的问题上：一直开着的旧 rapp-host 让新进程抓屏被 replayd 断开。先单独跑 `serve`、再跑旧写法，把范围缩到"新进程"，再看系统日志才找到原因。已记进 lessons.md。
- 没做的：GUI"启停"按钮本身（pkg 已验证装好并启动 LaunchAgent）、卸载脚本和覆盖重装、`--cm` 窗口上的按钮、跨 NAT 打洞、VPS 上的 relay、Windows 和 Linux 的服务，都留给用户实机验收（Windows 的服务现在归 Windows 设计 §7）。

# 权限引导（规格：`docs/superpowers/specs/2026-11-11-rapp-permission-guide-design.md`）
执行方式：我自己按顺序做（后一步要用前一步的字段），每步先写测试、看到失败再实现，每步单独提交；最后派一个新的审查者看整个改动。

- [x] P1 (8fe5497) rapp-host：`check --prompt`、`list-apps` 带 permissions、`serve` 的提示文案（§1）。验证：`./scripts/check.sh` 末行 `EXIT=0`；实机跑 `rapp-host check --prompt --json`、`list-apps --json`
- [x] P2 (e591962) service + 假 rapp-host：`State.permissions` 加锁并在变化时通知、IPC `permissions`、list_apps 带 permissions、open 缺权限后重新 check（§2）。验证：`cargo test`、`cargo clippy` 没有警告
- [x] P3 (4881806) hub：apps 事件转发 permissions（§3）。验证同 P2
- [x] P4 (1fc03d3) GUI：`permissions.dart`、`PermissionsPanel`、本机区块和轮询、首次引导、主机区块提示（§4）。验证：`flutter analyze` 没有问题，`flutter test` 通过
- [x] P5 打包 arm64 pkg/dmg，实机验证 §5 最后一条；整体审查后修 Critical/Important
  - 审查：0 Critical，2 Important 已修（引导对话框里没有「重启」按钮；check 慢/失败会拖住设置页并把权限记成全缺）。测试：`failed_check_keeps_last_known_permissions`、`guide: …重启服务…`、`promptThenOpen …` 先红后绿
  - 实机：屏幕录制深链打开 "Screen & System Audio Recording"；辅助功能深链打开的页面标题是 "Device Control and Data Access"（macOS 27 改了分组？待人眼确认）
  - 留着的 Minor：轮询没有"正在查"保护；`_guard` 用当前选中的主机名；橙色/红色提示重复且授权后不刷新；一次 --prompt 弹所有缺失项；`open` 失败的异常没接；标记文件在对话框显示前写入；LocalSection 没有组件测试

## B 挪窗口与 A 解耦、「移到左上角」（多窗口 spec §4.2、§4.3、§4.5 修订 2026-11-11）

- [x] B 上挪窗口不再发 move；A 挪窗口 B 不动，A 改大小 B 内容区左上角不动。验证：`./scripts/check.sh` 末行 `EXIT=0`；实机（按 PID 找自己开的 Calculator）B 挪了 200 点，A 的 Calculator 没动
- [x] 应用菜单和流量标签右键菜单加「把 A 上的这个窗口移到左上角」，堆叠摆放（`moveToTopLeftMessages`，空位 (0,0)、(28,28)…）。验证：单元测试 RED→GREEN；实机 Calculator 落到 (0,30)

## 剪贴板与编辑器（协议 v5）（规格：`docs/superpowers/specs/2026-11-11-rapp-clipboard-composer-design.md`）

- [x] 1 (ce8b289) 协议 v5 消息 19–25（clip、传输）
- [x] 2 (1cfec04, fix df01058) core：剪贴板种类、编辑器拆分、命名、续传、标题
- [x] 3 (56057d2, fix 99dc22c) core：ClipStore 与可续传的 TransferStore
- [x] 4 (2ef31a3, fix d2fec60) host：旁路连接 fetch/put、每会话剪贴板历史
- [x] 5 (4fb0bfd, fix e65f7dd) host：粘贴到目标 app 并恢复剪贴板
- [x] 6 (5dcb458) hub：旁路连接用自己的 open 转发
- [x] 7 (70d2ab8, fix 96fe896) client：旁路传输、每连接剪贴板历史
- [x] 8 (a40f350, fix 4fbd759) client：多行编辑器、块、附件、复制按钮
- [x] 9 (8fb6e98, fix f5e47f5) client：发送器逐条发到 A
- [ ] 10 实机验收（TextEdit：发送、复制、1 GB 文件续传、非目标 app 不进历史）
- [ ] 10 打包 arm64 pkg/dmg（不替换已装的 /Applications/rapp.app）

## 可观测性（规格：`docs/superpowers/specs/2026-11-11-rapp-observability-design.md`）
执行方式：我自己按顺序做，每步先写测试、看到失败再实现，每步单独提交；最后派一个新的审查者看整个改动。

- [x] O1 `rapp_net::log`（格式、轮转、重复合并、read_recent、目录）；`splice_metered` + `Meter` 计字节（splice 会被 kick 取消，返回值拿不到）；msg 加可选 `name`、`side`。验证：`cargo test -p rapp-net`
- [x] O2 relay：§4.2 事件，`Opts.log`。验证：relay 集成测试含"日志里没有密码和 key"
- [x] O3 service：§4.1 事件、worker stderr 转写、`transfer`/`rejected` 转写、IPC `history`、status 带 `log_dir`、launchd.log 清理。验证：service 集成测试
- [x] O4 hub：§4.4 事件、client stderr 转写、上报 `name`、side 标记。验证：hub 集成测试
- [x] O5 Swift：`--json` 不写 `[stats]` 文本；host 发 `transfer` 事件。验证：`./scripts/check.sh` 末行 `EXIT=0`
- [x] O6 GUI：访问记录、打开日志文件夹；plist 和 postinstall 加 StandardOut/ErrorPath。验证：`flutter analyze`、`flutter test`
- [x] O7 整体审查、修 Critical/Important、打包

## 主界面 S1：外壳与设计语言 + 启动全屏（计划：`docs/superpowers/plans/2026-11-12-rapp-main-window-s1.md`）

- [x] 1 主题 token、四套主题、gui.json 偏好
- [x] 2 状态灯、按钮、两次确认
- [x] 3 hub `focus` 命令 + client 提到最前
- [x] 4 `HubClient.focus` 与会话分组、上一个/下一个
- [x] 5 `MainState`
- [x] 6 顶栏、舞台占位、主题背景
- [x] 7 左侧面板外框、会话标签、主题下拉、图例
- [x] 8 设备标签（本机、远程 app、添加设备）
- [x] 9 主窗口组装、启动全屏、替换 HomePage
- [x] 10 实机检查、打包、记录
- 验证：`flutter analyze` 无问题、`flutter test` 187 个全过；`cargo test --workspace` 90 个、clippy 无警告；`./scripts/check.sh` EXIT=0；每个任务一个实现子代理 + 一个新的评审子代理
- 实机（只用自己起的 service、GUI、Calculator，按 PID 收尾）：启动即全屏（1920×1080）；主题切到 WESTWORLD 后 gui.json 保存、重启保持；设备标签显示在线 · 局域网和 app 列表；打开 Calculator 后舞台占位出现、提示「已打开 Calculator @ …」；「切到窗口」把 rapp-client 窗口提到最前；「结束会话」点一次变「再点一次确认」，3 秒内再点才结束（hub 记 `closed`）；⌃⌘F 进全屏、Esc 先关面板再退全屏
- 实机发现并修好：顶栏全屏按钮会随提示长短左右漂移（0c44535，加了测试）
- 提交：de6e07e..0c44535；打包 `dist/rapp-0.2.0.pkg`、`dist/rapp.dmg`（未替换已装的 rapp.app）
- 未实机验证：360px 窄窗口（只有 widget 测试）；AVATAR 主题的实机外观
- 终审（opus）：Important 1 个——「结束会话」「删除设备」点一次后换了目标仍保持待确认，再点一次会结束/删除另一个；已修（faf2f7b，按目标分键）。同一提交顺带修了：打开失败后回到原来的会话；图例里的灯不再闪。其余 6 个小问题记在下面
- 界面复查（高中生能懂）：分组改「按设备 / 按 App」；添加设备「对方的 ID（同一局域网可写 ID@IP）」；包名框「其他 app 的包名（例：…）」；本机里 Relay 统一为「中继」；会话自己断掉时提示「X 意外结束：原因」，用户结束的仍是「已结束 X」；hub 的英文提示改中文（8b04823）。flutter test 194 个全过
- 留给以后的小问题：主题每次状态变化都重建（性能）；<480px 时提示条占舞台高度且不消失；主题质感（发光字、AVATAR 字重、面板模糊）未做；删除设备时正在进行的探测可能把它算回在线数；用包名打开时会话名显示成包名；「切到窗口」不还原最小化的窗口
- 界面设计层面的建议（等用户定，没改）：添加设备表单藏在远程设备 app 列表下面、会被底栏挡住，建议单独一个「+ 添加设备」；app 名下面显示包名（等宽字）对普通人是噪音；面板打开时舞台上的「打开面板」按钮还看得见；总流量一直是「—」（要等 S3）；设备 ID 用等宽字显示


## Omarchy Rust / GTK 客户端（2026-11-11）
- [x] `rapp-client-core`：v4/v5 协议、五档像素展开、持续 zlib 字典和瓦片增量解码、数据上限、画布命中、Mac 键码映射。
- [x] `rapp-client-gtk` 输出 `rapp-client`：应用画布、镜像菜单、键鼠/滚动/输入框、画质/帧率/采集密度、流量、v5 文字剪贴板接收、hub JSON/EOF 生命周期。
- [x] `scripts/build-linux.sh` 将客户端与 GUI、hub、service 放入同一 bundle；`scripts/test-linux-client.py` 使用独立 Python 编码夹具启动真实 GTK 进程测试。
- 验证：13 项新 core 测试、已有 61 项 Rust 测试、新 crate clippy；GTK 集成覆盖 v4/v5、完整/增量帧、菜单、退出、协议错误、键鼠；通过局域网连接真实 Mac v5 主机并显示 rapp 窗口。
- 限制：Linux 用一个画布显示同一 app 的所有窗口，没有逐窗映射为独立原生窗口；尚无文件/图片剪贴板传输、Linux 采集主机。输入法使用 GTK 本地 Entry，中文预编辑仍需实机人工验收。


### Linux 菜单与流设置对齐最新 Mac
- 参照 `origin/feat/clipboard` 的 `StreamMenu`、`TrafficLabel`、`Geometry`：标题栏流量菜单、客户端菜单、两项预设、三组单选、50–200% 缩放和移动 A 到左上角；流菜单仅显示三种常用画质。
- 密度上下限、1% 相对变化阈值、首次 Hello 的密度与 Mac 一致；持续 zlib 字典和 64×64 瓦片线上格式不变。
- 增加 v5 最近 20 项文字剪贴板历史、复制/发送按钮，Ctrl+V 在空输入框中也留给本地输入框。大文件、附件和多行块编辑器仍未移植。

## 主界面 S2–S6（分支 `feat/main-window-s2-s6`；S7 先不做，S8 不在范围内）
顺序：S2 → S3 → S5 → S6 → S4（S4 第三层要用 S5 的项目、S6 的资源，放最后）。各规格 §6 的假设按默认执行，验收时确认。
- [x] S2 嵌入舞台（规格：`docs/superpowers/specs/2026-11-12-rapp-s2-embedded-stage-design.md`；计划：`docs/superpowers/plans/2026-11-12-rapp-s2-embedded-stage.md`）——代码完成、自动测试全绿；**实机检查待做**
  - 自动验证（2026-11-12）：`cargo test --workspace` 97 过、clippy 0 警告、`./scripts/check.sh` EXIT=0（Swift 311 过）、`flutter analyze` 干净、`flutter test` 314 过；`scripts/package-macos.sh` 出包 `dist/rapp-0.3.0.pkg`（未安装）。
  - 实机检查没做成：检查时用户正在用这台 Mac，并用 ⌘Q 退出了测试 GUI；为了不反复抢焦点，没有重开。§7 逐条（待实机）：
    - [ ] 打开 app，画面在舞台上、没有独立窗口
    - [ ] 点、拖、滚、右键、打字到 A；Esc、⌘W 到 A；⌃⌘F 进出全屏（⌘W 后 gui.log 无键盘断言）
    - [ ] 开合面板、串流菜单、输入区，A 窗口尺寸不变——用 Chess（Calculator 不可改尺寸）；host 只记失败的 resize，要按 `unix id` 读 A 窗口尺寸来判断
    - [ ] 改主窗口大小，停下后 A 窗口改成舞台尺寸，一次（同上，用 Chess）
    - [ ] 两个以上窗口出现标签，点标签切窗口（Calculator ⌘T 纸带）
    - [ ] 分离/放回不重连、画面不黑；独立窗口位置（右→左→错开 24pt）；Calculator 基本↔科学切换时独立窗口跟着变尺寸；⌃⌘D 前后 A 上没有卡住的键
    - [ ] 关掉独立窗口，会话结束
    - [ ] 不在舞台上的会话降到 1 fps
    - [ ] 30 fps 时 GUI CPU 不高于独立 `rapp-client`；两者颜色一致（IOSurface 色彩空间）
  - 只有单测、不做实机：坏帧只结束一个会话（Task 3、6）；滚轮幅度 /4 和触控板（Task 8，Calculator 没有可滚内容）；⌘V/编辑›粘贴、输入区发送、输入法回车（会碰系统剪贴板或输入法设置）；多显示器缩放（只有一块屏）。
  - 已知：hub 退出后，嵌入的会话和独立窗口不会被 GUI 关掉（S2 之前就如此）。
  - 实机检查的脚本在 scratchpad `s2live/`；`tclick.sh` 改用按 PID 判断的 `topatp`（用户机上同时有多个名叫 rapp 的进程）。
- [x] S3 生命周期（规格：`docs/superpowers/specs/2026-11-12-rapp-s3-lifecycle-design.md`；计划：`docs/superpowers/plans/2026-11-12-rapp-s3-lifecycle.md`）——代码完成、自动测试全绿；**实机检查待做**
  - 自动验证（2026-11-12）：`cargo test --workspace` 117 过、clippy 0 警告、`./scripts/check.sh` EXIT=0（`swift test` 237 过）、`flutter analyze` 干净、`flutter test` 395 过。最终审查的 I-1、I-2、I-3、M-6 已修并复审通过。
  - relay 这次有改动（在线探测不再刷访问记录），要重新部署到 VPS 才生效——需用户同意 SSH。
  - §5 逐条（单测已覆盖，待实机）：
    - [ ] 打开 app：连接中 → 活动；A 画面不动 10 秒变空闲，动一下回到活动
    - [ ] 串流菜单「断开」：条目留着、最后一帧 + 斜条纹 + 「重连」；需要你 +1；「重连」后设置和窗口不变
    - [ ] A 上关掉被串流的 app（自己拉起的 Calculator，按 PID）：已断开，原因「A 端关闭了 app」
    - [ ] 停掉自己起的 host：会话已断开；30 秒内设备变离线、需要你出现「离线」一件，恢复后自己消失
    - [ ] 顶栏流量随画面跳动；总流量 = 各活动会话之和
    - [ ] 「结束会话」点两次：条目消失、需要你相应减少
- [x] S5 项目与常用（规格：`docs/superpowers/specs/2026-11-12-rapp-s5-projects-favorites-design.md`）
  - 代码 + 测试完成（计划 Task 1–6，提交到 ee61e67；flutter 519、cargo 207、check.sh EXIT=0）；以下实机条目待用户安排时间（Ruling S5-0）
    - [ ] 待实机：设为常用 → 底部「常用」组；点一下打开、嵌入；结束后回到「常用」
    - [ ] 待实机：建项目加两个成员，「全部打开」停在第一个；「全部结束」点两次都结束，提示「结束 2 个会话」
    - [ ] 待实机：一个会话在两个项目里 → 「按项目」时两组各一次；顶栏上一个/下一个不卡；顶栏第二行「<设备> · <项目> · <任务>」
    - [ ] 待实机：成员所在 host 离线 → 「全部打开」提示「<设备> 离线，跳过 1 个」
    - [ ] 待实机：退出再开，常用、项目、任务都在
    - [ ] 待实机：workspace.json 写坏 → 提示「项目和常用没有读到，已从空白开始」，留 workspace.json.bad
    - [x] 打包：随 v0.5.0 发布（963e9cf，Apple Development 签名，arm64）
- [x] S6 全局资源（规格：`docs/superpowers/specs/2026-11-12-rapp-s6-global-resources-design.md`）
  - 代码 + 测试完成（计划 Task 1–6 + 终审修复，提交到 8b843f6；flutter 572、swift 通过、cargo 208、check.sh EXIT=0）；hub 的 sid 改从毫秒时钟起，重启服务后不再重号。以下实机条目待用户安排时间
    - [ ] 待实机：两个会话各在 A 上复制测试文字 → 资源标签两条，来源对、最新在上
    - [ ] 待实机：固定一条 → 结束它的会话 → 固定的还在、「复制到本机」可用；同会话未固定的没了
    - [ ] 待实机：A 上复制测试文件 → 「复制到本机」有进度 → 进传过的 → 「显示位置」选中下载目录里的文件
    - [ ] 待实机：大文件下到一半「取消」→ 下载目录留 `.rapp-part`
    - [ ] 待实机：流菜单第 5 组只显示当前会话最新两条；「全部剪贴板」打开资源标签、流菜单收起
    - [ ] 待实机：按 PID 停掉一个会话的 host → 它的条目变灰「A 已断开，复制不到」
    - [x] 打包：随 v0.5.0 发布（963e9cf，Apple Development 签名，arm64）
- [x] S4 全景（规格：`docs/superpowers/specs/2026-11-12-rapp-s4-overview-design.md`）
  - 代码 + 测试完成（计划 Task 1–4 + 终审修复，提交到 1f308e1；flutter 637、check.sh EXIT=0）；顶栏按实际显示的按钮算宽度，嵌入模式 300–600 px 不再溢出。以下实机条目待用户安排时间
  - [ ] 待实机：两个会话一个断开 → 全景计数「活动 1、已断开 1」，墙上两块状态各自对
  - [ ] 待实机：全景里点另一块 → 一次点击回到窗口模式、当前会话是它
  - [ ] 待实机：停掉一台 host → 30 秒内那一栏变灰「离线」，「设备在线」减 1
  - [ ] 待实机：两种模式顶栏一致；全景里面板、需要你、串流菜单都正常
  - [ ] 待实机：帧率——窗口模式照选的 fps，进全景 3 秒后 ≤ 1 fps，回来恢复（看 host.log [stats]）
  - [ ] 待实机：灰度截图里七种状态凭形状仍能分清
  - [x] 打包：随 v0.5.0 发布（963e9cf，Apple Development 签名，arm64）

## Linux 0.4.0 内嵌舞台（2026-11-12）
- [x] `rapp-session` 无窗口进程复用 client-core 协议、持续 zlib/瓦片解码；JSON 输入、带长度的 BGRA/事件输出，EOF 断开 socket。
- [x] `LinuxSessionPort` 接通 hub 的 embed 模式、窗口/弹窗裁剪、舞台绘制、键鼠/菜单/流设置/文字输入/文字剪贴板历史；逐帧背压限制图像积压。
- [x] 画面获得键盘焦点后将 Ctrl 映射为 Mac Command；F11/Super 保留给本地，失焦释放按键。hub 退出关闭嵌入会话。
- [x] 构建脚本将 rapp-session 放进 bundle；独立 GTK client 保留。
- 验证：Flutter 318 项通过、1 项跳过，analyze 干净；client-core 16 项 + worker 2 项测试通过，clippy 无警告。新测试覆盖真实 worker 到 Flutter 的完整/增量帧、BGRA 色彩、裁剪、输入/中文、EOF、坏帧隔离、舞台图像和键盘焦点。真实 Mac 连接的远程 app 已在 Linux 主窗口舞台显示。
- 限制：内嵌会话的无重连分离/放回尚未实现（按钮禁用）；图片/文件附件暂不支持（显示明确提示）。

## Linux 内嵌性能修复（2026-11-12）
- 像素更新改为独立 ValueNotifier + RepaintBoundary，不再每帧派发 WindowsEvent 并重建整个 MainState/界面；窗口几何变化仍正常更新。
- 帧处理改为单个正在绘制帧 + 最新待显示帧；等待绘制不再阻塞协议事件，旧的待显示帧被替换，不积累显示延迟。
- Rust 重用 BGRA 分配并将帧头与像素分段写入，移除额外整帧打包复制。兼容独立 GTK client 的原解码 API。
- 验证：319 Flutter 测试通过、1 项跳过；analyze、clippy 通过；Rust 17 core + 2 worker 测试通过。回归覆盖像素更新不触发窗口元数据事件、绘制暂停时错误仍及时处理、增量解码复用缓冲地址。
- 对比脚本 `scripts/benchmark-linux-session.py`（这是 worker 解码/传输吞吐，不是端到端交互 FPS）：1080p 120 帧两轮旧版 46.3/42.9 fps，新版 63.2/64.1 fps；无并行构建的 4K 60 帧旧版 18.9 fps，新版 23.5 fps。4K 稳定 30 fps 尚未达到；BGRA 跨进程传输和 GPU 图像上传仍是后续优化方向。
- 新版已本地编译；未替换 GitHub Release 的已发布附件。
## 插入的严重问题（2026-11-12，用户报告）
- [ ] P1 A 锁屏后 B 无法输入：B 提交时报「A 上的目标窗口不在最前」（`Paster.waitFrontmost` → `target not frontmost`），点击被丢弃（`InputInjector.clearToClick` → `click dropped: covered by …`）。原因：锁屏时登录窗口盖在所有窗口上、目标 app 激活不了，按 HID 投递的键鼠都到不了 app。README 写明 rapp 不做远程登录/解锁。待做：
  - [x] 锁屏时 B 明确显示「A 已锁屏，需要在 A 上解锁」，不再报「不在最前」；host 日志记 `click dropped: A is locked`（host 用 `CGSessionCopyCurrentDictionary` 的 `CGSSessionScreenIsLocked` 判断）
  - [x] 会话在时不让 A 因闲置熄屏、屏保或锁屏（电源断言 + 每 30 秒声明用户活动；仅 macOS host）
  - [x] 设备页「用屏幕共享打开」（仅 macOS B，A 有局域网地址时）：只打开系统「屏幕共享」到 A（`vnc://<A 局域网 IP>`），登录密码由用户在那里自己输入；rapp 不保存、不代输入。hub 只把 A 的局域网地址给 GUI，从不给密码（有测试）。需 A 开启「屏幕共享」
  - 摸底：锁屏时按 PID 投递（`postToPid`）或 AX 写入能否送达 app——要锁 A 的屏做实机测试，需用户安排时间
- [x] P2 多个客户端同时连一个 host：规格 2026-11-12-rapp-multi-client-design.md，计划 2026-11-13-rapp-multi-client.md，代码完成（963e9cf..59dddd7，swift/cargo/flutter 全绿，终审已修）。实机已过（2026-11-13，`scripts/multi-client-loopback.py` 6/6 PASS：接管、坏 token、第三台接管、让位、v5 静默挡）
- [x] P3 触摸屏双指上滑/下滑（用户 2026-11-12）：spec `docs/superpowers/specs/2026-11-13-rapp-touch-scroll-design.md`；只改 Flutter 嵌入画面（b8b7361 + 评审修复 d0857d0，flutter 649 过，check.sh EXIT=0）。待实机：需要一台触摸屏 B。留待以后：滚动量没按缩放换算成 A 的点数（和触控板现状一致）；双指滑动时每帧会发两条 scroll。会话切换时按住的鼠标键已修（5f47ebb，切换时立即在原会话松开）

## 数据目录 ~/rapp（2026-11-13，规格 2026-11-13-rapp-data-dir-design.md，计划 2026-11-13-rapp-data-dir.md）
- [x] 代码完成（9053477..37b4c43，feat/app-profiles 上）；终审 1 严重 2 重要已修：不是 rapp 的文件夹不动 git、机密没被挡住就停（3aaea7f）；没装开发者工具不再弹窗（9384c0e）；「直接用」带上本机 local/（054d177）；出错后下一轮重新同步（37b4c43）。cargo 279、flutter 738 过
- 实机（2026-11-13，用户同意，装 dist/rapp-0.5.1.pkg 测试版）：
  - [x] PASS `~/rapp` 的树和规格 §1 一致；`local/` 0700，service.json/hosts.json 0600；`local/migrated-from` 是旧目录；旧目录文件都在
  - [x] PASS 设备 id 没变（local/service.json 的 id 和装之前一样）
  - [x] PASS 第一次自动提交含 `devices/<id>/device.json`；`git ls-files` 里 `local/`、`files/` 下 0 个
  - [x] PASS service.log 有 `data_commit {files:6}`，没有文件名
  - [ ] 待用户在 GUI 里：设备/常用/项目/主题和装之前一样；设置页「数据目录」显示 ~/rapp、「只在本机」，「打开数据目录」；固定文字 → 提示一次、`clipboard/` 多一个 .md、重开后「之前固定的」、取消固定文件没了；下载文件进 `files/transfers/`、「显示位置」；「更改位置…」到空文件夹 → 「复制」→ 指针文件；「改回默认」→「直接用」→ 指针没了
- [x] 新问题（实机发现，和数据目录无关）：pkg 的 postinstall 先 `launchctl bootout` 紧接着 `bootstrap`，旧服务还没退完 → 「Bootstrap failed: 5: Input/output error」，装完服务没起来（这次手动 bootstrap 起来了）。要改：bootout 后等到服务真的没了再 bootstrap，失败重试几次。已改（0.5.2）：bootout 后最多等 10 秒到旧服务没了，bootstrap 失败重试 5 次；待实机：你装 0.5.2 时看服务是否自己起来
- 暂缓的小问题（终审 M1–M13）：临时文件名可能撞；复制失败留半截；搬家时正在读写的固定条目；固定失败没提示；「直接用」后新目录的固定条目要重开才出来；复制到 .git/index.lock；输入 `~/` 不展开；.gitignore 的 files/ local/ 没锚定；README 里日志位置在 Linux 上不对；`git init -b` 要 git 2.28+；pull 下来的 workspace.json GUI 不重读（后写的赢）

## 积压小问题清理（2026-11-13，用户「继续自主完成更多可以完成的任务」）

- [x] 把各阶段暂缓的小问题对照现码过了一遍：8 个要修、18 个不修（外观/推测/要实机）、11 个早已修好
- [x] F1 太旧的剪贴板条目：固定时提示「这条太旧了，A 上已不保留」，「复制到本机」也会提示 5 秒、不盖掉之后的传输状态（af00f79、799114b、3068d7b）
- [x] F2 已下载好的升级，之后一次检查失败不再变成「升级没有完成」（c37e6e1）
- [x] F3 滚动量按缩放换算成 A 的点数；F4 双指滚动每批只发一条（fb9aedb，规格 T3 已改）
- [x] F5 剪贴板下载显示「下载 图片 45%」而不是 image（00e0534）
- [x] F6 升级残留提示写明要删哪个文件（1eaf91b）
- [x] F7/F8 补测试：没有在用的会话不让位；连续被挡时 1 秒提示重新计时（10390c3、af00f79）
- 验证：swift 264+、check.sh EXIT=0；cargo test 全过、clippy 0 警告；flutter 660 过。滚动换算待实机手感确认

## Linux 合并到 0.4.1（2026-11-12）
- [x] 合并 `release/0.4.1`，保留已有 GTK client、Flutter 内嵌、构建/Omarchy 打包脚本及性能修复；Rust/Flutter 版本同步 0.4.1。
- [x] worker 断线与结束会话分离：断线停止连接但保留最后画面；结束时释放画面。Linux 图像可用于断线舞台，重连首次出图切换新会话并释放旧画面。
- [x] worker 上报每秒帧数，接通 0.4.1 空闲状态；结束正在启动的 worker 会取消启动，避免遗留进程。
- [x] 绘制等待使用逐帧取消信号，避免长期在同一个 Future 上积累回调；保留最新帧邮箱和独立重绘。
- [x] 修正 worker 启动失败测试的隔离性，避免误启动已安装或已编译的真实客户端。
- 验证：Flutter 401 项通过、1 项跳过；Rust workspace 136 项通过；Flutter analyze、workspace Clippy 无问题；Linux release bundle 编译成功。新增/扩展回归覆盖断线保留像素、重连换帧、启动取消、帧数统计和绘制停顿时及时断线。
- 本轮未在真实 Mac 上重新验证；macOS 原生代码来自上游，未在 Linux 编译。0.4.1 Linux 尚未发布，既有 v0.4.0 Release 附件保持原样。

## Linux 输入后画面延迟追赶（2026-11-12）
- 用户报告：远程输入已经执行，画面几秒后才追上。现场采样中 worker 解码 CPU 很低，Flutter 正在持续接收展开的 BGRA 图像。
- 确认的排队问题：worker 在接收线程同步写整帧 stdout，显示管道一慢就停止读取远端；仅在 Dart 保留最新帧不能消除前面的旧帧队列。
- 修复：独立输出线程；压缩增量帧仍逐帧解码，只替换等待输出的完整画布（最多一个）；控制事件保持顺序并有界，替换画布排在对应窗口元数据之后，复用像素缓冲。
- 回归：core/worker 20 项通过、相关 Flutter 46 项通过、Clippy 通过。新慢消费夹具验证跨被跳过画面的增量依赖及最终像素；1080p 60 帧、模拟 64 MiB/s 消费，旧版输出 60 帧、追赶 8.235 秒，新版输出 2 帧、追赶 0.274 秒。这是本机 worker 管道测试，不是实机输入到显示延迟。
- 更新现有吞吐脚本为单帧在途，避免新丢弃策略使旧脚本一直等待被替换的帧。已原子替换本地 0.4.1 bundle 的 rapp-session；已有连接使用原进程，重连后启用修复。尚待用户实机复查。

## 0.4.1 Omarchy/Linux 发版准备（2026-11-12）
- 用户已确认输入后画面延迟问题解决，并授权提交代码、发布到现有 v0.4.1 Release。
- README 安装指引更新到 0.4.1；构建时原子替换 worker，允许本机 app 保持运行，避免覆盖运行中可执行文件导致 ETXTBSY。

## Linux 主线对齐 0.5.0（2026-11-13）
- [x] 先将已发布的 linux/0.4.1 全部变更合并至本机 main，再合并上游 v0.5.0（963e9cf），保留 Linux GTK client、内嵌会话、打包工具和低延迟输出线程。
- [x] 接入共享的项目与常用、全景及 1 fps 后台策略、触屏双指滚动；Linux 双指操作后正确获得键盘焦点。
- [x] S6 文字剪贴板资源：固定副本、结束会话后复制、取消固定释放副本；会话文字历史保留 100 条，与全局未固定条目上限对齐。
- [x] Linux 本机页独立提供版本与检查更新：严格选取对应 GitHub Linux 安装包，浏览器打开发布页/安装包，由系统软件包管理器安装。后台服务未启动时仍可使用；不显示 macOS 权限和自动安装/回滚控件。
- [x] macOS 权限/升级测试通过显式平台参数在 Linux 上验证，另测 Linux 页不需要本机服务、没有 macOS 误导入口。编译脚本将 workspace 版本注入 Linux GUI。
- 验证：Flutter 660 项通过、1 项跳过；Rust workspace 228 项通过；Flutter analyze、workspace Clippy 通过；Linux release bundle 构建成功。低延迟回归保持 60 帧解码、只输出 2 帧、追赶 0.271 秒（本机管道夹具）。
- 既有边界：Linux 被控端、内嵌分离/放回、图片/文件传输仍未实现；Linux 升级走系统安装包，macOS bundle 自动升级与回滚不适用。macOS 原生代码未在 Linux 编译；0.5.0 尚未在真实远程 Mac 上复查，也未发布新的 Linux 附件。

## 0.5.0 Omarchy/Linux 发布（2026-11-13）
- 用户已启动本机 0.5.0 app，确认可以使用并授权发布安装包。
- README 下载和安装指引更新至 v0.5.0；从干净提交构建安装包、便携包和 SHA-256 校验文件，保留现有 macOS/relay 附件。

## relay2 soak (2026-11-13)
- 时长 600 s，50 台假设备（均来自 127.0.0.1），持续登记、牵线、接流（20 KB 往返）、断开重连；共完成约 234000 条流。
- 进程常驻内存：第 2 分钟 30240 KiB，结束 31584 KiB，比值 1.044（上限 1.2）。
- 命令：`cargo test -p rapp-relay2 --release --test soak -- --ignored --nocapture`（`RAPP_SOAK_SECS` 默认 600）。24 小时那次仍由用户执行。

## relay2 bench (2026-11-13)
- 取 7 次交错运行里最快的一次比（R21，干扰只会加时间；每次运行的 CPU 随核位置/温度呈双峰，相差约 15%）。两次完整运行：old_ms=7142 new_ms=7133 ratio=0.999；old_ms=7290 new_ms=7196 ratio=0.987（均通过，上限 1.05）。中位数比 0.992、0.934（仅供参考）。上一版按 7 次中位数：0.979 通过、1.075 失败。CPU 毫秒 = 每个 relay 子进程各自 wait4 的 utime+stime，512 MiB 单向 64 KiB 一块，新 relay 不限速。更早 3 次中位数的比值：1.025、1.006、0.968、0.990、1.072、1.045、0.892；单次噪声约 ±7%，均值约 1.0。
- rss_mb=11.7（100 台设备入网登记后静置 10 s，上限 50）。
- 机器：本机 Mac arm64。命令：`cd rust && cargo build --release -p rapp-relay && cargo test -p rapp-relay2 --release --test bench -- --ignored --nocapture --test-threads=1`。

## 新 relay 服务（`rust/relay2`，规格 `docs/superpowers/specs/2026-11-13-rapp-relay-design.md`；提交范围 `39c1330..HEAD`）
- [x] 任务 1 设备身份和指纹（`rapp-wire`）：`39c1330..bf6e114`
- [x] 任务 2 key 格式和推导：`bf6e114..bea0503`
- [x] 任务 3 双向 TLS、行协议、relay 消息：`bea0503..1ca73e4`
- [x] 任务 4 分层配置：`1ca73e4..1642934`
- [x] 任务 5 设备登记簿：`1642934..497810f`
- [x] 任务 6 审计日志：`497810f..c423aec`
- [x] 任务 7 上限和限速：`c423aec..3d3cfdd`
- [x] 任务 8 传输、准入、入网：`3d3cfdd..88eda20`
- [x] 任务 9 登记、牵线、吊销名单：`88eda20..78caa8d`
- [x] 任务 10 中继流和计量：`78caa8d..0fc7551`
- [x] 任务 11 管理套接字、子命令、优雅停止：`0fc7551..00993fc`
- [x] 任务 12 统计行和指标接口：`00993fc..24733dc`
- [x] 任务 13 密钥扫描、畸形输入、久跑：`24733dc..7dc326d`
- [x] 任务 14 Docker 镜像：本提交。第 3 步（`--multi`）在 colima 上 amd64、arm64 都构建成功（amd64 在 QEMU 里编译 6 分半），`docker run --platform linux/amd64 … --version` 输出 `rapp-relay2 0.5.2`；arm64 镜像压缩后 5.7 MB，冒烟检查 8 项全过
- [x] 任务 15 性能：relay 开销对比旧 relay、空闲内存：`7dc326d..b0a3086`
- [x] 任务 16 文档（配置规范总览、可观测性规格、本文件）：本提交

### 未经实机验证
- 任务 14 第 3 步（多架构构建）：已在 colima 上做完（见上）；未做的是推送到 ghcr.io（`--push`，待用户登录后执行）和在真正的 Linux 主机上用 `network_mode: host` 跑一遍
- 来源地址实测（`network_mode: host`，另一台机器 `probe` 入网，看审计日志 `enroll` 的 `from` 是不是公网地址）：待用户的 VPS
- 24 小时久跑（`RAPP_SOAK_SECS=86400 cargo test -p rapp-relay2 --release --test soak -- --ignored --nocapture`）：待用户

## 写作面板（规格 `docs/superpowers/specs/2026-11-14-rapp-composer-writing-panel-design.md`，W1–W16）
- [x] S1：Flutter 编辑器（`ComposerEditor` 缝、`FlutterEditor`）、写作面板（720 宽、一行 48、字号 15、行高 22，往上长到舞台一半）、「＋」浮层（300 宽）和提示行、打开时画面上移 64 而 A 的尺寸不变、各平台 Ctrl+Enter（macOS ⌃↩ 留在本机，Linux 不发给 A，概览里不响应）
- [ ] S0、S2（macOS 原生编辑器）、S3（Linux 探查）未做
- S2 计划必须包含（S1 最终评审留下的）：attach 排在没做完的 detach 后面（或每个会话一个编辑区）；空闲拷贝带代号，过时的结果丢掉；画面取焦点的守卫要跟着 `editorFocused` 变化重试（原生焦点是异步的）；`read`/`take` 出错时怎么办；`FlutterEditor.read()` 组字时没排在待写入的 `setText`/`insert` 后面，不合 FIFO 约定；`adoptFrom` 读旧编辑区时如果它在组字，新面板已经接上，会用旧草稿；三种编辑区（Fake、Flutter、原生）共用一套编辑区约定测试（规格 A4）；`onArrow`、隐藏、位置（H2/A3）
- 待实机（不在这个计划里验收）：
  - 真实 app 上画面上移 64 碍不碍事（规格评审 U1）
  - 中文输入法下打字；组字时点击
  - 打开的「＋」浮层（约 290 px 高）可能盖住提示行（W9、W11）
  - 输入区打开时，ClipRect 会把 A 窗口最上面 64 px 藏起来（W4、规格评审 U1）
  - 输入法提示的点按区域只有约 28 px 高（W11）

## 输入记录（规格 `docs/superpowers/specs/2026-11-14-rapp-input-history-design.md`，§10 H1–H3）
- [x] H1：记录和草稿的读写（§4、§5）、写作面板发送和草稿接上、两个开关（`input_history`、`recordInput`，§8）、数据目录 README 和几份规格的文字（§11）
- [x] H2：↑ 取上一条（R2、R3）、输入历史列表（写作面板「＋」和资源标签，R4、R5）、主界面规格 §3.7 和写作面板规格 W17
- [ ] H3 未做
- [x] 2026-11-17 修了四处：往 A 的密码框发过一次之后，这个会话之后的话都不再记、草稿也不再存；记录关着时发送失败的文字崩溃后找不回；↑ 取出来没改的话在会话结束时又记成一条「没发出」；结束会话丢掉最后 1 秒打的字
- H1/H2 最终审查留给 H3 的（这次没改）：
  - 草稿只存文字：没发出去的块（长文本粘贴、文件）不进 `draft` 记录，崩溃或结束后也不恢复（§5.2）
  - [x] 记录关着时，发送失败那一轮的文字只在内存里的失败行，崩溃或会话结束就没了（修复：没有记录接住时，失败的那一段留在草稿文件里）
  - [x] 主动「结束」会话时，最后不到 1 秒打的字可能没进草稿（修复：结束时直接读编辑区）
  - 内存：每条记录整份 `raw` 留着，本机新加的在 `_added` 里还有一份；做索引前要收
- 待实机（不在这个计划里验收）：
  - 真机上发送中强杀 rapp 再开，文字还在输入框里（§5.2、§10 H1 验收）
  - 两台主控台同步后，能看到对方 `devices/<id>/inputs/` 里的文件（§5.1）
  - 触屏上「＋」→ 输入历史的点按大小（§6 R4）
- [x] 2026-11-21 iPad 上输入记录一直写不进去（用户报告）：iOS 没有 rapp-service，`local/service.json` 没有 `id`，每条都因「还不知道这台设备的 id」失败，`gui.json` 也从不保存。修复 fix/ios-device-id：启动时 `ensureDeviceId` 补 9 位 id 和 `devices/<id>/device.json`（模拟器上看过：生成、重开不变）
  - [ ] iPad 实机：发一句话后杀掉 app 再开，↑ 能取回、「＋」→ 输入历史里有这条，来源显示 iPad 的名字
  - [ ] iPad 实机：改一项全局设置（如主题）后杀掉 app 再开，设置还在
  - 没做（要用户定）：iOS 没有 git 同步，iPad 和 Mac 的输入历史互相看不到

## 项目作为工作域（规格 `docs/superpowers/specs/2026-11-14-rapp-project-design.md`，计划 `docs/superpowers/plans/2026-11-14-rapp-project-working-spheres.md`，G1–G12）
- [x] 2cc38b7 pinned
- [x] e6685bc 排列偏好 `first` + `local/project_positions.json`
- [x] 868473d 纯函数
- [x] 759f4f7 + dd956cb 当前/上一个项目、回来的线索、结束只在项目内
- [x] 8a36f05 搬数据目录时的位置文件修正
- [x] f68f2d8 存成项目、固定、删后可撤销
- [x] c774b87 + f228964 项目页
- [x] a69d84e 顶栏、分组标题可点、流中菜单加入项目
- [x] 6bda0bf 排列下拉（设备在前/项目在前）+ 全景排序
- [x] 文档：S5、主界面、设计语言、路线图、配置规范
- 未经实机验证：
  - 平板上新控件的触控大小：切到、固定、存成项目、撤销、上一个项目、加入项目、排列下拉
  - 回来的线索的位置是否挡住别的东西
  - 全景里项目那一排在上面时插画的大小
  - 很窄的顶栏上「上一个项目」被隐藏
  - 线索里「等你」的个数只有单元测试，现在没有会话会亮 Lamp.waiting
- [x] 收尾（分支 fix/spheres-followups）：项目外的会话打开失败不再离开项目；在别的项目卡片上点「全部打开」先切到它；项目里没有开着的会话时线索显示在顶栏项目名下面；成员很多的窄卡片上灯会折行，标题行不再溢出
- 仍然留着：在项目里选会话后不到 1 秒就强退，这次选择可能没记住（位置 1 秒后才写盘）

## 智能预设与焦点面板第 1 步（规格 `docs/superpowers/specs/2026-11-16-rapp-focus-pane-rules.md`，计划 `docs/superpowers/plans/2026-11-16-rapp-focus-pane.md`，T0–T12，分支 feat/focus-pane）
- [x] T1–T11：协议 v12、A 端无障碍读焦点面板、「智能」预设、app 配置 `focusPane`、B 端把焦点外变灰
- [x] T12 文档与收尾
- 交付说明：
  - 第 1 步灰色只在 B 显示时画，不省流量，也不改帧格式；省流量是第 2 步
  - 自动测试：`scripts/check.sh` EXIT=0（Swift 453 项通过、1 项跳过）；`cargo test -p rapp-client-core` 全过、`cargo build -p rapp-client-gtk` 通过；`flutter analyze` 干净，`flutter test` 1655 项通过、8 项跳过
  - `scripts/focus-loopback.py` 在 T6 时对假宿主的回环里通过
  - 规格 §10 的十个场景没有一个在真机上看过，全部留给用户
  - T0 探查没跑：门槛仍是起步值（40 层 / 85% / 15% / 240×160 / 50 ms）；探查文档和调门槛等用户的真机结果
  - `AXManualAccessibility` 第 1 步没有在任何地方设置；Electron 和 Chrome 不给控件树时整窗保持彩色
- [x] 调试框：B 在每个焦点矩形内侧画 2px 框（颜色跟主题走，用主题的 `on` 色：黑客帝国绿、阿凡达青、西部世界白），看 A 选了哪块。开关是 `gui/lib/embed/focus_gray.dart` 的 `showFocusFrames`，默认该关，现在为调门槛先开着；调完改成 `false`
- 未经实机验证：
  - 规格 §10 的十个场景：§5 的七个例子；鼠标横穿不换焦点；停住约半秒换一次；写作面板发送期间键盘面板不变；弹出菜单和对话框全是彩色；拖边改窗口大小后焦点跟着走；触屏点和滑；智能与最清晰来回切；智能下关掉"网络差时自动省流量"仍会降档；开着智能用半天 A 端 app 不卡（重点 Electron 三个）
  - 真实 app 构建编译 `gui/macos/Runner/SessionPlugin.swift`（只有真机构建才编译它）
  - `BackdropFilter` 灰度叠在 `Texture` 上的真机效果

## 端口分享：用本机端口访问（规格 `docs/superpowers/specs/2026-11-16-rapp-port-sharing-local-ports-design.md`，分支 feat/port-map，2026-11-16 按用户要求并进 main，U152）
- [x] `rust/service/src/maps.rs`：给（设备，端口）分配 28000–28999 里的本机端口，监听 `127.0.0.1` 和 `::1`，连进来的走 `pipe::open`；存 `local/maps.json`，启动时恢复
- [x] IPC `shares`（带 `to`）、`hosts` 的回复带 `local` 和 `addr`（`http://localhost:<端口>`、`ssh -p <端口> localhost`）；`url` 字段去掉
- [x] `rapp hosts` 每个端口一行带地址；`rapp share` 不再打印 `.rapp` 地址
- [x] 面板：地址照服务给的显示，"打开"直接可用；去掉"还没有启用 .rapp 域名"
- 验证（Linux arm64，rustc 1.100）：`cargo test --workspace --exclude rapp-client-gtk` 里 testkit 的 `maps` 10、`share_set` 18、`forward` 65 全过，`rapp-service` 单元测试里 `maps` 12 条全过，`rapp-cli` 10 条全过；`cargo clippy -p rapp-service -p rapp-cli -p rapp-testkit --all-targets` 没有警告。这台机器上本来就不过的 3 条（`data::tests::a_rebase_that_cannot_start_is_an_error_and_retried`，`rapp-term` 的 `open_without_shell_uses_the_default`、`open_runs_the_shell_as_a_login_shell`）在 `main` 上同样不过，和这次改动无关

- 交接：`docs/superpowers/plans/2026-11-16-port-sharing-local-ports-handoff.md`（东西在哪、验证到哪、下一步）

### 未经实机验证
- [x] `cd gui && flutter analyze && flutter test`：2026-11-16 在 Mac 上跑过。`a share that leaves this device out` 不过，是测试数据给不含本机的分享也配了地址（服务不给），改了测试数据（8133648），之后 1693 条全过
- [x] macOS 上 `cargo test --workspace`：2026-11-16 547 条过；`rapp-term` 的 `a_dead_socket_is_removed_and_skipped` 跑全套时失败一次，单跑 3 次都过，和这次改动无关
- [ ] 真机：两台设备，一台分享 Jupyter / Ollama / Vite / sshd，另一台在面板里点"打开"、用 `curl http://localhost:<端口>`、`ssh -p <端口> localhost`；经 relay 和局域网各一次
  - 2026-11-16（0.12.2）：用户报告别的机器经本机映射端口访问这台的 8007（Python display_server）成功。反方向：MacBook-M4-Pro 的 8007 没有服务在听，这台连 `localhost:28000` 时日志如实记 `map_refused … refused`。还差：sshd（22）、经 relay 和局域网各一次分开确认
- [ ] 真机：访问方的服务重启后，不打开面板，原来的地址还能用
- [ ] macOS：别的程序在"所有地址"上监听 28000 时，rapp 跳过它

## 协议 v13：A 端提示（弹窗挡点击、点开了别的 app、密码框）（已合并到 main，随 0.13.0 发布）
- [x] 协议 v12 → v13，四条新消息：`covered`(37)、`dismissCover`(38)、`appOpened`(39)、`secureFocus`(40)；Swift、RappSession、SessionPlugin → Dart、Rust client-core / rapp-session / client-gtk 一起改，两边用同一段十六进制样例测
- [x] 问题 1（系统级弹窗挡点击）：无障碍复查不再只认程序坞。任何 app 的半透明窗口、或盖住所在屏幕 85% 以上的窗口，只有无障碍命中它（或什么都没命中）才算挡住；普通窗口不调无障碍。被挡的按下扔掉，A 发 `covered`（同一个 app 5 秒最多一次）
  - B 顶上一条黄条：「A 上「名字」的弹窗挡住了点击」，按钮「在桌面会话里处理」（打开或切到 `desktop:`），A 说可以时再加「关掉它」，× 关掉，15 秒自己消失
  - 「关掉它」只在 B 点了才做：A 先重新核对这个 app 能不能关，再用无障碍按取消 / 关闭按钮。SecurityAgent、loginwindow、CoreServicesUIAgent、通知授权、触控 ID、屏保，以及包名里带 security / auth / password / keychain / login / permission / privacy 的，一律不关，只给「在桌面会话里处理」
- [x] 问题 2（点开的浏览器、预览没显示）：输入后 2 秒内别的普通 app 到了前台，A 发 `appOpened`（只 app 会话发；程序坞、通知中心、控制中心、聚焦搜索、rapp 自己等不算）。B 黄条「A 上打开了「名字」」，「打开」就是 openOrSwitch
  - 已知：这台 B 在同一台 A 上开着两个 app 会话，在第一个里输入后 2 秒内切到第二个，第一个可能报第二个"被打开了"；点「打开」只是切过去
  - 重新激活没改：在会话里打字时 A 仍会把会话的 app 拉回前台，盖住刚打开的浏览器。所以要看浏览器得点「打开」
- [x] 问题 3②（密码框）：A 只读焦点控件的 role / subrole（`AXSecureTextField`），从不读内容，变化时发 `secureFocus`。B 在密码框里时：打字不再弹写作面板（macOS 在 SessionPlugin 里按键时就判，Linux 在 LinuxSessionPort 里判）；面板已开着时发出去的字不记进输入记录；断线时清掉
- 自动测试（2026-11-17，Mac）：`swift build` 通过；`swift test` RappCoreTests 478 项通过（1 项跳过），RappSessionTests 171 项通过；`flutter analyze` 干净，`flutter test` 1703 项通过、8 项跳过；`flutter build macos --debug` 通过；`cargo test -p rapp-client-core` 全过
- 没验证到的：
  - `rust/client-gtk/src/ui.rs` 只在 Linux 编译，Mac 上 `cargo build -p rapp-client-gtk` 不编它，改动没编过
  - LinuxSessionPort 的密码框开关没有单元测试
  - 写作面板里已经打了没发的字，在密码框里仍会照常存进草稿文件（只是不记"已发送"）
  - 分离出去的会话窗口不显示这条黄条
- 实机检查：
  - [ ] A 上弹出通知中心横幅 / 系统授权框挡住 app 窗口时，在 B 点被挡的地方：出黄条，名字对；授权框只给「在桌面会话里处理」，点了切到桌面会话
  - [ ] 通知横幅点「关掉它」：横幅关掉，之后点击能到 app；日志里有 CoverCloser 的结果
  - [ ] 半透明的悬浮窗（比如录屏工具的控制条）不挡点击时，点击照常到 app，不出黄条
  - [ ] 在会话里点一个链接打开 Safari / Chrome，点图片打开预览：出「A 上打开了…」，点「打开」后在 B 上看到它
  - [ ] 两个 app 会话之间快速切换，看会不会误报「打开了」
  - [ ] 在会话里点进登录密码框（网页的、系统的）：直接打字不弹写作面板，字直接到 A；离开密码框后又会弹
  - [ ] 写作面板开着时把焦点放进密码框发送：输入记录里没有这一条
  - [ ] 桌面会话里的密码框（不装观察器，只靠每秒检查）：最多晚 1 秒生效
  - [ ] 旧 B（v12）连新 A、新 B 连旧 A：版本不符的提示照常
## 统一分享号 真机检查

- [ ] M5 分享 8007，M5 和另外两台都用同一个 `http://localhost:<分享号>` 打开
- [ ] 一个 MCP 服务（SSE 或 Streamable HTTP）经分享号接入 Claude Code 之类的客户端，跑一个工具调用
- [ ] MCP 连接保持 5 分钟不断（期间有空闲，也有调用）
- [ ] 一个 tcp 服务（比如 Redis）用 `rapp share <端口> --proto tcp` 分享，`redis-cli -p <分享号>` 能用
- [ ] 访问方上先让别的程序占住分享号，看到"这台上是 …（… 被占）"；退出那个程序后地址换回
- [ ] 撞号要等设备 ID 大的那台读到另一台的分享表才解开：让 ID 大的那台当不开面板的分享方（只跑服务，不跑 `rapp hosts`），和另一台撞号，确认它读到对方的表之前不换号，读到之后（开一次面板或跑一次 `rapp hosts`）才换

## iPad / Duo P0 探查留下的

规格 `docs/superpowers/specs/2026-11-17-rapp-ipad-duo-design.md`，测量结果 `docs/superpowers/measurements/2026-11-17-rapp-ipad-p0.md`。探查代码在分支 `probe/ipad-p0`，不合并。

- [ ] `scripts/build-ios.sh sim` 在这台 Mac 上失败（Xcode 27.2 / 27B52 + Flutter 3.44.1，framework 2026-05-29）：Xcode 自己编完（约 135 秒），之后 Flutter 报 `Xcode build is missing expected TARGET_BUILD_DIR build setting` 并以 1 退出，`Runner.app` 不生成。`device` 模式同机同版本是通的（已装到 Duo 上跑过），所以只有模拟器这条路受影响；疑似 Flutter 读 `xcodebuild -showBuildSettings` 跟不上新 Xcode，没有验证。先升 Flutter 再看
- [ ] 查 A 没锁屏时窗口抓取不出帧（这台 Mac，macOS 27）：测试页在画、窗口在屏幕内，客户端还是 0 fps；锁屏后 29–30 fps
- [ ] 上面查清后，补做手机和 macOS 的 CPU 对比（过关条件：不超过 macOS 同档的两倍），A 上不能有别的设备连着
- [ ] Duo 真机：开合序列、外屏窗口大小、开合时 App 是否一直活动
- [ ] iPad 真机：Q2–Q5 重量一遍
- [ ] 点一下到画面变化的延迟（随 P1 触摸的真机检查一起量）
- [ ] 6 个会话同时开着的内存，拔电时每小时耗电（§9.5）
- [ ] "本地网络"弹框在哪一步弹出，被拒绝时怎么提示；关掉本地网络再连一次，确认只走 relay 也能连上（记下 path）
- [x] FFI 接口（代码和 Rust 测试，68605e3、df442e0）：hub 退出后发 `on_line(NULL)` 当结束标记，`rapp_hub_send` 区分没启动和已退出（-3），`stop` 等转发线程读完再返回
- [ ] FFI 接口真机部分：Dart 收到 NULL 后让所有等待的请求失败，在 Duo 上确认
- [x] 密钥不经 `--dart-define`（493fca4：`scripts/build-ios.sh` 不传 `--dart-define`，Generated.xcconfig 里的 DART_DEFINES 只有 Flutter 自己的版本项；key 由 App 内填写）：它会被抄进 Flutter 生成的 xcconfig 和 App.framework。改成运行时传入（启动参数/环境变量或 0600 文件）
- [ ] iPad 多任务（分屏、侧拉、台前调度）下的窗口大小：探查带了 `UIRequiresFullScreen`，没量
- [x] 设备名由入口传给 hub（68605e3 加 name 参数，e21a731 `main_ios.dart` 传入；真机上 A 显示什么待查；原先 A 上显示 "rapp"）
- [x] Dart 在 iOS 上没有 `HOME`（e21a731：`main_ios.dart` 用 `iosChannel.paths()` 的 dataRoot，不读 HOME）：`gui/lib/paths.dart` 等改用原生传进来的家目录
- [x] RappCore 的 iOS 测试（1723bbc：`.swiftpm/.../RappCore-iOS.xcscheme`，`scripts/check.sh` 在 iPad 模拟器上跑）：提交一个 scheme 或测试计划
- [x] 签名（215b2b1 Automatic，团队 T5G56DH47L，Task 12 在 Duo 上装机成功）：Xcode 登录账号或 CI 签名

### P1 真机验收清单（分支 feat/ipad-p1，Duo 已装上，详见 `docs/superpowers/measurements/2026-11-17-rapp-ipad-p1.md`）

- [ ] 接入引导出现；填接入点和 key 后看到设备，打开 app 会话和终端会话（横竖两个方向）
- [ ] 手指：点、拖、双指滚动、双指轻点右键；控件不小于 48
- [ ] 键盘和触控板：英文、⌘C/⌘V、方向键、悬停、右键、滚动；粘滞 ⌘ + Tab 切换 A 的 app（随快捷键排暂缓：用户 2026-11-17 决定，远程画面那排快捷键先不出现，后续再设计，c874871；实机验收不判粘滞 ⌘ + Tab）
- [ ] 拼音硬件键盘第一个字母、长按 ⌫/方向键、Caps Lock、分屏或台前失焦后没有卡键
- [ ] 输入板：中文输入法一致、听写；软键盘弹收时 A 上窗口不改尺寸（看 A 的日志）
- [ ] 切走 30 秒回来 2 秒内画面恢复，草稿还在；A 锁屏且记住密码同样
- [ ] 关掉 Wi-Fi 再打开，与断网冻结规格一致
- [ ] 只有 IPv6 的网络（Mac 互联网共享）下经 relay 连上
- [ ] 无线数据被拒绝时的错误码是不是 -1009
- [ ] 内存告警：只释放 Flutter 纹理，`EmbeddedSession.surfaces` 仍被持有，用 Instruments 看
- [ ] keep-awake、`sessionActive`、UIScene 的 `onHide`/`onShow`
- [ ] 外接键盘接上或拔掉后 textInputAction 的 10 秒滞后；`latch_used` 往返
- [ ] 主窗口（带会话）在 Duo 上横竖屏、安全区、按键排不被遮挡（随快捷键排暂缓：用户 2026-11-17 决定，远程画面那排快捷键先不出现，后续再设计，c874871；实机验收不判这一项）
- [ ] 换掉默认占位图标和启动图
- [ ] TestFlight：确认 App Store Connect 有 App 记录后，用户决定上传方式（`rapp.ipa` 已能出，未上传）

## 终端跟着主控台窗口 真机检查（分支 feat/term-fit）

注意：iTerm 没有测过，下面第 1 条要在 iTerm 上实机看。

- [ ] iTerm：勾着时，iTerm 窗口跟着主控台窗口变；iTerm 设置里关掉"允许会话调整窗口大小"后，主控台照旧缩放、不出错
- [ ] Terminal：拖主控台窗口，松手约 0.3 秒后被控端窗口跟着变，vim / htop 按新尺寸重画，两边一致
- [ ] 主控台是 4K 屏、被控端是 1080p：被控端窗口停在最大，主控台按 1 倍靠左上画，不放大
- [ ] 两台主控台轮流打字：一台停手 2 秒以后另一台再打字，被控端改成另一台的尺寸；两台同时一直打字时不来回重排。另一台只是打开来看、或断线重连，不会改被控端窗口
- [ ] 被控端的人手动拖窗口：主控台接着打字不会把它拉回去；主控台拖一下自己的窗口才重新生效
- [ ] 不勾"跟着我的窗口"：和现在一样；缩放后的字和 1 倍时一样清楚，两个不同尺寸的终端笔画粗细一样
- [ ] 主控台窗口连续拖小时画面不卡（不卡就不用把字号量化到 0.25pt）

## Linux 四组件对齐（2026-11-17，0.13.8）

范围经用户确认：`rapp-term`、`rapp-service`、`rapp-hub`、`rapp-cli`；Linux 图形应用/桌面被控端另做。

- [x] 核对四组件共用的协议和实现：终端发现/订阅/创建/重命名/查看/输入/历史/fit，service 鉴权、会话管理、端口分享和数据目录，hub 设备管理、直连/中继/路由切换与终端代理，CLI `share`/`unshare`/`hosts`/`pipe`。
- [x] Linux 终端发现和启动合并当前 systemd 用户管理器的 PATH，保留显式 service PATH 的优先级；服务早于图形登录启动时也能发现桌面环境中的终端。
- [x] service 拉起连接管理窗口前刷新当前桌面环境；查询在阻塞线程池进行，不阻塞终端/应用数据转发。macOS 保持原有启动时序。
- [x] 启动器的进程退出和 stdout 读取共用超时；后代进程持有管道、大量输出、超过输出上限都不会让等待无期限延长。
- [x] 新增 `scripts/test-linux-components.py`：四个真实 worker 在私有网络命名空间联调。验证当前桌面 PATH、终端创建/重命名/画面/输入/fit、连接管理窗口环境、CLI 二进制管道半关闭，以及 service/hub 重启后重新发现同一终端。只有终端窗口和 systemd 命令适配器使用夹具；真实 cgroup 生命周期另由 `test-linux-terminal-service.py` 验证。
- [x] Flutter 相关回归 282 项通过，1 项既有性能测试跳过；真实 systemd cgroup 会话保留、service 单实例/崩溃恢复、Linux 启动器参数及构建路径回归通过。
- [x] 最终四组件 Rust 测试 357 项通过；testkit 的 15 组集成测试累计 314 项通过、6 项既有显式跳过。端口释放后立即回收的用例在整组运行中偶发失败一次，单独连续三次及整组重跑均通过，未放宽断言。
- [x] 四组件 Clippy（所有 target，警告视为错误）通过；0.13.8 release 二进制输出在 `rust/target/release/`，再次通过四组件联调和真实 systemd cgroup 测试。未安装、未重启现有 rapp 服务。日志为 `.build-logs/components-linux-*.log`。

Linux 服务生命周期使用 systemd，升级沿用系统安装包/完整便携包；macOS 的 TCC 权限、锁屏和 `.app` 自动替换/回滚不作为 Linux 四组件的实现接口。fit 请求会转发给终端窗口，实际窗口是否响应仍取决于终端模拟器，不能把伪终端验证当作所有模拟器的实机验收。

## Linux 0.13.9 发布（2026-11-17）

- [x] 按用户要求先拉取最新 main（`27010a0`），合并四组件适配 `271f9dc`；发布源码 `bb8434b921948ee88dedf2c1620977c6746a5584` 包含 v0.13.9 的全部变更，推送到 main 和 `linux/0.13.9`。
- [x] 在干净 worktree `rapp-linux-0139` 完整构建；保留主工作区尚未提交的输入、舞台与性能诊断改动，未将其带入安装包。
- [x] Rust workspace 1101 项通过、9 项显式跳过；Flutter 1879 项通过、3 项显式跳过，analyze 无问题。四组件 Clippy 所有 target 无警告。额外全 workspace Clippy 在既有 GTK `focus.rs` 的 `chunks_exact_mut(4)` 触发新工具链风格 lint；未为发版改变该逻辑。
- [x] 安装包和便携包 33 个文件逐一摘要一致；12 个 ELF 依赖解析通过；GUI/worker 版本、BUILD-INFO 源码提交匹配。解包后通过 bundle smoke、四组件联调、真实 systemd cgroup 会话保留、GTK4 对端夹具与 GTK3 原生窗口/输入测试。
- [x] 已上传到 [v0.13.9 Release](https://github.com/wizlijun/rapp/releases/tag/v0.13.9)：`rapp-omarchy-0.13.9-1-x86_64.pkg.tar.zst`、`rapp-0.13.9-omarchy-x86_64.tar.gz`、`rapp-0.13.9-omarchy-x86_64-SHA256SUMS`；GitHub 返回的大小和 SHA256 与本地产物一致。更新 Linux 发布说明，macOS 原附件摘要保持不变。
- [x] 更新网站源码中的下载备用快照，8 项选择规则/快照测试通过；线上页面正常从 GitHub API 自动获取此版本，本轮未部署网站。

产物在 `dist/linux-0.13.9/`。构建日志在主工作区 `.build-logs/package-linux-0139.log`，完整测试日志在发布 worktree 的 `.build-logs/*0139.log`。真实 macOS 对端及各终端模拟器的物理窗口/输入体验仍需设备验收。


## Linux 桌面 host 与 0.14.1（2026-11-17）

- [x] 新增 Rust `rapp-host`，复用现有 v13 协议，支持 Omarchy/Hyprland、兼容 wlroots 的 Wayland 和 X11 桌面被控端。包含显示器列表、逐屏会话、增量帧、键鼠/滚轮/Unicode 文本输入、鉴权、接管、让出输入、踢出、退出释放输入、帧确认背压。
- [x] 服务启动 worker 前刷新图形会话环境；区分整桌面与单应用能力，Linux 的诊断不再显示 macOS 授权提示；构建与 Arch/便携打包包含 host。
- [x] 原生采集、跨协议解码、错误 token、接管、踢出和 EOF 在 Omarchy 实测通过；隔离 Xvfb 与 headless labwc 验证输入坐标、快捷键、中文输入、修饰键释放与物理键映射恢复。可用 `python3 scripts/test-linux-host.py --current` 重现（需要 Xvfb、labwc、Xwayland）。
- [x] 相关 GUI 112 项、service 集成 50 项回归通过，Flutter analyze 与新 host Clippy 无问题。端口映射测试在独立网络命名空间通过，避免运行中的服务占用测试端口。
- [x] 完成实现后再次执行 `git pull --rebase`，整合上游 `27f637e`（0.14.0 / iOS hub）；保留 hub-ffi 和 host-linux workspace 成员，Linux 发布顺延为 0.14.1。
- 边界：GNOME/KDE Wayland portal、单应用共享、Linux host 的剪贴板/文件传输、自动输入解锁密码尚未实现。X11 文本输入依赖 `xdotool`；本轮无法在 Linux 构建或真机验收 macOS client。

## Linux 0.14.1 发布验收（2026-11-17）

- [x] 发布源码 `10f19766a54bd0bbb7e02e11bd168912117891df` 整合最新上游 0.14.0；main 和 v0.14.1 标签已推送 GitHub。干净 worktree 构建产物位于 `dist/linux-0.14.1/`。
- [x] 合并后的相关 GUI 回归 471 项通过，1 项既有跳过；service 集成 50 项通过；client-core 与 host 测试、Flutter analyze、新 host Clippy 和 Linux 构建路径夹具通过。
- [x] 隔离 Xvfb、headless labwc 验证采集、输入、中文、修饰键释放、鉴权和接管。本机 Omarchy debug 原生采集在并行构建期间出现过一次超时，随后复验通过；最终解包后的 hub → QUIC service → host 桌面采集连续四次通过。未以此代替真实 macOS/iOS 对端验收。
- [x] 安装包与便携包 33 个文件逐一摘要一致，13 个 ELF 依赖解析通过；host 版本 0.14.1 / 协议 v13、BUILD-INFO 源码提交及 SHA256 匹配。
- [x] [v0.14.1 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.1) 已公开：Arch 安装包、便携包、SHA256SUMS；GitHub 返回的大小和 SHA256 均与本地一致。发布使用 latest=false，保留 macOS 0.14.0 的 latest.json 更新入口。
- [x] 从 GitHub 已公开数据刷新网站下载备用快照；未部署网站、未安装新包或重启本机服务。

## Linux 0.14.3 发布（2026-11-18）

- [x] 按用户要求重新拉取 main 至 `1e66efa`，纳入 0.14.2 修复及侧栏/设备选择界面合并；修正「本机」页仍声称 Linux 不能共享桌面的旧提示，按实际 capabilities 显示。
- [x] 发布源码 `96e326015f0db97d04d3d033c92c006965353b04`，main 与 v0.14.3 标签已推送。干净 worktree `rapp-linux-0143` 构建；最终产物位于 `dist/linux-0.14.3-final/`。
- [x] 相关 GUI 首轮 586 项通过、1 项既有跳过，1 项旧文案断言失败；修正断言并覆盖桌面能力提示后，受影响的 27 项复验全部通过。Flutter analyze、host/client-core 测试、host Clippy、构建路径夹具通过。
- [x] 两种安装包 33 个文件摘要一致，13 个 ELF 依赖解析通过；host 0.14.3 / v13、BUILD-INFO 源码提交及 SHA256 校验通过。解包后的 hub → QUIC service → Omarchy 桌面采集及 CLI/分享端口检查连续三次通过。
- [x] [v0.14.3 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.3) 已公开，包含 Arch 包、便携包和 SHA256SUMS；GitHub 端文件大小和 SHA256 与本地一致。latest=false 保留 macOS 0.14.2 更新入口。
- [x] 根据 GitHub 公开数据更新网站备用快照；未部署网站、未安装或重启本机服务。本轮未进行 macOS/iOS 真机验收。

## Linux 桌面空标识握手修复与 0.14.6（2026-11-18）

- [x] 定位 `wrong desktop`：Swift SessionPlugin 与 Rust rapp-session 的内嵌连接发送空 app，代表使用已绑定的桌面；Linux host 原先强制要求 app 完全相同，与 macOS host 的约定不一致。修复后允许空标识，保留 token/协议校验及明确指定错误桌面的拒绝。
- [x] 新增真实 Address 编码的回归用例，原生与 bundle 测试也改用空 app 握手。已安装的 0.14.3 原包能稳定复现报错，修复包通过 Wayland/X11、鉴权/接管、输入及完整串流验证。
- [x] 先以本机包 `0.14.3-2` 安装修复、重启服务与 GUI，用户明确确认“可以连上了”；随后按约定发布。其他设备的 client 无需升级。
- [x] 拉取并合入上游 `93a5ce6` / 0.14.5 日志界面，正式发布源码 `742991c6a2bc208e5d2bc1359c5e6b9a81299951`，main 与 v0.14.6 标签已推送 GitHub。
- [x] GUI 相关回归 497 项通过、1 项既有跳过；analyze 无问题。Rust 相关测试首轮 274 项通过、2 项原生 opt-in 跳过；唯一“未安装 host”用例受到本机已安装 host 的 PATH 回退干扰，隔离 PATH 后复验通过。包含 7 项日志集成、52 项 service 集成用例；host Clippy 与 Linux 构建路径夹具通过。
- [x] 干净 worktree `rapp-linux-0146` 构建产物位于 `dist/linux-0.14.6/`。两包 33 个文件摘要一致，13 个 ELF 依赖解析通过；BUILD-INFO、版本/协议、SHA256 匹配。最终包空 app 握手与完整桌面串流连续三次通过。
- [x] [v0.14.6 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.6) 已公开，Arch 安装包、便携包、SHA256SUMS 的 GitHub 大小与摘要均匹配本地；latest=false 保留 macOS 0.14.5 更新入口。网站备用下载快照已更新，未部署网站。
- 本机继续运行用户已验证的 0.14.3-2 修复包；此次正式发布未再次替换本机程序。未在本机进行 macOS/iOS 真机验收。
## iPad 捏合缩放与局部串流（2026-11-18，feat/pinch-zoom）

- [x] 协议 v14 `setView`、A 端按取景截局部、iOS 双指缩放（App 画面和文本终端）、底图、「还原」按钮已实现；规格 `docs/superpowers/specs/2026-11-18-rapp-pinch-zoom-design.md`，iPad 规格里的"不做捏合缩放"已改成指向它。
- [ ] 真机验收 1–8（Duo 和 iPad 各一遍，条目见该规格 §8「真机验收」）：不放大时行为不变；捏合放大和平移、按住再拖选字；流量不超过不放大时；平移不露黑边；输入板和软键盘；断网重连后取景还在，且 App 和桌面会话（A 端）各自在 `setView` 之后都记了 `region:` 日志（第 6 项，Task 8 留下的检查）；「还原」按钮；文本终端的放大、平移、滚回历史、选字。

## 按住说话（0.14.x，feat/voice-input）

- [x] iOS 语音按钮：按住长出发送圆盘和「编辑」「取消」环带，气泡边说边出字，松手按所指的那段发送、放进草稿或取消；规格 `docs/superpowers/specs/2026-11-18-rapp-voice-input-design.md` §5.1、§5.2。
- [ ] 真机验收（Duo 和 iPad 各一遍，条目见该规格 §8）：
  - [ ] 1. 按住说中文：按钮长成圆盘、环带长出、气泡出字、音量条跟声音；松手圆盘缩回，A 收到这句并按设置补回车。
  - [ ] 2. 输入板上翻历史能看到这句话。
  - [ ] 3. 滑到「取消」段：亮起、轻震、「松手 取消」，松手 A 什么都没收到；滑回圆盘变回「松手 发送」。
  - [ ] 3b. 滑到「编辑」段松手：输入板打开，草稿末尾是这句话，A 什么都没收到。
  - [ ] 4. 按住不说话就松手：显示「没听清」，什么都没发。
  - [ ] 5. 首次按下弹两个授权框；设置里关掉麦克风后再按，显示「需要麦克风和语音识别权限」和「去设置」。
  - [ ] 6. 「输入」拖到左边整组吸左；杀掉 App 再开仍在左边；轻点「输入」仍能打开输入板。
  - [ ] 7. 软键盘弹出时按钮组让开；文本终端按键行出现时，按钮组在按键行上方。
  - [ ] 8. 断 Wi-Fi 让会话冻结，按住说话再松手：提示内容未发送，文字在输入板草稿里。
  - [ ] 9. 深浅主题下三个按钮、圆盘、环带、气泡与舞台其它控件一致，没有发光和阴影。
  - [ ] 10. 按钮组在左边时圆盘、环带、气泡全部镜像，「编辑」仍是靠屏幕边、偏上的那段。
  - [ ] 11. 打开「减少动态效果」：按下和松手没有变形动画，直接出现和消失。
  - [ ] 12. 按住时以及在圆盘和环带之间滑动时能感到轻震（录音中允许触感）。
  - [ ] 13. iOS 26：后台放音乐时快速轻点语音按钮，音乐不被打断。
  - [ ] 14. iOS 26：按下到圆盘出现的延迟；超过约 300 ms 再考虑按下即显示等待态。
- [ ] 按住说话后续（终审留下的小项）：
  - [ ] 语音发出后若 A 端失败，输入板关着时用户看不到，考虑给提示。
  - [ ] 按住时连上 AirPods 会没声：监听 `AVAudioEngineConfigurationChange` 重接输入。
  - [ ] 极快轻点时真正的「需要麦克风和语音识别权限」或「正在准备语音识别」被一并静默，可放行这两种回复。
  - [ ] 松手等结果的 1 秒内再按被静默忽略，考虑轻提示。
  - [ ] 提前松手时遮罩和气泡透明度跳变；松手后「输入」「还原」等动画结束才淡入。
  - [ ] 语音按钮对 VoiceOver 没有动作；`voice_overlay.dart` 拆出气泡和音量条（现约 530 行）。

## 0.14.7 发布（2026-11-18，捏合缩放 + 协议 v14 + 剪贴板崩溃修复）

- [x] 合入 `feat/pinch-zoom`（73f9a77，协议 v13→v14、`setView` type 41、A 端按取景截局部、「还原」按钮、文本终端同手势）与 `fix/pasteboard-main`（103ca0d，`NSPasteboard` 只在主线程访问，修 0.14.5 的 abort）。另一台设备的 Linux 0.14.6 改了同一个 `rust/host-linux/src/wire.rs`，git 自动合并未报冲突，已逐条确认空标识握手、type 41 分支与三个新测试都在；`tasks/todo.md` 冲突保留两段。
- [x] 合并后全套门禁：analyze 干净、Flutter 2150 通过 / 23 跳过、Swift 493 通过 / 1 跳过 / 0 失败、Rust 1171 通过（唯一失败为 `pty::local` 绑真端口的已知 load flake，隔离 3/3 通过）、clippy `-D warnings` 退出 0、`scripts/check.sh` 退出 0。
- [x] [v0.14.7 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.7) 已公开并设为 Latest，pkg / zip / latest.json 三个资产的 GitHub 大小与 sha256 均与本地一致；网站备用快照刷新至 44 个 release（macOS → 0.14.7，Linux → 0.14.6）。
- [x] Linux 协议 v14 安装包已随 0.14.8 发布，可与 0.14.7+ 客户端连接。
- [ ] 网站未部署：`npx --yes wrangler@4.135.0 deploy --config website/wrangler.jsonc` 仍需 `CLOUDFLARE_API_TOKEN` 或交互登录（累计 14 版快照已提交未部署）。

## Linux host 卡顿与连接监控后台运行（2026-11-18，本机验证）

- [x] 用户反馈本地桌面和远程端同时卡顿。Wayland 采集改为复用 RAM-backed shm buffer，遵守 compositor release 后再复用；融合缩放与像素转换，避免逐帧完整 4K 中间图像和重复页分配。
- [x] 采集/编码移入独立线程，输入与 ping 不再等待采集；最多一个任务和一帧确认在途，按工作耗时保留桌面处理时间，静态画面退避，实际输入唤醒。接管、模式/密度切换使用独立 epoch 重建全帧参考。
- [x] Linux service 自动启动连接管理时传入 `--cm --background`；原生入口不创建窗口或 Flutter engine，也不抢焦点；显式 `rapp --cm` 仍可查看连接。
- [x] host 10 项单元测试与 Clippy 通过；隔离 Xvfb、headless labwc 和本机 Omarchy 通过原生串流、输入、Unicode、接管、画质切换、踢出和 EOF。首次与编译并行时 labwc Unicode 事件检查失败，停止编译后原样复验通过，未弱化断言。四组件联调用不含 host 的独立二进制目录验证；完整 bundle 通过 hub → QUIC service → host 桌面串流。
- [x] 新增只读 `scripts/benchmark-linux-host.py`。本机 3840×2400 / scale 3，15 fps、density 2，各采样 10 秒：host CPU 55.9% → 23.1%，Hyprland CPU 26.7% → 7.3%，ping P95 108.82 ms → 4.02 ms。画面内容可能变化，ping 衡量控制通路，不等于端到端画面延迟或用户实机验收。日志 `.build-logs/host-perf-{before,after}-nodelay.json`。
- [x] 原生窗口回归发现并修复手动 CM 关闭/重开时的 SIGSEGV：栈位于 GDK 绘制末尾，日志出现 EGL context 失效；共享进程内改为隐藏/复用 CM，独立 CM 关闭则退出。实际 Omarchy 窗口回归覆盖自动后台不抢焦点、显式 CM、反复关闭/重开、CM-first 和独立退出，全部通过；CM 定时器 5 项测试和 Flutter analyze 通过。
- [x] 本机验证包 `0.14.6-2` 从干净 worktree 构建，源码 `b46086e8a4b95c94352aaf0738974fa4ad4f7fb6`；Arch/便携包 33 文件摘要一致、13 个 ELF 依赖解析通过。解包后完整串流与原生 GUI 回归通过；系统认证后安装成功，33 个已安装文件与验证包一致。服务已重启，IPC 确认桌面能力；原先主 GUI 未运行，因此未主动弹出主窗口。产物在 `dist/linux-0146-local-responsive/`。
- [x] 用户随后提供崩溃交接报告，并于本轮明确要求：解决后提交代码、发布新版本并安装；按新授权推进最终回归和发布。

## Linux GUI 崩溃修复与 0.14.8（2026-11-18）

- [x] 读取 `/home/bruce/Work/rapp-crash-2026-11-18.md`，对照 core 228221 和实际引擎提交：GTK 绘制末尾空 GL context 的证据成立。已安装引擎 `89c39edf...` 的 `fl_view_renderer_draw` 仍清空当前 context；Flutter 3.50.0 的源码包含上游 #192137 的保留 context 修复。独立 SDK 路径 `~/development/flutter-rapp-3.50.0`，原 SDK 保持原状。
- [x] 加强压力测试后，0.14.6-2 于 PID 237036 再次崩溃：栈为 `wl_proxy_get_version → GDK make-current → gdk_cairo_draw_from_gl`，与先前空 context 栈不同。主窗口隐藏改为 GTK idle 回调，避免 Flutter 同步等帧期间处理平台消息时直接取消 Wayland 窗口映射。CM 的隐藏/复用和自动后台入口继续保留。
- [x] Linux 构建要求稳定版 Flutter >= 3.50.0，拒绝旧版或预发布引擎；包内增加 `FLUTTER-INFO.json`，BUILD-INFO 记录实际引擎摘要。构建路径与版本拒绝夹具通过。
- [x] 拉取并整合上游 main `5b7bf7a` / 0.14.7（含发布快照记录）（含 macOS NSPasteboard 主线程修复与协议 v14）。本次版本计划 0.14.8；对端需支持 v14，旧 v13 client 需更新。Linux 继续整桌面采集，兼容 v14 setView 消息但不声称实现局部截取。
- [x] 合并后 host/client-core 78 项测试通过，host Clippy 通过；隔离 Xvfb/labwc 原生输入与串流通过。首次当前桌面采集超时，随后同测试原样复验通过，安装版只读串流采样亦通过；未放宽断言。
- [x] Flutter 3.50.0 全量回归 2158 项通过、15 项既有跳过；analyze 无 error/warning，113 项 Flutter material 导入弃用 info，`--no-fatal-infos` 通过。Linux GUI 和全部 7 个 Rust worker 构建成功。
- [x] 真实桌面解锁后，最终解包 GUI 通过 20 轮关闭/重开、缩放、最大化及主窗口/CM 独立生命周期回归；自动 CM 不映射窗口、不抢焦点，无 EGL make-current 或 implicit-view removal 错误。最终包也通过本机 Omarchy 的 hub → QUIC service → host 完整串流。日志 `.build-logs/gui-0148-final-stress.log`、`.build-logs/bundle-0148-final-current.log`。
- [x] 干净 worktree 从 `a7c482d` 构建 0.14.8-1；Arch/便携包 34 文件摘要一致、13 个 ELF 依赖解析通过，Flutter 3.50.0 / engine `371f77202a73e8dff57a8b3bff75bca55c090aee` 与实际引擎 SHA256 匹配。解包后隔离 headless Wayland 完整 hub → QUIC service → host 桌面串流通过；四组件终端/端口/重启联调通过。
- [x] [v0.14.8 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.8) 已公开，三个附件大小/SHA256 与本地一致；latest=false 保留 macOS 0.14.7 的 latest.json 及原附件摘要。刷新网站备用下载快照，未部署网站。
- [x] 本机已安装 `rapp-omarchy 0.14.8-1`；系统认证完成后重启 `rapp-service.service`，确认运行 `/opt/rapp/rapp-service`，34 个安装文件摘要与发布包一致，IPC 桌面/图形/终端/端口能力正常。

## iOS 断开后连不上中继、重连全失败（2026-11-18，用户报告，diag/ios-net-errors）
现象：断开后显示「连不上中继，通了自动重连」，自动和手动重连都失败，结束会话重启 app 才好。Duo hub.log：11-18 06:41、06:53、07:20 三次 `rebind`（net_changed 换新 UDP socket）之后，局域网和中继的每次拨号都 `timed out`，直到 `hub_start`；重启后同一网络立刻全通。日志里没有 `endpoint stopping`，所以 quinn 的 endpoint 驱动还活着，是新 socket 发不出或收不到。quinn-udp 吞掉发送错误，hub 看不到原因；之后只有再次回前台或本机 IPv4 变了才会再换 socket，手动「重连」不换。用户选「先只加诊断，确认原因再修」。
- [x] 诊断：quinn/quinn-udp 的 warn/error（`sendmsg error`、驱动 `I/O error`）以 `{"ev":"lib"}` 写进 hub.log；`relay dial:` 失败从 debug 提到 warn。
- [x] Duo 又坏了一次（11-18 07:54）：`lib` 行是 `sendmsg error: Os { code: 32, kind: BrokenPipe }`。iOS 收回了后台 app 的 socket，07:54:57 回前台换了新 socket，之后照样全部 `timed out`，新 socket 上没有任何发送错误。
- [x] 根因（fix/quinn-recv-spin）：quinn 的 tokio socket 在 `poll_recv` 里用 `if let Ok(..) = try_io(..)` 吞掉收包错误，然后立刻重试。被收回的 socket 一直可读，recvmsg 每次都失败，endpoint 驱动就在它上面死循环（rebind 之后它是 `prev_socket`，每轮先收它），再也读不到新 socket，所以只有重启 app 才好。修法：`rapp_net::udp::Runtime` 换上自己的 socket，收包失败后清掉可读状态，等系统下次报可读再试，并以 `recvmsg error` 写进 hub.log。测试 `net/tests/recv_error.rs` 用一个有连接排队的 TCP 监听 socket 模拟（一直可读、recvmsg 一直 ENOTCONN），先红后绿。
- [ ] 实机：Duo 切后台几分钟再回来，不用重启 app 就能自动连上；hub.log 里有 `recvmsg error` 行也没关系。
- [ ] 以后可以做：rapp-service（`service/src/lib.rs`）和 relay 仍用 quinn 自带的 socket。macOS/Linux 上没见过这种情况，暂时不换。
- [x] ~~另一个风险~~：quinn 的 tokio socket 根本不会把收包错误交给驱动（见上面的根因），驱动也就不会因此停掉；之前的实验走的是别的路径。原文：收包出错会让 quinn 的 endpoint 驱动永久停掉，`Endpoint::rebind` 救不回来，之后拨号立刻报 `endpoint stopping`。真要防只能重建 endpoint。
## 重连时 A 报「first message must be hello」（2026-11-18，用户报告，fix/hello-first）
现象：Duo 回前台换端口（rebind）后自动重连，局域网会话一连上就断（hub.log `opened` → `closed: connection closed`，0 秒），要点很多次才进得去；A 端报 `first message must be hello, fetch or put`。原因：`RappSession.Connection` 等 TCP `.ready` 才发 hello，而在此之前调用的 `send`（重连时马上补发的 `set_view`/`set_stream` 等）先进了 NWConnection 的发送队列，排到 hello 前面。0.14.7 捏合缩放加了 `set_view` 之后才常见。
- [x] hello 在 `start()` 里随连接启动立刻排队，之后的消息都在它后面；测试 `ConnectionHelloFirstTests`（先红后绿）。
- [ ] 实机：Duo 放大一个窗口后切到后台再回来，重连一次就进得去，A 不再报这个错。

## macOS 按住说话（真机）
规格：`docs/superpowers/specs/2026-11-18-rapp-macos-voice-design.md` §9。
- [ ] 1. 鼠标按住「按住说话」说一句中文：气泡里边说边出字，音量条在动。松开后 A 上的程序收到这句话，并按设置补了回车。上翻输入历史能看到这句话。
- [ ] 2. 按住后把指针拖到「取消」上：目标亮起，提示变成「松手 取消」，松开后 A 什么都没收到。拖回别处，提示又变回「松手 发送」。
- [ ] 3. 拖到「编辑」上松开：输入板打开，草稿末尾是这句话，A 什么都没收到。
- [ ] 4. 舞台有焦点时长按右 Option 说话，松开后发送成功。说话过程中 A 上没有任何 Option 按下的效果（例如菜单栏没有出现 Option 状态）。
- [ ] 5. 长按右 Option 说话时按 Esc：气泡消失，什么都没发；再松开 Option，A 也没收到任何键。按 Tab：输入板打开，字在草稿里。
- [ ] 6. 在 A 上用右 Option 打组合键：⌥← 按词移动、⌥ 加字母打特殊字符，都和以前一样。轻点一下右 Option，A 能收到这次按键。
- [ ] 7. 在设置里把快捷键改成 ⌃⌥Space：按住说话，松开发送。改成「关」以后，长按右 Option 没有反应，鼠标按钮仍然能用。重启 App 后设置还在。
- [ ] 8. 第一次使用时弹出麦克风和语音识别的授权框，而且是用 Developer ID 签名的安装包测。在系统设置里关掉麦克风后再按，显示提示和「去设置」，点「去设置」打开麦克风那一页。
- [ ] 9. 断开网络让会话冻结，按住说话再松开：提示内容没发出去，字在输入板草稿里。
- [ ] 10. 说话过程中用 ⌘Tab 切到别的 App：录音取消，什么都没发，回来以后 A 上也没有卡住的 Option。
- [ ] 11. 深色和浅色主题下，按钮、气泡和目标都和舞台上其它控件一致。
- [ ] 12. iOS 版（Duo）按住说话照常可用（检查共用 Swift 文件后没有回归）。
- [ ] 13. 在文字终端里（例如跑着 Claude Code）：鼠标按住说话和长按右 Option 都能发送；轻点右 Option、⌥ 组合键和以前一样。
- [ ] 14. 长按右 Option 不到 0.3 秒就在画面上 ⌥点击：A 收到的是带 Option 的点击。说话过程中点画面：录音取消，点击照常生效。
- [ ] 15. 用鼠标说完一句发出去以后，不点画面直接打字，字能到 A。
- [ ] 16. 系统首选语言第一项是简体中文时，说中文能识别；第一次用完弹出一次「识别语言跟随系统…」，第二次不再弹。Mac 上点「去设置」打开「语言与地区」。
- [ ] 17. 在系统里把 English 排到首选语言第一项，回到 rapp 后：Mac 上说英文能识别；Duo 上列表里还有中文时说中文能识别，把中文从列表里删掉后说英文能识别。
- [ ] 18. 某种语言第一次用、资源还没下载时，提示「正在准备语音识别」，下载完后再按就能识别。
- [ ] 19. 按住右 Option 说话时，用鼠标在侧栏点「关」（或「恢复默认」、录新快捷键），松开后打字：字照常送到 A，键盘不会一直被吞（这一条的原生部分没有自动化测试）。
- [ ] 20. 窄窗口（约 420 px 宽）第一次发送后：语言提示换行显示，「去设置」看得见、点得到。
## iOS 语音按钮单手位置 + 输入板打开时保留（fix/ios-voice-panel-open，真机）

- [ ] 1. 单手握 Duo，大拇指不用伸到角上就能按住语音按钮；竖屏时「输入」在它靠中间一侧横排，横屏时在它正上方，都够得着。拖到左边后一样。数字（离边 80、离底 88）需要的话在真机上再调。
- [ ] 1b. 竖屏有上传/下载进度时：进度条在按钮行上方，不挡按钮；转成横屏后按钮变回竖排。
- [ ] 1c. 语音、输入、还原三个按钮一样大（56）、方的，角和 Mac 那排按钮一样；按住语音时圆盘从方按钮平滑长成圆；平时 30% 透明，能看清后面的画面又找得到按钮；手指按上去立刻变实，松开后回到 30% 透明。Mac 和 Linux 上那排还原、输入、按住说话也是平时 30% 透明，鼠标移上去或按下时变实。深色、浅色、AVATAR 主题下都看得清。
- [ ] 1d. 实时字幕跟得上：iPhone 和 Mac 上按住说一句话，每个字在说完那一刻就出现在气泡里，不再明显滞后；早出的字偶尔被后面的结果改正属正常，松手后发出的是改正后的整句。
- [ ] 2. 打开输入板：语音按钮还在，在输入板外右上方（整组在左时在左上方），不压在输入板上；弹出键盘、拖动输入板时跟着走。
- [ ] 3. 输入板开着、键盘弹出时按住说话再松手：A 收到这句，输入板还开着，草稿没变，键盘没收起。
- [ ] 4. 文字终端里打开输入板（按键行在输入板上方时）：语音按钮在按键行上方，不挡按键。
- [ ] 5. 键盘弹出、输入板关着时：整组在键盘上方，不被键盘挡住；终端按键行开着时在按键行上方。

## iOS 内置输入法 实机检查（分支 feat/ios-rime，规格 `docs/superpowers/specs/2026-11-20-rapp-ios-rime-ime-design.md` §7，Duo 和 iPad 各一遍，接实体键盘）

- [ ] 1. 系统输入源是「简体拼音」和「英文」时，内置输入法都没有系统候选条插手。
- [ ] 2. 雾凇加载后，引擎带来的内存。用 `phys_footprint` 量，在 Flutter 已经稳定之后量。参考线 100 MB。
- [ ] 3. 真机首次部署雾凇的用时（决定 §6.6 要不要预编译）。
- [ ] 4. 拔掉实体键盘，用软键盘打字，和现在一样。
- [ ] 5. 「内」开着时听写可用。
- [ ] 6. 打字中途点小按钮切到「系」再切回来，两边都对。
- [ ] 7. 输入板关着时按一个字母（type-to-compose），面板打开后，这个字母进了 Rime 的组字，而不是以英文上屏。冷启动 app、接入会话后的**第一次**也要这样（引擎在启动时就加载，不等输入板拿到焦点）。
- [ ] 8. 按住退格、按住字母会连发；快打一句长句，不丢键。
- [ ] 9. 全局开关关着时，输入板和现在一模一样。
- [ ] 10. 用户自己的 Rime 目录放进「文件」app，选「我的目录」后能用。
- [ ] 11. 组字时按住语音说一句话，或者关掉输入板：组字按原文上屏，语音结果接在后面，什么都不丢。
- [ ] 12. 误按 Shift 后，候选行的「中 / 英」标记跟着变。
- [ ] 13. 输入板关着，在会话画面上**快速**打 `n i 空格 1`：输入板打开后显示「你1」（不是「1」，也不是「1你」）。
- [ ] 14. 输入板里有「abc」，关上输入板，在会话画面上**快速**打 `n i 空格 ⌫`：输入板里是「abc」。
- [ ] 15. 输入板里先有「abc」，切到「英」，关上输入板，在会话画面上**快速**打 `h i ⌫`：输入板打开后是「abch」。
- [ ] 16. Task 0 的数字记进规格 §6.6：冷启动部署毫秒数、内存增量（`phys_footprint`）、系统重复和自带重复各是几次。
- [ ] 17. 雾凇里打出繁体或用简繁切换（若方案带有），字形正确（OpenCC 表换成了 librime 1.16.1 正式版的）。
- [ ] 18. 按住 Shift 点一下画面或按一个不出字的键再松开，候选行的「中 / 英」不变；接着按住自带连发的键时再按别的键，连发立即停。
- [ ] 19. 会话设置里关掉「接实体键盘时用内置输入法」后，这个会话走系统输入法、别的会话不受影响。
- [ ] 20. 「内 / 系」改的是当前会话，重开 app 后记得。
- [ ] 21. 全局设置里的词库 / 重新部署 / 状态 能用。

## Linux 0.14.11 功能对齐（2026-11-18）

- [x] `git pull --ff-only` 更新 main 至 `b2a14c4` / 0.14.11（Flutter `0.14.11+50`，应用协议 v14）。与 Linux 0.14.8 发布基线比较，本轮共享代码已包含统一 40px 桌面控件、设备列版本号、输入板追加与草稿修复，以及 QUIC 收包错误后的驱动恢复和网络诊断日志。
- [x] 检查 Linux `rapp-session`：hello 在启动 stdin 写线程前同步发出，不存在 Swift 旧实现的握手消息乱序。iOS 语音与单手按钮按原规格仅用于 iOS；Linux host 仍整桌面采集，接收 v14 setView 但不实现局部截取。
- [x] 独立 GTK 对端夹具从 v13 更新到 v14，保留独立协议常量校验，私有 Broadway 的 7 组场景通过；修正中英文 README 的协议说明和过期验证入口。服务单实例测试原先在 token 改写后立即发 SIGTERM，可能早于退出信号处理器注册；改为等待处理器就绪，保留退出码 0 的断言，正式包并发启动/跨目录互斥/崩溃恢复/正常退出复验通过。
- [x] 构建路径、旧 Flutter 引擎拒绝、启动器参数保真，以及 GTK3 私有 Broadway 原生窗口/弹窗/共享草稿/输入法 FIFO 回归通过。
- [x] Flutter 全量 2314 项通过、15 项跳过；analyze 无 error/warning，120 项现有 SDK 弃用 info（`--no-fatal-infos` 通过）。Rust 单元/集成共 1188 项通过、11 项显式跳过：workspace 首轮在 forward 目标结束时停止，随后补跑剩余 testkit 目标及 update/wire。首次 one-RTT 用例在编译和其他测试并行时收到 `stream reset by peer`，停下负载后原样单独复验通过，channel 串行/并行中位数 54.37 / 55.79 ms，75 ms 门槛不变；不推断单次失败的确定根因。缺少 host 用例受本机 PATH 中已安装的 host 干扰，隔离 PATH 后通过。此次未补跑整个 workspace 的 doctest。
- [x] 独立干净 worktree `/home/bruce/git/rapp-build-01411` 从 `b2a14c4` 构建 0.14.11-1，使用 Flutter 3.50.0。安装包与便携包 34 个文件摘要一致，13 个 ELF 依赖解析通过，源码提交、引擎摘要及 SHA256SUMS 校验通过。文档及测试夹具改动留在主工作区，不影响包内程序代码。
- [x] 正式 worker 的 hub → QUIC service → 当前 Omarchy 桌面只读串流通过；隔离网络命名空间的终端、端口共享、二进制 pipe/half-close、service/hub 重启后终端恢复全部通过。四组件验收使用实际复制的二进制（不能软链接回含 host 的完整包，否则 `current_exe` 回退会启用图形能力）。
- 产物：`dist/linux-0.14.11/rapp-omarchy-0.14.11-1-x86_64.pkg.tar.zst`、`rapp-0.14.11-omarchy-x86_64.tar.gz` 及 `rapp-0.14.11-omarchy-x86_64-SHA256SUMS`。首轮仅生成产物；用户随后明确要求发布并安装。未进行 macOS/iOS 对端及物理桌面输入验收。
- 日志：主工作区 `.build-logs/{flutter-01411-*,rust-01411-*,linux-01411-*}`；构建 worktree `.build-logs/package.log`、`verify-package.log` 及 `verified/file-sha256.json`。原有未跟踪的 `scripts/__pycache__/` 保留。

## Linux 0.14.11 发布与安装（2026-11-18）

- [x] 用户明确要求发布并安装。验证/测试修正提交 `18497f4` 已推送 main；二进制仍对应此前已验证的 `b2a14c4`，两个提交间不含程序实现改动。
- [x] 本机由 `rapp-omarchy 0.14.10-1` 升级至 `0.14.11-1`，系统管理员认证完成。已重启 `rapp-service.service`，进程运行 `/opt/rapp/rapp-service`，34 个安装文件摘要与正式包一致；CLI/host/client 版本 0.14.11、协议 v14，IPC 桌面/图形/终端/端口能力正常。安装前没有存活的主 GUI，未主动弹出主窗口。
- [x] [v0.14.11 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.11) 已补齐 Linux 安装包、便携包及 SHA256SUMS，三个附件的 GitHub 大小和 SHA256 均与本地一致；原 macOS 资产 ID/大小/摘要保持不变。发布说明修正旧 Linux v13 表述并补充验证与安装步骤，网站备用下载快照更新到两平台 0.14.11，未部署网站。
- 上传受当前代理线路反复 408/停滞影响，通过绑定物理网卡的临时进程代理完成；结束后临时进程及配置已清理，系统路由和全局代理选择未修改。

## Linux 0.14.12 同步与能力边界（2026-11-18）

- [x] `git pull --ff-only` 从 `1df423b` 更新至 `2d7eab9`，含 macOS 按住说话、快捷键、输入板及 iOS 按钮/语言修复。Linux 共享的 Flutter 输入板/按钮布局代码随之同步；Rust 仅 workspace 版本和 lockfile 从 0.14.11 更新为 0.14.12，协议仍为 v14。
- [x] 逐项核对新增语音：`MainState.voice`、桌面语音按钮、设置行和终端 gate 仍按上游规格限于 macOS/iOS；Linux 没有 `rapp/speech` 实现。不能把共享 Dart 状态机的存在称为 Linux 已支持按住说话。本机 Superwhisper CLI 可用但服务未能启动，未修改它的设置、录音或启用云识别。已询问本轮是否扩展 Linux 语音，尚未获得范围选择。
- [x] Flutter 3.50.0 全量 2396 项通过、15 项跳过；analyze 无 error/warning，124 项 SDK 弃用 info（`--no-fatal-infos` 通过）。Rust 实现相较已验证的 0.14.11 未变，本轮以正式 release workers 做集成验收，未重复全量 Rust 单元测试。
- [x] 私有 Broadway GTK4 客户端 7 组 v14 场景、GTK3 原生窗口/弹窗/草稿/输入法 FIFO、启动器、构建路径和旧引擎拒绝检查通过。正式包单实例/崩溃恢复、终端与端口共享/pipe/half-close、重启后终端恢复通过。完整 hub → QUIC service → Omarchy 桌面串流首轮采集超时，构建结束后同一测试原样复验通过；未放宽断言。
- [x] 干净 worktree `/home/bruce/git/rapp-build-01412` 从 `2d7eab9` 构建 0.14.12-1；Arch/便携包 34 文件摘要一致、13 个 ELF 依赖解析通过，BUILD-INFO 源码/Flutter 引擎及 SHA256SUMS 校验通过。产物在 `dist/linux-0.14.12/`，验证日志在主工作区 `.build-logs/*01412*` 及构建 worktree `.build-logs/`。
- [x] [v0.14.12 Release](https://github.com/wizlijun/rapp/releases/tag/v0.14.12) 已补齐 Linux 安装包、便携包和 SHA256SUMS；三个附件大小/SHA256 与本地一致，原 macOS 资产 ID/大小/摘要不变。网站备用下载快照已更新为两平台 0.14.12。
- [ ] 更新并部署 `rapphub.com`：站点构建和 8 项下载选择测试通过；Wrangler 未登录；有限 scope 的浏览器 OAuth 等待超时，已改用设备授权入口等待用户登录。站点部署 dry-run 通过；不能把更新仓库中的备用快照当作网站已部署。
- 本轮尚未新增 Linux 语音后端，未安装新包、未重启已安装服务，也未进行 macOS/iOS 对端及物理桌面输入验收。

## Linux 0.14.13 语音能力对齐（2026-11-18）

- [x] 按用户“能力对齐”要求扩展 Linux 范围，新增本地 `rapp-speech`，复用桌面按钮、发送/编辑/取消、输入历史和热键 gate；应用画面与文字终端均接入，首次下载固定摘要模型，录音仅驻留内存。
- [x] 主窗口失焦/后台、取消、断开、切会话停止录音；采集子进程绑定父进程死亡信号。普通 Alt 组合键保留，密码焦点不启动画面语音快捷键；Linux 提示与快捷键标签不再指向 Apple 设置。
- [x] 最终源码 Flutter 全量 2420 项通过、15 项跳过；包含主窗口失焦/延迟热键取消及 Linux 快捷键补充用例。analyze 无 error/warning，124 项既有 material.dart 弃用 info。Rust 新 worker 2 项单测通过。
- [x] 正式优化 worker 使用官方 base 模型和公开 JFK PCM 完成真实识别；静音返回空文本。假的 parec 验证 stop、cancel、SIGKILL 崩溃后三种采集进程退出；未调用用户麦克风。模型实际下载摘要匹配固定 SHA256。
- [x] 构建路径/旧 SDK 拒绝测试通过；打包新增 worker、libpulse 依赖和上游许可。语音后端的 CPU 目标明确为 SSE4.2，禁用构建机专有指令和 AVX。
- [x] 从干净提交 `98d14b1` 构建 0.14.13-1，37 文件在 Arch/便携包中摘要一致、14 个 ELF 依赖解析通过，源提交和 Flutter 引擎摘要匹配。打包 worker 的真实语音/静音/采集退出、hub → QUIC → 桌面串流、终端/CLI/共享/重启恢复和单服务实例测试通过；main 代码已推送。集成 fixture 使用私有网络 namespace 并启用 lo；终端专用 fixture 使用四个 worker 的独立副本，避免意外发现同目录的桌面 host。
- [x] [v0.14.13](https://github.com/wizlijun/rapp/releases/tag/v0.14.13) 已发布 Linux 安装包、便携包及 SHA256SUMS；GitHub 三个附件大小和摘要与本地一致，匿名下载校验清单也一致。安装包 SHA256：`f9eb380c812bd494625be1efad53d3a2f5269c0b8c2e3eab89cd09f1a6ad1c77`。发布使用 `--latest=false`，核验 GitHub Latest 仍为 v0.14.12，保证 macOS 自动更新清单可用。网站 50 条发布快照和说明已更新，构建/8 项测试通过。
- [ ] Cloudflare 静态部署未完成：两次设备授权均超时，本机无登录凭据，仓库无 Actions secret；最终正式部署命令因缺少 `CLOUDFLARE_API_TOKEN` 失败。线上静态快照仍是 v0.6.0；线上下载模块与仓库一致，配合已公开的发布列表可选中 Linux v0.14.13 / macOS v0.14.12，但不能称为备用静态快照已上线。需用户完成本机 `npx --yes wrangler@4.135.0 login` 后部署 `website/wrangler.jsonc` 并核验。
- 验收边界：未用物理麦克风测试中文/多语言准确率，也未新增 macOS/iOS 真机对端验收；详情见 [Linux 语音规格](../docs/superpowers/specs/2026-11-18-rapp-linux-voice-design.md)。


## Dock 右键菜单（feat/dock-menu）实机检查

- [ ] Dock 上右键 rapp 图标，每台主机只出现一次：先是已打开的（前面有 ●），再是没打开的常用（无圆点）；没有单独的「常用」段
- [ ] ● 和无圆点两种行的应用名大致左对齐（不齐就调空格数）
- [ ] 点一个会话，主窗口切过去
- [ ] 点一个已分离的会话，只提起它自己的独立窗口，主窗口不出来
- [ ] 点一个常用，在对应主机上打开（已开着就切过去）
- [ ] 离线主机的常用置灰，标题带「（离线）」
- [ ] 托盘菜单的分组与 Dock 一致
- [ ] 分离窗口不在 Dock 菜单顶部的系统窗口列表里重复出现（菜单栏「窗口」里也不再有它们）
- [ ] 有远程窗口时，Dock 的「退出」和 Cmd+Q 都先弹确认框；点取消后 rapp 不退出
- [ ] 关机 / 重启 / 注销时不被确认框拦住
- [ ] 确认框开着时再按 Cmd+Q，仍然只有一个确认框
- [ ] 设置里「升级 rapp？」框开着时按 Cmd+Q，不再叠出第二个框
- [ ] Cmd+` 仍能在主窗口和分离窗口之间切换（分离窗口已不在「窗口」菜单里；不通就回头商量）

## Linux 0.15.1 桌面客户端对齐（2026-11-20）

- [x] 对齐 main `4aa638e0`：确认托盘设备分组/常用/分离会话提起、多屏窗口菜单、内存输入历史与终端共享历史已进入 Linux 共享路径。
- [x] 补 Linux Ctrl+V、Shift+Insert 和右键粘贴的应用剪贴板路径，支持文本及附件块；组字中粘贴仍等待提交，不覆盖预编辑内容。
- [x] 修复 GTK 分离窗口组字期间误召回历史、排队发送或执行快捷键；补草稿历史与 Linux 原生通道回写回归。
- [x] Flutter 全量 2506 通过、15 跳过；analyze 无 error/warning。GTK 私有 Broadway、构建/启动器夹具通过；Linux GUI/全部 Rust 组件构建成功，14 个 ELF 依赖解析通过，无图形隔离 bundle 检查通过。
- 产物在 `gui/build/linux/x64/release/bundle/`。本轮未发布或安装；真实 macOS 对端、物理输入法和多屏操作未验收。宿主既有限制及首轮 Wayland 采集超时的环境说明见 [对齐记录](../docs/superpowers/plans/2026-11-20-linux-0151-parity.md)。

## Linux 0.15.2 发布与安装（2026-11-20）

- [x] 用户要求发版并安装后，提交并推送 main `8ded36d2` 与 `v0.15.2` 标签。干净 worktree `rapp-build-0152` 构建，产物在 `dist/linux-0.15.2/`；Arch/便携包 37 个文件一致，14 个 ELF 依赖、源码提交、Flutter 引擎摘要及隔离 bundle 检查通过。
- [x] [v0.15.2 Release](https://github.com/wizlijun/rapp/releases/tag/v0.15.2) 已公开，三个资产大小/SHA256 与本地一致，匿名下载校验清单一致。安装包 SHA256：`4c4d3c02a8ed4dcab60432db4171e28a4b3d690996342d2b10d6d359b0cc134d`。使用 `--latest=false`；macOS Latest 仍为 v0.15.1，三个 macOS 附件 ID/大小/摘要均未改变。
- [x] 网站 56 条发布快照已推送（`d015091a`），构建及 8 项测试通过。线上 `releases.mjs` 与源码一致，用匿名 GitHub API 验证选中 Linux 0.15.2 / macOS 0.15.1。
- [ ] 网站备用静态快照部署待 Cloudflare 授权：本机无登录凭据或 API token，正式 deploy 命令被拒绝；已发起设备授权。
- [x] 随后管理员认证完成；下一轮核验本机已安装 0.15.2-1，67 个包文件无改动。服务当时仍是旧进程，GUI 已停止，服务重启纳入后续 0.15.4 安装流程。

## Linux 0.15.4 对齐 macOS 0.15.3 与发布（2026-11-20）

- [x] `git pull --ff-only` 更新至 `b248fc66`，同步单行输入历史、⋮ / 右键菜单、悬停全文和紧凑范围按钮；补 Linux 平台回归。
- [x] 修复 320px 历史面板中多行草稿的 46px 溢出：时间列宽度不超过整行三分之一。Linux / macOS 菜单回填与全文复制回归通过，完整 Flutter 2518 通过、15 跳过；analyze 无 error/warning，GTK 原生回归通过。
- [x] 源码 `98ab8551` 与 `v0.15.4` 标签已推送。干净 worktree `rapp-build-0154` 构建，产物在 `dist/linux-0.15.4/`；Arch/便携包 37 个文件一致、14 个 ELF 依赖、源码/引擎摘要及隔离 bundle 检查通过。
- [x] [v0.15.4 Release](https://github.com/wizlijun/rapp/releases/tag/v0.15.4) 已公开，三个资产大小/SHA256 与本地一致，匿名下载校验清单一致。安装包 SHA256：`2e4f3fee9041564d9d85deb0079d0d0a8f061ed74d7085ad2a4efee50314030a`。macOS Latest 保持 v0.15.3，macOS 三个附件 ID/大小/摘要未变。
- [x] 网站 58 条发布快照已推送（`1e778e01`），构建及 8 项测试通过；线上下载模块与源码一致，匿名 API 验证选中 Linux 0.15.4 / macOS 0.15.3。备用静态快照部署仍缺 Cloudflare 登录凭据。
- [ ] 已发起 0.15.4 系统安装，等待本机管理员认证。临时用户服务 `rapp-finish-install-0154` 将在包安装完成后校验 37 个文件、运行 `pacman -Qkk` 并重启后台服务；结果写入 `.build-logs/linux-0154-install-result.json`。未获得成功结果前不声称安装完成。
- 对齐范围与设备验收边界见 [记录](../docs/superpowers/plans/2026-11-20-linux-0154-parity.md)。

## 长语音先让 AI 整理（feat/llm-endpoint，2026-11-20）实机检查

规格：`docs/superpowers/specs/2026-11-20-rapp-voice-ai-tidy-design.md`。需在 全局设置 填好 LLM 接入点（localhost:28001）。

- [ ] 1. macOS 按住说话超过 10 个字，松手后说话的气泡不消失、也不弹新窗口，原地变成「AI 整理中…」；AI 的字从前往后逐个替换原话（没替换到的部分颜色淡一些）；整理完显示「整理好了，马上发送」和一条缩短的进度条，约 1.5 秒后发出，气泡消失。（2026-11-20 改：原来是另弹卡片、整理完立刻发）
- [ ] 2. 整理中点「直接发送」：原话立刻发出，之后 AI 结果不再发。整理好、等发送的 1.5 秒里点「编辑」：写作面板打开，里面是 AI 文字，不发送；点「发送」：立刻发出 AI 文字。
- [ ] 3. 停掉网关（或填错 key）：卡片显示「AI 整理失败」和原因，不自动发；点「直接发送」或「编辑」都可用。
- [ ] 4. 松手时选「编辑」：整理完写作面板打开，里面是 AI 文字；卡片上「编辑」是主按钮；面板打开后直接能打字（不用再点一下）。
- [ ] 5. iOS：松手后圆盘和两条带子照常收回，说话的气泡（带小尾巴）留在原处变成整理气泡，不跳位置；写作面板开着时卡片在面板上方的语音按钮上面；舞台其他按钮照常能点。
- [ ] 6. 输入历史里这条记录带「AI」标记；⋮ 菜单里「原话放进输入框」「复制原话」拿到的是原话。
- [ ] 7. 整理中断网重连：重连后结果仍发到新会话（或失败卡片仍在），不丢原话。
- [ ] 8. 整理中关掉这个窗口（写作面板开着、里面有字）：输入历史的草稿记录里既有面板里的字，也有原话。
- [ ] 9. 整理中切到别的窗口：整理完发到原来那个窗口；顶栏提示「<应用>：已用 AI 整理并发出」。
- [ ] 10. 整理好、等发送时又按住说话：上一段 AI 文字先发出，再开始听新的一段。
- [ ] 11. 短语音（10 个字以内）照旧：松手气泡上飘消失、直接发送，没有整理气泡。

## 整理提速（feat/tidy-faster，2026-11-21）实机检查

规格：`docs/superpowers/specs/2026-11-20-rapp-voice-ai-tidy-design.md` §9。热词要等 rapp-llm 的 feat/hotwords 合并、网关重启以后才有。

- [ ] 1. 长语音松手后，AI 的字是一个一个冒出来的，不是一下子全出来；整理好的文字放完后约 1.5 秒发出。
- [ ] 2. 「AI 整理时先思考」默认关；打开后整理明显慢一点，关掉恢复。
- [ ] 3. 说一段话，中间停一下（约 1 秒）再说完松手：整理气泡出来后，AI 的字比以前快得多就开始冒（日志里有 `prefetched … ms ahead`）。
- [ ] 4. 一口气说完马上松手：AI 的第一个字比以前早大约 1 秒（日志 `start` 那行带 `prefetched`）。
- [ ] 5. 停顿后又改口、多说了几句：发出去的是整段话整理后的结果，不是停顿前那半句。
- [ ] 6. 热词（macOS 26 / iOS 26）：说「Supabase」「Lovable」「n8n」「note.md」这类词，听写气泡里认得对，和没合并 feat/hotwords 时对比。
- [ ] 7. 热词（旧系统，如 macOS 15）：同上，确认不报错、能认出。
- [ ] 8. 停掉网关：按住说话照常能听写，没有卡住或报错。

## app 端口映射（feat/app-port-maps，2026-11-20）实机检查

规格：`docs/superpowers/specs/2026-11-20-rapp-app-port-maps-design.md`。iOS app 里的 hub 自己开 `localhost:28000–28999`，只有 app 内能连；Mac、Linux 照旧由后台服务开。

- [ ] 1. iOS 全局设置把 LLM 接入点设成 `localhost:28001`，点「测试」能通（Mac 共享着 rapp-llm 网关的端口）。
- [ ] 2. iOS 上长语音（超过 10 个字）能整理，AI 文字发出去。
- [ ] 3. app 切到后台几分钟再回来，马上点「测试」或说一段长语音，仍然能通。
- [ ] 4. 日志页能看到 `ports` 一行，里面有 `{"id","port","local":28001}`；回前台后能看到 `ports_relisten`。
- [ ] 5. 杀掉 app 再开（Mac 先不动）：日志里第一行 `ports` 就带上次的映射（从 `maps.json` 读的），不用等问到。
- [ ] 6. Mac 上的 hub 不开 28000 段（`lsof -iTCP:28001 -sTCP:LISTEN` 只有 rapp-service）。

## 主程序图标 B-Aqua（feat/app-icon-aqua，2026-11-21）实机检查

来源：设计稿 `rapp-black-glass.zip` 里的 B-Aqua（Icon Composer `.icon`）。macOS、iOS 工程都加了 `Runner/AppIcon.icon`，它优先于 `AppIcon.appiconset`：26 以上的系统按液态玻璃规范自己画边框、高光、深色/着色/透明模式；旧系统用 actool 从 `.icon` 生成的兜底图。`AppIcon.appiconset` 的 PNG 也换成了 B-Aqua（macOS 版留白加投影，iOS 版满版不透明），Linux 打包读 `app_icon_256.png`，Windows 用 `app_icon.ico`。

- [ ] 1. macOS 26+：Dock、启动台、访达里是黑色玻璃底、蓝色玻璃板、青色 r，四周留白和别的 app 一样大。
- [ ] 2. macOS 26+ 切到深色 / 着色 / 透明图标风格：图标跟着变，没有白底或缺角。
- [ ] 3. macOS 14/15（如有机器）：显示新图标，不是旧的绿色 r。
- [ ] 4. iPhone / iPad 主屏：新图标，圆角由系统裁，边缘没有多出来的一圈框。
- [ ] 5. 装过旧版本的 Mac：升级后 Dock 里图标刷新（不刷新就 `killall Dock` 再看）。
- [ ] 6. Linux 打包后的桌面图标、Windows 版 exe 图标也是新的（Windows 的那一半等 Windows 版能构建再看，见 Windows 设计）。

## iOS 输入/收起 + 按键区（feat/ios-input-toggle，2026-11-21）
- 实机检查：规格 `docs/superpowers/specs/2026-11-21-rapp-ios-input-toggle-design.md` §7 第 1–22 条，Duo 和 iPad 各一遍
- 以后再做：App 里 ⌃ 锁住时按「复制」发出的是 ⌃⌘C；AI 整理卡片开合时跟着 IosDock 的动画走，不跳；PullDown 和 FloatingComposer 的回弹代码合成一份；在 Caps Lock 下按 ⌥+字母大小写

## Linux 非语音原生能力补齐（2026-11-21，0.15.9）

- [x] 按用户要求同步至 main `b724666c`（含 0.15.8 和随后合并的 iOS 输入按键区），补齐 Linux host 的 v14 取景、剪贴板/typed paste/文件续传、独立应用与窗口操作、焦点/菜单/密码角色、输入源、弱网节流和锁状态；语音相关原生实现未改。
- [x] X11 Composite 与 Hyprland toplevel export/mapping 使用独立表面采集；跨输出窗口坐标及输入经过隔离双显示器回归；Hyprland resize 保持窗口原点，跨显示器移动同步目标 workspace。
- [x] Rust workspace 1215 项、最新 Flutter 2745 项及原生窗口 smoke 通过。更多验证及平台边界见 `docs/superpowers/plans/2026-11-21-linux-nonvoice-parity.md`。
- [x] 干净源码 `2cd87a69` 打包，验证产物及上传摘要；发布 Linux v0.15.9（保留 macOS Latest v0.15.8），网站快照更新并通过 8 项测试。
- [ ] 完成本机管理员认证后重新安装与校验；完成 Cloudflare 登录后部署网站静态更新。

## iOS 常用语条（feat/phrases，2026-11-22）
- 实机检查：规格 `docs/superpowers/specs/2026-11-22-rapp-ios-phrases-design.md` §7 第 1–10 条，Duo 和 iPad 各一遍
- 留意：App 会话里 ⌃⌥⌘ 锁住时，A 端修饰键还按着，常用语的文字和回车会不会被带上修饰键（规则 5 说常用语不受粘滞影响；面板发送也是同一条路，实机看一眼）

## 看不见的会话停画面（feat/offstage-pause，协议 v15，2026-11-22）

规格 `docs/superpowers/specs/2026-11-22-rapp-offstage-pause-design.md`，计划 `docs/superpowers/plans/2026-11-22-rapp-offstage-pause.md`。B 不看的会话 `set_stream` fps 0：A 不发画面，屏幕变了每秒最多一条 `changed`（灯照常亮），窗口表最多 5 秒一次，菜单栏和焦点区留到恢复时一起发；恢复时第一帧是对 B 手上那帧的差分。

- 实机检查：规格 §5 第 1–9 条（A 为 macOS 和 Linux 各一台，B 为 macOS；第 8 条 Linux B，第 9 条 iPad）。
- [ ] 10. 切走一个会话后看它的灯：不应因为切走本身亮「活动」约 10 秒（ScreenCaptureKit 改成 1 fps 时可能补发一帧没变的画面，审查时没法在本机验证）。
- [ ] 11. Linux B：主窗口关到托盘后，从启动器或再运行一次 `rapp` 打开，舞台上的会话照常满帧率。
- [ ] 12. 放大/改密度后马上切回（同一条 `set_stream` 里既恢复又改密度）：帧率回到原来的，不卡在 1 fps。
- Linux：`host-linux` 和 `rapp-session` 在 alpine 容器里 `cargo check` 通过、没有警告；容器里链接不了（缺本机库），Linux 上的 `cargo test -p rapp-host-linux` 和实机留给 Linux 那台机器。


## Linux v15 对齐（2026-11-22，0.15.13）

- [x] 对齐 macOS 0.15.12 / v15；补齐 GTK 主窗口和多分离窗口可见性，以及暂停期间未确认帧的超时/弱网处理。
- [x] Flutter 2773 项、原生窗口、隔离 X11/Wayland 主机测试通过，Clippy 无警告，GUI release 构建成功。平台边界和测试细节见 `docs/superpowers/plans/2026-11-22-linux-v15-parity.md`。
- [x] Rust 工作区 1227 项通过；最终包内容、依赖、隔离 QUIC 主机/服务/端口共享及远端 SHA256 校验通过。已发布 Linux v0.15.13（源码 `a5675f5f`），macOS Latest 保持 v0.15.12；未自动安装。


## Linux 5 分钟语音对齐（2026-11-24，0.15.15）

- [x] 对齐 macOS 0.15.14，修复 Linux 适配层仍以 80 秒终止长录音最终识别的遗漏，等待上限统一为 5 分钟。
- [x] 598 项 Flutter 相关回归、2 项 Rust 语音测试、Clippy 和真实 Whisper 长录音/截断/进程回收验证通过。详见 `docs/superpowers/plans/2026-11-24-linux-01515-parity.md`。
- [x] Linux v0.15.15 已公开发布（源码 `6e327a1e`）。两种包内容、动态依赖、隔离服务/端口共享及三个远端资产的 SHA256 均校验通过；macOS Latest 保持 v0.15.14，未自动安装。

## 语音记住改法 + 按用途整理（feat/voice-learn、feat/voice-mode，2026-11-21）实机检查
- 实机检查：规格 `docs/superpowers/specs/2026-11-21-rapp-voice-learn-design.md` §8 第 1–12 条，macOS 一遍，iOS 上 1、2、7 再做一遍
- [ ] 1–6：虚线词点回原话（停住、不自动发）；记住提示与「语音学到的词」；编辑路改词后记住并在下一次整理里生效；热词 10 分钟内刷新；note.md pending 确认；不记住则文件不变
- [ ] 7–8：微信按「对人」、终端按「提示词」；气泡里点用途切换后重新整理，按应用记住；全局设置「恢复默认」
- [ ] 9–11：网关停掉点「记住」不报错；整段重写不标虚线；密码框会话没有记住提示也没有 learn 请求
- [ ] 12：iOS 上 1、2、7 各做一遍

## 应用名统一为 rApp（feat/name-rApp）

只改看得见的名字；命令 `rapp`、`rapp.app` 文件名（升级/回滚靠它）、`~/rapp` 数据目录和它的 `# rapp 数据目录` 标记、`rapp://`、key 前缀、SNI、bundle id、日志前缀 `rapp:` 都不动。

实机检查：
- [ ] macOS 菜单栏显示 rApp，「关于 / 隐藏 / 退出 rApp」；窗口标题、托盘「显示 rApp」、⌘Q「退出 rApp？」
- [ ] macOS 程序坞和访达里的名字：文件名还是 rapp.app，看系统是否按 CFBundleDisplayName 显示 rApp；仍显示 rapp 的话再决定要不要把包改名（要连升级和回滚一起改）
- [ ] iOS 主屏幕图标下显示 rApp；「文件」里 app 的文件夹显示 rApp，和 Rime 提示里的「文件 → rApp → Rime」一致
- [ ] Linux 窗口标题和启动器名字是 rApp，`scripts/test-linux-single-gui.py` 通过

## PC 端按键区 + 常用语条（feat/pc-key-bar，2026-11-24）

macOS / Linux 改用 iOS 的 `KeyBar` 和常用语条，贴在画面底部；按下实体键盘的非修饰键后快捷区收起，点文本框 ＋ 右边的快捷区开关展开（0.15.21 起；原来是 ⊙）。旧的六颗键（`TermKeyRow`）和「按键排」菜单项已删除。规格：`docs/superpowers/specs/2026-11-24-rapp-pc-key-bar-design.md`。

实机检查：
- [ ] 1 macOS 终端会话：按键区贴底，画面上移；⌃ 粘滞、↑ 长按连发、上滑出 PgUp
- [ ] 2 在终端里打一个字：快捷区收起，开关不亮；点开关展开，再打字又收起（写作框里打字也一样，原生输入框走 `typed` 事件）
- [ ] 3 只按 ⌘ 或 ⌘Tab：按键区不收
- [ ] 4 App 会话：写作框打开时才有按键区；⌘C / ⌘V 能用
- [ ] 5 设置 → 常用语：增、改、删、排序都能用（用鼠标左滑删除是否顺手）
- [ ] 6 Linux 同 1–3
- [ ] 7 已知限制：macOS 的 `port.latch` 什么都不做，所以 App 会话里，按键区上锁住的 ⌃ 按一下实体键后不会自动放开。看实际用起来会不会别扭
- [ ] 8 终端画面上移后，最上面一个按键区高的几行被顶栏挡住（iOS 本来就这样）。看 PC 上能不能接受
- [ ] 9 macOS：写作框关着，直接在 App 画面里打字（键走 SessionPlugin 发给 A，Flutter 收不到）：快捷区也要收起（`key_typed` 事件）
- [ ] 10 按键区上点亮 ⌘（或 ⌃ ⌥ ⇧）后再按实体键：按键区先不收，等修饰键灭了，下一个键才收
- [ ] 11 Linux：按 Ctrl+]、Ctrl+O 这类快捷键时按键区不收；AltGr、NumLock 也不收
- [ ] 12 已知：在设置的常用语页、改名框里打字也会收起按键区（也算用了键盘），看是否别扭

## Linux 语音学习对齐与打包安装（2026-11-24，0.15.16）

- [x] 对齐 main `833d134e` 的共享语音纠错、学习和按用途整理，补齐 Linux 热词到 Whisper 的传递。
- [x] 722 项 Flutter、4 项 Rust 单元测试、Clippy、真实模型 8 项检查通过；analyze 无 error/warning。
- [x] 源码 `0b5672d0` 构建 Arch/便携包，内容、依赖、SHA256 及隔离运行校验通过；产物在 `dist/`。
- [x] 本机已安装 0.15.16-1，40 个文件与包一致，pacman 检查 0 改动；后台服务已重启且运行二进制摘要一致。当前 GUI 退出重开后使用新版。详见 `docs/superpowers/plans/2026-11-24-linux-01516-parity.md`。

## Linux PC 按键区与名称对齐（2026-11-24）

- [x] 补通 Linux `key_event` 和 `latch`，覆盖实体按键的单次/锁定修饰键、重复与释放、失焦清理及写作框路由。
- [x] Linux 共用 PC 按键区、常用语条和自动收起规则；补充与 macOS 同组的布局及键盘回归。
- [x] GTK 独立客户端可见名称与包内说明统一为 rApp；核对新图标已进入 Linux 打包路径。
- [x] 299 项不同 Flutter 用例、10 项 Rust 会话测试通过；GTK 编译检查、Linux release GUI 构建、构建路径回归和 diff 检查通过。
- [ ] 实机确认触屏按住/上滑、实体快捷键及安装后的新图标。代码及 Linux 0.15.18 发布包验证已完成，本机尚未升级。详见 `docs/superpowers/plans/2026-11-24-linux-pc-controls-parity.md`。

- [x] Linux [v0.15.18](https://github.com/wizlijun/rapp/releases/tag/v0.15.18) 已公开发布（源码 `d1ce9a1a`）：Arch/便携包 40 个文件一致、14 个 ELF 依赖解析、隔离 QUIC 主机/服务/端口共享及真实 Whisper 8 项检查通过；三个远端资产 SHA256 校验通过。Latest 保留上传期间另一端发布的 macOS v0.15.19，本机未自动升级。

## 输入块（feat/input-dock，2026-11-24）实机检查

macOS、Linux、Duo、iPad 各一遍。

- [ ] 1 终端会话、终端类 App、普通 App：开合文本区、开合快捷区，远端画面一个像素都不动，顶部始终看得到、点得到。
- [ ] 2 文本区开合时，快捷区的键不挪位置；快捷区开合时，锚点不动，文本区被平滑地推上去或落下来。
- [ ] 3 点快捷区开关收起快捷区，开关不亮；再点展开。文本区开着（开关在 ＋ 右边）和收着（开关在「输入」旁边）都试一遍。
- [ ] 4 PC：「输入」打开后变成「收起」并亮起，再点一下只折叠文本区，草稿还在；抓手旁没有 ×。
- [ ] 5 Esc、＋「收起」、直接回车且隐藏、iOS 往下拉：都只折叠文本区，快捷区留着。
- [ ] 6 普通 App（如 Safari）：
  - 一开始快捷区收起，开关不亮；
  - 点开后快捷区一直留着，开合文本区也不受影响；
  - 按住语音时快捷区不出现、不消失，按键组不动；
  - 松手后可以直接点 ⏎ 或常用语。
  - 终端类和普通 App 的展开、收起各记各的。
- [ ] 7 ＋ 菜单两端一致：没有按键格子；「快捷区」一组里的三个开关和「编辑常用语…」都能用；关掉「打字后自动收起」后，打字不再收起快捷区。
- [ ] 8 PC：往画面里打字时快捷区自动收起；在写作框里打字不收；按着 ⌘、⌘Tab、亮着 ⌃ 时也不收。
- [ ] 9 终端会话：
  - 把块拖到别处后位置记住，新开的文本终端也用这个位置；
  - 快捷区盖住提示符时能拖开。
  - PC 默认位置不压住右下角那排按键。
- [ ] 10 iOS：软键盘弹起时整块站在键盘上，键盘落下后回到原位；iPad 上快捷区和面板一样宽、跟着面板走。
- [ ] 11 旧偏好里 `key_bar_slim` 为 true：升级后终端类会话的快捷区是收起的，开关不亮。
- [ ] 12 AI 整理卡片在块的上方，不压住块，也不跑出舞台。

## 语音本机纠词 L1（feat/voice-fix，2026-11-25，规格 `docs/superpowers/specs/2026-11-24-rapp-voice-local-fix-design.md` §10）实机检查

网关 `GET /v1/vocabulary/rules` 已上线（rapp-llm 672e022），现在下发 2 条：徐逊→徐迅、文萱→玟萱。「拍森 → Python」要先在 rapp 里学一次。macOS、Duo、iPad 各一遍；Linux 跑第 1–7 条（规格 §10 第 16 条）。

- [ ] 1 说「打开拍森」（10 个字以内）：按住时气泡里就是 Python，松手后 A 收到 Python。
- [ ] 2 停掉网关，重启 rapp，再说第 1 条：结果一样。
- [ ] 3 网关停着、整理开着，说一段超过 10 个字、含「拍森」的话：整理失败后，A 收到的是 Python。
- [ ] 4 网关正常，说一段超过 10 个字、含「拍森」的话：
  - 整理气泡里 Python 下有虚线，「原话」行里是「拍森」；
  - 点 Python 切回「拍森」，出现「记住：别把『拍森』改成『Python』？」，点「记住」后下一句不再改；
  - 另说一句，在整理好的气泡上点「还原」：A 收到的是 Python，不是「拍森」。⌘Z 撤回整理也回到 Python。
- [ ] 5 正式词表的规则：说一段含「徐逊」的长句，点虚线的「徐迅」切回：这一次发「徐逊」，提示「这条在正式词表里，要改请去 note.md」，没有「记住」；下一句照样改成「徐迅」。
- [ ] 6 关掉「长语音先让 AI 整理」。说一句识别错的新词，选「编辑」，在写作面板里改对并发出：出现「记住这个改法？」。点「记住」后，下一句（任何长度）直接改对，网关慢的时候也是。
- [ ] 7 关掉整理，说「打开拍森」，选「编辑」，在写作面板里把 Python 改回「拍森」发出：出现「记住：别把『拍森』改成『Python』？」，点「记住」后下一句不再改。
- [ ] 8 密码框会话：说词表里的词，A 收到的是识别器的原样，没有任何提示。
- [ ] 9 输入历史：第 1 条的记录里有 `fix.heard`，第 4 条的记录里 `ai.original` 是识别器原样。
- [ ] 10 说「九个人」之类和某个词表词同音的普通话：没有被改。
- [ ] 11 编辑路学一条单字改法：`rules` 的返回里没有它，本机纠词不改；LLM 整理仍照它改。
- [ ] 12 把一条学到的规则在 note.md 里确认成不带 `(always)` 的正式条目：`rules` 里仍有它，L1 照改。
- [ ] 13 日志里每次语音有 1 行 `voice: first …ms, final …ms, fix N in …ms, out …ms`，只有数字没有文字；fix 耗时不超过 5 毫秒。第二次按住比第一次快（语言、模型、音频格式的查询已缓存）；换识别语言后仍能正常识别。
- [ ] 14 识别模块换成了 `DictationTranscriber` + 热词（探针 17/30 对 4/30，规格 §8）。macOS、Duo、iPad 各说几句带人名和产品名的话（如「明天约徐迅过方案」「用 Windsurf 打开 rapp 的仓库」）：按住时字照常一个个出来，松手后最终文字比以前更常写对；第一次按住不报错，报错时有失败提示，第二次正常。
- [ ] 15 macOS 识别也中文优先：系统首选语言 English 在前、中文在后（如这台 Mac 的 en-GB、zh-Hans-JP），按住说中文能识别成中文；首选语言里没有中文时仍按第一项听。
- 规格 §10 第 15 条（L2）这次没做。

## 快捷区开关（feat/quick-toggle，2026-11-25）实机检查

规格：`docs/superpowers/specs/2026-11-25-rapp-quick-toggle-design.md`。⊙ 键和圆圈小把手已去掉，开关在文本框 ＋ 右边；文本区收起时开关站到「输入」旁边。上面「PC 端按键区」「输入块」两节里的 ⊙ 和小把手已改成开关的说法。

- [ ] 1 macOS：原生编辑器的字从开关右边开始，光标和输入法候选框位置对。（调试版没在本机启动截图：和正在用的 rApp 同一个 bundle id，怕打断在线会话。）
- [ ] 2 Linux：Flutter 编辑器同上。
- [ ] 3 iPhone 竖屏：文本框里三个键之后，字还有舒服的宽度。
- [ ] 4 iPad 和 iPhone：文本区收起时，开关在「输入」旁边，亮不亮对；整列拖到另一边时开关一起过去。
- [ ] 5 在画面里打字会自动收起快捷区，开关的灯随之熄灭。
- [ ] 6 缩放加1、加2：三个键一起变大，不出滚动条。
- [ ] 7 ＋ 菜单从 ＋ 往右开；块拖到左边缘时菜单不跑出舞台。
- 0.15.23 评审修正：
  - [ ] 8 iPhone 上大小调到最大：＋、开关、发送不再跟着变大到挤掉字，打字区至少还有一截能看清的宽度（约 120 px），字本身照样放大。
  - [ ] 9 iPhone 横屏，开「更多按键」和常用语条，文本区收起：语音、开关、「输入」排成一横行，不压住快捷区右边的键。
  - [ ] 10 Linux：在文本框里打字时用鼠标点开关，光标还在文本框里，接着打字不用再点。
  - [ ] 11 VoiceOver：开关只念一次名字（「收起快捷区」或「显示快捷区」）。
  - [ ] 12 文本区收起时，「输入」旁的开关是淡入的，不是一下跳出来；系统开了「减弱动态效果」就直接出现。
  - [ ] 13 iPhone SE 这类 320 宽的屏：＋ 菜单不超出右边。


## Linux 0.15.22 输入块与本机纠词对齐及发布（2026-11-25）

- [x] 对齐 macOS 0.15.21：共享浮动输入块、快捷区开关、按类型保存显隐和 L1 本机纠词；补齐 Linux 中文优先语言选择及语音 timing 事件。
- [x] 共 3081 项 Flutter 用例、14 项 Rust 用例通过；analyze 无 error/warning。发布包 40 个文件一致、14 个 ELF 依赖完整，隔离 QUIC 会话/CLI/端口共享及真实 Whisper 8 项检查通过。
- [x] [Linux v0.15.22](https://github.com/wizlijun/rapp/releases/tag/v0.15.22) 已发布，源码 `6c6992a0`；三个远端资产大小及 SHA256 核对通过。macOS Latest 保持 v0.15.21，既有附件未变。
- [x] 网站下载快照已更新；本轮不部署静态站、不自动安装或重启服务。
- [ ] 实际麦克风中文/多语言效果、物理触屏和 macOS 真机对端验收。详见 `docs/superpowers/plans/2026-11-25-linux-01522-parity.md`。


## Linux 0.15.24 快捷区开关评审修正对齐与发布（2026-11-25）

- [x] 对齐 macOS 0.15.23 的共享修复：快捷区开关保持光标、窄窗口大字号与菜单限宽、开关淡入和无障碍去重。
- [x] 补充 Linux 选区、IME composing 与继续输入、各级缩放不多余滚动，以及三平台窄窗口回归；完整 Flutter 3096 项通过、3 跳过，analyze 无 error/warning。
- [x] [Linux v0.15.24](https://github.com/wizlijun/rapp/releases/tag/v0.15.24) 已发布（源码 `4c992ac0`）。两种包 40 文件一致、14 个 ELF 依赖完整，隔离 QUIC/CLI/端口共享检查通过；三个附件远端大小/SHA256 和匿名校验清单核验通过。
- [x] macOS Latest 保留 v0.15.23；仓库下载快照更新。本轮不安装系统包、不重启服务、不部署静态站。
- [ ] 实际物理输入法、触屏及 macOS 真机对端验收；详见 `docs/superpowers/plans/2026-11-25-linux-01524-parity.md`。

## 快捷区按键重排（feat/key-bar-keys，2026-11-25，已发版 0.15.25）

依据和排法：`docs/superpowers/specs/2026-11-25-rapp-key-bar-keys-research.md`。第一排 `Tab ⇧Tab Esc ⌃C ⌃ ⋯ ↑ ↓ ⌫ ⏎`，第二排 `⌘C ⌘V ⌥ (⌘) ← → ⌃O ⌃R ⌃T ⌃B ⌃L`。上面几节实机检查里写的旧键位（⋯ 在最右、⌫ 和「复制 粘贴」在第二排末尾、⌃D）以这里为准。

- [x] `key_bar_keys_test.dart`、`key_bar_test.dart`、`linux_key_bar_test.dart` 共 82 项通过（云端 Linux 副本，Flutter 3.50.1）。全量 3086 通过、11 跳过、11 失败；这 11 项在没改动的副本上同样失败，是那个环境的问题（以 root 跑所以只读目录写得进去；副本里没有 `rust/`、`Tests/`、原生库和 systemd）。本机还没跑全量。

实机检查：
- [ ] 1 iPhone 竖屏：第一排的字都没被裁（后来改成 11 颗，见下面 ⋯ ⌄ 一节）（重点看 `⇧Tab`）；第二排终端 10 颗、App 会话 11 颗也不裁。
- [ ] 2 Claude Code 权限框：↑ ↓ 选、⏎ 确认、Esc 拒绝；右手拇指够 ↑ ↓ ⌫ ⏎ 顺不顺，⋯ 在中间别不别扭。
- [ ] 3 不开 ⋯：⌫ 能删远端提示符里的字，长按连发。
- [ ] 4 不开 ⋯：点 ⌃ 再在软键盘上打 o / r / t，远端收到 ⌃O / ⌃R / ⌃T，草稿里没多出字母；点 ⌃ 再点 ⌫ 删一个词。
- [ ] 5 第二排：⌘C 复制终端里选中的字，⌘V 把本机剪贴板贴过去；App 会话里 ⌘C 发 ⌘C。
- [ ] 6 第二排：← → 挪远端光标，上滑是 Home / End；⌃L 重画 Claude Code 的画面。
- [ ] 7 VoiceOver：⌘C ⌘V 两颗念「复制」「粘贴」。
- [ ] 8 macOS / Linux：同 2–6。

### 第一排末尾 ⋯ ⌄（分支 `feat/key-bar-fold`，2026-11-25）

用户：「是不是还却一个隐藏键的位置」→「把... 和折叠 放在第一行的末尾」。第一排改成 `Tab ⇧Tab Esc ⌃C ⌃ ↑ ↓ ⌫ ⏎ ⋯ ⌄`（11 颗），⌄ 收起快捷区，框里的开关照留。

- [x] `key_bar_keys_test` / `key_bar_test` / `linux_key_bar_test` 通过；本机全量 3092 通过、16 跳过；`linux_detach_test` 两项在新 worktree 里缺 `rust/target/release/rapp-session` 才失败，借主目录的构建重跑 5 项全过。
- [ ] 9 iPhone 竖屏 11 颗：`⇧Tab` 和 `⌄` 的字不裁，⋯ ⌄ 两颗不容易点错。
- [ ] 10 点 ⌄：快捷区收起，框里的开关变暗；再点开关又出来。⌃ 亮着时点 ⌄ 也收。
- [ ] 11 VoiceOver：⌄ 念「收起快捷区」。

### 总览「打开应用」菜单（分支 `feat/overview-open-apps`，2026-11-25）

用户：「每个设备常用应用的最下面 版本号的右边 右对齐的地方，增加一个打开应用的连接，点开后，以列表的方式显示设备所有的可能的应用」，效果图选 A 下拉菜单。规格 `docs/superpowers/specs/2026-11-25-rapp-overview-open-apps-design.md`。只列正在运行的；本机列不放；空列原来的「打开 app」按钮去掉。

- [x] `overview_test`（40）+ `device_apps_test`（6）通过；整分支评审 6 项重要 + 若干次要已修；全量 3114 通过、16 跳过（`rapp-session` 借主目录构建）；analyze 干净
- [ ] 1 macOS：总览每台远程设备列底部版本号右边是「打开应用 ▾」，本机列没有；离线设备的是灰的、点不开
- [ ] 2 点开：菜单右边和链接对齐，屏幕 / 终端 / 应用（N）三组和设备页同序；已打开的显示「已打开」、灯和会话一致
- [ ] 3 直接打字筛选，↑↓ 选、回车打开、Esc 关；点星改常用，菜单不关，列里的「常用」跟着变
- [ ] 4 窗口拉矮、设备列很长时菜单往上翻，不出窗口；应用多时列表内部滚动，筛选框和底部不动
- [ ] 5 包名框输入 com.apple.TextEdit 回车能打开；「设备详情 ›」跳到设备页那台
- [ ] 6 iPad：点链接不弹软键盘；点一行直接打开；VoiceOver 念「打开应用，<设备名>」
- [ ] 7 Linux：同 1–5
- [ ] 8 菜单开着时拔网线 / 关掉对方：菜单里出现断开原因，点行不打开

### 终端在前、桌面第二（分支 `feat/term-card-first`，2026-11-30）

用户：「请把 文本终端的卡片放在第一个，桌面串流卡片放在第二个」「在总览里，每一个设备下的卡片都以这种方式显示默认两个」。规格同上 §3、§3a。

- [x] 设备页、「打开应用」菜单：终端组在前、桌面（屏幕）第二；总览每个远程设备列最上面固定「终端」「桌面」两张卡，桌面开着时第二格是它的会话卡；常用里不再重复这两个；全量 flutter test 通过、analyze 干净
- [ ] 1 macOS：总览每台远程设备列最上面先「终端」后「桌面」，点「终端」按当时情况新建 / 打开 / 恢复，点「桌面」打开桌面
- [ ] 2 开着桌面时，第二格是桌面的会话卡（带「不锁屏」），不再有虚线的「桌面」卡
- [ ] 3 把终端、桌面设为常用：「常用」里不出现它们，上面两格还在
- [ ] 4 纯文本的 Linux 服务器：只有「终端」卡；没有终端的设备：只有「桌面」卡
- [ ] 5 iPad / 安卓平板：同 1–3；矮屏下列变长，往下滑能点到「打开应用」

## 升级后开机冒出旧版 rApp（2026-11-25，分支 `fix/update-previous-inert`，已发版 0.15.25）

原因：升级把旧版整个挪到 `~/rapp/local/previous/rapp.app` 留作回退。那份仍是登记过的 `.app`，系统按 bundle id 在登录时把它和新版一起打开（总览本机显示 0.15.20、旧的圆形快捷区按钮）。

- [x] 备份改名为 `previous/rapp.backup`（换下时的暂存名 `.rapp-old.backup`），换完用 `lsregister -u` 注销；回退照常从它装回
- [x] 服务启动时把老版本留下的 `previous/rapp.app` 先注销再改名；两份都在时不删任何一份
- [ ] 实机 1：装新版后重启电脑，只起一个 rApp，总览本机是新版本号
- [ ] 实机 2：「回到上一版」仍可用，回退后再升级回来也正常
- [ ] 实机 3：`lsregister -dump | grep previous/` 不再有 rapp
- 注意：回退到 0.15.24 及更早的版本后，那个旧版自己的升级会再留下 `previous/rapp.app`，要等再升到新版、服务启动时才会被改名

## Linux 0.15.26 快捷区按键重排、折叠键与 Omarchy 锁屏对齐发布（2026-11-25）

- [x] 对齐 macOS 0.15.25 快捷区按键重排（第一排 11 颗 `Tab ⇧Tab Esc ⌃C ⌃ ↑ ↓ ⌫ ⏎ ⋯ ⌄`，第二排 `⌘C ⌘V ⌥ (⌘) ← → ⌃O ⌃R ⌃T ⌃B ⌃L`）并随包发布已合入的 Omarchy Quickshell 锁屏密码输入支持（`0853fa0d`）。
- [x] 为 `KeyBar` 增加 `TextFieldTapRegion`，修复 Linux 桌面鼠标点击快捷区（含 `⌄` 与 `⋯`）时写作框失焦的问题，并补充 Linux 键序、语义、`⌃L`、`⌄` 收起释放粘滞 `⌃`、选区/IME 保持与 `evdev` 键码映射回归用例。
- [x] 核验 macOS `previous/rapp.app` 防开机重起修复不适用于 Linux（Linux 通过 pacman / 便携包与单个 systemd 用户服务运行，不启用 `.app` 自更新）；Rust 更新测试与全量 Flutter 3112 项通过（3 跳过），analyze 无 error/warning。
- [x] [Linux v0.15.26](https://github.com/wizlijun/rapp/releases/tag/v0.15.26) 已发布（源码 `ca1805fe`，`--latest=false`）；两包 40 文件一致、14 ELF 依赖完整，隔离命名空间服务/CLI/端口共享验证通过，三个远端附件大小与 SHA256 一致，macOS Latest 保留 `v0.15.25`。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-25-linux-01526-parity.md`。
- [ ] 实机验收：物理输入法、触屏、真实锁屏跨设备解锁及与 macOS 真机对端联调。

## Linux 0.15.28 总览「打开应用」下拉菜单对齐与发布（2026-11-25）

- [x] 对齐 macOS 0.15.27 总览设备列底部「打开应用 ▾」下拉菜单（共享 Dart 实现，Linux 桌面复用行高 32、自动聚焦筛选、悬停提示、键盘导航与能力感知分组）；补充 Linux 桌面与仅桌面宿主（`applications: false`）回归用例。
- [x] Flutter 全量 3134 项通过（3 跳过），analyze 无 error/warning；Rust 套件与构建脚本测试通过。
- [x] [Linux v0.15.28](https://github.com/wizlijun/rapp/releases/tag/v0.15.28) 已发布（源码 `cc9583a6`，`--latest=false`）；两包 40 文件一致、14 ELF 依赖完整，隔离网络命名空间服务/CLI/端口共享测试通过；三个远端附件 SHA256 与匿名校验清单一致，macOS Latest 保留 `v0.15.27`。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-25-linux-01528-parity.md`。
- [ ] 实机验收：Linux / Omarchy 下连接远端设备的总览「打开应用」菜单交互与中文输入法筛选。

## 程序状态 S1（分支 `feat/program-status-s1`，2026-11-25）实机检查

规格 `docs/superpowers/specs/2026-11-25-rapp-program-status-design.md` §8、§9；计划 `docs/superpowers/plans/2026-11-25-rapp-program-status-s1.md`。S2–S4 待写计划。

- [ ] 1 `rapp-term run -- claude`：Claude Code 开始报状态；会话列表里看得到“在干活”
- [ ] 2 让 Claude Code 跑一条要确认的命令：不点开会话，设备页那一行是“等确认 · approve Bash: …”，“需要你”多一条，点“打开”进到会话；看过以后不清，回了才清
- [ ] 3 同时开三个会话各跑一个 CLI：不点开就看得出哪个在等确认；Agent 安静思考时不亮未读
- [ ] 4 Codex：等确认时是“等确认”（没有 `msg`）
- [ ] 5 agy（P0 第 1、2 条）：答了探测以后报不报、结尾是什么、`msg` 里是什么
- [ ] 6 外层是 iTerm2 ≥ 3.7.5 或 kitty ≥ 0.50.0 时，程序收到两次探测回答有没有副作用（P0 第 3 条）
- [ ] 7 Claude Code 的 `done` 和 `idle` 各在什么时候出现，回合结束是否正好亮一次未读（P0 第 5 条）
- [ ] 8 `term.json` 写 `{"programStatus": false}` 后新开的会话：和现在完全一样，没有状态
- [ ] 9 错误色没做，`error` 只靠“出错 · …”的字（Task 6）
- [ ] 10 真伪终端加真窗口：程序先读到 7501 的回答，再读到窗口对设备属性查询的回答（目前只有单元测试，没有在真窗口里验过）
- [x] 11 遗留小项：已打开终端卡片的“等待”灯不看设备是否离线——在 `feat/overview-term-status` 修了（`_termPs` 查 `_offlineSince`）；~1062 的缩进没动

## 状态队列、需要你直达、总览程序状态（分支 `feat/overview-term-status`，2026-11-25）实机检查

规格 `docs/superpowers/specs/2026-11-25-rapp-status-queue-design.md`。

- [ ] 1 总览：已打开的 CLI 终端块第二行跟着程序走：在干活 · N%、等确认 · …、在提问、出错 · …、完成、空闲；没报状态的终端仍是流量
- [ ] 2 设备页终端那一行：程序做完写“完成”、空闲写“空闲”（不再是“未读”“N 分钟没动静”）；没看过的仍亮等待灯
- [ ] 3 顶部提示右边 ▾：程序开始干活、等确认、换了新问题、完成、出错各记一条，前面有灯；进度数字变化不记；刚打开 rApp 时已有的状态不刷屏
- [ ] 4 ▾ 里点一条程序的记录：切到（或打开）那个会话，菜单关上；顶栏那一行字不被程序状态占
- [ ] 5 “需要你”：整行可点——等确认的终端进会话，断开的会话切到舞台（不自动重连），离线设备到设备页；四条以上全列出、可滚
- [ ] 6 设备离线：已打开终端的卡片不再亮等待灯，总览不再写它旧的程序状态
- [ ] 7 以后：GUI 客户端（Claude / ChatGPT / Antigravity）状态识别做好后，接进同一个队列，标“推断”

## 终端名用标题、总览终端新建（分支 `feat/term-title`，2026-11-25）实机检查

规格 `docs/superpowers/specs/2026-11-25-rapp-term-title-design.md` §5。

- [ ] 1 装了 oh-my-zsh 的 zsh：新开后名字是 `~/目录`，`cd` 后跟着变；跑 `vim x` 时变成命令，退出后回到目录
- [ ] 2 Claude Code：名字是它的任务标题，开头没有转动的符号，不闪
- [ ] 3 改过名的终端：名字一直是改的那个
- [ ] 4 不设标题的 shell：仍是 zsh / sh
- [ ] 5 旧版被控端：照旧显示 zsh
- [ ] 6 总览「常用 · 终端」：写「新建」，点两次开出两个新终端；画面模式写「打开」，照旧
- [ ] 7 同一台设备两个终端都在 `~/git/rapp`：先开的叫 `~/git/rapp`，后开的叫 `~/git/rapp · 2`；其中一个 `cd` 走后，另一个回到不带后缀（分支 `feat/term-title-dupes`）
- [ ] 8 重启 rApp 后第一次点「常用 · 终端」：写「打开」，点后把还在跑的文字终端全部重新列出来；之后写「新建」（0.15.33）

## 状态规则 R1–R4、R6（分支 `feat/app-state-rules`，2026-11-25）实机检查

规格 `docs/superpowers/specs/2026-11-25-rapp-app-state-rules-design.md`；计划 `docs/superpowers/plans/2026-11-25-rapp-app-state-rules.md`。协议 v16（类型 43 `stateRules`、44 `appState`）。

- [ ] 1 ChatGPT 做完一轮：灯从在干活回到空闲，行上显示完成 + 推断
- [ ] 2 Claude 桌面端：在干活时灰点、做完绿点，灯跟着变
- [ ] 3 Claude 要你确认时：灯变“等你”；`ask` 没验过时**不**进“需要你”
- [ ] 4 关掉 `stateRules`（配置页选“关”）：重连后灯和以前一样
- [ ] 5 在“我的”（`<数据目录>/shared/state_rules/`）里放一个只改一个数的补丁：配置页显示“我的（有补丁）”
- [ ] 6 放一个故意对不上的包：大约 5 轮后配置页和会话菜单出现“状态规则可能过期”，不弹窗
- [ ] 7 最小化 app 窗口一会儿：不会被判成对不上
- [ ] 8 被控端日志里没有识别出的文字；报告里没有标题
- [ ] 9 规则开着时 CPU：活动监视器里 rapp-host 比关掉规则时多不到 5%
- [ ] 10 Linux 操作端连 macOS 被控端：灯一样会变（Linux 也发规则）
- [x] 11 ✅ 已在本机回环验过（本机 Claude 7.37095.0）：日志那一行、`appState`、`invalid`、发 `""` 关掉规则，都和规格一致
- [ ] 12 静止的 Claude 窗口：回环里窗口什么都没跑，却报了 working，因为 claude-desktop 包的 `rowGray` 数到 2 个灰点。到真机上看侧栏里被数的是哪个灰；不是 Claude 会话的灰点就在 rev 2 里重调这一包。没有屏幕证据，没有重调
- [ ] 13 静止的 Claude 会话从 working 变 done 后，灯应停在 done，不能停在 working
- [ ] 14 B 在这个会话上开着缩放或焦点面板时，状态停在最后一次读数，这是预期的；缩放关掉后，灯几秒内追上
- [ ] 15 ChatGPT 的“Worked for”文字从没出现过，所以 `by` 里的 `workedFor` 未实测；到真机上找
- [ ] 16 用 `/usr/bin/log stream --process rapp-host` 确认识别出的文字不出现在日志里（要写全路径，zsh 内建的 `log` 会盖住它）
- [ ] 17 新启动的 rApp：Vision 预热期间（约 13 秒）文字标志还不生效，之后才生效；这段时间不出现任何错误
- [ ] 18 移动一个静止的 Claude 窗口：灯不会闪一下“在干活”（移动后头一次取图可能还是移动前的画面）

## 新文字终端开在 Terminal 标签页里（分支 `feat/term-tabs`，2026-11-25）实机检查

做法：被控 Mac 上已有 rApp 开的 Terminal 窗口时，把它提到最前、按 ⌘T，在新标签页里启动；没有这样的窗口、权限被拒、⌘T 没出标签页，都照旧开新窗口。

- [ ] 1 第一个文字终端：照旧开一个新 Terminal 窗口
- [ ] 2 再新建两个：都成了那个窗口里的标签页，不再多出窗口；rApp 列表里三个终端都在、都能打字
- [ ] 3 第一次会弹「rApp 想控制 Terminal / System Events」：允许后标签页正常；拒绝后照旧开新窗口，不会开出两个
- [ ] 4 rApp 开的窗口最小化了、或在别的桌面：被拉回来并开出标签页
- [ ] 5 只有用户自己开的 Terminal 窗口（没有 rApp 终端）：不往里加标签页，开新窗口
- [ ] 6 新标签页里那行 ` exec /bin/sh …` 前有空格：开了 hist_ignore_space 的 zsh 不记进历史

## 总览「正在被接入」、连接管理小窗口不弹（分支 `feat/overview-inbound`，2026-11-25）实机检查

规格 `docs/superpowers/specs/2026-11-25-rapp-overview-inbound-sessions-design.md`。

- [ ] 1 另一台设备打开本机的应用：本机列出现「正在被接入 · 1」和一张虚线卡片，写 app 名、对方设备名、接入多久（秒数在走）
- [ ] 2 另一台设备打开本机的文字终端：卡片标题是 `CLI · …`
- [ ] 3 点卡片空白处没有反应；点「断开」后对方断开，卡片消失
- [ ] 4 主窗口在屏幕上时有设备接入：不弹「rApp 连接管理」小窗口，Dock 也不闪出第二个图标
- [ ] 5 主窗口关掉（留在 Dock）、最小化或退出后再有设备接入：小窗口照旧弹出
- [ ] 6 Linux 主窗口：总览同样显示「正在被接入」
- [ ] 7 局域网接入（不经中继）：卡片上是对方自称的设备名，不是 ip:端口
- [ ] 8 刚好在有设备接入的同时打开 rApp：主窗口照常出现（不会悄悄没开）

## 多终端：⌘T 新建、结束终端（分支 `feat/term-multi`，2026-11-26）实机检查

规格 `docs/superpowers/specs/2026-11-26-rapp-term-multi-design.md` §6。

- [ ] 1 在文字终端里按 ⌘T：几秒内出现新终端，rApp 切过去；被控 Mac 上是同一窗口的新标签页；`pwd` 跟原终端一样。
- [ ] 2 被控 Mac 标签页标题：
  - [ ] shell 里显示 `~/… · zsh`。
  - [ ] `cd` 后一两秒内跟着变。
  - [ ] 开 Claude 后变 `~/… · claude — <任务名>`，转圈符号不闪。
  - [ ] 退出 Claude 回到 `· zsh`。
- [ ] 3 rApp 里的名字、画面不受标题改写影响，跟 0.15.33 一样。
- [ ] 4 「结束终端」：
  - [ ] shell 空闲时直接结束，标签页关掉，rApp 列表里消失。
  - [ ] 跑着 Claude 时先问，取消则什么都不变。
- [ ] 5 ⌘W 跟菜单一样。
- [ ] 6 终端里 `exit`：rApp 会话自动消失，提示「已结束」；被控 Mac 上标签页自动关掉，不留「进程已完成」。
- [ ] 7 用户自己在 Terminal 里手动跑 `rapp-term run` 再 exit：它的标签页**不**被关。
- [ ] 8 断网再连：会话是「已断开」并自动重连，不被当成结束。断网期间在被控端 exit，重连后会话消失，提示「已结束」。
- [ ] 8a 会话菜单里文字终端显示「关闭」和「结束终端」两项；画面会话仍是「结束」。
- [ ] 8b 没有 rApp 连着时在被控端 exit，10 分钟内打开 rApp 连上，标签页被关掉。
- [ ] 9 旧设备（0.15.33）：⌘T 能开，从家目录开始；没有「结束终端」；其他照旧。
- [ ] 10 Linux 被控端：标题跟着变；⌘T（Ctrl+Shift+T）能开；exit 后窗口自己关。

- 已在本机验证：CLOSE_TABS 能关掉只剩一个标签页且已退出（「进程已完成」）的 Terminal 窗口。Terminal 无法用脚本关单个标签页，所以关的是窗口。仍待真机：一个窗口里有多个标签页（Terminal「优先使用标签页」设置）的情况，其中已结束的标签页按设计保留不关。
- [ ] 带键盘的 iPad：⌘T/⌘W 目前跟现有 term_keys 规则一致（非 macOS 为 Ctrl+Shift+T/W，与 ⌘C 同）；规格写的是 ⌘T，到真机上决定 iPad 是否该用 ⌘。
- 新增提示文案（规格里没有）：「新建终端没有回应，请稍后再试」（⌘T 等了 20 秒）。
- 后续：8 位 C1 OSC（0x9d）标题没有被剥掉；三个 serve open_from 集成测试各要约 10 秒。
- 后续（M5）：同一 tty 在 10 分钟内被重用时，旧的结束标记可能关掉用户自己已退出的单标签 Terminal 窗口；做法：清扫时看到该 tty 上有活进程就删掉它的标记。
- 后续：worker 重启后没见过的终端，若同时有别的 holder 一直不回话，会一直回「busy」重试而显示不出「已结束」；做法：连续 busy 若干次或 `terms` 列表里没有这一行就按已结束处理。
- 后续：结束被拒时提示直接显示英文 `text terminal busy`，可换成中文文案（需定文案）。
- 后续：标题刷屏的程序每个带标题的输出块都会探一次前台程序，可限到 100–200 ms 一次。


## Linux 0.15.34 程序状态、状态队列、终端标题与常用终端恢复对齐与发布（2026-11-25）

- [x] 对齐 macOS 0.15.29–0.15.33：OSC 7501 程序状态 S1、顶栏提示右侧 `▾` 状态队列与「需要你」全量可滚/整行直达、OSC 0/1/2 终端程序标题与重名 ` · 2` 后缀，以及总览「常用 · 终端」重启后首次点击恢复运行中文字终端并随后切换「新建」。
- [x] 修正 `gui/lib/ui/main_state.dart` 中 `_termListMissing`：无应用级画面共享的 Linux 宿主（`graphical: false` 或 `applications: false`）在终端列表尚未到达时即使存过 `pixels` 偏好也先等待列表，不再跳过恢复与新建判断；补充 `TargetPlatform.linux` 回归用例（覆盖总览五态、重名标题、`▾` 状态队列与「需要你」直达及仅桌面 Linux 宿主恢复/新建）。
- [x] Flutter 3.50.0 `analyze` 无 error/warning（141 条既有弃用 info），全量基线及本次新增回归（634 项核心 UI/状态用例）全部通过；Rust 套件（`rapp-term`、`rapp-host-linux`、`rapp-service`、`rapp-hub`、`rapp-client-core`、`rapp-update`、`rapp-speech-linux`、`rapp-testkit --test term --test update`）clippy `-D warnings` 与测试通过；`scripts/test-linux-build.py` 与打包产物 `scripts/test-linux-terminal-service.py` 通过。
- [x] [Linux v0.15.34](https://github.com/wizlijun/rapp/releases/tag/v0.15.34) 已发布（源码 `2f544075`，`--latest=false`）；两包 40 文件逐字节一致、14 个 ELF 依赖完整、`BUILD-INFO.json` 与隔离网络命名空间服务/CLI/端口共享测试通过；三个远端附件大小与 SHA256 与本地一致，macOS Latest 保留 `v0.15.33`。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-25-linux-01534-parity.md`。
- [ ] 实机验收：Linux / Omarchy 下运行 Claude Code / Codex / agy 验证 OSC 7501 状态与 OSC 0/1/2 标题、重名 ` · 2` 编号及重启 rApp 后总览「常用 · 终端」首点恢复。

## Linux 0.15.36 协议 v16 状态规则客户端、本机接入列表与多文字终端对齐与发布（2026-11-26）

- [x] 对齐 macOS 0.15.35：协议升至 **v16**（`rapp-client-core`、`rapp-session`、`LinuxSessionPort` 与 `rapp-client-gtk` 完整支持向兼容被控端发送 `stateRules` 并接收 `appState` 推断状态；`rapp-host-linux` 校验并安全忽略收到的规则包）、总览本机列「正在被接入 · N」与「断开」（Linux `--cm --background` 保持隐藏）、以及多文字终端 `Ctrl+Shift+T` / `Ctrl+Shift+W`、「结束终端」、干净退出与 Linux `/proc` 宿主 `<目录> · <程序>` 窗口标题。
- [x] 补充 Linux 回归用例：真实 `rapp-session` 进程的协议 v16 `state_rules`/`appState` 往返测试、`TargetPlatform.linux` 下 `Ctrl+Shift+W` 结束终端与运行程序确认弹窗/防重复测试、以及总览本机列「正在被接入 · N」展示与「断开」测试。
- [x] Flutter 3.50.0 全量 3262 项通过（3 项条件跳过），`flutter analyze` 无 error/warning（145 条既有弃用 info）；Rust 套件（`rapp-term` 284、`rapp-host-linux` 41、`rapp-client-core` 70、`rapp-client-gtk` 8、`rapp-service` 113、`rapp-hub` 45、`rapp-update` 61、`rapp-speech-linux` 4、`rapp-testkit --test term --test update` 52）与 `scripts/test-linux-build.py`、打包产物 `scripts/test-linux-terminal-service.py` 全部通过。
- [x] [Linux v0.15.36](https://github.com/wizlijun/rapp/releases/tag/v0.15.36) 已发布（源码 `5b9ce64e`，`--latest=false`）；两包 41 文件逐字节一致、14 个 ELF 依赖完整、`BUILD-INFO.json`、协议 v16 版本校验与隔离网络命名空间服务/CLI/端口共享测试通过；三个远端附件大小与 SHA256 与本地一致，macOS Latest 保留 `v0.15.35`。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01536-parity.md`。
- [ ] 实机验收：Linux 连接 macOS 0.15.35 验证协议 v16 状态规则推断显示；Linux 本地验证 `Ctrl+Shift+T`/`Ctrl+Shift+W`、宿主终端 `<目录> · <程序>` 标题与总览本机列「正在被接入」。

## 文本终端恢复（规格：docs/superpowers/specs/2026-11-26-rapp-term-restore-design.md，计划：docs/superpowers/plans/2026-11-26-rapp-term-restore.md）

已完成（任务 1–9）：

- [x] 1 shell 钩子（zsh/bash/fish）与 OSC 7502 上报
- [x] 2 快照存盘、命令过滤、清理
- [x] 3 快照的删除规则
- [x] 4 serve `restore` / `forget`、`term_saved`
- [x] 5 `rapp-term run --restore`（沿用旧 key、环境激活、命令预填）
- [x] 6 `rapp term restore` 命令行
- [x] 7 「新建」沿用上一个终端的目录（`from: "last"`）
- [x] 8 GUI 恢复列表与入口
- [x] 9 testkit 端到端测试

实机检查（规格 §7）：

- [ ] 1 开 3 个终端：一个在 venv 里跑 claude，一个在 conda 环境里空着，一个在别的目录跑 `npm run dev`。重启电脑，在 rApp 里恢复：目录、环境（提示符前的 `(venv)`、`(ml)`）、填好的命令都对，没有一个自己跑起来。
- [ ] 2 同上，改在被控 Mac 上敲 `rapp term restore`。
- [ ] 3 敲 `exit` 结束的、在 rApp 里点「结束终端」的，不在恢复列表里。
- [ ] 4 点 Terminal 的红色关闭按钮关掉的，在恢复列表里，勾掉就不恢复。
- [ ] 5 在终端 A（`~/git/x`）里点总览「新建」：新终端在 `~/git/x`；在设备页点「新建 · bash」：bash，在 `~/git/x`。
- [ ] 6 重启 rApp 后什么都不看，直接点「新建」：在最近有输入的那个终端的目录。
- [ ] 7 自己的 `~/.zshrc` 里的提示符（oh-my-zsh、starship 之类）、补全、别名在 rApp 开的终端里和直接开 Terminal 一样。
- [ ] 8 在 rApp 开的终端里再敲 `zsh`、`tmux`：读的是用户自己的配置。
- [ ] 9 `KEY=xxx claude` 跑着时重启，恢复后填的是 `claude --continue`，`saved/` 里搜不到 `xxx`；`claude --api-key sk-abc…` 跑着时重启，恢复后只填 `claude`，`saved/` 里搜不到 `sk-`。
- [ ] 10 恢复后不按回车再重启一次，命令还能填回来。
- [ ] 11 只关窗口（不重启）后，总览按钮仍说「新建」；设备页有「上次没关的 1 个终端」。
- [ ] 12 macOS 自己的「重新登录时重新打开窗口」：重启后 Terminal 会不会把 rapp 的旧标签页重开成普通 shell，和恢复出来的混在一起（规格 §8）。⌘Q 的情形见第 13 项。
- [ ] 13 Terminal.app ⌘Q 实验（会关掉本机所有 Terminal 窗口，先确认没有别的会话在用）：开一个 rapp 文字终端，⌘Q 退出 Terminal 再打开。看标签页回不回来，回来的是同目录的普通 shell 还是重跑 `.command`；再看 rApp 恢复同一个终端后会不会出现两份。结果写进规格 §8。已知 `NSQuitAlwaysKeepsWindows` 没设（系统默认，退出时关闭窗口）。

跟进：

- [ ] `rust/term/src/pty/resume.rs` 改写表的三处问题（终审第 3 条，只影响预填，不会执行）：`claude -p hi` 被改成 `claude -p --continue`（一次性打印，不是交互会话）；表里没有的带值选项（如 `--system-prompt`、`--output-format`）会把 `--continue` 吞成自己的值，或把自己的值当提示词丢掉；子命令也被改写（`claude doctor` → `claude --continue`，`codex exec x` → `codex resume --last`）。做法：claude 的 `-p/--print` 和已知子命令原样不动。
- [ ] 恢复时快照恰好读不出来（极少见）：终端窗口里写了原因，但 rApp / `rapp term restore` 只说「10 秒内没打开」。做法：holder 读不出来时先把原因交回 serve，再退出。
- [ ] 快照存命令时，双引号里的 `\"` 没跳过：`TOKEN="abc\" def" claude` 会存成 `def" claude`，漏出值的一部分。做法：`strip_assignments` 在双引号里也认 `\`。
- [ ] 规格的密钥规则表补上 `docker/podman login -p`（代码已拦）。
- [ ] `rust/term/tests/shell_hook.rs`：`strip_osc` 插进了 `home()` 和它的注释之间，把注释挪回 `home()` 上。

## Linux 0.15.38 新建终端防重开与前台程序标题对齐与发布（2026-11-26）

- [x] 对齐 macOS 0.15.37：`rapp-term serve` 跳过请求方已断开的排队 `open`、`rapp-hub` 禁止重发 `open_term`/`end_term` 并将 `open_term` 超时放宽至 45 秒、GUI 单设备「新建」串行互斥（提示「正在新建终端，请稍候」），以及文字终端标题显示前台程序 `<程序> · <标题>` 且 `CLI` 移至副标题。
- [x] 补充 `TargetPlatform.linux` 回归用例（覆盖总览终端块 `claude · ~/git/rapp · 2` 前台标题、`CLI · …` 副标题与「新建」单并发防重开提示）；Flutter 3.50.0 全量 3266 项通过（3 跳过），`analyze` 无 error/warning；Rust 全套 clippy `-D warnings` 与测试通过。
- [x] [Linux v0.15.38](https://github.com/wizlijun/rapp/releases/tag/v0.15.38) 已发布（源码 `8ac509fe`，`--latest=false`）；两包 41 文件逐字节一致、14 个 ELF 依赖完整、`BUILD-INFO.json` 与隔离网络命名空间服务/CLI/端口共享测试通过；三个远端附件大小与 SHA256 与本地一致，macOS Latest 保留 `v0.15.37`。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01538-parity.md`。

## rapp update / 自动升级（规格：`docs/superpowers/specs/2026-11-26-rapp-cli-update-design.md`，分支 `feat/cli-update`）
- [x] 服务：记最后一次远程活动和 GUI 的远程窗口数；所有安装都先请 GUI 退出（`quit_gui`），装好再打开；自动升级只在 10 分钟没人操作时装
- [x] CLI：`rapp update`、`update check`、`update status`、`update rollback`，`--json`、`--yes`、`--timeout`，退出码按 §5.4
- [x] GUI：看到 `quit_gui` 就退出（主窗口和 `--cm` 窗口），报告远程窗口数，文案「10 分钟没人操作时会自动装好」
- 第一次升级到带这个功能的版本，还要手工点一次「立即升级」；之后才会自动装
- 实机检查（要等一个比它更新的版本发布出来才能做，§5.8）：
  - [ ] 1. 开着几个文本终端，里面跑着 claude，执行 `rapp update`：升级完成，终端里的程序照样跑，窗口照样能用
  - [ ] 2. GUI 开着时执行 `rapp update`：GUI 退出，装好后重新打开，没有弹 ⌘Q 确认
  - [ ] 3. MacBook-M4-Pro 连着在看终端，但两边都 10 分钟不碰：自动装上，M4-Pro 那边断开几秒后自己重连
  - [ ] 4. 本机一直在打字：不自动装（`rapp update status` 不显示原因；日志里 `update_auto_wait` 写着「最近本机有人操作」）
  - [ ] 5. M4-Pro 一直往终端里输入：不自动装
  - [ ] 5a. 本机开着一个看别的设备桌面的远程窗口：不自动装；只开着文本终端标签页：照样自动装，重开后标签页恢复
  - [ ] 6. `rapp update --json`、`rapp update check --json`、`rapp update status --json` 的输出能被 `jq` 解析，退出码符合 §5.4
  - [ ] 7. `rapp update --timeout 1`：退出码 5
  - [ ] 8. 开着「rApp 连接管理」小窗（`--cm`）时执行 `rapp update`：小窗也关掉，升级不会因为它卡住
- 审查留下的两条小问题（没修）：
  - [ ] ps 的 `comm` 分不出 `--cm` 小窗和主窗口：上次服务留下的孤儿 `--cm` 会被当成「主窗口开着」，升级后多开一次主窗口（要改读 `args=`）
  - [ ] 安装中途 panic 会让 `quit_gui` 一直是 true，GUI 一打开就退，直到服务重启（可用 drop guard 清掉）

## 设备系统图标（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-device-os-marks-design.md`，计划 `docs/superpowers/plans/2026-11-26-device-os-marks.md`）

- [x] service 的 `list_apps` 回报 `os`（macos / windows / linux / omarchy）；hub 记进 hosts.json 并转给 GUI；总览每个设备列在状态灯左边画单色系统图标（9 种，含「未知」），悬停显示系统名。分支 `feat/device-os-marks`。
- [ ] 实机检查：① Mac 本机列显示苹果；② 已升级的另一台 Mac / Omarchy / Linux 列显示对的图标；③ 未升级的设备显示「未知」，升级后变对；④ 设备离线后图标还在；⑤ iPad、iPhone 本机列是平板 / 手机外形加苹果；⑥ 三套主题下都看得清；⑦ 悬停显示系统名。

## 会话标注（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-session-labels-design.md`，计划 `docs/superpowers/plans/2026-11-26-rapp-session-labels.md`，分支 `feat/session-labels`）

- [x] 第一期：被控端服务存 `labels.json`（标题 ≤64 字、备注 ≤200 字），新 Op `WatchLabels` / `SetLabel` / `ResetLabel`、`OpenTerm.label_from`；本机 IPC `labels` / `set_label` / `reset_label`；hub 每台在线设备一个标注 watch，推 `labels` 事件，旧设备推 `unsupported`
- [x] GUI：总览、顶栏会话列表、侧栏会话页、「打开应用」菜单都显示标注标题和备注；卡片右键 / 长按「改标题和备注…」「还原」；有标注但没打开的会话排在所属分组末尾（「没有打开 · 打开」或「已停止 · 启动」，后者在家目录新开并搬走标注）；本机列「正在被接入」卡片并进同一张卡片，下面列出「有标注的会话」
- 第二期（等 `feat/term-restore` 合入后做，规则见规格 §7.2）：
  - [ ] 钉住：标注表里的 `term:pty:<key>` 交给 serve，holder 在 shell 退出 /「结束终端」时不删钉住的快照，改记 `ended`
  - [ ] `HostRow.saved` 加 `pinned`、`ended`；`ended` 的不进「恢复上次的终端」，钉住的不参加 30 天 / 50 个清理，`ForgetTerms` 跳过
  - [ ] 「启动」有快照时用 `RestoreTerms{keys:[key]}` 恢复原目录；还原标注时解除钉住，已 `ended` 的快照删掉
- 小项（审查时看到，不急）：
  - [ ] 状态队列那几行（`_trackPrograms`、`termDisplayName`）和「已结束 …」提示还用默认名，没用标注标题
  - [ ] 设备关了终端会话时，有标注的终端仍显示「已停止 · 启动」，点了会失败；应隐藏或说明
- 实机检查：
  - [ ] 1. A 上给一个终端改标题和备注，B、iPad 上同一张卡马上变；B 改回来，A 也变
  - [ ] 2. 退出重开 GUI、重启被控端服务：标注还在
  - [ ] 3. 「还原」后标题回到默认名，提示「已还原，标题回到 …」；没打开的那张卡消失
  - [ ] 4. 有标注的终端里 `exit`：每台客户端都出「已停止 · 启动」，点「启动」在家目录新开，标注跟过去，提示「原来的目录没有记下，已在家目录新开」
  - [ ] 5. 有标注的图形 App 没打开：卡片在设备列末尾写「没有打开 · 打开」，点了打开；不计入顶部计数
  - [ ] 6. 被控端本机列：被接入的卡片显示标注，右键能改；没人接入的有标注会话列在「有标注的会话」下，能改能还原
  - [ ] 7. 连一台没升级的设备：卡片没有标注菜单，其他照常
  - [ ] 8. 设备离线：没打开的标注卡收起；已打开的卡菜单变灰，写「设备离线，连上后再改」
  - [ ] 9. 标题 65 个字、标题里有换行：对话框里红字说明，不关闭；备注里的换行变成空格
  - [ ] 10. 按 App 分组时，改了标题的会话仍在原来那个 App 组里
  - [ ] 11. `service.log` 里只记 `set_label` 这件事，不出现标题、备注和 app

## Linux 0.15.42 统一会话卡片、rapp update 命令与设备系统图标对齐与发布（2026-11-26）

- [x] 对齐 macOS 0.15.39–0.15.41：顶栏、侧栏「会话」页与总览统一 `SessionBlock` / `FavoriteBlock` 卡片；补齐 Linux 启动脚本 `rapp update` 分发与 `rapp-cli` 在 Linux 下的当前版本回报及发布页链接映射（`not_launchd`，退出码 `7`）；核对实机 `/usr/share/omarchy/shell` 识别 `omarchy` 系统图标。
- [x] 补充 `TargetPlatform.linux` 侧栏统一卡片/常用终端回归用例（`gui/test/ui/side_panel_test.dart`）及打包启动器/集成断言（`scripts/test-linux-launcher.py`、`scripts/test-linux-bundle.py`）；Flutter 3.50.0 全量 3282 项通过（4 跳过），Rust 全套 clippy `-D warnings` 与测试通过。
- [x] [Linux v0.15.42](https://github.com/wizlijun/rapp/releases/tag/v0.15.42) 已发布（源码 `018e8d3b`，`--latest=false`）；两包 41 文件逐字节一致、14 个 ELF 依赖完整、`BUILD-INFO.json` 与隔离网络命名空间测试通过；三个远端附件大小与 SHA256 与本地一致，保留 macOS Latest。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01542-parity.md`。

## Linux 0.15.44 会话标注与官方设备系统标志对齐与发布（2026-11-26）

- [x] 对齐 macOS 0.15.43：被控端持久化会话标注（`local/labels.json` `0600`、`watch_labels`/`set_label`/`reset_label` 与 `open_term` `label_from` 原子搬迁）、全卡片统一 `SessionCard` 标题/备注/右键菜单、分组末尾待机与已停止终端一键「启动」恢复，以及总览设备系统标志改用官方图形（含 `omarchy.org` MIT 图形）。
- [x] 补充 `TargetPlatform.linux` 会话标注/Omarchy 标志/`ghostty` 重启回归用例（`gui/test/ui/session_labels_test.dart`）及打包服务本机 `labels` IPC 与日志脱敏校验（`scripts/test-linux-bundle.py`）；Flutter 3.50.0 全量测试与 Rust 全套 clippy `-D warnings` / 测试全部通过。
- [x] [Linux v0.15.44](https://github.com/wizlijun/rapp/releases/tag/v0.15.44) 已发布（源码 `2e2e7513`，`--latest=false`）；两包 41 文件逐字节一致、14 个 ELF 依赖完整、`BUILD-INFO.json` 与隔离网络命名空间测试通过；三个远端附件大小与 SHA256 与本地一致，保留 macOS Latest。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01544-parity.md`。

## 常用语条命令（feat/strip-commands，2026-11-26）实机检查（规格 `docs/superpowers/specs/2026-11-26-rapp-strip-commands-design.md` §13）

- 默认常用语改成 7 条短的（继续 · 按你推荐来 · 进度 · 全做完别问我 · 先写方案别改代码 · 跑下测试 · 提交并推送）；只有新用户和点「恢复默认」的人会看到，老用户的列表不动
- [ ] 1. 文字终端里开 Claude Code：条上前面是 6 个命令按钮；点「新对话」，Claude Code 真的清空并开始新对话
- [ ] 2. 同一个终端退出到 zsh：命令按钮消失，条上只剩常用语，画面高度不变
- [ ] 3. 开 Codex：「新对话」发的是 `/new`；Codex 没有的意图按钮是灰的，点了提示原因
- [ ] 4. 「换模型」：弹出模型列表，用 ↑ ↓ ⏎ 能选中
- [ ] 5. 「搜历史」：Claude Code 和 Codex 里进入 ⌃R 搜索
- [ ] 6. 1 秒内连点两次命令，只发一次；断网冻结时命令按钮也是灰的
- [ ] 7. 命令不进输入历史：↑ 翻不到 `/clear`，历史列表里也没有
- [ ] 8. 管理页：拖动让命令和常用语交叉排序，条上的顺序跟着变；新建一个命令「审查」（Codex `/review`），在 Codex 里能用
- [ ] 9. 改内置命令在某个工具上的写法后能生效；「恢复这一项」和「恢复默认」都能用
- [ ] 10. 老用户升级：原来的常用语还在，6 个命令出现在最前面，只插一次
- [ ] 11. App 会话（远程 iTerm2 里跑 claude）：不出现命令按钮
- [ ] 12. macOS、Linux 的 PC 按键区上同样能用
- [ ] 13. Claude Code 被 `kill -9` 后在同一终端开 vim / ssh：常用语条不显示命令

## 输入法跟着意图走（feat/ime-intent，2026-11-26）实机检查（规格 `docs/superpowers/specs/2026-11-26-rapp-ime-intent-design.md`）

- 终端（终端、iTerm2、Ghostty、Warp）默认不再因字母开写作版；用户自己改过开关的以用户的为准
- [ ] 1. 本机停在 ABC 时开写作版，直接打出中文
- [ ] 2. 按字母开写作版，第一个字母进拼音（`nihao` → 你好）
- [ ] 3. 鼠须管、搜狗下同上；切不过去时第一个字母照现状上屏，不丢字
- [ ] 4. 回到画面后本机是英文；在写作版里自己按 ⌃空格 切成英文后不会被切回中文
- [ ] 5. A 在拼音时直接打 `ls`，得到 `ls`；打 `y` 回答 Claude Code，不弹写作版
- [ ] 6. 点「切回 拼音」后在 A 上直接打中文；打开写作版后恢复自动切英文
- [ ] 7. Linux 被控端：开头几个字不丢（并在 Linux 机器上编译、跑 clippy `host-linux`）
- [ ] 8. iOS「内」模式下开写作版回到「中」
- [ ] 9. Linux 客户端（fcitx5 / ibus）进出写作版能切换
- [ ] 10. 设置开关关掉后回到老行为
- [ ] 11. 重连时光标从旧写作版交给新写作版（冻结舞台重连），本机不出现先英文再中文的来回切换
- [ ] 12. Linux 客户端：光标在写作版里时切到别的应用（Alt-Tab），别的应用的输入法不被改；切回 rApp 只切一次中文
- [ ] 13. 离开写作版后约 200 ms 才切回英文，期间点进另一个写作版不切
- [ ] 14. 密码框（解锁对话框）从写作版拿走光标、再回到画面时，本机输入法是否回到英文（已知可能停在中文）
- [ ] 15. Mac：按字母开写作版时，原生编辑器拿到焦点的顺序是否让第一个字母进中文（focus 事件早于 readyForInput）
- [ ] 16. Linux 客户端：按字母开写作版，第一个字母不被拆开（输入法保持原样）

开发侧遗留：Linux 被控端 `rust/host-linux/src/input_source.rs` 只在 Mac 上写过、没在 Linux 上编译过，需要在 Linux 机器上 `cargo build`、`cargo clippy -p host-linux -- -D warnings`、`cargo test -p host-linux`。另外 `select` 排队等满 300 ms 仍忙时，`server.rs:714` 的 `?` 会结束会话；应改成记一行日志、丢掉这次 select（规格 §3.2 实现偏差），同样要在 Linux 上改和验证。

## 设备负载（规格 `docs/superpowers/specs/2026-11-26-rapp-device-load-design.md`，计划 `docs/superpowers/plans/2026-11-26-rapp-device-load.md`，分支 `feat/device-load`）

- [x] 服务采样 CPU / GPU / 内存 / 磁盘 / 温度 / 电池，算余力和警告；hub 每台在线设备一条 `watch_load`；`rapp load` / `rapp load pick`；总览设备列的余力行和明细；资源警告进「需要你」，带建议动作和「1小时内不再提醒」（2026-12-03 起改为 ✕ 忽略，见下面「需要你」的忽略）。
- 实机检查：
  - [ ] 1. 本机列显示余力
  - [ ] 2. 另一台 Mac 和 Linux 机器的列显示余力
  - [ ] 3. 把一块盘写到剩不到 10% 且不到 20 GB：余力行变橙，「需要你」里有这一行
  - [ ] 4. ~~点「1小时内不再提醒」~~ 点 ✕：这一行进了「已忽略」
  - 5. ~~点「到 <设备> 上新建终端」~~（2026-12-08 去掉，负载行只提醒）
  - [ ] 6. `rapp load`、`rapp load pick --json` 能用
  - [ ] 7. 活动监视器里服务 CPU 一直低于 0.5%，开 1 小时后内存（RSS）涨不到 5 MB
  - [ ] 8. 没升级的旧设备：没有余力行，日志里也没有相关记录
  - [ ] 9. 开着约 20 个终端跑 1 小时：服务的 CPU 和 RSS 仍在预算内（平均 < 0.5% 一个核，RSS 涨不到 5 MB）
  - [ ] 10. macOS 上余力明细的「内存」可用 % 和活动监视器对得上
  - [ ] 11. Linux 采样器跑一遍：CPU / 内存 / 磁盘 / 温度 / 电池的数都合理，读不到的项是「—」
  - [ ] 12. 停掉对端的服务，或者断开中继：那一列的余力在约 20 秒内消失，「需要你」里不留资源行

## rapp-state 状态服务（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-state-design.md`，分支 `feat/rapp-state-p1`）

- [x] P1：`rapp-state` 服务、`rapp-service` 的发件箱（终端程序状态）、附带服务（`local/services.json`）、`Share.kind` 和 `Op::StateSink` 找服务、`rapp state [on|off]`、进 macOS 和 Linux 安装包。release 构建的 `rapp-state` 二进制 1,850,784 字节（约 1.8 MB，本机 Apple 芯片）。规格 §18 第 4 条“hyper 进来以后安装包大多少”：还要打一次包，对比 zip 或 pkg 前后的大小
- [ ] P1 实机检查：
  - [ ] ① 两台真机，一台 `rapp state on`，另一台跑 Claude Code，`curl localhost:<分享号>/v1/queue` 里有 working、blocked、done
  - [ ] ② 停状态服务期间让状态变 3 次，服务恢复后补到
  - [ ] ③ 纯服务器上 `rapp state on`，在 Mac 上 `rapp hosts` 一次后，别的设备的 `rapp state` 都看到它
  - [ ] ④ 没开状态服务的网里，`rapp state` 显示发件箱没在发
- [ ] P1 遗留小问题（总审查记下的，不挡合并）：
  - [x] Linux 机器上跑一遍 `scripts/test-linux-build.py`、`test-linux-bundle.py`（已加 `rapp-state`，macOS 上跑不了）
  - [ ] 状态服务反复起不来时，本机发件箱一直对着本机那个死端口，不会改投别台的状态服务；`rapp state` 还列着“本机的 <端口>”
  - [ ] 开着时改 `local/services.json` 的端口要先 `rapp state off` 再 `on` 才生效（写进配置参考）
  - [ ] 用户手动建的分享备注恰好是“状态服务”时，`off` 会把它当成自己的删掉
  - [ ] 知道有状态服务、又开着终端时，发件箱会让终端 worker 一直活着（设计如此，看耗电/资源）
  - [ ] 服务停时留下的 kind state 分享，若下次以 off 状态启动不会被收回
- [x] P2：app 接入（设置里的“状态服务”块、`/v1/watch`、`/v1/seen`，队列和“需要你”在连上时改从服务来，iOS 经内嵌 hub 的分享找服务）。P2 决定不借 `list_apps` 带出分享表：iPad 自己看得到 hub 的 `ports` 事件里 `kind: state` 的分享，就能找到服务。
  - 纯服务器上开的状态服务，仍要等一台 GUI 设备看过一次它的分享表（`rapp hosts` 或分享页）才传得开（P2 不改这一条）
  - 规格 §18 第 3 条（iOS 前台 SSE 长连接是否稳）见实机检查 6
- [ ] P2 实机检查：
  - [ ] 1. Mac 和 iPad 的队列逐行相同
  - [ ] 2. “需要你”的先后相同
  - [ ] 3. Mac 上看过，iPad 上不再是新的
  - [ ] 4. Mac 的 rApp 退出后终端完成一轮，iPad 看到
  - [ ] 5. 关掉状态服务，两边各用各的队列，只记一行中断
  - [ ] 6. iPad 进后台再回来，没有重复行，重连所需时间记下来（规格 §18 第 3 条）
- [ ] P2 遗留小问题（总审查记下的，不挡合并）：
  - [ ] “新”用设备时钟比服务时钟（`StateSync.fresh`），两台时钟差大时看过的行可能还粗体（规格 §18 第 1 条）
  - [ ] 连到 P1 的旧状态服务时 `/v1/watch` 是 404，只显示“连不上”，没有“版本太旧”的提示
  - [ ] 旧服务的推送不带 `id`/`device` 时补拉一次 `/v1/state`；补拉期间到的推送没缓冲，可能被旧快照盖一下，下一条推送就好
  - [ ] 一次 refresh 后没真正发起连接（落到“没找到”“已关”或接着改配置），那次的宽限会留着，下次真断要晚 2 秒才报
  - [ ] 补拉完成时若上一轮 `/v1/seen` 还在发，等着的“已看过”要等下一次标记或重连才发
  - [ ] 连上之后 hello 刚到 watch 就断（iOS hub 端口重建晚于 refresh，或 Mac 睡醒超过 45 秒空闲）仍会记一行“状态服务连不上”
  - [ ] 设置里手填地址：别处改了 `local/state.json` 的地址，输入框不跟着变；手机上点模式时，失焦会先存一次手填地址（结果对，只是多存一次）
  - [ ] 监视器已连上、但服务的 `state` 回复当时为空时，要等 60 秒才再找
- [x] P3：桌面和代报（`/v1/desk`、“别处开着”那一组、GUI 客户端推断状态代报、远程开启用设备间新请求 `SetService`、设备页“状态服务”开关）。分支 `feat/rapp-state-p3`，计划 `docs/superpowers/plans/2026-11-26-rapp-state-p3.md`
- [ ] P3 实机检查：
  - [ ] 1. Mac 上开 3 个会话，iPad 的会话面板“别处开着”列出这 3 个，卡片写 `<那台设备名> · 在 <Mac> 上开着`，点一个在 iPad 上打开
  - [ ] 2. Mac 上 Claude 桌面端等确认，iPad 的“需要你”里有它，带“（推断）”，点了在 iPad 打开
  - [ ] 3. Mac 和 iPad 都开着同一个 Claude，iPad 关掉后 iPad 的“需要你”里它还在（Mac 报的）
  - [ ] 4. iPad 设备页把另一台设备的“状态服务”打开，那台 `rapp state` 显示开着，再关掉
  - [ ] 5. 对一台 0.15.51 及更早的设备，开关不出现
  - [ ] 6. 杀掉 Mac 上的 rApp 再打开，上次留下的推断行被清掉
- [ ] P3 遗留：
  - [ ] 退出 app 时不发空桌面，别处会留着“在 <它> 上开着”，直到它下次打开或 30 天
  - [ ] 不确定的 `blocked` 不代报（已报过的确定 `blocked` 变不确定时发 `gone` 撤回）
  - [ ] 没有 hub 的 `me`（旧 hub）时，这台 app 自己的桌面可能短暂出现在“别处开着”里
  - [ ] `stateHost` 遇到任何错误、以及状态还没加载时都返回 null，设备页就不显示“已经有一个在 … 上”
  - [ ] app 退出或睡眠后，它推断并代报的「在等你」会一直留在别的设备上，直到这个 app 再打开；要是在那台设备本机已经答过，这条就过时了
- [ ] P4：`rapp emit`（IPC 的 `emit`、命令行、`RAPP_TERM`）。计划还没写
- [ ] 规格 §18 第 1、2、5 条仍没验证：设备时钟差；发件箱对终端 `watch_terms` 的开销和会话从关到开的跟随；Windows 上 `rapp-service` 的现状

## 总览本机列折叠（分支 `feat/overview-fold-local`，2026-11-26，合并 bf06a8a6）

用户：「作为 pad 或 duo 终端，本机是没有 host 服务的……请默认折叠这种没有 host 会话的列。只显示个图标加标题，尽量少的占横向空间。点开后再展开。」范围选「只折没有 host 的本机」。规格 `docs/superpowers/specs/2026-11-26-overview-fold-local-design.md`。

- [x] `overview_test` 新增 6 条；ui 1478 通过；全量只剩 `linux_detach_test` 2 条（worktree 里没编 `rapp-session`，改动前同样失败）；整分支评审 2 项重要已修
- [ ] 1 iPad / Duo：总览「本机」列是约 56 宽的小竖条（系统图标、灯、「本机」），右边的设备列紧挨着
- [ ] 2 点竖条展开成原来的样子；列头右边 ‹ 折回，手指好点
- [ ] 3 展开后进一个 app 再回全景，仍是展开的；重开 rApp 又是折叠的
- [ ] 4 Mac / Linux：本机列和以前一样，没有竖条、没有 ‹
- [ ] 5 VoiceOver 念「展开 本机」「折叠 本机」

## 新建文本终端被授权框卡住（分支 `fix/term-consent`，2026-11-26）

用户：「在新建文本终端时，总会被权限框卡住。应该立即识别出来提醒用户有权限框，跳过去点确认才能继续。否则用户会一直点新建无反应。」原因：被控 Mac 用 AppleScript 驱动「终端」和 System Events，macOS 弹「“rApp”想要控制…」时脚本一直等；10 秒后被掐掉、再等 10 秒才提示，掐掉时授权框可能跟着没了，下次又卡。改成：开窗口前先用 `AEDeterminePermissionToAutomateTarget` 不弹框地问；要问就马上弹框（线程等用户回答），立即回 `ASKING`；GUI 提示「弹出了授权框，点「允许」，点完再新建」，远程设备自动切到它的桌面。

- [x] `consent` 单测 5 条、`overview_test` 新增 3 条（去掉跳转后确实失败）；clippy、cargo 全量（`net_follows_the_relay` 负载偶发，单跑通过）、flutter analyze 通过；flutter 全量只剩 `linux_detach_test` 2 条（main 上同样失败）
- [ ] 1 被控 Mac 上撤掉授权（`tccutil reset AppleEvents`，再重启 rApp 服务），在另一台设备点新建：1 秒内提示「授权框」，并切到那台 Mac 的桌面，能看到授权框
- [ ] 2 点「允许」（可能连着两个：终端、System Events），再点新建：终端正常开成新标签
- [ ] 3 授权框还没点时连点新建：一直是同样的提示，不会堆出多个授权框
- [ ] 4 点「不允许」后再新建：开成一个新窗口（不是标签），不卡
- [ ] 5 在 Mac 本机给本机新建：只提示，不切桌面，授权框就在本机屏幕上
- [ ] 6 「恢复所选」碰到授权框也是同样的提示和切桌面
- [ ] 7 多屏 Mac（用户截图里框在屏幕 2）：画面上正开着它的屏幕 2 时新建，不被切回主屏，提示「不在这块屏上就换一块屏看看」

## 新建文本终端说有授权框，其实没有（分支 `fix/term-consent-entitlement`，2026-11-28）

用户：「在文本终端那里点新建时会报错，说有警告要去点，然后自动切到桌面，但实际上并没有警告。」原因：正式包用 Developer ID 签名、开了 hardened runtime，但所有程序都没有 `com.apple.security.automation.apple-events`。macOS 对 Apple Events 看的是「负责进程」rapp-service（rapp-term 由它启动），缺这条就**不弹框**直接拒：tccd 日志里一直是 `Prompting policy for hardened runtime; ... requires entitlement com.apple.security.automation.apple-events but it is missing for responsible=com.rapp.service, accessing=com.rapp.term`。探针（同样 hardened、无 entitlement、用 disclaim 让它自己当负责进程）实测：不弹框地问 → -1744（会问），真问 → 立刻 -1743、什么都不显示；所以 rapp-term 每次都说「弹出了授权框」。加上 entitlement 的探针真问 → 弹了框（用户点「不允许」，14 秒后回 -1743）。

改法：
- 打包时 rapp-service、rapp-term 签上 `scripts/apple-events.entitlements`；app 的 Info.plist 加 `NSAppleEventsUsageDescription`（授权框上的理由）
- 兜底：`consent::put_up` 等 0.8 秒，macOS 这么快就回了说明没弹框，不再叫用户去点：新建照常跑脚本（失败就开新窗口），「到前面」当作被拒

- [x] `test-package.sh` 新增检查（签名循环那条在旧脚本上确实失败）；`consent` 单测 8 条；rapp-term 全量、clippy 通过
- [ ] 1 装上新包的被控 Mac 上点新建：弹出「“rApp”想要控制“终端”」（理由一行写着开新标签页），点「允许」后新建开成新标签；以后不再问
- [ ] 2 `codesign -d --entitlements - /Applications/rapp.app/Contents/MacOS/rapp-service`（rapp-term 同样）看得到 apple-events
- [ ] 3 rapp-service 有了这条后，rapp-host 打开应用（打开应用菜单、共享窗口时拉起应用）不多出授权框
- [ ] 4 点「不允许」后新建：开成新窗口；「到前面」提示去系统设置打开

## Linux 0.15.45 与 0.15.50 版本跟随对齐与发布（2026-11-26）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），依次将 Linux / Omarchy `x86_64` 产物构建并挂载至已发布的 `v0.15.45` 与 `v0.15.50` GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.45`–`0.15.50`：补齐 `scripts/linux/rapp` 对 `term`、`state`、`load` 三个顶层 CLI 子命令的分发；修复 `rust/term/src/pty/fg.rs` Linux `execve` 测试竞态；补充 `TargetPlatform.linux` 下终端恢复（`term_restore_test.dart`）与常用语条按工具发命令（`phrase_strip_cmds_test.dart`）回归用例；扩充 `scripts/test-linux-launcher.py` 与 `scripts/test-linux-bundle.py` 端到端校验（覆盖 `rapp term restore --list/--forget`、`rapp state on/off` + `rapp-state` 伴随服务、`LinuxSampler` + `rapp load --json` / `rapp load pick --json`）。
- [x] [v0.15.45](https://github.com/wizlijun/rapp/releases/tag/v0.15.45)（源码 `47f5046a`）与 [v0.15.50](https://github.com/wizlijun/rapp/releases/tag/v0.15.50)（源码 `e8b1627d`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致。
- [x] 仓库下载快照已更新（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01545-parity.md`、`docs/superpowers/plans/2026-11-26-linux-01546-parity.md` 与 `docs/superpowers/plans/2026-11-26-linux-01550-parity.md`。

## Linux 0.15.51 版本跟随对齐与发布（2026-11-26）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），将 Linux / Omarchy `x86_64` 产物构建并挂载至已发布的 [v0.15.51](https://github.com/wizlijun/rapp/releases/tag/v0.15.51) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.51`（`feat/rapp-state-p2`）：Linux 桌面端 `main.dart` / `GlobalSections` / `StateSection`（`0600` 权限保存 `local/state.json`）与 `StateSync`（本机或端口映射发现 `rapp-state`、`/v1/watch` SSE 实时流与 `/v1/seen` 多端已读同步、离线回退本机队列）完整生效；补充 `gui/test/pages/state_section_test.dart`（`TargetPlatform.linux` 下 `GlobalSections` 与 `0600` 权限断言）及 `scripts/test-linux-bundle.py`（IPC `state.url` 与 `/v1/watch` SSE `hello` 端到端断言）。
- [x] `v0.15.51`（源码 `87ace3f2`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01551-parity.md`。

## 等候卡片（分支 `feat/wait-card`，2026-11-26）

用户：「在文本终端上按 cmd+T 时，等候时间很长，导致用户以为失效了。请在用户按下快捷键后，到需要权限交互或者打开新的文本终端之间，增加一个等候窗口……设置为全局的功能，类似的这种交互都可以出现。」做法：`Waits`（`gui/lib/ui/waits.dart`）+ 舞台最上层的 `WaitCard`（`gui/lib/ui/wait_card.dart`）。⌘T、总览/常用「新建」、「恢复」、待机「启动」、设备页开 shell 都接上了；⌘T 碰到授权框现在也会切到被控 Mac 的桌面（以前只出一行字）。设计 `docs/superpowers/specs/2026-11-26-rapp-wait-card-design.md`，计划 `docs/superpowers/plans/2026-11-26-rapp-wait-card.md`。

- [x] `waits_test` 7 条、`wait_card_test` 4 条、term_main / overview / main_window 新增 4 条（授权切桌面、点击穿透、挂载都做过"去掉就失败"）；flutter analyze 通过；flutter 全量只剩 `linux_detach_test` 2 条（main 上同样失败）
- [ ] 1 在被控 Mac 的文本终端里按 ⌘T：0.3 秒内舞台中央偏上出现「正在新建终端…」卡片，下面是设备名和「在『…』旁边」，秒数在走；新终端打开时卡片消失
- [ ] 2 连按 3 次 ⌘T：卡片显示「还有 2 个排队」，每开出一个减一
- [ ] 3 被控 Mac 上 `tccutil reset AppleEvents` 后按 ⌘T：卡片变成橙色的授权提示，停 8 秒，并切到那台 Mac 的桌面
- [ ] 4 总览「新建」、「恢复所选」、设备页开 shell（侧栏开着时也看得见卡片）都出卡片
- [ ] 5 卡片出现时照常能在终端里打字、点卡片下面的东西
- [ ] 6 浅色、深色主题和远端画面上都看得清；iPad 窄屏不超出舞台
- [ ] 7 （放大后，`fix/wait-card-big`）卡片宽 360–560、主字 18、转圈 22；授权提示整句三行内显示完，不再出现「…」

## 快捷区第二行：⌘T、单独的 ⌘ 和 ⌃（分支 `feat/bar-cmd`，2026-11-27）

用户：「快捷键盘 more 栏里去掉一个不常用的，增加一个 cmd+T 放在第三个，再插入一个单独的 cmd、单独的 Ctl 键，按下后是按下状态，等用户输入其他字符做组合输入。后面那些 ctrl 的组合键可以都去掉了。」用户定的：去掉 ⌥；第一行的 ⌃ 挪到第二行；终端里 ⌘ + 字母当 rApp 快捷键。设计 `docs/superpowers/specs/2026-11-27-rapp-bar-cmd-design.md`。

- [x] 第一行 `Tab ⇧Tab Esc ⌃C ↑ ↓ ⌫ ⏎ ⋯ ⌄`，第二行 `⌘C ⌘V ⌘T ⌘ ⌃ ← →`（终端、应用一样）；⌘T 键在终端里走舞台的 ⌘T（等候卡片），在应用里发 ⌘T；终端里亮着的 ⌘ + 字母走舞台的 `termCommand`（C 复制、V 粘贴、T 新建、W 结束，其它不发）；收起第二行松开亮着的 ⌃ ⌘。⌃R 等留在常用语条命令里。收起松开、舞台 ⌘ 路径、⌘ 字母三处做过"去掉就失败"；flutter analyze 通过；全量只剩 `linux_detach_test` 2 条（main 上同样失败）
- [ ] 1 iPad / 手机文本终端，点 ⋯：第二行从左到右是 ⌘C ⌘V ⌘T ⌘ ⌃ PgUp PgDn ← ↓ →，没有 ⌥ 和 ⌃O ⌃R ⌃T ⌃B ⌃L；第一行没有 ⌃
- [ ] 2 终端里点 ⌘T：旁边开出新终端，等候卡片照常出现
- [ ] 3 终端里点 ⌘（亮），再在写作版或实体键盘打 t：开新终端，⌘ 熄灭，终端里没有打进 t；打 w：问是否结束（能结束的设备上）；打 x：什么也没发生，⌘ 熄灭
- [ ] 4 终端里点 ⌃（亮），打 r：发出 Ctrl-R（claude 里翻历史），⌃ 熄灭；双击 ⌃ 锁住，连打两个字母都是 Ctrl
- [ ] 5 应用会话（如 Safari）里点 ⌘T：被控 Mac 上开新标签页；点 ⌘ 再打 l：地址栏选中
- [ ] 6 ⌃ 或 ⌘ 亮着时再点 ⋯ 收起第二行：键熄灭，下一个字母照常打字（应用里被控 Mac 不再按着 ⌃/⌘）
- [x] 追加（`feat/bar-pgup`）：第二行末尾 PgUp PgDn；终端普通屏幕翻 rApp 历史（一屏少一行），全屏程序里发给程序，⌃/⌘ 亮着照常发键，应用里发 116/121。快捷区和终端画面两处做过"去掉就失败"；全量只剩 `linux_detach_test` 2 条
- [ ] 7 iPhone Duo / iPad 文本终端（shell 或 claude）里输出很多行后点 PgUp：往上翻一屏，能看到更早的输出，连点继续往上；点 PgDn 翻回去，到底回到最新
- [ ] 8 终端里开 `less` 或 vim：PgUp/PgDn 由程序自己翻页
- [ ] 9 应用会话（如 Safari）里点 PgUp/PgDn：网页上下翻一屏
- [x] 追加（`feat/quick-one`）：去掉快捷区上的 ⌄（只从开关收起）；第一行 `Tab ⇧Tab Esc ⌃C ⌫ ⏎ ↑ ⋯`，第二行 `⌘C ⌘V ⌘T ⌘ ⌃ PgUp PgDn ← ↓ →`，↓ 对齐在 ↑ 下、→ 在 ⋯ 下；去掉方向键上滑和 Home/End。flutter analyze 通过；全量只剩 `linux_detach_test`（新 worktree 没有 `rapp-session`，main 上同样失败）
- [ ] 10 iPhone Duo / iPad 上打开快捷区：快捷区上没有 ⌄；收起只能点语音、输入旁边的开关，点它再打开（13 改过：输入框里不再有开关）
- [ ] 11 点 ⋯：↓ 正好在 ↑ 下面，→ 在 ⋯ 下面，← 在 ↓ 左边；竖屏、横屏、iPad 都对齐
- [ ] 12 方向键上没有角标；往上滑 ↑ 只发 ↑；按住 ← 连发
- [x] 追加（`feat/quick-stay`）：快捷区开关不进输入框，文本区展开时也留在语音、收起旁边（iOS 按钮列、桌面右下角）；输入框里只剩 ＋ 和发送；按钮列高度展开收起同一套算法。flutter analyze 通过；全量只剩 `linux_detach_test` 2 条（没有 `rapp-session`）
- [ ] 13 iPhone Duo / iPad 点输入打开文本区：输入框里只有 ＋、文字、发送；从下往上是语音、收起、快捷区开关；点它快捷区收起、再点打开，文本区一直开着、草稿不丢
- [ ] 14 iPhone 横屏打开文本区和快捷区：按钮列放不下时排成一行，不压在快捷区上；整理卡片在按钮列上方
- [ ] 15 Mac 打开文本区：右下角是 快捷区开关 · 收起（语音在最右）；用鼠标点开关，输入框里的光标、选中和拼音都不丢

## Linux 0.15.55 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），将 Linux / Omarchy `x86_64` 产物构建并挂载至已发布的 [v0.15.55](https://github.com/wizlijun/rapp/releases/tag/v0.15.55) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.52`–`0.15.55`（含 Linux `0.15.54` `fix/linux-terminal-paste`）：放大版非阻塞 `WaitCard` 舞台等候卡片（`Ctrl+Shift+T` 排队计数与远端 Mac 授权自动切桌面）、`rapp-host-linux` 终端窗口 `Ctrl+Shift+V` 中文粘贴与 Wayland 选区往返同步、以及 `rapp-state` 第 3 步（`PUT /v1/desk/<fp>` 会话面板「别处开着」一键接力、`StateOut` 应用状态规则代报与「需要你」`推断` 标记、`Op::SetService` 节点间控制及设备页 `StateServiceRow` 开关）；补充 `scripts/test-linux-bundle.py`、`gui/test/term/term_main_test.dart`、`gui/test/ui/state_service_row_test.dart` 与 `gui/test/ui/wait_card_test.dart` Linux 侧回归校验。
- [x] `v0.15.55`（源码 `1038f30b`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-26-linux-01555-parity.md`。

## Windows 版：现在在 Windows 上关着的测试

计划 A Task 7 规则 2：这些测试在 Windows 上挂了 `#[cfg(unix)]`，macOS / Linux 照常跑。到了写着的那一段，打开它，或者写出 Windows 的版本。

- [ ] `rust/term/tests/cli.rs`、`pty.rs`、`serve.rs`、`shell_hook.rs`（整个文件）—— E 段做完时打开
- [ ] `rust/term/src/pty/fg.rs::tests::status_roundtrips_without_new_fields` —— E 段做完时打开
- [ ] `rust/term/src/pty/view.rs::tests::viewers_are_counted` —— E 段做完时打开
- [ ] `rust/term/src/pty/shell.rs::tests::install_rewrites_on_version_change`、`zsh_launch_sets_zdotdir_and_keeps_old`、`zsh_launch_without_old_zdotdir_sets_no_rapp_zdotdir`、`bash_launch_drops_login_flag`、`fish_launch_quotes_path` —— E 段做完时打开
- [ ] `rust/update/src/apply.rs::tests::exdev_copy_with_failed_delete_keeps_bundle_whole` —— G 段做完时打开（Windows 上只读目录挡不住删里面的文件，要换个挡法）
- [ ] `services/state/src/disk.rs::tests::files_are_private`、`loose_modes_are_made_private` —— rapp-state 在 Windows 上自己设私有时打开（现在靠继承 `<数据根>\local` 的访问列表；哪一段做还没定，最晚 G 段打包 rapp-state 之前）
- [ ] `rust/service/src/load/disks.rs::tests::hung_disk_is_unreadable_and_others_still_come` —— 不跟某一段走：要两块文件系统，等有两块盘的 Windows 测试机再写 Windows 版
- [ ] `rust/service/src/load/disks.rs::tests::a_symlink_across_file_systems_is_the_target`、`a_symlink_does_not_change_the_mount` —— 不跟某一段走：Windows 上建符号链接要管理员或开发者模式；要测就改用目录联接（junction）
- [ ] `rust/conn/tests/relay.rs::rotate_key_closes_every_device_with_code_4`、`requests_after_a_key_change_say_key_changed`、`an_open_relayed_stream_says_key_changed_after_a_rotate` —— 不跟某一段走：中继的管理接口只在 unix 上有（这三个靠 `rapp_relay::admin::issue_key` 换钥匙；中继本身不在 Windows 上跑，Windows 上的 `admin` 只有同名的空壳）
- [ ] `rust/testkit/tests/key_change.rs::service_stops_and_says_key_changed_after_rotate`、`a_new_key_reconnects_with_the_same_id`、`a_wrong_new_key_says_bad_key`、`hub_presence_says_key_changed_and_stops_dialing`、`hub_reports_key_changed`（连同只给它们用的 `rotate`、`audit_events`、`hex`）—— 不跟某一段走：中继的管理接口只在 unix 上有（同上）。要在 Windows 上测换钥匙，得先给测试一个不经管理接口换钥匙的办法
- [ ] `gui/test/data_relocate_test.dart::copy: missing or empty folder; keeps modes and .git; old root untouched`、`dot-dot paths are resolved before comparing` 与 `gui/test/data_section_test.dart::relocate a change restarts the service, moves the hub and the state` —— C 段做完时打开（规格 §10.6：`data_relocate.dart` 的 `cp -Rp` 换成不依赖外部命令的复制）
- [ ] `gui/test/embed/linux_session_port_test.dart` 里用 `cat` 假进程的 10 条测试、`gui/test/embed/session_worker_test.dart`（整个文件）—— C 段做完时打开（接上 Windows 会话端口和 `SessionWorker` 时把测试假进程改成跨平台写法）
- [ ] `gui/test/embed/linux_speech_test.dart::LinuxSpeechChannel python3 subprocess fixtures` —— H 段做完时打开（接上 Windows 语音 `rapp-speech.exe` 时打开）

## Windows 版 A 段（地基）（计划 `docs/superpowers/plans/2026-11-26-rapp-windows-a-foundation.md`，分支 `feat/windows-foundation`）

现状（2026-11-27）：**在 Mac 上过了门禁**，测的是分支 `feat/windows-foundation` 的提交 `0b5bd91f`（合并 `main` 4b8c337d 之后）。草稿代码不用改就编过了：`cargo test --workspace --no-fail-fast` 1716 个过；`rapp-ports` 有一个用固定端口的测试 `every_map_stays_when_the_device_list_cannot_be_read` 在负载下挂了一次，单独重跑 5 次都过，这个 crate 分支没改。clippy `-D warnings` 干净；`swift test` 563 个过、0 个失败；`flutter analyze` 没问题；`flutter test` 3623 个过，`linux_detach_test.dart` 的 2 个失败是因为新 worktree 里没有 `rust/target/release/rapp-session`，补上这个文件后重跑也过了，跟分支无关。iOS：`rapp-hub-ffi` 对 `aarch64-apple-ios`（release）和 `aarch64-apple-ios-sim` 的 `cargo check` 都过。**Windows 门禁还没跑**，Linux 也没编：Mac 上交叉编译缺 C 头文件，`ring` 编不过。草稿笔记在 `docs/superpowers/plans/notes/2026-11-26-windows-a-draft-notes.md`，验证的人先看它的第 6、7 节。

- **接线已合进本机 `main`（2026-11-27）。** 用户定的：Mac 门禁绿了就合，不等 Windows 门禁。对已有 crate 的改动（约 55 个文件）、`rust/host-windows/` 和 `rust/svc-windows/` 进成员表，都在 `main` 里了。这次合并改的是共用代码，算 macOS 的改动。
- **Windows 那一支没验过。** `cfg(windows)` 里的代码在 Mac 上编不到，`scripts\check-windows.ps1` 一次都没跑过；`CLAUDE.md` 说这类代码要先过 Windows 门禁再合并，这一次是用户知情后放行的例外。Windows 机器装好后的第一件事就是在 `main` 上跑它，红了在 Windows 上修，按 `CLAUDE.md` 的 Windows 集成 session 推回来。
- **Linux 那一支已编译验证通过（`0.15.58`，`9083e22d`）。** 全工作区 19 个 crate 在 Linux x86_64 下通过 `cargo clippy --workspace --all-targets -- -D warnings`（顺手清理 `rapp-client-gtk` `as_chunks_mut` 告警）、单测与 `testkit` 集成测试。
- A 段做完后，一台 Windows 机器能：编出全部 Rust crate（`rapp-relay`、`rapp-host-linux`、`rapp-client-gtk`、`rapp-hub-ffi` 除外）、跑过测试和 clippy（`scripts\check-windows.ps1`）、编出 Flutter 界面、用 `scripts\stage-windows.ps1` 摆出开发用的版本目录、从 `bin\rapp.exe` 启动界面、当控制端连别的设备。
- 还不能：当被控端（没有 `rapp-host`，D 段）、开文本终端（E 段）、自己升级（G 段）、有监督程序和系统服务（`rapp-svc`，C 段）、语音（H 段）、安装包（G 段）。
- **给 Linux session 的发现**（规格 §6.1、§19.3 第 14 条）：`rust/service/src/workers.rs` 的 `permissions()` 没有把 `applications` 留下，`capabilities()` 读到的永远是“没有”，所以 Linux 被控端一直对外报不能开单个 app，控制端不显示它的 app 入口（`gui/lib/ui/device_apps.dart:16` 等四处）。有意还是漏了，由 Linux 的 session 判断；Windows 这次没有改它。（已由 Linux session 在 `9083e22d` 确认是 `0.15.9` 遗漏，并在 `#[cfg(target_os = "linux")]` 下补齐透传与单测。）
- **要在实机上看的**（2026-11-27 在 `W11-L` 实测复核）：
  - [x] 1. 含中文与空格的数据根路径（`C:\...\张 三_...\rapp`）及迁到 `D:` 盘（`D:\...\张 三_...\rapp`）下：`<数据根>\local` 与其中文件经 `icacls` 核实继承已断开，访问权限只有当前用户、`NT AUTHORITY\SYSTEM`、`BUILTIN\Administrators`（注：`W11-L` 系统登录账户名为 `newuser`，通过 `RAPP_HOME` 测含中文空格路径；真中文系统账户名可后续顺手再看一眼）。
  - [x] 2. `cmd`（UTF-8 页）、Windows PowerShell 5.1、PowerShell 里 `rapp --help` 的中文均正常无乱码。
  - [x] 3. 从没有窗口的上级启动 `rapp-service` 并多次连 IPC `status`：`MainWindowHandle=0`，全程没有黑窗口闪过。
  - [x] 4. `rapp-service --supervised`：上级关掉它的标准输入后 52 ms 退出、退出码 0；上级被强行结束（`Stop-Process -Force`）后 24 ms 退出、退出码 0；不带 `--supervised` 时关掉标准输入仍保持运行。
  - [ ] 5. 同一个登录会话里启动第二个 `rapp-service`：已在 `W11-L` 核实 49 ms 退出（退出码 0，`already running for this user`），第一个不受影响；远程桌面另一会话独立运行待测 `S2` 时一并核实。
  - [ ] 6. Server 2022 云主机（没有显卡）上 `scripts\check-windows.ps1 -Build` 也是绿的（暂无 `S22-C` 机器）。
- Windows 上暂时关着的测试单列在上面的「Windows 版：现在在 Windows 上关着的测试」。

## Windows B 段（主机核心）（计划 `docs/superpowers/plans/2026-11-26-rapp-windows-b-host-core.md`，分支 `feat/windows-host-core`，2026-11-27）

现状（2026-11-27）：在 Mac 上编过、测过，**接线已合进本机 `main`**（用户定的：Mac 门禁绿了就合）。**没在 Windows 上跑过。**

- `main` 已合进分支（含 A 段接线 `5e39bb91`），成员表里 host-core、host-windows、svc-windows 都在。合并后的树上 Mac 门禁全绿：`cargo test --workspace`、clippy `-D warnings`、`swift test`、`flutter analyze`、`flutter test`（`linux_detach_test` 要先 `cargo build --release -p rapp-client-core --bin rapp-session`）。
- **Linux x86_64 门禁已编译验证通过（`0.15.59`，`a1b9135c`）。** 全工作区 20 个 crate（含 `rapp-host-core` 及 `libz-sys` `stock-zlib`）通过 `cargo clippy --workspace --locked --all-targets -- -D warnings`，`rapp-host-core` 全部单测与 Swift 样本逐字节对拍，以及 `rapp-testkit` `host_service`（2 个）和 `host_session`（71 个）全部通过。
- Swift 样本（`30cdd17a`）全部对上，deflate 和 Swift 逐字节相同（`libz-sys` 原版 zlib，加了 `stock-zlib`）；会话测试 71 个、服务对接 2 个都过。修的地方和逐条原因见 `rust/host-core/PORTING.md` 和分支的提交记录；样本和生成器一个没改。
- 交接文档 3.2 节剩下的四条：窗口移不动和保持唤醒失败的两行日志已照 Swift 补上（平台接口 `move_to` 返回 bool、`stay_awake` 返回 `Option<String>`，计划同一提交改了）；焦点日志里的控件角色、规则看到的语言、焦点区测试的 8 点误差三条认下，写进 `PORTING.md` 第 4 部分。
- 接下来：Windows 机器装好后在 `main` 上跑 `scripts\check-windows.ps1`（A、B 两段的接线都在 `main` 里了，不用再到分支上做）。`host-core` 是共用代码，这次合并算 macOS 的改动；macOS 的被控端还是 Swift 的 `rapp-host`，安装包里不带 `host-core`，行为不变。
- [ ] 计划 B 任务 19 步骤 4：用真的 Mac 控制端连 `fake-host-core` 走一遍。只能用户手工做，还没做。
- [ ] 分块样本的缺口：把 `tile` 的 `MAX_CANDIDATES` 改成 1 或 2，样本测试照样过，样本里没有一帧用到一个以上滚动候选的例子。要补得给 Swift 生成器加例子再重新生成，由用户定补不补。
- `wintable::STACK_STEP` 在 Rust 里没人用（Swift 那边是控制端发消息时用的），删不删都行，D 段顺手定。

验证顺序见 `docs/superpowers/plans/notes/2026-11-26-windows-b3-draft-notes.md` §6。下面几项假平台演不出来，要等 D 段有了真的 Windows 平台再到实机上看。交接内容见 `rust/host-core/PORTING.md` 第 5 部分「B 段交接」。

- [ ] 1 真的 Windows 截屏在五种模式（gray4、color8、color16、duogray、duocolor）下画面都对：颜色和灰阶不错位，块边界上没有错行
- [ ] 2 滚动复用：在一个真会滚的程序里（浏览器、长文档）滚轮滚动，画面跟着平滑走，没有撕裂的行。日志里看得出滚动复用确实生效了，不是每帧整张重发
- [ ] 3 在一个真的程序里打字（中英文都打，每段超过 20 个字），字都到了，没丢也没重复
- [ ] 4 从 Mac 粘贴文件到 Windows：文件落在 NTFS 的下载目录里。名字是保留名（如 `CON.txt`、`aux`）时改名为 `_CON.txt` 这类，同名再来时编号为 `_CON (2).txt`；SHA-256 和原文件一致
- [ ] 5 锁屏后经系统服务解锁：B 端输入密码，A 真的解开；密码错时 A 保持锁着，B 端还显示「已锁」；日志里没有密码

## Linux 0.15.56 与 0.15.58 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），将 Linux / Omarchy `x86_64` 产物依次构建并挂载至已发布的 [v0.15.56](https://github.com/wizlijun/rapp/releases/tag/v0.15.56) 与 [v0.15.58](https://github.com/wizlijun/rapp/releases/tag/v0.15.58) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.56`–`0.15.58`（`feat/bar-cmd`、`feat/windows-foundation`、`feat/bar-pgup`、`feat/quick-one`）并修复 Linux 被控端 `applications` 能力透传：快捷区精简重排为第一行 `Tab ⇧Tab Esc ⌃C ⌫ ⏎ ↑ ⋯`（移除 `⌄`）、第二行 `⌘C ⌘V ⌘T ⌘ ⌃ PgUp PgDn ← ↓ →`（倒 T 方向键对齐、终端 `PgUp`/`PgDn` 回滚翻页、粘滞 `⌘`+字母 rApp 快捷键及收起松开 `⌃`/`⌘`）；在 Linux 上完成 Windows A 段接线后的全工作区 19 个 crate `clippy -- -D warnings` 与测试验证；在 `rust/service/src/workers.rs` 以 `#[cfg(target_os = "linux")]` 修复 `permissions()` 漏拷 `applications` 的遗漏。
- [x] `v0.15.58`（源码 `9083e22d`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01556-parity.md` 与 `docs/superpowers/plans/2026-11-27-linux-01558-parity.md`。

## Linux 0.15.59 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.59](https://github.com/wizlijun/rapp/releases/tag/v0.15.59) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.59`（`feat/quick-stay`）并完成 Windows B 段 `rapp-host-core` 在 Linux x86_64 上的全量验证：快捷区开关在桌面端输入面板展开与收起时均固定在右下角按钮列（`[快捷区开关] [输入/收起] [语音]`）且鼠标点击不丢失焦点、选区与 Fcitx5/IBus 未上屏预编辑；补充 `gui/test/embed/input_dock_test.dart` Linux 桌面带语音常驻对齐测试；全工作区 20 个 crate（含 `rapp-host-core`、`libz-sys` `stock-zlib`、Swift 样本对拍及 `host_session` 71 项集成测试）与 3,648 项 Flutter 测试在 Linux 上全部通过。
- [x] `v0.15.59`（源码 `a1b9135c`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01559-parity.md`。

## 设备之间的数据全部经中心服务同步，不再用 git（规格 `docs/superpowers/specs/2026-12-02-rapp-center-sync-design.md`，分支 `feat/center-sync`，2026-12-02）

- [x] 常用语交不上去：请求体按 Latin-1 编码，中文就失败（`1dee5f9e`，已发）
- [x] app：布局、项目和常用、我的 app 配置、状态规则（带历史版本）、钉住的文字、输入历史经中心服务同步；同步日志；设置里「同步」一节、清理页、多开中心服务提醒
- [x] 中心服务：prefs 放开名字（`open`）、`inputs`/`pins`/`rules` 内置能力、`health.size`、去掉 usage 90 天过期
- [x] 去掉 git：rapp-service 不再提交、推拉；README、设置页「版本」、钉住提示
- 实机检查（两台 Mac + iPhone，同一个中心服务）：
  - [ ] 1 一台改常用语，另一台和 iPhone 马上换成新的；中心服务上 `rapp center prefs` 看得到 `phrases`
  - [ ] 2 两台各建一个同名项目（各加不同成员）→ 升级后第一次接上，只剩一个项目，成员是两台的并集；旧的输入历史还归在这个项目下
  - [ ] 3 两台同时改两个不同的布局，都留下；一台删一个布局，另一台也没了
  - [ ] 4 一台改「我的 app 配置」，另一台生效
  - [ ] 5 一台改一个状态规则文件，另一台 30 秒内换成新的；「同步 › 状态规则的历史版本」里看得到旧版，「恢复这一版」后各台都换回去
  - [ ] 6 Mac 上钉住一段文字，iPhone 剪贴板里出现；取消固定后各台都没了
  - [ ] 7 iPhone 上看得到 Mac 上发过的话（输入历史）；断网写的话连上后补交
  - [ ] 8 「同步 › 清理…」删掉某个月以前的输入历史，各台都没了
  - [ ] 9 网里开两个中心服务，「同步」里出现提醒，「关掉它」后只剩一个
  - [ ] 10 `~/Library/Logs/rapp/sync.log` 里每次交上去都有状态码，没有任何内容
  - [ ] 11 新装的数据目录里没有 `.git`；老的 `.git` 原样在
- [x] Windows 集成 session：去掉 git 时删了 `rust/service/src/data.rs` 里 git 模块内的两处 `cfg(windows)`（`core.autocrlf` 和它的测试），没有别的代码引用；`rapp center prefs` 在 Windows 上走 `cfg(not(unix))` 显示 UTC。已补 `rust/service/src/lib.rs` 非 macOS `unused_mut` 修复，Windows 全量 `cargo clippy --workspace --all-targets -- -D warnings`、`rapp-center`/`rapp-cli`/`rapp-net`/`rapp-service`/`rapp-testkit` 与 Flutter `analyze` + 同步单测均已通过
- 已知与本分支无关、在分支起点就失败的：`rapp-svc-windows` 两个测试（Mac 上）、`rapp-testkit --test reply_term`；`rapp-hub-ffi` 在全量并行时偶发（单独跑 10/10 过）
- 没做：常用标题 `titles`（等常用标题实现）

## 中心服务 G1（规格 `docs/superpowers/specs/2026-11-27-rapp-center-design.md`，计划 `docs/superpowers/plans/2026-11-27-rapp-center-g1.md`，分支 `feat/center-g1`，2026-11-27）

- **G3（`prefs`）不要另做**：2026-11-27 用户定，`prefs` 由快捷区第一行的第二期来做（分支 `feat/quick-row`，规格 `2026-11-27-rapp-quick-row-design.md` §10.2），同步五样：常用语、按键动作、键盘布局、星标、使用次数。合并规则以那份规格为准。中心服务规格 §8 已在那条分支上标成历史。

- 状态服务改名为中心服务 `rapp-center`（源码 `services/center/`），改动如下：
  - 新加一个入口，内置能力放在它后面。现在只有一块 `state`，旧路径不变。
  - 新加 `GET /v1/routes`，health 升到 v2；状态接口另有一份 `/state/v1/…` 前缀的路径可用。
  - 命令改成 `rapp center on|off`，原来的 `rapp state` 照样能用。界面上的名字改成「中心服务」。
  - `services.json` 的键改成 `center`，旧键 `state` 照样认，下次写入时换成新键。数据目录从 `local/state/` 自动搬到 `local/center/`。
- 对外的名字一个没变：health 的 `name:"rapp-state"`、Host `rapp-state`、IPC `{"cmd":"state"}`、分享的 `kind:"state"` 都和原来一样，所以新旧版本的 app 和发件箱可以混用。
- 实机检查：
  - [ ] ① 从 0.15.x 升级后，中心服务仍是开着的，队列里的东西还在（`local/state/` 已变成 `local/center/`）
  - [ ] ② `rapp center` 和 `rapp state` 输出一样
  - [ ] ③ 设置里显示的名字是「中心服务」
  - [ ] ④ 另一台装旧版 app 的设备连这台，状态照常显示
  - [ ] ⑤ 回滚到旧版后，中心服务是关的，队列是空的（已知后果：旧版只认 `services.json` 的 `state` 键和 `local/state/`。升级后改过开关的话，键已经换成 `center`，旧版就当它是关的；数据目录已经搬走，旧版只能从空队列开始。这些是 7 天内的临时数据，规格接受这个后果）
- [x] 补漏（`fix/ios-center-section`，2026-11-27）：iPad / Duo 的本机页没有「中心服务」这一栏（P2 的计划要放，当时只加在了桌面版），看不出连没连上。现在本机页里有，和桌面一样：自动 / 关 / 手填地址，下面写 已连上 / 没找到中心服务 / 连不上
  - [ ] ⑥ Duo 上打开设备 → 本机：有「中心服务」，选着「自动」；Mac 上开着中心服务时写「已连上 http://localhost:<分享号>」，Mac 上关掉后一会儿变成「没找到中心服务」

## Linux 0.15.60 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.60](https://github.com/wizlijun/rapp/releases/tag/v0.15.60) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.60`（`feat/center-g1` 中心服务 G1：`rapp-state` 改名 `rapp-center`）并修复两处 Linux 遗漏：在 `scripts/linux/rapp` 补齐 `rapp center [on|off]` 子命令转发至 `rapp-cli`（此前漏写会落入 `rapp-gui`；同步扩充 `scripts/test-linux-launcher.py`），并更新 `scripts/test-linux-bundle.py` 在隔离命名空间中端到端验证 `rapp center` 与 `rapp state` 输出一致、「中心服务」文案、`local/services.json` `center` 键、`local/center/` 目录、`GET /v1/health` v2、`GET /v1/routes` 及 `/state/v1/…` 前缀别名；全工作区 20 个 crate 与 3,649 项 Flutter 测试全部通过。
- [x] `v0.15.60`（源码 `1f3c0d64`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01560-parity.md`。

## 总览本机列：连上的服务（feat/overview-local-services）

规格 `docs/superpowers/specs/2026-11-27-rapp-overview-local-services-design.md`，计划 `docs/superpowers/plans/2026-11-27-rapp-overview-local-services.md`（2026-11-27）。

- [x] 本机列展开时，在会话和「正在被接入」下面、版本号上面多一组「连上的服务」：中心服务（在哪台设备 · 端口）和 LLM 网关（地址或探测失败的那句话），各带一盏灯；只看不点
- [x] PC 上没人接入时本机列也折成 56px 竖条；有人接入自己展开，全部断开再折；手动开或折以后这次运行里不再自动改
- 实机检查：
  - [ ] ① PC 上没人接入，启动后本机是竖条
  - [ ] ② 另一台设备接入，本机自己展开；断开后折回去
  - [ ] ③ 手动折起或点开以后，接入有没有都不再自己变，重启 app 后恢复自动
  - [ ] ④ 本机展开时，中心服务是绿灯，写「<设备> · :<端口>」；`rapp center off` 之后变成「没找到」或「已关」
  - [ ] ⑤ LLM 网关是绿灯，写地址；把 key 改错，一分钟内变成红灯「key 不对」
  - [ ] ⑥ Duo / iPad 上点开本机，两行都看得到
- [x] 补两处（`fix/center-host-reask`，2026-11-27）：中心服务断开重连时重新查它在哪台设备（地址不变也查，断开前没回来的答复丢掉）；一行写不下时折行显示全，不再被截断
  - [ ] ⑦ 中心服务从 A 挪到 B 但分享号不变，断开重连后本机列写的是 B 的名字
  - [x] ⑧ 把窗口缩窄或让 LLM 探测失败（长原因），右边的字折成多行，能读全，灯还在第一行（2026-11-27 用户在 Duo 上确认）

## 快捷区第一行（计划 `docs/superpowers/plans/2026-11-27-rapp-quick-row.md`，分支 `feat/quick-row`）

中心服务要升到带 `prefs` 的版本（`/v1/routes` 里有它）；旧服务不同步、不报错，设置页只显示「只存在本机」。实机检查：

- [x] ~~1. 新装：第一行是今天的常用语和命令，后面接按键动作，末尾两个菜单。~~ 作废：按键动作已去掉，见下面「命令▾ / 常用语▾」1。
- [x] ~~2. 老用户升级：「搜历史」从常用语菜单移到按键菜单。~~ 作废：搜历史回到命令，见下面 2。
- [ ] 3. 在菜单里打星：第一行立刻只剩打星的，按打星先后。
- [ ] 4. 取消所有星：回到按次数排；连用几次「跑下测试」后重开快捷区，它排到前面；用着的时候不跳。
- [x] ~~5. 按键动作在各处发对了键。~~ 作废：按键动作已去掉。
- [x] ~~6. 新增按键动作「⌃⌥X」。~~ 作废：按键动作已去掉。
- [ ] 7. 布局（全局设置 → 键盘布局）：把 PgUp 拖到第 1 行、删掉 ⌘T；快捷键盘跟着变；倒 T 还在。
- [ ] 8. 键盘布局的「恢复默认」恢复布局。
- [ ] 9. （P2）Mac 改布局，iPad 几秒后一样；iPad 断网改常用语，连上后 Mac 看到。
- [ ] 10. （P2）没有中心服务：设置页显示「只存在本机」，其余一切照常。
- [ ] 11. （P2）两台都各自改过常用语再第一次接上同一个服务：两边的常用语都在，谁也没丢。
- [ ] 12. 输入块的抓手是整条顶边：在顶边最左、最右按住都能拖，双击回到底部居中；横线比原来长（块宽的三分之一，48–160）。

### 命令▾ / 常用语▾（分支 `feat/cmd-menu`，设计 `docs/superpowers/specs/2026-11-27-rapp-cmd-menu-design.md`）

用户纠正（2026-11-27）：第一行的两个菜单是把常用语里的**命令**（/new /compact 那些）分出来，不是另做按键动作。按键动作、它的编辑页和布局里的 `k:` 格子整套去掉；搜历史回到命令（`p:search`）；键盘布局在全局设置里单独一行。flutter analyze 通过；全量只剩 `linux_detach_test` 2 条（worktree 没有 `rapp-session`）。实机检查：

- [ ] 1. 第一行末尾是「命令▾」「常用语▾」，没有「按键▾」；命令▾ 里只有命令（含搜历史），常用语▾ 里只有常用语；各自最后一项「设置…」进对应的页。
- [ ] 2. 从 0.15.63/64 升级：给按键菜单里「搜历史」打过的星、用过的次数，都跟到命令「搜历史」上；布局里加过的按键动作格子不再画，其余键照旧。
- [ ] 3. 不在 Claude Code / Codex 里（普通 shell）：命令▾ 里的命令是灰的，点了提示原因；常用语照常能发。
- [ ] 4. 全局设置有三行：常用语（N 条，只数常用语）、命令（N 个）、键盘布局；三页都能打开。
- [ ] 5. 命令页：拖动排序、左滑删除、＋ 新增命令、恢复默认，都只动命令，常用语的顺序不变；常用语页反过来也一样。
- [ ] 6. （P2）一台改了命令顺序，另一台几秒后一样；旧版本（0.15.63/64）同步来的 `keys` 文档不会让新版本出错。

### 快捷区键面字形（分支 `feat/key-glyphs`）

键面原来用等宽字体（SF Mono / Menlo），⏎ ⌫ ↑ 又小又细。现在每个平台用自己的界面字体：苹果 SF Pro（`CupertinoSystemText`，缺字退 Apple Symbols），Windows Segoe UI → Segoe UI Symbol，Android Roboto → Noto Sans Symbols，Linux 系统 sans → DejaVu Sans / Noto。单符号键 19 号、文字键 14 号，都 w500；字太宽就缩小，不再出省略号。键盘布局页同样生效。flutter analyze 通过；全量只剩 `linux_detach_test` 2 条。实机检查：

- [ ] 1. Mac：⌫ ⏎ ↑↓←→ ⌘ ⌃ ⌥ 和苹果键盘上印的一样粗、一样大；Tab Esc PgUp 是 SF Pro，不是等宽字。
- [ ] 2. iPad / Duo：同上，竖屏窄键上 PgUp、⇧Tab 整个显示（缩小），没有「…」。
- [ ] 3. 全局设置 → 键盘布局：编辑页里的键面和快捷区一样。
- [ ] 4. Linux：⌫ ⏎ 方向键不是方框（缺字体就装 `fonts-dejavu` 或 Noto）。
- [ ] 5. Windows / Android（以后）：⌫ ⏎ 方向键能显示，不是方框。

### 回车、方向键改画图标；常用语按钮至少三字宽；⌃ 写成 Ctrl（分支 `feat/key-icons`）

⏎ 和 ↑↓←→ 不再用字体符号，改成自己画的粗线箭头（24×24 格、线宽 2.8、显示 23px，圆头圆角，`lib/embed/key_glyph.dart`），各平台一样；读屏仍读原符号。常用语条里每个按钮（命令、常用语、两个菜单）最窄是「三个字 + 内边距 + 边框」，按当前字体实测，两个字的「用量」和三个字的「搜历史」一样宽。单独的控制键键面从 ⌃ 改成 Ctrl；⌃C、⌃R 这些组合键保持原样（用户选的）。flutter analyze 通过；全量只剩 `linux_detach_test` 2 条。实机检查：

- [ ] 1. Mac / iPad / Duo：⏎ ↑↓←→ 是粗线箭头，和旁边的字一样粗，居中不偏。
- [ ] 2. 换主题（浅色、深色、matrix）：箭头颜色跟着键面文字变。
- [ ] 3. 常用语条：两个字的按钮和三个字的一样宽，好按；字在按钮正中。
- [ ] 4. 控制键写着 Ctrl；⌃C、⌃R 还是原样；全局设置 → 键盘布局里也一样。
- [ ] 5. 读屏（VoiceOver）点 ⏎ 和方向键能读出按键名。

## Linux 0.15.61 与 0.15.62 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），依次构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 挂载至已发布的 [v0.15.61](https://github.com/wizlijun/rapp/releases/tag/v0.15.61) 与 [v0.15.62](https://github.com/wizlijun/rapp/releases/tag/v0.15.62) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.61`–`0.15.62`（`fix/ios-center-section`、`feat/overview-local-services`）：在 `gui/test/ui/main_window_test.dart` 补充 Linux 桌面端「设备 → 本机」同时展示 `StateServiceRow` 与 `StateSection`（「中心服务」）连接状态测试，在 `gui/test/ui/overview_test.dart` 补充 Linux 桌面端总览本机列无人接入折为 56px 竖条、远端接入自动展开并展示「连上的服务」（`本机 · :8102` 中心服务与 LLM 网关状态）及断开折回测试；全工作区 20 个 crate 与 3,668 项 Flutter 测试全部通过。
- [x] `v0.15.62`（源码 `d9020e5d`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.61` 与 `v0.15.62` 全部 6 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01561-parity.md` 与 `docs/superpowers/plans/2026-11-27-linux-01562-parity.md`。

## Linux 0.15.63 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.63](https://github.com/wizlijun/rapp/releases/tag/v0.15.63) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.63`（`feat/quick-row` 快捷区第一行重构与 `rapp-center` `prefs` 内置同步、`fix/center-host-reask` 总览本机列服务重连重查与长行折行）：在 `scripts/test-linux-bundle.py` 更新 `GET /v1/routes` 断言（`state` + `prefs` 双 builtin）并新增隔离命名空间下 `GET /prefs/v1/all`、`PUT/GET /prefs/v1/stars`、`409` CAS 冲突及 `0600` `local/center/prefs.json` 落盘端到端校验；在 `gui/test/quick/quick_row_widget_test.dart` 新增 Linux 桌面端鼠标点击快捷行按键动作时保持输入块焦点与 IME 预编辑态测试；全工作区 20 个 crate（含 `rapp-center` 82 项单测与集成测试）与 3,820 项 Flutter 测试全部通过。
- [x] `v0.15.63`（源码 `2f62b35a`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json`、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01563-parity.md`。

## Linux 0.15.64 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.64](https://github.com/wizlijun/rapp/releases/tag/v0.15.64) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.64`（`fix/quick-row-minors`：`QuickSync.suspend()` 在暂停或重连时放下已关连接、改动待下条连接再发，以及 `常用语▾` / `按键▾` 菜单内拒发项仅在菜单内说明而不污染后方 `KeyBar` 的 `phrase-hint`）：在 `gui/test/embed/phrase_strip_cmds_test.dart` 补充 Linux 桌面端 `常用语▾` 与 `按键▾` 拒发项仅展示 `menu-hint` 且不残留 `phrase-hint` 测试，并在 `scripts/package-linux.sh` 恢复打包时由 Flutter 3.50 SDK 重解析出的 `gui/pubspec.lock`（避免与 macOS 提交的旧版 Flutter `pubspec.lock` 往复覆写，同时继续拦截任何源码/CMake 改动）；全工作区 20 个 crate 与 3,823 项 Flutter 测试全部通过。
- [x] `v0.15.64`（源码 `631b6645`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.63` 与 `v0.15.64` 全部 6 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01564-parity.md`。

## Linux 0.15.65 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.65](https://github.com/wizlijun/rapp/releases/tag/v0.15.65) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.65`（`fix/quick-prefs-safety`：读不了且挪不开的 `quick.json` 或更新版本 `v > 1` 写的 `quick.json` 绝不覆盖、启动时未存上的 `lastSaveError` 照常在 `MainState.hint` 提示、以及 `rapp-center` `prefs.json` 重启测试轮询窗口放宽至 10 秒）：在 `gui/test/quick/quick_save_hint_test.dart` 补充 `TargetPlatform.linux` 桌面端回归用例；全工作区 20 个 crate `clippy -- -D warnings`、`rapp-center --test prefs`（13/13）与 Flutter 3,819 项测试全部通过。
- [x] `v0.15.65`（源码 `2e514b7e`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致。详见 `docs/superpowers/plans/2026-11-27-linux-01565-parity.md`。

## Linux 0.15.66 版本跟随对齐与发布（2026-11-27）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.66](https://github.com/wizlijun/rapp/releases/tag/v0.15.66) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.66`（`feat/cmd-menu`：快捷区第一行改为 `命令▾` / `常用语▾` 双菜单、去掉按键动作并将 `搜历史` `⌃R` 归回 7 个内置命令、侧栏全局设置拆分为独立「常用语」「命令」「键盘布局」三页，并一次性迁移 `0.15.63`/`64` 的 `keys` doc 与 `k:` 星标/次数/布局格）：更新 Linux 桌面端 `gui/test/quick/quick_row_widget_test.dart`（星标 `搜历史` 鼠标点击发送 `Ctrl-R` 并保持焦点与 IME 预编辑）、`gui/test/embed/phrase_strip_cmds_test.dart`（`命令▾` 拒发仅在菜单内提示）及 `gui/test/ui/cmds_page_test.dart`（`CmdsPage` 7 个内置命令与 `0.15.63`/`64` `keys` doc 迁移）；全工作区 20 个 crate `clippy -- -D warnings`、`rapp-center --test prefs`（13/13）与 Flutter 3,815 项测试全部通过。
- [x] `v0.15.66`（源码 `177175fc`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间无头冒烟测试（因桌面进入 Omarchy Quickshell 锁屏，Hyprland 暂停实时抓屏帧；Rust 源码与已通过实机 Hyprland QUIC 抓屏的 `0.15.65` 零差异）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.63`–`v0.15.66` 全部 6 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-27-linux-01566-parity.md`。

## 总览本机列：终端卡片（feat/overview-local-terms）

规格 `docs/superpowers/specs/2026-11-27-rapp-overview-local-terms-design.md`，计划 `docs/superpowers/plans/2026-11-27-rapp-overview-local-terms.md`（2026-11-27）。

- [x] 本机列最上面一组「终端」：列出这台机器上 rapp-term 开的文本终端（灯 + 名字 + 程序状态，有人在看写「N 个在看」）；「新建」在「终端」app（或本机选过的终端 app）里开一个，从上次的目录开始；macOS 上点一行把它的窗口切到前面
- [x] 有 rapp 终端时本机列自己展开，全部退出后折回；文本终端关掉时卡片不见，再打开以后回来；旧服务不认 term_watch 就不显示，也不再反复问
- 实机检查：
  - [ ] ① 新建开在「终端」app
  - [ ] ② 新终端出现在卡片里
  - [ ] ③ 别的设备能同时打开它，行尾显示「1 个在看」
  - [ ] ④ 点一行切到对应的标签页（包括最小化的窗口）
  - [ ] ⑤ 第一次授权的提示：macOS 弹授权框时写「点「允许」（可能连着两个），点完再试一次」
  - [ ] ⑥ 关掉再打开文本终端以后卡片回来
  - [ ] ⑦ 有终端时本机列自己展开，全部退出后折回
  - [ ] ⑧ Linux 上行不可点，新建可用

## 安卓平板

P0 探查已完成（2026-11-27），结论见 `docs/superpowers/specs/2026-11-27-rapp-android-p0-findings.md`；规格 `docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md` 已按结果改好，下一步写 P1 计划。改用户看到的东西的三条建议（荣耀的三层安装确认、语音按下去没回调、「装完回到桌面」的提示）在 P0 结果页末尾，等用户定。

- [x] **hub 读到超过 64 KiB 的回复行就丢整条连接。** `watch_load` 的第一行带全部历史（每点 99–103 字节），Mac 服务起来约 52 分钟以后就超过 65,536 字节，hub 丢掉整条连接、会话跟着断。这是 `rust/hub`、`rust/net` 和 service 的共用代码，main 上没修；影响只在安卓探查的进程内会话里见过，桌面没测。真修法：给这条回复放大或去掉行长上限，或者把历史分块发。探查分支上的 `keeps_link`（`rust/hub/src/link.rs`，按错误文字判断）只是绕过，不进 P1。P1 接会话之前要修好。 `fix/hub-long-reply` 修了：余力回复放宽到 256 KiB，超长只让那一个请求失败、不丢连接。
- [ ] 本机原有的测试失败（和安卓无关，P0 里两次都看到）：`gui/test/embed/linux_detach_test.dart` 的两条；`gui/test/service_client_test.dart` 的「ServiceMonitor share…」时好时坏。
- 探查分支 `probe/android-p0`、worktree `.worktrees/android-p0` 和 `.worktrees/android-p0-docs` 留到 P1 计划写完，之后可以删。工具和两个 AVD（`rapp-p0-34`、`rapp-p0-36`）留给 P1。
- [ ] P1a 的 Linux 实机回归（接入、打字、拖动、复制粘贴、传文件、分离窗口，做法和标准见 P1a 计划 Task 8 Step 2）没有记录做过，仍待做。`refactor/session-port`（`cab34ce3`）已随 58565ba5 合进 main，远端分支已删；「## Windows 版 A 段（地基）」里记会话端口接口位置（Task 8 Step 3a）也要核一下有没有记。

- [x] P1 / P1b 已随 58565ba5 合进 main。模拟器 34、36 验收结果（2026-11-28，第二遍用修好的包）：36 上 1–7、9–16 过；34 上 1–7、10、12–16 过；第 11 项第一遍两台都不过，修好后 36 上过（34 当时是占位会话，没重跑）；第 8 项等实机；第 17 项只有 36 的记录。
  - 第 5 项：软键盘回车在写作条里是换行；硬键盘回车在 34（AOSP 键盘）上是发送，在 36 上 Gboard 在屏幕上时被它吃掉，用 ↑ 发送。文字都一个不少。
  - 第 16 项：断开框里的「结束会话」能结束会话。要两下（第一下变「再点一次确认」，3 秒内再点）。
  - 第 17 项：从屏幕左右边缘往里拖，被系统当返回（会话回全景），画面收不到；离边缘约 60 dp 的拖动那次碰上 iPhone 接管，没结论。切导航方式（Activity 重建）不再崩。
- [x] P2 已随 58565ba5 合进 main（feat/android-p2 @ ca370b99）。模拟器 34、36 验收结果（2026-11-28，包是 ca370b99）：34 上 1、3–9（9 等实机）、11–13 过，2、10 待定；36 上 1、11、13–16 过，2 待定，3–8、10 这遍没重跑（同样的代码路径 34 上过）；9 两台都等实机（不能给 Mac 送密码）。
  - 第 5 项：「打开」在模拟器上交给系统 `com.android.htmlviewer` 打开了 b.txt。
  - 第 13 项：34 上 `speech available: off, rule 3 (no recognition service)`，台上没有语音按钮。36 上第一次冷启动是 `default check: error 14`、`off, rule 4 (no Chinese recognition)`；之后几次启动都是 `on, rule 1 (on-device, Chinese installed)` 且台上有语音按钮。结论：36 的第一次检查有时序，规则 4 不稳。
  - 第 14 项（36）：按住 2 秒，`speech start: reply ok`，结束 `final (error 7 after stop)`，没有 `rapp-speech-dead`；短按是 `reply cancelled`、`end: cancel`。代码里没有 `release-early` 钩子（只有 `use-default`、`silent`），用短按代替。在 `onResults` 里再次 `startListening` 的 error 8/5 这遍没单独触发，没有记录。
  - 第 15 项（36）：`silent` 按住 4 秒，3 秒后出现「这台设备的语音识别没有回应，请用输入法上的语音键」，日志一次 `reply noresponse`，`files/rapp-speech-dead` 生成；删钩子重启后 `off, rule 5`，没有按钮。第 16 项（36）：撤销权限后第一次按弹系统框，拒绝后第二次出「需要麦克风和语音识别权限」和「去设置」，点开是系统设置页。
  - 第 2 项（图片从平板发到 Mac）：Gboard 的图片粘贴被输入块拒绝（不接受 image/png），模拟器里没有别的路径，待定。第 10 项：`send-trim-memory` 的 HIDDEN 级在前台进程上被拒，CRITICAL 那次日志是 `0 off-stage sessions`（TextEdit 还没冻住），不是 `1`，待定。
  - 门禁（总协调在 ca370b99 上跑的，见其 `p2-gate2/summary.txt`）：swift、cargo、clippy、analyze 过；flutter 4519 过、2 失败，都是 `voice_desktop_test` 的「macOS: press shows 正在听… then send」，单独跑 3 次都过，整套跑时以前也出现过。
  - [ ] 已知：`gui/test/voice_desktop_test.dart`「macOS: press shows 正在听… then send」整套跑时偶发失败，单独跑过。
  - [ ] Linux 回归：`landed` 钩子进了共用的 `linux_transfer.dart`（Linux 上恒等），P1a 的 Linux 回归里收一个文件时顺便看路径对。
  - [ ] P2 小事（先放着）：`systemUiEnded` 在有被占用的分享计数时会降到 0 就触发；`_heldUntil` 在被占用的调用抛错时也被设了；PNG 直通没有大小上限；没有「attach 被丢」和「系统界面嵌套」的测试。
- [x] P3 已随 58565ba5 合进 main（feat/android-p3 @ e9392168）。模拟器 34、36 验收结果（2026-11-28）：两台 1–14 都过。
  - 第 1 项：两台都是 `当前 0.0.1 · 已是最新` 加「检查更新」（真 `latest.json` 没有安卓项）。
  - 第 8 项：点「更新」后 2 s 进程没了、回到桌面，versionCode 9002；两台 App 都没有自己起来。
  - 第 11 项：正式包查真地址，两台都是 `当前 0.0.1 · 已是最新`。
  - 第 14 项：计划里用 `p3-v1.apk`（9001）覆盖正式包 9002，系统先报 `INSTALL_FAILED_VERSION_DOWNGRADE`，轮不到签名检查；改用同版本号的调试包 0.0.2（9002）覆盖，两台都是 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`。
  - 第 3 项两台都下载太快，没截到进度行；第 4 项用慢服务，两台都看到了（36 上 `正在下载 0.0.2 · 78%`，34 上 `· 9%`）。
  - 第 12 项：钩子写在正式包里不起作用，本机服务器零请求；事前事后各用 `nc` 从模拟器打一次，证明转发是通的（`adb root` 会清掉 `adb reverse`，要重设）。
  - 门禁（e9392168）：swift、cargo test、clippy、analyze、三套脚本测试（`test-package.sh`、`test-build-android.sh`、`releases.test.mjs`）都过；flutter test 4565 过、2 失败，都是上面记过的本机原有失败 `linux_detach_test.dart`（disconnected=false/true）。
  - 整支审查后又修了 7 处小问题（114895f9：连点「安装」、启动清理、更新的诊断进 App 日志、打包脚本），在 36 上用修过的代码两头（0.0.1 → 0.0.2）重走第 5–9 项，都过；重开后日志有 `rapp: 更新：上次安装 0.0.2 装上了（9001 → 9002）`。flutter test 同样只有那 2 个原有失败。
  - 更新的诊断行现在只进系统日志（`adb logcat -s flutter` 里的 `rapp: 更新…`），「日志 → 导出」里看不到：安卓端 App 自己的 `log` 本来就只打到系统日志。要让没有 adb 的人也能查，得另做一件事：让安卓端 `log` 也写进导出的日志文件。
- [ ] 安卓和 iOS 对齐（`feat/android-align`，从 `feat/android-p3` 开，合并顺序排在 p3 之后；说明见安卓规格 §14.7）。实机检查：
  - [ ] 1 分屏把 rApp 拉到很窄（短边 < 600）：变成手机外壳；拉宽回到平板排版，会话不断
  - [ ] 2 手机外壳里按返回键：设置/设备/助理页回首页；会话里先收写作版，再回首页；首页再按，App 退到后台（不弹「再按一次退出」）
  - [ ] 3 手机外壳「设置」页有「版本与升级」；有新版本时菜单里「设置」一行有小点
  - [ ] 4 接蓝牙键盘，按 Ctrl+C / Ctrl+V 不收起快捷区；直接打字母会收起
  - [ ] 5 语音：没给麦克风权限时提示「需要麦克风权限」；第一次说完提示「语音按中文识别…」，没有「去设置」
  - [ ] 6 按住说话时来电话或按 Home：录音取消，回来没有「没听清」，按钮能再用
  - [ ] 7 系统浅色模式下冷启动：没有白闪，状态栏图标是浅色
  - [ ] 8 「不锁屏」：远端 Mac 的全景卡片上开关能用，和 iPad 一样
  - [ ] 9 来电只是顶部横幅（Activity 没暂停）时，按住说话怎么结束：会不会提示「没听清」；荣耀上识别服务、授权框是不是单独的 Activity（是的话一按就被打断）
  - [ ] 10 分屏里别的 App 有焦点时拖分隔条跨过 600：rApp 要点一下才换排版（Flutter 那时报 inactive），看能不能接受
  - [ ] 整支审查留下的小事（不挡合并）：
    - 手机首页「rapp ▾」上没有更新小点，只有菜单里「设置」一行有；要不要在首页也加
    - 松手的瞬间 Activity 正好暂停（stop 还在路上）会丢掉这句话、提示「没听清」；窗口极小，先不管
    - ＋ 菜单开着时按返回键，菜单和写作版一起收起（＋ 菜单是 OverlayPortal，不是一层路由）；iPad 本来也这样
- [ ] 微信离线语音的安卓版：验证包已做（规格 `docs/superpowers/specs/2026-11-30-rapp-android-wx-asr-design.md`，分支 `feat/android-wx`）。手工打包 `RAPP_SPEECH=wx scripts/build-android.sh release`，出 `dist/wx/rapp-<版本>-wx-android-arm64.apk`，不进发版；第一次按住说话时下载模型（约 103 MB）；这个包没有自动更新，也没有「版本与升级」。实机结果记在下面「安卓微信版实机检查」
- [ ] 另存签名密钥：把 ~/.rapp/android-release.jks 和 ~/.rapp/android-release.properties 两个文件另存一份到这台 Mac 以外的地方（密码管理器、加密的移动硬盘）。这把密钥丢了，之后的安卓版本就装不上去，所有用户只能卸载重装、数据全丢。证书指纹 SHA-256 D5:29:37:EE:EA:B1:D7:6A:7C:9E:AA:7C:61:CE:88:18:0D:F7:44:13:F9:AF:6A:4B:99:74:0C:6C:C7:F5:27:F9，用来核对另存的那份是不是同一把。
- [ ] 合并后第一个发版：发版 session 要先有 `~/.rapp/android-release.*`；README 和网站会多出安卓，第一次发出 APK 时看一眼下载页那一行。
- [ ] 安卓遗留（模拟器里看到的）：
  - [ ] 第二次回前台重连用了约 21 秒
  - [ ] 被别的设备接管后，要 20–30 秒才显示断开
  - [ ] 自己结束会话（关终端、结束桌面会话）后也显示「意外结束: closed」
  - [ ] 打开应用→「终端」会接到最近活动的 pty，可能是别的会话的
  - [ ] 用包名打开的应用，会话标注显示的是 bundle id
  - [ ] Gboard 在屏幕上时吃掉硬键盘回车
  - [ ] 「结束会话」的 3 秒确认窗口偏短
  - [ ] Rust 会话库的断开原因不带 `host says: ` 前缀（Linux 同），接管/远端关 app 的文字和 iPad 不同；改 `rust/client-core/src/session/mod.rs:237-242` 要连 Linux 一起验，和上面「closed」那条一起做
  - [ ] 产品问题：设备→本机页的接入点一行显示 relay 地址（iPad 本来就这样），要不要像 key 一样遮住
  - [ ] 整支审查留下的小事（都不挡合并）：
    - 会话回调改走 Dart 端口：P3 不做，以后单独做。只在调试热重启时会中止，正式使用碰不到；要改的是 `rust/android-ffi` 和 `session_ffi.dart`，不在 P3 的文件里；更新时进程本来就被杀掉，碰不到它。规格 §6.2 不变，到时只在 `android-ffi` 里做，不动 `hub-ffi`
    - 台上有会话时 Activity 重建会走一遍完整的后台周期（会话被关再重连），keepAwake 和全屏重设也没和 Flutter 自己的系统栏处理对过；和第 17 项一起在实机看
    - hub-ffi 发现旧 hub 时接管最多阻塞 2–3 秒（只在热重启后出现）
    - [x] ~~日志页靠 `offline: in the background` 前缀跳过轮询，要在 `rust/hub/tests/quiet.rs` 里断言完整文字~~（P2 做了）
    - 前几轮复审留下的小事：presence 行解析两次、~~日志第一页在后台被拒后要点 ⟳~~（P2 做了）、探测中的设备回前台先显示离线、回前台后本机 LLM/状态行丢一个周期、~~`_first(quiet)` 没测~~（P2 做了）、回前台后过期的 `load gone`、测试 c 少第二个检查
    - 任务 1–10 评审留下的文档小事：HIDKeys 路径和行号范围、光标形状措辞、双击「iOS 分支」；~~`kill()` 里 `native.close` 没有 `catchError`~~（P2 做了）；`composerOpen` 该要求 `composerAllowed`；规格附录表里 `main.dart` 行号
    - 3 个 Rust 小事：被捕获的 panic 不记日志、~~`guard` 的 AssertUnwindSafe 说明~~、~~空闲关闭/ack 后关闭的补测~~（P2 做了）；~~NDK 路径报错文字、模板里的 TODO；正式签名留到 P3~~（P3 做了）

未经实机验证（探查包已从模拟器和平板上卸掉，下面都在 P1 第一个包上做；编号同规格 §14.6）：

- [ ] 8 真 IPv6：有全局 IPv6 的网络、只有 IPv6 的网络（NAT64）下各连一次 relay
- [ ] 9 平板接蓝牙键盘按 Ctrl+C、Ctrl+V，App 收到带 Ctrl 的组合；触控板双指滚动、捏合是什么事件
- [ ] 10 平板上自己装自己走完一遍：安全检测 → 勾「已了解…」→「继续安装」→ 输锁屏密码，版本变新；P3 包里有：在「全局设置 › 版本与升级」里点「更新」，第一次会带你去「安装外部来源应用」（原生安卓叫「安装未知应用」）
- [ ] 11 用真键盘和软键盘各打一段，到 Mac 上不少字
- [ ] 12 强制走 relay 时的帧率
- [ ] 13 真人对着平板按住说话：有没有回调，按钮该不该出现。P2 包里有：看 logcat 的 `speech available` 判到第几条；有按钮就按住说话，3 s 没回应会提示并记下不能用（重装或清数据恢复）。36 模拟器上规则 4 不稳（第一次冷启动 error 14 判规则 4，之后几次都判规则 1），实机多冷启动几次看判词是否一致
- [ ] 14 真键盘在文本框里：Ctrl+空格、单按字母、Ctrl+C/V
- [ ] 15 relay 写成域名时能解析、能连上
- [ ] 实机清单（Task 12，用户在荣耀平板上做；2026-11-28 已装 f81a152e 的调试包，含「打开一秒内切走也进后台」的修复，等用户回结果）：9（先做）蓝牙键盘 Ctrl+C/V 看「调试」；1 原生分辨率拖窗口、滚网页、放视频，帧数不低于 30；12 走中转的帧数；2 连半小时看发热和电量；3 触摸全套、边缘划的行为；4、14 真键盘 Ctrl+C/V/X/Z/A/T/W/Tab/空格/Enter；11 真键盘和软键盘各打一段；9 后半 触控板双指滚动、捏合（没有就跳过）；6 前台放 10 分钟；8 IPv6 / NAT64 各连一次；15 relay 写成域名
- [ ] 模拟器上没验到、也要实机看：第 8 项文字剪贴板（模拟器自己同步宿主剪贴板，分不清是不是 rApp 的路径）；第 11 项在 API 34 上用修好的包重跑；有会话在台上时 Activity 重建（只在断开的会话上试过）；第 17 项离边缘 60 dp 的拖动是否被当成返回
- 下一次装包带上 P2（用户现在没空，平板上暂不装）。语音的调试钩子 `files/rapp-speech-test`（`use-default` / `silent`）只在调试包里起作用（`FLAG_DEBUGGABLE`），正式包里没有这个功能；实机上要验真的「能用」，别放这个文件。下面编号接在 P1 清单后，都是 P2，真机是 Android 16，模拟器 36 上没重跑的 3–8、10 项由它覆盖：
  - [ ] 16（P2）规格 §14.6 第 5 条：语音按钮出不出现、识别准不准
  - [ ] 17（P2）图片剪贴板两个方向（模拟器上 34、36 都待定：Gboard 的图片粘贴被输入块拒绝，没有别的路径），以及在别的 App（相册、备忘录）里粘贴 rApp 写进去的图片
  - [ ] 18（P2）收文件进「下载/rApp/」后，在系统「文件」里看得到、能用别的 App 打开；「分享」到微信等
  - [ ] 19（P2）选文件：从荣耀自己的文件管理器、云盘里选
  - [ ] 20（P2）解锁口令记住后重启平板还在；密钥库读坏时提示「无法读取系统密钥库；可以手动输入密码」（模拟器没试：口令送到 Mac 就是一次失败登录）
  - [ ] 21（P2）平板自带浏览器打开 `localhost:2800N` 能看 A 共享的网页；切到后台再回来还能用
  - [ ] 22（P2）内存警告：真的切后台、台上有台下会话时，日志里 off-stage 数不是 0（模拟器上是 0，没结论）
- 下一次装包带上 P3。
  - [ ] 23（P3）正式包第一次从网页装：平板自带浏览器下载 `rapp-<版本>-android-arm64.apk`，给浏览器开「安装外部来源应用」（README 里写的是「安装未知应用」，括号里是荣耀的叫法），装上能起。README 里那一段字和实际看到的对得上
  - [ ] 24（P3）第一次从正式包 App 内更新：在「全局设置 › 版本与升级」里点「更新」，从上一个正式包更新到新的正式包（发版后才有两个真版本）。正式包的 App 内更新在模拟器上没走过（清单地址只有调试包能改，正式包总是查真地址），这是第一次。看：查、下、验、去设置开权限、荣耀的三层确认，之后版本变新，数据还在；装完是回到桌面，还是 App 自己起来
  - [ ] 25（P3）没设锁屏密码的机器上更新是什么样
  - [ ] 26（P3）国内网络下「检查更新」和下载的速度，失败时是「检查失败」还是「下载失败」
  - [ ] 27（P3）点「安装」后马上切到别的 App，回来时是什么样；再点「安装」能不能弹出系统确认框
- [ ] P2 收尾评审加的实机项：没有分段的识别器（`EXTRA_SEGMENTED_SESSION` 不支持的平板）按住说话，中途停顿后不出现「识别失败」（即 `onResults` 里延后重启和 error 8/5 的路径，模拟器没单独触发），下一段接得上；粘贴很大的剪贴板图片（4800 万像素以上），不闪退，粘进去的图被缩小；冷启动时间（含启动时的语音检查，最长等 3 秒）；系统文件选择器、分享面板打开时，会话保持连着，选完附件进得了输入块（2 分钟内回来）

## 手机第一版（V1a 探查、V1b 计划）

总览 `docs/superpowers/plans/2026-11-27-rapp-phone-v1-kickoff.md`。用户 2026-11-27 说"全部做完，中途不用问我"，下面"代定的"是按推荐定的，用户看过再确认或改。

代定的（用户确认或改）：

- [ ] 探查 4-1：加设备间消息 `reply_term`，`capabilities` 加 `reply: true`，不涨协议号
- [ ] 探查 4-2：「允许 / 拒绝」由手机按已有的 app 配置换成键再发（(a)）。和规格 §7.4.8 不一致，规格要跟着改，或者以后改成 A 端换
- [ ] 探查 4-3：留 `typed` 保护
- [ ] 探查 4-4：会话状态里加能力位，老 holder 开的会话事先不显示按钮
- [ ] 探查 1：600 不改；`FormSwitch` 加"不在 `resumed` 时不切形态，回前台再判"（V1b 计划 Task 4 执行时补），防抖先 250 ms
- [ ] 探查 2-1：Codex 不猜屏幕（守 §19 第 2 条），等它自己上报；在那之前 Codex 只出"做完"卡片，评审 C18–C20 对它不做
- [ ] 探查 2-2：Codex 的放行只给"进去看"（没有 `msg`，认不出"撤不回"，`git push` 不能点一下就推）
- [ ] 探查 2-3：C19 ② 的"前三条"第一版不加"读计划文件"的协议请求；拿不到全文时卡片只放 `msg` 那一行和"进去看"
- [ ] 探查 2-4：`RAPP_TERM` 环境变量和 `rapp emit` 放到评审卡片那一期之前单独做，不在 V1b
- [ ] 探查 2-5：Claude Code 的 hook 由用户自己装（样例在 `probe/phone-v1a-2` 的 `probes/phone-v1a-2/hooks/`），rapp 不改用户的设置
- [ ] 探查 2-6：agy 的评审第一版只给"进去看"
- [ ] 探查 2-7：两家的信任目录那一问只给"进去看"（Claude Code 光标停在 "No, exit"，`Enter` 会退出）
- [ ] 探查 3-1：第一版接受"Claude Code 和 Codex 的阅读视图只看当前一屏"，rapp 起它们时不加 `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1` / `--no-alt-screen`（会改电脑上的样子）
- [ ] 探查 3-2：宽表格（115–118 格）在手机上按原样横滑
- [ ] 探查 3-3：规格 S8 只改理由（实测分得清我和它），第一版仍不分左右、不加底色

要真机的（用户动手）：

- [ ] 探查 1：Duo 开合十次、生命周期、hub，操作单在 `docs/superpowers/measurements/2026-11-27-rapp-phone-v1a-1-duo.md` 末尾；探查包已编好在 `.worktrees/phone-v1a-1/gui/build/ios/ipa/`，会盖掉 Duo 上的正式版，测完下次发版装回
- [ ] 探查 4-5：验收第 3 条，A 上真 Claude Code 弹权限提示，手机点「允许」，A 的窗口大小和 B 的画面不变
- [ ] 探查 3：看 `docs/superpowers/measurements/2026-11-27-rapp-phone-v1a-3-reading.md` 开头六组对照，说一句读不读得下去
- 探查分支 `probe/phone-v1a-1` 和 worktree `.worktrees/phone-v1a-1` 留到真机数字填完；`probe/phone-v1a-2`、`-3`、`-4` 留给实现时取用

### V1b 手机外壳（分支 feat/phone-v1b，2026-11-28 合进本机 main，未推）

iOS 上短边 <600 用手机外壳（首页 / 会话里面 / 设备 / 设置），≥600 仍是 Pad 界面；Mac 上只有 `RAPP_PHONE_FORM=1` 才切。计划 `docs/superpowers/plans/2026-11-27-rapp-phone-v1b-shell.md`，验收记录 `docs/superpowers/measurements/2026-11-27-rapp-phone-v1b-check.md`。

要真机的（用户动手）：

- [ ] 计划 Task 12（跳过了）：Duo 真机开合日志填进探查 1 的操作单后，核对 `phoneFormSettle`（现在 250 ms），补开合顺序测试
- [ ] 验收 1：Duo 开合操作单（验收记录「步骤 4」，约 5 分 30 秒，含 Q1 一秒出卡片）
- [ ] iPhone 横屏；iPad 最窄分屏来回拖；三套主题和灰度实看；中心服务关掉时首页没有空格子
- [ ] 手机会话里的输入区：贴在键盘上方的位置对不对（iPhone、Duo 外屏各看一次）
- [ ] 开合时会不会闪一下（换外壳中间空一帧）
- [ ] 开合时解锁密码框关掉后会重新弹出

代定的（用户确认或改）：

- [ ] R36：手机会话里的输入区按键沿用现在 48 / 40 高，没到手机规格的 56，等 V1c 重做输入时再改

留着的小问题（终审复查说可以等）：

- [ ] 换外壳那一空帧没涂底色，浅色主题下可能闪一下深色（`form.dart` 的 `SizedBox.expand()` 改成涂 `RappTokens.of(context).bg`）
- [ ] `PhoneShell.initState` 的 post-frame 用的是捕获的 access，一帧内来了新的 access 会被写回旧值（改成回调里读 `_access`）
- [ ] 每次展开后，不肯按舞台改大小的窗口（A 夹住了最小尺寸）会多试一次 resize（在 F11「最多一次」以内）
- [ ] 重新弹解锁框时旧框还在淡出，约 150 ms 两个框叠着
- [ ] 验收记录里「五分钟操作单」「不计入五分钟」两个标题还写五分钟（合计约 5 分 30 秒）
- [ ] 矩阵没量打开后的输入区（文本区、快捷区、按键条、常用语条）在 2× 字号和窄屏、横屏下会不会溢出；也没在 iOS 平台下量按钮栈
- [ ] 冷启动时首页可能先空一下再出「接入」（和 Pad 一样，R33）

### V1c 真机检查（分支 feat/phone-v1c，卡片上直接回复、评审要点、阅读视图、助理）

- [ ] U1（验收 3）：A 上的真 Claude Code 弹一个普通命令的确认，B 开着终端舞台。手机上按住「允许」滑出再松手，A 没有收到输入；再按一次在按钮上松手，A 接着跑，卡片离开。全程看 A 的日志，大小没变
- [ ] U2（验收 4）：让 Claude Code 要 `git push`。看撤不回那一条；点一次变「再点一次确认」；等 3 秒复原；点两次才发
- [ ] U3（验收 9）：
  - 不装 skill 和 hook：卡片上是 `msg` 那一行加「进去看」
  - 只装 hook：三条，标「取自计划原文」
  - 装 skill：三行，标「它自己写的要点」
  - 点「同意」，它开始干；按住「要改」说一句，它收到这句话（要量一下 `reviseGap` 400 ms 够不够）
- [ ] U4：Duo 上回复还没回来就展开再合上，卡片的结果对

### V1c 留着的

- [ ] 只经中心服务看到的会话，没有回复按钮
- [ ] 升级前开的会话，没有回复按钮
- [ ] Codex 和 agy 的评审说明，效果待试
- [ ] 375×667 上，key bar 到 56 以后会占掉更多高度
- [ ] 窄手机上方向键只有约 27 宽（T15-2）
- [ ] 手机上的上传条和「快捷区」开关被藏起来了
- [ ] `_readingLift` 可能盖住最新几行
- [ ] `_cutFooter` 是启发式，切错页脚的情况待收集
- [ ] 横屏且输入区展开时，置顶卡片和回复条让位，要先收起输入区才能答（T18-2）；真机上看一眼
- [ ] `reviseGap` 的 400 ms 要在真机上量
- [ ] 选项卡暂时没有「说一句」。先探 Claude Code 的「Type something.」（选项 N+1，再打字，再回车）行不行，行就加回来
- [ ] 回复条在会话等选项时会拒绝，但这个保护只在手机这一侧。手机还没看到新提示的亚秒窗口里，回复条发的回车仍可能选中第 1 项
- [ ] 回复条的「先点上面卡片的按钮」，在没画卡片时也会出现（需求还没到，或短舞台上卡片被藏了）
- [ ] 「它已经不在等这一问了」显示 3 秒，这期间新问题的按钮是藏着的；真机上看手感对不对

## 语音换成微信离线模型（验证用，`RAPP_SPEECH=wx`；设计 `docs/superpowers/specs/2026-11-28-rapp-wx-offline-asr-design.md`）

默认构建（apple）没有微信的东西；wx 版只在本机自己编。模型在 `~/rapp/local/wx-asr`（Mac 已放好），不进仓库、不进包。

- [ ] 默认版手测和以前一样：Mac 和 Duo 各按住说一句，松手出定稿；新装时先问语音识别、再问麦克风
- [ ] Mac wx 版（`RAPP_SPEECH=wx scripts/package-macos.sh`，或 `cd rust && cargo build --release -p rapp-speech-wx` 后 `FLUTTER_XCODE_RAPP_SPEECH=wx flutter build macos`）：边说边出字；松手出定稿；关 Wi-Fi 也行；说话时界面不卡；日志有 `voice wx: model loaded`、`voice: first … final …`、`voice wx: … final decoded`
- [ ] Mac wx 版挪走 `local/wx-asr`：按住提示「没有找到离线语音模型，要放在 …」；拷回去，再按就能用，不用重启
- [ ] iPhone wx 版（`RAPP_SPEECH=wx scripts/build-ios.sh device --install <udid>`，装包前和发版 session 打招呼）：模型拷进 app 的 `Application Support/rapp/local/wx-asr`；同上几条，另记 10 秒、30 秒各一段的定稿等待、内存峰值、连续说 5 分钟后是否发烫
- [ ] A12 及更早的 iPhone 跑不了 wx 版（`sdot`），只有验证用，暂不处理
- 2026-12-01 起正式版两个引擎都编进去（分支 `feat/wx-official`），上面「默认版」「挪走模型提示」两条不再适用；实机检查改看下面「正式版微信语音实机检查」

## 正式版微信语音实机检查（分支 `feat/wx-official`，设计 `docs/superpowers/specs/2026-12-01-rapp-wx-official-design.md`）

正式版带微信引擎、不带模型：第一次按住说话时从微信的地址后台下载（约 103 MB，解包后约 129 MB），没就绪前一直用系统识别。日志关键字 `voice wx:`。Mac 上已有 `~/rapp/local/wx-asr` 的，装上就直接用微信；要测首次下载，先把它挪走（测完挪回）。

- [ ] Mac 首次：挪走 `~/rapp/local/wx-asr`，装新包，第一次按住立刻能说（系统识别，权限提示和以前一样），日志有 `voice wx: downloading the speech pack`；没有任何「准备中」或错误提示
- [ ] Mac 下载期间再按几次：都用系统识别，日志不再出现第二次 downloading
- [ ] Mac 下载完：日志 `speech pack downloaded and unpacked`、`model loaded`；`~/rapp/local` 里只有 `wx-asr`，没有 `.part`、`.tmp`；下一次按住走微信（日志 `voice wx: … final decoded`），关 Wi-Fi 也能识别
- [ ] Mac 断网时第一次按住：系统识别照常（或报系统自己的错），日志 `download failed … the next press tries again`；联网后再按一次就开始下载
- [ ] Mac 下载中退出 app：重开后 `.part` 被清掉，下次按住重新下
- [ ] Duo（iPhone）首次：装新包后第一次按住立刻能说（系统识别）；在 Wi-Fi 下几十秒内下完，再按走微信；记定稿等待、内存峰值
- [ ] Duo 只开蜂窝（关 Wi-Fi）首次按住：不下载（日志 download failed），系统识别照常；连上 Wi-Fi 再按就下载
- [ ] Duo 低数据模式的 Wi-Fi：同上，不下载
- [ ] Duo 空间不够（剩余少于约 310 MB）：不下载，日志 `too little free space`，系统识别照常
- [ ] Duo 设置 → 通用 → iPhone 储存空间：rApp 的「文稿与数据」多了约 129 MB；iCloud 备份不含 `wx-asr`
- [ ] 老 iPhone（A12 及更早，如 XS/XR；有的话）：装上不崩，按住说话一直用系统识别，日志 `this device cannot run the offline model`，不下载
- [ ] 用微信时拒掉「语音识别」权限：仍能说（微信只要麦克风）；模型没就绪时拒掉，提示和以前一样
- [ ] 安卓正式版这次没动，仍用系统识别；要不要也换成微信（安卓多数机器没有系统中文识别）以后再定

## 不锁屏 实机检查（分支 `feat/no-lock`，规格 `docs/superpowers/specs/2026-11-28-rapp-no-lock-design.md` §9）

- [ ] 1. Mac A 打开「不锁屏」，所有设备断开，等过系统设置的熄屏时间 + 屏保时间：A 不熄屏、不锁；`pmset -g assertions` 里看得到 rapp-host 进程（按 pid 找）的 PreventUserIdleDisplaySleep 断言（断言名是中文，pmset 里显示为空白）。
- [ ] 2. 关掉后：不会马上锁；系统按自己的设置熄屏、锁屏；再连一次远程 app 并关掉，10 秒后自动锁屏（自动锁屏开着的话）。
- [ ] 3. 从 iPhone 开关 Mac A 的「不锁屏」，Mac 本机总览几秒内跟着变；反过来也一样。
- [ ] 4. 重启 A：开关还开着，开机登录后马上保持。
- [ ] 5. Hyprland（Omarchy）电脑同 1–3：hypridle 不熄屏、不进 hyprlock。
- [ ] 6. 老版本电脑、Windows 电脑、Hyprland 以外的 Linux：没有这张卡片。
- [ ] 7. 本机栏折着时，竖条上看得到「不锁屏开着」的标记。
- [ ] 8. 不锁屏开着时 `kill -9` rapp-service：`pmset -g assertions` 里 rapp-host 的断言随之消失；服务被 launchd 拉起后又重新保持。

### 后续

- ASCII 断言名（pmset 里显示空白）。
- PowerHold 在 stay-awake 模式下日志仍写 "while the session is open"。
- Linux testkit 可注入命令（现在跑真的 systemd-inhibit）。
- 不支持的设备远程打开后 armed() 仍跳过自动锁屏（考虑按 supported() 门控）。
- autolock 同一次唤醒里会话结束+关开关的合并窗口。
- MainState.setNoLock 在 monitor/hub 为 null 时抛原生 TypeError、hub 无 reply 时消息是 "null"。
- 卡片快速反转闪一下、15 秒计时从成功起算。

## Windows 版 C 段（控制端）

规格：`docs/superpowers/specs/2026-11-26-rapp-windows-design.md` §15.6；计划：`docs/superpowers/plans/2026-11-26-rapp-windows-c-controller.md`；分支 `feat/windows-controller`。

### §15.6 逐行验收状态（不含按住说话 [H 段] 与任务栏图标固定 [H 段 / G4]）

| 功能 | 状态 | 说明 |
|---|---|---|
| 主窗口、总览（含“打开应用”“正在被接入”）、顶栏、侧栏、会话卡片 | pass（代码与单测） | Release 构建 `rapp-gui.exe`（静态 CRT `/MT`，零 VC++ DLL 依赖）编过；待交互桌面目视 |
| 嵌入的远程画面 | pass（代码与单测） | `LinuxSessionPort` + `WindowsDesktopShell` + 无黑框 `rapp-session.exe`（`windows_subsystem = "windows"`）；G2 已验 1080p 29.6 fps；待实机连 Mac 核对 |
| 把会话拆成独立窗口、独立的 `rapp-client` | 有限制（非目标） | `canDetach = false`，`supportsDetach = false`（规格 §2.2） |
| 窗口菜单、多屏挑选、焦点面板的显示、捏合缩放、缩放快捷键 | pass（代码与单测） | 逻辑坐标缩放映射单测通过；触控板捏合与双屏不同缩放比拖拽待实机验证 |
| 键盘：本机键 → 远端键 | pass | `ctrl_c_is_command_c`、`alt_is_option`、`win_key_is_not_sent`、`f11_is_local_fullscreen`、`ctrl_enter_goes_to_the_composer`、`altgr_e_is_not_sent_as_command_option_e` 全绿；系统截走的组合键走键栏 |
| 输入板、在画面上直接打字、输入历史、输入块、快捷区开关 | pass（代码与单测） | Flutter 输入框 + 系统输入法；微软拼音/搜狗/微信输入法细节打磨归 H 段（G3） |
| 原生输入框和 Sumi 候选栏 | 有限制（非目标） | 规格 §2.2 不做 |
| 键栏、常用语条 | pass | `caps.ctrlIsAppModifier` 接入 `collapsesKeyBar`，Ctrl 组合键不误收起键栏 |
| 剪贴板、选文件、拖文件进来、传输列表 | pass（代码与单测） | `rapp/windows` 通道实现 `clipboard_read`/`clipboard_write`（文字、PNG/DIB ≤ 64 MB、CF_HDROP，5×20ms 重试）、`choose_files`（`IFileOpenDialog`）、`drop_files`（`IDropTarget`，支持长路径）；待交互桌面手测 |
| 语音整理、语音学习、本地纠词 | pass（共用代码） | 共用 Dart 路径；本地录音与语音按钮待 H 段开启 `speechReady` |
| 文本终端的界面 | pass（代码与单测） | `buildSessionPorts` 在 Windows 上同时启用 `TermSessionPort`，等宽回退加入 `Cascadia Mono`、`Consolas` |
| 记住解锁密码 | pass（代码与单测） | `rapp/unlock` 走 Windows 凭据管理器（`CRED_PERSIST_LOCAL_MACHINE`，`SecureZeroMemory` 清零，不漫游） |
| 打开文件、文件夹、网址 | pass | `system_open.dart` 统一六处调用（目录走 `explorer.exe`，文件/网址走 `rundll32.exe url.dll,FileProtocolHandler`，不经过 `cmd /c start`） |
| 日志页、访问记录 | pass（共用代码） | `logDir` 在无 `HOME` 时兜底 `%USERPROFILE%\AppData\Local\rapp\logs`；`ensurePrivateDir` 在 Windows 上不调 `chmod` |
| 设置：本机、数据、全局设置 | pass（代码与单测） | 数据目录搬家走纯 Dart `copyTree`（不调 `cp -Rp`）；服务控制走 `rapp-svc.exe ctl start/stop/restart`（退出码 2 自动拉起 `rapp-svc.exe user`）；本机页常驻方式/显示器文案归 D 段 |
| 端口共享（`localhost` 28000–28999 与端口面板） | pass（代码与单测） | `rust/ports` 识别 `WSAEACCES` (10013) 为 `端口被系统保留` 并自动让位 |

### 需人工在交互桌面（`WinSta0\Default`）复核的实机项

- [ ] **Task 5 单实例与托盘**：首次启动后关窗藏到托盘；再次启动（含藏在托盘、最小化、跨虚拟桌面）唤起主窗且第二进程 1 s 内退出 0；主窗可见时 `--cm` 立刻退出 0，主窗隐藏时 `--cm` 正常打开；托盘菜单点击退出真正结束进程。
- [ ] **Task 5 剪贴板与长路径拖拽**：剪贴板放 40 MB 位图不卡死主线程；拖入 300 字符长路径文件能到达聚焦会话。
- [ ] **Task 6 端到端连真实 Mac**：在带空格和中文的安装路径（如 `C:\Users\张 三\AppData\...`）运行 staged bundle；添加一台 Mac；打开应用与整桌面；中英文（微软拼音）打字；双向复制文字和图片；拖入与接收文件并“在文件夹中显示”；打开文本终端；共享端口并打开 `http://localhost:28000`；跨两块不同缩放比的显示器拖拽窗口确认画面清晰度与鼠标命中（Review Focus 1 & 5）。

## Windows 版 E 段（文本终端）

分支 `feat/windows-term`，计划：`docs/superpowers/plans/2026-11-26-rapp-windows-e-terminal.md`，规格：`docs/superpowers/specs/2026-11-26-rapp-windows-design.md` §9、§8.1、§13.2、§15.5。

### 已完成（自动化测试全部通过）
- [x] Task 1：本机通道切到回环 TCP（`127.0.0.1:0` + 原子 `pty\<pid>.port`、`rapp_net::private` 私有 ACL、独占共享锁 `name_lock`）；`tests/win_local.rs` 7 项全过（含令牌校验、坏/过期 `.port` 清理、复用端口陌生服务不误删、200 次并发原子写读）。
- [x] Task 2 & 3：随包 ConPTY（`Microsoft.Windows.Console.ConPTY` `1.25.261109001`，`scripts/fetch-conpty.ps1` 校验 `.nupkg` / `conpty.dll` / `OpenConsole.exe` 三处 SHA-256）；直接 `LoadLibraryExW` 同目录 `conpty.dll`（`dwFlags = 0` 消除 1 秒启动延迟，`STARTF_USESTDHANDLES` + `INVALID_HANDLE_VALUE` 避免泄漏父进程管道；缺 DLL 退出 1 并报 `conpty.dll not found beside rapp-term.exe`）；`WinConsole` 透传外层控制台（VT 输入/输出 + CP 65001 退出还原、100 ms 尺寸轮询、`SetConsoleCtrlHandler` 关窗/注销/关机退出 129、`end` 请求退出 0、`WriteFile` 原字节透传非法与分包 4 字节 UTF-8）；`tests/win_run.rs` 11 项全过。
- [x] Task 4：`fg.rs`（`prog_name` 去 `.exe`、`CreateToolhelp32Snapshot` + `GetProcessTimes` 最新子进程识别）、`shell.rs`（PowerShell / pwsh 单行内联 `-NoLogo -NoExit -Command` 钩子、Git Bash 复用 `rapp.bash`、cmd 无钩子）、`saved.rs`（`rapp_net::private`、`GetTickCount64` 启动时间、`OpenProcess` 存活校验）；`tests/win_fg.rs` 4 项全过。
- [x] Task 5：`launch_win.rs`（`Host::{WindowsTerminal, Console}`、`quote_arg`、`command_line`、`CreateProcessW` 带 `CREATE_BREAKAWAY_FROM_JOB` 及 `ERROR_ACCESS_DENIED` 重试）、`launch.rs` + `serve.rs`（`wt.exe` 2.5 s 未响应自动回退 `CREATE_NEW_CONSOLE`、`shells::installed()` 默认 `cmd` 且永不列 `System32\bash.exe`）、`win_main.rs` 替换 `stub_main.rs` 并删除 `tests/unsupported.rs`；`tests/win_serve.rs` 4 项全过（含 `opened_terminal_is_outside_the_job` 模拟服务作业关闭后终端存活并继续响应 `status`）。
- [x] Task 6：`scripts/stage-windows.ps1` 调用 `fetch-conpty.ps1` 并打包校验 `rapp-term.exe`、`conpty.dll`、`OpenConsole.exe` 及 SHA-256。

### 实机手测与跨平台验收（交互桌面 / Mac 互连 / Server 2022 待补）
- [ ] Task 3 交互桌面手测（Windows Terminal 标签页 + 传统 `conhost` 窗口）：Claude Code（打字、中文、粘贴、鼠标、改大小）、vim（方向键、`:q`）、`cmd` 行编辑与历史、PowerShell PSReadLine、各自 Ctrl+C、跑 `ping -t` 时点 ✕ 关窗（2 秒内从列表消失且无残留 `ping.exe`）、开着终端注销。
- [ ] Task 5 交互桌面与服务手测：Mac 控制端新建终端（已有 Windows Terminal 窗口时开新标签页、无窗口时拉起、无 Windows Terminal 的 Server 2022 退回控制台窗口）；同时开三个终端后分别 `rapp-svc ctl restart`、杀掉 `rapp-svc`、模拟升级，三个终端均保持可列可连；⌘T 同目录新建；结束终端后 Windows Terminal 标签页自动关闭。
- [ ] 规格 §15.5 文本终端双向矩阵：Mac 控制端连 Windows 被控端、Windows 控制端连 Mac 被控端逐项核对，并验证 Mac 上 `cargo test -p rapp-term` 测试数只增不减。

### 已知限制（传统控制台窗口 `conhost`）
- 传统 `conhost` 窗口对部分高级终端特性（如真彩/复杂下划线、部分鼠标扩展、OSC 52 剪贴板及 `ESC[8;r;ct` 主动改窗大小）支持有限；无 Windows Terminal 环境下（如 Server 2022）终端会话读写、缩放跟随与清理功能正常，视觉体验以 Windows Terminal 为准。

## Windows 版 D 段（被控端，用户方式）

分支 `feat/windows-host`，计划：`docs/superpowers/plans/2026-11-26-rapp-windows-d-host-user.md`，规格：`docs/superpowers/specs/2026-11-26-rapp-windows-design.md` §5.3、§6、§7.4（用户方式）、§8.1、§10.6、§15.3。

### 已完成（自动化测试与边界检查全部通过）

- [x] Tasks 1–2（跨平台纯 Rust 模块与单测）：`rust/host-windows/src/{keymap,ids,appid,classify,launchplan,compose,scale,scrollmap,cliptypes,roles}.rs`，31 条便携单测全绿（无 `cfg(windows)` / `windows::` / `unsafe`）。
- [x] Tasks 3–10（Windows `Platform` 后端，`rust/host-windows/src/win/`）：
  - `main.rs` + `win/mod.rs`：Per-Monitor-V2 DPI 感知（`SetProcessDpiAwarenessContext`）、COM MTA 初始化、`host_core::run`；非 Windows 输出 `rapp-host: 只支持 Windows` 退出 2。
  - `win/displays.rs` & `win/platform.rs`：多显示器去镜像枚举、主屏置前、FNV-1a 32 显示器 id、四种不可用原因（`no display` / `session disconnected` / `not interactive`，`other user` 留给 F 段）。
  - `win/windows.rs` & `win/apps.rs`：窗口前到后枚举（`DWMWA_EXTENDED_FRAME_BOUNDS`、去系统表面、UWP `ApplicationFrameHost.exe` 子 `CoreWindow` 反查、资源管理器仅 `CabinetWClass`）、版本资源 `FileDescription`/版本号、`App Paths` → 开始菜单 `.lnk` → `PATH` 查找、带 `CREATE_BREAKAWAY_FROM_JOB`（遇 `ERROR_ACCESS_DENIED` 重试）脱离作业启动外部 app。
  - `win/d3d.rs`、`win/dda.rs`、`win/wgc.rs`、`win/capture.rs`：D3D11 硬件适配器优先 + WARP 兜底、8-bit BGRA 桌面复制（含屏幕旋转回正与 1 s 内 5 次自动重建）、逐窗口 Windows.Graphics.Capture（关光标、关黄边框、按需开/2 s 自动关 DDA 菜单与提示裁切、后到前合成 + 面积平均缩放）。
  - `win/input.rs` & `win/ime.rs`：`SendInput` 绝对虚拟桌面坐标、物理扫描码、修饰键同步、UTF-16 跨 20 码元分片代理对缓冲、`PROCESS_QUERY_LIMITED_INFORMATION` + `TokenIntegrityLevel`/`TokenElevation` 管理员窗口预检（用户方式报 `inputBlocked` `by = "elevated"`）、英文布局切换与 `IMC_SETOPENSTATUS` 兜底（绝不安装新布局）。
  - `win/clipboard.rs`：5×20 ms 打开重试、`ExcludeClipboardContentFromMonitorProcessing` / `CanIncludeInClipboardHistory == 0` / `CanUploadToCloudClipboard == 0` 隐私屏蔽、文本/PNG/DIB↔PNG/`CF_HDROP`/HTML Format/RTF 读写与快照恢复（绝不打印剪贴板内容）。
  - `win/uia.rs`、`win/ocr.rs`、`win/lock.rs`：独立 COM MTA 线程 UI Automation 焦点链（遵守 `QueryDeadline`、最多 40 层、只读矩形/类型/密码属性）、`Windows.Media.Ocr`（`zh-Hans` + `en` 缺一即 `Parts.text = None`）、`WTSSessionInfoEx` 锁屏检测、`OpenInputDesktop` 非 `Default` 安全桌面冻结画面与 `consent.exe` 遮挡回报、`LockWorkStation`、`SetThreadExecutionState` 保持唤醒。
  - 实机 `rapp-host-windows.exe version --json` / `check --json` / `list-apps --json` 均返回合法 JSON 且退出 0。
- [x] Task 11（`rapp-service`、`rapp-hub`、`rapp-svc-windows` 与配置参考）：Windows 权限保留 `applications` / `error`、能力报 `desktop: true` 与 `applications`；新增 `--resident <system|user>` 与 `--prelogin`（仅传入时在 `list_apps` 和本地 `status` 输出，macOS/Linux 零新增键；`prelogin` 固定能力；Windows 用户方式下 `autolock` 视为关）；`hub` `apps_event` 转发 `resident` / `prelogin`；`svc-windows` `service_args` 传 `--resident` 与 `--prelogin`；同步更新 `docs/superpowers/specs/2026-11-13-rapp-config-reference.md`。
- [x] Task 12（共用 Dart 文案与测试）：`gui/lib/permissions.dart`（四种 Windows 原因文案、未知原文直出、`missingPermissions` 对 Windows 返回空）、`gui/lib/access_log.dart`、`gui/lib/ui/{main_state,stage,unlock,window_menu,devices_tab,overview_model,overview}.dart`、`gui/lib/pages/local_section.dart`（Windows 本机页显示常驻方式与显示器状态、用户方式隐藏自动锁屏开关、桌面菜单 Windows 专属「发送 Ctrl+Alt+Del」、解锁框「密码或 PIN」、用户方式锁屏无解锁框、`consent.exe` 遮挡引导、登录前卡片文案）；`flutter analyze` 0 问题，新增 `gui/test/windows_host_wordings_test.dart` 及回归套件全绿。
- [x] Task 13（打包与边界测试）：`scripts/stage-windows.ps1` 纳入 `rapp-host-windows` 打包为 `rapp-host.exe` 并自检 `rapp-host.exe version --json`；`rust/host-windows/tests/boundary.rs` 守住全部三条边界规则（§5.3）。

### 规格 §15.3 验收矩阵（用户方式，跳过“只有系统服务方式有”的行）

| 功能 | 状态 | 说明 |
|---|---|---|
| `version` / `check` / `list-apps` / `serve` 命令行与 JSON 事件 | pass | 实机 CLI 已核对；`host-core` 统一输出协议 v16 事件 |
| 权限检查（四种“出不了画面”的原因） | pass（代码与单测） | 正常交互桌面 `screen_recording: true`；无显示器与断开 RDP 待专项机器复核 |
| 整桌面与单应用采集（DDA + 逐窗口 WGC + 合成缩放 + 无光标 + 无黄边） | pass（代码与单测） | 边界与编译单测全绿；待交互桌面 + Mac 实机目视与 4K 30fps CPU 实测 |
| 鼠标、滚轮、按键、Unicode 文本输入与代理对跨片、结束松键 | pass（代码与单测） | `PIXELS_PER_NOTCH = 48.0` 起始值待交互桌面连 Mac 校准 |
| 保持英文输入法与输入法切换 | pass（代码与单测） | 微软拼音/搜狗/微信输入法待交互桌面实测 |
| 点穿保护（`covered`）、关掉遮挡（`dismissCover`）、`appOpened` | pass（代码与单测） | `NEVER_CLOSE` 与 `consent.exe` UAC 遮挡均已覆盖单测 |
| 焦点面板（UIA）、密码框提示（`secureFocus`）、状态规则、OCR | pass（代码与单测） | 40 层/超时/只读隐私边界已测；真实编辑框与密码框待交互桌面手测 |
| 剪贴板同步（文字、图片、文件、HTML、RTF）与粘贴、传输 | pass（实机单测） | 本机实测文字/HTML 往返与快照还原通过；另进程占用超时与多格式待 Mac 互连复核 |
| 锁屏状态、手动 `lock`、会话保持唤醒 | pass（单测） | `stay_awake` 实机通过；用户方式不弹解锁框、隐藏自动锁屏开关 |
| 管理员身份窗口（用户方式） | pass（代码与单测） | 预检 `TokenIntegrityLevel`/`TokenElevation`，返回 `inputBlocked` `by = "elevated"`，画面照出 |
| UAC 安全桌面（用户方式） | pass（代码与单测） | 冻结最后一帧，回报 `covered`（`consent.exe` / `系统确认（UAC）`） |
| 菜单栏镜像 / 远程解锁 / 自动锁屏 / 登录前 / Ctrl+Alt+Del 实发 | 有限制 | 菜单栏非目标；其余四项仅系统服务方式支持（归 F 段） |

### 需人工在交互桌面（`WinSta0\Default`）与 Mac 互连复核的实机项

- [ ] **Task 4 应用与窗口分类校准**：在交互桌面运行 Chrome、VS Code、Notepad、资源管理器、计算器（Store 应用）、Office，核对 `list-apps` 名称与各窗口 `WindowKind` 分类，校准结果回填此节。
- [ ] **Task 5–6 采集与恢复**：真实 Mac 连 Windows 整桌面与多窗口应用（1/3/10 窗），检查被遮挡窗口完整绘出、无鼠标指针、无黄边框、菜单/下拉框 100 ms 内出现、切换分辨率 1 s 内自动恢复、4K 30fps CPU < 40% 单核。
- [ ] **Task 7–10 交互与锁屏/UAC**：1000 字中英+emoji 连发 20 轮、抢前台 50/50、滚轮「滚一屏对一屏」校准 `PIXELS_PER_NOTCH`、提权窗口弹出 `elevated` 提示、UAC 框冻结画面并弹出 `consent.exe` 提示、`rapp-host lock --json` 实锁与本机解锁后 1 s 恢复。
- [ ] **Linux `applications` 既有发现（记给 Linux 会话，按规格 §6.1 本次未改）**：`rust/service/src/workers.rs` 中 `linux` 分支在非 Linux 构建时丢弃 `applications` 字段，保持原样未改动。

## Windows 版 F 段（系统服务）

分支 `feat/windows-service`，计划：`docs/superpowers/plans/2026-11-26-rapp-windows-f-system-service.md`，规格：`docs/superpowers/specs/2026-11-26-rapp-windows-design.md` §7、§5.2、§5.3（边界 3）、§6.6、§6.9、§8.1、§13.2–13.3、§18.2、§18.4。

### 已完成（便携单测 + 普通用户 Windows 集成测试 + 边界检查全部通过）

- [x] Task 1（机主、设置与对端身份）：`rust/svc-windows/src/{settings.rs, peer.rs, pipe.rs, client.rs, user.rs, ctl.rs, main.rs}` — `HKLM\Software\rapp` 64 位视图注册表存取与 `MemoryStore`、`valid_sid`、`may_claim` 10 分钟认领窗口、`Peer` 从命名管道句柄取 SID/会话/PID/镜像、`Access::{OwnerAndSystem, SystemAndInteractive, SystemOnly, User}`、`FILE_FLAG_FIRST_PIPE_INSTANCE`、`PIPE_REJECT_REMOTE_CLIENTS`、`claim-owner` 认领后原子重开管道收紧 ACL。
- [x] Task 2（SCM 系统服务与会话跟随）：`rust/svc-windows/src/{sessions.rs, elevate.rs, guard.rs, service.rs, supervise.rs}` 与 `scripts/test-windows-system.ps1` — 纯函数 `want` / `other_user_at_console`、唯一跨会话拉起模块 `elevate.rs`（严格校验同版本目录 `{rapp-host, rapp-service, rapp-svc}.exe`）、`guard::align` 启动时检查修复安装目录权限、`StartServiceCtrlDispatcherW` / `SESSIONCHANGE` / `STOP` / `SHUTDOWN` 主循环与 20 秒停止收尾。
- [x] Task 3（安全桌面帮手请求）：`rust/svc-windows/src/favours.rs`、`rust/host-windows/src/win/svc.rs`、`rust/host-windows/src/helper/client.rs` — `helper_pipe_ok` 严格校验 `\\.\pipe\rapp-helper.<session>.<pid>.<32 lowercase hex>`，worker 先建管道再请求并校验对端为 SYSTEM 且镜像为同目录 `rapp-host.exe`。
- [x] Task 4（`rapp-host secure-helper`）：`rust/host-windows/src/helper/{proto.rs, server.rs, client.rs}` — `[kind u8][len u32 LE][json <= 64 KiB]` 线协议（`ToHelper::Text` `Debug` 仅印 `<len>`）、基于探针 S1 的 `CreateFileMappingW` 共享内存 + `DuplicateHandle(FILE_MAP_READ)` 只读视图 + 脏矩形拷贝与 `Ack` 背压流控、`OpenInputDesktop` / `SetThreadDesktop` 跟随安全桌面、直接复用本地 `win::{dda, input, windows}`（普通用户启动直接退出 2）。
- [x] Task 5（系统服务方式 worker）：`rust/host-windows/src/win/{capture.rs, input.rs, windows.rs, uia.rs, lock.rs, platform.rs}` — 系统方式下输入经帮手（失败重试一次再回退本地）、管理员窗口四项操作经帮手、整桌面遇非 `Default` 桌面自动切帮手帧、单应用冻结并按 5 s 节流报 `covered / consent.exe`、远程解锁经帮手发送并立即清零密码缓冲、解锁中途管道断开不重放不记日志且回报已锁屏。
- [x] Task 6（Ctrl+Alt+Del 与断开会话接回）：`favours.rs` 的 `check_sas` / `sas`（按完整路径加载 `%SystemRoot%\System32\sas.dll` 调 `SendSAS(FALSE)`）与 `check_reattach` / `reattach`（`other_user_at_console` 时严拒返 `"other user"`，`WTSConnectSessionW` 后 2 s 轮询 `WTSSessionInfoEx` 验证已锁屏，未锁则 `WTSDisconnectSession` 返 `"lock failed"`）；worker 遇 `SessionDisconnected` 先 `reattach` 后立即调 `LockWorkStation`；SAS 失败映射 `inputBlocked { by: "sas" }`，共用 Dart 文案 `这台电脑现在收不到 Ctrl+Alt+Del` 及单测通过。
- [x] Task 7（登录前实例与 `spawn-host`）：`favours.rs` 的 `check_spawn_host` / `spawn_host`（仅接受 SYSTEM 且 `peer.pid == prelogin_pid`、`!occupied`、`args[0] != "secure-helper"`、并发上限 4、`DuplicateHandle` 进程与 stdio 句柄）；`rust/service/src/prelogin.rs` 与 `service` 只读 `--prelogin [--occupied]` 模式（`allowed_config` 穷举字段过滤、零写入机主数据根、关 IPC/同步/自动锁屏/outbox/终端/端口/自检升级、忽略 `RAPP_BIN_DIR` 与配置路径、`--occupied` 零帧拒连并返 `"other user"`）。
- [x] Task 8（边界测试与 §18.2 审计）：`rust/svc-windows/tests/boundary.rs` 自动化守住三条边界规则（`only_elevate_rs_starts_processes_across_sessions`、`helper_server_has_no_file_network_or_process_calls`、`requests_carry_no_identity`）。

### 代码量记录（§18.2 #10）

- `rust/svc-windows/src/*.rs`：**4,350 行**（17 个源文件；无 HTTP 依赖，无额外服务框架 crate，仅复用工作区已有 `windows-sys`、`serde`、`serde_json`、`rapp-net`）。

### §18.2 系统权限审计表（11 行）

| # | 审计条目 | 结论 | 代码位置与验证 |
|---|---|---|---|
| 1 | SYSTEM 身份代码仅三处：`rapp-svc`、`rapp-host secure-helper`、登录前 `rapp-service --prelogin` 及其 `rapp-host` | holds | 全部 SYSTEM 启动仅在 `rust/svc-windows/src/service.rs:321`（`--prelogin`）、`rust/svc-windows/src/favours.rs:251`（`secure-helper`）、`rust/svc-windows/src/favours.rs:444`（`spawn_host`）；机主会话以普通用户令牌启动于 `rust/svc-windows/src/service.rs:290` |
| 2 | `rapp-svc` 启动的程序仅来自自身版本目录、完整路径、不查 PATH | holds | `rust/svc-windows/src/elevate.rs:147-166`（`validate_sibling_exe` 仅允许同目录 `rapp-host.exe` / `rapp-service.exe` / `rapp-svc.exe`，禁止 `..`）；`start_as_user_in_job`（`:494`）与 `start_as_system_in_job`（`:561`）入口强制调用；单测 `start_refuses_a_path_outside_the_version_directory` |
| 3 | 身份与登录会话只从管道对端取，不从消息取 | holds | `rust/svc-windows/src/peer.rs:186`（`peer_of`）；`rust/svc-windows/src/pipe.rs:260` 注入 `&Peer`；自动化测试 `requests_carry_no_identity`（`rust/svc-windows/tests/boundary.rs`）穷举所有 `Request` 变体确认无 `sid`/`user`/`session`/`path`/`exe` 键 |
| 4 | 管道只许该连的人连 | holds | `rust/svc-windows/src/pipe.rs:43-64`（`Access` 显式保护 DACL + `FILE_FLAG_FIRST_PIPE_INSTANCE` + `PIPE_REJECT_REMOTE_CLIENTS`）；单测 `user_pipe_dacl_has_exactly_user_and_system`、`first_instance_flag_refuses_a_second_server`、`remote_clients_are_rejected_by_flag`；SYSTEM 跨用户测试 `another_user_cannot_connect`（`#[ignore]`，由 `scripts/test-windows-system.ps1` 运行） |
| 5 | `spawn-host` 只接受 SYSTEM 登录前实例 | holds | `rust/svc-windows/src/favours.rs:99-121`（`check_spawn_host` 校验 `peer.is_system && prelogin_pid == Some(peer.pid)`）；单测 `spawn_host_table` |
| 6 | 安装目录仅管理员和 SYSTEM 可写 | holds | `rust/svc-windows/src/guard.rs:159`（`align` 检查并修复属主与保护 DACL）；`rust/svc-windows/src/service.rs:627` 每次启动调用并记日志；单测 `guard_detects_user_writable_temp_directory_as_unaligned` 与 `guard_repairs_a_loosened_install_directory`（`#[ignore]`） |
| 7 | 登录前实例不写机主数据根，不执行/加载数据根指到的程序 | holds | `rust/service/src/prelogin.rs:75`（`allowed_config` 穷举字段过滤）、`rust/service/src/lib.rs:338`（`start_prelogin_inner` 仅调 `Config::load_readonly` / `Identity::load_readonly`）；单测 `allowed_config_drops_everything_runnable`、`prelogin_writes_nothing`、`prelogin_ignores_bin_dir_and_config_paths` |
| 8 | 系统方式下升级地址不能被机主程序改掉 | holds | `rust/svc-windows/src/settings.rs:95,444,514`（`UpdateUrl` 存于 `HKLM\Software\rapp`，仅 SYSTEM 与 Administrators 可写）；`allowed_config` 丢弃数据根 `service.json` 的 `update_url`（具体下载前缀校验随 G 段在线升级落地） |
| 9 | 帮手只做采屏、发输入、四项窗口操作，无文件/网络/进程调用，普通用户退出 2 | holds | `rust/host-windows/src/helper/server.rs:416,732`；自动化测试 `helper_server_has_no_file_network_or_process_calls`（`rust/svc-windows/tests/boundary.rs`）与 `secure_helper_run_by_an_ordinary_user_exits_2`（`rust/host-windows/tests/helper_pipe.rs`） |
| 10 | `rapp-svc` 代码量小 | holds | `rust/svc-windows/src/*.rs` 共 4,350 行，零新增第三方 crate |
| 11 | §7.7 五条安全代价写入安装界面与 README | open（归 G / H 段） | 安装向导页与 README Windows 章节在 G / H 段补齐 |

### 规格 §15.3 / §15.5 系统服务专属项验收状态

| 功能 | 状态 | 说明 |
|---|---|---|
| 远程解锁（密码/PIN 经帮手内存传输，不落盘不记日志） | pass（代码与假帮手单测）；待提权实机 | `helper_dying_mid_unlock_reports_locked_and_logs_no_text` 通过；Win11 / Server 2022 10× 实机解锁待提权环境运行 |
| 自动锁屏（`resident == system`） | pass（代码与单测） | `autolock::allowed(true, Some(Resident::System))` 为真，用户方式关闭 |
| 锁屏、UAC 安全桌面画面与点击 | pass（代码与假帮手单测）；待提权实机 | `desktop_target_switches_to_helper_frames_and_back`、`app_target_freezes_and_reports_once_per_5_s` 全绿；实机 S1 回归待提权机器 |
| 管理员身份窗口（输入与移动/缩放/关闭） | pass（代码与单测）；待提权实机 | 系统方式经帮手发送且 `blocked_by` 不再报 `elevated` |
| Ctrl+Alt+Del（`SendSAS` 与拒绝文案） | pass（代码与单测）；待提权实机 | `sas_table` 全绿，`inputBlocked { by: "sas" }` → `这台电脑现在收不到 Ctrl+Alt+Del`（Flutter 单测通过） |
| 远程桌面断开后接回控制台（`reattach`）与别人占用保护 | pass（代码与单测）；待提权+双账户实机 | `reattach_table` 全绿；`other_user_at_console` 严拒不踢人，接回后 2 s 验证锁屏 |
| 开机无人登录前远程登录与自动接力 | pass（代码与单测）；待提权冷启动实机 | `want_table`、`spawn_host_table`、5 条 `prelogin` 集成测试全绿；冷启动/自动登录/网络盘数据根待提权实机验收 |

### 需在具备管理员权限的测试机/VM 上执行的项（当前机器 W11-L 为标准非管理员账户）

- [ ] 以管理员身份在测试机/VM 上运行 `scripts/test-windows-system.ps1` 验证全部 `#[ignore]` SYSTEM 集成测试（`another_user_cannot_connect`、`guard_repairs_a_loosened_install_directory`、`helper_request_from_another_program_of_the_owner_is_refused`、`lock_screen_frame_is_not_black`）。
- [ ] 从 Mac 控制端完成 Tasks 5–7 人工实机验收（Win11 与 Server 2022 解锁 10×、错密码、UAC 整桌面点击与单应用遮挡提示、管理员 PowerShell 窗口四项操作、RDP 断开接回、他人在控制台零帧 `other user`、冷启动登录前接力），并按 §18.4 #3 扫描 `%ProgramData%\rapp\logs\` 与 `%LOCALAPPDATA%\rapp\logs\` 确认无测试密码和输入文本。

## Windows 版 G 段（安装和升级）

分支 `feat/windows-install`，计划：`docs/superpowers/plans/2026-11-26-rapp-windows-g-install-upgrade.md`，规格：`docs/superpowers/specs/2026-11-26-rapp-windows-design.md` §5.1、§7.7、§12、§13.1–13.4、§14.3（第 4–5 步）、§15.7、§18.2 #8、§18.5。

### 钉死的外部工具与随包组件版本

| 组件 | 版本 | SHA-256 | 许可证 / 来源 |
|---|---|---|---|
| Inno Setup | `6.4.3` | `f3c42116542c4cc57263c5ba6c4feabfc49fe771f2f98a79d2f7628b8762723b`（`innosetup-6.4.3.exe`） | Inno Setup License；`scripts/fetch-innosetup.ps1` 便携解压（`/PORTABLE=1`，无管理员/无注册表写入） |
| ConPTY | `1.25.261109001` | `conpty.dll`: `e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492`；`OpenConsole.exe`: `b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775` | MIT（`LICENSE.ConPTY.txt` 随包分发） |

### 已完成（Task 1–7：自动化测试、边界测试、本地发包与自检全部通过）

- [x] Task 1（`rapp-update` 平台键与 Windows 升级包校验）：`rust/update/src/{lib.rs,runner.rs,fetch.rs,winpkg.rs}`、`rust/update/examples/check_manifest.rs`、`scripts/lib/release.sh`、`scripts/package-macos.sh` — `MACOS_PLATFORM` / `WINDOWS_PLATFORM` / `WINDOWS_URL` / `parse_manifest_for`、Windows 下 `GetSystemDirectoryW` 定位 `<System32>\{curl,tar}.exe` 与 `GetDiskFreeSpaceExW`、`winpkg::{package_name,site_of,address_allowed,REQUIRED,unpack}`（11 项当前文件，注释标注 H 段补入 `rapp-speech.exe`），`write_manifest` 兼容 `macos-arm64` 逐字节不变。
- [x] Task 2（`rapp-svc install` / `uninstall`）：`rust/svc-windows/src/{install.rs,system.rs,shortcut.rs,main.rs,settings.rs}`、`scripts/export-windows-state.ps1` — 规格 §12.2 全部项目经 `System` trait 实现幂等 `apply` / `undo` / `check`、无损保留 `REG_EXPAND_SZ` 与末尾 `;` 的 `PATH` 读写 + `WM_SETTINGCHANGE`、SCM 服务与失败重启策略、`%SystemRoot%\System32\netsh.exe` 防火墙规则、`SoftwareSASGeneration` 保存/精确还原、仅 `shortcut.rs` 使用 `windows =0.61.3`（`Win32_Foundation`、`Win32_System_Com`、`Win32_UI_Shell`）写开始菜单 `.lnk`、`--list-terminals` / `--end-terminals`（默认退出 3 不动系统）。
- [x] Task 3（Inno Setup 安装脚本）：`installer/windows/rapp.iss`、`scripts/fetch-innosetup.ps1` — 仅解压 `app-<version>\` 与写 `.complete`，前置检查 Build ≥ 20348 / `explorer.exe` / x64 / 静默系统方式缺 `/OWNER` 退出码 2，模式页列出 §7.7 全部五条安全代价，卸载前列运行中终端并提示保留数据位置，零 `[Registry]` / `[Icons]` / `[INI]` 与零系统配置调用。
- [x] Task 4（`rapp-svc` `fetch-update`）：`rust/svc-windows/src/{proto.rs,switch.rs,update.rs,service.rs,user.rs}` — `Status` 新增可选 `update` / `previous` / `update_url`，严格 `version_ok`、`address_allowed`、单任务后台下载与进度上报、系统方式 `guard::align`、`WinVerifyTrust` + `CryptQueryObject` 签名者校验与 `signer_decision`。
- [x] Task 5（切换、`take-over`、`align` 与回退）：`rust/svc-windows/src/{switch.rs,update.rs,service.rs,user.rs,main.rs,client.rs,layout.rs}` — `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` 原子写 `current` / `switch.json`，占用中的 `bin\rapp.exe` 改名 `.old-<n>` 挪开，30 s 健康检查失败自动 `undo_plan` 回退并记入 `failed`，`align` 启动对齐 + `interrupted_at_every_step` 断电前缀测试全过。
- [x] Task 6（`rapp-service` Windows 升级通道与登录前自动升级）：`rust/service/src/{lib.rs,main.rs,update.rs,update_win.rs}`、`rust/svc-windows/src/{favours.rs,update.rs,service.rs}`、`rust/testkit/tests/update_win.rs`、`docs/superpowers/specs/2026-11-13-rapp-config-reference.md` — `Switcher` / `PipeSwitcher`、`GetLastInputInfo`、`read_procs_win`、Windows 下忽略 `service.json` `update_url`、登录前定时检查（只读机主 `service.json` 的 `auto_update` 布尔值，上限 64 KiB），44 条既有 macOS 更新测试全部绿灯。
- [x] Task 7（打包、自检与边界测试）：`scripts/{package-windows.ps1,test-windows-package.ps1,test-windows-install.ps1,check-windows.ps1}`、`rust/svc-windows/tests/boundary.rs` 新增 3 条边界测试（6/6 全过）；本机实打 `0.15.74` 发行包至 `E:\git\rapp\.build\windows-dist` 并通过 10/10 项自检（静态 `/MT` 零 VC++ 动态依赖，System32 `tar.exe` 打包/解包与 `FILES.sha256`、`SHA256SUMS`、`latest.json`、`BUILD-INFO.json` 全过）。

### 规格 §15.7 验收矩阵（安装、升级、数据）

| 功能 | 状态 | 说明 |
|---|---|---|
| 安装包（一个 `setup.exe`，两种方式） | pass（构建与脚本）；待洁净 VM 实装 | `rapp-0.15.74-windows-x64-setup.exe`（21.3 MB）由 Inno Setup 6.4.3 编出；`test-windows-install.ps1` 待 VM 跑 |
| 命令行 `rapp`（`bin\rapp.exe` 进 PATH） | pass（单测与打包）；待 VM 实装 | `path_table` 覆盖 `REG_EXPAND_SZ`、引号、大小写、末尾 `;` 逐字节往返 |
| 在线升级：自动、手动、回退、有会话时等一等 | pass（代码与集成测试）；待 VM 实测 | `update_win.rs` 6 条集成测试 + `switch.rs` 全套测试全过 |
| `rapp update` 转给 `rapp-svc` | pass（代码与集成测试） | `PipeSwitcher` 走命名管道 `FetchUpdate` / `ApplyUpdate` / `Rollback` |
| 升级不结束文本终端 | pass（代码与单测） | `read_procs_win` 放行 `rapp-term.exe`；终端脱离 `rapp-svc` 作业（探针 T5/S4） |
| 卸载按 §12.2 逐项还原并保留数据 | pass（`FakeSystem` 单测）；待 VM 导出比对 | `install_then_uninstall_leaves_fake_system_equal`、`uninstall_refuses_with_terminals_unless_told` 全过 |
| 代码签名（证书到位前跳过） | pass | `RAPP_SIGN_THUMBPRINT` 未设时跳过并记 `signed: false`，欢迎页提示「未签名」 |
| 包自检纳入 Windows 门禁第 4 步 | pass | `scripts/check-windows.ps1 -Build` 调用 `package-windows.ps1` + `test-windows-package.ps1` |

### 审计核对（§18.5 与 §18.2 #8）

| 条目 | 结论 | 文件与行号 / 说明 |
|---|---|---|
| §18.2 #8：系统方式下升级地址不能被机主程序改掉 | **holds** | `rust/svc-windows/src/settings.rs:536,605`（`HKLM\Software\rapp\UpdateUrl` 保护 DACL 仅 SYSTEM/Admins 可写）；`rust/svc-windows/src/update.rs:90,221`（强制 `winpkg::address_allowed` 前缀/同源校验）；`rust/service/src/update.rs:430`（有 `Switcher` 时不读 `service.json` 的 `update_url`）；测试 `config_update_url_is_ignored_with_a_switcher`、`fetch_refuses_a_foreign_package_address` |
| §18.2 #11：§7.7 五条安全代价写入安装界面（README 留 H 段） | **holds（安装界面）** | `installer/windows/rapp.iss:179-186` 完整列出 §7.7 五条安全代价（README 留 H 段首发） |
| §18.5 #1：安装改动与 §12.2 表一致，不多不少 | **holds（代码与 `FakeSystem`；待 VM 导出核对）** | `rust/svc-windows/src/install.rs:64-87` 与 `installer/windows/rapp.iss`（边界测试 `inno_script_changes_no_system_setting` 证明 `.iss` 零系统设置改动）；VM 前后导出比对脚本：`scripts/export-windows-state.ps1`、`scripts/test-windows-install.ps1` |
| §18.5 #2：卸载还原全部系统设置并保留数据 | **holds（代码与 `FakeSystem`；待 VM 导出核对）** | `rust/svc-windows/src/install.rs:365-431`（`undo` 逆序还原含 `SoftwareSASGeneration` 与 `PATH` 类型，不动数据根/`%APPDATA%\rapp`/日志/凭据管理器）；单测 `install_then_uninstall_leaves_fake_system_equal`、`sas_policy_restores_absence_and_value` |
| §18.5 #3–#4：发版不抢 Latest / 不撞版本号 | **N/A（归 H 段首发）** | 本阶段不打 tag、不推送、不上传 Release；仅输出至 `.build\windows-dist\` |
| §18.5 #5–#6（包自检、依赖钉死与许可证） | **holds** | `scripts/test-windows-package.ps1` 10/10 项全过（含版本号、协议号 v16、`FILES.sha256`、`SHA256SUMS`、`latest.json`、`LICENSE.ConPTY.txt`、零 `.pdb`/`.ilk`/`.exp`/`.lib`）；`rust/Cargo.lock` 与 `gui/pubspec.lock` 锁定依赖；新增依赖 `windows =0.61.3`（MIT/Apache-2.0，仅 `shortcut.rs`）与内部 crate `rapp-update` |

### 需在洁净 VM 快照上运行的验收项（切勿在日常工作机上执行）

- [ ] 在 Windows 11 与 Windows Server 2022 洁净 VM 快照上以管理员与普通用户分别运行 `scripts/test-windows-install.ps1 -ConfirmVM`，确认系统/用户双方式安装、升级、回退、坏版本 30 s 自动回退、终端存活及卸载前后 `export-windows-state.ps1` 差异为空。
- [ ] 在 VM 上实测交互安装（标准用户提权用另一管理员账户密码安装，核对 `claim-owner` 记下的机主为发起安装的标准用户）、登录前无人登录冷启动自动升级、以及 Build < 20348 拒绝提示。




## Linux 0.15.74 版本跟随对齐与发布（2026-11-29）

- [x] 严格遵循版本号跟随规则（不抢先递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.74](https://github.com/wizlijun/rapp/releases/tag/v0.15.74) GitHub Release（保留原有 macOS `.pkg`、`.zip`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 macOS `0.15.67`–`0.15.74`（快捷区平台 UI 字体与粗线手绘回车/方向键图标、`Ctrl` 文案、三字最小常用语宽度；总览本机列「终端」卡片与 `term_watch`/`term_open`/`term_front`；hub 256 KiB 余力长回复不断连接；`rapp emit` 与 `RAPP_TERM`；手机 V1b/V1c 与终端 `reply` 能力；`speech-wx` 21 crate 工作区编译；以及 Hyprland 上经 `systemd-inhibit --what=idle:sleep` 保持唤醒的「不锁屏」卡片与折叠竖条标记）：在 `scripts/linux/rapp` 补齐 `emit` 子命令转发至 `rapp-cli`（同步扩充 `scripts/test-linux-launcher.py`），在 `gui/test/ui/overview_test.dart` 补充 Linux 桌面端本机列 `LocalTerms`（不可点击行）+ `NoLockCard`（无 Mac 合盖提示、折叠竖条 `column-local-no-lock` 标记）回归用例，并更新 `scripts/test-linux-bundle.py` 端到端校验 `reply: True` 能力、`rapp emit done/clear --json`、`term_front` 与 `set_no_lock` IPC；全工作区 21 个 crate `clippy -- -D warnings`、核心 Rust 集成测试与 Flutter 4,455 项测试全部通过。
- [x] `v0.15.74`（源码 `607200c9`）双格式包逐字节对比（42 文件 / 15 个 ELF）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含解锁状态下 Hyprland 实时桌面 QUIC 抓屏）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.74` 全部 6 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-28-linux-01574-parity.md`。

## 首次打开不强制填接入点和 key（2026-11-29，规格 `docs/superpowers/specs/2026-11-29-rapp-lan-first-launch-design.md`）

- [x] 去掉 iPhone / iPad / 安卓启动时的接入页；没有设备时全景和手机首页显示「还没有设备」卡片；设置→本机「设置接入 / 修改接入」。

### 实机检查

- [ ] 1. 新装（或清掉数据）的 iPhone：打开直接到首页，看到「还没有设备」，不出现接入页。
- [ ] 2. 同一 Wi-Fi 下点「添加设备」，填 Mac 的 ID@IP 和密码：能连上，卡片消失，设备出现在「设备」里。
- [ ] 3. iPad、安卓平板同 1–2（平板是全景 + 侧栏「设备」打开添加表单）。
- [ ] 4. 卡片上「设置接入点和 key」：填好后回到原处，「跨网络」那一行消失；远端设备出现在列表里。
- [ ] 5. 设置→本机：没 key 时按钮叫「设置接入」，填过后叫「修改接入」。
- [ ] 6. 已经填过 key 的老用户升级后：什么都不变，不出现卡片（有设备时）。
- [ ] 7. 打开瞬间不闪卡片（设备列表还没回来时）。

## 安卓手机对齐和平板切换（feat/android-phone，对照表和折叠屏记录在 `docs/superpowers/measurements/2026-11-29-android-phone-parity.md`）

- [x] 安卓手机外壳对齐 iPhone；手机和平板界面加手动切换（手机横持/外屏横着时「⊞ 平板」，平板界面「▯ 手机」），开合折叠屏跟着自动切；矮窗口（手机横持）平板界面不溢出，键盘弹出时菜单和弹框可滚动。

不在这次修的（iOS 和安卓同一份代码，或者要动 Rust、要产品定）：

- [ ] 会话里面顶上钉住的等你卡片是半透明的：`PhoneCard` 的等你底色用 `t.tint`，三套主题里都是半透明（alpha .13–.17），阅读的字从卡片底下透出来。要么在 `tint` 下面先垫一层 `panel`，要么给 token 加一个不透明的等你底色。
- [ ] 添加设备填错 ID 时提示是英文 `bad id "x", want 9 digits`（`rust/net/src/addr.rs`）；空着点提交没有任何提示。要中文、要在空着时也说一句。
- [ ] 手机首页标题「N 件等你」把做完和资源行也算进去，合上落点只数等你类：口径要不要统一，产品定（折叠屏那节第 2 条也记了）。
- [ ] 640x360 横持的小手机点「平板」：概览四个状态格放不下，最右一格被裁掉一截（测试里没有溢出报错，模拟器 small-36 截图能看到）。要改成能换行或能滚动，算一块新界面，这次不做。
- [ ] 360 高的横持手机，键盘约 260 高时：解锁框和会话标注框只剩按钮和十来像素的输入框，要往上滚才看得到整个框。现在不溢出、能滚，但不好用；要不要在这种高度下换个样子（比如去掉标题、整块随键盘贴顶），产品定。

### 真机检查

- [ ] 1. 按住说话、滑到取消、滑到编辑、AI 整理卡片（模拟器没有识别器）。
- [ ] 2. 远程画面两指捏合放大，「还原」回到原大小。
- [ ] 3. 解锁密码框：锁着的设备弹框、输对能进、输错有提示。
- [ ] 4. 连着中心服务时：设置页「中心服务」显示连上，首页卡片来自中心服务。
- [ ] 5. 一台普通安卓手机上走一遍：首页、卡片（按住允许、撤不回两次确认）、会话里面、返回键每层退一步、软键盘不挤内容、助理页输入框在键盘上面、输入法拼词时点发送能立刻发出。
- [ ] 6. 三星「设置→显示→在外屏上继续使用应用」：没开时合上，App 被收到后台；开了才接到外屏。两种都看。
- [ ] 7. 三星键盘的语音键、DeX、弹出视图（小窗）：各开一次，界面不错乱。
- [ ] 8. 真机内外屏的实际逻辑尺寸：短边是否落在 600 的两边（内屏 ≥ 600，外屏 < 600）。
- [ ] 9. 矮窗口（手机横持）软键盘弹出时：「打开应用▾」菜单、「远程电脑已锁屏」解锁框、会话标注框都能滚动，输入框和按钮不被挡住。
- [ ] 10. 三星折叠屏：展开 → 点「平板」→ 合上再展开，手动选的平板还在不在？（模拟器上开合会让 App 先暂停再恢复，恢复时会清掉手动选择，所以这条模拟器看不准。）
- [ ] 11. 三星折叠屏真机合上再打开时，App 是不是也先暂停再恢复（模拟器是这样）。是的话第 10 条手动选的平板会被清掉。
- [ ] 12. 一台普通安卓手机：横持点「⊞ 平板」进平板界面，再点「▯ 手机」回来；各走一遍，再开合（或转屏）一次，看界面是否跟着变。
- [ ] 13. 拼音输入法把拼音留在输入框里拼（带下划线、还没选字）时点「发送」：发出去的是拼音字母本身。在真机上用几种常见拼音键盘看一遍，这样能不能接受。

### 给用户的提醒

- iPhone 需求 F2「普通 iPhone 横持是手机形态」后面要补一句：横持时可以点「⊞ 平板」手动进平板界面。该文件未提交，这次没改。
- 安卓平板设计 §2.2「手机不验收」已过时：安卓手机现在有对照表，要验收。

## 直打（收起留键盘）实机检查（分支 `feat/direct-keyboard`，规格 `docs/superpowers/specs/2026-11-29-rapp-direct-keyboard-design.md` §8）

- [ ] 1. iPad 串流窗口：输入 → 收起 → 键盘还在，按钮读「收键盘」；打 `hello`，远端出现 `hello`，没有首字母大写。
- [ ] 2. 同上，再点「收键盘」：键盘下去，按钮回「输入」。
- [ ] 3. 文本终端：输入 → 收起 → 打 `ls -la⏎`，命令执行，光标行在键盘上方。
- [ ] 4. 直打时快捷区点 ⌃ 再按 c：终端收到 Ctrl-C。点 ⌘ 再按 t：新开一个终端。
- [ ] 5. 远端密码框：直打能输入密码。
- [ ] 6. 退格单击、长按连删：远端删的个数对得上。
- [ ] 7. iPad 用键盘自己的收键盘键：直打结束，按钮回「输入」。
- [ ] 8. 接着蓝牙键盘：收起一下就到关。
- [ ] 9. 安卓平板（Gboard，以及另一款输入法）：1、3、6 不出现重复字符、重复退格。
- [ ] 10. iPhone 手机界面：回复栏的「收起」也分两下；终端在「阅读」视图时，进直打会自动切到「看原样」。
- [ ] 11. 直打中切到另一个会话：新会话不在直打，键盘下去。
- [ ] 12. 地球键切到拼音打「你好」上屏：远端收到「你好」整段。
- [ ] 13. 安卓返回键：写字板开着时按返回，写字板直接收掉，不进直打。
- [ ] 14. iPad 接着蓝牙键盘放 30 秒不按，再「输入」→「收起」：还是一下到关。

### 后续

- `hardwareKeyboard()` 的现有调用方要不要改用新信号

### 实机要留意

- iOS 上按 ⏎ 可能只走 performAction(newline)，要看回车有没有发出去。
- 安卓有的输入法按 ⏎ 会同时给按键、动作和文字改动，要看回车会不会发两次。
- 写字板不能用的时候（composerAllowed 为 false）进直打，看不见的输入框不会挂上，要看这时「收起」的表现。
- 「全部发送」之后写字板收起，直打也跟着结束，要看这样合不合理。
- 没放大的终端在键盘弹起时整体上推、露出光标行（写字板开着时也这样）；从上推的状态开始双指缩放，画面可能跳一下。
- 安卓 Gboard 编辑面板的方向键、Tab 在直打时的表现。
- 直打时打开「命令▾」「常用语▾」、长按常用语，关掉以后键盘和直打还在。
- Claude Code（隐藏光标）的输入行在键盘弹起时被推上来。
- 直打时从「常用语▾」「命令▾」点「设置…」：进设置页后直打结束、键盘收起，在设置页打字不会发到远端。

## 安卓和 iOS 的差距（审计 `docs/superpowers/measurements/2026-11-30-android-ios-gap-audit.md`，修复分支 `fix/android-ios-gaps`）

这次修了 5 个小的：接管提示带 `host says: ` 前缀（Rust 会话库，Linux 同受益）、会话时左右边缘中间 200dp 不给返回手势、同一网络换接口/网关也报 `pathChanged`、识别语言跟系统（中文优先）、语音「编辑」后也弹语言提示。

实机检查：
- [ ] 被另一台设备接管：安卓手机上显示「这个窗口在 X 上打开了」，按钮是「拿回来」；远端关掉 app 显示「远端关闭了 app」。Linux 上同样看一遍。
- [ ] 手势导航的手机上进会话：从左右边缘中间一段往里拖，拖的是画面（选文字、拖窗口），不返回；从边缘上部或下部往里滑，照常回全景；回到全景后边缘中间也能返回。
- [ ] 横竖屏切换、弹出键盘、进出全屏后，上一条照样成立（排除区跟着画面大小走）。
- [ ] 同一个 Wi-Fi 下换一个热点（或路由器换网关）、开关 VPN：会话很快恢复，不用等探测超时。日志里看 `pathChanged` 只在真换了时来，平时不刷。
- [ ] 系统语言只有英文的手机：语音按钮出现，按英文识别，提示是「识别语言跟随系统…」。系统语言是英文、下面还有中文的手机：仍按中文识别。
- [ ] 繁体中文系统：按 `cmn-Hant-TW` 识别，日志里 `language cmn-Hant-TW`。

还没做的差距（大）：
- [x] 国内大多数安卓机没有可用的系统中文识别，语音按钮不出现，AI 整理和语音学习跟着没有。已对齐 macOS/iOS 正式版：安卓正式版默认带微信离线引擎（`SpeechHostAuto`，模型未就绪或无 dotprod 时自动回退系统识别，仅非计费 Wi-Fi 按需下载、不进 APK、保留应用内更新，`RAPP_SPEECH=system` 作退路）。
- [ ] 安卓没有内置中文输入法：写作版不会自动切中文，实体键盘打中文靠系统输入法（审计第 1 节第 2 条）。
- [ ] 捏合放大后局部串流外面没有底图，露空白、点那里不算点在画面上（审计第 1 节第 3 条；先看实机 1964 那条有多明显）。

没查清的：
- [x] 华为、小米、荣耀按应用关掉联网时 rApp 会怎样（安卓已对齐 iOS 实现 `rapp/android` `net` 探测 + `ConnectivityManager` 权限/限制检查，被系统或厂商防火墙拦截时弹「没有网络权限」与「设置」入口，纯局域网超时不误拦）。
- [ ] iOS 的 Swift 会话层修过的几十个问题，只对照了 hello 顺序和断开原因两条；其余要逐个和 Rust 会话库对照，回前台慢（1768、1769）可能在这里。

## 安卓实体键盘用内置输入法（分支 `feat/android-rime`，规格 `docs/superpowers/specs/2026-11-30-rapp-android-rime-ime-design.md`）

接实体键盘时，写作版里的按键交给内置的雾凇拼音，系统输入法（豆包、微信）不弹任何东西；开关在「全局设置」的「实体键盘用内置输入法」，默认开。

模拟器（实体键盘 + 豆包）上看过：画面上直接打字是英文进终端；写作版里 `nihao` 出「你好」候选、豆包不弹（`mInputShown=false`）；空格上屏、数字选字、退格改组字；回车发送并收起写作版。顺带修了一个 main 上就有的问题：写作版收起后实体键盘的按键没回到终端，要先点一下画面（`term_stage` 跟着写作版收起取回焦点，有测试）。

模拟器上又看过（规格 §7，豆包和微信输入法各走一遍）：方向键在组字里移动、按住连发、Esc 清组字、单按 Shift 切中英（标记跟着变）；冷启动后在画面上飞快打 `nihao`，字母全进组字、顺序对；「系」「内」来回切（「系」时系统输入法照旧接管，切回「内」它就收起）；全局开关关掉后和以前一样；组字时按 Home 再回来，组的字按原字母上屏；`rq` 出今天的日期；发送收起后实体键盘打字直接进终端。

这一轮顺带修了两个问题：
- 冷启动后的第一个按键：Android 只沿焦点链走「输入法前」这一趟，冷启动时窗口里没有焦点，第一个字母绕过内置输入法当英文进去了（`n` + `ihao` 组字）。`PreImeFrame` 现在也在普通分发里接住没走过那一趟的实体键（`465ca6bb`）。
- 写作版重建时丢字（main 上就有，不只安卓）：切后台时舞台重建，新写作版先接上、旧的后放手，旧编辑器里最近 1 秒打的字（包括切后台时上屏的组字）没读进草稿。`ComposerModel.attach` 现在先放开旧的、读它的字（`cac19d2e`，有测试）。

真机（荣耀平板，接实体键盘）：
- [ ] 上面第 1、2、3、5、6 条（规格 §7 编号）再看一遍。
- [ ] 不接键盘时软键盘打字和「发送」不变（模拟器上不能用 adb 按键冒充软键盘，留给真机）。
- [ ] 终端画面上飞快连打 `nihao`：首字母之后的几个字母都进组字、顺序对，没有英文字母漏在前面（评审 M1：编辑区拿焦点到原生收到 `active` 之间有一次通道往返的空档；真出现就让插件先缓存这段的按键）。
- [ ] 首次部署要多久，装好后引擎占多少内存，记下数字。
- [ ] APK 大了多少。

## 被控端密码登录（分支 `feat/device-password`）

被控电脑（A）现在要求新设备第一次登录时输入 A 自己的密码；A 改密码会清空已登录名单并断开所有连接。

实机检查：
- [ ] ① 新手机（或没连过的设备）加这台电脑：弹「需要密码」，输错提示「密码不对」，输对后进入。
- [ ] ② 升级后，已连过的设备不用输密码，直接连上。
- [ ] ③ 在电脑上改密码：iPhone、安卓、另一台 Mac 立刻断开，显示「需要密码」或「对方改了密码，请重新输入」；输新密码后恢复。
- [ ] ④ 在「修改密码」里原样确认（新密码和旧的一样）：不断任何人的连接。
- [ ] ⑤ 端口共享：改密码后设备名暂时为空，重新登录后恢复。
- [ ] ⑥ 只用 `ID@IP` 加的主机，能点「输入密码」登录。
- [ ] ⑦ 被踢的转发会话：电脑改密码时，手机正开着一个经中心服务转发的会话。看它显示「需要密码」并有「输入密码」，还是停在「对方离线，上线后自动连」没有按钮（后者是缺陷，要记下来）。
- [ ] ⑧ 连输错 10 次后被锁 10 分钟：期间输对也提示「密码不对」；已登录过的设备不受影响；电脑的日志里有一条锁定的警告（`password_locked`）。
- [ ] ⑨ 手机首页卡片「X 需要密码」点「输入密码」能登录；设备页的「输入密码」同样能登录；点「需要密码」的会话卡片也弹出输入框。
- [ ] ⑩ 各处「输入密码」入口都在：设备页、「打开应用」菜单、舞台、手机会话页，点开都是同一个输入框。
- [ ] ⑪ 「修改密码」对话框里有提示：已登录的设备会被断开。
- [ ] ⑫ 把电脑上的 paired.json 弄成读不出来（改权限或写坏）：本机显示「已登录设备的记录读不出来，暂时只凭密钥放行」，恢复后提示消失。
- [ ] ⑬ 只走中转的手机（离开局域网）：电脑改密码后，几秒内设备页显示「需要密码」和「输入密码」，不显示「在线」；输对后立刻恢复在线。
- [ ] ⑭ 直连时电脑改密码：会话显示「对方改了密码，请重新输入」；同一台电脑上开着的几个会话，输一次密码全部自动重连。

后续（终审留下的小问题，不挡合并）：
- [ ] 改密码时本机自己的 hub 连接也被断开一下（close_all 不区分本机）。
- [ ] 中转路径的 `login_host` 不保存指纹、不清旧版存的密码。
- [ ] 老版本 B 每 30 秒重试，A 的访问日志里会反复出现拒绝记录。
- [ ] 会话正等对方上线（对方离线、hub 的 watch 在跑）时，A 的密码拒绝不会经 presence 报成离线+原因：presence 跳过有 watch 的主机，watch 只报在线（早于本分支）。
- [ ] `kicked()` 没按登录代数把关：踢掉的消息若晚于用户输完密码才读到，会把主机又标成「需要密码」（实际几乎不会，再输一次即可）；可在流打开时记下代数传给 `kicked`。

## 安卓微信版实机检查（分支 `feat/android-wx`，规格 `docs/superpowers/specs/2026-11-30-rapp-android-wx-asr-design.md`）

模拟器上下载、加载、取消、连按、没有「版本与升级」、不支持 dotprod 的提示都过了；模拟器的麦克风只给全零，识别出字要在真机上看。

- [ ] 速度：说一句 5 秒左右的中文，记第一段字出来的时间（日志 `rapp: voice: first …ms`）和松手到整句出来的时间（`voice wx: … final decoded in …ms`）
- [ ] 发热：连续按住说话 5 分钟，手机背面温度和掉电
- [ ] 内存：模型加载后 App 的内存（`adb shell dumpsys meminfo com.rapphub.rapp` 的 TOTAL PSS），切到后台再回来模型还在不在
- [ ] 不支持 dotprod 的手机（ARMv8.0，如骁龙 835 以前）：按住说话提示「这台手机跑不了离线语音模型」，App 不崩
- [ ] 覆盖安装：正式包上装微信版（同一把签名），设备、设置、接入都还在；再装回正式包也一样

## Windows `0.15.78` macOS 变更对齐核查与 Phase H（非语音/非内置输入法，2026-11-30）

核查 `0.15.67` → `0.15.78`（含 `e087a89e..61badd85`）非语音/非内置输入法变更与 Plan H 任务（排除 `rapp-speech.exe` 语音输入与内置/Sumi 输入法 G3，Windows 上保持 `PlatformCaps.speechReady = false` 且 `winpkg::REQUIRED` 不含 `rapp-speech.exe`）：

- [x] **「不锁屏」（`no_lock` / `stay-awake`）**：在 `rust/host-windows/src/win/{lock,mod}.rs` 实现 `rapp-host stay-awake [--json]`（Win32 `SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)` 保持唤醒至 stdin EOF 并恢复 `ES_CONTINUOUS`，`unsafe` 严格保留在 `src/win/`）；在 `rust/service/src/no_lock.rs` 开启 Windows 支持并调用 `rapp-host.exe stay-awake --json`；补充 `win_platform`、`no_lock` 与 `overview_test`（`TargetPlatform.windows`）测试。
- [x] **`rapp emit`、`RAPP_TERM`、`reply` 能力与 `term_front`**：确认 `RAPP_TERM` 已由 ConPTY `holder.rs` 注入且 `rapp emit` 已接入；将 `rust/service/src/workers.rs` 中 `reply_capable` 扩展至 `cfg!(any(unix, windows))`；在 `rust/term/src/pty/{console_win,launch}.rs` 实现 Windows `term_front`（记录 `hwnd:0x...` 并将控制台或 Windows Terminal 提至前台），在 `gui/lib/ui/{overview,local_terms}.dart` 开启 Windows 本机终端点击切前台。
- [x] **`0.15.75–0.15.78` 共享特性与 Windows runner / 安装器对齐**：审计 `lan-first-launch`、`WorkerSessionPort`/`SessionHost`、`dropTextures`、`direct-keyboard`、`hub` pause/quiet、`logs` backoff、`open app` focus；确认均已兼容 Windows；在 `gui/windows/runner/desktop_channel.cpp` 补齐 `rapp/windows` 的 `init` 方法返回 `true`（避免 `MissingPluginException`）；在 `installer/windows/rapp.iss` 将 `RunCaptured` 的 `WorkingDir` 设为 `ExtractFileDir(Exe)`（避免 `take-over` 占用 Inno 临时目录）。
- [x] **Plan H Task 3（任务栏 `AppUserModel.ID`）**：在 `rust/svc-windows/src/shortcut.rs` 通过 `IPropertyStore` 为开始菜单 `.lnk` 写入 `System.AppUserModel.ID = com.rapp.gui`，并添加回读测试验证。
- [x] **Plan H Task 4（`gui/lib/**` 文案审计）**：全量审计 `Mac`/`macOS`/`访达`/`终端`/`⌘`/`⌥`/`系统设置`/`钥匙串`/`菜单栏`/`Dock`/`launchd`/`.app`/`pkg`，修正 `local_section.dart` 非 macOS 自动锁屏副标题（`这台电脑`）及 `voice_hotkey.dart`/`side_panel.dart` Windows 快捷键修饰键文案（`Alt`/`Ctrl`/`Shift`/`Win`），保持 macOS 文案逐字不变，且 `gui/lib/` 新增零处 `Platform.isWindows`。
- [x] **Plan H Task 7 Step 2（官网下载与 README）**：更新 `website/releases.mjs`（匹配 `rapp-*-windows-x64-setup.exe`）、`website/app.js`（Windows x64 按钮与未签名三语提示）、`website/releases.test.mjs`（13/13 通过），以及 `README.md`、`README.zh-CN.md`（Windows 11 / Server 2022 x64 双模式安装、§7.7 五项代价、静默参数、§15.9 已知限制与 ConPTY 致谢）；未改动 `website/releases.json` 或发布。
- [x] **修复 Windows 门禁残余测试失败**：`rust/testkit/tests/service.rs`（自动锁屏用例在 Windows 使用 `Resident::System` 对齐 §6.9）、`rust/wire/src/identity.rs`（`take_over_stale` 唯一序号与 Windows 重命名短暂重试）、`rust/testkit/tests/{forward,host_session}.rs`（适配 Windows 15.625ms 时钟粒度与调试模式量化耗时）、`gui/test/{phone/assistant,android_update,permissions_panel,local_section}_test.dart`（清理异步磁盘句柄、Windows `attrib +R/-R` 与并发回环等待）。
- 验证：`cargo clippy --workspace --all-targets --exclude ... -- -D warnings` 0 警告；`cargo test --workspace --exclude ... --no-fail-fast` 148 套件 1,884 通过 / 0 失败（含全部 `boundary` 测试）；`flutter analyze` 0 问题；`flutter test` 4,805 通过 / 0 失败 / 51 跳过；`node --test website/releases.test.mjs` 13/13 通过；`flutter build windows --release` 构建 `rapp-gui.exe` 成功；`CRLF_COUNT=0`、`gui/lib/` 零 `Platform.isWindows`。

## Ghostty 文本终端实机检查（分支 `feat/ghostty-term`，规格 `docs/superpowers/specs/2026-11-30-rapp-ghostty-term-design.md` §7）

- [ ] 1. 「终端 app」里出现 Ghostty（装了 1.4 才有；1.3 不出现）。
- [ ] 2. 选 Ghostty，新建：Ghostty 开一个窗口，主控台直接是它。
- [ ] 3. ⌘T：在同一个 Ghostty 窗口开标签页。
- [ ] 4. 「在被控端打开」：Ghostty 那个标签页到最前；窗口最小化时也能调回来。
- [ ] 5. 第一次控制 Ghostty：Mac 上立刻弹授权，主控台提示去 Mac 上点；拒绝后提示去「系统设置 › 隐私与安全性 › 自动化」。
- [ ] 6. 重启被控端后恢复：多个终端开成 Ghostty 标签页，没有重复。
- [ ] 7. Terminal 照旧：新建、⌘T、front、授权都不变。
- [ ] 8. 「在被控端打开」/新建 后 Ghostty 成为最前面的 app（后台调用 activate 时 macOS 可能不交焦点；2026-11-30 本机冒烟时从后台 serve 调，标签页切对了，但 Ghostty 的 `frontmost` 一直是 false）。
- [ ] 9. Ghostty 没在跑时新建：只出现 rApp 的一个窗口，而且看得见（不是隐藏启动）；2026-11-30 本机锁屏时试过，系统报告另有一个无标题的 429×185 小窗口随 Ghostty 启动出现，看看它是什么、会不会留下。

### Ghostty 后续

- 本机「在被控端打开」授权/拒绝提示里写「终端」或「Ghostty」，没装 Ghostty 的 Mac 上可以只写「终端」。
- 命令行 `rapp term restore` 不带 app，总是恢复到 Terminal（iTerm 一样，早就如此）。
- 拒绝授权后 Ghostty 留在后台运行、没有窗口（无害）。
- GHOSTTY_FRONT 不取消最小化（Terminal 的会）——实机 4 不过就补。
- 如果实机 8 不过：开好后 `open -b com.mitchellh.ghostty` 把它带到最前（只在已有可见窗口时，免得多开一个）。

## 文本终端双指滚动实机检查（分支 `feat/term-scroll`，规格 `docs/superpowers/specs/2026-11-30-rapp-term-scroll-design.md` §8）

- [ ] 0. 第 0 步真机确认：Claude 经典界面 `/clear` 后 B 端历史是否错位，A 端 `hist` 前后的值（没做成实现前的探针，实现时直接按规格做了换代；如果错位还在，另找原因）。

真机验收（Duo、iPad、安卓平板、Mac 触控板各一遍）
- [ ] 1. shell 里 `seq 5000`，双指往上拖：跟手，松手有惯性，一路到 1 不撞空行；到顶显示「已到最早」。
- [ ] 2. 看历史时另一个窗口不停输出（`while true; do date; sleep 0.2; done`）：视野里的字不动，提示条变成「有新输出」；点提示条回到最新。
- [ ] 3. 看历史时单指按住拖选几行，复制，贴出来和屏幕上一致。
- [ ] 4. Claude Code 经典界面跑几轮后 `/clear` 或改窗口大小，再往上滑：内容和 A 端 Terminal 窗口里一致，没有重复、错位。
- [ ] 5. Codex（默认全屏）里双指上下拖：对话跟着滚。
- [ ] 6. less 一个长文件：双指上下拖翻动；vim 里同样。
- [ ] 7. Claude Code `tui: fullscreen`：双指能滚它的对话。
- [ ] 8. 连旧版 A（0.15.83 之前的 rapp-term）：普通屏幕能滚，全屏不报错。

### 双指滚动后续

- Mac 触控板在全屏程序里：系统自己的惯性滚动加上 B 的惯性，可能滚两遍——实机 5–7 用触控板试一下。
- 全屏程序里切选区拖到边上不再自动滚（以前全屏本来就不滚），断网冻结时不发滚轮。
- 每次换代（3J/RIS）后，B 不在阅读时会马上预取最多 500 行。实机 0/4 项时留意 Claude 经典界面 `/clear` 之后 B 请求历史的频率；若很频繁，把换代后的首次预取做防抖，或等第一次上滑再取。
- 快速甩过还没取到的行时会先看到空行，直到那一批到达，因为同一时刻只有一批在路上。若检查 1「不撞空行」不过，按甩动速度加宽预取窗口。

## Linux 0.15.86 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.86](https://github.com/wizlijun/rapp/releases/tag/v0.15.86) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.75`–`0.15.86`（共享 `WorkerSessionPort` / `LinuxSessionHost` / `rapp-client-core` 会话库重构与 `dropTextures`、`host says:` 接管提示、LAN 首次启动、`rapp/2` 被控端密码登录与 `0600` `local/paired.json`、改密码断开与 `输入密码` 重连、`rapp-term` Unix/Windows 拆分与 Ghostty 远程授权文案、以及 23 crate 全工作区编译）：修复 Linux 宿主门禁回归——`rust/service/src/workers.rs` 中 `client_only_linux` 绕开 `prelogin_spawner`、`gui/lib/ui/main_state.dart` 补齐 `482f0df1` 遗漏的 Linux `caps.speechWorker` 目标平台守卫、`gui/lib/embed/linux_speech.dart` 惰性求值 `windowManager.isFocused`、`gui/lib/embed/linux_transfer.dart` 修复 Dart 3.14 `unawaited_return_in_try_block` 警告、`gui/analysis_options.yaml` 排除 `android/**`；扩充 `gui/test/embed/linux_session_host_test.dart` 与 `scripts/test-linux-bundle.py`（无条件验证 `rapp/2` 设备密码配对、轮换与 `login_host`，并兼容锁屏时桌面画面按设计不发的 `ScreenLocked(true)` 握手）；全工作区 23 crate `clippy -- -D warnings` 0 警告、`prelogin` 5/5、`device_password` 17/17、`host_session` 71/71、`service` 61/61、`flutter analyze --no-fatal-infos` 0 警告、Flutter 4,897 项测试全部通过。
- [x] `v0.15.86`（源码 `f944ec01`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对/轮换与锁屏下 Hyprland QUIC 桌面 worker 握手）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.86` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01586-parity.md`。

## 终端（GUI）改名、不锁屏并进桌面卡、按键图标缩小 实机检查（分支 `feat/term-gui-name-nolock`）

- [ ] 1. 设备面板「终端」里，Terminal / iTerm2 / Ghostty 画面应用显示成「终端（GUI）」「iTerm2（GUI）」「Ghostty（GUI）」；文本终端入口仍是「终端」。
- [ ] 2. 打开一个画面 Terminal：顶栏列表、总览卡片、「打开应用」菜单里都叫「终端（GUI）」；以前收进「常用」的也一样。
- [ ] 3. 远端 Mac 的「常用」里有桌面（或桌面开着）：卡片中间一行里有「不锁屏」开关，卡片没变高。其他卡片、没有桌面卡的电脑都没有。
- [ ] 4. 点「不锁屏」字或开关：切换，不会打开桌面；长按显示说明（Mac 多一句合盖）；鼠标悬停也显示。
- [ ] 5. 不锁屏没保持住时，「不锁屏」三个字是警告色，长按显示「没能保持唤醒，正在重试」。
- [ ] 6. 手机「设备」页：只有桌面卡片上有开关，设备标题下面不再有单独的卡片。
- [ ] 7. 快捷区 ⏎ ↑ ↓ ← → 和 ⌫、Tab、PgUp 一样大小，不再显得偏大（iPhone、Mac、Android 各看一眼）。

后续：
- (a) 本机栏没有桌面卡，所以本机的「不锁屏」在本机总览里改不了了（折起的竖条上仍有「不锁屏开着」标记）；要在本机改，只能从别的设备的桌面卡片上改。用户要的话可以在本机设置页加一个开关。

## 布局 L1 实机检查（feat/layout，规格 `docs/superpowers/specs/2026-11-30-rapp-layout-design.md` §8 的 1–12）

- [ ] 不加载布局时，一切和今天一样（单舞台、切会话、输入块、帧率）。
- [ ] 新建一个田字布局，放 3 个终端（2 台设备）和 1 个 GUI app，4 格同时在动。
- [ ] 点格子、按 ⌃⌘1–4 都能换焦点。输入块、语音、命令▾、常用语▾ 只送到焦点格；键盘按键不会漏到别的格。
- [ ] 焦点格最亮，其他格压暗；有一格等你时，那格号码旁边亮灯，和焦点框一眼分得开。
- [ ] 焦点格里的终端按格子大小排版，字还是 14 号；格子小于 80×24 时画面缩小，远端停在 80×24。不在焦点的格子按远端原来的大小缩小显示。在 iPad 上加载布局，Mac 上正全屏看着的同一个终端不会变小。
- [ ] 点一下不在焦点的格子，只换焦点，远端没收到这一下点击；滚轮可以直接滚不在焦点的格子。
- [ ] 双击放大一格，再回来：远端各重排一次，别的格子号和位置都不变；放大时角上的小图在别的格需要你时会亮。
- [ ] 下拉里点一个不在布局里的会话：临时铺满，哪格都不变；「放进第 2 格」以后第 2 格换掉，并且存下了。
- [ ] 临时铺满时舞台上没有「临时查看」那一行；会话 ⋯ 菜单最上面是「布局」组：「放进格子」展开后选第 2 格同上，「回到布局」回到网格。窄顶栏（只有一个 ⋯）和宽顶栏（会话菜单单独一个）都看一下。
- [ ] 顶部会话下拉：「新建布局 ▾」「不用布局」在「布局」标题那一行右边，没有布局时卡片位置是虚线框「＋ 新建布局 ▾」。
- [ ] 切一格、拖分隔线、合并：编号照 §6.1 的规则走；重启 rApp 以后布局原样回来。
- [ ] 关掉一个格子里的终端：格子显示「已结束 · 重开」，点了按原目录开回来；设备断网：显示「离线」，连上后自己接上。
- [ ] 加载布局时，已经在跑的会话不会被重启，没开的会被打开。
- [ ] 流量：不在焦点的 GUI 格降帧；放大时被盖住的格停帧（看日志或流量灯核对）。
- [ ] 改标题和备注：右键或长按布局卡片，菜单和框和会话卡片一样；「还原」回到自动名。
- [ ] iPad 和安卓平板各开一个田字布局，四格都能看、能切焦点
- [ ] Windows / Linux 上 Ctrl+Alt+Shift+数字 能换焦点格
- [ ] Ghostty 里 ⌃⌘方向键还能调分屏（没被布局快捷键吃掉）
- [ ] macOS：画面格有焦点时，⌃⌘1–4 和 ⌃⌘⏎ 仍然送到 rApp，没有被远端画面吞掉
- [ ] Windows：AltGr 键盘布局（德语/波兰语）下，AltGr+数字仍然打出对应字符，不会切格子
- [ ] iPad 实体键盘：换格子到底用哪组快捷键能用（现在是 Ctrl+Alt+Shift+数字）；直打开着时不能吃掉数字和回车
- [ ] 安卓返回键：临时查看或放大时，现在不会结束查看或放大；看这样行不行

### 布局后续（L1 之后）

- 「布局 N」的自动名会在拖动、删除、复制后重新编号（按位置编的）；要给它一个固定的号
- 触屏（手机/平板）上拖动排序还没做；现在长按打开菜单
- 设备间布局顺序合并要取较晚的顺序（规格 §6.11）；L2 接同步时加 `order_at`，现在是取并集
- 布局卡片的状态灯（各格里最急的状态，§6.10），以及离线/已结束格子的缩略图着色
- [x] 布局卡片上的「加入项目」和项目过滤（已随项目 scope 做完，见「项目 scope」）
- iPad 上考虑用 ⌃⌘ 代替 Ctrl+Alt+Shift 做格子快捷键
- 打开布局时自动打开格子里的会话：设备在线但打开失败的不重试；布局加载后再放进格子的会话不自动开（要用户在格子里选）
- 焦点格的会话结束后，`_adoptFocusKey` 会把它重新设为当前（显示一样，只是不严格）；要严格就只收活的会话
- 退出时 `flushLayout` 没设超时（本地写文件，问题不大）；要稳妥可加 1 秒超时

## 在干活的卡片：底边流光 实机检查（分支 `feat/card-working-line`）

规格 `docs/superpowers/specs/2026-11-30-rapp-card-working-line-design.md`，样子见对比页九宫格（私有）。

- [ ] 1. 总览里同时有：一个在干活的 Claude Code、一个空闲 shell、一个有流量的画面应用。一眼能分出哪个在干活，流光不抢注意力。
- [ ] 2. 跑一个吃满 CPU 的任务（余力 < 20）：卡片变成「吃力」，线变粗，灯一鼓一鼓。余力回到 50 以上，变成匀速流光。
- [ ] 3. 同一个任务干过 2 分钟、15 分钟，流得一次比一次快，换档时不跳。
- [ ] 4. 程序报了进度（`在干活 · 40%`）：底边是一条不动的进度条，长度对得上。
- [ ] 5. macOS 打开「减少动态效果」：线不动（整条淡线），灯不喘。
- [ ] 6. 本机栏「终端」行在干活时也有流光。
- [ ] 7. 顶栏列表、侧栏、手机「设备」页都有；收起列表或切走以后不再耗电（活动监视器里 rApp 的 CPU 不因流光上涨）。
- [ ] 8. 三个主题（MATRIX、AVATAR、WESTWORLD）下颜色都看得清，圆角处线被裁齐。

后续：
- (a) 门槛（余力 50 / 20，2 分钟 / 15 分钟）和速度（2.8 / 2.2 / 1.6 秒）是先定的（档位换档还要多越过 5，免得来回跳），实机看了再调，常量在 `gui/lib/ui/working_line.dart`。
- (b) 虚线卡片（贴了标注、在那台设备上开着但这里没开）上的流光贴着虚线边，会被虚线压出缺口；要的话内缩 1 px。
- (c) 圆角裁剪现在对所有卡片都加了，半径用的 `t.r`，比边框内侧略紧（不到 1 px）；断开卡片的斜纹在圆角处不再露出来。要省可以只在干活时裁，并按边框宽度减半径。
- (d) 测试还缺：进度 100% 画满整宽、减少动态效果时整宽静线的绘制检查、`PantingLamp` 在 TickerMode 关时停、本机 id 的 `deviceLoad`、经 SessionBlock 的速度档。

## Linux 0.15.87 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.87](https://github.com/wizlijun/rapp/releases/tag/v0.15.87) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.87`（`fix/device-password-followups` 被控端改密码立即上报 `需要密码` 且登录代次先递增再解除 `probe_halt` 避免误报、`feat/term-gui-name-nolock` 画面终端改称「名字（GUI）」、「不锁屏」开关移入电脑桌面卡片中间一行并支持长按/悬停说明、快捷区绘制 `⏎`/方向键图标缩小至 `17 px`）：在 `gui/test/ui/no_lock_toggle_test.dart` 补充 Linux 桌面端点击不冒泡打开桌面卡且省略 Mac 合盖文案测试，并修复 `gui/test/embed/worker_session_port_test.dart` 仅在 Linux 实机 worker 下运行的 `stalled renderer` 测试使其匹配 `8ed6e761` 引入的 `host says: ` 前缀；全工作区 23 crate `clippy -- -D warnings` 0 警告、`rapp-hub` 59/59、`rapp-testkit --test device_password` 全过、`flutter analyze --no-fatal-infos` 0 警告、Flutter 4,901 项测试全部通过。
- [x] `v0.15.87`（源码 `c1315c51`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.87` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01587-parity.md`。

## Linux 0.15.88 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.88](https://github.com/wizlijun/rapp/releases/tag/v0.15.88) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.88`（`feat/layout` 布局第一期 a：最多 4 格分屏、顶部会话下拉「新建布局 ▾」、按格尺寸与三档帧率、Linux `Ctrl+Alt+Shift+1..4` 切格与 `Ctrl+Alt+Shift+Enter` 放大、peek bar「放进格子 ▾」、结束终端「重开」与 `0600` `panes.json` / `layout-view.json`；以及 `feat/term-scroll` `rapp-term` 协议 v3 `hgen` 历史代号、双指/触控板/滚轮惯性阅读视图与全屏程序 `wheel` 转发）：在 `gui/test/layout/layout_keys_test.dart` 补充 Linux 桌面端 `Ctrl+Alt+Shift+Enter` 放大/恢复与按键重复消费测试；全工作区 23 crate `clippy -- -D warnings` 0 警告、`rapp-term` 461 项单测与集成测试全过、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,053 项测试全部通过。
- [x] `v0.15.88`（源码 `cd4cd06e`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.88` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01588-parity.md`。

## Linux 0.15.91 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.91](https://github.com/wizlijun/rapp/releases/tag/v0.15.91) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.89`–`0.15.91`（`feat/card-working-line` 干活卡片底边流光与本机「终端」行流光/余力档位/进度条/减少动态效果、`9894e381` 写作版收起后终端舞台自动取回实体键盘焦点、`feat/android-rime` 安卓内置雾凇隔离、`fix/windows-lock-capture` 与 `2445bf90` `cfg(windows)` 资源采样隔离、以及 `feat/layout` 第一期 b 格子菜单、可拖分隔线、布局改名/复制/删除/拖拽排序、载入自动开会话、布局内禁止独立窗口与放入格子自动收回、退出落盘）：在 `gui/test/ui/working_line_cards_test.dart` 补充 Linux 桌面端 `LocalTerms` 流光进度与减少动态效果测试，在 `scripts/test-linux-bundle.py` 消除 `/v1/state` 与 `/state/v1/state` 之间后台 outbox 心跳竞态；全工作区 23 crate `clippy -- -D warnings` 0 警告、`rapp-service` 与 `rapp-term` 全过、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,127 项测试全部通过。
- [x] `v0.15.91`（源码 `f4a6f9e3`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.91` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01591-parity.md`。

## Linux 0.15.93 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.93](https://github.com/wizlijun/rapp/releases/tag/v0.15.93) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.92`–`0.15.93`（`230de679` 客户端访问 `localhost` / `127.0.0.0/8` / `::1` 回环地址强制直连绕开 `HTTP_PROXY` / `HTTPS_PROXY`，避免本机代理拦截 `rapp-center`、端口映射与本地 AI 网关，以及 Windows 端 `OpenConsole.exe` 升级阻塞放行）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；全工作区 23 crate `clippy -- -D warnings` 0 警告、`rapp-service` 252 项单测与集成测试全过、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,130 项测试（含 `loopback_http_test.dart` 实机回环代理绕过验证）全部通过。
- [x] `v0.15.93`（源码 `83acf953`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.93` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01593-parity.md`。

## Linux 0.15.94 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.94](https://github.com/wizlijun/rapp/releases/tag/v0.15.94) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.94`（`cac19d2e` `ComposerModel.attach()` 在写作版/舞台重建时先释放旧编辑器并读回最后 1 秒草稿防止丢字，以及 `465ca6bb` / `9be12454` 安卓内置雾凇修复在 Linux 侧零干扰隔离）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；全工作区 23 crate `clippy -- -D warnings` 0 警告、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,133 项测试全部通过。
- [x] `v0.15.94`（源码 `6ed9c9d3`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.94` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01594-parity.md`。

## Linux 0.15.95 版本跟随对齐与发布（2026-11-30）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.95](https://github.com/wizlijun/rapp/releases/tag/v0.15.95) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.95`（`8f9bda0f` 布局区 `新建布局 ▾` / `不用布局` 挪到「布局」标题行右侧、无布局时卡片位显示虚线「＋ 新建布局 ▾」、去掉临时查看舞台顶部条并将 `放进格子` / `回到布局` 放入会话 `⋯` 菜单最上方「布局」组）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明并修复 `scripts/test-linux-bundle.py` 中 `cli('center') == cli('state')` 在后台发件箱首包心跳到达时的竞态；全工作区 23 crate `clippy -- -D warnings` 0 警告、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,140 项测试全部通过。
- [x] `v0.15.95`（源码 `f873891f`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.95` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-11-30-linux-01595-parity.md`。

## Linux 0.15.96 版本跟随对齐与发布（2026-12-01）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.96](https://github.com/wizlijun/rapp/releases/tag/v0.15.96) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记；`v0.15.97` 为 Windows-only 安装包发布）。
- [x] 对齐 `0.15.96`（`a9ef58bf` 设备面板与「打开应用」菜单改为「终端」排第一、「桌面」排第二，总览每台远端设备列固定以「终端」和「桌面」两张默认卡开头并在默认「桌面」卡保留 Linux/Hyprland `不锁屏` 开关）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；全工作区 23 crate `clippy -- -D warnings` 0 警告、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,142 项测试全部通过。
- [x] `v0.15.96`（源码 `cef60198`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.97` Windows 及 `v0.15.96` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-01-linux-01596-parity.md`。

## 终端卡在备用画面、滚轮不动（fix/term-mouse-wheel，2026-12-01）

- [x] 用户报一台 Mac 上某个文本终端滚轮/触控板都翻不了历史，新开的终端正常；`printf '\e[?1049l'` 后恢复。原因：全屏程序没收尾就退出，终端留在备用画面（alt screen），滚轮按 alt 规则发方向键、不翻历史。修法：被控端每秒探前台时，前台是 holder 启动的 shell（且名字在 `SHELLS` 里）而模拟器仍在 alt 或鼠标上报开着，连续两次就往窗口和模拟器同时写关掉它们的序列（`Emu::leftovers`、`clear_leftovers`）；输出泵改为在窗口锁内喂模拟器，保证两边顺序一致。
- [ ] 实机：① 在终端里 `printf '\e[?1049h'; seq 3000`（或 `kill -9` 一个开着的 vim），2 秒内画面回到普通模式，rApp 里滚轮/触控板能翻历史，本机窗口也回到原来的内容；② vim/less/htop 正常开着时不被打断；③ `exec vim` 不被打断。
- [x] Windows：`run_win` 的探测循环已接上 `clear_leftovers` 并过 Windows 门禁。

## macOS 系统级服务（分支 `feat/macos-daemon`，规格 `docs/superpowers/specs/2026-12-01-rapp-macos-system-service-design.md`，2026-12-01）

状态：Task 0–8 已做完（root LaunchDaemon `rapp-daemon` + LoginWindow/Aqua LaunchAgent），开关关着：`scripts/pkg/postinstall` 里 `SYSTEM_MODE=0`、`rapp_update::INSTALL_LEVEL` 仍为 1。探针没跑，实机检查没做。

用户要做的事（代理做不了）：
- [ ] 1. 关 FileVault。开着时登录前是预启动屏，rapp 跑不起来。
- [ ] 2. `sudo scripts/probe-loginwindow/install.sh`，在登录窗口跑探针 P1–P7。P1（抓屏）或 P2（键鼠）不过，设计要先重想。
- [ ] 3. `RAPP_PKG_SYSTEM=1 scripts/package-macos.sh` 打测试包，装 `dist/rapp-<ver>-system-test.pkg`。
- [ ] 4. `sudo rapp owner <name>`（只在安装时屏幕前没人的情况下需要）。
- [ ] 5. 重启前让发版 session 停在两次发版之间。
- [ ] 6. 按下面 1–13 逐条做实机检查。
- [ ] 7. Task 10 开关：全部检查通过之后才做。

探针（设计 §12，未跑，结果见规格表）：
- [ ] P1 登录窗口 root 进程抓屏（ScreenCaptureKit；不行再试别的接口），30 fps 整屏，无 TCC 弹框/黑屏
- [ ] P2 同一进程发键鼠（`CGEventPost`），能点能打字
- [ ] P3 用 `UnlockTyper` 的办法在登录窗口登录（用户列表、用户名+密码两种样子）
- [ ] P4 交接：LoginWindow agent 被杀、Aqua agent 起来的秒数
- [ ] P5 Aqua 换成系统级 agent 后，屏幕录制、辅助功能授权还在；app 改 root 所有无影响
- [ ] P6 冷启动：daemon 读机主数据根、上 relay 的秒数；关掉「登录项」后台项后确实不跑
- [ ] P7 `SCM_RIGHTS` 跨会话传标准输入输出后，`rapp-host` 读写正常

实机检查（设计 §14）：
- [ ] 1. 装 pkg：弹后台项目提示，两项都归在 rApp 名下；界面、终端、应用会话照常
- [ ] 2. 重启 A（FileVault 关）：不登录，B 上 A 在线，卡片写「未登录，只能打开桌面」
- [ ] 3. B 打开桌面看到登录窗口；用解锁框登录；断一下后自动接回，看到机主桌面，没被立刻锁上（或锁上后自动输入解开）
- [ ] 4. 机主注销：B 上 A 回到第 2 条
- [ ] 5. 另一个用户在屏幕前登录：B 显示「别的用户正在使用这台电脑」，桌面零帧；他注销后回到第 2 条
- [ ] 6. 机主快速切换到后台：终端、端口照常，桌面报断开
- [ ] 7. 没人登录时发新版：A 自己升级，升级后还能连上登录窗口
- [ ] 8. 登录后发新版：A 自己升级；回到上一版也能用
- [ ] 9. 「登录项」里关掉 rApp 后台项目：本机页提示；打开后恢复
- [ ] 10. FileVault 开着时，本机页提示
- [ ] 11. 老用户从上一版自动升级：界面提醒重装；重装后 `~/Library/LaunchAgents/com.rapp.service.plist` 没了，没有两份服务同时跑
- [ ] 12. 卸载脚本跑完：两个 plist、`owner`、daemon 都没了，数据根还在
- [ ] 13. 翻 `/Library/Logs/rapp/`，没有密码和输入的文字

追加的实机检查：
- [ ] 卸载时登录窗口 agent 是 `pkill rapp-daemon` 停的，不是 launchctl bootout：卸载后登录窗口没有残留进程
- [ ] daemon 应用更新时真实的 `/Applications` 交换 + kickstart；`apply::install` 连续失败时会从 previous 复制回去或重试换新版（单元测试已覆盖），实机确认 `APP` 一直在
- [ ] 系统级安装失败会非零退出，Installer 显示失败：确认文案可接受
- [ ] 当前屏幕用户在已有系统级安装上覆盖安装时，机主变成该用户（pkg 要管理员权限）：确认这是想要的

后续跟进：
- [ ] Windows 机器跑 `scripts/check-windows.ps1`：`spawn_host` 现在在 `spawn_blocking` 线程里调 `SvcHostSpawner::spawn`，这段是共用代码
- [ ] Linux 机器跑 `cargo check --workspace`：`rapp-service --prelogin`（退出码 2）、`rapp owner`、`client`/`secure`（`cfg(unix)`）的 Linux 构建只读代码核对过
- [ ] DisplayStreamCapture 兜底：P1 里 ScreenCaptureKit 在登录窗口不行时要有备选抓屏
- [ ] `rapp-daemon` 重启后机主服务不会重新 hello；`owner_session` 仍把 prelogin 关着，只影响边角情况，要重新挂上
- [x] 登录着旧机主时 `sudo rapp owner <new>`：hello 按 uid 计数，换机主时关掉别人的 hello（final-fix F4）
- [x] 没设机主时本机页显示「数据放的位置开机后读不到」：system_checks 带 `owner`，没机主不提示（final-fix F10）

Task 10 开关前还要做：
- [ ] `rapp-daemon` 重启后机主服务要重新 hello（上面那条）：服务发现 hello 连接断了就重连
- [ ] 旧机主的服务不理会 hello 连接被关（`daemon_link::HelloLink` 只拿着连接，不看 EOF）：换机主后旧机主的服务照跑；要不要让它退到用户态或提示，开关前定
- [ ] 占用态 prelogin 有远程客户端但没有 host 时算「安静」，自动更新可能在有人连着时换版本：daemon 要知道 prelogin 有没有客户端
- [ ] 自动换版本后的 kickstart：实机检查；失败时重试，或者在 status 里报出来
- [ ] 换了一个屏幕前用户重装时，要不要替换机主：定下来
- [ ] prelogin 数据根上面的路径检查：root 拥有的符号链接可以被普通用户硬链接到自己的目录里绕过（`prelogin.rs` `check_no_symlinks` 允许 uid 0 的链接）；改成只允许父目录是 `/` 的链接或要求 `nlink == 1`，并定数据根是否必须归机主所有；检查到打开之间仍有竞争
- [ ] `hand.log`、`prelogin.log` 只在打开时轮换，长时间运行会超过 5 MiB
- [ ] Windows 机器上跑一次 `scripts/check-windows.ps1`（共用的 `spawn_host` 改成了 `spawn_blocking`，prelogin 的 shares/labels/maps/sinks 改成只读加载）；Linux 上 `cargo check --workspace`

以后再说：
- [ ] svc-macos 测试里的 `set_var`：改成不碰进程环境变量
- [ ] agent 测试留下 `sleep 30` 孤儿进程
- [ ] `no_login_check_waits_for_live_hosts` 可能偶发失败，发版门禁里留意
- [ ] `/Applications/.rapp-new.app` 暂存目录管理员可写
- [ ] 规范化后的 `pw_name` 没再用 `plausible_name` 查一遍
- [ ] CLI 直接显示 daemon 的拒绝原文，换成好懂的说法
- [ ] `manual_install` 错误码太笼统
- [ ] 真实 SIGTERM 路径没测过，加进实机检查
- [ ] 第一次 watch tick 之前 daemon 不回答
- [ ] tick 进行到一半时关机，会通过 handle 的 drop 杀掉子进程
- [ ] Linux 上也接受 `--resident`/`--occupied`，在 config-reference 里写一句
- [ ] 用户态卸载会 bootout 其他用户的 agent，但留着他们的 plist
- [ ] macOS 内核可能传来超出缓冲区的 fd（只记文档）

Task 10 开关条件：P1–P7 全过（P1/P2 必须过）、实机检查 1–13 与上面追加项全过、Windows/Linux 跟进项做完。然后才改 `SYSTEM_MODE=1`、`INSTALL_LEVEL=2`，随发版 session 发出。

## 「语音识别」行：引擎和模型进度（feat/wx-status，叠在 feat/wx-official 上，2026-12-01）

规格 `docs/superpowers/specs/2026-12-01-rapp-voice-engine-status-design.md`。全局设置语音组最上面一行写下一次按住说话用哪个引擎，下面一行写模型状态（未下载有「下载」、失败有「重试」、下载中有进度条）。macOS/iOS、安卓正式版和微信版、Linux 都接了；单测、flutter test、swift test、macOS wx 包、安卓正式 debug 包已过。

- [x] 合并：用户 2026-12-01 决定和 feat/wx-official 一起合进 main（f063a759、aa37d9d7），不再等发版 session 先验收。
- [ ] 实机 macOS：删掉数据目录 `local/wx-asr` 后重开 rApp，打开全局设置，看到「系统识别 / 微信模型未下载（约 98 MB）[下载]」；点下载后百分比和进度条走动，解压、加载后变「微信离线识别 / 微信模型已就绪」。
- [ ] 实机 iOS（Duo）：蜂窝网络下点「下载」得到「只在 Wi-Fi 下下载」和「重试」；连上 Wi-Fi 点重试能下完。
- [ ] 实机安卓微信版（平板）：没模型时引擎写「暂不可用」，点下载后有进度，加载完变「微信离线识别」；正式版写「系统识别」或「暂不可用 · 本机没有可用的中文语音识别」。
- [ ] Linux：没 Whisper 模型时「下载」能下完，变「Whisper 本地识别 / Whisper 模型已就绪」。

## Linux 0.15.99 版本跟随对齐与发布（2026-12-01）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），合并对齐 `0.15.98`–`0.15.99`，构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.99](https://github.com/wizlijun/rapp/releases/tag/v0.15.99) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.98`–`0.15.99`（`b7cacf40` 新装默认窗口启动 `startFullscreen: false`、`a5a6478a` 会话下拉中布局卡片与新建布局瓦片全宽对齐会话卡片、`88a5f8a9` Unix `rapp-term` 在全屏程序异常退出回到 shell 后连续两次前台探测自动关闭残留 alt screen 与鼠标上报并恢复滚轮翻历史）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；全工作区 23 crate `clippy -- -D warnings` 0 警告、`rapp-term` 全部单测与集成测试通过、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,143 项测试全部一次通过。
- [x] `v0.15.99`（源码 `1930f471`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.99` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-01-linux-01599-parity.md`。

## Linux 0.15.100 版本跟随对齐与发布（2026-12-01）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.100](https://github.com/wizlijun/rapp/releases/tag/v0.15.100) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.100`（`631ead73` macOS/iOS 官方包内置微信离线语音与 `rapp-speech-wx` `pack` 更新、`c4a6533c` 全局设置「语音识别」行通过 `LinuxSpeechChannel` / `LinuxSpeechModel` 展示 `Whisper 本地识别`、本地 Whisper 模型就绪/错误状态、按需「下载」/「重试」与实时进度条）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；全工作区 23 crate `clippy -- -D warnings` 0 警告、`rapp-speech-wx` 9/9 单测通过、`flutter analyze --no-fatal-infos` 0 警告、Flutter 5,156 项测试全部一次通过。
- [x] `v0.15.100`（源码 `dfbde5cd`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.100` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-01-linux-015100-parity.md`。

## Linux 0.15.101 版本跟随对齐与发布（2026-12-01）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.101](https://github.com/wizlijun/rapp/releases/tag/v0.15.101) GitHub Release（保留原有 macOS `.pkg`/`.zip`、Android `.apk`、`latest.json` 及 `Latest` 标记）。
- [x] 对齐 `0.15.101`（`97b2466b` macOS 系统级服务前置工作与新增第 24 个 crate `rapp-svc-macos`、`read_nofollow` 防符号链接/FIFO/超限读取加固、prelogin 只读配置与 `spawn_blocking` 启动、`rapp owner` 命令与本机系统检查 UI）：在 `scripts/linux/rapp` 与 `scripts/test-linux-launcher.py` 补齐 `owner` 子命令 CLI 分发（打包产物执行 `rapp owner` 正常退出码 2 并输出 `rapp owner 只用于 macOS`），更新 `scripts/package-linux.sh` `README-LINUX.txt`；完成 Linux 端 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-net` / `rapp-cli` / `rapp-service` / `rapp-update` 测试、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 5,172 项测试全部一次通过。
- [x] `v0.15.101`（源码 `4c75d705`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.101` 全部 7 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-01-linux-015101-parity.md`。

## Linux 0.15.103 版本跟随对齐与发布（2026-12-01）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），合并对齐 `0.15.102`–`0.15.103`，构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.103](https://github.com/wizlijun/rapp/releases/tag/v0.15.103) GitHub Release（保留原有 macOS arm64 + Intel x86_64、Android `.apk`、`latest.json` 共 10 项资产及 `Latest` 标记；`v0.15.102` 为 Windows-only 发布）。
- [x] 对齐 `0.15.102`–`0.15.103`（`rust/speech-linux` 中 `#[cfg(target_os = "windows")]` 隔离、`gui/lib/embed/linux_candidates.dart` 双端通道隔离保持 Linux `rapp/linux_candidates`、以及 macOS Intel x86_64 打包与官网选择器更新）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；完成 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-speech-linux` 4/4 单测、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 5,175 项测试通过（含 `linux_candidates_test.dart`、`linux_speech_test.dart`、`windows_candidates_test.dart`、`windows_speech_test.dart` 148/148 全过）。
- [x] 上游跟进备注（不影响 Linux 运行态）：在 Linux 宿主机跑 `gui/test/ui/overview_test.dart:1780`（`TargetPlatform.windows` 变体）时，`gui/lib/ui/main_state.dart:250` 仅判 `caps.speechWorker && defaultTargetPlatform == TargetPlatform.windows` 而未判 `Platform.isWindows`，导致在 Linux 上误实例化 `WindowsSpeechChannel` 并在 `FakeAsync` 下调用 `Process.start` 遗留 pending timer；上游 `1975ae56` 已修复，Linux 宿主机 `0.15.109` 全量 5,230 项 Flutter 测试已 0 失败通过。
- [x] `v0.15.103`（源码 `73f99fa7`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.103` 全部 10 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-01-linux-015103-parity.md`。

## Linux 0.15.104 版本跟随对齐与发布（2026-12-01）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.104](https://github.com/wizlijun/rapp/releases/tag/v0.15.104) GitHub Release（保留原有 macOS arm64 + Intel x86_64、Android `.apk`、`latest.json` 共 10 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.104`（`32512899` 中继地址与 key 对话框增加一键「粘贴」按钮及 macOS 远程粘贴修饰键归一化、`3c2c1e05` macOS `SemanticsGuard`、`7209a230` Windows 系统服务更新缓存目录修复）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；完成 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`flutter analyze --no-fatal-infos`（0 警告）、`local_section_test.dart`（含中继剪贴板粘贴按钮测试）及 Flutter 5,176 项测试通过（仅上述已知上游 `overview_test.dart:1780` 在 Linux 宿主机跑 `TargetPlatform.windows` 变体的 timer 问题）。
- [x] `v0.15.104`（源码 `d158077a`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `prefs`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.104` 全部 10 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-01-linux-015104-parity.md`。

## 服务端组件（规格 `docs/superpowers/specs/2026-12-01-rapp-service-components-design.md`，计划 `docs/superpowers/plans/2026-12-01-rapp-service-components.md`，分支 `feat/service-components`）
- [x] ① 注册表、`components.json`、`components` / `watch_components` / `set_component`、系统资源迁成组件（默认开，行为不变）、hub 的组件流和 `component_off`、`rapp load` 写「未开启」
- [x] ② 组件设置页（设备菜单「⋯ → 组件…」、全局设置「组件」、手机「设置 → 组件」）、「需要你」提示 `components.json` 读不出、`rapp components` 命令
- [x] ③ AI 用量组件（计划 `docs/superpowers/plans/2026-12-01-rapp-device-tokens.md`）：服务组件、hub 流、`rapp tokens` / `rapp statusline`、设备列卡片、明细、设置页、「需要你」
    - [ ] 待实机：在 Claude Code 里点「接入」，确认状态栏照常显示、额度出现在卡片上；还原后 `~/.claude/settings.json` 逐字节一致
    - [ ] 待实机：agy 接入后看一次 `~/.config/rapp/statusline/agy.json` 的真实字段，收紧 `quota::agy_windows`
    - [ ] Windows 系统服务模式下 AI 用量要在用户会话的 worker 里跑（组件规格 §7）；现在这种情况组件显示「部分可用」并写明原因
    - [ ] 发版前再核一次 OpenAI 价格（`ai_usage/price.rs`，gpt-5.3-codex / gpt-5.2 / gpt-5.5）

## 微信离线语音：短句开头认错（2026-12-02，规格 `docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md`）
- [x] 最终识别剪掉开口前多余的安静（保留 75 ms），尾部安静不足 250 ms 时用剪下的底噪补齐（`rust/speech-wx/src/edges.rs`）。TTS 语料 11 种按键情况全部变好或持平，开口前 400 ms 时短句 CER 51.5/62.8 → 35.9/48.4（dev/test）
- [ ] 真人录音验证：建 `~/rapp/local/wx-capture`（voice-ready 规格 §3.4），录 40 个短语（一按就说、停一下再说各一遍），在 `index.tsv` 第三列填实际说的话，跑 `scripts/wx-eval/real.py`
- [x] 量话筒冷启动：Dart 日志 `voice: ready <ms>`（按下到第一个音量事件），各平台通用（`docs/superpowers/specs/2026-12-02-rapp-voice-ready-design.md`）
- [ ] 真机读数：iPhone、安卓、Mac 各按 10 次，看 `voice: ready`（第一按是冷启动；10 秒内的再按应只有几十毫秒）
- [x] 松手后话筒再开 10 秒，下次按下立刻能说、带上按下前 300 ms（voice-ready 规格 §6）：macOS、iOS 所有引擎，安卓只有 wx 测试构建（正式包是系统识别）；切走 app / 窗口失焦 / 来电立刻关
- [ ] 真机看待命：Mac 菜单栏和 iPhone 的话筒指示灯在松手后 10 秒熄灭、切到别的 app 立刻熄灭；日志有 `microphone already on, 300ms from before the press`；iPhone 上松手后音乐 10 秒内恢复
- [ ] Swift 的 `MicTapTests` 要在有 Xcode 的机器上跑一次 `swift test --filter MicTapTests`（写的机器只有命令行工具，没有 XCTest，是用替身跑过的）
- [x] 话筒没准备好时气泡写「准备中…」，收到音频才写「正在听…」并震动；没准备好就松手提示「等出现「正在听…」再说」
- [x] 松手时还在说就多录 300 ms（按音量判断，日志 `tail 300ms`）；真机上看触发频率，太频繁就调判断比例
- [x] 临时文字（前 5 秒）也从开口前开始解码、补底噪尾巴：开口前 400 ms 时预览字错率 63.7/77.4 → 33.0/50.0

## ⌘T / 新建终端被系统弹框挡住（分支 `fix/term-system-dialog`，2026-12-02）

用户：「cmd+T 新建终端时，还是有很多电脑弹警告，但是没有被抓住，导致无提示，等待窗口后依然无法创建」。本机 service.log 里 2026-12-01 17:34 那次就是：日志里 UserNotificationCenter 起了一个框（同时 tccd 说缺 apple-events entitlement 的 x86_64 包不弹自动化授权），rapp-term 只报「Terminal did not answer」。改法：rapp-term 新建前、跑开标签脚本时、等窗口时每 0.5 秒看一次屏幕上 UserNotificationCenter / universalAccessAuthWarn / CoreServicesUIAgent / SecurityAgent 的窗口（窗口表不要权限），有辅助功能权限时读出框里的字和按钮；有框就立刻报 `a system dialog is up on that Mac (<进程>): <原文>`，GUI 说「被控 Mac 上弹出了系统框「…」，挡住了新建终端」并切到它的桌面。.command 文件留着，框点掉后窗口照样能起来。

- [x] `sysdialog` 单测 4 条；GUI 新增 2 条（先红后绿）；rapp-term 全量、workspace clippy、flutter analyze 通过；flutter 全量只剩 main 上就有的 Windows 那条和一条负载偶发（单跑通过）
- [x] 本机冒烟：弹一个 UserNotificationCenter 的框，探针抓到 `(UserNotificationCenter)`（测试进程没有辅助功能权限，所以没读出字）
- [ ] 1 正式包装上后，在被控 Mac 上让 rApp 的辅助功能开着，⌘T 碰到授权框：提示里带框里的原文和按钮名
- [ ] 2 被控 Mac 上没开辅助功能：提示说「一个系统提示框」，照样切到桌面
- [ ] 3 框点掉以后：刚才那个终端标签自己开出来（不用再按），或者再按一次能开
- [ ] 4 被控 Mac 上开着一个不相干的系统框（比如别的 app 的警告）：新建会被挡并说出这个框；关掉后恢复
- [ ] 5 本机给本机新建：只提示，不切桌面

## 总览本机名（feat/overview-local-name）实机检查

总览「本机」列的标题换成这台电脑的名字（服务 `service.json` 里的 `name`），点名字弹「修改本机名」，存到服务（新 IPC `set_name`）；设置「本机」页「名称」旁加了同一个改名框的笔。

- [ ] Mac：展开总览「本机」列，标题是电脑名字，位置、字体和别的设备一样，下面一行「本机 · 在线」；折叠成窄条时仍写「本机」
- [ ] 点名字改名保存：总览和设置「本机」页「名称」立刻变；重启 rApp 和后台服务后还是新名字
- [ ] 另一台设备重新连这台（断开后再连）：「正在被接入」卡片、对方的设备列表里是不是新名字。对方 hub 加设备时存下的名字可能不跟着变，记下实际表现；数据目录里的 `device.json` 要等服务重启才写新名字
- [ ] Windows / Linux 上同样能点名字改名；iPad、手机的总览本机列没有改名入口，也不报错

## 总览设备名跟着中心服务即时更新（fix/overview-names-live）实机检查

以前总览、设备页、需要你、提示里的设备名只取 hub 的 `hosts.json`（添加设备时存的名字，之后再不变）；中心服务里虽然有每台设备自报的名字，GUI 没用，中心服务也只在会话变化时顺带带上名字。现在：改名的设备马上让 outbox 重跑一遍、把新名字带给中心服务；中心服务名字一变就推 `device`；GUI 取名先看中心服务、再看 hub 存的名字；hub 每次和设备握手时也把存的名字更新成对方现在自报的。

- [ ] A、B 都连着同一个中心服务、A 开着文本终端：在 A 的总览点「本机」名字改名，B 的总览里 A 那一列（展开和折叠）、设备页、顶栏菜单里的名字几秒内变成新名字，不用重启
- [ ] A 没开文本终端（中心服务里没有 A）：B 上 A 的名字要等 B 下次和 A 重新握手（断开重连、重启 rApp）才变；变了以后重启 B 也还是新名字
- [ ] 中心服务连不上时：名字退回 hub 存的名字，不报错；连上后又变成中心服务的名字
- [ ] A 上「正在被接入」卡片里 B 的名字，在 B 改名后跟着变（B 在中心服务里时）

## 中心服务的访客（fix/center-guest）

没在中心服务所在的机器上登录过（没输过它的设备密码）、但持同一把中继 key 的设备，现在以访客身份连中心服务（center 规格 §11：中继 key 是唯一门槛）。设备自己的服务（端口映射、sink 通知）的 hello 带 `"guest":"center"`；被连的机器验过 key、没给密码时放进来，不写 `paired.json`，trust 日志记 `guest`。访客只能 ping、state_sink、list_shares（只看得到 kind=state 的共享）、forward 到 kind=state 的共享端口；其余一律 `password required`，记 `guest_refused`。之后在别的连接上登录了，这条连接就不再受限。hub 自己的 hello 不变；旧版被连端忽略这个字段，照旧拒绝。

- [ ] 实机：一台没添加中心服务所在主机的设备，确认总览里中心服务能连上、名字和常用语等能同步；在中心所在主机的 service.log 里看到 `"result":"guest"`
- [ ] 实机：同一台访客设备打开中心主机的 app 列表、终端，确认仍然要密码

## 设备 id 统一与改名（2026-12-02）

- [x] 中心服务内置 `devices`、hello 带 id、手机/pad hub 登记 id、`id taken` 自动换号、`set_name`、名字缓存与显示。规格：`docs/superpowers/specs/2026-12-02-rapp-device-id-and-name-design.md`。
- [ ] I1 实机：只连局域网主机的手机，打开一次 app 后，relay 的设备列表里也有它的 id。
- [ ] I1 实机：两台不同密钥的设备用同一个 id，后到的自动换号并提示；电脑上 GUI 的 hub 不登记。
- [ ] I3 实机（两台电脑 + 一部手机）：一台改名，另两端几秒内看到。
- [ ] I3 实机：断开中心服务后改名入口变灰；断开期间别台不更新，连回后补上。

## Linux 0.15.109 版本跟随对齐与发布（2026-12-02）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），从 `v0.15.109`（`e4563181`）干净构建（跳过 Windows-only `v0.15.106` 与 `v0.15.110`），将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.109](https://github.com/wizlijun/rapp/releases/tag/v0.15.109) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.105`–`0.15.109`（`c4b95a0f` 统一 9 位设备 ID 与冲突换号、运行时设备改名同步、`rapp-center` 新增内置 `devices` 路由 `/devices/v1/…`，以及全览直开布局卡片、远程设备列折叠对齐、内存余力 1024 二进制步进与 `1975ae56` 修复 Windows 语音缺失二进制守卫）：更新 `scripts/test-linux-bundle.py` 覆盖 `/v1/routes` `devices` 与 `PUT /devices/v1/name/<id>` / `GET /devices/v1/all` 冒烟、更新 `scripts/package-linux.sh` `README-LINUX.txt`；完成 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-center`/`rapp-conn`/`rapp-hub`/`rapp-service`/`rapp-net` 全部 Rust 单测与集成测试、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 5,230 项全量测试（`+5230 ~4` 零失败一次通过）。
- [x] `v0.15.109`（源码 `94afa6ae`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `state`/`prefs`/`devices`）全部通过，远端 SHA256 摘要校验一致，cherry-pick 回 `main` 并同步仓库下载快照（`website/releases.json` 含 `v0.15.110`/`v0.15.109` 9 项资产/`v0.15.106`、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-02-linux-015109-parity.md`。

## 项目 scope（规格：`docs/superpowers/specs/2026-11-26-rapp-project-scope-refactor-design.md`）

- [x] 全部 / 项目 / 自由区三种范围，卡片「#」、「其他 N」、全景项目行、⌃⌘⇧[ 回到上一个项目
- [ ] Linux 独立窗口跟着 scope 藏起/回来（`rapp_windows.cc`）没在 Linux 上编译和跑过，需要验证
- [ ] 手机的项目过滤以后做（`scope.dart` 的纯函数可以共用）
- 全景的剪贴板/传输摘要仍按全部计数（定了：不跟 scope）

## Linux 0.15.111 版本跟随对齐与发布（2026-12-02）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.111`（`91d1b791`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.111](https://github.com/wizlijun/rapp/releases/tag/v0.15.111) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`、`latest.json` 共 12 项全平台资产及 `Latest` 标记）。
- [x] 对齐 `0.15.111`（`feat/project-scope` 全部/项目/自由区范围过滤、「其他 N」折叠、卡片「#」标签、随 scope 过滤布局、`gui/linux/runner/rapp_windows.cc` 新增 `set_detached_hidden` / `scope_hidden` 独立窗口藏起与恢复在 Linux GTK3 Release 构建 0 警告编译通过、`Ctrl+Alt+Shift+[` 返回上一个项目快捷键，以及 `feat/android-ios-align`）：更新 `scripts/package-linux.sh` `README-LINUX.txt` 说明；完成 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 5,333 项全量测试（`+5333 ~4` 零失败一次通过）。
- [x] `v0.15.111`（源码 `08cd25e0`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp/2` 设备密码配对与轮换、`rapp-center` `state`/`prefs`/`devices`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.111` 全部 12 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-02-linux-015111-parity.md`。

## 经 relay 找中心服务（feat/center-relay）

设备的服务连上 relay 后发 `center`（报自己的中心服务端口，没有就报 null），relay 把同一网里开着中心服务的设备名单推给发过 `center` 的连接（`centers`，带 seq）。PC 的服务把名单记进 sink 表（`from:"relay"`），手机的 hub 给名单里的每台建 kind=state 的本地端口。不用互相添加、不用密码（访客见 fix/center-guest）。

- [x] **relay 服务器要升级到带这个功能的版本**（`scripts/build-relay-image.sh` 出镜像再部署）。旧 relay 回 `bad request`，设备照旧只靠互相添加来找
  - 2026-12-02 已部署：VPS 上 `rapp-relay` 容器换成 `ghcr.io/wizlijun/rapp-relay:0.15.112-45db150`（main 45db1501 的程序，Mac 上交叉编译成静态 musl，套在 0.13.1 镜像上；VPS 拉不到 Docker Hub，构建阶段跑不了）。这个标签只在 VPS 本地，没推 ghcr。旧容器留作 `rapp-relay-0.13.1-old`，数据卷备份在 `/root/rapp-relay-data-20261202-152542.tgz`。以后走正常流程（`build-relay-image.sh --push`）时把 ghcr 补上
- [ ] 实机：一台 Mac 开着中心服务，另一台没添加它的 Mac：总览里中心服务几秒内能连上；service.log 里有 `"ev":"state_sink"…"from":"relay"`
- [ ] 实机：中心服务那台关掉中心服务：另一台的中心服务状态变成没有（不会一直挂着连不上）
- [ ] 实机：iPhone / 安卓没添加中心服务那台：同步能用；hub.log 里有 `relay_centers`
- [ ] 实机：relay 重启：设备重连后名单照常（seq 按连接算，不会被旧 seq 挡住）

## 会话列表看一眼没打开的串流会话（feat/peek-standby）

规格：`docs/superpowers/specs/2026-12-02-rapp-peek-standby-design.md`（Linux 要补的见 §6）。

打开「当前会话」下拉时，没打开的串流会话卡片（标签待命、别处开着）各看一眼：有设备在串流就写「在 X 上用着」，没人用就安静连上去按状态规则读一次状态（带「推断」）。同一张卡 60 秒内不重看，结果留 5 分钟；同一台设备一次只看一个。被控端连接先经 stdin `probe` 标记、等 `probing` 回执再 hello：不拉起、不抬到前台、不重开窗口，遇到别人的会话回 busy，不接管。

- [x] Windows 被控端的安静打开（a19f39e0，0.15.114 起）
- [ ] Linux 被控端（`host-linux` 自己的 server）已完成规格 §6 的 **L1–L4**（stdin `probe` 16 端口标记与 `probing` 回执、已有会话时回 `busy` 不打扰原会话、探测会话安静运行不 `systemd-inhibit`/不起剪贴板/不暴露传输/不触发 `activate` 或 `focus_window`、Wayland `select_input` 不抢焦点，`host-linux` 单测覆盖）；待补 **L0 状态规则运行器**后再打开 **L5**（`QUIET_HOST`），目前 Linux 设备仍只回「在 X 上用着」
- [ ] 实机：Windows A 上的 app 没人开着，B 打开下拉：卡片出现状态，A 的窗口不动
- [ ] 实机：Mac A 上的 app 没人开着，B 打开下拉：卡片几秒内出现状态，A 的窗口不动、不抬前台，访问记录里没有这次连接
- [ ] 实机：C 正在串流这个 app，B 打开下拉：卡片写「在 C 上用着」，C 的画面不断
- [ ] 实机：看的同时 C 正好打开：C 照常拿到会话（看的那一下让路）

## Linux 0.15.115 版本跟随对齐与发布（2026-12-02）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），跳过 Windows-only `v0.15.112`–`v0.15.114`，基于 `v0.15.115`（`da8eac6b` / `977c250b`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.115](https://github.com/wizlijun/rapp/releases/tag/v0.15.115) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.112`–`0.15.115`（服务端组件注册表与默认关闭的 `ai_usage` AI 用量卡片/详情/设置、语音准备就绪与 300ms 尾音延录、经 relay 自动发现中心服务与访客访问、总览本机改名、会话列表待命探测与终端灯态修复）：在 `scripts/linux/rapp` 与 `scripts/test-linux-launcher.py` 补齐 `components`、`tokens`、`statusline` 三条 CLI 子命令分发，在 `scripts/test-linux-bundle.py` 补充 `rapp components --json` / `components on|off ai_usage` / `rapp tokens --json` 隔离冒烟，更新 `scripts/package-linux.sh` `README-LINUX.txt`；完成 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-cli`/`rapp-service`/`rapp-hub`/`rapp-conn` 全部 Rust 单测与集成测试、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 5,425 项全量测试（`+5425 ~4` 零失败一次通过）。
- [x] `v0.15.115`（源码 `748d4588`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp components` / `rapp tokens`、`rapp/2` 密码轮换、`rapp-center` `state`/`prefs`/`devices`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.115` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-02-linux-015115-parity.md`。

## Linux 0.15.119 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），跳过 Windows-only `v0.15.116`–`v0.15.118`，基于 `v0.15.119`（`76672387`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.119](https://github.com/wizlijun/rapp/releases/tag/v0.15.119) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`、`latest.json` 共 12 项全平台资产及 `Latest` 标记）。
- [x] 对齐 `0.15.116`–`0.15.119`（中心服务全面多端同步 `prefs`/`inputs`/`pins`/`rules` 与无 git 数据目录、中文 UTF-8 提交修复、`rapp center prefs`、`host-linux` 看一眼安静探测 L1–L4、总览等宽指标块/工牌折叠/安静锁图标及项目范围细节优化）：更新 `scripts/test-linux-bundle.py` 校验 `/v1/health` `size`、6 块 `/v1/routes` 内置能力（含 `prefs.open=true`）与 `rapp center prefs` 冒烟、更新 `scripts/test-linux-launcher.py` 与 `scripts/package-linux.sh`（去除 git 依赖说明与 `optdepends`）；完成 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A unused-mut`（共享 `rust/service/src/lib.rs:441` 在非 macOS 有 1 处无害 `unused_mut` 警告，未改共享文件以遵守路径边界）、`rapp-center`/`rapp-cli`/`rapp-service`/`rapp-net` 全部 Rust 单测与集成测试、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 5,448 项全量测试（`+5448 ~7` 零失败一次通过）。
- [x] `v0.15.119`（源码 `8303d6a1`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 6 块中心路由、`rapp center prefs`、`rapp components`/`tokens`、`rapp/2` 密码轮换）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.119` 全部 12 项资产及 `v0.15.116`–`v0.15.118`、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015119-parity.md`。

## relay 多用户（规格 `docs/superpowers/specs/2026-12-03-rapp-relay-multi-user-design.md`，计划 `docs/superpowers/plans/2026-12-03-rapp-relay-multi-user.md`，分支 `feat/relay-multi-user`）

### M0 验证（2026-12-03）

- [x] ① 三份实现对 `rust/relay/api/samples/vectors.json` 逐字节一致：Rust `cargo test -p rapp-relay --test vectors` 4 项、Python `python3 -m unittest discover -s tools/rapprelay-admin` 3 项、JavaScript `node --test website/activate.test.mjs` 4 项全过。根 `[7;16]` 的 key 哈希和 `key.rs` `derivation_is_pinned` 一致
- [x] ② `ssh -i … root@<relay> docker exec -i rapp-relay …`（线上 0.15.112 镜像，只读操作）：两行标准输入原样往返（约 0.6 秒）；300 行 / 30 万字节一次送达；远端退出码照传（`false` → 1）；容器不存在时 docker 报错、退出码 1；relay 不认识的命令打用法到输出；连不上的主机 ssh 退出码 255；超时由调用方掐断。
  **发现**：ssh 把参数用空格拼成一条命令交给远端 shell 再拆一次（`ssh h docker exec -i c sh -c 'exit 3'` 在远端变成 `sh -c exit 3`，退出码 0）。所以"参数逐个传给 ssh"本身不防注入，起作用的是字符白名单：CLI 拼进远端命令的每个值（容器名）都必须只含 `[A-Za-z0-9_.-]`，固定词之外不传任何别的东西；请求内容只走标准输入
- [ ] ③ Worker `connect()` 到 VPS：**没能实测**。VPS 的 22026/tcp 从外面连不上：本机 iptables 没拦，是云厂商安全组没放行（同一时刻 22/tcp 通）；临时 Worker 部署（`cf deploy --temporary-account`）和本机 workerd 运行时都被本机权限检查拦下。`cf` 未登录。
  **待用户**：① 云控制台安全组放行 22026/tcp；② `cd website && npx cf auth login`；③ 部署一个只连 VPS 固定地址的探针 Worker（或者直接用 M3 的激活页），确认 `connect()` 能连到 `<relay>:22026`、收发一行
- [ ] ④ Gmail 三种同意屏幕实测：**没能实测**，要管理员本人的 Google Cloud 项目和浏览器授权；「内部」还要 Workspace 组织。CLI 的授权（回环 + PKCE + `access_type=offline`）、发信、永久删除副本在 M2 按 Google 文档实现，用本机假 Gmail 服务器测。
  **待用户**：按 `tools/rapprelay-admin/README.md` 的步骤，用「测试中」「正式版（未验证）」「内部」各跑一次 `rapprelay-admin setup` + `add`，记下：要不要过 Google 验证、警告页长什么样、刷新令牌多久过期、「已发送」里的副本是否真的没了

### M1–M4（2026-12-03）

- [x] M1 服务层（`421a7619`、`fa6ffe20`）：用户目录、搬家、按 key 哈希入网、隔离、管理 API、`rapp-relay api`、TCP 激活入口
- [x] M1b TCP 中继（`bdb81f88`）：TLS 1.3 + yamux，和 QUIC 逐项对照；bench：QUIC 1017 Mbit/s、TCP 10899 Mbit/s（本机回环）
- [x] M2 `tools/rapprelay-admin`（`6dd7b81b`）：19 个测试，含本机 relay + 假 Gmail + node 激活 + probe 设备的全流程。顺带修了 relay：唯一的用户被重置后旧设备回 `key changed`
- [x] M3 激活页（`a4658b62`）：`node --test website/` 33 个测试，含真 relay 端到端。**未上线**，见下
- [x] M4 文档：`docker/relay/README.md`「Many users」、compose 注释、`smoke.sh` 第 9 项、relay 规格和配置规范跟改

### 待用户（多用户上线前）

- [x] **云安全组放行 22026/tcp**（2026-12-03 用户放行，外网 TLS 1.3 握手实测通）
- [ ] **发 relay 新镜像**：版本号和镜像标签归发版 session / 用户。新镜像在 Linux 上跑一次 `docker/relay/smoke.sh <image>`（本机没有 Docker，第 9 项只对本机编译的 relay 验证过）
- [x] **升级线上 relay**（2026-12-03 换成 `0.15.120-8dae5fb`，用户选择**不设** `RAPP_RELAY_ADMIN`，原 key 和设备在 `users/default`；以后要归到自己的 id 名下就停 relay、改目录名）。原计划：先 `rapprelay-admin hash <你的邮箱> --ssh <relay>`，把结果填进 `RAPP_RELAY_ADMIN`，再换镜像（`docker/relay/README.md`「Many users」）。按 relay-vps-deploy 的规矩：留旧容器和数据卷备份以便回退
- [ ] **接通激活页**（计划 I20）：官网现在是纯静态资源，加 Worker 入口后 `cf` 要另装构建工具（`wrangler` 或 `@cloudflare/vite-plugin`），发版的 `npx cf deploy ./dist` 也要跟着改。步骤在 `website/README.md`「Activation page」。切换前 `RAPP_SITE_ACTIVATE=1 node build.mjs` + `npx cf deploy --dry-run`；切换后同步改 CLAUDE.md 的发版第 5 步
- [ ] **M0 ④ Gmail 实测**（见上）和**真端到端**：真发一封 → 点链接 → 生成 key → 设备用新 key 入网
- [ ] 设备这一侧（app）走 TCP 中继：不在本次范围，relay 那边已就绪（`rust/relay/api/tcp.md`）

## relay 多用户安全审计（2026-12-03）

审计范围：激活入口、多用户隔离与管理 API、TCP 中继、`rapprelay-admin` 与激活页，以及线上 VPS。没有发现认证绕过、跨用户访问、拿到 key 的路径；问题都是资源耗尽、审计完整性和边角。

已修（分支 `fix/relay-hardening`）：
- [x] 审计被刷爆：不紧急的行每个事件名每分钟限 120 行（relay）/ 600 行（每个用户），超出的计入 `suppressed`（多用户规格 §8.7）。本机实测：3000 次激活请求只写 120 行加 1 行 `suppressed n=2880`
- [x] TCP 端口超限的连接要等首字节和整个 TLS 握手才拒：加「还没认出身份的连接」上限，合计 1024、每地址 32，超了立刻关（§8.6）
- [x] 已入网设备反复 `register` 换 ID，每次 fsync 设备文件并持全局锁：新限额 `limits.register_per_min`（默认 30）
- [x] `tenant_remove` 的审计丢了被删的用户 id，运行日志反而出现完整 id
- [x] `limits.max_streams` 超过 2048 时第一条 TCP 连接就让 relay 崩溃（yamux 的断言）：启动时拒绝

还没修：
- [ ] **TCP 每条连接的缓冲上限 64 MiB**（`link.rs` `yamux_config`，规格 §8.9.3 写的是和 QUIC 一样 4 MiB）。yamux 0.13 强制每条流至少 256 KiB 窗口、连接窗口不小于「流数 × 256 KiB」，所以不减流数就降不下来；而 relay 主动开的流（被中继的 99 条 + 推送）也算在 yamux 的流数里，流数开小了 yamux 会把整条连接断掉（审计发现 5）。要定方案：给 TCP 单独的、较小的流数并在 relay 这边给自己开的流计数；或者限制每台设备/全局的 TCP 连接数。设备这一侧还没有 TCP 实现，现在改协议参数没有兼容负担
- [ ] 设备换用户时的小窗口：迁移和目标用户的 `tenant_reset` 并发时，连接可能带着新用户身份留到重连；同一设备的其他连接仍是旧用户；stale 设备在 `enroll closed` 时也能换进别的用户（`server.rs` `try_enroll`）
- [ ] 激活入口全局 600 次/分钟，约 10 个地址就能占满（规格已接受的取舍，可以考虑按来源分组或调大）
- [x] `rapprelay-admin`：邮箱校验放行 `, ; : ( ) < >`（`bob@corp.com,` 会多建一个用户但信仍发给 Bob），只接受普通地址；删除「已发送」副本遇到网络错误被当成发信失败（`new_user` 还会删掉刚发出链接的用户）；Gmail 回环授权的处理器没有读超时、任何带 `state` 的请求都会结束等待、`error` 原样打到终端。**已改（`fix/relay-admin-activate-edges`，2026-12-07）**：邮箱只接受「名字@域名」；信发出后删副本失败一律只提醒，不撤销用户；回调读超时 5 秒，`state` 对不上回 400 继续等，`error` 只留字母、数字和 `_ . -`，最多 64 个字符
- [x] 激活页 Worker：失败一律 503，但耗时能区分「端口关/秒回」和「开着不说话」（约 10 秒），可以探测任意公网主机端口；改成固定时长再回复。上线前改。**已改（同一分支）**：连过 relay 之后回 503 的，都等满 2 倍等待时长（10 秒）再回；200 和 410 照旧立刻回
- [ ] 线上 VPS（不在代码里）：root 允许密码登录、`/var/log/secure` 有 7524 次失败、没有 fail2ban；root 密码在聊天里出现过，要改；CentOS 7.6 已停更

给发版 session（2026-12-07，`fix/relay-admin-activate-edges`）：这次合并只改了开用户的工具 `rapprelay-admin` 和网站的激活接口，app 没有变化。激活接口的改动要随下一次网站部署才生效。

## Linux 0.15.120 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.120`（`7175f1e7` / `c7d59b79`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.120](https://github.com/wizlijun/rapp/releases/tag/v0.15.120) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`/`SHA256SUMS`、`latest.json` 共 12 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.120`（`自由区` 项目下拉去分隔线与多用户 + TCP TLS 1.3/yamux `rapp-relay` 服务端支持）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-wire`/`rapp-conn` 全部 136 项单测、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,448 项测试（含 `test/local_section_test.dart` 与 `test/ui/top_bar_test.dart` 独立复测 151/151 全过）。注：上游服务端 crate `rust/relay/tests/tcp.rs` 在 Linux 回环下有 2 项 yamux 关闭码竞态用例（`close_codes_arrive_as_a_close_line`、`quic_and_tcp_count_together_against_the_connection_caps` 返回 `Lost` 而非 `Line(2/3)`），该服务端 crate 不打入 Linux 桌面端包，按仅改动 Linux 路径范围约束未动上游实现。
- [x] `v0.15.120`（源码 `0a088630`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `rapp center prefs`、`rapp components`/`tokens`、`rapp/2` 密码轮换）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.120` 全部 12 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015120-parity.md`。

## Linux 0.15.121 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.121`（`0717a0de`，在 `origin/main` 已含 Windows-only `v0.15.122` 时切出干净构建分支 `linux-0.15.121`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.121](https://github.com/wizlijun/rapp/releases/tag/v0.15.121) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.121`（自建 `rapp-relay` 单设备并发中继流默认上限从 32 提到 99、修复 TCP 中继断连前等待对端读完 close 行）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`cargo test --locked -p rapp-relay` 全部用例（含此前 `0.15.120` 在 Linux 回环下竞态的 `tests/tcp.rs` 11/11 全过）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,448 项测试（`+5448 ~7` 零失败一次通过）。
- [x] `v0.15.121`（源码 `e5ec49c6`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.121` 全部 9 项资产与 Windows-only `v0.15.122`、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015121-parity.md`。

## Linux 0.15.123 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.123`（`ed15499c` / `37fd8488`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.123](https://github.com/wizlijun/rapp/releases/tag/v0.15.123) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`/`SHA256SUMS`、`latest.json` 共 12 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.123`（总览折叠设备停靠最左侧一列带飞入动画并去掉工牌挂绳孔、总览项目块新增 `自由区` 卡片、`_WallState._move` `AnimationController` 释放崩溃修复、以及 `rapp-relay` 安全审计加固）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`cargo test --locked -p rapp-relay` 全部用例（53 项单测 + 全部集成套件含 `tests/tcp.rs` 12/12 全过）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,452 项测试（`+5452 ~7` 零失败一次通过）。
- [x] `v0.15.123`（源码 `81ff9869`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.123` 全部 12 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015123-parity.md`。

## Linux 0.15.124 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.124`（`f917f35d` / `b6795c85`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.124](https://github.com/wizlijun/rapp/releases/tag/v0.15.124) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.124`（`cf377630` 打开串流前自动还原 Linux X11/Hyprland 与 macOS 隐藏/最小化窗口、修复 `application has no visible windows` 并保持 quiet 探测不打扰原窗口，以及 `3851c00c` 折叠设备工牌去掉系统图标外圈）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、Linux 真机 `cargo test --locked -p rapp-host-linux` 全部 53 项单测（含 3 项新增 `restore_target` 用例）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,452 项测试（`+5452 ~7` 零失败一次通过）。
- [x] `v0.15.124`（源码 `164cc8cb`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.124` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015124-parity.md`。

## Linux 0.15.125 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.125`（`2066ada6` / `4e07f1e9`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.125](https://github.com/wizlijun/rapp/releases/tag/v0.15.125) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.125`（`fe35504f` `需要你` 忽略/静音规则、提醒日志与界面减量，及 `34aa04ca` AI 用量详情 `概览 / 任务 / 每天` 横排等宽标签）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,462 项测试（含 `local_section_test.dart` / `needs_quiet_test.dart` / `needs_log_test.dart` / `needs_you_test.dart` / `ai_usage_test.dart` 独立复测 84/84 全过）。
- [x] `v0.15.125`（源码 `77f2fe2c`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.125` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015125-parity.md`。

## Linux 0.15.126 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.126`（`4684e7a7` / `b89ac36d`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.126](https://github.com/wizlijun/rapp/releases/tag/v0.15.126) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.126`（`d66f4494` 顶栏 `全景` 与范围菜单合二为一、`自由区` 在 `#` 清单中支持多选，及 `88886ebc` 全局设置自定义写作面板快捷键并接入 Linux `WorkerSessionPort` / `FlutterEditor` / `term_keys`，分离窗口 `rapp_windows.cc` 保持 `Ctrl+Enter` 待跟进）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,474 项测试（`+5474 ~7` 零失败一次通过）。
- [x] `v0.15.126`（源码 `7e8a32ae`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.126` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015126-parity.md`。

## Linux 0.15.129 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），跳过 Windows-only `v0.15.127`–`v0.15.128`，基于 `v0.15.129`（`2640c7c0`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.129](https://github.com/wizlijun/rapp/releases/tag/v0.15.129) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`/`SHA256SUMS`、`latest.json` 共 12 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.129`（总览首行指标格支持点击筛选与查看详情、Linux/Windows `Alt+Shift+←/→` 按菜单顺序循环切项目范围、顶栏项目名按剩余宽度自适应显示）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,482 项测试（`+5482 ~7` 零失败一次通过）。
- [x] `v0.15.129`（源码 `eeae8b4b`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.129` 全部 12 项资产及 `v0.15.127`–`v0.15.128`、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015129-parity.md`。

## Linux 0.15.131 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.131`（`235b0252` / `0e0e9a88`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.131](https://github.com/wizlijun/rapp/releases/tag/v0.15.131) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.131`（项目全景本机列常驻与设备贴项目 `#` / 折叠卡片右键长按、全景按钮点图标直达全景与点名字/▾开无分割线 `全部`-优先菜单、开中心服务前已有冲突警告 GUI & `rapp-cli`、折叠卡片紧凑系统图标与全局设置侧栏底部精简）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`cargo test --locked -p rapp-cli` 全部 71 项单测与集成测试、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,489 项测试（`+5489 ~7` 零失败一次通过）。
- [x] `v0.15.131`（源码 `998e028c`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.131` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015131-parity.md`。

## Linux 0.15.132 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.132`（`83ff5a33` / `d57cc7ab`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.132](https://github.com/wizlijun/rapp/releases/tag/v0.15.132) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`/`SHA256SUMS`、`latest.json` 共 12 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.132`（设备贴项目移入设备列头 `⋯` → `项目 ▸` 并补齐 `自由区` / `新项目…` 与卡片一致、去掉顶栏右侧网络强弱标记）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,485 项测试（`+5485 ~7` 零失败一次通过）。
- [x] `v0.15.132`（源码 `c674d427`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.132` 全部 12 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015132-parity.md`。

## 打开串流前先还原隐藏 / 最小化的窗口（fix/restore-hidden-windows，2026-12-03）
起因：Linux 上打开一个窗口全被最小化的 app，报 `rapp-host exited: application has no visible windows`；Windows、macOS 同一个根因（列窗口时把最小化 / 隐藏的跳过了，打开前也不还原）。现在正常打开（不是「看一眼」的探测）时先还原，再串流；运行中按键时窗口全没了，也先还原。
- [x] macOS + Linux 已合进 main（cf377630）。Mac 上：`swift build`；host-linux 交叉 `cargo check` / clippy `-D warnings`（x86_64-unknown-linux-musl）；Hyprland `restore_target` 的单测在临时 crate 里跑过（host-linux 的测试这台 Mac 链接不了）。
- [x] **Windows 部分（分支 `fix/restore-minimized-windows-win`，`a3ad2e37`）已在 Windows 实机过 `scripts/check-windows.ps1` 并合入 main**：全量 `cargo clippy --workspace --all-targets -- -D warnings`（0 warnings）、全量 Rust 测试（`rapp-host-windows`、`rapp-host-core`、`rapp-svc-windows` 44/44 + `boundary` 6/6、`rapp-term` ConPTY、`rapp-testkit` 全部套件含偶发负载项单跑均全过）及 `flutter analyze` + 全量 Flutter 测试（5,450+ 项）全部通过。
- 实机检查（都没做过）：
  - [ ] macOS：⌘H 隐藏的 app、窗口全最小化的 app，从 B 打开都能看到窗口；会话中把窗口全最小化后在 B 上打字，窗口回来、字打进去；「看一眼」不会把窗口拉出来
  - [ ] Linux X11：窗口全最小化、或在别的虚拟桌面，打开后窗口回来并开始串流
  - [ ] Hyprland（Omarchy）：窗口在 scratchpad（special workspace）或别的工作区，打开后被拉到眼前
  - [ ] Windows：窗口全最小化的 app 打开后被还原；缩到托盘的 app（比如微信）2 秒后被再启动一次、主窗口出来；运行中全最小化后按键先还原
- 定了：缩到托盘的 app 2 秒后再启动一次 exe 保留（和 macOS 的“重新打开”一致；不是单实例的 app 会多开一个窗口，可以接受）。
- [x] **已修复 main 上两处 `rapp-svc-windows` 失败并过 Windows 门禁**：(1) `rust/svc-windows/src/install.rs` 新增跨平台 `parent_win` 替代 `Path::parent()`，使 `cleanup_user_mode_leftovers_works_even_after_run_value_already_removed` 在 Windows 与 Unix 宿主上均稳定通过；(2) `rust/service/src/ai_usage/mod.rs` 注释移除字面量 `CreateProcessAsUserW`，使 `rapp-svc-windows --test boundary`（6/6）在全平台通过。

## 「需要你」的忽略、提醒日志、界面减量（规格 `docs/superpowers/specs/2026-12-03-rapp-needs-ignore-design.md`，分支 `feat/needs-ignore`）

- [x] 每行一句话、最多一个按钮、✕；✕ 忽略到出现新状况；「已忽略 N」里「这类以后不提醒」和「恢复」；去掉「1小时内不再提醒」。
- [x] 忽略记录存 `devices/<id>/needs-quiet.json`，连着中心服务就同步（`needs-quiet` 文档）。
- [x] 提醒日志 `devices/<id>/needs-log/YYYY-MM-DD.jsonl`，全局设置「记下提醒和我的处理」，默认开。
- [x] 2026-12-08（分支 `fix/needs-plain`）：负载和 AI 额度行只提醒，没有按钮、不再推荐别的设备；负载点 ✕ 就一直忽略。
- [ ] **2027-03-03 前后：回顾提醒日志**，定保留策略、要不要同步到中心服务、怎么让助理据此降权（用户 2026-12-03：「一直保留着，等 3 个月后再决策」）。
- 实机检查：
  - [ ] 1. 负载告警点 ✕：计数减一，「已忽略 1」出现；重启 app 后仍在「已忽略」里。2026-12-09 看 Mac 的提醒日志：本机内存 00:10 重启后仍是已忽略（`quiet: true`）。还差在界面上点一次 ✕ 看计数
  - [ ] 2. 同一台设备负载恢复正常一分钟后再告警，或从注意升到危险：都不再出现，在「已忽略」里点「恢复」才回来（2026-12-08 改，规格 §12）。2026-12-09 看 Mac 的提醒日志：本机内存 12-08 22:01 忽略后又告警 6 次（都是注意），全是 `quiet: true`，没有弹提示。还差升到危险和点「恢复」
  - [ ] 3. 终端里的程序问了新问题：被忽略的那一行重新出现
  - [ ] 4. Mac 上忽略，连着同一个中心服务的 iPhone 上也不见了；iPhone 上「恢复」，Mac 上回来。2026-12-09：Mac 的 `needs-quiet.json` 里有 3 条一直忽略的负载，Mac 的日志里没有点忽略的记录，应是从别的设备同步来的。还差照这一条两头各点一次
  - [ ] 5. 手机首页资源卡「知道了」后重开 app 仍不出现
  - [ ] 6. 数据目录 `devices/<本机id>/needs-log/` 里有当天的 jsonl，打开、点按钮、忽略都有记录

## 写作面板快捷键可以改（写作面板规格 W8 的 2026-12-03 补充，分支 `feat/composer-hotkey`）

- [x] 「全局设置」输入法开关下面一行「写作面板快捷键」：改 / 恢复默认；存 `composer_hotkey`；窗口、编辑器（Flutter 和 macOS 原生）、画面分流（macOS、Windows/Linux）、终端都读它。
- [ ] **Linux 分离窗口还写死 Ctrl+Enter**：`gui/linux/runner/rapp_windows.cc` 两处（编辑器里切回画面、画面上打开面板）。要从 Dart 传 `composer_hotkey`（macOS 键码 + 修饰位；文件里已有 GDK keyval → macOS 键码的表）进来比较。归 Linux session，这台 Mac 编不了 GTK。
- [ ] Swift 单测（`KeyRoutingTests`、`ChannelTests` 新加的）这台 Mac 没有 XCTest 跑不了；同样的断言用 swiftc 单独编 `KeyRouting.swift` 跑过。有 Xcode 的机器上跑一次 `swift test --filter "KeyRoutingTests|ChannelTests"`。
- 实机检查（macOS、Windows、Linux 各一遍）：
  - [ ] 1. 改成 ⌥↩（Alt+Enter）：画面上按它打开写作面板，再按回到画面；Ctrl+Enter 不再打开
  - [ ] 2. 画面有焦点时按新快捷键，远端收不到这个键
  - [ ] 3. 终端会话里按新快捷键打开写作面板
  - [ ] 4. 重启 app 后还是新快捷键；「恢复默认」回到 Ctrl+Enter

## 范围切换快捷键和顶栏项目名（分支 fix/project-name-width，2026-12-03）

- [ ] Duo 展开（约 615–669pt 宽）选中一个项目：顶栏按钮带名字；开着远程会话、窗口菜单也在时，名字至少显示几个字（估算 615 宽刚好够 96）
- [ ] Duo / iPad 接实体键盘：⌃⌘← ⌃⌘→ 能切范围，远程画面有焦点时也行；菜单里两行写着 ⌃⌘← ⌃⌘→；拔掉键盘后不写
- [ ] Windows：Alt+Shift+← / → 能切，不会触发切换输入法；写作面板里是选到行首（Flutter 文本框自己的），不切范围
- [ ] Linux（Hyprland / GNOME）：Alt+Shift+← / → 没有被窗口管理器占用
- [ ] macOS 写作面板（原生编辑器）里 ⌃⌘← ⌃⌘→ 能切范围（ComposerNative.m 只做过语法检查）

## 项目全景里的设备 + 全景按钮（2026-12-03，feat/project-devices）
规格：`docs/superpowers/specs/2026-12-03-rapp-project-devices-design.md`。另外同批：开中心服务前警告（fix/center-warn-menu）、项目菜单「全部」放第一。
- [ ] 实机①：切到一个项目的全景，本机列（或本机卡片）在；没人接入时是折叠卡片，点开能展开
- [ ] 实机②：在某台设备列头部点「#」勾上项目 A，切到 A 的全景，这台设备一直在，列里只有 A 的会话；在另一台设备（iPad）上也看得到这个标签
- [ ] 实机③：折叠卡片右键/长按能打开「#」列表
- [ ] 实机④：顶栏全景按钮：点图标或名字（连同四周留白）直接去当前项目的全景，再点回到窗口；只有点右边的 ▾ 出菜单（2026-12-07 改，fix/overview-split），「全部」在第一行、没有分割线
- [ ] 实机⑤：设备页打开「中心服务」，网里已经有一个时先弹框；取消不开
- 发现：中心服务（本机 250068177）里存着 156 台 `test-a` 测试设备，测试时还在往真中心服务上报（2026-12-03 rapp-center.log 里 from 05817f8d 等），要查是哪组测试连到了真的 8102

## 多账户：一台 Mac 上几个系统账户各用各的 rApp（2026-12-03）

设计稿：`docs/superpowers/specs/2026-12-03-rapp-multi-account-design.md`，计划：`docs/superpowers/plans/2026-12-03-rapp-multi-account.md`。分三段：段一端口（`feat/multi-account-ports`）、段二屏幕与键鼠（`feat/multi-account-screen`）、段三升级（`feat/multi-account-upgrade`）。

- 合并顺序：段二（屏幕与键鼠）先合并，再合段一（端口）。段一让第二个账户的服务起得来；没有段二时，从远处操作不在屏幕上的账户的桌面，键鼠会落到屏幕上那个人的桌面里（设计稿 §1、§5）。
- [ ] 网站（`website/index.html`）现在没有放技巧的段落；要放的话，把 README 那一节搬过去（中、英、日）。
- [ ] 申请 Persistent Content Capture（设计稿 §10，用开发者账号填申请表，用户做）。

### 二期：账户在后台也能远程操作（2026-12-04）

设计稿：`docs/superpowers/specs/2026-12-04-rapp-multi-account-background-input-design.md`，计划：`docs/superpowers/plans/2026-12-04-rapp-multi-account-background-input.md`，分支 `feat/multi-account-background-input`。

- [x] 去掉一期“不在屏幕上就只能看”：后台照常操作；解锁打字和锁屏仍只在屏幕上做。
- [x] 后台账户的远程会话只挡整机睡眠，不再让屏幕前的人不进屏保、不锁屏。
- [x] 解锁打字逐键确认“在屏幕上且仍锁着”。
- [x] 切换账户那一刻抓屏偶尔被系统停掉（实测 2 次里 1 次）：12 s 内重开，不结束会话。
- [x] 本机页：多个账户同时登录时一行提醒（读 `who` 的 `console` 行）。
- 2026-12-04 本机自动检查：屏幕交给登录窗口后，在后台新开的会话里点击、双击、拖动、右键、滚动、文字（含中文）、⌘A 和删除、⇧B、粘贴、Fcitx5 拼音全过；`pmset -g assertions` 里后台只有 `PreventUserIdleSystemSleep`，在屏幕上有显示器、整机和用户活动三项。会话开着时切走、切换瞬间抓屏被停后重开这一条只靠代码和表测试，没有在实机上碰到第二次。
- [ ] 许可协议：macOS 许可里 “Remote Desktop Connections” 一节，用户自己读原文判断（设计 §3）。
- [ ] App Store：现在的 Mac 被控端整体过不了 Mac App Store（没开沙盒、AX、自己升级、私有接口），以后分成“商店里只有控制端、被控端官网下载”（设计 §6）。

### 多账户实机检查（§8）

要第二个系统账户（标准用户）。全部做完前不勾。

三段都随 0.15.136 发出（2026-12-04，用户定「现在发」），发布早于这里的实机检查。0.15.135 虽然代码里已有段二，但只出了 Windows 包，段二只改 macOS，所以 Mac 用户从 0.15.136 起才拿到。

- [x] 1.（段一）只有一个账户：端口还是 22028 / 22029 / 8102，没有 `port_shifted`。同一个账户手动再起一份服务：第二份立刻退出，说“已经在运行”，没有占到 22030 / 22031。
  - 2026-12-04 0.15.140 实测：`ports.json` 是 22028/22029，中心服务 8102，`service.log` 无 `port_shifted`；手动再起 `rapp-service` 立刻退出（退出码 0，`already running for this user`），22030/22031 没人占。
- [ ] 2.（段一）A 在跑，B 登录后启动 rApp：B 的服务起来，用的是 22030 / 22031，B 的界面和命令行连的是 B 自己的服务。两台设备都在线，互相看不到对方的应用和终端。
- [ ] 3.（段一）都退出，B 先启动、A 后启动：B 还是 22030 / 22031，A 还是 22028 / 22029。
- [ ] 4.（段一）两边都开中心服务：一个 8102，一个 8103；各自的状态不串。
- [ ] 5.（二期）B 在后台、A 在屏幕上：从远处操作 B 的桌面和应用都生效；**A 的屏幕、鼠标、窗口没有任何反应**。
- [ ] 6.（二期）同上，B 的控制端开着“连上时自动输入”解锁密码：A 的屏幕上**没有被打进任何字**。
- [ ] 7.（二期）同上，A 闲置到设定的时间，**A 照常进屏保、锁屏**；B 的最后一个会话结束，A 的屏幕**没有被锁**。
- [ ] 8.（二期）A 用快速切换退到登录窗口：A、B 都能从远处各自操作自己的桌面；会话开着时切换账户，会话不断（最多重连一下画面）。
- [ ] 8b.（二期）两个账户都登录时，两边本机页都有「这台 Mac 上有多个账户同时登录……」那行；退出一个后那行消失。
- [ ] 9.（段二）换入口以后的手感，单账户下逐项试：点击、双击、拖动、滚动、打字、中文输入法、组合键、粘贴、右键菜单；终端、浏览器、Claude 客户端各试一遍。
  - 2026-12-04 本机自动对比（不算勾）：一个记录收到事件的小应用，旧 rapp-host（0.15.129，走 `.cghidEventTap`）和 main 8c5c55f0 的 rapp-host 各跑一遍同样的输入：点击、双击（clickCount 1、2）、拖动、右键、滚动、整段文字（含中文和 ✓）、⌘A 后删除、a 和 ⇧B、粘贴（剪贴板复原）、Fcitx5 拼音 `nihao` 加空格出「你好」。两边全过，结果一样。还没试：终端、浏览器、Claude 客户端，和从另一台设备真连。
- [ ] 10.（段二）锁屏上的解锁输入照常。
  - 还没试（要锁屏、输密码）。解锁仍走 `.cghidEventTap`，段二只多了“本账户在屏幕上”的判断。
- [ ] 11.（段三）B（标准用户）的本机页：升级那一行写「由安装 rApp 的账户升级」。A 升级后，B 的服务空闲时自己重启到新版。
- [ ] 12.（段一）B 新建数据根时默认设备名是「主机名-账户名」。

## Mac 包标识换成 com.rapphub.rapp（App Store 一条记录管 iPhone/iPad/Mac，2026-12-03 用户定）

- [x] 过渡：自动更新放行「只把包标识从 com.rapp.rapp 换成 com.rapphub.rapp、其余签名要求不变」这一步（feat/bundle-id-bridge，main 5b641474）
- [x] 切换：`feat/bundle-id-switch`。用户要求尽早发（2026-12-03），过渡版打完 tag 就合并，没等 3 天。代价：过渡版发出后没来得及升级的 Mac，自动更新会被拒，要手动装 pkg
- [ ] 切换版的发版说明要单独一条写：升级后要在「隐私与安全性」里重新打开 rApp 的「录屏与系统录音」和「辅助功能」
- [ ] 切换版发出后实机看：自动更新能从过渡版换过去；登录项里 rApp 的名字和图标正常；被控端密码（钥匙串）还在
- [ ] App Store Connect 建 App 记录（iOS + macOS，套装 ID com.rapphub.rapp），之后申请 Persistent Content Capture

## Linux 0.15.134 版本跟随对齐与发布（2026-12-03）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.134`（`1040d680` / `c43124a1`，合并覆盖 `0.15.133`–`0.15.134`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.134](https://github.com/wizlijun/rapp/releases/tag/v0.15.134) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.133`–`0.15.134`（多账号 Mac 仅观看客户端提示与 `rapp-host-core` 状态、macOS `com.rapphub.rapp` 包标识过渡/切换及网站 `/privacy`）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`cargo test --locked -p rapp-host-core -p rapp-update`（119/119 通过）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,488 项测试（`+5488 ~7` 零失败一次通过）。
- [x] `v0.15.134`（源码 `b7fe82e6`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.134` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015134-parity.md`。

## Linux 0.15.136 版本跟随对齐与发布（2026-12-04）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.136`（`b0ba4aed` / `3c265c6b`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.136](https://github.com/wizlijun/rapp/releases/tag/v0.15.136) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.136`（多账户三段：`local/ports.json` 本机 IPC 端口发现与顺移、单账户/数据根实例锁、中心服务换端口与安装账户升级/空闲重启文案）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-service`（311/311）/`rapp-cli` update/`rapp-testkit`（`state_p1` 16/16、`update` 45/45）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,495 项测试（`+5495 ~7` 零失败一次通过）。
- [x] `v0.15.136`（源码 `41fe7928`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.136` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-03-linux-015136-parity.md`。

## Linux 0.15.137 版本跟随对齐与发布（2026-12-04）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.137`（`60294b7d` / `953ff73e`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.137](https://github.com/wizlijun/rapp/releases/tag/v0.15.137) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.137`（项目和自由区常驻「终端」「桌面」卡片不再消失、常用按项目筛选、本机列精简「没有打开的 app」）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,497 项测试（`+5497 ~7` 零失败一次通过）。
- [x] `v0.15.137`（源码 `e052a5d9`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.137` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-04-linux-015137-parity.md`。

## Linux 0.15.138 版本跟随对齐与发布（2026-12-04）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.138`（`b891d2a3` / `50cf5999`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.138](https://github.com/wizlijun/rapp/releases/tag/v0.15.138) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.138`（打开应用免填包名并按常用/经常打开/运行中排序、支持远端 Mac 已安装「其他应用」`Op::ListInstalled` 列出与直启、总览直接列出已开终端/应用及 >6 折叠、项目未打开成员虚线卡、顶栏 `< >` 后退/前进及「最近」「别处开着」、手机铺满画面语音优先）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-host-core`、`rapp-service --lib`、`rapp-testkit`（`host_session` 74/74、`device_password` 23/23、`hub` 61/61、`service` 64/64）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,586 项测试（`+5586 ~7` 零失败一次通过）。
- [x] `v0.15.138`（源码 `f3232d72`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.138` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-04-linux-015138-parity.md`。

## Linux 0.15.139 版本跟随对齐与发布（2026-12-04）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.139`（`0027f579` / `a78713a4`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.139](https://github.com/wizlijun/rapp/releases/tag/v0.15.139) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`/`SHA256SUMS`、`latest.json` 共 12 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.139`（随上游 `0.15.138`–`0.15.139` 版本发布与发版说明同步）：更新 `scripts/package-linux.sh` `README-LINUX.txt`，通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,586 项测试（`+5585 ~7` + `local_section_test.dart` 51/51 单独复跑全过）。
- [x] `v0.15.139`（源码 `ddc9f6d2`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.139` 全部 12 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-04-linux-015139-parity.md`。

## 手机消息显示时间、新的在前（2026-12-07，feat/phone-msg-time）

- [x] 手机首页的消息卡片和消息行显示发送时间（今天只写时分，昨天写「昨天」，更早写日期）；消息新的在前；正在看的那条不会被新到的顶掉，切到后台再回来从最新的看起
- [ ] 实机：手机上看到消息带时间、最新的在最上面；点「知道了」后换成剩下里最新的一条

## 豆包说完直接发到远端（2026-12-07，feat/dictation-clip，规格 `docs/superpowers/specs/2026-12-07-rapp-dictation-clip-design.md`）

- [x] 代码、单测、「全局设置」开关
- 2026-12-07 用户决定不等实机，直接合并发版；下面几项发出后再看
- [ ] 1 装了豆包的 Mac：点一下远程应用画面，用豆包说一句，文字直接出现在远端；`sync.log` 里有 `dictation` 的 `found …`、`#1 start`、`#1 text`
- [ ] 2 「直接回车且隐藏」开着会回车，关着只填字；文字终端也试一次
- [ ] 3 说完马上切到别的应用或别的会话：不发，文字还在剪贴板
- [ ] 4 平时 ⌘C、从远端复制：都不会被发出去
- [ ] 5 豆包和 rApp 用同一个键：只发一遍
- [ ] 6 macOS 的粘贴提示：选允许以后不再问；拒绝时有提示
- [ ] 7 豆包要切成当前输入法才能说话的话，看「打开写作版时切到中文，回到画面时切回英文」会不会把它切走
- [ ] 8 装了豆包的 Mac 和 Windows：没有「按住说话」，「内置语音输入」是关的；打开后按钮、快捷键和几行设置都回来，重启后还在
- [ ] 9 没装语音输入法的机器：和以前一样

## 连接串：一次粘贴就加好一台设备（2026-12-07，feat/connect-string，规格 `docs/superpowers/specs/2026-12-07-rapp-connect-string-design.md`）

- [x] 「本机」页「复制连接串」、「添加设备」里「粘贴连接串」、命令行 `rapp connect`；单测和服务、hub 的端到端测试
- [ ] 实机 1 Mac 上复制，同一 Wi-Fi 的 iPhone 上粘贴，一次连上
- [ ] 实机 2 用微信发这一串，从聊天里复制出来粘贴，一次连上
- [ ] 实机 3 控制端已经设了自己的中继：粘贴后中继和 key 没变，原来的设备都还在
- [ ] 实机 4 改设备密码后粘贴旧串：提示要新的连接串
- [ ] 第二个账户的开通（`scripts/probe-second-account/README.md` 的 S1–S6）：要先在系统设置里打开「屏幕共享」；过了再设计主账号里的「登录其他账户」

## 支持 Host：emit 说明原因、套接字入口、Host 组件（2026-12-07，feat/emit-why、feat/ipc-unix-socket、feat/host-component）

规格：`2026-12-07-rapp-emit-why-design.md`、`2026-12-07-rapp-ipc-unix-socket-design.md`、`2026-12-07-rapp-host-component-design.md`

- [x] `rapp emit --json` 带 `why`（`queued` / `no_service` / `no_center`），`--strict` 没送达时退出码 3。各平台都有（合并 a1a066b7）
- [x] 本机服务多一个 `<数据目录>/local/ipc.sock`，`rapp` 先试它再走 TCP。只在 `cfg(unix)` 下（合并 f4daa34a）
- [x] 组件 `host`，默认关，只支持 macOS；Windows 和 Linux 的组件列表里多一行「不支持」（合并 feat/host-component）
- [ ] 请 Windows 的集成会话留意这 3 次合并：没有改 `cfg(windows)` 里的代码，Windows 上只做过类型检查，没有链接、没有跑。改到的共用代码：
  - `rust/service/src/ipc.rs`、`rust/cli/src/ipc.rs`：连接改成不分 TCP 还是套接字
  - `rust/service/src/components/mod.rs`：`Component` 多了 `check_saved`
  - `rust/term/src/pty/holder.rs`、`reports.rs`：窗口送来的焦点、鼠标和查询应答不再算“有人打过字”
  - `rust/term/src/pty/hook/rapp.bash`：提示符标记变成 `133;A;rapp=1`，Git Bash 也用它；`HOOK_V` 是 5
  - `rust/term/src/serve.rs`：新请求 `named`、`open_named`（Windows 上 `open_named` 回 `unsupported`）；问的人走了就不再送 `reply`
- [x] 实机 1 `rapp emit info --json --strict "x"`：`queued`，退出码 0（0.15.147，2026-12-08）
- [x] 实机 2 沙箱只放行 `~/rapp/local/ipc.sock` 时，`rapp emit` 能送达（Host 的沙箱里还放行着 `local/term/pty`；`rapp tokens` 也能用）
- [x] 实机 3 打开 `host` 组件，结束 Host 的程序，5 分钟内回来并做 1 轮巡检（29 秒回来，同一个终端，1 分半做完巡检）
- [x] 实机 4 停在确认框 2 分钟，手机上出现提醒；停了 6 分多钟，没有送“巡检”；答复后 25 秒内发出撤销。用户只看到提醒，没看到卡片，所以 `blocked_minutes` 保持 2
  - [ ] 手机上提醒是不是真的消失了，用户没有说
  - [x] 手机首页的卡片写程序名，不写终端名，看不出是 Host（这多半是没认出卡片的原因，没有确认）。现在程序名后面写终端名，「在干活的」「做完没看的」也写；名字就是程序名时不重复（fix/host-gaps）
  - [ ] 手机上看一眼：Host 停在确认框时，卡片第一行有 `taichi-mori`
- [x] 实机 5 点一下 Host 的窗口再离开，下一次巡检照常（用脚本切到前面 1 秒再切回）
- [x] 屏幕上有不相干的系统询问时也开得了新终端（fix/host-gaps）。以前一个测试程序留下的防火墙询问就挡住了 `rapp term open`，没人看着时 Host 会回不来。现在：
  - 原来就在的询问不拦，照样开；10 秒窗口没出来才说是它
  - 开的过程中新冒出来的询问，还是马上停下并说出来
  - 因为某个询问没开成，它还在时 5 分钟内不再开，免得点掉以后一下子出来好几个窗口
  - 真机核对过：系统提示框还在时，读得到它的窗口编号，Terminal 照样开出新窗口。没有用装好的 app 走一遍
- [ ] 实机 7 装上新版后，屏幕上留一个不相干的系统询问，`rapp term open` 能开出终端
- [x] 在 Host 的输入框里打了字又删掉、打开菜单又取消，巡检不再一直停着；真有没发出去的字，停 10 分钟后往手机发 1 次提醒（fix/host-unsent，2026-12-09）
- [ ] 实机 8 装上新版后，在 Host 空闲时输入 `/resume` 再按 Esc，下一次巡检照常到
- [ ] 实机 9 在 Host 的输入框里留几个字不发：到点后约 10 分钟手机上出现提醒；删掉后巡检恢复，提醒消失
- [ ] 实机 6 重启电脑，5 分钟内 Host 回到岗位

### Host Agent 终端：定时送的话由用户写、去掉确认框提醒、Host 标记、巡检和派活 skill（2026-12-09，feat/host-agent-terminal）

规格 `docs/superpowers/specs/2026-12-09-rapp-host-agent-terminal-design.md`，计划 `docs/superpowers/plans/2026-12-09-rapp-host-agent-terminal.md`。组件配置升到第 2 版，正在用的 Mac 升级后不用改配置。

- [ ] 实机 1 装上新版后不改配置：Host 照常在、到点收到「巡检」；`components.json` 里 `host` 有 `say`、`config_version` 是 2，没有 `patrol_minutes`、`blocked_minutes`；再重启一次服务，配置不变
- [ ] 实机 2 `say` 改成每 1 分钟送「你好」：到点收到「你好」
- [ ] 实机 3 去掉 `say`：不再定时送话；结束里面的程序，1 分钟内照样被重新运行
- [ ] 实机 4 停在确认框 3 分钟：组件没有发 `ask`；手机「需要你」里照常有这个确认框；这期间没有送话进去
- [ ] 实机 5 输入框里留几个字不发，等 10 分钟以上：手机收到 1 条「<终端名> 的定时送话停了…」（`key` 是 `host-say-stuck`）；删掉字：下一次到点正常送，提醒消失
- [ ] 实机 6 `rapp term ls --json` 里 Host 那一行有 `"host_agent":true`，别的行没有；电脑的终端列表、设备页和手机卡片上有「Host」标记；关掉组件：标记没了，终端还在
- [ ] 实机 7 在 Host 终端里对不是它开的终端 `rapp term end`、`rapp term send --answer`：都是退出码 5
- [ ] 实机 8 `rapp components set host` 带 `patrol_minutes` 或 `blocked_minutes`：被拒，提示里说该怎么改
- [x] 第 10 条前半（2026-12-09，用 0.15.165 的 rapp，`claude -p` 在 rapp 终端里跑）：装上 `rapp-host-patrol` 送「巡检」，它用了 skill、跑了 `rapp term ls`、一句话结束。第一次它把日志行记进了目录里现成的一个文件，skill 已改成默认记在 `patrol.log`
- [ ] 第 10 条后半：另一个终端停在确认框，下一次「巡检」它在自己的终端里提问，手机「需要你」里看得到（要交互的 Host，没跑）
- [x] 第 11 条（2026-12-09，同上）：装上 `rapp-host-dispatch` 交「另开一个终端生成写着 ok 的文件交回来」：开了终端、送了任务、答复了自己开的那个终端的信任框、等到停下、`rapp res get` 取回 `ok.txt`、`end` 收回；全程用编号
- [x] 第 12 条：`AGENTS-host.md` 由 2 个 skill 拼成，3 份里没有用户名字、目录、设备号
- 已知：通知的 `key` 不分设备，2 台电脑都开着 Host 时，一台的 `clear` 会盖掉另一台的通知（规格里写了，没改）
- 已知（评审，2026-12-09）：`rapp update rollback` 回到旧版后，旧版不认 `say`，Host 组件显示「配置有误」；这时按旧格式重存配置，再升回新版也不会再转（版本号已是 2），要按新格式重写一次。规格 §6 没提回退
- 已知（评审）：手改 `components.json`、不写 `config_version` 的新格式配置会被当成旧的：没有 `say` 的会被加上每 15 分钟「巡检」
- 已知（评审）：升级后清旧提醒（`host-blocked`）的标记只在内存里；升级后、第一次看之前服务就停了，旧提醒可能留在手机上
- [x] 手机从中心服务读的卡片，标记以前要等下一次变状态才出现；用户定了修（D3），标记变了也送一次（fix/host-decisions）
- [ ] 实机：派活时子终端问「信任这个目录吗」Host 自己答；问要删文件或联网的命令时，Host 先在自己的终端里问（D1）
- [ ] 实机：别的终端停在确认框，第一轮巡检不提，下一轮还停着才提（D2）
- [ ] 没有跑过的：fish 的钩子、bash 4 以上

## iOS 上架：商店版与演示模式（feat/ios-store，2026-12-08）

规格：`docs/superpowers/specs/2026-12-08-rapp-ios-store-demo-design.md`

- [x] `RAPP_STORE=1 scripts/build-ios.sh ipa`：不带雾凇、微信语音、主题里的电影标志图，编完自动核对；加隐私清单
- [x] 演示模式：「还没有设备」卡片的「看演示」。iPhone 18 Pro Max 和 iPad Pro 13 模拟器走过进入、打开会话；iPhone 上还走过回答、退出
- [x] 主题名换成 Hologram、Terminal、Ink（app 和官网，各语言都用英文）
- [ ] 真机看一遍演示：切到后台再回来，会话能接上；安卓也看一遍（没在安卓上跑过）
- [x] GPLv3 第 7 条的 App Store 附加许可：`LICENSE-APP-STORE.md`。用户 2026-12-08 转告 frankdzh 同意；商店版链接进去的第三方代码里没有 GPL（Rust 依赖按 cargo metadata 核对，librime 包里没有 octagram 插件）
- [ ] 请 frankdzh 留一份书面同意（GitHub 评论或邮件），仓库里现在只有用户的转告
- [ ] 官网和别的安装包里还带着主题的电影标志图，要不要也去掉由用户定
- [ ] 中国大陆 App 备案；之后填备案号、安全评估、AIGC、销售地区
- [ ] 审核联系人、连真电脑的录像、加密出口合规的回答

## Linux 0.15.144 版本跟随对齐与发布（2026-12-08）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.144`（`2ddd7406` / `53f2b9ea`，合并覆盖 `0.15.140`–`0.15.144`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.144](https://github.com/wizlijun/rapp/releases/tag/v0.15.144) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows x64 `.exe`/`.zip`、`latest.json` 共 11 项资产及 `Latest` 标记）。
- [x] 补齐 Linux 入口分发与对齐 `0.15.140`–`0.15.144`（在 `scripts/linux/rapp` 新增 `connect` CLI 子命令分发，并在 `scripts/test-linux-launcher.py` / `scripts/test-linux-bundle.py` 补齐 `rapp connect`、`rapp emit --json` `why: queued`、`local/ipc.sock` Unix 套接字入口与 `host` 组件检查；对齐总览注意力折叠、全局内置语音开关、手机消息时间、连接串与顶栏 `全部` 全景拆分按钮）：通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-wire`、`rapp-cli`、`rapp-term`（lib + `reply` + `shell_hook`）、`rapp-service --lib`（353/353）、`rapp-testkit`（`connect` 9/9、`ipc_sock` 5/5）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,652 项测试（`+5652 ~7` 零失败一次通过）。
- [x] `v0.15.144`（源码 `240de300`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `local/ipc.sock`、`rapp connect`、`rapp emit --json` 与 `host` 组件）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.144` 全部 11 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-08-linux-015144-parity.md`。

## Linux 0.15.145 版本跟随对齐与发布（2026-12-08）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.145`（`39dc923e` / `f1787def`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.145](https://github.com/wizlijun/rapp/releases/tag/v0.15.145) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 补齐 Linux 入口分发与对齐 `0.15.145`（在 `scripts/linux/rapp` 新增 `ctx` CLI 子命令分发，并在 `scripts/test-linux-launcher.py` 覆盖 `rapp ctx ls/here/init`；对齐项目上下文发现、颜色主题名与移动端演示模式）：通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-cli`（176/176 含 `ctx` 集成测试）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,665 项测试（`+5665 ~8` 零失败一次通过）。
- [x] `v0.15.145`（源码 `ef5ef0cb`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.145` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-08-linux-015145-parity.md`。

## Host 管终端的 6 条命令，第 1 段（2026-12-08，feat/term-commands-p1，规格 `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`）

- [x] `rapp term ls / open / send / read / wait / end`，只管本机；终端记着是谁开的，结束和答复只限开它的终端；开、收、答复各留一行痕
- [x] 规格 §9 第 1 段的 1–8、10 的后半、11 有自动测试（`rust/testkit/tests/term_cmds.rs`，真的服务、`rapp-term`、`rapp-cli`，窗口和 Claude Code 是测试自己的替身）
- [ ] （Terminal 已过，2026-12-08；Ghostty 没试）实机 1 在 Terminal 和 Ghostty 的 rApp 终端里各 `rapp term open --name w -- zsh`：终端 app 没有跳到前台；Ghostty 里是同一个窗口的标签页，Terminal 里是单独的窗口
- [ ] 实机 2 Terminal 没有在运行时 `open`：看它会不会跳到前台，会不会多出一个空窗口。`open` 报“10 秒里没有起来”之后窗口才到的，启动文件已经删了，会留下一个没用的窗口：看它是什么样子，要不要替人关掉
- [ ] 实机 3 macOS 第一次问要不要让 rApp 控制 Terminal：命令说清要先答复，没有多出终端；允许后再开一次能成
- [x] （2026-12-08，修了下面的缺陷以后过）实机 4 真的 Claude Code 停在确认框：`send` 退出码 4，确认框还在；`send --answer <状态号>` 生效；再用同一个状态号是退出码 3
  - [x] （fix/term-answer-key 已修，用真的 Claude Code 答过 3 个连着的框：一个字符当按键送，不带回车；更长的文字拒绝，退出码 2）缺陷（Claude Code 2.1.339）：`send <会话> 1 --answer N` 退出码 0，但没有答复：文字按粘贴送，落进输入框或没有作用，框还停着；之后手机和命令的答复都因为“有人打过字”被拒。`send <会话> '' --no-enter --keys 1 --answer N` 和 `--keys Enter` 都生效，旧状态号再用是退出码 3
- [ ] 实机 5 Claude Code 的输入框里有灰色建议时 `read`：没有这段字，`--json` 的 `cut` 里有；提示行等别的暗色字还在
- [x] 实机 6 严格沙箱、放行 `~/rapp/local/ipc.sock` 的 Claude Code 会话里 `rapp term ls`：有结果（那个沙箱还放行着 `local/term/pty`）
- [ ] 实机 7 默认 shell 是 fish：`open -- 命令` 能跑，带空格、引号、反斜杠的参数原样到达（这台没装 fish，引号只按文字查过）
- [x] （送了 9 次，没有发生）实机 8 真的 Claude Code 闲着时 `send`，接着 `wait --after`：它开始干活之前，状态文字或进度要是先变了一下，状态号会加 1，`wait` 就提前返回 `idle`。看会不会发生
- [ ] 已知的限制：窗口卡住时，`wait` 刚打印 `done` 就 `read`，可能少最后一小段输出；再 `read` 一次就有
- [ ] 没有验证的：iTerm（这台没装），用的是 `open -g -a iTerm`
- [ ] 给 Windows 的集成会话：没有改 `cfg(windows)` 里的代码，Windows 上只做过类型检查，没有跑。`ls`、`send`、`read`、`wait` 走共用代码；`open` 回 `unsupported`，`end` 和 `--answer` 因为终端不记是谁开的，都是退出码 5。补上要改 `serve.rs` 里 Windows 的 `start`，让终端带上名字和是谁开的，并过 Windows 的门禁
- [ ] `feat/session-resources-p1`（`rapp res`）合并后，`<会话>` 的解析改成共用 `rust/cli/src/session.rs` 的 `parse`

## 会话资源第 1 段：rapp res add / ls / get / put（feat/session-resources-p1，2026-12-08）

规格：`docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md`；计划：`docs/superpowers/plans/2026-12-07-rapp-session-resources-p1.md`

- [x] 4 条命令：`add`（终端里把文件交出去）、`ls`、`get`（取到本机 `files/from/<设备>/…`，断了接着传）、`put`（送进别的设备的会话 `files/from/<发送方>/<年月日>/`）；两边各留一行 `res-log`；拒绝名单 5 处写死
- [x] 规格 §10 第 1 段 9 条都有测试（`rust/testkit/tests/res.rs`、`rust/service/src/res/` 里的单测）；用符号链接的测试只在 `cfg(unix)` 下跑
- [ ] 请 Windows 的集成会话留意：新代码只做过 Windows 的类型检查，没有链接、没有跑；符号链接的测试都在 `cfg(unix)` 下
- 实机检查（两台 Mac：A 和 B，B 要装同一个版本；A 的会话编号在 A 的终端里 `echo $RAPP_TERM`，或看 `add` 打印的地址）：
  - [ ] 1 A 的终端：`echo hi > /tmp/a.md; rapp res add /tmp/a.md`，打印一个地址。B：`rapp res ls <A 的名字>/<会话>` 看得到这一行；`rapp res get <地址>` 打印的路径是 `~/rapp/files/from/<A 的编号>/private/tmp/a.md`（Mac 的 `/tmp` 是指向 `/private/tmp` 的链接，清单记的是解开后的路径），`cmp` 和原件一样
  - [ ] 3 A 上交出一个 1 GB 的文件（`mkfile 1g /tmp/big`）。B：`rapp res get` 到一半拔网线或关 Wi-Fi：`~/rapp/files/from/<A 的编号>/private/tmp/` 里只有 `big.rapp-part`，没有 `big`。恢复后再运行一次同样的命令：接着传，最后 `cmp` 一样
  - [ ] 4 B：`rapp res put /tmp/b.md --to <A 的名字>/<会话>`，打印的路径在 A 的 `~/rapp/files/from/<B 的编号>/<年月日>/b.md`，A 上 `rapp res ls` 看得到。再送一次同名：得到 `b-2.md`，`b.md` 没变
  - [ ] 5 关掉 A 的那个终端。B：`rapp res ls` 回「没有这个会话，或者它已经结束」；`rapp res get <取过的地址>` 照样打印本机副本的路径，并说「那个终端已经结束，这是 <时间> 取的」；`rapp res get <没取过的地址>` 被拒，也回「没有这个会话，或者它已经结束」
  - [ ] 7 A 退出 rApp 或断网。B：`rapp res get <之前取过的地址>` 打印本机副本的路径，并说「连不上对方，这是 <时间> 取的」；没取过的地址回「连不上 <A 的编号>」。改成 B 自己断网，说法一样
  - 其余几条（2、6、8、9）有自动测试，不用实机
- 清单跟着会话走：更新、重启服务后，rApp 自己的终端的清单还在（`local/res-lists.json`），重启电脑后恢复出来的终端一般也还是原来的清单（恢复之前有人隔一分钟以上问过两次，就已经清掉了）；tmux 之类的编号会重用，清单只在内存里，服务重启后要重新 `add`
- 留给第 2 段：
  - [x] 人在界面上点一下，要写一行 `ok` 的留痕（feat/term-open-files 做了）
  - [x] `put` 打印的路径，在 Windows 上会是 `\\?\` 开头的，要整理（feat/term-attach 做了）
  - 没取完、没送完又不再有人接着传的 `.rapp-part` 不会自动清理；设置里「清空」会删掉 10 分钟没动过的
  - 没有本机副本时，钥匙被撤销、中继限流这几种也只说「连不上」；`rapp res ls` 问别的设备时，个别网络错误还是英文

## Linux 0.15.146 版本跟随对齐与发布（2026-12-08）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.146`（`068526a6` / `ec7afdc0`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.146](https://github.com/wizlijun/rapp/releases/tag/v0.15.146) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.146`（Host 终端 6 条命令 `rapp term ls/open/send/read/wait/end` 与会话资源共享 `rapp res add/ls/get/put` 及 `res` 能力位；上游 `351b425b` 已在 `scripts/linux/rapp` 补齐 `res` 分发，本次在 `scripts/test-linux-bundle.py` 新增 `'res': True` 能力断言、在 `scripts/test-linux-launcher.py` 扩展 `rapp term ls/open/send/read/wait/end` 分发检查，并更新 `scripts/package-linux.sh` `README-LINUX.txt`）：通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-net`（123/123）、`rapp-cli`、`rapp-term`（lib + `reply` + `pty`）、`rapp-service --lib`、`rapp-testkit`（`reply_term` 1/1、`res` 59/59，其中 `a_full_list_of_long_paths_reaches_another_device` 在 Linux `/tmp` 较短路径下响应略低于 1 MiB 窗口，使用 macOS 等长 `TMPDIR` 前缀后通过）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 5,665 项测试（`+5665 ~8` 零失败一次通过）。
- [x] `v0.15.146`（源码 `823219e3`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试（含 `res: true` 能力断言）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.146` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-08-linux-015146-parity.md`。

## Linux 0.15.147 版本跟随对齐与发布（2026-12-08）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.147`（`befc801e` / `afd50505`，在 `c466ec60` 之上无源码变动，纯版本升级发布 `rapp term` 与 `rapp res`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.147](https://github.com/wizlijun/rapp/releases/tag/v0.15.147) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 验证通过 24 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告），以及 `v0.15.147`（源码 `b8cf2842`）双格式包逐字节对比（43 文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留与隔离网络命名空间测试，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.147` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-08-linux-015147-parity.md`。

## 终端 app 排序实机检查（分支 `feat/term-app-order`，规格 `docs/superpowers/specs/2026-12-08-rapp-term-app-order-design.md` §5）

- [ ] 1. 全景「本机」列「⋯」›「终端 app…」，把 Ghostty 拖到最前；「新建」开在 Ghostty 里。
- [ ] 2. 在 iPad 上看同一台 Mac（「设备」›「终端」），顺序一样；从 iPad 新建也开在 Ghostty 里。
- [ ] 3. 在普通终端窗口（不是 rApp 开的）里 `rapp term open`，开在 Ghostty 里。
- [ ] 4. 装上 iTerm，不重启 rApp，30 秒左右出现在列表最后，它的安装链接消失。
- [ ] 5. Windows：现在是控制台窗口时，装上 Windows Terminal，30 秒左右换成它（共用代码，没在 Windows 上试过）。

## OpenCode 实机检查（分支 `feat/opencode`，规格 `docs/superpowers/specs/2026-12-08-rapp-opencode-design.md`）

OpenCode 默认什么都放行。要看到确认框，先在它的配置里把 `shell`、`edit` 设成 `ask`。电脑和手机都要装带这条分支的版本；升级前开着的终端要重开。

- [x] 1. 让它跑一条短命令：手机首页出「在等确认」的卡片，写着那条命令。按钮和电脑上一样：「拒绝」「总是允许」「允许一次」。点「允许一次」，命令跑了，下次同一条还会问。（0.15.157 上「允许」成功过一次，2026-12-08；2026-12-09 Mac 0.15.164、Duo 新版上过了）
- [x] 2. 点「总是允许」：卡片换成以后不再问的范围（`touch *`）。点「返回」，又是那条命令。再点一次「总是允许」，点「确定总是允许」，命令跑了，下次不再问。（2026-12-09 过了）
- [x] 2b. 在电脑上把鼠标移过 “Always allow”：手机卡片也换成范围，不多提醒一次。点「返回」，再点「允许一次」，只允许这一次。（2026-12-09 过了：同一框切换比手机点击多至少 7 次，多的来自鼠标）
- [x] 2c. 让它一次跑四种以上的命令（`mkdir … && cp … && mv … && chmod …`），点「总是允许」：只有「返回」和「进去看」。（2026-12-09 过了）
- [ ] 2d. 手机用 5G、CC001 的中继断着时打开 app，等它连上：卡片先只有「进去看」，一分钟内出三个按钮，不用重开 app（分支 `fix/relay-rebind`）。
- [ ] 2e. 中继断了以后，`service.log` 里 `relay` 从 `connecting` 到 `connected` 不再隔几分钟（2026-12-08 晚 CC001 从固定端口 22028 连中继，反复断两三分钟，同时别的端口一直通；是谁卡的没查到）。
- 2026-12-09 补记：Duo 走 5G（中继）重开 app，一打开就问到了能力，卡片一开始就有三个按钮，点「允许一次」成功。2d 要的「中继断着时打开」没碰上，2e 也还没碰上断线：0.15.162 起中继到 12:07 没断过。
- 测试时 OpenCode 的免费额度会用完（当天用完要等到第二天）。可以接一个本机的假模型：`opencode.jsonc` 里 `providers` 写 `package: "@ai-sdk/openai-compatible"`、`settings.baseURL` 指向它，让它按提示词发 shell、edit、subagent 调用；确认框照样是 OpenCode 自己画的。子 agent 的请求如果马上就来，框里只写 `- 命令`（没有按钮）；假模型给子 agent 慢 5 秒，就是正常的 `$ 命令`。
- 「总是允许」存下的规则按目录路径记，存在 OpenCode 自己的库里。目录删了再建，规则照样生效（2026-12-09 `mkdir *` 因此没问）。重测时换没允许过的命令，或换个目录。
- [x] 3. 让它用一条很长的命令写文件：卡片没有「允许」，只有「拒绝」和「进去看」。（2026-12-09 过了，走中继）
- [x] 3b. 让它改一个文件：卡片写着文件名，同样只有「拒绝」和「进去看」。让子 agent 跑命令，点「拒绝」，它停下。（2026-12-09 过了）
- [x] 3c. 终端窗口拉到 121 列以上（右边出现一栏）再做第 1 条：手机卡片照样有命令和三个按钮；手机打开会话，正文里没有右边那栏的字。（2026-12-09 过了，227 列。窗口矮于 24 行时卡片故意不给「允许」，拉高后不用重开就有了）
- [x] 4. 让它用提问工具问一个单选题：手机上点选项，它收到的是那一项。（2026-12-09 过了：点「蓝」收到「蓝」，走中继）
- [x] 5. 手机打开会话：正文没有顶上的标签行和底下的输入框，「我说的」分得出来；「看原样」还在。（2026-12-09 过了，真模型 DeepSeek V4.1 Flash）
- [ ] 6. 「命令▾」里的「压缩」「用量」发出去就执行。（2026-12-09：「压缩」从手机生效，「用量」弹出了框；但同时 OpenCode 多收到一条「用量」两字的消息，来历没查到。手机视图的「⋯」和命令有时没有或是灰的，记在 sotvault RAPP-261209-04）
- [ ] 6b. 手机走 5G，锁屏一分钟再打开 rApp，进 OpenCode 终端：「⋯」里的命令几秒内就能点，不再灰半分钟（分支 `fix/terms-rewatch`：要终端列表的连接断了就马上重要一次，不再先等 30 秒）。「用量」弹的是 OpenCode 自己的窗口，用户说进终端操作即可，不用处理。
- [x] 7. 开着 OpenCode 重启电脑，恢复终端：提示符上预填的是 `opencode … --continue`。（2026-12-09 0.15.164 模拟重启：强杀 oc-read2 的 `rapp-term run` 后 `rapp term restore oc-read2`，提示符是 `opencode --continue`。注意：账户不在屏幕前台（屏幕停在登录窗口）时，恢复卡在「macOS 正在询问」，可屏幕上根本没有弹框；登录回前台后才成功。）
- [ ] 8. Linux、Windows 没试过：前台程序名、确认框的样子。

## 账户不在屏幕上时开终端（分支 `fix/term-offscreen-consent`，2026-12-10，issue RAPP-261210-02）实机检查

起因：CC001 屏幕停在登录窗口时恢复终端，报「macOS 正在问…去那台 Mac 上答」，可屏幕上没有框。现在 macOS 要问、而本账户不在屏幕上（`/dev/console` 不属于本账户）时，改说「屏幕上不是这个账户，先登录」。授权框照旧会请求，登录后应能看到。

- [ ] 1. 一台 Mac 上还没允许 rApp 控制 Ghostty（或在「自动化」里关掉），切到登录窗口（先问用户、人在机器前），从另一台设备新建终端：提示「被控 Mac 的屏幕上现在不是这个账户…先在那台 Mac 上登录这个账户」，并切到它的桌面，看到的是登录窗口。
- [ ] 2. 同上用 `rapp term restore <名字>`：说「这台 Mac 的屏幕上现在不是这个账户…」，不再是英文。
- [ ] 3. 登录回去后：授权框在不在屏幕上；点「允许」后再新建能开。

## X-ASR 离线语音实机检查（分支 `feat/xasr`，规格 `docs/superpowers/specs/2026-12-08-rapp-xasr-design.md`）

取代上面所有微信语音在 Mac、iPhone、安卓上的检查。

- [ ] Mac：全局设置 →「语音识别」→「下载」，弹框写明来源和许可；下完变「X-ASR 离线识别」；关 Wi-Fi 也能说
- [ ] 下载走 rapphub.com（规格 `2026-12-08-rapp-resource-links-design.md`）：国内 Wi-Fi 下一分钟内下完；开代理、出口在国外时走 GitHub
- [ ] Linux：Whisper 模型从 rapphub.com 下得来（没在 Linux 上试过）
- 2026-12-08 Duo 上用 0.15.149、0.15.150 试过：GitHub 约 50 KB/s，锁屏后停住，没下完；所以改了下载地址
- [ ] 下载中断网，再点「重试」，从断点接着下（Mac 退出 app 后从头下）
- [ ] 时区在中国大陆、开着代理：下载地址带 `?cn=1`，转到 ModelScope（网站部署后先用 curl 看，再在 app 里试）
- [x] Windows：下载地址也带 `?cn=1`（`rust/speech-linux/src/win/plan.rs` 的 `url_for_attempt`，时区 `China Standard Time`），在 Windows 机器上改、过门禁。Mac 上写的 `origin/feat/windows-model-source` 没有合并，用不着了
- [ ] Windows：实际下一次模型。`China Standard Time` 分不开大陆和香港，香港也会带 `?cn=1`
- [x] 解压少占内存（feat/xasr-unpack-memory）：Mac 上峰值 838 → 683 MB，30 段录音识别结果不变
- [x] 内存小的 iPhone：12 mini（2026-12-09，main 419087e3 的代码）约 11 秒下完、32 秒解压，峰值 935 MB，离系统上限最少还剩 1264 MB；按住说话能认，最长一段 92.7 秒，松手后 187 ms 出定稿
- 安卓模拟器（Android 16 手机，没有系统识别，2026-12-09）：
  - [x] 只有蜂窝时点「下载」，提示「只在 Wi-Fi 下下载」
  - [x] 下载中断网，提示「网络不通」，断点文件留着
  - [ ] 点「重试」从断点接着下、解压、按住说话能认：没看到结果，模拟器因为降负载停了
- iPhone 后台下载（feat/model-download，`2026-12-08-rapp-resource-links-design.md`）：
  - [x] 模拟器：强行结束后重开接着下；切到后台 9 分钟从 7 MB 到 59 MB；app 不在时下完，再打开自动解压、加载；解压时内存峰值约 906 MB
  - [x] Mac：同一份代码单独跑过完整下载，和「下完没解压」接着解压
  - [x] iPhone 真机（Duo，2026-12-08）：锁屏 3 分 11 秒从 38 MB 到 61 MB；强行结束 app 1 分钟从 63 MB 到 71 MB，重开接上；一次全程 133 MB 约 9 秒（国内源），解压时内存峰值 1139 MB，没被杀
  - [x] iPhone 真机（Duo）：下载中自己划掉 app，再打开提示中断，点「重试」35 秒下完、解压、能用；下载中 app 被升级，也接上了
  - [ ] iPhone 真机：只有蜂窝时点「下载」，马上提示要 Wi-Fi
- [ ] 「删除」后回到系统识别，`local/x-asr` 没了
- [ ] 没下模型时按住说话：用系统识别，不发起下载
- [ ] 升级后旧的 `local/wx-asr` 被删掉
- [x] **iPhone：下载后的解包转换不被系统杀掉**（Mac 上一次性峰值约 836 MB）：Duo 2026-12-08 装好并能说话，松手后定稿解码 89–154 ms，重启后加载 1.2–3.6 s；内存峰值没录到
- [ ] iPhone 只有蜂窝时点「下载」，提示要 Wi-Fi
- [ ] 安卓平板（没有系统中文识别）：按住提示去「语音识别」下载；下完能用
- [ ] 「开源许可」和「许可原文」在手机、平板、电脑上都打得开
- [x] Windows 已换 X-ASR（`load-dynamic` 官方 `onnxruntime.dll`、`rapphub.com` `?cn=1` 时区选源、HTTP Range 断点续传、WASAPI `AudioCategory_Communications` 语音突显、删除模型与清理旧 `wx-asr`）
- 模拟器（2026-12-08）走过一遍：清掉旧 `wx-asr`、真实下载（这里的网络约 17 分钟）、校验、解包、加载、删除；没测说话

## 语音突显：说话时压低旁人的声音（feat/voice-isolation，2026-12-08）

规格 `docs/superpowers/specs/2026-12-08-rapp-voice-isolation-design.md`

- [x] iPhone Duo：选了语音突显后录音实际用的就是它（日志核对），用户说旁人的声音「干净很多」
- [ ] iPhone：自己点「语音识别」下面的「麦克风模式」，弹出系统界面，选完回来那一行跟着变（测试时是程序自动弹的，按钮本身没核实到）
- [ ] iPhone：改回「标准」，再按住说话，和以前一样
- [ ] Mac：同样点「麦克风模式」选语音突显，按住说话能认；正在放的音乐没有明显变小
- [ ] 戴蓝牙耳机时按住说话
- 开麦克风更快、按下不卡（feat/mic-fast，`2026-12-02-rapp-voice-ready-design.md` §7）：
  - [x] iPhone Duo 程序自动按：界面不冻，冷启动约 300 ms（语音突显），待命时 1 ms
  - [ ] iPhone 正在放音乐时说一句，松手约 10 秒后音乐接着放；没放音乐时，橙点约 1 分钟后灭；切走 app 立刻灭
  - [ ] Mac：按住说话、连着按、换耳机后再按
- [x] iPhone 上 rApp 偶尔崩在 `rapp-hub` 线程，两个原因都修了（fix/hub-exit-crash，Mac 上都重现过）：退出 app 时 hub 往已删掉的 Dart 回调里送消息（改成和安卓一样走端口）；socket 被关掉读端后 quinn-udp panic（`rust/net/src/udp.rs`；0.15.140 那次的栈和时间对得上，是不是 iOS 关的没有直接证据）

## 终端里的文件点一下就打开（feat/term-open-files，2026-12-08）

规格 `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §14；计划 `docs/superpowers/plans/2026-12-08-rapp-term-open-files.md`

- [x] 终端画面和手机阅读视图里，真实存在的文件有下划线，点一下取到本机并打开；网址也不用再按 ⌘
- 实机检查（A 是文件所在的 Mac，B 是看的那台；两边都装同一个新版本；用 0.15.147 或更新版本开的终端不用重开，更早开的要重开）：
  - [ ] 1 A 的终端里 `mkdir -p /tmp/t/docs; cd /tmp/t; echo hi > docs/a.md; echo docs/a.md`。B 上一两秒内 `docs/a.md` 有下划线，点一下，默认应用打开，内容是 hi
  - [ ] 2 `echo docs/none.md ~/.ssh/known_hosts`：两个都没有下划线
  - [ ] 3 再 `echo x > docs/b.md; echo docs/b.md`。B 上先 `rapp res ls` 找到它的地址，`rapp res get` 回要人点；在画面上点一下之后，命令能取。A 的 `~/rapp/devices/<A 的编号>/res-log/` 当天的文件里有一行 `"op":"ok"`
  - [ ] 4 双击选词、拖动选字都不打开；分屏时在没选中的那一格里双击也不打开；rApp 在后面时，点画面上的链接只把窗口带到前面，不打开
  - [ ] 5 `mkfile 6m docs/big.txt; echo docs/big.txt`：先问要不要下载。`echo ls > docs/r.command; echo docs/r.command`：只在 Finder 里显示，不运行
  - [ ] 6 换个目录，那里也有 `docs/a.md`，内容不同，再 `echo docs/a.md`：点开的是新目录那份
  - [ ] 7 A 断网后点取过的文件：打开旧的那份，写明是什么时候取的
  - [ ] 8 iPhone 阅读视图和 iPad 画面：点 `docs/a.md`、一张图、一个 `.rs`。系统预览能关掉，关掉后会话还在；iPad 接键盘，预览开着时打字，终端里不能多出字。记下哪些类型只出分享面板
  - [ ] 9 安卓平板或手机：点一张图，别的应用能打开
  - [ ] 10 Claude Code 干活时：它提到的文件能点；终端不卡，不断线
  - [ ] 11 A 的 `~/Documents` 里放一个文件，在终端里 `echo` 它的完整路径：有下划线，点得开。记下 A 上有没有弹「访问文稿文件夹」的授权框，不允许时是什么样
  - [ ] 12 A 上跑十分钟很忙的日志，每行一个新路径：`i=0; while sleep 0.1; do i=$((i+1)); echo log/$i.txt; done`，B 一直看着。B 是电脑，或和 A 在同一个局域网时，A 的 `~/Library/Logs/rapp/service.log` 不因此变长；B 是手机或平板、走中继时，每问一次留一行连接记录，一分钟约 6 行，这是接受的。A 和 B 的 CPU 都低；停下来后 `echo docs/a.md`，十几秒内有下划线
  - [ ] 13 iPhone 和 iPad：软键盘开着时点一个文件，再关掉预览：画面和键盘都还正常，能接着打字
- 留给以后（5 MB 的设置、「在远端打开」、Markdown 查看页和配图，feat/res-view 做了）：只有文件名、不带目录的不认；全屏程序自己断开的路径不认；盘卡住时 `rapp res ls` 会把没问到大小的文件说成「文件没了」
- [ ] 请 Windows 的集成会话留意：点后台窗口时按下和得到焦点的先后没有在 Windows 上看过；能运行的文件名字里带逗号、空格时，资源管理器选中的是不是它，也没有看过

## 会话资源 · 文件夹（feat/res-folders，2026-12-10）

规格 `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §19，计划 `docs/superpowers/plans/2026-12-10-rapp-res-folders.md`。A 是有终端的 Mac，B 是看的那台；两边装同一个新版本，更新后 A 的终端要重新打开。

- [x] 终端屏幕上写出的文件夹带下划线，点开是一层的文件夹页（先文件夹后文件，不列 `.` 开头的）；页里点文件和终端里一样打开；交出的文件夹也进清单
- [ ] 1 A 的终端里出现「内容在 out/report/ 下」（目录真实存在）：B（Mac）上它带下划线；点开是文件夹页，顶上是 `report` 和 A 的名字，先文件夹后文件，没有 `.` 开头的
- [ ] 2 页里点一张 PNG：Mac 上有进度，用默认应用打开；iPhone 上先看预览图；6 MB 的先问，「在远端打开」可用
- [ ] 3 屏幕上没出现过的子文件夹是灰的，点了提示「这个文件夹没在屏幕上出现过」；A 的终端里 `ls` 它以后返回再进：能进，「返回」回上一层
- [ ] 4 `~/`、`/`、`/usr/bin`、`/Applications`、`Foo.app`、`and/or` 不带下划线；真实的 `/tmp/xxx` 带下划线、点得开；`rapp res add ~` 说不能交出
- [ ] 5 `rapp res get` 取页里没点过的文件：没有交出；点过的能取，`rapp res ls` 里是「屏幕上的」
- [ ] 6 `rapp res add out/report`：`rapp res ls` 写「文件夹」；手机卡片「交出了 N 个文件」的 N 不变；清单里有它，点了进文件夹页
- [ ] 7 1500 个文件：列 1000 项，末尾「还有 500 项没列出」，翻起来不卡；空文件夹写「这个文件夹是空的」
- [ ] 8 B 是上一版：清单里没有文件夹，点文件照旧；A 是上一版：B 上文件夹不带下划线
- [ ] 9 iPad、安卓各做第 1–3 条；最大字号下行放得下
- [ ] 10 A 的 `res-log` 有 `dir` 和点开文件的 `ok`；运行日志、访问记录里没有路径
- [ ] 11 B 是 Mac：文件夹页（往下再进一层也试）里点一个 6 MB 的文件，选「在远端打开」：文件夹页全部关掉，切到打开它的那个应用的会话，没有页面挡在上面
- [ ] 12 A 的终端里出现 `.git/`、`~/.config/`（真实存在）：B 上不带下划线，点不开；`rapp res add .git` 不当文件夹交出
- 已知的限制：只看一层（再往下只有出现在屏幕上才能点）；不能整个文件夹下载，不能搜索、删除、编辑；文件夹里的链接不列；更新前开的终端要重开才认文件夹；只交出了文件夹的会话，卡片上没有「交出了」一行

## 会话资源 · 预览和进度（feat/res-preview，2026-12-10）

规格 `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §18，计划 `docs/superpowers/plans/2026-12-10-rapp-res-preview.md`。A 是有文件的 Mac，B 是看的那台；两边装同一个新版本。

- [x] 取文件写出进度、速度和还要多久；手机和平板上点图片、视频先看压缩过的预览，「原图」「原视频」再取原文件；预览算进「取到本机的文件」的占用，「清空」一起删
- [ ] 1 A 的终端里做一张 12 MB 的 PNG（截一张长图，或 `sips -z 4000 6000` 放大一张），交出来。iPhone 上点它：一两秒内看到预览图，上面写「预览图 · 原图 12 MB」，小字看得清。点「原图」：写出进度、速度、还要多久，取到后就地换成原图，按钮没了
- [ ] 2 同一张图再点一次：马上出来，不再压缩。A 上改一下这张图再点：重新做了一张
- [ ] 3 A 上录一段 1 分钟以上的屏（几百 MB 的 `.mov`），交出来。手机点它：写「正在压缩 … 40%」，做完出现视频页，「播放」能播；「原视频」先问大小，取的时候有进度。压缩时取消，过一会再点：不用从头等
- [ ] 4 连点两个大视频：第二个写「排队压缩 …（前面还有 1 个）」。压缩时 A 上正在干活的 AI 不明显变慢（活动监视器里 `avconvert` 是低优先级）
- [ ] 5 Mac 上点 A 的一个 50 MB 文件：提示里有「3.2 / 50 MB · 速度 · 还要 N 秒」，点提示取消；再点一次接着传
- [ ] 6 对方是 Linux 或 Windows 的终端：手机点图片照旧取原文件，有进度
- [ ] 7 A 离线后在手机上点取过预览的图：打开以前的预览，写明是什么时候取的
- [ ] 8 iPad、安卓各做一次第 1、3 条；安卓上「播放」用系统播放器
- [ ] 9 设置里「取到本机的文件」的大小算上了预览；「清空」后预览也没了，「取到本机的文件」列表里从来没有预览
- [ ] 10 A 的 `~/rapp/local/previews/` 超过 2 GB 时，最久没看过的先删
- [ ] 11 对方装的是上一个版本：手机点图片照旧取原文件，有进度
- 已知的限制：Linux 和 Windows 不做预览；电脑上点文件永远取原文件；GIF 没有预览；长视频第一次点要等它做好；命令行 `rapp res get` 不显示进度
- 2026-12-10 在这台 Mac 上实测 `avconvert`：进度从标准输出按 `\r` 一行一行出来（`avconvert progress:  40.59% complete`），和解析对得上。预设从 `Preset1280x720` 换成 `PresetAppleM4V720pHD`（fix/video-preview-preset）：同是 720p H.264，前者码率太高，4.3 MB 的 HEVC 短片压完是 11.8 MB，后者 1.9 MB；60 MB 的 1080p 测试片 35 MB 对 28 MB。40 秒 1080p 压完约 5 秒。真录屏的大小和画质仍要第 3 条看

## 会话资源第 4 段：卡片和大纲（feat/res-cards，2026-12-09）

规格 `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §7、§17；计划 `docs/superpowers/plans/2026-12-09-rapp-res-cards.md`

- [x] `rapp res card`、`rapp res toc` 把卡片和大纲写进数据目录并交出去；手机和平板的查看页有「卡片」「大纲」，没有卡片时是「生成卡片」；可选的 skill 在 `integrations/claude-code/rapp-files/`
- 实机检查（A 是文件所在的 Mac，B 是手机；两边都装同一个新版本）：
  - [ ] 1 A 的终端：`printf '结论在这里\n· 一条要点\n' | rapp res card docs/a.md`，打印一个地址；`~/rapp/files/cards/` 下面有它，项目目录里没有多出文件
  - [ ] 2 手机上点 `docs/a.md`：有「卡片」，点开是两行。改一下 `a.md` 再点开：卡片上写「文档后来改过」
  - [ ] 3 A 上开 Claude Code，让它写一份没有卡片的文档。手机点开，点「生成卡片」：那个会话收到一句话，它运行 `rapp res card`，几分钟内「卡片」自己出现。Codex、OpenCode 各试一次，记下它们问不问权限
  - [ ] 4 Claude Code 正在问「允许吗」时点「生成卡片」：不送，写「它在等你回答，先去回答」。前台是命令行时也不送
  - [ ] 5 装上 skill，让 Claude Code 写一篇长文档，不提卡片：它自己交出文档和卡片
  - [ ] 6 没装 skill 时，前 3 段的功能照常
- 0.15.162 以前的设备没有这条命令：点「生成卡片」不送，写要升级到哪一版（fix/res-old-cards，2026-12-09）
- 已知的限制：等了 3 分钟才写好的卡片，要重新打开文档才看得到；从「资源」里打开的旧文件没有卡片按钮；HTML 和系统预览里没有卡片
- 汇报卡片规格里的 skill 还没有做，做的时候和 `rapp-files` 合并

## 会话资源第 3 段：查看页、在远端打开、资源页（feat/res-view，2026-12-09）

规格 `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §6、§16；计划 `docs/superpowers/plans/2026-12-09-rapp-res-view.md`

- [x] 手机和平板有自己的查看页：Markdown 带大纲和图片，图片能放大，HTML 在应用里打开；大文件可以在远端打开；手机首页卡片写「这个会话交出了 N 个文件」；取到本机的文件列在一处
- 实机检查（A 是文件所在的 Mac，B 是看的那台；两边都装同一个新版本）：
  - [ ] 1 A 的终端里让 AI 写一份带两张图的 `.md`，图在旁边的目录里。iPhone 上点它：看到正文和图，「大纲」点一个标题，跳到那里。AI 再往里加一张图，关掉再点一次：新图也在
  - [ ] 2 A 的终端里 `mkfile 6m docs/big.pdf; echo docs/big.pdf` 换成一个真的大 PDF。iPhone 上点它：先写大小，三个按钮。点「在远端打开」：A 上默认应用开了它，手机进到那个应用的画面。等的时候切到别的会话：不会被拉走，有一句提示
  - [ ] 3 A 锁着屏时再做一次第 2 条；默认应用要启动很久的（比如 Xcode）再做一次
  - [ ] 4 `echo ls > docs/r.command` 这类能运行的文件超过 5 MB 时点「在远端打开」：A 上什么都不运行，手机上说明原因
  - [ ] 5 iPhone、iPad、安卓各点一个 AI 写的 HTML（带图、带脚本画的图表、没写编码的中文）：样子对，「完成」「分享」能用，网页里的链接在浏览器里开。iOS 在网页里左右滑能前进后退
  - [ ] 6 iPad 接键盘：查看页和网页开着时打字，终端里不能多出字；网页里的输入框能打字
  - [ ] 7 安卓：从网页点链接到浏览器、分享，再回来，会话没有断
  - [ ] 8 手机首页：会话用 `rapp res add` 交出 3 个文件，卡片上写「这个会话交出了 3 个文件」，点开是这 3 个，新的在前
  - [ ] 9 A 关机，手机「资源」里点取过的文件：打开的是本机那份，写明什么时候取的。每一行有设备名和原路径
  - [ ] 10 Mac 的「资源」里打开一个文件，关掉再看列表：时间和位置没变。删一个，清空一次；正在取大文件时清空，那个文件照样取完
  - [ ] 11 设置里把「超过多大先问」改成 1 MB，点一个 2 MB 的文件：先问
- 已知的限制：iPad 键盘在网页链接上按回车不打开；安卓的网页用脚本读旁边的文件读不到（iOS 可以）；文档里的图片名大小写和磁盘上不一样时缺图；图片本身是符号链接时缺图；「超过多大先问」不管文档带来的图，这些最多 20 MB
- 没有证实的假设：登录后的 macOS 服务总有桌面，所以清单里都写 `opens`
- [ ] 请 Windows 的集成会话留意：新代码只做过类型检查；单个大写字母的目录会当成盘符显示

## 终端输入框带附件（feat/term-attach，2026-12-08）

规格 `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §15；计划 `docs/superpowers/plans/2026-12-08-rapp-term-attach.md`

- [x] 终端会话的输入框能带图片和文件：发送时先送到那台机器，再把整句话贴进终端，附件的位置换成那边的绝对路径
- 实机检查（A 是终端所在的 Mac，B 是操作的那台；两边都装同一个新版本。会话资源第 1 段的 `put` 也没上过实机，第 1、2 条一起看）：
  - [ ] 1 B 是 Mac，打开 A 的一个终端会话。截一张图放进剪贴板，在输入框里 ⌘V；再从「＋」的「附件…」选一个 `.md`。图有缩略图，文件有图标。写一句话发送：A 的终端里一次出现整句话和两条绝对路径，文件在 A 的 `~/rapp/files/from/<B 的编号>/<年月日>/`，`cmp` 和原件一样
  - [ ] 2 加一个 200 MB 的文件（`mkfile 200m ~/Desktop/big`），送到一半 B 断网：A 的终端里没有多出字。恢复后点「重试」：接着传，A 上只有一份。再送一次，中途点「取消」，然后「放回输入框」：字和附件都回来。再送一次，送的时候切到另一个标签：整句话进的是发送时的那个标签，另一个里没有多出字
  - [ ] 3 从访达拖两个文件到 A 的终端画面上、输入框里、附件那一排上，都加得上；分屏时拖到没选中的那一格，进的是那一格；拖到应用会话和全景上不显示加号，也没有反应。从桌面上拖，记下有没有弹授权框
  - [ ] 4 不点输入框，直接在终端画面上 ⌘V：截图和访达里拷的文件，打开输入框并加进去；一行字还是直接进终端。Numbers 里拷的单元格，贴进去是字，不是图
  - [ ] 5 A 上开 Claude Code，B 贴一张图再问「图里是什么」：它读得到。文件名带空格和中文的再试一次
  - [ ] 6 iPhone：「按住说话」旁边的「＋」，照片、拍照、文件各加一个，发得出去。HEIC 到 A 上是 JPEG，方向是正的。再试 Live Photo、视频、只在 iCloud 里的照片（等的时候写「正在准备附件…」）；相机不允许时有说明
  - [ ] 7 iPhone：加了附件后按住说话，话进输入框，不单独发出去。附件还在送时再说一句，也进输入框。横屏再试一次，看说话那一条盖在输入框上时的样子。收起输入框，送的进度和「取消」还看得到
  - [ ] 8 iPad：输入框的「＋」里三样都能选；窄窗口、横屏都试。接键盘，选照片的页面开着时打字，终端里不能多出字。会话不断
  - [ ] 9 iPhone 或 iPad：在「照片」里拷一张图，在「文件」里拷一个文件，各贴一次
  - [ ] 10 安卓平板和手机：三样各加一个；中文输入法打字打到一半时加附件、点 ✕，那一排对得上；选照片时把 rApp 划掉，再打开，还能再选
  - [ ] 11 加了附件后断网再连上，附件还在输入框里。退出 rApp 再打开，附件没了，`~/rapp/files/pasted/sending/` 是空的
  - [ ] 12 A 换成 0.15.146 或更早的版本：「＋」里是灰的，写着「对方版本太旧」；直接贴一张图发送，说明要升级，终端里没有多出字
  - [ ] 13 终端就在本机时加一个文件：发出去的是原来的路径，没有多一份
  - [ ] 14 Linux 和 Windows：粘贴图片、粘贴文件、「附件…」各一次
- 留给以后：Windows 和 Linux 的拖放；手机首页卡片上直接带附件；快捷区的 ⌘V 键只贴文字；安卓剪贴板只认图片和文字；从「照片」「邮件」里直接拖出来的不收；选照片或拍照超过 2 分钟，安卓会断开会话再重连；「正在准备附件…」没有取消，文件拷不动时（比如断了的网络盘）「发送」一直等，关掉会话再打开才好；⌘V 贴图后 0.1 秒内就按回车，字会先走，图留在输入框里
- [ ] 请 Windows 的集成会话留意：路径里有 `$`、反引号或弯引号时用单引号（PowerShell），cmd 不认；`put` 的 `\\?\` 前缀已去掉，没有在 Windows 上跑过

## OSC 7501 / 7577：恢复终端接回原会话、子 agent 状态、强杀后清状态（feat/osc-7501-7577，2026-12-08）

规格 `docs/superpowers/specs/2026-12-08-rapp-osc-7501-7577-design.md`；计划 `docs/superpowers/plans/2026-12-08-rapp-osc-7501-7577.md`；探查 `docs/superpowers/measurements/2026-12-08-rapp-osc-7577-p0.md`

- P0 探查：
  - [x] 1 谁在报 7577：claude 2.1.339、codex 0.172.0、agy 1.5.26、opencode 2.4.5 都不报。pi 没装，没试
  - [x] 2 7501 的探测连答两次：claude、agy、opencode 的输入框没有多出字符，codex 不探测。没有在真的 iTerm2、kitty 里试
  - [x] 3 一个目录里开两个 opencode：状态会串（见下面「已知的限制」）
  - [x] 4 查进程的开销：走 128 步约 30 µs，查 256 个进程约 46 µs，可以不管
- 实机检查（升级前开着的终端要重开）：
  - [ ] 1 在一个目录里开两个会报 7577 的程序，各在各的会话里；`rapp term ls --json` 里两个终端都有 `"resume":true`。重启电脑，恢复终端：各自填好自己的那条命令，没有自己跑；按回车，各自接回原来的会话。上面四家都不报，要先装一个会报的（资料说 pi 会报）。2026-12-08 用模拟程序在 Linux 上走通了（见 6），还差真的程序
  - [x] 2 恢复后不按回车，再重启一次：填的还是那条命令。在 Linux 上用模拟程序做的，真重启两次（见 6）；Mac 上没有重启
  - [ ] 3 `local/term.json` 写 `"shellHook": false`，新开一个终端跑 Claude Code，停在确认框上，「需要你」里有它。在别的终端里 `kill -9` 它：2 到 3 秒后「需要你」里没有它。做完改回来（装着钩子时，提示符一出来就清了，试不到这一条）。2026-12-08 在 Mac 0.15.157 上做了，直接问终端的状态：等确认时是 `blocked`，`kill -9` 后 1.5 秒清掉。还差看一眼「需要你」的界面
  - [x] 4 让 Claude Code 开几个子 agent：`rapp term ls --json` 的 `ps.children` 里有它们，都结束后没有。Mac 0.15.157，两个子 agent 都看到了，结束后没有；看的是终端自己报的状态，没有经过 `rapp term ls`
  - [x] 5 恢复 claude、codex、opencode 的终端，填的和以前一样（`--continue`、`resume --last`）。Mac 0.15.157，强杀终端的进程后恢复，没有重启电脑：`claude --continue`、`codex resume --last`、`opencode --continue`
  - [x] 6 Linux：2026-12-08 在 Debian 13 arm64 的虚拟机里做了 1 到 3，0.15.157，程序是照协议写的模拟程序。bash、zsh、fish 各在同一个目录开两个终端，真重启两次：各自填好自己的命令，没有自己跑；按回车，参数（空格、单引号、反斜杠、中文、`$HOME`、`!x`）和目录都不变。强杀后不到 2 秒清状态。`rapp-term` 的测试也在上面跑过；`restore_never_answers_a_startup_question` 只认 macOS 的回显顺序，已改。没有经过 Linux 的 rApp 界面
  - [x] 7 fish：4.0.2，和 6 一起做的，按回车后参数不变
- [x] Windows：强杀后清状态（原分支 `feat/osc-7501-windows`）已合入并过 `scripts/check-windows.ps1`；7577 在 Windows 上另行跟进
  - 请 Windows 的集成会话顺便看一下恢复终端和程序状态：预填的命令超过 1000 字节就不填、`pump_output` 和主循环共用一个 `Tracker`，这两处是共用代码，在 Windows 上只做过类型检查，没有跑
- 已知的限制：
  - 同一个目录里开两个 opencode，只给一个发话，两个都显示在干活。是 opencode 自己的：两个报的是同一份状态，rapp 分不出来。等确认时会不会也串，没试
  - bash 的启动文件自己换成不是 UTF-8 的 locale 时，预填的中文仍可能被当成按键
  - 终端里的第一个程序，起来不到 1 秒就被强杀，shell 又没有钩子：状态会留着，直到后来跑过别的程序
  - 按 Ctrl-Z 挂起的程序要是报过恢复命令，恢复终端时先填它的，不填前台那个程序的原命令
- 留给以后：主控台显示子 agent 和「能接回原会话」；`rapp term restore --list` 的表里标出能接回的

## 控制 Ghostty 被直接拒绝、不弹授权框（分支 `fix/app-apple-events`，2026-12-09）

用户：「现在非系统tty都会报权限错误」「这一问题，让创建文本终端不可继续」。原因：11-28 只给 rapp-service、rapp-term 签了 `com.apple.security.automation.apple-events`，但授权记在 app（`com.rapphub.rapp`）名下，macOS 也查主程序 `rapp`，它没有，于是不弹框直接拒（tccd：`AccessRequestIndirect: Policy disallows prompt for com.rapphub.rapp`）。没弹过框，系统设置的「自动化」里也就没有 Ghostty 可开。对照：两个只差主程序这一条的 hardened 测试包，没有的 14 ms 回 -1743，有的弹框。和账户在后台无关（后台账户里测试程序照样弹框）。

- [x] `Release.entitlements` 加上这一条；`package-macos.sh` 签完后从成品里读回 rapp、rapp-service、rapp-term 三个，缺一个就停；`test-package.sh` 通过
- [ ] 1 装上正式包，终端 app 选 Ghostty，从另一台设备新建：被控 Mac 上弹出「“rApp”想要控制“Ghostty”」，点「允许」后再新建，开在 Ghostty 里
- [ ] 2 原来允许过的「终端」不用重新授权
- 2026-12-08 23:54 那次「终端」失败是另一个原因：已授权，机器太忙，`osascript` 10 秒没跑完。见下一节

## 打不开 Ghostty 时不卡死（分支 `fix/term-fallback`，2026-12-09）

- Ghostty 被拒：改用 `open -a Terminal` 开窗口（不要授权），回话带 `instead_of`，界面说明原因和去哪里打开。`rapp term open`（不抢前台）只在「终端」已授权时改用它，否则照旧报错
- 脚本超时但授权都在：说「太忙，等一会再新建」，不再叫用户去授权
- [x] 实测：账户在后台、屏幕停在登录窗口时，`open -a Terminal x.command` 2 秒开出来
- [x] clippy（workspace）、`flutter analyze`、rapp-term 单测 577 条、相关的 6 个界面测试文件
- [x] `cargo test --workspace`：只有 `bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan` 失败（这台 Mac 的代理造成，`main` 上也失败）；`flutter test` 6212 条全过
- [ ] 实机 1 在「自动化」里关掉 rApp 下面的 Ghostty，新建：开在「终端」里，提示说明原因
- [ ] 实机 2 打开以后再新建：开在 Ghostty 里，没有这条提示
- 没做：「恢复」改开在「终端」里时没有说明

## 开终端卡住留得下证据（分支 `fix/term-stuck`，2026-12-31，东家口述问题 4）

东家：「偶尔因权限问题卡住」（文本终端）。查日志时发现两处缺口，先补诊断，行为不变：别的设备开终端的 `request` 行没有耗时，开成了但等了很久的只记 `ok`；本机 app 自己的 `term_open` / `term_restore` / `term_clean_undo_app` 走 IPC，service.log 里一行都没有。现在 `open_term` / `restore_terms` / `resume_term` / `clean_undo` 的 `request` 行带 `ms`，开终端还带 `took`（只要数字）和 `instead_of`；本机 app 的三种写 `app_request`，字段相同。报告 `~/rapp/agent/250068177/crew/fb-term-stuck-report.md`。

- [x] `rapp-service` 单测 2 条（先红后绿）、testkit `term` 加了 3 处断言；clippy（Mac workspace、windows-gnu workspace）、flutter analyze 通过
- [ ] 1 装上以后在本机 ⌘T 一次、从另一台设备新建一次：service.log 里各有一行，`app_request` 和 `request`，都有 `ms`；没有终端 id、名字、目录
- [ ] 2 下次再卡住：照报告里的 zsh-3 脚本查，按 `result` 原文对上是哪一种

## 鉴权中心：rapp auth（feat/auth，2026-12-09）

规格 `docs/superpowers/specs/2026-12-08-rapp-auth-design.md`；计划 `docs/superpowers/plans/2026-12-08-rapp-auth.md`；操作说明 `docs/auth-vault.md`

- [x] 规格 §10 第 1–9、11 条：`cargo test -p rapp-testkit --test auth`。第 6 条的「甲是老版本」只测了对回答的判断，没有用真的老版本
- [x] 第 10 条：2026-12-09 用真的 OneCLI 3.1.0 和假钥匙，两台设备在同一台 Mac 上（`with_a_real_vault`，平时不跑）
- [x] `cargo test --workspace`（2026-12-09）：3521 过，3 失败。`bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan` 在 `main` 上也失败（这台 Mac 的代理）；`get_through_the_relay_goes_on_after_a_break` 等回答超时，单独重跑 4 遍都过。clippy（workspace）干净；Linux 和 Windows 只做过类型检查
- 要真机做的：
  - [ ] 1 第 12 条：两台电脑，金库那台 Mac 真的睡一次。另一台正在跑的请求 30 秒左右报错，没有一直等；唤醒后再发就通。`rapp auth run` 在睡着时 10 秒左右报「连不上」
  - [ ] 2 另一台是 Linux：`rapp auth run -- curl` 通，`roots-plus.pem` 用的是那台自己的根证书
  - [ ] 3 第 0 期剩的一条：Claude Code 用真账号在 `rapp auth run --` 里对话一次，金库的记录里没有 `api.anthropic.com`
  - [ ] 4 挑一个真项目，把它的一把 key 照 `docs/auth-vault.md` 搬进金库走通。要用户在场
  - [ ] 5 没有界面的 Linux 主机怎么用密码登录金库那台：命令行里没有「添加设备」，现在要先用有界面的 rApp 连一次
- [x] 审查留下的 4 个小问题（fix/auth-minors，2026-12-09）：端口分享给所有设备时 `ls` 和 `take` 都提醒，到期的也是；`pack.json` 坏了的 `ls` 列出来，能收回；查「别的电脑也连得到」也看 IPv6；`ls --log` 把连着的「来取」并成一条
- 留给以后：一台设备多个通行包（按项目分）；Windows 上的 `rapp auth run`；界面里看给了谁

## 总览的设备菜单加「重连」（分支 `feat/column-reconnect`，2026-12-09）

用户：「在总览页中，每个设备顶部菜单增加 重连的功能，点击后手动重新连接主机，且更新服务端信息」。做法：「⋯」第一项「重连」→ `apps` 带 `fresh`：hub 丢掉缓存的连接（不关，上面的会话照常）、重新找路、检查中继，终端、标注、组件、余力、AI 用量的订阅从头来。网络断掉的会话接回来；自己断开的、被别的设备接走的不动。本机没有这一项。

- [x] testkit：`fresh` 换了新连接，旧连接上的会话还在；界面测试：发出的请求、版本更新、只接回网络断掉的、连不上时的提示
- [ ] 实机 1 被控端升级后点「重连」：版本和应用列表马上更新，正在看的画面不断
- [ ] 实机 2 被控端睡眠再唤醒、灯还是离线时点「重连」：几秒内变在线，断掉的会话自己回来
- [ ] 实机 3 关掉被控端点「重连」：提示「没连上 …」和原因

## 本机设置里也能排终端 app（分支 `feat/local-term-order`，2026-12-09）

- 「设备 › 本机」加「终端 app」，和全景「⋯ › 终端 app…」是同一个列表、同一份顺序；没有可选的就不显示。「本机」卡片的「新建」本来就按这份顺序，补了测试
- [x] 界面测试：在设置里拖动后，「新建」用最前面的，「终端 app…」里顺序一样
- [ ] 实机 在「设备 › 本机」把 Ghostty 拖到最前，「本机」卡片「新建」开在 Ghostty 里

## Linux 0.15.160 版本跟随对齐与发布（2026-12-09）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.160`（`291aaa31` / `a61debde`，合并覆盖 `0.15.148`–`0.15.160`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.160](https://github.com/wizlijun/rapp/releases/tag/v0.15.160) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 补齐 Linux 入口分发与对齐 `0.15.148`–`0.15.160`（在 `scripts/linux/rapp` 新增 `auth` CLI 子命令分发，在 `scripts/test-linux-launcher.py` 补齐 `rapp auth give/take/ls/run` 检查，先前在 `scripts/test-linux-bundle.py` 补齐 `rapp-center` `/v1/routes` `prefs` `'projects': True`；对齐统一 `shared/projects.json`、终端 app 拖动排序与本机设置排序、总览每设备「重连」、中继断线换新端口、Hologram/Terminal/Ink 主题名、开源许可页 +12 打包许可文件、两行统一卡片与长按任务详情、OpenCode 状态/按钮/宽度适配、终端点击打开文件 `xdg-open`、终端输入框附件 `HostAttachSource(LinuxSessionHost())`、OSC 7501/7577、`rapphub.com/dl/whisper-ggml-base.bin` 按时区/地区选源下载与 `rapp auth` 金库通行包）：通过 25 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-cli`（195/195）、`rapp-net --lib`、`rapp-service --lib`、`rapp-hub --lib`、`rapp-term --lib --test serve`、`rapp-testkit`（`auth` 18/18、`hub` 62/62、`relay_port` 2/2；此前 `0.15.159` 全量通过 `rapp-conn` 90/90、`res` 89/89 与 Flutter 全量 6,228 项测试 `+6228 ~8`）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 `0.15.160` 变更定向 Flutter 测试（`+626 ~1`）。
- [x] `v0.15.160`（源码 `24554241`）双格式包逐字节对比（55 文件含 12 个许可文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.160` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-09-linux-015160-parity.md`。

## Linux 0.15.161 版本跟随对齐与发布（2026-12-09）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.161`（`eec497d9` / `6d659178`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.161](https://github.com/wizlijun/rapp/releases/tag/v0.15.161) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.161`（`feat/res-view`：`资源` 本机已取文件列表、自定义大文件先问阈值、远端 Mac 默认应用打开大文件、文档引用图片/资源一并拉取、手机/平板 Markdown 与 HTML 查看页、新增 `markdown: ^7.3.0` 与第 13 个打包许可文件 `markdown.txt`、断点续传截断保护）：通过 25 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-conn`（111/111）、`rapp-service --lib`、`rapp-hub --lib`、`rapp-testkit --test res`（98/99，仅上游已知 debug 10s IPC 超时抖动项 `get_through_the_relay_goes_on_after_a_break` 超时，其余含 `hub_gets_through_the_relay_and_goes_on_after_a_break` 与 `put_through_the_relay_goes_on_after_a_break` 全过）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 Flutter 全量 6,353 项测试（`+6353 ~10` 零失败一次通过）。
- [x] `v0.15.161`（源码 `1b78d421`）双格式包逐字节对比（56 文件含 13 个许可文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.161` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-09-linux-015161-parity.md`。

## Linux 0.15.162 版本跟随对齐与发布（2026-12-09）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.162`（`09864dc8` / `ecae847e`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.162](https://github.com/wizlijun/rapp/releases/tag/v0.15.162) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 对齐 `0.15.162`（`feat/res-cards`：`rapp res card` / `rapp res toc` 卡片与大纲写入私有目录 `files/cards/`、查看页卡片与大纲切换、文档修改后提示过期、缺失卡片一键请原会话生成、已取文件列表过滤伴生文件，并在 `scripts/test-linux-launcher.py` 补充 `res card`/`toc` 启动分发检查与更新 `README-LINUX.txt`）：通过 25 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-cli`（237/237）、`rapp-conn`（152/152）、`rapp-service --lib`（434/434）、`rapp-hub --lib`（73/73）、`rapp-testkit --test res`（104/105，含全部 6 项新增 `cli_card_*` 用例，仅上游已知 debug 10s IPC 超时抖动项 `get_through_the_relay_goes_on_after_a_break` 超时）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 `0.15.162` 定向 6 个 Flutter 测试套件（`+126 ~2` 全过）。
- [x] `v0.15.162`（源码 `fadf9053`）双格式包逐字节对比（56 文件含 13 个许可文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.162` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-09-linux-015162-parity.md`。

## 会话编号和终端历史，第 1 段（feat/session-history，2026-12-09）

规格 `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`；计划 `docs/superpowers/plans/2026-12-09-rapp-session-history-p1.md`；探查和性能 `docs/superpowers/measurements/2026-12-09-rapp-session-history-p1.md`

- [x] 新终端的编号带时间（`1796734500T00`），旧编号照认；终端结束后记录留在被控端，`rapp term hist` 列出来，`rapp term show` 看时间线；「全局设置」里有「记录终端历史」，默认开
- [x] 「清掉」只是以后不再提示恢复，不删历史；删一份用 `rapp term restore --forget <编号>`
- [x] 性能 F1–F9 全过
- [ ] **合并前**：改了 `cfg(windows)` 的代码，要在 Windows 机器上过 `scripts/check-windows.ps1`。这台 Mac 上只做过类型检查，没有链接、没有跑。Windows 上只换编号，不记历史
- 实机检查（被控端是 Mac，装上这一版；1 到 8 是规格 §11 第 1 段的）：
  - [ ] 1 开一个新终端，`echo $RAPP_TERM` 是 `term:pty:` 加 13 位新编号。升级前留下的快照能恢复，编号还是原来的 16 位
  - [ ] 2 很快地连开 3 个终端：编号都不同，同一秒的序号连着。时钟往回调有自动测试，不用实机
  - [ ] 3 在 Claude Code 里用输入板发一句话，等它做完，`rapp term show <编号>`：有这句话，有 1 次停下和那一屏的字，干活中间没有别的
  - [ ] 4 一个点「结束终端」，一个敲 `exit`：`rapp term hist` 里两个都有，写着怎么结束的；重启电脑后，恢复提示里没有它们
  - [ ] 5 `sudo -k; sudo -v`，在密码提示下从输入板送一段假密码：`rapp term show` 里没有这段字
  - [ ] 6 从输入板送一段 `sk-` 开头的假长串给 Claude Code：`show` 里是 `‹密钥›`
  - [ ] 7 关掉「记录终端历史」，过 2 秒再说话、再新开一个终端：两个的 `show` 都没有新内容，打字、出字和以前一样。再打开：接着记
  - [ ] 8 `rapp term hist --json`、`rapp term show <编号> --json`：Host 读得懂
  - [ ] 9 升级前就开着的终端：照常看、打字、改名、结束，交出去的文件还在
  - [ ] 10 让真的 Claude Code 干一轮活，中间答一次确认框：只看 `rapp term show`，说得出它做了什么、停在哪
- 还没看过的：
  - [ ] 密码提示：真的 ssh 到另一台，在那边 `sudo`；Linux 的 `sudo`；开了 `pwfeedback` 的 sudo；fish。前面两种漏判的是用替身量的（实测第 3 节）
  - [ ] Linux 上的性能没有量
- 已知的限制：
  - 换回旧版本，新编号的快照会被旧版本删掉，恢复不了；时间线文件还在：再升级回来，`hist` 里没有它，`show <编号>` 还能看。旧编号的终端，在新版本里结束了的，旧版本会又提示恢复，并照 30 天、50 份删
  - 升级的空档：装好新版、服务还没重启时，旧的 `serve` 会删掉 13 位编号的门牌；终端还开着，下次有变化时会再写
  - ssh 那一头的 shell、在终端里又开的一层 shell，从输入板送的带密码的命令会照原样记下来。别的几种见规格 §5.4
  - 打码不认得 `NAME_PASSWORD=值`、`--password 值`、`X-Api-Key: 值`、AWS 的 secret key、`sk_live_`、`glpat-`、`AIza`、PEM 块，会照原样记下来。第一种以后可以用 `saved.rs` 的 `SECRET_NAMES`
  - 没记的命令（`mysql -p密码`），停下的那一屏里换成 `‹密钥›`；钩子没报的（开头有空格不进历史的、3 KB 以上的）换不掉，见规格 §5.5
  - app 里的「全部清掉」只清它列出来的 50 个，再多的会接着列出来；`rapp term restore --forget` 一次清完
  - 两台设备要一起更新：新编号的终端对着有 `term_cmd`、还不认新编号的版本，`open` 不记是谁开的，`end` 和 `--answer` 说不知道是哪个终端在运行
  - Windows 上连着开两个终端时，「清掉」可能回「有终端没有回应」，再点一次就行
- 留给以后：
  - [ ] `rapp term hist`、`show` 看别的设备：`feat/term-commands-p2` 已经合进来，现在它们只管本机（有测试守着）。要做就在 `term_cmd` 里加两个词
  - [ ] 中心服务的 `POST /v1/events` 不核对是谁发的：编号现在能猜，接得上中心服务的人可以给别人的终端发一张假卡片。看不到屏幕，也送不进输入；以前知道编号的也能发
  - [ ] 应用档案（`apps.json`）只按应用标识存，不分设备：两台设备上编号碰巧一样的终端会共用一份
  - [ ] 第 2 段收起和接回（先做探查 P1–P5），第 3 段盘点清单。第 3 段里起因 `first` 会离开被控端，它只过了上面那种打码：先看要不要补

## Host 管终端的 6 条命令，第 2 段：跨设备和界面（2026-12-09，feat/term-commands-p2，规格 `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md` §13）

2026-12-09 编译并跑完门禁：Rust 3636 条过，2 条不过（`bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan`，这台 Mac 上一直不过，和这条分支无关）；clippy 0 警告；`flutter analyze` 0 条，`flutter test` 6420 条过；`swift test` 616 条过。

- [x] 编译，跑完门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`
- [x] 规格 §9 第 2 段的 1–3 有自动测试（`rust/testkit/tests/term_cmds_far.rs`，两个真的服务、`rapp-term`、`rapp-cli`，窗口是测试自己的），8 条都过
- [x] 合并到本机 main（用户 2026-12-09 同意）
- 实机检查（两台 Mac：A 和 B，都装同一个新版本）：
  - [ ] 1 在 A 的 rApp 终端里 `rapp term open --on <B 的名字> --name w -- zsh`：B 上开出终端，B 的终端 app 没有跳到前台。B 上 `rapp term ls` 里“谁开的”是 A 的那个终端。接着 `send`、`wait --after`、`read`、`end` 走一圈。`end` 之前先在 B 的别的终端里 `end` 它：退出码 5，它还在
  - [ ] 2 对着一台没更新的设备 `rapp term open --on <它> --name w -- ls`：说它版本旧，它没有多出终端
  - [ ] 3 电脑的全景、会话、设备页和手机的首页、设备页：子终端缩进在上级下面（手机「等你」和「做完没看的」只写字）；上级在别的设备上、上级已经结束时，那句话对，窄卡片上看得全
  - [ ] 4 A 和 B 不在同一个局域网，经中继再走一圈 1
- [ ] 给 Windows 的集成会话：改了共用代码（`rapp-net`、`rapp-conn`、`rapp-service`、`rapp-term`、`rapp-cli`），`cfg(windows)` 里的没动，Windows 上什么都没有检查过
- 命令行和本机服务要一起更新：新命令行配还在跑的旧服务，`open` 不写 `--cwd` 会失败，重开 rApp 就好

## Host 管终端的 6 条命令，第 3 段：换掉试验脚本（2026-12-09，feat/term-commands-p3，规格同上 §14）

- [x] `host` 组件开终端和 `rapp term open` 用同一份开窗口的实现，不跳到前台；组件的测试照常通过
- [x] Host 的 `巡检清单.md` 和沙箱配置改用 `rapp term ls`，不再放行终端的套接字目录；12:33 那轮用新命令看到了 16 个终端
- [x] 删掉 `hostctl` 和 `pusher.sh`（在 `~/rapp` 的 git 里找得回）
- [ ] 删掉之后 Host 做完 1 轮巡检，汇报送达
- [ ] 实机：装上新版本后结束 `taichi-mori` 终端，组件自己重开一个，你正在用的窗口还在前面

## Linux 0.15.164 版本跟随对齐与发布（合并覆盖 0.15.163–0.15.164，2026-12-09）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.164`（`38dfca2d` / `f7013960`，合并覆盖因午间 `uploads.github.com` 408 拥塞顺延的 `0.15.163` 与 `0.15.164`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.164](https://github.com/wizlijun/rapp/releases/tag/v0.15.164) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记；`v0.15.163` 远端零残留）。
- [x] 对齐 `0.15.163–0.15.164`（`fix/res-old-cards` `生成卡片` 实时查远端版本提示升级、`fix/auth-minors` IPv6 暴露检查 / 开放端口提示 / 损坏通行包列出与清理 / `fetch` 日志去重、`feat/term-commands-p2` 跨设备 `rapp term open --on <device>` / `send` / `read` / `wait` / `end` 最多执行一次与断线续等、`term_cmd` 服务能力、桌面与手机父子终端树分组展示，并在 `scripts/test-linux-launcher.py` 补齐跨设备 `rapp term` 启动分发断言及更新 `README-LINUX.txt`）：通过 25 crate `cargo clippy --workspace --locked --all-targets -- -D warnings`（0 警告）、`rapp-net --lib`（134/134）、`rapp-cli`（250/250，含 `tests/term.rs` 25/25）、`rapp-conn`（156/156）、`rapp-term`（785/785，含 `tests/serve.rs` 100/100）、`rapp-service --lib`（456/456）、`rapp-testkit`（`auth` 21/21、`forward` 69/69）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 14 个 `0.15.163–0.15.164` Flutter 测试文件（`+579` 零失败）。
- [x] `v0.15.164`（源码 `d63e1fa6`）双格式包逐字节对比（56 文件含 13 个许可文件 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd 终端驻留及隔离网络命名空间测试（含 `'term_cmd': True`）全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.164` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-09-linux-015164-parity.md`。

## Ghostty 窗口跟着主控台的高度（分支 `fix/ghostty-fit`，2026-12-09）

用户：「开 ghostty 不跟着窗口高度调整」「宽度是跟着变的」。原因：Ghostty（1.4）不认 `ESC[8;行;列t`，本机实测 5 组尺寸行列都不动；宽度「在跟」只是主控台按宽度缩放字号。Ghostty 的 AppleScript 也没有窗口尺寸。用户选了「辅助功能改窗口」。

做法：holder 发现自己在 Ghostty 里（macOS、`TERM_PROGRAM=ghostty`）就不写 `ESC[8t`，把要的行列（`{"t":"window"}`）只发给当前说了算的那个 view；`serve` 截下这条（不转给主控台），用 Ghostty 脚本按 tty 找到窗口标题和同名窗口里的位置，在辅助功能窗口里按标题找到它，按 tty 行列和窗口尺寸估格子大小去改 `AXSize`，看 tty 尺寸跟着变了没有，最多 4 步逼近；不超出所在显示器。没有辅助功能权限、或 rApp 没被允许控制 Ghostty，就什么都不做（和以前一样不跟），不弹框。

- [x] 单测：Fit 交给 actor、view 只发给 actor 一次、估长度/学格子/解析脚本输出；集成测试 `a_ghostty_window_s_size_goes_to_the_viewer`；rapp-term 全部测试、clippy（term/hub/service/testkit）
- [x] 本机探针（没有辅助功能权限的进程）：沿父进程找到 Ghostty（中间的 login 是 root，要用 short bsdinfo）、脚本按 tty 找到窗口；改尺寸这一步没法在这里测
- [x] 测试窗口去掉继承来的 `TERM_PROGRAM`：在 Ghostty 里跑测试时 `a_fit_view_resizes_the_window` 等两条原来会失败
- [ ] 实机 1 终端 app 选 Ghostty，从 iPad 新建，改主控台高度：Mac 上 Ghostty 窗口跟着变高变矮，主控台下面不再留白
- [ ] 实机 2 改宽度同样跟；拖动主控台窗口时不来回抖
- [ ] 实机 3 同一个 Ghostty 窗口两个标签页：切到哪个、哪个主控台在操作，窗口跟哪个
- [ ] 实机 4 「跟着我的窗口」关掉：Ghostty 窗口不动
- [ ] 实机 5 Terminal 照旧跟（还是 `ESC[8t`）
- 没做：Ghostty 全屏或贴边平铺时改不了大小，就不跟；Linux 上的 Ghostty 照旧写 `ESC[8t`

### 按比例跟（分支 `fix/ghostty-aspect`，2026-12-10）

用户在 0.15.17x 上「还是没修好」。本机经 serve 实测：辅助功能改窗口是通的（100×30、90×20、90×28 都准确到位），但这台屏最多 33 行；主控台要的行数更多时只卡高度、宽度照给，比例变了，主控台在「跟着我的窗口」下又不放大字，下面一大块空白。用户要的是：主控台按自己的长宽比要窗口，Ghostty 自己重排行列。

- [x] serve：要的格子放不下屏幕时，宽高按同一比例一起缩（`within`），窗口保持主控台的长宽比
- [x] 主控台：「跟着我的窗口」开着也按长宽比放大字号（`gridScale up: true`），铺满一边
- [x] 一个标签里分了屏的终端不改窗口（窗口大小不只是它的）；标签照样改，和 Terminal 一样
- [x] 单测、rapp-term 全部测试、clippy、`flutter test test/term`；本机跑了新的找窗口脚本：独占的标签数 1，6 个标签的窗口里也是 1
- 测试时开的终端成了用户主 Ghostty 窗口（15 个标签）的一页，改乱了那个窗口。以后本机测要先单开一个窗口
- [ ] 实机 6 主控台比 Mac 屏高：Ghostty 窗口按主控台的长宽比缩小，主控台里字放大铺满，不留大块空白

### 只为选中的标签改大小（分支 `fix/ghostty-resize`，2026-12-11）

东家：远端文本终端是 Ghostty 时，跟着主控台调大小总失效，「突然只有顶部两行」「突然只有左侧很窄的几列」。原因：主控台看的终端不是 Ghostty 窗口里选中的那页时，Ghostty 只重排选中的那页，这页的 tty 停在旧行列；serve 拿「窗口尺寸 ÷ 旧行列」猜格子，一步就把整个窗口压成一行或几列。本机现场：Host 那页（没选中）tty 一直是 12×44，主窗口先成了 105×825（12 列），后来 1545×80（1 行）。

- [x] 找窗口的脚本多答「这页是不是选中的」，不是就不改窗口；改了以后 tty 没跟上，窗口改回原样
- [x] 单测用模拟的 Ghostty 窗口（本机量的格子 8.4×17.1、边框 4×73）：变大、变小、只改宽、只改高、连续拖、屏幕放不下都对得上；没跟上的标签 12 次请求窗口都不动。真 Ghostty 上跑了新脚本：选中的答 true，Host 那页答 false
- [ ] 实机 1 装上新版后，主控台看 Ghostty 里选中的那页，拖主控台：变大、变小、快速拖、只改宽、只改高，Ghostty 窗口都跟上，不再变成两行或几列
- [ ] 实机 2 主控台看一个没选中的标签页：Ghostty 窗口不动（主控台按比例缩放显示）
- 没做：没选中的那页以后被选中时，不会再补一次大小（主控台的尺寸没变就不再发），要等主控台下一次改大小

## 执行权限（2026-12-09，规格 `docs/superpowers/specs/2026-12-09-rapp-exec-permission-design.md`）

- [x] 第 ①：判定、放行记录 `local/trust.json`、审计 `local/audit/`、`rapp trust ls|close`、`rapp audit`（feat/exec-permission-1）。行为不变，没有实机检查
- [x] 第 ②：三道闸、放行卡片、`send` 的 `--allow-once`、`--deny`、`--note`、`--hold` 和退出码 6、7、初审意见（feat/exec-permission-2）；skill 和 `AGENTS-host.md` 也一起改了
- [ ] 第 ② 的实机检查：规格 §9 第 1–14、16、19 条（第 6、7、11 条要先手写 `local/trust.json`，「放行」页在第 ③ 份）。装上新版后，Host 目录里装的 2 个 skill 要重新复制一次
- [ ] Codex 的权限确认框：上报成什么样、哪个键是「允许这一次」，没测
- [x] 第 ③：Host 启动检查、「放行」页（feat/exec-permission-3）；skill 和说明在第 ② 份改了
- [ ] 第 ③ 的实机检查：规格 §9 第 6、7、15、17、18 条；电脑「全局设置 › 放行」打开本机的页，手机「设置 › 放行」选这台 Mac，两边放开、收回都在记录里；发版说明照规格 §8 单独写一条「想恢复 Host 自己答那 4 类，到放行里打开」
- [x] 实机验收（2026-12-09，0.15.169，§9）：1–15、17、18 通过（7 按代码核对：「放行」页对永远要问的记录不给放开按钮；15 在 Host 开着时测，组件显示原因、手机 1 条通知，改回后通知消失，Host 会话没被结束）；16 本机部分通过
- [x] §9 第 16 条后半：别的设备、中心服务上没有 `audit` 的内容（按代码核对：审计只由本机 serve 写、只由 `rapp audit` 和本机的「放行」页读，没有任何发往中心服务的路径）
- [x] §9 第 19 条（2026-12-09）：从另一台电脑（0.15.168）`send` 到这台的 acc-19：卡片出在这台、点允许后 `ls` 运行、再运行同一条拿到状态号、审计记在这台。0.15.168 送来的请求不带发起的终端，卡片写「一个不在 rapp 终端里的程序」
- [x] 验收查出的 3 个问题已修（fix/exec-gate-fixes）：① 电脑忙时一轮扫描漏掉的终端被当成没了，Host 的卡片被误作废（扫描不全时不再因缺席作废）；② 手机上 Claude Code「信任这个目录吗」只有「进去看」（现在有「允许」= Down+Enter、「拒绝」= Esc）；③ `rapp audit` 里人答的记录显示「人（）」（现在记下答的设备，显示设备名）
- [x] Codex 确认框（实测见 measurements/2026-12-09-rapp-exec-permission-keys.md）四件都改了（fix/codex-prompt）：① 空文字的字面类永远不算放开、「放行」页不给放开（0.15.169 上 Codex 本来就没有允许键，Host 答不了；真正受影响的是不带 msg 的 Claude Code 确认框）；② 从画面 `$ ` 行读命令；③ 手机卡片「允许」= `y`、「拒绝」= `Esc`；④ 过时的 `--answer` 报「状态变了」
- [ ] Codex 修后实机：`codex -a on-request -s read-only` 里让它提权跑 `touch`，`rapp term ls --json` 的 `ps.ask.text` 是那条命令；手机卡片有「允许」「拒绝」且能用；Host 放开 `touch` 后 `--allow-once` 能答；改文件的确认框仍只有「进去看」
- [ ] 修后实机：Host 忙时发起的卡片不再被作废；手机上点「信任这个目录吗」的「允许」能进 Claude Code；`rapp audit` 显示「人（Duo）」这样的设备名
- 测试 `only_the_host_gets_what_is_open_and_never_is_never_open` 在 0.15.169 上每次都失败（`sh` 还在前台时就送了话，被当成有人打了字），一起修了

## iTerm 改走 AppleScript（feat/term-install，2026-12-09）

`open -a iTerm <文件>` 会被 iTerm 自己的「要不要运行」框挡住（实测 3.7.9）。现在和 Ghostty 一样先问授权、用 AppleScript 开。

2026-12-09 在本机用「终端」当控制方跑过代码里的脚本：授权框点允许后开出窗口、没有「要不要运行」；按 tty 开在旁边的标签页（前台、后台都对）；后台开时「终端」仍在最前；「到前面」找得到、找不到答 none；文件马上失败退出时 iTerm 不再弹「session ended very soon」。下面是用装好的 rApp 再看一遍。

- [ ] 1. 被控 Mac 装着 iTerm、没授权过：从别的设备选 iTerm 新建，那台 Mac 弹「“rApp”想要控制“iTerm”」，提示让去点允许；点完再新建，开出 iTerm 窗口，没有 iTerm 自己的「要不要运行」框
- [ ] 2. 在「自动化」里关掉 rApp 下的 iTerm：新建开在「终端」里，提示「不能控制「iTerm」，这次开在「终端」里…」
- [ ] 3. 在 iTerm 的 rApp 终端里 `rapp term open`：新终端是旁边的标签页，iTerm 不跳到前面
- [ ] 4. 终端列表里点一个 iTerm 的终端「到前面」：那个标签页到前面

## 执行权限第二期：实机检查（feat/exec-permission-p2，2026-12-10，规格 `docs/superpowers/specs/2026-12-10-rapp-exec-permission-p2-design.md`）

- [ ] ① 在手机「需要你」里，对 Host 开的 Claude Code 确认框点允许，`rapp audit` 那行是「允许这一次」。
- [ ] ② 同一类点够 N 次，「放行」页出现提议；点「交给 Host」后 Host 直接做。
- [ ] ③ 标「这次不该放」，那一类回到要你点。
- [ ] ④ 在自己开的终端里点允许，不会攒出提议。
- [ ] ⑤ 手机设置里「放行」显示提议数。

## 按住说话固定在最下面（feat/voice-bottom，2026-12-10，规格 `docs/superpowers/specs/2026-12-10-rapp-voice-bottom-design.md`）

代码和测试已合并（语音、首页、会话、Pad 输入块相关的 17 个测试文件都过了）。下面是真机检查，都没做：

- [ ] ① iPhone 首页有「出了计划」的卡片：卡片上只有「同意」；最下面一行左边「助理」、右边「按住说话，改这份计划」。按住右边：发送条在原地，上面「取消 | 编辑」，再上面是说的话；松手发出去，卡片显示已发出。
- [ ] ② 同一行按住「助理」：面板一样铺满整行；松手记成助理的笔记，不发到终端。
- [ ] ③ 首页「做完了」的卡片：右边宽条是「按住说话，回一句」，说完发到那个终端。
- [ ] ④ 往左上滑到「取消」松手：什么都不发；往右上滑到「编辑」松手：进会话，话在输入框里。滑动时有轻微震动。
- [ ] ⑤ 手机会话里打开 ⌨ 输入框再按住「按住说话，回一句」：输入框一直看得见，没被盖住。
- [ ] ⑥ iPad 横屏：按住右下角「语音」，发送条约 420 宽、右边对齐按钮，面板不碰下面的输入块；把按钮换到左边（舞台按钮放左侧）再试一次，面板贴左。
- [ ] ⑦ iPad 打开输入块后按住语音：输入块和快捷区一直看得见。
- [ ] ⑧ 开着 AI 整理时说一段：整理卡片出现在气泡原来的位置，宽度正常，不挤字。
- [ ] ⑨ Android 平板和手机各按一次，和 iOS 一样。

## Linux 0.15.171 版本跟随对齐与发布（合并覆盖 0.15.165–0.15.171，2026-12-10）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.171`（`5a42a4c4` / `c623e020`，合并覆盖因白天 `uploads.github.com` 408 拥塞顺延的 `0.15.165`–`0.15.170` 与 `0.15.171`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.171](https://github.com/wizlijun/rapp/releases/tag/v0.15.171) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows `.exe`/`.zip`、`latest.json` 共 11 项资产及 `Latest` 标记；`v0.15.165`–`v0.15.170` 远端零残留）。
- [x] 对齐 `0.15.165`–`0.15.171`（Host 后台重开、终端列表断线即重连、Host v2 自定义 `say` 配置与 `Host` 标记、完整执行权限闸门 / `全局设置 › 放行` / `rapp trust ls|close` / `rapp audit` / Host 启动防全放行检查、Codex 确认框从画面读命令、网址遇中文/全角标点截断、`feat/session-history` `rapp term hist`/`show` + `记录终端历史` + 脱敏 + `cleared` 快照保留与按编号删记录、`feat/term-glyphs` 花式下划线/Powerline/盲文/Nerd 图标 + 随包 5 个终端字体与 2 份新许可，及 `feat/voice-bottom`；在 `scripts/linux/rapp` 补齐 `trust|audit|screen` 顶层 CLI 分发，在 `scripts/test-linux-launcher.py` 补齐分发断言，在 `scripts/test-linux-bundle.py` 补齐 `cleared` 快照、`rapp term hist` 与 `--forget <key>` 验证）：通过 25 crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告；仅 `rust/service/src/screen.rs` 3 处 macOS 专属 `dead_code`）、`rapp-cli`（270/270，含 `tests/term.rs` 32/32）、`rapp-hub --lib`（78/78）、`rapp-service --lib`（486/487；`the_history_switch_changes_nothing_else` 受本机 PATH 已装 `/usr/bin/rapp-term` 影响）、`rapp-term --lib`（727/728；`pages_put_together_are_the_whole_file` 合成 `u64::MAX/2` 触发 Linux `tmpfs` 16 TiB `lseek` 上限）、`rapp-term --test pty`（62/62）、`rapp-testkit --test trust_audit`（2/2）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部 17 个 `0.15.171` Flutter 测试套件（`+1421 ~2` 零失败）。
- [x] `v0.15.171`（源码 `41b222a5`）双格式包逐字节对比（63 文件含 15 份许可文件 + 5 个终端字体 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.171` 全部 11 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-10-linux-015171-parity.md`。

## Linux 0.15.172 版本跟随对齐与发布（2026-12-10）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.172`（`831d2ed7` / `fafa1c52`，纯版本发布 `feat/voice-bottom` 按住说话固定底部展开 + 手机卡片底部语音行 与 `feat/login-window` Mac 桌面跟着屏幕走）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.172](https://github.com/wizlijun/rapp/releases/tag/v0.15.172) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 通过 25-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py` 与 `flutter analyze --no-fatal-infos`（0 警告）；`v0.15.172`（源码 `986b2f1d`）双格式包逐字节对比（63 文件含 15 份许可文件 + 5 个终端字体 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.172` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-10-linux-015172-parity.md`。

## Linux 0.15.173 版本跟随对齐与发布（2026-12-10）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.173`（`597ed849` / `c417f792`，覆盖 `feat/res-preview` 文件下载进度/速度/ETA 与压缩图片/视频预览 + 离线回退缓存原件，及 `feat/browser-p1` 内置 Markdown/文本阅读器与 24 个阅读器随包资产）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.173](https://github.com/wizlijun/rapp/releases/tag/v0.15.173) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 通过 25-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`rapp-conn`（165/165）、`rapp-hub --lib`（79/79）、`rapp-service --lib -- res::`（99/99）、`rapp-testkit --test res`（111/111，跳过已知上游 10s debug relay 断线波动用例）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部 17 个 `0.15.173` Flutter 测试套件（`+617 ~2` 零失败）；`v0.15.173`（源码 `b38ff8ed`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd 终端驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.173` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-10-linux-015173-parity.md`。

## Linux 0.15.174 版本跟随对齐与发布（2026-12-10）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.174`（`3b7aa352` / `3ebee0e9`，覆盖 `feat/host-cli-p1` 新增 `rapp-patrol` crate、顶层 `rapp host init/status/diff/decide/rules/emit/patrol/install` 命令、组件内定时巡检按需叫醒 Host 与跨 harness 技能生成，以及 `fix/windows-015173` 阅读器路径测试修复）补齐 `scripts/linux/rapp` 的 `host` 顶层 CLI 分发与 `scripts/test-linux-launcher.py` 断言，构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.174](https://github.com/wizlijun/rapp/releases/tag/v0.15.174) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows `.exe`/`.zip`、`latest.json` 共 11 项资产及 `Latest` 标记）。
- [x] 通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`rapp-patrol`（34/34）、`rapp-cli`（273/273）、`rapp-service --lib -- host::`（52/52）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）与 `gui/test/view/reader_test.dart`（19/19）；`v0.15.174`（源码 `a64a6186`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、随包 `rapp host install --harness claude|codex`、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.174` 全部 11 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-10-linux-015174-parity.md`。

## 在哪看到就在哪答（feat/answer-in-place，2026-12-10，规格 `2026-12-10-rapp-answer-in-place-design.md`）

- [ ] ① Host 往 acc-h 送没放开的命令：acc-h 窗口最下面出提示行，标题变「rApp 等你允许」、响一声。
- [ ] ② 在 acc-h 窗口按 y：命令运行，提示行消失，程序画面完整；审计里 `at: window`。
- [ ] ③ 按 n：命令不运行，Host 拿到 6。
- [ ] ④ 按别的键：卡片作废，那个键进了程序，提示行消失。
- [ ] ⑤ 用 `rapp term send acc-h y` 送 y：不算答复，卡片还在。
- [ ] ⑥ 电脑「需要你」里那一行写着「要你允许」，点「允许这一次」命令运行；对 Claude Code 自己的确认框点「拒绝」，框关掉。
- [ ] ⑦ 送一条很长的命令（或窗口很窄），或者一条两行的命令：提示行说「一条长命令」，按 y 没反应，按 n 拒绝。
- [ ] ⑧ 在 rApp 终端里再开一层 `rapp term run`，给里层送命令：里层窗口不出提示行，手机上能答。
- [ ] ⑨ 卡片等着时重启 serve：提示行 10 秒内消失。
- [ ] Windows 的窗口提示行（holder 在 Windows 上还没有）。
- [ ] ESC7/ESC8：提示行存取光标会盖掉程序自己存的光标，想办法不碰。
- [ ] vim 这类设了滚动区的程序里看一眼提示行确实在最下面一行（已加 `ESC[?6l`，没在实机上看过）。
- [ ] Host 启动检查自动补规则：把 Host 目录 `.claude/settings.json` 里的 `Bash(osascript *)` 删掉，重开 Host 组件（或改一次设置）：这一条被加回去，原来的注释和别的规则都在，组件状态里不再出现 osascript 的建议，Host 照常启动。把 Host 目录改名（让它不见）：状态只说「Host 的目录不见了」，不连带 osascript 那句。

## Host 默认放开安全操作（feat/safe-defaults，2026-12-10，规格一期 §4.3「默认放开」）

- [ ] ① 装上新版后看「放行」页：内置 4 类是开的，「已放开的」里有 claude、codex、opencode、agy、echo、printf、sleep、true、cd、clear，都标「rApp 默认放开」。
- [ ] ② 让 Host 派一个活：开 Claude Code 终端、送任务、它启动时问「信任这个目录吗」，都不再要你点。
- [ ] ③ 在「放行」页收回 claude，重启 rApp 后台服务，claude 没有被加回来。
- [ ] ④ Host 送 `echo x > ~/.zshrc` 或 `cargo test`：照样出卡片。

## Linux 0.15.175 版本跟随对齐与发布（2026-12-10）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.175`（`49815701` / `c9e8e568`，覆盖 `feat/exec-permission-p2` 放行页 30 天记录 + 提议交给 Host + `不用`/`这次不该放`、`feat/safe-defaults` Host 默认放开 14 项安全操作且收回不再加回、`feat/reader-toolbar` 统一 `DocBar`/`DocCompanions` 文档顶栏与阅读页嵌套、`fix/video-preview-preset` 与 `fix/site-default-only`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.175](https://github.com/wizlijun/rapp/releases/tag/v0.15.175) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows `.exe`/`.zip`、`latest.json` 共 11 项资产及 `Latest` 标记）。
- [x] 通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`rapp-net --lib`（146/146）、`rapp-hub --lib`（80/80）、`rapp-service --lib -- trust`（7/7）、`rapp-term --lib -- gate::`（22/22）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部 11 个受影响 Flutter 测试套件（`+204` 零失败）；`v0.15.175`（源码 `5404f854`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.175` 全部 11 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-10-linux-015175-parity.md`。

## 临时借端口

这一节是 feat/port-lease 的真机检查：点别的设备会话里的 localhost 链接，会临时借那个端口并在本机打开。

- [x] 1. （iPhone 通过 2026-12-11：Mac 面板「53428 临时 · 只给 iPhone」，第二页也能开；连点没单独试）Mac 终端里起 `python3 -m http.server 53428`；iPhone Duo 上点 `http://localhost:53428/` → 马上出现「正在借 53428…」，连点几下只开一页；内置浏览器里打开，网址不变；Mac 的分享面板出现 53428「临时」。
- [x] 2. （iPhone 通过 2026-12-11：key=abc123 到了服务，Mac 的 rapp 日志里搜不到）带 `?key=` 的链接（如 Jupyter）：手机上能登进去；Mac 和手机的日志里搜不到 key。
- [ ] 3. Mac 自己也占着 53428 时，从另一台电脑点：换成 28xxx，提示「已临时分享 53428 → 28xxx」，页面能开。
- [ ] 4. 第二台设备点同一个链接：两台都能用，第一台的页面不断。
- [ ] 5. 关掉那个终端：10 分钟内分享消失；不关、不访问：2 小时后消失；面板上点「停」立刻消失。
- [ ] 6. 那个端口已经普通分享给所有设备：点链接直接用，面板上不出现「临时」。只给别的设备时：提示「这个端口已经分享了，但没给这台设备」。
- [ ] 7. 对方不是用钥匙信任的：提示「〈设备名〉没允许这台设备分享端口」。对方是老版本：提示「对方版本太旧」，对方的分享表不变。
- [ ] 8. 安卓平板同第 1 条；手机/平板切到后台再回来，页面还能继续用。
- [ ] 9. 会话在本机时点 localhost 链接：照原样打开，不借。
- [ ] 10. Windows 被分享方（门禁过后）：第 1、5 条。

## Host 设置页（feat/host-settings，2026-12-11，规格 §9 验收）

这些要在这台 Mac、iPad、手机上看；Windows 要在 Windows 机器上过门禁（`scripts/check-windows.ps1`）。

- [ ] 1. 本机开 6 个干活的终端（AI 在回复），1 分钟内「需要你」出提醒；降到 5 个，提醒消失。
- [ ] 2. 点「不用」：这台设备不再提醒，换一台主控设备也不提醒（同步）。
- [ ] 3. 点「设置 Host ›」走完三步：目录、8 个说明文件、技能、组件都就位；页面落到设置页；Host 打了招呼，用的是填的称呼。
- [ ] 4. 已有 Host 目录（这台 Mac 那种）上岗：不覆盖任何已有文件，档案已有时不改。
- [ ] 5. iPad 横屏：身份带 + 3 个 tab，每个 tab 一屏放下不滚动；竖屏 4 个 tab，同样不滚动。
- [ ] 6. 拖「巡检间隔」到 30 分钟、关「日报」，写入：`rapp-host.json` 只变了这两处，其他键和顺序不变；下一轮巡检按 30 分钟。
- [ ] 7. 两台设备同时打开设置页，先后写入：后写的收到「已被改过」，页面换成最新的，自己的改动还在、可以再写。
- [ ] 8. `rapp-host.json` 里手写 `every_minutes: 20`：滑块停在最近的一档，右边写「20 分钟（自定）」；不动它写入别的，20 保留。
- [ ] 9. 改称呼并勾「所有 Host」：两台设备的 `profile.call` 都改了；一台离线的，连上后补上。
- [ ] 10. 三个主题下默认头像都是主题色的迷宫；两台设备的 Host 迷宫不一样，改名字迷宫不变。
- [ ] 11. 旧版服务的设备：设置页的 `rapp-host.json` 部分灰着并提示升级，不报错。
- [ ] 12. 手机上走一遍提醒 → 上岗 → 设置。
- [ ] Windows 门禁：在 Windows 机器上跑 `scripts/check-windows.ps1`，过了再合并。
- 说明：这台 Mac 的 ~/rapp Host 目录 2026-12-11 已手工迁成英文名；里面的技能还是旧说法，要等发版后跑 `rapp host install` 才更新。
- `rapp host rename` 和旧名提醒（英文名规格 §4.2/§4.3）已在 feat/host-rename 做完，真机检查见「Host 目录改英文名：rename 和旧名提醒」一节。

## Host 卡片（feat/host-card，2026-12-11，规格 §8 验收）

依赖 Host 设置页（feat/host-settings），合并顺序在它之后。

- [ ] 1. 一台从没开过 Host 的 Mac：设备「⋯」最上面是「创建 Host…」，点了进上岗引导；上岗后落到设置页，卡片出现在那一栏第一张。
- [ ] 2. 卡片「⋯」→「下岗…」→ 确认：Host 的终端结束了，卡片消失；它开的子终端还在；设备菜单变成「唤醒 〈名字〉」，带头像。组件没有又开出一个 Host 终端。
- [ ] 3. 点「唤醒 〈名字〉」：组件打开，开出一个新的 Host 终端，其他设置没变（`rapp-host.json` 和组件设置前后一样）；卡片出来后自动跳过去并闪一下。
- [ ] 4. 唤醒时故意让它起不来（比如把启动命令改成不存在的程序）：30 秒后提示没起来和原因，有「打开设置」；设备菜单里是「〈名字〉没起来 · 打开设置」。
- [ ] 4b. 这台 Mac（组件设置里没写目录、默认目录里有 `rapp-host.json`）关掉组件后：菜单是「唤醒 〈名字〉」，不是「创建 Host…」。
- [ ] 5. 在岗时点「Host · 〈名字〉」：那一栏折着会展开，滚到 Host 卡片并闪一下。
- [ ] 6. 一栏里开 10 个终端：Host 卡片仍是第一张，没有被折进「还有 N 个」。本机列和别的设备那几栏都是。切到一个项目范围，Host 仍是那一栏第一张。
- [ ] 7. Hologram、Terminal、Ink 三个主题下，Host 卡的头像跟着主题变；空闲时头像正中是暗的实心点。竖条 2026-12-11 应用户要求去掉了，只靠头像分辨 Host。
- [ ] 7b. 全景里 Host 卡和同一栏普通卡的标题左边对齐（widget 测试量 x 坐标，差 0）；状态行不被截断。
- [ ] 7c. 标题：「Tessa (GPT-5.2)」完整；很长的名字截名字、模型完整；AI 用量关着时没有括号。
- [ ] 8. 手机首页：最上面是 Host 卡（头像、名字和模型；「⋯」在第二行，长按也出菜单，第一项「设置…」，里面还有「下岗…」）；「在干活的」文字行里没有这个 Host。
- [ ] 9. iPhone、Android 这类不支持 Host 组件的设备，那一栏的「⋯」里没有 Host 这一项。
- [ ] 10. 旧版服务的设备，组件设置里有目录：菜单写「唤醒 〈名字〉」，不是「创建 Host…」。
- [ ] 11. 全景、本机列、手机首页的 Host 卡片都是 `SessionCard` 画的（代码里没有第二个 Host 卡片部件）。

## 卡片说人话

这一节是 feat/card-plain-words 的真机检查（规格「实机检查」1–5）。

- [ ] 1. Host 删 `rust/target`：标题写「删了找不回来」，Host 说的三句显示出来，命令收着。
- [ ] 2. Host 送一条认不出的命令：标题写「认不出」，「看命令」默认展开。
- [ ] 3. Host 不带 `--note`：显示「Host 没说为什么」。
- [ ] 4. 终端窗口：宽窗口看到标题和命令，能按 y；窄窗口只能按 n。
- [ ] 5. 手机装旧版 app：看到新标题，按钮照常能用。

## 给人看的字都说人话

这一节是 feat/plain-everywhere 的真机检查（规格 docs/superpowers/specs/2026-12-11-rapp-plain-words-everywhere-design.md「实机检查」1–5）。

- [ ] 1. 组件页里 Host 的原因读起来没有文件名和命令；有「怎么改 ▾」的展开能看到要改的设置。
- [ ] 2. Agent 做完时最后一句带 Markdown 和长路径：手机首页和电脑「需要你」显示清理后的话，「看原文 ▾」能展开。
- [ ] 3. 确认卡片上的字和以前完全一样。
- [ ] 4. 在一个项目里 `rapp ctx speak on`：`AGENTS.md` / `CLAUDE.md` 多一节；再跑一次不重复；`off` 后恢复原样。
- [ ] 5. 没跑 `speak on` 的项目：一切照旧能用。

## Host 目录里两份 skill 要重新复制

- [ ] `integrations/host/rapp-host-dispatch.md` 和 `integrations/host/rapp-host-patrol.md` 改了（加了「写给东家的话」）。Host 目录里的两份是复制品，要重新复制，Host 才会照新写法说话。

## Linux 0.15.180 版本跟随对齐与发布（合并覆盖 0.15.176–0.15.180，2026-12-11）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.180`（`01219e9e` / `f71df31c`，合并覆盖因白天/傍晚 `uploads.github.com` 408 拥塞顺延且已核验零残留的 `v0.15.176`–`v0.15.179` 与 `v0.15.180`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.180](https://github.com/wizlijun/rapp/releases/tag/v0.15.180) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、Windows `.exe`/`.zip`、`latest.json` 共 11 项资产及 `Latest` 标记）。
- [x] 完整对齐 `0.15.176`–`0.15.180`（`feat/host-profile-p1` Host 档案/头像/出勤/日账/按队汇总与 `rapp host profile`、`feat/session-park` & `fix/session-park-accept` `rapp term park`/`resume` 与对话句柄/改名/env 前缀保留、`feat/answer-in-place` 终端窗口内 `y/n` 提示行与桌面「需要你」直接放行/拒绝、`feat/res-folders` 终端与会话文件夹点击展开、`fix/ghostty-aspect` 终端字号等比铺满、`fix/ai-usage-fresh` AI 用量保留末次数据与 30 分钟置灰、`feat/port-lease` 远端 `localhost` 链接临时借端口并在 `rapp share` / 分享面板标「临时」，及 `feat/web-browser` 移动端统一浏览器栈；在 `scripts/test-linux-launcher.py` 补齐 `term park`/`resume` 与 `host profile` 分发回归）：通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、分阶段全覆盖 Rust 测试（`rapp-patrol` 73/73、`rapp-cli` 279/279、`rapp-conn` 167/167、`rapp-ports` 44/44、`rapp-hub --lib` 82/82、`rapp-service` `host::` 70/70 + `ai_usage::` 50/50 + `res::` 117/117 + `share` 40/40、`rapp-term` `park` 10/10 + `hist` 28/28、`rapp-testkit` `res` 114/114 + `forward` 69/69 + `hub_ports` 10/10 + `share_lease` 17/17 + `share_set` 18/18）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部受影响 Flutter 测试套件（`0.15.176` `+188`、`0.15.177` `+375`、`0.15.178` `+190`、`0.15.179` `+471` 零失败）。
- [x] `v0.15.180`（源码 `5df862ca`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.180` 全部 11 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-11-linux-015180-parity.md`。

## 公共中转试用申请（feat/trial-queue，2026-12-11）

- [ ] 线上：首页最下面「没有服务器？先用公共中转。」能提交，提示「已收到」；三种语言、三套主题、手机宽度都看一遍
- [ ] 线上：`rapprelay-admin queue` 输入 Admin Key 能取回清单（这台 Mac 还没跑过 `rapprelay-admin setup`，要先设置公共中转和 Gmail）
- [ ] 公共中转定下来以后，按 README 配好 `rapprelay-admin`，开通第一个真实申请

## Linux 0.15.181 版本跟随对齐与发布（2026-12-11）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.181`（`5f625a9a` / `d353f84d`，覆盖 `fix/agy-quota-rows` agy 余量按模型合成一行且上下文占用不再当额度、`fix/trust-defaults-root` 默认放开写进判定读的根目录文件，及 `feat/trial-queue` 公共中转试用申请与 `rapprelay-admin queue`）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.181](https://github.com/wizlijun/rapp/releases/tag/v0.15.181) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`rapp-service --lib -- ai_usage::`（51/51）、`rapp-testkit --test trust_audit`（3/3）、`tools/rapprelay-admin/test_rapprelay_admin.py`、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及 `ai_usage_model_test.dart` + `ai_usage_test.dart`（`+37` 零失败）；`v0.15.181`（源码 `d84aa31f`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.181` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-11-linux-015181-parity.md`。

## Linux 0.15.182 版本跟随对齐与发布（2026-12-11）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.182`（`aa0bc518` / `adad3141`，覆盖 `feat/session-inventory` 侧面板「会话 › 盘点」分组列表与跨设备收起/接回/看记录、`feat/card-plain-words` 卡片与终端窗口说人话标题及折叠「看命令」+ `rapp term open --note`、`fix/takeover-quiet` 被接管会话静默，及 `fix/path-wrap` 识别折行长路径）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.182](https://github.com/wizlijun/rapp/releases/tag/v0.15.182) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`rapp-cli`（280/280）、`rapp-hub --lib`（86/86）、`rapp-term --lib -- gate::`（41/41）、`rapp-term --lib -- paths::`（13/13）、`rapp-term --test hist`（29/29）、`rapp-testkit --test hub_terms`（12/12）与 `--test term`（27/27）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部 17 个受影响 Flutter 测试套件（`+887` 零失败）；`v0.15.182`（源码 `1e3a15ed`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.182` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-11-linux-015182-parity.md`。

## Linux 0.15.183 版本跟随对齐与发布（2026-12-11）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.183`（`10c7b17d` / `aa671472`，覆盖 `feat/host-settings` Host 设置页、上岗三步、超过 5 个终端提醒开 Host、迷宫默认头像、5 档平滑块、`host_get`/`host_set`/`host_init` 远程配置上岗与默认英文文件名兼容旧中文名，以及 `feat/agy-resume` agy 收起接回原对话）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.183](https://github.com/wizlijun/rapp/releases/tag/v0.15.183) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`rapp-patrol`（91/91）、`rapp-hub --lib`（88/88）、`rapp-service --lib -- host::`（82/82）、`rapp-term --test park`（12/12）、`rapp-testkit --test components`（11/11）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部 14 个受影响 Flutter 测试套件（`+220` 零失败）；`v0.15.183`（源码 `4865c568`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.183` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-11-linux-015183-parity.md`。

## 待查：agy 收起存编号的测试在发版机上稳定失败（2026-12-11）
- `rust/term/tests/park.rs` 的 `park_keeps_the_id_an_agy_tag_names`：0.15.185 门禁失败，单独重跑 3 次都失败；期望存下 `Convo { prog: "agy", how: "id", … }`，实际是 None。
- 0.15.184 门禁时这个测试是过的，两版之间 Rust 没改。怀疑和这台 Mac 上 12-10 16:51 换的新版 `~/.local/bin/agy` 有关（测试本该用自己造的假 agy）。
- 0.15.185 照发（用户同意），release 提交里注明。交给做 agy 收起（R7，92d82ed6）的 session 查。
- [x] 查清并修好（fix/agy-park-flaky）：不是 agy 换版本，是竞态。holder 每秒才看一次前台进程组（`FG_EVERY`），agy 刚起来不到 1 秒就收起时，记着的还是 shell（`/bin/zsh -l`），认不出 agy 就不查列表。测试里假 agy 一进 idle 就收起，12 个 park 测试并行、机器一忙就撞上（本机复现 4 次挂 3 次）。现在查列表前先现查一次前台（`fresh_fg`），修后连跑 10 次全过。实际使用里同样会撞上：agy 开起来 1 秒内就收起，会退到「接最近一次」。

## Linux 0.15.184 版本跟随对齐与发布（2026-12-11）

- [x] 严格遵循版本号跟随规则（不递增版本号、不新建 tag），基于 `v0.15.184`（`16676c92` / `02ebf04b`，覆盖 `feat/host-card` Host 独立卡片样式、左侧竖条状态色、头像合并状态点、标题带模型名、总览设备列置顶、设备菜单创建/唤醒/定位、卡片菜单设置与下岗，及手机首页顶置 Host 卡片）构建并将 Linux / Omarchy `x86_64` 双格式包及 `SHA256SUMS` 直接挂载至已发布的 [v0.15.184](https://github.com/wizlijun/rapp/releases/tag/v0.15.184) GitHub Release（保留原有 macOS arm64 + Intel x86_64 `.pkg`/`.zip`、Android `.apk`、`latest.json` 共 9 项资产及 `Latest` 标记）。
- [x] 通过 26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code`（0 警告）、`scripts/test-linux-launcher.py`、`scripts/test-linux-build.py`、`flutter analyze --no-fatal-infos`（0 警告）及全部 11 个受影响 Flutter 测试套件（`+125` 零失败）；`v0.15.184`（源码 `ec988128`）双格式包逐字节对比（87 文件含 15 份许可文件 + 5 个终端字体 + 24 个阅读器资产 / 15 个 ELF `ldd` 全过）、`BUILD-INFO.json`（Flutter 3.50.0）、systemd `rapp-term` 驻留及隔离网络命名空间测试全部通过，远端 SHA256 摘要校验一致，仓库下载快照已同步（`website/releases.json` 含 `v0.15.184` 全部 9 项资产、`website/README.md`）。详见 `docs/superpowers/plans/2026-12-11-linux-015184-parity.md`。

## Host 目录改英文名：rename 和旧名提醒（feat/host-rename，2026-12-11，英文名规格 §5 验收）

自动测试已覆盖第 2–7 条（`rust/patrol/src/rename.rs`、`rust/cli/tests/host_rename.rs`）。下面是在真目录上看的。**不要在 `~/rapp/agent/250068177` 上直接跑 `--yes`**：它已经手工迁过，要试就复制一份。

- [ ] 1. 在临时目录造一份旧式 Host 目录（8 个中文名说明文件、`派活/`、`实验/`，`rapp-host.json` 写明中文名），`cp -R` 一份当副本，`rapp host rename --dir <副本>`：清单里有 §2 的各项、每个文件改几处、`lab/` 里认不出的中文名；`diff -r` 原件和副本一个字节不差。
- [ ] 2. 同一份 `--yes`：`rapp host patrol --dir <副本> --dry-run` 照跑；`CLAUDE.md` 里没有 `等你定.md`；`.rapp-host/rename-backup-*` 里是原样。
- [ ] 3. 副本上开组件巡检（或手动 `rapp host patrol`）：下一轮叫醒里有「Host 目录的文件换成了英文名」，没有「规则文件被改了」；再手动建 `等你定.md`，下一轮有「又出现了 等你定.md」。
- [ ] 4. 这台 Mac 的真目录（已手工迁）：发版后第一轮巡检不提醒改名；`rapp host rename` 只列出 `lab/` 里认不出的中文名，说「没有要改的」。
- [ ] 5. 发版后在真目录跑 `rapp host install --harness claude`：技能里有「不运行 `rapp host rename`」和三条新的叫醒原因。
- [ ] 6. Windows 门禁（`scripts/check-windows.ps1`）过：rename 的测试在 Windows 上照样过（路径、改名重试）。

## Host 的 AI 工具：一张表 + 「其他…」（feat/host-ai-tools，2026-12-11）

工具表在 `rust/patrol/src/tools.rs`（claude / codex / opencode / agy）；规格 host-settings §3.3、host-cli §9、exec-permission §4.10。真机验收：

- [ ] 设置页「岗位 › AI 工具」：只列这台设备装了的（顺序 Claude Code、Codex、OpenCode、Antigravity），最后一项「其他…」；旧版服务的设备上照样能打开（按程序名显示）
- [ ] 换成 OpenCode 写入：启动命令变 `opencode`，Host 目录的 `AGENTS.md` 多一节技能，Host 终端重开后能按「巡检：…」处理
- [ ] 换成 Antigravity 写入：Host 目录出现 `.agents/skills/rapp-host-{patrol,dispatch}/SKILL.md`，agy 里 `/skills` 看得到这两个技能
- [ ] **这台 Mac 的 `~/.gemini/antigravity-cli/settings.json` 现在是 `toolPermission: always-proceed`**：换成 agy 时 Host 不会起来，提示一次「…toolPermission 是 always-proceed，改掉后再开」（预期行为）；改成 `proceed-in-sandbox` 后能起来
- [ ] 「其他…」填 `gemini`（或别的装了的 CLI）：小字「技能写进 AGENTS.md，这个工具要能读它」，写入后 `AGENTS.md` 有那一节，组件状态写「不认识 gemini 的权限配置，没有检查」；填 `a;b` 提示只能用字母数字
- [ ] 上岗：一个工具都没找到时写「这台设备上没找到能用的 AI 工具，可以选「其他…」自己填」，选「其他…」填了才能下一步
- [ ] `rapp host install --harness agy|opencode|gemini --dir …`：各写到对的位置；`--harness 'x;y'` 报程序名不合法
- [ ] 命令闸：经 `rapp term` 跑 `agy --dangerously-skip-permissions` 或改 `~/.gemini/antigravity-cli/settings.json` 算永远要问
- [ ] agy 的 `--settings <文件>` 是和 `~/.gemini/antigravity-cli/settings.json` 合并还是整份替换（没查证；现在按合并处理：会话文件没写 toolPermission 就看用户的）。整份替换的话，用户的是 always-proceed、会话文件没写时会误拦
- [ ] 已经上岗的 Host（`rapp-host.json` 写了 watch）换成 agy：watch 里多了 `.agents/skills`，Host 改自己的技能巡检会提醒；codex → agy 后 `AGENTS.md` 里技能那一节没了，用户自己写的内容还在
- [ ] 旧版服务的设备：设置页和上岗都没有「其他…」，换 Claude Code / Codex 照常

## 卡片统一菜单（feat/card-menu，2026-12-11，规格 §9 验收）

电脑、iPad、手机各过一遍；未经实机验证。

- [ ] 1. 每种卡片（§4 表里的 8 种）：单击进会话；长按、「⋯」、右键打开同一个菜单（右键的不带预览）；第一项是表里的默认项。
- [ ] 2. 卡片上看不到「#」；每张卡第二行最右边有一个「⋯」；标题行的宽度和没有「⋯」时一样（量标题文字可用的宽度）；「⋯」的点击区是 44×44。
- [ ] 3. 菜单顶上的预览不会滚，标题最多 2 行、第二行最多 2 行、备注 1 行；「详情…」打开完整详情。
- [ ] 4. 默认项不加粗、不带「长按」字样。
- [ ] 5. 「下岗…」「删除…」「断开」在菜单最后一组、红字；下岗、删除先问一句。
- [ ] 6. 项目段：「所有项目 / 选中的项目」二选一；选「所有项目」时项目列表收起、原来的勾记着，改回后勾还在；点选、勾选时菜单不关。
- [ ] 7. 「新项目…」弹小对话框，建好后新项目已勾上，菜单还在。
- [ ] 8. 项目多于 6 个时，项目段收成一行「显示在 ▸」带当前状态；6 个以内直接展开。
- [ ] 9. 选了「所有项目」的卡，切到每个项目、自由区、全部都看得到；新建一个项目也看得到；它的设备栏跟着出现在每个项目里。
- [ ] 10. Host 卡：长按出菜单、第一项「设置…」；点头像进 Host 终端；菜单里没有项目段；设备栏在哪个项目出现，它就在那里排第一。
- [ ] 11. 旧版 app 打开同一份数据不报错；旧版保存一次后，「所有项目」的卡回到原来勾的项目。
- [ ] 12. 读屏：读屏的长按打开菜单；有一个「菜单」动作。
- [ ] 13. 手机首页顶上的 Host 卡：长按、「⋯」出菜单，单击进 Host 终端。
- [ ] 14. 设备栏标题：「⋯」、长按、右键出同一个菜单，第一项是 Host 那一项；本机菜单里有「改名…」，点名字不再改名；菜单里有「折叠」。
- [ ] 15. 折起的竖条：单击展开；长按、右键出同一个菜单（不只是项目）。
- [ ] 16. 设备选「所有项目」后，这一栏在每个项目和自由区都留着；改回「选中的项目」回到原来的勾。
- [ ] 发版说明兼容那一句要写：旧版 app 保存一次后，「所有项目」的卡回到原来勾的项目（规格 §5.1）。

## Host 和小弟分开（feat/host-xiaodi，2026-12-11，规格 §实机检查）

- [ ] 1. Host 派一个小弟，小弟做完：东家手机上不出「做完了」；Host 被叫醒去收。
- [ ] 2. 小弟停在一个要回答的问题上：东家不收到；Host 被叫醒；Host 答不了时，ASK.md 多一条，东家手机收到待定。
- [ ] 3. 小弟要运行没放开的命令：东家照样收到确认卡片，「Host 说」是 Host 写的。
- [ ] 4. 关掉 Host 组件后，小弟做完、出错：东家照旧收到。
- [ ] 5. 终端列表里照旧看得到小弟，标着「Host 开的」。
- [ ] 组件开着、巡检关着（rapp-host.json 的 patrol 为 false）：Host 卡片不再排第一、没有头像；小弟做完、出错照旧报给东家。巡检打开后一轮内 Host 卡片回来。
- [ ] 发版后把 `integrations/host/` 里的两份 skill 重新复制到 Host 目录。

## Host 灵魂矩阵（feat/host-soul，2026-12-11）

规格 `2026-12-10-rapp-host-soul-matrix-design.md`（§11 验收）；计划 `docs/superpowers/plans/2026-12-11-rapp-host-soul-matrix.md`。只跑过单元测试和 widget 测试，没上真机。

- [ ] iPad 横屏：「灵魂矩阵」tab 12 条一屏放下不滚动（行高会在 40–48 之间自己缩，看拖起来顺不顺手）；竖屏 4 个 tab、同样不滚；手机能滚、轨道够长
- [ ] 拉「话少」从 2 到 4，写入：SOUL.md 只有那一行变了（`git diff --no-index` 或备份比一下），「补充」和区块外字节不变；`.rapp-host/soul.jsonl` 多一行；Host 下一轮被叫醒（「Host 的规则文件被改了：SOUL.md」），说读到了新规矩
- [ ] 手写的旧文件（只有 `脾气.md`、没有区块）：12 条都「未设」、拨块在中间变淡；写入一条后，旧正文全在「## 补充」下面，一个字不少，文件名还是 `脾气.md`
- [ ] 两台设备先后改灵魂矩阵：后写的提示「已被别处改过…」，滑块换成最新的，自己的改动还在
- [ ] 同时改巡检和灵魂矩阵：一次写入两份都成；「改了 N 处」里每条滑块算一处
- [ ] 点住滑块浮出整句；Mac 上鼠标停在滑块上也会浮出（Tooltip 的默认行为，看是否碍事）
- [ ] 档案页：改过灵魂的那天有一行「灵魂改了：话少 2→4」；「上次改灵魂前后」有前后对比，不满 7 天写「后 7 天还差 N 天」；`rapp host profile` 多一行「灵魂上次改：…」
- [ ] 新数「新开待定」只认 ASK 文件里 `- [ ] 日期 问题` 开头带日期的条目；看 Host 实际写的是不是这个格式，不是的话这个数一直是 0
- [ ] 上岗出来的新 Host：SOUL.md 带区块，12 条都在第 3 档
- [ ] 旧版服务的设备：灵魂矩阵 tab 能打开，滑块灰着，写「这台设备的 rApp 版本太旧，升级后才能在这里改」
- [ ] 这台 Mac 的 `脾气.md` 迁移（规格 §6）：装上含灵魂矩阵的版本以后，按 §6 的表在 Host 目录上做一次，**先给东家过目再写**（没做）

## Host 审查小问题一起修（fix/host-minors，2026-12-11）

改了命令闸、Host 启动检查、install、rename、host_set 超时和设置页写入。只跑过单元测试和 widget 测试，没上真机。

- [ ] 命令闸：东家放开过 agy 这一类后，经 `rapp term` 发 `cd sub && agy --settings x.json`（x.json 是 strict）：出确认卡片，算「改安全设置本身」；`agy --settings /绝对路径/x.json` 照常放行
- [ ] Host 启动命令写 `agy --settings ~/agy.json`：检查读的是 `<Host 目录>/~/agy.json`（不在就报「读不了」不启动），不是家目录下的
- [ ] 换工具 claude → agy：`.claude/skills/rapp-host-*` 原样的被删；改过一个字的留着；`.rapp-host/skills.json` 记下 `.agents/skills` 两份的标记；老目录（没有 skills.json、技能是旧版本原样）也能删掉
- [ ] 写了 `watch` 的 Host 换成 agy：`watch` 补上 `.agents/skills`；那里原来就有的技能不叫醒 Host；不刷新页面再改「盯着的文件」写入，`.agents/skills` 还在
- [ ] 在慢盘或很大的 Host 目录上写入设置：超过 5 秒时页面不说「没写成」；写进去了就当写好，还没看到就说「可能还在写」
- [ ] Linux（分大小写的文件系统）上：`派活/A-task.md` 和 `派活/a-任务单.md` 同时在，`rapp host rename` 预览不算冲突，`--yes` 后 crew/ 里两份都在；macOS 上照旧算冲突
- [ ] rename 跑的时候 Host 新建了 `等你定.md` 又让 rename 失败（不好造，有单元测试 `both_copies_left_are_named`）：输出列出两份各在哪、怎么合
- [ ] 发版后把 `integrations/host/` 的技能用 `rapp host install` 重装一次，生成 `.rapp-host/skills.json`

### 第 14 条：Host 不碰 rApp 数据目录（同一分支）

- [ ] 发版后在真 Host 目录跑一次 `rapp host install --harness claude`：`.claude/settings.json` 补上 denyRead/denyWrite/allowRead(ipc.token)/allowUnixSockets(ipc.sock) 和 Read/Edit 的 deny，原来的配置一项不少（/Users/bruce/rapp/agent 下那份由协调方处理，别的机器同样要跑）
- [ ] 开着沙箱的 Host 里：`rapp term ls`、`rapp host status`、`rapp res add` 照常；`cat <数据目录>/local/trust.json` 被沙箱拒；Read 工具读 `local/` 被拒；Write/Edit 写 `local/` 被拒
- [ ] 沙箱只开在用户级 `~/.claude/settings.json`（不在 Host 目录）时，Host 目录里补的 allowUnixSockets 算不算：`rapp term ls` 能不能用（实测过只用 `--settings` 开沙箱时不行）
- [ ] OpenCode 当 Host：`opencode.json` 里多两条 deny；它的读写工具碰 `local/` 被拒（shell 挡不住，规格写明）
- [ ] Windows：Claude Code 的规则路径写成 `//c/Users/…/rapp/local/**`，看 Read 工具确实被拒
- [ ] Linux：Claude Code 沙箱里 `allowUnixSockets` 按路径放行 `ipc.sock` 是否生效（据说 Linux 版是整类挡）；不生效时 `rapp` 会改走 TCP，去读被挡住的 `ports.json`，退回默认端口 22029——看 Host 的 `rapp term ls` 还能不能用
- [ ] 带注释、尾逗号的 `opencode.json` 换成 OpenCode：规则补进去、注释还在；`opencode debug agents` 里有两条 deny，读 `local/audit/` 下的文件真的被拒
- [ ] Host 目录的 `.claude/settings.json` 写坏了时换成 Claude Code：设置页写入成功，提示里说读不懂、要自己加哪几条；技能装好、巡检不报「被改了」

## Host 定时任务（feat/host-cron，2026-12-11，cron 规格 §12 验收）

未经实机验证。命令在 Host 终端里跑（`RAPP_TERM` 有值）。

- [ ] 1. 已经开着定时送话的 Host 升级后：`cron.json` 里多了 id 为 `say` 的任务（`every <N>m`、送话、你加的），送话间隔和以前一样；`rapp-host.json`、组件设置里的 `say` 原样没动。
- [ ] 2. 设置页「巡检」tab：「定时任务 SCHEDULE」一行一条（时刻人话、做什么、谁加的、上次结果、开关）；点一行改、「＋ 加一条」新加；改完「改了 N 处」，「写入」后列表换成服务回来的。横竖屏都不出滚动条（任务多时竖屏可滚，记下几条开始滚）。
- [ ] 3. 两台设备同时开同一个 Host 的设置页，先后写入：后写的提示「已被别处改过…」，列表换成最新的、自己的改动还在，再点一次写入成功。
- [ ] 4. Host 跑 `rapp host cron add --name 提醒 --at 2m --message "到点了"`：东家手机收到「Host 加了定时任务…」；2 分钟后（Host 空着时）输入框里收到「到点了」并回车；送完任务自动删掉。Host 正在回复时，等它停下来再送。
- [ ] 5. Host 加命令任务 `rapp host cron add --name t --every 1m --command "date" --env A=1`：电脑「需要你」和手机首页各一条「Host 加了一条定时命令「t」（每 1 分钟），等你看过再批准」，带「不要」「去看看」，行里看不到命令；「去看看」进 Host 设置，那一条下面写全命令和「环境变量 A=1」，再点「批准」；没批准前 `rapp host cron runs t` 是空的。
- [ ] 6. 本机电脑上在设置页点「批准」：`<数据目录>/local/host-cron/t` 里是一串 64 位十六进制；半分钟内开始跑，`rapp host cron runs t` 有 ok 行，`log/cron-edits.jsonl` 有一行 approve。手机上点「批准」（经 hub）：同样生效。电脑上批准别的设备的任务：提示去手机或那台电脑。东家在设置页新加的命令任务也要点「批准」。
- [ ] 7. Host 在终端里跑 `rapp host cron edit t --command "date; exit 3"`：任务回到待批准、停跑；批准后每次出错，Host 被叫醒「巡检：定时任务 t 出错了（退出码 3）…」，一小时最多一次；下次运行时间按 30s/1m/5m/15m/60m 退避。
- [ ] 8. 点「不要」：任务停掉；Host 再 `rapp host cron enable t` 被拒，`rm` 后用同一个 id 重加也被拒。
- [ ] 9. Host 手改 `cron.json` 把 `approval` 写成 `ok`：不跑，下一次看就被改回 pending。Host 经本机接口发 `host_cron approve`（带不带 `device`）：被拒「approve in the app」；经本机接口发 `host_cron put` 加命令任务：任务是待批准，不跑。东家停掉一条已批准的、Host 手改 `enabled: true`：不跑。东家删掉一条已批准的、Host 用同一 id 同一命令重加：要再批准。
- [ ] 10. 超时：`--command "sleep 100" --timeout-seconds 5` 5 秒后停掉、记 error「超过 5 秒，已停掉」；`sleep 100 & sleep 100` 两个子进程都没了（`ps`）。
- [ ] 11. 关机过夜：每天 09:00 的任务早上 10 点开机后补跑一次；昨天错过的不补。设置 `skipMissed: true` 后都不补。
- [ ] 12. `--active-hours-start 09:00 --active-hours-end 18:00` 的 `--every 30m` 任务：时段外记 skipped，不送。
- [ ] 13. 旧版服务的设备：新 app 的设置页「定时任务」灰着显示原来那条定时送话，写「…升级后才能加定时任务」。旧版 app 连新服务：设置页照旧显示定时送话；在旧版里改 `say`，新服务的 `say` 任务跟着变，清空 `say` 任务停掉。
- [ ] 14. 手机（经 hub）打开 Host 设置：列表、加一条、写入、批准、不要都能用。
- [ ] 15. Windows：命令任务记一次出错「这台设备上还不能跑命令任务」，送话任务照常。

这次没做：
- [ ] 设置页里看一条任务的运行记录（现在只有 `rapp host cron runs`）。
- [ ] 电脑上批准别的设备的命令任务（现在要到手机上或那台电脑上点，D3）。
- [ ] `tz` 认 IANA 时区名（现在只认本机、UTC、固定时差，D5）。
- [ ] 16. 一条要跑 3 分钟的 `--every 1m` 命令任务：同一时间只有一份在跑（`ps`）；改一次组件设置（组件重启）：正在跑的命令被停掉，记一次出错「Host 组件关了，已停掉」，不叫醒 Host；关掉 Host 组件后什么都不跑。
- [ ] 17. 送话排在队里时（Host 正忙）改一次组件设置：组件起来后那一句照样送出去，不多送一句。
- [ ] 18. 组件设置里的 `say` 文字带控制字符（旧版 app 写进去的）：组件状态写「原来的定时送话没能变成定时任务…」。
- [ ] 19. Windows 上跑命令任务（单独做，过 Windows 门禁）。
- [ ] 20. Host 手写 cron.json 一条 id 为 `../trust.json` 的任务，再经本机接口发 `host_cron reject`：被拒，`local/trust.json` 还在；组件状态写「cron.json 里有 1 条任务写得不对…」。
- [ ] 21. 设置页改一条待批准命令的文字、不写入：那一行没有「批准」，写「改过了，先写入再批准」；「还原」后「批准」回来。
- [ ] 22. 一次性命令任务跑着时重启 rApp 服务：起来后这条记一次出错「没跑完：rApp 服务中途重启了」并删掉。

## 卡片分组（feat/card-groups，2026-12-11，规格 2026-12-11-rapp-card-groups-design.md）

- [ ] 远程设备栏：Host 卡下面缩进是 Host 开的终端，「终端」卡下面是人开的终端，桌面卡下面是其他 app
- [ ] crew 再开的终端再缩一级；Host 开的不再显示「由 … 开的」
- [ ] 每组各自「还有 N 个」，在组尾、缩进；一栏露出的卡比以前多，看是否太长
- [ ] 本机栏：本机 Host 开的终端在 Host 卡下面，不在本机终端列表里重复
- [ ] 项目范围外的 crew 仍跟着 Host 卡，不进「其他 N」
- [ ] 顶上计数筛选时照原来平排，只有一个「还有 N 个」
- [ ] 手机首页：crew 紧跟 Host 卡、缩进；只有 crew 在干活时不出「我的设备」，「N 个在干活」点了滚到 crew
- [ ] 已知：Host 换了终端（下岗再上岗、唤醒）后，旧 Host 终端开的 crew 掉进终端组；「由…开的」窄卡上最多两行

## Host 要重新登录（feat/host-relogin，2026-12-11，规格 2026-12-07-rapp-host-component-design.md「AI 工具要重新登录」）

在测试机上做，不动自己主力机的登录。
- [ ] 1. Claude Code 的 Host：测试机上 `claude auth logout`（或等 token 过期），让组件送一句巡检。约 1 分钟内：组件状态「Host 用的 Claude Code 要重新登录」，fix「运行 claude auth login，或者在 Host 的终端里输入 /login」；手机上收到一条 ask，写着设备名和命令，只有一条。
- [ ] 2. 在 Host 终端里 `/login` 登录：约 1 分钟内手机上那条消失，组件状态回到正常。再测一次，改在另一个终端里 `claude auth login`：组件每 2 分钟跑一次 `claude auth status`（在 HOME 里），说登录了就送一句「巡检」试，Host 回话后约 1 分钟内消失，然后排队的唤醒、定时任务照送。没登录期间 Host 终端里没有任何组件打的字。
- [ ] 3. 同样测 Codex（`codex logout` → `codex login`）、Antigravity（`agy logout` → `agy login`）、OpenCode（`opencode auth logout` → `opencode auth login`）的 Host，核对屏幕上的原文在不在表里；对不上就把真实原文补进 `host/login.rs` 和规格。
- [ ] 4. 误报：Host 用 `rapp term read` 读了一个要登录的小弟屏幕、接着写了自己的话再停下：不报 Host 要登录。Host 跑一次 `gh auth status`（没登录 gh）后停下：不报。
- [ ] 4b. Host 没登录期间东家在手机上答复一条 ASK.md、赶上一次定时任务：都不送进 Host；登录好后照样送到（唤醒原因、定时任务的话都在）。
- [ ] 4d. token 在别处被吊销（状态命令仍说登录了）：Host 只收到「巡检」并再报错，排队的唤醒原因、定时任务的话都还在（`rapp host status`、`rapp host cron runs`），登录好后照送。
- [ ] 4c. Host 没登录、手机上有那条 ask 时：重启 rApp 服务后再登录，那条照样撤掉；把 Host 下岗，那条撤掉。
- [ ] 5. 小弟要登录（小弟终端里 `claude auth logout` 后派活）：Host 写进 ASK.md、手机上收到 `decide-<序号>` 的 ask，写清哪台电脑、哪个工具、命令；Host 没有自己去登录、没有换工具。
- [ ] 6. Host 还没登录时改一次 Host 组件的设置、重启一次 rApp 服务：手机上都不多出第二条（发过的记在 `local/host-relogin.json`）。
- [ ] 7. Windows：Claude Code 的 Host 同样能认出来（屏幕原文一样）；npm 装的 `claude.cmd` 不读屏（已知）。
- [ ] 7b. Host 没登录时重启 Host（或让组件重开它的终端）：Claude Code 一上来停在哪一屏（预期：主界面、输入框下面「Not logged in · run /login」）；Codex 停在「Choose how you want to use Codex」登录页面——组件报「停在登录页面」，并且不往里送任何字（看终端里没有多出「巡检」、没有开浏览器）。
- [ ] 7c. Host 在 Claude Code 的 /login 选择页面上：同上，报「停在登录页面」，不送字。
- [ ] 8. 核对各工具报错的行首：Claude Code 在 `⎿` 下面、Codex 以 `■` 开头；OpenCode、agy 的报错行长什么样，对不上就改 `host/login.rs` 的 marks 和规格表。

## Host 设置马上生效（feat/host-apply-now，2026-12-11，规格 2026-12-11-rapp-host-apply-now-design.md）

服务、hub、协议这一半已做（`host_act`，裁定在规格 §6.1）；app 那一半也做了（设置页横幅、页脚「立即上岗 / 重新上岗…」、设备菜单、Host 卡片菜单）。真机验收（规格 §7，加 app 的 8–12）：

- [ ] 1. 把巡检频率从 240 改成 5、写入：马上跑一轮（「上一轮巡检 0 分钟前」），5 分钟后再跑一轮。
- [ ] 2. 改「它叫你」写入：Host 终端里收到一句改了什么、去读哪个文件；页上「已生效 · 已告诉 Host 重读」。
- [ ] 3. 把 Host 目录改成不存在的路径写入：页上出「没生效：…」和「重试」「退回上次」；点退回，目录改回来，Host 回到在岗。
- [ ] 4. Host 下岗后点「立即上岗」：30 秒内终端出来，跳到 Host 卡片。
- [ ] 5. Host 在干活时点「重新上岗」：问句提到会打断；确认后终端关掉再开，接着原来的对话（能看到刚才的上下文）。
- [ ] 6. 这一版之前开的 Host（没钉过编号）点「重新上岗」：开了新对话，页上说「没能接上原来的对话，开了新的」；再点一次就能接上。
- [ ] 7. Windows：同样走一遍 1–5（过 Windows 门禁）。启动命令写完整路径（`C:\…\claude.cmd` / `claude.exe`）时也要钉上编号，第 5 条接得上原对话。
- [ ] 7b. 手机上「重新上岗」「带巡检频率的写入」：不报「没生效」也不断开别的会话（经 hub 等 60 秒、不重发）。改「它叫你」时 Host 正在干活，再改组件设置（比如定时送话）：Host 空下来后收到的那句仍然提到「它叫你」。
- [ ] 8. 设备菜单：Host 在岗时有「重新上岗…」；开着但终端没出来（「正在起来」「没起来」）时有「立即上岗」；下岗后还是「唤醒 X」（同样跳到卡片）。设置页页脚的「立即上岗」只在页上说「X上岗了」，不跳走。
- [ ] 9. Host 卡片菜单（桌面全景、手机首页、Mac 本机列）：「重新上岗…」在「下岗…」上面（Host 没在岗时换成「立即上岗」）；在 Mac 上重新上岗的那大半分钟里按 ⌘T 开终端不用等；故意让它失败（比如先把 Host 目录挪走）时弹「没生效：…」，点「重试」再做一次。
- [ ] 10. 手机（iPhone、安卓手机）：Host 卡片菜单有「重新上岗…」；「设置…」进去页脚有「重新上岗…」/「立即上岗」，窄屏不挤、不溢出；横幅的两个按钮点得到。
- [ ] 11. 设置页：横幅点「退回上次」后消失，页上说「退回了上次的设置，已生效」；横幅在时切页签还在，关掉页面再开就没了；之后一次写入成功横幅也没了。
- [ ] 12. 旧版设备（没有 `host_act`）：写入后说「写好了，这台设备的 rApp 版本旧，要等下一轮巡检才用上」，不出横幅；「重新上岗…」说版本太旧。

## 分享外链（feat/share-link，2026-12-11）

规格 `2026-12-11-rapp-share-link-design.md`；计划 `docs/superpowers/plans/2026-12-11-rapp-share-link.md`。全程用假 Worker 测过，没有任何测试连过真的 NoteMD Worker，下面都要上真机、连真 Worker。

- [ ] Mac：「中心服务」那一行填 NoteMD Worker 的地址和密钥 → 打开一个带图片的会话 Markdown → 分享外链 → 链接在浏览器里能打开，图片显示，深色模式跟着系统
- [ ] 同一份文档改过再分享：链接不变，内容是新的
- [ ] 选「永久」连真 Worker：第二天页面和图片仍能打开（KV 和 R2 的 100 年有效期生效）
- [ ] iPhone Duo 和安卓平板：文档页 → 分享外链 → 提示里的「分享」能拉起系统分享面板
- [ ] 资源页里的 jpg、mp4、PDF 各分享一次（PDF 应提示「这种文件还不能生成链接」）
- [ ] 对方设备是旧版本：提示「对方的 rApp 要升级才能生成外链」
- [ ] 终端里 `rapp res link <文件>`：有中心服务文档时出链接；没填时提示「先在 rApp 的中心服务设置里填分享外链」
- [ ] Windows 机器：跑 `scripts/check-windows.ps1`（走 curl.exe 的路径）
- 门禁（本分支，Mac）：cargo test、clippy -D warnings、flutter analyze、flutter test 通过；`the_host_is_marked_while_the_component_is_on` 在合并 main 后通过（是 main 上修好的）；Windows 只在 Mac 上用 clippy 对 x86_64-pc-windows-msvc 做过类型检查，没在 Windows 机器上跑过门禁

## 偶发测试修复（fix/flaky-rust-tests）真机验收

只有一处改了产品代码：rapp-term 看前台程序时，刚 fork、还没 exec 完的子进程（名字还是 rapp-term）不算数（`term/src/pty/fg.rs` 的 `Fg::update_with`）。

- [ ] 1. Mac 上反复新开文本终端（⌘T 或 `rapp term open`，开 10 次以上）：窗口标题一开始就是「~ · zsh」这类，不会先闪一下「rapp-term」。
- [ ] 2. 开着历史记录的终端：`hist/<key>.jsonl` 里没有 `"t":"prog"` 且程序名是 `rapp-term` 的行。
- [ ] 3. 在终端里再跑一层 `rapp-term run -- zsh`：外层窗口标题照常显示里面那个程序的名字（进程组里别的进程叫 rapp-term 照常认）。再试 `exec rapp-term run -- zsh`：外层标题变成 rapp-term，里面跑 claude 时外层不再当成 shell 在前台（发进来的字不按 shell 命令处理）。

## Linux 0.15.192 版本跟随对齐与功能缺口补全发布（合并覆盖 0.15.185–0.15.192，2026-12-12）

- 严格跟随上游 macOS 已发布版本 `v0.15.192`（GitHub Release ID `478497567`，未抢先抬版本号、未新建 tag），并完成 macOS→Linux/Omarchy 功能缺口清查与 6 项可落地功能补全（清单：`docs/superpowers/plans/2026-12-11-linux-macos-parity-gaps.md`，发布计划：`docs/superpowers/plans/2026-12-11-linux-015192-parity.md`）。
- 补全的 6 项 Linux / Omarchy 功能：
  - [x] `res_preview`：Linux `ffmpeg`/`ffprobe` 图片缩放与 720p H.264/AAC MP4 压缩预览（无依赖时优雅退回 `None`）。
  - [x] `open-file` / `res_open`：Linux `rapp-host open-file` 默认桌面应用打开远端大文件（`gio`/`xdg-open`、屏蔽 runner/终端、解析窗口句柄或 `desktop-app:`、不回显路径）。
  - [x] 本地终端 `front()`：`rapp-term` 在 Linux 上通过 `/proc` 追溯祖先窗口并调用 Hyprland `hyprctl` / X11 `xdotool` 聚焦，开放全景本机终端与 AI 用量卡片点击前置。
  - [x] `list-installed` 与 `desktop-app:` 拉起：扫描 XDG `.desktop`（过滤 `Hidden`/`NoDisplay`/`Terminal`/自身），`rapp-host serve` 支持从 `desktop-app:<id>` 激活或拉起后再进入串流，图形会话 Linux 主机开放 `capabilities.installed`。
  - [x] 语音输入切换检测：`voiceSwitchable` 开放 `TargetPlatform.linux`，检测 XDG `.desktop` 与 `superwhisper`/`voxtype`/`nerd-dictation`/`hyprvoice`。
  - [x] GTK `FileDrops`：`gui/linux/runner/rapp_desktop.cc` 注册 `rapp/attach`（`drag`/`drag_end`/`drop` 含坐标），未命中终端时优雅回退到 `rapp/linux` `drop_files`。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 单测/集成测试全过（`rapp-host-linux` 58/58、`rapp-service` `host::` 121/121 + `res::preview::` 20/20 + `workers::` 14/14、`rapp-term` `pty::launch::` 29/29、`rapp-testkit` `res_open` 2/2 + `components` 11/11）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、6 个核心测试集 +316/316 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`87` 文件、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.192`（Release ID `478497567`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.192-omarchy-x86_64.tar.gz`（40,607,433 bytes，`c425d22ebfcb4b122241eb2821361bc8ef86ff98e8e01f741fef4722ed40f3bb`）
  - `rapp-omarchy-0.15.192-1-x86_64.pkg.tar.zst`（38,293,044 bytes，`d82eee092aeb9c5a6ded4bd6cbee2123fdebe813a351f0efd97356b1419006b6`）
  - `rapp-0.15.192-omarchy-x86_64-SHA256SUMS`（211 bytes，`24fe96f01d86ef46c5020cdada1886ba79e05249d863a8608e84ca1d916e97c2`）

## Linux 0.15.193 版本跟随对齐发布（2026-12-12）

- 严格跟随上游 macOS 已发布版本 `v0.15.193`（GitHub Release ID `478686465`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-12-linux-015193-parity.md`），本版额外包含 GUI 侧 `listsInstalled` 对 Linux/Omarchy 远端主机的放行（`de3c1a0d`）与上游已合并的 Windows 对齐提交。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-host-linux` 58/58、`rapp-service` `workers::` 14/14 + `res::preview::` 20/20、`rapp-term` `pty::launch::` 29/29）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、+231/231 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`87` 文件、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.193`（Release ID `478686465`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.193-omarchy-x86_64.tar.gz`（40,611,693 bytes，`92b5fd5006b3436a16fdd87eb7270472e7b08a769e1f18cb6a37dfa35d2da962`）
  - `rapp-omarchy-0.15.193-1-x86_64.pkg.tar.zst`（38,287,773 bytes，`fc65e03f9e6c14e31578818742fa996912e57035a38acf3e4e6275d4a19ff733`）
  - `rapp-0.15.193-omarchy-x86_64-SHA256SUMS`（211 bytes，`4f69a8b906a71bd2a3e2573d7b1005ec3a02ab11ea82d78556b1c452feece571`）

## Linux 0.15.194 版本跟随对齐发布（2026-12-12）

- 严格跟随上游 macOS 已发布版本 `v0.15.194`（GitHub Release ID `479019872`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-12-linux-015194-parity.md`），涵盖总览设备列宽自适应（`fix/overview-col-width`）、`fix/host-linux-mac-clippy`、`fix/installed-caps-tests`、`fix/mem-warn` 与 Windows `FileDrops`/启动器对齐合并。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-host-linux` 58/58、`rapp-service` `load::rules::` + `workers::` 14/14 + `res::preview::` 20/20、`rapp-term` `pty::launch::` 29/29）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、+614/614 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`87` 文件、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.194`（Release ID `479019872`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.194-omarchy-x86_64.tar.gz`（40,615,276 bytes，`866eeab451c0f068182a782fe8432af9d19bda6ca5e527bcd5a048256f1874f8`）
  - `rapp-omarchy-0.15.194-1-x86_64.pkg.tar.zst`（38,291,174 bytes，`c22585ff39c2f714f28fd5417a19191cfd194704441f3c8d6a1fa941a551b96f`）
  - `rapp-0.15.194-omarchy-x86_64-SHA256SUMS`（211 bytes，`0f85cb03aca554aa36b958497207aa386a1d9c13b6a375be96caa108fd06845a`）

## Linux 0.15.195 版本跟随对齐发布（2026-12-12）

- 严格跟随上游 macOS 已发布版本 `v0.15.195`（GitHub Release ID `479048933`，四端 12 资产齐发，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-12-linux-015195-parity.md`）。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-host-linux` 58/58、`rapp-service` `workers::` 14/14 + `res::preview::` 20/20、`rapp-term` `pty::launch::` 29/29）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`87` 文件、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.195`（Release ID `479048933`，共 12 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.195-omarchy-x86_64.tar.gz`（40,607,862 bytes，`66947d04c0ed446ed0562ba393f44e213c09746463064dcfad7c5604d0ed18a2`）
  - `rapp-omarchy-0.15.195-1-x86_64.pkg.tar.zst`（38,280,679 bytes，`ddd23288c4e368a5d41128c5d2bced517b72c9e98f89b71f074a3426401de085`）
  - `rapp-0.15.195-omarchy-x86_64-SHA256SUMS`（211 bytes，`4e8e6e630a4e01dbffef9cd66648e7c956967df8b2cba1484960b1b06b298103`）

## 剪贴板重做（SF-261212-04，Opus 重做，fix/opus-clip，2026-12-12，未发版）

做法：rApp 只为人的复制、粘贴改剪贴板。远程窗口在用（在台上、rApp 在前台）时远程的复制写进本机；在远程按粘贴键时，本机的复制更晚就先用 `clipSet` 把文字写进远程、等回执再发原来的粘贴键（旧被控端没有 `clip_set` 能力时，⌘V 走 `paste`）。谁最后复制看本机剪贴板的变化号（Mac/iOS changeCount、Windows GetClipboardSequenceNumber、Linux/安卓内容指纹）。规则三份一样：`gui/lib/embed/clip_sync.dart`、`Sources/RappSession/ClipSync.swift`、`rust/client-core/src/clip_sync.rs`。

- [ ] 真机 Mac ↔ Mac：本机复制 → 远程 ⌘V 粘本机的；远程复制 → 本机粘贴；切走再回来本机剪贴板不变；分离窗口同样。
- [ ] 真机三条新情形：远程复制图片 → 切走 → 回来 ⌘V 粘图片；远程 1Password 复制密码 → 切走 → ⌘V 粘密码；远程复制图片 → 本机复制文字 → ⌘V 粘文字。
- [ ] 真机：本机 1Password 复制密码，远程 ⌘V：不粘，提示「本机复制的是密码，没有粘到远程」；本机复制截图，远程 ⌘V：不粘，提示只能粘文字。
- [ ] 真机：远程程序没人看时改剪贴板，切过去本机不变；装了剪贴板历史工具（Raycast / Paste）时只有真正复制才多一条。
- [ ] iPad 接键盘按 ⌘V：只在本机复制更晚时才弹「允许粘贴」，远程刚复制过的不弹。
- [ ] Windows 客户端：Ctrl+V、Shift+Insert 都带本机文字；KeePass / 1Password 复制的不带（看格式标记，从没在 Windows 上跑过）；变化号 FFI 从没执行过。
- [ ] 安卓：远程复制图片或密码时会读一次本机剪贴板（取指纹），看系统会不会弹「已读取剪贴板」。
- [ ] Linux（Flutter）：分离窗口没有焦点事件，按「3 秒内在它上面动过」算在用，实机看是否顺手。
- [ ] Linux 独立 GTK 客户端：只在交叉类型检查和 clippy 里过过，没在 X11 / Wayland 上跑过；它拿不到被控端能力，只用旧的 `paste`、只认 ⌘V。
- [ ] 文本终端：vim / tmux 用 OSC 52 复制，在看这个终端时写进本机，不在看时丢掉。
- [ ] 多屏：副屏会话里 ⌘V，文字写到主屏会话的剪贴板，按键发给副屏。
- 没做：远程右键菜单里的「粘贴」带本机内容（SF-261212-06）；图片、文件、富文本只按纯文字送（待定 B）；没激活时远程有新复制的提示（待定 D）。

## rapp app 第 0 段试验（2026-12-12 做完）

结果见 `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`。第一期只提供实测可靠的部分，范围见规格 0.1。下一步是写第 1 段计划。探针在分支 `probe/app-p0`（`.worktrees/app-p0`）。

以后要加回某项时再补测，现在不用做：贴文字和文件（⌘V）、让 app 写本地文件、复制按钮和文字识别、`--new` 和切换对话、认 app 自己的确认框（T8）、另一个桌面。

## 语音输入断线不丢内容（SF-261212-07，Opus 重做 fix/voice-redo，2026-12-12）实机检查

Sonnet 版 dd9b511f 已 revert，这是重做。自动测试见 `gui/test/ui/voice_keep_test.dart`。
- [ ] 1. iPhone / 安卓：按住语音说话时关掉被控端网络，气泡不消失，接着说；松手后整句在输入框里，面板开着，没发出去。
- [ ] 2. 同上，不松手等重连成功：松手后整句发到远端。
- [ ] 3. Mac：按住右 ⌥ 说话时断网再重连，松开按键能结束并发出。（Mac 原生端改了 SessionPlugin.swift，这台机器上 `flutter build macos` 因缺 rime 预编译库没编成，只做了 `swiftc -parse`；发版打包时会真编一次。）
- [ ] 4. Mac：按住右 ⌥ 说话时 ⌘Tab 切走：话在输入框里，没发出去；按 Esc 才是真取消。
- [ ] 5. 说话中途切到另一台设备：顶部提示「刚才说的话放进了 X 的输入框」，切回来话在原来那台的输入框里。
- [ ] 6. 说话中途杀掉 App（iPhone 上滑掉），重开同一个会话：说到的话在输入框里，面板开着。
- [ ] 7. iPhone 按住说话时来电话或下拉通知中心：回来后话在输入框里。
- [ ] 8. 输入框有字时让被控端退出那个 app（远端关闭了 app）：画面保持冻结、面板和字都在，点「重连」。
- [ ] 9. Linux / Windows：快捷键按住时断线，话在输入框里，提示「录音停了，听到的话放进输入框了」。
- [ ] 10. 手机首页卡片「说一句」时断网：发不出去的话出现在那个终端的输入框里。
- 没做：断线期间 Mac / Linux / Windows 应用画面上用快捷键开始新的录音（画面断线时失焦，快捷键起不来；按「按住说话」按钮可以）。

## 应用锁（feat/app-lock，第一期，未合并）

规格 `docs/superpowers/specs/2026-12-12-rapp-app-lock-design.md`（第 10 节验收），计划 `docs/superpowers/plans/2026-12-13-rapp-app-lock-p1.md`。自动门禁已过（cargo test / clippy / flutter analyze / flutter test / build-android debug / swift test）。

实机检查：
- [ ] 1. Mac：锁着时在远端画面和原生输入框里打字，什么都到不了远端；点锁屏盖住的输入框位置，输入框不拿焦点。
- [ ] 2. Duo / iPhone / 安卓：多任务切换器里的预览是遮住的。
- [ ] 3. 面容 / 指纹：Duo、iPhone、Mac Touch ID、Windows Hello 各解锁一次；关锁、改密码、换归属仍必须输密码。
- [ ] 4. Duo：默认参数下 lock_check 耗时 ≤ 1 秒；慢了就停下来报告，不要先调参数。
- [ ] 5. 公共电脑走一遍（只在备用机或备用账号上做；用 RAPP_HOME 起的实例会共用 platform_config_dir 的标记，别在主账号上试）：不能被远程连、关窗口即清除；`kill -9` 后下次启动先清除；公共电脑上更新退出也清除。
- [ ] 6. 自己的电脑：连错 5 次等 30 秒、再错翻倍；公共电脑连错 5 次清除。
- [ ] 7. 上架版：首次选「以后再说」能进演示，审核流程不被挡。

没操作也锁（feat/app-lock-idle，2026-12-13；规格第 5 节「没操作」）实机检查：
- [ ] 8. Mac：只在原生的地方操作——远端画面上打字、分离出来的会话窗口里点和滚、原生写作面板里打字——第 9 分 30 秒时不出提示，不锁。runner 最多 5 秒报一次，所以真正锁的时间可能比最后一次操作早到 5 秒。
- [ ] 9. Duo / iPad：只点远端画面、只用屏幕键盘在写作面板里打字、iPad 接实体键盘打字，都算操作；什么都不碰，10 分钟（公共 3 分钟）锁上。
- [ ] 10. 提示的样子：画面变暗、正中「N 秒后锁上，动一下就不锁」每秒减一；三套主题都看一遍；提示出着时点按钮照样点得到，动一下提示就没。
- [ ] 11. 盯着一个一直在变的远端画面（视频、滚动日志）不碰：照样到时锁。
- [ ] 12. Duo / 手机：在文本终端里直打（收起写作面板，用屏幕键盘直接打到终端），包括用拼音输入法拼字，持续 10 分钟以上不碰屏幕：不出提示、不锁。
- [ ] 13. Mac：rApp 开着但切到别的 app 里一直干活，10 分钟后切回来：没锁。什么都不碰 10 分钟：锁了。
- 已知限制：Windows、Linux 上 rApp 被挡在后面、人在别的程序里干活时照样计时，10 分钟（公共 3 分钟）会锁（Mac 不会：看系统的最近输入）。
- 没接上的：设置里、对话框里的普通输入框（屏幕键盘打字不报，点一下才算）；iOS / 安卓网页里屏幕键盘打字；macOS 分离窗口里不出提示（只在主窗口出，到时照样锁）。Windows 没有 Flutter 看不到的会话输入（没有分离窗口），没改原生代码。

还没过的门禁：
- [ ] Windows：`scripts/check-windows.ps1`（涉及 service、svc-macos、cli 的 cmdkey、`unlock_channel.cpp`、`system_channel`、`flutter_window`）。
- [ ] Linux：编一次 `rapp_desktop.cc`。
- [ ] iOS：`scripts/build-ios.sh` 编一次。

已知限制：没有 hub 就没有锁；命令行不上锁；有磁盘访问权限的人能直接读文件。

## 应用锁 · 输密码一进来就能打字、字母符号都能输（SF-261213-14，fix/sf-261213-14，2026-12-13）真机检查

只改了共用 Dart（`gui/lib/app_lock/pin_input.dart`、`gui/lib/ui/secure_text_field.dart`），没动 Windows 专用代码，所以不用先过 Windows 门禁；下面是交给 Windows 集成 session 的真机实测。原因（只读代码 + Flutter 引擎源码，没在 Windows 上看过）：Windows 的中文输入法在中文状态下先吃掉字母键（VK_PROCESSKEY，引擎不把它当按键发给 Flutter），锁屏的框又没接文字输入，输入法打出来的字被引擎丢掉，只剩数字和直接过去的符号。现在框有焦点时接上文字输入，并用已有的 `rapp/local-ime` 切英文，失焦后切回原来的中文输入法；所有 SecureTextField（被控端密码等）一样。
- [ ] 1. Windows，系统输入法用微软拼音并停在**中文**状态：设好应用锁（密码 `Ab3#x`），退出再开 rApp。锁屏出来后不点任何地方，直接敲 `Ab3#x` 回车：能解锁；敲的时候不出拼音候选框，输入法指示切成「英」。解锁后输入法回到「中」。
- [ ] 2. 同上，但锁是开着 rApp 时「没操作也锁」锁上的、或者最小化超过时间回来锁上的：同样不点就能打字解锁。再试一次：锁屏出着时切到别的程序再切回来，直接打字。
- [ ] 3. 带触屏的 Windows 机器（或平板模式）：锁屏不出数字键盘，用实体键盘照样直接打 `Ab3#x`。
- [ ] 4. 设置 → 应用锁：关掉再打开（设新密码输两遍）、改密码（旧的、新的两遍）、换成「这不是我的电脑」：每一页进来都直接能打字母和符号，都能成功。
- [ ] 5. 某台设备要输被控端密码（改过它的密码后「输入密码」）：对话框一出来光标就在密码框，中文输入法状态下打字母不出候选、直接进框；关掉对话框后输入法回到原来的状态。
- [ ] 6. Mac：中文输入法下同样走 1、4、5：锁屏进来直接打 `Ab3#x`，切成 ABC，解锁后切回。
- [ ] 7. iPad、iPhone/Duo、安卓：锁屏进来默认数字键盘；点「ABC」出全键盘，输 `Ab3#x` 能解锁；设密码、改密码同样。iPad 接实体键盘直接打字母也行。

## 模型档位标记（SF-261212-19，feat/model-tier-marks，2026-12-13 合进本机 main 1fb3c704，未发版）实机检查

规格 `docs/superpowers/specs/2026-12-12-rapp-model-tier-marks-design.md`（在主目录里还没进 git），计划 `docs/superpowers/plans/2026-12-12-rapp-model-tier-marks.md`。自动测试都过了，下面的都没在真机看过。
- [ ] 0. **Windows 门禁**：这次动了 `rust/term/tests/win_local.rs`（Status 加 `ai`、`need`）和 Host 启动行（`rust/service/src/host/plan.rs` 里 Windows 那条断言），要在 Windows 机器上跑 `scripts/check-windows.ps1`。Windows 这一轮没有 PowerShell 的默认模型包装，Windows 终端的行不带 `ai`（卡片上不出标记）。
- [ ] 1. Mac 上新建文本终端敲 `claude`：第一行「rApp：这次用 Opus 5.5 · H（默认）」，Claude Code 右下角是 Opus 5.5，卡片第一行右边是 [Anthropic 图标] Op·H（强档浅底）。
- [ ] 2. 在 Claude Code 里 `/model` 换成 Sonnet：卡片几秒内变成 So·H（中档只有框）；再新建一个终端敲 `claude`，回到 Opus · H，不沿用。
- [ ] 3. 这台 Mac 的 codex 模型表（`~/.codex/models_cache.json`）里没有 GPT-6.2 Sol：rApp 终端里直接敲 `codex` 不会启动，打一行说明，「需要你」里出现「等你选模型」那一行；`codex -m gpt-6-luna` 照常启动，那一行消失。
- [ ] 4. agy：敲 `agy` 带上 `--model gemini-4-neon-high`，卡片是 [Gemini 图标] Neon·H；套餐用不了 Neon 时看 agy 自己怎么报错。
- [ ] 5. Host 卡：标题只有名字，右边是模型标记；Host 重新上岗后接回原来的对话（启动行前面多了默认模型参数）。
- [ ] 6. Host 派小弟：命令里不写模型会被拒，写了模型的小弟卡上有标记。
- [ ] 7. Host 设置 →「模型」：第一次打开有 Host 标的草稿和「确认」；确认后横幅变成「已确认」；改一行的档，卡片上的档跟着变；iPad 横屏 / Duo 上排两列。
- [ ] 8. 项目「至少用哪一档…」设成强档，项目里的终端换成 Sonnet：「需要你」提醒一次；✕ 掉后同一个模型不再提，换成 Haiku 再提一次。
- [ ] 9. 三套主题（Terminal、Hologram、Ink）在 Mac、iPad、手机首页上看标记：右边离边框 8、标题先截、四档分得出、「?」淡注意色框。
- [ ] 10. 用 Bedrock、网关（`ANTHROPIC_BASE_URL`）或 codex 本地服务商的人：敲 `claude` / `codex` 不加默认模型。
- 没做：fish 的包装函数这台没装 fish，没实跑；agy、claude 的「套餐用不了默认模型」只有 codex 做了检查；新建终端没有选模型的地方（只用默认）；会话里置顶的那张卡（`session_view.dart`）没加标记。

## Linux 0.15.207 版本跟随对齐发布（合并覆盖 0.15.196–0.15.207，2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.207`（GitHub Release ID `479688741`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015207-parity.md`），合并覆盖 `0.15.196–0.15.207`（两轮剪贴板与 `ClipSync`/`clip_sync`/`clip_link`/`rust/client-gtk` Linux 原生编译验证通过、语音防丢话重做、未知文件 8 KB UTF-8 嗅探、长按右键、折叠设备重做、常用/系统应用归入「桌面」分组、单桌面卡片、`agy` Host 沙箱/小弟放行、终端「复位窗口」、Claude 5 小时额度保留、设备改名全局生效）。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-hub --test folded` 4/4、`rapp-client-core` 61/61、`rapp-client-gtk` 8/8、`rapp-host-linux` 60/60、`rapp-service` `workers::`）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、+487/487 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py`（含 `clip_set: true` 与 `installed: true`）全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`87` 文件、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.207`（Release ID `479688741`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.207-omarchy-x86_64.tar.gz`（40,756,052 bytes，`1989ad7004b5fc4e23db3f9e2d72aebf196c216bd83d6ee23ef06f46070c4fa4`）
  - `rapp-omarchy-0.15.207-1-x86_64.pkg.tar.zst`（38,397,790 bytes，`e43a720c6366a46352ac9ebe33a07be509450d75d93f623e6c95a5796e93187b`）
  - `rapp-0.15.207-omarchy-x86_64-SHA256SUMS`（211 bytes，`f402515ad089d6a90d8f1fd77a2af30404d40bc78f21fc5f4650df63a84d44f5`）

## Linux 0.15.209 版本跟随对齐发布（合并覆盖 0.15.208–0.15.209，2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.209`（GitHub Release ID `479735587`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015209-parity.md`），涵盖模型档位标记（`SF-261212-19`、新增打包资产 `assets/model_tiers.json`、bash/zsh/fish 默认模型 hook、Host 设置「模型」与 `MODELS.md`、`NeedKind.modelStop`、项目最低档提醒）、主机资源诊断（`rapp diag` 补齐 Linux launcher 分发与测试 + GUI「找原因」）及总览设备列按开着台数分行撑满（`SF-261212-17`）。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-term` `ai_start::` 10/10 + `model_tiers::` 6/6 + `pty::ai::` 11/11 + `--test shell_hook`、`rapp-service` `diag::` + `host::`、`rapp-patrol`、`rapp-cli`）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、+394/394 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`88` 文件含 `model_tiers.json`、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.209`（Release ID `479735587`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.209-omarchy-x86_64.tar.gz`（41,262,102 bytes，`4abe216b9c6525f6b8eb84af3b5d647dc7fde7327f1af2a99401bd4f9ac7596b`）
  - `rapp-omarchy-0.15.209-1-x86_64.pkg.tar.zst`（38,869,047 bytes，`b09c7dd650ba55e87c650ed2d491c336ae295dae381aac864d22293ce1615ed6`）
  - `rapp-0.15.209-omarchy-x86_64-SHA256SUMS`（211 bytes，`3bd95023d564d6c3496d6ab9102548bbea91b05c92be79cb8afe52e4f839545a`）

## Linux 0.15.210 版本跟随对齐发布（2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.210`（GitHub Release ID `479767822`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015210-parity.md`）。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-host-linux` 60/60、`rapp-service` `workers::`、`rapp-term` `model_tiers::` 6/6）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`88` 文件含 `model_tiers.json`、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.210`（Release ID `479767822`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.210-omarchy-x86_64.tar.gz`（41,260,252 bytes，`9b7778dc57dc15d4e3848ee45fe1ee8bb9d6a697e205f197956bd551045553b6`）
  - `rapp-omarchy-0.15.210-1-x86_64.pkg.tar.zst`（38,859,322 bytes，`073b384bea284bacd9c11738411dd050c5326b1159e3e62e5843800354e103a5`）
  - `rapp-0.15.210-omarchy-x86_64-SHA256SUMS`（211 bytes，`c655a9c0062a1846afaf955750b09e93630260b3a4439b6bdcb3744b9de0192e`）

## Linux 0.15.211 版本跟随对齐发布（2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.211`（GitHub Release ID `479831974`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015211-parity.md`），补齐 Linux launcher `app` 子命令分发与测试，完整支持 `rapp app ls|send|wait|read` 跨设备命令层、调用方终端审批卡片、按 app 放行与审计记录。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-cli` 267/267、`rapp-service` `app_cmd::`、`rapp-term --test serve -- ask` 17/17）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、+133/133 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`88` 文件含 `model_tiers.json`、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.211`（Release ID `479831974`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.211-omarchy-x86_64.tar.gz`（41,554,251 bytes，`0f2c8986a0461c3958ade5c6315c3adf3c74e2364e14836bab92f2825fdd2f36`）
  - `rapp-omarchy-0.15.211-1-x86_64.pkg.tar.zst`（39,138,326 bytes，`0662568a0613d2ec95922f84e6e8406cca50aeecdb80d7d89263d19b78953c3b`）
  - `rapp-0.15.211-omarchy-x86_64-SHA256SUMS`（211 bytes，`63cf849335b08d830dc396d34e70ccd893fa61c04d7d678e050ff9bdf5635363`）

## `notemd share` 永远要问：实机验收（2026-12-13，规格 `2026-12-13-rapp-notemd-share-always-ask-design.md`，计划同名）

- [ ] 发版后，留给 Host 和东家：Host 的 `.claude/settings.json` 的 `allow` 里有 `Bash(notemd share *)` 时，让 Host 运行 `notemd share <文件>` → 东家手机上照样出确认卡片；不点就发不出去。
- [ ] 发版后，已经在用的 Claude Code Host：重开一次 Host，看 `.claude/settings.json` 的 `permissions.ask` 补上了 `Bash(notemd share *)`、`Bash(notemd * share *)`，手机上收到一条「…分享笔记前要先问你，这条设置刚才缺了，已经补上…」。

## 收活时报用到的经验（feat/lesson-used，2026-12-13，规格 2026-12-13-rapp-host-lesson-used-design.md，未发版）实机检查

- [ ] 发版后，Host 照常跑一天：巡检叫醒 Host 的次数、发给东家的汇报，没有因为这个功能多出来的（规格验收最后一行，Host 看）。这个功能本身不叫醒、不发汇报；要比的是装之前一天和装之后一天的 `log/patrol.md` 和 `rapp host status`。
- [ ] 发版后看 Host 目录里的派活技能（`.claude/skills/rapp-host-dispatch/SKILL.md` 等）是不是新的第 6 步（有 `--used`）；不是就在 Host 目录跑一次 `rapp host install --harness <程序名>`。
- [ ] 真的 Host 的经验文件改成 `## <序号> <题>` 以后才会问；默认模板（一条一行）不问。改不改由东家定。
- 已在测试里验过（testkit `lesson_used`，真的 rapp-cli、服务、rapp-term、Host 组件，临时 Host 目录）：规格验收第 1–8 行；计数第 9–12 行在 `cli/tests/host_lessons.rs` 和 `patrol` 的单元测试里。

## Linux 0.15.212 版本跟随对齐发布（2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.212`（GitHub Release ID `479979026`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015212-parity.md`），涵盖总览多行列宽与首行对齐（`SF-261213-01`）、灵魂矩阵去实验标签与 Host「模型」4 档 × 厂家矩阵表（`SF-261213-02/03`）、未知模型 `?` 徽章（`SF-261213-04`）、全景去掉右下角资源卡片贴底背景图（`SF-261213-05`）与 `rapp tokens tasks` 按会话 ID 对齐终端（`SF-261213-07`）。
- 验证结果：26-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-service` `ai_usage::` 58/58、`rapp-term` `pty::ai::`、`rapp-cli` `statusline`）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误、+403/403 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`88` 文件含 `model_tiers.json`、`15` 许可证、`5` 字体、`24` 阅读器资产、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.212`（Release ID `479979026`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.212-omarchy-x86_64.tar.gz`（41,563,290 bytes，`84de3883737c271dd6298eb530839ef2092eda09151395502e9a86246f766022`）
  - `rapp-omarchy-0.15.212-1-x86_64.pkg.tar.zst`（39,108,492 bytes，`0814313657ce8d7e05f206d77fbc66f7e7a19f4ed45adbc5143d7fdb04c59a85`）
  - `rapp-0.15.212-omarchy-x86_64-SHA256SUMS`（211 bytes，`24fce48ef801010d18127ee17d09e32a957a3f926514d9f0c17ef1400379efb5`）

## Linux 0.15.213 版本跟随对齐发布（2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.213`（GitHub Release ID `480012379`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015213-parity.md`），补齐 Linux launcher `lock` / `wipe` 子命令分发及 `host lessons` / `term end --used` 校验，并修复上游合并遗留的两处 `--locked`/测试编译缺口（`rust/Cargo.lock` 中 `rapp-applock` 对齐至 `0.15.213`，`rust/testkit/tests/host_cron_approve.rs` 补齐 `applock: None`），完整支持应用锁一期（PIN/公共电脑退出清除、systemd exit-75 重启、异步 Linux `org.freedesktop.login1` 锁屏/休眠监听）、远程右键菜单粘贴客户端 `clip_hold`（`SF-261212-06`）、`rapp host lessons`、`notemd share` 强制确认、全景最多 5 列（`SF-261213-06`）与桌面端跨设备批准 Host 定时任务（`SF-261213-08`）。
- 验证结果：27-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-applock` 44/44、`rapp-client-core` 62/62、`rapp-host-core`、`rapp-patrol`、`rapp-hub --test lock` 17/17、`rapp-cli --test lock` 12/12、`--test host_lessons` 2/2、`rapp-service --test wipe_resume` 5/5、`sf_261212_06`、`rapp-testkit --test host_cron_approve` 4/4）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `+1055 ~1` 测试全过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 与 `rapp lock --json` 冒烟全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`88` 文件、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.213`（Release ID `480012379`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.213-omarchy-x86_64.tar.gz`（41,932,948 bytes，`c3c219fb116c355f3c29c15ec848f869a26282909e6a51b9e4e409903895b378`）
  - `rapp-omarchy-0.15.213-1-x86_64.pkg.tar.zst`（39,460,384 bytes，`2a3a9dd8b519366fa43752d7a5e9007f29cdaaf932c6c494c1cf9a9920454da7`）
  - `rapp-0.15.213-omarchy-x86_64-SHA256SUMS`（211 bytes，`66954aeef8682f0b43c2559022c3ff531622749b912e45ae86065e7a9259eeee`）

## Linux 0.15.214 版本跟随对齐发布（2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.214`（GitHub Release ID `480041531`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015214-parity.md`），涵盖应用锁上锁后右键菜单「粘贴」不再通过 `clip_hold` 交出本机剪贴板（`fix/app-lock-clip-hold`）以及撤回 `SF-261213-08`。
- 验证结果：27-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 单测全过（`rapp-service` `host::cron::tests` 14/14、`rapp-patrol` 26/26、`rapp-cli` 17/17）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `+513/513` 通过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`88` 文件、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.214`（Release ID `480041531`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.214-omarchy-x86_64.tar.gz`（41,924,011 bytes，`3a7cc26a1d46ac8535fa9a9c2b3d1946a794d6306435ea7a0c124d1a741e2295`）
  - `rapp-omarchy-0.15.214-1-x86_64.pkg.tar.zst`（39,445,703 bytes，`ed4aa5498e40ee276e15e2cf7505a7e000a5f8bb177058cfa3f0cb342bc8e194`）
  - `rapp-0.15.214-omarchy-x86_64-SHA256SUMS`（211 bytes，`d11dff2a21864ff1878986d0276687489d9dc70d1392d1e50ad3adc2ac76548b`）

## Linux 0.15.220 版本跟随对齐发布（合并覆盖 0.15.215–0.15.220，2026-12-13）

- 严格跟随上游 macOS 已发布版本 `v0.15.220`（GitHub Release ID `480300734`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015220-parity.md`），合并覆盖 `0.15.215`–`0.15.220`（`Paper`/`Bull`/`Carbon` 5 套主题与收尾、移除 3 张全景插画使包体减重约 1.3 MB 至 `85` 文件、`feat/app-lock-idle` 10 分钟/3 分钟空闲自动上锁、`SF-261213-14` 直接输密码去桌面数字键盘、`SF-261213-18` 本机页 60 秒二维码加设备及修复 Dart 3.14 `qr_scan_page.dart:145` 静态警告、`SF-261213-19` 语音面板自适应位置、`SF-261213-20` Paper 按钮直切、`SF-261213-21` 统一 `★` 钉住 `pinFavorites`、`SF-261213-22/23/24` 设备菜单 Host 单项/今日算力精确汇总/项目区 `rowPlan`、`SF-261213-25` 回到前台/窗口恢复/解锁安静重连、`SF-261213-09/13` Host 设置页返工、以及 `feat/app-keys` `rapp app clear`/`key` 并补齐 `test-linux-launcher.py` 回归校验）。`v0.15.215`–`v0.15.219` 均已核实无残留 Linux 资产。
- 验证结果：27-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-cli app` 24/24、`rapp-service app_cmd::` 81/81 / `app_left::` 8/8，及本轮覆盖的 `rapp-applock` 44/44、`rapp-hub --test lock` 17/17、`rapp-cli --test lock` 12/12、`rapp-service ai_usage::` 59/59）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且本轮相关测试全过（`0.15.220` 4 组 `+480/480`）；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`85` 文件、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.220`（Release ID `480300734`，全平台共 12 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.220-omarchy-x86_64.tar.gz`（40,809,069 bytes，`da8c046d3aeebd53117b81d67f268b052be029222841f0fc55cf4f05d180b6f1`）
  - `rapp-omarchy-0.15.220-1-x86_64.pkg.tar.zst`（38,280,496 bytes，`fd0903973eed11e9241f33b7e386be64fa1903417053ab87627c3f329f818d8e`）
  - `rapp-0.15.220-omarchy-x86_64-SHA256SUMS`（211 bytes，`5f60db48a4cdf8957c42eeb2d81f3a937e707004e68e383bf78c5b31101a97b0`）

## Linux 0.15.223 版本跟随对齐发布（合并覆盖 0.15.221–0.15.223，2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.223`（GitHub Release ID `480502751`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-13-linux-015223-parity.md`），合并覆盖 `0.15.221`–`0.15.223`（`feat/inline-ime` 就地写作条第一期、`feat/overview-device-order` 总览拖动设备列排序、`fix/host-missing-config` Host 缺 `rapp-host.json` 自动补默认设置、`feat/site-themes` 官网 5 主题对齐，以及 `fix/sf-261213-26` 手机键盘按钮三击切换）。`v0.15.221` / `v0.15.222` 均已核实无残留 Linux 资产。
- 验证结果：27-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；`rapp-patrol` 223/223 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且相关测试全过（`0.15.221` 12 组 `+838/838`、`0.15.223` 4 组 `+701/701`）；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`85` 文件、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.223`（Release ID `480502751`，全平台共 12 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.223-omarchy-x86_64.tar.gz`（40,831,057 bytes，`8cea82bf373164b695bc47038c550fa0bac48072962e3fb1da11b8b9b074f8f0`）
  - `rapp-omarchy-0.15.223-1-x86_64.pkg.tar.zst`（38,316,804 bytes，`f7ce0b311e6770cf3bd808df86039a0fce5b023d2aea9d97dd0a4700a1a46fb9`）
  - `rapp-0.15.223-omarchy-x86_64-SHA256SUMS`（211 bytes，`18f821561b19b46bbbfbd25fb9c5da1eb16cc31d303650cd4c9e1b6bdaed46bf`）

## Linux 0.15.224 版本跟随对齐发布（2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.224`（GitHub Release ID `480959528`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015224-parity.md`），补齐 Linux launcher `gather` / `canvas` 子命令分发与 `host send` 校验、更新 `test-linux-bundle.py` 对 `rapp-center` 新增 `gather` 与 `pos` 路由及 `/v1/health` 的断言，并修复上游合并遗留的 `rust/Cargo.lock` 中 `rapp-canvas`/`rapp-ctx` 版本停留在 `0.15.223` 的 `--locked` 缺口；完整跟进项目画布第 1–2 段（30-crate 工作区 + `assets/pages/canvas/` 4 资产打包至 `89` 文件）、`feat/host-send`、`feat/pos-report`、`SF-261213-08b` 及 `SF-261213-27/28/29/30`。
- 验证结果：30-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 核心测试全过（`rapp-canvas` 87/87、`rapp-center`、`rapp-ctx` 29/29、`rapp-gather` 8/8、`rapp-testkit --test host_cron_approve` 4/4）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 17 组相关测试 `+258 ~1` 全过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`89` 文件、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.224`（Release ID `480959528`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.224-omarchy-x86_64.tar.gz`（42,917,351 bytes，`2df1cc57cb5e39516a24cd2e21731c035d0fef84700495564be55ecec0e8b146`）
  - `rapp-omarchy-0.15.224-1-x86_64.pkg.tar.zst`（39,911,904 bytes，`a1ae06bfc7d6c24c7daa39f8afc3fd87dd6e18f5047bae63c1aaa89889c4db67`）
  - `rapp-0.15.224-omarchy-x86_64-SHA256SUMS`（211 bytes，`6a9b799a71e8765395485d48cd3bebef3f37a60ae7ca9214b97792cab062ada1`）

## Linux 0.15.225 版本跟随对齐发布（2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.225`（GitHub Release ID `480990938`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015225-parity.md`），涵盖 `fix/compute-two-times`（`SF-261213-27`）与 `fix/sf-261213-32` 总览顶部统一排版与今日算力「工时/忙碌」双时长显示（`12.4/6.2h`），以及 `fix/host-model-pick`（`SF-261214-02`）Host 设置「模型」矩阵直接点选模型与 `opencode`/`agy` 模型列表优先策略。
- 验证结果：30-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 单测全过（`rapp-service` `harness_models::` 3/3、`ai_usage::config::` 4/4）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 5 组相关测试 `+474/474` 全过；`test-linux-launcher.py` / `test-linux-build.py` / `test-linux-terminal-service.py` / 隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`89` 文件、`15` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.225`（Release ID `480990938`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.225-omarchy-x86_64.tar.gz`（42,938,222 bytes，`44c9e4e679a1615b19db7881e8b03db76ee91af33e97f916dcb130bfb136f03a`）
  - `rapp-omarchy-0.15.225-1-x86_64.pkg.tar.zst`（39,952,000 bytes，`7dc0253ec8e576d06fb1f6ea08f76eb6108afe263a212979bf4bf6b2bd3f160a`）
  - `rapp-0.15.225-omarchy-x86_64-SHA256SUMS`（211 bytes，`df75f96a702521a395d84f2aaaae9fe6f0a16b7b034fcbd5fdd2b1f7967e1720`）

## Linux 0.15.226 版本跟随对齐发布（2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.226`（GitHub Release ID `481081527`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015226-parity.md`），按计划 D（Task 8–10）完整落地 Linux WebKitGTK 项目画布外壳（`FlView` 进 `GtkOverlay`、运行时 `dlopen` 加载 `lib/librapp_canvas.so` 且 `rapp-gui` 零 WebKit 直链、缺库返回 `failed {why: runtime}` 提示 `sudo pacman -S --needed webkit2gtk-4.1`、严格复用 `canvas_rules.h` 且仅在真实 GTK 输入后 1 秒内放行 `rapp-do:open|place`、独立窗口 `detach`/`attach` 不重载与主窗口最小化隐藏、`PlatformCaps.linux` 启用 `CanvasHost.embedded`、`optdepends` 可选依赖 `webkit2gtk-4.1`），并完整跟进上游项目画布第 2 段 C/D、`feat/update-notify`（`SF-261214-03`）、`fix/sf-261213-33` 与 `fix/sf-261213-34`。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` / 50 文件 C++ 无脚本通道守卫全过；30-crate `cargo clippy --workspace --locked --all-targets -- -D warnings -A dead_code` 0 警告；Rust 单测全过（`rapp-patrol` 224/224、`rapp-update` 73/73、`rapp-cli --test update` 17/17）；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 10 组测试 `+593/593` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`）。
- 已上传至 `v0.15.226`（Release ID `481081527`，全平台共 12 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.226-omarchy-x86_64.tar.gz`（43,107,599 bytes，`5ec8312b609198078d200c2ba28c45ba1a80a02a86402d8c0de0b26c44b8308f`）
  - `rapp-omarchy-0.15.226-1-x86_64.pkg.tar.zst`（40,115,545 bytes，`e565224ecbf262c385f4d4777c27d073c8d7c90caefbdf85d9833a82bdb33ae6`）
  - `rapp-0.15.226-omarchy-x86_64-SHA256SUMS`（211 bytes，`5868fb8d5b26ba2413ca2aa014ceb9827b6548b5239bcdcf73a5706ee79ee28b`）

## Linux 0.15.227 版本跟随对齐发布（2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.227`（GitHub Release ID `481113228`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015227-parity.md`），为干净的版本跟随对齐发布（延续 `0.15.226` 已落地的 Linux WebKitGTK 项目画布外壳与全部功能）。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `platform_caps_test` `+15/15` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.227`（Release ID `481113228`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.227-omarchy-x86_64.tar.gz`（43,112,283 bytes，`69d725721ded21105038650fe51418fa8b47763629d9edcde95d6a29e533175a`）
  - `rapp-omarchy-0.15.227-1-x86_64.pkg.tar.zst`（40,118,497 bytes，`cbfef98f38f210c7a7d24ba9dc04f0ad22d9786ce1e145e85f90582d2ae96cb6`）
  - `rapp-0.15.227-omarchy-x86_64-SHA256SUMS`（211 bytes，`fae7675cc93350909665a0a3e6d53fb38a9681fc98d39b3610f338d48843db4d`）

## Linux 0.15.229 版本跟随对齐发布（合并覆盖 0.15.228–0.15.229，2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.229`（GitHub Release ID `481221401`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015229-parity.md`），合并覆盖 `0.15.228`–`0.15.229`（`fix/remote-ime-align`：开启「用远端输入法」时按字母不弹写作面板、默认配置重开会话同步 `autoEnglish` 与分离窗口 `compose` 选项、字母弹框走 `openByLetter()` / `onComposeKey`，以及 Windows 被控端输入法切换）。`v0.15.228`（Release ID `481211141`）已核实无残留 Linux 资产。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `remote_session_test` / `main_state_test` / `platform_caps_test` `+522/522` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.229`（Release ID `481221401`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.229-omarchy-x86_64.tar.gz`（43,126,363 bytes，`e085b9abe39be71e305b6d74d6d5612adc251a65e5e7d6f9ebc3ceecb0a6ecaf`）
  - `rapp-omarchy-0.15.229-1-x86_64.pkg.tar.zst`（40,127,394 bytes，`bfa2ee7777f1a17a9335c22686a6a4e550a3364ed44a813be19291b4101d5165`）
  - `rapp-0.15.229-omarchy-x86_64-SHA256SUMS`（211 bytes，`419ecef55913c6624aacb7bbb75466d72309fb04431944ec08f2d2a691ce7775`）

## Linux 0.15.230 版本跟随对齐发布（2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.230`（GitHub Release ID `481321935`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015230-parity.md`），涵盖 `fix/link-page`（`SF-261214-04`：分享外链页面折叠 YAML front matter 并内置 `pele.global.js` 渲染 Mermaid 图、暗色主题调亮灰字）与 `feat/canvas-entry`（`SF-261214-05`：总览项目块新增「画布」入口、无画布时提供 3 个交互示例画布，在 Linux WebKitGTK 嵌入式画布上直接生效）。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Rust `rapp-service` `res::link::page::` 8/8 通过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `test/canvas/` + `overview_test.dart` `+477 ~2` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.230`（Release ID `481321935`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.230-omarchy-x86_64.tar.gz`（43,406,312 bytes，`3db727864c3732048eaa8de48e603209258eb9792cd6cd9889aaa41c382a23cc`）
  - `rapp-omarchy-0.15.230-1-x86_64.pkg.tar.zst`（40,401,820 bytes，`8d8deaf167e8aabb82e0aaf805bf3a7266caffe8860ab86bd147f10f3bc30e99`）
  - `rapp-0.15.230-omarchy-x86_64-SHA256SUMS`（211 bytes，`11a1280313b307be7c053cae1651122ab063838e84d4f0067f0c6df37c5285f8`）

## Linux 0.15.231 版本跟随对齐发布（2026-12-14）

- 严格跟随上游 macOS 已发布版本 `v0.15.231`（GitHub Release ID `481378129`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-14-linux-015231-parity.md`），直接基于上游 `dec20d89` 完成纯版本对齐打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `platform_caps_test` `+15/15` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.231`（Release ID `481378129`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.231-omarchy-x86_64.tar.gz`（43,405,952 bytes，`5fbee90c024a2c21feb15b5e86a4284c4794e54888edfc1215eb24148279e6c8`）
  - `rapp-omarchy-0.15.231-1-x86_64.pkg.tar.zst`（40,394,283 bytes，`33a26efd1854381901abd9d192486f377f28c295f1057f8473d03a42c82441fb`）
  - `rapp-0.15.231-omarchy-x86_64-SHA256SUMS`（211 bytes，`f6e74e8920b35bbb9a5a1ea8e80a298f5940976a5f77c255dbb3d8a458dc0391`）

## Linux 0.15.233 版本跟随对齐发布（合并覆盖 0.15.232–0.15.233，2026-12-15）

- 严格跟随上游 macOS 已发布版本 `v0.15.233`（GitHub Release ID `481906436`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-15-linux-015233-parity.md`），合并覆盖 `0.15.232`–`0.15.233`（`fix/sf-261213-35` 终端历史里的路径点了能打开，以及 `feat/canvas-win` Windows WebView2 项目画布外壳）。`v0.15.232`（Release ID `481773521`）已核实无残留 Linux 资产。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Rust `rapp-term paths` 16/16 + `paths_with_the_history`、`rapp-service res::history_tests::` 6/6 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 5 组测试 `+525/525` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.233`（Release ID `481906436`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.233-omarchy-x86_64.tar.gz`（43,453,398 bytes，`4c518f127c96391dd9f47c680d6e3f0fed2e268ebedde9c2f97c7a4a329d1c9e`）
  - `rapp-omarchy-0.15.233-1-x86_64.pkg.tar.zst`（40,420,212 bytes，`48557d9f07437f7271f4c9a5f55a11e89eca8cc45c0e9f092eb69a4c1caa1668`）
  - `rapp-0.15.233-omarchy-x86_64-SHA256SUMS`（211 bytes，`f2bb93597f47dad1fcd77661dd0207cb664c9a2ab319c45f7abdda9484504d6e`）

## Linux 0.15.234 版本跟随对齐发布（2026-12-15）

- 严格跟随上游 macOS 已发布版本 `v0.15.234`（GitHub Release ID `481992049`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-15-linux-015234-parity.md`），涵盖 `fix/sf-261215-01`（已结束的终端不再出卡、钉住成员占位卡去重排后、所有卡片菜单增加「退出」），直接基于上游 `a6024c0a` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 7 组 `SF-261215-01` 测试 `+174/174` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.234`（Release ID `481992049`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.234-omarchy-x86_64.tar.gz`（43,467,140 bytes，`b31be5db2ff697c5138ed709e58891ee1ce412a720ecc4fdfa707e519af8dcf6`）
  - `rapp-omarchy-0.15.234-1-x86_64.pkg.tar.zst`（40,440,650 bytes，`a35254e356f57439584cb7db21fff0fff56f4cbb8fb585673e83158306d4fcd0`）
  - `rapp-0.15.234-omarchy-x86_64-SHA256SUMS`（211 bytes，`c584e0229c0f004b2498556146c2e14bac6661a415b06271d7ac43212ceefd3f`）

## Linux 0.15.235 版本跟随对齐发布（2026-12-15）

- 严格跟随上游 macOS 已发布版本 `v0.15.235`（GitHub Release ID `483373051`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-15-linux-015235-parity.md`），涵盖 `fix/host-profile-tab`（全端 Host 设置页统一保留「档案」tab、去掉重复身份弹窗与独立档案页）与 `fix/svcwin-unused-import`，直接基于上游 `63aa8052` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；`rapp-svc-windows` clippy 0 警告；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 4 组 Host UI 测试 `+143/143` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.235`（Release ID `483373051`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.235-omarchy-x86_64.tar.gz`（43,416,980 bytes，`cdef0de9cd46b627943e0010711db53c0327b01e2cd497c847bc4ddc34ed497a`）
  - `rapp-omarchy-0.15.235-1-x86_64.pkg.tar.zst`（40,381,661 bytes，`fd078b54745460d0bf99fdec2a7cc035c892be072157fa643baffe72c7f903a7`）
  - `rapp-0.15.235-omarchy-x86_64-SHA256SUMS`（211 bytes，`7b9cf65d1ca3e604719f12772d0e3dbee1d77e1b9c334301ec3ab261e0e6deb7`）

## Linux 0.15.236 版本跟随对齐发布（2026-12-16）

- 严格跟随上游 macOS 已发布版本 `v0.15.236`（GitHub Release ID `484273504`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-16-linux-015236-parity.md`），涵盖 `feat/canvas-live` & `fix/canvas-live-script`（半透明随主题色画布样式与「在干活」跨设备画布脚本）、`fix/unlock-rapp-self-op`（解锁 rApp 自操作限制与合成点击拦截）及 `feat/open-host-comm-and-security-spec`（放开同钥匙非公共设备间 Host 通讯与中心名解析），直接基于上游 `5e429bb1` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` / `test-canvas-live.py` 全过；`rapp-host-core`/`rapp-host-linux`/`rapp-service` clippy 0 警告，`rapp-service peer::` 3/3 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 4 组相关测试 `+128/128` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.236`（Release ID `484273504`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.236-omarchy-x86_64.tar.gz`（43,419,028 bytes，`08d289babf9bb15ef37e4865e75fde1830f31f6d46522ef29dd2281563401e2f`）
  - `rapp-omarchy-0.15.236-1-x86_64.pkg.tar.zst`（40,420,955 bytes，`d19cde2f50f400fc4e7312d40ba7949c1bbbada0a149306373aa919647a7e516`）
  - `rapp-0.15.236-omarchy-x86_64-SHA256SUMS`（211 bytes，`9ce440e650a48bf77a3e60520624b6e51ca21e7ebd9fdcdc91764e9bd8174631`）

## Linux 0.15.237 版本跟随对齐发布（2026-12-16）

- 严格跟随上游 macOS 已发布版本 `v0.15.237`（GitHub Release ID `484325608`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-16-linux-015237-parity.md`），纯版本对齐发布（30-crate `Cargo.lock` 均已对齐 `0.15.237`，无新增 Linux 缺口），直接基于上游 `9ade23e4` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `platform_caps_test.dart` `+16/16` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.237`（Release ID `484325608`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.237-omarchy-x86_64.tar.gz`（43,441,399 bytes，`26a1f5a917ce7bd1678f8ac295dbc34cf7dfde6efc94bbb37b18a106f8a41f41`）
  - `rapp-omarchy-0.15.237-1-x86_64.pkg.tar.zst`（40,423,634 bytes，`70292476624f489e056a9faa031a5fc3acfad0d78beb821a4048125906ee0dc8`）
  - `rapp-0.15.237-omarchy-x86_64-SHA256SUMS`（211 bytes，`4fce5cfc44f0f32088d756f918756a31bc0bd73ed3edeb3764ed8af1350aa138`）

## Linux 0.15.238 版本跟随对齐发布（2026-12-17）

- 严格跟随上游 macOS 已发布版本 `v0.15.238`（GitHub Release ID `485605518`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-17-linux-015238-parity.md`），涵盖 `fix/sf-261217-01`（`rapp-term ai-login` 与 bash/zsh/fish hook 在 AI CLI 未登录或查不出时不注入默认模型、小弟未登录叫醒 Host、`agy` 首次登录页识别）、`fix/canvas-live-u2028` 与 `feat/canvas-days-live`（「昨天今天接下来」实时三栏画布），直接基于上游 `5a80ea1f` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` / `test-canvas-live.py` / `test-canvas-days.py` 全过；Rust `--release --locked` `rapp-term` `shell_hook`/`ai_login`/`ai_start`、`rapp-patrol` 225/225、`rapp-service host::login` 9/9、clippy 0 警告；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `platform_caps_test.dart` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.238`（Release ID `485605518`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.238-omarchy-x86_64.tar.gz`（43,451,866 bytes，`3c560667d795a79441395fab73b7f899f2be4aa1dfcbbed808883ac8b119a119`）
  - `rapp-omarchy-0.15.238-1-x86_64.pkg.tar.zst`（40,449,272 bytes，`d64bb2dc3319b17b017aeda86c34bec4dc6d193cf39ef201ad913bb2554094f0`）
  - `rapp-0.15.238-omarchy-x86_64-SHA256SUMS`（211 bytes，`f032435d015fe80832bcbcd7ec1651df5f37a9ccf23705860ca13dd615557a72`）

## Linux 0.15.239 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.239`（GitHub Release ID `486670149`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015239-parity.md`），涵盖 `feat/who-directory`（新 crate `rapp-who` 与能力目录）、项目经理、画布外观 & BPML、外部风险卡片 `rapp term risk`、常驻终端自动重开、首次上手扫码/开第一个终端体验与 `SF-261217-03/04`。在构建前修复了 5 处 Linux 对齐缺口（提交 `c8608f59`）：对齐 `rust/Cargo.lock` 中 `rapp-who` 至 `0.15.239`、修复 `rust/service/src/who/scan.rs` 在 Linux 下调用 macOS-only `crate::ports::read` 的编译错误、为 `rust/service/src/origin.rs` 单测补齐无 `/usr/bin/nc` 时的 `/usr/bin/python3` 回退、在 `scripts/linux/rapp` & `scripts/test-linux-launcher.py` 补齐 `who` 及新子命令分发与覆盖、更新 `scripts/test-linux-bundle.py` 的 `rapp-center` `who` builtin 与 `rapp who scan --json` 隔离冒烟校验。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` / `test-canvas-live.py` / `test-canvas-days.py` / `test-canvas-bpml.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且新增/变更测试 `+1019 ~11` 全过；Rust `--release --locked` `rapp-who` 15/15、`rapp-center` `who`、`rapp-service` `origin` 5/5 & `who` 34/34、`rapp-cli` `ctx_pm` 5/5、`rapp-term` `serve::kept` 4/4 & `serve::risk` 2/2、6 crate `clippy -D warnings` 0 警告；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.239`（Release ID `486670149`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.239-omarchy-x86_64.tar.gz`（44,401,368 bytes，`8a55a6bdcafd056fd0a19cdecad885da341ced8f53aa739f2344b3da6bf2a1ee`）
  - `rapp-omarchy-0.15.239-1-x86_64.pkg.tar.zst`（41,280,828 bytes，`1bd7f731ea9bbb48160c1b8e256b584425e28815f60f1126f1b30a74146cd937`）
  - `rapp-0.15.239-omarchy-x86_64-SHA256SUMS`（211 bytes，`151897441a20d97fb5da687a5bf4cad8e0e3bf745bca20b9abbaa0ef2d1b190e`）

## Linux 0.15.240 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.240`（GitHub Release ID `486942923`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015240-parity.md`），涵盖 `feat/first-run-c`（电脑全景上手卡片，Linux 下自动跳过 macOS 双权限步，直接引导加设备 → 开第一个终端，老用户不出现）与 `fix/first-run-done-cell`，直接基于上游 `283d90e5` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 8 组相关测试全部通过（`local_section_test.dart` 67/67 全过）；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.240`（Release ID `486942923`，共 9 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.240-omarchy-x86_64.tar.gz`（44,384,118 bytes，`7c9e30c67620bef5255b9f7f9d847d38d9698e80926e7a3ac8327558e0446731`）
  - `rapp-omarchy-0.15.240-1-x86_64.pkg.tar.zst`（41,250,518 bytes，`96ec60ac85d067cada3e1d55d419b0594e690a495bea10bf04139bdfcfad547e`）
  - `rapp-0.15.240-omarchy-x86_64-SHA256SUMS`（211 bytes，`4da29cd5e2cdb6c5f0d8da6eefb3a701df274634506fa6893e73342bb4105cd8`）

## Linux 0.15.241 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.241`（GitHub Release ID `487253758`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015241-parity.md`），涵盖 `first-run-order`（电脑上手卡片权限授权移至最后一步；Linux 下自动跳过双权限步保持 2 步引导），直接基于上游 `008f5195` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 4 组测试 `+58 ~7` 全过；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.241`（Release ID `487253758`，Linux 3 资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.241-omarchy-x86_64.tar.gz`（44,385,528 bytes，`8de3a48b251add9c374be9df1452ba134db209e5833de50ed01c69d1373d5ffe`）
  - `rapp-omarchy-0.15.241-1-x86_64.pkg.tar.zst`（41,254,762 bytes，`070bfd6556d4448ce8007d1a00939cabbe115c4663b2886b2b2a26461c68e100`）
  - `rapp-0.15.241-omarchy-x86_64-SHA256SUMS`（211 bytes，`c8227294dd4c09eabae5eb7fac95350b19f69d975ea45febf76bc9e59e618a95`）

## Linux 0.15.242 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.242`（GitHub Release ID `487406872`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015242-parity.md`），涵盖 `feat/service-down-banner`（`SF-261218-02` 公共服务连不上提示条与 `relay_out` 出站中继监测/自动换端口）、`fix/not-trusted-word`（`SF-261218-05`）与 `fix/project-ended-terms`（`SF-261218-04` 项目已结束终端折叠为末尾一行），直接基于上游 `ff9e11ff` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 8 组相关测试全过；Rust `--release --locked` `rapp-conn` `dial` 19/19、`rapp-hub` `netmon` 1/1、`rapp-service` `relay_out` 1/1、`clippy -D warnings` 0 警告；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.242`（Release ID `487406872`，全 4 平台共 12 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.242-omarchy-x86_64.tar.gz`（44,456,843 bytes，`68e8a9cc64a15766b51b5a28235f7c3d78a8df5cb7ccae6b0d7f90329573153e`）
  - `rapp-omarchy-0.15.242-1-x86_64.pkg.tar.zst`（41,330,568 bytes，`222f24d16158d2d3ac4da54fba741b3600b8f1a226a0dae3b5a6c32fe6df802b`）
  - `rapp-0.15.242-omarchy-x86_64-SHA256SUMS`（211 bytes，`d457b607bd32f5b450361bce43398126db1ca56edfa09d74a0c3cd26ebb78427`）

## Linux 0.15.243 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.243`（GitHub Release ID `487549965`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015243-parity.md`），涵盖 `feat/linux-arm64-headless`（`SF-261218-06`：无界面 Linux tmux 终端、`rapp password set`/`rapp relay [set|off]`/`rapp update proxy`、`rapp-service --version` 与 `headless` feature 隔离自升级），并在构建前补齐 `scripts/linux/rapp` 与 `scripts/test-linux-launcher.py` 的 `password`/`relay`/`update proxy` 启动器分发（提交 `72cd2b00`）。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `platform_caps_test.dart` 全过；Rust `--release --locked` `rapp-update` `headless`、`rapp-cli` `password_relay_and_update_proxy`、`rapp-service` `who_updates_itself`、`rapp-term` `pty::fit` 24/24、默认及 `--features headless` `clippy -D warnings` 0 警告；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.243`（Release ID `487549965`，共 11 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.243-omarchy-x86_64.tar.gz`（44,476,346 bytes，`e4aadfacd0f036f5fbd5009db06b256a0d53833a3a41d848f43af64ee86079f3`）
  - `rapp-omarchy-0.15.243-1-x86_64.pkg.tar.zst`（41,412,290 bytes，`3bc6ee9aca414d5abc22ccd3470d6879c56ad3c3cb648b4b14356c856e4ee536`）
  - `rapp-0.15.243-omarchy-x86_64-SHA256SUMS`（211 bytes，`8922554a4162bb3d9e59ce72604f84dac7ad1302c6e3d58eeff01a212d172054`）

## Linux 0.15.244 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.244`（GitHub Release ID `487680603`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015244-parity.md`），涵盖 `feat/host-adopt-term` & `feat/host-adopt-ui`（`SF-261218-03` Host 接管终端 1–4 段全量落地：命令行、接管名单、自动重开、巡检叫醒与拖放卡片 UI）及 `review/agy-usage`（`SF-261218-07` `agy` transcript token/子代理/Gemini 4 费用与额度计量修正），直接基于上游 `2ea3ef3d` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 7 组相关测试全过；Rust `--release --locked` `rapp-patrol` `people`、`rapp-term` `serve::adopt`、`rapp-service` `ai_usage` 71/71、5-crate `clippy -D warnings` 0 警告；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.244`（Release ID `487680603`，全平台共 14 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.244-omarchy-x86_64.tar.gz`（44,694,717 bytes，`b02587f5946e18b1551d0e40623c2923e1b2edefab375550d9c63ebdcc1cbbb0`）
  - `rapp-omarchy-0.15.244-1-x86_64.pkg.tar.zst`（41,677,697 bytes，`0591dd98f1fb0a13ad4c3e1bd1cb53fee8d8b98d1a70cb351380aba0d86f697a`）
  - `rapp-0.15.244-omarchy-x86_64-SHA256SUMS`（211 bytes，`a6e6b0f7294e2ed501bc04a552ac71739714e410cdc30f3657ec412b4dc5dfa9`）

## Linux 0.15.245 版本跟随对齐发布（2026-12-18）

- 严格跟随上游 macOS 已发布版本 `v0.15.245`（GitHub Release ID `487802753`，未抢先版本号、未新建 tag；计划：`docs/superpowers/plans/2026-12-18-linux-015245-parity.md`），涵盖 `fix/work-time-rules`（`SF-261218-08`：定时唤醒回合不连成工时、整回合不到 2 分钟记 0，保留 `agy` 命令运行中与子代理交回为正常工时）及 `fix/windows-align` 文档清账，直接基于上游 `85d313af` 打包发布。
- 验证结果：`test-canvas-rules.sh` / `test-linux-canvas.sh`（8 项原生 WebKitGTK 用例在 `G_DEBUG=fatal-criticals` 下全过）/ `test-linux-desktop.sh` / `test-linux-launcher.py` / `test-linux-build.py` 全过；Flutter 3.50.0 `analyze --no-fatal-infos` 0 警告/错误且 `platform_caps_test.dart` 全过；Rust `--release --locked` `rapp-service` `ai_usage` 78/78（含 7 条新工时规则单测）、`clippy -D warnings` 0 警告；`test-linux-terminal-service.py` 与隔离 `unshare -r -n` `test-linux-bundle.py` 全过；`tar.gz` 与 `pkg.tar.zst` 逐字节一致（`91` 文件、`16` ELF 全部 `ldd-clean`、`rapp-gui` 零 WebKit 直链）。
- 已上传至 `v0.15.245`（Release ID `487802753`，共 11 个资产全部 `uploaded`，SHA-256 校验一致）：
  - `rapp-0.15.245-omarchy-x86_64.tar.gz`（44,704,699 bytes，`d021e2b1ac133f5886b2ade92f85beda22f895484b0cb34bbd23aef645928300`）
  - `rapp-omarchy-0.15.245-1-x86_64.pkg.tar.zst`（41,711,275 bytes，`f66c25d08eaddd4031c2933f29d47d7bb845fb54e25481a136840b877ce274b2`）
  - `rapp-0.15.245-omarchy-x86_64-SHA256SUMS`（211 bytes，`5d0cb9a737d4e76233cc66cb9e8cc439e8f741efd33cc55418e538febac88f36`）

## 无界面 Linux ARM64 被控端：真机验收（R1 EDU 的 Jetson，到手后做）

设计 `docs/superpowers/specs/2026-12-18-rapp-linux-arm64-headless-design.md`，计划 `docs/superpowers/plans/2026-12-18-rapp-linux-arm64-headless.md`。Docker 里的冒烟、升级、自动退回都过了（报告见 Host 目录 crew/linux-headless-report.md）；下面这些只有真机能验。

- [ ] 发版 session：`~/.rapp/release-session/release.sh` 带上无界面包的四处（编包、`RAPP_LINUX_HEADLESS`、上传 tar.gz 和 SHA256SUMS、核对 digest），见 rapp-release skill 第 5 步。没带上之前发的版，latest.json 里没有 `linux-arm64-headless`，机器人不会自己升。
- [ ] Jetson（Ubuntu 20.04 或 22.04，aarch64）：`sudo ./install.sh` 一条命令装好；`systemctl status rapp` 是 active，`User=unitree`。
- [ ] 重启机器人：服务自己起来（`systemctl is-enabled rapp` 是 enabled）。
- [ ] `rapp password set`、`rapp connect`，连接串贴到 Mac 的「添加设备」能加上；Mac 上能在这台开终端、看、打字。
- [ ] 不在同一个网里：两边设同一个中继（`rapp relay set`），Mac 能按 ID 连上。
- [ ] 发一版以后：机器人自己升上去（`rapp update status` 看版本）；升级前开着的终端（里面跑着东西）还在。
- [ ] `ssh unitree@…` 后 `tmux ls` 能看到 rApp 开的终端，`tmux attach -t <名字>` 能一起看。
- [ ] 国内网络：`rapp update proxy <地址>` 以后自动升级能走代理。
- [ ] 注意：systemd 249（22.04）对 `KillMode=process` 会在日志里打一行「不推荐」的警告，不影响；真机上看一眼 `journalctl -u rapp` 确认只是警告。

## 接管终端第 1、2 段：真机验收（SF-261218-03）

规格 `docs/superpowers/specs/2026-12-18-rapp-host-adopt-term-design.md`，计划 `docs/superpowers/plans/2026-12-18-rapp-host-adopt-term-p1p2.md`。假设备、假 serve 的测试都过了；下面这些只有装了新版本的真机能验。界面（拖、菜单）是第 3 段，还没做。

- [ ] 装上新版后 `rapp term ls --json` 本机一行的 hosts 带 `adopt: true`。
  - 2026-12-18 Host 小弟只读验：**没过（验收写法对不上）**。`rapp term ls --json` 只有 `busy`、`device`、`ok`、`terms` 四个键，没有 `hosts`；CLI 只转这两项（`rust/service/src/term_cmd.rs:111` 的 `told: &["busy", "terms"]`）。`adopt: true` 在 rapp-term 给界面的 list / watch 里（`rust/term/tests/serve.rs` 有测试）。改成在界面上验：卡片能拖到 Host 卡片上，就说明本机行带了 `adopt: true`
- [ ] 在 Mac 自带的终端里（不在 rApp 终端里）`rapp host adopt <编号>`：马上成功；`rapp term ls` 最后一列写「接管」；`rapp host status` 有「接管的终端」一段。
- [ ] 在 rApp 开的终端里 `rapp host adopt <另一个编号>`：退出码 7，手机「需要你」出「交给 Host：…」卡，点「允许交」后名单里有它。
- [ ] Host 自己跑 `rapp host adopt`：出卡写「Host 想要接管「…」」；Host 跑 `rapp host release`：直接还回。
- [ ] 接管的终端做完、出错：Host 被叫醒「东家交给你的终端 … 做完了 / 出错了」；停在确认框：东家手机上出，Host 不被叫醒。
- [ ] 重启电脑：接管的终端回来（原目录、原名字），`restart_ran` 是 convo 或 shell；Host 起来以前出卡等东家，Host 五分钟内起来就按 Host 的门禁过。
- [ ] 给接管的终端标「外部风险」：名单里没了；Host 被叫醒「被标成外部风险，已还给东家」。
- [ ] Windows：门禁（`scripts/check-windows.ps1`）在 Mac 上跑不了，合进 main 前没跑；Windows 集成 session 合并后跑一次。

## 接管终端第 3 段：rApp 显示和菜单，真机验收（SF-261218-03）

计划 `docs/superpowers/plans/2026-12-18-rapp-host-adopt-term-p3p4.md`。flutter 测试都过了；下面要装了新版的 Mac、手机各验一遍。
截图在 crew/adopt-ui-shots/。

- [ ] Mac 总览：文本终端卡片右键 →「交给 Host」：卡片挪到 Host 下，标「接管」；底部「已交给 〈Host〉 · 撤销」，5 秒内点撤销回「终端」组。
- [ ] 第一次交时提示行说「直接关窗会自己回来，要结束点退出」；再交不说。
- [ ] 接管的卡片右键 →「从 Host 收回」：回「终端」组，「接管」字没了。
- [ ] 本机栏（这台 Mac 自己的终端行）同样能交、能收回。
- [ ] 不能交的灰着带一行小字：Host 开的小弟「本来就归 Host 管」；外部风险卡片；别的电脑开的；Host 下岗时「这台的 Host 没在岗」。
- [ ] 对着还没升级的设备：「交给 Host」「接管终端…」灰着「这台要先升级」，点不动。
- [ ] 手机首页 Host 卡片「⋯」→「接管终端…」：勾一个终端，它在干活时挂在 Host 卡下；取消勾回去。
- [ ] 接管的终端停在一个普通的确认上（不是权限、提问那几种）：手机「需要你」收到；Host 自己开的小弟停在同样的确认上不进「需要你」。
- [ ] 接管的终端 10 分钟断 4 次被停下：「需要你」出「恢复」那一条。

## 接管终端第 4 段：拖，真机验收（SF-261218-03）

widget 测试只证明手势分支走对；下面这些要真机。触屏一条过不了，就把触屏拖去掉、只留菜单，写进这里和规格 §2.2.1 的决策记录。

- [ ] Mac：鼠标按住「终端」组的卡片拖：同一栏的 Host 卡片描一圈强调色、写「放到这里交给 Host」，移上去变实色；放下后卡片挪到 Host 下，底部「已交给 … · 撤销」。
- [ ] Mac：拖到别的设备那一栏的 Host 卡片上：那张不亮，放下什么都不发生。
- [ ] Mac：接管的卡片拖回同一栏的「终端」卡片（本机栏是「终端」那一段）：亮「放到这里收回」，放下回「终端」组。
- [ ] Mac：轻点卡片照旧进会话；按下后手抖一点点不算拖。Host 开的小弟、外部风险卡片、没升级的设备拖不起来。
- [ ] iPad、安卓平板各一台：总览列表滚动中长按、长按后拖、长按后松手各做十次：
  - 长按：轻震一下；不动松手 → 出菜单（注意：能拖的卡片，菜单是松手才出，不是按着时出）；
  - 长按后移动 → 拖起来，Host 卡片亮，放上去交出去，不出菜单；
  - 一按就上下滑 → 列表滚动，不拖、不出菜单；
  - 没有误拖、误开菜单、滚不动。

## dsh-tui 接入（SF-261218-09）

段 1–4 合进本机 main（2026-12-18）。规格 `docs/superpowers/specs/2026-12-18-rapp-dsh-tui-design.md`，计划 `docs/superpowers/plans/2026-12-18-rapp-dsh-tui.md`，报告 `/Users/bruce/rapp/agent/250068177/crew/dsh-dev-report.md`。

- [ ] 东家定：Host 默认能不能开 dsh-tui（`rust/net/src/trust.rs` DEFAULTS，现在不在里面，Host 开它要东家点允许）。
- [ ] 东家定：rApp 开 dsh-tui 时要不要带 `DSH_TUI_UPDATE_CHECK=0`、关遥测（默认 FEEDBACK_ONLY 发到 dsh-otel-collector.deepseeksvc.com）。
- [ ] 东家定：要不要请上游把确认框报成 `kind=permission`、加 `--model`/`--effort`/`--session-id`。
- [ ] 用量计数：加 `Provider::Dsh`，读 `~/.dsh/storages/session_projcache/sessions/*.json` 的 `record.rows.tokenUsage.val.totals`（会话累计，要自己做差）和 `record.rows.modelSelection.val.lastUsed`。真模型实测结构外面多一层 `record`（研究报告写的是 `rows.*`）。现在设置页只列不计。
- [ ] 卡片上提示「全放开」：页脚有权限模式（`workspace-write` / `danger-full-access`），holder 每秒已经在读页脚，能加；要定卡片上怎么显示。现在：送给 dsh 的 `/permission danger-full-access` 只有东家能点，Host 自检读配置里的 `defaultPreset`。
- [ ] 真模型：用东家给的中转跑通了，走 dsh 自带的 pi-ai `openai-completions` 线路（中转的 `/anthropic` 入口不行：流式里 text 块开头缺 `"text": ""`，dsh 报 MALFORMED_RESPONSE）。东家自己要用的话怎么配见报告。
- [ ] 注意：环境里有 `DEEPSEEK_API_KEY` 时，dsh 启动会拿它去请求 `api.deepseek.com/models`。第三方中转的 key 用别的变量名（pi-ai 线路的 `apiKeyEnv` 指过去），别让它发到官方。
- [ ] 真机（装了合并后的版本）：在 rApp 里开 dsh-tui（东家点允许），让它申请提权：卡片和手机出「允许一次 / 拒绝」，点了送 `a` / `r`；开它的程序用 `rapp term send <编号> a --no-enter --answer <号>` 被拒（only person）；卡片模型显示 V4F·H；`/model` 换成 pro 后卡片跟着变；结束 rApp 再恢复终端，预填 `dsh-tui --resume session-…`。
- [ ] Windows 门禁没跑（Host 同意先合）：改了 rust/term、rust/service、rust/patrol 的共用代码，已列入 `tasks/windows-handoff-2026-12-18.md`。

## Host 迷宫（组 B，feat/maze-s3）

Task 5–9 在 `feat/maze-s3` 上做完，Host 负责 Windows 门禁和合并。规格 `docs/superpowers/specs/2026-12-20-rapp-host-roles-maze-design.md`，计划 `docs/superpowers/plans/2026-12-20-rapp-host-roles-maze.md`，报告 `/Users/bruce/rapp/agent/250068177/crew/maze-b-report.md`。终审留下的小问题，Host 12-20 定为先不修：

- [ ] 按 Esc 前没看 Host 输入框里有没有打了一半的字。
- [ ] 梦境时东家直接在 Host 终端里打字，既不算东家动静，也不算新活。
- [ ] 每台设备每分钟要两次 `told`（东家动静的上报一次，迷宫判断一次），可以合成一次。
- [ ] `ai_usage_budget` 算这一份从什么时候开始，和组件的算法不一样；跨夏令时的那一份，`used` 可能显示 0。
- [ ] 组件停着的时候，东家第一次有动静会记晚；一次巡检只记最新的那次动静。
- [ ] 组件在按 Esc 的那一刻被停掉，会丢掉还没存下的那一分钟状态（没有害处）。

Host 12-21 定的下一单（合并单报告 `crew/maze-merge-report.md` §6）：

- [ ] 读不到 `rapp-host.json`（没有或写坏了）时，`view_now` 还按默认 30% 给设置页看，实际组件不进迷宫。改成说「读不到」，带上原因，三种语言的字都要补。
- [ ] `rapp tokens budget --json` 带上 `used`（服务的 `ai_usage_budget` 已经给了，CLI 没转出来）。

## Host 职责与迷宫（组 A，feat/maze-s1s2）

Task 1–4 在 `feat/maze-s1s2` 上做完，合进 `feat/maze`。报告 `/Users/bruce/rapp/agent/250068177/crew/maze-a-report.md` 第 5 节第 4 条。终审留下的小问题，Host 12-20 定为这一单不修：

- [ ] `rapp ctx ls --all` 有畅想家、但没有任何项目时，还是 exit 1、JSON `ok:false`。
- [ ] `rapp ctx pm free` 没有接假中心服务的端到端测试（像 `rust/cli/tests/ctx_pm.rs` 那样）。
- [ ] `rapp tokens budget --maze` 早上跑也说「今晚迷宫额度约…」（字是计划定的）。
- [ ] 服务的 `ai_usage_budget` 在异步线程上同步读 `rapp-host.json`（文件很小）。

## 实时文档第 1 步，真机验收（feat/live-doc）

三组合进 `feat/live-doc`、装上新版以后做；要手机解锁在手边。规格 `docs/superpowers/specs/2026-12-21-rapp-live-doc-design.md` §11，电脑和 hub 的报告 `/Users/bruce/rapp/agent/250068177/crew/live-doc-a-report.md`。先在电脑上打开：`rapp components on docs`，并确认看文档的手机在这台电脑上登录过。

- [ ] 延迟（录屏）：手机打开一篇 .md，电脑上改 20 次，看手机什么时候变。同一 Wi-Fi 19 次在 1 秒内；走中继（手机用 5G）19 次在 2 秒内。
- [ ] 停在中间读，电脑在前面插 20 行：眼前那段不跳。
- [ ] 让 Agent 连改 30 次：最后手机上的和文件逐字一样。
- [ ] 开着文档开飞行模式 5 分钟，期间改 10 次；关掉飞行模式，3 秒内一样。
- [ ] 锁屏 30 分钟再打开：3 秒内是最新的（iPhone 和安卓各一次，安卓在后台会断开所有连接）。
- [ ] 电脑合上盖子：1 分钟内手机写明不在线；打开后自己接上。
- [ ] 从 Wi-Fi 切到 5G：自己接上，不用点。
- [ ] 没登录过的手机点文档：组件开着时文档页写「先登录」，组件关着时不写、只有「刷新」；两种情况设备卡片都不因此变样。
- [ ] 打开一篇好几天没动的文档，和一篇关掉以后又改过的：写的都是文件的修改时间，不是现在。
- [ ] 开着终端和一篇文档，在组件页把「实时文档」关、开几次：终端不断。

## 实时文档第 2 步，真机和 note.md 验收（feat/live-doc-2）

合进 main、装上新版以后做；要手机解锁在手边。规格 `docs/superpowers/specs/2026-12-21-rapp-live-doc-step2-design.md` §15，合并报告 `/Users/bruce/rapp/agent/250068177/crew/live-doc2-merge-report.md`。先打开「实时文档」，再在它的设置里打开「允许在我的设备上批注和修改」。用一个新建的测试文件夹，不要用 sotvault。

- [ ] iPhone、安卓各一次：长按选字，系统菜单里有「批注」「高亮」「改这一段」。选半个链接、选表格里的字，也不乱。
- [ ] 改一段：手机显示已写进电脑，电脑上的文件跟着变，别的行一个字没动。
- [ ] 写一条「要 Agent 回答」的批注：`rapp doc notes` 看得到，`rapp doc reply` 以后手机 3 秒内看到回答。
- [ ] 开飞行模式改两处、写一条批注，杀掉 app 再开：三处都还在；关掉飞行模式，都写进去。
- [ ] 飞行模式里改一段，电脑上改同一段，再连上：只问一次，四种选法各试一次。
- [ ] 让 Agent 拿旧稿整篇写回：手机上说那句被盖掉了，点「恢复」回得来。
- [ ] 看旧版本、退回，再退回来：逐字一样。
- [ ] note.md 开着同一篇时，在手机上加批注：note.md 重新载入后认得出，批注没变成普通文字。note.md 里加的批注，手机也看得到。
- [ ] 两台手机同时开一篇：一台改，另一台跟着变，不丢字。
- [ ] 在访达里把文件「锁定」：手机上写着「这篇设成了只读，不能改」；解锁以后又能写。
- [ ] 登记过的文档，关掉它的终端：从设备的「文档」里还打得开。
- [ ] 把开关拨掉：手机上选字菜单里那三项没了，没送出去的还在「文档」里找得到。
- [ ] 日文的新文字给母语者看一遍。

终审留下的小问题，这一单没修：

- [ ] 连着回答几条批注时，`rapp doc reply` 的 `--at`（行号）在前一条写完以后可能过时；用 `key` 不受影响。
- [ ] 已有回答换成新回答时，旧回答下面的列表会留在 `.note.md` 里。
- [ ] 写入关着时，正在等的批注仍写「等文件没人动了就写进去」。
- [ ] 太长的批注会被截短，手机上没有说。
- [ ] hub 刚存好一条批注就被杀掉、还没来得及回 app，人再点一次「存」会有两条一样的。
- [ ] 很大的文档写一次，算位置那一步占着写锁。
- [ ] 数据目录和文档不在同一块盘时，临时文件会在文档旁边待大约 2 秒，自动提交的仓库可能把它提交进去。

## 实时文档第 3 步，真机验收（feat/live-doc-3）

合进 main、装上新版以后做。规格 `docs/superpowers/specs/2026-12-24-rapp-live-doc-step3-design.md` §16，合并报告 `/Users/bruce/rapp/agent/250068177/crew/live-doc3-merge-report.md`。准备：两台 Mac（下称「甲」「乙」）都装新版，都打开「实时文档」和它设置里的「允许在我的设备上批注和修改」；两台都建一个测试 Vault（同一个文件夹同步过去，`.notemd/vault-id` 一样），里面放 `plan.md`，三四个标题、每节几段、每段两三句。不要用 sotvault。手机解锁在手边。

- [ ] **三方各改各的，10 分钟**：甲、乙各开一个终端起 Claude Code，让甲的改第 1 节、乙的用 `rapp doc get plan.md --on 甲` / `rapp doc put plan.md --on 甲 --base <rev>` 改第 2 节，每隔一两分钟交一次；手机上同时一段段改第 3 节。看：10 分钟后文件里三方最后写的都在；手机「版本」里每一行写着谁（你、Claude Code（终端名 · 乙）、在电脑上改的）、改了哪一节；没有出现「两边都改了」。
- [ ] **rapp doc get/put，本机和 --on**：甲上 `rapp doc get plan.md` 看标准错误最后一行 `rev … n …`；改一句交回去，退出码 0；用 5 版以前的 rev 交，别人后来改的都还在；乱写一个 rev，说要先 `rapp doc get`；`--exact` 时文件变过就不写。乙上同样用 `--on 甲` 各做一遍。再在乙上对一篇甲没登记、也不在 Vault 里的文件 `get --on 甲`：说要先 `rapp doc open`。
- [ ] **三方改同一句，二选一**：甲的 Agent 先 get；手机上改第 1 节第 1 句；电脑上直接改同一句；再让 Agent 交改了同一句的整篇。看：Agent 退出码 2，打出「现在：…」「你的：…」，文件没被它动；手机上「有 1 处两边都改了」，点进去是那一段、那一句并排；四种选法（用我的、用现在的、两句都留、另存一份）各试一次，结果和按钮说的一样；文件里从来没有 `<<<<<<<`。
- [ ] **改一节时 Agent 在等**：手机上 ⋯ →「改这一节」打开编辑框不关；甲上让 Agent 交改到这一节的整篇。看：电脑上的状态行写「{手机名} 正在改「…」」；`rapp doc put` 停着不回；手机上存了或取消以后它马上写完，打出等了几秒；手机一直不关，30 秒后它也写进去。改别的节的不等。
- [ ] **改整篇**：短文件 ⋯ 里有「改整篇」，长文件（去掉批注超过 16 KB）没有、说「太长了，不能整篇改，改一节吧」。
- [ ] **自动补回**：手机上改一句，等写进去；在电脑上用别的编辑器打开改之前的那份存回去（盖掉它）。看：5 秒后那句自己回来了，版本里多一行「自动补回」，手机上「你改的那句被盖掉了，已经补回去了」；点「不用了」，回到盖掉它的样子，提示没了；再盖一次：只提示「要恢复吗」，不再自己补。点「留着」那条也走一遍。
- [ ] **对比两版**：手机「版本」里长按一行 →「和现在比」「和这一版比」。看：改的、加的、删的标对，只改一个字的也看得出；没变的连着 3 段以上收成一行，点开展开；每块上面写着第几版、谁改的。深色、浅色各看一眼。
- [ ] **换一台为主（合上盖子）**：手机开着甲上的 `plan.md`，然后合上甲的盖子。看：顶上「甲 不在线」那一行旁边有「换一台为主」；点了列出乙，写着那份是几点的、和手机上的差几处；手机上先改两处（还没送出去），再换。看：两次确认；换完页面自己打开乙上那篇，顶上「现在以 乙 为主（日期 换的）」；那两处写进了乙的文件。
- [ ] **原来那台回来、拿过来、换回去**：甲合盖期间在甲上的终端里（开盖前别连网，或用另一个账户）改一句；打开甲的盖子。看：甲上那篇的状态行「这篇现在以 乙 为主」，甲上 `rapp doc put plan.md` 被拒、说用 `--on 乙`；手机上「甲 上还有 1 处是换走以后改的」，点开能一处一处「拿过来」，拿完乙的文件里有了；再点「换回 甲」，确认两次，回到甲为主，乙上那篇写入被拒。两台都在线时也能换回去。
- [ ] **iPhone 和 OPPO 各一遍**：上面「改一节」「对比两版」「二选一」「换一台为主」在两部手机上各走一次。OPPO 上不动选字菜单（coloros-menu 那几项照旧）。
- [ ] **日文给母语者看**：第 3 步新加的字（规格 §13.1 那张表，加上「この文は両方で変更されました」「取り込む」那几句）请母语者看一遍。

合并时留下、没修的（两遍审查里没修的，详见合并报告）：

- [ ] 换走以后，原来那台上还没选的二选一，手机上看不到、选不了；换回去以后又看得到（规格 §11.6）。
- [ ] 换回去时 `doc_take` 失败、撤回也失败（或 hub 在两步中间退出）：两台都拒写，待发的卡在「这篇现在以…为主」，再换一次就好（规格 §11.6）。
- [ ] 另一台电脑处理 `--on` 的整篇交超过 45 秒时，命令收到 `not ready`，那边其实可能已经写了；再 `rapp doc get` 看得到。
- [ ] 等手机放手的那 30 秒里，命令交的整篇每 200 毫秒合一次，大文件费 CPU。
- [ ] 换走又换回来以后，批注的标记修复被挡过一次的，手机上可能显示「原文已经变了」。
- [ ] 自动补回刚记下、还没写就被换走：这一处以后只提示「要恢复吗」，不再自己补。
- [ ] 每次写都读一遍 `moved.json`；换走的文档很多时会慢一点。
- [ ] 版本菜单回来以后用的是那一行的 context（C 组审查第 11 条），没见到出错。
- [ ] 截图里看出、没改的：长按菜单盖住署名；深色下删除线看不清；「拿过来」点了没有文字反馈；副标题颜色。

## Linux 0.15.251 版本跟随对齐发布（合并覆盖 0.15.246–0.15.251，2026-12-21）

- [x] 严格跟随上游 macOS 已发布 `v0.15.251`（Release ID `490725123`，上游提交 `e242fae54`，合并覆盖 `feat/dsh-tui`、`fix/one-host-terminal`、`feat/i18n-base` 含 Linux GTK3 `rapp_words.h`、`feat/gtm`、`feat/maze` & `fix/maze-ui`），不抢先升级版本号、不改动版本文件或新建 tag。
- [x] 全量验证通过：Linux 脚本/桌面/画布测试、官网测试（95/95 pass, 1 skipped）、Flutter 3.50.0 `analyze` + `platform_caps_test` + 新增测试、Rust `--release --locked` `rapp-patrol` / `rapp-service --lib host`（255/255）与 5-crate `clippy -D warnings`；隔离包测试 `test-linux-terminal-service.py` 与 `unshare -r -n` `test-linux-bundle.py` 全过（`91` 文件 / `16` ELF `ldd-clean` / `rapp-gui` 零 WebKitGTK 直链）。
- [x] 3 个 Linux/Omarchy 产物（`tar.gz` `02f4ab1f…`、`pkg.tar.zst` `a0bd67bb…`、`SHA256SUMS` `8d80a95d…`）已上传至 `v0.15.251` Release 并校验全部 9 个资产 `state=uploaded`，同步更新 `website/releases.json`、`website/README.md` 与 `docs/superpowers/plans/2026-12-21-linux-015251-parity.md`。

## 项目视图里 Host 组只出本项目的，真机验收（SF-261224-01，fix/sf-host-scope）

装了合并后的版本再做。规格 `docs/superpowers/specs/2026-12-11-rapp-card-groups-design.md` 的 2026-12-24 决策记录。准备：本机 Host 在岗；建两个测试项目甲、乙；让 Host 各开一个小弟（`rapp term new` 从 Host 终端里开），一个归甲、一个归乙；再把一个人开的终端「交给 Host」，归甲。

- [ ] 电脑总览进甲：Host 卡下只有甲的小弟和交给 Host 的那个；乙的小弟不在 Host 卡下，在这一列最下面的「其他 N」里，点开看得到。
- [ ] 切到乙：只见乙的小弟；甲的两张都在「其他 N」里。
- [ ] 回「全部」：三张都在 Host 卡下，和改之前一样。
- [ ] 自由区：Host 卡照旧在最上面；甲、乙的小弟都不在 Host 卡下。
- [ ] 甲的小弟再开一个终端，把新开的归乙：进乙，新开的那张挂在 Host 下一级，卡上写「由 〈甲的小弟〉 开的」，甲的小弟不跟着出来。
- [ ] 进甲：顶上「项目」块的会话数、「等你」「在忙/空闲」的数，和这一列看得到的卡对得上（乙的小弟在忙时，甲的「在忙」不算它）。
- [ ] 别的设备（不是本机）那一列同样试一遍甲、乙、全部。
- [ ] iPad 上同样看一遍甲、乙。

## 圆桌 S8：草图全套对一遍留下的（feat/chat-s8，2026-12-25）

子 agent 用假数据截图对了草图 01–11（截图在 /Users/bruce/rapp/agent/250068177/crew/rt-s8-shots/，对的时候还没并进 S6 的大群页）。圆桌的画布在测试里出不来，画布上的座位、记号、淡线没在这一轮核对。

明显的毛病（规定）：
- [x] 圆桌探出的等你卡片是框中框：外层 `RtAskCard` 一层，里面 `ChatPinnedAsk` 又一层边框和外边距（草图 04 是一层橙框）。（rt-desk 412061a59：一层强调色框）
- [x] 窄窗口（< 700）打开聊天以后，汇总按钮出现两次：顶栏右边一个，聊天页上面那一行又一个，那一行只剩这个按钮。（rt-desk 412061a59）
- [x] Pad 上的聊天页没有「按住说话」：`RtChatPageBuilder` / `rtChatPage` 没有 `hold` 参数（草图 06、08，规格 §6）。（rt-desk 412061a59）
- [x] 手机列表 `ChatListRow`、Paper 主题下的 `RtAvatar`：离线和等你是同一种强调色粗圈，离线也不调暗（规格 §5.3：离线是三角、整个调暗）。（rt-phone bb5d31497：共用的 `ChatAvatar`，离线 ▲、图和圈调暗，Paper 改灰）
- [x] 手机列表的圈：有话说现在是细的暗圈，和空着一样（规格：变亮、加粗）；在干活是活动色圈（规格：圈原样）。窄窗口的 `RtAvatar` 又是另一套。两处统一。（rt-phone bb5d31497：两处都是 `ChatAvatar`，正中有记号）
- [x] 「找不到 X 的终端。」和「离线 · 上次看到的」那条是灰底，草图 07 是橙框、淡橙底，前面有 ▲。（rt-phone bb5d31497）

和草图、规格不一样的：
- [x] 探出的卡片固定在画布左下，不从座位探出、没有连线（S4 报告「我定的」第 3 条有原因；规格 §5.4 是从座位探出）。（rt-desk 412061a59：app 照页面的适合窗口算座位位置，卡片从座位朝桌心探出，页面画连线；平移缩放后卡片不跟，连线跟）
- [x] 卡片上的问题是正文字号（§5.4 要大字）。（rt-desk 412061a59：1.2 倍）
- [x] 同一件事两种写法：圆桌卡片「{name} 在等你」(`rtWaitsForYou`)，聊天页「{name} 等你」(`chatWaitsFor`)。（rt-desk 412061a59：统一 chatWaitsFor）
- [x] 手机列表行不写来源：`ChatHost.fromHost` 有数据，草图 09 写「来自 小布 …」（§5.7）。（rt-phone 80a33ae06）
- [x] 手机列表有话说那一行用了次要色，窄窗口列表用正文色，两处不一致（§5.3：正文色）。（rt-phone 80a33ae06：手机改成正文色）
- [x] 圆桌上盖着聊天页时，圆桌顶栏的「<」和聊天页的「←」叠在一起，容易点错（草图是右上角 ×）。（rt-desk b67838c41：rtChatPage 传 closeAtEnd: true）
- [x] 选了「排到后面」时按钮变宽，手机上输入框被挤成两行（`03-chat-working-queue-first.png`）。（rt-phone bb5d31497：「说」定宽，「排到后面」小字写在它下面）
- [x] 「没送到」那一行出来以后列表没跟着滚，刚送的那句被挡住一半：上真机确认。（rt-phone bb5d31497：说了、没送到以后滚到底，测试里复现过再修好）
- [ ] 真机上再看一眼：手机聊天页说一句没送到（它在忙），最后一句整句露在输入栏上面。
- [x] 手机聊天列表每一行没有指标条、「聊天」标题栏右边没有东家的两条：这块根本没有，不是「还没接入」（hub 不转 `metric_ls`，规格 §7.1）。（rt-phone 80a33ae06：界面做好了，数据由 `ChatListPage(metrics:)` 给，没有就写「还没接入」）
- [x] 手机聊天列表接上 hub 的 `metric_ls`（rt-metric 合进来以后，在 `phone_shell.dart` 给 `ChatListPage` 传 `metrics:`）。（rt-metric feat/rt-metric：`phoneMetricSource(state).ls`，等 Windows 门禁后合）

示例、可以以后再说：按住说话那一层在屏幕底部正中（草图贴着头像、有声波）；长按「说」弹出的两项压住了按钮；输入框空时「说」是暗的；「停」没有 ■；回答按钮是「拒绝 / 允许」（草图「不要 / 好」）；聊天页抬头没有头像、职责不是小标签；圆桌顶栏没有「5 位在 · 1 位离线」；每句没有时间。
  - rt-phone bb5d31497 做了其中聊天页共用的几样：长按「说」的两项出在按钮上面；「停」有 ■；回答按钮「不要 / 好」（`ReplyActions.words`；工具自己的字如「允许一次」照旧）；聊天页抬头有头像、职责是小标签；每句有时间。「说」在输入框空时仍是暗的（没字可发）。圆桌那几样（按住说话贴着头像、顶栏几位在）归 rt-desk。
  - 圆桌盖着聊天页的两个返回键：`ChatPage(closeAtEnd: true)` 已在 bb5d31497（× 在顶栏最右），圆桌那边由 rt-desk 接上。
  - rt-desk 412061a59 做了圆桌那几样：按住说话那层贴着被按住的头像、头像外三圈声波（不动）；顶栏「5 位在 · 1 位离线」。

rt-desk 12-25 东家追加的（都在 fix/rt-desk）：
- [x] 设为上位：长按圆桌座位上头像以外的地方、窄窗口或手机聊天列表的一行，菜单「设为上位」（已是上位打勾），东家座位的称呼跟着变。Mac 右键要改原生，没做。（8178dbe48）
- [x] 上位在左手 / 右手：全局设置和圆桌顶栏设置，默认左手；右手整圈镜像，手机列表不变。（bbd6688cb）
- [x] 圆桌自由拖放、记住位置（同步文档 rt-spots）、落在桌外或别人身上挪到最近空地、「排整齐」和 8 秒「撤销」。（fc1569972）从后排拖进已满第一圈和最近一位换座位（2d9cc8f9e）。
- [x] 职责标签「PM · rApp · wiz」「畅想家」：座位、窄窗口列表、手机列表、聊天页顶栏；项目 uuid 换成项目名，换不出来只写 PM。（2fd37d633）
- [ ] 截图：东家跑 `sh /Users/bruce/rapp/agent/250068177/crew/rt-desk-shots/harness/run.sh`（10 张），对草图 03/04/05 再改。
- [ ] 真机：Pad 上拖座位不会误平移、按住不动还是说话；Mac 上拖完松手那一下 place 能过原生层（规则说拖完那下放行，没在真机上试过）。
- [ ] 第一圈上限、入职日、后排排法：rt-ring（feat/rt-ring）合进来以后，「排整齐」只决定谁在第一圈，后排交给服务。

要东家定的：
- [x] 手机首页底部「按住说话，跟助理说」还是把话记在手机上（规格「首页不动」）。要不要改成对接话的人说（和大群不点名一样）？要改的话，「助理」那页可以改成只读，或者把记下的话导进大群。（东家 12-25 定了改；rt-phone 80a33ae06：「按住说话，在大群里说」chat_say 给接话的人；送不出去就开大群、话放进输入框写原因；「助理」页只读）
- [ ] 日文的新字（`chatBusyTitle`、`chatBusyIs`、`chatBusyNote`、`chatEarlierNotes`）给母语者看一遍。

## 电脑上点开文档默认用自带阅读页：真机检查（desk-reader，分支 `fix/desk-reader`，2026-12-25）

装了合并后的版本再做。Mac 上做一遍，Windows、Linux 有机器时各做一遍。准备：一个开着的文字终端，里面 `ls` 出一个 .md、一个 .txt、一张 .png、一个 .html、一个 .pdf、一个 .sh。本机的终端和别的电脑的终端各试一次。

- [ ] 点 .md、.txt、.png：在 rApp 里整页打开阅读页，不弹系统程序。顶栏有返回、文件名、「用外部程序打开」、完成(×)；Markdown 有两个以上标题时有大纲。
- [ ] 阅读页点「用外部程序打开」：系统默认程序打开它（.md 是你设的编辑器）。没有默认程序的文本进文本编辑器（Mac 是 TextEdit、Windows 是记事本），其他在文件夹里显示并提示。
- [ ] 点 .html、.pdf：照旧交系统（浏览器、预览）。点 .sh：只在文件夹里显示，提示「这个文件能运行，没有直接打开」。
- [ ] 一张很长的截图（高度超过 16384 像素）：电脑上也进阅读页，看得清、能滚。
- [ ] 阅读页里点 Markdown 的相对链接：.md 在 rApp 里再开一页；.pdf 交系统。返回、完成都能回到原来的界面。
- [ ] 能做分享外链的设备：顶栏有「分享」，点了直接出外链；不能做的不出「分享」。
- [ ] 「收到的文件」列表里点一个 .md：同样进阅读页。
- [ ] 窗口拉宽：Markdown 正文在中间一栏（约 760 宽），两边留白，鼠标在留白处滚轮也能滚；.txt、代码文件和图片照旧用满整个窗口。窗口窄于 760 时正文跟着窗口宽。
- [ ] 手机、平板：点开文件和以前一样（阅读页没有「用外部程序打开」）。
- [ ] Finder、资源管理器里双击 .md 和以前一样，rApp 没登记成打开方式。

## 可靠性第 1 步（2026-12-19-rapp-reliability-step1-design.md）真机检查

规格 §11.2。A、B、C 做了（feat/reliability-1，已合 main）；D、E、G 做了（feat/rel-dg，已合 main 74590222f，随 0.15.282 发）；F 归 rel-f。

- [ ] 中心服务那台断网 10 秒再连上：别的设备上 `rapp center` 一直显示在用它，`rapp emit` 不报 `no_center`。设备一侧（A1–A4）不靠中继；中继那一侧（A5）要中继镜像重新发布、东家重新部署后才生效。
- [ ] B：发一个新版本。有 Host 的设备 5 分钟左右自己装上，Host 的终端里没有多出一句话；Host 正在干活的那台，干活没被打断。没开 Host 组件的设备照旧在没人用时装。
- [ ] B：清单带 `host` 那句（打包时设 `RAPP_HOST_NOTE`）：装完 Host 收到一次「巡检：已升级到 <版本>。要你做：<那句话>」，同一版本不再说。
- [ ] B：有 Host 的设备「自动升级」关着：不装；收到一条普通通知「有新版本…自动升级关着…」，同一版本一次。（森·太一 12-25 定，等东家看）
- [ ] B：GitHub 很慢或连不上时，服务日志里看到换了来源 / 用了系统代理（`update_proxy`）。
- [ ] C：让 Host 跑一条 `sleep 900`：10 分钟后手机「需要你」里有一条「<Host> 这一轮已经 N 分钟了…」；这一轮结束它自己收回。这时从另一台 `rapp host send --on` 它，被拒的话里有多久和起因。
- [ ] D：一台真机上 `rapp doctor` 的输出读得懂，每行「→」后面的话照着能做；拔网线再跑一次，指的是中继或出去的路那一行，退出码 1。`rapp doctor --net` 一台一行，离线那台写「离线」，不影响退出码。
- [ ] D：Host 跑一条 `sleep 900` 的那 10 分钟里跑 `rapp doctor`：Host 那行「这一轮已经 N 分钟：「…」」，退出码 8。
- [ ] E：升级后不动手，`rapp host status` 的「技能」全是「是这个版本的」；服务日志有一条 `host_skills`（换了哪几个）；Host 下一次被叫醒的话尾有「rApp 升级后更新了技能：…，用到时重新读」，只一次。
- [ ] E：先手改一个技能文件，再升级：那个文件一字没动，`rapp host status` 写「是旧的，你改过所以没换」，`rapp doctor` 的「Host 的技能」是「!」。
- [ ] G：表里每一种工具各起一次（claude、codex；agy、opencode、dsh-tui 是 `none`，看它们不带），对它说「让本机 Host 去问另一台设备一件事」：它运行了 `rapp host send`。（看的是模型的表现，用来决定这一行进不进表，不算门禁。规格 §10.7 这五行只查过 `--help`，没真起过会话。）
- [ ] G：Host 自己的终端里起 claude，不带那句话（`ps -o command` 里没有 `--append-system-prompt`）；`local/term.json` 写 `"hostHint": false` 后新开的终端也不带。
- [ ] G：有 Host 时 `rapp --help` 头三行是「这台设备：…，Host「…」在岗」等三行；关掉 Host 组件后没有。
- [ ] G：fish 用户（本机没装 fish，钩子的 fish 那份没跑过）：装上 fish、把它设成 rApp 终端的 shell，起一次 claude，参数里有那句话。

F 备份（feat/rel-f，已合 main 6c782f620，未发版）：

- [ ] F：第二台电脑什么都不设，第二天 `rapp center backup` 看到两台都有轻的那一档（「中心服务记着谁留了」里两台都在「轻的」）。开着中心服务的那台两档都有。
- [ ] F：在第二台上运行 `rapp center backup full on`（要在自己的终端里，Host 的终端里会被拒）；第二天它也在「重的」里，`~/rapp/local/center-backups/<store>/` 下多一份 `…-full`，最多留 3 份。
- [ ] F：在第二台上 `rapp center restore <那份快照的目录>`：确认那一步列出时间、档、各块大小和回不来的几块；恢复后中心服务在第二台上起来，座位、项目经理和畅想家、常用语都在；原来的 `local/center/` 改名成 `center.replaced-<时间>/` 留着。几分钟内各台 app 把快照以后改过的常用语、布局、钉住的文字交上来（app 见到新 store 当第一次接上）。恢复完把原来那台的中心服务关掉，免得开着两个。
- [ ] F：Windows 上同样看一遍 `rapp center backup`、`now`、目录权限（只有本人能读）。

## 圆桌数据进中心服务（feat/rt-data，2026-12-31）

规格 `docs/superpowers/specs/2026-12-31-rapp-roundtable-data-design.md`，计划 `docs/superpowers/plans/2026-12-31-rapp-roundtable-data-store.md`。

- [ ] Windows 门禁：多了一个 C 依赖（libwebp），还没在 Windows 上编过。无界面 Linux 包也要编一次。
- [ ] pty 那一批测试（rapp-term、svc-macos 等）要在沙箱外跑。
- [ ] 圆桌先发版，再从那个 tag 重出手机页，用 `gui/pages/vendor-char-table.mjs` 换进来；分支里放的那份是没发版的提交出的。
- [ ] 装上以后，开着圆桌的每台 Mac 各跑一次 `rapp host wear import`，看七位的穿着没变。
- [ ] 把现在的底图存成第一套主题并选用（`rapp rt theme save <目录> --name <名字> --use`），再看手机和另一台 Mac。
- [ ] 真机：手机断网重开圆桌，人和背景都在，标成离线；没有主题、没有导出时是自带的那套。
- [ ] 技能 `rapp-host-look`、`rapp-host-draw` 改用 `rapp host wear`。
- [ ] 各台都升级以后，退掉导出（`rt_index`、`rt_file`、`rapp-roundtable export`）。
- [ ] 以前就有的问题：中心服务改完约 1 秒才存盘，关掉它或退出 rApp 时是直接杀的（`rust/service/src/companion.rs`），刚写的那一下可能丢。要让它收到退出信号先存盘。
