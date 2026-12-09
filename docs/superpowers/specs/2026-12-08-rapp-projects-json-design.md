# 项目数据统一叫 projects

- 日期：2026-12-08
- 状态：用户 2026-12-08 确认，做第一步
- 标了【我定的】的是模型的决定，用户可以改。

## 1. 为什么

用户的原话：

> 服务中心和本机workspace.json 类似的这些，能否全部一致的统一为 projects.json 避免额外的概念搅乱用户心智

> 请记住，一个月后的版本要完全去掉workspace的同步写

界面上早就叫「项目」，存的地方却叫 `workspace`，而且有三份、两种格式：

| 在哪 | 格式 |
|---|---|
| 中心服务的 `workspace` 文档 | 按键存：`items`、`order`、`gone`、`alias` |
| `devices/<id>/workspace.json` | `{"at","doc"}`，`doc` 同上 |
| `shared/workspace.json` | 旧的 `{"version":1,"projects":[…]}`，只为老版本写 |

`rapp ctx` 在 0.15.146、0.15.147 里找不到项目，就是把第三种格式当成了第一种。

## 2. 做完以后

| 在哪 | 内容 |
|---|---|
| 中心服务的 `projects` 文档 | 按键存，格式不变 |
| `shared/projects.json` | `{"at","by","doc"}`，`doc` 和中心服务那份一样 |

- 本机只有这一份。`devices/<id>/` 下不再放。【我定的】当初挪到 `devices/<id>/` 是怕和 `shared/` 的 git 同步打架，git 同步已经去掉了。放在 `shared/` 还有个好处：没有设备编号时也能存，命令行也能直接读。
- 「常用」和「自由区」的设备也在这份数据里，跟着走，不另拆文件。【我定的】

## 3. 选过的做法

| | 做法 | 代价 | 结论 |
|---|---|---|---|
| 1 | 直接改名 | 没升级的设备还在写旧名字，两边的项目各走各的 | 不选 |
| 2 | 新版 app 两个名字都读写 | 两份文档要互相合并，每台设备都在搬，容易来回覆盖 | 不选 |
| 3 | 中心服务把两个名字当成同一份，app 只写一个 | 中心服务要先升级；没升级时 app 继续用旧名字 | **选这个**【我定的】 |

## 4. 第一步：改名，带过渡（现在做）

### 4.1 中心服务

- 内部只有一份，叫 `projects`。`GET`、`PUT` 写 `workspace` 或 `projects`，读写的都是它，`at` 和 `base` 也是同一个。
- `GET /prefs/v1/all` 两个名字都带。每次写成功，`prefs.projects` 和 `prefs.workspace` 各推一次。老 app 不认识新名字，会忽略。
- `/v1/routes` 里 `prefs` 那一项多一个 `"projects": true`，表示认得新名字。
- `prefs.json` 里两个名字都存，内容一样，退回上一版时老的中心服务还读得到。启动时两份都有，取 `at` 大的；只有 `workspace`，就当成 `projects`。

### 4.2 app

- 中心服务带 `"projects": true` 就用 `projects`，否则用 `workspace`。一次连接里只用一个。
- 记账（`local/center-sync.json` 的 `synced`）固定用 `projects` 这个键。`workspace` 那个键以后不再动，退回上一版时它和旧文件对得上。
- 本机这份不是这台上次存的（从旧文件搬来的、别的设备写的、读不了、没有文件），就在 `projects` 的记账里记成「见过，但对不上」，下次连上两边按键合并。只有真的没见过这个中心服务，才把同名项目合成一个。文件比记账旧（上次没写进去）也一样处理。否则 app 会以为已经同步，再保存时用旧的盖掉中心服务上新的。为此 `shared/projects.json` 多存一个 `by`：写它的设备编号。【我定的】
- 比较一条有没有改过时，不看字段的先后。【我定的】中心服务存回来的字段按字母排，app 现在因此把每个项目都当成改过，两台各改一个项目时会互相盖掉。
- 启动时这样读：
  1. 有 `shared/projects.json`，就用它。
  2. 没有，读 `devices/<id>/workspace.json`；再没有，读 `shared/workspace.json`。读到就写成 `shared/projects.json`。
  3. 新旧都有，而且 `devices/<id>/workspace.json` 的 `at` 更晚（退回过老版本，在那里改过），就按键合并，`at` 取比两边都晚的时间。旧的不更晚就不看它。
- 已经并进别的项目的（`alias` 里有），又随旧的一份回来：和目标同名就再并一次，成员也并进去；名字不同就留着，宁可多一个，不丢。已经删掉的项目，不参加同名合并。
- `shared/projects.json` 读不了，照现在的办法：改名成 `.bad`，提示「项目和常用没有读到」，然后走第 2 条。
- 从这一版起，app 不再写任何 `workspace.json`。旧文件先留着不动，只为退回上一版时有东西可读；第二步删。
- 项目里不认识的字段，保存时原样留着。【我定的】现在会丢掉。先做这一点，第二步才能把仓库地址放进项目里（§5.3）。

### 4.3 命令行

- `rapp ctx`：`projects` 和 `workspace` 都问，用 `at` 大的那份。问不到就读 `shared/projects.json`，没有再读 `shared/workspace.json`。
- `rapp center prefs`：有 `projects` 时不列 `workspace`。

### 4.4 文字

- 数据目录的 `README.md` 和它在 `gui/lib/data_dir.dart` 的副本、`services/center/api/prefs.md`、`api/samples/prefs.ndjson` 都改成 `projects`。样本现在的格式和 app 真正写的不一样，一起改对，并让命令行的测试也读这份样本。
- 用户数据目录里已有的 `README.md` 不改：它可能被用户改过。

## 5. 第二步：完全去掉 workspace（2027-01-08 起发的版本）

期限是用户定的。到期就做，不因为还有设备没升级而推迟；做之前列出哪些设备还没升级，告诉用户。

### 5.1 去掉的

- 中心服务不再应答 `workspace`：`all` 里没有，不推送，不存，单独读写回 404。
- app 不再用旧名字。碰到没升级的中心服务，直接用 `projects`（它收任何名字）。
- `rapp ctx` 不再问 `workspace`。
- app 删掉旧的 `devices/<id>/workspace.json` 和 `shared/workspace.json`。条件是 `shared/projects.json` 已经写好，而且旧文件不更晚。

### 5.2 留下的

只留一次性的「读旧的」：本机没有 `projects.json` 时读旧文件，中心服务的 `prefs.json` 里只有 `workspace` 时当成 `projects`。否则跳过中间版本、直接升上来的人会丢项目。

没升级的设备从这时起不再同步项目，本机的照常能用，设置页显示还没同步。升级以后，它的改动按键合并进来，不丢。

### 5.3 顺带

`rapp ctx` 记的仓库地址（中心服务的 `context` 文档）并进各自的项目里，再少一个概念。这件事到时另写，不算在本规格的验收里。`local/ctx.json` 记的是这台的目录，每台不同，仍在 `local/`。

## 6. 不做

- 代码里的类名（`Workspace`、`WorkspaceDoc`）这次不改。有 48 个文件用到，用户看不见，改了容易和别的 session 冲突。【我定的】
- `apps.json` 也有 `shared/` 和 `devices/<id>/` 两份，但名字是一致的，这次不动。

## 7. 会出问题的地方

| 情况 | 结果 |
|---|---|
| app 先升级，中心服务没升级 | 用 `workspace`，和今天一样 |
| 中心服务先升级，app 没升级 | 老 app 用 `workspace`，和新 app 看到同一份 |
| app 退回上一版，有中心服务 | 先显示升级那天的项目，连上后换成最新的 |
| app 退回上一版，没有中心服务 | 显示升级那天的项目。再升级，两边的改动合在一起 |
| 中心服务退回上一版 | 它读到两份文档，app 换回用 `workspace`。再升级时取 `at` 大的 |

## 8. 验收

第一步：

1. 用一份真实的旧数据目录启动新版：项目、常用、自由区和顺序都不变，出现 `shared/projects.json`，旧文件的内容和修改时间没变。
2. 新中心服务，一台老 app、一台新 app：各改一个不同的项目，两台都看到两处改动。删掉一个项目，不会回来。
3. 老中心服务，两台新 app：照常同步。
4. §7 的三种「退回上一版」各走一遍，没有丢项目，没有冒出重复的同名项目。
5. 给一个项目加一个不认识的字段，在新 app 里改它的名字，字段还在。
6. `rapp ctx ls hemory` 在新、老中心服务上，以及关掉中心服务时，结果一样。`rapp center prefs` 里只有 `projects`。

第二步：

7. 从 0.15.147 的数据目录直接升到第二步的版本：项目都在，旧文件删掉了。
8. 中心服务的 `all` 和 `prefs.json` 里没有 `workspace`。在源码里搜 `workspace.json` 和 `"workspace"`，和项目有关的只剩 §5.2 的一次性读取。

## 9. 交付

- 第一步是一个分支，中心服务、app、命令行一起改，合并进本机 `main`。
- 合并时在 `tasks/todo.md` 写上第二步和期限 2027-01-08。
