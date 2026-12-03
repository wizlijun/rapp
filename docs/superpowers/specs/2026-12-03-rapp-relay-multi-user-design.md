# relay 多用户：服务、服务管理、用户管理三层解耦（设计）

日期：2026-12-03。状态：**已确认**（用户 2026-12-03：「可以」；不确定的地方已逐条确认，见 §0.3）。安全审查见 §22。本文不改代码。

上游：relay 设计 `2026-11-13-rapp-relay-design.md`（下称"relay 规格"），尤其 §6 key、§7 互信、§14 往 SaaS 扩；`2026-11-14-drop-relay1-design.md`；`docker/relay/README.md` 的换 key 流程；官网 `website/`（Cloudflare Worker `rapphub-site`）。
相关：被控端密码 `2026-11-30-rapp-device-password-design.md`；设备 id `2026-12-02-rapp-device-id-and-name-design.md`；中心服务 `2026-11-27-rapp-center-design.md`。

## 0. 用户的要求

### 0.1 原话（2026-12-03，按时间顺序）

> 开始规划一个新的需求，是关于多用户 relay 的
>
> RustDesk Pro 这类给企业级部署的
>
> 管理员只能创建账号，账号必须带邮箱，然后发送接入点和 key 到邮箱，本地不保存任何，管理员也不知道。重置时，也是让已注册用户的 key 失效，然后重新生成 key 发到邮箱中。对应的用户 id、邮箱要和用户的服务端密钥保持关联。
>
> 整个服务器里不存任何原始 key，管理员也没有
>
> 只是管理员 cli 要发邮件时，需要配一个邮箱的授权，我建议是直接使用 gmail 授权，然后通过 api 发邮件。
>
> "多账号体系"这一块应该是用户的管理端，它的所有代码都不应该放在 relay 那一层。
>
> relay 服务器中为了保持它的简洁，以及它里面没有任何跟业务有关、跟用户账号有关的信息，因此那里面只能保存用户 id 的哈希，和一个多用户的 key 的哈希，其他所有的邮箱信息，都应该是在管理员后续自己开发的管理后台那边去做，都不应该在 relay 服务器里面保存和维护。
>
> 我希望这样彻底地把服务、服务管理跟用户管理解耦。
>
> rapprelay-admin 在这个项目里的工程代码只做基本的管理员演示功能。具体流程如下：
> 1. 输入与配置：输入新建用户的邮箱，进行配置引导，实现 Gmail 的连接，跳转到 Gmail 进行认证。
> 2. 凭证与发送：获取认证后保存凭证，即可发送邮件。调用 API 创建邮件哈希作为 ID，并生成随机 Key 和服务端地址，新建邮件直接发给对应的人（该邮件是不留底的）。
> 3. 重复发送与安全提醒：再次重复发送时，如果发现该 ID 已存在，应提示用户已存在并询问是否重置的安全提醒。
> 4. 重置操作：用户点击重置后，应直接发送一封包含吊销值、吊销 Key 和新 Key 的邮件给用户。同时，管理员管理接口需要重置该哈希对应的 Key（哈希是用户唯一的凭证）。
>
> relay 服务如何辨别发过来的这些请求归属于谁呢？不希望用户那边发送任何哈希，因为哈希只有服务器和管理员持有，没有任何人可以看得到。直接拿分发给用户的 key，作为与哈希的唯一对应，用户相关的所有数据都应该存在哈希的目录下。
>
> 在升级完 relay 以后，当前版本存储的目录应该自动改名，增加一个子目录，其哈希应该是 admin 的哈希，直接变成这个样子。
>
> relay 服务这次更新后，与客户端之间的所有 API 版本都不要变化，直接无缝升级服务。
>
> 不确定的请用对话的方式，一条一条地和我确认。
>
> 既然 relay 开了 tcp，那就把 tcp 中继也一起实现了，这个只实现 relay 层和定义好协议。

### 0.2 用户定的（最终）

| # | 决定 |
|---|---|
| U1 | 一套 relay 部署服务一个组织，里面有多个用户 |
| U2 | **每个用户一把自己的 key**。管理员只能开通用户；开通必须带邮箱 |
| U3 | **原始 key 谁都不留**：relay 不存，管理员不知道，管理员本机不保存 |
| U4 | 重置：让这个用户现有的 key **立刻失效**，再给他发一封邮件去拿新 key |
| U5 | relay 里每个用户只有**用户 id（哈希）**和**这个用户 key 的哈希**，不存邮箱、名字和任何账号信息 |
| U6 | 用户 id、邮箱之间的对应关系，由**管理员以后自己开发的管理后台**维护，不在 relay 里 |
| U7 | 多账号体系的代码一行都不进 relay |
| U8 | relay 只提供管理 API，不开网页。管理员用 CLI `rapprelay-admin`；它单独写成脚本，不随版本发布 |
| U9 | 发邮件用 Gmail：管理员给 CLI 做一次 Gmail 授权，CLI **保存凭证**，通过 Gmail API 发信 |
| U10 | 服务、服务管理、用户管理三层彻底解耦 |
| U11 | 本仓库里的 `rapprelay-admin` **只做管理员演示功能**：配置引导和 Gmail 连接、按邮箱开通、已存在时提醒并询问是否重置、重置 |
| U12 | **用户 id = 邮箱的哈希，以 relay 的公钥指纹为盐**（§6）。它是用户在 relay 里唯一的标识 |
| U13 | 发出的邮件**不留底** |
| U14 | 对已存在的邮箱再开通一次：提示"用户已存在"，做安全提醒，问是否重置 |
| U15 | **邮件里不发 key，发一个 24 小时有效、只能用一次的激活链接**。链接里带接入点和激活码 |
| U16 | 用户点链接，打开 `rapphub.com` 上的轻量网页（现有官网的 Cloudflare Worker）。**Worker 生成 key**，显示给用户；**relay 只收 key 的哈希**，从头到尾见不到 key |
| U17 | Worker 只提供界面，调用 relay 管理接口里的**激活接口**，relay 直接受理 |
| U18 | 重置信里**不出现任何和旧 key 有关的东西**（没有旧 key，也没有它的编号），只说之前的 key 已失效，再给新的激活链接 |
| U19 | **设备不发送任何哈希。** relay 凭用户手里的 key 找到对应的用户（§8.2） |
| U20 | **一个用户的所有数据，放在以他的用户 id 命名的目录下**（§8.1） |
| U21 | 升级 relay 时，现有的数据**自动**搬进一个子目录，目录名是**管理员的用户 id**；管理员的用户 id 在升级前用 CLI 算好，填进容器的环境变量，升级时一步到位（§14） |
| U22 | **relay 和客户端之间的所有接口、版本号都不变**，升级 relay 即可，设备无感（§8.8） |
| U23 | relay 既然开了 TCP 端口，**TCP 中继一起做**：这次只做 relay 这一侧，并把协议定义好；设备这一侧以后再接（§8.9）。它是新增的一条路，现有设备走的 QUIC 一个字不改 |

### 0.3 逐条确认的记录（2026-12-03）

| # | 我问的 | 用户的回答 |
|---|---|---|
| 1 | 重置信里的"吊销值、吊销 Key"是不是旧 key 的编号 | 邮件里不发送任何旧的 key |
| 2 | 用户 id 用邮箱哈希会被反查，要不要加盐 | 先说用接入点做盐；我指出接入点会变以后，选 **relay 的公钥指纹** |
| 3 | 管理员哈希什么时候定 | **升级前配好环境变量**，一步到位 |
| 4 | key 留在用户邮箱里的风险 | 先选"接受"，随后被第 5 条推翻 |
| 5 | 不留底要 Gmail 完全访问权限 | **不能直接发 key，改为 24 小时激活码**；给用户一个链接，点击后网页创建 key 返回给用户，需要一个很轻的网页服务 |
| 6 | key 在浏览器还是网页服务里生成 | 网页服务 |
| 7 | 网页服务放在哪 | 用 rapphub.com 下那个轻量的 Worker（用户原话写的是 relayhub.com，我按现有官网 rapphub.com 理解，用户没有纠正） |
| 8 | Worker 够不到 relay 的本机管理接口，怎么接 | Worker 提供界面，调用 relay 管理员接口里的激活 api，relay 直接受理 |
| 9 | 链接里带什么 | 接入点和激活码 |
| 10 | 最终由谁生成 key | **Worker 生成，relay 只收哈希** |

## 1. 一句话和边界

**relay 从"一个 key"变成"多个 key"，每个 key 各自圈出一组互相信任的设备，用户就是这样一组设备。** relay 只知道"这个 key 哈希属于这个用户 id"，不知道用户是谁；key 本身只出现在用户自己的屏幕上。

三层，外加一个激活页：

| 层 | 是什么 | 知道什么 | 不知道什么 | 代码在哪 |
|---|---|---|---|---|
| **服务** | `rapp-relay` | 用户 id、key 哈希、还没用的激活码的哈希；设备的指纹、设备 ID、地址（和现在一样） | 邮箱、名字、原始 key、激活码原文 | `rust/relay/` |
| **服务管理** | relay 的管理 API；`rapprelay-admin`；激活页 | CLI：这一次输入的邮箱、这一次生成的激活码（只在内存里），本机存着 Gmail 凭证。激活页：激活那一刻有 key（只在内存里） | 运行结束后不记任何邮箱、激活码、key | 管理 API 在 `rust/relay/`；CLI 在 `tools/rapprelay-admin/`；激活页在 `website/` |
| **用户管理** | 管理员以后自己开发的管理后台 | 用户列表、邮箱，以及其他想管的东西 | 原始 key | 不在本仓库，本文只定它和下层的接口（§10.5） |

本仓库的 `rapprelay-admin` 只是**管理员演示**（U11）：管理员手输一个邮箱，就能开通、重置；它不保存用户列表，所以也列不出"有哪些用户"，那是管理后台的事。

不做（这一版）：

- 设备这一侧的 TCP 中继（本文只做 relay 这一侧和协议，U23）。
- 跨用户访问：A 用户的设备连 B 用户的设备。不同用户的 key 不同，端到端的互信证明本来就过不去（relay 规格 §7.2）。
- 用户组、设备组、访问规则（RustDesk Pro 的 ACL）；网页控制台；OIDC、LDAP；多节点。
- 用户自助注册、找回 key（找回 = 管理员重置）。
- 管理后台本身。

不能出现的结果（做成了也算失败）：

- relay 的代码、数据卷、日志、审计里出现邮箱、用户名，或者原始 key、激活码原文。
- 任何地方落盘一份原始 key，包括管理员的 Gmail「已发送」、Worker 的日志。
- 邮件里出现 key。
- 一个用户的设备能连到、看到、探测到另一个用户的设备（包括"这个 ID 存不存在"）。
- 现有的个人部署（一个 key）升级后要重新配置，或者原来的设备要重新输 key。
- 现有设备走的 relay 协议有任何变化（新增的请求、回复、错误文本、版本号都算）；设备发送任何哈希。TCP 中继是新增的另一条路，有自己的 ALPN，不算变化（§8.8）。

## 2. 业内做法和本文的取舍

| 产品 | 怎么分层 | 本文取什么 |
|---|---|---|
| RustDesk 开源版 | `hbbs`（ID 和牵线）+ `hbbr`（中转）；一个服务器公钥给所有设备 | 一个接入点加一个 key 的用法（relay 规格 R10 已取） |
| RustDesk Server Pro | 在中转之外另有一个 API 服务和网页控制台：用户、用户组、设备组、访问控制、OIDC/LDAP、审计都在那里，中转本身仍然不认识账号 | **账号放在中转之外**：和 U7 一致。本文更进一步：账号不上服务器，归管理员自己的后台 |
| Tailscale / Headscale | 控制面（账号、ACL、发 key）和数据面（DERP 中转）分开；DERP 只认节点公钥，不认账号 | 中转只认密钥，不认账号 |
| Tailscale 的 auth key、Headscale 的 preauth key | 管理员发一串一次性或可复用的 key，设备凭它入网 | 本文不把 key 本身交给管理员和邮件，改发**一次性激活链接**，key 在用户点开时才生成（和很多 SaaS 的"邀请邮件 → 点链接设密码"同一个模式） |

结论：主流做法都把中转和账号拆开。用户要的更干净一点：**服务器上只有中转，账号完全不上服务器**。代价是用户列表、谁是谁，只有管理后台知道；relay 和 CLI 都只能按邮箱算出 id 去查。

## 3. 现状（代码里的事实）

| 东西 | 在哪 | 现在怎样 |
|---|---|---|
| key | `rust/wire/src/key.rs` | `rapp` 加 52 个字符，内容是 relay 指纹前 16 字节加 16 字节"根"。用 HKDF-SHA-256 从根推出 `join`（标签 `rapp join/1`）和 `trust`（`rapp trust/1`）。测试里钉住了推导结果（`derivation_is_pinned`） |
| relay 存的 | `rust/relay/src/store.rs` | 只有一个 `join_hash`（`SHA-256(join)` 的十六进制，`key.rs` `join_hash`）和 `devices.json`。设备记录 `Device{fp, tenant, id, enrolled_at, revoked, last_seen, stale}` |
| 生成 key | `rust/relay/src/admin.rs:129` | 管理命令 `rapp-relay key` 在命令进程里生成 key、显示一次，只把 `join_hash` 经本机套接字交给服务进程（`set_join`）。**"key 在 relay 服务进程之外生成，relay 只收哈希"这个模式已经有了** |
| 租户 | `server.rs:41`、`audit.rs:17` | 字段到处都有，值写死 `"default"`。`reachable()`（`server.rs:715`）和 `centers` 推送已经按租户过滤 |
| 入网 | `server.rs:799` `try_enroll` | 设备发 `join`；relay 算哈希，和唯一那个比，对上就以 `"default"` 入网 |
| 换 key | `admin.rs` `set_join{rotate:true}` → `rotate_join` + `key_changed` | 全部设备标成 `stale`，全部断开（代码 4，`key changed`）。设备上显示 `⚠ 安全变更：中继换了 key` |
| 隔离的漏洞 | `server.rs` `lookup`、`store.rs:234` `revoked()` | `connect` 先在全表里按 ID 找（`unknown id`），再按租户过滤（`offline`）：别的租户能分辨一个 ID 存不存在。吊销名单 `revoked` 推的是全表 |
| 管理接口 | `admin.rs` | 本机套接字 `<data>/admin.sock`（0600），一行 JSON 请求、一行 JSON 回复。命令：`info`、`set_join`、`devices`、`revoke`、`unbind`、`enroll` |
| 上限 | `config.rs` | `max_devices` 1024，全局 |
| 设备之间的信任 | `rust/conn/src/hello.rs`、`proof.rs`、`paired.rs` | 第一次靠 `trust` 推出的证明，之后靠 `paired.json` 里的指纹；被控端还可以要密码 |
| 官网 | `website/cloudflare.config.ts` | Cloudflare Worker `rapphub-site`，现在只有静态资源，域名 `rapphub.com`、`www.rapphub.com` |

## 4. 目标

- G1 一个 relay 上有多个用户。每个用户一把 key；拿着同一把 key 的设备互相信任，和今天一个人用 relay 完全一样。
- G2 relay 每个用户只有用户 id、key 哈希（激活期间多一个激活码的哈希，用完即删）。
- G3 用户之间彻底隔离：连不上、看不到、探不出。
- G4 管理员输入一个邮箱就能开通；已存在时先提醒、问过再重置。邮件里只有激活链接；key 只在用户点开链接时出现在他自己的屏幕上。
- G5 管理后台以后照着 CLI 的步骤调管理 API（或直接调用 CLI），不用改 relay。
- G6 现在的个人部署和各版本的 app 不受影响；relay 和客户端之间的协议不变。

## 5. 结构

```
 用户管理（管理员自己的后台，以后开发；本仓库里由管理员手输邮箱代替）
   │  只往下传：邮箱
   ▼
 rapprelay-admin（管理员机器上；只存 relay 地址和 Gmail 凭证）
   │  ① 用户 id = HMAC(relay 指纹, 邮箱)      ② 生成激活码
   │  ③ 经 ssh 调管理 API：只交 用户 id、激活码的哈希和封装钥匙、过期时间
   │  ④ 经 Gmail API 发激活信，删掉「已发送」里的副本（不留底）
   ▼
 rapp-relay 管理套接字 ──► rapp-relay：users/<用户 id>/ 里记下"等待激活"

 用户点邮件里的链接
   ▼
 激活页：rapphub.com 的 Worker（显示界面、生成 key）
   │  ⑤ 生成 key，算出 key 哈希
   │  ⑥ 用激活码推出的钥匙把 key 哈希封好，经 TCP 交给 relay 的激活入口
   ▼
 rapp-relay 激活入口（22026/tcp，一行 JSON）：核对、记下 key 哈希、删掉激活码
   │
   ▼  ⑦ Worker 把 key 和接入点显示给用户（只这一次）
 用户把接入点和 key 抄到每台设备上 ──► 设备照旧入网（协议不变）
```

每层只认下一层的接口：

- 服务不知道有 CLI、激活页、后台，它只有一组"用户目录"操作（§8.5）和一个激活入口（§8.6）。
- CLI 不知道后台存了什么，它只接收一个邮箱（§10）。
- 激活页不知道邮箱，只拿到链接里的接入点和激活码（§11）。
- 后台不碰 relay 的数据，只调用 CLI，或者按同样的步骤自己实现（§10.5）。

## 6. 名词和算法

| 名词 | 意思 |
|---|---|
| 邮箱 | 用户的邮箱。用之前先**规范化**：去掉首尾空白，整串转小写 |
| relay 指纹 | relay 公钥的 SHA-256，32 字节（`rapp-relay` 管理命令 `info` 里的 `fp`）。不是秘密，但换域名、换 IP、换端口都不变 |
| 用户 id | `hex(HMAC-SHA256(钥匙 = relay 指纹, 内容 = "rapp user/1" ‖ 0x00 ‖ 规范化邮箱))`，64 个十六进制字符（U12）。同一个邮箱在同一个 relay 上永远是同一个 id；在不同 relay 上不同 |
| 用户目录 | relay 数据卷里的 `users/<用户 id>/`。一个用户在 relay 上的全部东西都在里面（§8.1）。代码里沿用"租户"（tenant）这个词，指的就是它 |
| 激活码 | 32 字节随机数，写成小写 base32（52 个字符）。只出现在激活链接里 |
| 激活 id | `hex(HKDF(激活码, "rapp activate id/1"))`。relay 用它找到是哪一次激活 |
| 封装钥匙 | `HKDF(激活码, "rapp activate seal/1")`，32 字节。Worker 用它把 key 哈希加密后交给 relay（AES-256-GCM），relay 用它解开、同时确认没被改过 |
| key | 和现在同一种格式：`"rapp"` + base32(relay 指纹前 16 字节 ‖ 16 字节的根)，小写，56 个字符 |
| key 哈希 | 和现在同一个算法：`hex(SHA-256(HKDF(根, "rapp join/1")))` |
| 管理员目录 | 升级前那一个 key 和它的设备，升级后搬进的目录，名字是管理员的用户 id（§14） |

为什么沿用现在的 key 格式：设备这边一行都不用改。设备照旧填接入点和 key；relay 按 key 找到它属于哪个用户目录（§8.2）。各版本的 app 都能直接用（G6、U22）。

推导用的 HKDF 都和 `key.rs` 一样：HKDF-SHA-256，盐为空，输出 32 字节。

## 7. 管理员和用户看到的

### 7.1 升级 relay（管理员，一次）

1. 在自己电脑上取得 `rapprelay-admin`（仓库 `tools/rapprelay-admin/`，单个文件）。
2. 运行 `rapprelay-admin hash 你的邮箱 --ssh ops@relay.example.com`。CLI 经 ssh 读到现在这个 relay 的指纹，打出你的用户 id。
3. 在 `docker-compose.yml`（或 `docker run`）里加环境变量 `RAPP_RELAY_ADMIN=<上一步的用户 id>`，换上新镜像，启动。
4. 防火墙多放行 **22026/tcp**（激活入口和 TCP 中继；原来的 22026/udp 不变）。
5. relay 启动时把原来的 key 和设备搬进 `users/<你的用户 id>/`（§14）。你原来的设备照常连，不用重新输 key。

没配环境变量也能升级：数据搬进 `users/default/`，原来的设备照常用，只是这个目录不能用邮箱来重置（§14.2）。

### 7.2 第一次运行 CLI：配置引导（U9、U11）

没有配置时，`rapprelay-admin` 自动进入引导，一步一问：

1. relay 的 ssh 地址、容器名（默认 `rapp-relay`）。填完立刻试连，打出 relay 的版本和指纹。
2. **接入点**：用户设备上要填的地址（比如 `relay.example.com:22026`）。CLI 顺手试一下这个地址的 22026/tcp 能不能连上，连不上就提醒放行防火墙。
3. Gmail：先打出一段说明，教管理员在 Google Cloud 里启用 Gmail API、建"桌面应用"类型的 OAuth 客户端（§12.2）；再填客户端 ID 和密钥、发件地址。
4. CLI 打开浏览器，跳到 Google 的授权页。管理员登录发信用的 Gmail、点允许。CLI 在本机回环地址上收到回调，换到令牌，**保存凭证**。
5. 问要不要给自己发一封测试信（不含任何激活链接）。

以后再运行就直接干活，不再问。

### 7.3 开通（U2、U13、U15）

```
$ rapprelay-admin add alice@example.com
```

（不带邮箱时，CLI 提示"请输入新用户的邮箱"。）

1. CLI 规范化邮箱，算出用户 id，问 relay 这个 id 的状态（`tenant_get`）。不存在就往下走，存在就转到 §7.5。
2. 生成激活码，把 `(用户 id, 激活 id, 封装钥匙)` 交给 relay（`tenant_invite`）。过期时间由 relay 自己定（24 小时）。relay 建出 `users/<用户 id>/`，里面只有一个"等待激活"的记录。
3. 用保存的 Gmail 凭证把激活信（§13.1）发到 `alice@example.com`，然后立刻永久删除「已发送」里的这封：**不留底**。
4. 打出：`已给 alice@example.com 发出激活信（用户 id 3f6c1b2e…），24 小时内有效。发件箱未留底。` 不显示激活码。

### 7.4 用户激活（U15、U16、U17）

1. 用户在邮件里点链接：`https://rapphub.com/activate?relay=relay.example.com:22026#<激活码>.<relay 指纹前 16 字节>`。
2. 页面显示接入点和一个按钮「生成我的 key」。**不自动生成**：邮件安全扫描会预先打开链接，要用户亲手点一下才算数。
3. 点按钮。Worker 生成 key，把 key 哈希封好交给 relay 的激活入口（§8.6）。relay 核对激活码，记下 key 哈希，删掉激活记录。
4. 页面显示接入点和 key，带「复制」按钮，并写明：**只显示这一次**；在每台设备上 设备 → 本机 填入；没抄下来就请管理员重发。
5. 用户在每台设备上填接入点和 key，和今天一样。设备之间自动互信。

出错时页面上的话：

| 情况 | 页面显示 |
|---|---|
| 链接不完整（激活码缺了、被邮件客户端截断） | 这个链接不完整，请从邮件里完整复制再打开 |
| 已过期、已用过、不存在（relay 回同一个 `invalid`） | 这个链接已经失效（超过 24 小时，或者已经用过）。请联系管理员重新发送。**如果你没有用过它，说明别人可能用了，请告诉管理员** |
| 连不上 relay，或者回复没收到 | 暂时连不上服务器，请稍后再试。这个链接还没有用掉 |

### 7.5 邮箱已存在：安全提醒（U14）

`add` 发现用户 id 已经存在时，看它的状态：

**还没激活**（发过激活信，没人用过，或者已过期）：

```
alice@example.com 已经开通过，但还没激活（激活信 3 小时前发出，21 小时后过期）。
重新发一封会让之前那封里的链接失效。要重新发吗？[y/N]
```

确认后换一个新激活码（`tenant_invite` 覆盖旧的），发新信。这时还没有设备，不会踢掉任何人。

**已激活**：

```
⚠ alice@example.com 已经是用户了（3 台设备，1 台在线）。

  重置会：
  - 让他现在的 key 立刻失效，他的 3 台设备马上断开；
  - 给他发一封新的激活信，他要打开链接拿新 key；
  - 他要在每台设备上输入新 key 才能再用。

  只有在 key 可能泄露、设备丢失，或者他确实没拿到 key 时才需要重置。
  丢了设备：重置不会吊销那台设备，请先在 relay 上吊销它（rapp-relay revoke <设备 ID>），再重置。

  要重置 alice@example.com 吗？输入邮箱确认，直接回车取消：
```

- 默认取消。确认方式是**再输一遍邮箱**，不是按 y：重置会把人踢下线，要防手滑。
- 也可以直接 `rapprelay-admin reset alice@example.com`，走同一个提醒。邮箱不存在时 `reset` 回"没有这个用户"，不会顺手创建。

### 7.6 重置（U4、U18）

确认以后：

1. CLI 生成新激活码，调 `tenant_reset`。relay **立刻**删掉这个用户的 key 哈希，把他的设备标成 `stale` 并断开（代码 4），记下新的激活记录。设备上显示 `⚠ 安全变更：中继换了 key`（和现在换 key 一样，只影响这一个用户）。
2. 给用户发"重置信"（§13.1）：说明之前的 key 已失效、失效时间，附新的激活链接。**信里没有任何旧 key 的信息。** 发完删除「已发送」里的副本。
3. 打出：`已重置 alice@example.com：断开 3 台设备，新的激活信已发出，24 小时内有效。发件箱未留底。`
4. 用户打开链接拿到新 key（§7.4），在每台设备上点 `输入新 key`。设备 ID 不变。

**原始 key 谁都没存，所以"再发一次 key"就是重置。**

### 7.7 演示里不做的

停用、删除用户、列出全部用户、查审计，CLI 都不做（U11）。relay 的管理 API 里有对应的命令（§8.5），管理后台以后用；演示期间真要做，可以在 VPS 上直接用 `rapp-relay` 的管理命令。

## 8. 服务层：relay 的改动

原则：relay 里只多出"用户目录"和"激活"两个技术概念，没有账号、邮箱、用户名、网页。

### 8.1 存什么：每个用户一个目录（U5、U20）

```
/data/
  relay.key  relay.crt        relay 自己的身份（所有用户共用一个接入点；key 的前半段就是它的指纹）
  config.json                 配置（可以没有）
  admin.sock                  管理套接字
  audit/                      relay 级的审计：启动、停止、管理命令、按来源地址的锁定、找不到用户的入网失败
  revoked.json                被吊销的设备指纹（全局，不分用户）。只有指纹和时间
  users/                      0700
    <用户 id>/                0700，名字是 64 位十六进制的用户 id
      join                    这个用户的 key 哈希，一行，0600。还没激活、或者刚重置时没有这个文件
      activation              激活记录：{"id":激活 id,"seal":封装钥匙,"expires":时间,"used":null 或 key 哈希}，0600。用掉以后留到过期（为了让重发的同一个请求得到同样的回复，§8.6），过期就删
      devices.json            这个用户的设备：指纹、设备 ID、入网时间、是否吊销、最近在线、stale
      audit/                  这个用户的审计
  removed/                    删掉的用户目录，留到审计保留期满再清
```

- 每个用户目录里**只有哈希和他自己设备的技术数据**，没有邮箱、名字（U5）。
- `activation` 里的封装钥匙是从激活码推出来的，推不回激活码；它只用来解开 Worker 交来的那一个 key 哈希。最多存 24 小时。
- **吊销是全局的**：`revoked.json` 里的指纹在握手时就被拒绝（现有行为），不管它拿哪个用户的 key；设备换用户（§8.2）、删除用户（目录移走）都不会让一个被吊销的指纹复活。
- 设备记录里不再需要 `tenant` 字段：在哪个目录里，就是谁的。
- 写入方式不变：先写临时文件、落盘、再改名；文件 0600，目录 0700。
- relay 启动时扫一遍 `users/`，在内存里建四张索引：key 哈希 → 用户 id，激活 id → 用户 id，设备指纹 → 用户 id，设备 ID → 用户 id。入网、牵线、激活都只查内存。目录里的文件是唯一的真相，索引只是缓存。
- 一个目录读不出来（文件坏了），就把它改名为 `users/<用户 id>.bad`，记错误日志，其他用户照常服务。
- 两个用户的 key 哈希不能相同（随机生成的，实际撞不上；撞上就拒绝）。
- 过期的 `activation` 每小时清一次，也在被查到时顺手清。
- 删除用户：整个目录移到 `removed/<用户 id>.<时间>/`，过了 `audit.keep_days` 再删。

### 8.2 relay 怎么认出请求是谁的（U19、U22）

**设备不发任何哈希，也不发用户 id。** 设备和 relay 之间的协议一个字都不改，靠的是现在已经有的这一步：

1. 设备第一次连 relay 时，发 `{"op":"enroll","join":"…"}`。`join` 是设备**用 key 在本机推出来的入网口令**（`HKDF(key 的根, "rapp join/1")`），和今天完全一样。
2. relay 对它算 `SHA-256`，得到 key 哈希，在内存索引里找到对应的用户 id。
3. relay 把这台设备的指纹记进 `users/<用户 id>/devices.json`。
4. 以后这台设备再连上来，QUIC 握手时出示的设备证书就说明了它是谁：relay 按指纹找到它的用户目录。`register`、`connect`、`relay`、`center` 这些请求里没有任何身份字段，也不需要有。

所以"请求归属于谁"是这样一条链：**key → 入网口令 → key 哈希 → 用户 id → 用户目录 → 设备指纹**。设备手里只有 key，哈希和用户 id 只在 relay 和管理员那边。

为什么设备发的是入网口令，不是 key 本身：key 的根还能推出另一个值，设备之间靠它互相信任（relay 规格 §6.2 的"信任口令"）。relay 拿到根就能冒充这个用户的任何设备。只发入网口令，relay 推不回根，也就算不出信任口令。这是现在的设计，本文不动。

入网时的各种情况，回复**全部沿用现有的**（U22）：

| 情况 | 回复 |
|---|---|
| key 哈希找不到 | `bad key`（和现在一样，记一次失败，按来源地址累计锁定） |
| 这台设备在本用户里是 `stale`（重置过），拿着旧 key | `key changed`（和现在一样：旧 key 的哈希已经不在了，设备是 `stale` 的） |
| 这台设备在本用户里是 `stale`，拿到了新 key | 重新入网，ID 不变（和现在一样） |
| 这台设备的指纹已被吊销 | 握手时就拒绝（现有行为，代码 `revoked`），到不了入网这一步 |
| 这台设备的指纹在**另一个**用户的目录里（没被吊销） | 当成"这台设备换了用户"：从旧用户的 `devices.json` 里移走，给旧用户在线的设备推现有的 `revoked`（它们就不再认它），再记进新用户的目录。设备 ID 跟着走。两边的审计各记一条 |
| 本用户的设备数到了上限 | `limit`（和现在一样） |
| relay 正在关闭入网 | `closed`（和现在一样） |

### 8.3 隔离

在现有按租户过滤的基础上，补三处漏洞：

| 地方 | 现在 | 改成 |
|---|---|---|
| `connect`、`relay` 找目标 ID | 先查全表：别的用户的 ID 回 `offline`，不存在的回 `unknown id` | 只在本用户里查。别的用户的 ID 和不存在的 ID 回同样的 `unknown id`，走同样的退避 |
| `revoked` 推送 | 全表的吊销名单 | 只推本用户的 |
| `register` 撞 ID | 全局唯一，回 `id taken` | 不变（ID 是全局地址）。代价：能知道一个 9 位 ID 在别处已被占用；ID 是随机的，猜中的概率是十亿分之一级别，接受 |

`centers` 推送、`incoming`、中继流本来就按租户。

### 8.4 上限

| 配置项 | 默认 | 说明 |
|---|---|---|
| `limits.max_devices` | 1024 → **10000** | 全部用户合计 |
| `limits.max_devices_per_tenant` | **64** | 一个用户最多多少台设备 |
| `limits.max_tenants` | **5000** | 包括还没激活的 |

其余（入网限速、锁地址、连接数）照旧。

### 8.5 管理 API（本机套接字）

还是现在的本机套接字协议：一行 JSON 请求，一行 JSON 回复。新增的命令只认用户 id 和激活用的哈希，不认任何账号信息：

| 命令 | 请求 | 成功回复 | 失败 |
|---|---|---|---|
| `info` | `{"cmd":"info"}` | 现有字段，加 `"api":2`、`"tenants":N`、`"tcp":"0.0.0.0:22026"` 或 `"off"`、`"tcp_relay":true`、`"ttl_hours":24` | — |
| `tenant_get` | `{"cmd":"tenant_get","tenant":"<64hex>"}` | `{"state":"none"}`；或 `{"state":"pending","expires":"…","devices":N,"online":N}`；或 `{"state":"active","devices":N,"online":N}` | `bad tenant` |
| `tenant_invite` | `{"cmd":"tenant_invite","tenant":"<64hex>","id":"<64hex>","seal":"<64hex>"}` | `{"expires":"…"}`：不存在就建目录；已有激活记录就覆盖（旧链接作废）。过期时间 = 现在 + `activate.ttl_hours` | `bad tenant`、`bad id`、`bad seal`、`id in use`、`tenant active`（已激活的要用 `tenant_reset`）、`limit` |
| `tenant_reset` | 同上，`"cmd":"tenant_reset"` | `{"expires":"…","stale":N}`：删掉 key 哈希，这个用户的设备标成 `stale` 并立刻断开（代码 4），记下激活记录。**不吊销设备** | `no tenant`、`bad id`、`bad seal`、`id in use` |
| `tenant_remove` | `{"cmd":"tenant_remove","tenant":"…"}` | `{"revoked":N}`：吊销它的全部设备、断开、释放 ID、目录移到 `removed/` | `no tenant` |
| `tenants` | `{"cmd":"tenants"}` | `{"tenants":[{"t":"…","state":"…","devices":N,"online":N}]}` | — |
| `devices` | 现有；加可选 `"tenant":"…"` 过滤 | 每项加 `tenant` | — |
| `revoke`、`unbind`、`enroll` | 现有，不变。`revoke` 写进全局的 `revoked.json` | | |
| `audit` | `{"cmd":"audit","since":"7d","tenant":"…","event":"…"}` | 审计记录，按行流式返回 | — |

规则：

- 没有"直接设 key 哈希"的命令：key 哈希只能经激活入口进来（§8.6），所以管理员和 CLI 从头到尾碰不到 key 和 key 哈希。
- 没有"设过期时间"的参数：由 relay 按自己的时钟定，调用方改不长。
- `tenant`、`id`、`seal` 都必须是 64 位小写十六进制；`tenant` 不能是 `default`。用户目录名只来自这里，所以不会有路径穿越。
- `rapp-relay key`、`rotate-key` 两条命令保留：还有 `users/default/` 时操作它，效果和今天一样；没有了就说"已经是多用户模式，请用 rapprelay-admin"。
- 请求里出现不认识的字段就拒绝（`bad request`），防止上层误以为 relay 收下了邮箱之类的东西。
- 所有写操作先落盘再生效；写失败就不生效、回错误（吊销例外，和现在一样先在内存里生效）。
- 协议描述和样本放 `rust/relay/api/admin.md`、`rust/relay/api/samples/`。CLI 和激活页的测试读同一份样本（沿用中心服务 `services/center/api/` 的做法）。

**怎么从外面够到它**：新增子命令 `rapp-relay api`，从标准输入读一行行请求，转给本机套接字，把回复一行行写到标准输出。CLI 用（参数逐个传给 `ssh`，不拼 shell 字符串；容器名只允许 `[A-Za-z0-9_.-]`）

```
ssh <ssh 地址> docker exec -i <容器名> rapp-relay api
```

到达它。不开新端口给管理命令；认证交给 SSH，谁能登录 VPS 并 `docker exec`，谁就是管理员（这本来就是今天的门槛）。

### 8.6 TCP 端口：激活入口（U17）

relay 多听一个 TCP 端口，上面跑两样东西：激活（本节）和 TCP 中继（§8.9）。连接建立后，relay 看**第一个字节**分流：

| 第一个字节 | 是什么 | 交给 |
|---|---|---|
| `0x16` | TLS 握手的开头 | TCP 中继（§8.9） |
| `{` | 一行 JSON | 激活（本节） |
| 其他，或 3 秒内什么都没收到 | — | 直接断开 |

配置：`tcp` 是监听地址，默认 `0.0.0.0:22026`（和 UDP 端口同号，接入点一个地址三用），设成 `off` 两样都不听；`tcp_relay` 默认 `on`，设成 `off` 只留激活。

| 项 | 定法 |
|---|---|
| 协议 | 和 relay 别处一样：连上后发一行 JSON，收一行 JSON，断开。不是 HTTP，relay 里不加网页代码 |
| 请求 | `{"op":"activate","id":"<激活 id>","box":"<base64url>"}`，三个字段，多一个少一个都回 `bad request` |
| `box` | AES-256-GCM(钥匙 = 封装钥匙, nonce = 随机 12 字节, 明文 = 32 字节的 key 哈希原始字节, 附加数据 = `id` 的 ASCII)，写成 nonce ‖ 密文 ‖ 标签，base64url 不带填充，解码后正好 60 字节 |
| 成功回复 | `{"ok":true,"proof":"<64hex>"}`，`proof` = `hex(HMAC-SHA256(封装钥匙, "rapp activated/1" ‖ 0x00 ‖ id))`。Worker 核对它，确认回复真是来自握有封装钥匙的 relay，而不是路上冒充的 |
| 失败回复 | `{"ok":false,"error":"invalid"}`：激活 id 不存在、已过期、`box` 解不开、或者已用过且这次的 key 哈希不同，**一律同一个回复**。`{"ok":false,"error":"busy"}`：限速或并发满了。`{"ok":false,"error":"bad request"}`：格式不对 |
| 重发 | 同一个激活 id 已用过、而这次解出来的 key 哈希和上次**相同**：照样回 `ok` 和同一个 `proof`，什么都不改。这样 Worker 在回复丢失时可以原样重发，不会出现"relay 已收下、用户却没看到 key" |
| 成功时 | 写 `users/<用户 id>/join`，在 `activation` 里记下 `used`，更新索引，审计记 `activate`。之后用这把 key 的设备就能入网 |
| 一行的长度 | 512 字节；3 秒内没发完就断 |
| 限速 | 每个来源地址每分钟 60 次、同时 8 条；全部来源每分钟 600 次、同时 64 条。超了回 `busy`。**不按失败锁地址**：请求都从 Cloudflare 的出口地址来，很多用户共用；激活 id 有 256 位，猜不动，锁地址只会误伤 |
| 还没认出身份的连接 | 等第一个字节、TLS 握手中、在激活入口上的 TCP 连接，合计最多 1024 条、每个来源地址最多 32 条；超了在读任何字节之前就关掉，审计记 `limit`（`what` 为 `tcp_pending`）。原先超过 `max_conns`/`max_conns_per_ip` 的连接仍要等完第一个字节和握手才被拒，一个地址就能挂住任意多个套接字（2026-12-03 安全审计） |
| 只放行哪些来源 | 配置项 `activate_allow`，默认空（谁都能连）。想更严，可以填 Cloudflare 公布的地址段。只管激活，不管 TCP 中继 |

为什么不用 TLS：Worker 的 `connect()` 只接受公共 CA 签发的证书，relay 是自签证书，配不上。所以安全靠内容本身：

- 路上的人看到的只有激活 id（一次性的）和一段密文，看不到 key 哈希（U19：哈希只在服务器和管理员那边）。
- 他改不了密文（GCM 带认证），也拿不到封装钥匙（它来自激活码，而激活码只在邮件链接里）。
- 他冒充不了 relay 的成功回复（`proof` 要封装钥匙才算得出）。
- 他能做的只有拦下不送，用户会看到"暂时连不上"，链接没被用掉，可以再试。

### 8.7 审计

- 审计分两处：和某个用户有关的写进 `users/<用户 id>/audit/`；和用户无关的（启动、停止、管理命令、按来源地址的锁定、key 哈希找不到的入网失败、激活入口的 `invalid`）写进 `/data/audit/`。格式、按天分文件、保留天数和总量上限都沿用现在的；总量上限按整个数据卷算。
- 运行日志里用户 id 只写前 8 位。
- **不紧急的行有每分钟的额度**（2026-12-03 安全审计后加）：同一个事件名每分钟最多记 120 行（relay 自己的审计）或 600 行（每个用户的审计）；超出的只计数，下一分钟开头（或 relay 停止时）写一行 `suppressed`（`what` 是事件名，`n` 是没写的行数）。不紧急的行是任何人都能触发的那些：`limit`、激活入口的 `invalid`/`busy`、锁定和限速中的入网失败，以及已入网设备的 `register`、`connect`、`relayed`。没有额度时，一台机器每秒就能写约 1 MB，一天写满磁盘，第二天按 `max_mb` 修剪时还会把以前的审计全部挤掉。紧急的行（入网成功、吊销、管理命令、激活成功等）不受额度限制。
- `tenant_remove` 写进 relay 自己的审计（那时用户目录已经挪走），带完整的 `tenant`。
- 新事件：`tenant_invite`、`tenant_reset`（带 `stale` 数）、`tenant_remove`（带 `revoked` 数）、`activate`（结果、来源地址）、`device_moved`（设备换了用户，两边各一条）、`migrate`（升级时的搬家）。
- 管理命令可以带一个 `by` 字段（CLI 填运行它的系统用户名），relay 原样记下，不验证；真正的身份是 SSH 登录的那个人。
- "永远不记"的清单加上：激活码、封装钥匙、`box` 的内容，以及任何来自上层的账号信息。

### 8.8 不改的（U22）

**设备和 relay 之间的协议一个字都不改**：ALPN 还是 `rapp-relay/2`，请求、推送、回复、错误文本照旧，`enroll` 回复里的 `version`、`features` 照旧（`version` 是镜像的版本号，本来就随发布变化）。设备不用升级，升级 relay 就行。

其余不改的：QUIC、端到端加密、牵线、中继、打洞、`going_away`、`centers`、Docker 镜像的形态和权限、配置的三层来源。新加的管理命令和激活入口都不是设备用的。

TCP 中继（§8.9）是**新增的另一条路**，有自己的 ALPN。现有设备不知道它，也碰不到它；它不改 QUIC 上的任何东西。

### 8.9 TCP 中继（U23）

给封了 UDP 的网络用（公司网、一些酒店和移动网络）。relay 规格 §14 早就留了这个位置："L2 是流上的一行行 JSON，L3 是任何字节流上的 TLS，都不挑传输"。本文只做 relay 这一侧，并把协议定下来，写进 `rust/relay/api/tcp.md`；设备这一侧以后单独做。

#### 8.9.1 分层

| 层 | QUIC（现在） | TCP（新增） |
|---|---|---|
| L1 传输 | QUIC，自带 TLS 1.3 | TCP + TLS 1.3 |
| 多路复用 | QUIC 自己的流 | **yamux**（HashiCorp 定义、libp2p 等广泛使用的多路复用协议） |
| L2 relay 协议 | 每个请求一条流，一行 JSON 请求、一行 JSON 回复 | **完全相同** |
| L3 端到端 | 在接好的流里做 TLS 1.3 | **完全相同** |

所以 TCP 中继只是把"QUIC 连接"换成"TLS 上的 yamux"。L2、L3 一个字不改：`enroll`、`register`、`connect`、`relay`、`center`、各种推送，字段、回复、错误文本都和 QUIC 上一样。

为什么选 yamux：它就是"一条可靠字节流上开很多条双向流"，正好对上 QUIC 的流；规格公开、实现成熟（Rust 有 `yamux` crate），比 HTTP/2 简单得多，也不用自己设计分帧。考虑过的另外两种：HTTP/2（能穿过更多代理，但实现和攻击面都大得多）、WebSocket（只有一条流，还得再套一层多路复用）。以后要放到 443 后面穿代理，再加一个 HTTP 升级的入口，L2 照样不变。

#### 8.9.2 连接

1. 设备连 relay 的 TCP 端口，发起 TLS 1.3 握手。ALPN `rapp-relay-tcp/1`。
2. 和 QUIC 一样：**双方都出示证书**；设备核对 relay 指纹（key 的前半段），relay 按设备证书的公钥指纹认人。不出示证书、证书对不上、不是 TLS 1.3、ALPN 不对，握手就失败。握手 10 秒没完成就断。
3. 握手完成后，这条 TLS 连接上跑 yamux。**设备是 yamux 的客户端**（开奇数号的流），relay 是服务端（开偶数号的流）。
4. 之后完全照 QUIC 上的规矩办，下面是逐项对照。

#### 8.9.3 和 QUIC 的逐项对照

| QUIC 上的东西 | TCP 上怎么表达 |
|---|---|
| 设备开一条双向流发请求（`enroll`、`register`、`connect`、`relay`、`center`） | 设备开一条 yamux 流，内容不变 |
| relay 开双向流推 `incoming`、`relayed`（要设备回话或接着传字节） | relay 开一条 yamux 流，内容不变 |
| relay 开**单向**流推 `revoked`、`going_away`、`centers` | relay 开一条 yamux 流，写一行，关掉自己这一侧的写。设备**不得**在这条流上写任何东西，读完一行就关。设备看第一行的 `op` 就知道是哪一种（这几个 `op` 在 QUIC 上也只会出现在单向流上） |
| 设备不允许开单向流 | 不适用（yamux 只有双向流） |
| 连接关闭码（`0` 正常、`2` 已吊销、`3` 超限、`4` key 换了、`5` key 不对）和原因 | relay 关连接之前，先开一条 yamux 流，写一行 `{"op":"close","code":4,"reason":"key changed"}`，再发 TLS `close_notify`、关 TCP。设备收到它，就当作 QUIC 上收到了同样的关闭码。没收到这一行就断了，当作连接丢失（和 QUIC 上超时一样） |
| 保活 10 秒、空闲 30 秒断开 | relay 每 10 秒发一个 yamux ping；30 秒收不到对方任何东西就断开 |
| 每条流的接收窗口 1 MiB、整条连接 4 MiB | yamux 每条流的窗口最大 1 MiB；整条连接所有流加起来缓冲不超过 4 MiB |
| 每条连接最多 128 条并发流（`max_streams`） | 同一个上限，设备开第 129 条时 relay 直接重置那条流 |
| 一行请求最长 8 KiB（`max_line`） | 同一个上限 |
| 没入网的连接 10 秒没动静就断（`unenrolled_idle_secs`） | 同一个规则 |

#### 8.9.4 relay 内部

- 设备不管走 QUIC 还是 TCP，在 relay 里都是同一种"在线设备"：同一个指纹、同一个用户目录、同一套在线表。同一台设备两条路都连上时，按现有规则后来者顶掉先来者（`replaced`）。
- **中继流不分传输**：一头是 QUIC 流、另一头是 yamux 流也照样对接，relay 只搬字节（relay 规格 §5.1 的"接流"）。设备之间的端到端 TLS 在上面，relay 看不到内容。
- `connect` 照常回对方的 `lan` 和 `public`。走 TCP 的设备一般打不了 UDP 的洞，它看到直连不通就直接用 `relay`，这是设备那一侧的事，relay 不用管。
- 按来源地址的连接数上限（16）、总连接数上限（4096）、入网限速和锁地址，**QUIC 和 TCP 合起来算**，不会因为多开了一条路而翻倍。
- 审计、运行日志里多一个字段 `via`：`quic` 或 `tcp`。
- 实现上，把 relay 里现在直接用 `quinn::Connection` 的地方收成一个小接口（开流、收流、关闭并带关闭码、对端地址），QUIC 和 TCP 各实现一份。其余逻辑一行不分叉。

#### 8.9.5 性能

TCP 上有队头阻塞：丢一个包，所有流一起等。远程画面在丢包多的网络上会比 QUIC 卡。它是"UDP 不通时还能用"的兜底，不是首选。验收只要求：在不丢包的网络上，经 TCP 中继的吞吐不低于经 QUIC 中继的 80%，relay 每 Mbps 的处理器占用不高于 QUIC 的 120%（用 relay 测试里现有的 bench 方法量）。


## 9. 设备这一侧

**这一版不用改。**

- key 格式不变，接入点不变，入网请求不变。
- relay 规格 §7 的互信本来就按 key：同一个用户的设备有同一把 key，互相信任；不同用户的设备 key 不同，证明对不上（`not trusted`）。
- 重置等于换 key：设备上已有 `⚠ 安全变更：中继换了 key` 和 `输入新 key`。
- 删除：设备收到 `revoked`，现有界面有提示。

已知的边界：被控端的 `paired.json` 按指纹记住了认识的设备。用户被删除以后，他的设备之间在局域网里直连照样认识对方；这是他自己的设备，不处理。

## 10. `rapprelay-admin`

### 10.1 形态（U8、U11）

- **管理员演示工具**，只做：配置引导和 Gmail 连接、`add`、`reset`，加一个升级用的 `hash`。
- 一个文件：`tools/rapprelay-admin/rapprelay-admin`，Python 3.10 及以上，**只用标准库**（`hashlib`、`hmac`、`secrets`、`base64`、`urllib`、`http.server`、`email`、`subprocess`、`json`、`socket`）。不用装任何包。
- 同目录：`README.md`（给管理员看，含 Gmail 设置的一步步说明、放行 22026/tcp）、`test_rapprelay_admin.py`。
- **不随版本发布**：不进任何安装包，不进 relay 镜像，不在发版 session 的流程里。
- 和 relay 的兼容靠管理 API 的 `api` 号：低于 2 就停下，说"relay 太旧，请先升级镜像"。

### 10.2 它保存什么

目录 `~/.config/rapprelay-admin/`（0700），两个文件，都是 0600：

| 文件 | 内容 |
|---|---|
| `config.json` | `{"relay":{"ssh":"ops@relay.example.com","container":"rapp-relay","endpoint":"relay.example.com:22026"},"activate_url":"https://rapphub.com/activate","gmail":{"client_id":"…","client_secret":"…","from":"it@example.com"}}` |
| `gmail.json` | Gmail 的刷新令牌、授权的权限、授权时间（U9） |

**没有 key，没有激活码，没有邮箱列表，没有用户 id，没有发过的信**（U3、U13）。

`gmail.json` 是这台电脑上唯一敏感的东西：拿到它的人能以发件人的身份发信、读写这个 Gmail（§12.2 的权限）。所以：

- 引导里建议专门开一个只用来发 rapp 激活信的 Gmail 或 Workspace 账号。
- 提供 `rapprelay-admin gmail logout`：调用 Google 的吊销接口作废令牌，再删除 `gmail.json`。

### 10.3 命令

| 命令 | 做什么 | 失败时 |
|---|---|---|
| （没有配置时直接运行）/ `setup` | 配置引导（§7.2） | 每一步失败都停在这一步，可以重来 |
| `add [邮箱]` | §7.3；已存在就进入 §7.5 | 先检查 Gmail 凭证（失效就先重新授权），再动 relay。新用户发信失败：`tenant_remove` 回滚，重跑即可 |
| `reset <邮箱>` | §7.5 的提醒 → §7.6 | key 先失效（U4）。发信失败：设备已断开，激活码已丢，提示"再运行一次 reset"（这时状态是"还没激活"，会直接重发） |
| `hash <邮箱> [--ssh …]` | 打出用户 id。没有配置时用 `--ssh` 临时读 relay 指纹（§7.1） | — |
| `gmail login` / `gmail logout` | 重新授权；作废并删除凭证 | — |

输入检查：邮箱必须是 ASCII、恰好一个 `@`、不含空白和控制字符（防止写进邮件头时被注入）；ssh 地址、容器名同 §8.5。

Gmail 授权：回环回调只听 `127.0.0.1` 的随机端口，带 `state` 和 PKCE，收到一次回调就关掉。

Gmail 凭证失效（被吊销，或者"测试中"的应用 7 天到期）时，`add`、`reset` 在**动 relay 之前**先检查，失效就自动走一次浏览器授权，成功再继续。这样不会出现"key 已作废、信却发不出去"。

### 10.4 算法（和 Rust、激活页逐字节一致）

见 §6。测试钉住：`key.rs` `derivation_is_pinned` 的那组值；一组固定的 relay 指纹 + 邮箱 → 用户 id；一组固定的激活码 → 激活 id、封装钥匙；一组固定的 nonce → `box`。三份实现（Rust、Python、Worker 的 JavaScript）跑同一份 `rust/relay/api/samples/vectors.json`。

### 10.5 和用户管理层的接口（U6、U10）

管理后台以后要做的，就是把"管理员手输邮箱"换成"后台传邮箱"：

| 后台要做的 | 怎么做 |
|---|---|
| 开通 | 调用 `rapprelay-admin add <邮箱>`，或者照 §6 和 §8.5 自己实现 |
| 重置 | 调用 `rapprelay-admin reset <邮箱> --yes <邮箱>`（`--yes` 代替交互确认；提醒由后台自己的界面做） |
| 把后台的用户表和 relay 对上 | 对每个邮箱算用户 id，再查 `tenant_get`、`tenants` |
| 停用、删除、审计 | 直接用管理 API 的 `tenant_reset`（重置但不发信，就是停用）、`tenant_remove`、`audit` |

约束（写进 README）：后台可以存邮箱和用户 id 的对应关系；后台永远拿不到 key，也不需要。

## 11. 激活页（Worker，U16、U17）

### 11.1 放在哪

现有官网的 Cloudflare Worker `rapphub-site`（`website/`），加两样：

- `GET /activate`：一个静态页面（`activate.html` + `activate.js`），和官网同一套样式。
- `POST /api/activate`：Worker 脚本处理。

官网现在只有静态资源，这次给 Worker 加一个入口脚本：`/api/activate` 走脚本，其他路径照旧交给静态资源。部署照旧由发版 session 用 `cf deploy` 做。

激活页的地址写在 CLI 的 `activate_url` 里，默认 `https://rapphub.com/activate`。别的组织不想经过 rapphub.com，可以把 `website/` 里的激活页部署到自己的 Worker，改这一项即可。

### 11.2 页面

1. 读地址里的 `relay`（接入点）和 `#` 后面的 `<激活码>.<relay 指纹前 16 字节>`。`#` 后面的部分浏览器不会发给任何服务器，也就不会进任何访问日志。
2. 格式不对就显示"链接不完整"（§7.4 的表）。
3. 显示接入点和按钮「生成我的 key」。不自动提交。
4. 点按钮：`POST /api/activate`，正文 `{"relay":"…","code":"…","fp16":"…"}`。
5. 成功：显示接入点、key、复制按钮、"只显示这一次"、在设备上怎么填。失败：§7.4 的表。
6. 页面不用任何第三方脚本，不存 `localStorage`。响应头：`Cache-Control: no-store`、`Referrer-Policy: no-referrer`、`Content-Security-Policy: default-src 'self'; frame-ancestors 'none'`。页面上显示的接入点、key 都用 `textContent` 写入，不拼 HTML。

### 11.3 `/api/activate`

1. 只收 `POST`、`Content-Type: application/json`、`Origin` 是本站的请求；每个来源地址每分钟最多 10 次（Workers 的限速绑定）。不符合回 400 或 429。
2. 校验：`relay` 是 `主机:端口`（主机是域名或公网 IP，端口 1–65535）；`code` 是 52 个 base32 字符；`fp16` 是 26 个 base32 字符。不对回 400。
3. 推出激活 id、封装钥匙（§6）。
4. 生成 16 字节的根（`crypto.getRandomValues`），拼出 key，算出 key 哈希，封好 `box`。
5. 用 `connect()` 开一条到 `relay` 的 TCP 连接，发一行请求，等一行回复，最多 5 秒。没拿到回复就**原样**再发一次（同一个 `box`，relay 那边是幂等的，§8.6）。
6. 回复是 `ok` 且 `proof` 核对得上：把 `{"endpoint":"…","key":"…"}` 返回给页面。`invalid`：返回"链接失效"。其他一切（连不上、超时、`busy`、`proof` 不对）：返回同一个"暂时连不上"，不告诉调用方是哪一种，免得这个接口被拿来探测别人的端口。
7. Worker 不记录请求正文，不写任何存储（KV、D1 都不用）。key 只在这一次请求的内存里。

用 `connect()` 不用 `fetch()`：生产环境里 Worker 的 `fetch()` 会忽略自定义端口，`connect()` 可以连任意端口的 TCP；它本身就不让连 Cloudflare 自己的地址和内网地址。

## 12. 发邮件（U9、U13、U15）

### 12.1 信的内容

纯文本，UTF-8，两种信。**都不含 key。**

**激活信**：

```
主题：开通你的 rapp

你好，

管理员为你开通了 rapp。请在 24 小时内打开下面的链接，生成你的 key：

https://rapphub.com/activate?relay=relay.example.com:22026#…

这个链接只能用一次。打开后点「生成我的 key」，页面会显示接入点和 key，
在你的每台设备上打开 rapp：设备 → 本机，填进去即可。

如果链接打不开、已过期，或者提示已经用过，请联系管理员。
```

**重置信**（U18）：

```
主题：你的 rapp key 已重置

你好，

管理员重置了你的 rapp key。之前的 key 已于 2026-12-03 10:21 UTC 失效，
你的设备会提示「中继换了 key」。

请在 24 小时内打开下面的链接，生成新的 key：

https://rapphub.com/activate?relay=relay.example.com:22026#…

然后在每台设备上点「输入新 key」，填入新 key。

如果这次重置不是你要求的，请联系管理员。
```

### 12.2 Gmail 授权

- 管理员在自己的 Google Cloud 项目里启用 Gmail API，建一个"桌面应用"类型的 OAuth 客户端，把客户端 ID 和密钥填进引导。Google Workspace 的组织建议把同意屏幕设成"内部"；个人 Gmail 用"外部"并发布为"正式版"，否则刷新令牌 7 天过期（§10.3 会自动重新授权）。
- 授权流程：系统浏览器 + 本机回环地址回调 + PKCE，`access_type=offline` 拿刷新令牌。这是 Google 给桌面应用的标准做法，Python 标准库就能实现。
- 权限：
  - `https://www.googleapis.com/auth/gmail.send`：发信。
  - `https://mail.google.com/`：只用来**永久删除**刚发的那封在「已发送」里的副本（`users.messages.delete`）。`gmail.send` 不能删信。这是"不留底"（U13）的前提：不删的话，管理员在「已发送」里能抢先用掉激活链接，拿到用户的 key。
- 发信：拼好 MIME，base64url 编码后放进 `raw`，调用 `users.messages.send`，拿到返回的消息 id，立刻 `users.messages.delete`。永久删除不经过废纸篓。

### 12.3 删除副本失败时

CLI 显示醒目的警告：「已发送」里还留着这封信，请到 Gmail 里手动永久删除，或者对这个用户再运行一次 `add`/`reset` 换一个链接。

## 13. 威胁模型（在 relay 规格 §4 之上）

| 谁 | 能拿到什么 | 不能做什么 |
|---|---|---|
| 完全拿到 relay 机器的人（T3） | 用户 id、key 哈希、等待中的激活记录、设备表、审计 | 推不出原始 key（key 哈希来自 128 位随机数），算不出信任口令，冒充不了任何设备，加不进任何用户的设备圈。等待中的激活记录让他能给还没激活的用户写进**他自己的** key 哈希，但这和"他能直接改 `join` 文件"是同一级能力，不多给他什么 |
| 同上，并且手里有一份候选邮箱 | 用 relay 指纹（公开的）对每个候选邮箱算 id，能**确认**"这个人是用户"，并把他的设备、在线时间对上人 | 列不出名单之外的人。这是用户 id 用"邮箱哈希 + 公开的盐"（U12）的代价；盐只防"不同 relay 之间对账"和现成的彩虹表，不防有名单的人 |
| Cloudflare 和 rapphub.com 的维护者 | 每次激活时，Worker 内存里有新 key（U16） | 不经过 Worker 的东西都拿不到。应对：Worker 不记日志、不写存储；不放心的组织自己部署激活页（§11.1） |
| Cloudflare 到 VPS 之间路上的人 | 激活 id 和一段密文 | 看不到 key 哈希，改不了，只能拦（§8.6） |
| 拿到用户邮箱的人（24 小时内、用户还没点） | 抢先用掉链接，拿到 key | 用户点链接时看到"已经用过"，页面提醒他告诉管理员；管理员重置后，抢先拿到的 key 立刻失效。**只要用户激活过，邮箱里就只剩一个作废的链接** |
| 邮件安全扫描、链接预览 | 打开页面 | 页面不自动生成 key，`#` 后的激活码不会发给服务器 |
| 拿到管理员电脑的人 | `config.json`、`gmail.json`：能以发件人身份发信、读写发信用的 Gmail | 没有 key、没有激活码、没有用户列表；要动 relay 还得有 SSH 权限。应对：发信专用账号、`gmail logout` |
| 管理员本人 | 能开通、重置；改了 CLI 的话能在发信前抄下激活链接，抢先激活 | 和"拿到用户邮箱"一样会被用户发现。"管理员不知道 key"在正常流程下成立，管理员作恶时**可被发现**，但不是密码学上不可能 |
| 一个用户（持有自己的 key） | 自己的设备 | 连不上、看不到、探不出别的用户的设备（§8.3）。他的 key 进不了别人的目录 |

## 14. 升级、兼容和迁移（U21、U22）

### 14.1 升级时自动搬家

新版本 relay 启动时，如果数据卷还是旧的样子（顶层有 `join` 或 `devices.json`，没有 `users/`），就自动搬一次。目标目录名：环境变量 `RAPP_RELAY_ADMIN` 有值（64 位十六进制）就用它，没有就用 `default`。

```
升级前                        升级后
/data/join             →     /data/users/<管理员 id>/join
/data/devices.json     →     /data/users/<管理员 id>/devices.json
/data/audit/           →     /data/users/<管理员 id>/audit/      （以前的审计都是这一个 key 的）
/data/relay.key|crt    →     不动
/data/config.json      →     不动
```

- 步骤：建 `users/.migrating/` → 把文件逐个 `rename` 进去（同一个文件系统，不复制）→ 落盘 → 把 `.migrating` 改名为目标名 → 在新的 `/data/audit/` 里记 `migrate`。
- 中途断电：下次启动看到 `.migrating`，接着搬完。每一步都可以重做。
- `RAPP_RELAY_ADMIN` 格式不对：拒绝启动并说明（和现在"配置写错拒绝启动"一致），不会搬到一个错的名字下。
- 搬完以后，设备照旧连：key、哈希、指纹、设备 ID 都没变。relay 重启本来就会断一次，设备 5 秒内重连，和每次升级一样。
- 搬完以后 `RAPP_RELAY_ADMIN` 就不再起作用，留着也无妨。

### 14.2 没配环境变量时

数据在 `users/default/`，照常可用；`rapp-relay key`、`rotate-key` 继续管它。它只是不能按邮箱来开通、重置。想改成管理员目录，就停掉 relay、配好 `RAPP_RELAY_ADMIN`、把 `users/default` 手动改名为那个 id 再启动（README 写清楚）。不提供改名的管理命令：一次性的事，不值得多一个接口。

### 14.3 兼容

| 组合 | 结果 |
|---|---|
| 新 relay，原来的数据卷 | 自动搬家，设备照常连 |
| 新 relay，任何版本的 app | 能用：协议没变（U22） |
| 新 relay 回退到旧镜像 | 旧镜像看不到顶层的 `join`，会当成没有 key。要回退，先把管理员目录里的 `join`、`devices.json` 拷回顶层。写进 README |
| 旧 relay，新 CLI | CLI 看到管理 API 的 `api` 号不是 2，停下，提示升级镜像 |
| 激活页对旧 relay | 连 22026/tcp 失败，页面显示"暂时连不上"，链接没被用掉 |

## 15. 分阶段

| 阶段 | 内容 | 验收 |
|---|---|---|
| M0 验证 | ① Rust、Python、JavaScript 三份实现对 `vectors.json` 逐字节一致；② `ssh … docker exec -i … rapp-relay api` 往返，包括错误和超时；③ 一个最小 Worker 用 `connect()` 连 VPS 的 22026/tcp 收发一行；④ 用"测试中""正式版（未验证）""内部"三种同意屏幕各实测一次：PKCE + 回环授权、保存刷新令牌、发信、永久删除「已发送」副本；记下要不要过 Google 的验证、警告长什么样、刷新令牌多久过期 | 四项各有记录，写进 `tasks/todo.md` |
| M1 服务层 | §8、§14：用户目录和内存索引、升级搬家和 `RAPP_RELAY_ADMIN`、按 key 哈希入网、设备换用户、三处隔离修补、上限、管理 API 新命令、`rapp-relay api`、激活入口、分目录的审计、`api/` 描述和样本 | §21 的 relay 部分 |
| M1b TCP 中继 | §8.9：TCP 端口按第一个字节分流、TLS + yamux、和 QUIC 逐项对照的全部规则、连接接口的抽象、`api/tcp.md`、一个只用于测试的 TCP 设备端 | §21 的 TCP 部分 |
| M2 CLI | §10、§12 | §21 的 CLI 部分；真发一封、真删副本 |
| M3 激活页 | §11 | §21 的激活页部分；从真邮件点开、真激活、设备真入网 |
| M4 收尾 | `docker/relay/README.md` 加"多用户"一节（含放行 22026/tcp、`RAPP_RELAY_ADMIN`、回退）；relay 镜像发新版本；官网随下次部署带上激活页 | — |

M1、M1b 只改 `rust/relay/`；M2 只加 `tools/rapprelay-admin/`；M3 只改 `website/`。设备这一侧的 TCP 中继不在本文范围。三者的唯一接点是 `rust/relay/api/` 里的协议和样本（U10）。

## 16. 代码落点

| 文件 | 改什么 |
|---|---|
| `rust/relay/src/store.rs` | 改成按用户目录存：`join`、`activation`、`devices.json`；启动时扫描建四张内存索引；`invite`、`reset`（只标这个用户的设备）、`activate`、`claim_default`、`remove`（移到 `removed/`）、`move_device`；坏目录改名 `.bad`；过期激活清理 |
| `rust/relay/src/migrate.rs`（新） | 升级搬家，`RAPP_RELAY_ADMIN` |
| `rust/relay/src/tcp.rs`（新） | TCP 监听、按第一个字节分流、TLS 握手（复用 `rapp-wire` 的 `server_tls`）、yamux、关闭码那一行、ping |
| `rust/relay/src/link.rs`（新） | 把 QUIC 连接和 TCP 连接收成同一个接口：开流、收流、带关闭码关闭、对端地址 |
| `rust/relay/src/activate.rs`（新） | 激活：一行请求、AES-256-GCM 解封、幂等、限速、并发上限 |
| `rust/relay/src/server.rs` | `TENANT` 常量去掉；`try_enroll` 按 key 哈希找用户、设备换用户、每用户上限；`lookup` 按用户；`push_revoked` 按用户；`key_changed` 按用户 |
| `rust/relay/src/admin.rs` | 新命令；未知字段拒绝；`api` 子命令（标准输入输出转发） |
| `rust/relay/src/audit.rs` | 一个审计写入器对应一个目录：relay 级一个、每个用户一个；新事件 |
| `rust/relay/src/config.rs` | `activate`；新上限 |
| `rust/relay/src/main.rs` | `api` 子命令；`--help` 文字 |
| `rust/relay/api/`（新） | `admin.md`、`activate.md`、`tcp.md`、`samples/admin.ndjson`、`samples/vectors.json` |
| `rust/relay/Cargo.toml` | 加 `yamux`、`tokio-rustls`（工作区已有）、`tokio-util`（`compat`） |
| `rust/relay/tests/` | 新增 `tenants.rs`、`activate.rs`、`migrate.rs`、`tcp.rs`（带一个只用于测试的 TCP 设备端）；`abuse.rs`、`admin.rs`、`secrets.rs` 补多用户的用例 |
| `tools/rapprelay-admin/`（新） | 脚本、README、测试 |
| `website/` | `activate.html`、`activate.js`、Worker 入口脚本（`/api/activate`）、`cloudflare.config.ts` 加入口；`build.mjs` 把新文件带进 `dist/` |
| `docker/relay/` | `docker-compose.yml` 加 `RAPP_RELAY_ADMIN` 的注释示例；README 多用户一节；`smoke.sh` 加激活入口一项 |

relay 依赖：AES-256-GCM 和 HKDF 都用已经在用的 `ring`；TLS 用工作区已有的 `tokio-rustls`；新增的只有 `yamux`。镜像大小要重新量一次，仍在 10 MB 以内。

## 17. 本文确认后要跟着改的文档

| 文档 | 改什么 |
|---|---|
| relay 规格 `2026-11-13-rapp-relay-design.md` | §6.1、§6.2：一个 relay 可以有多把 key，每把一个用户；key 经激活页生成；§6.5、§10.2：管理命令和数据卷；§1 "不做"里的 TCP 入口：relay 这一侧已做；§5.2、§12：多一个 22026/tcp，上面是激活入口和 TCP 中继（ALPN `rapp-relay-tcp/1`）；§9.2：上限对 QUIC 和 TCP 合起来算；§14 租户一行：已实现，租户 = 用户 id，账号在 relay 之外 |
| 配置规范 `2026-11-13-rapp-config-reference.md` | `activate`、三个上限、`RAPP_RELAY_ADMIN` |
| `docker/relay/README.md`、`website/README.md` | M4 |

## 18. 我替你定的

读的时候顺便看一眼，不同意的告诉我。

1. key 格式、推导、哈希都沿用现在的，所以设备和各版本 app 不用改（§6）。
2. 用户 id 用 HMAC，钥匙是 relay 指纹，内容带 `rapp user/1` 标签（§6）。
3. 激活链接的 `#` 后面除了激活码，还带 relay 指纹的前 16 字节：Worker 拼 key 的前半段要用它，从链接里拿就不用信网络（§7.4、§11.2）。
4. 激活码 256 位，24 小时有效、只能用一次；relay 只存它推出的激活 id 和封装钥匙（§6、§8.1）。
5. 激活入口用 22026/tcp、一行 JSON、AES-256-GCM 封装，不用 TLS、不用 HTTP（§8.6）。
6. 激活入口只限速、不按失败锁地址（§8.6）。
7. 激活页要用户点一下按钮才生成 key（§7.4）。
8. 激活页的地址可配，默认 rapphub.com，别的组织可以自己部署（§11.1）。
9. 管理 API 沿用本机套接字，加 `rapp-relay api` 转发；CLI 经 `ssh + docker exec` 到达（§8.5）。
10. 管理 API 没有"直接设 key 哈希"的命令，key 哈希只能经激活入口进来（§8.5）。
11. 一台设备只属于一个用户；拿别的用户的 key 入网就移过去，旧用户的设备收到现有的 `revoked`（§8.2）。
12. 隔离：别的用户的 ID 回 `unknown id`；吊销名单按用户推（§8.3）。
13. 上限：总设备 10000、每用户 64 台、用户 5000（§8.4）。
14. 已激活的用户重置要**再输一遍邮箱**确认；还没激活的直接问 y/N 重发（§7.5）。
15. `add`、`reset` 先检查 Gmail 凭证，再动 relay；新用户发信失败就回滚（§10.3）。
16. CLI 用 Python 标准库，单文件；Gmail 凭证存在 `gmail.json`（0600），提供 `gmail logout`（§10.2）。
17. 用 `mail.google.com` 权限永久删除「已发送」副本（§12.2）。
18. 用户的审计放在他自己的目录里；删除的用户目录先移到 `removed/`，过了保留期再删；一个用户目录坏了只隔离这一个（§8.1、§8.7）。
19. 停用、删除、列用户、审计不进演示 CLI，留给管理后台用管理 API 做（§7.7）。
20. 安全审查（§22）里的各项修改。
21. TCP 中继和激活共用 22026/tcp，按第一个字节分流（§8.6）。
22. TCP 中继用 TLS 1.3 + yamux，ALPN `rapp-relay-tcp/1`；L2、L3 和 QUIC 完全相同（§8.9）。
23. 关闭码用 relay 开的一条流上的 `close` 行表达（§8.9.3）。
24. 连接数、限速 QUIC 和 TCP 合起来算（§8.9.4）。

## 19. 还要你看一眼的

逐条确认（§0.3）之后剩下的只有这几处，都是推荐做法，不改也能实现：

1. 用户 id 的盐是公开的 relay 指纹，**有候选邮箱名单的人仍能确认谁是用户**（§13 第二行）。这是你选的，写在这里备忘。
2. 激活那一刻 key 经过 rapphub.com 的 Worker（§13 第三行）。别的组织用这套时，建议他们自己部署激活页。
3. 用户 id 在 relay 的指纹下算出来：**relay 换了密钥（`relay.key` 丢了重建），所有用户 id 都会变**，要全部重新开通。这和"relay 身份丢了所有设备都要换 key"（relay 规格 §10.2）是同一件事，不额外增加代价。

## 20. 被取代的

这些在 2026-12-03 的讨论里出现过，后来被用户的要求取代，本文不做：

- 管理员签名的组织账本、用户组、设备组、访问规则；OIDC 单点登录；邀请链接里带签名。
- relay 存用户邮箱等账号信息。
- 邮件里直接发 key；重置信里带旧 key 的编号（"吊销值"）。
- CLI 生成 key、管理 API 直接收 key 哈希（`tenant_add`、`tenant_rotate`）。
- 用户 id 用不加盐的邮箱哈希、用接入点做盐。
- 升级时先叫 `default`、再由 CLI 改名；管理命令 `tenant_claim`（安全审查时删掉，§22 第 5 条）。
- `tenant_invite`、`tenant_reset` 的 `expires` 参数（安全审查时删掉，§22 第 4 条）。
- 设备拿别的用户的 key 入网时回新的错误 `other account`。

## 21. 测试要求

relay（M1）：

- **协议不变（U22）**：用上一个发布版本的设备端（`rapp-conn`）和 `rust/relay/tests/` 里现有的协议测试，对着新 relay 原样跑过；比对 `enroll`、`register`、`connect`、`relay`、`center` 的请求和回复，和旧 relay 一致。
- **只存哈希**：开通、激活若干用户以后，每个 `users/<id>/` 里只有 `join`、`activation`（未激活时）、`devices.json`、`audit/`；整个数据卷、运行日志、审计里搜不到测试用的邮箱、激活码和原始 key。
- **搬家**：旧数据卷 + `RAPP_RELAY_ADMIN` 启动后变成 `users/<该 id>/`；不设变量变成 `users/default/`；变量格式错拒绝启动；在搬家的每一步之间模拟断电，再启动都能搬完；原来的设备照常连、ID 不变。
- **激活入口**：正确的 `box` 写入 `join`，回复的 `proof` 对；同一个请求原样重发，回同样的 `ok` 和 `proof`，`join` 不变；同一个激活 id 换一个 key 哈希回 `invalid`；过期、改过一个字节的 `box`、长度不是 60 字节、不存在的 id 都回同一个 `invalid`，耗时相近；多一个字段回 `bad request`；超长行、超时、每来源和全局的并发与限速；`activate: off` 时不听；`activate_allow` 之外的来源连不上。
- **吊销**：被吊销的设备拿任何用户的 key（包括别的用户的）都进不来；删除用户以后，它被吊销的设备拿别人的 key 也进不来。
- **管理 API 的输入**：`tenant` 为 `default`、不是 64 位十六进制、带 `../` 的都被拒；`expires` 之类不认识的字段被拒。
- **开通和重置**：`tenant_invite` 对已激活用户回 `tenant active`；对未激活用户覆盖后旧激活 id 失效；`tenant_reset` 只断开这个用户的设备（代码 4），其他用户的连接和中继流不受影响；重置后旧 key 回 `key changed`；激活后设备用新 key 回来，ID 不变。
- **入网**：两个用户的 key 各自入网进对的目录；错的 key 是 `bad key` 并计入锁地址；已在 A 的设备拿 B 的 key 入网，被移到 B，A 在线的设备收到 `revoked`；每用户上限。
- **隔离**：A 的设备 `connect`、`relay` B 的 ID 和不存在的 ID，回复、耗时、退避都相同；A 收不到 B 的 `revoked`、`centers`；A、B 的设备之间的端到端互信失败。
- **目录隔离**：把一个用户的 `devices.json` 弄坏，只有这个目录变成 `.bad`，别的用户照常。
- **删除**：`tenant_remove` 以后，它的设备被吊销、断开，ID 能被别人登记，目录在 `removed/` 里，过保留期被清掉。
- **管理 API**：§8.5 每个命令的成功和每种失败；不认识的字段被拒；`rapp-relay api` 转发多行请求、遇到坏行不中断。
- 现有的 relay 测试（abuse、enroll、introduce、secrets、soak、bench）全部照过。

TCP 中继（M1b，用测试用的 TCP 设备端）：

- **分流**：`0x16` 开头进 TLS，`{` 开头进激活，别的字节、3 秒不发都被断开。
- **握手**：不出示证书、证书私钥不对、TLS 1.2、ALPN 不对，都握手失败；10 秒没握完被断。
- **L2 全套**：`enroll`、`register`、`connect`、`relay`、`center`，以及 `incoming`、`relayed`、`revoked`、`going_away`、`centers` 推送，在 TCP 上的请求和回复与 QUIC 上逐字节相同（同一组用例在两种传输上各跑一遍）。
- **混合**：QUIC 设备和 TCP 设备互相中继，端到端 TLS 握手成功，字节一字不差；同一台设备先 QUIC 后 TCP 连上，前一条被 `replaced`。
- **关闭码**：吊销、换 key（重置）、key 不对、超限，TCP 设备都先收到 `close` 行、码对，然后连接关闭。
- **上限**：每连接 128 条流、每来源 16 条连接（QUIC 和 TCP 合计）、每流 1 MiB 和每连接 4 MiB 的缓冲、8 KiB 一行；一个不读数据的设备不会让 relay 的内存涨上去。
- **保活**：对端 30 秒不出声被断开。
- **性能**：§8.9.5 的两条。
- **久跑**：现有 soak 测试加一组 TCP 设备，内存不涨。

CLI（M2）：

- `vectors.json` 全部一致。
- 对着一个本机跑的 relay（不经 ssh，直接 `rapp-relay api`）跑完整流程：引导 → `add` 新邮箱 → 再 `add`（未激活：y/N 重发，旧激活 id 失效）→ 用测试工具模拟激活 → 再 `add`（已激活：出现重置提醒，回车取消、relay 没变）→ 输邮箱确认重置（设备断开、旧 key 回 `key changed`）→ `reset` 一个不存在的邮箱（报错、没有创建）。
- 大小写和首尾空格不同的同一个邮箱，算出同一个用户 id。
- 回滚：模拟发信失败，新用户的 `add` 之后 relay 里没有这个目录。
- 凭证失效：模拟刷新令牌失效，`reset` 在动 relay 之前就去重新授权。
- 邮件：激活信、重置信的快照测试；正文里没有 key；Gmail 调用用假服务器测"发送后一定删除""删除失败时有警告"。
- 跑完以后，`~/.config/rapprelay-admin/` 里只有 `config.json` 和 `gmail.json`，两个文件里搜不到任何收件人邮箱、用户 id、激活码。

激活页（M3）：

- `vectors.json` 全部一致（JavaScript）。
- 页面：链接不完整、`invalid`、连不上 relay 三种提示；不点按钮不发请求；`#` 后面的内容不出现在任何请求的地址里；`relay` 参数里塞 HTML 不会被执行；页面不能被别的网站嵌进框架。
- `/api/activate`：`Origin` 不对、不是 JSON、超过限速都被拒；relay 不回或乱回时，页面看到的都是同一个"暂时连不上"；第一次回复丢了时自动重发同一个请求并成功。
- `/api/activate` 用一个本机假 relay 测：成功返回 key，且 key 推出的 key 哈希和 relay 收到的一致；relay 回 `invalid` 时不返回 key；Worker 不写任何存储。
- 端到端：真邮件 → 点链接 → 生成 key → 设备用这把 key 入网成功。

## 22. 安全审查（2026-12-03）

用户要求"确保接口极简、没有安全漏洞"。按接口逐个当攻击面再看一遍，发现的问题和改法：

| # | 问题 | 后果 | 改法 |
|---|---|---|---|
| 1 | **被吊销的设备能借"换用户"复活**：§8.2 原来规定指纹在别的用户目录里就移过去；删除用户时目录整个移走，吊销记录也跟着走了 | 管理员吊销了一台丢失的电脑，拿到它的人只要再弄到任何一个用户的 key，就能重新进来 | 吊销改成全局的 `revoked.json`，握手时就拒绝（现有行为），不随用户目录移动或删除（§8.1、§8.2） |
| 2 | **回复丢失会让用户白白用掉链接**：relay 收下了 key 哈希，回复在路上丢了，Worker 只能报错，用户永远看不到那把 key | 用户只能找管理员重置 | 激活入口对"同一个激活 id + 同一个 key 哈希"幂等，Worker 原样重发（§8.6、§11.3） |
| 3 | **冒充的成功回复**：路上的人可以直接回 `{"ok":true}`，Worker 会把一把从没登记过的 key 显示给用户 | 用户以为好了，设备却进不来；链接其实还没用掉 | 成功回复带 `proof`（要封装钥匙才算得出），Worker 核对（§8.6） |
| 4 | **过期时间由调用方给**：`tenant_invite` 的 `expires` 可以填成十年后 | 一个泄露的激活链接长期有效 | 删掉这个参数，relay 按自己的时钟定 24 小时（§8.5） |
| 5 | **多余的接口**：`tenant_claim` 只为"升级时没配环境变量"的兜底而存在 | 多一个能改目录名的写接口 | 删掉；这种情况按 README 手动改名（§14.2） |
| 6 | **Worker 成了公开的 TCP 探测器**：`/api/activate` 会去连调用方指定的任意 `主机:端口`，错误里分得出"连不上""超时""对方乱回" | 有人拿 rapphub.com 去扫别人的端口 | 只收本站页面的请求、按来源限速、所有非 `ok`/`invalid` 的情况回同一句话（§11.3） |
| 7 | **激活端口可以被占满**：原来只有全局 64 条连接、5 秒超时 | 一台机器就能让所有人暂时激活不了 | 每来源同时 8 条、3 秒超时、一行最多 512 字节，可选只放行 Cloudflare 地址段（§8.6） |
| 8 | **`box` 的格式太松**：原来明文是一段 JSON | 解析器多一处可攻击的地方 | 明文就是 32 字节的哈希，`box` 解码后必须正好 60 字节，三个字段一个不能多（§8.6） |
| 9 | **ssh 命令注入**：容器名会拼进远端的命令行 | 配置文件被改了就能在 VPS 上执行任意命令 | 容器名只允许 `[A-Za-z0-9_.-]`，参数逐个传给 `ssh`（§8.5） |
| 10 | **邮件头注入**：邮箱里带换行就能往信里加头 | 用 relay 管理员的 Gmail 发任意内容 | 邮箱只收 ASCII、一个 `@`、无空白和控制字符（§10.3） |
| 11 | **激活页被嵌进别的网站、接入点参数被当 HTML** | 诱导点击、跨站脚本 | CSP、`frame-ancestors 'none'`、只用 `textContent`（§11.2） |
| 12 | **重置不吊销设备**，提醒里没说 | 管理员以为重置就把丢的电脑赶走了；那台电脑虽然进不来（它只有旧 key），但它和用户其他设备在局域网里仍互相认识 | 重置提醒里写明"丢了设备先吊销再重置"（§7.5） |
| 13 | **用户目录名来自调用方** | 路径穿越 | 只接受 64 位小写十六进制，且不能是 `default`（§8.5） |
| 14 | **TCP 端口上的慢连接**：连上不发字节、TLS 握手拖着不完成 | 占满连接数 | 3 秒内必须发第一个字节，10 秒内握完手；连接数和 QUIC 合起来算上限（§8.6、§8.9） |
| 15 | **多开一条路让上限翻倍**：每来源 16 条、入网限速如果 QUIC、TCP 各算各的 | 绕开限速试 key、占资源 | 合起来算（§8.9.4） |
| 16 | **yamux 的资源消耗**：对方开很多流、不读数据、发超大窗口更新 | 吃掉 relay 内存 | 流数、每流窗口、整条连接的缓冲都设上限，和 QUIC 的数值一致（§8.9.3） |
| 17 | **TCP 上没有 QUIC 的关闭码** | 设备分不清"被吊销""key 换了"和普通断线，可能拿旧 key 一直重试、被锁地址 | 关之前发一行 `close`，码和 QUIC 一样（§8.9.3） |

审查后各接口的全部输入：

| 接口 | 谁调 | 输入 |
|---|---|---|
| 设备 ↔ relay | 设备 | **不变** |
| 激活入口 `22026/tcp`，`{` 开头 | Worker | `op`、`id`、`box` |
| TCP 中继 `22026/tcp`，TLS 开头 | 以后的设备 | 和 QUIC 上的 L2 完全相同，外加 relay 发的 `close` 行 |
| 管理 API（本机套接字） | CLI，经 ssh | 现有命令，加 `tenant_get`、`tenant_invite`、`tenant_reset`、`tenant_remove`、`tenants`；参数只有 `tenant`、`id`、`seal`（加上 `devices`、`audit` 的过滤条件） |
| `/api/activate` | 激活页 | `relay`、`code`、`fp16` |

审查后仍然存在、而且是有意接受的（§13、§19）：公开的盐挡不住有名单的人反查；激活那一刻 key 经过 Worker；24 小时内拿到用户邮箱的人能抢先激活（会被用户发现）；激活入口没有 TLS（靠内容加密，路上的人只能拦）。

## 资料（2026-12-03 检索）

- RustDesk Server Pro 的功能和访问控制：https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/permissions/
- RustDesk Server Pro 1.5.0（设备组、用户级 ACL）：https://rustdesk.com/blog/enhanced-acl-in-rustdesk-server-pro-1-5-0
- Tailnet Lock 白皮书（控制面不可信时的做法，供以后参考）：https://tailscale.com/kb/1230/tailnet-lock-whitepaper
- Google：桌面应用的 OAuth 2.0（系统浏览器、回环地址、PKCE）：https://developers.google.com/accounts/docs/OAuth2InstalledApp
- Gmail API 发信（`raw` 字段、base64url）：https://developers.google.com/workspace/gmail/api/guides/sending
- "测试中"状态的应用，刷新令牌 7 天过期：https://groups.google.com/g/adwords-api/c/Z_kihrf6VCE
- Cloudflare Workers 的 TCP 连接 `connect()`：https://developers.cloudflare.com/workers/runtime-apis/tcp-sockets/
- Workers 的 `fetch()` 在生产环境忽略自定义端口：https://github.com/cloudflare/cloudflare-docs/issues/5998
- yamux 协议规格：https://github.com/hashicorp/yamux/blob/master/spec.md
