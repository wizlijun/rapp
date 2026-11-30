# 让位置替人记事：分屏终端习惯的认知原理

开发者在一块屏上固定开 2 格或 4 格终端、靠位置记住每格在做什么，主要是为了把三件事交给屏幕：**找**（哪个窗口是构建）、**记**（那边还有一件没做完的事）、**切**（不用看就能跳过去）。这样大脑就只用装手上的问题。人机交互研究对这套机制有直接的实测：位置记忆能保持好几个月，而且熟了以后可以代替内容本身；位置一旦被自动重排（比如按最近使用排序的 Alt+Tab），这种记忆就建不起来；被挡住的窗口比看得见的窗口更难回去。为什么偏偏是 2 和 4，至今**没有任何研究直接测过终端窗格数**。这是推论：工作记忆、视觉工作记忆、一眼数清（subitizing）、多目标追踪这几条容量上限都落在 4 左右，左右两半又正好对应两侧视野各自独立的注意资源。社区的说法比研究更感性。DHH 讲的是平铺「令人上瘾」的手感，tmux 圈讲「不用找」和肌肉记忆；AI 圈意见领袖则不约而同把同时跑的 agent 压在 3–5 个，原因是审查跟不上、持续盯着太累。现有产品大致收敛到同一套做法：少量固定预设、一个焦点格、可来回切的放大、格子边缘的状态信号、布局随会话保存。对 rApp 来说，最重要的发现不是「要不要分屏」，而是**位置一旦给了就不能动**：重连、换设备、新会话插入、按「需要你」排序，都会抹掉用户已经记住的地图。广为流传的「打断后要 23 分钟才能找回专注」**不出自同行评审论文**，不应引用。

> 证据标注：文中**〔实测〕**指有原始研究数据；**〔观点〕**指从业者或作者自述；**〔推论〕**指本报告或研究笔记据前两者推出、没有直接验证。研究笔记里少数来自既有文献、本轮未重读全文的数字，会注明「待核」。

## 位置是一种几乎免费、又极易被破坏的记忆

最直接的证据来自微软研究院的 Data Mountain 系列。用户把 100 个网页缩略图摆在一块斜面上，事后取回比用收藏夹更快、失败更少 ([Robertson et al. 1998](https://www.microsoft.com/en-us/research/wp-content/uploads/1998/01/p153-robertson.pdf))。**〔实测〕**更关键的是后续研究：9 名受试者隔了几个月回来，取回时间、错取和取不到三项都**没有可靠差异**；把缩略图全部换成空白框后，头两轮变慢，之后就和有图时一样快，受试者「学会了依靠空间位置记忆」。他们的策略是先凭位置走到大致区域，再看悬停文字确认具体是哪一项。他们自己说更喜欢缩略图，但成绩显示真正起作用的是位置，也就是说**用户会低估自己对位置的依赖** ([Czerwinski et al. 1999](https://www.microsoft.com/en-us/research/wp-content/uploads/1999/01/interact99.pdf))。这篇论文自己的间隔时间就前后不一致：方法部分写「约 6 个月」，结果和结论写「约 4 个月」，引用时应写「4–6 个月（原文不一致）」。后来的研究发现，起作用的并不是 3D：2D 布局一样好甚至更好，空间自由度越多反而越差 ([Cockburn & McKenzie 2002](https://faculty.washington.edu/aragon/classes/hcde511/s12/readings/cockburn-chi02.pdf))。

这种记忆的前提是**位置不动**。Tak、Cockburn 等人记录了真实的窗口切换，得出的设计原则之一是切换器里的条目要保持**空间恒定**：Alt+Tab 按最近使用排序，每切一次每个窗口的位置都在变，选择时间取决于它在近期序列里排第几，而不是记忆 ([Tak et al. 2009](https://www.semanticscholar.org/paper/Improving-Window-Switching-Interfaces-Tak-Cockburn/404e195eed1504806a6ae190b21b13d036500b2b))。他们随后做的 SCOTZ 给每个窗口一个固定的缩略图位置 ([Tak et al. 2011](https://link.springer.com/chapter/10.1007/978-3-642-23774-4_27))。菜单研究给出了机制：布局熟悉以后，选择从线性的视觉搜索变成对数级的 Hick–Hyman 决策加 Fitts 指向，而这种转变**只在位置稳定时发生** ([Cockburn, Gutwin, Greenberg 2007](https://doi.org/10.1145/1240624.1240723))。会自己重排条目的自适应菜单不比静态菜单快，甚至更慢 ([Mitchell & Shneiderman 1989](https://doi.org/10.1145/67243.67247)；[Findlater & McGrenere 2004](https://doi.org/10.1145/985692.985704))。表现较好的自适应界面是**原布局不动、只另加一块快捷区**的那种 ([Gajos et al. 2006](https://doi.org/10.1145/1133265.1133306))。Scarr、Cockburn、Gutwin 的综述把这一线研究总结为：空间记忆在稳定布局里随使用顺带建立，地标有帮助，布局不稳会把它毁掉 ([Scarr et al. 2014](https://dl.acm.org/doi/10.1561/1100000046))。

位置为什么特殊，心理学有两层解释。一是编码代价低：Hasher 和 Zacks 认为空间位置和频率、时间顺序一样是「自动」编码的 ([1979](https://doi.org/10.1037/0096-3445.108.3.356))；但 Naveh-Benjamin 发现，有意记忆的指令和同时进行的任务负荷都会影响位置记忆，所以它只是「相对自动」 ([1987](https://doi.org/10.1037/0278-7393.13.4.595))。二是大脑有专门处理空间的结构，即海马位置细胞和内嗅皮层网格细胞 ([O'Keefe & Dostrovsky 1971](https://doi.org/10.1016/0006-8993(71)90358-1)；[Hafting et al. 2005](https://doi.org/10.1038/nature03721))。顶尖记忆选手大多用位置记忆法（method of loci），记忆时空间导航相关脑区更活跃 ([Maguire et al. 2003](https://doi.org/10.1038/nn988))。**〔推论〕**「左边跑服务、右边跑测试」就是一座只有两三个房间的记忆宫殿：要找构建在哪，从在列表里搜变成认出一个地方。还有一条常被忽略：Malone 发现，办公桌上的文件堆放在固定位置，不只是为了好找，也是为了**提醒**自己还有事没做 ([Malone 1983](https://doi.org/10.1145/357423.357430))。一个始终在那儿的窗格，即使内容没变，也在提醒「这件事还在」；收进列表或标签页，这个提醒就没了。

但位置不是万能的。标签清楚时，人更多靠读标签，位置学得少 ([Ehret 2002](https://doi.org/10.1145/503376.503414))。平铺和重叠窗口的经典对比也没有分出绝对的胜负：内容放得进格子、不怎么需要调窗口时平铺更好，经常要改大小和排列时重叠更好 ([Bly & Rosenberg 1986](https://doi.org/10.1145/22627.22355))。

## 2 和 4 不是魔法数字，而是几条容量上限的交点

几条彼此独立测量的容量上限都落在 4 左右。**〔实测〕**控制住复述和组块以后，短时记忆容量约为 3–5 个组块，通常是 4 ([Cowan 2001](https://doi.org/10.1017/S0140525X01003922))；视觉工作记忆约能装 4 个物体，与每个物体有几个特征无关 ([Luck & Vogel 1997](https://doi.org/10.1038/36846))；1–4 个物体能一眼并行数清，超过 4 就要一个个数 ([Trick & Pylyshyn 1994](https://doi.org/10.1037/0033-295X.101.1.80))；人能同时追踪约 4–5 个运动目标 ([Pylyshyn & Storm 1988](https://doi.org/10.1163/156856888X00122))；而目标分在左右两侧视野时，追踪能力大约翻倍 ([Alvarez & Cavanagh 2005](https://doi.org/10.1111/j.1467-9280.2005.01587.x))。米勒的「7±2」把组块和绝对判断的限制混在了一起，他本人的表述也很松 ([Miller 1956](https://doi.org/10.1037/h0043158))，用它解释窗格数并不合适。

现场数据也和这个量级吻合。Iqbal 和 Horvitz 记录了微软员工两周的窗口焦点，发现一次提醒之后，用户平均挂起约 **3 个**任务窗口 ([Iqbal & Horvitz 2007](https://www.erichorvitz.com/CHI_2007_Iqbal_Horvitz.pdf))。但一天里要兼顾的「工作领域」（working sphere）平均有 **11.7 个** ([Mark, González, Harris 2005](https://www.ics.uci.edu/~gmark/CHI2005.pdf))，远超任何固定格数。所以固定布局装的是**当前工作集**，不是一个人全部的工作。这正是 Henderson 和 Card 设计 Rooms 时的出发点：任何时刻每个任务只需要一小组窗口，切换房间就整组换掉 ([Henderson & Card 1986](https://doi.org/10.1145/24054.24056))。

**〔推论〕**为什么是 2 和 4，而不是 3、6、9？2 正好对应左右两侧视野，也对应 Grudin 观察到的「一块主看、一块旁顾」：多显示器用户把第二块屏当成放次要信息的独立空间，很少把一个窗口拉过边框，边框反而成了有用的分隔 ([Grudin 2001](https://doi.org/10.1145/365024.365312))。4 是同时满足「一眼数清、在视觉工作记忆和追踪容量之内、能用上下 × 左右两个二值坐标描述」的最大格数。每格都占一个屏幕角，在 Fitts 意义上是很好点的目标。到了 3×3，位置编码里多了「中间」这个值，数量也超出了一眼数清和追踪的范围，看「哪格变了」就变成逐格扫视。还要说明一点：真正占工作记忆的不是四格的内容，而是每格的**目标状态**（我在等那边什么）。位置把「哪个、在哪」外包给了屏幕，目标本身仍在争那 4 个槽位。**直接比较 2、4、6 个以上并排终端时变化察觉率或恢复时间的研究，至今没有找到**；监控类领域（空管、过程控制、多无人机）可能有相关数据，本轮未覆盖。

## 看得见的窗格是恢复线索：切换代价与「23 分钟」误传

### 实测：回到被打断的事很慢，而且要靠环境线索

Mark 等人跟踪了 24 名信息工作者（含 8 名开发者），每人记录 3.5 天。**〔实测〕**每段工作平均持续 11 分 4 秒就被切走或打断；57.1% 的段落被打断；被打断的工作有 77.2% 当天恢复，恢复前平均隔了 **25 分 26 秒**（标准差 54 分 48 秒，分布极偏），中间还做了平均 2.26 件别的事。论文特别指出，「物理或桌面环境被重新布置」以后，就很难靠线索重新定位：光标还在上次打的字后面闪，人立刻就能接上；开了别的窗口，可能连刚才在弄哪份文档都记不起来 ([Mark et al. 2005](https://www.ics.uci.edu/~gmark/CHI2005.pdf))。

Iqbal 和 Horvitz 的字段日志给出了对布局设计最直接的结果。**〔实测〕**收到邮件提醒后，平均 9 分 33 秒才回到被挂起的程序，恢复到挂起前的状态平均要 16 分 33 秒；27% 的提醒让人离开原窗口超过 2 小时；恢复期间的切换频率从每分钟 0.84 次升到 2.3–2.6 次，人在窗口间来回翻，找自己刚才在哪。最关键的是：可见面积**不到 25%**（被挡住）的挂起窗口，比可见面积**超过 75%** 的更难回去，差异显著。作者的解释是窗口可见本身就在提醒用户「跳出这条转移链」，他们的第一条设计建议就是给被挡住的窗口加视觉提示 ([Iqbal & Horvitz 2007](https://www.erichorvitz.com/CHI_2007_Iqbal_Horvitz.pdf))。用户说的「切来切去，自己也晕了」，在这两项研究里都有对应：单舞台就是「其他会话都被挡住」，每一次切换都是一次环境重布置。

认知模型解释了原因。Altmann 和 Trafton 把目标看成会**衰减**的记忆项，要恢复一个挂起的目标，靠的是复述和与之相连的**环境线索** ([Altmann & Trafton 2002](https://doi.org/10.1207/s15516709cog2601_2))；指回原任务的线索能缩短恢复延迟 ([Altmann & Trafton 2004](https://www.researchgate.net/publication/2909216_Task_Interruption_Resumption_Lag_and_the_Role_of_Cues))；打断越长越难，恢复延迟越长 ([Monk et al. 2008](https://pubmed.ncbi.nlm.nih.gov/19102614/))。连几秒钟的短暂打断也会明显增加按顺序操作时的出错（笔记引用的「2.8 秒翻倍、4.4 秒三倍」待核） ([Altmann, Trafton, Hambrick 2014](https://doi.org/10.1037/a0030986))。针对程序员，Parnin 和 Rugaber 分析了 86 名程序员的 IDE 日志，发现恢复后一分钟内就开始编辑的会话很少（笔记引用约 10%，待核），多数人要先到处翻看 ([Parnin & Rugaber 2011](https://doi.org/10.1007/s11219-010-9104-9))；丰富的恢复线索（比如最近操作的历史）比没有线索更好 ([Parnin & DeLine 2010](https://doi.org/10.1145/1753326.1753328))。Leroy 提出了「注意力残留」：从 A 切到 B，部分注意力还留在 A，A 没做完时残留更多 ([Leroy 2009](https://ideas.repec.org/a/eee/jobhdp/v109y2009i2p168-181.html))。这是一把双刃剑：一直看得见的未完成任务既是提醒，也是残留的来源。**〔推论〕**化解的办法是让每格的状态清楚可读（「在等你回答」「完成，3 个错误」），用户心里能先把这件事放下。

### 误引：「23 分钟 15 秒」

「被打断后平均要 23 分 15 秒才能重新专注」**不在任何同行评审论文里**。多份二手分析把它追溯到 2006 年 Gallup Business Journal 对 Gloria Mark 的一次访谈，而它常被错标为 Mark、Gudith、Klocke 的 CHI 2008 论文，后者里并没有这个数 ([YBM Growth](https://ybmgrowth.com/blog/you-are-not-losing-23-minutes-per-interruption/)；[0800labs](https://0800labs.com/field-notes-the-interruption-number.html))。（研究笔记没有打开 Gallup 原文。）最接近的已发表数字是上面的 **25 分 26 秒**，但它测的是「多久后**回到**这件事、期间做了两件别的事」，不是「多久才找回专注」，而且标准差是均值的两倍。CHI 2008 那篇实验室研究反而发现，被打断的人完成得**更快**、质量不降，代价体现在压力、挫败感和费力程度上 ([Mark, Gudith, Klocke 2008](https://www.researchgate.net/publication/221518077_The_cost_of_interrupted_work_More_speed_and_stress))。需要引数字时，可以说「一项现场研究里，人平均约 25 分钟后才回到被打断的事，中间先做了两件别的」，或者用 Iqbal 和 Horvitz 的 10–16 分钟。另一个常见误引：大屏幕带来的效率提升应引 **12%**，流传的「9%」找不到出处 ([Robertson et al. 2005](https://www.microsoft.com/en-us/research/wp-content/uploads/2005/01/2005-robertson-cga-largedisplayuserexperiencedraft.pdf))。

### 外部记忆、余光与肌肉记忆

分布式认知研究把固定布局解释为一种刻意搭建的**外部记忆**。Kirsh 归纳了空间的三种聪明用法：让选择变简单、让感知变简单（排列本身就显示类别或状态）、省掉内部计算 ([Kirsh 1995](https://doi.org/10.1016/0004-3702(94)00017-U))。飞行员把空速表上的「速度游标」拨到固定位置，记忆就变成了「指针到游标没有」这样一个感知判断 ([Hutchins 1995](https://doi.org/10.1207/s15516709cog1903_1))。Clark 和 Chalmers 提出，笔记本能算作一个人记忆的一部分，条件是它**可靠在场、被自动信任、随手可取** ([Clark & Chalmers 1998](https://doi.org/10.1093/analys/58.1.7))。**〔推论〕**这三条正好可以当布局的检查表：每次打开、每台设备上都一样；状态准确，过时了要说出来；一眼或一键可达。重连后会重新洗牌的布局违反第一条，就不再起外部记忆的作用。

余光的作用有限。它擅长察觉**有东西变了**（动起来、突然变亮、变色），不擅长看出**变了什么**。如果变化正好赶上一次中断（眼跳、切屏、重新布局），大的变化也会好几秒都看不出来，这就是变化盲视 ([Rensink et al. 1997](https://doi.org/10.1111/j.1467-9280.1997.tb00427.x))。滚动的外围文字比离散更新更分散注意 ([Maglio & Campbell 2000](https://doi.org/10.1145/332040.332446))。大屏幕能改善再认记忆和外围感知 ([Robertson et al. 2005](https://www.microsoft.com/en-us/research/wp-content/uploads/2005/01/2005-robertson-cga-largedisplayuserexperiencedraft.pdf))，但同一篇也列出了屏幕越大越严重的六个问题，其中之一是窗口越多，多任务越复杂，任务管理越吃力。**〔推论〕**所以四格并排的价值主要在于「固定位置的传感器」：右下角一动就知道是哪件事。但重要状态不能指望用户自己看出来，得有明确、显眼但不闪的状态标记；经过切换、重连之后，还要标出「上次看过以后有变化」，因为这段时间里的变化用户根本不可能察觉。

肌肉记忆是最后一环。Fitts 定律和 Hick–Hyman 定律描述了指向和决策的代价 ([Fitts 1954](https://doi.org/10.1037/h0055392))。标记菜单的做法是让新手用法和专家用法走同一个方向动作，熟练就自然发生 ([Kurtenbach & Buxton 1994](https://doi.org/10.1145/191666.191759))；否则从新手方式换到专家方式会先掉一段效率，于是用户一直停在慢办法上 ([Scarr et al. 2011](https://doi.org/10.1145/1978942.1979348))。即便是熟练用户，也常常不去学本来更快的快捷键 ([Lane et al. 2005](https://doi.org/10.1207/s15327590ijhc1801_2))。**〔推论〕**2 格或 4 格让「移动注意力」的命令集小到只剩 ⌘1–4 或四个方向，而且键位本身就是位置，几乎不用学。这也解释了工具一旦给窗格重新编号，用户为什么那么恼火。

## 极客讲手感和「不用找」，AI 圈把上限压在 3–5 个

### 平铺与 tmux 圈：论证多半是感受和效率，不是认知

DHH 本人的说法是感受和审美。**〔观点〕**他称 Hyprland 平铺是「我用过的最令人上瘾的电脑使用方式之一」，「如果你偏好键盘而不是鼠标」会觉得很棒 ([DHH 2025-06-02](https://world.hey.com/dhh/omarchy-bottling-that-inspiration-before-it-spoils-cd75e26b))；Omarchy 是他「开发环境的柏拉图式理想」 ([Omarchy is out](https://world.hey.com/dhh/omarchy-is-out-4666dd31))。发布约一个月装机约 15 万次 ([DHH](https://world.hey.com/dhh/a-petabyte-worth-of-omarchy-in-a-month-a1fc538e))。最接近理由的是 Omarchy 手册：一切都走键盘，热键比启动器快（「We can get faster than that!」）；默认的 Dwindle 布局即使缩小也要让工作区里每个窗口都看得见，另一种滚动布局则把窗口放到屏幕边缘之外 ([Omarchy Manual: Navigation](https://learn.omacom.io/2/the-omarchy-manual/51/navigation))。热键页给每个核心应用一个固定键（Super+Return 终端、Super+Shift+Return 浏览器、Super+Shift+A AI……），Super+1–4 跳工作区，但**没有任何解释** ([Omarchy Manual: Hotkeys](https://learn.omacom.io/2/the-omarchy-manual/53/hotkeys))。研究笔记没能找到 DHH 从认知角度（「永远不用找窗口」「空间记忆」）论证的原话；网上流传的「dedicate workspaces, not monitors」出自第三方网站，归属未经证实。**〔推论〕**Omarchy 的真正机制是**带主见的默认值**：固定位置和固定热键直接装好，用户不用自己设计布局，就能得到肌肉记忆。

平铺窗口管理器用户讲得更具体。**〔观点〕**在 AeroSpace 的 HN 讨论里，有人说「不用到处找窗口、再找窗口边缘，这很有帮助」，有人受不了「总在一堆东西底下找那个窗口」，还有人抱怨 macOS 的 Spaces 会换编号，导致快捷键失效 ([HN 40596689](https://news.ycombinator.com/item?id=40596689))。AeroSpace 自己实现了工作区，因为原生 Spaces 切换动画太慢，又没有公开 API；它的指南说副显示器「经常专门给某个任务」 ([AeroSpace guide](https://nikitabobko.github.io/AeroSpace/guide))。圈内最有价值的批评来自一位平铺老用户：固定配置下编号很好用，人会按用途记工作区；但工作区一旦变来变去，记「几号放了什么」就成了「官僚式的杂务」，他建议改用左右相对位置 ([rehanzo](https://rehanzo.com/blog/tiling-wm-ws-management-sucks))。唯一的量化研究只有 5 人、任务顺序固定，作者也承认这类管理器靠回忆而不是再认，有学习成本 ([arXiv 2511.17516](https://arxiv.org/html/2511.17516v1))。

tmux 圈把「固定位置胜过搜索」做成了工具。ThePrimeagen 的 Harpoon 写明动机：反复回到一小组文件，又厌倦了模糊查找，于是给它们编号固定槽位 ([harpoon](https://github.com/ThePrimeagen/harpoon/tree/harpoon2))；后来又出现了 tmux 版。一个项目一个会话、用目录命名、一条命令重新接入，是 thoughtbot 一脉的惯例，Waylon Walker 在不同复用器之间保持同样的键，因为「同样的肌肉记忆有帮助」 ([Waylon Walker](https://waylonwalker.com/tmux-nav-2021))。tmux-resurrect 点出了最常见的失败：重启电脑，「所有运行中的程序、工作目录、窗格布局都没了」 ([tmux-resurrect](https://github.com/tmux-plugins/tmux-resurrect))。也有极简派只用 tmux 跑长时间运行的进程，其他事全屏做，以减少心理杂乱 ([Dan Croak](https://thoughtbot.com/blog/tmux-only-for-long-running-processes))。和 AI 时代最相关的一条来自 Scott Werner：每个项目一个会话，0 号窗口放 agent 当「指挥中心」，1 号 Vim，2 号测试和服务，3 号备用；理由是「大脑知道自己确切在哪时工作得更好」；但**超过约三个并行项目就撑不住了**，他想要一个游戏式的总览 HUD ([The Tmux Menagerie](https://worksonmymachine.ai/p/the-tmux-menagerie))。

公认的失败场景同样一致：小屏幕上格子小到没法用 ([LWN 1006025](https://lwn.net/Articles/1006025/))，有人觉得重叠窗口比「硬挤进格子」更直观，macOS 上的平铺工具「很不稳」 ([HN 40596689](https://news.ycombinator.com/item?id=40596689))，看得见的格子反而诱人分心。

### AI 圈：位置标身份，信号报状态，上限 3–5

AI 圈意见领袖的做法分成两派，但各自给出的数字惊人地接近。

| 人 | 做法 | 关于上限或代价的原话 | 证据性质 |
|---|---|---|---|
| Boris Cherny（Claude Code 作者） | 终端里 5 个 Claude，标签页编号 1–5，靠系统通知知道谁要输入；另有 5–10 个在网页端，几个从手机开、稍后查看 | 「I number my tabs 1-5」 | 观点，原帖已核 ([Threadreader](https://threadreaderapp.com/thread/2007179832300581177)) |
| Andrej Karpathy | tmux 分屏跑 agent；左边 agent、右边 IDE | 「Tmux grids are awesome」，但想要能按显示器最大化、能显隐、能看出谁闲着的「agent command center」 | 观点，经新闻转引 ([OfficeChai](https://officechai.com/ai/andrej-karpathy-says-that-people-now-might-need-ides-to-manage-ai-agents)) |
| Simon Willison | 多个终端窗口，每个在不同目录跑 agent | 「一次只能专注审查并落地一个重大改动」；四个并行，「到 11 点就累垮了」 | 观点，原文已核 ([2025-10](https://simonwillison.net/2025/Oct/5/parallel-coding-agents/)；[2026-04](https://simonwillison.net/2026/Apr/2/lennys-podcast/)) |
| Steve Yegge | 8 级阶梯：第 6 级 3–5 个并行，第 7 级 10 个以上「已逼近手工管理的极限」；Gas Town 用 tmux 跑 20–30 个 | 舒适节奏只能维持「几个小时的短时爆发」（约 4 小时还是 3 小时，二手报道冲突） | 观点，经全文镜像核 ([Gas Town 镜像](https://drss.io/feed/npub1na2ppcvpx7m7dg4d2rqelpq4xdj9z40cxu3avh4qcdq8dtupdcmqahmfge/welcome-to-gas-town)；[AI Vampire](https://simonwillison.net/2026/Feb/15/the-ai-vampire/)) |
| Peter Steinberger | 3×3 终端网格里跑 3–8 个，多数在同一目录 | 太久没动静就按 Esc 问「what's the status」 | 观点，原文已核 ([steipete.me](https://steipete.me/posts/just-talk-to-it)) |
| Mitchell Hashimoto | 一次只在后台跑一个 agent，**关掉桌面通知** | 「切换上下文非常昂贵」；「何时打断 agent 应由我来控制，而不是反过来」 | 观点，原文已核 ([mitchellh.com](https://mitchellh.com/writing/my-ai-adoption-journey)) |
| Armin Ronacher | 并行比以前少了 | 「我的脑子能审查的就这么多」 | 观点 ([Pragmatic Engineer](https://blog.pragmaticengineer.com/new-trend-programming-by-kicking-off-parallel-ai-agents/)) |
| Addy Osmani | 一次会话上限三到四条线程 | 累人的「不是主动思考，而是后台警觉」；「看审查质量，不看 agent 数」 | 观点，原文已核 ([addyosmani.com](https://addyosmani.com/blog/cognitive-parallel-agents/)) |

**〔推论〕**这些说法有三个共同点。第一，**位置或编号就是身份**：编号标签、3×3 网格、每个项目固定的窗口号，都是用最原始的办法回答「哪个 agent 是哪个」。第二，光有位置不够，**还得有状态**。cmux 的作者在 Ghostty 分屏里跑了很多 agent，发现系统通知永远只说「Claude is waiting for your input」，标签多了标题也看不清，于是给需要关注的窗格加蓝圈、侧栏显示分支、目录、端口和最近一条通知 ([cmux README](https://raw.githubusercontent.com/manaflow-ai/cmux/HEAD/README.md))；Herdr 一类工具的出发点也是 tmux 看不出哪个窗格卡住、在跑、做完或闲着 ([Herdr](https://dev.to/pvgomes/herdr-is-tmux-for-coding-agents-3h2a))。第三，**瓶颈在人**：审查速度、给 agent 喂设计的速度、持续警觉的疲劳。Osmani 说的「后台警觉」，就是前一节「被挡住的目标会衰减、靠环境线索维持」在 agent 场景里的样子；Boschi 补充说，并行状态下「累了该停」的信号消失了 ([Boschi](https://buttondown.com/nicoloboschi/archive/human-attention-defragmentation-flow-fatigue-and/))。通知上两派正好相反：Cherny 要推送，Hashimoto 关掉推送、在自然的间歇自己去看。Anthropic 官方的新答案是「agent view」：一屏列出所有后台会话，按状态分组，「需要输入」和「待审查」排在最上面，每行显示待回答的问题和等了多久 ([Claude Code docs: Agent view](https://code.claude.com/docs/en/agent-view.md))。这是按状态排序的注意力分诊，**和「位置不动」的原则直接冲突**，rApp 必须在两者之间做出取舍。目前没有找到任何对照研究或大样本调查测过并行 agent 的切换代价，3–5 这个区间完全来自从业者自述，只是恰好和认知容量的 4 对上了。

## 现有产品已收敛出一套固定格的做法

成熟产品大多同时提供**少量命名预设**和**自由分割**：tmux 有 7 种预设 ([tmux(1)](https://man7.org/linux/man-pages/man1/tmux.1.html))，kitty 有 Stack/Tall/Grid/Splits 等 ([kitty layouts](https://sw.kovidgoyal.net/kitty/layouts/))，广播多画面监视器是 1/4/9 格 ([Chyron](https://help.chyron.com/hc/en-us/articles/26649363432596-11-Multiviewer))，Termius 的 Split view 最多 16 格 ([Termius](https://docs.termius.com/terminal/workspaces))。用户呼声最高的不是分割这种原语，而是**可复现的配方**：Ghostty 的讨论里有人每天都从四格开始，希望保存命名布局、每格带命令；Hashimoto 表示支持，但认为需求还要定义得更清楚 ([Ghostty #2480](https://github.com/ghostty-org/ghostty/discussions/2480))。下表把与 rApp 相关的做法按问题列出。

| 问题 | 代表做法 | 与「靠位置记」的关系 |
|---|---|---|
| 格数变化时 | Zellij 按窗格数自动切换布局，开一个、关一个都会重排 ([swap layouts](https://zellij.dev/documentation/swap-layouts.html))；摄像头墙和 Termius 的格子固定，空格就空着 | Zellij 的自动重排正是会毁掉位置记忆的做法 |
| 保存与恢复 | VS Code 默认原样重开 ([VS Code](https://code.visualstudio.com/docs/getstarted/userinterface))；iTerm2 命名布局；Zellij 每 60 秒自动保存，恢复后命令不自动运行，显示「Press ENTER to run」 ([Zellij](https://zellij.dev/documentation/session-resurrection.html))；Windows 11 的贴靠组重启就没了 ([社区帖](https://techcommunity.microsoft.com/t5/windows-11/windows-11-should-restore-snap-layouts-or-snap-groups-after/td-p/2816144)) | 布局不能恢复，就等于每次都重新布置环境 |
| 布局归属 | WezTerm 一个工作区一套窗口，切换工作区整组换掉 ([WezTerm](https://wezterm.org/recipes/workspaces.html))；FancyZones 新窗口回到该应用上次所在的区域 ([FancyZones](https://learn.microsoft.com/en-us/windows/powertoys/fancyzones)) | 位置记忆可以按项目分开 |
| 键盘给谁 | 全都是一个焦点格；用强调色边框，常配合压暗非焦点格（Ghostty `unfocused-split-opacity`） ([Ghostty](https://ghostty.org/docs/config/keybind/reference))；数字跳转（tmux `display-panes`、VS Code Ctrl+1/2/3）；广播输入是单独开启、有明显标记的模式 ([Termius](https://termius.com/blog/broadcast-input)) | 数字键就是位置 |
| 临时放大 | tmux `prefix+z` 来回切，状态栏显示 `Z`；Ghostty 默认一切换格子就取消放大，可配置保留 | 放大不改变其他格的位置 |
| 标签 | tmux 窗格边框状态栏；多画面监视器每格固定文字标签（UMD）加 tally 灯 ([Tagvs](https://tagvs.com/features/multiviewer/))；FancyZones 显示区域编号 | 固定标签比程序不断改写的标题更利于记位置 |
| 注意信号 | 格内：cmux 蓝圈、多画面监视器边框变红；全局：tmux 的 `#` `!` `~` 标志和 M-n 跳到下一个有提醒的窗口 ([tmux(1)](https://man7.org/linux/man-pages/man1/tmux.1.html))；cmux 的「跳到最新未读」 | 信号加在原位，不靠挪位置来吸引注意 |
| 小屏 | Windows 按屏幕大小给出不同预设 ([Snap](https://support.microsoft.com/en-US/windows/experience/snap-your-windows))；FancyZones 横屏、竖屏各一套默认；iPadOS 26 可以平铺 2–4 个窗口 ([MacRumors](https://www.macrumors.com/2025/09/17/ipados-26-multitasking-tips-and-tricks/))；Termius 在 Focus 模式和 Split 模式之间切换，会话不断 | 同一套格子，换设备换呈现方式 |
| 共享会话的尺寸 | tmux `window-size` 可选 largest、smallest、latest，`aggressive-resize`「对 shell 这类交互程序很糟」 | 格子变小会改变远端终端的尺寸 |
| 视频带宽 | 摄像头墙：小格用子码流，放大才切主码流；Meraki 一面墙最多 16 格，编辑时估算带宽 ([Meraki](https://documentation.meraki.com/MV/Advanced_Configuration/Video_Walls))；Royal TSX 用实时缩略图显示全部连接 | 「焦点格全清晰、可见非焦点格降帧、看不见的暂停」三档 |

## 对 rApp 意味着什么：发现与选项，尚未决定

rApp 目前的状态是：主窗口只有一个舞台，一次显示一个会话；不在台上的 GUI 会话暂停视频，只留活动灯，文本终端只传文本；输入块（快捷区 + 文本区）只对准一个会话；项目是注意力范围，在一个项目里其他项目折成一行，全景显示全部；另有「需要你」队列。对照前文，用户说的「切来切去，自己也晕了」**有直接的研究对应**：单舞台让其他会话都处在「被挡住」的状态（Iqbal 和 Horvitz 测出的 <25% 可见条件），每次换台都是一次环境重布置（Mark 等人说的线索失效）。下面按问题列出研究指向的方向和有待用户决定的地方。

### 研究意见较一致的地方

**〔推论〕**第一，**格子（槽位）应该是一等对象，位置一旦分配就不能被系统挪动**。这包括：重连和重启后回到原格；新会话不能插进已有格子；会话结束后格子不自动补位，保留原名字并提供一键重开（参考 Zellij，不自动运行）；绝不按最近使用或活动程度排序。如果现有的顶栏切换器、会话列表或全景卡片是按最近使用或状态排序的，它们会和格子布局争夺同一份位置记忆，值得逐一核查。第二，**现有舞台就是天然的「放大态」**：放大就是把某格放上整个舞台，缩回就是回到网格，其他格原位不动；放大时要一直显示一个小地图或 `Z` 式标记，被隐藏格子的提醒也要有全局出口，否则一放大，注意请求就被藏起来了。第三，**焦点和「需要你」要用两种视觉语言**：焦点用强调色边框加压暗其余格；需要你用格子边缘的环或灯。左右两格共用一条分隔线时，单靠分隔线颜色分不清哪边是焦点（tmux 专门为此做了半边着色）。第四，**格子身份要配固定标签和编号**：「主机 · 标题」加程序状态，角上标 1–4，并且 1–4 就是跳转键，新手用法和熟练用法走同一条路。第五，**GUI 视频格分三档**：焦点格全清晰，可见的非焦点格按格子实际像素降分辨率和帧率，看不见的暂停（沿用现有的离台暂停）。文本终端格不需要分档。

### 有张力、需要选择的地方

| 问题 | 可选方向 | 研究怎么说 | 尚不清楚的 |
|---|---|---|---|
| 布局属于谁 | 全局一套 / 每个项目一套（WezTerm 式，换项目整组换） / 每类设备一套 | 位置记忆按「房间」分组最稳（Rooms）；项目已是 rApp 的注意力范围，每项目一套和它天然契合 | 一个会话能否同时出现在两个项目的布局里；全景里怎么表现格子 |
| 「需要你」与位置稳定冲突 | 网格不动，需要你作为单独的一层（Gajos：「只加不挪」）/ 像 Anthropic agent view 那样按状态排序 / 两种视图并存 | 静态布局胜过重排（多项实测）；但按状态分诊是 AI 工具当前的主流答案 | 用户在格子里和在全景里分别更需要哪一种 |
| 格数上限 | 只给 1 / 2 / 4 / 放开到 3×3 / 自由分割 | 4 左右是多条容量上限的交点（推论）；从业者 3–5；Steinberger 用 3×3；Werner 超过 3 个项目就撑不住 | 没有直接比较 2、4、9 格的研究；rApp 跨多台主机，格数是否该按主机计 |
| 非焦点终端格显示什么 | 实时滚动文本 / 静止只显示状态 / 压暗加状态 | 滚动的外围内容最分散注意（Maglio & Campbell）；可见本身有提醒作用（Iqbal & Horvitz）；未完成状态会留下注意力残留（Leroy） | 用户是否需要在余光里读外围格的具体输出（比如盯日志） |
| 格子变小时远端终端怎么办 | 跟着缩小（term-fit 会让远端终端重排） / 保持远端尺寸、本地缩放画面 / 小于约 80 列就折起该格 | tmux 明确警告激进改尺寸对 shell 很糟；同一会话可能同时被别的设备看着 | 多设备同看一个终端时以谁的尺寸为准（tmux 有 largest/smallest/latest 可借鉴） |
| 放大后跳到别的格 | 保持放大、只换台上内容 / 退回网格 | tmux 和 Ghostty 默认退回，可配置保持；手机上「保持放大、左右滑换格」可能是主模式 | 桌面和手机是否用不同默认 |
| 推送还是自取 | 推送（Cherny） / 关掉推送、在间歇自取（Hashimoto） / 安静的需要你队列，只对卡住的状态推送 | 几秒钟的打断就会增加出错（实测）；没有上下文的通知是 cmux 要解决的问题 | 默认值；是否按会话或项目设置 |
| 手机上怎么办 | 一次一格，配 1–4 编号切换条或小地图（Termius Focus 式）；横屏两格 | 编号在各设备一致，才能沿用同一座「记忆宫殿」 | **没有任何研究测过空间记忆能否从桌面的同时可见迁移到手机的依次可见**，这是开放问题 |
| 输入块对准谁 | 永远跟焦点格 / 可单独锁定到某格 / 广播到多格 | 业界全部是单焦点；Android 的「top resumed」概念对应软键盘、语音和常用语条只归一格；广播输入一律是显式开启、有标记的危险模式 | 语音输入、常用语▾、命令▾是否随焦点切换上下文 |

还有几项研究给了明确提示、但需要产品判断。**〔推论〕**每次切换、重连、锁屏之后，格子上应显示「上次看过以后有变化」，因为这段时间里的变化用户不可能看到（变化盲视）；离开某格前，可以有一个很轻的「记一句我做到哪了」的动作（Trafton 等人的打断前缓冲能加快恢复 ([2003](https://doi.org/10.1016/S1071-5819(03)00023-5))）；Karpathy 想要的「哪个闲着」和 Cherny 的「哪个要我」是两种不同的信号，状态里可能都要有。最后是默认值的问题：Omarchy 的经验是，直接装好固定位置比让用户自己搭更容易形成习惯；而 rehanzo 的批评提醒我们，会话一多、来去频繁，固定编号就成了负担。rApp 的会话跨多台主机、经常增减，这个张力会比在单机平铺管理器里更尖锐。

## Conclusion

这项研究最值得带走的一点，是把问题从「要不要分屏」改成「**谁有权移动一个会话的位置**」。认知研究支持的不是「格子越多越好」，而是「位置稳定、看得见、带状态」。分屏只是在单机上同时做到这三点最便宜的办法；它在小屏和会话频繁增减时失效，原因也正是这三点里有一点断了。对 rApp 这种跨主机、跨设备的产品来说，最容易在无意中破坏位置记忆的不是布局本身，而是重连、换设备、新会话插入和按状态排序这些「顺手」的行为。

第二个启示是，AI 圈从 2025 年到 2026 年的演变，等于在实地重新发现 Rooms 和 Iqbal & Horvitz 的结论：先用编号和网格给 agent 标身份，再发现需要状态信号，最后发现瓶颈是人的审查和警觉，上限落在 3–5 个。rApp 已经有程序状态、需要你、项目范围和离台暂停，缺的是一层**稳定的空间寻址**把它们串起来。真正还没有答案的有两件：按状态排序的分诊和位置稳定怎样共存；桌面上记住的位置能不能迁移到手机上一次只看一格的形态。前者需要用户做产品取舍，后者目前没有任何研究，只能靠 rApp 自己实测。
