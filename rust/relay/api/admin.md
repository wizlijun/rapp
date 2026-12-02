# relay 管理 API（api 2）

只在 relay 本机：数据卷里的 `admin.sock`（0600）。从别处用，走 SSH：

```
ssh <ssh 地址> docker exec -i <容器名> rapp-relay api
```

`rapp-relay api` 从标准输入一行行读请求，转给 `admin.sock`，把回复一行行写到标准输出；读到 EOF 就退出。坏行（不是 JSON、不是对象、空行）回 `bad request`，接着读下一行。认证交给 SSH：能登录并 `docker exec` 的就是管理员。

样本：`samples/admin.ndjson`，每行 `{"note","req","reply"}`，`reply` 里的 `"*"` 表示"有值，值不固定"。`tests/samples.rs` 拿真 relay 逐条回放，CLI 的测试读同一份。

## 通用规则

- 一行 JSON 请求，一行 JSON 回复，最长 64 KiB。成功 `{"ok":true,…}`，失败 `{"ok":false,"error":"…"}`。
- 请求里有不认识的字段：`bad request`。relay 不收邮箱之类的账号信息。
- 任何命令都可以带 `"by":"<≤64 字符>"`：记进这次改动的审计，不验证。
- `tenant`、`id`、`seal` 都是 64 位小写十六进制。`tenant` 不能是 `default`（升级前那把单 key 的目录，只由 `key`、`rotate-key` 管）。
- 写操作先落盘再生效；写失败回 `{"ok":false,"error":"<出错原因>"}`，什么都不变（吊销例外：先在内存里生效）。
- 用户 id 怎么来、激活 id 和封装钥匙怎么来，见 `samples/vectors.json` 和规格 §6。relay 不推导这些，只存。

## 命令

| 命令 | 请求 | 成功回复 | 失败 |
|---|---|---|---|
| `info` | `{}` | `version`、`api`(2)、`fp`、`listen`、`tcp`（地址或 `"off"`）、`tcp_relay`、`ttl_hours`、`has_key`（default 用户有没有 key）、`tenants`、`enroll`、`devices`、`online` | — |
| `tenant_get` | `tenant` | `{"state":"none"}`；`{"state":"pending","expires","devices","online"}`；`{"state":"active","devices","online"}` | `bad tenant` |
| `tenant_invite` | `tenant`、`id`、`seal` | `{"expires"}`：没有就建目录；已有未用的激活记录就覆盖（旧链接作废）；过期 = 现在 + `ttl_hours` | `bad tenant`、`bad id`、`bad seal`、`id in use`、`tenant active`、`limit`（`max_tenants`，含未激活的） |
| `tenant_reset` | 同上 | `{"expires","stale"}`：作废 key，这个用户的设备标成 stale、立刻断开（关闭码 4），记下新的激活记录。不吊销 | `no tenant`、`bad id`、`bad seal`、`id in use` |
| `tenant_remove` | `tenant` | `{"revoked"}`：吊销它的全部设备并断开（关闭码 2）、释放设备 ID、目录挪到 `removed/<tenant>.<秒>/`，过了 `audit.keep_days` 删掉 | `bad tenant`、`no tenant` |
| `tenants` | `{}` | `{"tenants":[{"t","state","devices","online"}]}`，含 `default`（如果有） | — |
| `devices` | 可选 `tenant` | `{"devices":[{"fp","id","tenant","enrolled_at","last_seen","online","stale","revoked"}]}` | `bad tenant` |
| `audit` | 可选 `since`（`7d`/`12h`）、`tenant`（用户 id，或 `"relay"` 只看 relay 自己的）、`event`、`id` | `{"records":[…],"truncated":bool}`：不带 `tenant` 是全部；按时间排，只回最新的 10000 条，多了 `truncated` 为真 | `bad tenant`、`bad since` |
| `revoke` | `target`（指纹或设备 ID） | 不变；吊销进全局 `revoked.json`，换了谁的 key 都回不来 | 不变 |
| `unbind`、`enroll`、`set_join` | 不变 | 不变 | `set_join` 在只有其他用户、没有 default 时回 `multi-user` |

没有"直接设 key 哈希"的命令：key 哈希只能从激活入口进来（`activate.md`）。没有"设过期时间"的参数：relay 按自己的时钟定。

## 审计事件

用户的事件写进 `users/<tenant>/audit/`，relay 自己的写进 `audit/`。新事件：`tenant_invite`、`tenant_reset`（`stale`）、`tenant_remove`（`revoked`）、`activate`（`result`、`from`；`invalid` 记在 relay 那边）、`device_moved`（两边各一条）、`migrate`（升级搬家）。运行日志里用户 id 只写前 8 位。
