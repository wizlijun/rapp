# 安全巡检第 4 期实现计划（sec-patrol-p4）

2026-12-30 · 分支 `feat/sec-patrol-p4`（从 `feat/sec-patrol-p3` 5236cb878 拉）· 规格 `docs/superpowers/specs/2026-12-28-rapp-security-patrol-design.md` §6.5、§7、§11 Q1（B）。

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:test-driven-development。每块先写会失败的测试，再写代码。

**目标：** 东家能在电脑上的 rApp 里直接吊销自家的一台设备；手机不行；Windows 上认得出 IPC 的调用方进程；安卓安全巡检有自己的通知通道，app 被杀期间新出的「高」下次补一次提醒。

**不做：** 地区（Q3 A）、运营者视角（Q5 A）、手机上的「交给 Host」。

---

## 设计要点

### 1. 中继认「电脑类设备」（规格没写怎么认，这里定）

- `register` 多一个可选字段 `kind`：`"computer"` 或 `"phone"`。rapp-service 一律报 `computer`；hub 在 iOS / Android 上报 `phone`，别处报 `computer`（桌面上的 hub 本来就不 register）。
- 中继把第一次报来的 `kind` 记进设备记录（`devices.json` 的 `kind`），同时记下这一刻（`kind_at`，RFC 3339 UTC），**以后再报什么都不改**。搬家（用别家的钥匙入网）时 `kind`、`kind_at` 跟着走。所以手机一旦报过 `phone`，就算有人拿到它的私钥、改了客户端，也变不成电脑。
- 能发 revoke 的 = 已入网、没吊销、记录里 `kind == computer`、**入网满 72 小时（`enrolled_at`），而且登记成电脑也满 72 小时（`kind_at`）**。没有 `kind_at` 的当不是电脑。
- 72 小时是防这一种冒充：手机里存着本家的入网钥匙（key），偷手机的人把钥匙导出来，用一个新私钥入网、自报 `computer`。新设备入网会马上出一条「高」（L4），东家有 72 小时先把它吊销；这期间它吊销不了任何人。
- 72 小时也从 `kind_at` 算，是防另一种：升级前就入网、一直没报过 kind 的设备（比如一直没 register 的手机），被人拿私钥抢先报 `computer`，也要再等 72 小时，这期间东家看得到、来得及先吊销它。
- 老客户端 register 不带 `kind`：记录里没有 kind，发 revoke 被拒（`not a computer`）。电脑升级到这一版以后，下一次 register 就记成 `computer`。
- 新中继在 enroll 回复的 features 里多 `"revoke"`、`"kind"`。客户端带 `kind` 的 register 被老中继回 `bad request`（`deny_unknown_fields`）时，去掉 `kind` 再发一次，并记住这个中继不认 kind。

**还能冒充的（报告里照实写）：**
1. 升级前就入网、还没用新版连过新中继的手机（记录里没有 kind）：拿到它私钥的人可以抢先报 `computer`，但要等满 72 小时才能吊销别人，而且每天最多 3 台。手机升级后第一次连上就堵住。
2. 拿到某台电脑私钥的人：本来就等于拿到那台电脑。
3. 拿到入网钥匙、入网满 72 小时都没被发现的设备。

### 2. 中继的 revoke 请求

`{"op":"revoke","target":"<编号|指纹或前缀 8~64 位>"}`，只在发起方本家里找：

| 情况 | 回答 |
|---|---|
| 没入网 | `not enrolled`（现有） |
| 发起方不是电脑（没 kind、是 phone、入网不满 72 小时、登记成电脑不满 72 小时） | `not a computer` |
| 找不到（包括别家的） | `unknown device`（不分「没有」和「别家的」，不漏信息） |
| 前缀配上不止一台 | `ambiguous` |
| 是自己 | `own device` |
| 已经吊销 | `{"ok":true,"changed":false,"fp":…}` |
| 吊销了 | `{"ok":true,"changed":true,"fp":…}` |
| 每台每分钟超过 5 次 | `limit`（审计 `revoke_per_min`） |
| 这台 24 小时里已经吊销成了 3 台（只数 `changed:true`；内存里记，中继重启从头算；找到目标以后、真吊销之前判断，已吊销过的不占名额） | `limit`（审计 `revoke_per_day`） |
| 老中继 | `bad request` → 客户端说「中继还没升级」 |

每天 3 台是防一台被人控制的电脑一口气吊销全家。

吊销走现有的 `Shared::revoke`：断开那台（关闭码 2）、给本家其他连接推新的 revoked 名单；本家审计 `revoke` 多写 `by`（发起方 fp）、`from`（发起方地址）、`via: "device"`。

### 3. 设备端

- **IPC `sec_revoke {target}`**：进 `OWNER_ONLY`（Host 沙箱读不到 owner.token）；外部风险卡片照 `origin::gate` 拒。service 把 target（编号、指纹前缀，或者名字：按 `sec::known` 的名字表换成编号）交给中继。回 `{ok, changed, fp}` 或 `{ok:false, error:<码>, msg:<中文>}`，码：`old_relay`、`no_relay`、`not_computer`、`own_device`、`unknown_device`、`ambiguous`、`limit`、`failed`。
- 没有一条设备 → 设备的请求能触发吊销：只有本机 IPC。
- **吊销名单**：service 和 hub 收到 `revoked` 推送时，把名单存下来（service：`local/relay-revoked.json`；hub：home 下同名文件）。hub 的主机列表里，fp 在名单里的主机带 `revoked: true`；GUI 设备列表显示「已吊销」。
- **CLI**：`rapp sec revoke <设备> [--yes] [--json]`：要 owner.token；终端里先问「吊销 <设备>？吊销以后它要重新添加才能再用 [y/N]」，`--yes` 跳过；不在终端又没 `--yes` 就拒。
- **GUI**：「吊销这台」只在电脑上（`SecSource.canSwitch`，有本机 service）出确认框：说清吊销后那台要重新添加；确认才发本机 service 的 `sec_revoke`（不管汇总是不是在别的电脑上）。手机上照旧弹说明，多一句「到电脑上的 rApp 里吊销」。

### 4. Windows 认 IPC 的进程

`origin::tcp_pid` 在 Windows 上用 `GetExtendedTcpTable(TCP_TABLE_OWNER_PID_CONNECTIONS)` 找本地端口是 peer、远端端口是 ipc 的那一行，拿 `dwOwningPid`（排除本进程）。这样 sec crew / sec note 在 Windows 上走通。Windows 交叉 clippy 干净，打包到 `/Users/bruce/rapp/agent/250068177/crew/sec-patrol-p4-win/`。

### 5. 安卓

- Kotlin 里新开通知通道 `sec`（「安全巡检」），安全巡检的本地提醒走它，系统设置里能单独关。
- hub 把上次弹过的「高」件数存进 home 下的文件；hub 起来第一次读到的件数比存的多就补一次提醒（app 在前台不弹、安静时段照旧）。

---

## 任务

1. **wire**：`Req::Revoke{target}`、`Register.kind`（`DeviceKind`），线格式测试。
2. **relay store**：`Device.kind`，`set_kind` 只在空时写；`Registry` 在本家里按编号或前缀找设备。测试：第一次的 kind 不变。
3. **relay server**：`register` 记 kind；`revoke` 请求；限流；审计 `by`；features。测试（`relay/tests/revoke.rs`）：电脑吊销同家一台 → 那台被断开、别的收到新名单、审计有 by；手机（kind phone）被拒；没 kind 被拒；入网不满 72 小时被拒；入网很久但刚登记成电脑被拒、`kind_at` 满 72 小时才行；吊销自己被拒；别家的 fp / 编号 → unknown device；前缀两台 → ambiguous；一分钟 6 次 → limit；第 4 台 → limit，已吊销的重复请求不占名额。
4. **conn**：`RelayConn::register` 带 kind 并在 `bad request` 时退回；`RelayConn::revoke`；`Outbound::revoke`。测试：对一个不认识 kind 的假中继能退回。
5. **service**：register 报 computer；`sec_revoke` IPC；存吊销名单。测试：没 owner token 被拒；老中继 → old_relay；名字换编号。
6. **hub**：register 报 kind；存吊销名单；主机列表带 revoked。
7. **CLI**：`rapp sec revoke`。测试：不在终端没 --yes 被拒、--json。
8. **GUI**：确认框、手机说明、设备列表「已吊销」、三种语言。测试：不确认不发；手机上没有发的按钮。截图深浅各一张（确认框、手机说明）。
9. **Windows**：`tcp_pid`；交叉 clippy；打包。
10. **安卓**：通知通道；hub 存件数补提醒；build-android debug。
11. **验收**：规格第 10 节和吊销相关的条目，加上：手机发 revoke 被中继拒；不确认不发；吊销自己被拒；别家的 fp 吊销不了；老中继如实说。全量门禁、报告。

## 和规格的差别

- **怎么认电脑**：规格只说「只有电脑能发」。这里定成：register 时报 `kind`，中继记第一次的值（带 `kind_at`），以后不改；能发 revoke 的要 `kind == computer`，入网和登记成电脑都满 72 小时，每台每天最多吊销成功 3 台。见「设计要点 1、2」。
- **本机确认**：GUI 是确认框；CLI 是终端里问 y/N，`--yes` 跳过，不在终端又没 `--yes` 就拒。
- **sec_revoke 不进安全事件账**，只写 service 日志一行（fp8、结果）：账里的事件会被基线学成「平常」。
- **吊销名单**：service 存 `local/relay-revoked.json`（本机吊销成功马上并进去，不等推送），`sec_status` 带 `revoked`；hub 存 home 下 `relay-revoked.json`，变了就推一次 hosts，主机带 `revoked: true`。设备列表只加「已吊销」标记，没加按钮（规格 §7.5）。
- **发现里的「怎么办」**：L1（不认得的）、A3、L4、L8、A2 的吊销说法改成先在电脑上点「吊销这台」或 `rapp sec revoke <指纹前 8 位>`，最后才是中继管理员。手机上的说明照旧给 `rapp-relay revoke` 命令，再加一句到电脑上做。
- **中继的拒绝不写审计**（只有超限写 `limit`）：手机发 revoke 本身是个好信号，留给以后的规则。
- **安卓**：通道名照现有两个通道从 Dart 传（ARB `pushChannelSec`），没放 strings.xml；没有 `sec-notified.json` 时照旧只记不弹（第一次装不把历史全弹）。
- **Windows**：只查 IPv4 的表（IPC 只听 127.0.0.1）。
