# 全局设置「语音识别」行：用的是哪个引擎、模型下到哪了

2026-12-01。叠在 feat/wx-official 上（分支 feat/wx-status）。

## 为什么

微信离线模型在第一次按住说话时悄悄下载，下完前用系统识别。用户看不出现在是谁在识别，也不知道模型下没下、下到哪了。热词不灵时更搞不清是哪个引擎的问题。

## 用户定的

- 全局设置的语音那一组，最上面一行「语音识别」：右边写下一次按住说话用哪个引擎。
- 下面一行小字写模型状态；没下载时有「下载」按钮，失败后有「重试」按钮，点了在后台下载，行里显示进度。
- 第一次按住说话仍然自动下载；iOS 仍然只在 Wi-Fi 下下载。
- iOS、macOS、安卓、Linux 都有这一行；Windows 没有语音输入，不显示。

## 界面

```
语音识别                                   微信离线识别
微信模型已就绪

语音识别                                      系统识别
微信模型未下载（约 98 MB），下好后自动换成微信离线识别   [下载]

语音识别                                      系统识别
微信模型下载中 45%（44 / 98 MB）
▓▓▓▓▓▓▓▓░░░░░░░░░░

语音识别                                      系统识别
微信模型下载失败：只在 Wi-Fi 下下载，连上再点重试      [重试]
```

引擎名：微信离线识别 / 系统识别 / Whisper 本地识别 / 暂不可用。
模型状态：已就绪 / 未下载 / 下载中 N% / 正在解压 / 正在加载 / 下载失败：原因 / 这台设备跑不了 / 空间不够。

## 做法

`rapp/speech` 通道加两个方法、一个事件，各平台同一个形状：

- Dart → 原生 `status`，回一个 map；`download`，开始下载（已在下、已就绪、不支持时什么也不做）。
- 原生 → Dart `status` 事件，同样的 map；状态一变就发，下载进度最多每秒 4 次。
- map：`engine`（`wx` / `apple` / `system` / `whisper` / `none`，下一次按住说话用谁）、`model`（没有可下载模型时不带；`ready` / `missing` / `downloading` / `unpacking` / `loading` / `failed` / `unsupported` / `disk_short`）、`received` / `total`（下载中的字节）、`size`（模型包大小）、`error`（失败原因代码：`wifi` / `network` / `check` / `unpack` / `load` / `disk` / `other`，Dart 翻成中文）。

各平台：

- macOS / iOS（wx 版）：SpeechEngineAuto 算状态；规则放 RappSession 的 `WxStatus`，有单测。WxDownload 在 `didWriteData` 里报进度，校验和解压前报「正在解压」；iOS 蜂窝网络下失败记为 `wifi`。只编系统识别的版本（`RAPP_SPEECH=apple`）只报 `engine: apple`。
- 安卓微信版：WxDownload.kt 在读循环里报进度、解压前报「正在解压」；SpeechHostWx 回状态、接 `download`。没加载好时 `engine` 是 `none`（这个版本没有系统识别兜底）。
- 安卓正式版：`status` 回 `engine: system`。语音按钮没出现（本机没有中文识别）时 Dart 拿不到语音对象，行里写「暂不可用 · 本机没有可用的中文语音识别」。
- Linux：LinuxSpeechChannel 自己回 Whisper 模型的状态，接 `download`，下载中报进度。

## 不做

- 不加开关让用户选引擎；不做断点续传；不改第一次按住自动下载的规则。
- 热词（拼音替换）另做。
