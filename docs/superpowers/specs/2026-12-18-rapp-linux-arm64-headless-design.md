# 无界面 Linux ARM64 被控端（R1 EDU 等）设计

2026-12-18，东家定：做；升级选「自己在线升级」。
背景研究（不在本仓库）：sotvault `project/rapp/2026-12-18-rapp-unitree-r1-host-research.md`。

## 意图

让没有图形界面的 ARM64 Linux 机器成为 rApp 的一台普通被控端：Host 和东家能连上它、开终端、借端口。第一台是宇树 R1 EDU 背包里的 Jetson（Ubuntu 20.04/22.04 aarch64，内网 192.168.123.164）。这是以后「身体命令」（`body say/move/…`）的地基：先让机器人成为 rApp 的一员，身体能力再一块块加。

机器人放在别处时不会有人去 ssh 升级，所以它要和 Mac 一样，发版后自己升到新版本。

## 目标

1. 每次发版多一个包 `rapp-<版本>-linux-arm64-headless.tar.gz`（加 `…-SHA256SUMS`）。
2. 在 Ubuntu 20.04 和 22.04 aarch64 上：`sudo ./install.sh` 一条命令装好，开机自动起服务。
3. 无界面完成第一次设置：设被控端密码、拿连接串，贴到 Mac 上就能加这台设备。
4. 自己在线升级：`latest.json` 多一项 `linux-arm64-headless`；服务定时检查、下载、核对、替换、重启；`rapp update` 能手动升；「新版本发布后叫醒 Host 升级」（SF-261214-03）在这台上照样生效；坏了能回退。
5. 发版流程里固定一步：在这台 Mac 上编这个包、冒烟测试、上传、写进 `latest.json`。

## 非目标

- 界面、桌面采集（`rapp-host`）、语音、项目画布的网页外壳、托盘。
- 机器人的身体命令（下一期）。
- 官网下载页、`website/releases.json` 里加这个包（等有第二个用户再说）。
- x86_64 无界面包（同一个脚本换平台就能出，这期不发）。
- Omarchy x86_64 那条线：不动，那台 Linux 机器照旧出它的包。

## 反目标（做到了也算失败）

- 升级把机器人上正在跑的终端（里面是 Host 或小弟）杀掉。
- 包里链接了 GTK、Wayland、X11 之类的图形库，在没装这些的机器上起不来。
- 服务用 root 跑。
- Omarchy 或 macOS 的升级行为因此改变（比如 Omarchy 的 GUI 去找 `linux-arm64-headless` 的包）。

## 约束

- **目标系统**：Ubuntu 20.04（glibc 2.31，JetPack 5）和 22.04（glibc 2.35，JetPack 6），aarch64，systemd。以 20.04 为编译基线，两边都能跑。
- **编译地点**：发版的这台 Mac（Apple 芯片），Docker 跑 `--platform linux/arm64 ubuntu:20.04`，原生 ARM64，不用模拟。共用的 Mac：`nice`、限制并行任务数（见 [[shared-mac-load]] 记忆的做法），cargo 缓存放在 Docker 卷里，别和主 checkout 的 `rust/target` 混。
- **多 session 规则**（CLAUDE.md）：这期是功能开发，在分支上做、合进本机 main；改版本号、打 tag、上传、改 `latest.json` 都归发版 session，本期只把脚本和流程写好。
- **已有的部件**：
  - 服务没有图形界面时本来就给终端和端口（`rust/service/src/workers.rs` 的 `capabilities`）。
  - `rapp connect` 已经能打印连接串（`rust/cli/src/main.rs` 的 `Cmd::Connect`）。
  - 设密码只有界面调用（服务 IPC 的 `set_password`，`rust/service/src/ipc.rs`；界面在 `gui/lib/service_client.dart`）。
  - 在线升级的整条管线在服务里（`rust/service/src/update.rs`：检查、下载、「没人在用」判断、安装、重启请求、回退标记），平台名在 `rust/update/src/lib.rs` 的 `PLATFORM`。Linux 现在走 `preflight` 直接拒绝（`rust/cli/src/update.rs`：「Linux 上还不能在线升级」，因为没有 launchd 帮它重启）。
  - Linux 上现在是界面去启动服务（`gui/lib/main.dart` 的 `findBinary('rapp-service', …)`）。

## 方案

**升级方式**
- A. 自己在线升级（**选了**）：复用服务里现成的升级管线，加一个 Linux 无界面的「安装 + 重启」实现，重启交给 systemd。代价是多写一段安装和测试。
- B. 手动：每版 ssh 进去重跑 `install.sh`。做得少，但机器人在外面时没人升，「叫醒 Host 升级」也用不上。东家没选。

**在哪编**
- Mac 上 Docker 原生 ARM64（**选了**）：发版 session 本来就在这台 Mac，原生速度，系统基线可控。
- Mac 上交叉编译（zig / 交叉 gcc）：要处理 C 依赖（ring、alacritty 依赖等）的交叉工具链，glibc 基线难控。
- 交给 Linux 机器：那台是 x86_64 的 Arch，不是 ARM64 也不是 Ubuntu；还要跨机器协调发版。

## 设计

### 1. 包

`rapp-<版本>-linux-arm64-headless.tar.gz`，解开是一个目录 `rapp-<版本>-linux-arm64-headless/`：
- `rapp-service`、`rapp-term`、`rapp-cli`
- `rapp`：入口脚本。所有参数交给 `rapp-cli`；不带参数时打印用法（没有界面可开）。
- `install.sh`、`uninstall.sh`、`rapp.service`（systemd 单元模板）
- `LICENSE`、`BUILD-INFO.json`（提交、Rust 版本、编译用的系统和 glibc 版本）、`README.txt`（三步：装、设密码、拿连接串）

是否带 `rapp-hub`（以及它要的 `rapp-client`）：看 `rapp host send`、`rapp term send <别的设备>`、`rapp who` 这类「从这台出去找别的设备」的命令要不要它。要就带上，不要就不带。第一期机器人只被连，Host 留在 Mac 上；第二期 Host 会住进机器人，那时一定要能往外找，所以倾向现在就带上，只要它们也不链图形库。（实现者定，写进计划。）

### 2. 安装

`sudo ./install.sh [--user <账号>]`，默认账号是 `SUDO_USER`（R1 上是 `unitree`）。不许用 root 当运行账号。
- 程序放 `/opt/rapp/<版本>/`，`/opt/rapp/current` 指向当前版本；`/opt/rapp` 归运行账号所有（在线升级要能写）。
- `/usr/local/bin/rapp` 链到 `/opt/rapp/current/rapp`。
- 装 `/etc/systemd/system/rapp.service`：`User=<账号>`、`Restart=always`、`After=network-online.target`、`ExecStart=/opt/rapp/current/rapp-service`，**`KillMode=process`**（服务重启不杀它拉起的终端进程，见反目标）。`systemctl enable --now rapp`。
- 数据目录用那个账号的默认 `~/rapp`（`rust/net/src/config.rs` 现有规则），不另设。
- 重复运行等于重装同版本或升级，不丢数据目录。`uninstall.sh` 停服务、删单元和 `/opt/rapp`，数据目录留着并打印位置。
- 装完打印下一步：`rapp password set`，然后 `rapp connect`，把输出贴到 Mac 的「加设备」。

### 3. 第一次设置

- 新命令 `rapp password set`：在终端里输两遍（不回显，沿用 CLI 已有的 `rpassword`），调服务 IPC 的 `set_password`。也接受 `--stdin`，给脚本用。语义和界面里改密码一样：改了会踢掉所有已登录的连接（[[device-password]]）。
- 这条命令所有平台都能用，不只 Linux。
- 连接串用现成的 `rapp connect`。

### 4. 在线升级

- 平台名 `linux-arm64-headless`。**只有这个包里的程序**认这个平台名：编译时由打包脚本打开（cargo feature 或编译期环境变量，实现者定）；Omarchy 的 GUI 和 Omarchy 包里的服务照旧，不会去找它。
- 服务的升级管线在这个平台上照常走：定时检查 `latest.json` → 下载 tar.gz → 核对 sha256 → 解到 `/opt/rapp/<新版本>/` → 先跑一次 `<新版本>/rapp-service --version` 确认能起 → 切 `current` → 服务自己退出，systemd 拉起新版本。新版本起不来就按现有回退标记的规则切回旧版本。旧版本目录留最近一个，更早的删掉。
- 「没人在用才装」的判断沿用现有语义，但**常驻的终端不算「有人在用」**：机器人上 Host 的终端是一直开着的，要是算，就永远升不了。只看有没有人正连着这台在操作（实现者照现有 `procs_in_use` 的规则改出 Linux 无界面版，写清楚判断条件）。
- 重启不杀终端：靠 `KillMode=process` 加终端进程本来就和服务分开的设计。验收时必须实测：升级前开一个终端跑着 `sleep`，升级后它还在、还能连上。
- `rapp update` 在这个平台上不再走「Linux 不能在线升级」的拒绝；Omarchy 照旧拒绝。
- SF-261214-03 的「新版本发布后叫醒 Host 升级」走的是同一条管线，不另做。

### 5. 发版流程

- 新脚本 `scripts/package-linux-headless.sh`：在 Docker `linux/arm64 ubuntu:20.04` 里编 `-p rapp-service -p rapp-term -p rapp-cli`（加上第 1 节定下的），打包，出到 `dist/`，打印 sha256 和大小。要求干净的工作区，版本号从 `rust/Cargo.toml` 取，和 `package-linux.sh` 一样。
- 新脚本 `scripts/test-linux-headless.sh`（冒烟测试，门禁的一部分），在 `ubuntu:20.04` 和 `ubuntu:22.04` 的 arm64 容器里各跑一遍：
  1. 三个程序都不依赖图形库（`readelf -d` 里没有 gtk、wayland、X11、webkit）；
  2. 不带界面起服务；
  3. `rapp password set --stdin` 成功，`rapp connect` 打印出连接串；
  4. 开一个终端，往里打 `echo ok`，读回 `ok`。
  容器里没有 systemd，`install.sh` 的 systemd 部分在这里跳过（给 `install.sh` 一个 `--no-systemd` 开关）；systemd 那段在真机上验收。
- 发版 session 的步骤（`rapp-release` skill 和 CLAUDE.md「发版步骤」同步改）：
  1. 门禁里加 `test-linux-headless.sh`。
  2. 打完 macOS 包后跑 `package-linux-headless.sh`。
  3. 上传 tar.gz 和 SHA256SUMS；`latest.json` 多一项 `linux-arm64-headless`（url、sha256、size，和其他平台同一格式），由 `package-macos.sh` 写 manifest 时一起写进去。
  4. 核对 digest 时把这一项也对一遍。
- 只影响 Linux 的改动（`cfg(target_os = "linux")`）照旧不单独触发发版，跟着下一次 macOS 发版一起出。CLAUDE.md 这一条加半句说明。
- 发版说明不为这个包单写一条，除非这一版改了它。

## 验收

- Docker 里：上面四项冒烟测试在 20.04 和 22.04 都过。
- 升级：在 Docker 里用本地的假 `latest.json` 从 N 升到 N+1，开着的终端不断。
- 真机（R1 EDU 到手后，写进 `tasks/todo.md`）：`install.sh` 装上，开机自起，Mac 上加设备、开终端，发一版后自己升上去，终端不断。

## 留给实现者的

- 带不带 `rapp-hub` / `rapp-client`（第 1 节的判断标准）。
- 平台名用 cargo feature 还是编译期环境变量打开。
- Linux 无界面版「没人在用」的具体判断。
- Docker 里 Rust 工具链怎么装、缓存卷怎么命名、并行任务数取多少。
- `/opt/rapp` 里旧版本目录的清理时机。
