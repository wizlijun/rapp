# 新人：怎么换成你自己的

还没有自己形象的 Host，都用同一个「新人」的样子。你可以换成自己的。

新人也是样板。每位 Host 的状态图都照它来：几种状态、多大、站在哪、文件怎么写。

这份规范给你看，也给你的 AI（Codex、Claude Code 等）看。让它先读完全文再动手。

## 一个目录里放什么

- `character.json`：说明，见下面。
- 四张状态图：`idle.png`、`work.png`、`report.png`、`wait.png`。
- 可以再加四张蒙版，放在 `tint/` 里，和状态图同名。

规矩：

- **每张图都是 1536×2048，竖的，透明底。**
- **PNG 和 WebP 都收。** 存进去时都转成 WebP。
- **一张图最多 16 MB。转成 WebP 以后，合计最多 2 MB。** 蒙版也算在内。超了就不收，会告诉你超了多少。
- **四种状态一张都不能少。**
- **蒙版要么四张都有，要么都没有。**

## 四种状态

| 名字 | 什么时候用 | 画什么 |
|---|---|---|
| `idle` | 闲着 | 手放松，平静地看着你 |
| `work` | 在干活 | 低头忙手里的事，手上有东西 |
| `report` | 有话跟你说 | 看着你，抬手，像正要开口 |
| `wait` | 等你拿主意 | 看着你，摊手或举手，像在等回答 |

- **四张是同一个人。** 脸、发型、衣服、颜色都一样，只有动作和表情变。
- **一眼就分得开。** 圆桌上的人很小，靠动作分，别只改表情。圆桌自己的检查要求两张图之间至少有 5% 的地方不一样。

## 站在哪

四张要对得齐，不然换状态时人会跳。

- 画到大腿，下面被画布的底边切掉。底边那一带不能空着。桌子会挡住人的下半身。
- 人在正中，正面朝前。
- 头顶在画布高的 8% 左右。四张之间最多差 2%。
- 画布最下面那一带，人的左右中线四张之间最多差 2%。抬手没关系，身子别挪。
- 手和手里的东西都不能出画布。
- 光从左上方来，柔和一点。圆桌还会再打一层光。
- 不要画桌子、椅子、地面和影子。

对齐和 5% 这几条，`rapp rt recruit submit` 不查，要自己看。Mac 上有 `rapp-roundtable` 命令的，可以先运行 `rapp-roundtable check <目录>`，它会查。它只看 PNG，每张不超过 4 MB。

## 蒙版：给衣服上 Host 的颜色

每位 Host 有自己的颜色。蒙版告诉圆桌，把颜色涂在哪一块。现在的新人涂的是胸前那张空白访客牌。

- 和状态图一样大，灰度。
- 要上色的地方亮，带着原来的明暗；别处全黑。
- 每张蒙版对着自己那张状态图画，位置要对准。
- 状态图里那一块画成浅灰或白的，上色才干净。
- 不要蒙版，就谁都不上色。

## character.json

```json
{
  "v": 1,
  "kind": "stills",
  "name": "新人",
  "color": "#8A8A8A",
  "states": { "idle": "idle.png", "work": "work.png", "report": "report.png", "wait": "wait.png" },
  "clips": {},
  "framing": { "x": 0.5, "y": 0.188, "scale": 1.0 },
  "expressions": {},
  "source": {
    "made_by": "谁画的",
    "made_at": "2026-12-31",
    "tools": ["用了什么工具"],
    "prompt": "用的提示词",
    "rights": "图从哪来，谁有权用"
  }
}
```

- `kind`：只能写 `stills`，就是四张不会动的图。
- `name`：名字，不能空着。
- `color`：主色，写成 `#RRGGBB`。
- `states`：四种状态各是哪个文件。文件和 `character.json` 放在同一个目录。交 WebP 就写 `.webp`。存进去以后，名字统一成 `idle.webp` 这样。
- `framing`：脸在画布的哪里。`x`、`y` 是脸的中心，0 到 1；`y` 大约是头顶的位置加 0.105。`scale` 是放大几倍，0.1 到 4，一般写 1。
- `source`：来历。`rights`（图从哪来，谁有权用）一定要写，不写不收。别的不查，但请写上，以后要重画用得着。
- `light`：可以不写。这个人打光要和别人不一样时才用，写法和主题的 `light` 一样，见 `theme-spec.md`。只写要改的那几项。
- 整份最多 64 KB。

## 给画图 AI 的提示词

先画一张定下这个人，再拿它当参考图，画四种状态。`<…>` 换成你要的。

**定下这个人**

```text
One original character, waist-up to mid-thigh, facing us, on a tall 3:4 picture.
- Who: <e.g. an ordinary young person in a plain grey hooded jacket, with a blank white visitor badge on the chest>.
- Style: <your style, e.g. chunky 3D cartoon, matte materials, no outlines>.
- Centred. Top of the head about 8% down from the top edge. The body is cut off at mid-thigh by the bottom edge.
- Soft light from the upper left. Both hands fully inside the picture, five fingers each.
Plain flat <green> background to be cut out. No text, no logo, no chair, no table, no shadow on the background.
```

**四种状态**：每次只换 `Pose` 那一行。

```text
The same character as in the reference picture: same face, hair, clothes, colours, size and position. Only the pose and expression change.
Pose: <one of the four lines below>
Keep the head at the same height and the hips in the same place. Same light, same flat <green> background. No text, no table, no chair.
```

```text
idle:   relaxed, arms resting, calm friendly look at us.
work:   head bent, busy with <a small tool or tablet> held in both hands, eyes on it.
report: looking at us, one hand raised with an open palm, about to speak.
wait:   looking at us, both hands open to the sides at chest height, eyebrows up, waiting for an answer.
```

**蒙版**：不用画。让 AI 从状态图里做：

```text
For each of idle, work, report and wait make tint/<state>.png, the same size (1536x2048), greyscale. Where <the visitor badge> is, copy its brightness from the picture, so its folds and shading stay; everywhere else pure black. Fingers or things in front of it are black too.
```

## 交给 AI 的话

```text
读 recruit-spec.md，照它给我画一个新人。我想要：<一句话说清是个什么样的人>。
四张图画完，抠成透明底，放大裁到 1536×2048，把头顶和身子对齐，再量 framing 写进 character.json。
查每张的大小，查是不是真透明，查四张是不是同一个人。
做好放进一个空目录，运行 rapp rt recruit submit <目录> --name <名字>。
它说哪里不合规范，就改到收下为止。不要替我运行 save、keep、use、rm。
```

## 交上去，换上

谁都能做的：

- `rapp rt recruit ls`：看有哪些，在用哪一个。
- `rapp rt recruit submit <目录> --name <名字>`：交一个候选。名字最多 40 个字。最多同时有 12 个候选。
- 只改了其中一张：加上 `--base <原来那个的号>`，目录里只放改了的那张，文件名用 `idle.png` 这样的标准名字。别的照原来那个。

只有你能做的，在你自己的终端里运行：

- `rapp rt recruit keep <号>`：留下一个候选。
- `rapp rt recruit use <号>`：换上。候选要先留下才能换上。
- `rapp rt recruit use --default`：换回自带的新人。
- `rapp rt recruit rm <号>`：删掉。正在用的删不掉，先换成别的。
- `rapp rt recruit save <目录> --name <名字> --use`：自己做的直接存，存好就换上。

候选和留下的，一共最多 40 个。

## 图能不能用

交上来的图要是你有权用的。不要照着别人的角色、商标或真人的脸画。

自带的新人只许在 rApp 里用，不能拿去别处，也不能单独再发。
