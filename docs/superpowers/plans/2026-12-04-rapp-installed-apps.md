# 选应用 6b：Mac 列出装了的应用（feat/installed-apps，2026-12-04）

来源：plans/2026-12-04-rapp-session-phone-roadmap.md「选应用」第 4 条；sotvault RAPP-261204-02；接着 6a（plans/2026-12-04-rapp-pick-apps.md）。
只做 macOS 被控端；Windows、Linux 以后单独做（Windows 要在 Windows 机器上过门禁）。

## 改了什么

- **被控端（Swift）**：新命令 `rapp-host list-installed [--json]`，输出 `{"apps":[{"app","name","uses"?,"last"?}]}`。
  - 找 `/Applications`、`/System/Applications`、`~/Applications` 下的 `.app`，每处再往下看一层文件夹（`Utilities`、厂商文件夹）；不进 `.app` 内部。
  - 跳过：没有 bundle id 的、`LSBackgroundOnly` / `LSUIElement` 为真的（后台、只在菜单栏的）、rApp 自己（`com.rapphub.rapp`、`com.rapp.rapp`）；同一个 id 只留第一处。
  - 名字用 Finder 的显示名（随系统语言），去掉残留的 `.app`；使用记录读 Spotlight 的 `kMDItemUseCount` / `kMDItemLastUsedDate`（秒）。
  - 排序：最近用过的在前，再按使用次数，再按名字。
  - 逻辑在 `Sources/RappCore/InstalledApps.swift`（可测），`Sources/rapp-host/main.swift` 只接上 Finder 名字和 Spotlight。
- **host-core**：认得 `list-installed`，回 `{"ok":false,"error":"not supported"}`、退出码 1（和 `stay-awake` 一样）；PORTING.md 的对照表、摘要同步。
- **协议**：新请求 `list_installed`（`Op::ListInstalled`），回 `{"ok":true,"apps":[…]}`。按仓库惯例加可选 op 不升协议版本：旧设备答 `unknown op`，但 GUI 根本不会去问——只问 `list_apps` 的 capabilities 里带 `installed: true` 的设备。
  - 服务（`rust/service`）：`installed` 能力只在 macOS、有图形 host、不在登录前模式时给；`list_installed` 跑 `rapp-host list-installed`，结果在服务里留 1 分钟，最多回 300 个（`INSTALLED_MAX`，留在 64 KiB 行限制以内）；访客（没登录的中心服务访客）不能问（`guest_may` 不放行）；成功不写访问记录，失败才写。
  - hub：新命令 `{"cmd":"installed","id"}` → `{"event":"installed","id","apps"}`。
- **app（gui）**：
  - `HubClient.installed(id)`、`InstalledApp`。
  - `MainState.loadInstalled(id, {again})`：只在 `listsInstalled(id)`（macOS 且有 `installed` 能力）时问；同一台正在问时不重复；`again`（菜单打开）超过 1 分钟才再问，不带 `again`（设备页）只问一次；失败保留旧的。`readApps(id)` = 重读正在运行的 + 读装了的（菜单打开、设备页选中设备时用）。删除设备时一并丢掉。
  - `device_apps.dart`：列表变成 ★ 常用 → 经常打开 → 正在运行 → 最近打开过 → **其他应用**。其他应用 = 装了、上面都没列出的，按系统的最近使用、次数、名字排；行上照旧写「没在运行」，点一下按 id 启动（同 6a 的打开路径，也会记入打开次数）。筛选框一样能搜到。
  - 「经常打开」先按 rApp 里打开的次数，次数一样时看系统的使用次数，再看在 rApp 里最近一次打开。
  - 名字：没运行的应用优先用装了的列表里的名字（Mac 当前语言下的显示名），`appNameOf` 也会用它。

## 文件

- 新增：`Sources/RappCore/InstalledApps.swift`、`Tests/RappCoreTests/InstalledAppsTests.swift`
- 改（Swift）：`Sources/RappCore/WorkerCLI.swift`（`.listInstalled`）、`Sources/rapp-host/main.swift`、`Tests/RappCoreTests/HostCoreFixtures/CLIFixtures.swift`（加 4 个参数样本）、`rust/host-core/tests/fixtures/cli-args.json`（重新生成，只多了这 4 条）
- 改（Rust）：`rust/host-core/src/{cli,run}.rs`、`rust/host-core/PORTING.md`、`rust/host-core/tests/cli.rs`、`rust/net/src/msg.rs`、`rust/service/src/{workers,peer}.rs`、`rust/hub/src/lib.rs`、`rust/testkit/src/bin/fake-rapp-host.rs`、`rust/testkit/tests/{service,hub,device_password,host_session}.rs`
- 改（Dart）：`gui/lib/hub_client.dart`、`gui/lib/ui/{device_apps,main_state,open_apps_menu,devices_tab}.dart`；测试 `gui/test/hub_client_test.dart`、`gui/test/ui/{device_apps,main_state,overview,devices_tab}_test.dart`

## 测试

- Swift：`InstalledAppsTests`（临时目录里的假 .app：过滤、一层子文件夹、去重、排序、名字、JSON、参数）；CLI 样本。
- Rust：`msg` 线格式；`workers` 能力只在图形 Mac 上、列表截断和错误；testkit `list_installed_is_kept_a_minute`（假 host 只被调一次）、hub `installed` 命令、访客被拒、host-core `list_installed_is_not_supported` + 参数样本 + 对照表。
- Dart：分组 / 排序 / 去重 / 筛选 / 不能按 id 启动时不列；`loadInstalled` 的懒加载、1 分钟、旧 Mac 不问、Linux 不问；菜单和设备页的 widget 测试；HubClient 解析。
- 改了的旧测试：testkit `service.rs` / `hub.rs` 的 `caps()` 在 macOS 上多了 `installed: true`。

## 自己拍板的细节

1. **不另开协议版本**：加可选 op 是仓库惯例（`peek`、`load`、`components` 都没升），靠 capability 决定问不问。
2. **缓存放服务里**（`Workers`），因为 `rapp-host` 是一次性进程；1 分钟。GUI 也按 1 分钟节流。
3. **最多 300 个**，按最近使用截断：本机实测 71 个、4.4 KB、0.7 秒；300 个约 20 KB。
4. **「其他应用」放在「最近打开过」后面**：打开过的比只是装了的更相关。
5. **「其他应用」行仍写「没在运行」**，和 6a 其他没运行的行一致（同一个行组件）。
6. **加载中不显示提示**：先出正在运行的，装了的到了就补在底部，不加「正在读取」字样。
7. **Spotlight 没有记录的**（从没打开过）排在最后，按名字。
8. **`installed` 能力只看 macOS + 图形 host + 非登录前**；Windows 的 `permissions.platform` 有值时不给（以后 Windows 做了再开）。
9. **成功的 `list_installed` 不写访问记录**（菜单一开就问，像 `logs`、`ping`）；失败照写。
10. **只看一层子文件夹**，不看 `/System/Library/CoreServices`（Finder 等常驻的总在运行）。

## 没做 / 以后

- Windows（开始菜单 / 注册表里的已安装程序）、Linux（.desktop 文件）：以后单独做，Windows 要过 Windows 门禁。
- macOS 最小化 / 隐藏的应用仍不算「正在运行」（`list-apps` 只看屏幕上的窗口）；它们现在会出现在「其他应用」里，点一下照样切过去。
