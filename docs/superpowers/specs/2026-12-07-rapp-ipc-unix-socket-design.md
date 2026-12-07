# 本机服务多一个 Unix 套接字入口

来源：RAPP-261207-02。方案见任务单（sotvault `project/rapp/2026-12-07-claude-rapp-host-support-one-shot-tasklist.md` 第 1 节第 5 件、第 3 节），“加套接字入口”是任务单里定的；用户让执行任务单就是批准。

## 问题

命令行连本机服务走 TCP 127.0.0.1。Claude Code 在 macOS 上的沙箱默认不放行本机端口，只能把命令排除在沙箱外；排除规则按命令的开头匹配，命令写成 `cd … && rapp emit …` 就失效。沙箱能按路径放行 Unix 套接字。

## 验证（2026-12-07，Claude Code 2.1.337，macOS）

临时转发程序监听 2 个套接字并转到本机服务的 TCP 端口；`claude -p` 会话开沙箱、`allowUnsandboxedCommands: false`，`sandbox.network.allowUnixSockets` 里只有其中 1 个的路径。会话在沙箱里运行同一个程序：

| 连哪里 | 结果 |
| --- | --- |
| TCP 127.0.0.1 的本机服务端口 | 被拒（Operation not permitted） |
| 没有放行的另一个套接字，在同一个目录 | 被拒（Operation not permitted） |
| 放行的那个套接字，发 1 次 `emit` | 服务应答 `{"ok":true,"sink":true}` |

所以沙箱能按单个套接字文件放行，做法成立。

## 行为（只在 `cfg(unix)`）

1. 服务启动时，在 `<local>/ipc.sock`（和 `ipc.token` 同一个目录）多监听一个 Unix 套接字，权限 0600。协议和 TCP 入口完全一样，第 1 行还是令牌。TCP 入口和 `ports.json` 不变。
2. 命令行先连 `<local>/ipc.sock`，连不上（没有文件、没人听、没权限）再走 TCP。连上以后出的错不再换路。
3. Windows 不变。登录前的实例（`--prelogin`）没有本机 IPC，也不开这个入口。

## 旧的套接字文件

服务异常退出会留下套接字文件。启动时先删掉再绑定；同一个数据目录只有一个服务（`instance.rs`），不会删到别人正在用的。只删套接字：那个位置是别的东西（普通文件、目录）就不动它。清不掉、绑定失败、路径太长（macOS 的上限是 104 字节）时，记 1 条 `ipc_sock_failed` 警告，服务照常启动，只用 TCP 入口。退出时不删：留下的文件没人听，命令行会改走 TCP。

## 安全

`local/` 目录是 0700，套接字是 0600，仍然要令牌：能连上的人和以前能读 `ipc.token` 的人是同一批。
