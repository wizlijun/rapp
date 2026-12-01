# 设备 id 作为所有端的唯一标识；设备改名存进中心服务（设计）

日期：2026-12-02。分支：`feat/device-name`。
上游：中心服务 `2026-11-27-rapp-center-design.md`（内置能力的写法 §7），快捷区同步 `2026-11-27-rapp-quick-row-design.md` §10（每台设备各写各的 `usage`，照着它做）。
术语：用户说的 “router” 就是 relay（`2026-11-12-rapp-requirements-feedback.md` U20）。

## 0. 用户的要求与已定的事

### 0.1 原话（2026-12-02）

> 请统筹规划一下，让设备名可以修改，修改后应存入 center 中，在不同的端上能更新看得到。如果没有连上 center 则不更新。注意每个设备的唯一 id 应该是什么

> 现在已经有服务器 id 了，不需要再要一个。

> 只是那些没有 server 的 pad 手机，需要有一个同样的 id。请保持一样的方式生成和发送至 router

> 这个 id 就作为所有端的唯一标识了。

### 0.2 用户定的

- **U1 唯一标识就是现有的设备 id**：`local/service.json` 的 `id`，9 位数字。电脑、手机、pad 所有端都用它，不另造（不用硬件特征、不用证书指纹、不用名字）。
- **U2 没有 service 的端（手机、pad）也用同样的方式生成这个 id，并且同样登记到 relay。**
- **U3 改名存进中心服务，各端看得到；连不上中心服务时不更新**：改名做不了，别的端照用上次知道的名字。

## 1. 现状（代码）

| 东西 | 在哪 | 现在怎样 |
|---|---|---|
| 生成 id | 电脑：rapp-service `Config::load_or_init`（`rust/service/src/config.rs:67`，`rust/net/src/crypto.rs:35` `random_id`）。手机/pad：`ensureDeviceId`（`gui/lib/data_dir.dart:136`，`main_mobile.dart:82` 调） | 两边已经一样：9 位、不以 0 开头、第一次启动随机生成，存 `local/service.json`，之后不变。**这部分不改** |
| 设备密钥 | `local/device.key`、`device.crt`（service `lib.rs:315`、hub `rust/hub/src/lib.rs:224` `Identity::load_or_create`） | 和 id 一样在 `local/` 里；拷 `local/`（`copyLocalIfMissing`）会连密钥一起拷 |
| 登记到 relay | `rust/conn/src/relay.rs:223` `Req::Register{id, lan}`；relay `rust/relay/src/server.rs:533`，id 绑到证书指纹，先到先得，别人再登记回 `id taken`（`store.rs:300`） | 只有 rapp-service 登记。relay 的登记记在盘上，一个指纹只对应一个 id（`server.rs:570`）。手机/pad 的 hub 只在要经 relay 找主机时才拨 relay（按需），只 `connect`，从不 `register`，relay 不知道它们的 id，撞号没人发现 |
| `id taken` | 客户端 | 没有任何地方处理（电脑也没有） |
| 握手里的 id | `rust/conn/src/hello.rs` `send_hello_with` 只发 `name`；hub 用 `Me { id: "" }`（`rust/hub/src/link.rs:231,764`，`rust/conn/src/dial.rs:574,595,651`） | 被控端只知道连进来的叫什么，不知道是哪个 id；`paired.json` 按指纹记，名字是第一次配对时的 |
| 自己的名字 | 电脑：`service.json` 的 `name`，空时取主机名（`config.rs:72`）；启动时抄进 `State`（`rust/service/src/lib.rs:346,495`）。手机：每次启动从系统取（`deviceName()`），交给 hub（`main_ios.dart:27`），写 `devices/<id>/device.json` | 界面没有改名的地方 |
| 名字往外走 | 握手 `hello` 的 `name`；发件箱 `Me.device`（`outbox/mod.rs:157`）；数据目录自动提交署名（`data.rs`）；`devices/<id>/device.json`（`data.rs:377`） | |
| 别台看到的名字 | 控制端 `hosts.json` 的 `name`，只在添加/重新登录时从 welcome 里抄（`link.rs:680,742`） | 改了名别台看不到 |
| 界面取设备名 | `gui/lib/ui/main_state.dart` `deviceName(id)`（`hosts.json` 的名字） | 大多数显示经它。例外：桌面卡片直接用中心服务 `state` 里发件箱报的 `device`（`main_state.dart:2122`，没有就用指纹前 8 位）；手机首页先用 `r['device']`（`phone/home_model.dart:449`）；`main_state.dart:928` 没有 id 时用 `row['device']` |
| 中心服务 | `services/center/`，内置能力表 `src/builtin.rs` `table()`（`state`、`prefs`） | 只听回环、不认证，经端口分享访问 |

## 2. 目标、不做、反目标

目标：

- G1 每个端（电脑、手机、pad）都有一个 id，生成方式相同，都登记到 relay，全网唯一。所有按设备区分的东西（中心服务的名字、使用次数、数据目录的 `devices/<id>/`、`hosts.json`）都以它为键。
- G2 撞号能被发现并自动解决（`id taken`）。
- G3 每个端能给**自己**改名，改完存进中心服务，连着同一个中心服务的各端几秒内看到新名字。
- G4 连不上中心服务（或中心服务太旧）时，改名入口不可用并说明原因；别的端照用上次知道的名字。
- G5 被控端也能知道连进来的是哪个 id，从而显示它在中心服务里的名字。

不做：

- 不在一台设备上给别的设备改名【我定的，§9】。
- 不改 `hosts.json`、`paired.json` 里存的名字：显示时由中心服务的名字盖过。
- 不靠握手里的名字更新别台的显示（那样连不上中心服务也会更新，违反 U3）。
- 不处理旧 app、旧 service：它们照旧显示 `hosts.json` 的名字。
- 不处理“两台共用同一份 `local/`”（id 和密钥都一样）：relay 把它们当成同一台，后连上的顶掉先连上的（`replaced`），不会出现 `id taken`。只在数据目录 README 里提醒“不要把 `local/` 拷到别的电脑上用”【我定的】。

反目标：

- 已有设备升级后 id 变了（只有 relay 明确回 `id taken` 时才换）。
- 电脑上的 GUI（它也带 hub）去登记 id，把 rapp-service 在 relay 上的登记抢走，导致这台电脑连不进来。
- 握手里自称的 id 被当成身份凭证（它只用于显示，§4.3）。
- 改名把中心服务的 `state`、`prefs` 拖慢。

## 3. 考虑过的做法

| 做法 | 结论 |
|---|---|
| **现有随机 id，所有端都登记到 relay** | **采用（U1、U2）** |
| 由硬件特征算 id、另加本机校验字段 | 不用（用户：已经有 id 了，不需要再要一个） |
| 用证书指纹当 id | 不用。密钥一重建就变 |
| 名字放中心服务新的内置能力 `devices` | **采用**【我定的】。名字不是快捷区的设置，不该挤进 `prefs`；以后设备的别的信息也有地方放 |
| 名字放 `prefs`，像 `usage` 一样每台一条 | 不用。`prefs` 的 `store`、`all` 都是给快捷区的 |
| 只靠数据目录 git 里的 `devices/<id>/device.json` 传名字 | 不用。要有 git 远端、一分钟一次、手机上没有 git |

## 4. 设备 id

### 4.1 生成

不改。电脑由 rapp-service、手机/pad 由 `ensureDeviceId` 生成，规则相同（9 位、不以 0 开头、随机、存 `local/service.json`）。两处的规则要有一个共同的测试样例，防止以后改了一边。

### 4.2 登记到 relay

- **谁登记**：每台设备只有一个登记者——有 rapp-service 的设备由 service 登记（今天就是）；没有 service 的设备（iOS、iPadOS、安卓）由内嵌 hub 登记。电脑上 GUI 带的 hub **不登记**。判断用 hub 现有的 `owns_access`（hub 自己管 `service.json` 的就是没有 service 的端，`rust/hub/src/lib.rs`）【我定的】。
- **什么时候**：relay 的登记记在盘上，登记一次就一直占着这个 id，所以手机**不需要常连 relay**【我定的】：
  - hub 每次拨通 relay（今天按需的那些时候）、enroll 之后，顺带 `register(id, lan=[])`；同一个指纹再登记无副作用。
  - 另外，hub 启动（前台）时如果 `local/relay-registered.json`（`{"relay":"<host:port>","id":"<id>"}`）和现在的 relay、id 对不上，就专门拨一次 relay 登记，成功后写这个文件。换了 relay 或换了 id 会再登记一次。
  - 手机在后台不连 relay（安卓规格 §2.3），不变。
- **别人来连这个 id**：relay 可能把对手机 id 的 `connect`/`relay` 转给手机。hub 不提供被控服务，收到这类进来的流就关掉，记一行日志（不记对方地址以外的内容）。
- 没配 relay（只用局域网）的端不登记，id 照用。

### 4.3 握手带上 id

- `hello` 加 `"id":"<本机id>"`。hub 和 service（作为控制端时）都带。读不到 id 时不带这个字段。旧的被控端只读 `name`，多出的字段忽略。
- 被控端（`hello_server`）把它放进 `Greeted`；`paired.json` 的那一条加 `id` 字段（有就更新），接入记录、“正在被接入”卡片按 id 取名字（§6.2）。
- **这个 id 是对方自称的，不验证**：只用于显示名字，不参与互信判断（互信仍按指纹和 key）。

### 4.4 `id taken`

relay 回 `id taken`，说明别的设备（别的指纹）先登记了这个 id。来源：密钥被重建而 `service.json` 留着、两台手机随机撞号（极少）、手工改了 `service.json`。处理【我定的】：

1. 生成新 id，写回 `service.json`（其余字段不动），再登记一次；最多换 3 次，还不行就停下记错。
   - 电脑：rapp-service 写文件，然后**重启自己**生效（不在运行中切换：发件箱、`devices/<id>/`、中心服务 sink 都在用 id）。重启的办法留给实现者（退出让 launchd/systemd/Windows 服务拉起，或自己重新 exec）。
   - 手机/pad：`service.json` 只由 Dart 写（hub 不写，避免两个写入方）。hub 发事件 `{"event":"id_taken"}`；Dart 生成新 id 写进 `service.json`、重启 hub（它会按 §4.2 再登记），QuickSync、输入记录等别的用到 id 的地方下次打开 app 时生效；界面提示“重新打开 app 后生效”。
2. 写 `local/id-changed.json`：`{"from":"<旧>","to":"<新>","at":<unix 秒>}`；日志 `id_regenerated`。
3. 界面「本机」页读到这个文件时显示一行：“设备号和别的设备重复，已换成新的 <新id>。之前添加过这台的设备要重新添加。”带「知道了」，点了删文件。文案留给实现者。
4. 电脑上换了 id 以后：`devices/<新id>/` 由 service 照常写；旧的 `devices/<旧id>/` 属于原来那台，不动。


## 5. 中心服务：内置能力 `devices`

`services/center/src/devices/`，在 `builtin.rs` 的 `table()` 里登记，`/v1/routes` 列为 `{"name":"devices","kind":"builtin","v":1}`。文件 `devices.json`（0600，原子写，坏了改名 `.bad` 只丢这一块，照 `prefs`）。接口写进 `services/center/api/devices.md` 和 `api/samples/devices.ndjson`，Rust 和 Dart 用同一批样例测。

### 5.1 接口

| 接口 | 做什么 |
|---|---|
| `GET /devices/v1/all` | 200 `{"devices":{"<id>":{"name":"…","at":<ms>},…}}`；没有时 `{"devices":{}}` |
| `PUT /devices/v1/name/<id>` | body `{"name":"…","at":<ms>}`。整条替换（不比 `at`：只有那台自己写，§9）。204；记下收到的时间 `put_at` |
| watch | 被接受的 PUT 推 `{"what":"devices.name","id":"<id>","doc":{"name":"…","at":<ms>}}`；名字没变时只更新 `put_at`，不推 |

校验（不过回 400 `{"error":"bad request"}`）：

- `<id>`：9 位数字、不以 0 开头（同 `is_valid_id`）。
- `name`：去掉首尾空白后 1–64 个字符（按 Unicode 标量算），不含控制字符和换行。存去掉空白后的值。
- `at`：非负整数。body 最大 4 KiB（超了 413）。

过期：某个 id 90 天（按服务的时钟，`put_at`）没再被写过就删掉，和 `usage` 一样；删掉不推。别的方法、路径：404/405，照 `prefs.md`。

### 5.2 安全

和中心服务其余部分一样：能进网（持 relay key）就能读写。理论上一台设备能写别人的 id；接受，和“有 key 即互信”一致。日志只记 id 和状态码，不记名字。

## 6. app 一侧

### 6.1 改名（只改自己）

入口：电脑「本机」页设备名那一行；手机/pad 设置页的「本机名字」。

可用条件：连上了中心服务，`/v1/routes` 里有 `devices`，且知道本机 id。不满足时入口变灰，旁边一行字说原因（“没连上中心服务”/“中心服务版本太旧，升级后才能改名”）（U3）。

步骤：

1. 本机先校验（同 §5.1），不合法就在框里提示，不发请求。
2. `PUT /devices/v1/name/<本机id>`。失败（连不上、非 204）：提示“没改成，稍后再试”，**本机什么都不改**。
3. 成功后改本机：
   - 电脑：IPC 新命令 `{"cmd":"set_name","name":"…"}`，rapp-service 写 `service.json` 的 `name`，并让之后的握手、发件箱的 `device`、自动提交署名、`devices/<id>/device.json` 都用新名字。今天 `lib.rs:346,495` 在启动时抄了一份 `name`，要改成现读或一起更新。
   - 手机/pad：`service.json` 加 `name` 字段存用户起的名字；`ensureDeviceId` 和交给 hub 的名字改成“有 `service.json.name` 用它，没有才用系统名字”；运行中的 hub 用新命令 `set_name` 换名字。
   - 本机这步失败：提示一行，不回滚中心服务；下次连上时按 §6.3 以本机为准再写一次。
4. 旧 service 不认 `set_name`：提示“先升级本机的 rApp 服务”。（这时第 2 步已写进中心服务，下次连上会按 §6.3 被本机的旧名字写回。）

### 6.2 显示别的设备的名字

- 新文件 `local/device-names.json`（不进 git）：`{"store":"<中心服务 prefs 的 store>","names":{"<id>":{"name","at"}}}`，上次从中心服务听到的名字。`store` 变了（换了中心服务）就整份换成新服务的。
- `main_state.dart` 的 `deviceName(id)`：缓存里有就用它，没有才用 `hosts.json` 的名字。各处显示都经它。
- 被控端显示连进来的控制端（接入记录、“正在被接入”卡片）：握手带了 id（§4.3）就按 id 查缓存，查不到或没有 id 就用握手里的名字（今天的做法）。
- 连上中心服务：`GET /devices/v1/all` 覆盖缓存；watch 收到 `devices.name` 更新那一条，界面刷新。
- 连不上：照用缓存，不更新（U3）。
- 本机自己的名字以本机 `service.json` 为准，不看缓存。
- 缓存只增、改，**不删**：`GET /devices/v1/all` 里没有的 id（比如在中心服务里过期了）保留上次的名字【我定的】。只有 `store` 变了才整份换。
- 不经 `deviceName(id)` 的那几处（§1：`main_state.dart:2122`、`phone/home_model.dart:449`、`main_state.dart:928`）改成：知道 id 时先查缓存，查不到再用发件箱报的 `device`。发件箱报的名字在 `set_name` 后下一次上报时自己跟上。

### 6.3 每次连上中心服务时

由谁做：有 rapp-service 的设备由 **service** 做（它经发件箱一直连着中心服务；被控的电脑常常没人开 GUI，放在 GUI 里会 90 天过期）；手机/pad 由 app 做【我定的】。

连上（含重连、换服务）后，以及之后每天一次，本机 `PUT` 一次自己现在的名字（`at` = 本机时间）：中心服务换过或丢了数据时补上；刷新 `put_at`，常用的设备不会过期；修好 §6.1 第 3 步失败留下的不一致。名字没变时服务不推，不会每次连上都刷别人的界面。

app 一侧时机和现有 `QuickSync.attach` 一样（`StateLink` 连上并拿到 routes 后），放进一个新的小类（如 `DeviceNames`），不塞进 `QuickSync`；service 一侧挂在它连中心服务的那条路径上（发件箱的 sink）。

## 7. 兼容

| 谁 | 新中心服务 | 旧中心服务（没有 `devices`） |
|---|---|---|
| 新 app | 改名、看名字 | 改名不可用并说明；显示缓存或 `hosts.json` 的名字 |
| 旧 app | 不认识的 watch `what` 忽略（中心服务 G1 已验证）；看不到新名字 | 不变 |

- 旧 relay：`register` 早就有，手机登记不需要升级 relay。
- 旧被控端：忽略 `hello` 里的 `id`。
- 手机 `service.json` 多出的 `name`：只有新版读写。

## 8. 分期

| 期 | 内容 | 验收 |
|---|---|---|
| I1 | §4：手机/pad 的 hub 登记 id（含启动时补登记和 `relay-registered.json`）、拒绝进来的流、`id taken` 处理（service 重启、手机由 Dart 换号并重启 hub）、`id-changed.json` 和提示、`hello` 带 id、`paired.json` 记 id | 只连局域网主机的手机，打开一次 app 后 relay 的设备列表里也有它的 id；两台不同密钥的设备用同一个 id，后到的自动换号并提示；电脑上 GUI 的 hub 不登记 |
| I2 | §5：`devices` 内置能力、api 文档和样例 | Rust 测试过样例；旧路径测试不受影响 |
| I3 | §6：改名入口、`set_name`（service 和 hub）、名字缓存、显示、连上时补写 | 两台电脑 + 一部手机实机：一台改名，另两端几秒内看到；断开中心服务后改名入口变灰；断开期间别台不更新 |

I1、I2 互不依赖；I3 依赖 I2，被控端按 id 显示控制端名字依赖 I1。

## 9. 我定的（不对请改）

1. **只能改自己的名字**。名字也是那台握手、发件箱、自动提交里报出去的，只有它自己能一起改掉；也就没有两台同时改同一个名字的冲突，接口不用 `base`/409。
2. 名字放中心服务新的内置能力 `devices`，不放 `prefs`。
3. 有 service 的设备只由 service 登记，GUI 的 hub 不登记（§4.2）。
4. `id taken` 时自动换号并提示，service 和 hub 一样（§4.4）。
5. `hello` 带 id，只用于显示，不参与互信（§4.3）。
6. 改名先写中心服务，成功了才改本机；本机写失败不回滚，下次连上以本机为准。
7. 名字 1–64 个字符；中心服务里的名字 90 天没被写就过期。
8. 手机不常连 relay：顺路登记 + 启动时没登记过就专门登记一次（§4.2）。
9. 换号重启生效：电脑上 service 重启；手机上 `service.json` 只由 Dart 写，重启 hub，其余下次打开 app 生效（§4.4）。
10. 名字的定期补写由 service 做（有 service 的设备），手机由 app 做；本机名字缓存只增改不删（§6.2、§6.3）。
11. 不处理两台共用同一份 `local/`（同 id 同密钥）（§2）。

## 10. 留给实现者

- hub 拒绝进来的 relay 流的具体位置和写法。
- hub 的 `set_name` 是运行中换，还是重启 hub。
- 改名框、本机页提示的样子和文案（照 CLAUDE.md 写给用户看的规矩）。
- `DeviceNames` 类的确切形状。

## 11. 测试要求

- id 生成：Rust 和 Dart 用同一组样例验证格式规则一致。
- 登记：hub 在 `owns_access` 时登记、否则不登记；重连再登记；收到进来的流就关；`id taken` → 换号、写文件、再登记，最多 3 次。
- `hello`：带 id 和不带 id 都能被新旧被控端接受；`paired.json` 记下 id。
- `devices`：校验边界（64 字符、空白、控制字符、坏 id）、同名不推、90 天过期、坏文件只丢这一块。
- app：缓存的取舍（有缓存/没缓存/换 `store`）、连不上时入口变灰、PUT 失败本机不改、连上时补写、被控端按 id 显示控制端名字。

## 12. 确认后要跟着改的文档

- `services/center/api/http.md`（routes 里加 `devices`）、新的 `api/devices.md`。
- 中心服务设计 §13“以后”一栏补上这一项。
- 数据目录 README 模板（`gui/lib/data_dir.dart`）：`local/` 下多了 `device-names.json`、`id-changed.json`。
- `tasks/todo.md` 加这一项和 I1、I3 的实机检查清单。
