# 执行权限 第 ③ 份：Host 启动检查、「放行」页

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 规格 §4.10：`host` 组件启动、重开 Host Agent 终端之前，查到全部放行就不启动；§4.3、§4.9：电脑和手机上的「放行」页，人在那里放开、收回种类，看最近的记录。skill 和说明（§4.11）已在第 ② 份改完。

**Architecture:** 启动检查是 `rust/service/src/host/check.rs` 的一个函数：看启动命令（`rapp_term::gate::allow_all`）和规格表里那几个配置文件的那几项。组件每次看的时候先查，不合格就不开终端、不送启动命令，状态写原因，发 1 条 `host-allow-all` 的通知，记 1 行审计；改好了发 `clear`。「放行」页经设备之间的两个新请求：`trust`（已放开的、内置的 4 个大类、最近 7 天的记录）和 `set_trust`（放开或收回一个种类）。两个都只给用钥匙信任的设备（人的设备），和改组件设置一样。

**Spec:** `docs/superpowers/specs/2026-12-09-rapp-exec-permission-design.md`。

## Global Constraints

- 读各家配置文件只读规格 §4.10 表里那几项；文件里别的内容不进日志、审计、组件状态。读不了、格式不对：当作没有这一项。
- 放开只能由人做：`set_trust` 只认钥匙信任的设备；命令行没有放开的办法。能放开的只有内置的 4 个大类和最近 30 天记录里出现过的种类；永远要问的放不进来。
- 记录（含命令原文）只给钥匙信任的设备看，只在请求时当场从那台设备取，不经中心服务。

## 实现时定的

1. 「放行」页在电脑上是「全局设置」里的一行，打开本机的；在手机上是「设置」里的一行，先选设备再打开那台的。
2. 页的下半部分列最近 7 天、最多 200 行，新的在前；每行有「放开这一类」（永远要问的、已放开的没有）。
3. Codex 的 `config.toml` 只认顶层（第一个 `[段]` 之前）的 `sandbox_mode = "danger-full-access"`，不引入 TOML 库。
4. 启动命令里的程序不在表里：照常启动，状态写「不认识 <程序> 的权限配置，没有检查」（只在没有别的原因时显示）。

## Tasks

1. **启动检查**（`host/check.rs`、`component.rs`）：表里每一项各 1 条测试（命中、贴边不命中）；配置文件读不了、格式不对不拦；端到端：`start` 带 `--dangerously-skip-permissions` 时不开终端、状态写原因、通知 1 条、审计 1 行；改回来开了、通知清掉。
2. **`trust`、`set_trust`**（`rapp_net::msg::Op`、`service/src/trust_cmd.rs`、`peer.rs`、`hub`）：只给钥匙信任的设备；放开内置大类、记录里出现过的种类、字面类（带原文）能放；没出现过的、永远要问的不能放；每次放开、收回记 1 行审计（`who=person`、`device`）。
3. **「放行」页**（`gui/lib/pages/trust_page.dart`、`hub_client.dart`、全局设置和手机设置里的入口）：上半已放开的（能关）和内置 4 类（能开），下半最近的记录（能「放开这一类」）。widget 测试。
4. **文档和合并**：规格记下实现时定的；`tasks/todo.md` 加实机检查（§9 第 6、7、15、17、18 条）。
