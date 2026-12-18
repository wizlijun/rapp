# 把文本终端交给 Host 接管，重启后自动回来（SF-261218-03）

- 日期：2026-12-18
- 状态：规格初稿（分支 feat/host-adopt-term），等小弟挑毛病、东家过目后再分段开发
- 来由：东家 2026-12-18 记在 `tasks/small-fixes.md` SF-261218-03（本机 main 5b3784a8f），要求「请系统性地设计一下，再去开发」
- 上游：`2026-12-11-rapp-host-xiaodi-design.md`（小弟规则）、`2026-12-11-rapp-card-groups-design.md`（三组）、`2026-12-11-rapp-card-menu-design.md`（卡片菜单）、`2026-12-18-rapp-kept-restart-design.md`（常驻自动重开）、`2026-12-17-rapp-external-risk-card-design.md`（外部风险）、`2026-12-09-rapp-exec-permission-design.md`（执行门禁）

## 要点（给东家看）

1. 「终端」组里的文本终端可以交给 Host：电脑上用鼠标把卡片拖到 Host 卡片上；也可以点卡片的「⋯」→「交给 Host」；手机上从 Host 卡片的「⋯」→「接管终端…」里勾。
2. 交出去以后，卡片挂到 Host 下面，标着「接管」。它停下、出错、做完，去叫 Host，不再打扰你；要你点头的确认照样找你。
3. 电脑重启、rApp 升级以后，这些终端自己回来：原来的目录、原来的对话，卡片还在 Host 下面。接不回原对话的，先只开一个空终端，告诉 Host 去接。
4. 不想让 Host 管了：「⋯」→「从 Host 收回」，或者拖回「终端」卡片上。
5. 只有你能交出去。Host 自己不能抢终端，也不能把交给它的终端关掉，只能还给你。
6. 交给 Host 不放宽任何安全检查。标了「外部风险」的卡片不能交给 Host。
7. 先只做同一台电脑：终端只能交给它所在那台电脑的 Host。
8. 分 4 段做，每段单独测、单独合并。

## 0. 名词

- **接管**（代码里 `adopt`）：东家把一个人开的文本终端交给本机的 Host 管。被接管的终端叫「接管的终端」。
- **收回**（`release`）：把接管的终端还回「终端」组，回到原来的样子。
- **接管名单**：服务（rapp-term serve）记的一组终端 id，文件 `term/adopt.json`。
- **人**：rApp 界面（本机，或输过设备密码的已配对设备；guest 不算），或者一个不在 Host、小弟、接管的终端、外部风险卡片里的进程（东家自己的终端、别的 session）。按发命令的进程认（§2.3）。

## 1. 现状（查清的，带文件和行号；行号对本机 main 5b3784a8f）

### 1.1 「谁开的」（by 链）和小弟怎么认

- 终端的「谁开的」是 `By { dev, term, name }`，`term` 是开它的终端的完整 id；人开的终端没有 by：`rust/term/src/by.rs:10-17`（说明在 `:8`）。
- 怎么记下来：serve 开终端时用 `opener()` 算出 `by_of(caller, name)`（`rust/term/src/serve/commands.rs:1522` 起），holder 启动脚本里写 `export RAPP_TERM_BY=…`（`rust/term/src/pty/launch.rs:198-199`），holder 读它（`rust/term/src/pty/holder.rs:266-268`），给终端里的程序设 `RAPP_TERM` 并去掉 `RAPP_TERM_BY`（`holder.rs:425`、`:427`）。
- 记在哪：快照 `term/saved/<key>.json` 的 `Snapshot.by`（`rust/term/src/pty/saved.rs:21` 起，by 在 `:51-53`）；活着的终端在 `Status.by`（`rust/term/src/pty/local.rs:115-117`）；列表行 `TermRow.by`（`rust/term/src/list.rs:32-34`），由 `pty_rows` 填（`rust/term/src/serve.rs:2272` 起）。**by 只在开终端时定下，之后没有改它的路。**
- Host 的终端：服务的 Host 组件按名字找到 Host 终端后发 `mark_host`（`rust/service/src/host/plan.rs:183-193`、`rust/service/src/host/component.rs:756-757`，组件停下发 `term: null` 撤掉：`component.rs:279`），serve 只放在内存（`rust/term/src/serve.rs:971` 起），列表时 `mark_host` 给那一行标 `host_agent`（`serve.rs:532`）。
- 「是不是 Host 的小弟」现在有**四份**判断，规则不一：
  - 巡检 `crew_with`：顺着 by 最多 8 步找 `host_agent` 行，上一轮的行也算（终端没了还算小弟）；没有 Host 行就一个小弟都没有：`rust/patrol/src/terms.rs:75-97`（`crew` 在 `:70`）。
  - rApp `isCrew`：同设备、最多 8 步、找到活着的 Host 行：`gui/lib/ui/crew.dart:5-18`。
  - rApp `openedByHost`：同设备、最多 8 步、by 指到给定的 Host 终端：`gui/lib/ui/term_tree.dart:55-66`。
  - 服务 `gather::who`（`rust/service/src/gather/mod.rs:295` 起）和 `ai_usage::crew_of`（`rust/service/src/ai_usage/mod.rs:573` 起）只看一层，用来记「是谁做的」和用量归属，不用来分组、叫醒。

### 1.2 谁能结束、能标；8 个和 4 个

- 「只能管自己开的」只有一处判断：`check_owner`（`rust/term/src/serve/commands.rs:666` 起，入口 `check_own` 在 `:660`），用 holder 里的真 by 和 `by::owns`（`rust/term/src/by.rs:39`）：只认直接开它的那一层。`end_own`（`commands.rs:988`）、`park_cmd`（`:1338`）、`resume_cmd`（`:1396`）、`keep_cmd`（`:1183`）、带 `--answer` 的回答（`say`，`:700` 起）都走它。不是 Host 专属：谁都只能管自己开的。
- 8 个：`MAX_CHILDREN = 8`（`commands.rs:77`）；常驻 4 个：`MAX_KEPT = 4`（`rust/term/src/serve/kept.rs:13-14`）。`opener()`（`commands.rs:1522-1531`）按调用方数它**直接**开的、活着的终端，常驻和不常驻分开数，满了回 `too many` / `keep full`。`keep_cmd` 补标常驻时同样数（`commands.rs:1197-1204`）。CLI 的话在 `rust/cli/src/term.rs:379-381`。
- 所以名额的用途是「限制一个开启者同时开多少」，防 Host 或别的程序一口气开太多；它数的是 by，不管终端归谁管。

### 1.3 常驻和 SF-261218-01 自动重开

- 常驻名单 `kept.json`：`rust/term/src/serve/kept.rs:16-36`；唯一写入口 `set_kept`（`commands.rs:1025`），只留 `saved/<key>.json` 还在的 id（终端记录没了标记跟着清）。`rapp term keep` 走 `term_keep`→`keep_cmd`（`rust/service/src/term_cmd.rs:132`、`rust/term/src/serve.rs:1025` 起），只有开它的终端能改。
- 自动重开（合并提交 05a877f0d）：serve 每 2 秒（`rust/term/src/serve/commands/restart.rs:14`）跑 `restart_round`（`restart.rs:34` 起）：在 `kept.json` 里、没活着、快照「被带走的」（`Snapshot::restorable()`，`end` 是 `signal` 或没有：`rust/term/src/pty/saved.rs:94-96`）、没人正在恢复它、没被防死循环停下的，用原 key 重开（`restart_one`，`restart.rs:93` 起，`run --restore <key> --bare`）。
- 重开后敲什么：`restart_run`（`restart.rs:148` 起）用 `resume::fill`（`rust/term/src/pty/resume.rs:191`）；对话拿不准（`latest`）只开 shell。敲之前过门禁 `restart_gated`（`rust/term/src/serve/commands/gated.rs:914`），其中「是不是 Host 的」= `restart.json` 里记的 `host`，或快照的 by 正是现在的 Host 终端（`restart.rs:157`）；`gate::decide` 对不是 Host 的一律要人点头（`rust/term/src/gate/decide.rs:19-29`）。所以**人开的常驻终端重开后，命令一律要人在「需要你」里点一次**。
- 防死循环：`restart.json`（`kept::Book`，`kept.rs:44-58`、`MOST = 3`/`WINDOW = 600` 在 `:39-41`、`may` 在 `:136`）；停下的进本机一行 `stopped`（`commands.rs:1050`），rApp「需要你」`NeedKind.keptStop`（`gui/lib/ui/main_state.dart:199-205`、`:2758` 起）。
- Windows 不做（`restart.rs:1-3`，规格 §8）。

### 1.4 放起来、接回、恢复；结束的终端不冒成卡

- `rapp term park`（`commands.rs:1338`）写 `end.how = "parked"`；`resume`（`commands.rs:1396`、`resume_key` `:1435`）同 key 重开，id 不变，按原来的常驻标记占名额（`:1456`）；`rapp term restore`（`rust/cli/src/main.rs:309-354` → `rust/service/src/ipc.rs:352-359` → `rust/term/src/serve.rs:876` 起）同样按原 key（`restore_one`）。三条路和自动重开都用原 key，所以按 id 记的 `kept.json`、`risk.json` 自然跟着走（`rust/term/src/serve/risk.rs:4-6`）。
- 同一个终端不会被开出两个：都在 `opening` 锁下再查一次「还能恢复、没人在恢复」（`restart.rs` `restart_one`、`serve.rs` `restore`）。
- SF-261215-01（合并提交 880cef63a）：结束的终端不再出「已停止」卡，`standbyEntries` 跳过终端没了的（`gui/lib/ui/main_state.dart` `_labelledNotOpen`，`if (!stopped) continue;`）；只在项目钉住的成员留一张占位卡。卡片「退出」= 结束终端 + `forget_terms` 从恢复终端去掉（`main_state.dart` `quitCard`，`gui/lib/hub_client.dart:1376-1377`、`:1412-1413`）。

### 1.5 总览分组、拖动、菜单

- 三组：Host 卡先从列表里拿出（`gui/lib/ui/overview.dart:1267-1274`，`pickHost` 在 `gui/lib/ui/host_slot.dart:21`，`hostTermOf` 在 `:28`，只在 `HostKind.on` 时有）；小弟 = `isTermApp && openedByHost(...)`（`overview.dart:1326-1330`），不论在哪个项目都挂到 Host 下（`:1331-1334`）；本机的小弟从 `LocalTerms` 里拿出（`:1345-1352`）；其余文本终端在「终端」组（`:1488-1495`）。Host 卡不在时小弟平排回原位（card-groups 规格）。
- 手机首页：`underHost: openedByHost(...)`、`crew: isCrew(...)`（`gui/lib/phone/home_model.dart:680-684`），在干活的小弟挂在 Host 卡下，小弟的做完 / 出错不进首页（`home_model.dart:627-628`）。
- **现在没有拖卡片**：总览只能拖整个设备栏（`_DeviceDrag`，`overview.dart:1178` 起；落点 `DragTarget<_DeviceKey>` 在 `:977`）。鼠标拖用 `SlopDraggable`（`gui/lib/layout/layout_area.dart:225`），触屏的布局卡不拖（`layout_area.dart:202`）。终端 app 排序是 `ReorderableListView`（`gui/lib/ui/term_apps.dart:187-217`）。卡片之间、组和组之间都拖不了。
- 长按：所有卡片长按 = 打开菜单，触屏轻震（`gui/lib/ui/card_menu.dart:786` 起，`CardGestures`）；手机首页的行（`PhoneRow`）只有点按，没有菜单（`gui/lib/phone/widgets.dart:222-251`）。
- 菜单：文本终端卡（`gui/lib/ui/session_block.dart:744-758`）有复位窗口、外部风险、退出；本机终端行（`gui/lib/ui/local_terms.dart:248-253`）同；Host 卡菜单 `hostCardMenu`（`gui/lib/ui/host_card_menu.dart:25` 起）有设置、上岗、能力目录、复位窗口、取消外部风险、下岗、退出。**没有任何「常驻」菜单项**；常驻只是卡片上的小字（`gui/lib/ui/keep_mark.dart:17-33`）。

### 1.6 巡检和「需要你」怎么对待小弟

- 巡检：小弟停在 blocked / error 叫醒 Host（「小弟 X 停在 在等回答 / 出错了」），做完叫醒 Host，没开起来也叫醒 Host；要人回答的（`ask_like`）照样给东家；给东家的汇报不带小弟：`rust/patrol/src/round.rs:191-209`。
- 叫醒排在 `wake.json`，Host 空下来才送（`rust/service/src/host/plan.rs:921-945`）。
- rApp「需要你」：blocked 的小弟不进，除非是要人回答的（`gui/lib/ui/main_state.dart:4155`）。
- Host 不在（没有活着的 `host_agent` 行）：上面几条都不生效，事情照旧报给东家（小弟规格「Host 不在时退回原样」）。

### 1.7 门禁和外部风险对「Host 往终端里送话」的约束

- 「是不是 Host」看的是**发话的一方**：`asker`（`gated.rs:194`）里 `host = host_id() == caller.term`；别的设备来的一律不是 Host。
- 闸一 `gate_send`（`gated.rs:221` 起）：给一个在汇报状态的程序（agent）送一句话直接放行，不管是谁开的（`gated.rs:243-245`，外部这一轮除外）；往 shell 送命令按 `trust.json` 判断，只有 Host 能被自动放行。**普通送话不查归属**。
- 闸二 `answer_gated`（`gated.rs:734`）：替确认框回答要先过 `check_own`，只有直接开它的才行；rApp 卡片、`auth` 一律只有人能答（`ONLY_PERSON`，`rust/term/src/serve/gate.rs:50`）。
- 闸三 `open_gated`（`gated.rs:843`）：开终端；`restart_gated`（`gated.rs:914`）是常驻重开用的同一道门。
- 外部风险：服务按发请求的进程认来源（`rust/service/src/origin.rs`：`Origin::term` `:69`、`risk` `:85`，`gate` `:120`，`by_process` `:135`），pid → serve `whose`（`rust/term/src/serve.rs:1350`）→ `run_in`（`commands.rs:515`）顺着父进程找终端。外部风险卡片只能 `host_send`（`origin.rs:113`）。界面来的「人」= `via == "app"` 且不是 guest（`rust/service/src/term.rs:222`）。外部这一轮里闸一、闸二、闸三的自动放行都不作数（`gated.rs:242`）。

### 1.8 命令

- `rapp host` 的子命令：`enum What`（`rust/cli/src/host.rs:28`）、`VERBS`（`:58`）、`parse`（`:60`）、`run`（`:533`）；没有接管类命令。
- `rapp host status`（`host.rs:798` 起）只报 Host 目录、巡检、叫醒、模型，不报小弟。
- `rapp term ls` 的表格只有 id、名字、状态、前台、目录、谁开的、「常驻」一列（`rust/cli/src/term.rs:43`、`:679`）。
- 转给别的设备的行字段白名单 `ROW`（`rust/service/src/term_cmd/far.rs:63`）不含 `keep`、`restarted`。

## 2. 设计：逐条回答 small-fixes 的 1–6

### 2.1 接管是什么（问题 1）

**选了：服务另记一份接管名单；by 不改，保持「真是谁开的」；列表行多一个 `adopted` 标；认小弟的三处判断把「接管的」当成 Host 的。**

1. serve 在终端目录下记 `adopt.json`：`{ "<终端 id>": { "at": <Unix 秒>, "host": <交出时 Host 终端的 id> } }`，写法照 `kept.json`（整份换、只留 `saved/<key>.json` 还在的 id）。终端被接回、恢复、自动重开都用原 key、原 id，名单自然跟着走。
2. 列表行（本机列表、watch、`told`、转给别的设备的 `ROW`）多一个 `adopted: true`（没接管的不带）。serve 列表时照 `mark_kept` 加一个 `mark_adopted`。
3. 认小弟的地方都加一条：**这一行是接管的，且这台设备的 Host 终端现在活着，就算 Host 的小弟**；它再开的终端顺着 by 找到它，也算（和「Host 开的终端再开的终端也算小弟」一致）。改三处：巡检 `crew_with`、rApp `isCrew`、rApp `openedByHost`（分组和手机首页都用它）。
4. 接管以后按小弟规则对待：停下、出错、做完叫醒 Host；「需要你」不出它的闲事；要人回答的确认照样到人；Host 不在时退回原样（1.6）。卡片挂在 Host 下，第一行带一个小字「接管」（照「常驻」小字的样子），和 Host 自己开的小弟分得清。
5. **Host 管不了的**：结束、放起来、接回、标常驻、替它答确认框。这些都要「直接开它的」（`check_owner`），接管不改 by，所以 Host 一律被拒（`not own`），只能 `release` 还回去。人照旧都能做。
6. **名额**：不算进 Host 的 8 个，也不算进常驻 4 个。查清的用途（1.2）是「一个开启者同时开多少」，数的是 by；接管的终端不是 Host 开的，Host 也不能借接管多开。接管另设上限：**一台设备最多接管 8 个**，满了拒绝，说「Host 已经管着 8 个交过来的终端，先收回一个」。理由：限住开机时一口气重开的数量和 Host 要照看的量。原来开它的终端（如果有）照旧把它算在自己名下，不变。
7. 接管不等于常驻：不写 `kept.json`、卡片不出「常驻」字。重启恢复另走 §2.4，但用同一个循环。

**为什么**：

- by 是「谁开的」这件事实，很多地方拿它判断归属和身份：`check_owner`（谁能结束、能答确认框）、`opener`（名额）、`gather::who`（记录是 Host 做的还是人做的）、用量归属、自动归项目（SF-261217-04 认「程序开的」）。在列表里把 by 改成 Host，这些地方要么跟着被误导（比如东家自己终端里跑的 claude 被记成「Host 做的」），要么都得一处处改回来；以后新写的代码也容易踩。另加一个标，只让需要的三处认它，其余一概不变，最不容易放宽什么。
- 「原来是谁开的留着可查」不用另存：by 本来就没动。
- 名单放 serve 不放 Host 目录：Host 自己能写 Host 目录，放那里等于 Host 能给自己接管终端；serve 本来就按 id 管常驻、外部风险两份名单，重开也在 serve。

**放弃了**：

- 改 holder 里真的 by（或列表里改写 by）挂到 Host 下：好处是老版本的 rApp 不升级也会把它画在 Host 下；坏处见上，而且 Host 一重开（Host 终端 id 变）by 就指向一个死掉的终端。Host 的倾向是这一条，这里推翻。
- 接管 = 自动标常驻：常驻名额按开启者算，人开的终端没有开启者，硬塞进去要改名额的意思；而且常驻「只有开它的终端能改」，Host 又改不了它。
- 接管的终端算进 Host 的 8 个：会挤掉 Host 派活的位子，东家交得越多 Host 越干不了活。

### 2.2 交互（问题 2）

**选了：拖到 Host 卡片上为主，卡片「⋯」和 Host 卡片「⋯」→「接管终端…」兜底；在干活、等确认的照样能交、不先问，交完给「撤销」；Host 不在岗时交不了。**

**交出去的入口（三种设备都至少有一个）：**

| 怎么做 | 电脑（鼠标） | iPad / 安卓平板（总览） | 手机 |
| --- | --- | --- | --- |
| 拖到 Host 卡片上 | 有 | 有：长按后不松手直接移动就拖起来（§2.2.1） | 没有 |
| 文本终端卡片「⋯」→「交给 Host」 | 有 | 有 | 没有（手机首页的行没有菜单） |
| Host 卡片「⋯」→「接管终端…」 | 有 | 有 | 有 |

收回：卡片「⋯」→「从 Host 收回」；拖回同一栏的「终端」卡片上；或 Host 卡片「⋯」→「接管终端…」里取消勾。

#### 2.2.1 拖

- 能拖的：「终端」组里活着的文本终端卡片（别的设备那一栏的会话卡、本机栏 `LocalTerms` 里的行），条件同 §2.2.3。Host 卡、Host 开的小弟、桌面组的卡、默认的「终端」「桌面」卡不能拖。
- 放的地方：**同一栏**的 Host 卡片。拿起卡片时，同一栏的 Host 卡片描一圈强调色，底下一行「放到这里交给 Host」；手指 / 鼠标移到上面变实色。别的栏的 Host 卡片不亮、放上去不算（只做同一台，§2.5）。拖着接管的卡片时，同一栏的「终端」卡片亮「放到这里收回」。
- 放下：卡片挪到 Host 下面，底部提示「已交给 〈Host 名字〉」带「撤销」（5 秒）。不弹确认框。
- 鼠标：照设备栏的拖法（`SlopDraggable`：移动过一个手指的距离才算拖，点击照旧进会话）。
- 触屏：长按照旧打开菜单（卡片菜单规格 §2）；长按以后**不松手、移动超过一小段距离**，菜单收起、变成拖（照 iPhone、iPad 自己「按住拖动」的习惯）。松手没移动就是菜单。做不稳（和滚动、菜单打架）就先只给菜单，在第 4 段的验收里写明。
- 读屏：不拖，用菜单。

#### 2.2.2 菜单

- 文本终端卡片（会话卡、本机终端行）「⋯」：能交时多一项「交给 Host」，接管的卡片换成「从 Host 收回」，放在「复位窗口」那一组。
- Host 卡片「⋯」：加「接管终端…」，打开一个列表：这台设备上所有活着的文本终端，接管的打勾，能交的可勾，不能交的灰着并写一句原因（「外部风险卡片不能交给 Host」「是 Host 自己开的」）。勾 = 交，取消勾 = 收回，点了立刻生效。手机就靠这一项。

#### 2.2.3 什么样的终端能交

- 能交：活着的、rApp 开的文本终端（`term:pty:`，`rapp term` 或总览新建的），在**这台设备 Host 在岗**时（Host 卡片能显示，`HostKind.on`）。
- 不能交（菜单项不出、拖不起来、命令拒绝）：Host 自己；已经是 Host 小弟的（顺着 by 能找到 Host）；已经接管的；外部风险卡片（§2.6）；已经结束的（结束的终端本来就不出卡片，SF-261215-01）；串流的 app、别的终端 app 开的窗口（不是 rApp 开的，「不接管别人开的终端」的旧决定不变）。
- 正在干活、在等确认的：**照样能交，不先问**。接管不碰终端里的程序，只改以后谁来照看；等确认的照样等东家点（2.6），交出去以后底部提示带「撤销」，误交了点一下就回来。
- Host 没在岗（没设、下岗、正在起来、没起来）：拖不了（没有 Host 卡片可放）；「交给 Host」灰着，小字「这台的 Host 没在岗」；命令拒绝（§2.3）。
- 已经接管的，Host 后来下岗或没起来：名单不动；Host 不在的这段时间按「Host 不在时退回原样」：卡片回「终端」组（Host 卡片不在）、事情报给东家；重启恢复照做（§2.4）。Host 回来以后又挂回去。

**为什么**：东家要的是拖；菜单是拖不动的地方（手机、读屏、触屏做不稳时）的退路，Host 卡片上的「接管终端…」是手机唯一顺手的入口。不先问：交出去不会停掉或改动任何东西，提示里带撤销就够。

**放弃了**：手机上拖（手机首页没有「终端」组，也没有 Host 卡片以外的菜单）；在岗以外也能交（没人接，交了等于没交，而且东家看不出来）；在等确认的先问一句（多一步，换不来什么）。

### 2.3 命令（问题 3）

**选了：`rapp host adopt` / `rapp host release`；adopt 只有人能做，release 人和这台的 Host 都能做；`rapp term ls`、`rapp host status` 都看得出。**

```
rapp host adopt <会话>      交给本机的 Host
rapp host release <会话>    从 Host 收回
```

- `<会话>` 的写法照 `rapp term`（编号、id、名字）。只认本机的终端，**没有 `--on`**（§2.5）。
- 走一条新的 IPC `host_adopt { term, off }`，服务认来源后转给 serve 的 `adopt_cmd`；rApp 界面也走它。
- **谁能交（adopt）**：只有人（§0）。
  - 服务照外部风险的办法按发命令的进程认来源（`origin.rs` `by_process` → serve `whose` → `run_in`），不信 `RAPP_TERM`。
  - 来源在 Host 终端、Host 的小弟（含接管的终端和它们开的）、外部风险卡片里：拒绝，`{"error":"only person"}`，退出码 6，说「交给 Host 要东家来：在 rApp 里拖，或在你自己的终端里跑」。外部风险卡片本来就被 `origin::gate` 挡住。
  - 来源不在任何 rApp 终端里，或在别的（人开的、不是小弟的）rApp 终端里：算人。东家的终端、别的 session 能交。
  - rApp 界面：本机，或已配对设备（输过设备密码）经 `via: app` 来的，算人；guest 转来的拒绝（说不清对面是谁）。
- **谁能收回（release）**：人，或者**这台的 Host 自己**（还回去只会让 Host 管得更少）。小弟、接管的终端自己、别的程序：拒绝，退出码 6。
- 其他回答：Host 没在岗 → 照 `rapp host send` 的「没有在岗的 Host」那一套（`no host`，同一个退出码）；满了 → `adopt full`，退出码同 `term open` 满了；不能交的（§2.2.3）各一句话，退出码 2；已经是这个状态 → 照成功答（不报错），`changed: false`。
- **Host 自己不能主动接管**：理由同上，接管是东家把东西交出去，Host 去「抢」会把人的终端拉进 Host 的自动放行范围（§2.6）。Host 想接管某个终端，写进 ASK.md 问东家。
- **看得出哪些是接管的**：
  - `rapp term ls`：最后一列从「常驻 / -」改成标记列：`常驻`、`接管`、`常驻,接管` 或 `-`；「谁开的」那列照旧写真的开启者。`--json` 每行带 `adopted: true`。
  - `rapp host status`：多一段「接管的终端」：每个一行（编号、名字、状态；没活着的写「等着重开」/「停了，要你恢复」）；JSON 多 `adopted: [{id, name, state, alive, restarted, stopped}]`。
**为什么**：接管是东家把自己的终端交出去，来源要按进程认，照外部风险那一套最稳（不信 `RAPP_TERM`，Host 清掉环境变量也冒充不了人）；收回只会让 Host 管得更少，Host 用完了能自己还，省得东家记着。

- Host 技能（`integrations/host/rapp-host-dispatch.md` 和 `rapp-host-patrol.md`）各加一小段：「东家交给你的终端」不是你开的，不能结束、不能替它答确认框；空出来不用了就 `rapp host release` 还回去；重开后只开了 shell 的，按叫醒里的提示把命令送进去（照旧过闸）。改了技能更新 `rust/patrol/src/install.rs` 的 `SHIPPED`。

**放弃了**：放在 `rapp term adopt` 下（这是 Host 的事，东家会到 `rapp host` 下找）；允许 Host 自己 adopt 再让东家确认（多一张卡，东家拖一下更快）。

### 2.4 重启恢复（问题 4）

**选了：复用 SF-261218-01 的自动重开那一个循环（serve 的 `restart_round`），条件从「在 `kept.json` 里」改成「在 `kept.json` 或 `adopt.json` 里」。不另起一套。**

- **名单存在哪**：serve 的终端目录 `adopt.json`（§2.1 第 1 条），服务重启、rApp 升级、电脑重启都还在。不放 Host 目录（理由见 §2.1）。
- **什么时候、谁来恢复**：和常驻完全一样：serve 起来后每 2 秒看一次；被带走的（信号、关机、服务重启；`end` 是 `signal` 或没有）用原 key 重开，原 id、名字、目录、环境、by 都接上，所以卡片、项目、接管标、外部风险标照旧；开窗失败 30 秒起翻倍重试；10 分钟 3 次后停。**Host 在不在都恢复**：恢复是 serve 做的，Host 开机后可能晚一点才在岗，不等它。
- **不恢复的**：人主动结束（「退出」、`rapp term end`）、放起来、shell 自己退出的；收回了的；恢复框里清掉的。和常驻一样。
- **重开后敲什么**：和常驻一样（`resume::fill`：能接回原对话就接，拿不准只开 shell）。过门禁时「是不是 Host 的」：**接管的按 Host 的算**（`host = true`）。理由：东家把它交给 Host 管，重开后由 Host 接着跑；而 Host 本来就能用 `rapp term send` 把同一行送进这个 shell，闸一按 Host 的 `trust.json` 判断，结果一样，所以 Host 没有多出任何能力（§2.6）。人开的、没接管的常驻终端照旧按「不是 Host 的」算（要人点头），不变。
- **恢复后告诉谁**：
  - Host（排一条叫醒，巡检）：「接管的终端 X 重开了，只开了 shell（原来跑的是 …）」——接不回原对话时，让 Host 决定要不要把命令送进去；「接管的终端 X 重开后在等东家点头」——命令卡在门禁；「接管的终端 X 10 分钟里断了 4 次，停了」。顺利接回原对话的不叫醒。
  - 东家：停下的照旧出「需要你」那一条（`keptStop`，带「恢复」），文字不分常驻还是接管；等点头的照旧在「需要你」。卡片第二行照旧「自动重开 月-日 时:分」。
  - 需要的字段：本机一行的 `stopped` 已有；serve 给重开的那一行加 `restart_ran: "convo" | "shell" | "waiting"`（巡检据此发叫醒），只在 `restarted` 有值时带。
- **和「恢复终端」（`rapp term restore`）的关系**：接管的终端被带走后、重开前，照旧出现在恢复框里（它是被带走的）；人手动恢复它，和常驻一样用原 key，恢复出来还是接管的；自动重开让开正在手动恢复的（`restoring`）。
- **和 SF-261215-01 的关系**：被带走、还没重开的那几秒（或开机后图形会话起来前），它不出卡片，照旧在恢复终端里；停了的只在「需要你」和恢复框里看得到，Host 下面不留占位卡（和常驻一致，不另开例外）。
- **同一个终端不出两个**：重开、手动恢复、接回都用原 key，都在 `opening` 锁下再查一次（1.4），接管不加新路，所以不会多出一个。
**为什么**：常驻的自动重开已经解决了「什么时候算被带走、用原 key 重开、接回原对话、过门禁、防死循环、不出两个」，接管要的恢复和它一模一样，只差「名单从哪来」和「按谁的规矩过门禁」两点；另起一套等于把这些再做一遍、再错一遍。

- **Windows**：和常驻一样这一期不做（自动重开本身没做）。接管的标、分组、叫醒在 Windows 上照样有，只是重启后不会自己回来，Host 叫醒里写一句「这台不会自动重开」。

**放弃了**：

- 让 Host 自己恢复（Host 开机读名单、挨个 `rapp term resume --run`）：Host 起来得晚、可能没起来；Host 是 AI，会漏会错；而且 `resume` 要「开它的」才能做（`check_owner`），Host 做不了。serve 已经有一个做得好、测过的循环。
- 名单放 Host 目录：见 §2.1。
- 接管的恢复不过门禁或照「不是 Host 的」算：前者是放宽；后者每次重启都要东家点头，东家要的「Host 自动恢复」就落空了。

### 2.5 跨设备（问题 5）

**选了：先只做同一台设备。** 终端只能交给它所在那台设备的 Host。

- rApp 里看别的设备那一栏，把那台的终端拖给那台的 Host，可以（这是「同一台」：终端和 Host 在一起）；拖到别的栏的 Host 卡片上不算。
- 命令没有 `--on`；从别的设备的终端里发也不行（服务认不出对面是不是人）。

**为什么**：小弟的判断（三处）都要求同一台设备；重开是那台的 serve 做的；跨设备时门禁里「是不是 Host」一律算不是（1.7），Host 照看、恢复都绕远路。要让别的设备的 Host 知道一件事，用 `rapp host send --on`。

**放弃了**：交给别的设备的 Host（以后真需要再单独设计）。

### 2.6 安全（问题 6）

**选了：接管不放宽任何闸；外部风险卡片不能被接管，被接管的标上外部风险就自动还回去；只有人能交。** 逐条：

| 事情 | 接管前 | 接管后 |
| --- | --- | --- |
| Host 往里送一句话给在跑的 agent（闸一 Pass） | 直接送（不查归属） | 一样 |
| Host 往 shell 里送命令（闸一） | 按 Host 的 `trust.json` | 一样 |
| Host 替它答确认框（闸二） | 不行（不是它开的） | **还是不行**（by 不改）；确认框照旧到东家 |
| Host 结束、放起来、接回、标常驻 | 不行 | 还是不行；只能 release |
| 外部这一轮 | 自动放行不作数 | 一样 |
| 重启后敲回原命令 | 人开的常驻：要人点头 | 按 Host 的 `trust.json` 判断（§2.4）；不放行的照旧出卡片等东家 |

- 唯一多出来的是最后一行。它不算放宽：Host 本来就能把同一行用 `rapp term send` 送进去，闸一按同一份 `trust.json` 判断，接管只是让 serve 在重开时替 Host 做这件事。东家没打开的种类照旧要点头。
- **外部风险卡片不能被接管**：命令拒绝、菜单不出、拖不起来。接管以后它停下、做完都会叫醒 Host，Host 多半会去读它的屏幕，那等于把 bot 收到的外人的话带进 Host 的这一轮，却没有外部风险的标、不会降权。已经接管的终端被标成外部风险：serve 立刻把它从接管名单里去掉（还回「终端」组），叫醒 Host「接管的终端 X 被标成外部风险，已还给东家」。
- **只有人能交**（§2.3）：按发命令的进程认来源，Host、小弟、接管的终端自己都交不了。
- 名单在 serve 的目录，不在 Host 能写的地方。
**为什么**：接管只改「以后谁来照看」，不该改「谁能做什么」。闸都按发话的一方和「直接开它的」判断，by 不改，闸自然不变；唯一碰到闸的是重开时的那一行，论证见上。

**放弃了**：接管后让 Host 能替它答确认框（Host 开的小弟才行，接管的不给：确认框是东家的东西）；外部风险卡片也能接管、只是不叫醒（Host 照样会去读它的屏幕，挡不住）；接管的终端重开照「不是 Host 的」算（见 §6 第 2 条的退路）。

- 做不到完全可靠的（同外部风险规格 §8）：进程脱离父进程链（两次 fork、`setsid`、交给 launchd）后认不出是 Host 开的，会被当成人；bot 和 rApp 是同一个系统用户。挡的是 Host 照提示词顺手去交，挡不住存心的恶意程序。

## 3. 数据和接口一览

| 位置 | 加什么 |
| --- | --- |
| serve 终端目录 | `adopt.json`：`{id: {at, host}}`，写法照 `kept.json` |
| serve 请求 | `adopt_cmd { term, off, person, caller_pid }`；`risk` 设上时顺手把接管去掉 |
| 列表行 `TermRow` / `told` / `ROW` | `adopted: true`；重开的一行 `restart_ran` |
| 本机一行 `HostRow` | 不变（`stopped` 已有） |
| 服务 IPC | `host_adopt { term, off }`：认来源、转 serve |
| CLI | `rapp host adopt` / `release`；`term ls` 标记列；`host status` 「接管的终端」 |
| 巡检 | `crew_with` 认 `adopted`；三种新叫醒 |
| rApp | `isCrew`、`openedByHost` 认 `adopted`；「接管」小字；菜单两项；Host 菜单「接管终端…」；拖 |
| Host 技能 | 两份各加一段，更新 `SHIPPED` |

## 4. 分段计划

每段单独测、单独合进本机 main；每段合并前跑这一段碰到的门禁（Rust：`cargo test --workspace --no-fail-fast`、clippy `-D warnings`；Dart：`flutter analyze`、`flutter test`）。

### 第 1 段：名单和命令（serve、服务、CLI）

做：`adopt.json`、`adopt_cmd`、上限 8、各种不能交的判断；服务 `host_adopt` 认来源；列表行 `adopted`（含 `ROW`）；`rapp host adopt/release`；`rapp term ls` 标记列；`rapp host status` 一段；标外部风险时自动去掉接管。

验收（`rust/term/tests/serve.rs`、`rust/testkit` 里的测试，假终端）：
- 不在任何终端里的进程 adopt 一个人开的终端 → 成功，`term ls --json` 那一行 `adopted: true`，by 不变；serve 重启后还在。
- 从 Host 终端、Host 开的小弟、接管的终端里 adopt → 退出码 6；从外部风险卡片里 → 被 `origin::gate` 拒。
- Host 终端 release → 成功；小弟 release → 退出码 6。
- Host 对接管的终端 `term end` / `park` / `keep` / `send --answer` → 都是 `not own`。
- adopt Host 自己、Host 的小弟、外部风险卡片、结束了的 → 拒绝，各有一句话；第 9 个 → `adopt full`；Host 组件关着 → `no host`。
- 接管的终端被标外部风险 → 名单里没了。
- 卡片「退出」（`forget_terms`）后名单里没了。

### 第 2 段：重启恢复和叫醒（serve 循环、巡检、Host 技能）

做：`restart_round` 认 `adopt.json`；接管的按 Host 的过门禁；`restart_ran`；巡检 `crew_with` 认 `adopted`；三种新叫醒和「被标外部风险已还回」；两份 Host 技能、`SHIPPED`。

验收：
- serve 重启测试（照 kept-restart 的测试）：接管的终端被杀掉 holder、再起 serve → 回来，id、名字、目录一样，`adopted` 还在；没接管、没常驻的不回来。
- 接管的终端最后一条命令是 trust.json 放开的 agent、对话 id 已知 → 自动敲进去，审计 `via: restart`；放不开的 → 出放行卡片，没点不跑。
- 对话拿不准 → 只开 shell，`restart_ran: "shell"`，巡检排出「只开了 shell」的叫醒。
- 人「退出」、`term end`、`park`、release 后的 → 不回来。
- 10 分钟 4 次 → 停，本机一行 `stopped` 有它，叫醒 Host。
- 巡检单元测试：接管的终端做完 / 出错 → 叫醒 Host、不进东家的汇报；要人回答的 → 照旧给东家；没有 Host 行 → 照旧给东家。
- 技能指纹测试过。

### 第 3 段：rApp 显示和菜单（三种设备）

做：`isCrew`、`openedByHost` 认 `adopted`（总览分组、本机栏、手机首页、「需要你」都跟着）；「接管」小字；文本终端卡片「交给 Host」/「从 Host 收回」；Host 卡片「接管终端…」列表；交出后的「撤销」提示。

验收（`flutter test`）：
- 列表里一行 `adopted: true`、Host 在岗 → 总览里它在 Host 卡下面，带「接管」；Host 不在 → 回「终端」组。
- 本机栏：接管的行从 `LocalTerms` 挪到 Host 下。手机首页：在干活的接管终端挂在 Host 卡下；做完、出错不进首页。
- 「需要你」：接管的终端 blocked（不是要人回答的）不进；要人回答的照旧进。
- 菜单：能交的出「交给 Host」，外部风险、Host 的小弟、Host 不在岗时不出或灰着；接管的出「从 Host 收回」；点了发 `host_adopt`。
- Host 卡片「接管终端…」列表勾选 / 取消勾发对的请求；不能交的灰着带原因。
- 真机步骤写进 `tasks/todo.md`（Mac 菜单交出 / 收回；手机从 Host 卡片交出；重启 Mac 后接管的终端回到 Host 下）。

### 第 4 段：拖

做：电脑鼠标拖；iPad / 安卓平板长按后移动变拖；Host 卡片、「终端」卡片的高亮和放下。

验收：
- widget 测试：鼠标拖「终端」组的卡片到同一栏 Host 卡片 → 发 `host_adopt`，出「已交给 …」+「撤销」；拖到别的栏 Host 卡片 → 不发；拖接管的卡片到「终端」卡片 → 发 `off`；点一下照旧进会话。
- 触屏测试：长按不动 → 出菜单；长按后移动 → 拖起来、菜单收起；上下滑照旧滚动。
- 做不稳就把触屏拖去掉（只留菜单），写进 todo 和这份规格的决策记录。
- 真机步骤写进 `tasks/todo.md`（Mac 拖、iPad 拖）。

## 5. 做不到 / 没做的

- 跨设备接管（§2.5）。
- Windows 重启后不自动回来（自动重开本身没做）。
- 不接管 rApp 以外开的终端、串流的 app。
- 停了的接管终端 Host 下面不留占位卡，只在「需要你」和恢复框里（和常驻一致）。
- 认来源靠父进程链，脱离父进程的程序认不出（§2.6）。
- 老版本的 rApp（没有第 3 段的）看不出「接管」，卡片照旧在「终端」组；叫醒和恢复不受影响（在服务里）。

## 6. 拿不准、请挑毛病的人重点看的

1. 推翻了「by 链对外显示挂在 Host 下」，改成另加 `adopted` 标（§2.1）。代价是老版本的 rApp 看不出来、要改三处判断。
2. 接管的终端重开时按 Host 的 `trust.json` 过门禁（§2.4、§2.6）。论证是「Host 用闸一也能做到同样的事」；如果觉得这仍算放宽，退路是照「不是 Host 的」算（每次重启东家点一下）。
3. 接管上限定 8 个，不算进 Host 的 8 个和常驻 4 个（§2.1 第 6 条）。
4. Host 能自己 release（§2.3）。
5. 东家自己的 rApp 终端里跑的 agent（比如东家开的 claude）也能 adopt，因为认不出终端里是人还是 agent（§2.3）。要更严就只认 rApp 界面和不在任何 rApp 终端里的进程。
6. 触屏「长按后移动变拖」能不能和长按菜单、滚动共存，要第 4 段实测。
