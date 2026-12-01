# rapp 数据目录

rApp 的所有数据都在这个目录里。

## 子目录

- `shared/`：所有设备共用，放 app 配置 `apps.json` 和项目、常用 `workspace.json`。进 git。
- `devices/<设备id>/`：每台设备一份，只由这台设备写，放 `device.json`（这台是什么）和 `gui.json`（界面偏好）。进 git。
  `inputs/` 里是写作面板发出去的话，一天一个 `YYYY-MM-DD.jsonl`，一行一条记录（格式见规格《输入记录》）：`v, id, ts, kind, from, host, app, session, run, window, projects, text, blocks, result, after, source`，只在末尾加行。里面是你的原话，可能有私事，和钉住的剪贴板同样对待。
- `agent/`：agent 的上下文。rApp 只建目录和 `agent/README.md`，里面的内容归你和 agent。进 git。
- `clipboard/`：钉住的文字条目，一条一个 `<时间>-<短标题>.md`。进 git。
- `files/`：二进制，不进 git。`files/transfers/` 是收发的文件，`files/clipboard/` 是钉住的图片和文件。
- `local/`：本机私有，不进 git。口令、密钥、`service.json`、`hosts.json` 等机密只在这里。
  `local/drafts/` 是没发出去的草稿，每个会话一个文件，不进 git。
  `local/id-changed.json` 记这台设备的编号换过（旧编号、新编号、时间）。`local/relay-registered.json` 记已经在哪个中继登记过这个编号。`local/device-names.json` 是别的设备名字的本机缓存。
  不要把 `local/` 拷到别的电脑上用：两台设备会用同一个编号，后一台会被改号。

## git

- 进 git 的：`shared/`、`devices/`、`agent/`、`clipboard/`、本文件和 `.gitignore`。
- 不进 git 的：`files/` 和 `local/`。机密只在 `local/`，不会进 git。
- 要同步文字，自己执行 `git remote add origin <地址>`。rApp 每分钟提交一次，有 remote 就推和拉。
- 第二台设备：先 `git clone <地址> ~/rapp`，再启动 rApp。
- 取消固定只删文件，git 历史里还在。

## 同步二进制

`files/` 里的二进制可以用 Syncthing、iCloud 云盘、坚果云等文件夹同步工具，把它们指向 `files` 这个文件夹。

## 其他

- 日志：macOS 在 `~/Library/Logs/rapp`；Linux 在 `$XDG_STATE_HOME/rapp`（默认 `~/.local/state/rapp`）。设置 `RAPP_HOME` 时在 `$RAPP_HOME/local/logs`，`RAPP_LOG_DIR` 可单独指定。
- 这个目录的位置可以在 rApp 设置页的「数据目录」里改。
