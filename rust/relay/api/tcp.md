# TCP 中继（rapp-relay-tcp/1）

给 UDP 不通的网络用。和 QUIC 上的 relay 是同一套规矩，只是换了承载：TCP + TLS 1.3 + yamux。L2（一行行 JSON 的请求、回复、推送）和 L3（中继流里设备之间的 TLS）一个字不改。目前只有 relay 这一侧；设备这一侧以后做。

## 连接

1. 连 relay 的 TCP 端口（默认 22026，和 UDP 同号）。第一个字节必须是 TLS 握手（`0x16`）；`{` 是激活入口（`activate.md`），别的直接断开。`tcp_relay: off` 时 `0x16` 也直接断开。
2. TLS 1.3，SNI `rapp`，ALPN `rapp-relay-tcp/1`（不带 ALPN 也不行）。**双方都出示证书**，和 QUIC 一样：设备核对 relay 证书的指纹（key 的前半段），relay 按设备证书的公钥指纹认人，并要求设备证明持有私钥。TLS 1.2、没证书、私钥对不上、ALPN 不对：握手失败或握完立刻断开。10 秒内没握完就断。
3. 握手后跑 yamux（https://github.com/hashicorp/yamux/blob/master/spec.md）。**设备是客户端**（奇数号流），relay 是服务端（偶数号流）。

## 和 QUIC 的对照

| QUIC | TCP |
|---|---|
| 设备开双向流发请求（`enroll`、`register`、`connect`、`relay`、`center`） | 设备开一条 yamux 流，内容不变 |
| relay 开双向流推 `incoming`、`relayed` | relay 开一条 yamux 流，内容不变 |
| relay 开单向流推 `revoked`、`going_away`、`centers` | relay 开一条 yamux 流，写一行，关掉自己的写。设备**不得**在这条流上写，读完一行就关。看 `op` 分辨 |
| 连接关闭码和原因 | relay 先开一条流写 `{"op":"close","code":N,"reason":"…"}`，再 yamux GoAway、TLS close_notify、关 TCP。没收到这一行就断了，当作连接丢失 |
| 保活 10 秒、空闲 30 秒 | yamux 自己每 10 秒 ping 一次；relay 30 秒没收到任何字节就断开（不发 `close` 行） |
| 每连接 128 条并发流 | 设备开的流最多 128 条，第 129 条 relay 直接重置那条流，连接不断 |
| 一行最长 8 KiB；没入网 10 秒断开 | 同 |

关闭码和 QUIC 一样：`0` 正常（`replaced`、`stop`、`enroll timeout`）、`2` 已吊销、`3` 超限、`4` key 换了、`5` key 不对。

## 窗口和内存

yamux 规定每条流的窗口至少 256 KiB。relay 不让窗口再长：每条流最多缓冲 256 KiB（低于 QUIC 的 1 MiB）。整条连接的上限是 256 KiB × yamux 的流数上限（设备 128 + relay 自己开的 128 = 256 条，即 64 MiB）。这是 yamux 实现的下限，做不到 QUIC 的 4 MiB；实际占用取决于有多少条流在等慢的一方，中继流有背压，不读数据的一方只会让对面停下来，不会让 relay 越攒越多（`tests/tcp.rs` 的 `a_target_that_does_not_read_holds_the_sender_back`）。

## relay 里

- QUIC 和 TCP 上的设备是同一种在线设备：同一个指纹、同一个用户、同一张在线表。同一台设备两条路都连，后来的顶掉先来的（关闭码 0，`replaced`）。
- 中继流不分传输：QUIC 的一头可以接 TCP 的另一头。
- 按来源的连接数（16）、总连接数（4096）、入网限速和锁地址，QUIC 和 TCP 合起来算。
- 审计和运行日志多一个 `via`：`quic` 或 `tcp`。设备收到的回复里没有它。
