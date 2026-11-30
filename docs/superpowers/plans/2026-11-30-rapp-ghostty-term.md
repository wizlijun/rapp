# Ghostty 文本终端（macOS）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On a macOS host, Ghostty ≥ 1.4 becomes a terminal app the text terminal can open in: first terminal a window, later ones tabs beside, `front` brings its tab forward, macOS's automation prompt is handled like Terminal's.

**Architecture:** All in `rapp-term` (`rust/term`): Ghostty is detected from its bundle on disk, opened and fronted through Ghostty's own AppleScript (`osascript`), with a per-app consent check. The holder records `TERM_PROGRAM` so `front` knows which app's script to run. The GUI only generalises its consent wording; the `launchers` list already drives the 「终端 app」 choice.

**Tech Stack:** Rust (rapp-term), AppleScript via `osascript`, Flutter/Dart (wording only).

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-ghostty-term-design.md` (§4 design, §6 probe results — §6 overrides §4 where they differ).

## Global Constraints

- The launcher id is exactly `"Ghostty"` on macOS (Linux keeps its lowercase `"ghostty"` in `LINUX_APPS`, untouched).
- Ghostty bundle id `com.mitchellh.ghostty`; minimum version 1.4 (major.minor ≥ 1.4); 1.3.x and older are not listed.
- Ghostty is looked for at `/Applications/Ghostty.app` and `~/Applications/Ghostty.app` only; it is never launched to find it or read its version.
- The command is set with `set command of cfg to "/bin/sh " & quoted form of <file>`; `new surface configuration` must be inside `tell application "Ghostty"`.
- Ghostty not running: start it with `open -g -b com.mitchellh.ghostty` (no window appears), wait until macOS answers something other than `-600` (at most 5 s), then check consent.
- Consent for Ghostty asks about `com.mitchellh.ghostty` only — never System Events.
- New error strings, exact:
  - `GHOSTTY_ASKING = "macOS is asking on that Mac whether rApp may control Ghostty: answer it there, then open again"`
  - `GHOSTTY_NO_ANSWER = "Ghostty did not answer: on that Mac, allow rApp to control Ghostty"`
  - `GHOSTTY_DENIED = "rApp may not control Ghostty on that Mac: allow it in System Settings › Privacy & Security › Automation"`
- Terminal's existing strings (`ASKING`, `NO_ANSWER`) and behaviour stay byte-for-byte the same.
- No wire-protocol change. `local::Status` gains one optional field (`term_program`), serde-default, skipped when none.
- A cut-off (timed-out) script never leads to a second open attempt.
- Do not touch version numbers, tags, `website/`, or push (CLAUDE.md).
- Commit trailer: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Ghostty installed but older than 1.4 → not in `launchers()`; a request naming `"Ghostty"` gets `unknown terminal app`/unavailable, not a hung script.
2. Ghostty not running at 新建 → exactly one window (rApp's), no extra default window, consent asked after it starts.
3. A request with `"app":"Ghostty"` on Linux → refused as unknown (Linux id is lowercase `ghostty`).
4. `front` on a terminal opened in Terminal while Ghostty is installed → still runs the Terminal script (old holders with no `term_program` too).
5. User denied automation for Ghostty → `GHOSTTY_DENIED` comes back at once (no 10 s wait, no fallback window).

---

### Task 1: Detect Ghostty as a macOS launcher

**Files:**
- Modify: `rust/term/src/pty/launch.rs` (`known`, `launchers`, new helpers + tests)

**Interfaces:**
- Produces: `pub const GHOSTTY: &str = "Ghostty";` `pub const GHOSTTY_BUNDLE: &str = "com.mitchellh.ghostty";` `fn ghostty_new_enough(version: &str) -> bool`; `fn ghostty_app() -> Option<PathBuf>` (installed and new enough).

- [ ] **Step 1: Failing tests** in `launch.rs` `mod tests`:

```rust
#[test]
fn ghostty_needs_1_4() {
    for v in ["1.4.0", "1.4", "1.10.2", "2.0.0", "1.4.0-dev"] { assert!(ghostty_new_enough(v), "{v}"); }
    for v in ["1.3.1", "1.2.0", "0.9", "", "x.y"] { assert!(!ghostty_new_enough(v), "{v}"); }
}

#[cfg(target_os = "macos")]
#[test]
fn ghostty_is_known_on_macos_only_by_its_mac_id() {
    assert!(known("Ghostty"));
    assert!(!known("ghostty"));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_keeps_lowercase_ghostty() {
    assert!(known("ghostty"));
    assert!(!known("Ghostty"));
}
```

- [ ] **Step 2:** `cargo test -p rapp-term --lib launch` → FAIL (not defined).
- [ ] **Step 3: Implement.**
  - `known`: macOS list becomes `["Terminal", "iTerm", GHOSTTY]`.
  - `ghostty_new_enough`: parse leading `major.minor` digits; true when `(major, minor) >= (1, 4)`.
  - `ghostty_app`: first of `/Applications/Ghostty.app`, `$HOME/Applications/Ghostty.app` that is a dir; read `Contents/Info.plist` `CFBundleShortVersionString` with `plutil -extract CFBundleShortVersionString raw -o - <plist>` through `bounded_command` (2 s); `Some(path)` when new enough.
  - `launchers()` macOS: after Terminal/iTerm, push `"Ghostty"` when `ghostty_app().is_some()`.
- [ ] **Step 4:** tests pass; on this Mac (Ghostty 1.4.0 installed) add `#[cfg(target_os = "macos")] #[ignore]` test `this_mac_lists_ghostty` asserting `launchers().contains(&"Ghostty".into())`, run it with `--ignored` once and note the result in the report.
- [ ] **Step 5: Commit** `feat(term): list Ghostty ≥ 1.4 as a macOS terminal app`.

### Task 2: Per-app consent (Ghostty)

**Files:**
- Modify: `rust/term/src/pty/consent.rs`

**Interfaces:**
- Consumes: `launch::GHOSTTY_BUNDLE` (or define `pub const GHOSTTY: &str = "com.mitchellh.ghostty";` here and have launch use it — one definition only).
- Produces:
  - `pub enum Open { Go, Ask, Denied }`
  - `pub fn ghostty_verdict(answer: i32) -> Open` — pure: `WOULD_ASK`→Ask, `DENIED`→Denied, else Go.
  - `pub fn ghostty_open() -> Open` — macOS: starts Ghostty when `NOT_RUNNING` (`open -g -b`, wait ≤ 5 s for a non-`-600` answer), then verdict; on `Ask` puts the prompt up via the existing `prompt`/`put_up` (`PROMPTING` flag shared with Terminal); `Ask` whose prompt came back at once → `Denied` (same rule as `front`). Off macOS `Go`.
  - `pub fn front_of(bundle: &str) -> Front` — today's `front()` generalised; `front()` stays as `front_of(TERMINAL)`.

- [ ] **Step 1: Failing tests:** `ghostty_verdict(0)==Go`, `(-600)==Go`, `(-1744)==Ask`, `(-1743)==Denied`; existing tests unchanged.
- [ ] **Step 2:** run → FAIL.
- [ ] **Step 3:** implement; generalise `start_events` into `start_and_answer(bundle, wait)` used for System Events (2 s) and Ghostty (5 s).
- [ ] **Step 4:** `cargo test -p rapp-term --lib consent` passes; `cargo clippy -p rapp-term -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(term): ask macOS about controlling Ghostty`.

### Task 3: Open in Ghostty (tab beside, else window)

**Files:**
- Modify: `rust/term/src/pty/launch.rs` (script, `open`, consts, tests)
- Modify: `rust/term/src/serve.rs` (`wait_for`, `start`: pass rApp ttys; pass the new errors through)

**Interfaces:**
- Consumes: Task 1 `GHOSTTY`, Task 2 `consent::ghostty_open()`.
- Produces:
  - consts `GHOSTTY_ASKING`, `GHOSTTY_NO_ANSWER`, `GHOSTTY_DENIED` (Global Constraints).
  - `pub fn no_answer(app: &str) -> &'static str` — `GHOSTTY_NO_ANSWER` for Ghostty, else `NO_ANSWER`.
  - `pub fn open(app: &str, file: &Path, launch_with: Option<&Path>, source_tty: Option<&str>, rapp_ttys: &[String]) -> anyhow::Result<Launched>` (new last parameter; the test launcher's argv is unchanged).
  - `const GHOSTTY_OPEN: &str` AppleScript, args: file, source tty (or ""), rApp ttys joined with `\n`. Algorithm (spec §4.2/§4.3, §6): find the window holding a terminal whose `tty` is the source tty; else one whose tty is in the list; found → `new tab in w with configuration cfg`, `activate`, return `"tab"`; none → `new window with configuration cfg`, `activate`, return `"window"`. Window found by walking windows → tabs → terminals.
  - `fn ghostty_outcome(r: Result<Vec<u8>, CommandFailure>) -> Result<Launched, ()>`: `"tab"`/`"window"` → `Ok(Yes)`; `TimedOut` → `Ok(CutOff)`; anything else → `Err(())`.

- [ ] **Step 1: Failing tests** (launch.rs):

```rust
#[test]
fn ghostty_tab_or_window_counts_and_a_cut_off_script_is_not_retried() {
    assert_eq!(ghostty_outcome(Ok(b"tab\n".to_vec())), Ok(Launched::Yes));
    assert_eq!(ghostty_outcome(Ok(b"window\n".to_vec())), Ok(Launched::Yes));
    assert_eq!(ghostty_outcome(Ok(b"\n".to_vec())), Err(()));
    assert_eq!(ghostty_outcome(Err(CommandFailure::Failed)), Err(()));
    assert_eq!(ghostty_outcome(Err(CommandFailure::TimedOut)), Ok(Launched::CutOff));
}

#[test]
fn no_answer_names_the_app() {
    assert_eq!(no_answer("Ghostty"), GHOSTTY_NO_ANSWER);
    assert_eq!(no_answer("Terminal"), NO_ANSWER);
}

#[cfg(target_os = "macos")]
#[test]
fn the_ghostty_open_script_compiles() { /* osacompile like the_terminal_tab_script_compiles */ }
```

  `osacompile` needs Ghostty's dictionary: skip (return early) when `/Applications/Ghostty.app` is missing.
- [ ] **Step 2:** run → FAIL.
- [ ] **Step 3: Implement** in `open`: macOS, no `launch_with`, `app == GHOSTTY` → `consent::ghostty_open()`: `Ask` → `bail!(GHOSTTY_ASKING)`, `Denied` → `bail!(GHOSTTY_DENIED)`; then `osascript -e GHOSTTY_OPEN file src joined` through `bounded_command` (10 s) → `ghostty_outcome`; `Err` → `bail!("the program that opens the window failed")`. Never fall through to `open -a`.
  In `serve.rs`: `app_ok`'s test exception list becomes `["Terminal", "iTerm", "Ghostty"]`, and a serve test (the existing test-launcher style) opens `"app":"Ghostty"` and sees the launcher called as `<p> Ghostty <file>` (spec §5 testkit item). `wait_for` collects ttys of live pty statuses (`self.pty_statuses()`, non-empty `tty`) and passes them; the error pass-through list gains `GHOSTTY_ASKING`, `GHOSTTY_DENIED`; the cut-off result uses `launch::no_answer(app)`; `start`'s keep-the-file condition also accepts `GHOSTTY_NO_ANSWER`. Update the other `open(...)` call sites/tests for the new parameter.
- [ ] **Step 4:** `cargo test -p rapp-term` and `cargo test -p rapp-testkit` pass; clippy clean.
- [ ] **Step 5: Commit** `feat(term): open text terminals in Ghostty, tabs beside rApp's`.

### Task 4: Front in the right app

**Files:**
- Modify: `rust/term/src/pty/local.rs` (`Status.term_program`), `rust/term/src/pty/mod.rs` (`Shared`/status), `rust/term/src/pty/holder.rs` (read `TERM_PROGRAM` once at start), every `Status { … }` literal (`serve.rs`, `local.rs`, `reply.rs`, `holder.rs`, `view.rs` tests)
- Modify: `rust/term/src/pty/launch.rs` (`front`, `GHOSTTY_FRONT`), `rust/term/src/serve.rs` (`front`)

**Interfaces:**
- Produces:
  - `Status.term_program: Option<String>` — `#[serde(default, skip_serializing_if = "Option::is_none")]`, the holder's `TERM_PROGRAM` (`ghostty`, `Apple_Terminal`, …), none when unset/empty.
  - `pub fn front(tty: &str, app: Option<&str>, launch_with: Option<&Path>) -> Result<(), FrontRefused>`; `app == Some("ghostty")` → `consent::front_of(GHOSTTY_BUNDLE)` then `GHOSTTY_FRONT`; anything else (including `None`) → today's Terminal path unchanged.
  - `const GHOSTTY_FRONT`: arg tty; Ghostty not running → `"none"`; `every terminal whose tty is wanted` empty → `"none"`; else `focus` it, `activate`, return `"front"`.

- [ ] **Step 1: Failing tests:** status serde round-trip with and without `term_program` (old JSON without the field parses to `None`; `None` is not serialised); `GHOSTTY_FRONT` compiles (same skip rule as Task 3); a serve test with the test launcher showing `front` still calls `<launch_with> --front <tty>` (existing behaviour).
- [ ] **Step 2:** run → FAIL.
- [ ] **Step 3:** implement; `serve::front` passes the status's `term_program`.
- [ ] **Step 4:** `cargo test -p rapp-term`, `cargo test --workspace --no-fail-fast` (protocol/testkit users of `Status`), clippy clean.
- [ ] **Step 5: Commit** `feat(term): bring Ghostty tabs to the front`.

### Task 5: GUI wording names the app

**Files:**
- Modify: `gui/lib/ui/main_state.dart` (`isConsentAsk`, `newTermWords`, `localTermWords`, `localConsentWords`)
- Test: `gui/test/ui/overview_test.dart`, `gui/test/ui/wait_card_test.dart` (add cases; existing Terminal cases unchanged)

**Interfaces:**
- Produces: `static String? consentApp(String message)` — the app named after `whether rApp may control ` or `allow rApp to control ` (first word), `null` when neither; label `终端` for `Terminal`, the name itself otherwise.

- [ ] **Step 1: Failing tests:**
  - `MainState.isConsentAsk(GHOSTTY_ASKING text)` is true.
  - `newTermWords(HubException(<GHOSTTY_ASKING>))` contains `「“rApp”想要控制“Ghostty”」` and does **not** contain `可能连着两个`.
  - `newTermWords(HubException(<GHOSTTY_NO_ANSWER>))` contains `「Ghostty」没有回应`.
  - `newTermWords(HubException(<GHOSTTY_DENIED>))` contains `系统设置 › 隐私与安全性 › 自动化` and `Ghostty`.
  - Every existing Terminal expectation still passes unchanged.
- [ ] **Step 2:** `flutter test test/ui/overview_test.dart test/ui/wait_card_test.dart` → FAIL (flutter at `~/development/flutter/bin`).
- [ ] **Step 3:** implement. Words for Ghostty:
  - asking: `被控 Mac 上弹出了授权框「“rApp”想要控制“Ghostty”」：请在那台 Mac 上点「允许」，点完再新建`
  - no answer: `被控 Mac 上的「Ghostty」没有回应：请在那台 Mac 上看看是否弹出了「允许 rApp 控制“Ghostty”」，点「好」后再新建`
  - denied: `被控 Mac 不允许 rApp 控制「Ghostty」：到那台 Mac 的「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「Ghostty」`
  - local (this machine) variants drop 「被控 Mac 上」/「那台 Mac」 like the Terminal ones do. Front-denied wording (`termFrontDenied`) becomes `没有控制终端 app 的权限：到「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「终端」或「Ghostty」` (the code does not say which app).
- [ ] **Step 4:** `flutter analyze` clean; the two test files pass; `flutter test` full run shows only the known pre-existing failures (2 in `test/embed/linux_detach_test.dart`; `android_update_test` / `input_recorder_test` flakes pass alone).
- [ ] **Step 5: Commit** `feat(gui): consent and failure words name Ghostty`.

### Task 6: Smoke test on this Mac + todo checks

**Files:**
- Modify: `tasks/todo.md` (new section 「Ghostty 文本终端实机检查」 with spec §7 items 1–7)

- [ ] **Step 1:** `cargo build -p rapp-term`; start a throwaway `rapp-term serve` against a temp dir the way `rust/testkit/tests/term.rs` does (or the serve tests' helper), send `{"op":"open","app":"Ghostty"}` twice and a `front` for the first id; confirm with `osascript` that Ghostty has one window with two tabs and that the first tab's tty is focused. Quit by closing those tabs (no Ghostty quit dialog). Record what happened in the report; if the throwaway serve cannot be driven without the full service, say so and leave it to the real-machine list.
- [ ] **Step 2:** write the todo section.
- [ ] **Step 3: Commit** `docs(todo): Ghostty text terminal real-machine checks`.
