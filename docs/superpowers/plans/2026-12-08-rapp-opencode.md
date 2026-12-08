# rapp 适配 OpenCode CLI 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 rapp 里用 OpenCode v2 的全屏界面，和用 Claude Code、Codex、agy 没有落差。

**Architecture:** 只读屏和 OSC 7501，不碰 OpenCode 的文件和服务接口。先在本机探查（P0），实测值落进记录文档和样本；P1–P4 只用实测过的值，各自单独合并。

**Tech Stack:** Rust（`rust/term`）、Dart/Flutter（`gui/`）、Python 3 标准库 + tmux（探查脚本）。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-opencode-design.md`

## Global Constraints

- 只适配 OpenCode v2 的全屏界面；不做 v1，不给 `opencode mini` 做卡片和状态。
- 不读 `opencode.db`、配置、日志；不接它的本地服务接口和 ACP；不写它的配置、不装插件。
- 不做自动回应。认不出来就不给按钮。
- 不升协议号；新字段都可缺省。
- 另外三家的全部现有测试不改一行照样过。
- 改到 `host-core` 对照表引用的文件，同一个提交里看 `host-core` 要不要跟。
- 分支 `feat/opencode`，worktree `.worktrees/opencode`；不改版本号、不推送、不发版。
- 这台 Mac 多个 session 共用：长测试 `nice -n 19`，最多 1–2 路。

## 关卡

**P0 的结果和规格对不上时：先改规格、找用户确认，再做 P1 以后的。** P1–P4 的任务在 Task 4 里按实测值写细，之前不开工。

---

## P0 探查

探查一律用隔离的目录（`XDG_CONFIG_HOME`、`XDG_DATA_HOME`、`XDG_STATE_HOME`、`XDG_CACHE_HOME` 都指到临时目录），不动用户自己的 OpenCode。模型用不用登录的免费模型。工作目录只放玩具文件。

### Task 1: 探查工具

**Files:**
- Create: `probes/opencode-p0/probe.py`（从 `probe/phone-v1a-2` 的同名脚本改：根目录、尺寸可配、隔离目录）
- Create: `probes/opencode-p0/rec.py`（pty 录制：原样转发，另存程序的每次输出和每次的字节数）

- [x] 起一个 `rapp-term run -- opencode`，`probe.py screen` 看得到首屏，`probe.py ps` 看得到 `fg`
- [x] `rec.py` 录一段，`.reads` 的总和等于 `.bin` 的长度

### Task 2: 量十件事（规格 §6 P0）

**Files:**
- Create: `docs/superpowers/measurements/2026-12-08-rapp-opencode-p0.md`

每一件写清：做法、次数、屏幕原文、结论、没验过的。

- [x] 1 状态：一轮普通对话、一轮放行、一轮提问、一轮子 agent、一轮出错，各自的 7501 原文
- [x] 2 退出：在 shell 里起 OpenCode，干净退出和被杀各一次，看 `ps` 和 `fg`
- [x] 3 前台程序名：`status` 里的 `fg`，默认方式和 `--standalone` 各一次
- [x] 4 确认框：命令、改文件各看一次屏；允许一次、拒绝、Esc 各重复 5 次，用文件在不在判断成败；「总是允许」1 次
- [x] 5 提问框：单选、多选、一次几个问题
- [x] 6 窄屏：40、50、60、120 列的首屏、回答完、确认框（回答中没单独录）
- [x] 7 命令：逐个试压缩、用量、搜历史，复核 `/new`、`/models`、`/sessions`、⇧Tab
- [x] 8 恢复：有历史、没有历史、带目录三种 `--continue`；从 `--help` 抄带值的选项
- [x] 9 发送：多行括号粘贴加回车，5 次
- [x] 10 Host：`start` 设成 `["opencode"]`，用私有的数据目录走一遍巡检和提醒（只走了组件发的请求，没跑组件本身，见记录）

### Task 3: 样本

**Files:**
- Create: `rust/term/testdata/ps/opencode-turns.bin`、`opencode-turns.reads`
- Modify: `rust/term/testdata/ps/README.md`（写明这一份是自己录的）
- Create: `gui/test/term/reflow_samples/opencode-*.json`

- [x] 状态样本含：启动、干活、等放行、干活、做完、退出
- [x] 屏幕样本含：120 列和窄屏的回答、确认框、提问框
- [x] 搜一遍样本，没有邮箱、家目录、UUID、密钥

### Task 4: 对照规格，写细 P1–P4

- [x] 逐条对照规格 §5、§6、§7，对不上的改规格，并在规格里标明「P0 改」
- [ ] 找用户确认改过的规格。**确认之前停在这里**
- [ ] 按确认后的规格把 P1–P4 写成带测试和签名的任务（含 Review Focus），补进本文

---

## P1–P4

等 Task 4。分期照规格 §6：P1 状态、恢复、命令条；P2 手机回复卡；P3 手机阅读和卡片内容；P4 Host、文档、文案。
