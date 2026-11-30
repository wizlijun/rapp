# 文本终端双指滚动看历史 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 普通屏幕上双指拖动跟手、有惯性、看历史时画面冻结、内容和设备一致；全屏程序里双指/触控板/滚轮让程序自己滚。

**Architecture:** A 端（`rust/term`）给历史加代号 `hgen`（`CSI 3 J`、改尺寸、仿真器重建时 +1），屏幕和历史回复都带上；新增 B→A 的 `wheel` 消息，由 A 按程序的鼠标模式编码。B 端（`gui/lib/term`）的 `TermModel` 跟代号丢缓存，并在 `offset > 0` 时切到一份冻结的「阅读视图」；`TouchGestures` 给双指滚动加松手速度，`TermStage` 用它甩惯性；全屏时把像素位移攒成格发 `wheel`。

**Tech Stack:** Rust（alacritty_terminal 0.25.1、serde、tokio），Flutter/Dart（flutter_test）。

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-term-scroll-design.md`

## Global Constraints

- term 协议 `PROTO` 2 → 3；`hgen` 字段在 Rust 上 `#[serde(default)]`，Dart 上可空（读不到 = 不知道，走老办法）。
- `wheel` 消息：`{"t":"wheel","pane":…,"x":列,"y":行,"lines":n}`，`n>0` 往上；B 只在 `m.alt` 为真且 hello 的 `v >= 3` 时发；A 一条最多 ±50 格。
- `wheel` 不算用户输入：不走 `view.rs` 的 `input()`，不调 `fit.input`、`note_input`，serve 的 `to_run` 不算活动。
- 惯性摩擦系数 0.135（和触控板同一个值）。
- 提示条文字一字不差：「正在看历史 · 回到最新」「有新输出 · 回到最新」「已到最早 · 回到最新」。
- 不改单指手势、捏合、右键（T8）、PgUp/PgDn 的现有行为。
- 不碰 `cfg(windows)` 里的代码（否则要过 Windows 门禁）。
- 功能 session 规矩：不改版本号、不打 tag、不 `git push`、不动 `website/releases.json`；完成后只合并到本机 `main`。
- flutter 在 `~/development/flutter/bin/flutter`（不在 PATH）；跑完把 `gui/pubspec.lock` 的改动还原。
- 改了协议字段，Rust 用 `cargo test --workspace` 验（testkit 里也有 term 消息）。

## Review Focus

1. **`CSI 3 J` 在同步更新里（`CSI ? 2026 h … l`）**：字节扫到时还没真正生效，`hgen` 必须等它生效（同步结束或 `tick` 超时放出）后才加 1，否则 B 会按新代号取到旧历史。→ Task 1 测试 `clear_inside_a_sync_update_bumps_when_applied`。
2. **换代时有历史请求在路上**：旧代的回复被丢后，`_inFlight` 要清掉，下一次 `wantHistory` 照样能发，不能卡死。→ Task 2 测试 `a reply of an old generation is dropped and the next batch is asked for`。
3. **历史满了（`hist == limit`）还在看历史**：新输出把最旧的行挤掉，D 变大、`scrollMax` 变小，`offset` 要夹进范围，`lineAt` 不越界。→ Task 3 测试 `reading at a full history clamps to what is left`。
4. **看历史时程序进了全屏**（比如在 shell 里看历史时另一个窗口起了 vim）：退出看历史，提示条消失，不留冻结画面。→ Task 3 测试 `the alternate screen ends reading`。
5. **双指一根一根抬起、最后一批移动还没发出去就抬手**：`scrollEnd` 只在最后一根手指抬起时发一次，而且排在最后一次 `scroll` 之后。→ Task 4 测试 `scrollEnd comes once, after the last scroll, when the last finger lifts`。

---

### Task 0: 在仿真器层面确认「清了又重打，`hist` 差不多」

规格 §8 第 0 步要求先确认 §1 第 2 条。真机部分放进最后的验收清单（第 4 条）；这里先用仿真器把推断钉住，留作回归测试。

**Files:**
- Test: `rust/term/src/pty/grid.rs`（`mod tests`）

- [ ] **Step 1: 写测试 `clear_and_reprint_keeps_history_size_but_changes_rows`**

`Emu::new(20, 3)`；feed `"l1\r\nl2\r\n…l10\r\n"`（10 行），记下 `screen().hist`（记作 h0）和 `history(0, 1).lines`；再在**同一次** `feed` 里送 `"\x1b[2J\x1b[3J\x1b[H"` 加上 `"m1\r\n…m10\r\n"`。断言：新的 `hist` 与 h0 相差不超过 3（B 端算出的 `d` 很小），并且 `history(0, 1).lines` 与之前不同。

- [ ] **Step 2: 跑**

Run: `cd rust && cargo test -p rapp-term clear_and_reprint_keeps_history_size_but_changes_rows`
Expected: PASS。PASS 就说明推断在仿真器上成立；FAIL 就停下来，把实际的 `hist` 值报给用户。规格说 hgen 无论如何都做，但要另找错位的原因。

- [ ] **Step 3: Commit**

```bash
git add rust/term/src/pty/grid.rs
git commit -m "test(term): 清屏后重打，历史行数几乎不变但内容换了"
```

---

### Task 1: A 端历史代号 `hgen`，协议 v3

**Files:**
- Modify: `rust/term/src/pty/grid.rs`（`Emu`）
- Modify: `rust/term/src/screen.rs`（`Screen` 加 `hgen`）
- Modify: `rust/term/src/wire.rs`（`HistoryRows` 加 `hgen`，`history_msg` 带上）
- Modify: `rust/term/src/proto.rs`（`PROTO = 3`，`Out::Screen`/`Out::History` 加 `hgen`，`screen_msgs` 填上）
- Modify: `rust/term/src/pty/holder.rs:966-985`（`guarded` 重建仿真器时代号接着加）
- Modify: 编译不过的 `Out::Screen {…}` / `Frame {…}` 构造处（`sender.rs`、`proto.rs` 的测试、testkit）

**Interfaces:**
- Produces:
  - `Emu::hgen(&self) -> u32`
  - `Emu::reborn(&self) -> Emu`：同尺寸的新仿真器，代号是当前的 +1（`guarded` 用它代替 `Emu::new(cols, rows)`，但 `fresh` 指定了尺寸时用那个尺寸，可以做成 `Emu::reborn(&self, cols, rows)`）
  - `Screen.hgen: u32`、`HistoryRows.hgen: u32`
  - `Out::Screen { …, hgen: u32 }`、`Out::History { …, hgen: u32 }`，都 `#[serde(default)]`，序列化名 `hgen`
  - `proto::PROTO == 3`

- [ ] **Step 1: 写 grid.rs 里的失败测试**

- `a_clear_of_history_bumps_hgen`：feed 10 行使历史非空，`hgen()` 为 0；feed `"\x1b[3J"` 后为 1。
- `a_clear_split_across_feeds_bumps_hgen`：分两次 feed `"\x1b["` 和 `"3J"`，结果为 1。
- `clear_and_reprint_in_one_feed_bumps_hgen`：Task 0 的同一次 feed，结果为 1。
- `a_clear_of_empty_history_keeps_hgen`：新 `Emu` 直接 feed `"\x1b[3J"`，结果仍为 0（B 没缓存过任何行）。
- `clear_inside_a_sync_update_bumps_when_applied`：先有历史，feed `"\x1b[?2026h\x1b[3J"`，此时 `sync_pending()` 为真、`hgen()` 仍为 0；再 feed `"\x1b[?2026l"`，变为 1。
- `resize_bumps_hgen`：`resize(30, 3)` 后加 1。
- `reborn_continues_hgen`：`hgen` 为 2 的仿真器 `reborn` 出来是 3。
- `screen_and_history_carry_hgen`：一次 `3J` 之后，`screen().hgen == 1`，`history(0, 5).hgen == 1`。

- [ ] **Step 2: 跑，确认失败**

Run: `cd rust && cargo test -p rapp-term hgen`
Expected: 编译失败（`hgen` 不存在）

- [ ] **Step 3: 在 `Emu` 里实现**

- 字段 `hgen: u32`，`clear_seen: bool`，`tail: u8`（`CSI 3 J` 识别到第几个字节：`ESC` `[` `3` `J`，被切开时接着认）。
- `feed`：交给 `parser` 之前先记下 `had = history_size() > 0`；扫字节，认出完整的 `ESC [ 3 J` 并且 `had` 为真时，置 `clear_seen`。交给 `parser` 之后，如果 `clear_seen && !sync_pending()`，就 `hgen += 1` 并清掉 `clear_seen`。
- `tick`：`stop_sync` 之后做同样的检查。
- `resize`：`hgen += 1`。
- 用 `wrapping_add`。

- [ ] **Step 4: 把 `hgen` 带进 `Screen`、`HistoryRows`、`Out::Screen`、`Out::History`；`PROTO` 改成 3；`guarded` 改用 `reborn`**

`screen_msgs` 的每一片都带同一个 `hgen`。`history_msg` 的两个分支（截断的、不截断的）都带上。

- [ ] **Step 5: 写 sender/proto 的测试**

- `sender.rs`：`a_new_hgen_alone_sends_a_screen`。同样的行只改 `hgen`，ack 之后 `offer` 出一条 `Out::Screen`，带新 `hgen`，`lines` 为空（`Frame` 的 `PartialEq` 自动含 `hgen`，这条测试确认它会发出去）。
- `proto.rs`：`hgen_is_on_the_wire_and_defaults_to_zero`。编码 `Out::Screen` 的 JSON 里有 `"hgen":1`；解码一条不带 `hgen` 的 `History` JSON 得到 0。

- [ ] **Step 6: 全 workspace 编译并跑测试**

Run: `cd rust && cargo test --workspace --no-fail-fast 2>&1 | tail -30`
Expected: 全部 PASS（testkit 里的构造处已补字段）

- [ ] **Step 7: Commit**

```bash
git add rust/
git commit -m "feat(term): 历史代号 hgen，清历史/改尺寸/重建时换代，协议 v3"
```

---

### Task 2: B 端读 `hgen`，换代丢缓存、丢旧代回复

**Files:**
- Modify: `gui/lib/term/term_wire.dart`（`TermScreen.hgen`、`TermHistory.hgen`，`_parse` 用 `_opt`）
- Modify: `gui/lib/term/term_model.dart`
- Test: `gui/test/term/term_wire_test.dart`、`gui/test/term/term_model_test.dart`（`scr`/`scrRows` 加 `int? hgen` 参数）

**Interfaces:**
- Consumes: Task 1 的线上字段 `hgen`
- Produces:
  - `TermScreen.hgen: int?`、`TermHistory.hgen: int?`（构造参数 `hgen`，可选）
  - `TermModel.hgen: int?`（最近一屏的代号）

- [ ] **Step 1: 写失败测试**

`term_wire_test.dart`：
- `screen and history read hgen, absent is null`。

`term_model_test.dart`：
- `a new generation drops the cached history`：先 `hist: 10, hgen: 0`，`applyHistory` 填进 3 行；再来一屏 `hist: 10, hgen: 1`，断言 `lineAt(-1)` 为 null，`historyTop` 为 false，`wantHistory()` 返回 `(before: 0, …)`。
- `a reply of an old generation is dropped and the next batch is asked for`：`hgen: 0` 时 `wantHistory()` 发出请求；来一屏 `hgen: 1`；再来 `TermHistory(hgen: 0, …)`。断言没写进缓存（`lineAt(-1)` 为 null），`wantHistory()` 不为 null。
- `without hgen nothing changes`：老设备（`hgen` 都是 null），现有测试照常通过，不另写断言。

- [ ] **Step 2: 跑，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/term/term_wire_test.dart test/term/term_model_test.dart`
Expected: FAIL（没有 `hgen` 参数）

- [ ] **Step 3: 实现**

- `_commit`：`m.hgen != null && hgen != null && m.hgen != hgen` 且不是 `resized` 的情况下，调 `_clearHistory()`，并且 `d = 0`（这时 Task 3 会把它改成看历史时交给阅读视图）。最后 `hgen = m.hgen`。
- `applyHistory`：`m.hgen != null && hgen != null && m.hgen != hgen` 时，清 `_inFlight`/`_dropNext`、通知监听者，然后返回。
- 换代时 `_clearHistory` 已经会把在路上的请求标成丢弃，这条不用另写。

- [ ] **Step 4: 跑，确认通过**

Run: 同 Step 2
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/lib/term/term_wire.dart gui/lib/term/term_model.dart gui/test/term/
git commit -m "feat(term): B 端跟历史代号走，换代丢缓存和旧代回复"
```

---

### Task 3: 阅读视图：看历史时冻结画面

**Files:**
- Modify: `gui/lib/term/term_model.dart`
- Test: `gui/test/term/term_model_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `TermModel.hgen` 和换代判断
- Produces（Task 5 用）:
  - `bool get reading`：正在看历史（有阅读视图）
  - `bool get atEarliest`：在看历史，`offset >= scrollMax`，而且再往上也没有了（同代时是 `historyTop`，或者 `hist` 已知且全取到了；换过代时总是真）
  - `lineAt(y)`、`wrappedAt(y)`、`scrollMax`、`wantHistory()` 在看历史时都按阅读视图算
  - `onShift(d)`：看历史期间不调；回到最新时，如果没换代且 D > 0，调一次 `onShift(D)`

阅读视图（私有类，例如 `_Reading`）存这些：进入时的 `_screen` 和 `_wrapped`（快照），同代里累计的 `d`（D），换代后接手的旧缓存（`List<TermLine?>`、`List<bool>`，从旧下标 D 开始截出来；没换代时为 null）。

行的对应关系：
- 阅读视图的 y ≥ 0 → 快照第 y 行。
- y < 0，i = −1 − y：
  - 没换代 → 模型 `_hist[i + D]`；
  - 换代后 → 旧缓存第 i 行。

`scrollMax`：
- 没换代：`hist` 已知时是 `max(0, hist − D)`；老设备用现有算法（`_hist.length + (historyTop ? 0 : 1)`）再减 D。
- 换代后：旧缓存从下往上连续取到的行数（遇到第一个 null 就停）。【计划里定的：中间没取到的行永远看不到，就不算在可滚范围里。】

- [ ] **Step 1: 改写两条现有测试，写新测试**

改写：
- `new output does not move the view while reading history`：`scrollBy(5)` 后来一屏推进 1 行。断言 `(m.offset, m.newOutput) == (5.0, true)`，`lineAt(0)?.text == '1'`（快照没换），`lineAt(-1)` 等于进入前的 `lineAt(-1)`。
- `a full history still shifts by the overlap`：断言 `shifts` 为空（看历史期间不调），`offset` 仍是 10，`lineAt(-2)`/`lineAt(-1)` 和进入前一样。之后 `toBottom()`，`shifts == [2]`。

新增：
- `scrolling up from the bottom freezes the screen rows`：进入后来新屏，`lineAt(0..rows-1)` 仍是旧文字，`m.screen` 已是新屏。
- `reading history rows are offset by the shift since entering`：进入后推进 d=2；断言 `lineAt(-1)` 是 `_hist` 里原来那一行，`wantHistory()` 的 `before` 是阅读视图下标 + 2。
- `back at the bottom shows the latest`：`scrollBy(-offset)` 到 0 后，`reading` 为 false，`lineAt(0)` 是最新屏的行，`newOutput` 为 false。
- `a resize ends reading`：看历史时来一屏换了 `cols`，断言 `reading == false`，`offset == 0`。
- `the alternate screen ends reading`：看历史时来一屏 `alt: true`，断言 `reading == false`，`offset == 0`。
- `a new generation while reading keeps the cached rows and stops at them`：
  - 已缓存 5 行，`scrollBy(3)`；来一屏 `hgen` 变了。
  - 断言 `reading` 仍为真，`lineAt(-1..-5)` 还是那 5 行，`scrollMax == 5`。
  - `scrollBy(100)` 后 `offset == 5`，`atEarliest` 为真，`wantHistory()` 为 null（新代的屏幕不在视野里）。
  - `toBottom()` 之后 `lineAt(-1)` 为 null（旧代缓存丢了），`onShift` 没被调。
- `reading at a full history clamps to what is left`：
  - `hist == limit == 20`，`scrollBy(20)`；
  - 来一屏，按重叠算出 d=3；
  - 断言 `scrollMax == 17`，`offset == 17`，`lineAt(-17)` 不抛异常。
- `prefetch asks a screen ahead`：`rows: 10`，`hist: 2000`，已缓存 25 行，`offset = 10`（`scrollBy`）。断言 `wantHistory()` 不为 null，`before == 25`。现在的规则是 `_hist.length < offset + rows`，即 25 < 20，不会取；新规则是 `< offset + 2 * rows`，即 25 < 30，会取。
- `atEarliest is false at the bottom and before the top is known`：两种情况各断言一次。

- [ ] **Step 2: 跑，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/term/term_model_test.dart`
Expected: 新测试和改写的两条 FAIL

- [ ] **Step 3: 实现**

- 进入：`scrollBy` 让 `offset` 从 0 变成 > 0 时建阅读视图。
- 退出：`scrollBy` 到 0、`toBottom()`、`_clearHistory()`（改尺寸、`expect` 换 pane）都会退出。
- 程序进了全屏（`m.alt` 为真）：退出并让 `offset = 0`。
- `_commit` 看历史时：
  - 同代：D += d，不动 `offset`，只夹进新的 `scrollMax`；
  - 屏幕有变化就置 `newOutput`；
  - 不调 `onShift`。
- 看历史时换代：
  - 把 `_hist`/`_histWrap` 从下标 D 起截给阅读视图；
  - 用一个不归零 `offset` 的清法清掉模型自己的缓存，例如给 `_clearHistory` 加参数 `{bool keepView = false}`；
  - 阅读视图从此不再加 D。
- `wantHistory()` 看历史时：
  - 换过代的返回 null；
  - 没换代的把 `lo`/`hi` 和顶上的判断都按 +D 换算；
  - 不看历史时也用新的一屏预取规则。

- [ ] **Step 4: 跑全部 term 测试**

Run: `cd gui && ~/development/flutter/bin/flutter test test/term/`
Expected: PASS（`term_stage_test.dart` 里如果有依赖 `offset += d` 的测试，按新行为改写断言，并在提交信息里列出来）

- [ ] **Step 5: Commit**

```bash
git add gui/lib/term/term_model.dart gui/test/term/
git commit -m "feat(term): 看历史时冻结画面（阅读视图），提前一屏取历史"
```

---

### Task 4: 双指滚动松手带速度

**Files:**
- Modify: `gui/lib/embed/touch_gestures.dart`
- Modify: `gui/lib/embed/picture.dart`（`_PictureState` 实现空的 `scrollEnd`）
- Modify: `gui/lib/term/term_stage.dart`（先实现一个空的 `scrollEnd`，Task 5 再填）
- Test: `gui/test/embed/touch_gestures_test.dart`（`_Sink` 记录 `scrollEnd`）

**Interfaces:**
- Produces: `TouchSink.scrollEnd(Offset velocity)`，两指中心的速度，单位逻辑像素/秒，方向和 `scroll` 的 `delta` 一致；只在判定为滚动（`_Two.scroll`）的手势最后一根手指抬起时调一次；捏合、右键、没判定的手势不调。`PointerCancelEvent` 结束时调 `scrollEnd(Offset.zero)`。

- [ ] **Step 1: 写失败测试**

- `a two-finger scroll ends with its velocity`：两指 100ms 内一起下移 60px，然后抬起。断言 `calls` 最后一条是 `scrollEnd`，dy > 0。
- `scrollEnd comes once, after the last scroll, when the last finger lifts`：两指下移后先抬一根，剩下那根再移，再抬。断言 `scrollEnd` 只出现一次，位置在最后一条 `scroll` 之后。同一批里先 move 再 up（还没到 microtask），也是先 `scroll` 后 `scrollEnd`。
- `a pinch and a right tap have no scrollEnd`。
- `a cancelled scroll ends with zero velocity`。

- [ ] **Step 2: 跑，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/touch_gestures_test.dart`
Expected: FAIL（`scrollEnd` 不存在）

- [ ] **Step 3: 实现**

- 判定成滚动时新建 `VelocityTracker.withKind(PointerDeviceKind.touch)`；
- 每次 `_twoMove` 把 delta 累计成一条路径（不用 `_centre`，免得抬起一根手指时中心跳），用事件时间戳 `addPosition`；
- `up()` 里 `_touches` 变空、手势是滚动时：
  - 有没发出的 `_scrollPending` 就先发出去；
  - 然后 `sink.scrollEnd(...)`；
- `reset()` 丢掉 tracker。

- [ ] **Step 4: 跑，确认通过**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/ test/term/`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/lib/embed/touch_gestures.dart gui/lib/embed/picture.dart gui/lib/term/term_stage.dart gui/test/embed/touch_gestures_test.dart
git commit -m "feat(gestures): 双指滚动松手时带上速度"
```

---

### Task 5: 舞台：触摸惯性、提示条、看历史时不画光标

**Files:**
- Modify: `gui/lib/term/term_stage.dart`（`scrollEnd`、提示条 ~1146）
- Modify: `gui/lib/term/term_painter.dart:243` 附近（光标和 K6 省略号）
- Test: `gui/test/term/term_stage_test.dart`

**Interfaces:**
- Consumes: Task 3 的 `reading`、`atEarliest`；Task 4 的 `scrollEnd(Offset velocity)`

- [ ] **Step 1: 写失败测试**（放在现有 `onIOS` 双指那一组）

- `a two-finger flick keeps scrolling after the fingers lift`：两指快速下移后抬起，`pump` 几帧（例如 `pump(Duration(milliseconds: 100))` 三次）。断言 `model.offset` 比抬手时大。
- `a finger landing stops the flick`：甩出去后单指按下，再 `pump`，`offset` 不再变。
- `at the top the pill says 已到最早`：已到 `historyTop` 并滚到顶，`find.text('已到最早 · 回到最新')`。
- `while reading the cursor is not drawn`：用 `painter(t)` 的现有测试手段，看历史时不画光标（可以断言 painter 判断光标的条件，或者按现有光标测试的写法）。

- [ ] **Step 2: 跑，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/term/term_stage_test.dart`

- [ ] **Step 3: 实现**

- `scrollEnd`：`v = velocity.dy / _zoomed.cellH`，`|v| < 1` 不甩，否则 `_sim = FrictionSimulation(0.135, m.offset, v)` 并 `_fling.start()`，和 `_onPanEnd` 共用一个小函数。全屏时的分支留给 Task 7。
- 提示条文字：`atEarliest` → 「已到最早 · 回到最新」，否则按现有的 `newOutput` 二选一。
- painter：`m.reading` 时不画光标，也不画 K6 省略号。

- [ ] **Step 4: 跑全部 gui 测试和 analyze**

Run: `cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test`
Expected: 无 issue；PASS

- [ ] **Step 5: Commit**

```bash
git add gui/lib/term/ gui/test/term/
git commit -m "feat(term): 双指惯性、到顶提示、看历史时不画光标"
```

---

### Task 6: A 端 `wheel`

**Files:**
- Modify: `rust/term/src/proto.rs`（`In::Wheel`）
- Modify: `rust/term/src/pty/grid.rs`（`Emu::wheel`）
- Modify: `rust/term/src/pty/view.rs`（`handle`）
- Test: `grid.rs`、`view.rs`、`serve.rs` 的测试模块

**Interfaces:**
- Produces:
  - `In::Wheel { pane: String, x: u16, y: u16, lines: i32 }`，线上 `"t":"wheel"`
  - `Emu::wheel(&self, x: u16, y: u16, lines: i32) -> Vec<u8>`

编码规则（规格 §5.2(6)）：
- `n = lines.clamp(-50, 50)`。
- 鼠标报告打开了（`MOUSE_REPORT_CLICK | MOUSE_DRAG | MOUSE_MOTION` 任一）：
  - 开了 `SGR_MOUSE`：每格一个 `ESC[<64;{x+1};{y+1}M`（往上）或 `ESC[<65;…M`（往下）；
  - 否则用 X10：`ESC [ M`，后面三个字节是 `32+64`（或 `32+65`）、`32+x+1`、`32+y+1`；`x+1` 或 `y+1` 超过 223 就什么都不发。
- 没开鼠标，但 `ALT_SCREEN` 和 `ALTERNATE_SCROLL` 都开着：每格一个 ↑/↓，`APP_CURSOR` 时是 `ESC O A`/`ESC O B`，否则 `ESC [ A`/`ESC [ B`。
- 其他情况：空。

- [ ] **Step 1: 写失败测试**

`grid.rs`：
- `wheel_sgr`：feed `"\x1b[?1000h\x1b[?1006h"`，`wheel(4, 2, 2)` 得到两次 `"\x1b[<64;5;3M"`。
- `wheel_x10`：只开 1000，`wheel(0, 0, -1)` 得到 `b"\x1b[M\x61\x21\x21"`；`wheel(223, 0, 1)` 得到空。
- `wheel_alt_scroll_arrows`：feed `"\x1b[?1049h"`，`wheel(0, 0, 3)` 是三个 `"\x1b[A"`。再 feed `"\x1b[?1h"`，`wheel(0, 0, -1)` 是 `"\x1bOB"`。
- `wheel_main_screen_without_mouse_is_nothing`：新 `Emu`，`wheel(0, 0, 5)` 为空。
- `wheel_clamps_to_fifty`：全屏时 `wheel(0, 0, 80)` 恰好 50 个 `"\x1b[A"`。

`view.rs`（照现有 `viewer(&sh)` / `c.send(json!(…))` 的写法）：
- `a wheel goes to the program and is not input`：
  - 先让仿真器进全屏，发 `{"t":"wheel","pane":PANE,"x":0,"y":0,"lines":2}`；
  - 断言 `shared.input` 收到 `"\x1b[A\x1b[A"`；
  - 断言 `input_at`（或 `note_input` 写的那个值）没变；
  - 断言 `fit` 没换成这个连接（照现有 `fit.input` 的测试看法）。
- `a wheel for another pane is an error`。

`serve.rs`：
- `a wheel is not activity`：照现有 `to_run` 的测试写法，送一条 `wheel`，`inputs` 仍为 0，也没有 `activity` 事件。

- [ ] **Step 2: 跑，确认失败**

Run: `cd rust && cargo test -p rapp-term wheel`

- [ ] **Step 3: 实现**

- `handle` 的 pane 检查加上 `In::Wheel`。
- 分支里锁一下 `emu` 取字节，然后直接 `self.shared.input.send(bytes)`：
  - 失败就 `self.ended()`；
  - 字节为空就什么都不做；
  - 不调 `self.input(...)`。
- `to_run` 的 `matches!` 不改；如果是穷举的 `match`，`Wheel` 归到不计数那一边。

- [ ] **Step 4: 跑全 workspace 和 clippy**

Run: `cd rust && cargo test --workspace --no-fail-fast 2>&1 | tail -20 && cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -5`
Expected: PASS，clippy 无警告

- [ ] **Step 5: Commit**

```bash
git add rust/
git commit -m "feat(term): wheel 消息，按程序的鼠标模式编成滚轮或方向键"
```

---

### Task 7: B 端全屏时发 `wheel`

**Files:**
- Modify: `gui/lib/term/term_wire.dart`（`wheelMsg`）
- Modify: `gui/lib/term/term_session_port.dart`（`wheel`）
- Modify: `gui/test/fakes.dart`（`FakeTermSessionPort.wheel` 记录 `('wheel', {sid, x, y, lines})`）
- Modify: `gui/lib/term/term_stage.dart`
- Test: `gui/test/term/term_wire_test.dart`、`gui/test/term/term_port_send_test.dart`、`gui/test/term/term_stage_test.dart`

**Interfaces:**
- Consumes: Task 6 的线上格式；Task 4/5 的 `scrollEnd` 和惯性
- Produces:
  - `String wheelMsg(String pane, int x, int y, int lines)`
  - `void TermSessionPort.wheel(Object sid, int x, int y, int lines)`：hello `v < 3`、pane 已退出、连接断了、`lines == 0` 时什么都不发

- [ ] **Step 1: 写失败测试**

- `term_wire_test.dart`：`wheelMsg` 的 JSON 等于 `{"t":"wheel","pane":"%1","x":3,"y":4,"lines":-2}`。
- `term_port_send_test.dart`：
  - `a wheel goes out on v3`；
  - `an old device (v2) gets no wheel`（照现有 `sendKeys` 测试的写法造 hello）。
- `term_stage_test.dart`：
  - 改写 `a scroll in the alternate screen does nothing`：改成 `a wheel in the alternate screen goes to the program`。`wheel(t, -3)` 后 `calls` 里有一条 `wheel`，`lines == 3`，`offset` 仍是 0，没有 `term-latest`。
  - `two fingers in the alternate screen send rows, once per frame`：两指在一帧里下移 2.5 个 `cellH`。断言只有一条 `wheel`，`lines == 2`；再移 0.5 个 `cellH` 并 `pump`，断言多一条 `lines == 1`。
  - `the cell under the fingers is where it wheels`：`x/y` 等于两指中心所在格子（夹在屏幕内）。
  - `a flick in the alternate screen keeps sending wheel`。
  - `termPage in the alternate screen` 那条不改（PgUp/PgDn 不变）。

- [ ] **Step 2: 跑，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/term/`

- [ ] **Step 3: 实现**

- `_scroll(double rows, {Offset? at})`：`m.alt` 时不再 return，而是累计。
  - `_wheelAcc += rows`，取整数部分加进 `_wheelLines`，余数留着；
  - `at` 换算成格子，记作 `_wheelAt`（触摸用两指中心，滚轮和触控板用指针位置，惯性沿用最后一次的位置）；
  - `_wheelLines` 非 0 且这一帧还没排过，就 `SchedulerBinding.instance.addPostFrameCallback` 排一次发送，再 `scheduleFrame()`；
  - 回调里发 `widget.port.wheel(sid, x, y, _wheelLines)` 并清零。
- 格子换算：和 `_cellAt` 同一套，但 y 夹在 `0..rows-1`，不进历史。
- 各个入口把位置传进来：触摸 `scroll(centre, delta)`、`_onSignal`（`e.localPosition`）、`_onPanUpdate`。
- 惯性在全屏时：
  - `scrollEnd`/`_onPanEnd` 不再因为 `m.alt` 返回；
  - 改成从虚拟位置 0 起甩（`FrictionSimulation(0.135, 0, v)`），`_tick` 把每帧的增量交给 `_scroll`；
  - 全屏时 `stuck` 判断不适用，只看 `sim.isDone`。
- `_onModel` 的 `if (m.alt) _stopFling()` 改成只在 `alt` 变化的那一刻停，否则全屏的惯性每来一屏就被掐掉。
- 方向：手指往下 = `rows > 0` = 往上看 = `lines > 0`，和普通屏幕一致。

- [ ] **Step 4: 跑全部 gui 测试和 analyze**

Run: `cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test && git checkout -- pubspec.lock 2>/dev/null; true`
Expected: 无 issue；PASS

- [ ] **Step 5: Commit**

```bash
git add gui/lib/term/ gui/test/
git commit -m "feat(term): 全屏程序里双指、触控板、滚轮让程序自己滚"
```

---

### Task 8: 门禁、待办、合并到本机 main

**Files:**
- Modify: `tasks/todo.md`（加一节「文本终端双指滚动」：真机验收 1–8 原样抄规格 §8，再加一条「第 0 步真机确认：Claude 经典界面 `/clear` 后 B 端历史是否错位，A 端 `hist` 前后的值」）

- [ ] **Step 1: 完整门禁**

Run:
```bash
cd rust && cargo test --workspace --no-fail-fast 2>&1 | tail -5 && cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -3
cd ../gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test 2>&1 | tail -3; git checkout -- pubspec.lock 2>/dev/null; true
```
Expected: 全部通过。负载导致的偶发失败就单独重跑并记下来；真失败就停下修。

- [ ] **Step 2: 写 todo，提交**

```bash
git add tasks/todo.md
git commit -m "docs(todo): 文本终端双指滚动的真机验收"
```

- [ ] **Step 3: 合并**（按 CLAUDE.md，不要用管道吞掉合并失败）

```bash
git merge main        # 在 feat/term-scroll 上；有冲突就解决、重跑 Step 1
cd /Users/bruce/git/rapp && git merge --no-ff feat/term-scroll -m "merge: 文本终端双指滚动看历史，全屏程序转发滚轮（feat/term-scroll）"
```
不 push、不改版本号；合并后可以删 worktree 和分支。
