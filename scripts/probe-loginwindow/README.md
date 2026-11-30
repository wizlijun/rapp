# 登录窗口探针

一次性小工具，不进 app。用来确认：在 macOS 登录窗口里，root 进程能不能抓屏、能不能发鼠标键盘。

## 你要做的

1. 终端里执行 `sudo scripts/probe-loginwindow/install.sh`。
2. 菜单栏点「切换用户」（或执行 `/System/Library/CoreServices/Menu\ Extras/User.menu/Contents/Resources/CGSession -suspend`）。在登录窗口停 60 秒，期间看鼠标有没有自己挪动。
3. 登录回来。
4. 告诉代理“好了”。

## 要做两遍

登录窗口有两种样子，各做一遍：

- 用户列表（默认）
- 用户名 + 密码：先到「系统设置 → 用户与群组 → 登录选项」里改成显示用户名和密码，再做一遍。

## 冷启动（P6）

关掉 FileVault，重启一次，停在登录窗口 60 秒，再登录回来。

## 结果

每 5 秒一份 JSON 和两张 PNG。结果放的位置看是哪个会话跑的：

- 登录窗口里（root）：`/Library/Logs/rapp-probe/`，只有 root 能读（登录窗口截图不该被别人看到）。
- 登录回来后的桌面里（你自己）：`~/Library/Logs/rapp-probe/`。
- 出错信息在 `/Library/Logs/rapp-probe/stderr.log`（桌面里那一份可能写不进去，丢了没关系）。

`display_stream` 失败、写着没有帧，在静止的屏幕上可能只是画面没变化，不一定是没权限。

## 收尾

先告诉代理“好了”，让它读完日志，再卸载。卸载会把 `/Library/Logs/rapp-probe/` 的日志一起删掉。

`sudo scripts/probe-loginwindow/uninstall.sh`
