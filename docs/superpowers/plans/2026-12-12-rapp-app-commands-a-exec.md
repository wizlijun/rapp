# rapp app 执行层（规格第一期，原第 1、2 段）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development。所有子 agent 一律用 Opus。

**Goal:** 在装了 app 的那台 Mac 上，`rapp-host app` 能对 Claude、Antigravity、Grok Bot 可靠地列出、发话、等、取回复；核对不过就停，不发错、不动人的草稿、不交半截回复。

**Architecture:** 判断全在 `RappCore/AppActions`（只 import Foundation），对着假控件树和假执行器测。三个 app 的差别只写在数据文件 `gui/assets/app_actions.json`。`rapp-host app` 一个请求一个进程：标准输入一段 JSON，标准输出一行 JSON，退出码分情况；它只读控件树和动手。命令层（另一份计划）由服务拉起它。

**Tech Stack:** Swift 5.9；XCTest；rapp-host 用 ApplicationServices / AppKit 的公开接口。

**Spec:** `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（**0.1 优先**，再看 §6.4、6.6、6.7、6.9）；实测依据 `…-probe-results.md`。这份计划是重写：Sonnet 写的旧实现已撤下，**不要去 git 历史里看旧代码**，照本计划写。

## 已实测的事实（写代码和造假控件树的依据）

- 节点名：有 `AXDescription` 取它，否则取 `AXTitle`。
- 「多久没人操作」读 `CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: <任意输入>)`：往进程投的按键**不会**让它清零，真人操作会。（`.hidSystemState` 相反，不能用。2026-12-12 实测两次。）
- 后台投 ⌘A 不生效；按删除键（键码 51）N 次能删掉 N 个字。
- 窗口最小化以后控件树不更新或读不到；还原后 2 秒内读得到，还原不抢前台。还原过的窗口不激活一次，逐字打不进去。
- Claude 最小化时多出一个很小的窗口，主窗口要挑面积最大的。
- Electron app 读树前要先设 `AXManualAccessibility` = true，等 0.3 秒。
- 设值：Claude、Grok Bot 生效（读回要等 1–2 秒）；Antigravity 返回成功但没生效。
- Antigravity 逐字：换行和表情、生僻字（BMP 以外）会丢。
- 切回原来的前台用 `NSRunningApplication.activate`；`open -b` 会给它发「重新打开」事件（访达会多开窗口），只在 `activate` 没生效时兜底。

**三个 app 的控件树**（造假树照这个搭，内容自己编，不抄真实对话）：

| | Claude（`com.anthropic.claudefordesktop`，19.9903.1） | Antigravity（`com.google.antigravity`，2.40.0） | Grok Bot（`com.anysphere.sand`，1.11.1） |
| --- | --- | --- | --- |
| 对话名 | 名为 `Claude` 的 AXHeading 之后紧挨着的那个兄弟 AXHeading | 窗口的 `AXTitle`（会被截断，如 `rapp-probe - sotvault - A...`） | 窗口里第一个 AXHeading（bot 名，如 `test`） |
| 还没开始的新对话 | 对话名是 `New session` 或 `New chat` | — | — |
| 输入框 | AXTextArea `Write your prompt to Claude`，空时值是 `"\n"` | AXTextArea `Message input`，空时 `""` | AXTextArea `Prompt`，空时 `"\n"` |
| 发送按钮 | AXButton `Send message`，框里有字才出现 | 同左 | 同左 |
| 一轮 | AXGroup，名字 `Message N of M`。里面有 AXHeading `You said: …`（我）或 `Claude responded: …`（它），标题下有一个重复标题的 AXStaticText；正文是若干 AXGroup；AXButton（工具摘要、`Show message actions`）；AXToolbar `Message actions`（Copy、Retry、时间） | 同一父节点下的平铺兄弟：AXHeading `You said` → 我的正文（在 AXGroup 里）→ AXStaticText 时间（`just now`）→ AXButton `Copy`、`Undo to this point` → AXHeading `Agent said` → 回复正文（若干 AXGroup）→ AXGroup `Response actions`。思考是 AXButton `Worked for 27s` | AXGroup，名字 `You 6:39:01 PM` 或 `<bot> 6:38:50 PM`；里面有一个同样开头的 AXGroup，它的第 0 个子节点是发言人名字（AXStaticText），后面是正文段落 |
| 干活中 | AXButton `Stop response`；弹授权时有 AXButton `Allow for this session` | 我那句后面插 AXHeading `Agent working`（下挂 AXStaticText `Agent working`）和 AXStaticText `Working`；底部 AXButton `Cancel (⌃C)` | 没有任何标志 |
| 回复里的噪声 | 思考摘要：一个只含 AXButton X 的组，紧跟着一个文字恰好是 X 的兄弟组；代码块：AXGroup `python code` 里有按钮 `Open in Claude Code`、`Copy to clipboard`，一个语言名 AXStaticText，然后是代码行 | 时间、按钮 | 发言人名字 |

## Global Constraints

- 只做规格 0.1「提供」的部分。不写贴文件、复制按钮、文字识别、坐标点击、`--new`、切换对话、认确认框的代码。只用公开接口；不启动没在运行的 app。
- 任何一步核对不过就停，结果里带是哪一步。不换没测过的办法。核对结果只用 5 个词：已核实、无法核实、疑似没生效、部分生效、被拒绝。
- 不碰人写的字：只清自己写进去的字；框里的内容不全是自己写的，就不清，如实报告。
- 「有人在用」按 60 秒算。还原、激活这类会动窗口的事，动手前那一刻再查一次。
- 按发送每次 `send` 最多一次，失败不重发。
- 给人看的原因用中文大白话。回复正文和要发的话不写进任何日志。
- 退出码：0 成功；1 app 没在运行或没有主窗口；2 用法不对或这句话不能发；3 其他（没有辅助功能权限、锁屏、缺数据文件）；10 有人在用；11 app 在忙；12 没有这个 app 的配方；13 某一步核对不过；14 对话对不上；15 对话被切走或多了别人的话；16 超时，还没说完。
- 这台 Mac 是共用的：编译和测试用 `nice -n 19`，不并行压。不改版本号、不打 tag、不 push。改了被 `rust/host-core/PORTING.md` 记着的 Swift 文件，同一个提交里更新它（`cd rust && cargo test -p rapp-host-core --test porting` 要过）。
- 在 `.worktrees/app-redo`（分支 `feat/app-redo`）里做。

## 对规格的改动（Task 1 写进规格 §6.3 开头）

第一期三个 app 走同一套固定步骤，只差参数：步骤写在代码里，数据文件只写参数。步骤表、按区域找目标、导入包的批准，留到第三期「学会了存下来」时再做。

## Review Focus

1. 人在 app 里刚打了半句、或刚把对话切走：一个字都不写，半句话原样留着。→ Task 3。
2. 我那句之后，人又在同一个对话里发了一句：报「多了别人的话」，不把答给那一句的回复交出去。→ Task 2、4。
3. 回复里自己写着和界面按钮一样的字（Copy、Stop response、Agent working）：正文原样保留，也不当成在忙。→ Task 1、2。
4. 为发话还原的窗口，不论成功失败，只要此刻没人用就最小化回去；人在用就不动。→ Task 4。
5. Grok Bot 没有忙标志，回复整段一起到、中间可能停 20 秒：`read` 不能交出半截。→ Task 2、4。

---

### Task 1: 控件树、读正文、app 参数

**Files:**
- Create: `Sources/RappCore/AppActions/UITree.swift`、`Sources/RappCore/AppActions/AppProfile.swift`、`gui/assets/app_actions.json`
- Modify: 规格 §6.3（上面那段话）、`rust/host-core/PORTING.md`（新文件登记为 macOS only for now，带摘要）
- Test: `Tests/RappCoreTests/AppTreeTests.swift`、`Tests/RappCoreTests/AppProfileTests.swift`

**Interfaces (Produces):**

```swift
public struct UINode: Equatable {
    public var role: String; public var name: String; public var value: String; public var children: [UINode]
    public init(_ role: String, name: String = "", value: String = "", _ children: [UINode] = [])
}
public struct NodeSpec: Equatable { public var role: String; public var text: String; public var prefix: Bool }
public func findAll(_ spec: NodeSpec, in root: UINode) -> [[Int]]     // 文档顺序；name 或 value 匹配，role 必须一致
public func node(at path: [Int], in root: UINode) -> UINode?
public func readText(_ nodes: [UINode]) -> String
public func sameMessage(_ written: String, _ wanted: String) -> Bool    // 按行比；\r\n 当 \n；只丢全是空白的行；其余一字不差
public func titleMatches(_ title: String, chat: String, rule: TitleRule) -> Bool   // 整名比，见 Task 4「回话约定」；chat 去空白后为空 → false

public enum WriteMethod: String { case setValue, type }
public enum TitleRule: Equatable { case window, firstHeading, headingAfter(String) }
public enum TurnStyle: String { case messageGroups, headingSpans, stampedGroups }
public struct AppProfile: Equatable {
    public var id, name, bundleId, tested: String
    public var input, send: NodeSpec
    public var write: WriteMethod; public var title: TitleRule; public var turns: TurnStyle
    public var multiline, bmpOnly, activateAfterRestore, confirmEach: Bool
    public var busy: [NodeSpec]; public var newChatTitles: [String]
    public static func decodeAll(_ data: Data) throws -> [AppProfile]   // {"version":1,"apps":[…]}
    public func matches(_ query: String) -> Bool
    public func refusal(for text: String) -> String?                     // nil = 能发
    public func conversationTitle(in window: UINode) -> String?
    public func isBusy(_ window: UINode) -> Bool
    public func isNewChat(_ title: String) -> Bool
}
```

规则：
- `readText`：整棵跳过 `AXButton AXPopUpButton AXMenuButton AXCheckBox AXRadioButton AXToolbar AXImage AXTextArea AXTextField`。行内角色 `AXStaticText AXListMarker AXLink`：静态文字和列表记号取 `value`，空则取 `name`；链接取子节点的文字，没有就取 `name`。相邻的行内节点直接相连成一行；遇到非行内的子节点就断行；每个非行内节点各成块。行内的字原样保留（不去首尾空格，代码缩进要在）；全是空白的行丢掉。AXHeading 不跳过，它的字单独成一行。
- `matches`：比较前都转小写、去掉空格和连字符；等于 `id`、等于 `name`、或等于 `name` 的第一个词。
- `refusal`：去空白后为空 → 拒绝；`!multiline` 且含 `\n` 或 `\r` → 「这个应用只能发单行，去掉换行再发」；`bmpOnly` 且有码点 > 0xFFFF → 「这个应用打不进表情和生僻字，会丢字，去掉再发」。
- `isBusy`：任一 `busy` 在整个窗口里找到（角色必须一致）。
- 解码：缺字段、类型不对、未知枚举值、`version` 不是 1 都抛错；`newChatTitles` 缺省为空，`confirmEach` 缺省 false，`prefix` 缺省 false（写了但类型不对要抛错）。`title` 写成 `{"window":true}`、`{"firstHeading":true}`、`{"headingAfter":"Claude"}`。

数据文件的值：

| | claude-desktop | antigravity-app | grok-bot |
| --- | --- | --- | --- |
| name | Claude | Antigravity | Grok Bot |
| tested | 19.9903.1 | 2.40.0 | 1.11.1 |
| input | AXTextArea `Write your prompt to Claude` | AXTextArea `Message input` | AXTextArea `Prompt` |
| send | AXButton `Send message` | 同左 | 同左 |
| write / title / turns | setValue / headingAfter `Claude` / messageGroups | type / window / headingSpans | setValue / firstHeading / stampedGroups |
| multiline, bmpOnly | true, false | false, true | true, false |
| busy | AXButton `Stop response`；AXButton `Allow for this session` | AXButton 前缀 `Cancel (`；AXHeading `Agent working` | 无 |
| activateAfterRestore | false | true | false |
| newChatTitles | `New session`、`New chat` | — | — |
| confirmEach | false | false | true |
| box（怎么读输入框） | value | children（它的值会停在旧字上，真机 2026-12-13） | value |

- [ ] **Step 1: 写失败的测试**（每条一个测试）：行内连成一行、块之间断行；跳过按钮和工具栏但正文里同样的字（「点 Copy 或 Stop response」）保留；代码缩进保留；带子节点的链接取子节点的字、没有字取名字；标题单独成行；`findAll` 只认指定角色、前缀匹配；`node(at:)` 越界返回 nil；`sameMessage` 忽略空行、`\r\n`，但缩进丢了、表情丢了、少一个字都不算；`titleMatches` 大小写、空 chat；读内置数据文件得到上表的每一个值（路径写法照 `RulePackTests.testShippedAssetPacksAreAllUsable`）；坏数据（版本 2、缺 input、`write` 写错、`prefix` 是字符串）抛错；`matches`：`claude`、`Grok Bot`、`grokbot`、`grok`、`antigravity-app` 各中一个，`gpt`、`bot`、``、` - ` 一个都不中；`refusal`：Antigravity 拒多行、表情、生僻字，放行单行带引号；Claude 放行多行带表情；全空白都拒；三种对话名规则（`headingAfter` 要求紧挨着的兄弟，隔一个不算）；`isBusy`：按钮名字作为正文静态文字出现时不算忙；`isNewChat` 不分大小写。
- [ ] **Step 2:** `nice -n 19 swift test --filter 'AppTreeTests|AppProfileTests'` → 编译失败。
- [ ] **Step 3:** 实现；写规格 §6.3 那段话；登记 PORTING.md。
- [ ] **Step 4:** 同一命令全过；`cd rust && nice -n 19 cargo test -p rapp-host-core --test porting` 过。
- [ ] **Step 5:** 提交 `feat(app): 控件树、读正文和三个 app 的参数`。

### Task 2: 切出对话轮次、判断说完

**Files:** Create `Sources/RappCore/AppActions/Turns.swift`、`Sources/RappCore/AppActions/ReplyWatch.swift`、`Tests/RappCoreTests/AppFixtures.swift`；Test `Tests/RappCoreTests/AppTurnsTests.swift`、`AppReplyWatchTests.swift`；PORTING.md 登记。

**Interfaces (Produces):**

```swift
public struct Turn: Equatable { public var mine: Bool; public var text: String }
public func turns(_ window: UINode, profile: AppProfile) -> [Turn]
public enum ReplyLookup: Equatable { case messageMissing, foreign, noReply, reply(String) }
public func replyAfter(_ sent: String, in turns: [Turn]) -> ReplyLookup
public enum WatchState: Equatable { case running, done(String), received(String), otherChat(String), foreign }
public struct ReplyWatch {
    public init(profile: AppProfile, sent: String, chat: String)
    public mutating func observe(_ window: UINode, at time: TimeInterval) -> WatchState
}
```
测试用的假窗口（`AppFixtures.swift`）：`claudeWindow(title:turns:busy:input:)`、`antiWindow(title:turns:working:input:)`、`grokWindow(bot:turns:input:)`，`turns: [(mine: Bool, paragraphs: [String])]`，按上面的表搭，带齐噪声；有输入框（值为 `input`，按各 app 的空值写法）和发送按钮（`input` 去空白后非空才有）。后面的任务都用它。

`turns` 规则：
- messageGroups：名字匹配 `^Message \d+ of \d+$` 的 AXGroup。里面有名字以 `You said:` 开头的 AXHeading 的算我的，以 `Claude responded:` 开头的算它的，都没有的跳过。正文 = 去掉这两种发言人标题（按 name 或 value 认）和「思考摘要回声」后整轮的 `readText`。回声：同一父节点下，第 i 个子节点里只有一个 AXButton（名字 X，别的地方没有字），第 i+1 个兄弟的 `readText` 恰好等于 X，就去掉第 i+1 个；不挨着的不去。
- headingSpans：找到 `You said` / `Agent said` 这两种 AXHeading，取它后面的兄弟，直到下一个名为 `You said`、`Agent said` 或 `Agent working` 的 AXHeading，或名为 `Response actions` 的组。段里只取 AXGroup 兄弟（排除 `Response actions`）的 `readText`；直接挂着的静态文字（时间、`Working`）和按钮不要。
- stampedGroups：bot 名 = `conversationTitle`，读不到就返回空。名字匹配 `^(You|<bot 名，正则转义>) \d{1,2}:\d{2}(:\d{2})?(\s[AP]M)?$` 的 AXGroup 是一轮（嵌套的同名组只算外层那个）；`You` 开头的是我的。正文 = 里面那个同样开头的 AXGroup 去掉第 0 个子节点后的 `readText`。
- 空正文的轮次照样返回（`replyAfter` 再处理）。

`replyAfter`：「对得上」= 两边去掉全部空白后前 100 个字相等且非空。从后往前找最后一个对得上的我的轮次：没有 → `messageMissing`；它后面还有我的轮次 → `foreign`；后面它的轮次里非空的用空行连起来，没有 → `noReply`。

`ReplyWatch.observe`：先看对话名，读得到又对不上 → `otherChat(当前名)` 并清零计数；读不到 → `running` 并清零。然后 `replyAfter`：`foreign` → `foreign`；`messageMissing`/`noReply` → `running` 并清零。有回复时：
- `busy` 非空的 app：`isBusy` → `running` 并清零；否则和上次计数时正文相同且距上次计数 ≥ 1.5 秒 → 计数 +1（距上次不到 1.5 秒的这次读不计也不清零）；正文变了 → 从 1 重新计；计到 3 → `done`。
- `busy` 为空的 app：正文变了就记下变化时刻；距最后一次变化 ≥ 10 秒 → `received`。永远不报 `done`。

- [ ] **Step 1: 测试**（每条一个）：Claude 两轮，摘要按钮、工具栏、发言人标题都不进正文，小标题、列表、代码缩进都在；摘要回声去掉，不挨着的同名段落留着；Antigravity 两轮，时间和 `Worked for 27s` 不进正文；Antigravity 干活中我那句的正文正好是我发的字（`Agent working`、`Working` 不进去）；Grok 正文不含发言人名，bot 名里有正则字符也能认；12 小时制和 24 小时制时间都认；`replyAfter` 四种结果各一条，外加「它回了两条，用空行连起来」「长消息被 app 截断显示，前 100 字对得上就算」「上一轮的旧回复不算（我这句还没回 → noReply）」；`ReplyWatch`：t=0、1.5、3.0 → running、running、done；t=0、0.1、0.2 不计；正文中途变了重计；有 `Cancel (⌃C)` 时正文停 30 秒也一直 running；只有 `Agent working` 标题时 running；Claude 只有 `Allow for this session` 时 running；回复正文里写着 `Stop response` 不算忙；Grok t=9.9 running、t=10 received；切到别的对话（那边恰好也有同一句和回复）→ otherChat；多了别人的话 → foreign。
- [ ] **Step 2–5:** 跑失败（`--filter 'AppTurnsTests|AppReplyWatchTests'`）→ 实现 → 全过、porting 过 → 提交 `feat(app): 切出对话轮次，判断回复说完没有`。

### Task 3: 发话事务

**Files:** Create `Sources/RappCore/AppActions/SendTransaction.swift`；Test `Tests/RappCoreTests/AppSendTests.swift`（假执行器 `FakeDriver` 放进 `AppFixtures.swift`，下一任务复用）；PORTING.md 登记。

**Interfaces (Produces):**

```swift
public protocol AppDriver: AnyObject {
    func snapshot() -> UINode?            // 面积最大的窗口；最小化时也照读（可能不全）；没有窗口 nil
    var isMinimized: Bool { get }
    var isFrontmost: Bool { get }          // 目标 app 在最前面
    func humanIdleSeconds() -> Double      // 整台设备多久没人操作
    func restore()
    func minimize()
    func activateAndReturn()               // 激活目标，再切回原来的前台
    func setValue(_ text: String, at path: [Int]) -> Bool
    func focus(_ path: [Int]) -> Bool      // 设焦点并读回确认；false 时什么都不投
    func type(_ text: String)              // 投给当前焦点；换行投 Shift+回车
    func backspace(_ count: Int)
    func press(_ path: [Int]) -> Bool
    func pause(_ seconds: Double)
}
public enum CheckResult: String { case verified = "已核实", unverifiable = "无法核实", noEffect = "疑似没生效", partial = "部分生效", rejected = "被拒绝" }
public enum SendStep: String { case text, window, input, chat, write, send }
public enum SendOutcome: Equatable {
    case sent(title: String)
    case humanBusy(String)                 // 中文原因：有人在用 / 框里有没发出去的字
    case appBusy
    case failed(SendStep, CheckResult, String)
}
public let humanWindowSeconds: Double = 60
public func humanUsingApp(_ d: AppDriver) -> Bool   // isFrontmost && humanIdleSeconds() < 60
public func performSend(_ text: String, chat: String, profile: AppProfile, driver: AppDriver) -> SendOutcome
```

`performSend` 的顺序（每次动作后都重新 `snapshot()`，不沿用旧路径）：
1. `refusal` → `failed(.text, .rejected, 原因)`。
2. `snapshot()` 为 nil → `failed(.window, .rejected, …)`。`humanUsingApp` → `humanBusy`。
3. 最小化了：`humanIdleSeconds() < 60` → `humanBusy`；否则 `restore()`。然后最多 5 次、每次 `pause(1)` 等输入框出现。
4. 输入框（`profile.input`）恰好 1 个，否则 `failed(.input, .rejected, …)`。
5. 对话名：读不到、`isNewChat`、`titleMatches` 不成立 → `failed(.chat, .rejected, 带当前对话名的原因)`。新对话的原因写「这是还没开始的新对话，发出第一句后名字会变。先在里面发一句，再用改后的名字」。
6. `isBusy` → `appBusy`。
7. 框里去空白后非空 → `humanBusy("输入框里有没发出去的字")`。
8. 写入：`setValue` 类直接设值；`type` 类先 `focus`，失败就当写入没生效。`type` 类要是刚还原过（且 `activateAfterRestore`），写入前先查 `humanIdleSeconds() >= 60` 再 `activateAndReturn()`，否则 `humanBusy`。
9. 读回：最多 5 次，每次 `pause(0.7)`。要 `sameMessage(框里, 要发的)` 成立且发送按钮恰好 1 个。
   - 字对、没有按钮 → 清掉自己的字，`failed(.send, …, "找不到发送按钮")`，不重写。
   - 字不对：`type` 类且 `humanIdleSeconds() >= 60` → 清掉、`activateAndReturn()`、`focus`、再写一次、再读回；还不对 → 清掉，`failed(.write, …)`。
10. 按发送前再核对一次：对话名还对、没人在用这个 app、框里还是这段字、发送按钮恰好 1 个。任一不成立 → 清掉，失败（对话名变了用 `.chat`，其余用 `.write`）。
11. `press` 一次。最多 20 次、每次 `pause(0.5)`：要框变空（去空白后）**且** `turns` 和按发送前不一样、最后一个我的轮次和要发的对得上（同 `replyAfter` 的标准）。成立 → `sent(title)`。不成立：框没空 → `failed(.send, .noEffect, …)`，框空了但看不到消息 → `failed(.send, .unverifiable, …)`。**不重发。**

「清掉自己的字」只有一个函数：此刻有人在用这个 app → 不动；框里的字（去掉末尾换行）是要发的这段字的前缀（含相等）→ `setValue` 类设空值，`type` 类先 `focus` 再 `backspace(框里字的码点数)`；否则不动（不是自己的字）。之后读回，得到「框空了 / 还有字 / 读不到」三种。失败结果的核对词按它定：空了 → 写入步用 `.noEffect`、其余用 `.rejected`；还有字 → `.partial`，原因里写「输入框里还留着字」；读不到 → `.unverifiable`。

- [ ] **Step 1: FakeDriver**：拿 Task 2 的假窗口当状态，记录每次调用；能设定：设值无效、逐字丢表情、焦点放不进去、发送后不出现消息、发送后框不空、删除键无效、某次 `snapshot` 时换了对话或冒出人的字、`humanIdleSeconds`/`isFrontmost` 的值序列。
- [ ] **Step 2: 测试**（每条一个，断言调用顺序）：Claude、Grok 正常发（setValue 和 press 各一次）；Antigravity 正常发（focus、type、press）；Antigravity 发多行或表情 → 调用列表为空；对话名不对、新对话 → 什么都没写；app 在忙 → 什么都没写；框里有半句话 → 半句话原样、什么都没写；人在用这个 app → 什么都没写；最小化且人刚动过 → 没有 restore；最小化且没人 → restore，Antigravity 接着 activateAndReturn 再 type；激活前人回来了 → humanBusy、不激活；输入框改名 → failed(.input)；焦点放不进去 → 没有任何 type；读回丢字 → 清掉、不按发送；Antigravity 重写一次成功；删除键无效 → partial 且原因说框里还有字；框里混进了别人的字 → 不清、partial；没有发送按钮 → failed(.send) 且不重写；按发送前对话被切走 → 清掉、failed(.chat)；按发送后看不到消息 → unverifiable 且 press 只调一次；和上一句一模一样的话，也要看到新的一轮才算发出。
- [ ] **Step 3–5:** 跑失败（`--filter AppSendTests`）→ 实现 → 全过、porting 过 → 提交 `feat(app): 发话事务`。

### Task 4: 一次请求的处理

**Files:** Create `Sources/RappCore/AppActions/AppRequest.swift`；Test `Tests/RappCoreTests/AppRequestTests.swift`；PORTING.md 登记。

**Interfaces (Produces):**

```swift
public struct AppRequest: Codable, Equatable {
    public var verb: String                 // ls | send | wait | read
    public var app: String?; public var text: String?; public var chat: String?
    public var seconds: Double?             // wait 默认 20、上限 600；read 默认 15、上限 60
    public var minimizeAfter: Bool?         // read：不论结果都把窗口最小化回去（此刻有人在用就不动）
}
public struct AppRunning: Equatable { public var version: String }
public protocol AppHost: AnyObject {
    var axTrusted: Bool { get }
    var screenLocked: Bool { get }
    func running(_ profile: AppProfile) -> AppRunning?   // nil = 没在运行
    func driver(_ profile: AppProfile) -> AppDriver?
    func now() -> TimeInterval                            // 单调时钟
    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T   // 同一个 app 的动作排队
}
public struct AppReply { public var fields: [String: Any]; public var exit: Int32; public var line: String }
public func handleAppRequest(_ request: AppRequest, profiles: [AppProfile], host: AppHost) -> AppReply
```

回话一律有 `ok`；失败有 `error` 和中文 `detail`；`line` = `jsonLine(fields)`（`WorkerCLI.swift` 里现成的）。`error` 与退出码：`not_running` 1、`no_window` 1、`usage` 2、`refused` 2、`permission` 3、`locked` 3、`human` 10、`busy` 11、`no_app` 12、`step` 13（带 `step`、`result`）、`chat` 14、`switched` 15、`foreign` 15、`timeout` 16。

| verb | 要的字段 | 做什么 | 成功时带 |
| --- | --- | --- | --- |
| ls | — | 每个配方一条 `{id,name,running,version,tested,chat,minimized,busy,confirmEach}`，不还原、不加锁；没在运行的只有前四项和 `tested`、`confirmEach` | `apps`、`trusted`（辅助功能） |
| send | app、text、chat | 在 `exclusive` 里 `performSend`；调用前记下是否最小化；失败且是它还原的、此刻没人在用 → `minimize()` | `id`、`title`、`wasMinimized`、`version`、`tested` |
| wait | app、text、chat | 需要时还原（见下，只有还原这一下在 `exclusive` 里）；`ReplyWatch` 每 1.5 秒看一次，直到 `done`/`received` 或到时 | `state`（不带正文） |
| read | app、text、chat | 整段在 `exclusive` 里；需要时还原；`ReplyWatch` 每 1.5 秒看一次直到 `done`/`received` 或到时；不论结果，若 `minimizeAfter` 或本次还原过、且此刻没人在用 → `minimize()` | `reply` |

- 除 `ls` 外的公共前置，按这个顺序：`verb` 不认识、缺字段、text 或 chat 全空白 → 2；找不到配方 → 12；没有辅助功能权限 → 3；锁屏 → 3；没在运行 → 1；`driver` 或窗口没有 → 1。
- 还原（wait、read）：最小化时 `humanIdleSeconds() < 60` → 10；否则 `restore()`，`activateAfterRestore` 的接着 `activateAndReturn()`（动手前再查一次空闲），再最多 5 次、每次 1 秒等对话名读得到。凡是还原过的，回话里（成功失败都）带 `restored: true`。
- 看的过程中：`otherChat` → 15 `switched`；`foreign` → 15；窗口连续 5 次读不到 → 1；到时 → 16，带 `answering`，原因分三种：「还在答」（最后一次完整读取看到我这句且后面有回复或忙标志，`answering: true`）、「看到了这次发的话，还没看到回复」、「没看到这次发的话」（后两种 `answering: false`）。
- `send` 的映射：`humanBusy` → 10；`appBusy` → 11；`.text` → 2 `refused`；`.window` → 1；`.chat` → 14；其余 → 13。

- [ ] **Step 1: 测试**（每条一个）：ls 不动任何窗口、版本照报、没权限时 `trusted:false`；未知 app → 12；verb 写错、缺字段、空白 text → 2；没权限、锁屏 → 3；没在运行 → 1；send 成功带对话名和 `wasMinimized`；send 失败时把自己还原的窗口最小化回去，人在用时不动，本来就没最小化的不动；send 的每种结果对上退出码；wait 等到 done（假时钟由 `pause` 推进）；wait 到时 16 且原因分三种、带 `answering`；Grok 的 read 在回复 10 秒不变前不交正文；read 在忙时超时 16、不带正文；read 按 `minimizeAfter` 最小化（成功、超时、切走、多了别人的话都收，人在用时不动）；最小化且人刚动过 → 10、没有 restore；还原过的失败回话带 `restored`；send、read 整段在锁里，wait 只有还原在锁里（假 host 记录每次 `pause` 时是否在锁里）。
- [ ] **Step 2–5:** 跑失败（`--filter AppRequestTests`）→ 实现 → `--filter 'App.*Tests'` 全过、porting 过 → 提交 `feat(app): 一次请求的处理和退出码`。

#### 回话约定（服务按这个读，2026-12-13 定）

每个请求只回一行 JSON（标准输出），退出码见下表。所有回话都有 `ok`；失败的有 `error` 和中文 `detail`（`detail` 里不写要发的话和回复正文，只给人看，程序不要解析它）。

| `error` | 退出码 | 什么时候 |
| --- | --- | --- |
| （成功） | 0 | |
| `not_running` | 1 | app 没在运行 |
| `no_window` | 1 | 没有窗口；发话途中窗口没了；等的时候连着 5 次读不到 |
| `usage` | 2 | verb 不认识、缺字段、text 或 chat 全空白、秒数不对、标准输入解不出 |
| `refused` | 2 | 这句话这个 app 发不了（空、多行、表情和生僻字） |
| `permission` | 3 | 没有辅助功能权限 |
| `locked` | 3 | 锁屏 |
| `lock` | 3 | 等了 90 秒，另一个请求还占着这个 app |
| `no_actions` | 3 | 数据文件缺了或坏了（`runApp` 自己回） |
| `human` | 10 | 有人在用；框里有没发出去的字 |
| `busy` | 11 | app 正在回答 |
| `no_app` | 12 | 没有这个 app 的配方 |
| `step` | 13 | 某一步核对不过 |
| `chat` | 14 | 对话对不上（含还没开始的新对话） |
| `switched` | 15 | 等的时候对话被切走 |
| `foreign` | 15 | 我这句后面又多了一句别人的话 |
| `timeout` | 16 | 到时还没说完 |

字段：

- **退出码 3** 都带 `retryable`：`lock`、`locked` 为 true（过一会儿可能就好），`permission`、`no_actions` 为 false。
- **send / wait / read 过了公共前置以后**（找到配方、有权限、没锁屏、在运行、有窗口），成功失败都带 `restored`：这次请求有没有把最小化的窗口还原。
- **`human`** 都带 `leftOurText`：true = 我们写进去的字还留在框里（按发送前有人进了 app；打字途中有人动了电脑），其余 false。
- **发话某一步停下的**（`refused`、发话途中的 `no_window`、`chat`、`step`）带 `step`（`text` `window` `input` `chat` `write` `send`）、`result`（中文核对词）、`check`（同一个词的英文：`verified` `unverifiable` `noEffect` `partial` `rejected`）、`pressed`。**`pressed: true` = 已经按过发送、结果不明，绝不能重发**；只有 `step: "send"` 才可能为 true。
- **`timeout`** 带 `answering`：true = 看到了我这句，而且后面有回复或忙标志（它还在答）；false = 没看到我这句，或看到了但还没有回复也没有忙标志。
- **成功**：
  - `ls`：`apps`（每个配方一条：`id` `name` `running` `version` `tested` `confirmEach`；在运行的再加 `chat`（可比形式的对话名）`minimized` `busy`，读不到或没权限时为 null；控件树没读全时 `busy` 为 null）、`trusted`。`version` 读不到或没在运行时为 null，不会是空字符串。
  - `send`：`id` `title`（当时的对话名，按下面「对话名」的可比形式给，原样传回 wait、read 就能对上）`wasMinimized` `version`（读不到为 null）`tested` `confirmEach` `restored`。成功后窗口不最小化（接下来要 wait、read）。
  - `wait`：`state`（`done` 或 `received`）、`restored`；不带正文。
  - `read`：`state`、`reply`、`restored`。

其他约定：
- 对话名按整名比：都去掉首尾空白、不分大小写；窗口标题（Antigravity）只取第一个 ` - ` 前面那段（没有就取整个标题，结尾的 `...`/`…` 留着），这就是回话里给的「可比形式」；显示的名字以 `...` 或 `…` 结尾（被截断）时，`chat` 以前面那段开头就算对上。窗口标题规则下，`chat` 写成完整窗口标题也算对上（兼容旧调用）。对不上时的原因里显示可比形式的名字。
- 控件树太大（超过 30000 个节点或 80 层）没读全的那次读取不作数：`wait`/`read` 当作还没好接着看，`send` 在当前这一步停下，核对词「无法核实」。
- `read`：本次还原过的窗口、或请求里 `minimizeAfter: true` 的，无论结果如何都最小化回去，除非此刻有人在用（60 秒内动过）。`wait` 只把自己还原的窗口放回去。
- 逐字写入（Antigravity）每次打 16 个字，每段之前查一次：打字开始后有人动过电脑 → `human`、`leftOurText: true`，字留着不清；输入框没了焦点 → 清掉自己的字，`step: "write"`。
- 同一个 app 的请求排队，最多等 90 秒。

### Task 5: 真实执行器和 `rapp-host app`

**Files:** Create `Sources/rapp-host/AppAX.swift`（读树、路径到元素的表）、`Sources/rapp-host/AppMac.swift`（`MacAppDriver`、`MacAppHost`、`runApp(actions:)`）；Modify `Sources/RappCore/WorkerCLI.swift`（`HostCommand.app(actions: String?)`，`rapp-host app [--actions 路径]`，多余参数报错）、`Sources/rapp-host/main.swift`（用法行和分发）、`scripts/package-macos.sh`（把 `gui/assets/app_actions.json` 拷进 `$APP/Contents/Resources/`，在签名之前）、`Tests/RappCoreTests/WorkerCLITests.swift`、host-core 的 CLI 对照样本（`Tests/RappCoreTests/HostCoreFixtures/CLIFixtures.swift` 如需）、PORTING.md。

行为（值照抄）：
- `runApp`：读标准输入到结束，解出 `AppRequest`（解不出 → 打一行 `usage` 回话，退出 2）。数据文件：`--actions`，否则可执行文件旁的 `../Resources/app_actions.json`；读不到或解不出 → `{"ok":false,"error":"no_actions",…}` 退出 3。打印 `reply.line`，以 `reply.exit` 退出。
- 找 app：先跑 0.4 秒 run loop，再 `NSRunningApplication.runningApplications(withBundleIdentifier:)`，取没结束的第一个。一次请求里只刷新一次。版本取 `CFBundleShortVersionString`。
- 读树：`AXUIElementCreateApplication`；第一次读前设 `AXManualAccessibility` = true 并等 0.3 秒；消息超时 1 秒；窗口 = `AXWindows` 加 `AXMainWindow` 里面积最大的；深度上限 80、节点上限 30000；`value` 只取字符串或数字。同时建「路径 → AXUIElement」的表，路径下标和 `children` 的下标一致；动手时用最近一次 `snapshot()` 的表，路径不在表里就返回 false。
- `humanIdleSeconds`：`CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)`。`isFrontmost`：`NSWorkspace.shared.frontmostApplication` 的 bundle id 等于目标。
- `setValue`：设 `kAXValueAttribute`。`focus`：设 `kAXFocusedAttribute` = true，再读回该元素的 `AXFocused` 或 app 的 `AXFocusedUIElement` 是否就是它，最多试 3 次、间隔 0.2 秒。`type`：每个字一对 `CGEvent`（`keyboardSetUnicodeString`）用 `postToPid` 投，事件间隔 8 毫秒；换行投键码 36 加 Shift。`backspace`：键码 51，间隔 8 毫秒。`press`：`kAXPressAction`。
- `restore`/`minimize`：在面积最大的窗口上设 `kAXMinimizedAttribute`。`activateAndReturn`：记下当前最前的 app；目标用 `/usr/bin/open -b <bundle id>`；0.6 秒；原来的用 `activate()`；0.4 秒 run loop 后不在最前才用 `open -b` 兜底；原来的已经退出就不管。
- `axTrusted` = `AXIsProcessTrusted()`；`screenLocked` = `CGSessionCopyCurrentDictionary()` 里 `CGSSessionScreenIsLocked` 为真。
- `exclusive`：`FileLock.exclusive(at: <DataPaths.root>/local/app-<id>.lock)`；拿不到锁 → 回 3。
- 只有这一个文件写盘（锁文件）。不打印任何文字到标准错误。

- [ ] **Step 1:** `WorkerCLITests` 加 `app`、`app --actions /x`、`app extra`（报错）三条 → 失败 → 实现 → 过。
- [ ] **Step 2:** `nice -n 19 swift build -c release --product rapp-host` 无错误、无新警告；`--filter 'App.*Tests|WorkerCLITests'`、porting 全过。
- [ ] **Step 3: 只读冒烟**：`echo '{"verb":"ls"}' | .build/release/rapp-host app --actions gui/assets/app_actions.json` → 退出 0，三条记录。**除此之外不碰任何 app。**
- [ ] **Step 4:** 提交 `feat(app): rapp-host app：读控件树、发话、等、读`。

### Task 6: 真机验收（主会话自己做）

只写进试验专用的对话：Claude 的「ACC-1 回复测试」（不在就新开一条，先发一句让它改名）、Antigravity 的 `rapp-probe`、Grok Bot 的 `test`。app 停在东家自己的对话上时，切到试验对话，做完切回原来那条。有人在用就等，不绕过。

- [ ] 三个 app 各连发 10 次（后 5 次先最小化）：`send` → `wait` → `read`，每次取回的是本次的回复。
- [ ] 各 4 次长回复（小标题、列表、缩进代码、链接文字、结尾标记）：`read` 正文一项不缺；10 秒后再读一字不差。
- [ ] `--chat` 填错 → 14，框没变；新对话 → 14。
- [ ] 框里有半句话 → 10，半句话还在（测完清掉）。
- [ ] Antigravity 带换行、带表情 → 2。
- [ ] Claude 在答时再发 → 11；在答时 `read` → 16、不给正文。
- [ ] 访达在前、给最小化的 Antigravity 发话：发完访达还在最前，没有多开窗口。
- [ ] 结果写进 `docs/superpowers/specs/2026-12-12-rapp-app-commands-a-acceptance.md`：次数、耗时、失败的原样输出、过程中修掉的问题、已知限制。任何一项不过：查原因、补单测、修、该项重做。某个 app 某项修不好：从配方里拿掉，文档里写明。
