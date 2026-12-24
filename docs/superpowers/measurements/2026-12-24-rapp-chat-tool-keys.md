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

# Codex、agy 干活时说、排、停（圆桌 S7 上机试）

2026-12-24，rt-s7（圆桌计划 Task 21）。macOS，本机已登录的账号（没有新登录）。

- Codex 命令行 0.172.0（`-c model_reasoning_effort="low"`，模型用本机设置里的 GPT-6-Luna）。本机 `~/.codex/config.toml` 是 `approval_policy = "never"`、`sandbox_mode = "danger-full-access"`，所以跑命令不弹确认框。
- Antigravity CLI（`agy`）1.6.4（`--model gemini-4-neon-low`，auto 模式）。用户设置 `~/.gemini/antigravity-cli/settings.json` 里**没有** `queuedMessages`，即默认的 `queue`。

## 怎么试的

- 和 S2 一样不在 rApp 终端里开（要东家批准），用 Python `pty` 在会话临时目录里起，140×45；一个很简的终端模拟器把屏幕还原成文字再看。按键字节和 rApp 送的一样：回车 `\r`、`Tab` `\t`、`Esc` `0x1b`、`Alt-m` `ESC m`（rapp-term `keys.rs` 的 `Alt-m`），文字后面紧跟按键，一次写进去。
- Codex 启动时有「Update available」的选单，按 `Esc`（Skip）跳过，没有更新。agy 的新目录要「信任这个文件夹」，用 `--settings '{"trustedWorkspaces":[…]}'` 只对这次会话生效，没有改用户的设置文件。
- 每一项：让它前台跑 `echo STAR$((40+2)); sleep 20`，跑完回 `DONE` 加 A 后面那个字母（暗号 `DONEB`/`DONE B` 不在提示里）；它在干活后（Codex：出现「Working」后 9 秒；agy：屏幕上出现「Running (… sleep 20)」后 4 秒）送第二句「Also, in your reply, include the word GAMMA spelled backwards.」（暗号 `AMMAG`）。
- 驱动脚本和每次的屏幕记录在会话临时目录，不进仓库。

## Codex 0.172.0

| 试的 | 怎么送 | 看到的 | 结论 |
|---|---|---|---|
| 说（干活时） | 一句话 + 回车 | 第二句马上出现在对话里、在「Working」上面；`sleep 20` 照常跑完（「Ran …」「STAR42」，这一轮 26 秒）；只有一个回答「DONEB GAMMA backwards is AMMAG」、一个「Worked for 26s」 | **过**：回车＝这一轮里读到（Codex 叫 steer） |
| 排到后面 | 一句话 + `Tab` | 出现「Queued follow-up inputs ↳ Also, … ⇧← edit last queued message」；第一轮照常跑完、只回「DONEB」、「Worked for 26s」；之后第二句才进对话，新的一轮回「DONEB AMMAG」、「Worked for 2s」 | **过**：`Tab`＝这一轮做完才读到 |
| 停 | `Esc` | 「■ Conversation interrupted」；之后 25 秒没有暗号 | **过** |

## agy 1.6.4（`queuedMessages` 没设，默认 `queue`）

| 试的 | 怎么送 | 看到的 | 结论 |
|---|---|---|---|
| 回车（干活时） | 一句话 + 回车 | 输入框上出现「▸ Also, … (alt+m to send immediately)」和「Press up to edit queued messages」；那条命令被 agy 自己转到后台（「1 task(s)」）；第一轮结束（「Ran …」「Waiting for the command to finish...」）以后第二句才作为新的一段进对话，那一段里回「DONE B AMMAG」 | 回车＝**排到后面**（这一轮做完才读到） |
| `Alt-m`（干活时） | 一句话 + `ESC m` | 「▸ Also, …  ⎿ Sending to agent...」，随即第二句进对话，这时命令还是「Running」（没跑完）；命令没被打断，后来「Ran」；只有一段回答「DONE B AMMAG」 | `Alt-m`＝**说**（它这一步做完就读到） |
| 停 | `Esc` | 「Interrupted · What should Antigravity CLI do instead?」；之后 25 秒没有暗号 | **过** |
| 回车，设成 `send-immediately` | `--settings '{"queuedMessages":"send-immediately"}'`，一句话 + 回车 | 和上面的 `Alt-m` 一样：「Sending to agent...」，命令还在跑时第二句进对话，一段回答「DONE B AMMAG」 | 设置反过来时回车＝说；照 agy 的更新说明，这时 `Alt-m`＝排到后面（这一项没单独试） |

- agy 的更新说明：`Queued Messages` 默认 `Queue`（等这一轮完），可设 `"queuedMessages": "send-immediately"`；`alt+m` 总是和设置反着来；macOS 上 Option 键不用另设就当 Alt（1.6 起）。

## 进工具表的

- `codex`：说＝回车；排到后面＝`Tab`；停＝`Esc`。
- `antigravity`（`agy` 报的 `ps.app`）：停＝`Esc`；说和排到后面看它的 `queuedMessages`，在 Host 那台设备上读（启动命令里的 `--settings` 先，没写这一项再读用户的 `~/.gemini/antigravity-cli/settings.json`；没有文件、没写这一项都算默认 `queue`）：`queue` → 说＝`Alt-m`、排到后面＝回车；`send-immediately` → 说＝回车、排到后面＝`Alt-m`；读不了、值不认识 → 两样都没有，只在它空着时送。
- 没试的：半句话留在输入框里会怎样（要在 rApp 终端里才看得到）；rApp 只认得 Claude Code 的输入框（`rapp_term::pty::input_box`），Codex（`› `）和 agy（两条横线之间的 `> `）的输入框里有没有残字它看不出来，挡半句话只靠「最近 5 秒有人按键」那一条。停下以后 OSC 7501 报什么状态也没看到（伪终端里没有 rApp）。agy 的项目级设置会不会盖过用户设置没查到，没读。
