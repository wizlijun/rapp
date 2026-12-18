# 一台设备只认一个 Host 终端

日期：2026-12-18｜状态：已定（东家 12-18 22:4x）｜代码：`rust/service/src/host/plan.rs`、`rust/term/src/pty/fg.rs`

## 起因

小红B（agy 的 Host）22:34 换了新终端（名字、目录都对，标着 Host，agy 在跑），`rapp host send --on` 却连着回 `down`。
根因：组件靠「前台程序名 = 启动命令第一个词」认 Host 在跑（`plan::front`）。agy 在有的机器上前台名是 `antigravity`，
对不上，`Mem::run` 一直空，过了启动的 90 秒就判 down。标记（`mark`）只看名字，所以出现「标着 Host、组件说没在跑」。

## 规矩

任何时候一台设备只有一个终端算 Host：标 `host_agent` 的那个，也是组件认的那个（`pick`）。

1. **认谁是 Host 终端**：名字等于设置里的 `name`（组件用 `open_named` 开，rapp-term 不让重名，手动开的会叫 `<name>-2`）。
2. **认 Host 程序在跑**：前台程序和启动命令第一个词同名（不分大小写），或是它的别名（`fg::same_prog`，
   目前只有 `agy` ↔ `antigravity`、`antigravity-cli`）。AI 用量（`ai_usage::runs`）用同一张表。
3. **老终端在、Host 在跑**（前台是它，或前台换成别的程序但没看到它退出）：继续用老的。新冒出来的同名终端不标、不结束、
   不往里打字；组件原因写「有不止一个终端叫这个名字，Host 只用标着 Host 的那个，别的没动」。
4. **老终端没了，或 Host 在老终端里退回了 shell**：同名终端里只有一个在跑 Host 程序，就认下它（标记、`mem` 一起跟过去，
   `rapp host send` 不再回 down）；不往老终端里敲启动命令。
5. **都不在跑、又不止一个同名**：和以前一样，谁都不认，原因「有不止一个终端叫这个名字」，由东家定。
6. 标记和 `Mem::run` 由同一个 `pick` 决定，所以「标着 Host 的终端在跑 Host 程序」时 `can_send` 不会判 down
   （测试 `the_marked_terminal_running_the_hosts_program_is_never_down` 对每个能设的 AI 工具、每个前台名都查）。

## 为什么这样选

- 两条路（重新上岗 / 认下新终端）选**认下**：代码本来就按名字认下新终端（`see_row` 换终端），缺的只是认不出 agy；
  重新上岗会结束一个正在干活的 Host，丢对话，还要等 50 秒。
- 不加「目录是 Host 目录」这条：名字已经是组件自己开终端时定的，rapp-term 保证不重名；`named` 的回答里没有 cwd，
  加它要改 rapp-term 的协议。别的名字的终端（`zsh-3`、`<name>-2`）里跑 Host 程序，组件不认、不标、也不说，这次不管。
- 别名表放在 rapp-term（`fg.rs`），服务里认 Host 和算 AI 用量共用，以后再有程序换前台名只改一处。

## 不变的

重新上岗遇到同名的多个终端照旧拒绝（`SAME_NAME`）；`at_rest`、`greet_to` 照旧只看唯一同名终端（多个时等下一次）。
