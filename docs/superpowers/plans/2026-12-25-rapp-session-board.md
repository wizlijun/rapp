# 画布上的 agent 会话运行看板（通用）实现计划

需求：RAPP-261224-02（sotvault `project/rapp/issues/RAPP-261224-02-画布agent会话运行看板.md`）。决策记录：画布规格 §10.1.1。分支 `feat/rt-board`。

只改 Python 和画布页（TS、Dart），不改 Rust、不改原生代码，不用 Windows 门禁。

## 任务

- [x] 1. 测试先写：`scripts/test-session-board.py`。分组正则（第一个匹配、一个会话只进一组、未分组）、目录和设备筛选、done 显示空闲、关掉的终端变已结束并写结束时间、按保留时长消失（默认当天结束、秒数、0）、读不到的设备不算结束、等确认只写那一句且不带权限框里的命令、时间是状态最后一次变化的时间、模板和接容器、配置报错；再用假的 rapp 端到端跑一遍 `--config`。先跑一次看它失败。
- [x] 2. `scripts/session_board.py`：不碰外面的部分（配置、分组、筛选、状态、要推的记录、模板、接容器）。
- [x] 3. `scripts/canvas-live-sessions.py`：读 `--config`（默认 `canvas/在干活.board.json`）；写死的泳道、项目、小修编号挪进默认配置；写了 `container` 的走容器模式；每份配置各有自己的锁和缓存。`canvas-live-sessions.sh` 带 `--config` 时不顺带刷 bpml。原来的 `scripts/test-canvas-live.py` 不改，照样过（「在干活」效果不变）。
- [x] 4. 画布页：`live.ts` 只在等确认时画那一句，第一行右边写记录的时间；`draw.ts` 把不在工作、tone 是 idle、带会话的卡片画灰；`canvas.css`；重新打包 `gui/assets/pages`。vitest 改原来「在干活卡片显示最后一句」的期望，加新行为的测试。
- [x] 5. app：`MainState.canvasLive` 只在等确认时带 `msg`；`gui/test/canvas/live_test.dart` 加一条。
- [x] 6. 规格 §10.1.1、本计划、`tasks/todo.md` 的真机步骤。
- [x] 7. 门禁：两份 Python 测试和 `test-canvas-days.py`、vitest + tsc、`flutter analyze`、`flutter test test/canvas/`。
- [x] 8. 本机实跑：测试画布 `canvas/rt-board-test.canvas`（只在本机，不进 git）接上看板，截图放 crew/rt-board-shots/。
- [ ] 9. 真机：见 `tasks/todo.md`「会话运行看板」。

## 不做

- 画布权限隔离（规格 §10.1.1「留的口子」）。
- 任何项目的具体配置（编号格式、目录、画布）进 rApp 仓库。
