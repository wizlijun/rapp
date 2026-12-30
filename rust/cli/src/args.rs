//! The command line: `rapp share|unshare|hosts|pipe|term|update`.

/// What the JetKVM build answers (rapp-edge design §3.1): no Host, no update, no center service.
#[cfg(not(feature = "full"))]
pub const USAGE: &str = "\
rApp（JetKVM 版）：只有终端、端口共享和设置
rapp share [端口…] [--allow 设备,设备] [--raw] [--note 备注] [--proto http|https|tcp|ssh|kvm]
rapp unshare <端口>
rapp hosts [--fresh]                 别的设备分享给本机的端口；一分钟内问过的直接给，--fresh 现在就问
rapp connect                         本机的连接串：对方在「添加设备」里粘贴就能连上（等同于密码）
rapp password set [--stdin]          改本机的被控端密码：输两遍，不显示；改了以后已登录的设备都要重新输（--stdin 从标准输入读一行）
rapp relay                           看本机的中继：地址、key 设了没有、连上没有
rapp relay set <地址:端口> <key>      设中继：和别的设备不在同一个网里时，经它按 ID 连上
rapp relay off                       不用中继
rapp pipe <名字> <端口>
rapp term ls [设备] [--json]          列出终端：编号、名字、状态、状态号、前台程序、目录、谁开的、常驻（不是常驻的写 -）
rapp term open [--on 设备] [--name 名字] [--cwd 目录] [--hold 秒] [--no-pin] [--keep] [--json] [-- 命令…]   开一个终端，不抢到前台
rapp term send <会话> <文字> [--no-enter] [--keys 键,键…] [--note 一句话] [--hold 秒] [--json]   送文字，默认带回车
rapp term send <会话> --allow-once|--deny --answer <状态号> [--note 一句话]   答复权限确认框
rapp term send <会话> --note <意见> --answer <状态号>   只给确认框附一句意见，什么都不送
rapp term read <会话> [--lines N] [--json]   读当前这一屏
rapp term wait <会话> [--after 状态号] [--timeout 秒] [--json]   等终端不在忙
rapp term end <会话> [--json]   结束自己开的终端
rapp term park <会话> [--force] [--json]     收起自己开的终端：结束进程，记录留着，以后能接回
rapp term resume <会话> [--run] [--json]     接回自己开的、收起或结束了的终端，原目录、原对话
rapp term keep <会话> [--off] [--json]       把自己开的终端标成常驻；--off 取消
rapp term hist [--json]               列出结束了的终端，新的在前：编号、名字、怎么结束的、结束时状态、结束时间、起因
rapp term show <会话> [--json]        看一个终端干过什么：开着的、结束了的都行
（<会话> 是 [<设备>/]<编号或名字>；send 里 -- 之后都当文字）
（hist、show 只看本机的）
（park 时程序在干活或在等确认就不收，--force 照收；resume 默认只把命令填好，--run 直接运行）
（--on 别的设备时，--cwd 不写就是那台设备的家目录，相对路径也从那里算起）
（答复提问时，文字就是答案；权限确认框只认 --allow-once、--deny，只有开它的终端能答）
rapp term restore [名字或序号…]
rapp term restore --list
rapp term restore --forget            不再提示恢复这些终端，历史还留着
rapp term restore --forget <编号>…    删掉这几个终端的历史，找不回来
（序号是 --list 里的；几个终端同名时，写名字就是全恢复）
";

#[cfg(feature = "full")]
pub const USAGE: &str = "\
rapp share [端口…] [--allow 设备,设备] [--raw] [--note 备注] [--proto http|https|tcp|ssh|kvm]
rapp unshare <端口>
rapp hosts [--fresh]                 别的设备分享给本机的端口；一分钟内问过的直接给，--fresh 现在就问
rapp connect                         本机的连接串：对方在「添加设备」里粘贴就能连上（等同于密码）
rapp password set [--stdin]          改本机的被控端密码：输两遍，不显示；改了以后已登录的设备都要重新输（--stdin 从标准输入读一行）
rapp relay                           看本机的中继：地址、key 设了没有、连上没有
rapp relay set <地址:端口> <key>      设中继：和别的设备不在同一个网里时，经它按 ID 连上
rapp relay off                       不用中继
rapp pipe <名字> <端口>
rapp term ls [设备] [--json]          列出终端：编号、名字、状态、状态号、前台程序、目录、谁开的、常驻（不是常驻的写 -）
rapp term open [--on 设备] [--name 名字] [--cwd 目录] [--hold 秒] [--no-pin] [--keep] [--sandbox] [--json] [-- 命令…]   开一个终端，不抢到前台
rapp term send <会话> <文字> [--no-enter] [--keys 键,键…] [--note 一句话] [--hold 秒] [--json]   送文字，默认带回车
rapp term send <会话> --allow-once|--deny --answer <状态号> [--note 一句话]   答复权限确认框
rapp term send <会话> --note <意见> --answer <状态号>   只给确认框附一句意见，什么都不送
rapp term read <会话> [--lines N] [--json]   读当前这一屏
rapp term wait <会话> [--after 状态号] [--timeout 秒] [--json]   等终端不在忙
rapp term end <会话> [--used 序号,…|none] [--json]   结束自己开的终端；Host 收回自己开的终端、经验文件里有带序号的条目（## <序号> <题>）时，要用 --used 说这件活用到了哪几条
rapp term park <会话> [--force] [--json]     收起自己开的终端：结束进程，记录留着，以后能接回
rapp term resume <会话> [--run] [--json]     接回自己开的、收起或结束了的终端，原目录、原对话
rapp term keep <会话> [--off] [--json]       把自己开的终端标成常驻；--off 取消
rapp term risk <会话> [--on 设备] [--off] [--hold 秒] [--json]   把终端标成「外部风险」（跑对外 bot 的终端）：里面的程序只能用 rapp host send 给 Host 送话，话尾自动带外部风险标；--off 取消，要东家在 rApp 里点「允许取消」
rapp term hist [--json]               列出结束了的终端，新的在前：编号、名字、怎么结束的、结束时状态、结束时间、起因
rapp term show <会话> [--json]        看一个终端干过什么：开着的、结束了的都行
rapp term clean [设备] [--dry-run] [--json]   关掉空终端（只剩 shell、没人连着、3 分钟没动），恢复框里断开过的拿掉；每行：编号、名字、为什么算空、找回用的命令
rapp term clean --undo <编号>… [--json]       找回清理关掉、拿掉的终端：原编号、原目录重开 shell，拿掉的放回恢复框
（clean 不清常驻、接管、Host 自己的、在干活或在等的、AI 在等输入的、还没收回的小弟；别的设备只能 --dry-run）
（<会话> 是 [<设备>/]<编号或名字>；send 里 -- 之后都当文字）
（hist、show 只看本机的）
（open 跑 claude、opencode 时给这次对话一个编号，接回时接的就是它；--no-pin 不给）
（park 时程序在干活或在等确认就不收，--force 照收；resume 默认只把命令填好，--run 直接运行）
（--sandbox：-- 后面是 claude 时，让它在和 Host 一样的沙箱里跑，读写不了 rApp 的数据；Host 这样开小弟不用等东家点。不带它，Host 开 AI 要东家点）
（--keep 常驻：一直开着的终端，不算进同时 8 个的上限，常驻不限个数。同时在干活的小弟不超过 8 个，常驻的不算；取消常驻不结束终端，超了的话下一次 open 才报满）
（--on 别的设备时，--cwd 不写就是那台设备的家目录，相对路径也从那里算起）
（答复提问时，文字就是答案；权限确认框只认 --allow-once、--deny，只有开它的终端能答）
（往 shell 送命令、带命令开终端，没放开的要东家在 rApp 里点允许（手机、平板、电脑都行）：退出码 6 是没同意，7 是还在等，用同样的参数再运行一次接着等）
（标外部风险谁都能做；取消要东家点头，被标的终端自己取消不了；在外部风险终端里跑别的 rapp 命令都会被拒：「外部风险卡片不能做这件事」，退出码 6）
rapp term restore [名字或序号…]
rapp term restore --list
rapp term restore --forget            不再提示恢复这些终端，历史还留着
rapp term restore --forget <编号>…    删掉这几个终端的历史，找不回来
（序号是 --list 里的；几个终端同名时，写名字就是全恢复）
rapp app ls [设备] [--json]                                      列出能操作的图形 app 和它现在的对话
rapp app send [设备/]<app> --chat <对话名> [--hold 秒] [--json] [--] <文字>
rapp app wait [设备/]<app> [--timeout 秒] [--json]                等上一句说完（默认 600 秒）
rapp app read [设备/]<app> [--json]                               取回复
rapp app clear [设备/]<app> --chat <对话名> [--json]              清掉你留在输入框里的字（别人的字不动）
rapp app key [设备/]<app> --chat <对话名> [--hold 秒] [--json] <键>[,<键>…]    按键：delete、enter、esc；enter 要东家点头，只能放最后
（<app> 写名字或编号，比如 claude、antigravity、grok；只有 Mac 上的 app 能这样用）
（发话前要东家在卡片上点头：退出码 6 是没同意，7 是还在等，用同样的参数再运行一次接着等；key 在 enter 前还有别的键，就只写 enter 再运行）
（上一句的回复取走以前不能再发；退出码 4 是不知道发出去没有，先去 app 里看一眼，别直接重发）
rapp update [--yes] [--proxy URL] [--timeout 秒] [--json]
                                                 立即升级到最新版（支持 http/https/socks5/socks5h 代理）
rapp update check [--proxy URL] [--timeout 秒] [--json]
                                                 只检查（并下载），不装
rapp update status [--json]                     看升级状态
rapp update proxy <URL>|off                     自动检查和下载新版本时走的代理（off 不用）
rapp update rollback [--timeout 秒] [--json]    回到上一版
rapp center                                     看中心服务
rapp center on|off                              在这台上开、关中心服务
rapp center prefs                               中心服务上存的各份设置：时间和大小（不显示内容）
rapp center backup                              看中心服务的备份：这台留哪一档、几份、上次什么时候、哪些设备上有
rapp center backup on|off|now                   这台留不留备份（默认留轻的那一档）；now 马上取一份
rapp center backup full on|off                  这台也留输入历史、钉住的文字、项目数据、位置（默认不留）
rapp center restore <目录> [--yes]              用一份备份恢复中心服务，并在这台上开着（原来的数据改名留着）
rapp load [设备…] [--top] [--json]   各设备的余力、各项数值、警告；不写设备名就列出全部，含本机
rapp load pick [--json]              推荐一台设备，并说明原因
rapp components [设备] [--json]               列出组件和状态（不写设备就是本机）
rapp components on|off <组件> [设备] [--json]  开关组件
rapp components set <组件> <json> [设备]       改组件的配置（整份替换）
rapp tokens [设备…] [--refresh] [--json]          AI 订阅的余量和今天的工时单
rapp tokens tasks [设备] [--today|--week|--days N] [--json]   每个任务的工时、token 和成本
rapp tokens daily [设备] [--days N] [--json]      每天的汇总
rapp tokens pick [--json]                          推荐一个还有余量的订阅和设备
rapp tokens budget [--maze] [--json]               日预算（上周 7 天日均）；--maze 打印迷宫这一份；一份从中午 12 点算起
rapp metric put [--who me|设备] --name 名字 --abbr 两个字符 --value 0-100 [--level ok|warn|danger] [--note 一句话] [--ttl 秒] [--json]   推一条指标，显示在头像上方（不写 --who 是东家的；--ttl 不写是 6 小时后算旧）
rapp metric ls [--who me|设备] [--json]           看指标：东家推进来的，和每台设备 Host 的余力（LD）、额度（TK）；旧了的标出来
rapp metric rm [--who me|设备] <名字> [--json]     删一条推进来的指标
rapp metric pick [--who me|设备] <名字> [<名字>] [--json]   挑头像上方显示哪一两条（没挑过：Host 是 load、quota，东家是最先推进来的两条）
rapp statusline [--agy]                            Claude / agy 的状态栏中转（接入额度时自动写进它们的设置）
rapp emit <done|ask|info|clear> \"<文字>\" [--key 键] [--json] [--strict]   把一句话告诉中心服务
                                     （sink 为 true 是已进发送队列；带 --strict 时没进队列退出码是 3）
rapp res add <文件…> [--json]          把文件交给看这个终端的设备（只能在 rApp 的终端里用）
rapp res card <文件> [--json]          给长文档配一张卡片，内容从标准输入读，最好不超过 100 字；连同文档一起交出
rapp res toc <文件> [--json]           同上，配的是大纲
rapp res ls [<设备>/]<会话> [--json]    这个会话交出了什么；在终端里不写会话就是本会话
rapp res get <地址> [--json]           把这个文件取到本机，打印它在本机的路径
rapp res put <文件…> --to <设备>/<会话> [--json]   把文件送给别的设备上的会话，打印它在那台设备上的路径
rapp res link <文件> [--json]          把文件发成外链（用中心服务设置里的分享外链），打印网址
rapp view <文件或网址> [--no-start] [--json] [--from <设备>]   在这台电脑的 rApp 里打开文件（Markdown 和文字用阅读页，图片用查看器，别的交给默认程序），网址交给浏览器；rApp 窗口会到前面来。也收 rapp:// 地址：别的设备上的文件先取过来再打开。--from：那台设备的 Host 在话里写的路径（相对路径、~/ 都按那台算），只给东家本人的圆桌窗口用
（文件写绝对路径、~/ 开头的路径、相对路径或 file:// 网址；网址只认 http、https；rApp 的数据目录、.ssh 这类地方的文件、文件夹、能运行的文件不打开；只在这台电脑上用，没有 --on）
（rApp 没开会先打开它，--no-start 不打开；退出码：0 打开了，1 别的失败，2 写法不对，3 服务没在运行，4 没有这个文件，5 不支持的类型，6 外部风险卡片，7 不给打开的位置，8 rApp 窗口没开，9 窗口没回话，10 那台设备连不上）
rapp doc open|close <文件> [--json]    登记一篇文档：一直留着每一版，终端结束了手机上也能看；close 取消
rapp doc ls [--json]                   登记了哪些文档
rapp doc notes <文件> [--all] [--json]   读人写的批注：平时只列还没处理的，每条有编号
rapp doc reply <文件> <编号> --at <版本> [--by 名字] [--json]   回答一条批注，内容从标准输入读；--at 照 notes 最后一行写
rapp doc done <文件> <编号> --at <版本> [--say 一句话] [--by 名字] [--json]   标成改好了
rapp doc edit <文件> [--base 版本] [--by 名字] [--json]   改一段，标准输入给 {\"old\",\"new\"}；那一段被人改过就不写，退出码 2
rapp doc diff <文件> [--json]          这个终端上次看过以后，人改了哪几处
rapp doc log <文件> [--json]           留下的各个版本
rapp doc restore <文件> <版本号> [--by 名字] [--json]   整篇退回到那一版
rapp ctx ls [项目] [--all] [--json]    这个项目的上下文在哪：代码、issues、wiki、工单，还有项目经理和畅想家
rapp ctx here <项目> [目录] [--repo 地址] [--replace]   把这个目录记成项目的上下文仓库
rapp ctx init [--with 名字,名字]       在当前仓库写一份 CONTEXT.md 模板
rapp ctx pm <项目> [设备号|--clear] [--json]   这个项目归哪台设备的 Host 管：不写设备号是看，写了是设，--clear 去掉
rapp ctx pm free [设备号|--clear] [--json]   自由区的畅想家归哪台设备的 Host：不写设备号是看，写了是设（原来那台自动去掉），--clear 去掉
（项目经理记在中心服务上，各设备都看得到；只记设备号，名字每次现查；只有同一把钥匙下的设备能设、能当）
rapp ctx speak on|off                  让这个项目里的 Agent 写给人的话说人话：往 AGENTS.md / CLAUDE.md 写一节，或去掉
rapp gather add --scope <项目|free> --kind <词> --title <一句话> [--layer project|personal] [--key 键] [--state 词] [--text 说明] [--url 网址] [--file 路径] [--commit 提交] [--src 类别] [--at 时间] [--until 时间] [--value 数 --unit 单位] [--who host|person|program] [--session <设备>/<终端>] [--json] [--strict]   把一件事记进项目
rapp gather add --stdin [--scope <项目|free>] [--session <设备>/<终端>] [--json] [--strict]   一行一条 JSON，批量记
rapp gather link --scope <项目|free> --from <键> --to <键> [--rel depends] [--text 字] [--layer project|personal] [--json] [--strict]   记下两件事的关系
rapp gather move <id> --layer project|personal [--json]   把一条换一层，比如从个人层放进项目
rapp gather ls --scope <项目|free> [--layer project|personal] [--kind 词]… [--key 键的开头] [--last 7d] [--json|--md]   列出记下的事，新的在前
rapp gather watch --scope <项目|free> [--json]   一直运行，来一条打印一条
（--layer 不写是 personal；时间写 Unix 秒、now，或 2026-12-13T20:00:00+09:00；--last 写 30m、8h、7d、2w）
rapp canvas new <文件>                 建一张空画布，顺手在 CONTEXT.md 里登记画布目录
rapp canvas add <文件> --template <模板> --label <标题> [--class 类别]… [--kind 词]… [--file 文本图] [--json]   加一个容器（--file 写相对仓库根的路径）
rapp canvas set <文件> <容器> [--rules 要求] [--skill 技能] [--template 模板] [--json]   改容器的要求、技能或模板
rapp canvas check <文件> [--json]       查画布、它用到的模板和数据来源
rapp canvas rules <文件> [--json]       列出每个容器的要求和技能，给 Host 读
rapp canvas show <文件> [--at 时间] [-o 另存的文件]   算出现在的画面（JSON Canvas）
rapp canvas export <文件> <容器> --as mermaid-kanban|mermaid-timeline|markdown|csv   导出一个容器
（容器里 last 写 8h、30d、2w、1m；这里的 m 是月）
rapp auth give <设备> <目录> [--for 时长] [--move] [--json]   在金库那台：把通行包给一台设备，默认 7 天（30m、8h、3d）
                                     （--move：金库从别的设备换到了这台）
rapp auth take <设备> [--json]         收回；通行证本身要在金库里撤
rapp auth ls [--log] [--json]          给了谁、什么时候到期；--log 看最近 50 条记录
rapp auth run [--from 设备] -- <命令…>  带着通行包运行一条命令：它用得到金库里的钥匙，拿不到钥匙
rapp host init [--dir 目录]            把这个目录设成 Host 目录：写默认的 rapp-host.json（档案里记下名字和今天入职），存下现在的终端、待定（ASK.md）、规则文件
rapp host patrol [--dry-run] [--dir 目录] [--json]   巡检一轮：比上一轮、发汇报（去重）、写日志；退出码 10 = 要 Host 判断
rapp host status|diff|decide|rules [--dir 目录] [--json]   看上一轮和叫醒、终端的变化、待定（ASK.md）、规则文件的改动（都不写文件）
rapp host emit <键> <文字> [--level info|ask|clear] [--force] [--dir 目录]   以时间开头发一句：和上次一样且送到了就不发，没送到重发 1 次
rapp host install --harness <程序名> [--dir 目录]   把 Host 的技能写进这个目录（claude 写 .claude/skills，agy 写 .agents/skills，别的写进 AGENTS.md 一节）
rapp host rename [--yes] [--dir 目录] [--json]   把 Host 目录里的中文文件名换成英文名：不带 --yes 只列出要改什么；带 --yes 才改，先备份到 .rapp-host/
rapp host profile [--dir 目录] [--json]   看 Host 的档案：名字、入职、版本，今天、这一期和累计的出勤、工时、工作量和工资
rapp host lessons [--dir 目录] [--json]   看每条带序号的经验用到了几次、分在几个日子、最后一次哪天、够不够候选、是不是久没用到（只读）
rapp host send [--on 设备|--project 项目] [--wait 秒] [--json] [--] <一句话>   给这台（或那台、或这个项目的项目经理）的 Host 送一句话：收得下就送；有人正在 Host 的终端里打字就排队，空下来再送（最多排 30 分钟）；别的原因收不下马上说为什么
rapp host queue [--on 设备] [--json]   看给这台（或那台）Host 排着的话，和最近送出去、过期丢掉的
rapp host tally [设备] [--days N] [--json]   数这台（或那台）的 Host 给东家做完了多少件、从哪天数起，列出最近 N 天（默认 7）做完的每一件（只读；数只用来看，不管权限）
rapp host look [--json]               看夜里换装回顾的开关和每级的线
rapp host look on|off [--all]         开、关这台 Host 的夜里换装回顾；--all 是所有 Host 的（东家自己运行；两个都开才走，默认都关）
rapp host look lines <2级>,<3级>,<4级>,<5级>|off   定每级要多少件，比如 10,30,60,100（东家自己运行；没定之前谁都不升级）
rapp host face ls [--json]             列出所有 Host 的身份卡和四个记忆点（发型、记号或标志物、身高体格、主色）
rapp host face show [设备] [--json]    看一位的身份卡；不写是这台的；连不上中心服务时读本机的副本
rapp host face draft <card.json> [--avoid 名字=#RRGGBB]…   这台的 Host 起草自己的身份卡（三个候选写在 options 里）；和在座的主色色相差不到 30° 又明度差不到 0.12、发型一样就不收
rapp host face candidates <设备> <图>…  画师交候选，一个候选一张（PNG、JPEG、WebP）
rapp host face sheets <设备> <face> <turn> <full>   画师交定妆稿
rapp host face review <设备> pass|fail [--note 话]   第三位 Host 把关定妆稿
rapp host face pick <设备> <第几个> [--words 话]     东家挑一个候选（东家自己运行；Host 和它开的程序用不了，退出 5）
rapp host face seal <设备>             东家定下来（东家自己运行；退出 5 同上）
rapp host face voice <设备> <文件>     存声音样本（WAV、MP3、M4A、OGG，最多 1 MB）；定下来以后只有东家能换
rapp host face get <设备> [--to 目录]  取那位的候选、定妆稿和声音（声音候选、挑定的那一段）到本机
rapp host face voices <设备> <wav>… --text <参考句> --desc <描述> [--meta <json 文件>]   管「念字」服务的那台交 1 到 5 段声音候选（WAV、单声道、16 位、3 到 15 秒、每段不超过 1 MB）；交了新的一轮，上一轮没挑的作废
rapp host face voices <设备> <ref.wav> --text <参考句> --desc <描述> --backfill-locked [--note 话]   补录东家 12-30 在微信里定下的声音：要先有卡；只收高桥那台（537063009）交的、那七位，每位一次，2027-01-15 起关
rapp host face pick <设备> <第几段> --voice   东家挑一段声音（1 到 5；东家自己运行；退出 5 同上）
rapp host wear ls [--on 设备] [--json]  看这台（或那台）Host 的衣橱：每一身、现穿的那身
rapp host wear get [哪一身] [--on 设备] [--to 目录]   取一身到本机；不写是现穿的
rapp host wear add <角色包目录> [--wear]   放进一身（PNG 会转成 WebP，一身最多 2 MB）；--wear 放好就换上
rapp host wear use <哪一身> | back | off | rm <哪一身>   换上；换回上一身；脱下来；删掉一身
rapp host wear hold | unhold           先别换；可以换了
rapp host wear import [--from 目录]    把圆桌在这台存的衣橱搬进中心服务
                                     （--on 设备 改别的 Host 的，只有东家能用，退出 5 同上；--by owner 是东家要换的，不受一天一次的限制）
rapp host onboard show <设备> [--json]   入职要看的：这位现有的档案和参数、长相和声音到了哪一步、任务单到了哪一步
rapp host onboard start <设备> [--note 话 | --note-file 文件] [--only face|voice]   东家发起入职：生成任务单发给那位 Host；补充最多 500 字（东家自己运行；退出 5 同上）
rapp host onboard again <设备> face|voice [--words 话]   东家要长相或声音再来三个，带上你的话（东家自己运行；退出 5 同上）
rapp host onboard task [--json]       这台的 Host 读发给自己的入职任务单
rapp host cron list [--all] [--json]   Host 的定时任务：时刻、做什么、谁加的、上次和下次
rapp host cron add --name <名字> (--at <时刻> | --every 10m|1h|1d | --cron '<分 时 日 月 星期>' [--tz +09:00]) (--message '<话>' | --command '<命令>' | --command-argv '<JSON>') [--id <id>] [--active-hours-start 09:00 --active-hours-end 22:00] [--timeout-seconds N] [--delete-after-run | --keep-after-run]   加一条（命令任务要东家批准）
rapp host cron edit <id> [同上的选项]|rm <id>|enable <id>|disable <id>|run <id>   改、删、开关、马上跑一次
rapp host cron runs [<id>] [--limit N] [--json] | status   运行记录；调度开着没有、下一个是谁
                                     （档案写在 rapp-host.json 的 \"profile\" 里，名字、入职日、头像、版本都写在它里面，不要写在最外层：
                                      \"profile\": {\"name\": \"Taichi Mori\", \"since\": \"2026-12-04\", \"avatar\": \"头像.png\", \"versions\": [{\"since\": \"2026-12-07\", \"note\": \"换成 Fable 5.2\"}]}
                                      头像是 Host 目录里的 PNG 或 JPEG，不超过 512 KB；写完不用重启）
（Host 目录：--dir，没写就看环境变量 RAPP_HOST_DIR，再没有就是当前目录）
rapp chat ls [--json]                          所有在岗的 Host：座位、状态、回你的最近一句、没看过几句（有话说 = 它有等你定的事；只是回话、Host 之间说的话不算）
rapp chat log <设备> [--limit N] [--json]       一位 Host 的聊天记录，一问一答
rapp chat log --all [--pair <设备> <设备>] [--limit N] [--json]   大群：所有在岗 Host 的话按时间合在一起，加建议；--pair 只看这两位之间说的
rapp chat seen <设备>                          标成看过
rapp chat seat [ls]|set <设备>…|rm <设备>|honor <设备>|lead <设备>|first <3-8>   看座位、由近到远摆座位、撤座位、定上位、定接话的人、第一圈坐几位（后面的按入职先后）
rapp chat say [--on 设备 | --all] [--queue] [--owner] [--spoken] [--trace 编号] [--json] [--] <一句话>   说一句；它在干活时这一步做完就读到，--queue 是这一轮做完再读（工具没有这个键时 rApp 替它排着）；不写 --on 就给接话的人；--trace 把 rapp voice 给的编号记进日志（不记话）
                                               --owner：东家本人在自己的圆桌窗口里说，句尾写「（东家在 <设备名> 的圆桌说）」，不算哪个终端说的；凭本机 rApp 的东家凭据，Host、小弟和它们开的程序用不了（退出 5）
                                               --all：对大家说，在座的每一位 Host 都收到，像群聊一样；每位收到的话末尾多一行「这句是对大家说的」，和它有关、能答才回。一台连不上不挡别的；一行一位说送到没有；--json 回 all: true 和 to（每位一项，字段同单台）
                                               --spoken：开着喇叭在听。Host 收到的话末尾多一行，要它先用一两句能念出来的短句答，细节另起一段；--json 回 spoken: true（本机服务太旧时是 false，话照常送）
rapp chat unsay --on <设备> <号> [--json]        撤回排着、还没送进去的一句（号是 say --queue 给的）
rapp chat stop --on <设备> [--json]             让它停下手上这一轮（只在它干活时）
rapp tv [ls] [--json]                          圆桌的电视：现在放的是什么、谁切的，和登记的台
rapp tv show <台 | 文件 | 网址> [--title 字] [--for 秒 | --stay] [--as page|video|image] [--owner] [--json]   切过去；照片 2 分钟、视频放完（最长 30 分钟）回会议，网址一直放；
                                               放文件要在 rApp 的终端里；本机网址（http://localhost:端口/…）要先 rapp share 那个端口；--owner 是东家本人切的（退出 5：拿不到东家凭据）
rapp tv meeting [--if-seq N] [--owner] [--json]   切回会议；--if-seq：只有现在放的还是第 N 次切的才切
rapp tv add <名字> <文件 | 网址> [--as page|video|image] [--json]   登记一个台，只登记不切；同名是改它
rapp tv rm <名字> [--json]                     删掉一个台；正在放就回会议
rapp tv now [--fetch] [--json]                 给圆桌用：现在放的在这台设备上从哪儿放；--fetch 把别的设备的文件取过来（最多等 60 秒）
rapp rt theme|recruit ls [--json]              圆桌的主题、缺省新人：有哪些、在用哪个
rapp rt theme|recruit get [哪一个] [--to 目录]  取下来；不写就取在用的那个
rapp rt theme|recruit submit <目录> --name <名字> [--base <哪一个>]   交一个候选；--base：目录里没有的部件照那一个
rapp rt theme|recruit save <目录> --name <名字> [--base <哪一个>] [--use]   东家直接存；--use 存好就换上
rapp rt theme|recruit keep|use|rm <哪一个> | use --default   留下候选、换上、删掉、换回自带的（只有东家能用，退出 5）
rapp rt pull --to <目录> [--json]              给圆桌窗口用：把在用的主题、新人和每位 Host 身上那一身取到一个目录里
rapp chat note [--json] [--] <一句话>           往大群里放一条建议（只在 Host 终端里能用；不送进谁的终端）
rapp mcp                             给 Claude 应用用的 MCP 服务（stdio）：列 Host、对 Host 说一句、读它的终端、等它停下；话尾带「来自 Claude 应用」，不能往终端送命令、不能答确认框
rapp mcp install [--dry-run]         把 rapp 装进 Claude 应用的配置（只加 rapp 一项，别的不动，改前留备份）；只有你自己的终端能做
rapp mcp uninstall [--dry-run]       从 Claude 应用的配置里只拿掉 rapp 一项
rapp mcp check [--json]              六项检查：装没装、Claude 重开过没有、试跑通不通、Claude 的日志里有没有报错；只读
rapp mcp config [--all]              打印手工粘贴用的那一段（--all：macOS、Windows 各一段），不写文件
rapp voice start [--max 秒] [--json]          借 rApp 的语音识别录一句：一行一行给出听到的字，直到 stop；最长 --max 秒（默认 60，最多 300）就自己停；
                                              只能你自己的程序用（Host 和它开的程序不行），同时只录一次，只在本机
rapp voice stop [--id 编号] [--json]           说完了：结束这次录音，给出最后的字和编号（编号可以交给 rapp chat say --trace）
rapp voice cancel [--id 编号] [--json]         丢掉这一次，字不要了
                                              （退出码：0 好了，3 服务没开，5 rApp 没开始录，6 外部风险卡片，7 不是你自己的程序，10 rApp 没开，
                                               11 没授权，12 系统正在问授权，13 识别用不了，14 已经在录，15 录到一半停了，16 现在没在录）
rapp speak <设备号 | 设备名 | Host 的名字> [--out 文件] [--json] [--] <要说的话>   用这位 Host 的声纹念一句：经大模型网关（rApp 设置里填的接入点）的 tts-lite，
                                              声音（流式 WAV）边合成边写到标准输出，自己不放；--out 收完写成文件、打印路径；写 - 从标准输入读话；最多 2000 字
                                              --json：带 --out 时结果写在标准输出；不带 --out 时失败写成一行 JSON 在标准错误（标准输出上只有声音）
                                              （退出码：0 说完了，1 没做成，2 用法不对，6 外部风险卡片；20 秒没声音、整句 120 秒就放弃）
rapp speak check [--json]                     四项检查：接入点、网关通不通、有没有 tts-lite、试说一句「你好」多久出声（退出码 0 好、8 有提醒、1 有不通的）
rapp who ls [--device 设备] [--json]          当前整张目录
rapp who show <id> [--json]                    一条的全部字段和状态
rapp who log [<id>] [--since 日期] [--json]    改动历史，新的在前
rapp who put [--json] < 一条服务记录的 JSON    新加或改一条本机的服务（整条替换）
rapp who rm <id>                               删掉本机的一条服务
rapp who duty add <短名> <一句话> --approved YYYY-MM-DD
rapp who duty rm <短名>
rapp who check [--json]                        核对本机每个服务活着没有，报给目录
rapp who scan [--json]                         列出本机在监听、目录里还没记的端口
rapp trust ls [--json]               列出放开给 Host 的种类（放开只能在「全局设置 › 放行」里做）
rapp trust close <种类> [--json]      收回一个种类，以后这一类又要问人
rapp audit [--days N] [--json]       本机的审计记录：终端经 rapp 做的每一件事；不能在 rApp 的终端里运行
rapp sec scan [--since 24h] [--json] 安全巡检：中继看到的本家设备，有没有反复连不存在的编号、被锁、新设备入网、扫编号
rapp sec scan --relay-audit <文件> [--tenant <id>]   用中继管理员导出的审计来查（不经本机服务）
rapp sec on [--every 6h] [--daily 08:30] [--take]   让这台当汇总的那台，打开定时巡检；别的电脑在查时加 --take 换过来
rapp sec off                         关掉这台的定时巡检
rapp sec status [--json]             谁在汇总、上次什么时候跑的、哪一项没查全
rapp sec ls [--level 高|中|低] [--days 7] [--json]   看发现
rapp sec show <发现编号> [--json]     看一条的全部证据（IP 不打码，只在本机终端显示）
rapp sec ok <发现编号> [--days 90]    这个正常，这么多天内同样的事不再报
rapp sec quiet <发现编号>             30 天别报：照样记，只是不提醒
rapp sec mine <指纹前 8 位>           是我加的设备
rapp sec crew <终端> | --off          （Host 用）登记当班的安全巡检小弟；换人再跑一次
rapp sec note <发现编号> <说明> [--push]   （小弟用）交回说明；--push：这条「中」要马上告诉东家
rapp sec revoke <设备> [--yes] [--json]   吊销本家的一台设备（编号、名字或指纹前缀），它要重新添加才能再用；只在电脑上
rapp lock                  看状态：有没有锁、是谁的电脑、错了几次、还要等多久
rapp lock set              设密码；已有就先问旧的
rapp lock off              关掉锁（要密码）
rapp lock public on|off    这台是不是公共电脑（要密码）
rapp wipe                  清除本机 rApp 数据（要手打 wipe 确认；--yes 跳过，给脚本用）
rapp doctor [--net] [--json]         体检：本机服务、升级、数据、磁盘、中继、中心服务、终端、Host 各好不好，不好的说怎么办；--net 再问一声本机认识的每台设备
                                     （退出码 0 都好，8 有要留意的，1 有不能用的）
rapp diag [设备] [--tool 程序] [--json]         开一个终端，让你的 AI 工具找出这台电脑为什么忙、磁盘为什么满，并写出方案（macOS）
rapp diag show [设备] [--run 编号] [--json]      看最近一次（或这一次）的方案
rapp diag apply <方案号> [设备] [--run 编号] [--yes] [--json]   执行一个方案：先列出要做什么，问你一次；不能在 rApp 的终端里运行
rapp diag log [设备] [--json]                   执行记录
rapp diag prompt [--reset] [--json]              本机的提示词：在哪、写的什么；--reset 换回默认
rapp owner                           看这台 Mac 的机主（macOS）
sudo rapp owner <名字>               把机主换成这个用户（macOS）
sudo rapp screen install|uninstall   装上/去掉跟着屏幕要的系统组件（macOS）
rapp screen status                   看这些组件的状态（macOS）";

#[derive(Debug, PartialEq)]
pub enum Cmd {
    /// No ports (and then no options either): show the table.
    Share { ports: Vec<u16>, allow: Vec<String>, raw: bool, note: Option<String>, proto: Option<String> },
    Unshare { port: u16 },
    /// `rapp hosts [--fresh]`: `fresh` asks every device now, not what was asked within the minute.
    Hosts { fresh: bool },
    /// `rapp connect`: this device's connect string.
    Connect,
    /// `rapp password set [--stdin]` (headless design §4): the service's password, as the app sets it.
    PasswordSet { stdin: bool },
    /// `rapp relay [set <addr> <key>|off]` (headless design §4): None shows it; Some(None) turns it off.
    Relay { set: Option<Option<(String, String)>> },
    /// `rapp update proxy <url>|off` (headless design §5): the proxy scheduled checks go through.
    #[cfg(feature = "full")]
    UpdateProxy { proxy: Option<String> },
    Pipe { to: String, port: u16 },
    /// `rapp term ls|open|send|read|wait|end|park|resume|hist|show` ([`crate::term`]).
    Term { what: crate::term::What, json: bool },
    /// `rapp app ls|send|wait|read` ([`crate::app`]).
    App { what: crate::app::What, json: bool },
    /// `rapp term restore`: no picks = all; `list` stands alone. With `forget` the picks are keys, whose records are deleted; with
    /// none nothing is, and the terminals are only not offered any more.
    TermRestore { list: bool, forget: bool, picks: Vec<String> },
    #[cfg(feature = "full")]
    Update { what: Upd, yes: bool, timeout: Option<u64>, proxy: Option<String>, json: bool },
    /// `rapp center [on|off]` (`rapp state` is the old name): None shows, Some turns the center
    /// service on or off.
    Center { on: Option<bool> },
    /// `rapp center prefs`: what the center service in use keeps, by name, time and size.
    CenterPrefs,
    /// `rapp center backup …` and `rapp center restore <dir>` (reliability step 1 spec §9.4).
    CenterBackup(crate::backup::What),
    Load { devices: Vec<String>, top: bool, json: bool },
    LoadPick { json: bool },
    /// `rapp components …` (components spec §8.4).
    Components { what: crate::components::What, device: Option<String>, json: bool },
    /// `rapp tokens …` (AI usage spec §14).
    Tokens { what: crate::tokens::What, json: bool },
    /// `rapp metric …` (roundtable spec §10, §11).
    Metric { what: crate::metric::What, json: bool },
    /// `rapp statusline [--agy]`: the status-bar relay.
    Statusline { agy: bool },
    /// `rapp emit <level> <text> [--key k] [--json] [--strict]`: the program tells the center service.
    Emit { level: String, text: String, key: Option<String>, json: bool, strict: bool },
    /// `rapp res …` (session-resources spec §4.2).
    Res { what: crate::res::What, json: bool },
    /// `rapp doc …` (live documents step 2 spec §10).
    #[cfg(feature = "full")]
    Doc { what: crate::doc::What, json: bool },
    /// `rapp ctx init|here|ls`: a project's context entries.
    #[cfg(feature = "full")]
    Ctx { what: crate::ctx::What, json: bool },
    /// `rapp gather add|link|move|ls|watch` (project-canvas spec §6.3).
    #[cfg(feature = "full")]
    Gather { what: crate::gather::What, json: bool },
    /// `rapp canvas new|add|set|check|rules|show|export` (project-canvas spec §11).
    #[cfg(feature = "full")]
    Canvas { what: crate::canvas::What, json: bool },
    /// `rapp who ls|show|log|put|rm|duty|check|scan` (who-directory spec §7).
    #[cfg(feature = "full")]
    Who { what: crate::who::What, json: bool },
    /// `rapp doctor [--net] [--json]` (reliability step 1 §7).
    Doctor { net: bool, json: bool },
    /// `rapp view <target> [--no-start] [--json]` (rapp-view spec): rApp's window on this computer shows it.
    #[cfg(feature = "full")]
    View(crate::view::Ask),
    /// `rapp auth give|take|ls|run`: passes to the key vault.
    Auth { what: crate::auth::What, json: bool },
    /// `rapp owner [name]` (macOS system mode): None shows the owner, Some changes it.
    Owner { name: Option<String> },
    /// `rapp screen install|uninstall|status` (macOS): the parts the desktop needs to follow the screen.
    Screen { what: crate::screen::What },
    /// `rapp lock [set|off|public on|off]` (app-lock spec §3): the app lock of this device.
    #[cfg(feature = "full")]
    Lock { what: crate::lock::What, json: bool },
    /// `rapp wipe [--yes] [--json]`: forget everything this device keeps, as a new device.
    #[cfg(feature = "full")]
    Wipe { yes: bool, json: bool },
    /// `rapp chat ls|log|seen|seat|say|stop|note` (round-table spec 2026-12-22 §11).
    #[cfg(feature = "full")]
    Chat { what: crate::chat::What, json: bool },
    /// `rapp tv …` (rapp-tv spec 2026-12-30).
    #[cfg(feature = "full")]
    Tv { what: crate::tv::What, json: bool },
    /// `rapp rt theme|recruit|pull` (round-table data spec 2026-12-31).
    #[cfg(feature = "full")]
    Rt { what: crate::rt::Cmd, json: bool },
    /// `rapp voice start|stop|cancel` (rapp-voice spec 2026-12-29).
    #[cfg(feature = "full")]
    Voice { what: crate::voice::What, json: bool },
    /// `rapp speak <谁> -- <话>` and `rapp speak check` (rapp-speak spec 2026-12-30).
    #[cfg(feature = "full")]
    Speak(crate::speak::What),
    /// `rapp host …` (host-cli spec §6).
    #[cfg(feature = "full")]
    Host { what: crate::host::What, opts: crate::host::Opts },
    /// `rapp trust ls|close` (exec-permission spec §4.3).
    Trust { what: crate::trust::What, json: bool },
    /// `rapp mcp [install|uninstall|check|config]` (rapp-mcp spec 2026-12-29, install/check spec 2026-12-30 §5.1).
    #[cfg(feature = "full")]
    Mcp(crate::mcp::What),
    /// `rapp audit [--days N] [--json]` (§4.9).
    Audit { days: u32, json: bool },
    /// `rapp sec scan|on|off|status|ls|show|ok|quiet|mine …` (security check spec 2026-12-28 §5.2).
    Sec(crate::sec::Sec),
    /// `rapp diag …` (resource-diag spec §10).
    #[cfg(feature = "full")]
    Diag { what: crate::diag::What, device: Option<String>, json: bool },
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Upd {
    Install,
    Check,
    Status,
    Rollback,
}

/// The one line for a `--proto` that is missing or not a protocol the service knows: the
/// service would otherwise answer with an error in English, or guess.
const PROTO_ERROR: &str = "--proto 只能是 http、https、tcp、ssh、kvm";

fn port(s: &str) -> Result<u16, String> {
    s.parse::<u16>().ok().filter(|&p| p != 0).ok_or_else(|| format!("端口要在 1 到 65535 之间：{s}"))
}

/// Err carries the line to print (in Chinese) before the usage.
/// The three lines `rapp --help` starts with when this device has a Host (reliability step 1 §10.3), from `host_health`;
/// none without one.
pub fn help_head(r: &serde_json::Value) -> Option<String> {
    let h = r["host"].as_object().filter(|_| r["ok"] == true && r["on"] == true)?;
    let plain = crate::say::plain;
    let name = plain(h.get("name").and_then(|n| n.as_str()).filter(|n| !n.is_empty())?);
    let device = match (r["device"].as_str().map(plain).filter(|d| !d.is_empty()), r["id"].as_str()) {
        (Some(d), Some(id)) => format!("{d} ({id})"),
        (Some(d), None) => d,
        (None, Some(id)) => id.to_string(),
        (None, None) => "本机".into(),
    };
    Some(format!(
        "这台设备：{device}，Host「{name}」在岗\n找它帮忙：rapp host send '<一句话>'　找别的设备的 Host：rapp host send --on <设备> '<一句话>'\n谁能做什么：rapp who ls"
    ))
}

/// `rapp doctor [--net] [--json]`, in any order, each once.
fn doctor(rest: &[String]) -> Result<Cmd, String> {
    let (mut net, mut json) = (false, false);
    for a in rest {
        match a.as_str() {
            "--net" if !net => net = true,
            "--json" if !json => json = true,
            "--net" | "--json" => return Err(format!("写了两次：{a}")),
            f if f.starts_with('-') => return Err(format!("不认识的选项：{f}")),
            extra => return Err(format!("多写了：{extra}")),
        }
    }
    Ok(Cmd::Doctor { net, json })
}

pub fn parse(args: &[String]) -> Result<Cmd, String> {
    let Some((name, rest)) = args.split_first() else { return Err("要写命令".into()) };
    match name.as_str() {
        "share" => share(rest),
        "unshare" => match rest {
            [] => Err("要写端口".into()),
            [p] => Ok(Cmd::Unshare { port: port(p)? }),
            [_, extra, ..] => Err(format!("多写了：{extra}")),
        },
        "hosts" => match rest {
            [] => Ok(Cmd::Hosts { fresh: false }),
            [f] if f == "--fresh" => Ok(Cmd::Hosts { fresh: true }),
            [f, ..] if f.starts_with("--") && f != "--fresh" => Err(format!("不认识的选项：{f}")),
            [_, extra, ..] | [extra] => Err(format!("多写了：{extra}")),
        },
        "connect" => match rest {
            [] => Ok(Cmd::Connect),
            [extra, ..] => Err(format!("多写了：{extra}")),
        },
        "password" => match rest {
            [] => Err("要写 set".into()),
            [w, rest @ ..] if w == "set" => match rest {
                [] => Ok(Cmd::PasswordSet { stdin: false }),
                [f] if f == "--stdin" => Ok(Cmd::PasswordSet { stdin: true }),
                [f, ..] if f.starts_with("--") => Err(format!("不认识的选项：{f}")),
                [extra, ..] => Err(format!("多写了：{extra}（密码不写在命令行里，运行后再输）")),
            },
            [w, ..] => Err(format!("不认识的命令：password {w}")),
        },
        "relay" => match rest {
            [] => Ok(Cmd::Relay { set: None }),
            [w] if w == "off" => Ok(Cmd::Relay { set: Some(None) }),
            [w, rest @ ..] if w == "off" => Err(format!("多写了：{}", rest[0])),
            [w, addr, key] if w == "set" => relay_set(addr, key),
            [w, ..] if w == "set" => Err("要写中继的地址和 key：rapp relay set <地址:端口> <key>".into()),
            [w, ..] => Err(format!("不认识的命令：relay {w}")),
        },
        "pipe" => match rest {
            [] | [_] => Err("要写名字和端口".into()),
            [to, p] => Ok(Cmd::Pipe { to: to.clone(), port: port(p)? }),
            [_, _, extra, ..] => Err(format!("多写了：{extra}")),
        },
        "term" => match rest.split_first() {
            None => Err("要写 ls、open、send、read、wait、end、park、resume、hist、show 或 restore".into()),
            Some((c, rest)) if c == "restore" => term_restore(rest),
            Some((c, rest)) if crate::term::VERBS.contains(&c.as_str()) => crate::term::parse(c, rest).map(|(what, json)| Cmd::Term { what, json }),
            Some((c, _)) => Err(format!("不认识的命令：term {c}")),
        },
        "app" => match rest.split_first() {
            None => Err("要写 ls、send、wait、read、clear 或 key".into()),
            Some((c, rest)) if crate::app::VERBS.contains(&c.as_str()) => crate::app::parse(c, rest).map(|(what, json)| Cmd::App { what, json }),
            Some((c, _)) => Err(format!("不认识的命令：app {c}")),
        },
        #[cfg(feature = "full")]
        "update" => update(rest),
        name @ ("center" | "state") => match rest {
            [] => Ok(Cmd::Center { on: None }),
            [w, rest @ ..] if w == "prefs" => match rest {
                [] => Ok(Cmd::CenterPrefs),
                [extra, ..] => Err(format!("多写了：{extra}")),
            },
            [w, rest @ ..] if w == "backup" => crate::backup::parse(rest).map(Cmd::CenterBackup),
            [w, rest @ ..] if w == "restore" => crate::backup::parse_restore(rest).map(Cmd::CenterBackup),
            [w, rest @ ..] if w == "on" || w == "off" => match rest {
                [] => Ok(Cmd::Center { on: Some(w == "on") }),
                [extra, ..] => Err(format!("多写了：{extra}")),
            },
            [w, ..] => Err(format!("不认识的命令：{name} {w}")),
        },
        "load" => load(rest),
        "components" => crate::components::parse(rest).map(|(what, device, json)| Cmd::Components { what, device, json }),
        "tokens" => crate::tokens::parse(rest).map(|(what, json)| Cmd::Tokens { what, json }),
        "metric" => match rest.split_first() {
            None => Err("要写 put、ls、rm 或 pick".into()),
            Some((c, rest)) if crate::metric::VERBS.contains(&c.as_str()) => crate::metric::parse(c, rest).map(|(what, json)| Cmd::Metric { what, json }),
            Some((c, _)) => Err(format!("不认识的命令：metric {c}")),
        },
        "statusline" => match rest {
            [] => Ok(Cmd::Statusline { agy: false }),
            [a] if a == "--agy" => Ok(Cmd::Statusline { agy: true }),
            [a, ..] => Err(format!("不认识的选项：{a}")),
        },
        "auth" => crate::auth::parse(rest).map(|(what, json)| Cmd::Auth { what, json }),
        #[cfg(feature = "full")]
        "ctx" => crate::ctx::parse(rest).map(|(what, json)| Cmd::Ctx { what, json }),
        #[cfg(feature = "full")]
        "gather" => crate::gather::parse(rest).map(|(what, json)| Cmd::Gather { what, json }),
        #[cfg(feature = "full")]
        "canvas" => crate::canvas::parse(rest).map(|(what, json)| Cmd::Canvas { what, json }),
        #[cfg(feature = "full")]
        "who" => crate::who::parse(rest).map(|(what, json)| Cmd::Who { what, json }),
        #[cfg(feature = "full")]
        "chat" => crate::chat::parse(rest).map(|(what, json)| Cmd::Chat { what, json }),
        #[cfg(feature = "full")]
        "mcp" => crate::mcp::parse(rest).map(Cmd::Mcp),
        #[cfg(feature = "full")]
        "voice" => crate::voice::parse(rest).map(|(what, json)| Cmd::Voice { what, json }),
        #[cfg(feature = "full")]
        "speak" => crate::speak::parse(rest).map(Cmd::Speak),
        #[cfg(feature = "full")]
        "tv" => crate::tv::parse(rest).map(|(what, json)| Cmd::Tv { what, json }),
        #[cfg(feature = "full")]
        "rt" => crate::rt::parse(rest).map(|(what, json)| Cmd::Rt { what, json }),
        "emit" => emit(rest),
        #[cfg(feature = "full")]
        "doc" => crate::doc::parse(rest).map(|(what, json)| Cmd::Doc { what, json }),
        "res" => crate::res::parse(rest).map(|(what, json)| Cmd::Res { what, json }),
        "trust" => crate::trust::parse(rest).map(|(what, json)| Cmd::Trust { what, json }),
        #[cfg(feature = "full")]
        "host" => crate::host::parse(rest).map(|(what, opts)| Cmd::Host { what, opts }),
        #[cfg(feature = "full")]
        "lock" => crate::lock::parse(rest).map(|(what, json)| Cmd::Lock { what, json }),
        #[cfg(feature = "full")]
        "wipe" => wipe(rest),
        "audit" => crate::audit::parse(rest).map(|(days, json)| Cmd::Audit { days, json }),
        "sec" => crate::sec::parse(rest).map(Cmd::Sec),
        "doctor" => doctor(rest),
        #[cfg(feature = "full")]
        "view" => crate::view::parse(rest).map(Cmd::View),
        #[cfg(feature = "full")]
        "diag" => crate::diag::parse(rest).map(|(what, device, json)| Cmd::Diag { what, device, json }),
        "owner" => match rest {
            [] => Ok(Cmd::Owner { name: None }),
            [n] if n.starts_with('-') => Err(format!("不认识的选项：{n}")),
            [n] => Ok(Cmd::Owner { name: Some(n.clone()) }),
            [_, extra, ..] => Err(format!("多写了：{extra}")),
        },
        "screen" => crate::screen::parse(rest).map(|what| Cmd::Screen { what }),
        other => Err(format!("不认识的命令：{other}")),
    }
}

#[cfg(feature = "full")]
fn wipe(args: &[String]) -> Result<Cmd, String> {
    let (mut yes, mut json) = (false, false);
    for a in args {
        match a.as_str() {
            "--yes" => yes = true,
            "--json" => json = true,
            flag if flag.starts_with('-') => return Err(format!("不认识的选项：{flag}")),
            extra => return Err(format!("多写了：{extra}")),
        }
    }
    Ok(Cmd::Wipe { yes, json })
}

fn emit(args: &[String]) -> Result<Cmd, String> {
    let (mut json, mut strict, mut key, mut words) = (false, false, None, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--strict" => strict = true,
            "--key" => key = Some(it.next().ok_or("--key 后面要写键")?.clone()),
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            _ => words.push(a.clone()),
        }
    }
    let mut w = words.into_iter();
    let level = w.next().ok_or("要写级别和文字")?;
    let text = w.next().ok_or("要写文字")?;
    if let Some(extra) = w.next() {
        return Err(format!("多写了：{extra}"));
    }
    Ok(Cmd::Emit { level, text, key, json, strict })
}

fn load(args: &[String]) -> Result<Cmd, String> {
    let pick = args.first().map(String::as_str) == Some("pick");
    let (mut devices, mut top, mut json) = (Vec::new(), false, false);
    for a in &args[usize::from(pick)..] {
        match a.as_str() {
            "--json" => json = true,
            "--top" if !pick => top = true,
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            word if !pick => devices.push(word.to_string()),
            extra => return Err(format!("多写了：{extra}")),
        }
    }
    Ok(if pick { Cmd::LoadPick { json } } else { Cmd::Load { devices, top, json } })
}

fn term_restore(args: &[String]) -> Result<Cmd, String> {
    let (mut list, mut forget, mut picks) = (false, false, Vec::new());
    for a in args {
        match a.as_str() {
            "--list" => list = true,
            "--forget" => forget = true,
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            p => picks.push(p.to_string()),
        }
    }
    if list && forget {
        return Err("--list 和 --forget 不能一起写".into());
    }
    // `--list` takes no picks: the extra word is said, not dropped.
    if list && !picks.is_empty() {
        return Err(format!("多写了：{}", picks[0]));
    }
    // A name or a number of the list could be another terminal's by now, and what is deleted is gone.
    if let Some(p) = picks.iter().find(|p| forget && !is_key(p)) {
        return Err(format!("--forget 后面只能写编号（rapp term hist 的第 1 列）：{p}"));
    }
    Ok(Cmd::TermRestore { list, forget, picks })
}

/// Whether `s` is a terminal's key as a person writes it: `key::named` of rapp-term.
fn is_key(s: &str) -> bool {
    let b = s.strip_prefix("term:pty:").unwrap_or(s).as_bytes();
    match b.len() {
        13 => b[..10].iter().all(u8::is_ascii_digit) && matches!(b[10], b'T' | b't' | b'G' | b'g') && b[11..].iter().all(u8::is_ascii_alphanumeric),
        16 => b.iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')),
        _ => false,
    }
}

const TIMEOUT_ERROR: &str = "--timeout 后面要写秒数";
const PROXY_ERROR: &str = "--proxy 后面要写代理地址（支持 http://、https://、socks5://、socks5h://）";

/// `host:port` with a port 1-65535; the key is checked by the service.
fn relay_set(addr: &str, key: &str) -> Result<Cmd, String> {
    let port_ok = addr.rsplit_once(':').is_some_and(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok_and(|p| p != 0));
    if !port_ok {
        return Err(format!("中继地址要写成 地址:端口：{addr}"));
    }
    if key.starts_with('-') {
        return Err(format!("不认识的选项：{key}"));
    }
    Ok(Cmd::Relay { set: Some(Some((addr.to_string(), key.to_string()))) })
}

#[cfg(feature = "full")]
fn update(args: &[String]) -> Result<Cmd, String> {
    if args.first().is_some_and(|w| w == "proxy") {
        return match &args[1..] {
            [] => Err("要写代理地址，或者 off".into()),
            [p] if p == "off" => Ok(Cmd::UpdateProxy { proxy: None }),
            [p] => Ok(Cmd::UpdateProxy { proxy: Some(rapp_update::validate_proxy(p).map_err(|_| PROXY_ERROR.to_string())?) }),
            [_, extra, ..] => Err(format!("多写了：{extra}")),
        };
    }
    let (mut what, mut yes, mut timeout, mut proxy, mut json) = (None, false, None, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(raw) = a.strip_prefix("--proxy=") {
            proxy = Some(rapp_update::validate_proxy(raw).map_err(|_| PROXY_ERROR.to_string())?);
            continue;
        }
        match a.as_str() {
            "--yes" => yes = true,
            "--json" => json = true,
            "--timeout" => {
                let n = it.next().and_then(|v| v.parse::<u64>().ok()).filter(|&n| n >= 1).ok_or(TIMEOUT_ERROR)?;
                timeout = Some(n);
            }
            "--proxy" => {
                let raw = it.next().ok_or(PROXY_ERROR)?;
                proxy = Some(rapp_update::validate_proxy(raw).map_err(|_| PROXY_ERROR.to_string())?);
            }
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            word if what.is_none() => {
                what = Some(match word {
                    "check" => Upd::Check,
                    "status" => Upd::Status,
                    "rollback" => Upd::Rollback,
                    _ => return Err(format!("不认识的命令：update {word}")),
                })
            }
            extra => return Err(format!("多写了：{extra}")),
        }
    }
    let what = what.unwrap_or(Upd::Install);
    if yes && what != Upd::Install {
        return Err("只有 rapp update 能用 --yes".into());
    }
    if timeout.is_some() && what == Upd::Status {
        return Err("rapp update status 不用 --timeout".into());
    }
    if proxy.is_some() && !matches!(what, Upd::Install | Upd::Check) {
        return Err("只有 rapp update 和 rapp update check 能用 --proxy".into());
    }
    Ok(Cmd::Update { what, yes, timeout, proxy, json })
}

fn share(args: &[String]) -> Result<Cmd, String> {
    let (mut ports, mut allow, mut raw, mut note, mut proto) = (Vec::new(), Vec::new(), false, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--allow" => {
                let v = it.next().ok_or("--allow 后面要写设备")?;
                let names: Vec<String> = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
                // An empty list would be dropped and widen the share to every device.
                if names.is_empty() {
                    return Err("--allow 后面要写设备".into());
                }
                allow.extend(names);
            }
            "--note" => note = Some(it.next().ok_or("--note 后面要写备注")?.clone()),
            "--proto" => {
                let v = it.next().ok_or(PROTO_ERROR)?;
                if !["http", "https", "tcp", "ssh", "kvm"].contains(&v.as_str()) {
                    return Err(PROTO_ERROR.into());
                }
                proto = Some(v.clone());
            }
            "--raw" => raw = true,
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            p => {
                let p = port(p)?;
                if !ports.contains(&p) {
                    ports.push(p);
                }
            }
        }
    }
    // An option says how to share a port; with none it would be dropped and the table shown.
    if ports.is_empty() && (!allow.is_empty() || raw || note.is_some() || proto.is_some()) {
        return Err("要写端口".into());
    }
    Ok(Cmd::Share { ports, allow, raw, note, proto })
}

#[cfg(all(test, feature = "full"))]
mod tests {
    use super::*;

    /// Host 12-20: the help says where a share begins.
    #[test]
    fn tokens_budget_says_the_share_runs_from_noon() {
        let line = USAGE.lines().find(|l| l.starts_with("rapp tokens budget")).unwrap();
        assert!(line.contains("一份从中午 12 点算起"), "{line}");
    }

    fn p(s: &str) -> Result<Cmd, String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn lock_and_wipe_commands() {
        use crate::lock::What;
        assert_eq!(p("lock"), Ok(Cmd::Lock { what: What::Status, json: false }));
        assert_eq!(p("lock --json"), Ok(Cmd::Lock { what: What::Status, json: true }));
        assert_eq!(p("lock set"), Ok(Cmd::Lock { what: What::Set, json: false }));
        assert_eq!(p("lock off"), Ok(Cmd::Lock { what: What::Off, json: false }));
        assert_eq!(p("lock public on"), Ok(Cmd::Lock { what: What::Public(true), json: false }));
        assert_eq!(p("lock public off --json"), Ok(Cmd::Lock { what: What::Public(false), json: true }));
        assert!(p("lock public maybe").is_err());
        assert!(p("lock public").is_err());
        assert!(p("lock set 1234").is_err());
        assert!(p("lock --pin 1234").is_err());
        assert_eq!(p("wipe"), Ok(Cmd::Wipe { yes: false, json: false }));
        assert_eq!(p("wipe --yes --json"), Ok(Cmd::Wipe { yes: true, json: true }));
        assert!(p("wipe now").is_err());
    }

    #[test]
    fn auth_commands() {
        assert_eq!(p("auth ls"), Ok(Cmd::Auth { what: crate::auth::What::Ls { log: false }, json: false }));
    }

    #[test]
    fn gather_commands() {
        let watch = crate::gather::What::Watch { scope: "rapp".into() };
        assert_eq!(p("gather watch --scope rapp --json"), Ok(Cmd::Gather { what: watch, json: true }));
        assert_eq!(p("gather"), Err("要写 add、link、move、ls 或 watch".into()));
        assert_eq!(p("gather push"), Err("不认识的命令：gather push".into()));
    }

    #[test]
    fn canvas_commands() {
        let new = crate::canvas::What::New { file: "canvas/a.canvas".into() };
        assert_eq!(p("canvas new canvas/a.canvas --json"), Ok(Cmd::Canvas { what: new, json: true }));
        assert_eq!(p("canvas"), Err("要写 new、add、set、check、rules、show 或 export".into()));
        for v in ["new", "add", "set", "check", "rules", "show", "export"] {
            assert!(USAGE.contains(&format!("\nrapp canvas {v} ")), "{v}");
        }
        assert!(USAGE.contains("这里的 m 是月"));
    }

    #[test]
    fn who_commands() {
        assert_eq!(p("who ls --json"), Ok(Cmd::Who { what: crate::who::What::Ls { device: None }, json: true }));
        assert_eq!(p("who"), Err("要写 ls、show、log、put、rm、duty、check 或 scan".into()));
        assert_eq!(p("who push"), Err("不认识的命令：who push".into()));
        for v in ["ls", "show", "log", "put", "rm", "duty add", "duty rm", "check", "scan"] {
            assert!(USAGE.contains(&format!("\nrapp who {v} ")), "{v}");
        }
    }

    #[test]
    fn ctx_commands() {
        assert_eq!(p("ctx ls"), Ok(Cmd::Ctx { what: crate::ctx::What::Ls { project: None, all: false }, json: false }));
    }

    #[test]
    fn owner_commands() {
        assert_eq!(p("owner"), Ok(Cmd::Owner { name: None }));
        assert_eq!(p("owner bob"), Ok(Cmd::Owner { name: Some("bob".into()) }));
        assert_eq!(p("owner bob x"), Err("多写了：x".into()));
        assert_eq!(p("owner --json"), Err("不认识的选项：--json".into()));
        assert!(USAGE.contains("sudo rapp owner <名字>"));
    }

    /// Headless design §4: the first setup from a shell.
    #[test]
    fn password_relay_and_update_proxy() {
        assert_eq!(p("password set"), Ok(Cmd::PasswordSet { stdin: false }));
        assert_eq!(p("password set --stdin"), Ok(Cmd::PasswordSet { stdin: true }));
        assert_eq!(p("password set hunter2"), Err("多写了：hunter2（密码不写在命令行里，运行后再输）".into()));
        assert_eq!(p("password set --json"), Err("不认识的选项：--json".into()));
        assert_eq!(p("password"), Err("要写 set".into()));
        assert_eq!(p("password show"), Err("不认识的命令：password show".into()));
        assert_eq!(p("relay"), Ok(Cmd::Relay { set: None }));
        assert_eq!(p("relay off"), Ok(Cmd::Relay { set: Some(None) }));
        assert_eq!(
            p("relay set 123.207.243.30:22028 rappKEY"),
            Ok(Cmd::Relay { set: Some(Some(("123.207.243.30:22028".into(), "rappKEY".into()))) })
        );
        assert_eq!(p("relay set r.example:22028"), Err("要写中继的地址和 key：rapp relay set <地址:端口> <key>".into()));
        assert_eq!(p("relay set r.example k"), Err("中继地址要写成 地址:端口：r.example".into()));
        assert_eq!(p("relay set r.example:0 k"), Err("中继地址要写成 地址:端口：r.example:0".into()));
        assert_eq!(p("relay set :22028 k"), Err("中继地址要写成 地址:端口：:22028".into()));
        assert_eq!(p("relay off x"), Err("多写了：x".into()));
        assert_eq!(p("relay on"), Err("不认识的命令：relay on".into()));
        assert_eq!(p("update proxy off"), Ok(Cmd::UpdateProxy { proxy: None }));
        assert_eq!(
            p("update proxy socks5h://127.0.0.1:1080"),
            Ok(Cmd::UpdateProxy { proxy: Some("socks5h://127.0.0.1:1080".into()) })
        );
        assert_eq!(p("update proxy 127.0.0.1:1080").unwrap_err(), PROXY_ERROR);
        assert_eq!(p("update proxy"), Err("要写代理地址，或者 off".into()));
        assert_eq!(p("update proxy off x"), Err("多写了：x".into()));
        for line in ["rapp password set", "rapp relay set", "rapp relay off", "rapp update proxy"] {
            assert!(USAGE.contains(line), "{line}");
        }
    }

    #[test]
    fn connect_takes_nothing() {
        assert_eq!(p("connect"), Ok(Cmd::Connect));
        assert_eq!(p("doctor"), Ok(Cmd::Doctor { net: false, json: false }));
        // Item 40: the three lines with a Host, none without.
        let on = serde_json::json!({"ok": true, "on": true, "id": "250068177", "device": "森的 MacBook", "host": {"name": "森·太一"}});
        let head = help_head(&on).unwrap();
        assert_eq!(head.lines().count(), 3);
        assert!(head.starts_with("这台设备：森的 MacBook (250068177)，Host「森·太一」在岗\n找它帮忙：rapp host send '<一句话>'"), "{head}");
        assert!(head.ends_with("谁能做什么：rapp who ls"));
        for none in [
            serde_json::json!({"ok": true, "on": false, "host": null}),
            serde_json::json!({"ok": true, "on": true, "host": null}),
            serde_json::json!({"ok": false, "error": "unknown cmd"}),
        ] {
            assert_eq!(help_head(&none), None, "{none}");
        }
        assert_eq!(p("doctor --json --net"), Ok(Cmd::Doctor { net: true, json: true }));
        for bad in ["doctor x", "doctor --all", "doctor --net --net"] {
            assert!(p(bad).is_err(), "{bad}");
        }
        assert_eq!(p("connect x"), Err("多写了：x".into()));
        assert!(USAGE.contains("rapp connect "));
    }

    #[test]
    fn center_commands() {
        assert_eq!(p("center"), Ok(Cmd::Center { on: None }));
        assert_eq!(p("center on"), Ok(Cmd::Center { on: Some(true) }));
        assert_eq!(p("state off"), Ok(Cmd::Center { on: Some(false) })); // the old name
        assert_eq!(p("center x"), Err("不认识的命令：center x".into()));
        assert_eq!(p("state x"), Err("不认识的命令：state x".into()));
        assert_eq!(p("state up"), Err("不认识的命令：state up".into()));
        assert_eq!(p("state on x"), Err("多写了：x".into()));
    }

    #[test]
    fn center_prefs() {
        assert_eq!(p("center prefs"), Ok(Cmd::CenterPrefs));
        assert_eq!(p("state prefs"), Ok(Cmd::CenterPrefs));
        assert_eq!(p("center prefs x"), Err("多写了：x".into()));
        assert_eq!(p("center prefs --json"), Err("多写了：--json".into()));
        assert!(USAGE.contains("rapp center prefs"));
        use crate::backup::What;
        assert_eq!(p("center backup"), Ok(Cmd::CenterBackup(What::Show)));
        assert_eq!(p("center backup full on"), Ok(Cmd::CenterBackup(What::Full(true))));
        assert_eq!(p("center restore /x --yes"), Ok(Cmd::CenterBackup(What::Restore { dir: "/x".into(), yes: true })));
        assert_eq!(p("center backup x"), Err("不认识的命令：center backup x".into()));
        for l in ["rapp center backup ", "rapp center backup full on|off", "rapp center restore <目录>"] {
            assert!(USAGE.contains(l), "{l}");
        }
    }

    #[test]
    fn emit_parses() {
        let a = |v: &[&str]| parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            a(&["emit", "ask", "要你看一下", "--key", "k1", "--json"]),
            Ok(Cmd::Emit { level: "ask".into(), text: "要你看一下".into(), key: Some("k1".into()), json: true, strict: false })
        );
        assert_eq!(a(&["emit", "info", "x"]), Ok(Cmd::Emit { level: "info".into(), text: "x".into(), key: None, json: false, strict: false }));
        assert_eq!(
            a(&["emit", "info", "x", "--strict"]),
            Ok(Cmd::Emit { level: "info".into(), text: "x".into(), key: None, json: false, strict: true })
        );
        assert!(USAGE.contains("[--strict]"));
        assert!(a(&["emit", "ask"]).is_err());
        assert!(a(&["emit"]).is_err());
        assert!(a(&["emit", "ask", "x", "y"]).is_err());
        assert!(a(&["emit", "ask", "x", "--key"]).is_err());
    }

    #[test]
    fn res_commands() {
        assert_eq!(p("res ls --json"), Ok(Cmd::Res { what: crate::res::What::Ls { at: None }, json: true }));
        assert!(["add", "card", "toc", "ls", "get", "put"].iter().all(|v| USAGE.contains(&format!("\nrapp res {v} "))));
    }

    #[test]
    fn load_commands() {
        assert_eq!(p("load"), Ok(Cmd::Load { devices: vec![], top: false, json: false }));
        assert_eq!(
            p("load mini gpu1 --top --json"),
            Ok(Cmd::Load { devices: vec!["mini".into(), "gpu1".into()], top: true, json: true })
        );
        assert_eq!(p("load pick --json"), Ok(Cmd::LoadPick { json: true }));
        assert_eq!(p("load pick"), Ok(Cmd::LoadPick { json: false }));
        assert_eq!(p("load pick mini"), Err("多写了：mini".into()));
        assert_eq!(p("load --bad"), Err("不认识的选项：--bad".into()));
        assert_eq!(p("load pick --top"), Err("不认识的选项：--top".into()));
    }

    #[test]
    fn commands() {
        assert_eq!(p("share"), Ok(Cmd::Share { ports: vec![], allow: vec![], raw: false, note: None, proto: None }));
        assert_eq!(p("share 8000 22"), Ok(Cmd::Share { ports: vec![8000, 22], allow: vec![], raw: false, note: None, proto: None }));
        assert_eq!(
            p("share 8000 --allow mini,abababab --raw --note 模型"),
            Ok(Cmd::Share { ports: vec![8000], allow: vec!["mini".into(), "abababab".into()], raw: true, note: Some("模型".into()), proto: None })
        );
        assert_eq!(
            p("share 8007 --proto tcp"),
            Ok(Cmd::Share { ports: vec![8007], allow: vec![], raw: false, note: None, proto: Some("tcp".into()) })
        );
        assert_eq!(p("unshare 8000"), Ok(Cmd::Unshare { port: 8000 }));
        assert_eq!(p("hosts"), Ok(Cmd::Hosts { fresh: false }));
        assert_eq!(p("hosts --fresh"), Ok(Cmd::Hosts { fresh: true }));
        assert_eq!(p("hosts --json"), Err("不认识的选项：--json".into()));
        assert_eq!(p("hosts --fresh x"), Err("多写了：x".into()));
        assert_eq!(p("pipe 123456789.rapp 22"), Ok(Cmd::Pipe { to: "123456789.rapp".into(), port: 22 }));
    }

    #[test]
    fn host_profile_usage_shows_how_to_write_one() {
        assert!(USAGE.contains("\nrapp host profile "));
        assert!(USAGE.contains(r#""profile": {"name": "Taichi Mori", "since": "2026-12-04", "avatar": "头像.png", "versions": [{"since": "2026-12-07", "note": "换成 Fable 5.2"}]}"#));
        assert!(USAGE.contains("不要写在最外层"));
    }

    #[test]
    fn term_commands() {
        assert_eq!(p("term ls --json"), Ok(Cmd::Term { what: crate::term::What::Ls { device: None }, json: true }));
        assert!(crate::term::VERBS.iter().all(|v| USAGE.contains(&format!("\nrapp term {v} "))));
        assert!(USAGE.lines().any(|l| l.starts_with("rapp term open ") && l.contains("[--no-pin]")));
    }

    #[test]
    fn app_commands() {
        assert_eq!(p("app ls --json"), Ok(Cmd::App { what: crate::app::What::Ls { device: None }, json: true }));
        assert!(crate::app::VERBS.iter().all(|v| USAGE.contains(&format!("\nrapp app {v} "))));
        assert!(USAGE.contains("发话前要东家在卡片上点头") && USAGE.contains("7 是还在等，用同样的参数再运行一次接着等"));
        // Final review I1: run again as it was, a key would press the keys before its enter once more.
        assert!(USAGE.contains("接着等；key 在 enter 前还有别的键，就只写 enter 再运行）"));
        assert_eq!(p("app").unwrap_err(), "要写 ls、send、wait、read、clear 或 key");
        assert_eq!(
            p("app clear claude --chat c"),
            Ok(Cmd::App { what: crate::app::What::Clear { at: crate::app::At { device: None, app: "claude".into() }, chat: "c".into() }, json: false })
        );
        assert_eq!(p("app frob").unwrap_err(), "不认识的命令：app frob");
    }

    #[test]
    fn term_restore_forms() {
        let r = |list, forget, picks: &[&str]| Ok(Cmd::TermRestore { list, forget, picks: picks.iter().map(|s| s.to_string()).collect() });
        assert_eq!(p("term restore"), r(false, false, &[]));
        assert_eq!(p("term restore --list"), r(true, false, &[]));
        assert_eq!(p("term restore --forget"), r(false, true, &[]));
        assert_eq!(p("term restore train 2"), r(false, false, &["train", "2"]));
        assert_eq!(p("term restore --list x").unwrap_err(), "多写了：x");
        for key in ["1796734500T0A", "1796734500t0a", "term:pty:1796734500t0a", "0123456789abcdef", "term:pty:0123456789abcdef"] {
            assert_eq!(p(&format!("term restore --forget {key}")), r(false, true, &[key]));
        }
        for bad in ["x", "2", "1796734500", "1796734500X00", "17967345０0T0", "0123456789ABCDEF", "mini/1796734500T0A", "term:pty:x"] {
            assert_eq!(p(&format!("term restore --forget 1796734500T0A {bad}")).unwrap_err(), format!("--forget 后面只能写编号（rapp term hist 的第 1 列）：{bad}"));
        }
        assert_eq!(p("term").unwrap_err(), "要写 ls、open、send、read、wait、end、park、resume、hist、show 或 restore");
        assert!(p("term restore --list --forget").is_err());
        assert_eq!(p("term restore --bogus").unwrap_err(), "不认识的选项：--bogus");
        assert_eq!(p("term frob").unwrap_err(), "不认识的命令：term frob");
    }

    #[test]
    fn bad_input_says_what_is_wrong() {
        assert_eq!(p("share 0").unwrap_err(), "端口要在 1 到 65535 之间：0");
        assert_eq!(p("share 70000").unwrap_err(), "端口要在 1 到 65535 之间：70000");
        assert_eq!(p("share abc").unwrap_err(), "端口要在 1 到 65535 之间：abc");
        assert_eq!(p("share --allow").unwrap_err(), "--allow 后面要写设备");
        assert_eq!(p("share 8000 --allow ,").unwrap_err(), "--allow 后面要写设备");
        assert_eq!(p("share 8000 --allow  , ").unwrap_err(), "--allow 后面要写设备");
        // Arguments that `split_whitespace` cannot make: an empty one, and one of blanks and commas.
        for bad in ["", " , "] {
            let args: Vec<String> = ["share", "8000", "--allow", bad].map(String::from).to_vec();
            assert_eq!(parse(&args).unwrap_err(), "--allow 后面要写设备", "{bad:?}");
        }
        assert_eq!(p("share 8007 --proto ftp").unwrap_err(), "--proto 只能是 http、https、tcp、ssh、kvm");
        assert_eq!(p("share 8007 --proto").unwrap_err(), "--proto 只能是 http、https、tcp、ssh、kvm");
        assert_eq!(p("share --proto tcp").unwrap_err(), "要写端口");
        assert_eq!(p("unshare").unwrap_err(), "要写端口");
        // An option says how to share a port: without a port it would be dropped and the table shown.
        for bad in ["share --allow mini", "share --raw", "share --note x", "share --allow mini,abababab --raw --note x"] {
            assert_eq!(p(bad).unwrap_err(), "要写端口", "{bad}");
        }
        assert_eq!(p("pipe gpu1").unwrap_err(), "要写名字和端口");
        assert_eq!(p("frobnicate").unwrap_err(), "不认识的命令：frobnicate");
    }

    #[test]
    fn update_commands() {
        let u = |what, yes, timeout, proxy: Option<&str>, json| {
            Ok(Cmd::Update { what, yes, timeout, proxy: proxy.map(String::from), json })
        };
        assert_eq!(p("update"), u(Upd::Install, false, None, None, false));
        assert_eq!(p("update --yes --timeout 30 --json"), u(Upd::Install, true, Some(30), None, true));
        assert_eq!(
            p("update --proxy socks5://127.0.0.1:1080"),
            u(Upd::Install, false, None, Some("socks5://127.0.0.1:1080"), false)
        );
        assert_eq!(
            p("update --proxy=http://127.0.0.1:7890 --yes"),
            u(Upd::Install, true, None, Some("http://127.0.0.1:7890"), false)
        );
        assert_eq!(
            p("update check --proxy socks5h://127.0.0.1:1080 --json"),
            u(Upd::Check, false, None, Some("socks5h://127.0.0.1:1080"), true)
        );
        assert_eq!(p("update check --json"), u(Upd::Check, false, None, None, true));
        assert_eq!(p("update --json check"), u(Upd::Check, false, None, None, true));
        assert_eq!(p("update status"), u(Upd::Status, false, None, None, false));
        assert_eq!(p("update rollback --timeout 5"), u(Upd::Rollback, false, Some(5), None, false));
        assert_eq!(p("update status --timeout 3").unwrap_err(), "rapp update status 不用 --timeout");
        assert_eq!(p("update status --proxy http://127.0.0.1:7890").unwrap_err(), "只有 rapp update 和 rapp update check 能用 --proxy");
        assert_eq!(p("update rollback --proxy socks5://127.0.0.1:1080").unwrap_err(), "只有 rapp update 和 rapp update check 能用 --proxy");
        assert_eq!(p("update check --yes").unwrap_err(), "只有 rapp update 能用 --yes");
        assert_eq!(p("update rollback --yes").unwrap_err(), "只有 rapp update 能用 --yes");
        for bad in ["update --timeout 0", "update --timeout x", "update --timeout", "update --timeout -3"] {
            assert_eq!(p(bad).unwrap_err(), "--timeout 后面要写秒数", "{bad}");
        }
        for bad in [
            "update --proxy",
            "update --proxy=",
            "update --proxy 127.0.0.1:1080",
            "update --proxy ftp://127.0.0.1:21",
            "update --proxy http://",
        ] {
            assert_eq!(p(bad).unwrap_err(), PROXY_ERROR, "{bad}");
        }
        assert_eq!(p("update now").unwrap_err(), "不认识的命令：update now");
        assert_eq!(p("update check status").unwrap_err(), "多写了：status");
        assert_eq!(p("update --force").unwrap_err(), "不认识的选项：--force");
    }

    /// The five lines of install/check spec §5.1 and nothing else (R5.1, T52), in the help.
    #[cfg(feature = "full")]
    #[test]
    fn mcp_and_its_verbs() {
        use crate::mcp::What;
        let p = |s: &str| parse(&s.split(' ').map(String::from).collect::<Vec<_>>());
        assert_eq!(p("mcp"), Ok(Cmd::Mcp(What::Serve)));
        assert_eq!(p("mcp config"), Ok(Cmd::Mcp(What::Config { all: false })));
        assert_eq!(p("mcp config --all"), Ok(Cmd::Mcp(What::Config { all: true })));
        assert_eq!(p("mcp install"), Ok(Cmd::Mcp(What::Install { dry: false })));
        assert_eq!(p("mcp install --dry-run"), Ok(Cmd::Mcp(What::Install { dry: true })));
        assert_eq!(p("mcp uninstall"), Ok(Cmd::Mcp(What::Uninstall { dry: false })));
        assert_eq!(p("mcp uninstall --dry-run"), Ok(Cmd::Mcp(What::Uninstall { dry: true })));
        assert_eq!(p("mcp check"), Ok(Cmd::Mcp(What::Check { json: false })));
        assert_eq!(p("mcp check --json"), Ok(Cmd::Mcp(What::Check { json: true })));
        for bad in ["mcp foo", "mcp serve", "mcp install --json", "mcp check --dry-run", "mcp config install", "mcp check --json --json",
            "mcp --json", "mcp install --dry-run --dry-run", "mcp uninstall --all", "mcp config --dry-run", "mcp check x"] {
            assert!(p(bad).is_err(), "{bad}");
        }
        for line in ["\nrapp mcp   ", "\nrapp mcp install [--dry-run] ", "\nrapp mcp uninstall [--dry-run] ", "\nrapp mcp check [--json] ", "\nrapp mcp config [--all] "] {
            assert!(USAGE.contains(line), "{line}");
        }
    }
}
