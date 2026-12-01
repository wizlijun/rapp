# 服务端组件 实现计划（第一阶段）

**规格：** `docs/superpowers/specs/2026-12-01-rapp-service-components-design.md`（下文「§」指它）；系统资源的行为见 `2026-11-26-rapp-device-load-design.md`；AI 用量见 `2026-12-01-rapp-device-tokens-design.md`。

**分阶段（§11）：** ① 注册表 + `components.json` + 协议 + 系统资源迁成组件（行为不变）——本计划；② 界面的组件设置页和 CLI；③ AI 用量组件（单独计划）。

**分支：** `feat/service-components`（worktree `.worktrees/components`）。

## 构建者的决定（§11 留下的）

- **组件接口**：trait `Component<E>`（`spec`、`supported`、`check`、`run`、`off`）+ 注册表 `Components<E>`。`E` 在服务里是 `State`，单测里是测试自己的类型，所以注册表能脱离整个服务单独测。组件按 `Vec` 的顺序列出，就是界面上的顺序。
- **状态推送**：不挂在 `watch_terms` 上，单开一条 `watch_components` 流。原因：终端会话关着时 hub 不开 `watch_terms`，组件变化就送不到；老 hub 收到 `watch_terms` 里多出的一行会当成空的终端列表。`watch_components` 第一行是整份列表，之后每次变化再发整份；老设备回 `unknown op`，hub 记为 `unsupported`。
- **运行身份 `user`**：本阶段只声明（`RunAs`），没有路由到用户会话的 worker；第一个 `user` 组件（AI 用量）在 ③ 里一起做（§7）。

## 做了什么

**服务（`rust/service`）**
- `components/mod.rs`：注册表。开着的组件各由一个 supervisor 跑：任务 panic / 返回错误 / 自己结束 → `error` 带原因，按 10 s、1 min、5 min、之后每 5 min 重启（跑满 5 min 算稳定，退避重新计）；关掉时给 3 s 收尾，超时就掐掉（`component_stuck`）。同一时间只处理一个开关（`gate`），快速来回切按顺序落地，不会同时跑两份。状态带代号（`gen`），已停掉的那次运行再报状态会被丢掉。保存的配置不合法 → 用默认值跑，状态 `degraded`「配置有误，已用默认」。
- `components/file.rs`：`<home>/components.json`（0600，临时文件 + rename）。缺文件 = 全部默认；坏文件 = 全部默认、记 `components_unreadable`、文件不动，用户保存一次才重写；不认识的组件和字段原样保留；版本号更高的文件照读、保留它的版本号。
- `components/serve.rs`：`components`、`watch_components`、`set_component`（设备之间）和 IPC 的 `components`、`set_component`。读谁都能读（同 `load`）；改要密钥信任的设备（同 `no_lock`），拒绝记 `component_refused`，成功记 `component_set`（带 `by`），两者进访问记录。`config` 必须带读到时的 `rev`，对不上回 `{ok:false,error:"stale",component:{最新的}}`。
- `load/component.rs`：系统资源组件 `load`，默认开、无配置。第一次采到样本才算 `running`。关掉：停采样、清空 1 小时历史；`load` / `watch_load`（设备之间和 IPC）回 `component_off`，开着的 `watch_load` 发一行 `component_off` 后结束；`load_all` 里这台是 `component_off`。服务里没有采样（登录前实例、testkit 不给 `LoadOpts`）时仍回 `unknown op`，和以前一样。
- `status` 多了 `components_unreadable`。`Service::stop` 掐掉所有组件。

**协议（`rust/net/src/msg.rs`）**：`Op::Components`、`Op::WatchComponents`、`Op::SetComponent {id, on?, config?, rev?}`。不改图形协议版本。

**hub（`rust/hub`）**
- `components.rs`：每台在线设备一条 `watch_components`，事件 `{"event":"components","id",components:[..]}`；老设备 `{"event":"components","id","unsupported":true}`。命令 `{"cmd":"components","id"}`、`{"cmd":"set_component","id","component","on"?,"config"?,"rev"?}` → `{"event":"set_component","id","component"}`，`stale` 时加 `"stale":true`。
- `load.rs`：`component_off` 结束的 watch 记为 `Off`（不是要重试的失败），GUI 收到 `{"event":"load","id","off":true}`；`watch_components` 看到 `load` 又开了，立刻重开 `watch_load`。

**CLI**：`rapp load` 里关着的设备写「未开启」，`rapp load pick` 不选它。

**GUI（`gui/lib/hub_client.dart`）**：`load` 的 `off` 和 `gone` 一样收掉这台的余力（设备列余力行、「需要你」的资源行都跟着消失）；新增 `components` 表（按设备存 `watch_components` 最近一次的列表），供 ② 的界面用。

## 测试

- `service` 单测：`components::file`（7 个）、`components::tests`（13 个：默认、文件关掉默认开的、开关、快速来回切、rev/stale、新配置重启、坏配置用默认、坏文件、未知/不支持、panic 退避时间点（暂停时钟，0/10/70/370/670 s）、卡死被掐、状态推送、stop_all）。
- `testkit/tests/components.rs`（8 个）：默认列表、关掉后 `load`/`watch_load`/IPC/`load_all` 都是 `component_off` 且开着的流结束、再开回来有数据、重启后开关保留、坏文件、`watch_components` 跟着变、密码连接不能改、密钥设备改了记 `by`、受信 hub 列出/开关/stale。
- `testkit/tests/hub_load.rs`：`a_switched_off_load_is_off_and_comes_back`。
- `cli`：`switched_off_row`。`hub`：`end_tests`、`components::tests`。
- 现有 device-load 的测试全部照过（组件默认开）。

## 第二阶段（已做，2026-12-01）

- 界面：`gui/lib/components_model.dart`、`gui/lib/ui/components_page.dart`（每台设备的「<设备名> 的组件」页、全局设置「组件」、设置钩子 `componentSettingsPages`），全景设备列标题旁「⋯ → 组件…」，手机「设置 → 组件」，「需要你」里「组件设置读不出来，已按默认运行」。本机走 IPC `watch_components`（新加），系统资源关掉时本机的余力行跟着收掉，再打开时重新开 `watch_load`。
- 命令行：`rapp components [设备] [--json]`、`on|off`、`set`；IPC 的 `components` / `set_component` 带 `device` 时由本机服务转给那台设备。

## 原先留给第二阶段的清单

- 组件设置页（设备菜单「组件…」、全局设置「组件」）：开关、离线灰掉、`error` 显示原因和「重试」、「正在开启…」。
- 设备列按组件顺序放卡片，关着的不占位置；旧设备（hub 发 `unsupported`）当作只有系统资源。
- 「需要你」：`status.components_unreadable` 为 true 时提示 `components.json` 读不出来。
- 设备下线时 hub 不发 `components` 的 gone，GUI 自己按在线状态处理（离线灰掉）。
- `rapp components [设备] [--json]`、`on|off`、`set`（§8.4，退出码 0/3/5）。远端设备要经本机服务转发，和 `rapp load` 一样。
- 「清除这个组件的数据」和 `<home>/components/<id>/`：系统资源没有盘上数据，等 AI 用量（③）一起做。
