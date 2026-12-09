# 一键安装推荐的终端 app（macOS）

2026-12-09。改的是 `2026-12-08-rapp-term-app-order-design.md` §4.2（安装引导），那里的非目标「替用户安装」在 macOS 上取消。

## 1. 为什么

用户：「请把mac下最常用的终端工具（app内推荐的）都打包进去」。给了三种做法，用户选「一键安装」（2026-12-09）：

| | 做法 | 取舍 |
|---|---|---|
| **A** | 点「安装」，rApp 在那台 Mac 上从官方地址下载、核对签名、装好 | 安装包不变大，装到的是新版；要联网 |
| B | 放进 rApp 安装包 | 不用联网；光 Ghostty 压缩后就有 34 MB，iTerm 78 MB，每次更新都要多下载；iTerm 是 GPL，分发要附源码；要跟着发新版 |
| C | 只支持好，不管安装 | 没解决「要自己去装」 |

以下标【我定的】的是写设计时定的。

## 2. 范围

- macOS 被控端的 Ghostty、iTerm。Linux、Windows 保持「去官网」。
- 已经装了但版本太低的 Ghostty（< 1.4）：不替换用户装好的 app，仍然「去官网」。【我定的】

反目标：装上一个签名不对的 app；覆盖或删掉用户已有的 app；装到一半留下残缺的 app。

## 3. 来源和核对（2026-12-09 在本机核实）

| | Ghostty | iTerm |
|---|---|---|
| 找最新版 | `https://release.files.ghostty.org/appcast.xml`，条目不按版本排序，取版本号最大的 | `https://iterm2.com/downloads/stable/latest`，302 到 zip |
| 文件 | `https://release.files.ghostty.org/<版本>/Ghostty.dmg`，34 MB | `https://iterm2.com/downloads/stable/iTerm2-<版本>.zip`，78 MB，解开 275 MB |
| bundle id | `com.mitchellh.ghostty` | `com.googlecode.iterm2` |
| 开发者团队 | `24VZTF6M5V` | `H7V7XYVQ7D` |
| 最低系统 | macOS 13 | macOS 13 |

- 名单、地址的域名、bundle id、团队都写死在被控端。请求里只有 app 的名字，对方给不了地址。
- 只走 https，跳转后的域名也要对得上。
- 装之前三样都要过：`codesign --verify --deep --strict`，用写死的 bundle id 和团队拼成的要求（`-R`），`spctl -a` 认可（苹果公证过）。任何一样不过就删掉下载，不装。

## 4. 做法

- 下载复用 `rapp-update` 的 `Runner` 和 curl 参数，能断点续传。2026-12-09 实测 iTerm 经代理用 HTTP/2 下到一半断开（curl 92），改用 `--http1.1` 续传成功，所以固定用它。【我定的】
- 装到 `/Applications`；没有写权限就装到 `~/Applications`（检测 Ghostty 时两处都看）。【我定的】
- 先放到同一个卷上的临时名字，再改名到位；目标已经存在就停下。
- 装完马上重新检测，不等 30 秒。新装的排在最后，用户自己拖上来。
- 谁能装：和改不锁屏一样，只有密钥信任的设备；本机走 IPC。每次写一行日志。
- 新请求 `install_term_app {app}`，马上回话，不等下载完。进度放在终端列表本机那一行（下载百分比、正在核对、失败原因），各端靠现有推送看到。老的被控端没有这个字段，界面保持「去官网」。
- 同一个 app 同时只装一份。

## 5. 界面

- 「去官网 ↗」换成「安装」，下面一行小字写大小。点了以后按钮变成进度；失败写原因，按钮变回「重试」，旁边留「去官网 ↗」。
- 看的是别的设备时，沿用现在的「装在「设备名」上」。

## 6. 动手前先探查（2026-12-09 结果）

1. **iTerm 被 `open -a iTerm x.command` 打开时会弹框。** brew 装的 iTerm 3.7.9：进程起来了，没有窗口，脚本没跑；采样看到主线程停在 `-[iTermApplicationDelegate application:openFile:]` → `iTermWarning runModal`，即 iTerm 自己的「要不要运行这个文件」（偏好里的开关是 `NoSyncConfirmRunOpenFile`）。同一时间 `open -a Terminal` 照常跑完。所以**在这之前 rApp 选 iTerm 新建，在没人点过这个框的 Mac 上就开不出来**。
   - 改法：iTerm 和 Ghostty 一样走 AppleScript（`create window/tab with default profile command`），先问 macOS 授权；不让控制就开在「终端」里；从 iTerm 里 `rapp term open` 的新终端开在它旁边的标签页。不去改 iTerm 自己的偏好替用户关掉这个框：那是 iTerm 的安全确认。【我定的】
   - 在本机用「终端」当控制方跑过代码里的脚本：点允许后照常开，不再有「要不要运行」。
   - 另一个框：会话 3 秒内就结束，iTerm 弹「A session ended very soon after starting」，同样挡住之后的脚本（AppleEvent 超时）。所以开 iTerm 时外面包一层：文件马上失败就多停 4 秒。实测 4 秒后退出不弹。
   - iTerm 的窗口没有 `contents`，找窗口改成答窗口 id。
   - 用装好的 rApp 看一遍的步骤在 `tasks/todo.md`。
2. **第一次打开不弹「从互联网下载的 app」**：brew 会加隔离标记；去掉它（等于 curl 下载的样子）再打开，iTerm 直接起来了，没有门禁框。Ghostty 同理，未单独测。

## 7. 验收

- 单元测试（假 `Runner`）：取最大版本、域名不对就拒绝、三样核对各失败一次、目标已存在、没有写权限、断点续传、重复点击。
- 实机：在没装 iTerm 的 Mac 上，从另一台设备点「安装」，装好后出现在列表里，拖到最前能新建。
