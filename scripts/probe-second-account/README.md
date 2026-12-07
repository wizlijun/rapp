# 探针：从主账号给第二个账户开通 rApp

要回答的问题：人不在机器前，能不能从主账号把第二个 macOS 账户开通好，不用进它的桌面抄 ID 和密码。

用户定的（2026-12-07）：第二个用户用自己的 key；**开通时不需要 key，直接局域网登录**。所以这里不写中继和 key，也不抄主账号的信任名单。

`provision.py` 在第二个账户**从没开过 rApp** 时，替它写好：

- `~/rapp/local/service.json`：新的 ID 和设备密码，设备名「主账号设备名-账户名」。`Config::load_or_init` 只补空着的项，所以服务会沿用这些值。
- `~/rapp/local/ports.json`：一组空着的端口。服务先试这一组，所以开通时显示的地址就是以后的地址；临时被占会往后挪，以 `show` 为准。
- `~/Library/LaunchAgents/com.rapp.service.plist`：登录桌面后服务自己启动。

已经有 rApp 数据的账户不动，直接停下。文件都以那个账户的身份写，不以 root 写。

## 怎么跑

```
cd /Users/bruce/git/rapp/scripts/probe-second-account
sudo /usr/bin/python3 -I provision.py setup rapptest
sudo /usr/bin/python3 -I provision.py show rapptest
sudo /usr/bin/python3 -I provision.py undo rapptest
```

服务在运行时，`show` 会打印连接串（要有 `rapp connect` 的版本），对方在「添加设备」里粘贴就能连上。

`undo` 不删数据，只把数据目录改名挪开。

## 已经测过（2026-12-07，临时目录，0.15.141 的 rapp-service 和 rapp-hub）

- 服务沿用预先写好的端口 22030 / 22031。
- 控制端没有 key、有另一把 key，两种都能用 `ID@局域网IP:端口` 加设备密码添加；密码错都回 `bad password`。

没测：真账户登录、打开桌面。

## 要看的

| # | 试什么 | 过的标准 |
|---|---|---|
| S1 | `setup` 之后，经系统「屏幕共享」用第二个账户登录 | 得到它自己的桌面；物理屏幕上主账号没有变化 |
| S2 | 登录后什么都不点 | 服务自己启动，ID 和端口是预先写好的 |
| S3 | 同一局域网的设备用 `ID@IP:端口` 加设备密码添加 | 连上 |
| S4 | 屏幕共享还连着时，用 rApp 打开它的桌面 | 有画面，能点、能打字；没有弹授权框 |
| S5 | 关掉屏幕共享窗口（不注销），再用 rApp 打开 | 和 S4 一样；记下分辨率有没有变 |
| S6 | 人在外面：远程进主账号的桌面，在主账号的 rApp 里用 `ID@127.0.0.1:端口` 添加并打开 | 能操作，能在里面填第二个用户自己的中继和 key |

结果：还没跑。
