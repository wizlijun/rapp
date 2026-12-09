# 主账号的「桌面」跟着屏幕走 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On macOS, the owner's 「桌面」 shows and controls whatever is on the Mac's screen (own desktop, login window, another account's desktop), switches when the screen changes, and can hand the screen to the login window.

**Architecture:** A small system component (a screen-only `rapp-daemon` plus a LaunchAgent in every GUI session) starts a capture-only `rapp-host` in whichever session is on the screen. That host speaks the normal picture protocol, but instead of posting input it writes each event to stdout. The owner's `rapp-service` forwards those events to a `rapp-host screen` child in the owner's session, which posts them with `.cghidEventTap` only while the expected session is still on the screen, and holds input for 3 s after anything that may log in. The service routes `desktop:` to that host while someone else is on the screen and tells controllers about changes on a `watch_screen` stream; the GUI reopens the desktop when the screen changes.

**Tech Stack:** Swift (RappCore, rapp-host), Rust (rapp-svc-macos, rapp-service, rapp-net, rapp-hub, rapp-cli), Flutter (gui/), bash (pkg scripts).

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-login-window-design.md` (approved 2026-12-09). Probe and its results: `scripts/probe-login-entry/` (README 「结果」, `probe.swift` `kernelOwner`, `Driver`).

## Global Constraints

- macOS only. Windows, Linux and `rust/host-core` behaviour do not change. Per CLAUDE.md, when a commit changes a `Sources/rapp-host` file listed in `rust/host-core/PORTING.md`, update that table's row (summary, line range) in the same commit.
- The picture protocol stays at version 16: no new wire message types. New things go in service ops (unknown op → `"unknown op"`) and capability bits.
- Who is on the screen comes from the kernel's `IOConsoleUsers`, never only from `SCDynamicStoreCopyConsoleUser` or `/dev/console` (spec §5.1; probe: kernel was 57–243 ms earlier).
- Hold: 3.0 s after a key-down of Return (keycode 36) or Enter (76), and after a left mouse-up when anything was typed since the last hold. Held events are dropped, never queued. The Return's own key-up passes (spec §5.4).
- Every posted event is checked first: the expected session is the one on the screen; otherwise dropped.
- Keystrokes are never logged: no `post` line, its data, or a count of characters goes into any log (spec §5.7).
- Do not turn on prelogin or daemon updates (spec §5 last paragraph). `SYSTEM_MODE` in `scripts/pkg/postinstall` stays 0; `INSTALL_LEVEL` does not change.
- Only the owner (`/Library/Application Support/rapp/owner`) gets any of this. Other accounts' rApp keep showing their own desktop.
- Follow the screen only: never open a session for an account that is not on the screen (user, 2026-12-09).
- UI text, exactly: 「屏幕：<name>」 with <name> = the account's short name or 「登录窗口」; 「看 <owner> 的桌面」; 「看屏幕」; menu item 「登录窗口」; confirm text 「Mac 的屏幕会退到登录窗口。<owner> 不会注销，程序继续运行。」 with buttons 「进入」「取消」; failure 「屏幕上的画面没拿到。<owner> 还在运行」; not installed 「屏幕上是登录窗口，要装系统组件才能看到」.
- No picture within 5 s after the screen changes → the GUI shows the owner's own desktop with the failure text (spec §4).
- Feature branch rules (CLAUDE.md): no version bumps, tags, pushes or `website/releases.json`.
- Load on this Mac: run only the tests a task names, with `nice -n 19`, one at a time; the full gate runs once at the end (Task 10).

## Review Focus

1. **The screen changes while keys are in flight** (the user types fast while someone logs in at the machine): nothing reaches the new session. Pinned in Task 2 (`HoldGate` tests, `testWrongScreenIsDropped`) and the manual check in Task 3 Step 5.
2. **Keystrokes end up in a log**: the relay carries the password. Pinned in Task 6 (`post_lines_are_never_logged`).
3. **The login window's agent is not there yet or the daemon is missing/old** (just installed, or after an app update): opening `desktop:` answers within 5 s with a clear error and the GUI falls back to the owner's desktop, not a spinner. Pinned in Task 6 (`screen_host_unavailable_falls_back_with_reason`) and Task 8 (`no_picture_in_5s_shows_own_desktop`).
4. **Two controllers on the same screen**: both see it; when the screen changes both are moved, and the screen host stops when the last one leaves. Pinned in Task 6 (`two_viewers_share_one_screen_host`).
5. **A non-owner account's rApp or a non-owner process asks for a screen host**: refused. Pinned in Task 4 (`auth_table` rows) and Task 6 (`not_owner_never_follows`).

---

### Task 1: Real-machine gate — the signed `rapp-host` captures in other sessions

The spec leaves L4/L7's signed half to this step; the rest of the plan is wasted if it fails. Needs the user at the machine (ask first, as before).

**Files:**
- Modify: `scripts/probe-login-entry/probe.swift`, `README.md`

- [ ] **Step 1:** Add `probe agent` behaviour behind `config.host == true`: the root and second-account agents start `/Applications/rapp.app/Contents/MacOS/rapp-host serve --app desktop: --bind 127.0.0.1 --port 0 --token-env RAPP_TOKEN --json` while their session is on the screen, log its stdout lines to their log dir, and stop it when the session leaves. The main agent gets a `connect` command that runs `rapp-client connect --json` against the logged port with the token for 20 s and returns its `stats` lines.
- [ ] **Step 2:** With the user at the machine: start, hand over, `connect` at the login window; log in the second account, `connect` there.
- [ ] **Step 3:** Pass: both give `stats` with `fps` > 0 for 20 s. Record whether a 「请求绕过系统的窗口选择器」 prompt appears for rapp-host and whether capture works without answering it. Write the result in the README 「结果」 and spec §7 (L4, L7).
- [ ] **Step 4:** Fail → stop here and tell the user; the spec says switch to §3 C.
- [ ] **Step 5:** Commit `test(probe): 正式签名的 rapp-host 在登录窗口和别的账户里抓屏`.

### Task 2: Who is on the screen, and the hold gate (pure Swift)

**Files:**
- Create: `Sources/RappCore/ScreenOwner.swift`, `Sources/RappCore/HoldGate.swift`
- Test: `Tests/RappCoreTests/ScreenOwnerTests.swift`, `Tests/RappCoreTests/HoldGateTests.swift`

**Interfaces:**
- Produces:
  - `public enum ScreenOwner: Equatable, Sendable { case loginWindow; case user(uid: UInt32); case unclear }`
  - `public func screenOwner(consoleUsers: [[String: Any]]) -> ScreenOwner` — exactly one entry with `kCGSSessionOnConsoleKey == true`; uid 0 with `kCGSessionLoginDoneKey` not true → `.loginWindow`; uid ≥ 1 with login done → `.user`; anything else `.unclear`.
  - `public enum GateEvent: Equatable, Sendable { case keyDown(UInt16), keyUp(UInt16), text, mouseDown, mouseUp, mouseMove, scroll }`
  - `public struct HoldGate { public init(holdSeconds: Double = 3); public mutating func admit(_ e: GateEvent, on: ScreenOwner, expected: ScreenOwner, now: Double) -> GateVerdict }`
  - `public enum GateVerdict: Equatable, Sendable { case post, held, notOnScreen }`

- [ ] **Step 1: Write the failing tests**

```swift
func testLoginWindow() { XCTAssertEqual(screenOwner(consoleUsers: [lw(on: true), user(502, on: false)]), .loginWindow) }
func testUserOnScreen() { XCTAssertEqual(screenOwner(consoleUsers: [lw(on: false), user(502, on: true)]), .user(uid: 502)) }
func testTwoOnScreenIsUnclear() { XCTAssertEqual(screenOwner(consoleUsers: [user(501, on: true), user(502, on: true)]), .unclear) }
func testRootLoggedInIsUnclear() { XCTAssertEqual(screenOwner(consoleUsers: [lw(on: true, done: true)]), .unclear) }
func testEmptyIsUnclear() { XCTAssertEqual(screenOwner(consoleUsers: []), .unclear) }

func testReturnHoldsThreeSeconds() {
    var g = HoldGate()
    XCTAssertEqual(g.admit(.keyDown(36), on: .loginWindow, expected: .loginWindow, now: 10), .post)
    XCTAssertEqual(g.admit(.keyUp(36), on: .loginWindow, expected: .loginWindow, now: 10.015), .post)
    XCTAssertEqual(g.admit(.text, on: .loginWindow, expected: .loginWindow, now: 12.9), .held)
    XCTAssertEqual(g.admit(.text, on: .loginWindow, expected: .loginWindow, now: 13.01), .post)
}
func testEnterHoldsToo() { /* keyDown(76) then .text at +1 s → .held */ }
func testClickAfterTypingHolds() { /* .text, .mouseDown, .mouseUp → .post, then .mouseMove at +1 s → .held */ }
func testClickWithoutTypingDoesNotHold() { /* .mouseDown, .mouseUp, .mouseMove at +0.1 s → .post */ }
func testHoldClearsTyped() { /* .text, keyDown(36); at +3.1 s .mouseDown, .mouseUp, .mouseMove → .post */ }
func testWrongScreenIsDropped() { var g = HoldGate(); XCTAssertEqual(g.admit(.text, on: .user(uid: 502), expected: .loginWindow, now: 0), .notOnScreen) }
func testUnclearIsDropped() { /* on: .unclear, expected: .loginWindow → .notOnScreen */ }
```

- [ ] **Step 2:** `nice -n 19 swift test --filter 'ScreenOwnerTests|HoldGateTests'` → FAIL (not defined).
- [ ] **Step 3:** Implement both files. `notOnScreen` is checked before the hold; a key-up of the Return that started the hold passes when it comes within the hold.
- [ ] **Step 4:** Same command → PASS.
- [ ] **Step 5:** Commit `feat(core): 谁在屏幕上（IOConsoleUsers）和回车后停发 3 秒`.

### Task 3: `rapp-host screen` (watch, post, hand over) and `serve --relay-input`

**Files:**
- Create: `Sources/rapp-host/ScreenPoster.swift`
- Modify: `Sources/RappCore/WorkerCLI.swift` (`HostCommand.screen`, `HostServeOptions.relayInput`, `WorkerEvent.post/screen/handedOver`, `ScreenCommand` parsing), `Sources/rapp-host/main.swift`, `Sources/rapp-host/ConsoleWatcher.swift` (`postHere` goes through a poster), `Sources/rapp-host/InputInjector.swift`, `Sources/rapp-host/Paster.swift`, `Sources/rapp-host/Server.swift`, `rust/host-core/PORTING.md`
- Test: `Tests/RappCoreTests/WorkerCLITests.swift` (extend)

**Interfaces:**
- Consumes: Task 2.
- Produces (stdin/stdout lines, JSON, keys sorted):
  - `rapp-host screen --json`: prints `{"event":"screen","owner":"loginwindow"}`, `{"event":"screen","owner":"user","uid":502,"name":"rapptest"}` or `{"event":"screen","owner":"unclear"}` at start and on every change (polls `IOConsoleUsers` every 100 ms). Reads `{"cmd":"post","for":"loginwindow"|<uid>,"data":"<base64 CGEvent.data>"}` and posts with `.cghidEventTap` when `HoldGate.admit` says `.post`; otherwise counts the drop and prints `{"event":"dropped","reason":"held"|"not_on_screen","count":N}` at most once a second. Reads `{"cmd":"hand_over"}`, calls `CGSCreateLoginSession` (via `dlsym`, as `probe.swift` `handOver`) only when the screen owner is this process's uid, and prints `{"event":"handed_over","result":<Int32>}` (or `"result":-1` with `"error"`).
  - `rapp-host serve ... --relay-input`: every event `InputInjector`, `Paster` and click handling would post becomes `{"event":"post","data":"<base64>"}` on stdout instead. Unlock typing, lock-screen and stay-awake requests are ignored in this mode and logged by kind only.
  - `GateEvent` classification of a `CGEvent` lives in `ScreenPoster.swift` (`func gateEvent(_ e: CGEvent) -> GateEvent`).

- [ ] **Step 1: Write the failing tests** (pure parts in RappCore):

```swift
func testParseServeRelayInput() { XCTAssertEqual(try parseHostArguments(["serve","--app","desktop:","--token","t","--relay-input","--json"], environment: [:]), .serve(HostServeOptions(app: "desktop:", token: "t", port: 0, bind: nil, json: true, relayInput: true))) }
func testParseScreen() { XCTAssertEqual(try parseHostArguments(["screen","--json"], environment: [:]), .screen(json: true)) }
func testPostEventLine() { XCTAssertEqual(WorkerEvent.post(data: "AAE=").jsonLine, #"{"data":"AAE=","event":"post"}"#) }
func testScreenEventLines() { /* .screen(.loginWindow, name: nil) → {"event":"screen","owner":"loginwindow"}; .screen(.user(uid: 502), name: "rapptest") → {"event":"screen","name":"rapptest","owner":"user","uid":502} */ }
func testParseScreenCommands() { /* post with "for":"loginwindow" and "for":502; hand_over; bad base64 → nil */ }
```

- [ ] **Step 2:** `nice -n 19 swift test --filter WorkerCLITests` → FAIL.
- [ ] **Step 3:** Implement. `relayInput` swaps the poster `postHere` uses (a closure set once at session start), so `InputInjector` keeps its logic. Mouse positions in relayed events stay global points as they are now.
- [ ] **Step 4:** Same command → PASS; `nice -n 19 swift build` passes.
- [ ] **Step 5:** Manual check on this Mac without touching the screen: run `rapp-host screen --json` for 3 s and see one `screen` line with `"owner":"user","uid":501`; send `{"cmd":"post","for":"loginwindow",...}` and see `dropped` with `not_on_screen`. Note the result in the commit message.
- [ ] **Step 6:** Update `PORTING.md` rows for the touched files (not on Windows: same reason as `ConsoleWatcher`). Commit `feat(host): rapp-host screen 跟着屏幕发键鼠；serve --relay-input 只抓屏`.

### Task 4: Screen-only daemon, a hand in every session, `spawn-screen-host`

**Files:**
- Modify: `rust/svc-macos/src/{proto.rs,auth.rs,agent.rs,main.rs,paths.rs,daemon.rs,daemon/hand.rs,daemon/watch.rs,console.rs}`
- Test: unit tests in those files; `rust/svc-macos/tests/daemon_spawn.rs`, `tests/agent.rs`

**Interfaces:**
- Produces:
  - `Request::SpawnScreenHost { uid: u32, args: Vec<String> }` (`"cmd":"spawn-screen-host"`); reply as `spawn-host` (`{"ok":true,"id","pid"}` plus three fds, later `{"exited"}`).
  - `auth::allowed`: `SpawnScreenHost` only from the owner's uid, `args[0] == "serve"` and `args` contains `"--relay-input"`; `RegisterHand` from root or any uid ≥ 501 that is not the owner.
  - The daemon keeps `hands: HashMap<u32, HandSlot>` (key = the hand's peer uid; 0 = the login window). `SpawnScreenHost` goes to `hands[uid]` only if the console owner (by `IOConsoleUsers`, `console::screen_uid() -> Option<u32>`, 0 for the login window) equals `uid`; else `{"ok":false,"error":"not on the screen"}`; no hand → `NOT_READY`.
  - `rapp-daemon daemon --screen-only`: never starts prelogin, never fetches or applies updates; socket `paths::SCREEN_SOCK = "/var/run/rapp/screen.sock"` (`RAPP_SCREEN_SOCK` overrides).
  - `rapp-daemon agent --hand-only`: `role(uid, owner, hand_only)` → owner `Other` (exits), everyone else `Hand`. A non-root hand logs to `~/Library/Logs/rapp/hand.log` and connects to `SCREEN_SOCK`.

- [ ] **Step 1: Write the failing tests**
  - `proto::spawn_screen_host_roundtrip`: `{"cmd":"spawn-screen-host","uid":0,"args":["serve"]}` both ways.
  - `auth_table` rows: owner + relay args → Ok; owner without `--relay-input` → Err; non-owner uid → Err; root → Err; `RegisterHand` from 502 (not owner) → Ok; from the owner → Err.
  - `agent::role_table` rows with `hand_only`: 0 → Hand, owner → Other, 502 → Hand.
  - `console::screen_uid_from` table over `IOConsoleUsers`-shaped input (same cases as Task 2).
  - `tests/daemon_spawn.rs`: `screen_host_goes_to_the_hand_on_screen` (two hands 0 and 502, fake console 502 → reaches 502's hand), `screen_host_refused_when_not_on_screen`, `screen_host_not_ready_without_hand`, `screen_only_never_starts_prelogin` (fake console at login window, no owner session → no prelogin child).
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-svc-macos` → FAIL.
- [ ] **Step 3:** Implement. `console::screen_uid()` reads `IOConsoleUsers` through IOKit (add the smallest FFI the crate needs; keep the parse in a pure `screen_uid_from`). Existing single-hand behaviour for full system mode stays as `hands[0]`.
- [ ] **Step 4:** Same command → PASS.
- [ ] **Step 5:** Commit `feat(daemon): 只管屏幕的 daemon，每个会话一个 hand，spawn-screen-host`.

### Task 5: Install it: plists, `rapp screen install`, package and tests

**Files:**
- Create: `scripts/pkg/system/com.rapp.screen-daemon.plist` (`rapp-daemon daemon --screen-only`, KeepAlive), `scripts/pkg/system/com.rapp.screen-agent.plist` (`rapp-daemon agent --hand-only`, `LimitLoadToSessionType` LoginWindow and Aqua, `KeepAlive` `SuccessfulExit:false`), `scripts/pkg/screen-install.sh`, `rust/cli/src/screen.rs`
- Modify: `scripts/package-macos.sh` (copy both plists and the script into `Contents/Resources`), `scripts/uninstall-macos.sh`, `scripts/test-package.sh`, `rust/cli/src/main.rs`

**Interfaces:**
- `screen-install.sh install|uninstall <app> <owner-name>` (honours `RAPP_ROOT` like `system-install.sh`): writes `owner` (uid ≥ 501 only), copies the plists root:wheel 0644, `bootstrap system` the daemon, `bootstrap gui/<uid>` the agent for every logged-in uid; the login window loads it by itself. Refuses when `com.rapp.daemon` (full system mode) is installed.
- `rapp screen install` / `uninstall` / `status`: install and uninstall need root (`sudo rapp screen install`; the owner is `SUDO_USER`), `status` prints `installed`, `owner`, `daemon` (socket answers `status`), `hands` (uids).

- [ ] **Step 1:** Failing checks in `test-package.sh`: the plists parse (`plutil -lint`), the script parses, a fake-root install writes `owner` and both plists and calls `bootstrap` for the daemon and each fake logged-in uid, uninstall removes them, install refuses next to `com.rapp.daemon`, `SYSTEM_MODE=0` is still 0. CLI unit tests: `screen_install_needs_root`, `status_lines`.
- [ ] **Step 2:** `bash scripts/test-package.sh`; `nice -n 19 cargo test -p rapp-cli screen` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same → PASS.
- [ ] **Step 5:** Commit `feat(pkg): sudo rapp screen install 装跟着屏幕要的系统组件`.

### Task 6: rapp-service follows the screen

**Files:**
- Create: `rust/service/src/screen.rs`
- Modify: `rust/service/src/{workers.rs,peer.rs,prelogin.rs,lib.rs,main.rs}`, `rust/net/src/msg.rs`
- Test: unit tests in `screen.rs`, `workers.rs`; `rust/service/tests/screen.rs` (new, fake daemon and fake `rapp-host screen` like `tests/prelogin.rs`)

**Interfaces:**
- Consumes: Task 3 lines, Task 4 `spawn-screen-host` (via `DaemonHostSpawner::screen(uid)` on `SCREEN_SOCK`).
- Produces:
  - `Op::Open { app, side, #[serde(default)] own: bool }`; `Op::WatchScreen` (stream: first line and every change `{"ok":true,"screen":{"who":"loginwindow"|"user"|"unclear","name":<short name>?,"own":bool,"installed":bool}}`); `Op::HandOver` (`{"ok":true}` or `{"ok":false,"error":...}`).
  - Capability `follows_screen: true` in `list_apps` on macOS when no owner file exists or it names this service's uid (so a Mac without the component can still say 「要装系统组件」). `installed` in `watch_screen` = the owner file names this uid and `SCREEN_SOCK` answers `status`.
  - `pub fn route(app: &str, own: bool, me: u32, screen: &Screen, installed: bool) -> Route` with `enum Route { Own, ScreenHost(u32) }` — `ScreenHost` only for `app == "desktop:"`, `!own`, `installed`, `me` = owner, screen is the login window (0) or another uid.
  - Screen-host workers are keyed `"screen@<uid>"` in `workers.map`; started with `serve --app desktop: --bind 127.0.0.1 --port 0 --token <hex> --json --relay-input`; their `post` lines go to the `rapp-host screen` child as `{"cmd":"post","for":...,"data":...}`.
  - On a `screen` change: every session routed by `route` while following (including `desktop:` sessions routed `Own` because the owner was on the screen, marked `follow`) is kicked with reason `"screen changed"`; `watch_screen` streams send the new line.

- [ ] **Step 1: Write the failing tests**
  - `route_table`: (desktop:, own=false, owner on screen) → Own; (login window) → ScreenHost(0); (502 on screen) → ScreenHost(502); own=true → Own; not installed → Own; me ≠ owner → Own; `desktop:12345` → Own; unclear → Own.
  - `msg::open_own_roundtrip`, `msg::watch_screen_and_hand_over_names`; an old `{"op":"open","app":"desktop:"}` still parses with `own == false`.
  - `tests/screen.rs`: `login_window_opens_screen_host` (fake screen child says loginwindow → fake daemon gets `spawn-screen-host` uid 0 with `--relay-input`), `two_viewers_share_one_screen_host`, `screen_change_kicks_following_sessions` (and not `own` ones), `screen_host_unavailable_falls_back_with_reason` (daemon answers `login window not ready` → open replies `{"ok":false,"error":"login window not ready"}` within 5 s), `post_lines_are_never_logged` (service log after relaying a `post` contains no `data` value and no `post` line), `not_owner_never_follows` (owner file names another uid → `desktop:` is the own worker, no `follows_screen` bit), `not_installed_reports_installed_false` (no owner file → bit set, `watch_screen` says `installed:false`, `desktop:` is the own worker), `hand_over_asks_the_screen_child`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-net msg`; `nice -n 19 cargo test -p rapp-service screen` → FAIL.
- [ ] **Step 3:** Implement. The `rapp-host screen` child starts with the service on macOS when `follows_screen` would be true and restarts if it exits. `own` is read from `Op::Open` in `peer.rs` and passed to `workers::start_session`.
- [ ] **Step 4:** Same → PASS.
- [ ] **Step 5:** Commit `feat(service): 机主的桌面跟着屏幕走`.

### Task 7: The hub passes it through

**Files:**
- Modify: `rust/hub/src/session.rs` (open with `own`), the hub's request relay (as `rust/hub/src/terms.rs` does for `watch_terms`) for `watch_screen` and `hand_over`; the GUI-facing event names
- Test: `rust/hub` unit tests next to the changed code

**Interfaces:**
- Produces to the GUI: request `{"op":"open",...,"own":true}`; a per-device `screen` event `{"event":"screen","id":<device>,"screen":{...}}` from one `watch_screen` stream per online device whose `follows_screen` bit is set (like terms: started on the bit, dropped on disconnect); request `hand_over` passed through.

- [ ] **Step 1:** Failing tests: `open_passes_own`, `screen_stream_only_for_follows_screen`, `screen_event_carries_device_id`.
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-hub screen` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(hub): 转发 watch_screen、hand_over 和 open 的 own`.

### Task 8: GUI

**Files:**
- Modify: `gui/lib/hub_client.dart` (capability `followsScreen`, `screen` events, `handOver`, `open(own:)`), `gui/lib/ui/main_state.dart` (per-device screen state; reopen on change; 5 s fallback), `gui/lib/ui/stage.dart` (`stageOverlays`: the 「屏幕：…」 line with 「看 <owner> 的桌面」/「看屏幕」 on its right), `gui/lib/embed/stream_menu.dart` (`_sessionGroup`: 「登录窗口」 + confirm), `gui/lib/embed/remote_session.dart` (`own` flag on the session)
- Test: `gui/test/ui/main_state_test.dart`, `gui/test/ui/stage_test.dart`, `gui/test/embed/stream_menu_test.dart`

**Interfaces:**
- Consumes: Task 7 events and requests.

- [ ] **Step 1: Write the failing tests** (names and what they assert):
  - `screen_line_shows_who`: owner's desktop cell on a `followsScreen` device with screen loginwindow shows 「屏幕：登录窗口」 and 「看 bruce 的桌面」; with screen = bruce shows 「屏幕：bruce」 and no button.
  - `view_own_desktop_reopens_with_own`: tapping 「看 bruce 的桌面」 closes and reopens with `own: true`; the line shows 「看屏幕」, which reopens without `own`.
  - `screen_change_reopens_following_session`: a `screen` event with a new `who` reopens a following session once, without showing 断开; an `own` session is not touched.
  - `no_picture_in_5s_shows_own_desktop`: after a reopen, no picture for 5 s → reopened with `own: true` and the text 「屏幕上的画面没拿到。bruce 还在运行」.
  - `login_window_item_only_when_owner_on_screen`: 「登录窗口」 is in the session menu only for a `followsScreen` device whose screen is the owner; tapping shows the confirm text and 「进入」「取消」; 「进入」 sends `hand_over`.
  - `not_installed_hint`: `screen` says `installed: false` and `who` is not the owner → the line shows 「屏幕上是登录窗口，要装系统组件才能看到」 (the account's name instead of 登录窗口 when it is an account) with `sudo rapp screen install` copyable; 「看 bruce 的桌面」 still works.
  - `old_device_unchanged`: no `followsScreen` bit → no line, no menu item, no reopen (today's behaviour).
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/main_state_test.dart test/ui/stage_test.dart test/embed/stream_menu_test.dart` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same → PASS; `flutter analyze` clean.
- [ ] **Step 5:** Commit `feat(gui): 桌面跟着屏幕：屏幕一行、看自己的桌面、登录窗口`.

### Task 9: Docs and checks

**Files:**
- Modify: `README.md` and the English README (the multi-account tip: the owner's 「桌面」 follows the screen; install with `sudo rapp screen install`), `tasks/todo.md` (real-machine checks below), spec status line, `rust/host-core/PORTING.md` if not already done.

- [ ] **Step 1:** Write the todo checks: (1) remote, screen at the login window → 「桌面」 shows it, log in rapptest, picture follows within 5 s; (2) type fast while pressing Return → nothing lands on rapptest; (3) 「看 bruce 的桌面」 and back; (4) 「登录窗口」 from the menu, 10 times, no black screen; (5) two controllers at once; (6) rapptest's own rApp still sees only rapptest; (7) uninstall removes it and 「桌面」 behaves as before; (8) after an app update the screen host still starts.
- [ ] **Step 2:** Commit `docs: 桌面跟着屏幕的说明和实机检查`.

### Task 10: Gate, merge, real-machine acceptance

- [ ] **Step 1:** Merge main into the branch. Full gate once, `nice -n 19`: `swift test`, `cargo test --workspace --no-fail-fast`, `cargo clippy --workspace -- -D warnings`, `flutter analyze` + `flutter test`, `bash scripts/test-package.sh`. Known failures on this Mac (`bare_id_prefers_lan`, `forcing_moves_new_requests_off_the_lan`, flaky `a_proto_given_is_kept`) are reported, not fixed here.
- [ ] **Step 2:** Merge to local main with `merge: 机主的桌面跟着屏幕走（feat/login-window）`. The probe scripts stay in `scripts/probe-login-entry/`.
- [ ] **Step 3:** After the release session ships it, with the user at the machine: `sudo rapp screen install`, then todo checks (1)–(5) — spec §7 L1–L8 with the real app.

---

## Amendments after the final review (2026-12-09)

- **Following is opt-in.** `Op::Open.own` became `Op::Open.follow` (serde default false, skipped when false). The service routes `Route::Own` unless `follow` is true, so older clients keep the owner's own desktop. The new GUI sends `follow: true` for following devices and `follow: false` for 「看 <owner> 的桌面」. Everywhere above, read "`own`" as "not `follow`".
- **Without the component** the service reads who is on the screen from `IOConsoleUsers` itself every recheck, so `watch_screen` still says who is there with `installed: false`; `watch_screen` also carries `owner`.
- **Screen change:** the service writes the new `watch_screen` line before kicking; the hub reports `screen changed` for a close within 2 s of that device's screen change; the GUI reopens quietly. `Unclear` must last 0.5 s before it kicks.
- **Updates with the component installed:** the screen-only daemon performs fetch/apply/rollback like full system mode; `postinstall` keeps `/Applications/rapp.app` root:wheel and re-runs `screen-install.sh` when the screen daemon plist exists; uninstall hands the app back to the owner.
- **Held keys:** `DownTracker` posts the up for anything that went down on the same screen, even during a hold; downs are forgotten when the screen owner changes.
- **Relay host permissions:** `serve --relay-input` needs only Screen Recording; a missing grant comes back as 「<name> 那边还没允许 rApp 录屏，要在那个账户里允许一次」.
- **Token:** the screen host token goes through `spawn-screen-host`'s `env` (`RAPP_TOKEN` only), not argv.
