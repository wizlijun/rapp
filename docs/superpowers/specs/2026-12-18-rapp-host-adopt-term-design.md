# 把文本终端交给 Host 接管，重启后自动回来（SF-261218-03）

- 日期：2026-12-18
- 状态：规格第二稿（分支 feat/host-adopt-term）：按审阅报告 `crew/adopt-review-report.md` 改过（M1–M5、S1–S6 全改，C1–C6 各写一句，见 §7）；等东家过目后分段开发
- 来由：东家 2026-12-18 记在 `tasks/small-fixes.md` SF-261218-03（本机 main 5b3784a8f），要求「请系统性地设计一下，再去开发」
- 上游：`2026-12-11-rapp-host-xiaodi-design.md`（小弟规则）、`2026-12-11-rapp-card-groups-design.md`（三组）、`2026-12-11-rapp-card-menu-design.md`（卡片菜单）、`2026-12-18-rapp-kept-restart-design.md`（常驻自动重开）、`2026-12-17-rapp-external-risk-card-design.md`（外部风险）、`2026-12-09-rapp-exec-permission-design.md`（执行门禁）

## 要点（给东家看）

1. 「终端」组里的文本终端可以交给 Host：电脑上拖到 Host 卡片上，或点「⋯」→「交给 Host」；手机上在 Host 卡片「⋯」→「接管终端…」里勾。
2. 交出去以后卡片挂到 Host 下，标着「接管」。做完、出错去叫 Host；它停下来问问题、要你点头，照样找你。
3. 电脑重启、rApp 升级后，这些终端自己回来：原目录、原对话，卡片还在 Host 下。接不回原对话的先开空终端，Host 去接。
4. 直接关掉终端窗口，它会自己回来；要结束，点卡片的「退出」。
5. 不想让 Host 管了：「⋯」→「从 Host 收回」，或拖回「终端」卡片。
6. 在 rApp 里交马上生效；从终端里用命令交，要你在「需要你」里点头。Host 自己交不了，也关不掉交给它的终端，只能还给你。
7. 交给 Host 不放宽任何安全检查。标了「外部风险」的卡片、别的电脑开的终端不能交。
8. 先只做同一台电脑：终端只能交给它所在那台电脑的 Host。
9. 分 4 段做：命令和重启恢复一起上线；菜单和拖动要那台电脑也升级了才出现。

## 0. 名词

- **接管**（代码里 `adopt`）：东家把一个文本终端交给本机的 Host 管。被接管的终端叫「接管的终端」。
- **收回**（`release`）：把接管的终端还回「终端」组，回到原来的样子。
- **接管名单**：服务（rapp-term serve）记的一组终端 id，文件 `term/adopt.json`。
- **人**（能直接交的）：rApp 界面（本机，或输过设备密码的已配对设备，`via: app`；guest 不算），或者一个**不在任何 rApp 终端里**的进程。从 rApp 终端里（哪怕是东家自己开的）发的 adopt 不算人，要东家在「需要你」里点头（§2.3）。按发命令的进程认来源。
- **Host 的人**（「小弟」的统一判断，§2.1.3）：Host 开的终端、接管的终端，以及顺着「谁开的」找到它们的终端。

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
- **人开的终端标不了常驻**：人开的没有 by（`by.rs:8`），`by::owns` 遇到没有 by 的一律为假（`by.rs:39-42`），`keep_cmd` 先过 `check_own`（`commands.rs:1188`），rApp 界面也没有「常驻」入口（1.5）。所以常驻终端都是程序开的。
- 人在 rApp 界面里结束、放起来、接回任何终端都不查是谁开的（`Req::End` `rust/term/src/serve.rs:849`、`Req::Park` `:1142`、`Req::Resume` `:1149`）；东家在自己 shell 里跑 `rapp term end/park` 走 `check_owner`，没有调用方时回 `no caller`（`commands.rs:667`）。

### 1.3 常驻和 SF-261218-01 自动重开

- 常驻名单 `kept.json`：`rust/term/src/serve/kept.rs:16-36`；唯一写入口 `set_kept`（`commands.rs:1025`），只留 `saved/<key>.json` 还在的 id（终端记录没了标记跟着清）。`rapp term keep` 走 `term_keep`→`keep_cmd`（`rust/service/src/term_cmd.rs:132`、`rust/term/src/serve.rs:1025` 起），只有开它的终端能改。
- 自动重开（合并提交 05a877f0d）：serve 每 2 秒（`rust/term/src/serve/commands/restart.rs:14`）跑 `restart_round`（`restart.rs:34` 起）：在 `kept.json` 里、没活着、快照「被带走的」（`Snapshot::restorable()`，`end` 是 `signal` 或没有：`rust/term/src/pty/saved.rs:94-96`）、没人正在恢复它、没被防死循环停下的，用原 key 重开（`restart_one`，`restart.rs:93` 起，`run --restore <key> --bare`）。
- 重开后敲什么：`restart_run`（`restart.rs:148` 起）用 `resume::fill`（`rust/term/src/pty/resume.rs:191`）；对话拿不准（`latest`）只开 shell。敲之前过门禁 `restart_gated`（`rust/term/src/serve/commands/gated.rs:914`），其中「是不是 Host 的」= `restart.json` 里记的 `host`，或快照的 by 正是现在的 Host 终端（`restart.rs:157`）；`gate::decide` 对不是 Host 的一律要人点头（`rust/term/src/gate/decide.rs:19-29`）。所以**不是 Host 开的、也不是 Host 标的常驻终端，重开后命令一律要人在「需要你」里点一次**。
- 自动重开**处处只认 `kept`**，不止一个条件：`restart_round` 在 kept 为空时直接返回、只给 kept 的记「活着」、只挑 kept 的重开（`restart.rs:35-47`）；`restart_one` 进锁后再查 `is_kept`（`restart.rs:112`）；`set_kept` 每次都 `self.restart.retain(&ids)` 只留常驻的账（`commands.rs:1039`、`kept.rs:126-128`）；「停了」那一行先按 kept 过滤（`kept.rs:181-186`）。
- 防死循环：`restart.json`（`kept::Book`，`kept.rs:44-58`、`MOST = 3`/`WINDOW = 600` 在 `:39-41`、`may` 在 `:136`）；停下的进本机一行 `stopped`（`commands.rs:1050`），rApp「需要你」`NeedKind.keptStop`（`gui/lib/ui/main_state.dart:199-205`、`:2758` 起）。
- Windows 不做（`restart.rs:1-3`，规格 §8）。

### 1.4 放起来、接回、恢复；结束的终端不冒成卡

- `rapp term park`（`commands.rs:1338`）写 `end.how = "parked"`；`resume`（`commands.rs:1396`、`resume_key` `:1435`）同 key 重开，id 不变，按原来的常驻标记占名额（`:1456`）；`rapp term restore`（`rust/cli/src/main.rs:309-354` → `rust/service/src/ipc.rs:352-359` → `rust/term/src/serve.rs:876` 起）同样按原 key（`restore_one`）。三条路和自动重开都用原 key，所以按 id 记的 `kept.json`、`risk.json` 自然跟着走（`rust/term/src/serve/risk.rs:4-6`）。
- 名单里的终端什么时候算没了：卡片「退出」走 `forget`，只在记录上打 `cleared`，不删文件（`rust/term/src/serve.rs:1277-1279`）；`term end` 写 `end.how = "ended"`、shell 自己退出写 `exited`，记录都留着（`rust/term/src/pty/saved.rs:76` 起）。`kept.json` 也只在 `set_kept` 被调用时顺手清一次（`commands.rs:1036`）。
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
- 终端停在 blocked 时，不带 `--answer` 的送话回 `asking`（`commands.rs:758-759`），带 `--answer` 的要过 `check_own`（`commands.rs:719-724`）：所以不是开它的人，对一个 blocked 的终端什么都做不了。
- 闸二 `answer_gated`（`gated.rs:734`）：替确认框回答要先过 `check_own`，只有直接开它的才行；rApp 卡片、`auth` 一律只有人能答（`ONLY_PERSON`，`rust/term/src/serve/gate.rs:50`）。
- 闸三 `open_gated`（`gated.rs:843`）：开终端；`restart_gated`（`gated.rs:914`）是常驻重开用的同一道门。
- 外部风险规格的「取消」对不是人的请求回 `waiting`、在被标的卡片上挂一张只有人能答的卡（`rust/service/src/term.rs:221-227`，`hold: 0`）。接管的「从终端里交」照这个办法（§2.3）。
- 外部风险：服务按发请求的进程认来源（`rust/service/src/origin.rs`：`Origin::term` `:69`、`risk` `:85`，`gate` `:120`，`by_process` `:135`），pid → serve `whose`（`rust/term/src/serve.rs:1350`）→ `run_in`（`commands.rs:515`）顺着父进程找终端。外部风险卡片只能 `host_send`（`origin.rs:113`）。界面来的「人」= `via == "app"` 且不是 guest（`rust/service/src/term.rs:222`）。外部这一轮里闸一、闸二、闸三的自动放行都不作数（`gated.rs:242`）。

### 1.8 命令

- `rapp host` 的子命令：`enum What`（`rust/cli/src/host.rs:28`）、`VERBS`（`:58`）、`parse`（`:60`）、`run`（`:533`）；没有接管类命令。
- `rapp host status`（`host.rs:798` 起）只报 Host 目录、巡检、叫醒、模型，不报小弟。
- `rapp term ls` 的表格只有 id、名字、状态、前台、目录、谁开的、「常驻」一列（`rust/cli/src/term.rs:43`、`:679`）。
- 转给别的设备的行字段白名单 `ROW`（`rust/service/src/term_cmd/far.rs:63`）不含 `keep`、`restarted`。

## 2. 设计：逐条回答 small-fixes 的 1–6

### 2.1 接管是什么（问题 1）

**选了：服务另记一份接管名单；by 不改，保持「真是谁开的」；列表行多一个 `adopted` 标；「是不是 Host 的人」收成一条规则，Rust、Dart 各一个函数（§2.1.3）。接管的终端做完、出错叫醒 Host；停下来问问题（blocked）一律给东家。**

#### 2.1.1 名单

1. serve 在终端目录下记 `adopt.json`：`{ "<终端 id>": { "at": <Unix 秒> } }`。写法照 `kept.json`（写临时文件再改名，整份换）。终端被接回、恢复、自动重开都用原 key、原 id，名单自然跟着走。
2. **什么时候去掉一条**（不能只照 `kept.json` 的「记录文件还在就留」，1.4 查过记录文件一般都还在）：
   - 人结束的（`end.how = "ended"`：卡片「退出」、`rapp term end`、rApp 里的「结束终端」）、shell 自己退出的（`exited`）、从恢复框清掉的（`cleared`）、记录文件没了的：去掉。
   - 收回（release）：去掉。
   - 被标成外部风险：去掉（§2.6）。
   - **放起来（parked）的留着**：接回（resume）后还是接管的，和「名单跟着 id 走」一致。
   - 被带走的（`signal` 或没有 `end`）留着，等自动重开（§2.4）。
   - 什么时候清：serve 每次 `restart_round`（2 秒一次）和每次改名单时，按上面的规则把名单过一遍；去掉了就写盘、发 `rescan`。
3. **文件坏了**（C1）：读不出来时把它改名成 `adopt.json.bad` 留着、记一条日志、叫醒 Host「接管名单读不出来，已经清空，原文件在 adopt.json.bad」，不悄悄当成空的。
4. 名单只记 id 和时间，**不记是哪个 Host**（C2）：认小弟用的是「这台现在的 Host」（§2.1.3）。换了 Host 目录（换了一个人格），新 Host 接手全部接管的终端；Host 被叫醒时读 `rapp host status` 就能看到它管着哪些。
5. 列表行（本机列表、watch、`told`、转给别的设备的 `ROW`）多一个 `adopted: true`（没接管的不带）。serve 列表时照 `mark_kept` 加一个 `mark_adopted`。`ROW`（`far.rs:63`）同时补上 `keep`，不然 `term ls --on` 的标记列只会出「接管」（审阅第二节第 7 条）。
6. 本机一行 `HostRow` 多一个 `adopt: true`：这台的服务支持接管（S6，§2.2.4）。

#### 2.1.2 名额

- 不算进 Host 的 8 个，也不算进常驻 4 个。查清的用途（1.2）是「一个开启者同时开多少」，数的是 by；接管的终端不是 Host 开的，Host 也不能借接管多开。原来开它的终端（如果有）照旧把它算在自己名下，不变。
- 【2026-12-31 修订，slots-unlimited：峻哥定，常驻和接管都不限个数；`MAX_KEPT`、`MAX_ADOPTED`、`keep full`、`adopt full` 都去掉了，只有旧版被控端还会回这两个码，CLI 和 app 照旧认得，说「那台是旧版」】
- ~~接管另设上限：**一台最多接管 8 个**。~~（已去掉，见上一条）原文：只数「活着的 + 还会被自动重开的（被带走、没停）」，不数放起来的（照 `opener` 只数活着的，`commands.rs:1526`）。满了拒绝，说「Host 已经管着 8 个交过来的终端，先收回一个」。放起来的接回时不再查上限（它本来就在名单里）。
- **数和写在同一把锁里**（C6）：照 `keep_cmd` 拿 `opening` 锁以后再数、再写（`commands.rs:1196-1204`），两个窗口同时拖也不会变成 9 个。

#### 2.1.3 「是不是 Host 的人」：一条规则（S3）

现在有四份判断、规则各不相同（1.1）。这次收成一条，接管的算法也写进去：

> 设备 D 上的终端 T 是「Host 的人」，当且仅当：D 上有 Host 终端 H（行上有 `host_agent`，且没死）；T 不是 H；并且从 T 开始，顺着「谁开的」往上走（每一步都在 D 上、最多 8 步、不绕圈），**途中（含 T 自己）碰到一个 `adopted` 的行，或者走到 H**。父行在给的这组行里找；巡检可以多给一组「上一轮的行」（终端没了还算），serve 和 rApp 只给当前的行。

- Rust 放一个函数，巡检（`crew_with`）和 serve（adopt 判断来源、判断目标）共用，放在两边都依赖的地方（实现时定，比如 rapp-term 的 `by` 模块）。
- Dart 放一个内部函数，`isCrew` 和 `openedByHost` 都调它；`openedByHost` 现在只拿到 `byOf`，要加一个参数让它看得到行上的 `adopted`（或改成直接拿行）。
- 两种语言共用一组表格样例（一份 JSON，放在测试数据里），cargo 和 flutter 各跑一遍：Host 开的、隔两层的、接管的、接管的开的、Host 死了、链离开设备、绕圈、上一轮的行。
- `gather::who`、`ai_usage::crew_of` 记的是「谁做的」「用量算谁的」，不是「谁来照看」，**不改**：东家交给 Host 的终端里做的事照旧算人做的。

#### 2.1.4 接管后怎么对待

1. **做完、出错、没开起来**：叫醒 Host，不进东家的汇报、不进「需要你」（照小弟规则）。叫醒的话单独一种（C4）：「东家交给你的终端 X 做完了 / 出错了」，不叫「小弟」，免得 Host 去 `term end` 它。
2. **停下来问问题（blocked）**：**一律给东家**，不管是不是要人回答的那几种（M1）。理由：Host 对它什么都做不了——带 `--answer` 要过 `check_own`，接管不改 by，回 `not own`；不带的在 blocked 时回 `asking`（1.7）。照小弟规则交给 Host，就是东家看不见、Host 动不了，一直卡着。所以三处都改：巡检 `round.rs:194` 把「接管的人」的 blocked 留给东家、不叫醒 Host；「需要你」`main_state.dart:4155` 对「接管的人」不滤掉 blocked；手机首页同样。「接管的人」= 规则里途中碰到 `adopted` 的那些（接管的终端和它开的）；Host 自己开的小弟照旧（Host 能答自己开的）。
3. 卡片挂在 Host 下，第一行带一个小字「接管」（照「常驻」小字的样子），和 Host 自己开的小弟分得清。
4. **Host 管不了的**：结束、放起来、接回、标常驻、替它答确认框。这些都要「直接开它的」（`check_owner`），接管不改 by，所以 Host 一律被拒（`not own`），只能 `release` 还回去。
5. **东家能做的**（S5，照现状写准）：在 rApp 界面里结束、放起来、接回、退出，照旧（界面这几条路不查是谁开的，1.2）；在自己 shell 里跑 `rapp term end/park` 照旧不行（`no caller`），和接管无关。标常驻：人开的终端谁都标不了，和接管无关。
6. Host 不在（没有活着的 Host 行）：照「Host 不在时退回原样」：卡片回「终端」组，做完、出错照旧给东家。
7. 接管不等于常驻：不写 `kept.json`、卡片不出「常驻」字。重启恢复另走 §2.4，但用同一个循环。

**为什么**：

- by 是「谁开的」这件事实，很多地方拿它判断归属和身份：`check_owner`（谁能结束、能答确认框）、`opener`（名额）、`host_related` 和重开时的「是不是 Host 的」（`gated.rs:212-218`、`restart.rs:157`）、`gather::who`、用量归属、自动归项目（SF-261217-04）。在列表里把 by 改成 Host，就等于悄悄给了 Host 回答和放行的权限，或者每一处都得改回来。另加一个标，只让需要的地方认它，最不容易放宽什么。
- 「原来是谁开的留着可查」不用另存：by 本来就没动。
- 名单放 serve 不放 Host 目录：Host 自己能写 Host 目录，放那里等于 Host 能给自己接管终端；serve 本来就按 id 管常驻、外部风险两份名单，重开也在 serve。
- blocked 一律给东家：Host 管不了的事交给 Host，只会让终端卡死。

**放弃了**：

- 改 holder 里真的 by（或列表里改写 by）挂到 Host 下：好处是老版本的 rApp 不升级也会把它画在 Host 下；坏处见上，而且 Host 一重开（Host 终端 id 变）by 就指向一个死掉的终端。Host 的倾向是这一条，这里推翻。
- 接管 = 自动标常驻：常驻名额按开启者算，人开的终端没有开启者，硬塞进去要改名额的意思；而且常驻「只有开它的终端能改」，Host 又改不了它。
- 接管的终端算进 Host 的 8 个：会挤掉 Host 派活的位子，东家交得越多 Host 越干不了活。
- 接管后让 Host 能替它答确认框、能 `--answer` blocked：等于接管放宽了闸二（§2.6）。
- 名单里记 Host 终端 id：Host 一重开就变，没有用处（C2）。

### 2.2 交互（问题 2）

**选了：拖到 Host 卡片上为主，卡片「⋯」和 Host 卡片「⋯」→「接管终端…」兜底；在干活、等确认的照样能交、不先问，交完给「撤销」；Host 不在岗时、那台服务没升级时交不了。**

**交出去的入口（三种设备都至少有一个）：**

| 怎么做 | 电脑（鼠标） | iPad / 安卓平板（总览） | 手机 |
| --- | --- | --- | --- |
| 拖到 Host 卡片上 | 有 | 有：长按后不松手直接移动就拖起来（§2.2.1） | 没有 |
| 文本终端卡片「⋯」→「交给 Host」 | 有 | 有 | 没有（手机首页的行没有菜单） |
| Host 卡片「⋯」→「接管终端…」 | 有 | 有 | 有 |

收回：卡片「⋯」→「从 Host 收回」；拖回同一栏的「终端」卡片上；或 Host 卡片「⋯」→「接管终端…」里取消勾。

rApp 界面发的请求算「人」（§0），交出去马上生效。

#### 2.2.1 拖

- 能拖的：「终端」组里活着的文本终端卡片（别的设备那一栏的会话卡、本机栏 `LocalTerms` 里的行），条件同 §2.2.3。Host 卡、Host 开的小弟、桌面组的卡、默认的「终端」「桌面」卡不能拖。
- 放的地方：**同一栏**的 Host 卡片。拿起卡片时，同一栏的 Host 卡片描一圈强调色，底下一行「放到这里交给 Host」；手指 / 鼠标移到上面变实色。别的栏的 Host 卡片不亮、放上去不算（只做同一台，§2.5）。拖着接管的卡片时，同一栏的「终端」卡片亮「放到这里收回」。
- 放下：卡片挪到 Host 下面，底部提示「已交给 〈Host 名字〉」带「撤销」（5 秒）。不弹确认框。
- 鼠标：照设备栏的拖法（`SlopDraggable`：移动过一个手指的距离才算拖，点击照旧进会话）。
- 触屏：长按照旧打开菜单（卡片菜单规格 §2）；长按以后**不松手、移动超过一小段距离**，菜单收起、变成拖（照 iPhone、iPad 自己「按住拖动」的习惯）。松手没移动就是菜单。做不稳（和滚动、菜单打架）就去掉触屏拖、只给菜单，由第 4 段的真机验收定。
  - 实现时改了一点（第 4 段，2026-12-18）：Flutter 的 Navigator 在打开任何一层（菜单就是一层）时会取消所有按着的手指，所以「按着时出菜单、再移动收起变拖」做不到——菜单一出，手指就被取消了。改成：**能拖的卡片**，长按时只轻震，**松手才出菜单**；长按后移动就拖、不出菜单。拖不起来的卡片（Host 的小弟、外部风险、没升级的设备…）长按照旧马上出菜单。真机上这样别扭的话，就只留菜单。
- 读屏：不拖，用菜单。

#### 2.2.2 菜单

- 文本终端卡片（会话卡、本机终端行）「⋯」：能交时多一项「交给 Host」，接管的卡片换成「从 Host 收回」，放在「复位窗口」那一组。
- Host 卡片「⋯」：加「接管终端…」，打开一个列表：这台设备上所有活着的文本终端，接管的打勾，能交的可勾，不能交的灰着并写一句原因。勾 = 交，取消勾 = 收回，点了立刻生效。手机就靠这一项。

#### 2.2.3 什么样的终端能交

- 能交：活着的、这台的 rApp 开的文本终端（`term:pty:`，`rapp term` 或总览新建的），在**这台设备 Host 在岗**时（Host 卡片能显示，`HostKind.on`）。
- 不能交（菜单项灰着带原因、拖不起来、命令拒绝），原因各一句：
  - Host 自己。
  - 已经是「Host 的人」的（§2.1.3：Host 开的、接管的、它们开的）：「本来就归 Host 管」。
  - 外部风险卡片（§2.6）：「外部风险卡片不能交给 Host」。
  - **别的设备开的**（S2）：「谁开的」那条链上有一层不在这台（`by.dev` 不是这台）：「是别的电脑开的」。理由：别的设备的 Host 用 `term open --on` 开在这台上的终端，对方 Host 照样能结束它、替它回答（`check_owner` 的 far 分支），再交给这台的 Host 就是两个 Host 一起管。
  - **没有 key 的老窗口终端**（C3）：「这个终端太老，重启后回不来」（`st.key` 为空，`commands.rs:997-998`）。
  - 已经结束的（本来就不出卡片，SF-261215-01）；串流的 app、别的终端 app 开的窗口（不是 rApp 开的，「不接管别人开的终端」的旧决定不变）。
- 正在干活、在等确认的：**照样能交，不先问**。接管不碰终端里的程序，只改以后谁来照看；blocked 照样给东家（§2.1.4 第 2 条），交出去以后底部提示带「撤销」。
- Host 没在岗（没设、下岗、正在起来、没起来）：拖不了（没有 Host 卡片可放）；「交给 Host」灰着，小字「这台的 Host 没在岗」；命令拒绝（§2.3）。
- 已经接管的，Host 后来下岗或没起来：名单不动；按「Host 不在时退回原样」；重启恢复照做，但命令要东家点头（§2.4）。Host 回来以后又挂回去。

#### 2.2.4 对方服务没升级（S6）

- rApp 只在那台设备的本机一行带 `adopt: true`（§2.1.1 第 6 条）时，才出「交给 Host」「接管终端…」、才允许拖。
- 没有这个标（服务是老版本）：菜单项灰着，小字「这台要先升级」；不能拖。
- 所以第 3、4 段的 rApp 先于某台设备的服务升级时，不会对着老服务发它不认识的请求。

**为什么**：东家要的是拖；菜单是拖不动的地方（手机、读屏、触屏做不稳时）的退路，Host 卡片上的「接管终端…」是手机唯一顺手的入口。不先问：交出去不会停掉或改动任何东西，提示里带撤销就够。

**放弃了**：手机上拖（手机首页没有「终端」组，也没有 Host 卡片以外的菜单）；在岗以外也能交（没人接，交了等于没交，而且东家看不出来）；在等确认的先问一句（多一步，换不来什么）；对着老服务照发、回错再提示（东家点了才知道不行）。

### 2.3 命令（问题 3）

**选了：`rapp host adopt` / `rapp host release`；直接交只认 rApp 界面和不在任何 rApp 终端里的进程，从 rApp 终端里交一律出卡等东家点头；release 人、Host 都能直接做；`rapp term ls`、`rapp host status` 都看得出。**

```
rapp host adopt <会话>      交给本机的 Host
rapp host release <会话>    从 Host 收回
```

- `<会话>` 的写法照 `rapp term`（编号、id、名字）。只认本机的终端，**没有 `--on`**（§2.5）。
- 走一条新的 IPC `host_adopt { term, off }`，服务认来源后转给 serve 的 `adopt_cmd`；rApp 界面也走它。
- **谁能交（adopt）**（M4）：
  - 服务照外部风险的办法按发命令的进程认来源（`origin.rs` `by_process` → serve `whose` → `run_in`），不信 `RAPP_TERM`。
  - **直接生效**：rApp 界面（`via: app`，本机或已配对、不是 guest）；不在任何 rApp 终端里的进程。
  - **出卡等东家点头**：来源在任何一个 rApp 终端里——包括东家自己开的、别的 session 的。照「取消外部风险」的办法（1.7）：回 `waiting`，在要交的那个终端上挂一张只有人能答的卡（「〈来源终端名〉 想把 〈终端名〉 交给 Host」，按钮「允许交」「拒绝」），东家在「需要你」里点「允许交」才交；拒绝、一小时过期都不交；命令按 `--hold` 的规矩等结果。Host 和任何终端里的进程答这张卡都不算（`ONLY_PERSON`）。
  - 来源在 Host 终端、「Host 的人」（含接管的终端）里：同样出卡，卡上写明「Host 想要接管 〈终端名〉」，让东家一眼看出是 Host 在要。
  - 外部风险卡片：本来就被 `origin::gate` 挡住（白名单只放 `host_send`）。
  - guest 转来的：拒绝（说不清对面是谁）。
- **谁能收回（release）**：直接生效的有：rApp 界面、不在 rApp 终端里的进程、这台的 Host 自己、不是「Host 的人」的 rApp 终端（东家自己的终端）。拒绝（退出码 6）：接管的终端自己、Host 开的小弟、它们开的终端。收回只会让 Host 管得更少，所以放得宽。
- 其他回答：Host 没在岗 → 照 `rapp host send` 的「没有在岗的 Host」那一套（`no host`，同一个退出码）；满了 → `adopt full`，退出码同 `term open` 满了（2026-12-31 起不再有上限，只有旧版被控端会回）；不能交的（§2.2.3）各一句话，退出码 2；已经是这个状态 → 照成功答（不报错），`changed: false`。
- **Host 自己不能直接接管**：接管是东家把东西交出去，Host 去「抢」会把人的终端拉进 Host 的自动放行范围（§2.4）。Host 想接管某个终端，写进 ASK.md 问东家；就算它借东家终端里的 agent 去跑命令（Host 能往任何在汇报状态的 agent 里送话，`gated.rs:243-245`），也只会出一张卡等东家点头。
- **看得出哪些是接管的**：
  - `rapp term ls`：最后一列从「常驻 / -」改成标记列：`常驻`、`接管`、`常驻,接管` 或 `-`；「谁开的」那列照旧写真的开启者。`常驻,接管` 只会出现在程序开的终端上（人开的终端标不了常驻，1.2）。`--json` 每行带 `adopted: true`。
  - `rapp host status`：多一段「接管的终端」：每个一行（编号、名字、状态；没活着的写「放起来了」「等着重开」「停了，要你恢复」）；JSON 多 `adopted: [{id, name, state, alive, parked, restarted, stopped}]`。
- Host 技能（`integrations/host/rapp-host-dispatch.md` 和 `rapp-host-patrol.md`）各加一小段：「东家交给你的终端」不是你开的，不能结束、不能替它答确认框，它停下来问问题时东家会看到；空出来不用了就 `rapp host release` 还回去；重开后只开了 shell 的，按叫醒里的提示把命令送进去（照旧过闸）；想接管别的终端，写 ASK.md 问东家，不要让别的终端替你跑 `rapp host adopt`。改了技能更新 `rust/patrol/src/install.rs` 的 `SHIPPED`。

**为什么**：接管是东家把自己的终端交出去，来源要按进程认，照外部风险那一套最稳（不信 `RAPP_TERM`，Host 清掉环境变量也冒充不了人）。rApp 终端里打字的是人还是 agent 认不出来，Host 又能对 agent 说话，所以从终端里来的一律要东家点头；东家在自己终端里交多点一下，换来「只有你能交」是真的。收回只会让 Host 管得更少，Host 用完了能自己还，省得东家记着。

**放弃了**：放在 `rapp term adopt` 下（这是 Host 的事，东家会到 `rapp host` 下找）；东家自己 rApp 终端里发的直接算人（Host 能借那里的 agent 去交，审阅 M4）；从 Host 终端里发的直接拒绝（出卡更统一，东家也看得到 Host 想要什么）。

### 2.4 重启恢复（问题 4）

**选了：复用 SF-261218-01 的自动重开那一个循环（serve 的 `restart_round`），要重开的集合从「`kept`」改成「`kept ∪ adopted`」，由一个函数给出，原来写死认 `kept` 的五处都改用它（M2）。不另起一套。**

- **名单存在哪**：serve 的终端目录 `adopt.json`（§2.1.1），服务重启、rApp 升级、电脑重启都还在。不放 Host 目录（理由见 §2.1）。
- **要改的五处**（1.3 查的）：
  1. `restart_round` 开头「kept 为空就返回」→ 集合为空才返回（`restart.rs:35-38`）；
  2. 只给 kept 的记「活着」→ 给集合里的记（`restart.rs:41-43`）；
  3. 只挑 kept 的去重开 → 挑集合里的（`restart.rs:47`）；
  4. `restart_one` 进锁后的 `is_kept` 复查 → 查「还在集合里」（`restart.rs:112`）；
  5. `restart.json` 的清理和「停了」那一行：`set_kept` 里 `restart.retain(&ids)`（`commands.rs:1039`）和改接管名单时都按**集合**清；`Book::stopped`（`kept.rs:181-186`）、`stopped_rows`（`commands.rs:1050`）按集合过滤。否则别的终端改一次常驻标，接管终端的重开次数就被清零，「10 分钟 3 次」管不住；接管的终端停了，本机一行没有它，「需要你」不出。
- **什么时候、谁来恢复**：和常驻完全一样：serve 起来后每 2 秒看一次；被带走的（信号、关机、服务重启；`end` 是 `signal` 或没有）用原 key 重开，原 id、名字、目录、环境、by 都接上，所以卡片、项目、接管标、外部风险标照旧；开窗失败 30 秒起翻倍重试；10 分钟 3 次后停。**Host 在不在都开窗口**：开窗是 serve 做的，不等 Host。
- **不恢复的**：人主动结束（「退出」、`rapp term end`）、放起来、shell 自己退出的；收回了的；恢复框里清掉的。和常驻一样。
- **直接关窗口会回来**（S4）：和常驻一样，直接关掉终端窗口（不是点「退出」）算被带走，会重开。要结束请点卡片的「退出」。要点第 4 条写给东家看；「交给 Host」后的底部提示也带一句「关窗口会自己回来，要结束点退出」（第一次交时出）。
- **重开后敲什么**：和常驻一样（`resume::fill`：能接回原对话就接，拿不准只开 shell）。过门禁时「是不是 Host 的」（S1）：
  - **这台的 Host 在岗**（serve 有 Host 标记，即服务的 Host 组件开着、Host 目录在、巡检开着，`plan.rs:183-190`）：接管的按 Host 的算（`host = true`）。理由：东家把它交给 Host 管，重开后由 Host 接着跑；Host 本来就能用 `rapp term send` 把同一行送进这个 shell，闸一按 Host 的 `trust.json` 判断，结果一样，Host 没有多出任何能力（§2.6）。
  - **Host 不在岗**：照「不是 Host 的」算，出放行卡片等东家点头。Host 不在时，「Host 本来就能送」这个论证不成立。
  - **开机时 Host 还没标上**：serve 常常比 Host 先起来。接管的终端重开后先只开 shell，**命令等 Host 标上再判断，最多等 5 分钟**；等到了按 Host 的算，等不到按不是 Host 的出卡。等的时候卡片第二行写「等 Host 上岗再接着跑」。
  - 人开的、没接管的常驻终端（其实不存在，1.2）和程序开的常驻终端照旧，不变。
- **恢复后告诉谁**：
  - Host（排一条叫醒，巡检）：「东家交给你的终端 X 重开了，只开了 shell（原来跑的是 …）」——接不回原对话时，让 Host 决定要不要把命令送进去；「东家交给你的终端 X 重开后在等东家点头」——命令卡在门禁；「东家交给你的终端 X 10 分钟里断了 4 次，停了」。顺利接回原对话的不叫醒。
  - 东家：停下的出「需要你」那一条（`keptStop`，带「恢复」；M2 改完以后接管的也有），文字不分常驻还是接管；等点头的照旧在「需要你」。卡片第二行照旧「自动重开 月-日 时:分」。
  - 需要的字段：serve 给重开的那一行加 `restart_ran: "convo" | "shell" | "waiting"`（巡检据此发叫醒），只在 `restarted` 有值时带。
- **和「恢复终端」（`rapp term restore`）的关系**：接管的终端被带走后、重开前，照旧出现在恢复框里（它是被带走的）；人手动恢复它，和常驻一样用原 key，恢复出来还是接管的；自动重开让开正在手动恢复的（`restoring`）。
- **和 SF-261215-01 的关系**：被带走、还没重开的那几秒（或开机后图形会话起来前），它不出卡片，照旧在恢复终端里；停了的只在「需要你」和恢复框里看得到，Host 下面不留占位卡（和常驻一致，不另开例外）。
- **同一个终端不出两个**：重开、手动恢复、接回都用原 key，都在 `opening` 锁下再查一次（1.4），接管不加新路，所以不会多出一个。
- **Windows**：和常驻一样这一期不做（自动重开本身没做）。接管的标、分组、叫醒在 Windows 上照样有，只是重启后不会自己回来，Host 叫醒里写一句「这台不会自动重开」。

**为什么**：常驻的自动重开已经解决了「什么时候算被带走、用原 key 重开、接回原对话、过门禁、防死循环、不出两个」，接管要的恢复和它一模一样，只差「名单从哪来」和「按谁的规矩过门禁」两点；另起一套等于把这些再做一遍、再错一遍。用一个函数给出集合，是为了不再漏掉写死 `kept` 的地方。

**放弃了**：

- 让 Host 自己恢复（Host 开机读名单、挨个 `rapp term resume --run`）：Host 起来得晚、可能没起来；Host 是 AI，会漏会错；而且 `resume` 要「开它的」才能做（`check_owner`），Host 做不了。serve 已经有一个做得好、测过的循环。
- 名单放 Host 目录：见 §2.1。
- 接管的恢复一律不过门禁：放宽。
- 接管的恢复一律按 Host 的算（第一稿）：Host 下岗了还用它的名义自动跑命令（S1）。
- 接管的恢复一律照「不是 Host 的」算：每次重启都要东家点头，东家要的「Host 自动恢复」就落空了。
- 关窗口不重开：常驻已经定了「关窗算被带走」，接管单开例外要在 holder 里分两种信号，收益不大；改成在要点和提示里说清楚。

### 2.5 跨设备（问题 5）

**选了：先只做同一台设备。** 终端只能交给它所在那台设备的 Host。

- rApp 里看别的设备那一栏，把那台的终端拖给那台的 Host，可以（这是「同一台」：终端和 Host 在一起），前提是那台服务支持（§2.2.4）；拖到别的栏的 Host 卡片上不算。
- 命令没有 `--on`；从别的设备的终端里发也不行（服务认不出对面是不是人）。
- 别的设备开在这台上的终端不能交（§2.2.3）。

**为什么**：「Host 的人」的判断要求同一台设备；重开是那台的 serve 做的；跨设备时门禁里「是不是 Host」一律算不是（1.7），Host 照看、恢复都绕远路。要让别的设备的 Host 知道一件事，用 `rapp host send --on`。

**放弃了**：交给别的设备的 Host（以后真需要再单独设计）。

### 2.6 安全（问题 6）

**选了：接管不放宽任何闸；外部风险卡片不能被接管，被接管的标上外部风险就自动还回去；只有人能直接交，从终端里交要东家点头。** 逐条：

| 事情 | 接管前 | 接管后 |
| --- | --- | --- |
| Host 往里送一句话给在跑的 agent（闸一 Pass） | 直接送（不查归属） | 一样 |
| Host 往 shell 里送命令（闸一） | 按 Host 的 `trust.json` | 一样 |
| Host 替它答确认框、回答 blocked（闸二） | 不行（不是它开的） | **还是不行**（by 不改）；blocked 一律给东家（§2.1.4） |
| Host 结束、放起来、接回、标常驻 | 不行 | 还是不行；只能 release |
| 外部这一轮 | 自动放行不作数 | 一样 |
| 重启后敲回原命令 | 不是 Host 开的常驻：要人点头 | Host 在岗时按 Host 的 `trust.json` 判断，不放行的照旧出卡片；Host 不在岗时要人点头（§2.4） |
| 交出去 | — | rApp 界面、不在终端里的进程直接交；任何 rApp 终端里来的要东家点头 |

- 多出来的只有「重开」那一行。它不算放宽：Host 在岗时本来就能把同一行用 `rapp term send` 送进去，闸一按同一份 `trust.json` 判断，接管只是让 serve 在重开时替 Host 做这件事；Host 不在岗时照旧要人。东家没打开的种类照旧要点头。重开时的门不看「外部那一轮」也不算放宽：敲的是快照里原来那一行，不是外部那一轮里来的话。
- **外部风险卡片不能被接管**：命令拒绝、菜单不出、拖不起来。接管以后它停下、做完都会叫醒 Host，Host 多半会去读它的屏幕，那等于把 bot 收到的外人的话带进 Host 的这一轮，却没有外部风险的标、不会降权。已经接管的终端被标成外部风险：serve 立刻把它从接管名单里去掉（还回「终端」组），叫醒 Host「东家交给你的终端 X 被标成外部风险，已还给东家」。
- 名单在 serve 的目录，不在 Host 能写的地方。

**为什么**：接管只改「以后谁来照看」，不该改「谁能做什么」。闸都按发话的一方和「直接开它的」判断，by 不改，闸自然不变；唯一碰到闸的是重开时的那一行，论证见上。

**放弃了**：接管后让 Host 能替它答确认框（Host 开的小弟才行，接管的不给：确认框是东家的东西）；外部风险卡片也能接管、只是不叫醒（Host 照样会去读它的屏幕，挡不住）；东家自己终端里发的 adopt 直接算人（M4）。

**做不到完全可靠的**（同外部风险规格 §8）：

- 进程脱离父进程链（两次 fork、`setsid`、交给 launchd）后认不出是哪个终端里的，会被当成「不在任何 rApp 终端里」，也就是人。
- rApp 界面的「人」靠请求里自己报的 `via: app`（`rust/service/src/term.rs:221-222`）（C5）：同一个系统用户下，拿到已配对设备钥匙的程序也能这样报。和「取消外部风险」是同一个限制。
- bot 和 rApp 是同一个系统用户。挡的是 Host 照提示词顺手去交，挡不住存心的恶意程序。

## 3. 数据和接口一览

| 位置 | 加什么 |
| --- | --- |
| serve 终端目录 | `adopt.json`：`{id: {at}}`，写法照 `kept.json`；坏了改名 `.bad`（§2.1.1） |
| serve 请求 | `adopt_cmd { term, off, person, caller_pid, hold }`；`risk` 设上时顺手把接管去掉 |
| serve 内部 | 「要重开的集合」函数（kept ∪ adopted），五处改用它（§2.4） |
| 列表行 `TermRow` / `told` / `ROW` | `adopted: true`；重开的一行 `restart_ran`；`ROW` 补 `keep` |
| 本机一行 `HostRow` | `adopt: true`（支持接管）；`stopped` 算上接管的（§2.4 第 5 处） |
| 服务 IPC | `host_adopt { term, off }`：认来源、直接或出卡、转 serve |
| 共用判断 | 「Host 的人」：Rust 一个函数（巡检、serve），Dart 一个函数（`isCrew`、`openedByHost`），一组共用样例（§2.1.3） |
| CLI | `rapp host adopt` / `release`；`term ls` 标记列；`host status` 「接管的终端」 |
| 巡检 | 用共用判断；接管的人 blocked 留给东家；「东家交给你的终端」那几种叫醒 |
| rApp | 共用判断；「需要你」对接管的人不滤 blocked；「接管」小字；菜单两项；Host 菜单「接管终端…」；拖；看 `adopt: true` 才出 |
| Host 技能 | 两份各加一段，更新 `SHIPPED` |

## 4. 分段计划

每段单独测；每段合并前跑这一段碰到的门禁（Rust：`cargo test --workspace --no-fail-fast`、clippy `-D warnings`；Dart：`flutter analyze`、`flutter test`）。

**合并顺序**（M5，选 b）：第 1、2 段在分支上各自做完、各自测完，**一起合进 main**（一次 `merge --no-ff`）。理由：发版 session 看到 main 有代码合并就自动发版，只合第 1 段时 `rapp host adopt` 只会打个标，叫醒、重启恢复都没有，是半截功能。第 1+2 段合并后是一个能用的命令行功能：rApp 还没改，接管的终端照旧在「终端」组里显示，但叫醒 Host、blocked 给东家、重启恢复都生效。第 3、4 段之后各自合并；它们的菜单和拖要等服务报 `adopt: true` 才出（S6，§2.2.4），所以对着没升级的设备也不会出半截。

### 第 1 段：名单、共用判断和命令（serve、服务、CLI）

做：`adopt.json`（去掉规则、坏文件处理）、`adopt_cmd`、上限 8（锁里数）、各种不能交的判断；「Host 的人」Rust 函数和共用样例；服务 `host_adopt` 认来源、出卡；列表行 `adopted`（含 `ROW` 补 `keep`）、本机一行 `adopt: true`；`rapp host adopt/release`；`rapp term ls` 标记列；`rapp host status` 一段；标外部风险时自动去掉接管。

验收（`rust/term/tests/serve.rs`、`rust/testkit` 里的测试，假终端）：
- 不在任何终端里的进程 adopt 一个人开的终端 → 成功，`term ls --json` 那一行 `adopted: true`，by 不变；serve 重启后还在。
- 界面请求（`via: app`，已配对）adopt → 直接成功；guest → 拒绝。
- **从一个人开的 rApp 终端里 adopt → `waiting`，名单里还没有它**；东家答「允许交」后才有；拒绝 / 过期 → 没有；从 Host 终端里 adopt → 同样 `waiting`，卡上写「Host 想要接管」；Host 终端去答这张卡 → `only person`。
- Host 终端 release → 成功；Host 开的小弟、接管的终端自己 release → 退出码 6。
- Host 对接管的终端 `term end` / `park` / `keep` / `send --answer` → 都是 `not own`。
- adopt Host 自己、「Host 的人」、外部风险卡片、别的设备开的、没有 key 的老窗口、结束了的 → 拒绝，各有一句话；Host 组件关着 → `no host`。
- 上限（2026-12-31 去掉，现在验的是第 9 个、两个并发都能交）：8 个活着的 → 第 9 个 `adopt full`；把其中一个「退出」或 `term end` 后 → 名单里没了，第 9 个能交；放起来的留在名单里、不占名额；两个并发 adopt 在上限边上 → 只成一个。
- 接管的终端被标外部风险 → 名单里没了。
- `adopt.json` 写坏 → 改名成 `adopt.json.bad`、有日志。
- 「Host 的人」表格样例（Rust 侧）全过。

### 第 2 段：重启恢复和叫醒（serve 循环、巡检、Host 技能）

做：「要重开的集合」函数和五处改动；接管的按「Host 在岗才算 Host 的」过门禁，开机等 Host 标上最多 5 分钟；`restart_ran`；巡检用共用判断、接管的人 blocked 留给东家、「东家交给你的终端」叫醒和「被标外部风险已还回」；两份 Host 技能、`SHIPPED`。

验收：
- serve 重启测试（照 kept-restart 的测试）：接管的终端被杀掉 holder、再起 serve → 回来，id、名字、目录一样，`adopted` 还在；没接管、没常驻的不回来。
- **给另一个终端改常驻标记 → 接管终端的重开次数不清零**。
- **接管的终端 10 分钟断 4 次 → 停，本机一行 `stopped` 里有它**（rApp「需要你」出「恢复」在第 3 段验）；叫醒 Host。
- Host 在岗：最后一条命令是 trust.json 放开的 agent、对话 id 已知 → 自动敲进去，审计 `via: restart`；放不开的 → 出放行卡片，没点不跑。
- **Host 不在岗（没有 Host 标记）→ 一律出放行卡片**；Host 5 分钟内标上 → 按 Host 的判断；5 分钟都没标上 → 出卡。
- 对话拿不准 → 只开 shell，`restart_ran: "shell"`，巡检排出「只开了 shell」的叫醒。
- 人「退出」、`term end`、`park`、release 后的 → 不回来；放起来的接回后仍是接管的。
- 巡检单元测试：接管的终端做完 / 出错 → 叫醒 Host（措辞是「东家交给你的终端」）、不进东家的汇报；**接管的终端停在一个不算要人回答的 blocked 上 → 给东家，Host 不收到「在等回答」**；它开的终端同样；Host 自己开的小弟照旧叫醒 Host；没有 Host 行 → 照旧给东家。
- 技能指纹测试过。
- **第 1、2 段一起合并**；真机步骤写进 `tasks/todo.md`（命令行交出 / 收回；从自己终端交时「需要你」出卡；重启 Mac 后接管的终端回来、Host 收到叫醒）。

### 第 3 段：rApp 显示和菜单（三种设备）

做：Dart 共用判断（`isCrew`、`openedByHost` 改参数），总览分组、本机栏、手机首页、「需要你」跟着；「需要你」对接管的人不滤 blocked；「接管」小字；文本终端卡片「交给 Host」/「从 Host 收回」；Host 卡片「接管终端…」列表；交出后的「撤销」提示和第一次的「关窗口会自己回来」；只在 `adopt: true` 时出。

验收（`flutter test`）：
- 「Host 的人」表格样例（Dart 侧，和 Rust 同一份）全过。
- 列表里一行 `adopted: true`、Host 在岗 → 总览里它在 Host 卡下面，带「接管」；Host 不在 → 回「终端」组。
- 本机栏：接管的行从 `LocalTerms` 挪到 Host 下。手机首页：在干活的接管终端挂在 Host 卡下；做完、出错不进首页。
- 「需要你」：**接管的终端 blocked（哪怕不是要人回答的）→ 进**；Host 自己开的小弟 blocked（不是要人回答的）→ 照旧不进；接管的终端停了 → 出「恢复」。
- 菜单：能交的出「交给 Host」；外部风险、「Host 的人」、别的设备开的、老窗口、Host 不在岗时灰着带原因；**设备一行没有 `adopt: true` → 灰着「这台要先升级」**；接管的出「从 Host 收回」；点了发 `host_adopt`。
- Host 卡片「接管终端…」列表勾选 / 取消勾发对的请求；不能交的灰着带原因。
- 真机步骤写进 `tasks/todo.md`（Mac 菜单交出 / 收回；手机从 Host 卡片交出；接管终端问问题时手机「需要你」收到）。

### 第 4 段：拖

做：电脑鼠标拖；iPad / 安卓平板长按后移动变拖；Host 卡片、「终端」卡片的高亮和放下；只在 `adopt: true` 时能拖。

验收：
- widget 测试：鼠标拖「终端」组的卡片到同一栏 Host 卡片 → 发 `host_adopt`，出「已交给 …」+「撤销」；拖到别的栏 Host 卡片 → 不发；拖接管的卡片到「终端」卡片 → 发 `off`；点一下照旧进会话；没有 `adopt: true` 的设备 → 拖不起来。
- 触屏 widget 测试：长按不动 → 出菜单；长按后移动 → 拖起来、菜单收起；上下滑照旧滚动。（widget 测试只证明手势分支走对，证明不了「做得稳」。）
- **真机验收**（iPad、安卓平板各一台）：列表滚动中长按、长按后拖、长按后松手各做十次，没有误拖、误开菜单、滚不动；过不了就把触屏拖去掉（只留菜单），写进 todo 和本规格的决策记录。
- 真机步骤写进 `tasks/todo.md`（Mac 拖、iPad 拖、安卓平板拖）。

## 5. 做不到 / 没做的

- 跨设备接管（§2.5）。
- Windows 重启后不自动回来（自动重开本身没做）。
- 不接管 rApp 以外开的终端、串流的 app、别的设备开的终端、老窗口终端。
- 直接关窗口会自己回来（§2.4），要结束只能点「退出」。
- 停了的接管终端 Host 下面不留占位卡，只在「需要你」和恢复框里（和常驻一致）。
- 认来源靠父进程链和请求自报的 `via`，脱离父进程的程序、拿到配对钥匙的程序认不出（§2.6）。
- 兼容：只装了第 1+2 段的服务，配老 rApp：接管的终端在「终端」组，叫醒和恢复照常；新 rApp 配老服务：菜单灰着「这台要先升级」。

## 6. 拿不准、请东家看的

1. 推翻了「by 链对外显示挂在 Host 下」，改成另加 `adopted` 标（§2.1）。审阅同意。
2. 接管的终端重开时，Host 在岗按 Host 的 `trust.json` 过门禁，不在岗要东家点头（§2.4）；开机时最多等 Host 5 分钟，5 分钟是我定的数。
3. 接管上限 8 个，只数活着的和会重开的（§2.1.2）。2026-12-31 去掉：不限个数。
4. Host 能自己 release；东家自己终端里发的 adopt 也要点头（§2.3）。
5. 接管的终端 blocked 一律给东家（§2.1.4）：东家会比「Host 的小弟」多收到一些「停下来问问题」。
6. 触屏「长按后移动变拖」要第 4 段真机定。

## 7. 审阅记录（2026-12-18，`crew/adopt-review-report.md`）

- 必须改：M1 blocked 给东家（§2.1.4 第 2 条、§2.6 表、第 2、3 段验收）；M2 重开集合和五处（§1.3、§2.4、§3、第 2 段验收）；M3 名单去掉规则和名额数法（§1.4、§2.1.1 第 2 条、§2.1.2、第 1 段验收）；M4 从终端里交要点头（§0、§1.7、§2.3、§2.6、要点第 6 条、第 1 段验收）；M5 选（b）第 1、2 段一起合（§4 开头、第 2 段验收末尾）。
- 应该改：S1 Host 在岗才按 Host 的算（§2.4、§2.6 表、第 2 段验收）；S2 别的设备开的不能交（§2.2.3、§2.5）；S3 一条规则、两个函数、一组样例（§2.1.3、§3、第 1、3 段验收）；S4 关窗会回来（要点第 4 条、§2.4、§5）；S5 现状改准（§1.2、§1.3、§2.1.4 第 5 条、§2.3 标记列）；S6 `adopt: true` 才出（§2.1.1 第 6 条、§2.2.4、§4 开头、第 3、4 段验收）。
- 各写一句：C1 名单坏了（§2.1.1 第 3 条）；C2 不记 Host（§2.1.1 第 4 条）；C3 老窗口（§2.2.3）；C4 叫醒措辞（§2.1.4 第 1 条）；C5 `via` 自报（§2.6 做不到的）；C6 锁里数（§2.1.2）。
