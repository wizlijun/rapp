# 计划：`notemd share` 永远要问

规格：`docs/superpowers/specs/2026-12-13-rapp-notemd-share-always-ask-design.md`
相关：`2026-12-09-rapp-exec-permission-design.md` §4.2、§4.10、§4.12
分支：`feat/notemd-share-ask`（`.worktrees/notemd-share-ask`）

## 1 闸（`rust/term/src/gate/never.rs`）

- `check_one` 的 `publish` 加一条：程序是 `notemd`，`first_word(args) == Some("share")`。
  - notemd 6.1207.1 的全局选项（`--json`、`-q`/`--quiet`、`--no-clipboard`）都不带值，所以「第一个不以 `-` 开头的词」就是子命令。
- 测试：`rust/term/src/gate/kind.rs` 的 `never_table_row_by_row` 加行：
  - `notemd share a.md` → `Publish`，对照 `notemd search 关键词` → 不是永远要问；
  - `notemd --no-clipboard share a.md` → `Publish`，对照 `notemd a.md`。
  - 再加一个小测试：`env notemd share a.md`、`/usr/local/bin/notemd share a.md` 也算（`check` 本来就去掉包装、取程序名）。

## 2 install 补 `ask` 规则（`rust/patrol/src/install.rs`）

- 新常量 `ASK_SHARE = ["Bash(notemd share *)", "Bash(notemd * share *)"]`。
- `guard(dir, program, local: Option<&Path>)`：
  - Claude Code：有 `local` 时照旧补数据目录那 6 条；**不论有没有 `local`** 都补 `permissions.ask` 的两条（这两条和数据目录无关）。
  - OpenCode：照旧，只在有 `local` 时补。
  - 别的：不写。
  - 提醒的话按这次要补的用途拼：「不让 Host 碰 rApp 的数据目录」「分享笔记前先问你」，列出要自己加的每一条。
- `install` 不再只在 `local` 是 `Some` 时调 `guard`。
- 新函数 `ask_share(dir) -> Result<Vec<&'static str>, String>`：给 Host 目录的 `.claude/settings.json` 补缺的那几条，原地插入（`jsonc::add_item`，BOM 保留，没有文件就新建）；写了就 `refresh_rules(dir, [p])`，不叫醒 Host。返回补了哪几条。读不懂返回错误、不动文件。
- CLI（`rust/cli/src/host.rs`）：`guarded` 那一行的字改成不只说数据目录。
- 测试：
  - `the_host_is_kept_off_the_data_dir` 加断言：`permissions.ask` 是那两条；用户的键顺序不变。
  - `local` 为 `None` 的 Claude Code：只写 `permissions.ask`。
  - 读不懂：一条提醒，里面有两条 `ask` 规则的原文。
  - `ask_share`：没文件就建、补过了不写、缺一条只补那一条、注释和顺序不变、读不懂报错不动文件。

## 3 自动补回（`rust/service/src/host/component.rs`、`rust/patrol/src/round.rs`）

只在 `opts.checks` 开着、Host 的启动程序是 Claude Code（`tools::find(prog).program == "claude"`）、Host 目录在时做。

- 启动时：组件这一次运行的第一轮 `look`，以及每次 `Action::Open`（开 Host Agent 终端）之前，调 `ask_share`。
- 巡检时：`patrol()` 里一轮到期、`begin` 之前（同一个 `off_thread`），如果 `round::rule_changed(dir, ".claude/settings.json")`（和上一轮的标记不同），就调 `ask_share`。放在 `begin` 之前是因为 `begin` 拿了巡检的锁，`refresh_rules` 也要这把锁。
- 真的补了：
  - 发 1 条通知：`key` = `host-share-ask`，`level` = `info`，字：「{Host 名字} 分享笔记前要先问你，这条设置刚才缺了，已经补上：Bash(notemd share *)」（补了几条列几条）。
  - 记 1 行日志 `host_share_ask`，`{"added": [...], "via": "start" | "patrol"}`。
- 没缺：什么都不做。补不上：只记一次 `host_share_ask` `{"ok": false}`（不写路径），不拦 Host 开工，不发通知。
- `round::rule_changed(dir, key)`：没有上一轮、或 `key` 不在 `watch` 里，都算没变。
- 测试（testkit `rust/testkit/tests/host_component.rs`，假 Host，`checks: true`，临时目录）：
  - 删掉一条、组件启动（等于重开 Host）→ 补回、`host-share-ask` 通知 1 条、假 Host 没收到任何一行（没被叫醒）。
  - 开着巡检，Host 起来以后删掉一条 → 下一轮补回、通知 1 条、没被叫醒。
  - 什么都没改，组件启动 → 文件字节不变、没有 `host-share-ask` 通知。
  - `round::rule_changed` 的单元测试。

## 验收

照规格文末的表逐行跑，命令和输出贴进报告 `/Users/bruce/rapp/agent/250068177/crew/notemd-share-ask-report.md`。实机那一行写进 `tasks/todo.md`。

## 门禁

`nice -n 19`：`cargo test -p rapp-term -p rapp-patrol -p rapp-service -p rapp-cli`、testkit 里新加的和 host_component 相关的测试、`cargo clippy --workspace --all-targets -- -D warnings`。不改 Dart、不改 Windows 代码。
