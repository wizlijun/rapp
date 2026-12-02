# relay 多用户 实现计划

**规格：** `docs/superpowers/specs/2026-12-03-rapp-relay-multi-user-design.md`（下文「§」指它，已确认）。
**分支：** `feat/relay-multi-user`，worktree `.worktrees/relay-multi-user`。
**顺序：** M0 → M1 → M1b → M2 → M3 → M4，每个阶段过了 §21 对应的测试再进下一阶段。不改版本号、不打 tag、不发版、不部署网站（CLAUDE.md）。完成后合并到本机 main 并推 origin。

## 执行方式

用户 2026-12-03：「按你推荐的来」「全部做完，中途不用问我」「完成后合并到 main 推送 github」。所以规格没写清楚的地方由我按推荐做法定，记在下面的「实现时定的」里，事后可以改。

## 实现时定的（规格没写清楚的地方）

| # | 问题 | 定法 |
|---|---|---|
| I1 | 激活码、relay 指纹参与 HKDF / HMAC 时用字节还是文本 | 一律用**原始字节**：激活码 32 字节、relay 指纹 32 字节；base32（RFC 4648，小写，不带填充）只是写进链接时的样子。HKDF 同 `key.rs`：盐为空，info = 标签的 ASCII，输出 32 字节 |
| I2 | 吊销名单"全局"（§8.1）又要"只推本用户的"（§8.3），设备换用户时还要给旧用户推 `revoked`（§8.2） | 全局 `revoked.json`（`[{fp, at}]`）是握手时的闸门；每个用户的 `devices.json` 照旧留着自己被吊销设备的记录（`revoked: true`）。设备换走时，在旧用户的 `devices.json` 留一条 `revoked: true, moved: true` 的墓碑（不进全局名单）。推给某用户的 `revoked` 名单 = 这个用户 `devices.json` 里 `revoked` 的指纹。设备以后拿旧用户的 key 再回来，墓碑换成正常记录 |
| I3 | 配置项的名字（§8.5 写 `activate.ttl_hours`，§8.6 写 `tcp`、`tcp_relay`、`activate_allow`，§21 写 `activate: off`） | 配置文件：`"tcp": "0.0.0.0:22026"` 或 `"off"`，`"tcp_relay": true/false`，`"activate": {"ttl_hours": 24, "allow": ["CIDR", …]}`。环境变量：`RAPP_RELAY_TCP`、`RAPP_RELAY_TCP_RELAY`、`RAPP_RELAY_ACTIVATE_TTL_HOURS`、`RAPP_RELAY_ACTIVATE_ALLOW`（逗号分隔）。§21 的"`activate: off` 时不听"按 `tcp: off` 测 |
| I4 | 旧数据卷里被吊销的设备 | 搬家时把旧 `devices.json` 里 `revoked: true` 的指纹也写进全局 `revoked.json`（时间用当时），设备记录照旧留在管理员目录 |
| I5 | M0 ④ 要用户本人的 Google 账号在浏览器里授权，「内部」同意屏幕还要 Workspace 组织 | 我做不了真授权。把 CLI 的授权、发信、删信流程按 Google 文档实现，用本机假 Gmail 服务器测全流程；④ 记为「待用户实测」写进 `tasks/todo.md`，不当作"不通过"，继续往下做 |
| I6 | M0 ③ 要部署一个 Worker 并在 VPS 上开 22026/tcp | 用 `cf` 部署一个**单独的、临时的**探针 Worker（不碰 `rapphub-site`），VPS 上临时起一个监听；测完删掉。做不了（没登录、防火墙不通）就记录原因，同 I5 处理 |
| I7 | M0 ② 线上镜像里还没有 `rapp-relay api` | 用线上容器验证 `ssh … docker exec -i …` 的标准输入输出往返、退出码、超时；`api` 子命令本身在 M1 用本机测试覆盖 |
| I8 | M4 "relay 镜像发新版本"、"官网随下次部署带上激活页" | 版本号、镜像标签、网站部署都归发版 session / 用户（CLAUDE.md）。M4 只写文档、合并、推送；线上升级写进 `tasks/todo.md` |
| I9 | §21 M2/M3 的"真发一封、真激活、设备真入网" | 依赖 I5、I8，记为待用户实测；本机用假 Gmail、假 relay / 真 relay 跑完整流程 |
| I10 | `tenants` 和 `devices` 里 `default` 目录 | 照常列出（`t` 为 `default`）；`tenant_get/invite/reset/remove` 不接受它（§8.5） |
| I11 | 每用户审计的读取 | `audit` 命令和 `rapp-relay audit`：不带 `tenant` 读全部（relay 的和每个用户的，按时间合在一起）；`tenant` 是用户 id 时只读那个用户的；`tenant` 是 `"relay"`（命令行 `--tenant relay`）时只读 relay 自己的 |
| I12 | `audit` 命令"按行流式返回"（§8.5）和"一行请求一行回复"的协议冲突 | 一行回完：`{"ok":true,"records":[…],"truncated":bool}`，只回最新的 10000 条，多了 `truncated` 为真。要全部就在 VPS 上用 `rapp-relay audit` |
| I13 | TCP 中继"每流 1 MiB、每连接 4 MiB"（§8.9.3）在 yamux 上做不到 | yamux 规定每条流的窗口至少 256 KiB，`yamux` crate 还要求连接窗口 ≥ 256 KiB × 流数上限；流数到了上限它会断掉整条连接，而规格要的是"重置那一条流"。所以：relay 自己数设备开的流，第 129 条直接重置；yamux 的流数上限设为 2 × 128（另一半给 relay 开的推送和中继流）；每条流窗口固定 256 KiB（不自动增长，低于 1 MiB），连接窗口 = 256 × 256 KiB = 64 MiB，这是 yamux 的下限。中继流有背压，实际占用只取决于有多少流在等慢的一方（测试 `a_target_that_does_not_read_holds_the_sender_back`）。写进 `api/tcp.md` |
| I14 | M1b "只改 `rust/relay/`"（§15），但 TLS 配置在 `rapp-wire` | 在 `rapp-wire::tls` 加 `ALPN_RELAY_TCP`、`tcp_server`、`tcp_client`、`fp_of_certs` 四个公开项，只加不改；设备那一侧以后直接用 |
| I15 | 审计、日志里的 `via`（§8.9.4）会不会进回复 | 只进审计和运行日志，设备收到的回复一个字不变（U22；`tests/tcp.rs` 的 L2 对照会抓到） |
| I16 | `max_devices_per_tenant`（64）对 `default` 用户算不算 | 算。升级前已入网的设备不受影响（上限只在新入网时查）；一个 key 下超过 64 台的老 relay 要把这个数调大（README 写明） |
| I18 | §10.1 写 Python 3.10+ | 写成 3.9 也能跑（macOS 自带的是 3.9），只用标准库；不用 3.10 的语法 |
| I19 | 激活信的发信失败、删副本失败、重发的确认文字（§7.3–§7.6、§12.3） | 按规格的意思写在 CLI 里，测试钉住两封信的正文（§12.1 逐字） |
| I20 | §11.1 让官网 Worker 加一个入口脚本 | `cf` 对带入口脚本的项目要另装构建工具（`@cloudflare/vite-plugin` 或 `wrangler`，后者要装 workerd，之前被拒），也不再接受 `cf deploy ./dist`，会打断发版 session 的部署。所以激活页、Worker、测试都做完，但 `cloudflare.config.ts` 不动、`build.mjs` 默认不带激活页（`RAPP_SITE_ACTIVATE=1` 才带）；接通步骤写在 `website/README.md`「Activation page」和 `tasks/todo.md`，由用户决定何时切换 |
| I21 | 激活页的「暂时连不上」和 `/api/activate` 的回复码 | 200 `{endpoint,key}`；410 `invalid`；400 `bad request`（页面当作链接不完整）；429 限速、503 其他一切（页面都显示「暂时连不上」并让按钮可以再点）。没收到回复（连不上、断开、5 秒没回）才原样重发一次；收到 `busy` 之类不重发 |
| I17 | 激活入口回完一行就关连接，客户端多发的字节会让 TCP 发 RST，回复可能丢 | 回复后先关写、再读掉对方剩下的（最多 4 KiB、最多 1 秒）再关 |

## M0 验证

- [ ] ① `rust/relay/api/samples/vectors.json`：relay 指纹 + 邮箱 → 用户 id；激活码 → 激活 id、封装钥匙；nonce + key 哈希 → `box`、`proof`；根 + 指纹前 16 字节 → key、key 哈希（含 `derivation_is_pinned` 那组）。Rust（`rust/relay/src/tenant_crypto.rs` 的单元测试）、Python（`tools/rapprelay-admin/test_rapprelay_admin.py`）、JavaScript（`website/activate-crypto.mjs` + `website/activate.test.mjs`，WebCrypto）各自读同一份文件
- [ ] ② ssh + `docker exec -i` 往返（I7）
- [ ] ③ Worker `connect()` 到 VPS 的 TCP 端口收发一行（I6）
- [ ] ④ Gmail 三种同意屏幕实测（I5）
- 结果写进 `tasks/todo.md`

## M1 服务层（`rust/relay/`）

1. `tenant_crypto.rs`：§6 的推导、`box` 解封、`proof`
2. `store.rs` 重写成 `Users`：`users/<id>/{join,activation,devices.json,audit/}`、全局 `revoked.json`、四张内存索引（key 哈希、激活 id、指纹、设备 ID → 用户）、坏目录改名 `.bad`、过期激活清理、`removed/`。`Registry` 接口改成带用户的版本，server、admin 跟着改
3. `migrate.rs`：§14.1 搬家（`.migrating` 可重做），`RAPP_RELAY_ADMIN` 校验；I4
4. `server.rs`：入网按 key 哈希找用户、设备换用户（I2）、每用户上限、`lookup` 只在本用户里找（别人的和不存在的同一回复、同一退避）、`revoked` 按用户推、`key_changed` 按用户
5. `audit.rs`：一个写入器对应一个目录；relay 级一个，每个用户一个（懒建），总量上限按整个数据卷；新事件
6. `config.rs`：I3；`max_devices` 10000、`max_devices_per_tenant` 64、`max_tenants` 5000
7. `admin.rs`：`tenant_get/invite/reset/remove`、`tenants`、`devices` 的 `tenant` 过滤、`audit`、未知字段拒绝、`by`；`rapp-relay api`；`key`/`rotate-key` 只管 `users/default`
8. `activate.rs`：TCP 激活入口（第一个字节 `{`），一行、512 字节、3 秒、限速和并发、`activate.allow`、幂等、`proof`
9. `api/admin.md`、`api/activate.md`、`api/samples/admin.ndjson`
10. 测试：`tests/tenants.rs`、`tests/activate.rs`、`tests/migrate.rs`；`abuse.rs`、`admin.rs`、`secrets.rs` 补用例；现有测试全过

## M1b TCP 中继

1. `link.rs`：`Link`（开双向流、开"推送"流、收流、带码关闭、对端地址、对端证书指纹），QUIC 和 TCP 各一份；server 里不再直接用 `quinn::Connection`
2. `tcp.rs`：监听、按第一个字节分流、TLS 1.3（双向证书、ALPN `rapp-relay-tcp/1`、10 秒）、yamux（relay 是服务端）、`close` 行、10 秒 ping / 30 秒空闲、流数和窗口上限
3. 连接数、限速 QUIC 和 TCP 合算；日志和审计加 `via`
4. `api/tcp.md`；测试用 TCP 设备端 `tests/common/tcp.rs`；`tests/tcp.rs`：分流、握手、L2 全套两种传输各跑一遍、混合中继、关闭码、上限、保活；bench、soak 加 TCP

## M2 CLI（`tools/rapprelay-admin/`）

单文件 Python 3.9+（I18）、只用标准库：`setup`、`add`、`reset`、`hash`、`gmail login/logout`；ssh 传参不拼 shell；Gmail 回环 + PKCE；发信后永久删除；README；测试用假 Gmail、本机 relay（`config.json` 的 `relay.command` 或环境变量 `RAPPRELAY_ADMIN_RELAY_COMMAND` 指向本机 `rapp-relay --data … api`；`RAPPRELAY_ADMIN_HOME` 换配置目录）、node 跑 `activate-crypto.mjs` 模拟激活、`probe --id` 当设备

- [x] 完成：`python3 -m unittest discover -s tools/rapprelay-admin` 19 个测试过。端到端测出一个 relay 的问题：唯一的用户被重置后 relay 上一个 key 都没有，旧设备拿旧 key 回 `no key` 而不是 `key changed`（§8.2 表）。已修（`try_enroll` 对 stale 设备跳过"没有 key"的判断），补了 `tenants.rs` `the_only_user_reset_still_tells_its_old_devices_key_changed`

## M3 激活页（`website/`）

- [x] 完成（未上线，I20）：`node --test website/` 33 个测试过，含对真 relay + probe 设备的端到端

`activate.html`、`activate.js`、`activate-crypto.mjs`、Worker 入口 `worker.mjs`（`/api/activate`，其余交给静态资源）、`cloudflare.config.ts` 加入口和限速绑定、`build.mjs` 带上新文件、`_headers`；测试：向量、页面行为、假 relay

## M4 收尾

- [x] 文档跟改完；`smoke.sh` 第 9 项只对本机编译的 relay 验证过（本机没有 Docker）；上线事项见 `tasks/todo.md`「待用户（多用户上线前）」

`docker/relay/README.md` 多用户一节、`docker-compose.yml` 注释、`smoke.sh`；规格 §17 的文档跟改；`tasks/todo.md` 记待用户实测的事；合并、推送
