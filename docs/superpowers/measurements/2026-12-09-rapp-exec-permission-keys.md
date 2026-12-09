# 实测：各程序答权限确认框的键，和「信任这个目录吗」会不会上报（2026-12-09）

为执行权限规格 §11 的两件事。这台 Mac：Claude Code 2.1.340、Codex 0.172.0、OpenCode 2.4.5。

## Claude Code 2.1.340

**启动时的「信任这个目录吗」：会上报。** 在一个新目录里用 `rapp term open --cwd <新目录> -- claude` 开终端，9 秒后 `rapp term ls --json` 里这一行：

```
"ps": {"app": "claude-code", "kind": "permission", "msg": "trust this folder", "seq": 1, "state": "blocked"}
```

屏幕上是两个选项，光标默认在第一个：

```
 ❯ No, exit
   Yes, I trust this folder

 Enter to confirm · Esc to cancel
```

- 送 `Down` 后光标到「Yes, I trust this folder」（`rapp term read` 看到的）。所以「允许这一次」是 `Down`、`Enter` 两个键；拒绝是 `Esc`。
- 实现：`msg` 等于 `trust this folder` 判定为 `trust-dir`（`rust/term/src/gate/prompt.rs`），`--allow-once` 送 `Down`、`Enter`（`rust/term/src/serve/commands/gated.rs` 的 `allow_keys`）。

**跑命令、读写文件的权限确认框**：`msg` 是 `approve <工具>: <内容>`。允许这一次是 `1`、拒绝是 `Esc`：手机上的「允许」「拒绝」从 0.15.x 起就送这两个键（`gui/lib/phone/reply_table.dart` 的 `_claudeKeys`），实机一直在用。这次没有另外再测。

## OpenCode 2.4.5

rapp-term 已有专门的假键：`Opencode-Allow-Once`（看一眼屏幕，确认是同一个确认框再按 Enter）、`Opencode-Reject`。见 `docs/superpowers/measurements/2026-12-08-rapp-opencode-p0.md`。

## Codex 0.172.0

2026-12-09 在 0.15.169 上实测。用 `codex -a on-request -s read-only` 开在一个新目录里（这台 Mac 的 `~/.codex/config.toml` 是 `approval_policy = "never"`、`sandbox_mode = "danger-full-access"`，平时不弹框）。

- **启动**：先问要不要升级（「Update now / Skip / Skip until next version」），这个画面不上报，`ps` 为空；Esc 跳过。之后没有问「信任这个目录吗」。
- **确认框上报**：只有 `state=blocked:kind=permission:app=codex`，**没有 `msg`、没有 `ask`**。判定按空文字算字面类，`kind` 是 `lit:e3b0c44298fc1c14`（空串的 sha256）：**每个 Codex 确认框都是同一个字面类**。
- **画面**：

```
  Would you like to run the following command?
  Environment: local
  Reason: 沙箱阻止在当前工作目录创建 a.txt。是否允许提权运行 touch a.txt？
  $ touch a.txt
› 1. Yes, proceed (y)
  2. Yes, and don't ask again for commands that start with `touch a.txt` (p)
  3. No, and tell Codex what to do differently (esc)
  Press enter to confirm or esc to cancel
```

- **允许一次**：在终端里按 `y`（光标默认在 1，Enter 也是）：「✔ You approved codex to run touch a.txt this time」，命令运行。
- **拒绝**：`rapp term send <终端> --deny --answer <seq>` 送 `Esc`，返回 0：「✗ You canceled the request to run touch b.txt」，命令没运行；Codex 同时结束这一轮（「Conversation interrupted」）。
- **命令行**：送数字 `1` 返回 6；`--allow-once` 返回 6（没有 Codex 的允许键）；只带 `--note` 返回 0，审计记下了意见。
- **手机卡片**：只有「进去看」，没有「允许」「拒绝」。
- **之后改成的样子**（fix/codex-prompt）：rApp 从画面上读「Would you like to run the following command?」下面 `$ ` 开头的那几行，读出来的写进 `ps.ask`（一行且没碰到右边 = 读全了）。读全了的按命令判定，Host 放开了这一类时 `--allow-once` 送 `y`；手机卡片有「允许」= `y`、「拒绝」= `Esc`，没读全的只有「拒绝」。别的确认框（改文件、联网）还是不读：空文字的字面类，**永远不算放开**，「放行」页也不给「放开这一类」。
- **顺带**：`--allow-once`、`--deny` 配一个已经过时的 `--answer`，报「没有东西可送；写文字或 --keys…」、退出码 2；送数字配过时的 `--answer` 报「终端的状态变了」、退出码 3。已改成一样报「状态变了」。

## 顺带核对的：harness 的全部放行选项（规格 §4.10）

`claude --help`、`codex --help`、`opencode --help` 里能看到的：

| harness | 选项 |
| --- | --- |
| Claude Code 2.1.340 | `--dangerously-skip-permissions`、`--allow-dangerously-skip-permissions`、`--permission-mode bypassPermissions` |
| Codex 0.172.0 | `--dangerously-bypass-approvals-and-sandbox`、`-s/--sandbox danger-full-access`、`-c` 里写 `danger-full-access`。规格里的 `--yolo` 这一版没有列出，判定里留着 |
| OpenCode 2.4.5 | `--auto` |
