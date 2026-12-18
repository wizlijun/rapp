# 接管终端第 3、4 段：rApp 显示、菜单和拖（SF-261218-03）

- 规格：`docs/superpowers/specs/2026-12-18-rapp-host-adopt-term-design.md`（第二稿）§2.2、§2.6、§3、§4 第 3、4 段
- 前置：第 1、2 段已合（930e1c9e7）：serve 列表行带 `adopted`，本机一行 `adopt: true`，设备请求 `adopt_term`（`Op::AdoptTerm`，`via: app` 直接生效）
- 分支：`feat/host-adopt-ui`（`.worktrees/host-adopt-ui`）

## 第 3 段：显示和菜单

1. **rapp-hub**：GUI 命令 `adopt_term` 转成 `Op::AdoptTerm`，带 `via: app`（同 `risk_term`）；回 `term_adopt {id, term, adopted}`；拒绝带 `msg` 时把 `msg`（中文原因）当错误话。hub 单元测试。
   - 这是 rust/ 下 Windows 也编的代码：Windows 门禁这台跑不了，合并前停下问 Host。
2. **hub_client.dart**：`TermRow.adopted`、`TermHost.adopt`（`withApps` 带上）、`HubClient.adoptTerm(id, term, off:)`。
3. **「Host 的人」Dart 函数**（`gui/lib/ui/host_people.dart`）：照 `rust/patrol/src/people.rs` 一行一行翻：`hostPeople(dev, rows, old:)` → `{id: HostWhose.host | adopted}`，`hostWhoseOf(row, rows, device)`。`isCrew`、`openedByHost`（改成直接拿行）都调它。测试读 `rust/patrol/testdata/host_people.json`，和 Rust 同一份。
4. **分组跟着走**：总览 `crew()`、本机栏、手机首页 `underHost` / `crew` 都换成新函数 → 接管的卡片挂 Host 下；Host 不在岗回「终端」组。
5. **「需要你」**（`main_state.dart` `_allNeeds`，手机首页的等你也从这里来）：只有 `HostWhose.host` 的 blocked（不是要人回答的）才滤掉；接管的人一律进。停了的接管终端：本机一行 `stopped` 已经带上（第 2 段），`keptStop` 照出，补测试。
6. **「接管」小字**：`AdoptMark`（照 `KeepMark`），`SessionCard.adopted`，会话卡和本机行都带；读屏念「接管」。
7. **菜单**：
   - `CardMenuAction.note`：灰着时下面一行小字说原因。
   - 文本终端卡（会话卡、本机行、Host 下的本机行）：「交给 Host」/「从 Host 收回」，放在「复位窗口」那组。灰着的原因按顺序：这台要先升级（本机一行没 `adopt`）→ 这台的 Host 没在岗 → 本来就归 Host 管 → 外部风险卡片不能交给 Host → 是别的电脑开的。老窗口（没有 key）界面认不出，交的时候服务回「这个终端太老，重启后回不来」，照说。
   - Host 卡片「接管终端…」（总览 Host 卡、会话里的 Host 卡、手机首页 Host 卡都走 `hostCardMenu`）：列出这台活着的文本终端（不含 Host），接管的打勾，能交的可勾，不能交的灰着带原因；勾 / 取消勾立刻发。没 `adopt` 时这一项灰着「这台要先升级」。
8. **交出去以后**：底部「已交给 〈Host 名字〉 · 撤销」（5 秒，`showToast`）；第一次交时提示行再说一句「直接关窗会自己回来，要结束点退出」（`UiPrefs.adoptTold` 记下）。收回说「已从 Host 收回」。错误照服务的话说；老服务 `unknown op` 说「这台要先升级」。
9. **测试**（`gui/test/ui/adopt_ui_test.dart`、`host_people_test.dart`、手机首页一组）：规格第 3 段验收逐条；截图测试 `adopt_ui_shots_test.dart`（`RAPP_ADOPT_SHOTS=<dir>` 才写图）出到 crew/adopt-ui-shots/。
10. 真机步骤进 `tasks/todo.md`；`flutter analyze`、相关测试、合并前全量 `flutter test`；合进本机 main，main 上重跑新测试。

## 第 4 段：拖

1. 总览里能拖的：「终端」组里活着的文本终端会话卡、本机栏的行（条件同菜单能交的）；接管的卡片（在 Host 下）能拖回「终端」卡片。
2. 放的地方：**同一栏**的 Host 卡（`DragTarget`），拿起时描一圈强调色 + 「放到这里交给 Host」，移到上面变实色；拖接管的卡片时同一栏「终端」卡亮「放到这里收回」。别的栏的 Host 卡不接（数据里带设备 id，不同就不接）。
3. 鼠标：`SlopDraggable`（移动过一指距离才算拖，点照旧）。触屏：长按（`LongPressDraggable` 的手势）不动松手 = 菜单；长按后移动 = 拖、菜单不出。做不稳就只留菜单，写进报告。
4. 放下 = 走第 3 段同一个 `setTermAdopt`（带撤销提示）。
5. 测试：鼠标拖进 / 拖到别栏不发 / 拖回收回 / 点一下照旧 / 没 `adopt` 拖不起来；触屏长按不动出菜单、长按后移动变拖、上下滑照旧滚。
6. 单独合进本机 main；small-fixes SF-261218-03 改 [x]，写全部合并提交号。
