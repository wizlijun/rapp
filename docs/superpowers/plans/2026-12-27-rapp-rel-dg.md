# 可靠性第 1 步 D、E、G（rel-dg）计划

- 日期：2026-12-27。分支 `feat/rel-dg`，worktree `.claude/worktrees/rel-dg`，从 main 53ff41230（0.15.279）开。
- 规格：`docs/superpowers/specs/2026-12-19-rapp-reliability-step1-design.md` 的 §7（D）、§8（E）、§10（G）；实现时定的细节补在同一份规格的 §7.7、§8.6、§10.7，没有另起一份。
- F（备份）归 rel-f，不碰。A、B、C 已在 main（feat/reliability-1）。
- 每步先写测试再写代码，一步一提交。

## E 技能跟着版本走（先做：D 的 `host_skills` 要读它）

- [x] E1 `rust/patrol/src/install.rs`：`skills_state`、`refresh`；`install` 写 `AGENTS.md` 时记一笔。测试：§8.2 六种情况各一条（换了的换了，不该动的字节不变）；refresh 后 `round` 不报规则文件被改。
- [x] E2 `rust/patrol/src/round.rs`：`skills-note.json`，下一次叫醒的话尾带一句，只一次。测试。
- [x] E3 `rust/service/src/host/component.rs` + 新的 `host/skills.rs`：每轮运行开始时在线程外跑 `refresh`，记日志、写 note；叫醒的话尾带 note，送出去才删。
- [x] E4 IPC `host_health`（`rust/service/src/host/health.rs`）带 `skills`；`rapp host status` 多一段「技能」。

## D 体检

- [x] D1 `Ping` 回复加 `v`、`now`（`rust/service/src/peer.rs`）；IPC `hosts_ping`。
- [x] D2 `host_health` 的 `host` 部分：组件每看一次把 `down` 写进 `State`；Host 终端的 `ps`、多久了、起因。
- [x] D3 中心服务名单记最近一次换（`switched`），进 IPC `state`。
- [x] D4 `rust/cli/src/doctor.rs`：不做 IO 的判断函数 + 检查表 + 「怎么办」的表 + 打印 + `--json` + 退出码；`args.rs` 加命令和帮助一行；`main.rs` 接上。测试照 §11.1 第 19–25 条。

## G 终端里的 AI 工具找得到 Host

- [x] G1 `rust/term/src/ai_start.rs`：工具表（五行）、`term.json` 的 `hostHint`/`hostHintText`/`hostHintTools`、环境变量。测试：§11.1 第 35–38 条里不用起 shell 的部分。
- [x] G2 Host 组件写/删 `local/host-now.json`；本机服务启动先删。holder 读它和 `term.json` 决定带不带。
- [x] G3 三个钩子（zsh、bash、fish）加那句话；`rust/term/tests/shell_hook.rs` 加测试（真 shell，沙箱里可能跑不了，写明）。
- [x] G4 续接：不用改 `resume.rs`。记下来的是人敲的那一行，续接命令里本来就没有那句话；`tests/host_hint.rs` 钉住「接回时只出现一次」。
- [x] G5 `rapp --help` 头三行（`host_health`，1 秒）。测试第 40 条的纯函数部分。
- [x] G6 `integrations/AGENTS-files.md`、`integrations/claude-code/rapp-files/SKILL.md` 各加一条。

## 收尾

- [ ] 全量：改到的 crate 的 `cargo test`、`cargo clippy --workspace --all-targets -- -D warnings`、Windows 交叉 clippy。没动 Dart 就不跑 flutter。
- [ ] `tasks/todo.md`：§11.2 里 D、E、G 的真机检查；「能力目录」一节第 ⓪ 条（手动重装技能）划掉。
- [ ] README 两份加 `rapp doctor` 和那句话怎么关。
- [ ] Windows 包 `crew/rel-dg-win/`；报告 `crew/rel-dg-report.md`。
