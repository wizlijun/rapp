# 汇报位置：手机、Pad、Mac 把所在位置交给中心服务（设计）

日期：2026-12-14 · 状态：用户已确认（2026-12-14）

## 0. 用户的要求（2026-12-14，原话）

> 在手机或PAD这种没有服务的rApp端，增加一个汇报地理位置POS的功能，默认关闭。当锁屏时，也不工作。功能是这样的，当用户在全局设置中开启这个汇报位置的功能后。定期获取iOS、macos或安卓、windows、omarchy的地理位置接口，如果取不到就报错，如果取到了就在每次用户操作卡片时触发一下，频率不要太高，例如30分钟内变化不会很大的。 目的是为了汇报用户的位置，可以参考一下 ~/git/note.md的 pos插件代码中需要上传的数据内容。并且如果没有变化，不用重复传。传上去的数据写到center的全局pos log中，以时间、终端id、位置的方式按序列持续保存。

用户随后定的：

- **做哪些端**：iOS、安卓（手机和 Pad）+ macOS。Windows、omarchy 这次不做。
- **怎么算变了**：有地名就比地名（同 note.md pos-log）；反查不出地名就比坐标，挪了 200 米以上才算变。
- **何时取**：只在点卡片时取（和打开开关那一刻），不做定时器。
- **怎么报错**：设置行变红写原因 + 同一原因只弹一次提示条。

## 1. 一句话

开关默认关。打开后，用户在前台点卡片时顺带取一次位置（30 分钟最多一次），和上次交的比，变了才交给中心服务；中心服务把它追加进一份全局位置日志（时间、设备 id、位置），按收到的顺序一直保存。

## 2. 现状（代码）

- **中心服务**：`services/center/`，内置能力一块一个前缀（`/<name>/v1/…`），加一块就是 `services/center/src/builtin.rs` 的 `table` 里加一行。输入历史 `inputs`（`services/center/src/inputs/`，接口 `services/center/api/inputs.md`）已经是「只追加、按月一个 ndjson、全局递增 `seq`、不自动删」的做法，位置日志照它来。
- **设备 id**：每台 9 位数字（`data.deviceId()`），中心服务的 `devices` 能把 id 翻成名字。
- **app 连中心服务**：`CenterPart`（如 `gui/lib/state/inputs_sync.dart` 的 `InputsSync`）管连上、`store` 变化、补交。手机/Pad 经 hub 端口表找到中心服务，Mac 经 `local/state.json`。
- **全局设置**：Pad 和 Mac 有「全局设置」（`gui/lib/pages/global_sections.dart`）；手机没有，手机的设置在 `gui/lib/phone/settings_page.dart`。
- **锁**：应用锁 `gui/lib/app_lock/app_lock.dart`；Mac 的系统锁屏已能感知（`gui/macos/Runner/MainFlutterWindow.swift` → `gui/lib/ui/main_state.dart`）。
- **定位**：三端都还没申请过定位权限；`pubspec.yaml` 没有定位相关的插件。安卓 `minSdk = 34`。
- **note.md pos-log**（`~/git/note.md/plugins-src/pos-log/`）交的内容：国家、省、市、POI（`areasOfInterest[0]`，没有用 `name`），拼成 `国家-省-市 POI`（空段省略）；行末附经纬度，5 位小数。去重只比地名串，不比坐标（GPS 每次都抖）。

## 3. 目标、不做、反目标

目标：
- iOS、安卓（手机、Pad）、macOS 上，开关打开后，用户点卡片时顺带记位置，变了才交。
- 中心服务有一份所有设备共用的位置日志，只追加、一直保留。
- 取不到位置时，用户看得到为什么、知道怎么办。

不做：
- Windows、omarchy（及其他 Linux）。
- 后台定位、定时器定位：不点卡片就不取。不申请「始终允许」。
- 地图、轨迹、历史查看页面；手动清理页面（日志先一直留着，清理以后再说）。
- 开关跨设备同步：每台各开各的（定位权限本来就是每台各给）。

反目标（做了也算失败）：
- 锁屏时、应用锁锁着时、app 在后台时取了位置。
- 位置没变也一遍遍地交。
- 点卡片因为取位置变慢。
- 取不到时一直弹窗打扰。
- 经纬度出现在中心服务或 app 的日志里。

## 4. 考虑过的做法

存哪里：
- **A. 中心服务新内置能力 `pos`，照 `inputs` 的只追加按月文件**（选这个）：语义独立，以后加查看、清理不牵连别的。
- B. 塞进 `inputs` 当一种记录：输入历史页会读到它，清理输入历史会连带删掉位置。不选。
- C. 写进 `state` 的设备状态：只有「最新位置」，不是日志。不选。

取位置用什么：
- **自己写原生通道**（选这个）：iOS 和 macOS 共用一份 Swift（CoreLocation + CLGeocoder），安卓用系统 `LocationManager` + `Geocoder`。项目现有的原生能力都是自己的通道（`ios_channel.dart`、`android_channel.dart`）。
- 用 Flutter 插件 geolocator/geocoding：安卓默认走谷歌服务的定位，没有谷歌服务的手机（如 HONOR）取不到；还多两个依赖。不选。

## 5. 用户看到的

### 5.1 开关在哪

- Pad、Mac：「全局设置」里加一行「汇报位置」开关。
- 手机：手机设置页加同样一行（手机没有「全局设置」）。
- 默认关。存在本机，不同步。

```
汇报位置                                    [ 关 ]
打开后，你点卡片时顺带记下所在位置，交给中心服务。30 分钟最多记一次，没挪地方不重复交。
```

### 5.2 开关下面那一行（状态）

开着时，说明文字换成最近一次的结果：

| 情况 | 显示 |
| --- | --- |
| 还没取过 | 点一下卡片就会记下位置 |
| 取到、交了 | 14:30 记下：中国-湖北-武汉 光谷软件园 |
| 取到、没变 | 14:30 看过，还在：中国-湖北-武汉 光谷软件园 |
| 只取到坐标 | 14:30 记下：30.50762, 114.41956（查不出地名） |
| 交不上 | 14:30 记下了，还没交给中心服务（攒了 3 条） |
| 中心服务太旧 | 中心服务还不认位置，先升级中心服务 |
| 没给权限 | **取不到位置：没给 rApp 定位权限**　[去设置] |
| 定位服务关着 | **取不到位置：手机的定位服务关着**　[去设置] |
| 超时 | **取不到位置：15 秒没定到，换个地方再试** |

- 「去设置」打开系统设置里 rApp 的定位权限页（iOS `UIApplication.openSettingsURLString`，安卓应用详情页，Mac「隐私与安全性 › 定位服务」）。
- 打开开关的那一刻立刻取一次（系统会弹权限框），结果直接显示在这一行。用户拒了，开关保持开，这行显示「没给权限」。

### 5.3 报错

- 取不到时，这一行变红写原因（上表）。
- 另外弹一次轻提示（SnackBar / 底部提示条）：「位置没取到：<原因>」。**同一个原因只弹一次**，原因变了或中间成功过一次才会再弹。
- 不弹对话框。

## 6. 什么时候取

全部满足才取：

1. 开关开着。
2. 用户「操作了卡片」：单击卡片进会话，或从卡片菜单（⋯ / 长按 / 右键）选了一项。手机首页、Pad、Mac 主窗口的卡片都算。打开开关那一刻也算一次（§5.2）。
3. app 在前台（`AppLifecycleState.resumed`）。
4. 应用锁没锁着。
5. Mac：系统没锁屏（用 `main_state.dart` 已有的锁屏状态）。
6. 节流：距上次**成功取到**不到 30 分钟，不取；距上次**取失败**不到 5 分钟，也不取（防止连点卡片反复失败）。
7. 现在没有正在进行的一次取位。

- 取位在后台做，不等它，卡片照常立刻打开。
- 30 分钟、5 分钟、200 米、15 秒都是常量，不做设置项。
- 锁屏时 app 不在前台、拿不到「使用期间」以外的权限，系统本来也不会给位置；第 3–5 条是再挡一层。

## 7. 取什么

### 7.1 一条记录

```json
{
  "id": "537063009-1765675812000",
  "ts": "2026-12-14T09:30:12+08:00",
  "at": 1765675812000,
  "device": "537063009",
  "os": "ios",
  "place": {"country": "中国", "province": "湖北省", "city": "武汉市", "poi": "光谷软件园"},
  "addr": "中国-湖北省-武汉市 光谷软件园",
  "lat": 30.50762,
  "lon": 114.41956,
  "acc": 65
}
```

- `id` = `<device>-<at>`，重交时中心服务靠它去重。
- `ts` 本机时间带时区（ISO 8601），`at` 同一时刻的毫秒数。
- `os`：`ios` / `android` / `macos`。
- `place` 四段字段名、含义同 pos-log；缺的段是空串。反查不出地名时整个 `place` 和 `addr` 都不带。
- `addr` 照 pos-log `format_address` 拼：`国家-省-市 POI`，空段省略。四段全空视同反查不出。
- `lat`/`lon` 保留 5 位小数（同 pos-log）。`acc` 水平精度，米，取整。

### 7.2 各端怎么取

iOS、macOS（共用一份 Swift）：
- `CLLocationManager`，`requestWhenInUseAuthorization()`，`desiredAccuracy = kCLLocationAccuracyHundredMeters`，`requestLocation()` 取一次，15 秒没回算超时。
- `CLGeocoder.reverseGeocodeLocation`，系统语言；`country` / `administrativeArea` / `locality` / POI = `areasOfInterest?.first ?? name`（同 pos-log）。反查失败不算失败，只是没有地名。
- iOS `Info.plist` 加 `NSLocationWhenInUseUsageDescription`；macOS `Info.plist` 加 `NSLocationUsageDescription` 和 `NSLocationWhenInUseUsageDescription`，`Release.entitlements` / `DebugProfile.entitlements` 加 `com.apple.security.personal-information.location`（hardened runtime 没有它会被直接拒、不弹框，见 Ghostty 授权的教训）。
- 文案：「打开「汇报位置」后，rApp 在你点卡片时记下所在位置，交给你自己的中心服务。」
- 不开后台定位模式。

安卓：
- 权限 `ACCESS_COARSE_LOCATION` + `ACCESS_FINE_LOCATION`，运行时一起申请；用户只给「大致位置」也接受。
- 用系统 `LocationManager.getCurrentLocation`（不用谷歌服务），先 `NETWORK_PROVIDER`，没有或 15 秒内没回再 `GPS_PROVIDER`；都没有就看 `FUSED_PROVIDER`（API 31+，系统自带的那个）。两个都关着 = 「定位服务关着」。
- 地名：`Geocoder.isPresent()` 为真时用 `getFromLocation(lat, lon, 1, listener)`（API 33+）；`countryName` / `adminArea` / `locality` / POI 见 §11。没有 Geocoder（没有谷歌服务的手机常见）就只有坐标。

失败原因（原生侧回给 Dart 的固定码）：`denied`（没给权限）、`off`（定位服务关着）、`timeout`、`error`（其他，带一句原文进本机日志）。

## 8. 怎么算变了

和**本机上一次交出（或排队待交）的那条**比：

- 两条都有 `addr`：`addr` 不同就算变（任一字符，同 pos-log；POI 抖动也算）。
- 有一条没有 `addr`：两点距离（haversine）≥ 200 米算变。
- 本机还没交过任何一条：算变。
- 没变：不交，只更新状态行（「看过，还在」）和「上次成功取到」的时间。
- 不做 pos-log 的「每天第一条无条件写」。
- 「上一条」存本机 `local/pos.json`，开关关了再开不清。换了中心服务（`store` 不同）时清掉，下一次取到的照交。

## 9. 交给中心服务

- 变了的记录先进本机队列 `local/pos.json` 的 `queue`（和 `last`、`store`、状态放在一起，0600，原子写）。
- 连着中心服务、`/v1/routes` 里有 `pos`：按 `at` 从早到晚一次交完（`POST /pos/v1/add`），成功的从队列删掉。
- 连不上：留在队列里，下次连上（`CenterPart` 的重连时机）再交。队列最多 500 条，满了丢最早的。
- 中心服务没有 `pos`（旧版本）：留在队列里，状态行提示升级中心服务。
- 写成一个 `CenterPart`（`PosSync`），和 `InputsSync` 同一套连接、重试。

## 10. 中心服务：内置能力 `pos`

接口文档写在 `services/center/api/pos.md`，样例在 `services/center/api/samples/`，Rust 和 Dart 用同一批样例测。共同规则同同步规格 §7.0（`store`、错误格式、body 上限 2 MiB）。

- `POST /pos/v1/add` `{"records":[…]}`：最多 500 条。每条必须是对象，有字符串 `id`、`ts`，9 位 `device`，数字 `lat`、`lon`；不合格整批 400。已有同 `id` 的跳过（不覆盖）。其余各给一个新的全局递增 `seq`，追加到文件。回 200 `{"seq":<当前最大>,"added":<新加条数>}`。有新加的才推 watch `{"what":"pos.added","seq":n}`（不带内容）。
- `GET /pos/v1/since?seq=<n>&limit=<m>`：同 `inputs`，按 `seq` 升序，默认 1000、最大 5000。回 `{"store","seq","more","records":[{"seq","got","rec"}]}`。给以后的查看页和人工核对用。
- `GET /pos/v1/months`：`{"months":[{"month","count","bytes"}]}`。
- 存：数据目录下 `pos/<YYYY-MM>.ndjson`，一行 `{"seq":n,"got":<收到的 Unix 秒>,"rec":{…原样}}`，只追加，0600；月份按 `rec.ts` 的前 7 个字符，不是这个形状就按收到的时间。`pos/meta.json` 存 `store`。启动时扫一遍重建 `id` 集合和最大 `seq`。一直保留，不自动删。
- 「按序列保存」= 按收到的顺序给 `seq`。离线补交的记录 `ts` 可能比文件里前面的早；要按时间看时按 `ts` 排。
- `/v1/routes` 加 `{"name":"pos","kind":"builtin","v":1}`；`/v1/health` 的 `size` 加 `pos`。
- 中心服务的日志只记条数、设备 id，不记 `place`、`addr`、坐标。

## 11. 安全和隐私

- 位置日志在中心服务上，凡是能连上中心服务的设备都能读（和输入历史一样，按「中继是门」的现行做法）。设置页说明里写清「交给中心服务」。
- 只申请「使用期间」权限。
- app 本机日志只记成功/失败码，不记地名和坐标。

## 12. 兼容

| | 新中心服务 | 旧中心服务（没有 `pos`） |
| --- | --- | --- |
| 新 app | 正常交 | 攒在本机，提示升级中心服务 |
| 旧 app | 不交，什么都不变 | 不变 |

## 13. 测试要求

- 中心服务：add 合格/不合格/同 `id` 重交/超过 500 条/超大 body；`since` 分页；月份文件、重启后 `seq` 和 `id` 集合恢复；坏行只跳过那一行；`size`、`routes`；共享样例。
- Dart：§6 每一条门（假时钟测 30 分钟、5 分钟）；§8 变化判定（地名同/不同、缺地名时 199 米/200 米、首条、换 `store`）；`addr` 拼法用 pos-log 的同一批用例；队列补交顺序、上限、旧中心服务；状态行文字和「同一原因只弹一次」。
- 真机（用户做）：Duo iPhone、HONOR 安卓、Pad、Mac 各一遍——打开开关弹权限框、拒绝后显示原因和「去设置」、点卡片记下、30 分钟内再点不取、没挪地方不交、应用锁锁着不取、中心服务 `pos/` 文件内容对；HONOR 上反查不出地名时只记坐标。

## 14. 分段

1. 中心服务 `pos` + 接口文档、样例。
2. app 公共部分（开关、状态行、节流、变化判定、队列、`PosSync`）+ iOS/macOS 原生。
3. 安卓原生。

三段可以一个分支做完再合并。

## 15. 我定的（不对请改）

- 不在 app 启动时取。
- 取失败后 5 分钟内不再试。
- 拒了权限开关不自动关。
- 没变时不交，不做每天第一条基线。
- 中心服务同 `id` 跳过不覆盖；按收到顺序给 `seq`。
- 本机队列最多 500 条。
- 开关不同步，每台各自开。
- 日志一直保留，清理以后单独做。
- 不用 Flutter 定位插件，自己写原生通道。

## 16. 留给实现者

- 安卓 POI 取哪个字段：`Address.featureName` 常是门牌号，建议「`featureName` 不是纯数字就用它，否则 `thoroughfare`」，真机上看效果再定。
- 卡片「操作」的挂钩点：找卡片单击和卡片菜单的共用入口（`gui/lib/ui/rapp_card.dart`、`gui/lib/ui/card_menu.dart`、手机首页 `_nav.enter`），挂一个 `PosReporter.onCardAction()`，不要每个地方各写一遍。
- 「去设置」在 Mac 上打开的系统设置 URL。

## 17. 确认后要跟着改的文档

- `services/center/api/pos.md`（新）、`services/center/api/routes.md`、`services/center/api/http.md`（health 的 `size`）。
- `tasks/todo.md`：真机检查项。
