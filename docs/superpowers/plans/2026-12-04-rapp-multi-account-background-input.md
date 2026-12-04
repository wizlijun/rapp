# 多账户二期：后台可操作 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** macOS 上账户在后台时远程也能操作自己的会话；修两处会影响屏幕前那个人的 bug；本机页在多账户同时登录时给一行安全提醒。

**Architecture:** 被控端去掉一期的“不在屏幕上就挡”闸门，按会话入口照发；解锁打字逐键要求“在屏幕上且锁着”；电源保持按在不在屏幕上分成两档。控制端只加本机页一行字。

**Tech Stack:** Swift（RappCore / rapp-host，XCTest）、Flutter（gui）。

**Spec:** `docs/superpowers/specs/2026-12-04-rapp-multi-account-background-input-design.md`

## Global Constraints

- 只改 macOS 的行为；Windows、Linux、协议（v16）不变。控制端认 `"other user"` 的代码保留。
- 不改版本号，不打 tag、不推送、不发版、不改 `website/releases.json`。
- 只按路径 `git add <path>`；主目录里不用 `add -A/-u/.`、`stash`、`checkout`、`restore`、`reset`。不跑 `cargo fmt --all`。
- 提示文案原文：「这台 Mac 上有多个账户同时登录：切到后台的账户，知道 rApp 设备密码就能从远处操作，不需要它的登录密码。请给每个账户设不同的设备密码。」
- 门禁：`./scripts/check.sh` 末行 `EXIT=0`；`cd gui && flutter analyze && flutter test`。
- 提交结尾：`Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。合并：分支里 `git merge main`，main 上 `git merge --no-ff`，信息 `merge: <中文说明>（feat/multi-account-background-input）`。

## Review Focus

1. 账户在后台时点击被“最上面是谁”检查当成被遮住丢掉 → Task 4 的本机自动检查必须覆盖点击、双击、拖动、右键。
2. 后台账户开着远程会话，屏幕前的人照样会进屏保、锁屏 → Task 2 的表测试 + Task 4 读 `pmset -g assertions`。
3. 解锁打字途中切换账户或已解开，剩下的字不再发 → Task 3。
4. 0.15.136 的被控端仍会发 `"other user"`，新控制端照旧显示只能看 → 控制端代码不动（Task 1 不碰 gui）。
5. 只有一个账户登录时本机页不出现提醒；`who` 跑不了时也不出现 → Task 5 的解析测试。

---

### Task 1: 去掉“只能看”闸门

**Files:**
- Modify: `Sources/RappCore/Console.swift`（删 `otherUserBy`、`otherUserNotice`、`passesOffConsole`、`OtherUserPacer`；文件头注释改成“后台照常操作，只有解锁和锁屏要在屏幕上”）
- Modify: `Sources/rapp-host/ConsoleWatcher.swift`（`postHere` 去掉 `Console.here()`，注释改）
- Modify: `Sources/rapp-host/Server.swift`（闸门去掉 `passConsole`；删 `otherUser`；`consoleLooked` 只留日志）
- Modify: `Tests/RappCoreTests/ConsoleTests.swift`（删两条对应测试）
- Modify: `rust/host-core/PORTING.md`（Console 那几行）

- [ ] Step 1: 删测试 `testOtherUserIsTheReservedWord`、`testOnlyThePictureRequestsPassOffTheScreen`、`testOtherUserNoticesAreAtMostOneASecond`；`onConsole`、`lockedHere` 两张表保留（解锁、锁屏都靠 `lockedHere` / `here`）。
- [ ] Step 2: 改代码。`unlock(_:)` 不动：后台收到解锁照旧回 `screenLocked(false)`。`ScreenLocker` 的检查不动。
- [ ] Step 3: `swift build` 和 `swift test --filter ConsoleTests` 通过；`rg "otherUser|passesOffConsole" Sources Tests` 无结果。
- [ ] Step 4: 提交 `feat(host): 账户在后台也照常接收远程操作（多账户二期）`。

### Task 2: 电源保持分两档

**Files:**
- Modify: `Sources/RappCore/StayAwake.swift`（加纯函数）
- Modify: `Sources/rapp-host/PowerHold.swift`
- Test: `Tests/RappCoreTests/StayAwakeTests.swift`（已有则加在里面，没有就新建）

**Interfaces:**
- Produces: `public struct AwakeParts: Equatable { public let display: Bool; public let userActivity: Bool }`，`public func awakeParts(onConsole: Bool) -> AwakeParts`

- [ ] Step 1: 测试 `testOffTheScreenOnlyTheMachineStaysAwake`：`awakeParts(onConsole: true) == AwakeParts(display: true, userActivity: true)`；`awakeParts(onConsole: false) == AwakeParts(display: false, userActivity: false)`。
- [ ] Step 2: 跑，失败。
- [ ] Step 3: 实现函数；`PowerHold.stayAwake` 的 hold 改成：常驻一个 `kIOPMAssertPreventUserIdleSystemSleep`（返回它的 id）；每 5 s 看一次 `Console.here()`，按 `awakeParts` 拿或放显示器断言（`PreventUserIdleDisplaySleep`），在屏幕上时每 30 s 声明一次用户活动、离开屏幕时放掉活动断言；release 全部放掉。
- [ ] Step 4: `swift test --filter StayAwake` 通过。
- [ ] Step 5: 提交 `fix(host): 后台账户的远程会话不再让屏幕前的人不锁屏`。

### Task 3: 解锁打字逐键要求在屏幕上且锁着

**Files:** Modify: `Sources/rapp-host/UnlockTyper.swift`

- [ ] Step 1: 开头的检查和 `post` 里的检查都从 `Console.here()` 换成 `Console.lockedHere()`；注释写明：任何一条不满足就不再发，剩下的字一个不发。
- [ ] Step 2: `swift build -c release --product rapp-host` 通过。
- [ ] Step 3: 提交 `fix(host): 解锁打字逐键确认本账户在屏幕上且仍锁着`。

### Task 4: 本机自动检查（后台）并按结果修点击检查

**Files:** 检查脚本放临时目录（用一期本机对比的 `drive.py` / `InputProbe.app`，加“交出屏幕后再发”的模式），不进仓库。可能 Modify: `Sources/rapp-host/InputInjector.swift`。

- [ ] Step 1: 先在屏幕上跑一遍全套（回归），全过。
- [ ] Step 2: 交出屏幕（`/Library/Application Support/rapp-turn-probe/probe suspend`），后台跑全套；同时记 `pmset -g assertions`：后台时 rapp-host 没有 `PreventUserIdleDisplaySleep` 和 `UserIsActive`，回到屏幕后有。用户只在登录窗口输一次密码。
- [ ] Step 3: 点击类失败、日志里是 `click dropped: covered by` 时：`clearToPointerInput` 在 `!Console.here()` 时直接放行，注释写原因；再跑 Step 2。
- [ ] Step 4: 有改动则提交 `fix(host): 后台会话里跳过点击前的最上层检查`。

### Task 5: 本机页的多账户提醒

**Files:**
- Modify: `gui/lib/pages/local_section.dart`
- Test: `gui/test/local_section_test.dart`

**Interfaces:**
- Produces: `int consoleUserCount(String whoOutput)`（`console` 那几行里不同的用户名个数），`const multiAccountNotice`（Global Constraints 里的原文），`Future<int> countConsoleUsers()`（跑 `/usr/bin/who`，失败返回 0），`LocalSection` 新参数 `Future<int> Function() consoleUsers = countConsoleUsers`。

- [ ] Step 1: 测试：`consoleUserCount` 对 `"bruce console Dec 4 08:00\nb console Dec 4 09:00\nbruce ttys001 Dec 4 08:01\n"` 得 2，单个账户得 1，空串得 0；widget：macOS + `consoleUsers` 返回 2 时有 `multiAccountNotice`，返回 1 时没有，非 macOS 返回 2 也没有。
- [ ] Step 2: 跑，失败。
- [ ] Step 3: 实现：`initState`（仅 macOS）读一次，之后跟现有 3 s 计时器一起读；行放在 `systemCheckLines` 之后，样式同那几行。
- [ ] Step 4: `flutter test test/local_section_test.dart` 通过。
- [ ] Step 5: 提交 `feat(gui): 多个账户同时登录时本机页提醒后台可被操作`。

### Task 6: 文档、门禁、合并

- [ ] README.md、README.zh-CN.md 技巧那条改成后台也能操作并带提醒；`tasks/todo.md` 多账户一节加二期、§8 第 5–8 项换成设计 §7 的 1–5；设计稿状态改“已实现”。
- [ ] `./scripts/check.sh`（末行 `EXIT=0`）、`flutter analyze && flutter test` 全过。
- [ ] 分支里 `git merge main`，main 上 `git merge --no-ff`，删 worktree 和分支。
