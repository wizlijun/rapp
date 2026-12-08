# 项目数据统一叫 projects（第一步）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 中心服务和本机的项目数据都叫 `projects`，一种格式；没升级的设备照常同步。

**Architecture:** 中心服务内部只存 `projects`，`workspace` 是它的别名。app 按中心服务会不会新名字选一个用，本机只写 `shared/projects.json`。命令行取两个名字里 `at` 大的。

**Tech Stack:** Rust（`services/center`、`rust/cli`），Dart / Flutter（`gui`）。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-projects-json-design.md`（只做 §4）

## Global Constraints

- 不加依赖。不改版本号，不推送，不打 tag。
- 旧文件 `devices/<id>/workspace.json`、`shared/workspace.json` 不再写，也不删（读不了的 v1 照旧改名成 `.bad`）。
- `prefs` 的路由 `v` 仍是 1；新增 `"projects": true`。
- 类名 `Workspace`、`WorkspaceDoc` 不改。
- 测试用 `nice -n 19`，一次只跑一个。

## Review Focus

1. 退回老版本改过、再升级：两边的改动都在（Task 3）。
2. `shared/projects.json` 坏了或被删：从旧文件或空白开始，连上后取回最新的，不盖掉中心服务（Task 3）。
3. 文件夹同步工具把别的设备的 `projects.json` 搬过来：按第一次接上合并（Task 3）。
4. 两台离线各改一个项目，字段顺序被中心服务排过：两处都留下（Task 2）。
5. 中心服务退回上一版后，`projects` 停在旧的、`workspace` 在变：命令行用新的那份（Task 4）。

### Task 1: 中心服务的别名

**Files:** Modify `services/center/src/prefs/mod.rs`、`services/center/tests/{prefs,entry}.rs`、`services/center/api/{prefs.md,routes.md,samples/prefs.ndjson}`

**Produces:** 路由项 `{"name":"prefs","kind":"builtin","v":1,"open":true,"projects":true}`；`const PROJECTS: &str = "projects"`、`const PROJECTS_BEFORE: &str = "workspace"`。

- [ ] 样本改成 app 真正写的格式，`projects` 和 `workspace` 两份内容一样。
- [ ] 失败的测试 `projects_and_workspace_are_one_document`：`PUT workspace` base 0 at 3 → 204；`GET projects` 得到它；watch 先后收到 `prefs.projects`、`prefs.workspace`；`PUT projects` base 0 → 409，base 3 → 204；`all` 里两份相等。
- [ ] 失败的单元测试 `both_names_are_saved_and_the_later_one_is_loaded`：存盘的 `docs` 两个名字都有；载入 `workspace` at 9 + `projects` at 5 → 用 9；只有 `workspace` → 当成 `projects`。
- [ ] 实现：读写前把名字换成正名；`all`、存盘时补上旧名字；载入时合成一份。
- [ ] `cargo test`、`cargo clippy --all-targets -- -D warnings` 通过，提交。

### Task 2: 按键文档的比较不看字段顺序；项目保留不认识的字段

**Files:** Modify `gui/lib/state/{keyed_doc,doc_sync,workspace_sync}.dart`、`gui/lib/ui/workspace_store.dart`；Test `gui/test/state/center_sync_test.dart`、`gui/test/ui/workspace_store_test.dart`

**Produces:** `String canonJson(Object? v)`（`keyed_doc.dart`，各层对象的键排序后的 JSON）；`Project.extra`：`Map<String, Object?>`。

- [ ] 失败的测试：`stamp` 遇到只有键顺序不同的值，不改 `at`，返回 false。
- [ ] 失败的测试：两台经过会排序键的中心服务，离线各改一个项目的名字，再连上，两处都在。
- [ ] 失败的测试：项目带 `"repo":"x"`，`Workspace.fromJson(...).toJson()` 里还有；改名后还有；第一次接上合成同名项目后还有。
- [ ] 实现，跑这两个测试文件，提交。

### Task 3: app 用 projects

**Files:** Modify `gui/lib/state/{state_link,doc_sync,workspace_sync}.dart`、`gui/lib/ui/{workspace_store,main_state}.dart`、`gui/lib/paths.dart`、`gui/lib/data_dir.dart`、`rust/net/src/datadir/README.md`；Create `gui/test/old_workspace.dart`（`saveWorkspace` 从 lib 挪来，只给测试造旧文件）

**Produces:**
- `StateLink.prefsProjects`：bool，路由带 `"projects": true`。
- `SyncedDoc.wire(StateLink link)`：String，默认 `name`。`SyncedDoc.rejoin`：bool，默认 false；为真时 `DocSync` 在构造、`_changed`、`_pass` 里清掉这份的 `synced`、存盘、置回 false。
- `WorkspaceDoc({required String? Function() deviceDir, required String Function() sharedDir, String? Function()? device, onAdopt})`，`name` 是 `projects`，`wire` 按 `prefsProjects` 取 `projects` 或 `workspace`。`const projectsFile = 'projects.json'`。

- [ ] 失败的测试（`WorkspaceDoc`）：从设备目录的旧文件搬；只有 v1 时从 v1 搬（每条 `at` 0）；搬完旧文件字节不变，以后保存也不变；空目录不写文件；旧文件 `at` 更晚时合并，再启动一次不再合并；`projects.json` 坏了改名 `.bad`、有提示、用旧文件、`rejoin` 为真；`by` 是别的编号时 `rejoin` 为真。
- [ ] 失败的测试（`DocSync`）：新中心服务只 `PUT /prefs/v1/projects`，老的只 `PUT /prefs/v1/workspace`；只认当前名字的推送；`synced.workspace` 原样留着；`rejoin` 时本机是旧的，连上后中心服务没被盖、本机变新，离线编辑并重启后也一样。
- [ ] 实现，改动到的旧测试跟着改，两份 README 逐字一致。
- [ ] `flutter analyze`、整个 `flutter test`、`cargo test -p rapp-net` 通过，提交。

### Task 4: 命令行

**Files:** Modify `rust/cli/src/{ctx,center}.rs`、`rust/cli/tests/ctx.rs`

- [ ] 失败的测试：两个名字都有时用 `at` 大的；只有一个时用它；都读不了时读 `shared/projects.json` 的 `doc`，再没有读 `shared/workspace.json`；`api/samples/prefs.ndjson` 里的 `projects` 读得出项目。
- [ ] 失败的测试：`center::table` 有 `projects` 时没有 `workspace` 那一行，没有 `projects` 时照列。
- [ ] 实现，`cargo test -p rapp-cli`、clippy 通过，提交。

### Task 5: 真实验收和收尾

- [ ] 用真的 `rapp-center`（新旧两版）和临时数据目录走规格 §8 的 1–6；「老 app」用 `main` 的 Dart 代码。不碰用户在用的中心服务和数据目录。
- [ ] `tasks/todo.md`：第二步和期限 2027-01-08；要真设备验收的几条。
- [ ] 独立审查整个分支，修完再合并进本机 `main`。
