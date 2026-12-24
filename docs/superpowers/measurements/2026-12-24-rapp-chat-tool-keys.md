# Claude Code 干活时说、排、停（圆桌 S2 上机试）

2026-12-24，rt-plan（圆桌计划 Task 8）。Claude Code 2.1.358，`--model haiku`，macOS。

## 怎么试的

- 本该在 rApp 终端里试（`rapp term open -- claude`）。新开终端跑命令要东家在卡片上批准（执行权限门禁），这次不问东家，所以改成：在本机用 Python 的 `pty` 直接起 `claude --model haiku --allowedTools 'Bash(sleep *)'`，往伪终端里写字节、读屏幕文字。按键和 rApp 送进终端的字节一样（回车 `\r`、`Ctrl+X` 是 `0x18`、`Esc` 是 `0x1b`），差别只在送字的那一层。
- 每一项：让它用 Bash 前台跑 `sleep 20`，跑完回一个暗号（`DONE` 加一个字母，提示里不直接写出暗号，免得回显误配）；命令跑起来 4 秒后再送下一步。
- 驱动脚本留在会话的临时目录，不进仓库。

## 结果

| 试的 | 怎么送 | 看到的 | 结论 |
|---|---|---|---|
| 说（干活时） | 一句话 + 回车 | 输入框下出现「Press up to edit queued messages」；`sleep 20` 没被打断（没有 Interrupted）；最后一句回答里同时有 `DONEA` 和后来要的 `ALPHA`；只有一个「done」，没有多出一轮 | **过**：回车＝这一批工具做完就在同一轮里读到 |
| 排到后面 | 一句话 + `Ctrl+X` + 回车 | `Ctrl+X` 后屏幕上只多了一个控制字符，没有提示；回车后同样是「Press up to edit queued messages」；这一句插进了当前这一轮：它最后只回了 `BETA`，原来要的 `DONEB` 一直没出现 | **没过**：和回车一样，不是「这一轮做完才到」 |
| 停 | `Esc` | 「Interrupted · What should Claude do instead?」；那次 Bash 调用「No result recorded」；之后 25 秒里没有再出暗号 | **过**：`Esc` 停下，不会自己接着做 |
| 半句话留在输入框 | — | 没试：要在 rApp 终端里才看得到 rapp-term 的 `typed` 判断，那要开终端，要东家批准 | 未测 |

## 进工具表的

- `claude-code`：说＝回车；排到后面＝**没有**（留空）；停＝`Esc`。
- 所以 Claude Code 在干活时，`rapp chat say --queue` 照实拒绝（`working`），给「等它空了再送」；它空着时「排到后面」和「说」一样，马上送。
- 停下以后 OSC 7501 报什么状态没看到（伪终端里没有 rApp）。停下以后输入框里会不会留着上一句，屏幕上看不清；留着的话下一句会被 `typed` 挡住，不会半句打进去。这两条等能在 rApp 终端里试时再补。
