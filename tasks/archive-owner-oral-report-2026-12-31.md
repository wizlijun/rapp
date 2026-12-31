补：报告要答的三样，按上文的事实对一下（这一件是归档，不是查毛病）
- 实例：这里的「实例」是任务单列的候选节。159 个候选标题在 todo.md 里都按文字找到了，每个只有一处，没有找不到或重复的。
- 找过哪里：本机 main 37895f661 的 `tasks/todo.md`（按标题、行号、没勾条数核对）；留下的 26 节，查了提交记录和代码（见「候选里留下没搬的 26 节」表里每行的依据）。
- 还差什么：没有根因要找。还差的是：候选里 26 节留在 todo.md，没做完或查不清；分支等东家点头再合；`tasks/windows-handoff-2026-12-18.md` 第 92 行还指向挪走的 device-check 文件，合并后再改。

# fb-archive 报告（2026-12-31）

分支 `docs/archive-owner-oral`，从本机 main 37895f661 拉出。**没有合进 main**，没推送、没发版。

- worktree：`/Users/bruce/git/rapp/.claude/worktrees/archive-owner-oral`（沙箱不让 `git worktree add` 写 `.git/worktrees`，改用会话自带的 worktree，放在 `.claude/worktrees/` 下）
- 提交：
  - 1e867dcde docs(tasks): 东家 12-31 口述归档任务单（原样拷入，和主检出里的一字不差）
  - a0c0c7105 docs(tasks): 东家 12-31 口述验过的真机检查归档
- 改的文件只有：`tasks/todo.md`、`tasks/device-check-2026-12-18.md` → `docs/archives/device-check-2026-12-18.md`、新建 `docs/archives/2026-12-31-todo-owner-oral-acceptance.md`；外加第一个提交的任务单。

## 任务单要的数

- **归档了 133 节**：没勾的 1066 条，已勾的 125 条跟着走。
- **候选里留下 26 节**（没勾 290 条），原因见下表。
- **`tasks/todo.md` 还剩 146 节有没勾的，一共 1197 条**（原来 279 节、2263 条；279−133=146，2263−1066=1197）。
- **标题没找到或重复的：没有。** 159 个候选标题都按文字找到，每个只有一处，没勾条数和任务单写的都对得上，行号也都和提示一致。

按功能：

| 功能 | 搬了 | 留下 |
|---|---|---|
| 应用窗口串流 | 2 节 7 条 | 0 节 0 条 |
| 文本终端 | 21 节 153 条 | 4 节 63 条 |
| 输入 | 12 节 117 条 | 2 节 9 条 |
| 语音输入 | 13 节 124 条 | 2 节 27 条 |
| 剪贴板和会话资源 | 13 节 114 条 | 0 节 0 条 |
| 总览 / 全景 | 23 节 199 条 | 5 节 48 条 |
| 画布、实时文档、阅读页 | 5 节 30 条 | 4 节 45 条 |
| Host 上岗 | 22 节 184 条 | 3 节 43 条 |
| Host 之间 | 2 节 16 条 | 1 节 7 条 |
| 第一次上手 | 6 节 39 条 | 0 节 0 条 |
| 连接 | 7 节 34 条 | 1 节 2 条 |
| 中心服务 | 5 节 33 条 | 2 节 15 条 |
| iPhone / iPad | 2 节 16 条 | 2 节 31 条 |

## 候选里留下没搬的 26 节

| 行号（37895f661） | 没勾 | 标题 | 为什么留 |
|---|---|---|---|
| 781 | 9 | 会话历史第 2 段：收起和接回（feat/session-park） | 「性能重测」是开发步骤，12-10 以后没有重跑 perf 的提交或测量记录，没做完 |
| 2159 | 19 | 多终端：⌘T 新建、结束终端（分支 `feat/term-multi`，2026-11-26）实机检查 | 「iPad 是否该用 ⌘」是待定的决定，代码仍是只有 macOS 认 ⌘（term_stage.dart:249 _mac 只看 macOS），没见到定论 |
| 2210 | 18 | 文本终端恢复（规格：docs/superpowers/specs/2026-11-26-rapp-term-restore-design.md，计划：docs/superpowers/plans/2026-11-26-rapp-term-restore.md） | 「跟进」5 条开发项至少 3 条没做：claude -p 仍被改写、规格没补 docker login、shell_hook.rs 注释仍错位 |
| 4462 | 17 | 会话编号和终端历史，第 1 段（feat/session-history，2026-12-09） | 「Linux 上的性能没有量」没做；「留给以后」里看别的设备的 hist/show、中心服务 /v1/events 不核对发送方、apps.json 不分设备都没见到做完 |
| 1324 | 3 | 输入记录（规格 `docs/superpowers/specs/2026-11-14-rapp-input-history-design.md`，§10 H1–H3） | 「H3 未做」：规格 §10 里 H3 是「以后」的功能（并进全局搜索、时间线、local/ 索引），查不到做过的提交 |
| 3888 | 6 | 写作面板快捷键可以改（写作面板规格 W8 的 2026-12-03 补充，分支 `feat/composer-hotkey`） | 「Linux 分离窗口还写死 Ctrl+Enter」没做：rapp_windows.cc 里仍是写死的 ctrl_enter 判断 |
| 1550 | 23 | 按住说话（0.14.x，feat/voice-input） | 「按住说话后续」几项小改进没做：如 AirPods 连上时监听 AVAudioEngineConfigurationChange 只在 CharTable 放音里有、录音没有；voice_overlay.dart 仍约 507 行没拆 |
| 3645 | 4 | 微信离线语音：短句开头认错（2026-12-02，规格 `docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md`） | 「真人录音验证」（录 40 个短语跑 scripts/wx-eval/real.py）查不到做过；微信引擎已被 X-ASR 取代，这条可能已作废，要协调者定 |
| 2279 | 16 | 会话标注（2026-11-26，规格 `docs/superpowers/specs/2026-11-26-rapp-session-labels-design.md`，计划 `docs/superpowers/plans/2026-11-26-rapp-session-labels.md`，分支 `feat/session-labels`） | 第二期「钉住」三条（标注表交给 serve、HostRow.saved 加 pinned/ended、「启动」用 RestoreTerms 恢复）在代码里找不到，没做；小项也没修。 |
| 3708 | 2 | 项目 scope（规格：`docs/superpowers/specs/2026-11-26-rapp-project-scope-refactor-design.md`） | 「手机的项目过滤以后做」没做：phone/assistant_store.dart:20 注释写着手机还没有项目范围。 |
| 3732 | 5 | 会话列表看一眼没打开的串流会话（feat/peek-standby） | Linux 的 L0 状态规则运行器和 L5 没做：peek.rs:31 的 QUIET_HOST 仍只有 macOS、Windows。 |
| 4807 | 17 | 卡片统一菜单（feat/card-menu，2026-12-11，规格 §9 验收） | 「发版说明兼容那一句要写」查不清：card-menu 随 0.15.188 发出，releases.json 里这一版没有存说明，发版提交也没写。 |
| 4911 | 8 | 卡片分组（feat/card-groups，2026-12-11，规格 2026-12-11-rapp-card-groups-design.md） | 「已知：Host 换了终端后旧 Host 终端开的小弟掉进终端组」是待修的已知问题，没找到修它的提交。 |
| 511 | 22 | 项目画布第 2 段：应用（feat/canvas-p2） | 「以后修」三条没做：canvas_controller.dart 的 place 还是各自 unawaited 发出、没串起来；gui/lib/canvas 里没有 paused 时停止轮询的代码；那几处小问题也没有对应的提交 |
| 571 | 2 | 项目画布第 2 段 A：Rust（feat/canvas-p2） | 「发版说明要写一句兼容性」没做：12-14 前后几版的说明里只有「和 0.15.35 以后的版本互通」，没提旧机器在跑过 rapp canvas new 的仓库里 ctx ls 会失败（这一版已经发了，现在补也没有意义，要东家定是否直接勾掉） |
| 870 | 13 | 内置浏览器第 1 段：手机和平板的阅读页（feat/browser-p1，2026-12-10） | 第 13 条「包体：安卓 APK、iOS 包各多了多少」是要量的开发事项，提交和代码里都找不到量过的记录 |
| 888 | 8 | 阅读页顶栏和系统操作统一（feat/reader-toolbar，2026-12-10） | 第 8 条要查 KaTeX 行内公式没排版的问题，没有找到修复：render.ts 在 12-10 之后只改过 6235a62df（只换变了的段），跟公式无关 |
| 444 | 9 | 汇报位置：真机检查（规格 `docs/superpowers/specs/2026-12-14-rapp-pos-report-design.md`，分支 `feat/pos-report`） | 「上架前看 PrivacyInfo.xcprivacy 要不要声明位置」没定：文件里 NSPrivacyCollectedDataTypes 还是空的，也没有提交记过决定 |
| 4109 | 9 | Host 管终端的 6 条命令，第 1 段（2026-12-08，feat/term-commands-p1，规格 `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`） | 「已知的限制：wait 刚打印 done 就 read 可能少最后一小段」查不到修过的提交，不清楚还在不在 |
| 4879 | 25 | Host 定时任务（feat/host-cron，2026-12-11，cron 规格 §12 验收） | 「这次没做」三条里：设置页看运行记录、tz 认 IANA 时区名都还没做；电脑上批准别的设备的命令任务查不清 |
| 403 | 7 | `rapp host send`：同步给 Host 送一句话（规格 `docs/superpowers/specs/2026-12-13-rapp-host-send-design.md`，分支 `feat/host-send`） | 「Host 新终端接管旧终端开的小弟」还是待定；host-mail 技能的门铃也没换成 rapp host send --on |
| 1609 | 2 | iOS 断开后连不上中继、重连全失败（2026-11-18，用户报告，diag/ios-net-errors） | 「以后可以做」那条：relay 还在用 quinn 自带的 socket（rust/relay/src/main.rs:278 quinn::Endpoint::client），没换成 rapp_net::udp::Runtime，是没做的后续事项 |
| 2255 | 11 | rapp update / 自动升级（规格：`docs/superpowers/specs/2026-11-26-rapp-cli-update-design.md`，分支 `feat/cli-update`） | 审查留下的两条小问题都没修：ps 仍读 comm= 分不出 --cm 小窗；安装中途 panic 后 quit_gui 没有 drop guard 清掉 |
| 3636 | 4 | 服务端组件（规格 `docs/superpowers/specs/2026-12-01-rapp-service-components-design.md`，计划 `docs/superpowers/plans/2026-12-01-rapp-service-components.md`，分支 `feat/service-components`） | 「发版前再核一次 OpenAI 价格」查不到核过的证据：price.rs 的 OpenAI 行和 PRICED_AT 2026-12-01 自 12-02 起没变过 |
| 1430 | 10 | iPad / Duo P0 探查留下的 | 多条是开发或探查：build-ios.sh sim 失败、A 没锁屏时抓不出帧、CPU 对比都查不到修过或做过的证据 |
| 1655 | 21 | iOS 内置输入法 实机检查（分支 feat/ios-rime，规格 `docs/superpowers/specs/2026-11-20-rapp-ios-rime-ime-design.md` §7，Duo 和 iPad 各一遍，接实体键盘） | 第 16 条要把真机数字写进规格 §6.6，规格里仍写着「真机还没量」，没做 |

## 怎么搬的

- 一节 = 标题行到下一个 `#`/`##`/`###` 标题之前，原样搬；归档里标题后面加了「（东家 12-31 口述：常用，没问题）」，`- [ ]` 没改成 `- [x]`。搬完核对过：搬走的每一行都在归档里，一行不多一行不少。
- 归档按 todo.md 原来的顺序排。单独搬走、上面的 `##` 留在 todo.md 的 `###` 小节，前面加了一行引用「在 todo.md 里原在「…」下面」，免得在归档里看着像挂在别的标题下。
- 第 5 步：下面 7 个 `##` 搬走了，但它们下面有 `###` 留着，所以 todo.md 里留了标题那一行（不带正文）：快捷区按键重排、直打（收起留键盘）实机检查、Ghostty 文本终端实机检查、文本终端双指滚动实机检查、布局 L1 实机检查、Ghostty 窗口跟着主控台的高度、Host 审查小问题一起修。其中「后续」「实机要留意」「Ghostty 后续」「双指滚动后续」「布局后续（L1 之后）」这几个小节本来就全勾完或没有勾选项，按第 7 步没动。
- 第 6 步：`tasks/device-check-2026-12-18.md` 用 `git mv` 整个移到 `docs/archives/`，内容没改。

## 自己定的事和依据（按东家 08:47 追加：不问，按证据定）

- **「远程右键菜单「粘贴」」第 6 条「已知限制，确认能接受」**：定为东家已接受，整节归档。依据：东家 12-31 口述这个功能「常用，没问题」，就是在现状下用着没问题；代码里这几处限制没改，也没有要改的计划。
- **「Windows 门禁要跑」这类**（在 13 节里）：定为做完。依据：12-29 在 f4caec65c 上跑的 Windows 全量门禁 `check-windows.ps1 -Build` 全过，之后集成 session 还跑过几轮（02afa5321、743ff5c2c），发版 CI 每次也编 Windows（7fe20c060）。
- **「发版后重新复制技能」这类**（在 4 节里）：定为做完。依据：rel-dg（74590222f）起服务自己换技能，Host 目录的 `.rapp-host/skills.json` 12-30 更新过。
- **候选里留下的 26 节，不改成归档。** 其中有几节写着「待定」或「要东家定」：带键盘的 iPad 用不用 ⌘（L2159），上架前隐私清单要不要声明位置（L444），Host 新终端接不接管旧终端开的小弟（L403）。这些问题这次不替东家拍板，节留在 todo.md。依据：任务单第 3 步定了，没做完或查不清的整节留下。这几个问题本身是产品决定，替东家定已经超出本单「只动文档」的范围。
- **「微信离线语音：短句开头认错」（L3645）留着。** 它要真人录音验证，可微信引擎已经换成 X-ASR（685f37af1），这条多半作废了。但作废不算做完，所以按第 3 步留下。下次清 todo.md 时可以直接标成作废。
- **「项目画布第 2 段 A」（L571）留着。** 它要在发版说明里补一句兼容，那几版早就发了，现在补也没用。但这件事确实没做，所以按第 3 步留下。
- **`tasks/windows-handoff-2026-12-18.md` 第 92 行**还指向挪走的 device-check 文件。定为不改，因为它不在这次能改的范围里。合并以后谁改那个文件，顺手把路径换成 `docs/archives/device-check-2026-12-18.md`。
- 不需要东家机器上的日志，所以没有给 zsh-3 的命令。

## 合并（等东家点头）

到时候 todo.md 多半又被别的 session 改过：在分支上先 `git merge main`，再在 main 上 `git merge --no-ff docs/archive-owner-oral`，提交信息 `merge: 东家 12-31 口述验过的真机检查归档（docs/archive-owner-oral）`。如果合 main 时 todo.md 冲突，按标题找节重放一遍搬移比手解冲突稳。

## 真定不了的

没有。
