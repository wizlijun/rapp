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

没有测。按规格 §11：`--allow-once` 退出码 6，`--deny` 送 `Esc`。Codex 的确认框上报成什么样（`msg` 的格式）也没测；照 Claude Code 的格式读得出的照读，读不出的是字面类。

## 顺带核对的：harness 的全部放行选项（规格 §4.10）

`claude --help`、`codex --help`、`opencode --help` 里能看到的：

| harness | 选项 |
| --- | --- |
| Claude Code 2.1.340 | `--dangerously-skip-permissions`、`--allow-dangerously-skip-permissions`、`--permission-mode bypassPermissions` |
| Codex 0.172.0 | `--dangerously-bypass-approvals-and-sandbox`、`-s/--sandbox danger-full-access`、`-c` 里写 `danger-full-access`。规格里的 `--yolo` 这一版没有列出，判定里留着 |
| OpenCode 2.4.5 | `--auto` |
