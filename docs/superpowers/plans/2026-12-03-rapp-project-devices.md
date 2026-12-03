# 项目全景里的设备 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 项目/自由区的全景里本机列常驻；设备可以贴项目，贴了的设备在该项目全景里常驻（列里只放该项目的会话）。

**Architecture:** `Project` 加设备 id 名单，随 workspace.json 和 workspace 同步走；`MainState` 给出查询和改动；全景墙在 scope 里保留本机列和名单里的设备列；设备列头加「#」打开项目勾选列表（复用 `project_tags.dart` 的 `_TagList`，不带自由区和新项目）。

**Tech Stack:** Flutter/Dart（gui/）。

**Spec:** `docs/superpowers/specs/2026-12-03-rapp-project-devices-design.md`

## Global Constraints

- workspace 版本号不变；`devices` 可选，空时不写出。
- 会话列表、「需要你」、「其他 N 个项目」不看设备名单。
- 计数行筛选（`wallFilter`）打开时保持现状。

## Review Focus

- 名单里的设备不在主机列表里（没添加）：不出现在墙上，也不报错。
- 删项目再撤销：名单跟着回来（`Project` 对象整体恢复）。
- 自由区里本机列也常驻，名单不起作用。
- `devices` 不是字符串列表：当作坏文件（和 `pinned` 一样）。
- 本机没有设备 id（iOS 无服务）：本机列不出「#」。

---

### Task 1: 数据和状态

**Files:** Modify `gui/lib/ui/workspace_store.dart`, `gui/lib/ui/main_state.dart`; Test `gui/test/ui/workspace_store_test.dart`, `gui/test/ui/scope_state_test.dart`

**Produces:**
- `Project(id, name, [members, pinned = false, List<String>? devices])`，`final List<String> devices`
- `MainState.projectsOfDevice(String id) -> List<String>`（项目顺序）
- `MainState.tagDevice(String deviceId, String projectId, bool on)`（存 workspace）
- `MainState.deviceInScope(String id) -> bool`（当前是项目且名单含 id）

- [ ] 测试 `devices round-trip, default empty, not written when empty, bad type is a bad file`
- [ ] 测试 tagDevice 加入/移出/重复加入不重复，deviceInScope 只在该项目里为真
- [ ] 实现，跑测试，提交

### Task 2: 墙

**Files:** Modify `gui/lib/ui/overview.dart`（`scopeCols`）；Test `gui/test/ui/overview_test.dart`

- [ ] 测试：项目甲里 `column-local`（折叠或展开）在；m2 贴甲后 `column-m2` 出现且没有 `block-m2/b1`；`count-devices` 变 `2/…`；自由区里本机在、贴了甲的 m1 不因名单出现
- [ ] 实现：scope 里保留 `c.id == null || c.entries.isNotEmpty || state.deviceInScope(c.id!)`
- [ ] 跑测试，提交

### Task 3: 「#」和勾选列表

**Files:** Modify `gui/lib/ui/project_tags.dart`（`_TagList` 的 `onFreeZone`、`onCreate` 可空，空则不显示那一行；新 `showDeviceTagList(context, at, {state, deviceId})`），`gui/lib/ui/overview.dart`（`_Column` 头部 `TagMark`，key `column-<id|local>-tags`；本机用 `monitor.status.id`）；Test `gui/test/ui/overview_test.dart`

- [ ] 测试：点 `column-m2-tags` → `tag-list` 里有各项目、没有 `tag-row-free-zone` 和 `tag-new`；点 `tag-row-<甲>` 后 `s.projectsOfDevice('m2')` 含甲，列表还开着；标记显示「#」
- [ ] 实现，跑测试、`flutter analyze`、全量 `flutter test`，提交
