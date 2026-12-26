# 公共中继（东家开服务器用）

给没有服务器的人用的中继。和个人中继是同一个镜像、同一个程序，只是 `config.json` 里的上限不同。规格：`docs/superpowers/specs/2026-12-27-rapp-public-relay-design.md`。

## 这台中继管着什么

| 上限 | 值 | 意思 |
|---|---|---|
| `max_tenants` | 200 | 最多 200 个用户（名额 100，留一倍给还没激活的） |
| `max_devices_per_tenant` | 10 | 每人最多 10 台设备 |
| `relay_bps_per_tenant` | 1500000 | 每人所有中继流合起来约 12 Mbit/s |
| `relay_bps_total` | 12500000 | 整台约 100 Mbit/s，**按你买的带宽改** |
| `relay_bytes_per_tenant_per_day` | 10000000000 | 每人 24 小时最多中继 10 GB，超了切断、到点恢复 |
| `relay_max_secs` | 43200 | 一条中继流最长 12 小时，到点切断，设备自己接回 |
| `relay_tls_only` | true | 只转 TLS 记录，明文代理一律切断 |
| `metrics` | 127.0.0.1:9116 | 用量指标，只在服务器本机能看 |

中继只搬字节，不存内容：数据卷和日志里只有设备指纹、ID、地址和每条流的字节数。设备之间全程端到端加密，中继解不开。

## 开服之前

**0. 出新镜像。** 这些上限要这个分支合进 main 以后的版本才有。发版以后，在有 ghcr 登录的机器上：

    scripts/build-relay-image.sh <版本> --multi --push

老镜像（比如 0.7.0）读到不认识的配置项会拒绝启动，并说出是哪一项，不会悄悄忽略。

## 一步一步

1. **买服务器**：Linux（x86_64 或 arm64 都行），1 核 1 GB 够；带宽 100 Mbit/s 左右，流量按「用户数 × 每人每天用量」估。装好 Docker 和 compose。
2. **放行端口**：服务器防火墙和云服务商的安全组都放行 `22026/udp` 和 `22026/tcp`（tcp 给激活链接和封了 UDP 的网络用）。
3. **域名**：给它一个名字，比如 `relay.rapphub.com`，A 记录（有 IPv6 再加 AAAA）指向服务器。在 Cloudflare 里要设成「仅 DNS」（灰云）：UDP 走不了 Cloudflare 的代理，激活也要直连到这台。
4. **启动**：

       scp -r docker/relay/public ops@relay.rapphub.com:rapp-relay-public
       ssh ops@relay.rapphub.com
       cd rapp-relay-public
       export RAPP_RELAY_TAG=<第 0 步的版本>
       docker compose up -d
       # 把上限放进数据卷，再重启一次
       docker exec -i rapp-relay sh -c 'umask 077 && cat > /data/config.json' < config.json
       docker restart rapp-relay

   核对生效了：

       docker exec rapp-relay rapp-relay audit --event relay_start --since 1h | tail -1

   这一行的 `config.limits` 里应该有 `"relay_tls_only":true`。

   **不要**运行 `rapp-relay key`：公共中继没有公用的 key，每个人凭激活信拿自己的。
5. **本机的 `rapprelay-admin`**：第一次运行会问 relay 的 ssh 地址（`ops@relay.rapphub.com`）、接入点（`relay.rapphub.com:22026`）、发信用的 Gmail。详见 `tools/rapprelay-admin/README.md`。官网 Worker 的 `TRIAL_ADMIN_KEY` 已经设过就不用再设。
6. **自己先试**：`rapprelay-admin add <你的另一个邮箱>`，收信、激活。一台电脑接家里的网，手机关掉 Wi-Fi 用流量，手机经这台中继连电脑：终端、远程桌面各开一次。
7. **打开首页的申请**：把 `website/trial.js` 里的 `TRIAL_OPEN` 改成 `true`，提交、合进 main，发版 session 部署官网以后首页就出现「没有服务器？先用公共中继。」。对外资料里「官方公共中继尚未开放」的说法同时改掉。
8. **日常**：隔一阵跑一次 `rapprelay-admin queue`，按顺序开通申请的人。

## 看着它

- 用量：`ssh ops@relay.rapphub.com curl -s 127.0.0.1:9116/metrics | grep rapp_relay_`。
- 谁撞了上限：`docker exec rapp-relay rapp-relay audit --event limit --since 1d`。`what` 是撞上的那一项；一个人天天撞 `relay_bytes_per_tenant_per_day` 或 `relay_tls_only`，多半是拿去干别的了。
- 停掉一个滥用的人（他的设备全部断开、ID 释放）：先 `rapprelay-admin hash <他的邮箱> --ssh ops@relay.rapphub.com` 算出用户 id，再

      echo '{"cmd":"tenant_remove","tenant":"<用户 id>"}' | docker exec -i rapp-relay rapp-relay api

- 调上限：改这里的 `config.json`，重做第 4 步的 `cat` 和 `restart`。重启会把每人当天的用量清零，正在中继的会话断一次、几秒内自己接回。
- 备份：和个人中继一样备份整个 `/data`（`docker/relay/README.md`「Back up」）。最要紧的是 `relay.key`：丢了所有人都要重新激活。
