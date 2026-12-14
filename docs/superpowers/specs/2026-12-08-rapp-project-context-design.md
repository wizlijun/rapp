# 项目的上下文入口写在仓库的 CONTEXT.md 里，rapp 只管指路

- 日期：2026-12-08。状态：**用户 2026-12-08 确认（原话「1」）**。§5 的存法、§3 的两条拒绝规则是模型替用户定的，写在「范围和缺口」里。
- 实现计划：`docs/superpowers/plans/2026-12-08-rapp-project-context.md`。
- 讨论过程在 sotvault 的 `project/rapp/`：`2026-12-08-claude-rapp-project-context-entries-design.md`。之前这件事叫 Workspace，现在并进「项目」，不再有「空间」这个词。
- 本文不改代码。

## 0. 先知道 3 件事

1. **入口表跟着仓库走。** 它是仓库里的一个文件，`git pull` 就同步了。多人协作时每个人拿到的是同一张表。
2. **rapp 只指路。** rapp 记两样：这个项目的上下文仓库是哪个，它在这台主机的哪个目录。别的都在表里。
3. **表里没有密钥。** 只写地址。凭据归鉴权中心，那是另一份设计。[^auth]

## 1. 你的原话

| # | 原话 |
| --- | --- |
| W1 | 这一块，我期望是和project 来的。每个project切换时，都应该有一套共享的上下文。可以是项目的git、issues系统、wiki系统等。 |
| W2 | 自由区则是个人的vault 和各自的git，不做project那样的强制共享上下文空间。 |
| W3 | 在project那个维度，我们可以在其中设置一些上下文的入口，或服务的入口，当加入的新的主机时，host知道到哪里去找上下文。 |
| W4 | 目前各个主机上git都是已经设置好的，所以只需要git push pull就可以保持同步。但需要有一种灵活的机制，保证同一个project下的各个主机都知道去哪里保持上下文统一。 |
| W5 | 以hemory那个项目来定，现在他是多人协作的项目 |
| W6 | issues和wiki在ones.com上mcp可访问。工单系统在其他的saas上，也可以mcp访问 |
| W7 | 请以业内的最佳实践的一些服务的mcp作为设置项目 |
| W8 | 保底可以是一套纯文本git同步的项目级的vault git仓库，如rapp-vault |
| W9 | 可以要也可以不要，要就是多一个默认的xxx-vault仓库，不要就是在同一代码仓内承担这个能力 |
| W10 | Workspace 统一称为project的概念，减少额外的空间概念 |

rapp 自己的 issues 和讨论稿先不搬，留在 sotvault。这是你对选择题答的「3」。[^talk] 这一步之前叫 Workspace。按 W10，统一并进「项目」，不再有「空间」这个词。12 月 5 日的构想是背景。[^concept]

## 2. 模型：3 个名词，3 条命令

对用户只说 3 个词：项目、项目的上下文、自由区。下面的 3 个名词是「项目的上下文」里面的零件。

| 名词 | 是什么 |
| --- | --- |
| 上下文仓库 | 一个 git 仓库。可以是专门的 `xxx-vault`，也可以就是代码仓。一个项目只有一个 |
| 入口表 | 上下文仓库根目录的 `CONTEXT.md` |
| 本机目录 | 上下文仓库在这台主机上拉到了哪 |

| 命令 | 做什么 |
| --- | --- |
| `rapp ctx init` | 在当前仓库的根目录写一份 `CONTEXT.md` 模板 |
| `rapp ctx here` | 告诉 rapp：某个项目的上下文仓库就是这个目录 |
| `rapp ctx ls` | 打印某个项目的入口表。新主机上没有仓库时，打印仓库地址和下一步 |

新主机加入时是这样的：

```
Host 运行        rapp ctx ls hemory
rapp 回答        hemory 的上下文仓库是 git@…/hemory-vault.git，这台还没有。
                 拉下来以后，在里面运行 rapp ctx here hemory
Host 拉仓库，运行 rapp ctx here hemory
Host 再运行      rapp ctx ls hemory      → 入口表
```

## 3. 入口表的写法

`CONTEXT.md` 分两段。开头的 frontmatter 是给程序读的表。后面的正文是给人和 AI 读的约定，rapp 不解析。

```markdown
---
entries:
  - use: 代码
    kind: git
    where: git@github.com:acme/hemory.git
  - use: 需求、缺陷和知识库
    kind: mcp
    where: https://acme.ones.com/…
    note: ONES。每个人用自己的身份授权
  - use: 工单
    kind: mcp
    where: https://mcp.plain.com/mcp
    read-only: true
  - use: 讨论稿和会议记录
    kind: dir
    where: notes/
---

# hemory 的上下文

- 需求先在 ONES 里建，再开分支。
- 没定的想法写进 notes/，不进代码仓。
```

| 键 | 必填 | 说明 |
| --- | --- | --- |
| `use` | 是 | 这一行是干什么用的，一句话 |
| `kind` | 是 | `dir`、`git`、`mcp`、`api` 四选一；`api`：接口地址 |
| `where` | 是 | `dir`：相对仓库根的路径。`git`：仓库地址。`mcp`：服务地址。`api`：接口地址。键必须有，值可以先空着（比如 ONES 的地址还没填），`ls` 里显示「（还没填）」 |
| `read-only` | 否 | 默认 `false`。`true` 表示约定只读不写 |
| `note` | 否 | 一句补充 |
| `class` | 否 | 这一行是哪一类资料：`code`、`issues`、`tickets`、`wiki`、`notes`、`canvas`、`other` 七选一（见画布规格 §7.4） |

- 只认这 6 个键（`class` 可选，取值见画布规格 §7.4），frontmatter 顶层只认 `entries`。同一个仓库最多 1 行 `class: canvas`。出现别的键就报错并指出是哪一行。这样表里放不进「token」「password」这类东西。
- 每个值是一行字符串。`where` 里不允许出现 `@` 前带口令的地址（`https://用户:口令@…`），出现就报错。
- `dir` 的路径不许跳出仓库（不许有 `..`，不许是绝对路径）。
- 表可以是空的。没有 `CONTEXT.md` 的仓库，`rapp ctx ls` 说「这个仓库还没有入口表」并提示 `rapp ctx init`。

## 4. 预设

`rapp ctx init --with <名字,名字>` 会在模板里写好这些行。不带 `--with` 时，这些行以注释的形式列在模板里，想用哪行就去掉注释。

| 名字 | 用途 | 地址 |
| --- | --- | --- |
| `linear` | 需求和缺陷 | `https://mcp.linear.app/mcp` |
| `jira` | 需求和缺陷 | `https://mcp.atlassian.com/v2/mcp` |
| `confluence` | 知识库 | `https://mcp.atlassian.com/v2/mcp` |
| `notion` | 知识库 | `https://mcp.notion.com/mcp` |
| `github` | 代码托管和 issues | `https://api.githubcopilot.com/mcp/` |
| `ones` | 需求、缺陷和知识库 | 每个团队不同，留空让人填 |
| `plain` | 工单 | `https://mcp.plain.com/mcp` |
| `intercom` | 工单 | `https://mcp.intercom.com/mcp` |
| `pylon` | 工单 | `https://mcp.usepylon.com` |
| `vault` | 讨论稿和记录 | `kind: dir`，`where: notes/` |

地址是 2026-12-07 查各家文档得到的。[^mcp] 实现时逐个再核对一次，对不上的那行留空。

## 5. rapp 存什么，存在哪

| 存什么 | 存在哪 | 谁能看到 |
| --- | --- | --- |
| 项目 → 上下文仓库的地址 | 中心服务的一份新文档，名字叫 `context` | 你所有的设备 |
| 项目 → 本机目录 | 这台设备的 `local/ctx.json` | 只有这台 |

- `context` 文档的内容：`{"v":1,"projects":{"<项目 id>":{"repo":"<仓库地址>","devices":["<设备 id>",…]}}}`。`devices` 是有这个项目本机目录的设备，`rapp ctx here` 加上本机的 id，只记 id 不记路径（画布规格 D28）；旧版只读 `repo`，多出的键不影响它。
- `local/ctx.json` 的内容：`{"v":1,"projects":{"<项目 id>":{"dir":"<绝对路径>","repo":"<仓库地址>"}}}`。`repo` 是一份本机副本，中心服务连不上时用。
- 项目的名字和 id 来自现有的项目数据：先读中心服务的 `workspace` 文档，读不到就读 `shared/workspace.json`。
- **不改 `workspace.json`。** 这是模型定的。原因：界面每次保存都整份重写它，不认识的字段会被丢掉。[^code] 中心服务的文档名是开放的，老版本的 app 会忽略不认识的名字，所以新开一份最安全。[^code]

## 6. 3 条命令的细节

### 6.1 `rapp ctx init [--with 名字,…]`

- 在当前目录所在仓库的根目录写 `CONTEXT.md`。根目录的找法：从当前目录往上，第一个含 `.git` 的目录。`.git` 是文件也算（git worktree 里就是文件）。
- 已经有 `CONTEXT.md`：不覆盖，说明已经有了，退出码非 0。
- 不在 git 仓库里：报错。
- 写完打印两行：文件在哪；下一步是 `rapp ctx here <项目>`。
- 不运行 `git add`，不提交。

### 6.2 `rapp ctx here <项目> [目录]`

- `目录` 不写就是当前目录所在仓库的根目录。
- 从目录的 `.git/config` 读出 `origin` 的地址。只读文件，不运行 git。在 worktree 里，从它指向的公共目录读。读不到就让用户用 `--repo <地址>` 给。
- **地址里带口令就拒绝。** 有人把令牌写在 `origin` 的地址里（`https://用户:令牌@…`）。这样的地址不存本机、不传中心服务，报错并请用户用 `--repo` 给一个干净的地址。
- 中心服务里这个项目还没有仓库地址：写进去。已经有而且不一样：不改，打印两个地址，提示加 `--replace` 才换。
- 写 `local/ctx.json`。
- `<项目>` 认名字或 id 的前几位。对不上、或者对上不止一个：列出候选，退出码非 0。

### 6.3 `rapp ctx ls [项目] [--all] [--json]`

- 不写项目：从当前目录往上找仓库根。它是哪个项目的本机目录，就打印哪个。都不是但有 `CONTEXT.md`，照样打印这张表，第一行说明「这个仓库还没有绑到项目上」。
- `--all`：每个绑了上下文仓库的项目各打印一段。
- 这台没有本机目录：打印仓库地址和下一步，退出码非 0，和「出错」用不同的退出码。
- `CONTEXT.md` 写错了：指出是哪一行、错在哪，不打印半张表，退出码非 0。
- `--json`：同样的内容，给 Host 读。字段：`project`、`repo`、`dir`、`entries`（每项 5 个键，有 `class` 时多一个 `class`，`dir` 类多一个 `path` 绝对路径和 `exists`）、`notes`（正文）。

打印的样子：

```
hemory
上下文仓库  git@github.com:acme/hemory-vault.git
本机目录    /Users/bruce/git/hemory-vault

用途                类型  在哪
代码                git   git@github.com:acme/hemory.git
需求、缺陷和知识库  mcp   https://acme.ones.com/…        ONES。每个人用自己的身份授权
工单                mcp   https://mcp.plain.com/mcp       只读
讨论稿和会议记录    dir   /Users/bruce/git/hemory-vault/notes

约定
- 需求先在 ONES 里建，再开分支。
- 没定的想法写进 notes/，不进代码仓。
```

`dir` 那一行在目录不存在时，后面写「不在」。正文最多打印 40 行，超出的写「还有 N 行，见 CONTEXT.md」。

## 7. 不做的，和不能发生的

**这一步不做：**

- rapp 不运行 `git clone`、`pull`、`push`。同步靠各台已有的 git。
- rapp 不改任何 AI 工具的 MCP 配置，不装钩子。
- 没有界面。「项目属性·上下文」那一页以后再做。
- 自由区没有入口表。
- 不检查 MCP 服务通不通，不检查有没有授权。接上鉴权中心以后再加一列。
- 不替你建 `xxx-vault` 仓库。

**不能发生：**

- 表里出现密钥，而 rapp 照常打印。
- `CONTEXT.md` 写错时打印出半张看起来正常的表。
- `rapp ctx` 的任何一条命令改了仓库里除 `CONTEXT.md` 以外的文件。

## 8. 考虑过的 3 种做法

| # | 做法 | 取舍 | 结论 |
| --- | --- | --- | --- |
| 1 | 入口表存在你的中心服务里 | 你自己的设备之间同步很方便。别人看不到，多人项目用不了 | 不选。hemory 是多人项目 |
| 2 | 入口表是仓库里的一个文件，rapp 只记「哪个仓库」 | 多人天然同步，离了 rapp 也能读。新主机要先拉仓库才看得到表 | **选这个** |
| 3 | 把上下文字段加进项目数据，在界面的项目属性里编辑 | 最顺手。要改界面和同步，老版本会把新字段丢掉 | 以后在 2 的基础上加界面 |

## 9. 验收

1. 在 hemory 的仓库里运行 `rapp ctx init --with ones,plain`，根目录出现 `CONTEXT.md`，里面有这两行。再运行一次，被拒绝，文件没变。
2. 运行 `rapp ctx here hemory`，再运行 `rapp ctx ls hemory`，打印出表。在仓库的子目录里不带参数运行 `rapp ctx ls`，结果一样。
3. 在第二台主机上（没有这个仓库）运行 `rapp ctx ls hemory`，打印仓库地址和下一步，退出码非 0。
4. 第二台拉下仓库、运行 `rapp ctx here hemory` 以后，`rapp ctx ls hemory --json` 的 `entries` 和第一台一样，只有 `dir` 的绝对路径不同。
5. 关掉中心服务，第一台的 `rapp ctx ls hemory` 照常工作。
6. 往表里加一行 `token: abc`，`rapp ctx ls` 指出那一行并拒绝打印。把 `where` 改成带口令的地址，同样被拒。
7. 一台还没升级的设备打开 rapp、改一次项目名，`rapp ctx ls hemory` 的结果不变。

## 10. 留给实现的人定的

- frontmatter 用现成的库解析还是手写。只需要认第 3 节这一种写法。
- 退出码的具体数字，照 CLI 现有的习惯。
- 读写中心服务的文档：`rust/cli/src/center.rs` 里已经有读的函数，补一个写的。写的时候带 `base`，遇到 409 重读再写一次。[^code]
- 模板里注释的写法。

## 11. 之后接上的两件

1. **Host 的常驻说明里加一句：** 进入一个项目时先运行 `rapp ctx ls`。等 host 组件合并后再加，不在这一步里。
2. **鉴权中心：** `rapp ctx ls` 给 `mcp` 行多打一列「金库里有没有这家的钥匙」。[^auth]

## 范围和缺口

- **第 5 节「新开一份中心服务文档」是模型定的，** 你之前看到的短设计只说了「rapp 只存仓库地址」。
- **第 3 节拒绝未知键、拒绝带口令的地址，第 6.2 节拒绝带口令的仓库地址，是模型加的，** 为的是把「表里没有密钥」变成能检查的规则。
- **预设的地址没有逐个实测。**
- **ONES 的 MCP 地址每个团队不同，** 模板里留空。

[^talk]: 用户 2026-12-07 在 rapp 项目对话里的说法。W6 是连着的两句。
[^concept]: sotvault 的 `project/rapp/2026-12-05-rapp-workspace-design-concept.md`。
[^code]: rapp 仓库 main：`gui/lib/ui/workspace_store.dart` 的 `toJson` 只写它认识的字段；`services/center/api/prefs.md` 说任何合法名字都是一份文档，app 忽略不认识的名字，写入用 `base` 防冲突；`rust/cli/src/center.rs` 已有 `GET /prefs/v1/all`。
[^mcp]: 2026-12-07 查到的各家官方文档。Linear 另有只读地址 `…/mcp/readonly`。
[^auth]: 鉴权中心的设计稿还在 sotvault：`project/rapp/2026-12-08-claude-rapp-auth-center-vault-and-passes-design.md`。它要先在 Mac 上验证，过了再进本仓库。
