# 手机系统推送（push）设计

日期：2026-12-27（写于 12-26 晚）｜分支 `feat/push`｜状态：**规格待森·太一看过**，看过再写计划、动代码。

清单第 1 条（GTM-1）：和竞品比 rApp 最大的短板。Happy、Omnara、Moshi、Claude Code 自带的 Remote Control、Antigravity Mobile 都能在有活等批时推到手机；rApp 现在不开 app 就不知道有事（官网、README 也写着「暂无手机系统推送」）。公开讨论里直接点名要它的：gemini-cli#22559「等确认时向手机发推送」、claude-code#15922「离开电脑时收到审批弹窗通知」、Zenn ccpocket 一文「每次要审批都要开 Mac 太麻烦」。

标「【我定的】」的是替东家定的，森·太一看过可以改。

## 1. 要解决的问题

有一件事进了「需要你」（某个会话停下来等你批命令、等你回答、等你登录、等你批计划），而手机上的 rApp 没开着：

- 手机锁屏上弹一条通知：「有 1 件事等你」（英文 "Something needs you"）。
- 点通知：打开 rApp，解锁应用锁（开了的话），直接落到那张卡片。
- 通知里不带命令原文、会话名、设备名、项目名。苹果、推送网关都只看到「有几件」和一段只有这台手机解得开的密文。

## 2. 现在是怎么做的（读代码得到）

- 状态源头：终端 worker（`rust/term/src/pty/ps.rs`）把会话标成 `blocked`，`kind` 是 permission / question / auth / plan；新问题 `seq` 加一。
- 手机：内嵌 hub（`rust/hub/src/terms.rs`）对每台在线设备开一个 `watch_terms`，Dart 的 `MainState._allNeeds()` 把 `blocked` 的会话拼成「需要你」，另加中心服务 `state.needs` 里手机没直接看着的设备。卡片 id 是 `term\n<设备 id>\n<会话 id>`，跳卡片走 `MainState.goToNeed` → `openOrSwitch`。
- 切后台：`MainState.enterBackground` 停同步、关掉所有会话（iOS 借 `beginBackgroundTask` 最多 4 秒）。之后手机什么都收不到。
- 没有任何通知代码：iOS 没有 `UIBackgroundModes`、没有 entitlements、没有 App 扩展；安卓没有前台服务、没有 `POST_NOTIFICATIONS`；没有 APNs、FCM、深链。
- 中心服务（`services/center`）汇总了所有设备的 needs（`store.rs` `needs()` / `note_needs`），但它**默认不开**，而且只监听 127.0.0.1、不对外发请求。
- 中继只认设备指纹和 id，不知道哪台是手机，也没有 HTTP 接口。
- 钥匙：一个用户所有设备共用一把中继 key（16 字节根），手机和电脑之间是 TLS + 这把 key 派生的 hello 证明。没有「每台手机一把」的共享密钥。

## 3. 做法总览

```
iPhone ──①设备令牌──▶ 推送网关（rApp 官方，拿着 Apple 推送密钥）──②推送票──▶ iPhone
iPhone ──③推送票 + 这台手机的推送钥匙（走现有加密连接）──▶ 每台被控端 rapp-service
被控端：会话进了「需要你」，30 秒后还没人管 ──④{票, 件数, 密文}──▶ 网关 ──⑤──▶ APNs ──▶ 锁屏
点通知 ──▶ rApp 拿密文给 hub 解开 ──▶ 设备 id + 会话 id ──▶ goToNeed
安卓（第一期）：不走网关。「后台提醒」开着时，前台服务让 hub 继续看着各台设备，自己弹本地通知。
```

## 4. iOS：APNs

- 只能用 APNs，没有别的办法让 iOS 后台收消息。
- 走 token 认证（.p8 密钥 + Key ID + Team ID），不走证书：一把密钥管所有 app、不过期。
- 环境：TestFlight / App Store 包走正式环境（api.push.apple.com），`scripts/build-ios.sh device` 直接装的走沙盒（api.sandbox.push.apple.com）。手机注册时带上自己是哪个环境。
- 要加 `aps-environment` entitlement。**东家在开发者后台给 App ID 打开 Push Notifications 之前，加了它签名就过不去**，所以 Swift 代码先进、entitlement 最后一个提交单独加（§12 第 1 步做完以后）。
- 不加 Notification Service Extension（第一期）：通知文字用 `loc-key`，由 app 自己的本地化字符串显示，网关和苹果都看不到字【我定的】。第二期可以加扩展，在手机上解密后显示「CC001 上的 Claude Code 等你批」。

## 5. 安卓：第一期用「后台提醒」，不接厂商推送

查到的门槛（第三方云厂商文档转述，未见各家官方原文；计划阶段东家要的话再逐家核实）：

| 通道 | 要企业开发者账号 | 正式通知栏推送要上架该家商店 |
|---|---|---|
| FCM | Firebase 项目（Google 账号） | 否；但国内安卓大多没有 Google 服务，收不到 |
| 华为 Push Kit | 是 | 否（不要求上架） |
| 荣耀 | 是 | 没查到 |
| 小米 | 是 | **是** |
| OPPO / 一加 | 是 | **是**（或走「不上架申请」，限政府类、企业内部 IM） |
| vivo | 是 | **是**（未上架只能给测试机发） |

rApp 的安卓包现在从官网下 APK，不在任何一家商店里。所以【我定的】：

- **第一期：「后台提醒」**。设置里一个开关，默认关；打开时：
  - 要通知权限（安卓 13+ 的 `POST_NOTIFICATIONS`）。
  - 起一个前台服务（常驻通知一条：「rApp 在替你看着 N 台电脑」），类型 `specialUse`（不在 Play 上架，不用过 Play 的声明审查）。
  - 切后台时会话照关，但 hub 对各台设备的 `watch_terms` 不断；出现新的「需要你」就弹本地通知，规则和 §7 一样，点通知落到卡片。
  - 国内 ROM 会杀后台：打开开关时给一页一次性的指引，带用户去「自启动」「后台运行」「电池不限制」（按厂商给对应的系统设置入口，ColorOS、MagicOS、HyperOS 先做）。
  - 代价：耗电比厂商推送多。开关说明里写清楚。
- **退路**：后台提醒被系统杀了，就和今天一样，开 app 才看得到。设置页显示「后台提醒没在运行」，点一下重开。
- **第二期（要东家注册账号，不在这次做）**：先接华为/荣耀（不要求上架、份额大），再看有 Google 服务的手机接 FCM。小米、OPPO、vivo 等 rApp 上了它们的商店再说。厂商推送也走同一个网关、同一套推送票，被控端不用改。
- 不做 UnifiedPush / ntfy：要用户另装一个 app，国内用户几乎没有【我定的】。

## 6. 推送从哪儿发、谁拿密钥

**密钥只在 rApp 官方的推送网关上，不发给任何用户、任何中继、任何被控端。**【我定的】理由：APNs 密钥能给装了这个 app 的任何一台手机发推送，给出去就收不回来；而用户自己的中继、电脑各式各样，没法保证不泄露。

推送网关：

- 放在官网同一个 Cloudflare Worker 上，路径 `https://rapphub.com/api/push/…`，和 `/api/activate` 一样走 `website/worker.mjs` 分派，代码在 `website/push-api.mjs`【我定的】。理由：已有部署链路、国内能连（客户端检查更新已经在连 rapphub.com）、不多一台服务器。
- 有现成的 Workers 用 APNs 库（`@fivesheepco/cloudflare-apns2`，HTTP/2 + JWT），说明能行，但**没在我们的账号上实测过**。实测不通的退路：同一套接口写成一个 Rust 小程序，放东家的腾讯云 VPS 上，域名仍走 rapphub.com 的子域。
- 没配密钥时（还没做 §12 第 2 步）：`/api/push/*` 一律回 503 `{"error":"push_not_set_up"}`，被控端记一行日志、不重试轰炸。网站照常发版不受影响。
- **网关不存任何东西**，也不需要用户账号：
  - `POST /api/push/v1/ticket` `{"token":"<APNs 设备令牌>","env":"prod|dev","platform":"ios"}` → `{"ticket":"…"}`。推送票 = 网关用自己的密钥 `PUSH_TICKET_SECRET` 对 {令牌, 环境, 签发时间} 做的 AES-GCM 密文。被控端只拿到票，看不到真的设备令牌。
  - `POST /api/push/v1/send` `{"ticket":"…","n":3,"r":"<≤256 字节 base64url>","c":"<合并 id>"}` → `{"ok":true}` / `{"gone":true}`（APNs 说令牌失效）/ `{"error":…}`。
  - 网关自己拼推送内容，调用方只能填 `n`（1–99）、`r`（原样透传，不解读）、`c`（`apns-collapse-id`，同一台被控端的新通知替换旧的）。所以拿到票的人最多能给那台手机发「有 n 件事等你」，发不了别的字。
  - 推送内容固定：`{"aps":{"alert":{"title-loc-key":"PUSH_TITLE","loc-key":"PUSH_NEEDS","loc-args":["3"]},"sound":"default","thread-id":"needs"},"r":"…"}`。
  - 限流：每张票每分钟 6 次、每天 300 次（Cloudflare 的限流绑定），超了回 429【我定的】。
  - 网关看得到：调用方 IP、票（解得出设备令牌）、件数。看不到：命令、会话、设备名、是哪台电脑（`r` 是密文，`c` 是被控端随机生成的）。

**谁来发**：每台被控端的 `rapp-service` 自己发自己的【我定的】。不放中心服务：中心服务默认不开，放那儿等于大部分用户没有推送。代价是两台电脑同时有事会来两条通知（各自合并，最多每台一条）。

**这台手机的推送钥匙**：手机打开推送时生成 32 字节随机钥匙，和推送票一起，经现有的加密连接交给它连得上的每台被控端（新的 op `push_reg`）。被控端存进 `local/push.json`（0600），按手机指纹分条。`r` = 用这把钥匙 AES-GCM 加密的 {设备 id, 会话 id, seq}。只有这台手机解得开，网关和苹果都解不开。用 `ring`（工作区里已有）。

## 7. 什么事推，什么不推

推【我定的】：

- 一个会话进了 `blocked`（等你批命令、等你回答、等你登录、等你批计划），或者 `blocked` 里来了新问题（`seq` 变了）。也就是「需要你」里多了一件。

等一等再推【我定的】：

- 进了「需要你」**30 秒**后还在，才推。在电脑前顺手批掉的，不打扰手机。
- 这台被控端自己的键盘鼠标 **2 分钟**内有人动过（`activity.rs` `quiet_for`），不推：人就在这台电脑前。
- 这台手机此刻正连着这台被控端看着（`watch_terms` 还开着，也就是 app 在前台），不推：app 自己会显示。

不推：

- 用户在「需要你」里点了 ✕ 忽略、或者静音了的会话（手机在 `push_reg` 里把这台设备上静音的会话一起带过去，变了就再发一次）。
- 资源不够、AI 额度这类提醒；会话做完、出错。第一期只推「等你」的事。以后要加「做完也告诉我」再说。
- 同一台被控端对同一台手机，**2 分钟内最多一条**；这期间又多了的，下一条把件数加上（合并 id 不变，替换上一条）。

## 8. 免打扰

- 系统的专注模式 / 勿扰：iOS、安卓都天然生效，不用做。推送用普通级别（不申请 time-sensitive、critical）【我定的】。
- app 里：「全局设置」(Global settings) 加一页「通知」(Notifications)：
  - 「推送通知」开关（iOS）/「后台提醒」开关（安卓），默认关，第一次打开时要系统通知权限。
  - 「安静时段」默认关，打开后默认 23:00–08:00，可改。手机把时段和自己的时区偏移带在 `push_reg` 里，被控端在时段内不推；安卓的本地提醒也照这个时段不弹。
- 关掉开关：手机给每台连得上的被控端发 `push_reg {off}`，被控端删掉这条；连不上的，下次连上再删。网关回 `gone` 时被控端也删掉。

## 9. 点通知以后

- 手机拿到 `r`，交给 hub 用推送钥匙解开，得到设备 id + 会话 id。
- 应用锁开着：先解锁（照现有应用锁），解锁后再跳。
- 跳到那张卡片（`goToNeed`）。那件事已经被别处处理掉了：落到「需要你」列表，不报错。
- 解不开（换了推送钥匙、旧通知）：只打开 app，落到「需要你」列表。
- 打开 app 后清掉锁屏上 rApp 的通知、角标归零（第一期不设角标）【我定的】。

## 10. 不做什么

- 不在锁屏通知上直接「允许/拒绝」：那样绕过应用锁，也要把命令带进推送。底线「危险命令照样问」不碰。
- 推送里不带任何命令原文、会话名、设备名、项目名。
- 不接厂商推送、FCM（第二期，要东家注册账号）。
- 不做 Notification Service Extension（第二期）。
- 不给 macOS、Windows、Linux 控制端做系统通知（它们本来就开着）。
- 网关不存用户数据、不做账号、不做统计。
- 不改中继、不改中心服务。

## 11. 和别的模块的边界

- `rust/push`（新 crate，纯逻辑）：推不推的判断（§7、§8）、`r` 的加解密、`push.json` 读写格式。被控端和手机 hub 都用它，安卓的本地提醒和 iOS 的远程推送走同一套规则。
- `rapp-service`：存手机登记（`push_reg` op）、看会话状态变化、到点调网关。出站 HTTPS 沿用服务里现有的客户端（计划阶段确认用哪一个）。
- `rapp-hub` / `hub-ffi`：转发 `push_reg`；解 `r`；安卓后台提醒在 hub 里判断、经平台通道弹通知。
- Flutter：设置页、权限、点通知后的跳转。iOS 原生：注册 APNs、拿令牌、调网关领票。安卓原生：前台服务、通知渠道、厂商设置入口。
- `website/`：网关代码和测试（假的 APNs），随官网发版。**部署和配密钥是东家 / 发版 session 的事**。
- approve-tier（审批分档）：推送不批任何东西，只叫人；它改的「哪些要问」决定哪些会话进 `blocked`，推送跟着走，不另判断。
- awake（不睡与掉线接回）：电脑睡了就推不了，这是 awake 的事；推送不唤醒电脑。
- public-relay（公共中继）：网关不是中继，不经中继。
- 改了 Rust（服务、hub、新 crate）都要过 Windows 门禁；被控端行为加在协议上，`host-core` 要不要跟着改计划阶段看。

## 12. 要东家做的事（代码做到这之前为止）

1. **打开 App ID 的推送**：developer.apple.com → Certificates, Identifiers & Profiles → Identifiers → `com.rapphub.rapp` → 勾上 Push Notifications → Save。描述文件跟着变，Xcode 自动签名会自己刷新；发版 session 的 TestFlight 上传若用手动描述文件，要重新下载一份。
2. **建一把 APNs 密钥**：同一页 Keys → ＋ → 名字填 `rapp-push` → 勾 Apple Push Notifications service (APNs)，环境选 Sandbox & Production → Continue → Register → **Download**（.p8 只能下一次）。记下 Key ID；Team ID 是 `T5G56DH47L`。.p8 另存一份在别处，丢了要重建、重配。
3. **把密钥配进网关**（不进仓库、不贴进聊天）：在 `website/` 下 `npx cf secret put APNS_KEY_P8`（粘 .p8 全文）、`APNS_KEY_ID`、`APNS_TEAM_ID`，再放一个随机的 `PUSH_TICKET_SECRET`（`openssl rand -base64 32`）。这一步可以交给发版 session 做。
4. 部署官网（发版 session 照常 `npx cf deploy --prebuilt`）。
5. 第二期才要：华为、荣耀开发者企业账号；有 Google 服务的手机要 Firebase 项目。

## 13. 要东家真机看（做完以后）

- iPhone（TestFlight 包）：打开「推送通知」→ 锁屏 → 电脑上让 Claude Code 停下来等批 → 30 秒后锁屏出现「有 1 件事等你」→ 点开，解应用锁，落在那张卡片上。
- 在电脑前 30 秒内批掉：手机不响。电脑上刚动过键盘：手机不响。
- 两台电脑各有一件：两条通知；同一台又多了一件：那条变成「有 2 件事等你」。
- 安静时段内：不响。关掉开关：不响。
- 安卓（ColorOS / MagicOS）：打开「后台提醒」、按指引放开后台 → 锁屏放 30 分钟 → 电脑上让会话等批 → 通知来没来、点了落在哪。

## 14. 第一期的样子（给计划用）

1. `rust/push`：规则 + 加解密 + 格式，纯单元测试。
2. `website/push-api.mjs`：ticket / send，假 APNs 下的测试；没密钥回 503。
3. `rapp-service`：`push_reg` op、`push.json`、状态变化 → 到点调网关；被控端测试用假网关。
4. hub + hub-ffi：转发 `push_reg`、解 `r`。
5. iOS：注册 APNs、领票、点通知跳卡片（entitlement 单独留到最后一个提交，等 §12 第 1 步）。
6. 安卓：后台提醒（前台服务 + 本地通知 + 厂商设置指引）。
7. 设置页「通知」、文案（英文在前）。
