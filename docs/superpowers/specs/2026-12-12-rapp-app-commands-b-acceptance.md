# rapp app 命令层：验收（2026-12-13）

计划 `docs/superpowers/plans/2026-12-13-rapp-app-commands-b-commands.md` Task 7。

## 怎么测的

装好的 rApp 要发版后才有这些命令，所以先用本分支编出来的 `rapp`、服务、`rapp-term`，在临时数据目录里起一套（`rust/testkit/tests/app_real.rs`，手动跑的 `#[ignore]` 测试）。被控端用 release 版 `rapp-host`，操作这台 Mac 上真的 app。卡片由测试自己回答（这是测试里的卡片，不是东家的）。

```
cd rust && RAPP_REAL_HOST=<rapp-host> RAPP_REAL_ACTIONS=<gui/assets/app_actions.json> RAPP_REAL_APP=antigravity RAPP_REAL_CHAT=rapp-probe RAPP_REAL_TEXT='…' cargo test -p rapp-testkit --test app_real -- --ignored --nocapture
```

## 结果

| 项 | 结果 |
| --- | --- |
| `rapp app ls --json` | 0，三个 app 都在，对话名是比对用的名字（Antigravity 显示 `rapp-probe`） |
| 在 rApp 终端里 `send`，卡片显示全文、按钮「允许发送」，点允许 | 0，Antigravity 里多了这一句 |
| `wait` | 0，`done` |
| `read` | 0，取回 OK-53 |
| 第二句，卡片点拒绝 | 6「东家没同意，这句话没发」，app 里没多东西 |
| 记录文件 `local/app-log/<日期>.jsonl` | 三行：send（approved）、read（带取回的全文）、被拒的 send（6） |
| 服务日志里搜两句话的原文 | 没有 |
| Grok Bot 走同一条链路 | 卡片出来、点允许后按了发送，框里的字没走，判「疑似没生效」(4)，没再按，把字清掉了。原因：Grok Bot 当月额度用完（界面写着 Monthly spend limit reached），不是代码的问题 |

单元测试和端到端测试（假 `rapp-host`）覆盖了：Host 放行后不出卡、Grok Bot 每句都出卡、发完不取再发 → 11、30 分钟后放开、服务重启后还能取、跨设备转发、对端旧版本、取回复时断线后再取一次拿到同一条（`repeat`）。

## 没测

- 装好的 rApp 由服务拉起 `rapp-host app` 时的辅助功能授权（要等发版后用装好的版本测）。
- 真的两台设备之间（跨设备只在测试里用两个服务模拟过）。
- Claude 没走整条链路（执行层单独验过；链路上和 Antigravity 走同一段代码）。
- Grok Bot 额度恢复后，再走一遍整条链路。
