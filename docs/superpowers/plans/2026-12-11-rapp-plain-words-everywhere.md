# 给人看的字都说人话 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 组件原因说人话（技术细节收进「怎么改 ▾」）；Agent 的话在手机和电脑上做机械清理；Host 派的 crew按人话写；用户项目只在用户跑 `rapp ctx speak on` 时才写一节进 AGENTS.md / CLAUDE.md。

**Architecture:** Rust 的组件注册表把原因拆成 `say` + `fix`；Dart 加一个纯函数 `cleanAgentLine`，在首页和「需要你」显示 Agent 原话的三处调用；`CommandFold` 加 `label` 复用成「看原文 ▾」「怎么改 ▾」；CLI 的 `rapp ctx` 加 `speak on|off`。不调任何模型。

**Tech Stack:** Rust（rapp-service、rapp-cli）、Flutter/Dart（gui）、Markdown（Host skill）。

**Spec:** `docs/superpowers/specs/2026-12-11-rapp-plain-words-everywhere-design.md`

## Global Constraints

- 不调任何模型，不发网络请求。
- rApp 确认卡片的字（标题、危险半句、「Host 说」、命令）不清理、不改：`ps.app == 'rapp'` 的终端行一律跳过清理。
- 用户项目里的文件只在 `rapp ctx speak on|off` 里写；别的代码路径不碰。
- 原因句（`say`）里不许出现：`.json` `.md` `.toml`、`rapp `、反引号、`Bash(`、`_`、「请」。`fix` 不受限制。
- 清理规则：去 Markdown（`**` `__`、行首 `#`/`- `/`* `/`1. `/`> `、反引号、`[字](链接)`→字）；空白并成一个空格；路径留最后一节；网址留域名；超过 80 个字符截断加「…」。
- 标记行：`<!-- rapp speak: begin -->` / `<!-- rapp speak: end -->`。
- 构建用 `CARGO_BUILD_JOBS=2 nice -n 19`；flutter 在 `~/development/flutter/bin/flutter`；一次最多两个重命令。
- 提交信息结尾 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. 在等你的 rApp 确认卡片（`ps.app == 'rapp'`）的标题被 `cleanAgentLine` 碰了（比如把 `rust/target` 剪成 `target`）——必须原样。
2. 一句只有中文、没有 Markdown 和路径的 Agent 话：清理后完全不变，也不出「看原文 ▾」。
3. `rapp ctx speak on` 跑两次：文件里只有一节，不重复；用户原有内容一个字不动（包括结尾换行）。
4. `speak off` 在没有这一节的文件上：不改文件、不报错。
5. 旧的 hub / 旧版服务发来的组件项没有 `fix`：组件页照旧显示，不出空的「怎么改 ▾」。

---

### Task 1: 组件原因拆成 say + fix，逐条重写

**Files:**
- Modify: `rust/service/src/components/mod.rs`（`Slot.reason`、`set_status`、`item`）
- Modify: `rust/service/src/host/check.rs`、`rust/service/src/host/component.rs`、`rust/service/src/host/plan.rs`、`rust/service/src/host/serve.rs`
- Test: 同文件的 `#[cfg(test)]`、`rust/service/src/components/tests.rs`

**Interfaces:**
- Produces: `pub struct Why { pub say: String, pub fix: Option<String> }`（`components/mod.rs`），`impl From<String> for Why`、`impl From<&str> for Why`（fix 为 None）。`Slot.reason: Option<Why>`。`item()` 写 `"reason": say`，有 fix 时再写 `"fix": fix`。`Check::AllowAll(Why)`、`Check::Warn(Why)`。`host::component::reason(..) -> Option<Why>`（Warn 并在别的原因后面时：`say` 用「；」接，`fix` 取 Warn 的）。
- Consumes: 无。

- [ ] **Step 1: 写测试 `says_have_no_jargon`**（`components/mod.rs` 的 tests）：一个 `fn jargon(s: &str) -> Option<&'static str>` 按 Global Constraints 的清单找第一样；对下表「改成」一栏的每一句（常量直接引用，format 的用样例参数生成，含 `check.rs` 三种 AllowAll、Warn、`reason(Check::Unknown("opencode".into()), None)`）断言 `jargon(..) == None`。再加 `assert_eq!(jargon("先运行 rapp host init"), Some("rapp "))` 证明它会抓。
- [ ] **Step 2: 写测试 `item_carries_fix`**：一个组件 `set_status` 带 `Why { say: "s".into(), fix: Some("f".into()) }`，`item()` 里 `reason == "s"`、`fix == "f"`；fix 为 None 时没有 `fix` 键。
- [ ] **Step 3: 跑** `cargo test -p rapp-service components:: host::` —— 新测试编译失败或失败。
- [ ] **Step 4: 实现** `Why` 和接线，并把原因改成下表（左边是现在，右边是 say / fix）：

| 位置 | 改成 say | fix |
|---|---|---|
| `component.rs NO_RULES` | Host 还没上岗，在 Host 卡片上点「上岗」 | 或者在 Host 目录里运行 rapp host init |
| `component.rs PATROL_FAILED` | 巡检出错了，已经告诉 Host | — |
| `component.rs PATROL_SLOW` | 这一轮巡检没跑完，Host 的文件读得太慢 | — |
| `component.rs BAD_CONFIG` | 设置有错，Host 先不动 | — |
| `components/mod.rs BAD_CONFIG` | 设置有错，先按默认的跑 | — |
| `check.rs` 启动选项 | Host 被设成什么都不问你就做，改回来再开 | 启动命令里去掉 {flag} |
| `check.rs` defaultMode | 同上 | {file} 里的 permissions.defaultMode 不要用 bypassPermissions |
| `check.rs` sandbox_mode | 同上 | {file} 里的 sandbox_mode 不要用 danger-full-access |
| `check.rs OSASCRIPT_WARN` | Host 能模拟按键替你点「允许」，建议关掉 | 在 Host 的 .claude/settings.json 的 permissions.deny 里加 Bash(osascript *) |
| `component.rs` Unknown | rApp 看不懂 {p} 的权限设置，没检查它会不会不问你就做 | — |
| `plan.rs ASKING` | 系统在问能不能控制终端，到这台电脑上点「允许」 | — |
| `plan.rs DIALOG` | 这台电脑上弹出了系统的询问，去看一下 | — |
| `plan.rs DENIED` | 系统不让 rApp 控制终端，到「系统设置 › 隐私与安全性 › 自动化」里打开 | — |
| `plan.rs LINE_NOT_EMPTY` | 命令行里有没执行的字，或者看不清是不是空的，Host 没启动 | — |
| `component.rs:464` | {name} 的定时送话停了，输入框里可能有没发出去的字，去看一下 | — |

  其余 `plan.rs` 常量、`serve.rs SLOW` 已经过得了 `jargon`，不改。改了常量的地方，原来断言旧文字的测试跟着改。
- [ ] **Step 5: 跑** `cargo test -p rapp-service` 和 `cargo clippy -p rapp-service --all-targets -- -D warnings` —— 全过。
- [ ] **Step 6: 提交** `feat(service): 组件原因说人话，技术细节放进 fix`

### Task 2: 界面——「怎么改 ▾」和 Agent 话的清理

**Files:**
- Create: `gui/lib/phone/plain_line.dart`
- Modify: `gui/lib/ui/command_fold.dart`（加 `label`）、`gui/lib/components_model.dart`（`fix`）、`gui/lib/ui/components_page.dart`、`gui/lib/phone/home_model.dart`（`HomeItem.raw`，三处 line）、`gui/lib/phone/widgets.dart`（显示「看原文 ▾」）、`gui/lib/ui/main_state.dart`（`_termNeedText` 及 `NeedItem` 的原话）、`gui/lib/ui/needs_you.dart`
- Test: `gui/test/phone/plain_line_test.dart`、`gui/test/components_model_test.dart`（或现有同名文件）、`gui/test/phone/home_model_test.dart`、`gui/test/command_fold_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `fix` 键。
- Produces: `String cleanAgentLine(String raw)`；`CommandFold({label = '看命令', ...})`；`ComponentItem.fix: String?`；`HomeItem.raw: String?`（清理后不同才有）。

- [ ] **Step 1: 写测试**（`plain_line_test.dart`），每行一个断言：
  - `'**做完了**，见 \`/Users/x/rust/target/\`'` → `'做完了，见 target'`
  - `'# 结果\n- 一\n- 二'` → `'结果 一 二'`
  - `'看 [文档](https://a.b.com/x/y)'` → `'看 文档'`
  - `'打开 https://a.b.com/x/y 看'` → `'打开 a.b.com 看'`
  - `'周报写好了，共 2 页。'` → 原样
  - 81 个「字」→ 80 个「字」+「…」
  - `'v1.2/3'` 这类不是路径的（没有两节以上、或含空格）原样。
- [ ] **Step 2: 写测试**：`ComponentItem.fromJson` 读 `fix`，空串当 null；`CommandFold(label: '看原文')` 显示「看原文 ▾」；首页模型里 `ps.app == 'rapp'` 的在等行 line 与 `ps.msg` 完全相同、`raw == null`；Agent 的做完行带 Markdown 时 `line` 是清理后的、`raw` 是原话。
- [ ] **Step 3: 跑** `flutter test test/phone/plain_line_test.dart test/phone/home_model_test.dart test/command_fold_test.dart` —— 失败。
- [ ] **Step 4: 实现**。清理放在显示用的模型里（`home_model.dart` 的 351、509、597 三处 line；`main_state.dart` 里放 Agent 原话进 `NeedItem` 文字的地方），`ps.app == 'rapp'` 跳过。组件页：出问题且 `fix != null` 时，原因下面放 `CommandFold(label: '怎么改', command: fix)`。手机首页和电脑「需要你」：`raw != null` 时 line 下面放 `CommandFold(label: '看原文', command: raw)`。
- [ ] **Step 5: 跑** `flutter analyze` 和 `flutter test test/phone test/ui test/components_model_test.dart` —— 全过。
- [ ] **Step 6: 提交** `feat(gui): Agent 的话清理后显示，原话收进「看原文」；组件「怎么改」`

### Task 3: Host 派的 crew按人话写

**Files:**
- Modify: `integrations/host/rapp-host-dispatch.md`（第 2 步）

- [ ] **Step 1:** 第 2 步「任务里写明」下加一条，原文照抄：
  `- 任务里再加这一句，原样：「发给东家的话（rapp emit、rapp res add 的摘要、做完时最后一句）用人话写一两句：先说结论，不贴路径和命令，事实照抄。」`
- [ ] **Step 2: 提交** `docs(host): 派活时让crew 按人话写给东家的话`

### Task 4: `rapp ctx speak on|off`（用户项目的初始化任务）

**Files:**
- Modify: `rust/cli/src/ctx.rs`（parse、What、执行、init 成功后的提示行）、`rust/cli/src/args.rs`（帮助文字）
- Test: `rust/cli/src/ctx.rs` 的 tests

**Interfaces:**
- Produces: `What::Speak { on: bool }`；`pub fn speak_at(cwd: &Path, on: bool) -> Result<Vec<PathBuf>, InitErr>`（返回改动过的文件；不在 git 仓库报 `InitErr::NotARepo`）。

写进去的一节，原文照抄：

```
<!-- rapp speak: begin -->
## 写给人看的话

发给人的消息（rapp emit、rapp res add 的摘要、做完时的最后一句）照这几条写：

- 像一个人对另一个人说话，先说结论，一两句。
- 不贴路径、命令和代码；要提文件，只写文件名。
- 名字、数字照抄，不估算。
- 不客套，不用 Markdown 标题和列表。

这一节由 rapp ctx speak on 写入，rapp ctx speak off 去掉。
<!-- rapp speak: end -->
```

- [ ] **Step 1: 写测试**（临时目录里 `git init`）：
  - `speak_on_appends_once`：已有 `AGENTS.md`（内容 `"# 规则\n- 一\n"`）、没有 `CLAUDE.md`；on 两次后 `AGENTS.md` 以原内容开头、含一节、`begin` 只出现 1 次；`CLAUDE.md` 没被建；返回 `[AGENTS.md]`。
  - `speak_on_creates_both_when_none`：两个都没有 → 两个都建，内容就是这一节。
  - `speak_on_replaces_old_section`：文件里夹着旧的一节（中间写别的字）→ 换成新的，前后原文不变。
  - `speak_off_removes_and_deletes_empty`：on 建出的两个文件，off 后都被删；有原内容的文件 off 后和 on 之前逐字节相同。
  - `speak_off_without_section_is_noop`：返回空列表，文件不变。
  - `speak_outside_repo`：`NotARepo`。
  - parse：`["speak","on"]` → `Speak{on:true}`；`["speak"]`、`["speak","x"]` 报错。
- [ ] **Step 2: 跑** `cargo test -p rapp-cli ctx::` —— 失败。
- [ ] **Step 3: 实现**。只在仓库根（`repo_root`）找这两个文件。打印：改了就每个文件一行「改了：<路径>」，on 时再加一行「这个项目里的 Agent 写给人的话会照这一节写；不想要就运行 rapp ctx speak off」；没改打印「没有要改的」。`--json` 输出 `{"changed": [...]}`。`rapp ctx init` 写成后多打印一行：「想让这个项目里的 Agent 写给人的话说人话，可以运行 rapp ctx speak on（可以不做）」。
- [ ] **Step 4: 跑** `cargo test -p rapp-cli` 和 `cargo clippy -p rapp-cli --all-targets -- -D warnings` —— 全过。
- [ ] **Step 5: 提交** `feat(cli): rapp ctx speak on|off——用户自己选，往项目的 AGENTS.md / CLAUDE.md 写一节人话规则`

### Task 5: 收尾

**Files:**
- Modify: `tasks/todo.md`（新节「给人看的字都说人话」，规格里的实机检查 1–5，外加「发版后把 integrations/host/rapp-host-dispatch.md 重新复制到 Host 目录」）

- [ ] **Step 1:** 写 todo。
- [ ] **Step 2:** `git merge main` 进分支；`git diff --name-only --diff-filter=U` 为空才提交（不要用管道接 merge 的输出）。
- [ ] **Step 3:** 合并后重跑：`cargo test -p rapp-service -p rapp-cli`、两个 crate 的 clippy、`flutter analyze`、`flutter test test/phone test/ui test/components_model_test.dart`。
- [ ] **Step 4: 提交** `docs(todo): 给人看的字都说人话的实机检查`
