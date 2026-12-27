# rapp-edge：JetKVM 上的极简 rApp 设计

2026-12-27。草稿是森·太一（rApp PM）写的，小弟照它做完了第 1 期和第 2 期，整理成这一份。**小弟定** 标的是草稿没说、实现时定下的。体积和内存都是实测（§3.6）。

东家原话：「开工，做完了给我装上，然后告诉小布应该怎么做、在哪里访问。」

## 1. 意图

东家要在 JetKVM（192.168.8.188，接着一台 Mac mini 当硬件 KVM）上跑一个极简的 rApp，替掉 Tailscale。东家任何一台经中继的 rApp 设备都能直接访问、操控它，包括 KVM 网页里的视频和键鼠。

## 2. 硬约束（小布实测）

- Rockchip RV1106，单核 32 位 ARMv7（Cortex-A7，neon/vfpv4/hard-float）。
- Linux 5.10.160 + BusyBox + uClibc 1.0.31，没有 glibc，没有 systemd。
- 内存 199 MB（可用 154 MB），没有 swap；/userdata 剩 11 GB。
- 开机钩子：/oem/usr/bin/RkLunch.sh 在 network_init 之前，同步执行 /userdata/init.d/S??* start。刷固件 /userdata 不丢。
- JetKVM 的网页和信令走 TCP 80，视频和键鼠走 pion/webrtc（UDP + ICE + DTLS + DataChannel）。
- 只有 root。
- 不改 JetKVM 的固件和它自己的程序，只往 /userdata 放东西。

## 3. 第 1 期：rapp-edge 本体

### 3.1 留什么、砍什么

- 留：连中继、设备密码登录、PTY 终端、CLI、TCP 端口共享（rapp share）、设置命令（rapp password set --stdin、rapp relay set、rapp connect）。
- 砍：Host、AI 工具、巡检、画布、文档、能力目录、截屏、推送、语音、界面、在线升级、中心服务。
- 做法：cargo feature。rapp-service、rapp-term、rapp-cli 都加默认 feature `full`。edge 版用 `--no-default-features --features rapp-service/edge,rapp-cli/edge`，不编 rapp-patrol、rapp-canvas、rapp-docs、rapp-who、rapp-gather、rapp-applock、rapp-push、rapp-update、rapp-ctx、rapp-client-core、pulldown-cmark。默认编出来的 Mac、Windows、Linux 包和以前一样。
- rapp-service 里 `#[cfg(feature = "full")]` 挡掉的模块：ai_usage、app_cmd、auth、awake、canvas、center_backup、center_doc、chat、companion、components、diag、docs、gather、host、load、metric、outbox、peek、push、res、sink、system_checks、update、update_mac、update_win、update_linux、who。这些模块的 IPC 请求、peer Op、State 字段和后台任务也一起挡掉。edge 版收到这些请求，和老版本收到不认识的请求一样回答。**小弟定**
- screen 模块留着（自成一体，挡掉要改的地方太多），在 JetKVM 上它什么也不做。**小弟定**
- `Said`、`Coded`（给人看的原因）从 host/settings.rs、components/mod.rs 挪进新的 said.rs：edge 里 labels 也要用。原来的路径照样 `pub use`。**小弟定**
- rapp-term 的 `full` 管 rapp-ctx 和 rapp-patrol：edge 里接手终端的「谁的」一列是空的，项目标记不做。**小弟定**
- rapp-cli 的 edge 版只有 share/unshare/hosts/connect/password/relay/pipe/term，用法说明也只列这些。`rapp term open --used` 在 edge 里回答「这台设备上没有 Host」。**小弟定**

### 3.2 编译

- 目标 armv7-unknown-linux-musleabihf，全静态（不碰 uClibc）。
- `[profile.edge]`：opt-level="z"、lto="fat"、codegen-units=1、panic="abort"、strip。
- 草稿写的是在 Docker 里编。这台 Mac 的沙箱里起不了 colima，所以改成**在 Mac 上直接交叉编**：Rust 自带 musl 的 crt 和 libc，rust-lld 链接；C 的部分（ring、tmux、libevent、ncurses）用 zig cc 编。zig 0.13.0 从 PyPI 的 ziglang wheel 拿（ziglang.org 被代理挡了），sha256 写死在脚本里。rustup 装不上目标时，从 static.rust-lang.org 下 rust-std，对过 .sha256 后当私有 sysroot 用。**小弟定**
- `scripts/package-edge.sh` → `dist/rapp-<版本>-linux-armv7-edge.tar.gz` 和 `-SHA256SUMS`。源码用 `git archive HEAD`，不用工作区。cargo 的 target 目录在缓存里（默认 ~/Library/Caches/rapp-edge），不进任何 checkout 的 rust/target。打包时核对每个程序都是 ARM EABI5 静态程序，不是就停。
- 打 tar 不带 macOS 的扩展属性和 ACL：BusyBox tar 不认。

### 3.3 终端

- rapp-term 要一个「窗口」：无界面 Linux 用 tmux（linux-arm64-headless 规格 §3）。JetKVM 没有 tmux，包里带一个静态的 tmux 3.5a（libevent 2.1.12、ncurses 6.5，`scripts/edge/build-tmux.sh`，源码对 sha256）。
- ncurses 的 terminfo 先找 /userdata/rapp/share/terminfo，再找系统的几个目录。包里带 xterm-256color、xterm、screen-256color、screen、tmux-256color、tmux、vt100、linux 这几项，从打包机的 /usr/share/terminfo 拷。编进 tmux 的 fallback 不行：macOS 自带的 tic 编不了新的 terminfo.src。**小弟定**
- **这个平台允许以 root 跑。** 无界面包的 install.sh 不许 root，是怕普通电脑上终端用 root 开、权限太大。JetKVM 上只有 root，没有别的用户可以换；它本来就是一台单用途的设备，进得来的人本来就有 root。rApp 的门是中继 key 加设备密码（安全基调：中继是门）。

### 3.4 安装和自启

- 目录：/userdata/rapp/ 放程序，/userdata/rapp/data/ 放数据（RAPP_HOME），/userdata/rapp/log/ 放日志，/userdata/rapp/run/ 放 pid，/userdata/rapp/home/ 在开机时没有 HOME 的情况下当终端的家目录。**小弟定**
- /userdata/init.d/S95rapp start：把守护脚本 rapp-keep 放到后台，马上返回，不卡 RkLunch.sh。rapp-keep：
  1. 等网络：/proc/net/route 里有默认路由就算通，每 5 秒看一次，一直等。草稿里的「能解析或连得上中继」没做：中继地址是 IP 加端口，有默认路由以后连不上，交给服务自己重连。**小弟定**
  2. 起 rapp-service，退出后隔 5 秒、10 秒、30 秒、1 分钟、2 分钟重开，以后每 5 分钟一次。一次跑满 5 分钟算正常，下一次又从 5 秒开始。**小弟定**
  3. 日志：keep.log（守护脚本自己）、service.out（服务的标准输出），各 1 MB 滚动、留 .1、.2 两份旧的，加上当前的一共 3 份。服务自己的 service.log 在 edge 版里是 1 MB、留一份旧的（服务现成的滚动只留一份）。**小弟定**
- S95rapp stop：先写 run/stopping，再停守护脚本、日志滚动和服务（TERM，10 秒不走再 KILL）。tmux 和里面的终端不停，下次 start 找回来。
- install.sh：先 stop，再把程序拷进 /userdata/rapp/，S95rapp 拷到 /userdata/init.d/，然后 start。数据、日志、开着的终端都留着。再跑一遍新包的 install.sh 就是升级。
- uninstall.sh：删程序和开机脚本，数据、日志、tmux 和开着的终端都留着；`--purge` 什么都不留。
- 第一次设置：rapp password set、rapp relay set <地址:端口> <key>、rapp connect，把连接串贴到东家 Mac 的「添加设备」。
- 不做在线升级：手动换包。

### 3.5 第 1 期做完能干什么

东家的任意 rApp 设备经中继：在 JetKVM 上开终端、跑命令，借 JetKVM 的 TCP 端口（80 网页、22 SSH）。KVM 网页能打开、能登录；视频和键鼠要第 2 期。

### 3.6 体积和内存（实测，0.15.285，edge profile）

体积是含第 2 期的包；内存是小布 12-27 在 JetKVM 实机上跑 smoke.sh 打出的 VmRSS（开着一个终端）。

| 程序 | 文件大小 | 同样 profile 的 full | 草稿估计 | 实机 VmRSS |
|---|---|---|---|---|
| rapp-service | 3,379,172 字节（3.4 MB） | 8.6 MB | 3–6 MB | 3,320 kB |
| rapp-term | 2,450,456 字节（2.5 MB） | 2.5 MB | 1–2 MB | 约 2,400 kB，跑着两个 |
| rapp-cli | 1,273,896 字节（1.3 MB） | 2.8 MB | 1–2 MB | 用完就退出 |
| tmux 3.5a | 941,092 字节（0.9 MB） | — | 约 1 MB | 1,276 kB |

整包 tar.gz 约 4.2 MB。常驻一共约 9.4 MB，比草稿估计的服务 10–20 MB 还少，154 MB 可用内存很宽裕。视频转发时的内存和 CPU 还没量。

### 3.7 验收和测试

- `smoke.sh`（包里带）：三个程序和 tmux 能起，rapp-service 起来，password set --stdin，connect 打出连接串，relay、share 能用，开一个终端、在它的 tmux 窗口里打字、用 rapp term read 读回来，打出各进程的 VmRSS，服务停了终端还在，服务再起来能找回终端。
- `scripts/test-edge.sh <tar.gz>`：在 Docker 里（QEMU binfmt，`busybox:1.36.1-uclibc` 的 linux/arm/v7，和 JetKVM 一样是 BusyBox + uClibc）跑 smoke.sh，再跑一遍 install.sh、S95rapp start/status/stop。
- 小布 12-27 在 JetKVM 实机上跑了 smoke.sh，功能全通：rapp-service、rapp-cli 0.15.285，静态 tmux 3.5a，服务起来，设密码，出连接串，查中继和分享，term open/read/ls，服务重启后终端还在、能重新找到。唯一一条 FAIL 是 smoke.sh 自己写错了：rapp-term 只认子命令，要用 `rapp-term version`，不是 `--version`。已改。
- JetKVM 的 BusyBox 没有 scp：INSTALL 里改成用 `ssh … 'cat > 文件' < 文件` 拷。
- test-edge.sh（容器）还没跑，沙箱里起不了 colima。

## 4. 第 2 期：让 KVM 网页的视频和键鼠经中继通

### 4.1 为什么只转 TCP 80 不够

浏览器打开 http://localhost:<借来的端口> 以后，网页经 80 端口的 WebSocket 和 JetKVM 交换 SDP 和 ICE 候选。JetKVM 给的候选是 192.168.8.188:<随机 UDP 端口> 这样的局域网地址，远端的浏览器到不了，ICE 失败，视频和键鼠就断了。

### 4.2 几种做法（草稿）

| 做法 | 怎么通 | 结论 |
|---|---|---|
| A. 信令里改候选 + 借 UDP 端口 | 转发 80 的 WebSocket 时把 JetKVM 的候选改成 127.0.0.1:<本机 UDP 端口>；UDP 经 rApp 的连接送到 JetKVM 上的 rapp-edge，再发给 pion | **做的是这个** |
| B. 中继上跑 TURN | JetKVM 和浏览器都用 TURN 的中继候选 | 本地模式配不了 STUN/TURN，排除（§4.5） |
| C. ICE-TCP | pion 出 TCP 候选，借 TCP 端口 | JetKVM 没开 ICE-TCP，排除（§4.5） |
| D. 虚拟网卡 | 东家设备上建虚拟网卡 | 工作量最大，留到要「整个局域网都通」再说 |
| E. SOCKS 代理 | 浏览器走 SOCKS | WebRTC 不走 SOCKS 的 UDP，不推荐 |

### 4.3 实机查回来的（小布 12-27，JetKVM app 0.5.6，只读）

1. 信令走 ws://<host>/webrtc/signaling/client。answer SDP 里没有 a=candidate: 行，候选是单独的 JSON 消息（Trickle-ICE），样例：
   `{"type":"new-ice-candidate","data":{"candidate":"candidate:1291721842 1 udp 2130706431 192.168.8.188 38846 typ host ufrag <UFRAG>","sdpMid":"0","sdpMLineIndex":0,"usernameFragment":null}}`
   首包是 `{"type":"device-metadata","data":{"deviceVersion":"0.5.6"}}`；浏览器发 `{"type":"offer","data":{"sd":"<base64>"}}` 和 new-ice-candidate。
2. 本地模式不能填 STUN/TURN：kvm_config.json 和设置页都没有；前端本地模式写死 new RTCPeerConnection({})。B 排除。
3. 没开 ICE-TCP：只有 1 条 udp typ host 候选。C 排除。

所以第 2 期定做法 A：rApp 转发 80 端口时，只改 type 为 new-ice-candidate、地址是 JetKVM 自己局域网 IP 的那几条 JSON 消息里的 candidate 字段（IP 和端口换成本机 127.0.0.1:<本机 UDP 端口>），别的消息原样转。JetKVM 升级改了消息格式（看 device-metadata 的 deviceVersion），认不出就原样转、在共享上标「视频可能连不上」，不猜。

### 4.4 做成的样子

- **写法**：`rapp share 80 --proto kvm`。`kvm` 是一种新协议，它是网页（地址是 http://localhost:<端口>，界面当网页显示）。草稿里「80 是网页 + 信令，候选里的 UDP 也跟着转」就是它。
- **在访问端改候选。** 只有访问端知道自己开的 UDP 端口，改写放在 rapp-ports（Mac/Windows/Linux 服务和手机里的 hub 共用这一份），JetKVM 上什么都不读、不改。JetKVM 自己的地址由设备端告诉访问端：forward 到 kvm 共享时，回复是 `{"ok":true,"kvm":{"addrs":[…本机 IPv4…]}}`。别的共享的回复不变。**小弟定**
- **只读信令这一条连接。** kvm 共享的连接，访问端先读浏览器的 HTTP 请求头：是 `GET /webrtc/signaling/client` 而且要升级成 WebSocket，才按下面处理；别的请求（网页、静态文件）读完头就原样拼接。浏览器的 WebSocket 不和普通 HTTP 共用 keep-alive 连接，所以只看每条连接的第一个请求。
- 转给 JetKVM 前，去掉请求里的 `Sec-WebSocket-Extensions`：不谈压缩，消息才读得出来。**小弟定**
- JetKVM 回来的方向：101 的响应头原样转；之后按 WebSocket 帧读。完整、没分片、没压缩、没掩码的文本帧交给改写；别的帧（分片、二进制、ping/pong/close、超过 1 MB 的）照字节转。
- **首条消息决定认不认**：`device-metadata` 且 `deviceVersion` 以 `0.5.` 开头才认。认了以后，每条 `new-ice-candidate` 里，传输是 udp、地址是 JetKVM 自己的 IPv4 的候选，地址和端口换成 `127.0.0.1:<端口>`，这个端口是访问端为这个候选地址开的 UDP 端口（同一个地址只开一个）。只替换 candidate 字符串，消息的其余字节不动。别的候选（IPv6、mDNS、tcp、别的机器的）原样。
- **认不出**（版本不是 0.5.x、首条不是 device-metadata、不是 JSON）：整条连接原样转，访问端记 `kvm_signaling seen=unknown`，并告诉设备端。设备端在这个共享上记「视频可能连不上（JetKVM <版本> 的信令认不出）」，`rapp share` 那一行下面、`list_shares` 的 `warn`、访问端 `rapp hosts` 那一行都显示。下一次认出来了就去掉。
- **UDP 走流，不走 QUIC 数据报。** 草稿写的是数据报。查代码发现：经中继时，rApp 的连接是中继把两边的流拼起来（relay/src/server.rs 的 splice），中继不转数据报；走 TCP 中继时是 yamux，根本没有数据报。只有局域网直连才有数据报，可东家正是不在一个网里。所以 UDP 走同一条 rApp 连接上单独开的一条流（新 Op `kvm_udp`），一帧一个数据报：2 字节长度、4 字节 IPv4、2 字节端口、负载。**小弟定**
- **不排队，排不上就丢。** 两边各有一个 512 帧的队列，满了新来的就丢，像拥堵的 UDP 一样。链路慢的时候丢包，不攒延迟；WebRTC 自己会降码率、要关键帧。地址 0.0.0.0:0 的帧是给设备端的 JSON 便条（认没认出）。
- **超过 MTU**：走流，链路的 MTU 管不着单个数据报的大小；单个负载最多 65529 字节，再大的丢掉（浏览器和 pion 的包远小于这个数）。
- **设备端只往自己的地址发**：kvm_udp 里目标地址不是本机 IPv4 的帧一律丢，只把回信转给发过的地址。kvm_udp 不能拿来当跳板去碰局域网里别的机器。它走和 forward 一样的检查点（要分享了、要允许这台设备），而且共享必须是 kvm（否则回 `not kvm`）。
- **同一时间一个浏览器。** 访问端一个共享只放一条信令连接；设备端一个共享只放一条 kvm_udp（第二个回 `busy`）。被挡的浏览器收到 `409`，正文中英文各一句「这台 JetKVM 已经有一个浏览器在看了：同一时间只能开一个。先关掉那个页面再试。」。关掉第一个以后马上就能开。
- 优先级：kvm_udp 和 forward 一样，经中继时让着终端会话。
- 日志：访问端 `kvm_open`、`kvm_signaling`、`kvm_busy`、`kvm_no_udp`、`kvm_close`（发了几个、收了几个、丢了几个）；设备端 `kvm_udp_open`、`kvm_udp_close`（另有被拒的个数）。
- 对方是老版本：老的访问端看到 `kvm` 不认识，当 http 网页借，网页能开，视频不通；老的设备端收到 `kvm_udp` 回 unknown op，访问端照普通网页转，记 `kvm_no_udp`。
- 界面没改：共享的协议菜单只有 http/https/tcp/ssh，kvm 共享显示「kvm」，地址照样能点开。

### 4.5 东家的设备要多新

东家的 Mac、手机里的 rApp 要升级到包含这次改动的版本：本分支合进 main 以后发的第一个版本（比 0.15.285 新）。中继不用动。JetKVM 上装第 2 期的包。

### 4.6 测试

- `rust/ports/src/kvm.rs` 单测：候选改写（只改 JetKVM 的 udp 候选，别的不动）、首条消息认不认、只改 candidate 字符串、请求头判断和去掉压缩、WebSocket 帧转发、UDP 帧编解码、设备端一个共享一个会话和标记。
- `rust/ports/tests/kvm.rs`：假 JetKVM（本地 WebSocket 服务发 §4.3 的样例消息，101 和头几条消息一起发；候选指向的地方是 UDP 回声）。真的访问端（carry → kvm::carry）加真的设备端 UDP（kvm::serve_udp）。测：候选改对、UDP 来回、认不出整条原样转、第二个浏览器收到 409、第一个走了第二个能进、网页本身和不是 kvm 的共享原样转。
- `rust/testkit/tests/kvm_share.rs`（真服务）：forward 到 kvm 共享回地址、别的不回；kvm_udp 只给分享了的、允许了的、kvm 的共享；一次一个；只往本机地址发；便条标记和去掉。
- `rust/testkit/tests/kvm_two.rs`（两个真服务）：A 把假 JetKVM 分享成 kvm，B 用 hosts 借到本机端口；浏览器在 B 上开网页、开信令，候选改成 B 的 UDP 端口，UDP 经 A 到 JetKVM 再回来；第二个浏览器 409。机器上要有一个不是回环的 IPv4，没有就跳过。

### 4.7 没验证

- 真浏览器（Chrome、Safari、Firefox）接受 127.0.0.1 的候选、从本机地址发 STUN 到 127.0.0.1：没有在这台 Mac 上开真浏览器试。pion 的本地测试常这样用，按理能通。
- 真 JetKVM 0.5.6 的信令和视频：要小布在实机上试。
- 视频走中继的码率、单核 CPU 能不能顶住：要在实机上看帧率。

## 5. 不做的

- 在线升级、中心服务、Host、AI 工具都不上 JetKVM。
- 不动 JetKVM 自带的程序和固件，只往 /userdata 放东西。
- 不做虚拟网卡。

## 6. 风险

- 内存：空闲时实测常驻约 9.4 MB（§3.6），不是问题。视频转发时的还没量。
- 单核 CPU：视频经 rapp-edge 要走 TLS/QUIC 加密，可能和 JetKVM 自己的编码抢 CPU。
- 带宽：中继默认不限速（relay_bps_* 都是 0）；中继服务器的出口带宽要够几 Mbps。
- 安全：KVM 网页等于 Mac mini 的键鼠和屏幕。共享只 `--allow` 东家自己的设备，JetKVM 网页的密码开着，SSH 只用密钥。kvm_udp 只到 JetKVM 自己。
