# 无界面 Linux ARM64 被控端 实施计划

设计：`docs/superpowers/specs/2026-12-18-rapp-linux-arm64-headless-design.md`。分支 `feat/linux-arm64-headless`。
每段单独提交、单独验收；段与段按顺序做（后面的段用前面的产物）。

## 实现者定下的事（设计第「留给实现者的」一节）

- **不带 `rapp-hub` / `rapp-client`。** 查过：`rapp who`、`rapp host send`、`rapp term send <别的设备>` 都走本机服务的 IPC，CLI 不依赖 hub（`rust/cli` 里只有 `lock.rs` 提到 hub 的锁文件）。第二期 Host 住进机器人时如果要 hub 再加。
- **平台名用 cargo feature 打开**：`rapp-service` 加 feature `headless`，只在 `target_os = "linux"` 下起作用。打包脚本用 `--features rapp-service/headless` 编；平时的 `cargo build`（Omarchy、macOS）不开，行为不变。CLI 不需要 feature：服务开了在线升级，`update_status` 的 `state` 就不是 `off`，CLI 原有的拒绝分支走不到。
- **「没人在用」**：无界面版没有本机键盘鼠标，本机空闲时间当作无限长；常驻终端（`rapp-term`、tmux）不算「有人在用」。只看现有的两条：最近 `quiet`（10 分钟）内有没有远程操作（`activity.quiet_for`）、有没有开着的远程窗口（`activity.windows()`）。手动 `rapp update` 照旧不看这两条。
- **升级的实现**：复用服务里现成的 `Switcher` 接口（Windows 的 `rapp-svc`、macOS 的 `rapp-daemon` 已经在用），新写 `LinuxSwitcher`：自己下载、核对、解包、预检、切 `current`。`Switcher` 加两个带默认值的方法：`restarts_itself()`（默认 false：Windows/macOS 由别的进程重启服务；Linux 返回 true，服务自己退出，systemd 拉起）和 `failed_version()`（默认 None；Linux 返回被自动退回的那个版本，服务每次启动都记住它，不再自动装）。默认值保证 macOS、Windows 不变。
- **重启判定 launchd**：`ppid == 1` 或者有 `INVOCATION_ID`（systemd 给每个服务设的）。测试脚本里没有 systemd 时设 `INVOCATION_ID` 冒充。
- **代理**：服务的 `config.json` 加 `update_proxy`，定时检查和下载在没给 `--proxy` 时用它；IPC 加 `set_update_proxy`；CLI 加 `rapp update proxy <地址>|off`。没设时和现在完全一样。
- **Docker**：colima（已装，没在跑就 `colima start`）。编译镜像 `rapp-headless-build:20.04`（`scripts/linux-headless/Dockerfile`：ubuntu:20.04 + build-essential + rustup，Rust 版本和本机一致）。缓存卷 `rapp-headless-cargo`（registry）、`rapp-headless-target`（target）。源码用 `git archive HEAD` 灌进容器，不在仓库里写任何东西。`cargo build -j 4`，`nice -n 19`。
- **旧版本清理**：每次切换成功后，`/opt/rapp` 下只留 `current` 和 `previous` 指向的两个版本目录，其余删掉（正在跑的终端用的是已打开的程序文件，删目录不影响它们）。
- **打包顺序**：`package-linux-headless.sh` 先跑，产物路径用环境变量 `RAPP_LINUX_HEADLESS=<tar.gz>` 交给 `package-macos.sh`；它和 APK 一样先拷到一边，清空 `dist/` 后放回，并把 `linux-arm64-headless` 写进 `latest.json`。
- **tmux 会话名**：`rapp-<启动文件名>`（启动文件每次都是新的，名字不会撞）。窗口初始 120×40；改尺寸时 `rapp-term run` 发现自己在 tmux 里（`TMUX`、`TMUX_PANE`），就不写 `ESC[8;…t`，改跑 `tmux resize-window -t <pane> -x -y`。关掉终端时 `rapp-term run` 退出，tmux 会话跟着结束，不需要另外 `kill-session`。

## 第 1 段：平台名、/opt/rapp 的版本目录逻辑（rust/update）

- `rapp-update` 加 `LINUX_ARM64_HEADLESS_PLATFORM = "linux-arm64-headless"`；`PLATFORM`、`MACOS_PLATFORM` 不动。
- 新模块 `rapp_update::headless`（`cfg(unix)`，纯文件操作，Mac 上也能测）：
  - `Layout { root }`：`current`、`previous`、`<版本>/`、`.staging-<版本>/`、`rolled-back`（自动退回写的文件：坏版本号）。
  - `unpack(runner, tgz, root, version)`：`tar -xzf` 到 staging，要求里面正好是 `rapp-<版本>-linux-arm64-headless/`，三个程序都在；跑一次 `rapp-service --version`，输出必须是这个版本；然后改名成 `<root>/<版本>`。
  - `switch_to(root, version)`：`previous` 指向原来的 `current`，`current` 指向新版本（都用「建临时链接再 rename」，原子替换）；清掉 `rolled-back`；删掉别的旧版本目录。
  - `roll_back(root)`：`current` 和 `previous` 互换。
  - `version_of_link`、`rolled_back(root)`。
- 测试：临时目录里造假的 tar.gz（假 `rapp-service` 是个打印版本的 sh 脚本），覆盖：正常解包、版本不对、少文件、目录名不对、切换后链接对、清理只留两个、互换、`rolled-back` 读写；macOS 的 `PLATFORM` 还是 `macos-arm64`，带 `linux-arm64-headless` 项的 manifest 照样读出 macOS 那一项、Windows 那一项。

**验收**：`cargo test -p rapp-update` 过；`cargo clippy -p rapp-update --all-targets -- -D warnings` 过。

## 第 2 段：tmux 当终端窗口（rust/term）

- `launch.rs`：
  - Linux 的终端软件列表抽成纯函数 `linux_launchers(has_desktop, has_systemd_run, has)`：有桌面时和现在一样（要 `systemd-run`，列表里没有 tmux）；**没桌面**时，装了 tmux 就只有 `["tmux"]`，没装就空。
  - `app_known` 认 `tmux`（只在 Linux）。
  - `open` 在 Linux 上遇到 `tmux`：`tmux new-session -d -s rapp-<文件名> -x 120 -y 40 -- /bin/sh <启动文件>`，不走 `systemd-run`，5 秒超时。
- `fit.rs` 的 `Window`：在 tmux 里时（构造时读 `TMUX`/`TMUX_PANE`，只在 Linux），`resize_if_idle` 改成跑 `tmux resize-window`（`reset` 也一样换算成最后的尺寸）。
- 测试：`linux_launchers` 各种组合（有桌面+装了 tmux → 不含 tmux：Omarchy 不变）；tmux 的命令参数；`Window` 在 tmux 模式下不写转义序列、记下要的尺寸。

**验收**：`cargo test -p rapp-term --lib` 过；clippy 过；Docker 冒烟（第 6 段）里经 tmux 开终端、打字回显。

## 第 3 段：命令行的第一次设置（rust/cli、rust/service）

- `rapp password set [--stdin]`：终端里输两遍（不回显，`rpassword`），两遍不同就报错；`--stdin` 读一行。调 IPC `set_password`。所有平台都有。
- `rapp relay`（看当前：地址、key 有没有设、连上没有）、`rapp relay set <地址> <key>`、`rapp relay off`：调 IPC `set_relay` / 读 `status`。
- `rapp update proxy <地址>|off`：服务 `config.json` 加 `update_proxy`（`validate_proxy` 校验）；IPC `set_update_proxy`；`update_status` 带上 `proxy`；定时检查在没给 `--proxy` 时用它。`rapp update status` 多一行「代理：…」（没设时显示「没有」）。
- 用法文字（`rapp help`）加上这三条。
- 测试：参数解析（`args.rs` 的表驱动测试）；服务 IPC 测试：`set_update_proxy` 存盘、坏地址拒绝、`off` 清掉；`pipeline` 用存下的代理（用 fake runner 看 curl 参数里有 `--proxy`）。

**验收**：`cargo test -p rapp-cli`、`cargo test -p rapp-service --lib` 过；clippy 过。

## 第 4 段：服务里的 Linux 无界面在线升级（rust/service）

- `lib.rs`：`Switcher` 加 `restarts_itself()`、`failed_version()`（默认 false / None）；`UpdateOpts::linux_headless(root, version_dir)`（`cfg(all(target_os = "linux", feature = "headless"))`）。
- 新文件 `update_linux.rs`（同样的 cfg）：`LinuxSwitcher`，`feed() = (配置里的 update_url, "linux-arm64-headless")`；`fetch_with_proxy` 在后台线程里取 manifest、下载、核对 sha256、`headless::unpack`；`apply` = `switch_to`；`rollback` = `roll_back`；`runs_the_app() = true`，`idle()` = 无限长，`procs()` = 什么都不挡；`restarts_itself() = true`；`failed_version()` 读 `rolled-back`。
- `update.rs`：`put_in_place` 里 switcher 的 apply/rollback 成功后，`restarts_itself()` 为真就 `state.restart.send_replace(true)`；`on_start` 里 `failed_version()` 有值就记进 `failed_auto_version`，并且标记里的目标就是它时报「新版本没能启动，已回到上一版」。
- `main.rs`：开了 `headless` 时，程序在 `<root>/<版本>/rapp-service`、`<root>/current` 是链接，就用 `UpdateOpts::linux_headless`。
- 测试（`update.rs` 里，用假的 switcher，Mac 上也跑）：`restarts_itself` 为真才请求重启、为假（Windows/macOS 的情形）照旧不请求；`failed_version` 让自动升级跳过那个版本、手动还能装；macOS 自己换包的路径不受影响（现有测试照过）。

**验收**：`cargo test -p rapp-service --lib` 过；clippy 过（Mac 上，加上 Docker 里 `--features headless` 的 clippy）。

## 第 5 段：包、安装脚本、编包脚本

- `scripts/linux-headless/`：`Dockerfile`、`rapp`（入口）、`install.sh`（`--user`、`--no-systemd`、`--prefix` 测试用）、`uninstall.sh`、`rapp.service`、`rapp-rollback.service`、`rollback.sh`、`README.txt`。
  - `rapp.service`：`User=`、`Restart=always`、`RestartSec=2`、`StartLimitIntervalSec=120`、`StartLimitBurst=5`、`KillMode=process`、`OnFailure=rapp-rollback.service`、`After=network-online.target`。
  - `rollback.sh`：有 `previous` 才动：互换 `current`/`previous`，把坏版本号写进 `rolled-back`，`systemctl reset-failed rapp`，`systemctl start rapp`。
- `scripts/package-linux-headless.sh`：要求干净工作区；版本取 `rust/Cargo.toml`；`git archive HEAD` 灌进 Docker 编 `rapp-service`（`--features headless`）、`rapp-term`、`rapp-cli`；出 `dist/rapp-<版本>-linux-arm64-headless.tar.gz` 和 `…-SHA256SUMS`，打印 sha256 和大小。测试用的 `RAPP_HEADLESS_VERSION=<x.y.z>` 只改容器里那份源码的版本号，产物出到 `DIST_DIR`。
- 测试：`scripts/test-package.sh` 里加脚本层的检查（`bash -n`、`rapp.service` 里有 `KillMode=process`/`OnFailure=`、`install.sh` 拒绝 root 当运行账号）。

**验收**：Docker 里编出包；`file` / `readelf -d` / `ldd` 证明是 aarch64、没有 gtk/wayland/X11/webkit（贴输出）。

## 第 6 段：冒烟测试（scripts/test-linux-headless.sh）

ubuntu:20.04 和 22.04 的 arm64 容器各一遍：
1. 三个程序 `readelf -d` 里没有图形库；
2. `install.sh --no-systemd` 装好，不带界面起服务（`INVOCATION_ID` 冒充 systemd）；
3. `rapp password set --stdin` 成功，`rapp connect` 打印连接串；`rapp relay set` / `rapp relay` / `rapp relay off`；
4. 经 tmux 开一个终端（`rapp term open` 或 IPC），往里打 `echo ok`，读回 `ok`；杀掉服务进程再起，终端还在、还能读写。

**验收**：两个版本都过（贴输出）。

## 第 7 段：在线升级和自动退回（scripts/test-linux-headless-update.sh）

在能跑 systemd 的 22.04 arm64 容器里（`--privileged`，`/sbin/init`）：
- 编 N（当前版本）和 N+1（`RAPP_HEADLESS_VERSION`）两个包；容器里起一个 https 的假更新站（自签 CA 加进系统信任，`/etc/hosts` 指 `updates.test`），`latest.json` 只有 `linux-arm64-headless` 一项。
- `install.sh` 装 N（带 systemd），开一个终端跑 `sleep` 和计数；`rapp update` 升到 N+1：`current` 指向 N+1、`previous` 指向 N，终端的进程还在、还能读写。
- 自动退回：做一个 N+2 的「坏包」（`--version` 正常、一跑就崩），升上去：几次后 `rapp.service` 失败、`rapp-rollback.service` 跑完、`current` 回到 N+1、`rapp update status` 报「新版本没能启动，已回到上一版」，自动升级不再装 N+2。
- 20.04 的 systemd 容器能起就也跑一遍；起不来写进报告。

**验收**：升级、退回各一遍都过（贴输出）。

## 第 8 段：发版流程

- `scripts/package-macos.sh`：读 `RAPP_LINUX_HEADLESS`，核对文件名和版本，和 APK 一样先存一边、清 `dist/` 后放回，`add_manifest_asset` 写 `linux-arm64-headless`；最后打印的上传命令带上 tar.gz 和 SHA256SUMS。
- `scripts/test-package.sh`：manifest 里有这一项、macOS 和安卓两项不变。
- `.claude/skills/rapp-release/SKILL.md` 和 `CLAUDE.md` 发版步骤：门禁加 `test-linux-headless.sh`；打 APK 后跑 `package-linux-headless.sh`，路径交给 `package-macos.sh`；上传 tar.gz 和 SHA256SUMS；核对 digest 时对这一项；「只影响 Linux」那条加半句。`~/.rapp/release-session/release.sh` 不在仓库里，本期不碰，在 skill 里写清楚发版 session 要改它哪几处。
- `tasks/todo.md`：真机（R1 EDU）验收步骤。

**验收**：`bash scripts/test-package.sh` 过；报告列出改了哪几处。

## 第 9 段：门禁、合并

- 改到的 Rust 包：`rapp-update`、`rapp-term`、`rapp-cli`、`rapp-service` 的 `cargo test` 和 `cargo clippy --all-targets -- -D warnings`（`nice -n 19`，一次一组）；Docker 里 `--features headless` 的 clippy。
- 没改 gui（Omarchy 的 `linux_update.dart` 只认 `omarchy-x86_64` 的文件名，不受影响），不跑 flutter。
- 没改 `cfg(windows)` 的代码（`Switcher` 的新方法有默认值，Windows 的实现不用动）。
- 合进本机 main，在 main 上重跑新测试；`tasks/small-fixes.md` 记一条。
