# 离线语音换成 X-ASR（2026-12-08）

## 为什么
微信的语音库和模型没有再分发授权，不能进正式包，App Store 也过不了审。用户决定：引擎编进 app；模型由用户自己下载，不进任何分发包；加上第三方项目的感谢和说明。

## 决定
- macOS（Apple 芯片）、iOS、安卓：微信引擎去掉，不留开关，换成 X-ASR。没有模型时用系统识别。Intel Mac 没有可用的 ONNX Runtime 预编译库，只用系统识别。
- **按住说话不触发下载。** 只有设置 →「语音识别」→「下载」会下载；先弹框写明大小、来源、许可。手机界面没有「全局设置」，同一行放在「设置」里。
- 模型就绪后有「删除」，删了回到系统识别。系统识别带热词，专有名词更准（30 条里 17 条对，X-ASR 是 5 条），所以要留回头路。
- 下载断了从断点接着下；Mac、iPhone 的断点只在内存里，退出 app 就从头下。iPhone 和安卓不走蜂窝或计费网络。
- 启动时删掉旧的微信模型（`local/wx-asr` 及 `.part`、`.tmp`）。
- App Store 版也带引擎，同样不带模型。隐私清单加了「磁盘空间」（下载前查剩余空间，E174.1）。`store_check`、`apk_no_model_check` 见到 `.onnx`、`.ort`、`.xnet` 就停。
- Windows 仍是微信模型（`rust/speech-wx`、`rust/speech-linux/src/win`），这次没动。Linux 仍是 Whisper。

## 模型
- X-ASR-zh-en，480 ms 流式，int8，带标点。文件是 sherpa-onnx 在 GitHub release 上的那一份，经 rapphub.com 选路下载（`2026-12-08-rapp-resource-links-design.md`），133,895,136 字节，sha256 写死在 app 里，对不上就不用。
- 许可：Apache-2.0。**剩下的风险**：训练数据里的 WenetSpeech、GigaSpeech 只许非商业使用，模型作者的许可能不能覆盖它，没有定论。不打包模型只是减轻我们的责任，不等于没有。

## 引擎（`rust/speech-xasr`）
- 特征、流式状态、贪心解码自己写，对照 sherpa-onnx / icefall 的参考实现；推理用 ONNX Runtime 1.31（MIT）。
- ONNX Runtime 用 `ort` crate 带的预编译静态库。**它由 pyke 编译，不是微软官方的包**；构建时下载，按 crate 里写的 sha256 核对。
- 下载后在本机把模型转成 ORT 格式，用 mmap 打开、关掉 prepack：编码器占用从约 309 MB 降到约 88 MB。
- iOS 不再用 `-force_load` 链 hub 的库：ONNX Runtime 的归档里有重复的目标文件，全拉进来会撞；四个 C 函数用 `-u` 当根。
- 安卓的 C++ 运行库静态链接（`CXXSTDLIB=c++_static`）；`build-android.sh` 核对 `.so` 不依赖 APK 里没有的库。

## 量到的（这台 Mac，30 条录音，机器有别的负载）
| 项 | 结果 |
|---|---|
| 错字率 | 14.6%（sherpa-onnx 命令行 13.5%） |
| 工具整体内存峰值 | 175 MB |
| 加载 | 约 1.2 秒 |
| 松手到定稿 | 50–191 ms |
| 解包加转换 | 约 9 秒，一次性内存峰值约 836 MB |
| macOS 主程序 | 约 4.2 MB → 30.6 MB |

## 许可说明
「开源许可」页在全局设置（手机：设置）最下面：每个项目的用途、许可、链接，「许可原文」是全文。原文在 `gui/assets/licenses/`。两份 README 的致谢、网站隐私页同步改了。

## 没验证的
见 `tasks/todo.md`「X-ASR 离线语音实机检查」。
