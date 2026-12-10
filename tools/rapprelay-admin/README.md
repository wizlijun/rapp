# rapprelay-admin

用邮箱给 relay 开用户：你输一个邮箱，对方收到一封激活信，自己生成 key。你从头到尾看不到他的 key。

- **开通**：`rapprelay-admin add 对方的邮箱`。对方 24 小时内打开信里的链接，拿到接入点和 key
- **重置**：`rapprelay-admin reset 对方的邮箱`。他的旧 key 立刻失效、设备马上断开，再收到一封新的激活信
- **不留底**：这台电脑上不存邮箱、不存 key、不存激活链接。每封信发完，立刻从「已发送」里永久删除
- 一个文件，只要 Python 3.9 以上，不用装任何包

## 先做这三件事

**1. 升级 relay，并带上你自己的用户 id。** 先算出你的 id：

```
rapprelay-admin hash 你的邮箱 --ssh ops@relay.example.com
```

把打出来的那串填进 relay 的 `RAPP_RELAY_ADMIN` 环境变量，换上新镜像，重启。你原来的 key 和设备都归到你名下，照常能用，不用重新输 key。不填也能升级，只是原来的设备以后不能按邮箱重置。

**2. 放行 22026/tcp。** 防火墙和云服务商的安全组里都要放行。激活靠它，原来的 22026/udp 照旧。

**3. 准备一个发信用的 Gmail。** 建议专门开一个，只用来发激活信：

1. 打开 [Google Cloud 控制台](https://console.cloud.google.com/)，新建一个项目
2. 「API 和服务」→「库」，搜 Gmail API，点启用
3. 「OAuth 同意屏幕」：Workspace 账号选「内部」；个人 Gmail 选「外部」，再点「发布应用」。不发布的话，授权 7 天就过期，到时候工具会让你重新登录一次
4. 「凭据」→「创建凭据」→「OAuth 客户端 ID」，类型选「桌面应用」
5. 记下客户端 ID 和客户端密钥

## 第一次运行

```
rapprelay-admin
```

它会一步一问：relay 的 ssh 地址、接入点（用户设备上填的地址，比如 `relay.example.com:22026`）、Gmail 的客户端 ID 和密钥。然后打开浏览器，你登录发信用的 Gmail，点「允许」。最后可以给自己发一封测试信。

授权时会要两项权限：发信，和永久删除。删除只用来把刚发出的激活信从「已发送」里删掉，免得有人翻发件箱，抢先用掉别人的链接。

想改设置，就运行 `rapprelay-admin setup`。

## 日常用法

| 你要做的 | 命令 |
|---|---|
| 开通一个人 | `rapprelay-admin add alice@example.com` |
| 他说没收到信、链接过期了 | 再 `add` 一次，回答 y。旧链接作废，发一封新的 |
| key 泄露了，或者他换了 key | `rapprelay-admin reset alice@example.com`，按提示输一遍邮箱确认 |
| 他丢了一台设备 | 先在 relay 上吊销那台设备，再 `reset` |
| 不想在这台电脑上留 Gmail 授权 | `rapprelay-admin gmail logout`。之后要用，`rapprelay-admin gmail login` |

- 对已经激活的人再 `add`，会先给你看提醒，直接回车就是取消，什么都不改
- 信没发出去时，新用户会被撤销，重跑一次就行。重置时信没发出去，再 `reset` 一次就是直接重发
- 提示「已发送」里还留着信，就到 Gmail 里把它永久删除，或者再 `add`/`reset` 一次换个链接

## 处理网站上的试用申请

```
rapprelay-admin queue
```

- 先让你输入 Admin Key（屏幕上不显示，也不保存）。Key 在 Cloudflare 的 Worker 环境变量 `TRIAL_ADMIN_KEY` 里
- 列出所有申请过的邮箱、申请时间，以及在 relay 上的状态：未开通、已发激活信、已开通
- 对「未开通」的按申请顺序问你：y 开通并发激活信，直接回车跳过，q 结束
- 跳过的人下次运行还会列出来；清单只追加，不会改

## 本机存了什么

`~/.config/rapprelay-admin/` 下两个文件，只有你自己能读：

- `config.json`：relay 地址、接入点、Gmail 客户端 ID 和密钥、发件地址
- `gmail.json`：Gmail 授权。拿到它的人能用这个邮箱发信、读信，所以别拷给别人；不用了就 `gmail logout`

## 接自己的管理后台

后台可以直接调这个工具：

- 开通：`rapprelay-admin add 邮箱`
- 重置：`rapprelay-admin reset 邮箱 --yes 邮箱`（`--yes` 跳过确认；提醒请在后台自己的界面里做）
- 对账：`rapprelay-admin hash 邮箱` 算出用户 id，再到 relay 的管理接口里查

后台可以记「邮箱 ↔ 用户 id」。后台拿不到用户的 key，也不需要。

需要 relay 管理接口第 2 版以上；relay 太旧时工具会停下，提示先升级镜像。
