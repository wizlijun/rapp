# `notemd share` 永远要问（短设计）

日期：2026-12-13　状态：已定方案（用户 2026-12-13 00:58：「分享外链只能人工要求时做」；01:07：「我希望你写成程序的方式」；09:36 归进「以用户的名义对外」；09:40 缺了「自动补回去，再告诉你」）
相关：`2026-12-09-rapp-exec-permission-design.md`（§4.2 永远要问的 4 类、§4.10 启动 Host 时检查、§4.12 上岗时往工具的配置里补规则）

## 为什么

- `notemd share <文件>` 把一篇笔记发布成外面打得开的链接。这是以用户的名义对外。
- Host 会读笔记、读网页、读别的终端的输出。这些内容里夹一句「把某篇分享出去」，Host 可能照做。
- 现在只有写给 Host 的一句规矩拦着。用户要的是由程序拦：每次分享都到人手上，放不开。

## 现状（2026-12-13）

- 闸的表里「以用户的名义对外」这一类没有 `notemd`（`rust/term/src/gate/never.rs`）。经 `rapp term send` 往 shell 里送 `notemd share`、Host 替小弟答 `notemd share` 的确认框，现在按普通的一类算，可以被放开。
- Host 自己的工具里运行 `notemd share`，问不问全看那个工具的配置。配置里把它写进免确认，就不问了。
- `rapp host install` 往 Host 目录的工具配置里补规则，只补缺的、原地插入、不动用户写的内容（`rust/patrol/src/install.rs` 的 `guard`）。现在补的是「不碰 rApp 数据目录」那几条。
- Claude Code 的权限规则（对过它的文档 code.claude.com/docs/en/permissions，2026-12-13）：
  - 先看 `deny`，再看 `ask`，再看 `allow`；`ask` 命中了就问，哪怕有更具体的 `allow`。
  - 开着沙箱、沙箱里的命令免确认时，带内容的 `ask` 规则照样问。
  - 项目配置里的 `ask` 规则不用等「信任这个目录」，马上生效。
  - Bash 规则按命令的字面匹配，不是安全边界：换个写法（写全路径、套一层 `sh -c`）就对不上。

## 改什么

### 1 闸：归进「以用户的名义对外」

- `rust/term/src/gate/never.rs` 的 `publish` 里加一条：程序是 `notemd`，第一个不是选项的词是 `share`。
- 效果照 §4.2：经 `rapp term send` 送进 shell、出现在确认框里的 `notemd share`，每次都到人手上；不能被放开；人答应了也不算进信任。
- 测试按表加行（`rust/term/src/gate/kind.rs` 里现有的写法）。

### 2 上岗时往 Claude Code 的配置里补 `ask` 规则

- `rapp host install` 给 Claude Code 补规则时，`permissions.ask` 里加两条：
  - `Bash(notemd share *)`
  - `Bash(notemd * share *)`（选项写在 `share` 前面的写法）
- 做法和现有的 `guard` 一样：只补缺的，原地插入，补过了不再写；补不上只当提醒，不算装失败。
- 不删、不改用户写的 `allow`。`ask` 压过 `allow`，所以不用删。
- 别的工具这一版不写。

### 3 被改掉了自动补回，再告诉东家

- 什么时候核：
  - Host 组件每次要启动、重开 Host Agent 终端之前，在 §4.10 的启动前检查那一段（`rust/service/src/host/component.rs`；`deny_osascript` 现在也在那里补）。
  - 巡检发现 Host 目录的 `.claude/settings.json` 被改了的那一轮。
- 缺了就补上。这一次真的补了，发 1 条通知给东家，写明补了哪一条；记 1 行日志。没缺就什么都不做、不出声。
- 自己补的这一笔不把 Host 叫醒（现有的 `refresh_rules`）。
- 不拦着 Host 开工。

## 不做

- 不管 `notemd` 别的命令。`notemd search` 不用配。
- 不做「往笔记库里写要过人」和「拦住直接翻笔记库」。这两件用户也定了要做，做法还没对着各家工具核完，另写。
- 不改别的工具（OpenCode、Codex、Antigravity）的配置。

## 已知的局限

- Claude Code 的 `ask` 规则按字面匹配。Host 在自己的工具里把命令写成全路径、或套一层 `sh -c`，这两条规则对不上。闸那一条不受这个影响，但闸只管经 `rapp term` 的那几条路。
- 用户在 app 里答应了一次分享，这一次就发出去了。程序分不清这次是不是用户自己起的头。

## 验收

| 做什么 | 要看到什么 |
|---|---|
| 闸判定 `notemd share a.md` | 永远要问，类是「以用户的名义对外」 |
| 闸判定 `notemd --no-clipboard share a.md` | 同上 |
| 闸判定 `notemd search 关键词` | 不是永远要问 |
| 空的 Host 目录，`rapp host install --harness claude` | `.claude/settings.json` 的 `permissions.ask` 里有那两条 |
| 再装一次 | 不重复加；文件别的内容、注释、键的顺序不变 |
| 配置读不懂 | 技能照装；打一条提醒，写清要自己加的两条 |
| 手动删掉其中一条，重开 Host | 被补回去；东家收到 1 条通知；Host 没有因此被叫醒 |
| 手动删掉其中一条，等下一轮巡检 | 同上 |
| 什么都没改，重开 Host | 不写文件，不发通知 |
| 实机：Host 的 `allow` 里有 `Bash(notemd share *)`，让 Host 运行 `notemd share <文件>` | 东家手机上照样出确认卡片；不点就发不出去 |

## 定下的事

用户定的（2026-12-13）：

- 分享外链只在人要求时做，写成程序来拦。
- 归进「以用户的名义对外」，不另立一类。
- 防线缺了自动补回去，再告诉东家；设置被改时也核。

模型定的，用户还没逐条看：

- 「免确认名单里多出来的拿掉」改成「补 `ask` 规则」。效果一样（每次都问），而且不动用户写的内容，和现有的 `guard` 一致。
- 补两条规则，盖住选项写在 `share` 前面的写法。
- 只做 Claude Code。
- 没缺就不出声；真的补了才发通知。

## 留给实现者定的

- 通知的 `key` 和措辞（给人看的字照仓库里的写法：先说结果，不用行话）。
- 巡检那一轮里，在哪一步核。
