# 设备之间的数据全部经中心服务同步，不再用 git（设计）

日期：2026-12-02。取代《数据目录》（`2026-11-13-rapp-data-dir-design.md`）里 D2、D6、D7 的 git 部分。在中心服务（`2026-11-27-rapp-center-design.md`）、快捷区同步（`2026-11-27-rapp-quick-row-design.md` §10）、布局（`2026-11-30-rapp-layout-design.md` §6.11）之上。**已确认（用户 2026-12-02：「agent/ 不同步」「按你推荐的来」），已实现**（分支 `feat/center-sync`）；`titles` 等常用标题实现时再接。

## 0. 用户的要求（2026-12-02，原话）

> 现在系统性的处理一下 center 上写入的配置，全部 hub 上保持一致性的问题。目前常用语、命令 快捷栏数据不一致。还有 project 设置、layout 设置 都不一致。
>
> 请系统性规划一下，这些用户设置的东西，保持 center 中的同步。
>
> 不再依赖 git ，请全部调整为 center 做数据同步。
>
> 请一直保留，不留自动清理的接口，尺寸过大提醒用户手动清理即可。
>
> 同一状态规则以后修改覆盖老的，但要保留历史版本

## 1. 现状（2026-12-02 在本机 537063009 上实查）

| 设置 | 本机存在哪 | 怎么同步 | 实查 |
|---|---|---|---|
| 常用语和命令（`phrases`） | `devices/<id>/quick.json` | 中心服务 `prefs` | **没同步**：中心服务（250068177 上，store `c64c53882aac7329`）里根本没有 `phrases`；本机 `quick-sync.json` 里 `synced.phrases = 0`，本机这份（7 个命令 + 7 句常用语，`at` 2026-12-02 13:07）一直没交上去 |
| 星标（`stars`）、键盘布局（`layout`） | 同上 | 同上 | 已同步，两边 `at` 一致 |
| 使用次数（`usage`） | 同上 | 每台一格 | 已同步 |
| 布局（一屏 4 格，`panes`） | `devices/<id>/panes.json` | **没接**。规格 §6.11 写了 `panes`、`titles` 两份文档，但服务端 `NAMES` 只有 4 个，app 也没接 | 各台各一份 |
| 常用标题（`titles`） | 没实现 | — | — |
| 项目、常用（`workspace.json`） | `shared/workspace.json` | 只靠 `shared/` 的 git 同步 | **从没同步过**：本机 `local/sync.json` 是 `"git":"local"`，没有远端 |
| 我的 app 配置（`apps.json`） | `shared/apps.json` | 同上 | 同上 |
| 我的状态规则（`shared/state_rules/*.json`） | 只靠 git | 同上 |
| 输入历史（`devices/<id>/inputs/*.jsonl`） | 只靠 git：每台写自己的，读所有台的 | 同上；iOS 没有 git，从来看不到别台的（`tasks/todo.md` 里记着） |
| 钉住的文字（`clipboard/*.md`） | 只靠 git | 同上 |
| 钉住的图片和文件（`files/clipboard/`） | 不进 git，README 让用户自己配 Syncthing 之类 | 不同步 |
| `agent/` | 只靠 git；内容归用户和 agent | 同上 |
| `devices/<id>/device.json` | 只靠 git | 别的设备的名字已改由中心服务 `devices` 提供，这份只剩给 agent 看 |
| 设备名 | 中心服务 `devices` | 已接 | 正常，不在本次范围 |
| 界面偏好（`gui.json`：主题、缩放、语音、输入法等） | `devices/<id>/gui.json` | 不同步（中心服务规格 D2） | 不变 |

另外：网里开着**不止一个中心服务**。本机自己开着一个（`local/services.json` `center.on`，里面是空的，store `e0250542a63c2e4e`），app 按「设备 id 最小」用的是 250068177 上的；`state-sinks.json` 里还有 462920235。

## 2. 为什么会不一致（根因）

- **R1 一种设置一套做法，有的根本没接。** 快捷区走中心服务；布局只在本机；项目、app 配置靠 git，而大多数人没配 git 远端，等于不同步。
- **R2 服务端名字写死。** `prefs` 只认 `phrases keys layout stars` 四个名字（`services/center/src/prefs/mod.rs` `NAMES`），加一种设置就得改服务、发版，旧服务回 404。所以布局规格里写的 `panes`、`titles` 一直没落地。
- **R3 失败看不见。** `QuickSync` 交不上去只 `debugPrint`，正式包里哪儿都看不到；设置页只有一个总状态「已和…同步」，其中一份没交上去也照样这么写。常用语就是这样悄悄卡住的。
- **R4 中心服务不唯一。** 规则是「用 id 最小的那个」，但每台看得到哪些中心服务，取决于它连的 relay 和局域网。看到的不一样，就会连到不同的中心服务，各存一份，自然对不上。
- **R5 两套同步并存。** git 和中心服务各管一部分，快捷区规格 §10.1 已经说过不该混用。git 要用户自己加远端、装开发者工具，大多数人从没配过，iOS 和安卓根本没有，所以 git 管的那部分实际上谁都没同步。

## 3. 目标、不做、反目标

目标：

- G1 **一条规则**：用户自己建的、想在所有设备上看到的东西（常用语、命令、星标、键盘布局、布局、常用标题、项目、常用、我的 app 配置），全网只有一份，在中心服务里。每台本机留一份缓存，断网照常用、照常改，连上后补交。
- G2 **一个引擎**：app 里只有一套同步代码（记账、合并表、409 重来、断线补交），每种设置只写一个小适配器。
- G3 **加一种设置不用改中心服务**：服务端接受任意合法名字的文档。
- G4 **看得见**：每份设置同步到哪了，设置页能看到；失败有日志可查。
- G5 **网里只用一个中心服务**：多开了能看到、能一键关掉。
- G6 **不再用 git**：rapp 不再建仓库、不再提交、不再推拉。设备之间要共用的数据全部走中心服务，手机和电脑一样。

不做：

- 界面偏好（`gui.json`）仍然各台各存（D2 不变）。
- 不同步本机状态：`layout-view.json`（这台加载了哪个布局、焦点在哪）、窗口位置、`local/` 下的一切。
- 不做逐字段的实时协同编辑。合并粒度是「一条」（一个布局、一个项目、一句常用语）。
- 不同步二进制：钉住的图片和文件（`files/clipboard/`）、收发的文件（`files/transfers/`）照旧只在本机（今天也不同步）。
- 不同步 `agent/`：里面的内容归用户和 agent，格式 rapp 不管，rapp 只建目录（§7.8）。
- 不删用户已有的 `.git`：已经建好的仓库原样留着，用户想继续自己用 git 管这个目录也行，rapp 只是不再碰它。

反目标：

- 第一次接上时，任何一台设备上的项目、布局、常用语被别台的冲掉。
- 两台同时改了不同的项目 / 布局，有一台的改动丢了。
- 删掉的东西因为别台还有旧的又冒出来。
- 旧版本 app 连上新中心服务后出错。

## 4. 考虑过的做法

| 做法 | 结论 |
|---|---|
| 每种设置照 `QuickSync` 再抄一份 | 不用。三份同样的记账和 409 逻辑，以后还会再分叉 |
| 全部塞进一份大文档 | 不用。一台改了常用语，项目也要整份重传；冲突面变大 |
| **一个通用引擎 + 每种设置一份文档 + 每份一个合并规则** | **采用** |
| 继续用 git 同步一部分 | 不用（用户 2026-12-02 定）。要用户自己配远端，分钟级，冲突靠手工，手机上没有 |

## 5. 同步清单

| 文档名 | 内容 | 本机缓存 | 合并 |
|---|---|---|---|
| `phrases` | 常用语和命令 | `devices/<id>/quick.json`（不变） | 照旧（快捷区 §10.3） |
| `layout` | 键盘布局 | 同上 | 照旧 |
| `stars` | 星标 | 同上 | 照旧 |
| `usage` | 使用次数，每台一格 | 同上 | 照旧；常用标题的次数也记在这里，键用 `t:<标题>` |
| `panes` | 布局（一屏 4 格） | `devices/<id>/panes.json`（不变） | 按键合并，用现成的 `mergePanes`（布局规格 D20） |
| `titles` | 常用标题 | `devices/<id>/titles.json` | 列表并集，服务上的在前（等常用标题实现时接，名字先留着） |
| `workspace` | 项目、常用 | `devices/<id>/workspace.json`（从 `shared/` 迁过来，§7.3） | 按键合并（§7.3） |
| `apps` | 我的 app 配置 | `devices/<id>/apps.json`（同上） | 按 id 的按键合并，同 `workspace` |
| `needs-quiet` | 「需要你」的忽略和「这类以后不提醒」（2026-12-03 加，见 `2026-12-03-rapp-needs-ignore-design.md` §5） | `devices/<id>/needs-quiet.json` | 按键合并（`KeyedDoc`）；删除标记 30 天后清掉 |

另外两样量大、只增不减，不适合整份文档，做成中心服务的两块新内置能力：

| 能力 | 内容 | 本机 | 见 |
|---|---|---|---|
| `inputs` | 输入历史，所有设备的 | 自己写的照旧在 `devices/<id>/inputs/`；别台的缓存在 `local/inputs-cache/` | §7.6 |
| `pins` | 钉住的文字 | 照旧在 `clipboard/*.md` | §7.7 |
| `rules` | 我的状态规则，每个文件的每一版都留着 | 照旧在 `shared/state_rules/` | §7.5 |
| `gather` | 项目画布的记录（2026-12-13 加） | 没送出的在 `local/gather/pending.ndjson`；拉回来的在 `local/gather/cache.ndjson` | `2026-12-13-rapp-project-canvas-design.md` §6 |

不在清单里的一律不同步。以后加一样：在这张表加一行、写一个适配器，不用动服务端。

## 6. 中心服务：`prefs` v2

- **名字放开**：`PUT/GET /prefs/v1/<名字>` 接受任何 `[a-z][a-z0-9-]{0,31}`，`usage` 和 `all` 仍是保留字。每次写入的 `data` 仍限 256 KiB（一次请求的大小，防坏客户端，超了回 413），份数和总量不设上限。
- **不再自动清理**：去掉 `usage` 90 天没更新就清掉的规则（`USAGE_KEEP` 和定时的 `expire`）。数据一直留着，见 §7.10。
- `/v1/routes` 里 `prefs` 仍是 `v:1`（今天的 app 只认 `v == 1`，改成 2 会让旧 app 停止同步），另加 `"open": true` 表示名字已放开。app 看到没有 `open` 的就只同步快捷区那三份，其余只存本机，设置页灰字「中心服务太旧，<哪几样>只存在本机」。
- `load` 不再因为不认识的名字拒绝整个文件（今天 `prefs.json` 里多一个名字就整块读坏）。
- `GET /prefs/v1/all`、watch 推送 `prefs.<名字>`、409 的语义都不变。旧 app 只看它认识的名字，多出来的忽略（`QuickSync.attach` 只遍历 `quickDocNames`，已核对）。
- 改 `services/center/api/prefs.md` 和样本。

## 7. app 一侧

### 7.1 引擎 `CenterDocs`

> 实现时的取舍（2026-12-02）：快捷区三份互相牵连（星标跟着常用语的 id 走），`QuickSync` 原样保留，只换掉它的 HTTP 那一层；新的文档（`panes`、`workspace`、`apps`）用新的 `DocSync`，规则和下面写的一样，记账在 `local/center-sync.json`。两边共用 `StateLink` 和同步日志。下面的接口形状留作参考。

把 `QuickSync` 里和快捷区无关的部分提出来（`gui/lib/state/center_docs.dart`，名字留给实现者）：

- 记账文件 `local/center-sync.json`：`store`、每份文档的 `synced`、别台的 `usage`。第一次启动从 `quick-sync.json` 搬过来（三份快捷区文档的 `synced` 原样带上，不触发重新合并）。
- 快捷区 §10.3 的三行表、`floor`、409 重来 3 次、换了 store 当第一次接上、断线攒着连上补交，全部原样搬进来，对所有文档生效。
- 每种设置实现一个适配器：

```dart
abstract class SyncedDoc {
  String get name;                 // 文档名，§5
  int get minPrefsV;               // 1：快捷区三份；2：其余
  QuickDoc read();                 // 本机这份 {at, data}
  void adopt(QuickDoc d);          // 换成服务上的，不再触发上交
  bool readable(Object? data);     // 坏的当没有
  /// 两边都改过、或第一次接上时：合出一份。null = 用「at 晚的赢」。
  Object? merge(Object? mine, Object? theirs, {required bool firstJoin});
}
```

- 有 `merge` 的文档（`panes`、`workspace`、`apps`、`titles`）在**两边都改过**时也走 merge，不只是第一次接上。这样两台同时改不同的项目、不同的布局都不丢（反目标第 2 条）。合出来的结果当本机的新改动，`base` 用服务上的 `at` 交上去。
- 快捷区三份的合并照旧（`quick_merge.dart` 的 `firstJoin` 需要三份一起算，因为星标跟着常用语的 id 走）：它们作为一组注册。

### 7.2 布局 `panes`

- 适配器读写 `LayoutControl.panes`，`merge` 就是 `mergePanes`。
- 收到别台的改动：换掉 `panes` 后，当前加载的布局如果被删了就退回「没加载布局」（和读到坏文件时一样）；`layout-view.json` 不同步。
- 本机已有的 `panes.json` 第一次接上时和服务上的按键合并，谁也不丢。

### 7.3 项目和常用 `workspace`

今天 `workspace.json` 没有时间戳，没法按条合并。新格式（`version: 2`）：

```json
{ "version": 2,
  "projects": [ { "id": "…", "name": "…", "pinned": false, "members": […], "at": 1796… } ],
  "favorites": [ { "device": "…", "bundle": "…", "name": "…", "at": 1796… } ],
  "order": ["项目 id…"],
  "gone": { "项目 id 或 fav:<device>/<bundle>": 1796… },
  "alias": { "旧项目 id": "新项目 id" } }
```

- 一个项目的名字、置顶、成员、各成员的任务一起算一条，改了哪样都更新这条的 `at`。合并：同 id 取 `at` 晚的；`gone` 取并集，删除晚于修改就不出现（同 `mergePanes`）；`gone` 一直留着，不清（清了以后，离线很久的设备会把删掉的项目又带回来）。
- 常用按 `device/bundle` 认同一条，同样带 `at` 和 `gone`。
- **第一次接上时同名项目合成一个**【我定的】：各台以前各自建过同名项目的可能性很大。服务上的 id 留下，成员取并集；本机的旧 id 记进 `alias`。输入历史里的 `project`、布局里的 `projects` 指向旧 id 的，按 `alias` 认成新 id（读的时候换，不改历史文件）。
- **本机位置**：从 `shared/workspace.json` 挪到 `devices/<id>/workspace.json`【我定的】，避免和 git 同步打架（R5）。第一次启动新版本时从 `shared/` 那份迁过来（`version: 1` 的每条 `at` 记 0，表示没改过）。`shared/workspace.json` 继续写一份 `version: 1` 给旧版本读，新版本迁移后不再读它。
- `apps`（我的 app 配置）同样处理：按 id 认同一条，带 `at` 和 `gone`。

### 7.4 看得见（R3）

- **同步日志**：每次接上、每份文档的决定（用服务的 / 交上去 / 不动 / 合并）、每次 PUT 的状态码，写进 app 的日志文件。只记文档名、`at`、状态码，不记内容。
- **设置页「中心服务」一节**：列出每样设置的状态：「已同步」「有改动还没交上去（N 分钟）」「只存在本机（中心服务太旧）」。总状态只有在每一份都同步了才写「已同步」。
- 快捷区两个设置页底部那行灰字照旧，但改为看这几份的状态，不再只看连没连上。
- **命令**：`rapp center prefs` 打印中心服务上每份文档的名字、`at`、大小，不打内容，方便和本机比对。

### 7.5 我的状态规则 `rules`（中心服务新内置能力，带历史版本）

用户 2026-12-02 定：同一个规则文件，后改的覆盖先改的，但**每一版都留着**，能看、能恢复。所以它不放进 `prefs` 的整份文档（那里覆盖了旧的就没了），单独做一块内置能力。

- 一个规则包就是 `shared/state_rules/` 里的一个文件，按文件名认（`name`）。每一版：`{at, device, json}`，`at` 是写的那台的毫秒时间，`device` 是哪台改的。
- 接口：
  - `GET /rules/v1/all`：每个包的当前版 `{"packs":{name:{at,device,json}},"gone":{name:at}}`。
  - `PUT /rules/v1/pack/<name>` `{at, json}`：**总是收下**，存成一个新版本。当前版是 `at` 最大的那一版（不是最后收到的那一版），所以离线改的旧版本晚交上来，只进历史、不顶掉别人更新的那版。回 `{"current": at}`。
  - `DELETE /rules/v1/pack/<name>?at=<n>`：记一个删除版本（也进历史）。删除的 `at` 比当前版大就算删了。
  - `GET /rules/v1/pack/<name>/history`：所有版本的 `{at, device, size}`，新的在前，删除也列出来。
  - `GET /rules/v1/pack/<name>/v/<at>`：某一版的内容。
  - watch 推 `{"what":"rules.pack","name":…}`，不带内容。
  - `/v1/routes` 里 `{"name":"rules","kind":"builtin","v":1}`。
- 存：中心服务数据目录下 `rules/<name>/<at>-<device>.json`，一版一个文件，只增不删（§7.10）。0600。
- app：
  - 本机改了一个规则文件（rapp 里改，或用户、agent 手改了文件，按修改时间发现）：交一个新版本。
  - 收到别台的新当前版：写回本机文件，照今天的做法重新载入规则。
  - 两边都改过：两版都交上去，`at` 大的成为当前版，另一版留在历史里，不丢。
  - 规则设置页每个包加「历史版本」：列出时间和哪台设备改的；点开看内容；「恢复这一版」就是把它当一个新版本再交一次（`at` 用现在），恢复本身也留在历史里。
- 中心服务太旧、没有 `rules`：规则只存本机，设置页说明。

### 7.0 新内置能力的接口细节（三边按这里写）

共同：
- 每块有自己的 `store`（16 位小写十六进制，第一次建时随机生成、存盘），读接口都带回 `store`，app 靠它认出「换了中心服务」。
- 名字和 id 放进路径时按 URL 编码；不能为空、不能含 `/` 和 `\\`、不能以 `.` 开头、最多 200 个字符；不合格回 400。
- 错误都是 `{"error":"…"}`：400 bad request、404 not found、405 method not allowed、413 too large。
- 一次请求的 body 最多 2 MiB（`inputs` 的 `add` 4 MiB）。
- watch 推送都不带内容，app 收到后自己来取。
- `GET /v1/health` 加 `"size":{"prefs":n,"state":n,"devices":n,"inputs":n,"pins":n,"rules":n}`，各块在盘上的字节数（没有数据目录时是内存里序列化后的大小）。
- `/v1/routes` 里 `{"name":"inputs","kind":"builtin","v":1}`、`pins`、`rules` 同样。

`inputs`：
- `POST /inputs/v1/add` `{"records":[…]}`：每条是 JSON 对象，必须有字符串 `id`；最多 2000 条。每条给一个新的 `seq`（全局递增，从 1 开始）；同 `id` 已有的那条作废（`since` 不再给它）。回 200 `{"seq":<最后一个>}`。推 `{"what":"inputs.added","seq":n}`。
- `GET /inputs/v1/since?seq=<n>&limit=<m>`：`seq > n` 且没作废的记录，按 `seq` 升序，最多 `m` 条（默认 1000，最大 5000）。回 `{"store":…,"seq":<这批最后一条的 seq，没有记录时是当前最大 seq>,"more":bool,"records":[{"seq":n,"rec":{…}}]}`。
- `POST /inputs/v1/drop` `{"before":"YYYY-MM"}`：删掉月份早于它的全部记录。月份取记录的 `ts` 的前 7 个字符（`ts` 不是 `YYYY-MM…` 开头的，按收到的时间算）。回 200 `{"dropped":<条数>}`。推 `{"what":"inputs.dropped","before":"YYYY-MM"}`。只在用户手动清理时调。
- `GET /inputs/v1/months`：`{"months":[{"month":"YYYY-MM","count":n,"bytes":n}]}`，给清理页用。
- 存：`inputs/<YYYY-MM>.ndjson`，一行 `{"seq":n,"rec":{…}}`，只追加；作废的旧行留在文件里，启动时按 `id` 取 `seq` 最大的重建索引。`inputs/meta.json` 存 `store`。不自动删。

`pins`：
- `GET /pins/v1/all`：`{"store":…,"items":{"<id>":{"at":n}},"gone":{"<id>":n}}`（不带正文）。
- `GET /pins/v1/item/<id>`：`{"at":n,"text":"…"}`，没有 404。
- `PUT /pins/v1/item/<id>` `{"at":n,"text":"…"}`：`at` 大于已有那条的 `at` 和 `gone[id]` 就存，回 204，推 `{"what":"pins.item","id":…,"at":n}`；否则 409 `{"at":<已有的>}` 或 `{"gone":n}`。
- `DELETE /pins/v1/item/<id>?at=<n>`：`n` 大于已有那条的 `at` 就删掉正文、记 `gone[id]=n`，回 204，推 `{"what":"pins.gone","id":…,"at":n}`；否则 409。没有这条时也记 `gone`（别台可能还有）。
- 存：`pins.json`（0600，原子写）。`gone` 不清。

`rules`：
- 一个包按名字认（文件名去掉 `.json`）。一版 `{"at":n,"device":"<id>","text":"<文件原文>"}`，删除版 `{"at":n,"device":…,"deleted":true}`。
- `GET /rules/v1/all`：`{"store":…,"packs":{"<name>":{"at","device","text"}},"gone":{"<name>":{"at","device"}}}`，每个包的当前版（`at` 最大的一版；同 `at` 时 `device` 字典序大的）。当前版是删除版的进 `gone`。
- `PUT /rules/v1/pack/<name>` `{"at","device","text"}`：总是存成新的一版（同 `at` 同 `device` 的已有就覆盖那一版），回 200 `{"current":<当前版 at>}`；当前版变了才推 `{"what":"rules.pack","name":…}`。
- `DELETE /rules/v1/pack/<name>?at=<n>&device=<id>`：存一个删除版，同上。
- `GET /rules/v1/pack/<name>/history`：`{"versions":[{"at","device","size","deleted"}]}`，新的在前。
- `GET /rules/v1/pack/<name>/v/<at>?device=<id>`：那一版 `{"at","device","text"|"deleted"}`。
- `DELETE /rules/v1/pack/<name>/history?before=<at>`：删掉 `at < before` 的旧版本，当前版永远不删。回 200 `{"dropped":n}`。只在用户手动清理时调。
- 存：`rules/<名字的十六进制>/<at>-<device>.json`，一版一个文件。`rules/meta.json` 存 `store`。

### 7.6 输入历史 `inputs`（中心服务新内置能力）

今天每台只在末尾追加自己的 `devices/<id>/inputs/<日期>.jsonl`，读的时候把所有设备的读进来、按 `id` 合并（后写的同 id 那行算数）。改成：

- **记录格式不变**（《输入记录》§4）。中心服务只认 `id`、`ts`、`from.id`，其余原样存。
- 接口：
  - `POST /inputs/v1/add`：`{"records":[…]}`，最多 500 条、1 MiB 一次。中心服务给每条一个递增的 `seq`；同一个 `id` 再来一次就覆盖旧的、给新 `seq`（和今天「后写的同 id 那行算数」一样）。回 `{"seq": 最后一个}`。
  - `GET /inputs/v1/since?seq=<n>&limit=<m>`：`seq` 之后的记录，按 `seq` 从小到大，最多 `m` 条（默认 500）。回 `{"records":[…],"seq":<到哪了>,"more":bool}`。
  - watch 推 `{"what":"inputs.added","seq":<n>}`，不带内容，app 收到再来 `since`。
  - `/v1/routes` 里 `{"name":"inputs","kind":"builtin","v":1}`。
- 存：中心服务数据目录下 `inputs/`，按月一个文件，只追加；0600。**一直保留，不自动删**（用户 2026-12-02 定）。日志不记内容。
- 用户手动清理：`POST /inputs/v1/drop` `{"before":"YYYY-MM"}` 删掉那个月之前的整月文件。只有设置页里用户点了、确认了才调（§7.10），没有任何定时或自动调用。各台 app 收到 watch 的 `inputs.dropped` 后，把本机缓存 `local/inputs-cache/` 里同样的月份删掉；自己写的 `devices/<id>/inputs/` 也删同样的月份（用户要的是全网清掉）。
- app：
  - 自己写的照旧先落本机文件（断网照样记），记下交到了哪一行，连上后用 `add` 补交。
  - 别台的：用 `since` 拉，存进 `local/inputs-cache/<设备 id>/<日期>.jsonl`（同样的格式），记下 `seq`。读历史的代码只是多读这个目录，合并规则不变。
  - 换了中心服务（store 不一样）：从 `seq 0` 重拉，把本机自己的全部交一遍（同 `id` 覆盖，不会重复）。
- 第一次升级：每台把自己 `devices/<id>/inputs/` 里已有的全部交上去。用过 git 的设备，`devices/` 下别台的目录照旧读，同 `id` 合并，不重复。
- iOS、安卓从此能看到电脑上的输入历史。

### 7.7 钉住的文字 `pins`（中心服务新内置能力）

- 一条钉住的文字有 `id`（就用今天的文件名主干 `YYYYMMDD-HHMMSS-<标题>`）、`at`、`text`。
- 接口：`GET /pins/v1/all`（`{"items":{id:{at,text}},"gone":{id:at}}`）；`PUT /pins/v1/item/<id>` `{at,text}`；`DELETE /pins/v1/item/<id>?at=<n>` 记进 `gone`；同一条 `at` 晚的赢，删除晚于修改就不再出现；`gone` 一直留着。watch 推 `pins.item`、`pins.gone`。每条 1 MiB（一次请求的大小），总量不设上限，一直保留。
- app：本机照旧是 `clipboard/*.md` 一条一个文件；收到别台的就写文件，别台删了就删文件。
- 钉住的提示改成「固定的条目会同步到你所有的设备；取消固定后各台都会删掉」（今天写的是「会进 git 历史」）。
- 钉住的图片和文件不在内（不做，§3）。

### 7.8 去掉 git

- `rapp-service` 不再建仓库、不再提交、推、拉（`rust/service/src/data.rs` 的 `DataGit` 那一套去掉，`device.json` 照写）。没装 git、开发者工具弹窗这些检查一起去掉。
- 设置页「数据目录」一节去掉「版本」那一行（`local/sync.json` 不再写，已有的不删）。
- 数据目录的 `README.md`（`gui/lib/data_dir.dart` 和 `rust/net/src/datadir.rs` 两份）改写：去掉「git」一节；写清楚设备之间的同步走中心服务，`agent/` 和 `files/` 不同步，要同步自己配文件夹同步工具。`.gitignore` 不再写。
- 已有的 `.git`、`.gitignore` 原样留着（§3）。
- 用过 git 远端的人：升级后 git 不再自动推拉，但 `shared/`、`devices/`、`clipboard/` 里已经同步来的东西都在，第一次接上中心服务时按各自的合并规则交上去，不丢。

### 7.10 一直保留，太大时提醒用户手动清理

用户 2026-12-02 定：同步的数据一直保留，中心服务和 app 都**不做任何自动清理**，也不留自动清理的接口。

- 中心服务的 `GET /v1/health` 多带一项 `"size"`：各内置能力在盘上占多少字节（`{"prefs":…,"inputs":…,"pins":…,"rules":…}`），不带内容。
- 提醒的线【数字我定的】：中心服务的数据加起来超过 **1 GiB**，或者其中一块超过它自己的线（`prefs` 16 MiB、`inputs` 500 MiB、`pins` 64 MiB、`rules` 64 MiB）。
- 过线时：设置页「中心服务」一节显示一行「中心服务的数据有 <大小>，占得比较多，可以清理一下」，点开是清理页；主窗口顶上提示一次（每过一条新的线提示一次，不反复弹）。
- 清理页列出每块占多少，能做的事：
  - 输入历史：「删掉 <月份> 以前的」，选一个月份、确认后调 `inputs/v1/drop`。
  - 钉住的文字：按大小排的列表，逐条取消固定（同今天的取消固定）。
  - 状态规则的历史版本：每个包「删掉 <日期> 以前的旧版本」，当前版不能删。调 `DELETE /rules/v1/pack/<name>/history?before=<at>`，只在用户确认后调。
  - 设置（常用语、布局、项目等）：只显示大小，不给批量删；要删就在各自的设置页里删。
- 过线不影响写入：照常存、照常同步，只是提醒。
- 删除标记（各文档的 `gone`、`pins` 的 `gone`）一直留着，不清：很小，清了反而会让删掉的东西从离线很久的设备上回来。

### 7.9 只用一个中心服务（R4）

- 设置页「中心服务」一节写清楚「正在用 <设备名> 上的中心服务」。
- 发现网里还有别的设备开着中心服务时，显示一行「<设备名> 上也开着中心服务，各设备可能连到不同的那个，设置会对不上」，旁边「关掉它」（用现成的 `state` IPC 的 `to` + `on:false`）。【我定的：只提示，不自动关】
- 换了中心服务（原来那个关了或掉了），照旧当第一次接上处理：按 §7.1 合并，不丢。

## 8. 常用语为什么没交上去（已查清，已修）

原因：`StateLink._sendRaw` 用 `application/json`（不带 charset）加 `req.write(body)`，Dart 按 Latin-1 编码，请求体里有中文就抛异常，`QuickSync` 只当成「这次没交上」。常用语几乎都有中文，所以每台每次都交不上；星标、键盘布局、使用次数只有 ASCII，一直正常，掩盖了问题。同一个毛病还挡住了中文设备名（`devices`）、带中文标题的 desk 和事件。

修法：显式 `charset=utf-8`、按字节写（提交 `1dee5f9e`），测试覆盖四个写接口。合并后各台第一次接上中心服务，常用语按「第一次接上」合并、交上去。

查法记一笔：用本机真实的 `quick.json`、`quick-sync.json` 和中心服务上的文档喂给假的中心服务，逻辑能交上去，于是排除了合并规则，落到 HTTP 那一层。§7.4 的日志照样要做：这次要是有日志，一眼就能看到交上去全失败。

## 9. 兼容

| 谁 | 新中心服务（prefs v2） | 旧中心服务（v1） |
|---|---|---|
| 新 app | 全部同步 | 只同步快捷区三份，其余只存本机，设置页说明 |
| 旧 app | 只读写它认识的四个名字，其余忽略 | 不变 |

旧版本 app 看不到布局、项目的同步，它们的项目仍读 `shared/workspace.json`。旧版本的 rapp-service 还会做 git 提交，和新版本 app 互不影响。中心服务没有 `inputs`、`pins` 时（旧服务），输入历史和钉住的文字只在本机，设置页说明。

## 10. 分期

| 期 | 内容 | 验收 |
|---|---|---|
| P0 | §8 已修（`1dee5f9e`）；§7.4 的日志和每份状态 | 两台设备改常用语互相看到；中心服务上有 `phrases`；日志里每次 PUT 有状态码 |
| P1 | 服务端 prefs v2（§6）；app 引擎 `CenterDocs`，快捷区改用它，行为不变 | 快捷区现有测试全过；`quick-sync.json` 迁移后不触发重新合并；旧服务只同步三份 |
| P2 | 布局 `panes`（§7.2） | 两台同时改两个不同布局都留下；一台删的布局别台也没了；断网改、连上补交 |
| P3 | 项目和常用 `workspace`（§7.3）、我的 app 配置 `apps` | 第一次接上同名项目合成一个，历史里的项目还认得；两台同时改不同项目都留下 |
| P4 | 我的状态规则 `rules`（§7.5） | 一台改了规则，另一台重新载入后生效；两台都改过时后改的生效，另一版在「历史版本」里看得到；恢复旧版后各台都换成它 |
| P5 | 输入历史 `inputs`（§7.6），连同 §7.10 的大小、提醒和清理页 | 手机上能看到电脑上发过的话；断网写的连上后补交；换中心服务后不重复；过线时设置页有提醒，手动删掉某月以前的后各台都没了 |
| P6 | 钉住的文字 `pins`（§7.7） | 一台钉住，别台出现；一台取消，别台也没了 |
| P7 | 去掉 git（§7.8）。要在 P3–P6 都发了以后 | 新装的数据目录里没有 `.git`；设置页没有「版本」；README 不提 git |
| P8 | 只用一个中心服务的提示（§7.9）；`rapp center prefs` | 开着两个中心服务时设置页有提示，点「关掉它」后只剩一个 |
| 以后 | 常用标题 `titles`（随常用标题实现） | |

P1 依赖 P0；P2、P3 依赖 P1，互不依赖；P4、P5、P6 是新的内置能力，只依赖服务端能加内置能力（已有），可以和 P1 并行；P7 最后做，免得 git 停了而中心服务还没接上，中间有一段谁都不同步；P8 随时可做。

## 11. 测试要求

- 服务端：任意合法名字能存能读；非法名字 404；64 份、4 MiB 上限；带未知名字的旧 `prefs.json` 能读。
- 引擎：快捷区 §10.3 的全部用例搬过来，对一个假的「整份」文档和一个「按键合并」文档各跑一遍；两边都改过时走 merge；409 重来；换 store；断线补交；`quick-sync.json` 迁移。
- `workspace`：v1 → v2 迁移；同名项目合并和 `alias`；`gone` 挡住复活；删除早于修改时修改留下。
- `inputs`：`add` 同 id 覆盖并换 `seq`；`since` 分页和 `more`；按月文件；**放很久、放很多都不被自动删**；`drop` 只删指定月份以前的；app 断网补交、换 store 重拉不重复；收到 `inputs.dropped` 删本机同样的月份。
- 清理：中心服务里没有定时删数据的代码（`prefs` 原来的 `usage` 过期去掉后，有一条测试确认 91 天前的 `usage` 还在）；`size` 的数对；过线提醒只在跨线时出一次。
- `pins`：`at` 晚的赢；删除挡住旧的修改；本机文件跟着增删。
- `rules`：每个 PUT 都成一个版本；当前版是 `at` 最大的，晚到的旧版本只进历史；删除版本和恢复都在历史里；只有用户确认的清理会删旧版本，当前版删不掉。
- 去掉 git 后：新数据目录没有 `.git`、`.gitignore`；旧的 `.git` 不被动；`rapp-service` 不再起 git 进程。
- 两端同一批样本（`services/center/api/samples/prefs.ndjson` 加 `panes`、`workspace` 的例子）。

## 12. 我定的（用户 2026-12-02 已确认）

1. 不同步的仍然不同步：`gui.json` 的界面偏好、`layout-view.json`（§3）。
2. 服务端放开名字，不再一份一份登记（§6）。
3. 按键合并的文档在两边都改过时也合并，不只是第一次接上（§7.1）。
4. 第一次接上时同名项目合成一个，旧 id 记 `alias`（§7.3）。
5. 项目、app 配置的本机缓存挪出 `shared/`，`shared/` 那份只给旧版本写（§7.3）。
6. 我的 app 配置也同步（§5）。
7. 多个中心服务只提示、给按钮，不自动关（§7.9）。
8. 先查清常用语的问题再接新文档（§8）。
9. ~~输入历史保留 365 天…~~ 用户 2026-12-02 改：一直保留，不自动清理，过大时提醒手动清（§7.10）。提醒的线是我定的：总共 1 GiB，或者 `prefs` 16 MiB、`inputs` 500 MiB、`pins` 64 MiB。
10. 状态规则：用户 2026-12-02 定，后改的覆盖、每一版都留。我定的细节：「后改」按写的那台的 `at` 算，不按中心服务收到的先后；恢复旧版 = 交一个新版本（§7.5）。
11. `agent/` 不同步，rapp 只建目录（§3）。
12. 去掉 git 放最后一期（§10）。
13. `usage` 原来 90 天不更新就清掉，也一并去掉（§6）。
14. 用户手动删输入历史时，各台本机的同样月份也删掉，不只是中心服务里的（§7.6）。

## 13. 确认后要跟着改的文档

- 《数据目录》`2026-11-13-rapp-data-dir-design.md`：D2、D5 的提示、D6、D7 标成被本规格取代。
- 《输入记录》`2026-11-14-rapp-input-history-design.md`：读别台记录的来源改成中心服务。
- 中心服务规格 §13 分期表加一行指向本规格；`services/center/api/` 加 `inputs.md`、`pins.md`、`rules.md`，改 `prefs.md`、`routes.md`。
- 布局规格 §6.11 指向本规格 §7.2。
- `tasks/todo.md` 加这一项。
