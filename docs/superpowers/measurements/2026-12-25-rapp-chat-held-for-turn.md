# Claude Code：rApp 替它「排到后面」，上机一次（2026-12-25，rt-metric）

Claude Code 2.1.358（haiku），本机 `rapp term open --sandbox` 开的小终端（不是 Host 终端），装着的服务 0.15.266。
新代码在装着的服务里没有，所以照它的做法手动走一遍：干活时把那句记下，看 `rapp term ls --json` 的 `ps.state`，
它不是 `working`、不是 `blocked` 时再 `rapp term send`（和 Host 组件 `drain` → `can_send` 回 `Reply` 一样）。

| 秒 | 事 |
|---|---|
| 0 | 送「运行 sleep 25（用 Bash），跑完只回复一个字母 A」 |
| 1.8 | `ps.state` = `working`（seq 4） |
| 5.9 | 这时记下「这一轮完了才看到这句：只回复一个字母 B。」，不送 |
| 32.6 | `ps.state` = `done`（seq 6） |
| 32.9 | 送记下的那句，回 `ok`、seq 8 |

屏幕上：A 那一轮 「Sautéed for 31s · done」 之后，B 那句是新的一轮，回了 B。结论：这一轮做完时状态是 `done`（不是
`idle`），7501 报得到；等它离开 `working` 再送，这句就排在这一轮后面、不插进去。没上机试的：撤、设备重启作废、
Host 换终端作废（单测覆盖）。
