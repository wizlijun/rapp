# 在哪看到就在哪答 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A rApp card (a Host's send/open waiting for a person) shows as a line in the terminal window it concerns and is answered there with y/n; the desktop 「需要你」 row answers cards and harness confirm boxes with 「允许这一次」/「拒绝」.

**Architecture:** rapp-term serve already keeps cards (`serve/gate.rs`) and talks to each terminal's holder over its local socket (`pty/local.rs` ops `status`/`reply`/`say`…, handled in `pty/holder.rs` ~1478). A new holder op `card` shows or clears the line; the holder's own window keyboard (`pump_keyboard`, the window's stdin) is the only place y/n are taken from, and the holder reports the answer in its `Status`; serve's existing card sweep (`sweep_cards`) picks it up and settles the card as a person's answer. The desktop row reuses the phone's reply logic (`phone/reply_model.dart`) so both send the same keys.

**Tech Stack:** Rust (rapp-term, rapp-net, rapp-service), Flutter/Dart (gui).

**Spec:** `docs/superpowers/specs/2026-12-10-rapp-answer-in-place-design.md` (with exec-permission specs `2026-12-09-rapp-exec-permission-design.md`, `2026-12-10-rapp-exec-permission-p2-design.md`).

## Global Constraints

- Only keys read from the holder's own window stdin answer a card. Bytes from `rapp term send`, viewers, the phone's 直打 or the hub never do. Terminal reports (`reports::only_reports`) never do.
- y = 允许这一次, n = 拒绝 (no words). Keys within 500 ms of the line appearing are not taken as an answer (they go on as ordinary typing). Any other key: as today (to the program, and the card goes void because input changed).
- A swallowed y/n must not count as input (`note_input`/`hear` not called), so the card is not voided by it.
- Line text, exact: `rApp：<caller> 想在这里运行 <text> —— 按 y 允许这一次，按 n 拒绝（手机、电脑「需要你」里也能答）`; an always-asked card adds `（永远要问：<never_label>）` right after `<text>`. For an `open` card shown in the caller's window: `rApp：<caller> 想开新终端 <name> 运行 <text> —— 按 y …` (same tail).
- The line is drawn on the window's last row, reverse video, cut to the window width by display width (CJK = 2). Redrawn after program output while the card waits; on clear, the last row is repainted from the emulator. Title `rApp 等你允许` while it waits (then the program's own title back); one BEL when it appears.
- Window chosen: the card's target terminal when it is a live terminal of this device with a tty; else the caller's terminal when the caller is a terminal of this device; else none.
- Audit of a window answer: `who: person`, `device`: this device, new optional field `at: "window"` (`via` keeps naming the gate). Ruling: the design said `via: window`; `via` already means which gate, so `at` is used and the design is updated.
- Window part is `#[cfg(unix)]` only (Windows holder later, todo). No `cfg(windows)` code is changed.
- Desktop row text for a rApp card: `<by> 想在 <title> 运行 <text> · 要你允许`; buttons and keys come from the phone's reply model, never a second table. A Codex box whose command was not read gets only 「拒绝」, as on the phone. 「打开」 stays.
- Shared Mac: `nice -n 19`, `CARGO_BUILD_JOBS=2`. Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- A Host sending `y` with `rapp term send <target> y` while the line shows: the card stays waiting (send of y is itself gated or typed into the program, never an answer).
- A full-screen TUI (Claude Code in the alternate screen) redraws constantly: the line keeps coming back and the TUI's last row is whole again after the card ends.
- The window is narrower than the line: cut by display width, no wrap onto a second row, no half CJK char.
- Two cards in a row on the same window (answer the first, a second comes): the second line shows; a stale answer (old seq) is ignored.
- A card that goes void/expired/answered on the phone: the window line goes away within one sweep.

---

### Task 1: Holder shows the line and takes y/n from its own window (rapp-term, unix)

**Files:**
- Modify: `rust/term/src/pty/local.rs` (op `card`, `Status.answer`), `rust/term/src/pty/mod.rs` (`Shared` fields), `rust/term/src/pty/holder.rs` (op handler ~1478, `pump_keyboard` ~1420, output pump redraw)
- Create: `rust/term/src/pty/window_card.rs` (pure functions + tests)

**Interfaces:**
- Produces: `pub struct WindowCard { pub seq: u64, pub line: String }` (Serialize/Deserialize) and `pub struct WindowAnswer { pub seq: u64, pub allow: bool }` in `pty/window_card.rs`; `pub async fn card(path: &Path, token: &str, card: Option<&WindowCard>) -> Result<(), Probe>` in `pty/local.rs` sending `{"op":"card","v":2,"card":<WindowCard|null>}`; `Status.answer: Option<WindowAnswer>` (serde default, skip when none).
- Holder keeps the answer in its status until a `card` op with a different seq or `null` arrives.

- [ ] **Step 1: Failing tests in `window_card.rs`**
  - `banner_is_cut_by_display_width`: `banner("rApp：Host 想在这里运行 ls —— 按 y…", 20, 24)` contains `\x1b7`, `\x1b[24;1H`, `\x1b[7m`, `\x1b8`; the visible text is at most 20 columns and never splits a CJK char.
  - `window_keys_take_y_and_n_only_after_half_a_second`: with a card `seq 4` shown at t=0: `take(b"y", t=600)` → `Taken(WindowAnswer{seq:4, allow:true})`; `take(b"n", 600)` → allow false; `take(b"y", 300)` → `Pass`; `take(b"x", 600)` → `Pass`; `take(b"yy", 600)` → `Pass` (only a lone key); no card → `Pass`; a terminal report (`\x1b[I`) → `Pass`.
- [ ] **Step 2: Run** `cargo test -p rapp-term --lib window_card` → FAIL (not defined).
- [ ] **Step 3: Implement** `banner(line:&str, cols:u16, rows:u16)->Vec<u8>`, `enum Take { Pass, Taken(WindowAnswer) }`, `take(card:Option<&(WindowCard,u64 /*shown ms*/)>, bytes:&[u8], now_ms:u64)->Take`. Upper-case Y/N count too.
- [ ] **Step 4: Wire the holder** (unix): op `card` stores `Some((card, now_ms))`/`None` in a new `Shared.window_card`, draws the banner (+ title OSC 2 `rApp 等你允许`, one BEL) or clears it (repaint last row from the emulator, put the program's own title back from `Shared.title`); `pump_keyboard` calls `take` first: `Taken` → store `Shared.window_answer`, clear the banner, bump `dirty`, do NOT send to the pty, do NOT `hear`/`note_input`; the output pump redraws the banner after each chunk while a card waits; `status` reports `answer`.
- [ ] **Step 5: Holder test** (in holder tests, the way existing ones drive a run): after op `card` the status has no answer; feeding the window-keyboard path with `y` after 500 ms gives `answer {seq, allow:true}` and the program received nothing; sending `y` through the `reply`/input path gives no answer. If the window stdin cannot be driven in tests, test through the function `pump_keyboard` is refactored to call per chunk.
- [ ] **Step 6: Run** `cargo test -p rapp-term --lib` and `cargo clippy -p rapp-term --all-targets -- -D warnings` → pass.
- [ ] **Step 7: Commit** `feat(term): 终端窗口里显示 rApp 卡片，窗口自己的键盘按 y/n 答`

### Task 2: Serve shows cards in the right window and settles window answers (rapp-term, rapp-net)

**Files:**
- Modify: `rust/term/src/serve/gate.rs` (`Card.window: Option<String>`), `rust/term/src/serve/commands/gated.rs` (put/settle/sweep), `rust/net/src/audit.rs` (`Line.at`), `rust/term/tests/serve.rs`

**Interfaces:**
- Consumes: Task 1's `local::card`, `WindowCard`, `Status.answer`.
- Produces: `audit::Line.at: Option<String>` (serde skip when none), value `"window"`.

- [ ] **Step 1: Failing tests**
  - unit (`gated.rs` or `gate.rs`): `window_line_text` gives the exact strings of the Global Constraints for a send card, an always-asked card and an open card.
  - unit: `a_window_answer_settles_only_its_card`: a sweep with a live status whose `answer {seq: card.seq, allow: true}` comes from the card's `window` → `Allowed`; same with the wrong seq, or from another terminal → still waiting; `allow:false` → `Denied(None)`.
  - `tests/serve.rs` `a_card_reaches_the_targets_window` (if the test harness has holders with windows) else a unit test that the chosen window is target → caller → none per Global Constraints.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement**: when a card is put, choose the window, remember it in `Card.window`, send `local::card(Some)`; whenever a card leaves waiting (any outcome, any path: person reply, window, void, expired), send `local::card(None)` to its window (errors ignored). In `sweep_cards`, before voiding, apply window answers exactly as a person's reply from this device is applied (same code path as `Rapp-Allow-Once`/`Rapp-Deny`), with audit `who: person`, `device: here`, `at: "window"`.
- [ ] **Step 4: Run** `cargo test -p rapp-net -p rapp-term`, clippy for both → pass.
- [ ] **Step 5: Commit** `feat(term): 卡片送到对应终端窗口，窗口里按的 y/n 当人的答复`

### Task 3: Desktop 「需要你」 answers in the row (gui)

**Files:**
- Modify: `gui/lib/phone/reply_model.dart` (extract a row-level builder), `gui/lib/ui/needs_you.dart` (`_button` ~239), `gui/lib/ui/main_state.dart` (terminal NeedItem text ~2745 and ~2788)
- Test: `gui/test/needs_you_answer_test.dart` (new), existing `gui/test/phone` stay green

**Interfaces:**
- Produces: `CardReply replyOfRow(ReplyTarget target, TermRow row, {required bool deviceReply})` in `reply_model.dart`; `replyOf` calls it.

- [ ] **Step 1: Failing tests**
  - a row whose TermRow has a rApp `card` (by `zsh-11`, text `ls`) shows text `zsh-11 想在 <title> 运行 ls · 要你允许` and buttons 「允许这一次」「拒绝」「打开」; tapping 「允许这一次」 calls `hub.replyTerm(device, term, seq: <ps.seq>, keys: ['Rapp-Allow-Once'])`; 「拒绝」 sends `['Rapp-Deny']`.
  - a Claude Code permission row: 「允许这一次」 sends the same keys the phone's allow button sends (assert against `replyOfRow(...).allow`).
  - a Codex row without a read command: only 「拒绝」 and 「打开」.
  - a row without a TermRow (device list not loaded): only 「打开」, as today.
- [ ] **Step 2: Run** `flutter test test/needs_you_answer_test.dart` → FAIL.
- [ ] **Step 3: Implement**; a refusal from `replyTerm` (`changed`, `typed`…) shows as a short SnackBar-free inline word the row already supports, or is ignored (the row leaves on its own when the card goes).
- [ ] **Step 4: Run** `flutter analyze`, `flutter test test/needs_you_answer_test.dart test/phone test/trust_model_test.dart` → pass.
- [ ] **Step 5: Commit** `feat(gui): 电脑「需要你」直接答确认：允许这一次 / 拒绝`

### Task 4: Host osascript warning, docs, merge

**Files:**
- Modify: `rust/service/src/host/component.rs` (start checks), `docs/superpowers/specs/2026-12-10-rapp-answer-in-place-design.md` (`at` ruling, what was decided while building), `tasks/todo.md`

- [ ] **Step 1: Failing test** in component.rs: a Claude Code Host dir whose `.claude/settings.json` deny list has no `Bash(osascript *)` gives a warning in the component status (word: `建议在 Host 的拒绝名单里加 Bash(osascript *)`) and still starts; with it, no warning. Non-Claude hosts: no warning.
- [ ] **Step 2: Implement**, run `cargo test -p rapp-service host::` → pass.
- [ ] **Step 3:** Update the design doc (§ 做法 1 审计 → `at: window`; a 「做完时定下的」 list) and add the design's 6 real-machine checks to `tasks/todo.md` plus 「Windows 的窗口提示行」 as a todo.
- [ ] **Step 4:** Full gates for touched crates: `cargo test -p rapp-net -p rapp-term -p rapp-service`, clippy `-D warnings` on them, `flutter analyze`, the gui tests above.
- [ ] **Step 5: Commit** `docs: 在哪看到就在哪答——做完时定下的、实机检查`
