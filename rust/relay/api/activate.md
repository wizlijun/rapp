# 激活入口

relay 的 TCP 端口（默认 `0.0.0.0:22026`，和 UDP 同号）。连接按第一个字节分流：

| 第一个字节 | 交给 |
|---|---|
| `{` | 激活（本文） |
| `0x16` | TCP 中继（`tcp.md`；`tcp_relay: off` 时直接断开） |
| 别的，或 3 秒内没收到 | 断开 |

配置：`tcp`（地址或 `off`，环境变量 `RAPP_RELAY_TCP`）、`tcp_relay`（`RAPP_RELAY_TCP_RELAY`）、`activate.ttl_hours`（1–720，默认 24，`RAPP_RELAY_ACTIVATE_TTL_HOURS`）、`activate.allow`（CIDR 列表，空 = 谁都能连，`RAPP_RELAY_ACTIVATE_ALLOW` 用逗号分隔）。

## 协议

没有 TLS（Worker 的 `connect()` 认不了 relay 的自签证书）；安全靠内容本身。连上，发一行，收一行，relay 断开。

请求，三个字段，多一个少一个都是 `bad request`：

```
{"op":"activate","id":"<激活 id，64 位小写十六进制>","box":"<base64url，不带填充>"}
```

- `id` = `hex(HKDF-SHA256(激活码, "rapp activate id/1"))`，封装钥匙 = `HKDF-SHA256(激活码, "rapp activate seal/1")`；盐为空，输出 32 字节。
- `box` = nonce(12) ‖ AES-256-GCM(封装钥匙, nonce, 明文 = 32 字节 key 哈希, 附加数据 = `id` 的 ASCII) 的密文(32) ‖ 标签(16)，解码后 60 字节。
- key 哈希 = `SHA-256(HKDF-SHA256(key 的根, "rapp join/1"))`，和设备入网时 relay 算的一样。

回复：

| 回复 | 什么时候 |
|---|---|
| `{"ok":true,"proof":"<64hex>"}` | 收下了。`proof` = `hex(HMAC-SHA256(封装钥匙, "rapp activated/1" ‖ 0x00 ‖ id))`，调用方核对它才算成功 |
| `{"ok":false,"error":"invalid"}` | 激活 id 不存在、过期、`box` 解不开、已用过且这次的 key 哈希不同：一律这一句 |
| `{"ok":false,"error":"busy"}` | 限速或并发满了 |
| `{"ok":false,"error":"bad request"}` | 格式不对、一行超过 512 字节 |

- **重发**：同一个激活 id 已用过、这次的 key 哈希相同，照样回 `ok` 和同一个 `proof`，什么都不改。回复丢了可以原样重发。
- 一行（含换行）最多 512 字节；从连上算起 3 秒内没收到完整一行就断开，不回复。
- 限速：每个来源每分钟 60 次、同时 8 条；全部来源每分钟 600 次、同时 64 条。不按失败锁地址（请求都从 Cloudflare 的出口来）。
- `activate.allow` 不放行的来源：读到第一个字节就断开，不回复。
- 成功时写 `users/<tenant>/join`，激活记录里记下 `used`；审计 `activate` 记在这个用户下。`invalid` 记在 relay 自己的审计里，不带用户。
- 不认识的激活 id 也做一次同样的解密，回复时间和认识的差不多。

样本：`samples/activate.ndjson`（用 `samples/vectors.json` 里那组固定的激活码和 nonce），`tests/samples.rs` 拿真 relay 回放。
