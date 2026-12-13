# 卡片上看得出在用哪家、哪个模型、想多深（模型档位）

日期：2026-12-12　状态：已定，待实现　来源：sotvault issue RAPP-261212-03（讨论过程和资料出处都在那里）

## 为什么做

新建文本终端时，Claude 的模型悄悄沿用了上一个终端的设置，大部分活是 Sonnet 干的，很久以后才发现，只好用 Opus 全部重做。Host 开终端、派小弟时也没在意模型。人盯着干活时 CLI 右下角能看到模型，交给后台和 Host 的活人看不到。

## 本期范围（本人定）

1. 卡片上的模型标记。
2. 新建终端不再沿用上一个终端的模型。
3. Host 设置页的「模型策略」。
4. 项目最低档提醒。

不在本期：fast 模式的记号、中途换模型的记录、总览按档计数、按设备或按项目单独设默认。

## 一、两把尺子

### 模型档：4 档

| 档 | 意思 |
|---|---|
| 顶级 | 最强、最贵，少用 |
| 强 | 默认档 |
| 中 | 日常、便宜一些 |
| 轻 | 最便宜、最快 |

### 思考深度：6 级，写缩写

| 缩写 | Anthropic | OpenAI | Google（Antigravity） | DeepSeek |
|---|---|---|---|---|
| 0 | 关掉思考 | none / minimal | — | 关掉思考 |
| L | low | low | Low | low |
| M | medium | medium | Medium | — |
| H | high | high | High | high |
| XH | xhigh | xhigh | Extra（CLI 叫 xhigh，部分型号） | — |
| MX | max | 部分型号有 max | — | max |

某家没有的级别不出现。各型号支持哪些级别不一样，实现时按型号核对。

## 二、默认配置值（截至 2026-12-12）

每家每档用哪个，加粗是默认：

| 厂家 | 顶级 | 强 | 中 | 轻 |
|---|---|---|---|---|
| Anthropic | Fable 5.2 · H | **Opus 5.5 · H** | Sonnet 5.5 · H | Haiku 5.5 · M |
| OpenAI | GPT-6.2 Astra · H | **GPT-6.2 Sol · H** | GPT-6.2 Sol · M | GPT Luna · M |
| Google | Gemini 4 Carbon · H | **Gemini 4 Neon · H** | Gemini 4 Hydrogen · H | Gemini 3.5 Flash-Lite · M |
| DeepSeek | DeepSeek V4 Pro · MX | **DeepSeek V4 Pro · H** | DeepSeek V4.1 Flash · H | DeepSeek V4.1 Flash · L |

卡片上的模型简写：Fa、Op、So、Ha；As、Sol、Lu；Carbon、Neon、Hyd、FL；V4P、V4F。

- 这张表是可改的对照表（数据文件），不写死在代码里。各家换代时改表，并更新表头的日期。
- 空缺档按「相邻档的模型，深度往这一档挪一级」补（DeepSeek 顶级、轻）。
- Luna 的版本号没核对，表里先不写版本。
- 查证依据（2026-12-12）：Anthropic effort 文档、OpenAI reasoning 文档、Google AI Studio 模型页和 Antigravity 模型页、DeepSeek thinking mode 文档。

## 三、默认和沿用

- 新建文本终端、Host 自己、Host 派的小弟，**都用上表的默认**（每家强档 · H）。不再沿用上一个终端的模型。
- 新建时，等候卡片或终端第一行写出这次用的模型。
- Host 派小弟时必须明确写模型，不能不写、不能沿用。
- **套餐用不了默认模型时**（例如免费版和 Google AI Plus 用不了 Gemini 4 Neon、Carbon）：**不启动**，进「需要你」，让用户自己选模型。

## 四、卡片上的标记

效果图（本人 2026-12-12 确认第二版）：sotvault `project/rapp/mocks/2026-12-12-model-on-cards/v2/`（`cards-preview.png`、`cards-themes.png`、`tier-colors.png`，取值在 `README.md`）。

- 适用：Host 卡、小弟卡、人开的跑着 AI CLI 的文本终端卡。
- 位置：卡片**第一行右边，右对齐贴边**（离卡片边框 8 px，和第二行的「⋯」对齐）。标题在左，放不下时先截标题，标记整块保留，标题和标记之间至少 8 px。
- 内容和顺序：`[贵] [厂家图标] [模型·深度]`，例如 `[Anthropic 图标] Op·H`。
  - 厂家只用图标，不写字母。
  - 不写工具名（harness）：卡片上已有进程名。
- Host 卡标题只写 Host 名字，不加括号，模型标记同样在第一行右边。（替换 RAPP-261211-05 的「名字（模型）」写法。）
- 要低调，能区分就行：不加新颜色，只用主题自己的前景色 text、次要文字色 muted、边框色 line，四档靠填充轻重分：

| 档 | 底 | 框 | 字 |
|---|---|---|---|
| 顶级 | muted 42% | 1 px 实线 muted | text |
| 强 | muted 22% | 1 px 实线 muted 70% | muted |
| 中 | 无 | 1 px 实线 line | muted |
| 轻 | 无 | 1 px 虚线 line | muted 70% |

  小块高 17、字 12 px、字重 500、左右内边距 4，圆角取主题圆角、最多 3。Terminal 主题沿用主题自己的辉光。
- 厂家图标：中性色（跟 muted），13 px，Gemini 放大 10%，离小块 4 px。图标矢量用官方 logo 数据，原样存成常量并写明来源和版本，做法照 `gui/lib/ui/os_mark_paths.dart`：Claude 星芒、Gemini 四角星、DeepSeek 鲸鱼取 Simple Icons 16.40.0（CC0），OpenAI 取 Lobe Icons 1.107.0（MIT，要 `PathFillType.evenOdd`）。SVG 在 sotvault `project/rapp/mocks/2026-12-12-vendor-marks/svg/` 的 `*-neutral.svg`。
- 「贵」：顶级档或思考深度 MX 时出现，一个 11 px 加粗的「贵」字，muted 色，不加框，在图标左边 5 px。
- 读不到模型：写 `?`，没有底，框用主题注意色 warn 的 45%，字用 warn 的 85%。认得厂家时前面带图标，认不得只写一个 `?`。
- 档位按「模型·深度」查策略表；表里没有的组合，按这个模型所在的档显示。

## 五、Host 设置页的「模型策略」

- 列出这个 Host 能用的模型（厂家、模型、思考深度），每个标上属于哪一档，以及哪类活用哪一档。
- **由 Host 先按第二节的默认表标一版，用户确认后才生效。** 用户可以改。
- 选模型的地方（新建终端、这一页、派小弟）里，最常用的两项排最前：强档 · H、中档 · H；次常用照常列出；最高 MX、不想 0、低 L 收进「更多」。
- 卡片上的档位按这里确认过的标记显示。
- Host 派小弟时按这里选，并在小弟卡上能看出选的是哪一档。
- 「哪类活用哪一档」是 Host 自己的规矩文件，放在 Host 目录里，不是产品写死的流程。
- 页面样子（2026-12-13 改，SF-261213-03，用户选方案 A；设计稿 sotvault `project/rapp/mocks/2026-12-13-host-models-matrix/`）：矩阵表，四列是四档、每个厂家一行，占满整行（不限宽），「哪类活用哪一档」在下面。表头是档位小块，「强」列铺次要色 6% 的底并写「默认」。厂家列宽屏「图标 + 名字」，一栏（iPad 竖屏）时图标在上、名字小字在下。格子里写「模型 · 深度」全名，去掉和行头重复的厂家名；放不下折行，「· 深度」跟着最后一个词。一格两个模型上下排，深的在上，各自能点。空格子淡「＋」，只列这家的模型，选中的放进这一档；认不得的厂家没图标、空格没「＋」。点模型还是四档 +「删除这一行」。MODELS.md 的存法不变。手机宽度这次没做。

## 六、项目最低档提醒

- 项目可以设「至少用哪一档」。
- 低于这一档的模型开始干这个项目的活时，进「需要你」**提醒一次，不拦着**。
- 这一条是对标记低调的补偿：便宜档干重活不会被标记顶出来，要靠提醒。

## 实现前要核对的

- 每个 AI CLI 从哪里读到当前的模型和思考深度；读不到就显示 `?`。
- Luna、各 Gemini 4 型号支持的思考深度；套餐限制以各家当时的文档为准。
