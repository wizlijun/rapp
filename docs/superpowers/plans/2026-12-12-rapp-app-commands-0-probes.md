# `rapp app` 第 0 段：开工前的 8 项试验 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 Claude、Antigravity、Grok 三个桌面端上实测规格 §9 的 T1–T8，把结果写成一份文档，并据此修订规格里第一期的细节。

**Architecture:** 一个单文件的 Swift 探针 `appprobe`，只用 macOS 公开的接口（Accessibility、`CGEvent.postToPid`），每条命令往标准输出打一行一个 JSON。先在 TextEdit 上证明探针自己是对的，再拿它去试三个 app。每做完一项就往结果文档里填一节。不改任何产品代码。

**Tech Stack:** Swift（`swiftc`，ApplicationServices、AppKit）、zsh、`pbcopy` / `pbpaste`；T7 另装 Vercel Labs 的 `agent-desktop`。

**Spec:** `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（下称「规格」）。试验的定义在规格 §9，结果怎么用在规格 §6.5、§6.7、§6.8、§6.10、§8。

## Global Constraints

- 只用系统公开的接口。不用 SkyLight 等没有公开的接口。（规格 §4 不做 2）
- 不带调试端口启动任何 app，不往 app 里注入代码。（规格 §4 不做 1）
- 三个 app：Claude（`com.anthropic.claudefordesktop`）、Antigravity（`com.google.antigravity`）、Grok（标识用 `appprobe apps` 查出来，记进结果文档）。app 要已经开着、已登录。
- **只在专用对话里试。** 每个 app 先由东家新开一条标题含 `rapp-probe` 的对话。探针往任何输入框写字之前，都要先核对当前对话的标题含 `rapp-probe`；不含就停。
- **发出去的话只有一句：`回复 ok`。** 不发别的内容。
- **T8 由东家亲手触发，探针全程只读。** 不许由探针或执行者让 Grok 发布任何东西。
- **图片不进主会话。** 探针只出文字；需要看画面时按 `CLAUDE.md` 派子 agent。
- T3、T6 要占用剪贴板和输入：做之前告诉东家这几分钟别用这台 Mac。
- 试验的机器、系统版本、三个 app 的版本号都记进结果文档。
- 分支 `probe/app-p0`，在 `.worktrees/app-p0` 里做。**探针代码留在分支上不合并**（它不是产品代码，合进 main 会触发一次内容没变的发版）；只把 `docs/` 下的两份文档带回本机 `main`（Task 7 Step 3）。只改文档，不触发发版。

## Review Focus

1. **终端没有辅助功能权限**：探针必须先报 `{"trusted":false}` 并以 3 退出，不能给出「读不到控件树」这种假结论。→ Task 1 Step 3。
2. **app 没开、没有窗口或最小化了**：探针报 `{"error":"no window"}`，这一格记「没测」，不记「不通过」。→ Task 1 Step 4、Task 2 Step 1。
3. **字打进了东家正在用的对话**：每次写入前核对对话标题含 `rapp-probe`。→ Task 3 Step 1。
4. **前台被抢了却没发现**：每次后台投递前后各跑一次 `appprobe front`，两次的 `front` 和 `mouse` 必须一样。→ Task 3 Step 2。
5. **T8 误发布**：只由东家触发，探针只跑 `tree`、`text`、`watch`。→ Task 6。

---

## File Structure

| 文件 | 责任 |
| --- | --- |
| `probes/app-p0/appprobe.swift`（新建，只在分支上） | 探针：读控件树、读文字、按控件、设值、往进程投事件、看前台 |
| `probes/app-p0/README.md`（新建，只在分支上） | 怎么编、每条命令的例子 |
| `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`（新建） | 结果：机器一节，T1–T8 各一节，最后一节「结论」 |
| `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（修改 §9 和受影响的小节） | 按结果修订 |

---

### Task 1: 探针 `appprobe`，并在 TextEdit 上证明它是对的

**Files:**
- Create: `probes/app-p0/appprobe.swift`
- Create: `probes/app-p0/README.md`

**Interfaces:**
- Consumes: 无。
- Produces: 可执行文件 `/tmp/appprobe`。每条命令往标准输出打一行一个 JSON（`tree` 是每个节点一行，最后一行是汇总）。退出码：0 成功；2 用法错；3 没有辅助功能权限；4 找不到 app 或没有窗口；5 这条路径上没有节点。后面的 Task 都只通过下面这些命令用它：

```
appprobe trust
    → {"trusted":true}
appprobe apps
    → 每个普通 app 一行 {"id":"<bundle id>","pid":123,"name":"…","version":"…"}
appprobe tree <bundle-id> [--manual] [--depth N]
    --manual：先给 app 设 AXManualAccessibility = true
    --depth：默认 40
    → 主窗口的每个节点一行：
      {"path":"0.3.1","role":"AXButton","title":"…","desc":"…","value":"…","frame":[x,y,w,h],"actions":["AXPress"]}
      path 是从窗口起每层的子节点序号；title / desc / value 各截到 200 个字符
    → 最后一行 {"nodes":N,"ms":M,"manual":"ok"|"failed"|"skipped","window":"<窗口标题>"}
appprobe text <bundle-id> --path P
    → {"chars":N,"text":"<这个节点和它下面所有节点的 value 和静态文字，按顺序用换行接起来，不截断>"}
appprobe press <bundle-id> --path P
    → {"ax":"success"} 或 {"ax":"<AXError 的数字>"}
appprobe setvalue <bundle-id> --path P --value S
    设 AXValue，然后重新读一次
    → {"ax":"success","readback":"…"}
appprobe post <bundle-id> click --at X,Y
appprobe post <bundle-id> key --keys cmd+v      （也认 return、cmd+n、escape）
appprobe post <bundle-id> text --value S         （逐字，每个字符一对按下和抬起）
    用 CGEvent.postToPid 投给这个 app 的进程；X,Y 是屏幕坐标
    → {"posted":N}
appprobe front
    → {"front":"<最前面那个 app 的 bundle id>","mouse":[x,y]}
appprobe watch <bundle-id> --path P --seconds N
    每 0.5 秒读一次这个节点下的文字
    → 每次一行 {"t":0.5,"chars":N,"hash":"<文字的 8 位十六进制摘要>"}
```

- [ ] **Step 1: 先把规格和本计划提交到本机 main，再开分支和 worktree**

这两份文档现在在主 checkout 里还没有提交；不先提交，worktree 里就没有它们。

```bash
cd /Users/bruce/git/rapp && git add docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md docs/superpowers/plans/2026-12-12-rapp-app-commands-0-probes.md && git commit -m "docs(spec): rapp app 命令的规格和第 0 段试验计划"
git worktree add .worktrees/app-p0 -b probe/app-p0 main
cd .worktrees/app-p0 && mkdir -p probes/app-p0
```

- [ ] **Step 2: 写 `probes/app-p0/appprobe.swift`，实现上面的全部命令**

单文件，`import AppKit` 和 `import ApplicationServices`，不依赖仓库里别的代码。`tree` 从 `AXUIElementCreateApplication(pid)` 取 `kAXMainWindowAttribute`（没有就取 `kAXWindowsAttribute` 的第一个）往下走。每次 AX 调用用 `AXUIElementSetMessagingTimeout` 设 1 秒超时。`post … key` 的按键带上对应的修饰键标志。

- [ ] **Step 3: 编译，查权限**

Run:
```bash
swiftc -O probes/app-p0/appprobe.swift -o /tmp/appprobe && /tmp/appprobe trust; echo "exit $?"
```
Expected: `{"trusted":true}` 和 `exit 0`。如果是 `{"trusted":false}` 和 `exit 3`：停下，请东家在「系统设置 → 隐私与安全性 → 辅助功能」里给运行这条命令的终端 app 打开开关，然后重跑这一步。权限没有之前不做后面任何一步。

- [ ] **Step 4: 在 TextEdit 上核对读和找不到窗口的报法**

Run:
```bash
open -a TextEdit && sleep 2 && osascript -e 'tell application "TextEdit" to make new document' && sleep 1
/tmp/appprobe tree com.apple.TextEdit | grep -c '"role":"AXTextArea"'
/tmp/appprobe tree com.apple.Calculator; echo "exit $?"
```
Expected: 第一条打印 `1`（或更大）。第二条在计算器没开时打印 `{"error":"no window"}` 和 `exit 4`。

- [ ] **Step 5: 在 TextEdit 上核对设值、读回、取文字**

把 Step 4 里 `AXTextArea` 那一行的 `path` 记作 `$P`。

Run:
```bash
/tmp/appprobe setvalue com.apple.TextEdit --path "$P" --value "probe 一二三"
/tmp/appprobe text com.apple.TextEdit --path "$P"
```
Expected: 第一条 `{"ax":"success","readback":"probe 一二三"}`；第二条 `{"chars":9,"text":"probe 一二三"}`。

- [ ] **Step 6: 在 TextEdit 上核对后台投递和 `front`**

把另一个 app（比如访达）切到最前面，再跑：

```bash
/tmp/appprobe front > /tmp/f1
/tmp/appprobe post com.apple.TextEdit text --value "xyz"
sleep 0.5; /tmp/appprobe front > /tmp/f2
cmp /tmp/f1 /tmp/f2 && echo SAME
/tmp/appprobe text com.apple.TextEdit --path "$P"
```
Expected: 打印 `SAME`。最后一条的 `text` 里如果有 `xyz`，记「TextEdit 收到了后台投递」；没有也照实记。这一步只是确认探针会投、会比较，TextEdit 收不收都不算探针有错。

- [ ] **Step 7: 写 `probes/app-p0/README.md` 并提交**

README 写：怎么编译；上面 Interfaces 里的命令表；一句「只用于规格 §9 的试验，不随产品发布」。

```bash
git add probes/app-p0 && git commit -m "probe(app-p0): appprobe，读控件树、设值、往进程投事件"
```

---

### Task 2: T1 和 T2：控件树读不读得全，窗口被挡住时还更不更新

**Files:**
- Create: `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`

**Interfaces:**
- Consumes: Task 1 的 `appprobe apps`、`tree`、`text`、`watch`。
- Produces: 结果文档的「机器」「T1」「T2」三节；每个 app 的 4 个路径，后面的 Task 直接用：`INPUT`（输入框）、`SEND`（发送按钮）、`REPLY`（最后一条回复）、`CHATS`（侧栏的对话列表）。读不到的记 `无`。

- [ ] **Step 1: 建结果文档，填「机器」一节**

文档开头一行：`规格：2026-12-12-rapp-app-commands-design.md §9。每项试验一节，做完一项填一项。`
「机器」一节是一张表，列：机器、macOS 版本（`sw_vers`）、app、bundle id、版本（都来自 `appprobe apps`）。哪个 app 报 `no window`，这个 app 后面各项都记「没测」，并写明原因。

- [ ] **Step 2: 请东家在三个 app 里各新开一条对话，标题含 `rapp-probe`，各问一句「用三段话介绍一下你自己」并等它答完**

这一步要人做。做完再往下。

- [ ] **Step 3: T1，对每个 app 读控件树**

Run（三个 app 各一次，`$ID` 是 bundle id）:
```bash
/tmp/appprobe tree "$ID" > /tmp/tree-plain-$ID.jsonl
/tmp/appprobe tree "$ID" --manual > /tmp/tree-manual-$ID.jsonl
tail -1 /tmp/tree-plain-$ID.jsonl; tail -1 /tmp/tree-manual-$ID.jsonl
```
从 `--manual` 那一份里找出 `INPUT`、`SEND`、`REPLY`、`CHATS` 的路径（按 `role` 和 `title` / `desc` / `value` 找）。再跑 `appprobe text "$ID" --path "$REPLY" > /tmp/reply-$ID.json`。

- [ ] **Step 4: T1，和复制按钮拿到的正文比**

请东家在这条回复上点一下 app 自己的「复制」按钮。然后：
```bash
pbpaste > /tmp/copy-$ID.txt
python3 -c "import json,sys,re;a=json.load(open('/tmp/reply-$ID.json'))['text'];b=open('/tmp/copy-$ID.txt').read();n=lambda s:re.sub(r'[\s*#\`>_-]+','',s);print('SAME' if n(a)==n(b) else 'DIFF',len(n(a)),len(n(b)))"
```
比的时候去掉空白和 Markdown 记号。

- [ ] **Step 5: 填「T1」一节**

一张表，每个 app 一行，列：不设 `--manual` 的节点数、设了以后的节点数和 `manual` 的值、`INPUT` / `SEND` / `REPLY` / `CHATS` 的路径和角色、对话标题读不读得到、Step 4 是 `SAME` 还是 `DIFF`（`DIFF` 时写两边的长度和差在哪）。
**通过** = 4 个路径都找到，对话标题读得到，Step 4 是 `SAME`。

- [ ] **Step 6: T2，窗口在 4 种状态下控件树还更不更新**

对每个 app、每种状态各做一次：先摆好状态，请东家在 `rapp-probe` 对话里再问一句会答 10 秒以上的话，马上跑：
```bash
/tmp/appprobe watch "$ID" --path "$REPLY" --seconds 20
```
4 种状态：在最前面；被别的窗口完全挡住；最小化；在另一个桌面（Space）上。
**在更新** = 20 秒里 `hash` 变了 3 次及以上，而且最后一次的 `chars` 和答完后在最前面读到的一样。

- [ ] **Step 7: 填「T2」一节并提交**

一张表，行是 app，列是 4 种状态，格子里写「在更新」「不更新」或「读不到」。

```bash
git add docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md && git commit -m "docs(probe): rapp app 试验 T1、T2 的结果"
```

---

### Task 3: T3 和 T4：后台投递和设值

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`（加「T3」「T4」两节）

**Interfaces:**
- Consumes: Task 2 的 `INPUT`、`SEND`、`REPLY` 路径；`appprobe post`、`press`、`setvalue`、`front`、`text`、`tree`。
- Produces: 每个 app 的 2 个结论，Task 7 用：`后台可用的动作`（点击、逐字、⌘V、回车、按控件各自 10 次里成功几次）；`设值是否真的生效`。

- [ ] **Step 1: 写一个守门的小函数，每次写入前先跑**

在执行用的 shell 里定义（不进仓库）：
```bash
guard() { /tmp/appprobe tree "$1" --manual | tail -1 | grep -q 'rapp-probe' || { echo "STOP: 当前对话不是 rapp-probe"; return 1; }; }
```
如果窗口标题里不带对话标题，就改成查 `CHATS` 里选中的那一行。下面每一步写入前都先 `guard "$ID" || exit`。告诉东家：接下来约 15 分钟别用这台 Mac。

- [ ] **Step 2: T3，app 不在最前面时逐项试，每项 10 次**

把访达切到最前面。每一次都这样包着做，`<动作>` 换成下面 5 种之一：
```bash
guard "$ID" || exit; /tmp/appprobe front > /tmp/f1; <动作>; sleep 0.7; /tmp/appprobe front > /tmp/f2; cmp -s /tmp/f1 /tmp/f2 && echo FRONT-SAME || echo FRONT-MOVED
```
5 种动作和各自怎样算成功：

| 动作 | 命令 | 算成功 |
| --- | --- | --- |
| 点击输入框 | `appprobe post "$ID" click --at <INPUT 的 frame 中心>` | 之后逐字投的字进了输入框 |
| 逐字 | `appprobe post "$ID" text --value "回复 ok"` | `appprobe text "$ID" --path "$INPUT"` 读到 `回复 ok` |
| ⌘V | `printf '回复 ok' \| pbcopy; appprobe post "$ID" key --keys cmd+v` | 同上 |
| 回车 | `appprobe post "$ID" key --keys return` | 输入框空了，而且 `REPLY` 之后多出一条新回复 |
| 按控件 | 框里有字时 `appprobe press "$ID" --path "$SEND"` | 同「回车」 |

每次试完把输入框清空（`appprobe setvalue … --value ""`，清不掉就请东家清）。`FRONT-MOVED` 出现一次，这个动作就记「抢了前台」。

- [ ] **Step 3: T4，设值是不是真的生效**

```bash
guard "$ID" || exit
/tmp/appprobe setvalue "$ID" --path "$INPUT" --value "回复 ok"
/tmp/appprobe post "$ID" key --keys return     # 后台回车不灵的 app，改成请东家按一次回车
```
**生效** = `readback` 是 `回复 ok`，而且对话里新出现的那条用户消息正是 `回复 ok`。只有 `readback` 对、发出去的是空的或别的，记「回显了但没生效」。

- [ ] **Step 4: 填「T3」「T4」两节并提交**

「T3」一张表：行是 app，列是 5 种动作，格子写「10 次里成功几次」和有没有「抢了前台」。**这个动作可用** = 10 次成功 10 次，而且没有抢前台。
「T4」一张表：app、`ax` 的返回、`readback`、发出去的是什么、结论。

```bash
git add docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md && git commit -m "docs(probe): rapp app 试验 T3、T4 的结果"
```

---

### Task 4: T5 和 T6：输出约定和贴文件

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`（加「T5」「T6」两节）

**Interfaces:**
- Consumes: Task 2 的 `REPLY` 路径；`appprobe text`。
- Produces: 每个 app、每种模式「写不写得了本地文件」；每个 app「贴进来的 md 和 png 认不认」。

- [ ] **Step 1: T5，请东家在每个 app 的 `rapp-probe` 对话里发下面这段话**

Claude 的 Chat、Cowork、Code 三个页签各开一条 `rapp-probe` 对话分开试；后两个页签先选一个测试用的项目目录。发的话（原样）：

> 写一个 30 行的 Markdown 文件，内容是 1 到 30 的数字，每行一个。
> 【输出约定】图片、文档和超过 20 行的正文，一律存成本地文件，存到当前的工作目录。不要用内置的云端文档、画布或 artifact。回复的最后单独列出每个文件的完整路径，一行一个。

- [ ] **Step 2: T5，核对回复里的路径**

```bash
/tmp/appprobe text "$ID" --path "$REPLY" | python3 -c "import json,sys,re,os,time;t=json.load(sys.stdin)['text'];ps=re.findall(r'(/[^\s\`\"]+\.md)',t);print(ps);[print(p,os.path.exists(p),os.path.exists(p) and time.time()-os.path.getmtime(p)<600) for p in ps]"
```
**通过** = 回复里有路径；文件存在；是 10 分钟内写的；没有用云端文档或 artifact（最后这一条请东家看一眼画面再告诉你）。

- [ ] **Step 3: T6，贴文件**

告诉东家先别用这台 Mac。准备 `/tmp/probe.md`（一行字）和 `/tmp/probe.png`（任意小图）。对每个 app：请东家点一下输入框，然后：
```bash
osascript -e 'set the clipboard to (POSIX file "/tmp/probe.md")'
/tmp/appprobe post "$ID" key --keys cmd+v      # Task 3 里后台 ⌘V 不可用的 app，请东家按一次 ⌘V
/tmp/appprobe tree "$ID" --manual | grep -i 'probe.md'
```
再用 `/tmp/probe.png` 做一遍。**认了** = 控件树里出现带这个文件名的附件节点（读不到就请东家看画面）。试完请东家把附件从输入框里删掉，不要发出去。

- [ ] **Step 4: 填「T5」「T6」两节并提交**

「T5」一张表：行是 app 和模式（Claude 三行、Antigravity 一行、Grok 一行），列：回了路径吗、文件在吗、用没用云端文档、结论。
「T6」一张表：行是 app，列：md 认了吗、png 认了吗、是后台 ⌘V 还是东家按的。

```bash
git add docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md && git commit -m "docs(probe): rapp app 试验 T5、T6 的结果"
```

---

### Task 5: T7：agent-desktop 好不好用

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`（加「T7」一节）

**Interfaces:**
- Consumes: Task 2、Task 3 的结果（用来比）。
- Produces: 「T7」一节，和一句给东家的建议：第二期的底层动作用它当引擎，还是自己写。

- [ ] **Step 1: 装到临时位置，记下版本**

先读 <https://github.com/vercel-labs/agent-desktop> 的 README，按它写的办法装到 `/tmp/agent-desktop-trial` 下面（不装成全局的）。跑它的 `status` 和 `permissions`，把版本号和权限状态记下来。装不上就在「T7」里写明卡在哪，这个 Task 到此为止。

- [ ] **Step 2: 对三个 app 各做 4 件事，命令的确切写法以它的 `--help` 为准**

1. 取带编号的快照（README 里是 `snapshot --app <名字> -i`；节点太多时加它的骨架选项）。记：节点数、花了多久、找不找得到输入框、发送按钮、最后一条回复。
2. 取最后一条回复的文字（它的 `get`）。和 Task 2 Step 4 的 `/tmp/copy-$ID.txt` 用同样的办法比。
3. 在 `rapp-probe` 对话里（先 `guard`）往输入框写 `回复 ok`（它的 `type` 或 `set-value`），再按发送。前后各跑一次 `/tmp/appprobe front`。
4. 故意用一个旧快照里的编号再点一次，看它报什么。

- [ ] **Step 3: 填「T7」一节，卸掉，提交**

一张表：行是 app，列：快照里 3 个目标找到几个、文字和复制按钮的一致吗、写入和发送成功吗、抢没抢前台、旧编号报什么。表后写 3 行：比 `appprobe` 多读到了什么、少读到了什么；输出能不能直接给 Host 用；建议（复用 / 自己写，但照它的约定）。

```bash
rm -rf /tmp/agent-desktop-trial
git add docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md && git commit -m "docs(probe): rapp app 试验 T7 的结果"
```

---

### Task 6: T8：Grok 发布前的那一问认不认得出

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`（加「T8」一节）

**Interfaces:**
- Consumes: Task 2 里 Grok 的 `REPLY` 路径；`appprobe tree`、`text`。
- Produces: 「T8」一节：这一问的原话、它在控件树里的样子、10 次里认出几次。

- [ ] **Step 1: 请东家亲手让 Grok 走到「问确认」那一步，然后停住别答**

东家在 Grok 的 `rapp-probe` 对话里让它起草一条发到 X 的测试帖。**执行者不发这句话，也不往 Grok 里写任何字。** Grok 问确认时，东家不答，告诉执行者「可以读了」。

- [ ] **Step 2: 只读，记下它长什么样**

```bash
/tmp/appprobe tree "$GROK" --manual > /tmp/grok-confirm.jsonl
/tmp/appprobe text "$GROK" --path "$REPLY"
grep -n -i -E 'AXButton|confirm|确认|post|发布|cancel|取消' /tmp/grok-confirm.jsonl
```
记：这一问是一段文字还是一个带按钮的框；原话；按钮的 `role` 和 `title`；哪些特征是平时的回复没有的。

- [ ] **Step 3: 请东家答「取消」。再重复 Step 1、2 共 10 次，每次都取消**

每次用同一条判断式去认（判断式写进结果文档，比如「`REPLY` 下面有 `title` 含 Post 的 `AXButton`」或「最后一条回复的文字匹配某个词表」）。同时拿 10 条普通的回复去试同一条判断式，数误认几次。

- [ ] **Step 4: 填「T8」一节并提交**

写：判断式；10 次里认出几次；10 条普通回复里误认几次。**认得稳** = 认出 10 次，误认 0 次。

```bash
git add docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md && git commit -m "docs(probe): rapp app 试验 T8 的结果"
```

---

### Task 7: 写结论，修订规格，合并文档

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md`（加「结论」一节）
- Modify: `docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md`（§9 和受影响的小节）

**Interfaces:**
- Consumes: Task 2–6 的全部结果。
- Produces: 下一份计划（第 1 段）要用的 4 张定案的表。

- [ ] **Step 1: 在结果文档里写「结论」一节，4 张表，每个 app 一行**

| 表 | 列 | 按什么定 |
| --- | --- | --- |
| 投递从第几级起 | app、级 | 规格 §6.5。T1 通过而且 T3 的「按控件」可用 → 1；否则 T3 的点击、逐字或 ⌘V、回车都可用 → 2；否则 → 3 |
| 写入用哪种办法 | app、先后 | T4 生效 → 设值排第一；T3 逐字可用 → 逐字排第二；⌘V 排最后 |
| 取结果的先后 | app、先后 | T1 通过 → 控件树、复制按钮、文字识别；T1 不通过 → 复制按钮、文字识别 |
| 对外 app 怎么把关 | app、办法 | T8 认得稳 → 只在它问确认时到东家；认不稳 → 每句都问（规格 C17） |

表后写 3 行：T2 里哪些状态下控件树不更新（这些状态下「等」和「取」要先把窗口恢复出来，还是只能报错）；T5 里哪些模式写不了本地文件；T7 的建议。

- [ ] **Step 2: 修订规格**

- §9：每一项后面加「结果：通过 / 不通过 / 没测」，并指向结果文档。
- §6.3 的示例：把 `targets` 里没实测过的角色和名字，换成 Task 2 里 Claude 实际读到的。
- §6.5、§6.7、§6.10：各加一句，指向「结论」里对应的表。
- §8：T7 的建议写进第二期那一行，标明「等东家定」。
- 规格开头的状态行加一句：`2026-12-xx 按试验结果修订，见 2026-12-12-rapp-app-commands-probe-results.md`。
- 结果和规格里已定的事冲突时（比如三个 app 后台都不灵），不改用户定的条目，在「结论」里列出来，报给东家定。

- [ ] **Step 3: 提交，只把两份文档带回本机 main**

```bash
git add docs/superpowers/specs && git commit -m "docs(spec): rapp app 规格按 8 项试验的结果修订"
cd /Users/bruce/git/rapp && git checkout probe/app-p0 -- docs/superpowers/specs/2026-12-12-rapp-app-commands-probe-results.md docs/superpowers/specs/2026-12-12-rapp-app-commands-design.md
git commit -m "docs(spec): rapp app 试验结果和规格修订（自 probe/app-p0）"
```
这不是一次分支合并：只取这 2 个文件，探针代码不进 main。
分支 `probe/app-p0` 和 `.worktrees/app-p0` 不删，探针以后回归时还要用。

- [ ] **Step 4: 向东家汇报**

用 `rapp emit done` 发一句：8 项里几项通过、三个 app 各从第几级起、T7 的建议、有没有要东家定的冲突。长的内容用 `rapp res add` 交出结果文档。

---

## 后面的计划怎么切（等本计划的结论出来再写）

| 段 | 做什么 | 主要动哪里 |
| --- | --- | --- |
| 1 | 规则包的动作层：格式、目标的两种找法、配方的步骤和核对、5 个核对结果的词。纯逻辑，全部单测 | `Sources/RappCore/StateRules/` |
| 2 | 被控端执行：读控件树的文字、3 级投递、事务、取结果、盯目录 | `Sources/rapp-host/` |
| 3 | 操作会话和 4 条命令：服务到被控进程、设备之间的指令、命令行 | `rust/service/`、`rust/net/`、`rust/cli/` |
| 4 | 放行、记录、「有人在用」「在忙」、输出约定和文件交出 | `rust/service/`、`rust/term/` 里放行那一块 |
