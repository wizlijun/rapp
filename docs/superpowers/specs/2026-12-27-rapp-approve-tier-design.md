# 审批分档（approve-tier）设计

2026-12-27 · 清单第 7 条 · 分支 `feat/approve-tier`

## 1. 要解决的问题

AI 工具（Claude Code、Codex、agy、OpenCode、dsh-tui）在终端里要权限时，手机卡片和电脑「需要你」只有「允许一次」。
人在外面靠说话指挥时，每一步都要掏手机点一下，工作流就断了。用户原话见 GTM 汇总「痛点-审批」第 10 批：
「Approve once 弹窗彻底废掉语音免手操作」，同时又不敢全自动放行。

要加两档：

- **这一会话放行**：同一个会话里，同一类请求以后自动放行；会话结束就失效。
- **这个项目放行**：同一个项目里，同一类请求以后自动放行；在「放行」页能看到、能撤。

底线不变：危险命令照样每次问，放行规则管不到它们。放行了什么都留记录，手机和电脑都能看、能撤。

## 2. 现在是怎么做的（读代码得出）

- 权限问的内容：Claude Code / agy 报 `approve <Tool>: <what>`（`ps.msg`），OpenCode / Codex / dsh-tui 的框从屏幕上读（`ps.ask`）。
  `rapp_term::gate::classify_prompt` 把它判成 `Verdict`：`Never(四类之一)`、`Kinds([...])`（`cargo test`、`git commit`、
  `read-file`、`write-in-dir`…）或 `Literal`（认不出）。
- 永远要问的四类在 `gate/never.rs`：追不回的删改、花钱、以用户的名义对外、改安全设置本身。卡片上的「撤不回」在
  `gate/words.rs::danger`（和手机 `reply_table.dart::riskOf` 同一张表）：rm、git clean、git reset --hard、git push、
  npm/cargo publish、gh pr merge、gh release、curl 发数据。
- 「允许一次」的键在 `serve/commands/gated.rs::allow_keys`（Claude Code `1`、agy `1`、Codex `y`、dsh `a`、OpenCode
  `Opencode-Allow-Once`）。人的回答走 `reply_term` → rapp-term serve `Req::Reply` → 记审计（`audit_person_answer`）。
- `trust.json` + 放行页只管 **Host 终端** 能自己答什么（执行权限规格）；人对普通终端的权限问，现在没有任何「以后都放」。

## 3. 做法

### 3.1 「同一类」是什么

就是放行闸已有的种类：`classify_prompt` 给出的 `Kinds`。一问里有几类（`cargo build && cargo test`），每一类都被放行了才自动答。
放行时，这一问的每一类都记下来。【我定的】

### 3.2 底线：哪些永远不给分档

下面这些既不出分档按钮，也不会被任何规则自动答，只能「允许一次」：

1. `Verdict::Never`：四类永远要问的。
2. 卡片上标「撤不回」的（`words::danger` 命中任一段）。
3. 认不出的（`Verdict::Literal`）：看不透就不能说「同一类」。【我定的】
4. 「信任这个目录吗」（`trust-dir`）：它本来就是一次定终身，不用分档。
5. 标了「外部风险」的终端（外部风险卡片规格 SF-261217-05 §3）：外面的人能对它说话，不给分档。【我定的】
6. 改权限的：`chmod`、`chown`、`chgrp`（去掉 `env`、`nice` 这类外壳后也算），以及任何 `sudo` 开头的命令。底线：改权限类每次问。
   （森·太一 2026-12-27 定。）

前 1–5 条用现有代码判定。第 6 条只加在「能不能分档」这一处（`gate/tier.rs` 的 `changes_rights`），不改危险判定表
（`never.rs`、`words.rs`）：改权限的命令不会因此变成卡片上的「永远要问」或「撤不回」，只是永远不能分档放行、也不会被规则自动答。

### 3.3 会话

会话 = 这个终端里这一次运行的 AI 工具：终端 id + holder 进程号 + 工具（`ps.app`）。【我定的】下面任一条成立就失效，规则当场删掉：

- 扫描时这个终端不在了（完整扫描才算）；
- holder 进程号变了（终端被重开、恢复）；
- `ps` 没了，或者换了工具；
- 终端自己的 shell 回到了提示符（`prompt == true`）：工具退出了。

### 3.4 项目

项目 = 终端当前目录往上第一个有 `.git` 的目录；没有就是当前目录本身（和卡片标题里的项目名同一个算法 `project_of`）。
规则记绝对路径。项目规则不进 Host 终端：Host 能自己做什么只看 `trust.json`。【我定的】

### 3.5 记在哪

`local/approve.json`，和 `trust.json` 同一个目录，只在本机，不同步、不经中心服务：

```json
{"version": 1, "rules": [
  {"id": "p:/Users/x/git/a:cargo test", "scope": "project", "kind": "cargo test", "project": "/Users/x/git/a",
   "since": 1767000000, "device": "<人所在设备 id>", "text": "cargo test -p rapp-term"},
  {"id": "s:term:pty:k1:4242:claude-code:write-in-dir", "scope": "session", "kind": "write-in-dir",
   "term": "term:pty:k1", "holder": 4242, "app": "claude-code", "project": "/Users/x/git/a", "since": 1767000000,
   "device": "...", "text": "approve Edit: /Users/x/git/a/src/x.rs"}
]}
```

rapp-term serve 和 rapp-service 都会写：照 `trust.json` 的做法，旁边一个 `approve.json.lock` 锁住整个读改写，经本进程自己的临时文件换上。
读不了或格式不对就当没有规则（什么都不自动答）。

### 3.6 谁能放行

只有人：在 app 或手机上按分档按钮，经 `reply_term` 送两个假键之一：`Rapp-Allow-Session`、`Rapp-Allow-Project`。
它们从不送进终端。rapp-term serve 收到后：

1. 这个终端此刻还停在同一问（`seq` 对得上、`state=blocked`、不是 question / auth），否则 `changed`；
2. 这一问可以分档（§3.2），否则 `always ask`；
3. 按「允许一次」的键答这一问（和人按「允许一次」一样），答上了才记规则；
4. 审计一行：`via=answer`、`who=person`、`decision=allowed_session` 或 `allowed_project`、`kind`=这一问的各类。

终端里的程序用 `rapp term send` 发这两个键：和卡片键一样算那个终端的，一律不认（`origin.rs` 的判断加上它们）。

### 3.7 自动答

rapp-term serve 每秒看一次（只在 `approve.json` 里有规则时）：

- 先按 §3.3 清掉失效的会话规则；
- 对每个停在权限问上的终端：可以分档、每一类都被「这个会话」或「这个项目」的规则盖住，就按「允许一次」的键答，带上这一问的 `seq`
  （问题变了就答不上，不会答错）。同一问只答一次。
- 审计一行：`via=answer`、`who=rule`、`decision=allowed_by_rule`、`by`=用上的规则 id。

不按工具自带的「总是允许」（Claude Code 的「2. Yes, and don't ask again」）：那样规则就跑进工具自己的设置里，rApp 看不到、撤不掉，
也守不住底线。【我定的】

### 3.8 看和撤

「放行」页（电脑：全局设置 → 放行；手机：设置 → 放行 → 设备）加一节 **「审批放行」(Approvals you allowed)**：

- 每条写：哪一类（用 `text` 当例子）、范围（「这个会话 · 终端名」或「这个项目 · 目录名」）、什么时候、在哪个设备上放的；
- 每条一个「撤掉」(Revoke)。撤掉马上生效，留一行审计（`via=approve`、`decision=closed`）。

本机的直接读写数据目录里的 `approve.json`（和放行页读 `trust.json` 一样）；别的设备的经 hub：`trust` 的回复多带一个 `approve` 列表，
撤掉用新命令 `set_approve {"id", "rule"}`，只答钥匙信任的设备（和 `set_trust` 一样）。

### 3.9 卡片上怎么出

设备在终端行上多给一个 `tier`（只在这一问可以分档时有）：`{"project": "<项目目录名>"}`。app 看到才出两个按钮：

- 「这个会话都允许」(Allow for this session)
- 「在 <项目名> 里都允许」(Allow in <project>)

放在「允许一次」下面，次要样式。旧设备没有 `tier`：照旧只有「允许一次」。

## 4. 不做什么

- 不写任何 AI 工具自己的权限文件（`.claude/settings*.json` 本来就是「改安全设置本身」）。
- 不让 Host 或别的终端代人放行，也不让 Host 用这两档答别人的问。
- 不按时间过期；项目规则一直有效，直到有人撤掉。
- 不同步到别的设备，不经中心服务。
- 不改危险判定的表（`never.rs`、`words.rs`）；§3.2 第 6 条只在分档这一处判断。要改表先问森·太一。
- 不给 question（选项问）、plan（计划审批）、auth（登录）分档。

## 5. 和别的模块的边界

- **执行权限（`trust.json`）**：只管 Host 终端自己能做什么。`approve.json` 管的是人对 AI 工具权限问的分档。两个文件、两套规则，互不放行对方。
- **外部风险**：标了外部风险的终端不给分档、不自动答。
- **原地回答（answer-in-place）**：终端窗口里的 y/n 行只管 rApp 自己的卡片，不加分档。
- **审计**：新加 `decision`：`allowed_session`、`allowed_project`、`allowed_by_rule`；新加 `who=rule`、`via=approve`。旧 app 不认识这些值，照原样显示。

## 6. 兼容

- 旧设备 + 新 app：行上没有 `tier`，不出分档按钮；`trust` 回复里没有 `approve`，「审批放行」一节不显示。
- 新设备 + 旧 app：没人发分档键，设备照旧。
