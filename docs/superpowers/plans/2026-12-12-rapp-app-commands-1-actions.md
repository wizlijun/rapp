# rapp app 第 1 段：动作层的纯逻辑 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 `RappCore` 里做出「发话、判断说完、取回复」的全部判断逻辑，用假的控件树和假的执行器测到，不碰任何真实 app。

**Architecture:** 控件树抽象成 `UINode`。三个 app 的差别全写在一个数据文件 `gui/assets/app_actions.json` 里。发话是固定的一笔事务，经 `AppDriver` 协议动手；第 2 段在被控端实现这个协议。

**Tech Stack:** Swift 5.9，`RappCore`（只依赖 Foundation），XCTest。

**Spec:** `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（**0.1 节优先于其他节**）；依据 `…-probe-results.md`。

## Global Constraints

- 只做规格 0.1「提供」的部分。不写贴文件、复制按钮、文字识别、坐标点击、`--new`、切换对话、认确认框的代码。
- 支持的 app 和试过的版本：Claude `com.anthropic.claudefordesktop` 19.9903.1；Antigravity `com.google.antigravity` 2.39.0；Grok Bot `com.anysphere.sand` 1.11.1。
- 任何一步核对不过就停，结果里带是哪一步。不换没测过的办法。
- 核对结果只用 5 个词：已核实、无法核实、疑似没生效、部分生效、被拒绝。
- 「有人在用」按 60 秒算。
- 新文件放 `Sources/RappCore/AppActions/`，只 `import Foundation`。
- 动作数据只认内置的 `app_actions.json`，不读「我的」和导入的规则包。
- 不改 `gui/assets/state_rules.json` 和状态规则引擎。
- 这台 Mac 是共用的：测试用 `nice -n 19 swift test --filter <名字>`，不并行压。
- 在 `.worktrees/app-p1`（分支 `feat/app-actions`）里做；不改版本号、不打 tag、不 push。

## 对规格的一处改动（执行前请东家过目）

规格 6.3 写的是「配方是步骤表」。范围收窄以后，三个 app 走的是同一套步骤，只差几个参数，所以第 1 期改成：**步骤写在代码里（固定事务），数据文件只写参数**。步骤表、区域找法、导入批准留到第三期「学会了存下来」时再做。Task 5 把这句话写进规格 6.3。

## Review Focus

1. 发话和读回复之间，人在同一条对话里又发了一句：应报「对话里多了别人的话」，不能把答给那一句的回复交给 Host。→ Task 3、4。
2. app 停在授权框上（Claude 的 `Allow for this session`）：忙标志一直在，`wait` 只能超时，不能报说完。→ Task 4。
3. app 改版后输入框或发送按钮换了名字：停在那一步报错，一个字都不写。→ Task 5。
4. 回复里自己带着和界面按钮一样的字（「Copy」「Retry」「Stop response」）：正文原样保留，也不当成忙标志。→ Task 1、4。
5. 写到一半发现读回对不上：清掉自己写的字；清不掉要如实报「框里还有字」。→ Task 5。

---

## File Structure

| 文件 | 责任 |
| --- | --- |
| `Sources/RappCore/AppActions/UITree.swift` | 控件节点、查找、把一段子树读成正文 |
| `Sources/RappCore/AppActions/AppProfile.swift` | 参数的类型和解码、话能不能发、读回核对、对话名核对 |
| `Sources/RappCore/AppActions/Turns.swift` | 三种 app 的控件树切成一轮一轮 |
| `Sources/RappCore/AppActions/ReplyWatch.swift` | 判断说完没有 |
| `Sources/RappCore/AppActions/SendTransaction.swift` | 发话事务和 `AppDriver` |
| `gui/assets/app_actions.json` | 三个 app 的参数 |
| `Tests/RappCoreTests/AppActionsFixtures.swift` | 仿真实结构的假控件树（不抄任何真实对话） |
| `Tests/RappCoreTests/App*Tests.swift` | 各任务的测试 |

---

### Task 1: 控件节点、查找、读正文

**Files:**
- Create: `Sources/RappCore/AppActions/UITree.swift`
- Test: `Tests/RappCoreTests/AppUITreeTests.swift`

**Interfaces:**
- Produces:
  - `public struct UINode: Equatable { public var role: String; public var name: String; public var value: String; public var children: [UINode]; public init(_ role: String, name: String = "", value: String = "", _ children: [UINode] = []) }`（`name` 由调用方按「有 description 取 description，否则取 title」填）
  - `public struct NodeSpec: Equatable { public var role: String?; public var text: String; public var prefix: Bool }`，对 `name` 或 `value` 匹配
  - `public func findAll(_ spec: NodeSpec, in root: UINode) -> [[Int]]`（按文档顺序返回路径）
  - `public func node(at path: [Int], in root: UINode) -> UINode?`
  - `public func plainText(_ nodes: [UINode]) -> String`

- [ ] **Step 1: 写失败的测试**

```swift
func testPlainTextJoinsInlineRunsAndSeparatesBlocks() {
    let body = [UINode("AXGroup", [UINode("AXStaticText", value: "先说"), UINode("AXStaticText", value: "结论")]),
                UINode("AXList", [UINode("AXGroup", [UINode("AXListMarker", value: "1. "), UINode("AXStaticText", value: "第一条")])])]
    XCTAssertEqual(plainText(body), "先说结论\n1. 第一条")
}
func testPlainTextSkipsChromeButKeepsSameWordsInBody() {
    let body = [UINode("AXButton", name: "Ran a command", [UINode("AXStaticText", value: "2 steps")]),
                UINode("AXGroup", [UINode("AXStaticText", value: "点 Copy 或 Stop response")]),
                UINode("AXToolbar", name: "Message actions", [UINode("AXStaticText", value: "6:40 PM")])]
    XCTAssertEqual(plainText(body), "点 Copy 或 Stop response")
}
func testFindMatchesNameOrValueWithRole() {
    let root = UINode("AXWindow", [UINode("AXStaticText", value: "Cancel (⌃C)"), UINode("AXButton", name: "Cancel (⌃C)")])
    XCTAssertEqual(findAll(NodeSpec(role: "AXButton", text: "Cancel (", prefix: true), in: root), [[1]])
}
```

- [ ] **Step 2:** `nice -n 19 swift test --filter AppUITreeTests` → 编译失败（类型不存在）。
- [ ] **Step 3: 实现。** `plainText` 整棵跳过的角色：`AXButton AXPopUpButton AXCheckBox AXToolbar`。`AXHeading` 不跳过（回复里的小节标题是正文）；只有说话人标题（`You said:`、`Claude responded:`）在 `Turns` 里去掉。行内角色：`AXStaticText AXListMarker AXLink`，相邻行内直接相连；带子节点的 `AXLink` 取子节点的文字，子节点读不出字就取它的 `name`、再取 `value`；`AXGroup/AXList` 的子节点全是行内时连成一行，否则每块一行；空行丢掉。
- [ ] **Step 4:** 同一条命令 → PASS。
- [ ] **Step 5:** `git add Sources/RappCore/AppActions Tests/RappCoreTests/AppUITreeTests.swift && git commit -m "feat(app): 控件节点、查找和读正文"`

### Task 2: app 参数、能不能发、读回核对

**Files:**
- Create: `Sources/RappCore/AppActions/AppProfile.swift`, `gui/assets/app_actions.json`
- Test: `Tests/RappCoreTests/AppProfileTests.swift`

**Interfaces:**
- Consumes: `NodeSpec`, `UINode`, `findAll`。
- Produces:
  - `public struct AppProfile: Equatable { id, bundleId, tested: String; input, send: NodeSpec; write: WriteMethod /* setValue | type */; title: TitleRule /* window | firstHeading | headingAfter(String) */; multiline, bmpOnly: Bool; reply: ReplyStyle /* turns | headingSpans | stampedGroups */; busy: [NodeSpec]; activateAfterRestore: Bool }`
  - `public static func decodeAll(_ data: Data) throws -> [AppProfile]`（顶层 `{"version":1,"apps":[…]}`，版本不是 1 抛错）
  - `public func refusal(for text: String) -> String?`（能发返回 nil）
  - `public func conversationTitle(in window: UINode) -> String?`
  - `public func titleMatches(_ current: String, chat: String) -> Bool`（包含，不分大小写；`chat` 去空白后为空返回 false）
  - `public func sameMessage(_ a: String, _ b: String) -> Bool`（按行比，每一行要一字不差，缩进和行尾空格也算；只有空行不计，CRLF 和 LF 一样）

- [ ] **Step 1: 写数据文件**，三个 app 的值：

| id | bundleId | tested | input（AXTextArea） | write | title | multiline / bmpOnly | reply | busy | activateAfterRestore |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| claude-desktop | com.anthropic.claudefordesktop | 19.9903.1 | Write your prompt to Claude | setValue | headingAfter "Claude" | true / false | turns | AXButton「Stop response」；AXButton「Allow for this session」 | false |
| antigravity-app | com.google.antigravity | 2.39.0 | Message input | type | window | false / true | headingSpans | AXButton 前缀「Cancel (」；AXStaticText「Agent working」 | true |
| grok-bot | com.anysphere.sand | 1.11.1 | Prompt | setValue | firstHeading | true / false | stampedGroups | 空 | false |

三个的 `send` 都是 AXButton「Send message」。

- [ ] **Step 2: 写失败的测试**

```swift
func testShippedProfilesDecode() throws   // 读 gui/assets/app_actions.json（路径写法照 RulePackTests.testShippedAssetPacksAreAllUsable），得 3 个，id 如上表
func testAntigravityRefusesMultilineAndAstral() {
    XCTAssertNil(anti.refusal(for: "单行 \"引号\" abc"))
    XCTAssertNotNil(anti.refusal(for: "两\n行"))
    XCTAssertNotNil(anti.refusal(for: "带表情🙂"))
    XCTAssertNotNil(anti.refusal(for: "生僻字𠀀"))
    XCTAssertNil(claude.refusal(for: "两\n行🙂"))
}
func testEveryProfileRefusesBlankText()   // refusal(for: "  \n ") != nil
func testSameMessageIgnoresBlankLinesOnly() {
    XCTAssertTrue(sameMessage("一\n\n二", "一\n二"))
    XCTAssertFalse(sameMessage("一二", "一\n二"))
    XCTAssertFalse(sameMessage("甲🙂乙", "甲乙"))
}
func testTitleRules()   // window：窗口名；firstHeading：第一个 AXHeading 的 name；headingAfter("Claude")：前一个兄弟是名为 Claude 的 AXHeading 的那个 AXHeading
```

- [ ] **Step 3:** `nice -n 19 swift test --filter AppProfileTests` → 失败。
- [ ] **Step 4: 实现**，用 `RuleValue.parse` 读 JSON（和规则包同一套）。`bmpOnly` = 任何 `unicodeScalars.value > 0xFFFF` 即拒绝。拒绝语用中文说清原因。
- [ ] **Step 5:** 测试 PASS。
- [ ] **Step 6:** `git commit -am "feat(app): 三个 app 的参数和发话前的核对"`（新文件先 `git add`）

### Task 3: 把控件树切成一轮一轮

**Files:**
- Create: `Sources/RappCore/AppActions/Turns.swift`, `Tests/RappCoreTests/AppActionsFixtures.swift`
- Test: `Tests/RappCoreTests/AppTurnsTests.swift`

**Interfaces:**
- Consumes: `UINode`, `plainText`, `AppProfile`, `sameMessage`。
- Produces:
  - `public struct Turn: Equatable { public var mine: Bool; public var text: String }`
  - `public func turns(_ window: UINode, profile: AppProfile) -> [Turn]`
  - `public enum ReplyLookup: Equatable { case messageMissing, foreignMessage, noReply, reply(String) }`
  - `public func replyAfter(_ sent: String, in turns: [Turn]) -> ReplyLookup`

实测到的结构（假控件树照这个搭）：

| reply | 一轮是什么 | 哪些是我的 | 正文 |
| --- | --- | --- | --- |
| turns（Claude） | 名字匹配 `Message N of M` 的 AXGroup | 里面的 AXHeading 以 `You said:` 开头；回复是 `Claude responded:` | 整轮子树 `plainText`（标题、按钮、工具栏自动跳过） |
| headingSpans（Antigravity） | 同一父节点下，从 AXHeading `You said` 或 `Agent said` 起，到下一个这样的标题或名为 `Response actions` 的组为止 | `You said` | 这一段兄弟节点的 `plainText`；紧跟着的时间文字（`我的`那段里按钮前的那个 AXStaticText）不算 |
| stampedGroups（Grok Bot） | 名字匹配 `^(You\|<bot>) \d{1,2}:\d{2}(:\d{2})?( [AP]M)?$` 的 AXGroup，`<bot>` 是 `conversationTitle` | 名字以 `You ` 开头 | 里面名字以同一前缀开头、又不匹配时间格式的组，去掉第一个子节点（名字标签）后的 `plainText` |

- [ ] **Step 1: 写假控件树**：三个函数 `claudeWindow(title:turns:busy:input:)`、`antiWindow(title:turns:busy:input:)`、`grokWindow(bot:turns:input:)`，带输入框（名字按 `app_actions.json`，值为 `input`）和发送按钮（`input` 去空白后非空才有）；参数 `turns: [(mine: Bool, paragraphs: [String])]`。每轮带上表里要跳过的噪声（摘要按钮、工具栏里的时间、`Response actions`、反应区）。
- [ ] **Step 2: 写失败的测试**

```swift
func testClaudeTurnsDropSummaryAndChrome()      // 两轮 → [Turn(mine: true, "问"), Turn(mine: false, "答一\n答二")]
func testAntigravityTurnsStopAtResponseActions() // "Worked for 27s" 按钮和时间不进正文
func testGrokTurnsSkipBotNameLabel()             // 正文里没有 "test" 标签
func testReplyAfterJoinsSeveralAssistantTurns()  // 我发一句，bot 回两条 → .reply("一\n\n二")
func testReplyAfterForeignMessage()              // 我那句之后又出现另一句 mine → .foreignMessage
func testReplyAfterIgnoresOlderReply()           // 上一轮问答 + 我这句还没回 → .noReply
func testReplyAfterMissing()                     // 找不到我这句 → .messageMissing
func testReplyAfterMatchesLongMessageByPrefix()  // app 把长消息截断显示：前 100 个非空白字相同即算同一句
```

- [ ] **Step 3:** `nice -n 19 swift test --filter AppTurnsTests` → 失败。
- [ ] **Step 4: 实现。** `replyAfter`：从后往前找最后一个和 `sent` 对得上的 `mine`；它后面还有别的 `mine` → `foreignMessage`；否则把后面的非 `mine` 用空行连起来。对得上 = 去掉全部空白后前 100 字相等且非空。
- [ ] **Step 5:** 测试 PASS。
- [ ] **Step 6:** `git add -A Sources/RappCore/AppActions Tests/RappCoreTests && git commit -m "feat(app): 按 app 切出对话轮次，取本次发话的回复"`

### Task 4: 判断说完没有

**Files:**
- Create: `Sources/RappCore/AppActions/ReplyWatch.swift`
- Test: `Tests/RappCoreTests/AppReplyWatchTests.swift`

**Interfaces:**
- Consumes: `AppProfile.busy`, `turns`, `replyAfter`, `findAll`。
- Produces:
  - `public enum WaitState: Equatable { case running, done(String), received(String), foreignMessage, otherChat(String) }`
  - `public struct ReplyWatch { public init(profile: AppProfile, sent: String, chat: String); public mutating func observe(_ window: UINode, now: TimeInterval) -> WaitState }`

规则：`busy` 非空的 app：没有任何忙标志、回复非空、连续 3 次（相邻间隔至少 1.5 秒）正文一样 → `done`。`busy` 为空的（Grok Bot）：回复非空且 10 秒没变 → `received`，永远不报 `done`。`messageMissing` 和 `noReply` 都算 `running`（超时由调用方管）。忙标志只在正文以外的节点上认：匹配到的节点必须带指定的 `role`。

`chat` 传 `SendOutcome.sent` 带回来的对话名。每次读先认对话：名字读得到但不含 `chat` → `otherChat(当前名字)`，名字读不到 → `running`；两种都把已经数的次数清零。

- [ ] **Step 1: 写失败的测试**

```swift
func testBusyMarkerHoldsEvenWhenTextStalls()   // Antigravity：正文 30 秒不变但有 "Cancel (⌃C)" → 一直 running
func testDoneAfterThreeQuietReads()            // 忙标志消失，t=0,1.5,3.0 → running, running, done
func testReadsCloserThanIntervalDoNotCount()   // t=0,0.1,0.2 → 仍是 running
func testTextChangeRestartsCount()
func testGrokReportsReceivedAfterTenSeconds()  // t=0 回复出现；t=9.9 running；t=10 received
func testPermissionPromptNeverDone()           // Claude 带 "Stop response" 和 "Allow for this session" 按钮 → running
func testReplyMentioningStopResponseIsNotBusy() // 正文静态文字 "Stop response" 不算忙
func testForeignMessageSurfaces()
```

- [ ] **Step 2:** `nice -n 19 swift test --filter AppReplyWatchTests` → 失败。
- [ ] **Step 3: 实现。**
- [ ] **Step 4:** 测试 PASS。
- [ ] **Step 5:** `git add -A … && git commit -m "feat(app): 判断回复是否完整"`

### Task 5: 发话事务

**Files:**
- Create: `Sources/RappCore/AppActions/SendTransaction.swift`
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（6.3 开头加上面「对规格的一处改动」那一句）
- Test: `Tests/RappCoreTests/AppSendTests.swift`

**Interfaces:**
- Consumes: 前四个任务的全部。
- Produces:

```swift
public protocol AppDriver: AnyObject {
    func window() -> UINode?                 // 主窗口；挑面积最大的；没有返回 nil
    var isMinimized: Bool { get }
    func restore()
    func activateAndReturn()                 // 激活目标 app，马上切回原来的前台
    func humanUsingApp() -> Bool             // 最近 60 秒有人在这个 app 里打过字或点过
    func humanIdleSeconds() -> Double        // 整台设备；不算自己投的事件
    func setValue(_ text: String, at path: [Int])
    func type(_ text: String, at path: [Int]) // 先把焦点放进去；换行按 Shift+回车
    func press(at path: [Int])
    func clear(at path: [Int])
    func pause(_ seconds: Double)
}
public enum CheckResult: String { case verified = "已核实", unverifiable = "无法核实", noEffect = "疑似没生效", partial = "部分生效", rejected = "被拒绝" }
public enum SendStep: String { case text, window, input, chat, empty, write, send }
public enum SendOutcome: Equatable {
    case sent(title: String, wasMinimized: Bool)
    case humanBusy
    case failed(SendStep, CheckResult, detail: String)   // detail 是给人看的中文
}
public func performSend(_ text: String, chat: String, profile: AppProfile, driver: AppDriver) -> SendOutcome
```

固定顺序：

1. `refusal(for:)` → `failed(.text, .rejected, …)`。
2. 没有窗口 → `failed(.window, …)`。`humanUsingApp()` → `humanBusy`。
3. 最小化了：`humanIdleSeconds() < 60` → `humanBusy`；否则 `restore()`，需要激活的 app 再 `activateAndReturn()`。
4. 找输入框，最多等 5 次、每次 1 秒；找不到或找到多个 → `failed(.input, .rejected, …)`。
5. 对话名对不上 → `failed(.chat, .rejected, detail: 带当前对话名)`。
6. 输入框值去空白后非空 → `humanBusy`。
7. 写入。读回最多 5 次、间隔 0.7 秒，要求 `sameMessage` 成立**且**发送按钮出现。
8. 不成立：`type` 类的 app 若 `humanIdleSeconds() >= 60`，清掉、`activateAndReturn()`、再写一次。还不成立：清掉 → `failed(.write, 框空了 ? .noEffect : .partial, …)`。激活以后框里不空，多半是自己排着队的字，同样清掉按 `failed(.write, …)` 报。字对了但没有唯一的发送按钮：不重打，清掉 → `failed(.send, …, 找不到发送按钮)`。
9. 按发送前再核对一次对话名（对不上：清掉，`failed(.chat, …)`）。写完以后决定不按发送的几种情况用同一套结果：清干净了 `.rejected`，框里还可能有字 `.partial`，读不到框 `.unverifiable`；说明里写清框里还有没有字。
10. 按发送。10 秒内要看到输入框变空**并且**对话里多出我这一句（`turns` 和按发送前不一样，且最后一个 `mine` 对得上；Claude 会丢掉很早的轮次，所以不比个数）→ `sent`；否则 `failed(.send, .noEffect 或 .unverifiable, …)`：框没空是 `noEffect`，空了但看不到消息是 `unverifiable`。**失败后不重发。**

- [ ] **Step 1: 写假执行器** `FakeDriver`（在测试文件里）：拿 Task 3 的假控件树当状态，记下调用顺序，可以设定「写入无效」「写入丢掉表情」「发送后不出现消息」「清不掉」。
- [ ] **Step 2: 写失败的测试**

```swift
func testHappyPathClaude()                  // 调用里有 setValue、press 各一次；结果 sent
func testMultilineToAntigravityNeverTouchesApp()  // 调用列表为空
func testWrongChatWritesNothing()
func testHalfTypedDraftIsLeftAlone()        // humanBusy，输入框原样
func testRenamedInputWritesNothing()        // 输入框名字变了 → failed(.input)
func testMinimizedWithActiveHumanIsBusy()   // 没有 restore 调用
func testMinimizedAntigravityRestoresThenActivatesThenTypes()  // 顺序断言
func testTypingRetriesOnceAfterActivation()
func testReadbackMismatchClearsAndNeverPresses()
func testClearThatFailsReportsPartial()     // detail 含「输入框里还有字」
func testSendWithoutNewMessageIsUnverifiableAndNotRetried()  // press 只调一次
func testChatChangedBeforePressClears()
```

- [ ] **Step 3:** `nice -n 19 swift test --filter AppSendTests` → 失败。
- [ ] **Step 4: 实现** `performSend`。
- [ ] **Step 5:** 测试 PASS；再跑 `nice -n 19 swift test --filter 'App(UITree|Profile|Turns|ReplyWatch|Send)Tests'` 和 `--filter Rule`（旧的规则包测试不受影响）→ 全 PASS。
- [ ] **Step 6:** 改规格 6.3，`git add -A Sources Tests docs/superpowers/specs && git commit -m "feat(app): 发话事务"`

---

## 后面的段

| 段 | 做什么 |
| --- | --- |
| 2 | 被控端实现 `AppDriver`（读树要先预热、挑面积最大的窗口、区分自己投的事件），用三个真 app 验收 0.1 |
| 3 | 操作会话和 `rapp app ls / send / wait / read`；结果取完把窗口最小化回去 |
| 4 | 放行、记录、「在忙」 |
