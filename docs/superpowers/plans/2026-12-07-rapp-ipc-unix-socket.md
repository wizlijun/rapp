# 本机服务的 Unix 套接字入口：实现计划

**Goal:** 服务多监听 `<local>/ipc.sock`，命令行优先走它，走不通再走 TCP。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-ipc-unix-socket-design.md`（方案见任务单，不另等批准）

## Global Constraints

- 新行为都在 `cfg(unix)` 下；不改 `cfg(windows)` 里的代码；Windows 和 Linux 上要能编译。
- 不改版本号、`Cargo.lock`。协议不变，第 1 行是令牌。
- 令牌不进日志。套接字权限 0600。
- 绑定失败不能让服务起不来。
- 门禁：`cargo test -p rapp-cli -p rapp-service -p rapp-testkit` 全过；`cargo clippy --workspace -- -D warnings` 通过。（包名以 Cargo.toml 为准。负载引起的偶发失败单独重跑并写明。）

### Task 1: 服务端和命令行

**Files:**
- Modify: `rust/service/src/ipc.rs`、`rust/service/src/lib.rs`、`rust/cli/src/ipc.rs`、`rust/cli/src/main.rs`（只是类型）
- Create: `rust/testkit/tests/ipc_sock.rs`（`#![cfg(unix)]`）

**Interfaces:**
- 服务：`ipc::serve` 的单个连接处理（`conn`）对流的类型泛型化，TCP 和 Unix 共用同一份代码，不复制命令表。新函数 `ipc::bind_sock(path) -> anyhow::Result<tokio::net::UnixListener>`（`cfg(unix)`）：那里是套接字就先删，绑定，设 0600；那里是别的东西就报错、不删。
- 启动时在写完 `ipc.token` 之后绑定 `opts.home.join("ipc.sock")`；失败记 `log.event(Lvl::Warn, "ipc_sock_failed", {"err": …})` 并继续。监听的任务放进 `tasks`，随 `stop` 结束。接受连接出错时不能忙转，也不能悄悄结束这个入口。
- 命令行：`ipc::open` 返回的读写两半改成能装 TCP 也能装 Unix 的类型（装箱的 `AsyncRead` / `AsyncWrite`）。`pipe` 的半关闭要照常工作。

- [ ] **Step 1: 写失败的测试。**
  - `testkit/tests/ipc_sock.rs`：
    1. 起一个服务，连 `<home>/ipc.sock`，发令牌和 1 次 `emit`，得到 `"ok":true`（测试里没有中心服务，`sink` 是 false）；文件权限是 0600；错的令牌得到 `bad token`。
    2. 先放 1 个旧的套接字文件（绑定后放掉监听，文件还在），服务照常启动，套接字入口和 TCP 入口都能用。
    3. 那个位置是非空目录：服务照常启动，TCP 入口能用，日志里有 `ipc_sock_failed`，目录和里面的文件还在。普通文件同样：不删。
  - 命令行（`rust/cli/src/ipc.rs` 的单元测试，或 `rust/cli/tests/ipc_sock.rs` 跑真的程序）：
    4. 套接字在：命令走套接字（`ports.json` 指向没人听的端口也能成功）。
    5. 没有套接字文件：走 TCP。
    6. 有文件但没人听：走 TCP。
- [ ] **Step 2: 运行，确认失败。** Expected: 没有 `ipc.sock`，连接失败。
- [ ] **Step 3: 实现。** 同步更新 `rust/service/src/ipc.rs` 和 `rust/cli/src/ipc.rs` 开头的说明。
- [ ] **Step 4: 过门禁，提交。** Expected: 测试全过，clippy 没有警告；`rustup target list --installed` 里有 Windows 或 Linux 目标时，对它们跑 `cargo check -p rapp-cli`，没有就在报告里写明没查。提交信息 `feat(service,cli): 本机服务多一个 Unix 套接字入口`。
