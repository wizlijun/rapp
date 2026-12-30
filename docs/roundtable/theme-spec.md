# 圆桌主题：怎么做一套自己的

你可以换掉圆桌的整个样子，也可以只换其中一块。照这份规范画好图，用一条命令交上去，你所有的电脑和手机都会换成新的。

这份规范给你看，也给你的 AI（Codex、Claude Code 等）看。让它先读完全文再动手。

## 最快的做法：只换一块

1. 把在用的主题取下来：`rapp rt theme get --to <目录>`。
   你用的还是自带的那套、没存过别的，就取不到。这时要从整套做起，照后面几节来。
2. 新建一个空目录，只放你要换的那张图，比如 `table-chair.png`。
3. 交上去：`rapp rt theme submit <新目录> --name <名字> --base <原来那套的号>`。
   没放进来的图和配置，都照 `--base` 那一套。原来那套还在，不会变。

号在 `rapp rt theme ls` 里看，每行最后一个就是。

## 一套主题有哪些图

一个目录，里面放 `theme.json` 和下面这些图。

| 名字 | 是什么 | 大小 | 底 | 要不要 |
|---|---|---|---|---|
| `table-bg` | 底图：整个房间，桌子也画在里面 | 3072×1728 | 不透明 | 必须有 |
| `table-fg` | 前景：只有桌子，盖在人的前面 | 3072×1728 | 透明底 | 必须有 |
| `table-chair` | 你坐的那把椅子，从背后看，盖在桌子前面 | 3072×1728 | 透明底 | 可以没有 |
| `docs-1` | 桌上的纸，一张 | 512×320 | 透明底 | 可以没有 |
| `docs-2` | 桌上的纸，两张叠着 | 512×320 | 透明底 | 可以没有 |
| `docs-3` | 桌上的纸，三张叠着 | 512×320 | 透明底 | 可以没有 |
| `tv-frame` | 电视的外框，盖在底图上 | 3072×1728 | 透明底 | 可以没有 |
| `talk-box` | 对话框的边框 | 1536×512 | 透明底 | 可以没有 |
| `fx-ring` | 说话时的光圈 | 512×512 | 透明底 | 可以没有 |
| `onboard-bg` | 入职界面的底图：东家给新人挑长相、挑声音的那一页 | 3072×1728 | 不透明 | 可以没有 |

规矩：

- **大小要一个像素不差。** 画图工具给的多半不是这个大小，自己放大、裁好再交。
- **PNG 和 WebP 都收。** 文件名是上面的名字加 `.png` 或 `.webp`。存进去时都转成 WebP。
- **一张图最多 16 MB。转成 WebP 以后，一套合计最多 3 MB。** 超了就不收，会告诉你超了多少。
- **`docs-1`、`docs-2`、`docs-3` 要么三张都有，要么都没有。**
- **目录里别放别的 PNG 和 WebP。** 草稿、参考图放到别处，多一张就不收。
- **图里不要有字。** 名字、状态、对话都是圆桌自己写上去的。

## 每一块怎么画

### 桌子：`table-bg`、`table-fg`、`table-chair`

圆桌一层一层叠起来：底图在最后面，人在中间，前景里的桌子挡住人的下半身，椅子在最前面。

- **先画底图，再从底图里把桌子抠出来当前景。** 不要另画一张桌子。两张图的桌子要逐个像素对得上，不然桌边会有重影。
- 前景里除了桌子（和桌上本来就有的摆设），别处全透明。
- 桌子在画面下方，左右铺满。桌沿中间高、两边低，像坐在圆桌这一头往对面看。
- 人的头后面（画面高 15% 到 40%）要简单、偏亮，别放抢眼的东西。
- 底图里不要有人，也不要在桌子对面画椅子，人会摆在那里。
- 光从左上方来。圆桌给人打的光、桌上的影子，都按这个方向算。

### 桌上的纸：`docs-1`、`docs-2`、`docs-3`

哪位 Host 有你没看的文件，他面前就摆一张、两张或三张纸。点纸就打开。

- 三张图里，纸的大小和角度要一样，只是叠得越来越多。
- 三张图里最下面那条边，要在同一个高度。
- 纸画好以后，量出纸在图里的位置，写进 `docs.paper`。能点的就是那一块。

### 电视：`tv-frame`

电视里会放 Host 给你看的东西。

- 电视可以直接画在底图里，这时不用 `tv-frame`。
- 想单独换电视的外框，才画 `tv-frame`。它和底图一样大，外框画在该在的位置，屏幕那一块和其余地方都透明。
- 不管哪一种，屏幕亮的那一块在哪，都写进 `screen`。

### 对话框：`talk-box`

- 这张图会被拉宽、拉高。四个角不变形，中间拉长。
- 花纹都放在四个角和边上，中间要干净，能看清字。
- 从哪里开始算「中间」，写在 `talk.inset`。

### 光圈：`fx-ring`

- 一个正圆的光圈，圆心在图的正中，中间透明。
- 边缘慢慢淡出去，碰到图边以前就要全透明。

### 入职界面的底图：`onboard-bg`

- 东家给新人挑长相、挑声音的那一页铺在它上面。没有这一张，那一页用圆桌自带的。
- 和 `table-bg` 一样大、一样不透明，画风跟这套主题走。
- 中间要放候选的图和按钮：画面中间别画太花，留出一块安静的地方。

## theme.json：东西摆在哪

位置都写成底图的比例，0 到 1。左上角是 `[0, 0]`，右下角是 `[1, 1]`。横的量按宽算，竖的量按高算。

### 必须写的

| 名字 | 是什么 | 怎么写 |
|---|---|---|
| `size` | 底图的大小 | 只能是 `[3072, 1728]` |
| `rim` | 桌沿：桌子上边那条线，人从这里被挡住 | 两个点以上，每个点 `[横, 竖]`，都是 0 到 1，从左到右 |
| `span` | 座位区：人的中心不出这个范围 | `[左, 右]`，0 到 1，左比右小 |
| `head` | 人的头放在他那格的哪里 | `[横, 竖]`，0 到 1，按那一格算。没有特别的理由就用 `[0.5, 0.18]` |
| `one` | 只坐一排时怎么摆 | `height` 一个人的图有多高，0.01 到 1；`top` 图的上边在哪，0 到 1；`spacing` 两个人的中心隔多远，0.01 到 1 |
| `two` | 坐两排时前排怎么摆 | 和 `one` 一样三个数，再加下面两个 |
| `two.back` | 后排是前排的多大 | 0.1 到 1 |
| `two.haze` | 后排蒙的一层雾，看着更远 | `[红, 绿, 蓝, 浓淡]`，前三个 0 到 255，最后一个 0 到 1 |

`two.back` 和 `two.haze` 也一定要写，不写不收。

### 可以不写的

不写就照 app 自带的样子。

| 名字 | 是什么 | 怎么写 |
|---|---|---|
| `wood` | 木头桌面从哪开始。桌沿后面还有窗台之类的东西时才用 | 和 `rim` 一样 |
| `light` | 打在人身上的光和桌上的影子 | 一组数，见下面 |
| `sit` | 圆桌坐法时，桌沿挡在前排的人身高的哪里 | 0.3 到 1，不写是 0.8 |
| `near` | 最靠边的前排比正中的大多少倍 | 1 到 1.3，不写是 1.06 |
| `screen` | 电视亮的那一块 | `[左, 上, 宽, 高]`，0 到 1。宽和高都大于 0.01，不能出底图。没有电视就不写 |
| `screens` | 后排的人不坐着，改成墙上的一排屏幕时怎么摆 | 四个都要写：`top` 0 到 0.5，`height` 0.02 到 0.5，`aspect` 宽是高的几倍，0.3 到 2，`gap` 间隔是宽的几倍，0 到 1 |
| `docs.paper` | 三张图里，纸各在哪一块 | 三项，每项 `[左, 上, 右, 下]`，按那张小图算，0 到 1，左小于右，上小于下 |
| `docs.width` | 一张纸有多宽，按一个人的图宽算 | 0.05 到 1，不写是 0.2625，正好像一张 A4 |
| `talk.fill` | 对话框的底色 | `#RRGGBB`，要半透明就写 `#RRGGBBAA` |
| `talk.line` | 对话框的边线颜色 | 同上 |
| `talk.ink` | 对话框的字色 | 同上。和底色要分得开 |
| `talk.inset` | `talk-box` 图里可以拉长的中间那块 | `[左, 上, 右, 下]`，按那张图算，0 到 1，左小于右，上小于下 |
| `fx.ring` | 光圈有多亮 | 0 到 1 |
| `fx.link` | Host 之间连线有多亮 | 0 到 1 |

另外，`v` 写 `1`，`name` 写这套主题的名字。整份配置最多 64 KB。

### light 里有什么

**要写就写全。** 除了 `shadow`，少一项，整组光都不起作用。不想打光就写 `{"on": false}`。
少了哪一项，交上来时会告诉你。`shadow` 里面的数不查，自己多看一眼。

- `on`：开不开。
- `white`、`lift_tint`、`sun_gain`、`back_tint`：各是红、绿、蓝三个倍数，1 是不变。依次管整体冷暖、暗处的颜色、左上来的阳光、右下的背光。
- `shadow_lift`：暗处提亮多少，0 是不提。
- `gamma`、`contrast`、`saturation`：中间调、对比、鲜艳，1 是不变。
- `sun_mix`、`sun_wash`、`back_mix`：阳光、泛白、背光各有多重，0 是没有。
- `rim_strength`、`rim_color`：人边上那圈亮边有多亮，什么颜色（三个 0 到 255 的数）。
- `shadow`：人落在桌上的影子。`on` 开关，`color` 颜色，`opacity` 浓淡（0 到 1），`blur` 多糊，`reach` 伸多长，`shear` 往旁边斜多少，`squash` 压多扁，`contact` 贴着桌沿那一条深影有多宽。

## 一份完整的 theme.json

这就是现在这套的数。桌子的位置没变，就整份照抄，只改 `name`。

```json
{
  "v": 1,
  "name": "我的房间",
  "size": [3072, 1728],
  "rim": [[0, 0.736], [0.25, 0.654], [0.5, 0.635], [0.75, 0.654], [1, 0.736]],
  "wood": [
    [0, 0.736], [0.05, 0.72], [0.1, 0.711], [0.15, 0.701], [0.2, 0.685], [0.25, 0.674], [0.3, 0.667],
    [0.35, 0.659], [0.4, 0.646], [0.45, 0.636], [0.55, 0.636], [0.6, 0.64], [0.7, 0.648], [0.75, 0.657],
    [0.8, 0.668], [0.85, 0.677], [0.9, 0.695], [0.95, 0.712], [1, 0.736]
  ],
  "span": [0.12, 0.88],
  "head": [0.5, 0.18],
  "one": { "height": 0.579, "top": 0.194, "spacing": 0.16 },
  "two": { "height": 0.519, "top": 0.25, "spacing": 0.13, "back": 0.74, "haze": [168, 198, 228, 0.06] },
  "light": {
    "on": true,
    "white": [1, 1, 1.01],
    "shadow_lift": 0.04,
    "lift_tint": [1, 1, 1],
    "gamma": 1,
    "contrast": 1,
    "saturation": 1,
    "sun_gain": [1.04, 1.03, 1],
    "sun_mix": 0.35,
    "sun_wash": 0.04,
    "back_tint": [0.93, 0.96, 1],
    "back_mix": 0.25,
    "rim_strength": 0.28,
    "rim_color": [235, 242, 255],
    "shadow": {
      "on": true, "color": [60, 45, 38], "opacity": 0.36, "blur": 14,
      "reach": 80, "shear": 0.3, "squash": 0.28, "contact": 36
    }
  },
  "sit": 0.8,
  "near": 1.06,
  "screen": [0.0599, 0.0301, 0.306, 0.2176],
  "docs": {
    "paper": [[0.176, 0.475, 0.812, 0.963], [0.176, 0.412, 0.887, 0.963], [0.176, 0.328, 0.953, 0.963]],
    "width": 0.2625
  },
  "talk": { "fill": "#100D0AFB", "line": "#FFFFFF29", "ink": "#F2ECE2" },
  "fx": { "ring": 1, "link": 1 }
}
```

换了底图，这几样要重新量：

- **`rim`**：在 `table-fg` 里量。横着取 0、0.25、0.5、0.75、1 五处，从上往下找第一个不透明的点，竖的位置除以 1728。桌边弯得厉害就多取几处。
- **`wood`**：`table-fg` 的最上面就是木头桌面，就把这一项删掉。
- **`screen`**：量电视亮的那一块。没有电视就删掉。

## 给画图 AI 的提示词

把 `<…>` 换成你要的。画图工具大多给不了透明底，也给不了准确的大小。所以先画在纯色底上，再抠图、放大、裁到上面写的大小。

**底图 `table-bg`**

```text
A wide 16:9 view of <the room, e.g. a sunlit loft with tall windows>, seen from the near side of a big round table.
- The table fills the full width at the bottom of the picture. Its far edge is a gentle arch: about 63% down from the top at the centre, about 74% down at the left and right ends.
- Behind the table, between 15% and 40% down from the top, keep it bright, soft and simple: people will be placed there.
- Main light from the upper left.
- <optional: a wide wall-mounted TV in the upper left, screen facing us, screen dark and empty>
- Style: <your style, e.g. chunky 3D cartoon, matte materials, no outlines>.
No people, no chairs on the far side, no text, no logos, no watermark.
```

**前景 `table-fg`**：不用画。让 AI 从底图里抠：

```text
From table-bg.png make table-fg.png, the same size (3072x1728). Keep only the table and what stands on it, pixel for pixel in the same place. Everything else fully transparent. Clean, soft edge along the far rim; no halo of the background. Do not redraw the table.
```

**椅子 `table-chair`**

```text
The back of one empty chair, <material and style matching the room>, seen from directly behind, at the bottom centre of a wide 16:9 picture, cut off by the bottom edge. Light from the upper left. Plain flat <green> background to be cut out. No person, no text, no shadow on the background.
```

**桌上的纸 `docs-1`、`docs-2`、`docs-3`**

```text
<One sheet / Two overlapping sheets / Three overlapping sheets> of white paper lying on a table, seen from a low angle from the near side, wide 8:5 picture. Same sheet size, same angle and same bottom edge in all three pictures; only the stack grows. Faint grey lines instead of words. Light from the upper left. Plain flat <green> background to be cut out. No readable text, no table.
```

**电视外框 `tv-frame`**

```text
Only the frame of a wide wall-mounted TV, <material and style matching the room>, seen straight on. The screen area is one flat <green> rectangle, to be cut out. Plain flat <green> background around the frame, to be cut out too. No text, no logo, no stand.
```

抠好以后，把它放进一张 3072×1728 的透明图里，放在电视该在的位置。

**对话框 `talk-box`**

```text
An empty rectangular panel frame, 3:1, <material and style matching the room>, seen straight on. Ornament only in the four corners and along the thin border; the straight parts of the border are plain, so that they can be stretched. The inside is one flat dark colour. Plain flat <green> background to be cut out. No text, no buttons.
```

**光圈 `fx-ring`**

```text
A soft glowing ring, a perfect circle in the centre of a square picture, <colour>. Empty in the middle. The glow fades out completely before it reaches the edges. Pure black background. No text, no sparks.
```

黑底的光圈转成透明底时，按亮度算透明：越黑越透明。

## 交给 AI 的话

把这一段连同这份规范一起给它：

```text
读 theme-spec.md，照它给我做一套圆桌主题。我想要：<一句话说清你要的样子>。
只换这几块：<比如 table-bg、table-fg；要整套就写「全部」>。
每张图画完，查大小对不对，要透明底的查是不是真透明。换了底图就重新量 rim、screen。
做好放进一个空目录，运行 rapp rt theme submit <目录> --name <名字>。只换几块时加上 --base <号>。
它说哪里不合规范，就改到收下为止。不要替我运行 save、keep、use、rm。
```

## 交上去，换上

谁都能做的：

- `rapp rt theme ls`：看有哪些，在用哪一套。
- `rapp rt theme submit <目录> --name <名字>`：交一套候选。名字最多 40 个字。最多同时有 12 套候选。
- `rapp rt theme get <号> --to <目录>`：取下来看，或者拿来改。

只有你能做的，在你自己的终端里运行：

- `rapp rt theme keep <号>`：留下一套候选。
- `rapp rt theme use <号>`：换上。候选要先留下才能换上。
- `rapp rt theme use --default`：换回自带的那套。
- `rapp rt theme rm <号>`：删掉。正在用的删不掉，先换成别的。
- `rapp rt theme save <目录> --name <名字> --use`：自己做的直接存，存好就换上。

候选和留下的，一共最多 40 套。

## 图能不能用

交上来的图要是你有权用的。不要照着别人的作品、商标或真人的脸画。

自带的那套图只许在 rApp 里用，不能拿去别处，也不能单独再发。
