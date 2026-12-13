# 收活时报「用到了哪几条经验」——实现计划

规格：`docs/superpowers/specs/2026-12-13-rapp-host-lesson-used-design.md`（2026-12-13 定稿）。
分支 `feat/lesson-used`，工作目录 `.worktrees/lesson-used`。

## 分层（「留给实现者定的」第 1 条）

- **判断放在服务的 IPC 层**（`rust/service/src/term_cmd.rs` 的 `handle`），只管本机的 `term_end`：
  - 「调用的是本机 Host 的终端」：`State::host_now` 的 `term` 等于这次的 caller。这是 Host 组件给 Host 终端打标记时写进去的，ai_usage 也认它。
  - 「Host 目录在哪」：同一个 `host_now.dir`。
  - 「要结束的终端是它开的」：仍由 rapp-term 的 `end_own` 判断（`check_owner` 是唯一判断的地方）。给 `end_own` 加一个 `check: true`：只查，不结束，答 `{ok, term, name}`。服务不另抄一份「是不是它开的」。
  - 结束别的设备上的终端：不问。Host 在别的设备上开不了终端（model tier spec §3），那边的终端不会是它开的。
- **数和读写放在 rapp-patrol**：新模块 `rust/patrol/src/lessons.rs`：读经验文件里带序号的条目、解析 `--used`、追加 `.rapp-host/used.jsonl`、数。`Config` 加 `files.lessons` 和 `lessons`。
- **CLI**：`rapp term end <编号> --used …`（`rust/cli/src/term.rs`），`rapp host lessons [--json] [--dir]`（`rust/cli/src/host.rs`）。

## 服务里 `term_end` 的流程

1. 不是本机、没有 caller、caller 不是 Host 的终端、`host_now` 没有 → 照旧，`used` 不管。
2. 读 `rapp-host.json`（读不了按没开处理）。`lessons.ask` 是 false、`files.lessons` 是 null、经验文件没有或没有带序号的条目 → 照旧，不记。
3. 先问 serve `end_own` + `check`。被拒（不是它开的 5、找不到 1……）→ 原样回，不记。
4. `used` 没带 → 回 `{error: "no used", lessons: [...]}`；带了不存在的序号 → `{error: "bad used", unknown: [...], lessons: [...]}`。CLI 都按退出码 2，打印怎么写 / 现有的序号和题。终端不动。
5. 都对 → 真的 `end_own`。答 `ok` 才追加一行；没结束成（拒绝、连不上、说不准）不记。写不进去：结束照算，回答里带 `used_error`，CLI 在 stderr 提一句，退出码 0。
6. 这次 end 照旧留 term-log 一行（新的两个错误码进 `KNOWN`）。

## 记录（spec §2）

`{"at_ms","day","term","name","lessons":[…],"titles":{"3":"…"}}`，用 `store::append_line` 追加到 `<Host 目录>/.rapp-host/used.jsonl`。`day` 是本机日子。`term`、`name` 取 check 那一步 serve 答的。

## 解析（「留给实现者定的」第 2 条）

- 经验文件：行首正好是 `## ` 再接数字；数字后面是行尾、空白或 `.` `、` `:` `：` `)` `）` `-` 之一，去掉这些分隔和空白后剩下的是题。`###`、`## 3D 打印` 不算。代码块（```）里的不算。同一个序号出现两次，取第一次。
- `--used`：`none`（大小写都行）是空；否则用英文逗号、中文逗号、顿号、空白分开，每段是正整数；重复的去掉，排序。空的、有不是数的 → CLI 用法错，退出码 2。

## 数（spec §3）

- 对每个序号：含它的行，按 `term` 分组，每组取最早一行。次数 = 组数；日子 = 这些最早一行的 `day` 去重数；最后一次 = 含它的所有行里最晚的 `day`。
- 够候选：次数 ≥ `uses` 且日子 ≥ `days`。久没用到：今天 − 最后一次 > `demote_days` 天。
- 收了几次活 = 行数；报「没有」= `lessons` 为空的行数。坏行跳过。
- 记录里有、文件里没有的序号：题用记录里最晚一行的，标「文件里没有了」。

## 配置

`files.lessons`（文字或 null，默认 `LESSONS.md`，旧名 `经验.md` 照别的文件一样回落）；`lessons`：`ask` true/false，`uses` 1–100，`days` 1–100，`demote_days` 1–3650。不认识的键报错。`rapp host init` 写的默认配置**不加**这两项（整项不写就用默认，老版本读新配置也不会因此报错）。

## `rapp host lessons` 的排法（「留给实现者定的」第 3 条）

按序号从小到大，一条一行：

```
3 小弟一直在用 Sonnet：用到 3 次，2 个日子，最后 2026-12-13，够候选
4 测试全过就收了：用到 1 次，1 个日子，最后 2026-09-01，久没用到
7 （文件里没有了）旧题：用到 1 次，1 个日子，最后 2026-12-01
9 没用到过的：用到 0 次
一共收了 5 次活，2 次报了「没有」
```

`--json`：`{"ok":true,"lessons":[{"n","title","uses","days","last","candidate","stale","gone"}],"ends","none","rules":{"uses","days","demote_days"}}`。

## 派活技能

`integrations/host/rapp-host-dispatch.md` 第 6 步照 spec §5 加一段。

## 任务

1. patrol：`Config` 加两项 + 测试；`lessons.rs`（解析、追加、数）+ 单元测试（覆盖验收里「同一个终端 3 行」「同一个日子」「91 天前」「够候选」）。
2. rapp-term：`end_own` 的 `check` + 测试。
3. 服务：`term_end` 的流程 + 单元测试（假 serve，覆盖验收第 1–8 行的服务那一半）。
4. CLI：`--used` 解析、两个新错误码的话和退出码、`used_error` 的提示；`rapp host lessons` + 测试。
5. testkit 端到端（真的 rapp-cli、服务、rapp-term、Host 组件）：验收第 1–8 行。
6. 技能文字；`tasks/todo.md` 记下发版后要 Host 看的一行。
7. 门禁：相关 crate 的 cargo test、`cargo clippy --workspace --all-targets -- -D warnings`；合进本机 main 后在 main 上再跑一遍。
