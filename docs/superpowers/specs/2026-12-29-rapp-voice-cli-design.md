# rapp voice：给别的程序借 rApp 的语音识别（rapp-voice）

2026-12-29 · 分支 `feat/rapp-voice` · 东家 12-29（经老布转）：圆桌「语音输入的体验完全没有」「这个圆桌 app 保持轻量的可视化体验即可」。

圆桌（`~/git/rapp-roundtable`，zsh-5）不自己带识别。它在按住座位时运行 `rapp voice start`，松手时 `rapp voice stop`，把拿到的字经 `rapp chat say --trace <编号>` 发出去。麦克风、授权、引擎设置（自动 / Apple / X-ASR）、热词都用 rApp 现有的。

## 1. 识别在哪

| 平台 | 识别在哪 | 怎么接 |
|---|---|---|
| macOS | GUI 进程里的 Swift 插件 `SpeechPlugin`（`rapp/speech` 通道，引擎 `SpeechEngineAuto` / Apple / X-ASR） | Dart 的 `VoiceInput` |
| Windows | GUI 起的 `rapp-speech.exe`（X-ASR，没下好时 SAPI），`WindowsSpeechChannel` | 同一个 `VoiceInput` |
| Linux | GUI 起的识别子进程，`LinuxSpeechChannel` | 同一个 `VoiceInput` |

识别都在 rApp 的窗口程序里，rapp-service 里没有。所以命令经本机 IPC 交给 service，service 再交给窗口程序。窗口程序用 `MainState.voice`（按住说话用的那一个 `VoiceInput`）录，所以引擎、授权、热词、「内置语音输入」开关都和按住说话一样。

## 2. 怎么走

```mermaid
sequenceDiagram
    participant RT as 圆桌
    participant CLI as rapp voice
    participant S as rapp-service
    participant App as rApp 窗口程序
    participant R as 识别器（VoiceInput）
    App->>S: voice_serve（带 owner.token，常开）
    S-->>App: {"ok":true}
    RT->>CLI: rapp voice start --json
    CLI->>S: voice_start（带 owner.token，连接不关）
    S->>App: {"op":"start","id":"v1a2b3c4d","max_ms":60000}
    App->>R: start(background: true)
    R-->>App: ok
    App->>S: {"id","ev":"started","engine":"xasr"}
    S-->>CLI: {"ok":true,"id","started":true,"engine":"xasr"}
    R-->>App: 听到的字
    App->>S: {"id","ev":"partial","text":"今天"}
    S-->>CLI: {"id","partial":"今天"}
    RT->>CLI: rapp voice stop --json（另一个进程）
    CLI->>S: voice_stop
    S->>App: {"op":"stop","id"}
    App->>R: stop()
    R-->>App: 最后的字
    App->>S: {"id","ev":"final","text":"今天天气不错"}
    S-->>CLI: start 那边：{"ok":true,"id","final","why":"stop"}，退出 0
    S-->>CLI: stop 这边：同一行，退出 0
    RT->>S: rapp chat say --trace v1a2b3c4d "今天天气不错"
```

- service 只记账：编号、同时只录一次、时间限制、日志。录音和识别只在窗口程序里。
- 窗口程序每次连上 service 就开一条 `voice_serve`（`ServiceMonitor._watchVoice`），断了跟着 service 重连。新的一条顶掉旧的。连接窗（`--cm`）不开。
- 圆桌能只看 stop 的输出，也能只看 start 的流：两边最后都给同一行。

## 3. 命令

只在本机，没有 `--on`。

```
rapp voice start [--max 秒] [--json]
rapp voice stop [--id 编号] [--json]
rapp voice cancel [--id 编号] [--json]
```

- `--max`：最长录多少秒，1–300，默认 60。到了 service 就让识别器停，字照常给出来（`why` 是 `timeout`）。
- `--id`：只停 / 丢这一次。编号对不上，stop 回 `idle`，cancel 回 `cancelled: null`。

### 3.1 start 的流（`--json`）

一行一个 JSON，最后一行之后退出：

| 行 | 样子 | 是最后一行吗 |
|---|---|---|
| 开录了 | `{"ok":true,"id":"v1a2b3c4d","started":true,"engine":"xasr"}` | 否 |
| 听到的字（每次变了才有） | `{"id":"v1a2b3c4d","partial":"今天天气"}` | 否 |
| 说完了 | `{"ok":true,"id":"v1a2b3c4d","final":"今天天气不错","why":"stop"}` | 是，退出 0 |
| 丢掉了 | `{"ok":true,"id":"v1a2b3c4d","cancelled":true}` | 是，退出 0 |
| 没录成 / 录到一半停了 | `{"ok":false,"error":"denied","message":"…","id":"v1a2b3c4d"}`；开录以后停的还带 `"final":"已经听到的字"` | 是，退出码见 3.3 |

`why`：`stop`（有人 stop）、`timeout`（到了 --max）、`early`（识别器自己先给了最后的字，少见）。`engine` 是 `VoiceInput.engineName`，可能是 null。

开录以前的错没有 `id` 以外的字段；service 那一步就拒掉的（`no_app`、`busy`、`owner_only`）连 `id` 也没有。

不带 `--json`：「在录（编号 …）」和听到的字（「… 今天」）写到 stderr，最后的字写到 stdout。

### 3.2 stop 和 cancel（`--json`）

- stop：`{"ok":true,"id":"v1a2b3c4d","final":"今天天气不错","why":"stop"}`，退出 0。没在录：`{"ok":false,"error":"idle","message":"现在没有在录"}`，退出 16。
- 一次录音到了 --max 自己停了、当时没人在 stop：它的字留 30 秒，下一个 stop 拿一次（`why` 是 `timeout`）。再 stop 就是 `idle`。新的 start 会清掉它。
- stop 等最后的字最多 12 秒（窗口程序自己等 1–5 秒）；还没有，就把最后听到的当最后的字。
- cancel：`{"ok":true,"cancelled":"v1a2b3c4d"}`；没在录：`{"ok":true,"cancelled":null}`。都退出 0。

### 3.3 退出码

| 码 | error | 意思 |
|---|---|---|
| 0 | | 好了（final 或 cancelled） |
| 1 | `old_service` 等 | 本机 service 太旧，或别的 |
| 2 | `usage` | 参数不对 |
| 3 | `not_running` | 本机 rApp 服务没在运行，或中途断了 |
| 5 | `timeout` | rApp 15 秒都没开始录 |
| 6 | `risk card` | 在外部风险卡片里运行 |
| 7 | `owner_only` | 不是你自己的程序：读不到 `owner.token`（Host 和它开的程序） |
| 10 | `no_app` | rApp 窗口程序没开（或太旧） |
| 11 | `denied` | 没有麦克风 / 语音识别权限 |
| 12 | `asked` | 系统刚弹出授权框，这次不录；点允许后再 start |
| 13 | `unavailable` `off` `preparing` `no_response` | 识别用不了：引擎坏了、「内置语音输入」关着、模型还在准备、识别器没回应 |
| 14 | `busy` | 已经在录：rApp 里有人按着说话，或者上一次 start 还没停 |
| 15 | `interrupted` `mic` `failed` `app_gone` | 录到一半停了；`final` 里是已经听到的字 |
| 16 | `idle` | stop：现在没在录 |

## 4. 安全

- **只有你自己的程序能开麦。** `voice_serve`、`voice_start`、`voice_stop` 进了 `OWNER_ONLY`：要 `owner.token`。Host 的沙箱打不开它，Host 和它开的程序拿不到麦克风，也拿不到别人录的字。`voice_cancel` 谁都能调：它只会关麦。
- **只有窗口程序能当「录音的那一端」。** `voice_serve` 也要 owner，别的程序冒充不了 rApp 往圆桌塞字。
- **外部风险卡片里调一律拒**（退出 6）：卡片关口只放 `host_send`，`voice_*` 不在里面。
- **开麦必须是显式调用**，而且停得下来：
  - 调 start 的程序一退（Ctrl-C、被杀、连接断）就丢掉这次录音；
  - 超过 --max（默认 60 秒，最多 300）没 stop 就自动停；
  - 同时只录一次；rApp 里正按着说话时 start 拒掉（`busy`）。
  - macOS 照常在菜单栏亮麦克风的橙点。
- 只在本机：命令没有 `--on`，service 也不把 `voice_*` 转给别的设备。

## 5. 窗口不在前面也能录

圆桌是另一个程序，按住座位时 rApp 的窗口不在最前面。按住说话原来只要窗口一失焦就打断（Mac：窗口不再是 key；Windows / Linux：窗口失焦、不在最前就不开录）。所以 `VoiceInput.start(background: true)` 给原生端带 `"background": true`：

- macOS `SpeechPlugin`：这一次录音不因窗口失去 key 而打断。录音结束就清掉。
- Windows `WindowsSpeechChannel`：开录不看窗口在不在最前，录的时候失焦、inactive、hidden 都不打断。
- Linux `LinuxSpeechChannel`：同 Windows。

窗口程序里的按住说话照旧（不带 background）。系统真的打断（iOS 的来电，Mac 上别的程序抢走麦克风）照旧报 `interrupted`。

## 6. 编号和日志

照 fix/rt-voice-lost（圆桌规格 §5.6.1）那一套：

- 编号是 service 起的：`v` 加 8 位十六进制，和 `rtTraceId()` 一样。
- service.log 每一步一行 `"ev":"voice"`，带 `trace`（编号）和 `step`：`start`（`max_s`）、`started`（`engine`）、`stop`（`why`）、`no_final`、`end`（`result`：`final` / 错误码 / `cancel` / `gone` / `app`；`why`；`len` 字数）、`taken`（留着的字被 stop 拿走）。拒掉的是 `step: refused`。`voice_app` 记窗口程序那条连接开了、断了。**都不记字。**
- 窗口程序在自己的日志里记 `voice: rapp voice <编号> start / final (<字数>) / cancelled / refused …`，也不记字。
- `rapp chat say` 加了 `--trace <编号>`：圆桌把 voice 的编号带上，service.log 的 `chat_say` 就有同一个 `trace`；转到别的设备时那边记 `host_send_in`。一句话从开麦到进终端都能按编号对上。

查法：`grep '"trace":"v1a2b3c4d"' ~/rapp/logs/service.log`（日志目录以 `rapp doctor` 说的为准）。

## 7. 各平台现状

| 平台 | 现状 |
|---|---|
| macOS | 做了。命令、service、窗口程序、Swift 插件的 background 都改了。真机没验（见报告） |
| Windows | 同一套 Dart 代码，`WindowsSpeechChannel` 加了 background。没有改 Windows 原生代码。没在 Windows 上跑过，要过 Windows 门禁 |
| Linux | 同一套 Dart 代码，`LinuxSpeechChannel` 加了 background。没在 Linux 上跑过 |
| iOS / Android | 没有本机 service 和命令行，不做 |

## 8. 测试

- `rust/cli/src/voice.rs`：参数、退出码、`--json` 和普通输出的每一种行。
- `rust/cli/src/chat.rs`：`say --trace`。
- `rust/service/src/voice/tests.rs`：起一个真的 service，测试自己当窗口程序（假识别器），经 IPC 测：流式出字和 stop 拿到最后的字；日志按编号、不记字；同时两次被拒（`busy`）；没有窗口程序（`no_app`）；不带 owner 被拒；cancel；到了 max 自动停、字留给下一个 stop 一次；stop 后识别器不给最后的字；调 start 的程序退出就取消；窗口程序拒掉的各种错；15 秒不开录；录到一半被打断、窗口程序退出；新的窗口程序连接顶掉旧的。
- `rust/service/src/origin.rs`：外部风险卡片拒 `voice_*`。
- `gui/test/embed/voice_serve_test.dart`：窗口程序这一端，假的 `rapp/speech` 通道：开录带 background、字一变就发、stop 给最后的字、各种拒绝、cancel 和断线丢掉、录到一半出错、开录途中被取消。
- `gui/test/embed/windows_speech_test.dart`：background 的录音窗口在后面也开录，失焦不打断。
