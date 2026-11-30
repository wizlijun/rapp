# 在干活的卡片：底边流光 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A session card whose program is working gets a flowing line along its bottom edge. The line's style shows strain, from the device's 余力. Its speed shows how long the program has been working.

**Architecture:** A new `gui/lib/ui/working_line.dart` holds three things:
- the value type and the tier rules (pure functions);
- the animated line;
- the panting wrapper for the lamp.

`SessionCard` takes an optional `WorkingLine` and draws it. `SessionBlock` and `LocalTerms` compute it from `ps`, the lamp gating and the device's load.

**Tech Stack:** Flutter/Dart. `AnimationController`, `CustomPainter`, flutter_test.

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-card-working-line-design.md`

## Global Constraints

- **Strain tiers** come from 余力 (`DeviceLoad.headroom`):
  - ≥ 50 → 轻松 (`Strain.easy`)
  - 20–49 → 使劲 (`Strain.push`)
  - < 20 → 吃力 (`Strain.hard`)
  - null → 使劲
- **Pace tiers** come from how long it has worked, `now − ps.since` (seconds; `since` is Unix seconds):
  - < 120 s → 2.8 s per trip
  - 120 s to < 900 s → 2.2 s per trip
  - ≥ 900 s → 1.6 s per trip
  - `since == 0` (unknown) → 2.8 s
  - A since in the future → 2.8 s
- **Segment** (width as a fraction of the card, then opacity):
  - 轻松: 0.30, 0.55
  - 使劲: 0.26, 0.70
  - 吃力: 0.28, 0.85
- The segment fades at both ends: a gradient of transparent → `t.on` at 35% → `t.on` at 65% → transparent.
- **Thickness**: 2 px, or 3 px for 吃力.
- **Colour**: `t.on`. There is no track under the line.
- **Motion**:
  - 轻松 moves linearly.
  - 使劲 and 吃力 use the stroke curve from Task 1.
  - The segment travels from fully off the left edge to fully off the right edge.
- **Lamp panting**: 吃力 only. One breath is a third of a trip. The scale goes 1 → 1.22 → 1, peaking at 40% of the breath.
- **Known progress** (`ps.progress` not null): no motion. A solid fill runs from the left to `progress/100` of the width, using the strain's opacity and thickness. At 吃力 the lamp still pants.
- **Reduced motion** (`MediaQuery.disableAnimationsOf`):
  - Unknown progress: a static full-width line at opacity 0.35, thickness by strain.
  - Known progress: the fill as above.
  - The lamp never pants.
- **When it shows**: only when `ps.state == 'working'` and the session is up.
  - For `SessionBlock`, that is the same condition as `_program != null`.
  - For a local term row, that is `!r.dead`.
- **When a tier changes**: a pace change takes effect when the next trip starts, without a jump.
- **What stays the same**:
  - Card height.
  - Semantics: no new spoken text.
  - Lamps, and the meaning of 活动.
  - The phone home page.
- **Repo rules**:
  - Flutter is at `~/development/flutter/bin/flutter`. Run it from `gui/`, then `git checkout pubspec.lock`.
  - Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
  - Don't bump versions, tag or push.

## Review Focus

1. **A card that leaves the screen** (a closed dropdown, a hidden tab): the animation must stop. `TickerMode` covers this when the controller uses the State's vsync. Test: a `TickerMode(enabled: false)` ancestor gives no scheduled frames.
2. **Rebuilding with a new pace mid-trip**: the segment must not jump. Test: pump half a trip, rebuild with a shorter pace, and check that the position after one frame is close to where it was.
3. **A working card that disconnects**: the line must disappear. Test: rebuild a block from working+active to working+disconnected, and the `working-line` key is gone.
4. **Progress of 0 or 100, or out of range**: clamp to 0..1. Test: progress 150 paints a full width and no exception.
5. **Lots of cards** (an overview with 20 working cards): each line repaints alone. Check that a `RepaintBoundary` wraps the line and the panting lamp; a widget test finds a `RepaintBoundary` ancestor of `working-line`.

---

### Task 1: Tier rules and the animated line

**Files:**
- Create: `gui/lib/ui/working_line.dart`
- Test: `gui/test/ui/working_line_test.dart`

**Interfaces:**
- Produces:
  - `enum Strain { easy, push, hard }`
  - `Strain strainFor(int? headroom)`
  - `Duration paceFor(int since, DateTime now)`, which returns one of `const Duration(milliseconds: 2800 | 2200 | 1600)`
  - `class WorkingLine { const WorkingLine({required this.strain, required this.pace, this.progress}); final Strain strain; final Duration pace; final double? progress; }`. `progress` is 0..1 (clamped in the constructor's getter or at the factory). Give it value `==`/`hashCode`.
  - `WorkingLine? workingLineFor(TermPs? ps, {required bool up, int? headroom, required DateTime now})`. It returns null unless `up && ps?.state == 'working'`. `progress` is `ps.progress` / 100, clamped.
  - `class WorkingLineBar extends StatefulWidget { const WorkingLineBar(this.line, {super.key}); }`. It paints the line at its own size, fills its parent's width, and has height `lineThickness(line.strain)`.
  - `double lineThickness(Strain s)`, which is 3 for hard and 2 otherwise.
  - `double strokeAt(double t)`, the stroke curve: progress along the path, 0..1, at trip time t, 0..1.
  - `class PantingLamp extends StatefulWidget { const PantingLamp({super.key, required this.pace, required this.child}); }`. It scales its child as in the Global Constraints. It does nothing (it returns the child) under reduced motion.

- [ ] **Step 1: Write the failing tests** in `working_line_test.dart`:
  - `strainFor`:
    - null → push
    - 100 → easy, 50 → easy
    - 49 → push, 20 → push
    - 19 → hard, 0 → hard
  - `paceFor`, with `now = DateTime.utc(2026,11,30,12)` and `s = now.millisecondsSinceEpoch ~/ 1000`:
    - since 0 → 2800 ms
    - s-60 → 2800, s-119 → 2800
    - s-120 → 2200, s-899 → 2200
    - s-900 → 1600, s-5000 → 1600
    - s+30 (future) → 2800
  - `workingLineFor`:
    - `TermPs('working', progress: 40)` with up and headroom 10 → `WorkingLine(strain: hard, pace: 2800 ms, progress: 0.4)`
    - up false → null
    - `TermPs('idle')` → null
    - null ps → null
    - progress 150 → 1.0
    - progress -5 → 0.0
  - `strokeAt`:
    - `strokeAt(0) == 0`, `strokeAt(1) == 1`
    - `strokeAt(0.22)` ≈ 0.253 (±0.005)
    - `strokeAt(0.30)` ≈ 0.240 (it falls back)
    - it is monotonic over 0.30..0.52
  - `WorkingLineBar`:
    - Pumped inside `SizedBox(width: 200)` with `WorkingLine(strain: hard, pace: 2800 ms)`, its rendered height is 3.
    - With easy it is 2.
    - Under `MediaQuery(data: MediaQueryData(disableAnimations: true))`, `tester.binding.hasScheduledFrame` is false after the first pump.
    - Under `TickerMode(enabled: false)`, there is no scheduled frame.
  - Pace change without a jump:
    - Pump easy at 2800 ms for 1400 ms, and read the painter's current segment start through a `@visibleForTesting` getter on the state, `double get segmentStart` (fraction of the width).
    - Rebuild with 1600 ms and pump 16 ms. The start moves less than 0.02.
    - After the trip completes, the next trip runs for 1600 ms: pump 1600 ms more, and the segment start is back near the left (< 0.1).
  - `PantingLamp` with pace 2400 ms: after a 320 ms pump (40% of the 800 ms breath), the child's `Transform` scale is ≈ 1.22. Under reduced motion there is no `Transform` and no scheduled frame.

- [ ] **Step 2: Run them to see them fail**
  Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/working_line_test.dart`
  Expected: FAIL, because the import can't be resolved.

- [ ] **Step 3: Implement `working_line.dart`**
  - **Stroke curve** `strokeAt`: piecewise between these keyframes, as (t, p) pairs:

    ```
    (0, 0) (0.22, 0.253) (0.30, 0.240) (0.52, 0.502) (0.60, 0.484) (0.82, 0.751) (1, 1)
    ```

    Each span takes the easing that starts it:
    - lunges (0→.22, .30→.52, .60→.82) use `Cubic(.2, .8, .3, 1)`;
    - catch-breaths (.22→.30, .52→.60) use `Curves.easeInOut`;
    - the last span (.82→1) uses `Curves.easeIn`.
  - **Segment position**: `left = -w + p * (1 + w)` as fractions of the width, where `w` is the strain's segment width. 轻松 uses `p = t`.
  - **Controller**:
    - Use `SingleTickerProviderStateMixin`. Don't `repeat()`.
    - `forward(from: 0)`. On `completed`, set `duration = widget.line.pace` and `forward(from: 0)` again. `didUpdateWidget` only stores the new pace. This is how a pace change waits for the next trip.
    - Don't start the controller under reduced motion or with known progress.
  - **Painting**: a `CustomPainter` with `repaint: controller`. Wrap the bar in a `RepaintBoundary`. Key the painted box `Key('working-line')`.
  - **PantingLamp**: its own controller, repeating, with duration `pace / 3`. Use the curve 0→0.4 easeInOut up, 0.4→1 easeInOut down. Wrap it in a `RepaintBoundary`.

- [ ] **Step 4: Run the tests**
  Run: same command. Expected: all pass.

- [ ] **Step 5: Commit**
  `git add gui/lib/ui/working_line.dart gui/test/ui/working_line_test.dart && git commit -m "feat(gui): working line tiers and painter"`, with the trailer.

### Task 2: Cards draw it (SessionCard, SessionBlock, LocalTerms)

**Files:**
- Modify: `gui/lib/ui/session_block.dart`
  - `SessionCard` (≈ line 179): a new field, with the line drawn in the Stack.
  - `SessionBlock.build` (≈ line 403): pass it in.
- Modify: `gui/lib/ui/main_state.dart`: add `DeviceLoad? deviceLoad(String id)` next to `deviceLoads` (≈ line 1083).
- Modify: `gui/lib/ui/local_terms.dart`: `LocalTerms` gets `headroom` and `now`; `_row` passes the line.
- Modify: `gui/lib/ui/overview.dart` (≈ line 484): pass `headroom: load?.headroom` and `now: state.now()` to `LocalTerms`.
- Test: `gui/test/ui/working_line_cards_test.dart`. Follow `test/ui/local_terms_test.dart` and `test/ui/overview_test.dart` for how they build a `MainState` and entries.

**Interfaces:**
- Consumes (from Task 1): `WorkingLine`, `workingLineFor`, `WorkingLineBar`, `PantingLamp`, `lineThickness`, `Strain`.
- Produces:
  - `SessionCard({..., this.working})` with `final WorkingLine? working;`
  - `MainState.deviceLoad(String id)`. It returns `columnLoad(null)` when `id == localLoadId`, else `columnLoad(id, offline: deviceOffline(id))`.
  - `LocalTerms({..., this.headroom, DateTime? now})`

- [ ] **Step 1: Write the failing tests**, in `working_line_cards_test.dart`:
  - **SessionCard with working (hard)**:
    - `find.byKey(Key('working-line'))` finds one.
    - The `SizedBox` height of the card is still `sessionBlockHeight`.
    - A `PantingLamp` is an ancestor of the `StatusLamp`.
  - **SessionCard with working (push)**: the line is there, and there is no `PantingLamp`.
  - **SessionCard without working**: no line and no `PantingLamp`.
  - **SessionCard semantics**: the `spoken` label is the same with and without `working`.
  - **SessionBlock, the lamp gate**: with `ps: TermPs('working')`, the lamps `Lamp.active` and `Lamp.idle` show the line. `Lamp.disconnected`, `Lamp.connecting` and `Lamp.offline` don't, and neither does `Lamp.notOpened` with `standby: Standby.stopped`.
  - **SessionBlock, not working**: `ps: TermPs('idle')` with `Lamp.active` has no line. Neither does `ps: null` with `Lamp.active` and some bytesPerSecond (plain 活动).
  - **SessionBlock and the device load**: when the hub has a load with `headroom: 10` for `entry.id`, the line's widget has `strain == Strain.hard` (read `tester.widget<WorkingLineBar>(...).line.strain`). With no load, it is push.
  - **SessionBlock, rebuilt from working+active to working+disconnected**: the line goes away.
  - **LocalTerms**:
    - A row `TermRow(... ps: TermPs('working', since: <now-1000>))` with `headroom: 70` and `now` gives a line with strain easy and pace 1600 ms.
    - The same row with `dead: true` has no line.
    - A row with `ps: null` has no line.
  - **A RepaintBoundary** is an ancestor of `working-line`.

- [ ] **Step 2: Run them to see them fail**
  Run: `~/development/flutter/bin/flutter test test/ui/working_line_cards_test.dart`
  Expected: FAIL. The `working` parameter isn't defined.

- [ ] **Step 3: Implement**
  - **SessionCard**:
    - When `working != null`, add `Positioned(left: 0, right: 0, bottom: 0, child: WorkingLineBar(working!))` as the last child of the body `Stack`.
    - Wrap the `Stack` in `ClipRRect(borderRadius: radius)`, so the line follows the corners.
    - Wrap the lamp in `PantingLamp(pace: working!.pace, child: ...)` only when `working?.strain == Strain.hard` and `leading == null`.
  - **SessionBlock**: `working: _program != null ? workingLineFor(entry.ps, up: true, headroom: state.deviceLoad(entry.id)?.headroom, now: state.now()) : null`.
  - **LocalTerms._row**: `working: workingLineFor(r.ps, up: !r.dead, headroom: headroom, now: now ?? DateTime.now())`.

- [ ] **Step 4: Run the new tests and the neighbours**
  Run: `~/development/flutter/bin/flutter test test/ui/working_line_cards_test.dart test/ui/local_terms_test.dart test/ui/overview_test.dart test/ui/lamp_test.dart`
  Expected: all pass.

- [ ] **Step 5: Run the full gate**
  Run: `~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test`, then `git checkout pubspec.lock`.
  Expected: no analyzer issues, and every test passes. Tests that `pumpAndSettle` over a working card will now time out on the endless animation. Fix those tests with fixed `pump`s, or by turning animations off there; don't change the feature.

- [ ] **Step 6: Commit**
  `git add -A gui && git commit -m "feat(gui): working cards show the flowing line"`, with the trailer.

### Task 3: Todo checks, merge, memory

**Files:**
- Modify: `tasks/todo.md`. Add a section 「在干活的卡片：底边流光」 with these real-machine checks:
  1. In the overview, a Claude Code that is working, an idle shell and a GUI app with traffic are told apart at a glance, and the line doesn't distract.
  2. A CPU-heavy job makes the card 吃力: a thick line and a panting lamp.
  3. A job longer than 15 minutes flows faster.
  4. A reported progress shows a static fill.
  5. With macOS 减少动态效果 turned on, the line is static.
  6. 本机 「终端」 rows show it as well.
  7. The top bar list and the side panel show it too, and it stops while they are closed.
  - Follow-up: tune the thresholds after the real-machine look.

- [ ] **Step 1: Write the todo section and commit it** on the branch.
- [ ] **Step 2: Merge.** In the worktree, run `git merge main`. Rerun the flutter tests if main changed GUI code. Then, in `/Users/bruce/git/rapp`, run `git merge --no-ff feat/card-working-line -m "merge: 在干活的卡片加底边流光（feat/card-working-line）"`, without piping the output, and check `git log -1`.
- [ ] **Step 3: Clean up.** Remove the worktree and the branch. Write the memory `card-working-line.md` and its MEMORY.md line.
