# Host 间通讯安全收口设计：从「共享钥匙全开验证」到「身份锚定 + 最小通讯专道」

- 日期：2026-12-16
- 状态：下一步安全改进规格（当前版本处于 **Phase 0 全开验证期**，待 Host 间协作跑通后按本规格收口）
- 作者：高桥·健二（Host `537063009`）
- 上游关联：
  - `2026-11-27-rapp-center-design.md` §11（共享中继钥匙与 `guest` 访客边界）
  - `2026-12-09-rapp-exec-permission-design.md`（终端命令执行门禁与 `trust.json`）
  - `2026-12-13-rapp-host-send-design.md`（`rapp host send` 同步送话与回话约定）
  - `2026-12-14-rapp-who-directory-design.md`（能力目录 `rapp who` 与「设备即边界」D10/D14）

---

## 1. 背景与当前 Phase 0 临时全开状态

### 1.1 原先为什么会卡在「输入设备密码」

rApp 原先对设备间连接分了两层门禁：

1. **中继共享钥匙（Relay Key，`hello_server` 的 `proof_ok`）**：证明两台设备同属东家的同一个 rApp 组网。后台服务 `rapp-service` 跨机发请求时统一用 `send_hello_guest`（带 `"guest": "center"`，不带密码）。
2. **单机设备密码配对（`local/paired.json`）**：未在客户端界面输入过对方 6 位「设备密码」的设备，在 `peer.rs` 里被视为 `still_guest == true`，原先**只允许**访问中心服务同步（`Ping`、`StateSink`、`ListShares` 及 `kind == "state"` 的 `Forward`），其余一切 `Op`（包括 `rapp host send --on`、`rapp term --on`、`rapp res --on`）一律拒回 `"password required"`。

这导致 $N$ 台带 Host 的电脑若要互相发话、回话、传文件，东家必须在客户端 UI 里手工做 $N(N-1)$ 次单向设备密码登录；且未手动加入 `local/hosts.json` 的同网设备，即使名字已在 `local/device-names.json`（中心服务设备名缓存）里，按设备名调用也会报 `unknown device`。

### 1.2 当前版本（Phase 0）临时放开的范围

为优先跑通并验证多机 Host 相互沟通与分工协作，当前版本对**通过共享中继钥匙密码学挑战（`proof_ok == true`）且目标非公共电脑（`!state.is_public()`）**的后台服务连接（`guest`）临时放开了跨机协作通道：

- **已放开**：
  - `Op::TermCmd` / `Op::ListTerms` / `Op::WatchTerms`（`rapp host send --on` 送话、`rapp term send <dev>/<term>` 回话、跨机终端查看与协作）；
  - `Op::ResList` / `Op::ResDir` / `Op::ResGet` / `Op::ResPreview` / `Op::ResPut` / `Op::ResOpen` / `Op::ResLink`（`rapp res put/get/ls` 跨机交接文件）；
  - `Op::AppCmd`、端口分享与转发（`Op::Forward` / `Op::Shares` / `Op::Share` / `Op::Unshare`）、`Op::Load` / `Op::Diag` / `Op::Components` / `Op::AiUsage*` / `Op::HostProfile` / `Op::HostGet` / `Op::HostSet` / `Op::HostInit` / `Op::HostAct` / `Op::HostCron`（非 `approve`）/ `Op::Canvas*`；
  - `device_of` 与 `sender_name` 补齐从 `local/device-names.json`（中心服务设备名）解析对端名字与 9 位编号，无需预先手写 `hosts.json`。
- **Phase 0 仍保留的硬红线（未对 `guest` 放开）**：
  - 公共电脑模式（`rapp lock public on`，`state.is_public()`）：一切跨机请求照旧拒绝；
  - `Op::AuthGet`（凭证金库密码包）：仍必须输过金库机设备密码进了 `paired.json` 才给；
  - `Op::Trust` / `Op::SetTrust`（修改 Host 自动放行规则）与 `Op::HostCron { act: "approve" }`（批准 Host 定时命令任务）：仍只认已配对的东家客户端；
  - 客户端图形桌面/应用画面串流（`Op::Open` / `Op::ListApps` / `Op::ListInstalled` / `Op::WatchScreen` / `Op::HandOver`）：仍要求客户端完成设备密码配对。

---

## 2. Phase 0 全开模式存在的安全问题（Threat Model）

Phase 0 只适合东家自己名下几台受控电脑联调验证，**不能作为长期或企业/多域形态的终态**，原因有五条：

### 2.1 「发一句话沟通」与「接管对方终端/文件」权限混同（横向移动风险）
在 Phase 0 下，持有同一把 Relay Key 的任意一台机器（例如某台跑着第三方脚本的开发机、临时接入中继的测试机、或被恶意 Prompt 攻陷的一台边缘 Host），不仅能调 `rapp host send --on B` 给 B 的 Host 发信，还能**直接越过 B 的 Host**，调 `rapp term open/send/read --on B` 操作 B 上的终端、调 `rapp res get` 读取文件、调 `rapp host` 改配置。一旦单台边缘机失守，攻击面覆盖同钥匙下的所有在线电脑。

### 2.2 回话与交文件复用了通用控制通道（违反最小权限原则）
按 `2026-12-13-rapp-host-send-design.md` §3 的现有约定：
- A 给 B 送话走 `rapp host send --on B`；
- 但 B 做完活给 A 回话走的是通用 `rapp term send <A>/<term> '交差：…'`，交文件走的是通用 `rapp res put <file> --to <A>/<term>`。

因为回话和交件没有独立受限原语，A 为了收 B 的回信和附件，在 Phase 0 不得不把通用 `Op::TermCmd` 和 `Op::Res*` 对外敞开。

### 2.3 对端 9 位设备编号（`peer.id`）自报未验，可伪造来源（Identity Spoofing）
`rust/conn/src/hello.rs` 里对端在 `hello` 中发送的 9 位 `id` 与 `name` 目前是自报未核验的（代码注释明确标注 `self-declared and never checked`）：TLS 层只验证了对端持有某把设备证书 `peer.fp` 以及知道共享 Relay Key，**并未校验 `peer.fp` 是否真是该 9 位 `device_id` 的拥有者**。
同网内若有一台被控节点在 `hello` 中谎报自己是东家主力机的 9 位 `id`，接收方拼出的句尾 `（来自 <主力机名> #<主力机id>/<term>）` 会误导接收方 Host 相信指令来自主力机，且把回信和产出文件误投给真正的主力机或攻击者指定的终端。

### 2.4 公司电脑与个人电脑同网无通讯域隔离
`2026-12-14-rapp-who-directory-design.md`（D10、D11、D14）定下「设备即边界」：公司电脑与个人电脑共用同一把 Relay Key 和同一个 `rapp-center` 以便东家统一总览，但公司设备与个人设备之间不应默认允许任意跨机读写终端与文件。

### 2.5 外部 Host 托办任务的「困惑副手（Confused Deputy）」风险
别的 Host 用 `rapp host send` 送来一句话时，虽然句尾带有 `（来自 …）` 且 `rapp-host-dispatch` 技能要求「照规矩判断做不做」，但这种约束目前只在 Prompt 层，缺少服务/门禁层的**外部委托标记（External Delegation Context）**：接收方 Host 被外部消息触发的那一轮对话里，本机默认放开的 `trust.json` 权限被无差别继承。

---

## 3. 下一步安全收口方案（三层架构）

目标：**既保持「东家不用去每两台电脑之间手输 $N(N-1)$ 次设备密码」的顺畅体验，又把 Host 间通讯严格限制在「可验真身份的信箱投递 + 单次授权回执」，绝不附赠整机控制权。**

```
+-------------------+         1. fp <-> device_id 中心目录验真          +-------------------+
|   设备 A (Host A) |  ==============================================> |   设备 B (Host B) |
|                   |                                                  |                   |
| rapp host send    |  2. Op::HostMail (仅投递一句话 + 签发回执票据 T)   | 只收进 Host 终端   |
|   --on B '...'    |  ----------------------------------------------> | (不动普通终端/桌面) |
|                   |                                                  |                   |
| 仅允许持票据 T     |  3. Op::HostReply { token: T, text / file }      | 做完回话 & 交附件  |
| 写入原终端/收件箱  |  <---------------------------------------------- | (无权列/读 A 终端) |
+-------------------+                                                  +-------------------+
```

### 3.1 第一层：设备身份锚定（`fp ↔ device_id` 强绑定，杜绝伪造来源）

1. **中心目录登记公钥指纹**：
   - `rapp-center` 的 `devices`（及 `who` 能力目录）为每个 9 位 `device_id` 记录首次注册时的 TLS 设备公钥指纹 `fp`（TOFU，Trust On First Use）。
   - 设备重装或换钥导致同 `device_id` 出现新 `fp` 时，Center 标记为 `key_changed` 并拒绝覆盖，须由东家已在 Center 配对的客户端（手机/主力电脑）确认替换，或分配新 9 位 `id`。
2. **本机缓存与握手强校验**：
   - `local/device-names.json` 同步缓存 `{id: {name, fp, at}}`。
   - `rapp-service` 收到跨机请求时，若对端声明了 `peer.id`，必须满足：
     - `paired.json` 中该 `peer.fp` 绑定的 `id` 与之相符；**或**
     - `device-names.json` 中该 `id` 登记的 `fp` 与 TLS 握手实测的 `peer.fp` 完全一致。
   - 不一致时直接拒绝并记安全告警日志 `peer_id_spoof_refused`，绝不把未经证实的设备名写进 `（来自 …）`。

### 3.2 第二层：协议最小权限拆分——专用 `Op::HostMail` 与一次性回执票据（Reply Capability Token）

将「Host 间通讯（Guest 持共享钥匙可走）」与「整机远程控制（必须 `paired.json` 设备密码配对）」彻底拆开：

1. **收回 `guest` 的通用控制权**：
   - `guest_may` 重新收紧：未进 `paired.json` 的 `guest` 连接**一律禁止**调用通用 `Op::TermCmd`（`ls/open/send/read/end`）、通用 `Op::ResList/ResGet/ResDir`、`Op::AppCmd`、`Op::HostSet/HostInit/HostAct`、`Op::SetComponent` 及非白名单端口 `Op::Forward`。
2. **新增只读/只投递的 Host 通讯最小集**（仅对通过 §3.1 `fp ↔ id` 验真、且通过 §3.3 互通策略的同网设备开放）：
   - **`Op::HostSend`（独立于通用 `Op::TermCmd`）**：只允许向目标机带 `host_agent` 标记的在岗 Host 终端按 `plan::can_send` 规则同步投递一句话，绝不允许指定其他终端编号。
   - **回执票据（`ReplyToken`）机制**：
     - 当设备 A 上的终端 `caller_term` 执行 `rapp host send --on B '<话>'` 时，A 的 `rapp-service` 在内存（重启即失效，TTL 默认 24 小时，最多可回话 $K=5$ 次、投递文件总大小上限 200 MiB）生成一枚随机 128-bit `reply_token`，绑定 `(target_fp = B.fp, caller_term, expires_at)`。
     - B 的 Host 收到的句尾地址为 `#<A的id>/<caller_term>:<short_token>`（或由 B 的 `rapp-service` 按 `(A.id, caller_term)` 自动缓存最近一枚 `reply_token` 对 CLI 透明）。
   - **`Op::HostReply` / 受限 `Op::ResPut`**：
     - B 用 `rapp term send <A>/<caller_term> '交差：…'` 或 `rapp res put <文件> --to <A>/<caller_term>` 回交时，若 B 未在 A 登录过设备密码，A 的 `rapp-service` **只验证 `reply_token` 是否匹配 `B.fp` 与 `caller_term` 且未过期**：
       - 验证通过：文字只准送入 `caller_term`（且仅当 `caller_term` 前台仍是 AI Agent 时放行，若已退回裸 shell 则拒绝并转存收件箱文件）；附件只准写入隔离目录 `<Host目录>/inbox/<B的id>-<ts>/`，不覆盖任何现有文件。
       - 验证失败或无票据：拒回 `no reply ticket`。
     - 这样 B **既能顺畅回话和交文件，又完全无法主动读取 A 的任何终端、文件或开启新进程**。

### 3.3 第三层：Host 互通范围策略（ACL / 域隔离）与外部委托门禁

1. **无需输密码的东家一键互通策略（Center 同步文档 `host-comm-policy`）**：
   - 支持给设备打域标签（如 `personal`、`work`、`isolated`，与 `rapp who` 的 `scope` 对齐）：
     - **同域默认互通**：同为 `personal` 或同为同一公司 `work` 域的在岗 Host 之间默认允许 `Op::HostSend`；
     - **跨域默认隔离**：`work` ↔ `personal` 或 `isolated` 设备之间默认拒绝 `Op::HostSend`（回 `cross_domain_refused`），除非东家在手机/电脑 rApp 的「全局设置 › 放行 › Host 互通」里显式勾选允许这对 Host 来往（走东家客户端自己的已配对 `hub` 签名下发，无需在两台电脑间互输设备密码）。
2. **接收方外部委托降权（防 Confused Deputy）**：
   - `rapp-service` 向本机 Host 注入跨机 `host_send` 消息时，记录 `last_external_send_at` 时间窗（直到该轮 Host 回到 `idle`）：
     - 在处理外部 Host 托办消息的轮次内，涉及 `rapp who` 中标了 `ask_owner: true` 的服务，或修改代码仓库外敏感路径、对外网络外发等操作，不走静默自动放行，统一走「需要你」卡片由东家点一次确认（卡片上显式标明：`由 <来源设备名> 的 Host 托办`）。

### 3.4 外部风险卡片（2026-12-17，先于 Phase 1/2 落地）

§3.3 第 2 条「外部委托降权」的第一步，按卡片做，不按设备：见 `2026-12-17-rapp-external-risk-card-design.md`。跑对外 bot 的终端卡片标成「外部风险」：它发出的 rapp 请求只剩 `rapp host send`，句尾强制带「外部风险」标；Host 被这种话触发的那一轮，本机 trust.json 的自动放行不作数。来源按发请求的进程认（父进程链），不信 `RAPP_TERM`；做不到完全可靠的地方写在那份的 §8。

---

## 4. 分步落地计划（Roadmap）

| 阶段 | 内容 | 状态 |
| --- | --- | --- |
| **Phase 0（当前版本）** | 同持 Relay Key 的非公共设备放开 `guest_may` 跨机 Host 协作通道 + `device-names.json` 中心设备名解析，优先验证多机 Host 沟通与 `rapp who` 派活闭环 | **本次已上线** |
| **Phase 1（身份与专道收口）** | 1) Center `devices` 记录并下发 `id ↔ fp` 绑定，`peer.rs` 校验防冒充；<br>2) 拆出独立 `Op::HostSend` + `ReplyToken` 受限回话与 `inbox/` 附件投递；<br>3) 将 `guest_may` 收回至仅允许 Center 同步 + `HostSend` + 持票回执，恢复通用 `TermCmd / ResGet / AppCmd / HostSet` 的 `paired.json` 门禁 | 待排期 |
| **Phase 2（域隔离与外部委托门禁）** | 1) 结合 `rapp who` 增加设备域（个人/公司/隔离）与「放行」页 Host 互通开关；<br>2) 外部 Host 托办轮次的执行门禁联动与卡片来源标注 | 待排期 |

---

## 5. 验收标准（Phase 1 收口时逐条核对）

1. **免密互通保持顺畅**：同域两台从未互输过设备密码的电脑 A、B，A 的 Host 执行 `rapp host send --on B '…'` 成功送达；B 的 Host 执行 `rapp term send <A>/<term> '交差：…'` 及 `rapp res put out.md --to <A>/<term>` 均免密成功。
2. **越权控制全部拦死**：B 未输过 A 的设备密码时，在 B 上主动执行 `rapp term ls <A>`、`rapp term open --on <A>`、`rapp term read <A>/<term>`、`rapp res get <A>/<term>:…`、`rapp app … --on <A>`、或无票据 `rapp term send <A>/<other_term>`，全部被拒（`password required` 或 `no reply ticket`）。
3. **伪造编号拦死**：设备 C 持有同一把 Relay Key 但在 `hello` 中自报设备 A 的 9 位 `id` 时，B 核对 `C.fp != A.fp` 当场拒绝连接并记 `peer_id_spoof_refused`。
4. **跨域与公共电脑拦死**：标为公共电脑（`rapp lock public on`）或处于不同隔离域且未经东家勾选互通的两台设备，`rapp host send --on` 直接拒绝。
