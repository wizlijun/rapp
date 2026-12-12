# rapp app 第 2 段：被控端执行 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development（东家 2026-12-12 选的方式）。

**Goal:** 在装了 app 的那台 Mac 上，`rapp-host app` 能对 Claude、Antigravity、Grok Bot 真的列出、发话、等、读回复。

**Architecture:** 一个请求一个进程：标准输入一段 JSON，标准输出一行 JSON，退出码分情况。请求的处理全在 `RappCore`（对着抽象的设备测）；`rapp-host` 只实现读控件树和动手。第 3 段由服务拉起它。

**Tech Stack:** Swift 5.9；RappCore 只 Foundation；rapp-host 用 ApplicationServices / AppKit 公开接口。

**Spec:** `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（0.1 优先）；依据 `…-probe-results.md`；参考实现 `probe/app-p0` 分支的 `probes/app-p0/appprobe.swift`（在 `/Users/bruce/git/rapp/.worktrees/app-p0`）。

## Global Constraints

- 只做规格 0.1「提供」的部分。只用公开系统接口；不开调试端口、不注入代码；不启动没在运行的 app；不切换对话；不回应 app 自己的确认框。
- 任何一步核对不过就停，结果里带是哪一步。核对结果只用 5 个词：已核实、无法核实、疑似没生效、部分生效、被拒绝。
- 「有人在用」按 60 秒算；判断时扣掉自己投的事件。
- 不还原有人在用时的最小化窗口；为发话还原的窗口，取完结果最小化回去。
- 退出码：0 成功；1 app 没在运行或没有主窗口；2 用法不对或这句话不能发；3 其他（没权限、锁屏、缺数据文件）；10 有人在用；11 在忙；12 没有配方；13 某一步核对不过；14 对话对不上；15 对话被切走或多了别人的话；16 超时，还在忙。6、7 留给第 4 段（没同意、还在等东家）。
- 给人看的原因用中文大白话。回复正文、发出的话不写进任何日志。
- 这台 Mac 是共用的：编译和测试用 `nice -n 19`，不并行压。不改版本号、不打 tag、不 push。
- 在 `.worktrees/app-p2`（分支 `feat/app-host`）里做。

## Review Focus

1. 上一条命令投的按键让系统空闲时间清零，紧接着的下一条命令把自己当成人，一直报「有人在用」。→ Task 2。
2. 发话失败时，为它还原的窗口没有最小化回去。→ Task 3。
3. app 还在回答上一句时又发一句：应报「在忙」，一个字不写。→ Task 1。
4. 同一个 app 同时来两条命令：第二条等第一条做完，不能交错打字。→ Task 4。
5. 回复还没说完就 `read`：应报「还在忙」，不交半截正文。→ Task 3。

---

### Task 1: 发话前查忙、能最小化回去、app 有名字

**Files:** Modify `Sources/RappCore/AppActions/SendTransaction.swift`, `AppProfile.swift`, `gui/assets/app_actions.json`; Test `Tests/RappCoreTests/AppSendTests.swift`, `AppProfileTests.swift`

**Interfaces (Produces):**
- `SendOutcome` 加 `case appBusy`。
- `AppDriver` 加 `func minimize()`。
- `AppProfile` 加 `name: String`（JSON 里必填：`Claude`、`Antigravity`、`Grok Bot`）和 `public func matches(_ query: String) -> Bool`：不分大小写、不计空格和连字符，等于 `id` 或 `name`，或 `grok` / `antigravity` / `claude` 这样的 `name` 第一个词。
- `public func isBusy(_ window: UINode) -> Bool`（任一忙标志在），`ReplyWatch` 改用它。

规则：`performSend` 在对话名核对通过、查草稿之前，`isBusy` 为真 → `appBusy`，什么都不写。

- [ ] 测试：`testBusyAppIsLeftAlone`（Claude 带 Stop response → `.appBusy`，调用列表里没有 setValue/type/press）；`testProfileNames`（`claude`、`Grok Bot`、`grokbot`、`grok`、`antigravity-app` 各匹配到对应的那一个，`gpt` 一个都不匹配）。
- [ ] 跑失败 → 实现 → `nice -n 19 swift test --filter 'App.*Tests'` 全过 → 提交 `feat(app): 发话前查忙，app 有名字`。

### Task 2: 扣掉自己投的事件

**Files:** Create `Sources/RappCore/AppActions/HumanIdle.swift`; Test `Tests/RappCoreTests/AppHumanIdleTests.swift`

**Interfaces (Produces):**

```swift
public struct PostRecord: Codable, Equatable { public var firstAt, lastAt, idleBefore: Double }   // 时间是开机以来的秒
public func humanIdle(systemIdle: Double, record: PostRecord?, now: Double) -> Double
public func posting(_ record: PostRecord?, systemIdle: Double, now: Double) -> PostRecord        // 每次投事件前后各调一次
```

规则：没有记录，或 `now < lastAt`（重启过）→ `systemIdle`。`systemIdle < (now - lastAt) - 0.5` → 我们投完以后有人动过 → `systemIdle`。否则 → `idleBefore + (now - firstAt)`。`posting`：若这次之前没人动过（上面第三种情况），保留 `firstAt`/`idleBefore` 只更新 `lastAt`；否则 `{firstAt: now, lastAt: now, idleBefore: systemIdle}`。

- [ ] 测试：`testNoRecordUsesSystemIdle`；`testOwnPostsDoNotCountAsHuman`（人闲了 300 秒，投了一批，30 秒后 `humanIdle(systemIdle: 30) ≈ 330`）；`testHumanAfterOurPostCounts`（投完 30 秒，systemIdle 5 → 5）；`testSecondBatchKeepsTheOriginalIdle`；`testRecordFromBeforeRebootIgnored`。
- [ ] 跑失败 → 实现 → 过 → 提交 `feat(app): 判断有人在用时扣掉自己投的事件`。

### Task 3: 请求的处理

**Files:** Create `Sources/RappCore/AppActions/AppCommand.swift`; Test `Tests/RappCoreTests/AppCommandTests.swift`（复用 `AppSendTests` 里的 `FakeDriver`，需要时挪进 `AppActionsFixtures.swift`）

**Interfaces (Produces):**

```swift
public struct AppRequest: Codable, Equatable {
    public var verb: String              // ls | send | wait | read
    public var app: String?; public var text: String?; public var chat: String?
    public var timeout: Double?          // wait，默认 600
    public var minimizeAfter: Bool?      // read：发话时为它还原过
}
public struct AppStatus: Equatable { public var running: Bool; public var version: String? }
public protocol AppDevice: AnyObject {
    var trusted: Bool { get }
    var screenLocked: Bool { get }
    func status(_ profile: AppProfile) -> AppStatus
    func driver(_ profile: AppProfile) -> AppDriver?     // 没在运行返回 nil
    func now() -> TimeInterval                            // 单调时钟
}
public struct AppReply { public var fields: [String: Any]; public var exit: Int32; public var line: String }  // line = jsonLine(fields)
public func runAppRequest(_ request: AppRequest, profiles: [AppProfile], device: AppDevice) -> AppReply
```

`fields` 一律带 `ok`。失败带 `error`（`not_running | no_window | usage | permission | locked | human | busy | no_recipe | step | chat | switched | foreign | timeout`）和中文 `detail`。

公共前置（除 `ls`）：找不到配方 → 12；没权限或锁屏 → 3；没在运行 → 1；没有窗口 → 1。

| verb | 做什么 | 成功时带 |
| --- | --- | --- |
| ls | 每个配方一条 `{id,name,running,version,tested,chat,minimized,busy}`，不还原任何窗口；放在 `apps` | `apps` |
| send | 需要 `text`、`chat`。记下调用前是否最小化 → `performSend`。失败且为它还原过、此刻没人在用 → `minimize()` | `id`,`title`,`wasMinimized`,`version`,`tested` |
| wait | 需要 `text`、`chat`。最小化的窗口按下面「还原」处理。`ReplyWatch` 每 1.5 秒看一次 | `state`（`done`/`received`）,`reply`,`restored` |
| read | 需要 `text`、`chat`。还原处理；对话名不符 → 15；`isBusy` → 16；`replyAfter`：找不到我那句 → 13，别人插话 → 15，还没回复 → 16。成功且 `minimizeAfter` 或本次还原过，且没人在用 → `minimize()` | `reply` |

还原（wait/read）：最小化时 `humanIdleSeconds() < 60` → 10；否则 `restore()`，`activateAfterRestore` 的再 `activateAndReturn()`，然后最多等 5 次、每次 1 秒，等对话名读得到。

`send` 的映射：`humanBusy` → 10；`appBusy` → 11；`failed(.text,…)` → 2；`failed(.window,…)` → 1；`failed(.chat,…)` → 14；其余 `failed(step,result,detail)` → 13，带 `step`、`result`（中文词）。读不到对话名时 `ls` 里 `chat` 为空串。

- [ ] 测试（每条一个）：`testListShowsEveryProfileWithoutRestoring`；`testUnknownAppIs12`；`testNotTrustedAndLockedAre3`；`testNotRunningIs1`；`testSendReportsTitleAndWasMinimized`；`testFailedSendMinimizesBackWhatItRestored`；`testSendErrorsMapToExitCodes`（10、11、2、14、13）；`testWaitReturnsReplyWhenDone`（假驱动的 `pause` 推进假时钟）；`testWaitTimesOutAs16`；`testReadWhileBusyGivesNoText`；`testReadMinimizesWhenAsked`；`testReadOfMinimizedWindowWithActiveHumanIs10`；`testForeignAndSwitchedAre15`。
- [ ] 跑失败 → 实现 → `--filter 'App.*Tests'` 全过 → 提交 `feat(app): app 请求的处理和退出码`。

### Task 4: 真实执行器和 `rapp-host app`

**Files:**
- Create `Sources/rapp-host/AppAX.swift`（读控件树）、`Sources/rapp-host/AppDevice.swift`（`AXAppDriver`、`MacAppDevice`、`runApp()`）
- Modify `Sources/RappCore/WorkerCLI.swift`（`HostCommand.app(actions: String?)`，`rapp-host app [--actions 路径]`）、`Sources/rapp-host/main.swift`、`scripts/package-macos.sh`（把 `gui/assets/app_actions.json` 拷到 `$APP/Contents/Resources/`）
- Test `Tests/RappCoreTests/WorkerCLITests.swift`

**行为（值照抄）:**
- `runApp`：从标准输入读到结束，解码 `AppRequest`（解不出 → 退出 2）；数据文件依次找 `--actions`、可执行文件旁的 `../Resources/app_actions.json`（没有 → 3）；打印 `reply.line`，以 `reply.exit` 退出。
- `send`/`wait`/`read` 在 `FileLock.exclusive(at: <数据目录>/local/app-<id>.lock)` 里做（数据目录用 `DataPaths.root`）；`wait` 只在还原那一下拿锁，等的过程不拿锁（需要的话让 `AppDevice` 提供 `func exclusive<T>(_ profile, _ body: () -> T) -> T`，由 `runAppRequest` 决定包住哪一段）。
- 找 app：`NSRunningApplication.runningApplications(withBundleIdentifier:)`，先跑 0.4 秒 run loop（照探针的 `refreshWorkspace`）。版本取 `CFBundleShortVersionString`。
- 控件树：`AXUIElementCreateApplication`；设 `AXManualAccessibility` 后等 0.3 秒；消息超时 1 秒；主窗口 = `AXWindows` 加 `AXMainWindow` 里面积最大的；节点 `name` = 非空 `AXDescription`，否则 `AXTitle`；`value` = 字符串或数字的 `AXValue`；深度上限 80、节点上限 30000；同时记「路径 → AXUIElement」，动手时用最近一次 `window()` 的那份。
- `setValue`：设 `kAXValueAttribute`。`type`：先设 `kAXFocusedAttribute`，再逐字 `CGEvent.postToPid`（`keyboardSetUnicodeString`，每个事件间隔 8 毫秒；换行投 Shift+回车）。`clear`：焦点 → ⌘A → 删除（键码 0、51）。`press`：`kAXPressAction`。
- 投事件前后用 `posting(...)` 更新记录，存 `<数据目录>/local/app-posts.json`。系统空闲 = `CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)`；开机秒数用 `ProcessInfo.processInfo.systemUptime`。
- `humanIdleSeconds` = `humanIdle(...)`。`humanUsingApp` = 目标 app 在最前面 且 `humanIdle < 60`。
- `restore`/`minimize`：`kAXMinimizedAttribute`。`activateAndReturn`：记下当前最前的 app → `/usr/bin/open -b <目标>` → 0.6 秒 → `/usr/bin/open -b <原来的>` → 0.3 秒。
- `trusted` = `AXIsProcessTrusted()`；`screenLocked` = `CGSessionCopyCurrentDictionary()["CGSSessionScreenIsLocked"] == true`。

- [ ] 测试：`testAppSubcommand`（`app` 和 `app --actions /x` 解析对；多余参数报错）。失败 → 实现 → 过。
- [ ] `nice -n 19 swift build -c release --product rapp-host` 无错误无新警告。
- [ ] 冒烟（只读）：`echo '{"verb":"ls"}' | .build/release/rapp-host app --actions gui/assets/app_actions.json` → 退出 0，三条记录；和 `appprobe` 读到的对话名一致。**这一步之外不碰任何 app。**
- [ ] 提交 `feat(app): rapp-host app：读控件树、发话、等、读`。

### Task 5: 真机验收

只写进专用对话（发话前 `ls` 看到的对话名必须是试验用的那一条，Grok Bot 是 `test`）。每条话以 `ACC-<序号>` 开头。有人在用时等，不绕过。

- [ ] 三个 app 各连发 10 次（后 5 次先最小化）：`send` → `wait` → `read`，每次回复对应本次的话。
- [ ] 各 4 次要 300 字以上的回复：`wait` 返回时正文完整（返回后 10 秒再 `read` 一次，正文一样）。
- [ ] `--chat` 填错 → 14，输入框没变。
- [ ] 输入框里先放半句话 → 10，半句话还在；测完清掉。
- [ ] Antigravity 带换行、带表情 → 2。
- [ ] 回复带小标题、列表、代码块缩进、行内链接各一次：`read` 的正文不缺内容。
- [ ] 新对话第一句后对话名变不变（Claude、Antigravity 各一次）。
- [ ] 结果（次数、失败的原样输出、耗时）写进 `docs/superpowers/specs/2026-12-12-rapp-app-commands-2-acceptance.md`。任何一项不过：查原因、补单测、修、该项重做。某个 app 某项修不好：按东家的话「不可靠的功能不提供」，从配方里拿掉并在文档里写明。
