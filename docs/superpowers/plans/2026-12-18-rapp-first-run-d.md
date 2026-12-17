# 第一次上手 D 段：终端顶部「离开 Wi-Fi 也想连？」——判定不做 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 按规格 5.3「和阅读视图的布局有冲突就不做，报告即可」，核实冲突、写进报告；并在 A、B、C 都合进 main 之后做第 2 轮的总门禁。

**Architecture:** 不写实现代码，不建分支。冲突的判断在下面「判定」一节，执行的人只在当时的 main 上复核这些行还是这样，再写报告。总门禁在一个从 main 切出来的临时 detached worktree 里跑，跑完删掉。

**Tech Stack:** git、Flutter（只跑 analyze 和 test）。

**Spec:** `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 第 5.3、6（D 行）、9 节【我定的】第 4 条；任务单第 2 轮「验收 D」和最后四行。

## 判定：冲突，不做

规格 5.3 要的是终端顶部一行可以划走的 `离开 Wi-Fi 也想连？`，并且「阅读视图的其余部分逐像素不变」。读代码（提交 `dc8f170cb`）：

1. **顶上那一排没有地方。** 手机终端全屏，按钮浮在两个上角：左上 `返回`（`gui/lib/phone/session_view.dart:183-187`），右上一排 `PadFormButton`、`看原样`、`更多`、`⌨`（`:188-196`）。每个按钮的点按区至少 `phoneTap` = 56（`gui/lib/phone/widgets.dart:21`、`:120`），「看原样」带字更宽。宽 390 的手机上，左右按钮之间剩不到 110 点，放不下「离开 Wi-Fi 也想连？」加一个划走的 ✕。
2. **往下一格已经有人。** 按钮下面 `top: phoneTap` 那一条，现在放的是外部风险标记（`session_view.dart:172-182`，`top: phoneTap`）和终端断线时的离线条（`gui/lib/ui/stage.dart:161`，`top: bannerTop`；`session_view.dart:436` 传 `bannerTop: phoneTap`）。新的一行放在这里会和它们叠在一起。
3. **放下去就要挡字或者挪字。** 阅读视图的内容是倒着排的列表，顶上只留 `phoneTap` 的空（`session_view.dart:450` 传 `top: phoneTap`，`gui/lib/phone/reading_view.dart:69` `EdgeInsets.fromLTRB(_inset, 12 + widget.top, …)`）：内容最早的一行滚到头时正好停在按钮下面。浮一行在上面，这一行在它出现期间永远看不到；把 `top` 加大让开它，就是改了阅读视图的排版，违反「其余部分逐像素不变」。

所以照规格 5.3 和【我定的】第 4 条：**D 段不做**。跨网络的入口仍然有三处：手机首页「还没有设备」卡片上的 `离开 Wi-Fi 也想连？`（A 段）、电脑上手卡片做完那一行（C 段）、现有的「本机」/「设置接入」页。

## Global Constraints

- 不改 `gui/`、`rust/` 的任何代码，不建 `feat/first-run-d` 分支。
- 跑测试前看 `rapp load` 的本机余力，低于 30 就等；`nice -n 19`；flutter 是 `~/development/flutter/bin/flutter`（下文 `$FLUTTER`）；全量 `-j 2`。
- 不改版本号，不打 tag，不 push。不用 `rapp res add`，不用 `rapp emit`。
- 报告写进 `/Users/bruce/rapp/agent/250068177/crew/first-run-report.md`。

## Review Focus

没有要测的输入：这一段不加代码。唯一会出错的是「判定」依据的行在 A、B、C 合并后变了——Task 1 复核。

---

### Task 1: 在当时的 main 上复核冲突

- [ ] **Step 1:** 在 `/Users/bruce/git/rapp` 跑：

```bash
rg -n "top: phoneTap|bannerTop: phoneTap|key: const Key\('phone-back'\)|PadFormButton\(choice: _nav.form, floating: true\)" gui/lib/phone/session_view.dart
rg -n "12 \+ widget.top" gui/lib/phone/reading_view.dart
rg -n "top: bannerTop" gui/lib/ui/stage.dart
rg -n "^const phoneTap" gui/lib/phone/widgets.dart
```

Expected：`session_view.dart` 有 `top: phoneTap`（风险标记）、`phone-back`、`PadFormButton(... floating: true)`、`bannerTop: phoneTap`、`top: phoneTap`（阅读视图）这几行；`reading_view.dart` 有 `12 + widget.top`；`stage.dart` 有 `top: bannerTop`；`phoneTap = 56.0`。行号变了照新的写；**如果这些布局变了（比如上面腾出了一整行），停下交回，不要自己开做**。

---

### Task 2: 第 2 轮总门禁（A、B、C 都合进 main 之后）

- [ ] **Step 1:** 找到三个合并提交：`git -C /Users/bruce/git/rapp log --merges --oneline --grep 'feat/first-run-' main`，应有 a、b、c 三条。
- [ ] **Step 2:** 每条看没动 Rust：`git -C /Users/bruce/git/rapp diff --stat <合并>^1 <合并> -- rust/ Sources/` → 三条都是空输出。（别的 session 也往 main 合 Rust，所以不拿一段范围去 diff。）
- [ ] **Step 3:** `git -C /Users/bruce/git/rapp worktree add --detach .worktrees/first-run-final main`；`cd .worktrees/first-run-final/gui && nice -n 19 $FLUTTER pub get`；`rapp load` 余力 ≥ 30；`nice -n 19 $FLUTTER analyze` → `No issues found!`；`nice -n 19 $FLUTTER test -j 2` → `All tests passed!`。负载导致的偶发失败先单独重跑那一个文件，报告里注明。
- [ ] **Step 4:** `git -C /Users/bruce/git/rapp worktree remove .worktrees/first-run-final`。

---

### Task 3: 报告

- [ ] **Step 1:** 报告「## 5. D 段」：写「没做」，原样贴上面「判定」三条（行号用 Task 1 复核后的）和 Task 1 的命令与输出；写跨网络入口还有哪三处。
- [ ] **Step 2:** 报告「## 6. 第 2 轮总门禁」：Task 2 每一步的命令和输出原样；截图目录 `/Users/bruce/rapp/agent/250068177/crew/first-run-shots/` 下的文件清单和 `sips` 尺寸（`phone-*.png` 5 张 390×844，`mac-*.png` 7 张 1280×800），看图结论一栏留给派活的人贴子 agent 的原话。

## 验收

| 任务单第 2 轮 | 对应 | 命令 |
| --- | --- | --- |
| 验收 D：没设接入时终端顶部有那一行；划走后重开不再出现；阅读视图其余部分前后截图对比一致（或写明冲突、没做） | 写明冲突、没做：报告第 5 节 + Task 1 的复核输出 | Task 1 Step 1 |
| 全部主题下各截一张上手卡片（手机宽 390、桌面宽 1280 各一组），子 agent 看过 | A 段 Task 4、C 段 Task 6 出的图；文件清单和尺寸在报告第 6 节；看图由派活的人另派子 agent | `sips -g pixelWidth -g pixelHeight /Users/bruce/rapp/agent/250068177/crew/first-run-shots/*.png` |
| 上手卡片上搜不到七个词（测试里断言） | A：home_screen_test `no jargon on the card`；B：first_term_test 第一条；C：first_run_card_test `no jargon …` | 包含在 Task 2 Step 3 的全量里 |
| 改到的现有测试照过 | 同上，全量 | Task 2 Step 3 |
| 在最终 main 上 flutter analyze 干净、全量 flutter test 过；没有改 Rust | Task 2 | Task 2 Step 2–3 |
| `rapp tokens tasks --days 1 --json` 里这个会话的 by_model 是 Opus | Host 验，不在本计划里做 | — |
