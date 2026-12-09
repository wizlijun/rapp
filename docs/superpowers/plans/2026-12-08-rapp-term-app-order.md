# 终端 app 排序和安装引导 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 每台机器存一份终端 app 的顺序，新建都用最前面的；没装的给官网链接。

**Architecture:** 顺序是 `term.json` 的 `apps`。`rapp-service` 收 `set_term_apps`（对端请求和本机 IPC）写文件；`rapp-term serve` 每次列可用程序时按它排，并在终端列表里带 `ordered`。app 里一个控件 `TermApps`，远程设备和本机共用。

**Tech Stack:** Rust（serde、tokio）、Flutter（`ReorderableListView`）。不加依赖。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-term-app-order-design.md`，效果图在同名 `-mocks/index.html`。

## Global Constraints

- 界面文字照效果图：「终端 app」「拖动排序，新建时用最前面的」「新建时用」「还可以装」「还可以装（装在「X」上）」「去官网」「要 1.4 以上」。
- 重新检测最多每 30 秒一次；Linux 保持每次都查。
- 不认识的程序名整条拒绝；`apps` 写坏了不能让终端不可用。
- 不改 `cfg(windows)` 里的代码；不改版本号；不推送。
- 这台 Mac 大家共用：编译和测试用 `nice -n 19`，一次一个。

## Review Focus

- `term.json` 里 `apps` 是别的类型：终端照常能用，当作没排过。（Task 1）
- 升级前在 app 里选过 iTerm、那台机器没排过：仍开 iTerm。（Task 3）
- 排在最前的程序卸载了：用下一个。（Task 1）
- 拖完存不上：顺序还原，并说明原因。（Task 4）
- 存的过程中切到另一台设备：错误不出现在另一台下面。（Task 4）

---

### Task 1: rapp-term 按 `apps` 排，并重新检测

**Files:** Modify `rust/term/src/config.rs`、`rust/term/src/pty/launch.rs`、`rust/term/src/serve.rs`（测试在各文件的 `mod tests`）

**Interfaces — Produces:**
- `TermConfig.apps: Vec<String>`（空就不写出）
- `launch::in_order(found: Vec<String>, order: &[String]) -> Vec<String>`
- `HostRow.ordered: Option<bool>`（None 不写出；worker 总是给 `Some`）
- `ServeOpts.launchers_with: Option<Arc<dyn Fn() -> Vec<String> + Send + Sync>>`、`ServeOpts.recheck: Duration`（Linux 为 0，其他 30 秒）

- [ ] 写失败的测试：
  - `apps_are_read_and_a_bad_one_is_no_order`：`{"apps":["Ghostty","Terminal"]}` 读出两个；`{"apps":5}` 和 `{"apps":[1,"iTerm"]}` 读出 `[]` 和 `["iTerm"]`，`allow` 仍为 true。
  - `in_order_puts_the_listed_first_and_the_rest_as_found`：`[T,i,G]` 按 `[G]` → `[G,T,i]`；按 `[X,i,T]` → `[i,T,G]`；按 `[]` → 原样。
  - `launchers_follow_term_json`：没有文件时 `ordered == Some(false)`、顺序照检测；写入 `apps` 后 `Some(true)`，`first_app` 是排在最前且装了的那个。
  - `launchers_are_looked_up_again_after_recheck`：`recheck` 一小时时第二次不调用检测；为 0 时调用，新装的排最后。
- [ ] 运行 `nice -n 19 cargo test -p rapp-term --lib`，确认编不过或失败。
- [ ] 实现。`Worker.launchers` 改成 `Mutex<Option<(Instant, Vec<String>)>>`；检测放在 `spawn_blocking`，不拿着锁等。
- [ ] 再跑，通过；提交 `feat(term): 终端 app 按 term.json 的顺序排，装完不用重启`。

### Task 2: `set_term_apps` 走通 net、service、hub

**Files:** Modify `rust/net/src/msg.rs`、`rust/service/src/{term,peer,ipc}.rs`、`rust/hub/src/{lib,terms}.rs`；Test `rust/testkit/tests/{term,hub_terms}.rs`

**Interfaces — Consumes:** `launch::known`、`TermConfig.apps`。**Produces:**
- `Op::SetTermApps { apps: Vec<String> }`，wire 为 `{"op":"set_term_apps","apps":[…]}`
- IPC `{"cmd":"set_term_apps","apps":[…]}` → `{"ok":true}` 或 `{"ok":false,"error":…}`
- hub 命令 `set_term_apps` → 事件 `{"event":"term_apps_set","id":…}`

- [ ] 写失败的测试：wire 往返；`set_term_apps_is_saved_and_keeps_the_rest`（对端请求写入、去重，`term.json` 里别的字段还在）；不认识的名字回 `unknown terminal app`、文件不变；终端关着时回 `terminal sessions are off`；IPC 同样；hub 回 `term_apps_set`。
- [ ] 运行 `nice -n 19 cargo test -p rapp-net -p rapp-hub -p rapp-service --lib` 和 testkit 的 `--test term --test hub_terms`，确认失败。
- [ ] 实现 `term::set_apps(state: &State, apps: &[String]) -> Value`，拿着 `EDIT` 锁写；把 `write_allow` 改成通用的 `write_field(path, key, value)`。日志只记个数。
- [ ] 再跑，通过；提交 `feat(service): set_term_apps 存终端 app 的顺序`。

### Task 3: app 的数据层

**Files:** Modify `gui/lib/hub_client.dart`、`gui/lib/service_client.dart`、`gui/lib/ui/prefs.dart`、`gui/lib/ui/main_state.dart`；Test `gui/test/ui/prefs_test.dart`、`gui/test/ui/local_terms_state_test.dart`

**Interfaces — Produces:**
- `TermHost.ordered`（`bool?`）
- `HubClient.setTermApps(String id, List<String> apps)`、`ServiceMonitor.setTermApps(List<String> apps)`，都返回 `Future<void>`，拒绝时抛出
- `UiPrefs.termAppOrder(String device, List<String> launchers, {bool? ordered}) -> List<String>`；`termAppFor` 加同样的 `ordered`，等于它的第一个

- [ ] 写失败的测试：存过 iTerm 时，`ordered` 为 null 或 false → iTerm 在最前，为 true → 照列表；本机 `ordered: true` 时「新建」用列表第一个，即使 `prefs.termApp['local']` 是别的。
- [ ] 确认失败；实现，三处新建（`openStandby`、`_launcherOf`、`newLocalTerm`）都传 `ordered`；本机存好后立刻更新 `localTerms`，不等推送。
- [ ] 通过；提交 `feat(app): 新建终端听那台机器上的顺序`。

### Task 4: 控件和两个入口

**Files:** Create `gui/lib/ui/term_apps.dart`、`gui/test/ui/term_apps_test.dart`；Modify `gui/lib/ui/devices_tab.dart`、`gui/lib/ui/overview.dart`、`gui/test/ui/devices_tab_test.dart`

**Interfaces — Produces:**
- `termSuggestions(DeviceOs os, List<String> launchers) -> List<TermSuggestion>`，字段 `id`、`name`、`url`、`note`
- `TermApps` 控件；`TermAppsPage(state)`；`showsTermApps(DeviceOs os, List<String> launchers) -> bool`
- 链接：`https://ghostty.org/download`、`https://iterm2.com/downloads.html`、`https://sw.kovidgoyal.net/kitty/`、`https://aka.ms/terminal`

- [ ] 写失败的测试：各系统的推荐名单；拖第二行到最前，`onOrder` 收到整份新顺序；存失败时还原并显示「没改成：…」；只有一个时没有把手；老设备是单选加链接；点「去官网」打开对应网址；切换设备不带错误；本机「⋯」菜单有「终端 app…」并打开页面。
- [ ] 确认失败；照效果图实现，控件按设备加 key。
- [ ] 通过；提交 `feat(app): 终端 app 拖动排序，没装的给官网链接`。

### Task 5: 收尾

- [ ] `tasks/todo.md` 记下规格 §5 的 4 条实机检查。
- [ ] 全量门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。
- [ ] 独立评审整条分支，修掉真问题。
- [ ] `git merge main`，复跑受影响的测试，再按 CLAUDE.md 合并到本机 main。
