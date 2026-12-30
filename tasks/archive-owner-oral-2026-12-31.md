# 任务单：把东家口述验过的真机检查从 todo.md 归档（2026-12-31）

## 背景

2026-12-31 早上，东家把 rApp 按 24 个大功能逐个说了使用情况：17 个「常用，没问题」，7 个「用过，有问题」。东家定了：说「过」的功能下面，**12-18 和以前进 `tasks/todo.md` 的真机检查整节归档**，不逐条打勾；之后进来的留着。

口述盖得住每天走的主路径，盖不住没碰过的边角，所以归档时写明出处，不把 `- [ ]` 改成 `- [x]`。

本单只动文档：`tasks/todo.md`、`tasks/device-check-2026-12-18.md`，新建 `docs/archives/2026-12-31-todo-owner-oral-acceptance.md`。不改代码，不发版。

## 要做的

1. 新建 `docs/archives/2026-12-31-todo-owner-oral-acceptance.md`。开头写三行：这是什么（东家 2026-12-31 口述「常用，没问题」的功能下、12-18 和以前的真机检查）；怎么读（没勾不等于没做，是没有逐条验，日常使用没出问题）；从哪个提交的 `tasks/todo.md` 搬来的。
2. 把下面「归档候选」里的每一节从 `tasks/todo.md` **原样搬**过去。一节 = 标题那一行，到下一个 `#`、`##`、`###` 标题之前。标题后面加「（东家 12-31 口述：常用，没问题）」。已勾的 `- [x]` 跟着整节走。
3. **搬之前逐条看这一节没勾的**，分两种：
   - 是真机检查（在哪、点什么、看到什么）：跟着归档。
   - 是开发步骤、等东家定的事、要东家动手的事：对代码和提交查一下。做完了的跟着归档；**没做完、或者查不清的，这一节留在 todo.md 不搬**，记进报告。
4. 按标题的文字找节，不按行号。下面的行号是 `tasks/todo.md` 在提交 37895f661 上的，只当提示。标题找不到或有两处一样的，不动，记进报告。
5. `###` 小节搬走而它上面的 `##` 留着：照常。`##` 搬走而它下面的某个 `###` 留着：在 todo.md 里留下那一行 `##` 标题（不带正文），别让留下的小节挂到别的标题下面。
6. `tasks/device-check-2026-12-18.md` 整个移到 `docs/archives/`。它按行号指向 todo.md，这次一搬行号全变；它里面还要验的条目本来就在 todo.md 留着的那些节里。
7. 不要顺手清别的：已经全勾完的节、Linux 各版的发布记录、「未来规划」「回顾」都不动。
8. 在分支 `docs/archive-owner-oral` 上做。**今天（2026-12-31）不合进本机 main**：东家要求这次的改动不进今天的版本，文档也一样。做完停在分支上报告，东家点头以后再合；那时别的 session 多半又改过 todo.md，先 `git merge main` 再合，提交信息 `merge: 东家 12-31 口述验过的真机检查归档（docs/archive-owner-oral）`。

## 做完报这几个数

- 归档了几节、几条；候选里留下没搬的几节，各是为什么。
- `tasks/todo.md` 还剩几节有没勾的、一共几条（现在是 279 节、2263 条）。
- 标题没找到或重复的。

## 不归档的（都留在 todo.md）

- 东家说「有问题」的 7 个功能下面的全部：离开工位（手机第一版、等候卡片、在哪看到就在哪答）、圆桌数据和角色、安全（外部风险、应用锁、执行权限、批准）、多账户和系统级服务和不锁屏、安卓、Windows 和 Linux、接各家 AI 工具（rapp app、OpenCode、dsh-tui、模型和用量、Host 的 AI 工具）。共 71 节、540 条。
- 12-19 以后进 todo.md 的：8 节、57 条。
- 对着东家备注的（下面列了）：18 节、203 条。
- 不是验收的（下面列了）：9 节、35 条。
- 归不到 24 个功能里的：14 节、72 条。

### 对着东家备注的，留着

东家的备注：文本终端「偶尔因权限问题卡住」；语音「领域词汇实时勘误还没有」；端口「有时候出现抢端口的问题」；实时文档「还没有遇到过 agent 并行修改文档」；等处理列表「有时候没有，可能是终端解析 agy 等结果的问题」。

- L1764（11 条）长语音先让 AI 整理（feat/llm-endpoint，2026-11-20）实机检查
- L1793（6 条）app 端口映射（feat/app-port-maps，2026-11-20）实机检查
- L1855（4 条）语音记住改法 + 按用途整理（feat/voice-learn、feat/voice-mode，2026-11-21）实机检查
- L1932（15 条）语音本机纠词 L1（feat/voice-fix，2026-11-25，规格 `docs/superpowers/specs/2026-11-24-rapp-voice-local-fix-design.md` §10）实机检查
- L2071（10 条）程序状态 S1（分支 `feat/program-status-s1`，2026-11-25）实机检查
- L2087（7 条）状态队列、需要你直达、总览程序状态（分支 `feat/overview-term-status`，2026-11-25）实机检查
- L2112（17 条）状态规则 R1–R4、R6（分支 `feat/app-state-rules`，2026-11-25）实机检查
- L2373（42 条）rapp-state 状态服务（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-state-design.md`，分支 `feat/rapp-state-p1`）
- L2435（7 条）新建文本终端被授权框卡住（分支 `fix/term-consent`，2026-11-26）
- L2448（4 条）新建文本终端说有授权框，其实没有（分支 `fix/term-consent-entitlement`，2026-11-28）
- L3450（8 条）在干活的卡片：底边流光 实机检查（分支 `feat/card-working-line`）
- L3657（5 条）⌘T / 新建终端被系统弹框挡住（分支 `fix/term-system-dialog`，2026-12-02）
- L3873（7 条）「需要你」的忽略、提醒日志、界面减量（规格 `docs/superpowers/specs/2026-12-03-rapp-needs-ignore-design.md`，分支 `feat/needs-ignore`）
- L4393（2 条）控制 Ghostty 被直接拒绝、不弹授权框（分支 `fix/app-apple-events`，2026-12-09）
- L4664（8 条）临时借端口
- L5486（10 条）实时文档第 1 步，真机验收（feat/live-doc）
- L5501（20 条）实时文档第 2 步，真机和 note.md 验收（feat/live-doc-2）
- L5529（20 条）实时文档第 3 步，真机验收（feat/live-doc-3）

### 不是验收的，留着

- L38（1 条）M5 macOS 打包　— 开着的一条是 Developer ID 签名和公证，等东家的证书，不是验收
- L60（6 条）有期限：2027-01-08 起发的版本，完全去掉 `workspace` 的同步写
- L141（10 条）Host 职责与迷宫：真机验收（规格 `docs/superpowers/specs/2026-12-20-rapp-host-roles-maze-design.md`，计划 `docs/superpowers/plans/2026-12-20-rapp-host-roles-maze.md`，分支 `feat/maze-s1s2`、`feat/maze-s3`、`feat/maze-s4s5`）
- L920（3 条）项目数据统一叫 projects，第一步（feat/projects-json，2026-12-08）　— 和 01-08 去掉 workspace 同步写连着
- L1225（1 条）数据目录 ~/rapp（2026-11-13，规格 2026-11-13-rapp-data-dir-design.md，计划 2026-11-13-rapp-data-dir.md）
- L3960（3 条）Mac 包标识换成 com.rapphub.rapp（App Store 一条记录管 iPhone/iPad/Mac，2026-12-03 用户定）　— App Store 包标识，含上架的事
- L4083（5 条）iOS 上架：商店版与演示模式（feat/ios-store，2026-12-08）
- L4748（3 条）公共中转试用申请（feat/trial-queue，2026-12-11）
- L5158（3 条）收活时报用到的经验（feat/lesson-used，2026-12-13，规格 2026-12-13-rapp-host-lesson-used-design.md，未发版）实机检查

## 归档候选（159 节、1356 条）

按功能分。每行：行号提示、没勾的条数、标题原文。


### 应用窗口串流（2 节、7 条）

- L1831（3）看不见的会话停画面（feat/offstage-pause，协议 v15，2026-11-22）
- L3861（4）打开串流前先还原隐藏 / 最小化的窗口（fix/restore-hidden-windows，2026-12-03）

### 文本终端（25 节、216 条）

- L155（9）项目里结束的终端不再一张张出卡：真机检查（SF-261218-04，分支 `fix/project-ended-terms`）
- L183（7）常驻终端开机、服务重启后自动重开：真机检查（SF-261218-01，分支 `feat/kept-restart`）
- L349（11）结束的终端不出卡、所有卡片加「退出」：真机检查（SF-261215-01，分支 `fix/sf-261215-01`）
- L416（9）⌘T 新建终端能取消、等得短、原因说准：真机检查（SF-261213-33，分支 `fix/sf-261213-33`）
- L781（9）会话历史第 2 段：收起和接回（feat/session-park）
- L805（12）会话历史第 3 段：盘点清单（feat/session-inventory）
- L1046（6）终端字形：花式下划线、Powerline、盲文、随包字体（RAPP-261209-07，feat/term-glyphs）
- L1469（7）终端跟着主控台窗口 真机检查（分支 feat/term-fit）
- L2032（5）终端在前、桌面第二（分支 `feat/term-card-first`，2026-11-30）
- L2099（8）终端名用标题、总览终端新建（分支 `feat/term-title`，2026-11-25）实机检查
- L2135（6）新文字终端开在 Terminal 标签页里（分支 `feat/term-tabs`，2026-11-25）实机检查
- L2159（19）多终端：⌘T 新建、结束终端（分支 `feat/term-multi`，2026-11-26）实机检查
- L2210（18）文本终端恢复（规格：docs/superpowers/specs/2026-11-26-rapp-term-restore-design.md，计划：docs/superpowers/plans/2026-11-26-rapp-term-restore.md）
- L2488（15）快捷区第二行：⌘T、单独的 ⌘ 和 ⌃（分支 `feat/bar-cmd`，2026-11-27）
- L2730（8）总览本机列：终端卡片（feat/overview-local-terms）
- L3230（14）直打（收起留键盘）实机检查（分支 `feat/direct-keyboard`，规格 `docs/superpowers/specs/2026-11-29-rapp-direct-keyboard-design.md` §8）
- L3353（9）Ghostty 文本终端实机检查（分支 `feat/ghostty-term`，规格 `docs/superpowers/specs/2026-11-30-rapp-ghostty-term-design.md` §7）
- L3373（9）文本终端双指滚动实机检查（分支 `feat/term-scroll`，规格 `docs/superpowers/specs/2026-11-30-rapp-term-scroll-design.md` §8）
- L3511（1）终端卡在备用画面、滚轮不动（fix/term-mouse-wheel，2026-12-01）
- L4159（5）终端 app 排序实机检查（分支 `feat/term-app-order`，规格 `docs/superpowers/specs/2026-12-08-rapp-term-app-order-design.md` §5）
- L4402（2）打不开 Ghostty 时不卡死（分支 `fix/term-fallback`，2026-12-09）
- L4438（1）本机设置里也能排终端 app（分支 `feat/local-term-order`，2026-12-09）
- L4462（17）会话编号和终端历史，第 1 段（feat/session-history，2026-12-09）
- L4528（5）Ghostty 窗口跟着主控台的高度（分支 `fix/ghostty-fit`，2026-12-09）
- L4582（4）iTerm 改走 AppleScript（feat/term-install，2026-12-09）

### 输入（14 节、126 条）

- L377（18）就地写作条第一期：真机检查（已合并，INLINE-BAR，随时可能撤下来）
- L1313（1）写作面板（规格 `docs/superpowers/specs/2026-11-14-rapp-composer-writing-panel-design.md`，W1–W16）
- L1324（3）输入记录（规格 `docs/superpowers/specs/2026-11-14-rapp-input-history-design.md`，§10 H1–H3）
- L1872（12）PC 端按键区 + 常用语条（feat/pc-key-bar，2026-11-24）
- L1907（12）输入块（feat/input-dock，2026-11-24）实机检查
- L1956（13）快捷区开关（feat/quick-toggle，2026-11-25）实机检查
- L1993（8）快捷区按键重排（feat/key-bar-keys，2026-11-25，已发版 0.15.25）
- L2317（13）常用语条命令（feat/strip-commands，2026-11-26）实机检查（规格 `docs/superpowers/specs/2026-11-26-rapp-strip-commands-design.md` §13）
- L2334（16）输入法跟着意图走（feat/ime-intent，2026-11-26）实机检查（规格 `docs/superpowers/specs/2026-11-26-rapp-ime-intent-design.md`）
- L2652（8）快捷区第一行（计划 `docs/superpowers/plans/2026-11-27-rapp-quick-row.md`，分支 `feat/quick-row`）
- L2669（6）命令▾ / 常用语▾（分支 `feat/cmd-menu`，设计 `docs/superpowers/specs/2026-11-27-rapp-cmd-menu-design.md`）
- L2680（5）快捷区键面字形（分支 `feat/key-glyphs`）
- L2690（5）回车、方向键改画图标；常用语按钮至少三字宽；⌃ 写成 Ctrl（分支 `feat/key-icons`）
- L3888（6）写作面板快捷键可以改（写作面板规格 W8 的 2026-12-03 补充，分支 `feat/composer-hotkey`）

### 语音输入（15 节、151 条）

- L631（6）语音面板上面放不下就往下长（SF-261213-19，fix/sf-261213-19，2026-12-13）
- L997（12）手机：画面铺满 + 会话里只留语音（feat/phone-fit-voice，2026-12-04）
- L1550（23）按住说话（0.14.x，feat/voice-input）
- L1622（20）macOS 按住说话（真机）
- L1644（8）iOS 语音按钮单手位置 + 输入板打开时保留（fix/ios-voice-panel-open，真机）
- L1780（8）整理提速（feat/tidy-faster，2026-11-21）实机检查
- L2928（5）语音换成微信离线模型（验证用，`RAPP_SPEECH=wx`；设计 `docs/superpowers/specs/2026-11-28-rapp-wx-offline-asr-design.md`）
- L2939（13）正式版微信语音实机检查（分支 `feat/wx-official`，设计 `docs/superpowers/specs/2026-12-01-rapp-wx-official-design.md`）
- L3595（4）「语音识别」行：引擎和模型进度（feat/wx-status，叠在 feat/wx-official 上，2026-12-01）
- L3645（4）微信离线语音：短句开头认错（2026-12-02，规格 `docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md`）
- L4003（9）豆包说完直接发到远端（2026-12-07，feat/dictation-clip，规格 `docs/superpowers/specs/2026-12-07-rapp-dictation-clip-design.md`）
- L4198（14）X-ASR 离线语音实机检查（分支 `feat/xasr`，规格 `docs/superpowers/specs/2026-12-08-rapp-xasr-design.md`）
- L4232（6）语音突显：说话时压低旁人的声音（feat/voice-isolation，2026-12-08）
- L4601（9）按住说话固定在最下面（feat/voice-bottom，2026-12-10，规格 `docs/superpowers/specs/2026-12-10-rapp-voice-bottom-design.md`）
- L5045（10）语音输入断线不丢内容（SF-261212-07，Opus 重做 fix/voice-redo，2026-12-12）实机检查

### 剪贴板和会话资源（13 节、114 条）

- L365（7）终端历史里的路径能点开：真机检查（SF-261213-35，分支 `fix/sf-261213-35`）
- L691（7）远程右键菜单「粘贴」（SF-261212-06，feat/menu-paste，2026-12-13）
- L703（10）主机资源诊断（SF-261211-01，feat/sf-261211-01-diag，合并 e4ca5a05，2026-12-13）
- L1085（2）剪贴板与编辑器（协议 v5）（规格：`docs/superpowers/specs/2026-11-11-rapp-clipboard-composer-design.md`）
- L1577（1）0.14.7 发布（2026-11-18，捏合缩放 + 协议 v14 + 剪贴板崩溃修复）
- L4127（6）会话资源第 1 段：rapp res add / ls / get / put（feat/session-resources-p1，2026-12-08）
- L4247（14）终端里的文件点一下就打开（feat/term-open-files，2026-12-08）
- L4269（12）会话资源 · 文件夹（feat/res-folders，2026-12-10）
- L4288（11）会话资源 · 预览和进度（feat/res-preview，2026-12-10）
- L4307（6）会话资源第 4 段：卡片和大纲（feat/res-cards，2026-12-09）
- L4323（12）会话资源第 3 段：查看页、在远端打开、资源页（feat/res-view，2026-12-09）
- L4344（15）终端输入框带附件（feat/term-attach，2026-12-08）
- L5022（11）剪贴板重做（SF-261212-04，Opus 重做，fix/opus-clip，2026-12-12，未发版）

### 总览 / 全景（28 节、247 条）

- L328（6）连接窗口开着时点 rApp 图标也能打开主界面：真机检查（SF-261217-02，分支 `fix/sf-261217-02`）
- L933（11）会话卡片两行统一（feat/card-lines，2026-12-08）
- L949（3）项目的上下文：CONTEXT.md 和 `rapp ctx`（feat/project-context，2026-12-08）
- L960（7）总览一列哪些显示、哪些折叠：按注意力，位置固定（feat/fold-attention，2026-12-04）
- L970（8）选应用 6b：Mac 列出装了的应用（feat/installed-apps，2026-12-04）
- L983（11）项目按成员列出 + 后退 / 前进 + 顶栏「最近」（feat/session-history，2026-12-04）
- L1012（10）全景直接列出每台设备开着的东西（feat/overview-open-things，2026-12-04）
- L1025（8）选应用：不再填包名（feat/pick-apps，2026-12-04）
- L1036（6）常驻卡不再消失（feat/pinned-cards，2026-12-04）
- L1146（33）主界面 S2–S6（分支 `feat/main-window-s2-s6`；S7 先不做，S8 不在范围内）
- L1722（13）Dock 右键菜单（feat/dock-menu）实机检查
- L1804（6）主程序图标 B-Aqua（feat/app-icon-aqua，2026-11-21）实机检查
- L1862（4）应用名统一为 rApp（feat/name-rApp）
- L2018（8）总览「打开应用」菜单（分支 `feat/overview-open-apps`，2026-11-25）
- L2274（1）设备系统图标（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-device-os-marks-design.md`，计划 `docs/superpowers/plans/2026-11-26-device-os-marks.md`）
- L2279（16）会话标注（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-session-labels-design.md`，计划 `docs/superpowers/plans/2026-11-26-rapp-session-labels.md`，分支 `feat/session-labels`）
- L2356（11）设备负载（规格 `docs/superpowers/specs/2026-11-26-rapp-device-load-design.md`，计划 `docs/superpowers/plans/2026-11-26-rapp-device-load.md`，分支 `feat/device-load`）
- L2424（5）总览本机列折叠（分支 `feat/overview-fold-local`，2026-11-26，合并 bf06a8a6）
- L2635（7）总览本机列：连上的服务（feat/overview-local-services）
- L3413（22）布局 L1 实机检查（feat/layout，规格 `docs/superpowers/specs/2026-11-30-rapp-layout-design.md` §8 的 1–12）
- L3669（4）总览本机名（feat/overview-local-name）实机检查
- L3708（2）项目 scope（规格：`docs/superpowers/specs/2026-11-26-rapp-project-scope-refactor-design.md`）
- L3732（5）会话列表看一眼没打开的串流会话（feat/peek-standby）
- L3899（5）范围切换快捷键和顶栏项目名（分支 fix/project-name-width，2026-12-03）
- L3907（5）项目全景里的设备 + 全景按钮（2026-12-03，feat/project-devices）
- L4718（5）卡片说人话
- L4807（17）卡片统一菜单（feat/card-menu，2026-12-11，规格 §9 验收）
- L4911（8）卡片分组（feat/card-groups，2026-12-11，规格 2026-12-11-rapp-card-groups-design.md）

### 画布、实时文档、阅读页（9 节、75 条）

- L460（8）项目里的「画布」入口和 3 个示例画布（SF-261214-05，feat/canvas-entry，2026-12-14）
- L473（5）分享外链：文档信息折叠、mermaid 画成图（SF-261214-04，fix/link-page，2026-12-14）
- L511（22）项目画布第 2 段：应用（feat/canvas-p2）
- L562（4）项目画布第 1 段：设备上验收（feat/canvas-gather，2026-12-14 合进本机 main）
- L571（2）项目画布第 2 段 A：Rust（feat/canvas-p2）
- L582（5）项目画布第 2 段 B：画布页（feat/canvas-p2）
- L870（13）内置浏览器第 1 段：手机和平板的阅读页（feat/browser-p1，2026-12-10）
- L888（8）阅读页顶栏和系统操作统一（feat/reader-toolbar，2026-12-10）
- L4957（8）分享外链（feat/share-link，2026-12-11）

### Host 上岗（25 节、227 条）

- L241（13）能力目录 `rapp who`：真机检查（规格 `docs/superpowers/specs/2026-12-14-rapp-who-directory-design.md` §10，计划 `docs/superpowers/plans/2026-12-14-rapp-who-directory.md`，分支 `feat/who-directory`）
- L260（6）项目经理：真机检查（分支 `feat/ctx-project-pm`）
- L289（7）Host 开的终端卡片归对项目、判断不出只在「全部」：真机检查（SF-261217-04，分支 `fix/sf-261217-04`）
- L316（7）项目经理的设置界面：真机检查（分支 `feat/project-pm-ui`）
- L444（9）汇报位置：真机检查（规格 `docs/superpowers/specs/2026-12-14-rapp-pos-report-design.md`，分支 `feat/pos-report`）
- L483（9）新版本发布就叫醒各台的 Host 升级（SF-261214-03，feat/update-notify，2026-12-14）
- L822（8）Host 能力分层第 1 段：`rapp host`、组件巡检、跨 harness 技能（feat/host-cli-p1，2026-12-10）
- L835（12）Host 档案第一期（feat/host-profile-p1，2026-12-10）
- L2146（8）总览「正在被接入」、连接管理小窗口不弹（分支 `feat/overview-inbound`，2026-11-25）实机检查
- L4026（7）支持 Host：emit 说明原因、套接字入口、Host 组件（2026-12-07，feat/emit-why、feat/ipc-unix-socket、feat/host-component）
- L4058（12）Host Agent 终端：定时送的话由用户写、去掉确认框提醒、Host 标记、巡检和派活 skill（2026-12-09，feat/host-agent-terminal）
- L4109（9）Host 管终端的 6 条命令，第 1 段（2026-12-08，feat/term-commands-p1，规格 `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`）
- L4499（5）Host 管终端的 6 条命令，第 2 段：跨设备和界面（2026-12-09，feat/term-commands-p2，规格 `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md` §13）
- L4514（2）Host 管终端的 6 条命令，第 3 段：换掉试验脚本（2026-12-09，feat/term-commands-p3，规格同上 §14）
- L4679（13）Host 设置页（feat/host-settings，2026-12-11，规格 §9 验收）
- L4699（14）Host 卡片（feat/host-card，2026-12-11，规格 §8 验收）
- L4738（1）Host 目录里两份 skill 要重新复制
- L4780（6）Host 目录改英文名：rename 和旧名提醒（feat/host-rename，2026-12-11，英文名规格 §5 验收）
- L4839（11）Host 灵魂矩阵（feat/host-soul，2026-12-11）
- L4855（8）Host 审查小问题一起修（fix/host-minors，2026-12-11）
- L4879（25）Host 定时任务（feat/host-cron，2026-12-11，cron 规格 §12 验收）
- L4939（13）Host 设置马上生效（feat/host-apply-now，2026-12-11，规格 2026-12-11-rapp-host-apply-now-design.md）
- L5404（8）接管终端第 1、2 段：真机验收（SF-261218-03）
- L5418（9）接管终端第 3 段：rApp 显示和菜单，真机验收（SF-261218-03）
- L5433（5）接管终端第 4 段：拖，真机验收（SF-261218-03）

### Host 之间（3 节、23 条）

- L302（9）有人正在 Host 终端里打字时，别人送来的话先排队：真机检查（SF-261217-03，分支 `fix/sf-261217-03`）
- L403（7）`rapp host send`：同步给 Host 送一句话（规格 `docs/superpowers/specs/2026-12-13-rapp-host-send-design.md`，分支 `feat/host-send`）
- L4829（7）Host 和小弟分开（feat/host-xiaodi，2026-12-11，规格 §实机检查）

### 第一次上手（6 节、39 条）

- L195（6）第一次上手 V1：没授权的 Mac 能不能被加上、开文本终端、正常输入：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 第 0 节 V1）
- L206（6）第一次上手 A：手机和平板的还没有设备卡片：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 5.1，计划 `docs/superpowers/plans/2026-12-18-rapp-first-run-a.md`，分支 `feat/first-run-a`）
- L215（6）第一次上手 B：手机加上第一台电脑后开第一个终端：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 5.2，计划 `docs/superpowers/plans/2026-12-18-rapp-first-run-b.md`，分支 `feat/first-run-b`）
- L226（8）第一次上手 C：电脑上的上手卡片：真机检查（规格 `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 5.4，计划 `docs/superpowers/plans/2026-12-18-rapp-first-run-c.md`，分支 `feat/first-run-c`，改顺序在 `first-run-order`）
- L653（8）扫码加设备（SF-261213-18，feat/sf-261213-18-qr，2026-12-13）
- L4017（5）连接串：一次粘贴就加好一台设备（2026-12-07，feat/connect-string，规格 `docs/superpowers/specs/2026-12-07-rapp-connect-string-design.md`）

### 连接（8 节、36 条）

- L169（9）公共服务连不上的提示条：真机检查（SF-261218-02，分支 `feat/service-down-banner`）
- L609（7）回到前台自动重连各台设备（SF-261213-25，fix/sf-261213-25，2026-12-13）
- L1421（6）统一分享号 真机检查
- L1609（2）iOS 断开后连不上中继、重连全失败（2026-11-18，用户报告，diag/ios-net-errors）
- L1617（1）重连时 A 报「first message must be hello」（2026-11-18，用户报告，fix/hello-first）
- L3694（4）设备 id 统一与改名（2026-12-02）
- L3721（4）经 relay 找中心服务（feat/center-relay）
- L4429（3）总览的设备菜单加「重连」（分支 `feat/column-reconnect`，2026-12-09）

### 中心服务（7 节、48 条）

- L1396（9）协议 v13：A 端提示（弹窗挡点击、点开了别的 app、密码框）（已合并到 main，随 0.13.0 发布）
- L2043（3）升级后开机冒出旧版 rApp（2026-11-25，分支 `fix/update-previous-inert`，已发版 0.15.25）
- L2255（11）rapp update / 自动升级（规格：`docs/superpowers/specs/2026-11-26-rapp-cli-update-design.md`，分支 `feat/cli-update`）
- L2588（11）设备之间的数据全部经中心服务同步，不再用 git（规格 `docs/superpowers/specs/2026-12-02-rapp-center-sync-design.md`，分支 `feat/center-sync`，2026-12-02）
- L2610（6）中心服务 G1（规格 `docs/superpowers/specs/2026-11-27-rapp-center-design.md`，计划 `docs/superpowers/plans/2026-11-27-rapp-center-g1.md`，分支 `feat/center-g1`，2026-11-27）
- L3636（4）服务端组件（规格 `docs/superpowers/specs/2026-12-01-rapp-service-components-design.md`，计划 `docs/superpowers/plans/2026-12-01-rapp-service-components.md`，分支 `feat/service-components`）
- L3678（4）总览设备名跟着中心服务即时更新（fix/overview-names-live）实机检查

### iPhone / iPad（4 节、47 条）

- L1430（10）iPad / Duo P0 探查留下的
- L1451（15）P1 真机验收清单（分支 feat/ipad-p1，Duo 已装上，详见 `docs/superpowers/measurements/2026-11-17-rapp-ipad-p1.md`）
- L1545（1）iPad 捏合缩放与局部串流（2026-11-18，feat/pinch-zoom）
- L1655（21）iOS 内置输入法 实机检查（分支 feat/ios-rime，规格 `docs/superpowers/specs/2026-11-20-rapp-ios-rime-ime-design.md` §7，Duo 和 iPad 各一遍，接实体键盘）

## 这张单子怎么来的

归法是按每节标题的关键字对到功能上，日期取标题那一行进 todo.md 的提交日期（`git blame`）。关键字会归错，所以有上面第 3 步的逐条看。东家的原话和 24 个功能的结论不在仓库里，在东家的笔记里；执行本单不需要读它。

