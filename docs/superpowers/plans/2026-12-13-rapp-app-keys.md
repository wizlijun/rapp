# rapp app 第二期第一段：清空 Host 留下的字、按几个键 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. 所有子 agent 一律用 Opus。

**Goal:** Host 能用 `rapp app clear` 清掉自己留在输入框里的字，用 `rapp app key` 按删除、回车、Esc；框里正好是 Host 留下的字时 `send` 先清再发。

**Architecture:** 执行层（Swift，`rapp-host app`）加 `clear`、`key`、`peek` 三个 verb，每一步都读回核对，不存任何东西，只按服务传来的 `left`/`leftTitle` 认「Host 的字」；`send` 失败时报告框里剩的是不是 Host 的字（`boxEnd`/`boxLeft`/`title`）。app 所在设备的服务把这份报告记在 `local/app-left.json`（每个 app 一条，24 小时作废）。发起设备的服务编排带 `enter` 的 `key`：先按前面的键，再 `peek` 读框，用读到的字请东家点头（复用第一期的 `nod`），点头后带 `expect` 按回车，成功记成「待取」。命令行只解析和打印。

**Tech Stack:** Swift（RappCore、rapp-host、XCTest）；Rust（rapp-service、rapp-net、rapp-cli、rapp-testkit）。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-app-keys-design.md`（本计划以它为准）。上层规格 `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（§0.1 约束一切）。第一期计划 `docs/superpowers/plans/2026-12-12-rapp-app-commands-a-exec.md`（执行层、回话约定）和 `docs/superpowers/plans/2026-12-13-rapp-app-commands-b-commands.md`（服务、命令行、点头、记录）。

## Global Constraints

- 只做 macOS；app 还是 Claude、Antigravity、Grok Bot。不改任何 `cfg(windows)` 里的行。
- 能按的键只有 `delete`（往回删一个字）、`enter`、`esc`；一次最多 20 个；`enter` 只能放在最后、只能有一个。不开放方向键、任意键、快捷键（⌘A、⌘V、⌘W 之类）。
- 投键只用 `CGEvent(keyboardEventSource: nil, virtualKey:keyDown:)` + `postToPid`（`AppMac.swift` 现有的 `key(_:flags:)`/`post(_:)`），不抢前台；永远不用 osascript；只用系统公开的接口。
- 每按一个键之前：焦点放进输入框并读回确实在输入框，否则停（13，`step: focus`）；重新查有没有人在用（`humanUsingApp`，或自开始以来有人碰过这台 Mac：`humanIdleSeconds() < now() - start`），有人就停（10）。两种都要说按到了第几个。
- 只改 Host 留下的字：当前对话名（`profile.chatName(title)`）等于记下的 `title`，并且框里的字和记下的字去掉 \r\n 差异和末尾换行后**完全一样**。`esc` 也只在框是空的或是 Host 的字时按（终审改，见规格 §5.3），app 在忙时回 11。
- 最小化的窗口：只在没人用（组合空闲 ≥ 60 秒）时还原；`clear` 只在 `activateAfterRestore` 的 app（Antigravity）上激活一次再切回；`key` 在三个 app 上都激活一次再切回；做完、没人用时再最小化。
- `app-left.json`：`local/app-left.json`，0600（`rapp_net::config::write_json`），读写锁照 `app-pending.json` 的 `kept_with`；每个 app 最多一条，新的盖旧的；24 小时作废；哪个终端留下的都算。
- 命令行退出码沿用第一期：0 成功；1 app 没在运行/没有窗口；2 用法不对、键不对、框里不是 Host 的字（`not_mine`）、回车前框里的字变了（`changed`）；3 其他；4 不知道发出去没有（按了回车没核对上；带回车的 `key` 没回话）；5 不在 rApp 的终端里；6 东家没同意；7 还在等东家或卡片过期；10 有人在用；11 在忙（含上一句还没取走）；12 没有这个 app；13 某一步核对不过（`step`：`clear`、`focus`、`key`）；14 对话对不上。
- 别的设备发来的 `clear`、`key`、`peek` 和 `send` 一样，只接受东家配好钥匙的设备（`admit`），否则回 `{"error":"not key-trusted"}`。
- `clear`、`key` 只能在 rApp 的终端里运行（没有 `caller` 回 5）。`clear` 不出卡；`key` 只有带 `enter` 时出卡，卡片和 `send` 一样（Host 放行过的 app 不出卡，Grok Bot 每次都出）。
- 全文只进 `app-log`：`clear` 两端记清掉的原文；`key` 只在 app 所在设备记按之前、之后框里的字；回话里 `key` 只给字数和是不是 Host 的。服务日志和访问记录里没有一个字的正文。
- 规格 §5.3 的「回话带 `pressed`（按了几个）」在协议里叫 `keysPressed`：第一期的 `pressed` 已经是布尔「按过发送」，服务见到 `pressed: true` 就改成 4，两个意思不能共用一个名字。规格 §4 的「对话名一样」由请求里的 `leftTitle` 带给执行层（执行层不存东西）。
- 给人看的话用中文大白话；只给开发者看的注释照常。
- 共用的 Mac：所有构建、测试用 `nice -n 19`，一次一个。不改版本号、不打 tag、不 push。所有子 agent 用 Opus。
- 在 `.worktrees/app-keys`（分支 `feat/app-keys`）里做。

## Review Focus

1. 带 `enter` 的 `key delete,enter` 回 7（还在等东家）后，Host 照第一期的习惯「同样的参数再运行一次」，会再删一个字。→ 回 7、过期时的说明改成「只写 enter 再运行一次」；Task 6 `enter_that_still_waits_after_keys_says_to_run_enter_alone`。
2. 东家在 Host 留下的字上改了一个字、或者删了半截，然后 Host 来 `clear`：一个字都不能动，记录作废。→ Task 3 `testClearOfWordsThatDifferByOneCharacterIsNotMine`；Task 5 `a_clear_of_someone_elses_words_is_two_and_forgets_the_record`。
3. 东家切到另一个对话，框里碰巧是同样的字：不算 Host 的。→ Task 3 `testClearInAnotherChatWithTheSameWordsIsNotMine`（`clear` 带的 `--chat` 对得上新对话，但记下的 `title` 是旧的）。
4. 删除键在带表情（多个码点的一个字）上按一下删掉整个字：框里的字仍是 Host 的字的开头一段，照样算 Host 的。→ Task 3 `testDeleteAfterAnEmojiStillCountsAsHostText`。
5. 按了回车但 app 没发（比如把回车当成换行，或额度用完）：判「不知道发出去没有」，绝不按第二次，字还算 Host 的。→ Task 3 `testEnterThatDoesNotShowIsUnconfirmedAndPressedOnce`；Task 6 `enter_unconfirmed_is_four_and_goes_once`。

---

## File Structure

| 文件 | 改动 | 职责 |
| --- | --- | --- |
| `Sources/RappCore/AppActions/AppSteps.swift` | 新建 | 从 `SendTransaction.swift` 挪出来的共用步骤：读窗口（`Look`）、认对话、找输入框、还原最小化、读回框、看「这句出现在对话里了」；「Host 的字」的认法；键 `BoxKey` |
| `Sources/RappCore/AppActions/SendTransaction.swift` | 改 | 用 `AppSteps`；框里是 Host 的字先清；失败报告 `BoxEnd` |
| `Sources/RappCore/AppActions/BoxActions.swift` | 新建 | `performClear`、`performKeys`、`performPeek` |
| `Sources/RappCore/AppActions/AppRequest.swift` | 改 | verb `clear`/`key`/`peek`，新字段，回话字段，新错误词 |
| `Sources/rapp-host/AppMac.swift` | 改 | `MacAppDriver.pressKey` |
| `Tests/RappCoreTests/AppFixtures.swift` | 改 | `FakeDriver.pressKey` 和几个出错开关 |
| `Tests/RappCoreTests/AppBoxTests.swift` | 新建 | Host 的字、键解析、clear/key/peek |
| `Tests/RappCoreTests/AppSendTests.swift`、`AppRequestTests.swift` | 改 | 新行为的测试 |
| `rust/host-core/PORTING.md` | 改 | 新文件登记、行号、摘要 |
| `rust/service/src/app_left.rs` | 新建 | `app-left.json` 的读写和规则 |
| `rust/service/src/app_cmd.rs` | 改 | `Verb::Clear/Key/Peek`，`send` 带 `left`，回车的编排，记录 |
| `rust/service/src/lib.rs`、`ipc.rs` | 改 | `mod app_left`；IPC `app_clear`、`app_key` |
| `rust/net/src/msg.rs` | 改 | `Op::once()`：`send`、`clear`、`key` |
| `rust/cli/src/app.rs`、`args.rs` | 改 | `rapp app clear`、`rapp app key` |
| `rust/testkit/src/bin/fake-rapp-host.rs` | 改 | `clear`、`key`、`peek` 的默认回话 |
| `rust/testkit/tests/app_cmds.rs` | 改 | 端到端 |
| `docs/superpowers/specs/2026-12-13-rapp-app-keys-acceptance.md`、`tasks/todo.md` | 新建/改 | 真机验收清单 |

`app_cmd.rs` 已经 2151 行，记录的读写单独放 `app_left.rs`；三个新 verb 和第一期共用 `ran`、`nod`、`once`、`record`，留在 `app_cmd.rs`。

## 执行层的请求和回话（Task 4 产出，Task 5–7 照用）

请求（标准输入一个 JSON）：
- `{"verb":"send","app","text","chat","left"?,"leftTitle"?}`
- `{"verb":"clear","app","chat","left"?,"leftTitle"?}`
- `{"verb":"key","app","chat","keys":["delete"|"enter"|"esc",…],"left"?,"leftTitle"?,"expect"?}`：有 `enter` 时必须带 `expect`。
- `{"verb":"peek","app","chat","left"?,"leftTitle"?}`
- `left` 和 `leftTitle` 要么都有要么都没有；只有一个当作都没有。

回话（每条 `clear`、`key`、`peek`、`send` 的回话都可能带，服务读完就从回话里拿掉）：
- `boxEnd`：最后一次完整读到的框：`"mine"`（Host 的字）、`"empty"`、`"other"`；没读到就不带。
- `boxLeft`：`boxEnd == "mine"` 时框里实际的字。
- `title`：对话名的可比较部分（`profile.chatName`），认出对话后就带，失败也带。

成功：
- `clear`：`title`、`already`（本来就空）、`chars`（清掉的字数，按 `Character` 数）、`cleared`（清掉的原文，空的为 `""`）、`restored`。
- `key`：`title`、`keysPressed`（实际按了几个）、`boxBefore`、`box`（按完框里的字）、`boxChars`、`boxMine`、`boxChanged`（Esc 后框里的字变了）、`restored`；按回车并核对发出去了再加 `sent: true`、`wasMinimized`。
- `peek`：`title`、`box`、`boxMine: true`、`restored`。

失败（`ok:false`、`error`、`detail`）：`not_mine` 2；`changed` 2；`usage` 2；`human` 10；`busy` 11；`step` 13（带 `step`、`result`、`check`、`pressed`）；`chat` 14；以及第一期的其余。`key` 的失败都带 `keysPressed`。按了回车没核对上：`step` 13、`step: "send"`、`pressed: true`（服务照第一期改成 4）。

---

### Task 1: 共用步骤、Host 的字、键

**Files:**
- Create: `Sources/RappCore/AppActions/AppSteps.swift`
- Modify: `Sources/RappCore/AppActions/SendTransaction.swift`（私有的 `Look`、`Box`、`look()`、`checkChat`、`box(in:)`、`readBox()`、还原后等输入框、`shows`/`onlyGrew`/`lastMineIsThis`/`afterLastMine` 挪走）、`Sources/rapp-host/AppMac.swift`、`Tests/RappCoreTests/AppFixtures.swift`、`rust/host-core/PORTING.md`
- Test: `Tests/RappCoreTests/AppBoxTests.swift`

**Interfaces:**
- Produces:

```swift
public enum BoxKey: String, Equatable { case delete, enter, esc }
/// 服务记下的 Host 的字。
public struct LeftText: Equatable { public var title: String; public var text: String
    public init(title: String, text: String) }
/// 最后一次完整读到的框。
public enum BoxEnd: Equatable { case mine(String), empty, other }
/// \r\n 当 \n，去掉末尾的 \n（同 clearMine 现在的做法）。
public func boxWords(_ s: String) -> String
/// left 不为空、left.title == title、boxWords(box) 非空且 == boxWords(left.text)。
public func isHostText(_ box: String, title: String, left: LeftText?) -> Bool
// AppDriver 加一个方法：
func pressKey(_ key: BoxKey)      // delete、enter、esc 各按一次（按下、抬起），投给 app 的进程
// 内部（RappCore 里共用，不 public）：
final class AppSteps {            // init(profile: AppProfile, chat: String, d: AppDriver)
    enum Look { case window(UINode), none, cut }
    struct Box { var path: [Int]; var value: String; var sends: [[Int]] }
    enum ChatCheck { case same(String), other(String) }
    var lastReadCut: Bool
    func look() -> Look
    func checkChat(in window: UINode) -> ChatCheck
    func box(in window: UINode) -> Box?
    func readBox() -> Box?
    /// 最小化时：有人在（空闲 < 60 秒）→ .person；否则还原，每秒读一次、最多 5 次，等到正好一个输入框；返回最后读到的窗口。
    enum Restore { case notMinimized, restored(UINode?), person, cut }
    func restoreIfMinimized() -> Restore
    func shows(_ text: String, now: [Turn], before: [Turn]) -> Bool
}
```

- [ ] **Step 1: 写失败的测试**（`AppBoxTests.swift`）

```swift
func testHostTextNeedsTheSameTitleAndExactlyTheSameWords() {
    let left = LeftText(title: "Weekend plan", text: "Pack the")
    XCTAssertTrue(isHostText("Pack the", title: "Weekend plan", left: left))
    XCTAssertFalse(isHostText("Pack th", title: "Weekend plan", left: left))
    XCTAssertFalse(isHostText("Pack the tent", title: "Weekend plan", left: left))
    XCTAssertFalse(isHostText("Pack the", title: "Other plan", left: left))
    XCTAssertFalse(isHostText("Pack the", title: "Weekend plan", left: nil))
}
func testHostTextIgnoresCRLFAndTrailingLineBreaks() {
    let left = LeftText(title: "t", text: "a\nb")
    XCTAssertTrue(isHostText("a\r\nb\n\n", title: "t", left: left))
    XCTAssertFalse(isHostText("a\n\nb", title: "t", left: left))
}
func testAnEmptyBoxIsNeverHostText() {
    XCTAssertFalse(isHostText("", title: "t", left: LeftText(title: "t", text: "")))
    XCTAssertFalse(isHostText("\n", title: "t", left: LeftText(title: "t", text: "\n")))
}
func testFakeKeysActOnlyOnAFocusedBox() {   // 守住假驱动的行为，后面的任务都靠它
    let d = FakeDriver(.claude, title: "Weekend plan", input: "Pack 👍🏽")
    d.pressKey(.delete); XCTAssertEqual(d.input, "Pack 👍🏽")                      // 没焦点不动
    _ = d.focus(inputPath(d)); d.pressKey(.delete); XCTAssertEqual(d.input, "Pack ")   // 删一个 Character
    XCTAssertEqual(d.calls, [.key(.delete), .focus, .key(.delete)])
}
```

`inputPath(_:)` 是 `AppFixtures.swift` 里新加的小工具：`paths(ofRole: "AXTextArea", in: d.window())[0]`。

- [ ] **Step 2:** `nice -n 19 swift test --filter AppBoxTests` → 编译失败（没有 `isHostText`、`pressKey`）。
- [ ] **Step 3: 实现**
  - `AppSteps.swift`：上面的声明；从 `SendRun` 挪代码，行为一字不改；`SendRun` 改成持有一个 `AppSteps`。
  - `AppMac.swift`：`func pressKey(_ key: BoxKey)` → `key(51, flags: [])` / `key(36, flags: [])` / `key(53, flags: [])`。
  - `AppFixtures.swift`：`FakeCall` 加 `case key(BoxKey)`；`FakeDriver` 加 `keysIgnored = false`（三个键都不起作用）、`escClears = false`（Esc 清空框）、`enterSends = true`；`pressKey`：记下调用；没焦点或 `keysIgnored` 就什么都不做；`delete` 去掉 `input` 最后一个 `Character`；`enter` 在 `enterSends` 且框去空白后非空时照 `press` 的做法加一轮我的话、清空框；`esc` 在 `escClears` 时清空框。
  - `PORTING.md`：第 2 部分加 `AppActions/AppSteps.swift` 一行（写法照 `SendTransaction.swift` 那行）；第 1 部分 `AppMac.swift:1-228` 改成新行数，描述里加「投给 app 进程的删除、回车、Esc」；第 3 部分更新 `AppMac.swift`、`SendTransaction.swift` 的摘要，加 `AppSteps.swift` 的摘要（`shasum -a 256 <文件>`）。
- [ ] **Step 4:** `nice -n 19 swift test --filter App` 全过（第一期的 `AppSendTests`、`AppRequestTests` 一条不改照样过）；`cd rust && nice -n 19 ~/.cargo/bin/cargo test -p rapp-host-core --test porting` 过。
- [ ] **Step 5: 提交** `git commit -m "refactor(app): send 的共用步骤挪进 AppSteps；Host 的字的认法；投删除、回车、Esc 的驱动方法"`

### Task 2: send 先清 Host 留下的字，失败时报告框里剩的

**Files:**
- Modify: `Sources/RappCore/AppActions/SendTransaction.swift`、`rust/host-core/PORTING.md`（摘要）
- Test: `Tests/RappCoreTests/AppSendTests.swift`

**Interfaces:**
- Consumes: Task 1 的 `AppSteps`、`LeftText`、`BoxEnd`、`isHostText`。
- Produces:

```swift
public enum SendStep: String { case text, window, input, chat, write, send, clear, focus, key }
public struct SendReport: Equatable { public var outcome: SendOutcome; public var end: BoxEnd?; public var title: String? }
public func performSendReporting(_ text: String, chat: String, profile: AppProfile, driver: AppDriver,
                                 left: LeftText? = nil) -> SendReport
public func performSend(_ text: String, chat: String, profile: AppProfile, driver: AppDriver,
                        left: LeftText? = nil) -> SendOutcome     // = performSendReporting(...).outcome
/// 清掉框里 Host 的字（Task 3 的 clear 也用它）：setValue 的 app 设空值；type 的 app 先放焦点，再按
/// boxWords(框) 的 unicodeScalars 个数删；之后每 0.7 秒读一次，最多 5 次，读到空就停。
func clearHostText(_ box: AppSteps.Box, steps: AppSteps) -> (cleared: Bool, end: BoxEnd?)   // internal
```

规则：
- 第 7 步：框不空时，`isHostText(box.value, title: <这次认出的对话名>, left: left)` 为真就先清；为假照旧 `.humanBusy(Words.unsentWords)`。清之前查 `humanUsingApp`（有人 → `.humanBusy(personInApp)`）。窗口是这次还原的、并且 `profile.activateAfterRestore`：清之前先查没人、`activateAndReturn()` 一次，第 8 步不再激活第二次。清不干净 → `.failed(.clear, .partial, "框里你留下的字没清干净，没往下打字")`（读不到框 → `.unverifiable`），不打字。
- `end`：返回前最后一次完整读到的框。`isBlank` → `.empty`；`boxWords(框)` 非空、并且是 `boxWords(text)` 的开头一段或全部（码点比较，同 `clearMine`）→ `.mine(框里实际的字)`；第 7 步认出的 Host 的旧字没清干净 → `.mine(框里实际的字)`；其余 → `.other`；最后一次读被截断或读不到 → `nil`。
- `title`：认出对话后（第 5 步过了）就是 `profile.chatName(...)`，之前是 `nil`。

- [ ] **Step 1: 写失败的测试**（每条一个）

```swift
func testClaudeHostLeftoverIsClearedThenSent() throws {
    let d = claude(input: "Pack the")
    let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d,
                        left: LeftText(title: "Weekend plan", text: "Pack the"))
    XCTAssertEqual(r, .sent(title: "Weekend plan"))
    XCTAssertEqual(d.calls, [.setValue(""), .setValue("Pack the tent"), .press])
    XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"])
}
```

  - `testAntigravityHostLeftoverIsBackspacedThenTyped`：input/left `"Run the"` → `.sent`；`calls == [.focus, .backspace(7), .focus, .type("Run the probe"), .press]`。
  - `testMinimizedAntigravityLeftoverIsClearedAfterOneActivation`：`isMinimized = true` → `calls == [.restore, .activateAndReturn, .focus, .backspace(7), .focus, .type("Run the probe"), .press]`。
  - `testLeftoverRecordedInAnotherChatIsSomeonesWords`：`left.title == "Other plan"` → `.humanBusy("输入框里有没发出去的字")`、`calls == []`。
  - `testLeftoverThatDiffersByOneCharacterIsSomeonesWords`：input `"Pack the"`、`left.text == "Pack th"` → `.humanBusy`、`calls == []`。
  - `testLeftoverThatWillNotClearStopsAtClearAndTypesNothing`：Antigravity `backspaceIgnored`、input/left `"Run the"` → `.failed(.clear, .partial, _)`，`calls` 里没有 `.type`；`performSendReporting` 的 `end == .mine("Run the")`、`title == "rapp-probe"`。
  - `testSentReportsAnEmptyBoxAndTheTitle`：`end == .empty`、`title == "Weekend plan"`。
  - `testPersonBeforePressReportsOurWordsLeft`：第 10 步判有人 → `.humanBusy(_, leftOurText: true)`、`end == .mine("Pack the tent")`。
  - `testStoppedWhileTypingReportsTheTypedStart`：Antigravity 发 20 个字，第二段之前有人碰 → `end == .mine(前 16 个字)`。
  - `testSomeoneElsesWordsReportOther`：照 `testSomeoneElsesWordsInTheBoxAreNotClearedAndPartial` 的布置 → `end == .other`。
- [ ] **Step 2:** `nice -n 19 swift test --filter AppSendTests` → 编译失败（没有 `left:` 参数、`performSendReporting`）。
- [ ] **Step 3:** 按上面的规则实现；`clearMine` 和 `clearHostText` 用同一套清法（只是认法不同：开头一段）。更新 `PORTING.md` 第 3 部分 `SendTransaction.swift`、`AppSteps.swift` 的摘要。
- [ ] **Step 4:** `nice -n 19 swift test --filter App` 全过；`cd rust && nice -n 19 ~/.cargo/bin/cargo test -p rapp-host-core --test porting` 过。
- [ ] **Step 5: 提交** `git commit -m "feat(app): send 遇到框里是 Host 留下的字先清再发；失败时报告框里剩的字"`

### Task 3: clear、key、peek 三个动作

**Files:**
- Create: `Sources/RappCore/AppActions/BoxActions.swift`
- Modify: `rust/host-core/PORTING.md`（第 2 部分加一行、第 3 部分加摘要）
- Test: `Tests/RappCoreTests/AppBoxTests.swift`

**Interfaces:**
- Consumes: Task 1、2 的 `AppSteps`、`clearHostText`、`isHostText`、`BoxKey`、`BoxEnd`、`SendStep`、`CheckResult`、`humanUsingApp`、`humanWindowSeconds`。
- Produces:

```swift
public enum BoxOutcome: Equatable {
    case cleared(String)            // 清掉的原文；"" = 本来就是空的
    case keys(changed: Bool)        // 键都按完了；changed: Esc 后框里的字变了
    case sent                       // 回车发出去了，对话里看到了
    case peeked(String)             // 框里 Host 的字
    case humanBusy(String)
    case appBusy
    case notMine(String)
    case changed(String)
    case failed(SendStep, CheckResult, String)
    case unconfirmed(CheckResult, String)   // 按了一次回车，没核对上
}
public struct BoxReport: Equatable {
    public var outcome: BoxOutcome
    public var end: BoxEnd?
    public var title: String?
    public var before: String?      // 第一次完整读到的框
    public var pressed: Int         // 实际按下的键数
}
public let maxKeys = 20
public struct KeyWordsError: Error, Equatable { public var reason: String }
/// 空 → "要写要按的键"；不认识 → "只能按 delete、enter、esc"；超过 maxKeys → "一次最多按 20 个键"；
/// enter 不在最后或不止一个 → "enter 只能放在最后，只能有一个"。
public func parseKeys(_ words: [String]) -> Result<[BoxKey], KeyWordsError>
public func performClear(chat: String, left: LeftText?, profile: AppProfile, driver: AppDriver) -> BoxReport
public func performKeys(_ keys: [BoxKey], chat: String, left: LeftText?, expect: String?,
                        profile: AppProfile, driver: AppDriver) -> BoxReport
public func performPeek(chat: String, left: LeftText?, profile: AppProfile, driver: AppDriver) -> BoxReport
```

三个动作共同的前几步（顺序照 `send`）：读窗口（没有 → `.failed(.window, .rejected, "找不到这个应用的窗口")`；截断 → `.unverifiable`）→ `humanUsingApp` → `.humanBusy` → `restoreIfMinimized`（有人 → `.humanBusy("有人刚在用这台电脑，先不动窗口")`）→ 正好一个输入框 → `checkChat`（不对 → `.failed(.chat, .rejected, why)`）→ `profile.isBusy` → `.appBusy` → 读框，按 `isHostText` 分成空 / Host 的 / 别人的。还原过并且要激活（`clear`：`profile.activateAfterRestore`；`key`：总是；`peek`：从不）：激活前再查一次没人，`activateAndReturn()` 一次。

`performClear`：空 → `.cleared("")`，什么都不碰；别人的 → `.notMine("框里不是你留下的字，没动")`；Host 的 → 动手前查 `humanUsingApp`，再 `clearHostText`；清空 → `.cleared(原文)`、`end .empty`；没清干净 → `.failed(.clear, .partial, "清了，但框里还有你留下的字")`、`end .mine(剩的字)`（剩的不是原文的开头一段 → `end .other`）；读不到 → `.unverifiable`。

`performKeys`：`start = d.now()`；第 i 个键（从 1 数）：
1. 有人（`humanUsingApp` 或 `humanIdleSeconds() < now() - start`）→ `.humanBusy("按第 i 个键之前有人动了这台电脑，停下了。前面按了 i-1 个")`。
2. 重新读框。`delete`：框空 → 跳过（不按、不计数）；不是 Host 的 → `.notMine("框里不是你留下的字，没动")`。`enter`：`boxWords(框) != boxWords(expect)` → `.changed("框里的字变了，没按回车")`；框空 → `.notMine("输入框是空的，没有可发的字")`；不是 Host 的 → `.notMine("框里不是你留下的字，没按回车")`。`esc`：不看框是谁的。
3. `focus(框)` 失败 → `.failed(.focus, .rejected, "按第 i 个键之前焦点放不进输入框，停下了。前面按了 i-1 个")`。
4. 按一次（真机验收后改：`delete` 在 `write == .setValue` 的 app 里是 `setValue(去掉最后一个 Character 的字)`，每 0.3 秒读一次、最多 5 次，读回的 `boxWords` 必须等于它；`enter` 在三个 app 里都按 `box.sends[0]`（和 `send` 第 11 步同一个调用，不先放焦点，框里没有正好一个发送按钮 → `.failed(.key, .rejected, …)`、不按）；其余照旧 `pressKey`），`pressed += 1`，`pause(0.3)` 后读框：`delete` 后框的字必须比按之前短、并且是按之前的字的开头一段 → 当前 Host 的字更新成它；没变 → `.failed(.key, .noEffect, "按了第 i 个键，框里的字没变，停下了")`；变得对不上 → `.failed(.key, .partial, "按了第 i 个键，框里的字对不上了，停下了")`、`end .other`。`esc` 后字变了 → `changed = true`，之后框里的字不算 Host 的。`enter`：照 `send` 第 11 步，每 0.5 秒读一次、最多 20 次，框空了并且 `shows(expect, …)` → `.sent`；否则 `.unconfirmed`（字还在 → `.noEffect`「按了一次回车，字还在输入框里，没有再按」；框空了没看到 → `.unverifiable`），不再按。
5. 全部按完 → `.keys(changed:)`。`end` 按最后一次读到的框给（Host 的字非空 → `.mine`）。

`performPeek`：不按任何键；Host 的 → `.peeked(框里的字)`；空的、别人的 → `.notMine`（同上两句）。

- [ ] **Step 1: 写失败的测试**（每条一个；断言写全 `outcome`、`calls`、`end`、`pressed`）
  - `testParseKeysTakesOnlyDeleteEnterEscAndEnterLast`：`["delete","delete","enter"]` 成功；`[]`、`["tab"]`、`["left"]`、`["cmd+a"]`、21 个 `delete`、`["enter","delete"]`、`["enter","enter"]` 各回上面对应的 `reason`；`maxKeys == 20`。
  - `testClearOfAnEmptyBoxTouchesNothing`：`.cleared("")`、`calls == []`、`end == .empty`。
  - `testClaudeClearsHostTextWithOneSetValue`：input/left `"Pack the"` → `.cleared("Pack the")`、`calls == [.setValue("")]`、`end == .empty`、`title == "Weekend plan"`。
  - `testGrokClearsHostTextWithOneSetValue`。
  - `testAntigravityClearsHostTextByBackspacingEveryCharacter`：input/left `"跑一下 probe"` → `calls == [.focus, .backspace(9)]`。
  - `testClearOfSomeonesWordsIsNotMine`：left nil、input `"draft"` → `.notMine("框里不是你留下的字，没动")`、`calls == []`、`end == .other`。
  - `testClearOfWordsThatDifferByOneCharacterIsNotMine`（Review Focus 2）：input `"Pack the!"`、left `"Pack the"`。
  - `testClearInAnotherChatWithTheSameWordsIsNotMine`（Review Focus 3）：对话标题 `"Other plan"`、`chat: "Other plan"`、left `LeftText(title: "Weekend plan", text: "Pack the")` → `.notMine`、`calls == []`。
  - `testClearThatLeavesWordsStopsAtClearAndStaysMine`：Antigravity `backspaceIgnored` → `.failed(.clear, .partial, _)`、`end == .mine("Run the")`、`pauses` 里正好 5 个 0.7。
  - `testClearOnMinimizedAntigravityRestoresAndActivatesFirst`：`calls == [.restore, .activateAndReturn, .focus, .backspace(7)]`。
  - `testClearOnMinimizedClaudeRestoresWithoutActivating`：`calls == [.restore, .setValue("")]`。
  - `testClearWhileSomeoneUsesTheAppTouchesNothing`、`testClearWhileBusyIsAppBusy`、`testClearInTheWrongChatTouchesNothing`。
  - `testDeleteTwiceRemovesTheLastTwoCharactersOfHostText`：Claude input/left `"Pack the tent"` → `.keys(changed: false)`、`calls == [.focus, .key(.delete), .focus, .key(.delete)]`、`end == .mine("Pack the te")`、`pressed == 2`、`before == "Pack the tent"`。
  - `testDeleteAfterAnEmojiStillCountsAsHostText`（Review Focus 4）：input/left `"Done 👍🏽"` → `end == .mine("Done ")`。
  - `testDeleteOnSomeonesWordsIsNotMineAndPressesNothing`；`testDeleteOnAnEmptyBoxPressesNothing`（`pressed == 0`、`.keys(changed: false)`、`calls == []`）。
  - `testFocusThatWillNotStickStopsAndSaysWhichKey`：`focusFails`、`[.delete]` → `.failed(.focus, .rejected, d)`，`d` 含「第 1 个」，`pressed == 0`，没有 `.key`。
  - `testSomeoneTouchingBetweenKeysStopsAndSaysHowMany`：`onPause` 在第一个键之后把 `idle` 设成 `[0]` → `.humanBusy(d)`，`d` 含「前面按了 1 个」，`pressed == 1`，只有一个 `.key(.delete)`。
  - `testDeleteThatDoesNothingStopsAtKey`：`keysIgnored` → `.failed(.key, .noEffect, _)`、`pressed == 1`。
  - `testEscWorksOnSomeonesWords`：left nil、input `"draft"`、`[.esc]` → `.keys(changed: false)`、`pressed == 1`、`end == .other`。
  - `testEscThatChangesTheBoxSaysSoAndItIsNoLongerHostText`：`escClears`、left 对得上 → `.keys(changed: true)`、`end == .empty`。
  - `testEscWhileBusyIsAppBusyAndPressesNothing`。
  - `testEnterSendsHostTextThatMatchesExpect`：input/left/expect `"Pack the tent"`、`[.enter]` → `.sent`、`calls == [.focus, .key(.enter)]`、`d.turns.last?.paragraphs == ["Pack the tent"]`、`end == .empty`。
  - `testEnterWithBoxChangedSinceTheCardIsChangedAndNotPressed`：expect `"Pack the tent"`、input/left `"Pack the tents"` → `.changed("框里的字变了，没按回车")`、没有 `.key(.enter)`。
  - `testEnterOnAnEmptyBoxIsNotMine`。
  - `testEnterThatDoesNotShowIsUnconfirmedAndPressedOnce`（Review Focus 5）：`enterSends = false` → `.unconfirmed(.noEffect, _)`、`calls` 里正好一个 `.key(.enter)`、`end == .mine("Pack the tent")`。
  - `testDeleteThenEnterSendsWhatIsLeft`：input/left `"Pack the tentx"`、expect `"Pack the tent"`、`[.delete, .enter]` → `.sent`、`pressed == 2`。
  - `testKeysOnMinimizedClaudeRestoreActivateOnce`：`calls == [.restore, .activateAndReturn, .focus, .key(.delete)]`。
  - `testKeysOnMinimizedWithSomeoneAroundTouchNothing`：`idle = [5]` → `.humanBusy`、`calls == []`。
  - `testPeekGivesHostTextAndPressesNothing`：`.peeked("Pack the")`、`calls == []`。
  - `testPeekOfSomeonesWordsOrAnEmptyBoxIsNotMine`。
- [ ] **Step 2:** `nice -n 19 swift test --filter AppBoxTests` → 编译失败。
- [ ] **Step 3:** 实现 `BoxActions.swift`；登记 `PORTING.md`（第 2 部分一行，写法照 `SendTransaction.swift`；第 3 部分摘要）。
- [ ] **Step 4:** `nice -n 19 swift test --filter App` 全过；porting 测试过。
- [ ] **Step 5: 提交** `git commit -m "feat(app): clear、key、peek 三个动作，每步读回核对"`

### Task 4: rapp-host app 的 clear、key、peek 请求

**Files:**
- Modify: `Sources/RappCore/AppActions/AppRequest.swift`、`rust/host-core/PORTING.md`（第 2 部分 `AppRequest.swift` 那行写上新 verb；第 3 部分摘要）
- Test: `Tests/RappCoreTests/AppRequestTests.swift`

**Interfaces:**
- Consumes: Task 2 的 `performSendReporting`，Task 3 的 `performClear`、`performKeys`、`performPeek`、`parseKeys`。
- Produces: 上面「执行层的请求和回话」整节。`AppRequest` 加 `keys: [String]?`、`left: String?`、`leftTitle: String?`、`expect: String?`，`init` 在现有参数后面加 `keys: [String]? = nil, left: String? = nil, leftTitle: String? = nil, expect: String? = nil`；`AppError` 加 `notMine = "not_mine"`、`changed`（都是 2）。

规则：
- 字段：`send`/`wait`/`read` 照旧要 `text`、`chat`；`clear`/`peek` 要 `chat`；`key` 要 `chat`、`keys`。缺了 → `usage`「少了 …」。`parseKeys` 不过 → `usage` + 它的 `reason`；有 `enter` 没 `expect` → `usage`「按回车要带上东家看过的字」。这些都在碰窗口之前。
- 不认识的 verb：「不认识「x」，只能是 ls、send、wait、read、clear、key、peek」。
- `clear`、`key`、`peek` 都在 `host.exclusive` 里做（拿不到锁 → `lock` 3）；这次还原过的窗口，做完没人用时再最小化（同 `Job.send`）；都带 `restored`。
- `BoxOutcome` → 回话：`.cleared(s)` → `already: s.isEmpty`、`chars: s.count`、`cleared: s`；`.keys(changed)` → `boxChanged: changed`；`.sent` → `sent: true`、`wasMinimized`；`.peeked(s)` → `box: s`、`boxMine: true`；`.humanBusy` → `human`；`.appBusy` → `busy`，`detail`「<名字> 正在回答，等它说完再清」（clear）/「…再按」（key、peek）；`.notMine` → `not_mine`；`.changed` → `changed`；`.failed(step, …)` → 照 `send` 的映射（`.chat` → 14，`.window` → 1，其余 `step` 13，`pressed: false`）；`.unconfirmed` → `step` 13、`step: "send"`、`pressed: true`。`key` 的每条回话（成功、失败）带 `keysPressed`；成功另带 `boxBefore`、`box`、`boxChars`（`Character` 数）、`boxMine`（`end` 是 `.mine`）。
- 所有 `clear`/`key`/`peek`/`send` 的回话：`end` → `boxEnd`（+ `boxLeft`），`title` 不为空就带。`left` + `leftTitle` → `LeftText(title: leftTitle, text: left)`，只有一个当作 nil。

- [ ] **Step 1: 写失败的测试**（每条一个，用现有的 `expect(_:exit:error:)`）
  - `testClearReplyCarriesTitleCharsAndTheClearedText`：`AppRequest(verb: "clear", app: "claude", chat: "Weekend plan", left: "Pack the", leftTitle: "Weekend plan")`、input `"Pack the"` → exit 0；`title == "Weekend plan"`、`already == false`、`chars == 8`、`cleared == "Pack the"`、`boxEnd == "empty"`、没有 `boxLeft`、`restored == false`。
  - `testClearOfAnEmptyBoxSaysAlready`：`already == true`、`chars == 0`、`cleared == ""`。
  - `testWordsThatAreNotHostsAre2NotMine`：clear、key `["delete"]`、key `["enter"]`（带 expect）、peek 各一次 → exit 2、`error == "not_mine"`、`boxEnd == "other"`、`d.input` 没变。
  - `testLeftWithoutLeftTitleIsNoLeft`：只给 `left` → `not_mine`。
  - `testKeyReplyCarriesPressedTheBoxAndWhetherItIsHosts`：`keys: ["delete","delete"]`、input/left `"Pack the tent"` → `keysPressed == 2`、`boxBefore == "Pack the tent"`、`box == "Pack the te"`、`boxChars == 11`、`boxMine == true`、`boxEnd == "mine"`、`boxLeft == "Pack the te"`、`boxChanged == false`。
  - `testBadKeysAre2AndTouchNothing`：`["tab"]`、21 个、`["enter","delete"]`、`["enter"]` 没 `expect`、没有 `keys` → exit 2 `usage`，`d.calls == []`，`d.snapshots == 0`。
  - `testKeyStoppedBySomeoneIs10AndSaysHowManyWerePressed`：`keysPressed == 1`、`leftOurText == false`。
  - `testKeyFocusFailureIs13WithStepFocus`：`step == "focus"`、`pressed == false`、`keysPressed == 0`。
  - `testEnterThatWentCarriesSentAndWasMinimized`：最小化的 Claude → `sent == true`、`wasMinimized == true`、`restored == true`、做完又最小化（`d.calls.last == .minimize`）。
  - `testEnterUnconfirmedIs13WithPressed`：`step == "send"`、`pressed == true`。
  - `testChangedBoxIs2Changed`。
  - `testPeekCarriesTheBox`：`box == "Pack the"`、`boxMine == true`、`d.calls == []`。
  - `testFailedSendCarriesBoxLeftAndTitle`：第 10 步有人 → exit 10、`boxEnd == "mine"`、`boxLeft == "Pack the tent"`、`title == "Weekend plan"`。
  - `testSendWithLeftClearsThenSends`：请求带 `left`/`leftTitle`、input `"Pack the"` → exit 0、`d.calls == [.setValue(""), .setValue("Pack the tent"), .press]`、`boxEnd == "empty"`。
  - `testClearKeyAndPeekTakeTheLock`：各一次 `exclusiveCount` 加 1；`refuseLock` → exit 3 `lock`、`retryable == true`。
  - `testUnknownVerbNamesAllSeven`（现有 `testUnknownVerbIs2` 如断言了说明，一并改）。
- [ ] **Step 2:** `nice -n 19 swift test --filter AppRequestTests` → 失败。
- [ ] **Step 3:** 实现；更新 `PORTING.md`。
- [ ] **Step 4:** `nice -n 19 swift test --filter App` 全过；porting 测试过；`nice -n 19 swift build -c release --product rapp-host` 过。
- [ ] **Step 5: 提交** `git commit -m "feat(app): rapp-host app 接 clear、key、peek；send 回话带框里剩的字"`

### Task 5: 服务：记下 Host 留下的字，send 带上它，clear

**Files:**
- Create: `rust/service/src/app_left.rs`（带单元测试）
- Modify: `rust/service/src/lib.rs`（`mod app_left;`）、`rust/service/src/app_cmd.rs`、`rust/service/src/ipc.rs`（`"app_clear" | "app_key"` 加进 `app_*` 那一支）、`rust/net/src/msg.rs`（`once()`）
- Test: `app_left.rs`、`app_cmd.rs`、`msg.rs` 现有的测试模块

**Interfaces:**
- Consumes: 上面「执行层的请求和回话」。
- Produces:

```rust
// app_left.rs
pub(crate) const LEFT_FILE: &str = "app-left.json";
pub(crate) const LEFT_FOR: i64 = 24 * 60 * 60 * 1000;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Left { pub title: String, pub text: String, pub caller: Option<String>, pub at: i64 }
/// app `id` 的那条，还不到 LEFT_FOR；过期的顺手删掉。文件读不出来当作没有。
pub(crate) fn get(home: &Path, id: &str, now: i64) -> Option<Left>
/// 按执行层的回话 r 改记录：boxEnd "mine"、boxLeft 是非空字符串、title 是字符串 → 记成 Left { title, text: boxLeft, caller, at: now }
/// （盖掉旧的）；"empty"、"other" → 删；其余（没读到）→ 不动。读不出来的文件当作空的重写。
pub(crate) fn settle(home: &Path, id: &str, r: &Value, caller: Option<&str>, now: i64) -> std::io::Result<()>

// app_cmd.rs
pub(crate) enum Verb { Ls, Send, Wait, Read, Clear, Key, Peek }
// of_ipc: "app_clear" → Clear，"app_key" → Key（Peek 没有 IPC，只在服务之间和执行层用）
// fields: Clear ["app","chat"]；Key ["app","chat","keys","expect","thenEnter"]；Peek ["app","chat"]
// told:   Clear ["title","already","chars","cleared","restored"]
//         Key   ["title","keysPressed","boxChars","boxMine","boxChanged","sent","wasMinimized","restored"]
//         Peek  ["title","box","boxMine","restored"]
// whole:  Clear title 是字符串；Key keysPressed 是数；Peek box 是字符串
// recorded: Send、Read、Clear、Key
/// Send，或 keys 里有 "enter" 的 Key：没有像样的回话就是「不知道发出去没有」。
fn may_send(verb: Verb, keys: &Value) -> bool
```

规则：
- `get`/`settle` 在 `app_left.rs` 自己的一把进程内锁里读写（照 `kept_with` 的 `static FILE: Mutex<()>`），读用 `rapp_net::config::read_json`，写用 `rapp_net::config::write_json`（0600）。文件内容：`{"<app id>": Left, …}`。写不进去：调用方记 `app_left_failed` 警告，不带路径。
- `send`（目标设备）：拉起执行层前 `get` 到记录，就在请求里加 `"left": text, "leftTitle": title`；回话回来 `settle`（caller = `who.caller`）。
- `clear`（目标设备）：`one_at_a_time`；剩的时间不够 `SEND_LEAST` → `busy` 11 `LATE`；请求 `{"verb":"clear","app":id,"chat":chat}` 加上记录；等 `SEND_WAIT`；回话回来 `settle`；成功时 `said.text = cleared`。
- `local()` 记完记录后，从回话里拿掉 `boxEnd`、`boxLeft`（所有 verb）。`cleared` 要跨设备给发起设备记录，所以只在 `handled()` 最后（交给命令行之前）拿掉。
- `handled()`：`Send`、`Clear`、`Key` 没有 `caller` → 5；`Send`、`Key` 照 `hold_ok` 查 `hold`。`done()`：`Clear`、`Key`、`Peek` 没有字符串 `chat` → `usage` 2「要给出对话名」，在 `ls` 之前。
- `serve()`：`Send`、`Clear`、`Key`、`Peek` 都要过 `admit`，否则 `not key-trusted`。
- `ran()`、`gave_up()`：第一期对 `Verb::Send` 回 `unsure` 的地方改用 `may_send`；`gave_up(verb: Verb, sends: bool, sent: bool)`。
- `KNOWN` 加 `"not_mine"`、`"changed"`。`anew`：失败时也拷整数的 `keysPressed`（新常量 `COUNTS: [&str; 1] = ["keysPressed"]`）。
- `record()`：`Said` 加 `keys: Option<Vec<String>>`、`before: Option<String>`、`after: Option<String>`，有就写进那一行（字段名 `keys`、`before`、`after`）。`clear` 两端的行：`op: "clear"`、`text` = 清掉的原文。
- `Op::once()`：`Op::AppCmd { verb, .. } => matches!(verb.as_str(), "send" | "clear" | "key")`。

- [ ] **Step 1: 写失败的测试**
  - `app_left.rs`（临时目录）：`a_left_text_is_kept_per_app_and_the_new_one_wins`；`a_left_text_older_than_a_day_is_gone`（`at = now - LEFT_FOR` → `None`，文件里也没了；`at = now - LEFT_FOR + 1` → 还在）；`an_empty_or_other_box_forgets_it`；`an_unread_box_keeps_it`（`json!({"ok":false,"error":"host"})`）；`mine_without_words_or_title_keeps_what_was_there`；`the_file_is_private`（`mode & 0o777 == 0o600`）；`a_file_that_cannot_be_read_is_none_and_is_written_anew`。
  - `app_cmd.rs`（假 `rapp-host` 用现有的 `HOST`/`says`/`asked`；新工具 `left_path(d)`、`left(d) -> Value`）：
    - `a_send_that_left_our_words_is_remembered`：`says(&d, "send", &json!({"ok":false,"error":"human","detail":"有人","leftOurText":true,"boxEnd":"mine","boxLeft":"zq-半句","title":TITLE}), 10)` → `left(&d)["claude-desktop"]` 的 `title == TITLE`、`text == "zq-半句"`、`caller == ME`；回话里没有 `boxEnd`、`boxLeft`。
    - `the_next_send_gives_the_host_what_was_left`：接着再 send → 执行层的 send 请求有 `"left": "zq-半句"`、`"leftTitle": TITLE`。
    - `what_was_left_a_day_ago_is_not_given`。
    - `a_send_that_went_forgets_what_was_left`：send 回话带 `"boxEnd":"empty"` → 记录没了。
    - `clear_gives_the_host_what_was_left_and_forgets_it_when_done`：执行层收到 `{"verb":"clear","app":"claude-desktop","chat":CHAT,"left":"zq-半句","leftTitle":TITLE}`；回话 `== json!({"ok":true,"code":0,"title":TITLE,"already":false,"chars":4,"restored":false,"device":ID})`（没有 `cleared`）；记录没了；`records(&d)` 最后一行 `op == "clear"`、`text == "zq-半句"`。
    - `a_clear_that_left_words_remembers_them`：13、`step: "clear"`、`boxEnd: "mine"`、`boxLeft: "zq-半"` → 记录变成 `"zq-半"`。
    - `a_clear_of_someone_elses_words_is_two_and_forgets_the_record`（Review Focus 2）：`not_mine` 2、`boxEnd: "other"` → 回 2，记录没了。
    - `a_clear_from_outside_a_terminal_is_five_and_asks_nobody`；`a_clear_asks_the_owner_nothing`（`asks(&mut d)` 为空）；`a_clear_without_a_chat_is_two`。
    - `a_clear_on_another_mac_is_recorded_on_both_with_the_text`：两台 Mac（照 `another_mac_is_asked_through_its_service`）；两边各一行 `op: "clear"`、`text` 是原文；给命令行的回话没有 `cleared`。
    - `clear_key_and_peek_from_a_device_not_key_trusted_are_refused_there`：照 `a_send_from_a_device_not_key_trusted_is_refused_there`，三个 verb 都回 `{"ok":false,"error":"not key-trusted"}`，执行层没被问。
  - `msg.rs` 的 `app_cmd_wire`：`for verb in ["ls","send","wait","read","clear","key","peek"]`，`assert_eq!(op.once(), matches!(verb, "send" | "clear" | "key"), "{verb}")`。
- [ ] **Step 2:** `cd rust && nice -n 19 ~/.cargo/bin/cargo test -p rapp-service app_ && nice -n 19 ~/.cargo/bin/cargo test -p rapp-net app_cmd_wire` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同样两条命令全过；`nice -n 19 ~/.cargo/bin/cargo clippy -p rapp-service -p rapp-net --all-targets -- -D warnings` 没有警告。
- [ ] **Step 5: 提交** `git commit -m "feat(app): 服务记下 Host 留下的字，send 带上它；rapp app clear 的服务端"`

### Task 6: 服务：key 和回车的编排

**Files:**
- Modify: `rust/service/src/app_cmd.rs`
- Test: `app_cmd.rs` 的测试模块

**Interfaces:**
- Consumes: Task 5 的 `Verb::Key`/`Verb::Peek`、`app_left::{get, settle}`、`may_send`；第一期的 `nod`、`once`、`find`、`row`、`keep`、`Pending`。
- Produces:

```rust
const KEYS_MAX: usize = 20;
const BAD_KEYS: &str = "只能按 delete、enter、esc";
const TOO_MANY_KEYS: &str = "一次最多按 20 个键";
const ENTER_LAST: &str = "enter 只能放在最后，只能有一个";
const NO_KEYS: &str = "要写要按的键";
const NO_CHAT: &str = "要给出对话名";
const KEYS_WAITING: &str = "前面的键按过了，回车还在等东家点头。接着等只写 enter 再运行一次";
const KEYS_EXPIRED: &str = "卡片过期了。前面的键按过了，只写 enter 再运行一次会重新请东家点头";
/// 1 到 KEYS_MAX 个 "delete"/"enter"/"esc" 字符串，enter 只在最后、只有一个；否则 usage 2 和上面对应的话。
fn keys_of(keys: &Value) -> Result<Vec<String>, Value>
/// 目标设备上一步 key：keys 里有 enter 或 thenEnter 为真时，待取记录还在 → busy 11 NOT_TAKEN；请求
/// {"verb":"key","app","chat","keys"} 加记录、加 expect；settle；有 sent 就记成 Pending（text = expect，chat = title，
/// minimize = wasMinimized），并在拉起执行层前先删掉这个 app 留着的已取回复（同 send）。
async fn key(state: &State, id: &str, args: &Value, who: &Who, at: &When, said: &mut Said) -> Value
/// 目标设备上的 peek：待取记录还在 → busy 11 NOT_TAKEN；请求 {"verb":"peek","app","chat"} 加记录；settle。
async fn peek(state: &State, id: &str, chat: &str, at: &When) -> Value
/// 发起设备上带 enter 的 key：前面的键（{"keys": 前面的, "thenEnter": true}）→ peek → nod（text = peek 的 box）→
/// {"keys": ["enter"], "expect": box}。step 做一步（本机或别的设备）。返回最后的回话、点头方式、发出去的字。
async fn enter_steps<S, F>(state: &Arc<State>, (device, called): (&str, &str), app: &Value, cmd: &Value, who: &Who,
                           mut step: S) -> (Value, Option<&'static str>, Option<String>)
where S: FnMut(Verb, Value) -> F, F: Future<Output = Value>
```

规则：
- `done()`/`ask()` 之前：`Key` 先 `keys_of`（在 `ls` 之前），不过就回它的 2。
- 本机（`done()`，`who.asks`）：没有 `enter` → `key()` 一步；有 `enter` → `enter_steps`，`step` 调本机的 `key()`/`peek()`，`app` = `row(&apps, &id)`。被别的设备问（`!who.asks`）：`Key` 照请求做一步（有 `enter` 却没有字符串 `expect` → `usage` 2），`Peek` 做一步。
- 别的设备（`ask()`）：没有 `enter` → `once(Key)`；有 `enter` → 先 `once(Ls)` 找到 app 和它那一行（照 `nod_there`：没有 → 12，没在运行 → 1），再 `enter_steps`，`step` 调 `once`；按回车那一步之前把点头方式放进 `who.approval`。
- `enter_steps`：前面的键回话不是成功 → 原样返回；`peek` 不是成功 → 原样返回（`not_mine` 2、`busy` 11 都从这里出去）；`nod` 的参数 `{"text": box, "chat": cmd["chat"], "hold": cmd["hold"]}`（`unseen`、超长照第一期拦）；前面有键时 `nod` 回的 `waiting`/`expired` 把 `detail` 换成 `KEYS_WAITING`/`KEYS_EXPIRED`（`error`、`code` 不变）；点头后按回车。
- 记录：目标设备的 `key` 行：`keys` = 这一步的键、`before` = `boxBefore`、`after` = `box`，有 `sent` 时 `text` = `expect`。发起设备（本机编排也算一行）的 `key` 行：`keys` = 命令的全部键、`approval`、发出去时 `text` = 发出去的字，没有 `before`/`after`。本机编排时目标那几步不各记一行（`key()`/`peek()` 不经 `local()`），由编排把 `before`/`after` 填进同一行。`local()` 记完从 `Key` 的回话里拿掉 `box`、`boxBefore`；`Peek` 的 `box` 留着（发起设备拿它出卡），命令行永远收不到 peek 的回话。
- 带 `enter` 的那一步：`SEND_LEAST` 不够 → `busy` 11 `LATE`；执行层没回话或回话不像样 → `unsure` 4（`may_send`）；`pressed: true` → 4（`shaped` 现有逻辑）。

- [ ] **Step 1: 写失败的测试**（命令 `json!({"cmd":"app_key","caller":ME,"app":"claude","chat":CHAT,"keys":[…]})`；假 `rapp-host` 的 `key`、`peek` 回话用 `says`）
  - `keys_are_checked_before_anything`：`[]` → `NO_KEYS`；`["tab"]` → `BAD_KEYS`；21 个 `"delete"` → `TOO_MANY_KEYS`；`["enter","delete"]`、`["enter","enter"]` → `ENTER_LAST`；`"delete"`（不是数组）→ `NO_KEYS`；都是 `{"ok":false,"error":"usage","code":2,"detail":…,"device":ID}`，`asked(&d)` 为空。
  - `a_key_without_enter_is_one_run_and_asks_nobody`：先写一条记录；`["delete","delete"]` → 执行层收到 `{"verb":"key","app":"claude-desktop","chat":CHAT,"keys":["delete","delete"],"left":…,"leftTitle":…}`；回话有 `keysPressed`、`boxChars`、`boxMine`，没有 `box`、`boxBefore`、`boxLeft`；记录变成回话里的 `boxLeft`；记录文件最后一行 `op == "key"`、`keys == ["delete","delete"]`、`before`/`after` 是全文；`asks(&mut d)` 为空。
  - `enter_reads_the_box_asks_the_owner_with_it_then_presses`：peek 回 `{"ok":true,"title":TITLE,"box":"zq-留下","boxMine":true,"restored":false}`；key 回 `{"ok":true,"title":TITLE,"keysPressed":1,"box":"","boxBefore":"zq-留下","boxChars":0,"boxMine":false,"boxChanged":false,"sent":true,"wasMinimized":false,"restored":false,"boxEnd":"empty"}` → `verbs(&asked(&d)) == ["ls","peek","key"]`；`asks(&mut d) == [ask_of(&format!("app:{ID}/claude-desktop"), true, &title, "zq-留下", 100)]`（`title` 照 send 的写法）；最后一个 key 请求 `keys == ["enter"]`、`expect == "zq-留下"`；`pending(&d)["claude-desktop"]` 的 `text == "zq-留下"`、`chat == TITLE`；记录 `approval == "approved"`、`text == "zq-留下"`；之后 `read` 照常取回。
  - `keys_before_enter_run_first_and_say_an_enter_follows`：`["delete","enter"]` → `verbs == ["ls","key","peek","key"]`；第一个 key 请求 `keys == ["delete"]`、`thenEnter == true`。
  - `enter_when_the_owner_says_no_presses_nothing`：ask 回 denied → 6，`verbs == ["ls","peek"]`。
  - `enter_that_still_waits_after_keys_says_to_run_enter_alone`（Review Focus 1）：`["delete","enter"]`、ask 回 `{"error":"waiting"}` → `error == "waiting"`、`code == 7`、`detail == KEYS_WAITING`；只有 `["enter"]` 时 `detail == WAITING`；expired 同理（`KEYS_EXPIRED`/`EXPIRED`）。
  - `enter_while_a_send_is_pending_is_eleven_and_asks_nobody`：先发一句不取；`["enter"]` → 11 `NOT_TAKEN`，执行层没收到 key；`["delete","enter"]` → 11，执行层没收到 key；都没有卡。
  - `enter_on_words_that_are_not_the_hosts_is_two_and_asks_nobody`：peek 回 `not_mine` 2 → 2，没有卡。
  - `enter_unconfirmed_is_four_and_goes_once`（Review Focus 5）：key 回 `{"ok":false,"error":"step","detail":"按了一次回车…","step":"send","result":"疑似没生效","check":"noEffect","pressed":true,"keysPressed":1}`、13 → `code == 4`、`error == "unsure"`；执行层只收到一次 `keys == ["enter"]`。
  - `an_enter_without_a_proper_answer_is_unsure`：`says_text(&d, "key", "not json\n", 0)` → 4。
  - `esc_alone_needs_no_card`：`["esc"]` → 一次 key，没有 peek、没有卡。
  - `enter_on_another_mac_asks_here_and_presses_there`：两台 Mac；`there(cmd)` 带 `["enter"]` → B 的 `verbs == ["ls","peek","key"]`；卡在 A；B 的 pending 有这句；A、B 各一行 key 记录，只有 B 的有 `before`/`after`；A 给命令行的回话没有 `box`。
  - `a_far_key_answer_carries_no_box_text`（`#[test]`）：`anew(Verb::Key, &json!({"ok":true,"code":0,"keysPressed":1,"box":"秘密","boxBefore":"秘密x"}))` 没有 `box`、`boxBefore`；`anew(Verb::Peek, &json!({"ok":true,"box":"zq"}))["box"] == "zq"`；失败回话的 `"keysPressed": 2` 拷过来。
- [ ] **Step 2:** `cd rust && nice -n 19 ~/.cargo/bin/cargo test -p rapp-service app_` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同一命令全过；`nice -n 19 ~/.cargo/bin/cargo clippy -p rapp-service --all-targets -- -D warnings` 没有警告。
- [ ] **Step 5: 提交** `git commit -m "feat(app): rapp app key 的服务端，回车前读框请东家点头"`

### Task 7: 命令行和端到端

**Files:**
- Modify: `rust/cli/src/app.rs`、`rust/cli/src/args.rs`（帮助两行；`app` 后面不写或写错时的说明）、`rust/testkit/src/bin/fake-rapp-host.rs`、`rust/testkit/tests/app_cmds.rs`
- Test: `app.rs`、`args.rs` 的测试模块；`app_cmds.rs`

**Interfaces:**
- Consumes: IPC `{"cmd":"app_clear","device","caller","app","chat"}`、`{"cmd":"app_key","device","caller","app","chat","keys":[…]}`（Task 5、6）。
- Produces:

```rust
pub const VERBS: [&str; 6] = ["ls", "send", "wait", "read", "clear", "key"];
pub enum What { /* 现有的四个 */ Clear { at: At, chat: String }, Key { at: At, chat: String, keys: Vec<String> } }
```

帮助（`args.rs`，接在 `rapp app read` 那行后面）：

```
rapp app clear [设备/]<app> --chat <对话名> [--json]              清掉你留在输入框里的字（别人的字不动）
rapp app key [设备/]<app> --chat <对话名> [--json] <键>[,<键>…]    按键：delete、enter、esc；enter 要东家点头，只能放最后
```

`app` 后面不写或写错：「要写 ls、send、wait、read、clear 或 key」。

规则：
- `parse("clear", …)`：一个 `[设备/]<app>`、`--chat`（同 send 的写法和说明）、`--json`；多写 → 「多写了：x」。`parse("key", …)`：`[设备/]<app>`、`--chat`、`--json`、一个键串；键串按 `,` 切开、去掉两头空白，有空的 → 「键之间用逗号隔开，不能有空的」；没写键 → 「要写要按的键」；两个键串 → 「多写了：x」。键的名字和个数由服务查。
- `run`：`clear`、`key` 没有 `RAPP_TERM` → 5。`patience`：`Key` = `CALL + HOLD`（330 秒），`Clear` = `CALL`（230 秒）。`unanswered`：`"clear"` → `{"ok":false,"error":"unsure","code":4,"detail":"不知道清掉没有，用同样的参数再清一次"}`；`"key"` → 同 send（`UNSURE`）。
- `printed`：`clear`：`already` → 「输入框本来就是空的」；否则「清掉了 N 个字」（N = `chars`）。`key`：「按了 N 个键，」再接（`sent` → 「发出去了，对话「t」」；`boxChars == 0` → 「输入框空了」；`boxMine` → 「输入框里还有 M 个字」；否则「输入框里有 M 个字，不算你留下的」），`boxChanged` 再接「。按 Esc 后框里的字变了」；都以换行结尾。
- `fake-rapp-host` 的 `app_reply`：`clear` → `{"ok":true,"title":req.chat,"already":true,"chars":0,"cleared":"","restored":false,"boxEnd":"empty"}`；`key` → `keysPressed` = `keys` 的个数、`box`/`boxBefore` 为 `""`、`boxChars` 0、`boxMine` false、`boxChanged` false、`restored` false、`boxEnd` `"empty"`，`keys` 里有 `enter` 再加 `"sent":true,"wasMinimized":false`；`peek` → `{"ok":true,"title":req.chat,"box":"zq-留下的字","boxMine":true,"restored":false}`。`app-<verb>.json`/`.code` 照旧能盖掉默认的。

- [ ] **Step 1: 写失败的测试**
  - `app.rs`：
    - `clear_and_key_forms`：`p("clear", &["claude","--chat","周报"]) == Ok((What::Clear { at: at(None, "claude"), chat: "周报".into() }, false))`；`p("key", &["mac-b/claude","--chat","c","delete, enter","--json"]) == Ok((What::Key { at: at(Some("mac-b"), "claude"), chat: "c".into(), keys: vec!["delete".into(), "enter".into()] }, true))`。
    - `clear_and_key_refuse_what_they_cannot_do`：上面每条说明各一例；`--hold` → 「不认识的选项：--hold」。
    - `what_clear_and_key_print`：`printed("clear", &json!({"ok":true,"already":true})) == "输入框本来就是空的\n"`；`json!({"ok":true,"already":false,"chars":8})` → `"清掉了 8 个字\n"`；`printed("key", &json!({"ok":true,"keysPressed":2,"boxChars":11,"boxMine":true})) == "按了 2 个键，输入框里还有 11 个字\n"`；`{"keysPressed":1,"sent":true,"title":"周报"}` → `"按了 1 个键，发出去了，对话「周报」\n"`；`{"keysPressed":1,"boxChars":3,"boxMine":false}` → `"按了 1 个键，输入框里有 3 个字，不算你留下的\n"`；`{"keysPressed":1,"boxChars":0,"boxChanged":true}` → `"按了 1 个键，输入框空了。按 Esc 后框里的字变了\n"`。
    - `the_service_has_long_enough` 加 Clear 230 秒、Key 330 秒；`no_answer_is_unsure_for_what_may_have_been_done` 加 `"clear"`、`"key"`；`asked_finds_its_commands_and_json` 加 `["app","clear","x","--json"]` → `Some(true)`、`["app","key","x","--json"]` → `Some(true)`。
  - `args.rs`：现有 `p("app")` 的断言改成新说明；`p("app clear claude --chat c")` 得到 `Cmd::App { what: What::Clear { … }, json: false }`。
  - `app_cmds.rs` `clear_and_keys_through_the_service`：不在 rApp 终端里 `clear`、`key` 都是 5，`--json` 时一个对象；在终端 `a` 里 `clear claude --chat rapp-test` → 0、stdout「输入框本来就是空的\n」；`key claude --chat rapp-test delete` → 0「按了 1 个键，输入框空了\n」；`key claude --chat rapp-test tab` → 2、stderr「只能按 delete、enter、esc\n」；`key claude --chat rapp-test enter` → 7「还在等东家点头，用同样的参数再运行一次接着等\n」；`answer(&r, &a, "Rapp-Allow-Once", "zq-留下的字")`；再跑一次 → 0「按了 1 个键，发出去了，对话「rapp-test」\n」；执行层收到的最后一个请求 `== json!({"verb":"key","app":"claude-desktop","chat":"rapp-test","keys":["enter"],"expect":"zq-留下的字"})`；取走以前 `send` → 11；`read claude` → 0「回复：zq-留下的字\n」。
- [ ] **Step 2:** `cd rust && nice -n 19 ~/.cargo/bin/cargo test -p rapp-cli app && nice -n 19 ~/.cargo/bin/cargo test -p rapp-testkit --test app_cmds` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同样两条命令全过；再跑一遍 `nice -n 19 ~/.cargo/bin/cargo test -p rapp-service -p rapp-net -p rapp-host-core --no-fail-fast` 和 `nice -n 19 swift test --filter App`；`nice -n 19 ~/.cargo/bin/cargo clippy -p rapp-cli -p rapp-testkit --all-targets -- -D warnings` 没有警告。
- [ ] **Step 5: 提交** `git commit -m "feat(app): rapp app clear 和 rapp app key 命令"`

### Task 8: 真机验收清单（不碰设备）

**Files:**
- Create: `docs/superpowers/specs/2026-12-13-rapp-app-keys-acceptance.md`
- Modify: `tasks/todo.md`（「### rapp app 执行层（Opus 重做，feat/app-redo，2026-12-13）」那一节后面加一节）

真机验收由主会话做。这个任务只写清单和待办，不运行任何会操作 app 或这台 Mac 的命令。

- [ ] **Step 1: 写验收清单**，结构照 `docs/superpowers/specs/2026-12-12-rapp-app-commands-b-acceptance.md`：
  - 「怎么测」：用本分支编出来的 `rapp`、服务、`rapp-term` 和 release 版 `rapp-host` 在临时数据目录起一套（`rust/testkit/tests/app_real.rs` 的办法），或者等合并发版后用装好的 rApp，在 rApp 的一个终端里跑；三个 app 各用一个试验对话（Claude「ACC-2 回复测试」、Antigravity「rapp-probe」、Grok Bot 的试验对话）；Grok Bot 额度用完时这一项记下来另测。
  - 「结果」表：一行一项，写命令、要看到的结果，结果列空着。照规格 §7，编号照规格（第 7 项放在最后）：
    1. `send` 中途动一下鼠标造出 Host 留下的字（回 10），`rapp app clear <app> --chat <对话>` → 0「清掉了 N 个字」，框空了；三个 app 各 3 次。
    2. 手动在框里打几个字：`clear`、`key … delete`、`key … enter` 都回 2「框里不是你留下的字…」，字一个没少。
    3. 留下字后直接 `send` 新话：0，对话里只有新话，没有旧的半截。
    4. 留下字后 `key … delete,delete`：0「按了 2 个键，输入框里还有 M 个字」，框里少了最后两个字；接着 `clear` 仍回 0。
    5. 留下字后 `key … enter`：Claude、Antigravity 第一次出卡（「允许使用」），Grok Bot 每次出卡（「允许发送」），卡片上是框里的字；点允许后 0「…发出去了」；`wait`、`read` 取回回复。
    6. 一次按几个键时中途动鼠标：10，说明里写按到了第几个。
    8. 卡片出来后、点允许前手动改框里的字，再点允许、重跑 `key … enter`：2「框里的字变了，没按回车」，回车没按。
    9. 最小化的 Claude 上 `key … delete`：还原、激活一次再切回，删掉一个字，最后又最小化；前台 app 没变。
    7. 前台是别的 app（比如 Finder）时 `key`：前台不变，键只落在目标 app 的输入框。
  - 另记三条要真机定的：Claude、Grok Bot 设空值能不能清干净（规格 §9；清不干净就要补删除键，这时回到 Task 3 先加一个测试再改）；三个 app 上回车是不是发送；`local/app-log` 里 `clear` 两端都有原文、`key` 只在 app 所在设备有框里的字，服务日志里没有正文。
- [ ] **Step 2: 写待办**：`tasks/todo.md` 加一节「### rapp app 第二期第一段：清空、按键（feat/app-keys，2026-12-13）」，第一行写规格、计划、验收清单的路径；下面每项验收一条 `- [ ]`（编号和清单一致）；再加一条「发版说明提一句：Host 能清掉自己留在输入框里的字，能按删除、回车、Esc」。
- [ ] **Step 3: 检查**：`git diff --stat` 只有这两个文件。
- [ ] **Step 4: 提交** `git commit -m "docs(app): 清空、按键的真机验收清单和待办"`
