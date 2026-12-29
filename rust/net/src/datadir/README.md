# rapp 数据目录

rApp 的所有数据都在这个目录里。

## 子目录

- `shared/`：所有设备共用，放 app 配置 `apps.json` 和项目、常用 `projects.json`。
- `devices/<设备id>/`：每台设备一份，只由这台设备写，放 `device.json`（这台是什么）和 `gui.json`（界面偏好）。
  `needs-log/` 是「需要你」的提醒日志：出现了什么、你怎么处理的，一天一个 `YYYY-MM-DD.jsonl`，只在这台设备上，不同步；里面有程序提问的原文。`needs-quiet.json` 是你忽略的提醒，会同步到你所有的设备。`host-call.json` 是「Host 怎么叫你」，和常用语一样经中心服务同步。`owner-face.json` 是「你的头像」（一张不超过 64 KB 的图），也一样同步；本机的服务读它，交给 `rapp chat ls`。
  `res-log/` 记终端交出了哪些文件、别的设备取了什么、这台取了什么：时间、设备、路径、大小和结果，一天一个 `YYYY-MM-DD.jsonl`，只在这台设备上，不同步；不记文件内容。
  `inputs/` 里是写作面板发出去的话，一天一个 `YYYY-MM-DD.jsonl`，一行一条记录（格式见规格《输入记录》）：`v, id, ts, kind, from, host, app, session, run, window, projects, text, blocks, result, after, source`，只在末尾加行。里面是你的原话，可能有私事，和钉住的剪贴板同样对待。
- `agent/`：agent 的上下文。rApp 只建目录和 `agent/README.md`，里面的内容归你和 agent。
- `clipboard/`：钉住的文字条目，一条一个 `<时间>-<短标题>.md`。
- `files/`：二进制。`files/transfers/` 是收发的文件，`files/clipboard/` 是钉住的图片和文件。
  `files/from/<设备id>/` 是从那台设备取来的文件，按它在那边的路径放；第一次取的时候才建，只有你能打开。对方删了，这里的还在；rApp 不会自动清理。名字以 `.rapp-part` 结尾的是没取完的，再取一次会接着传。
  别的设备用 `rapp res put` 送来的放在 `files/from/<发送方编号>/<年月日>/`，同名的不会盖掉，会加上 -2、-3；送到一半的也是 `.rapp-part`，对方再送一次会接着传。
  `files/cards/` 是给文档配的卡片和大纲（`rapp res card`、`rapp res toc` 写的），按文档的绝对路径放，名字后面加 `.card.md` 或 `.toc.md`；第一次写的时候才建，只有你能打开。文档删了，这里的还在；rApp 不会自动清理。删掉不要紧，可以再写。
  `files/pasted/` 是加到终端输入框里的图片和文件的副本：发出去或去掉以后就删。要送到别的设备的放在 `files/pasted/sending/`，rApp 每次启动时清空它。发给本机终端的，贴来的图片和原件已经不在的文件会留下副本，因为终端里写的是副本的路径；这些 rApp 不会自动清理。
- `local/`：本机私有，不同步。口令、密钥、`service.json`、`hosts.json` 等机密只在这里。
  `local/drafts/` 是没发出去的草稿，每个会话一个文件。
  `local/id-changed.json` 记这台设备的编号换过（旧编号、新编号、时间）。`local/relay-registered.json` 记已经在哪个中继登记过这个编号。`local/device-names.json` 是别的设备名字的本机缓存。`local/ctx.json` 记各项目的上下文仓库在这台的哪个目录（`rapp ctx here` 写）。
  `local/auth/` 是通行包（`rapp auth`）：`out/` 是这台给出去的，`in/` 是这台收到的，`log.jsonl` 记什么时候给了谁、谁来取过。里面有通行证，没有真密钥。
  `local/term/` 是文本终端的本机状态。`hist/` 是终端历史，一个终端一个文件：你说过的话、跑过的命令、程序每次停下时屏幕上的字。`saved/` 记每个终端在哪个目录、上次的命令、怎么结束的，恢复终端也用它。只有你能打开，不同步。里面可能有私事，也可能有没认出来的密钥，当作机密对待。不想记，关掉「全局设置」里的「记录终端历史」。
  不要把 `local/` 拷到别的电脑上用：两台设备会用同一个编号，后一台会被改号。

## 同步

- 常用语和命令、布局、项目和常用、我的 app 配置、输入历史、钉住的文字、状态规则，经中心服务同步到你所有的设备。
- 界面偏好（`gui.json`）每台各存一份，不同步。
- `agent/` 和 `files/` 不由 rApp 同步。想在设备之间同步，可以用 Syncthing、iCloud 云盘、坚果云等文件夹同步工具，指向这两个文件夹。

## 其他

- 日志：macOS 在 `~/Library/Logs/rapp`；Linux 在 `$XDG_STATE_HOME/rapp`（默认 `~/.local/state/rapp`）。设置 `RAPP_HOME` 时在 `$RAPP_HOME/local/logs`，`RAPP_LOG_DIR` 可单独指定。
- 这个目录的位置可以在 rApp 设置页的「数据目录」里改。
