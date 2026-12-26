# 公共中继 实现计划

规格：`docs/superpowers/specs/2026-12-27-rapp-public-relay-design.md`。分支 `feat/public-relay`。每步先写测试、看到失败，再实现，一步一提交。

## 步骤

1. **配置项**（`rust/relay/src/config.rs`）：`Limits` 加 `relay_max_secs`、`relay_bps_per_tenant`、`relay_bytes_per_tenant_per_day`（u64，0 = 不限）和 `relay_tls_only`（bool）；文件层、环境层；默认值测试。
2. **TLS 外形检查**（`rust/relay/src/limits.rs` 的 `TlsShape`）：按记录头走，任意切块；单元测试。
3. **按用户的用量**（`limits.rs` 的 `TenantUse`）：每用户一个令牌桶 + 24 小时窗口的字节数；`over(now)`、`add(n, now)`；单元测试（显式传 `now`）。
4. **接进中继**（`rust/relay/src/server.rs`）：`relay` 开始前查超额（回 `limit`）；计量路径带上用户的桶、用量、TLS 检查和时长；切断时两头重置、审计 `limit`。集成测试 `rust/relay/tests/public.rs`。
5. **公共中继部署包**（`docker/relay/public/`）：`config.json`、`docker-compose.yml`、`README.md`；测试 `rust/relay/tests/public_config.rs` 用解析器读 `config.json`。个人版 README 补配置项。
6. **首页开关**（`website/trial.js`、`app.js`）：`TRIAL_OPEN`；`trial-api.test.mjs` 加两条。
7. **收尾**：`cargo test -p rapp-relay`、`cargo clippy --workspace --all-targets -- -D warnings`、`cd website && npm test`；规格补记；bundle 给 Windows；报告。

没动 gui，不跑 flutter。
