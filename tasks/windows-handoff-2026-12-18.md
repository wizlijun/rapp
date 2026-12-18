# 交给 Windows 机器：对齐到本机 main（2026-12-18）

Mac 上跑不了 `scripts\check-windows.ps1`，这台 Mac 也连不到 Windows 机器。下面是 Windows 集成 session 合 `origin/main` 时要做的事。Mac 这边做过的只有交叉编译（见第四节），**没有链接、没有跑测试**。

## 一、基线和要跑的

- **上次 Windows 过门禁的提交（推断）：`569d74693`**（`merge: 修复 rapp-term Windows clippy 多余导入（fix/term-win-clippy）`，+0800，第一个父提交是 Mac 的 `e1cbaf775`）。依据：它修的是只有 Windows clippy 才报的多余导入（`tmux_pane` 只在 unix 上用），说明那棵树上跑过 Windows 的 clippy。**请 Windows 那边确认那次是不是完整的 `check-windows.ps1` 全绿**；不是的话基线往前推，第三节里的旧条目都要算进来。
- **要对齐到：本机 main `2ea3ef3d9` 以后**（`2ea3ef3d9` 已经在 `origin/main`；这次只多了 `tasks/` 下的文档）。
- 步骤：
  1. `git fetch origin`，`git merge origin/main`
  2. `scripts\check-windows.ps1`（能做就加 `-Build`，顺带过包自检）
  3. 过了：推 `origin/main`，在 `tasks/todo.md` 第三节列的那些行打勾，写「Windows 门禁过：<提交号>」
  4. 没过：照 CLAUDE.md 的 Windows 集成规矩在 Windows 上修，修的提交号写回 todo.md

## 二、基线以后改到 Windows 会编的代码（按模块）

`git log --no-merges 569d74693..2ea3ef3d9 -- rust gui/windows` 共 12 个提交，全是 12-18 的；`gui/windows/`、C++、Windows 专用 Dart 都没改。

```
2966ab0bf 2026-12-18 release: 0.15.244
1bef076ac 2026-12-18 feat(adopt): 第 3 段：接管的卡片挂 Host 下、标「接管」，菜单交给 Host / 从 Host 收回，Host 卡片「接管终端…」
9817f5a10 2026-12-18 fix(ai_usage): agy 迁移的终端归属存进 offsets.json、子代理父会话未知时不缓存、2 秒终端探测只看新任务
93c1c4651 2026-12-18 fix(ai_usage,host): accurate agy token, work-hour, subagent, and cost accounting
9ab3b9254 2026-12-18 test(term): 列表的设备行带 adopt: true，两个老测试跟着改
6efb0f44b 2026-12-18 test: 接管的测试过 clippy；host_adopt 去掉没用的 row_of 和多余的反斜杠
d7047c405 2026-12-18 feat(host): 派活和巡检技能加「东家交给你的终端」一段；SHIPPED 加两版（接管 2.4）
b9ecb87c1 2026-12-18 feat(patrol): 巡检用「Host 的人」共用判断；接管的人 blocked 给东家；「东家交给你的终端」叫醒：做完/出错/只开 shell/等东家点头/停了/外部风险还回/名单坏了（接管 2.3）
b7dfdfcb0 2026-12-18 feat(term): 重开集合 = 常驻 ∪ 接管，五处改用它；接管的 Host 在岗才按 Host 的过门禁、开机等 Host；restart_ran（接管 2.1、2.2）
54a91ed94 2026-12-18 feat: rapp host adopt/release、服务的 host_adopt 和界面请求、term ls 标记列、host status 一段（接管 1.4、1.5）
0ae936026 2026-12-18 feat(term): serve 的接管名单和 adopt 请求（接管 1.2、1.3）
a27741067 2026-12-18 feat(patrol): 「Host 的人」共用判断和共用样例（接管 1.1）
```

| 模块 | 提交 | 改了什么 | Windows 上重点看 | 怎么验 |
|---|---|---|---|---|
| rapp-term（接管名单、重开） | 0ae936026、b7dfdfcb0、54a91ed94、6efb0f44b、9ab3b9254 | `serve/adopt.rs`（新）、`serve/commands/adopt.rs`（新）、`gated.rs`、`restart.rs`、`kept.rs`、`serve.rs`、`list.rs`；`Cargo.toml` 新依赖 `rapp-patrol` | ① `commands.rs` 里 `mod restart` 只在 unix 上编，接管名单变化时 `#[cfg(unix)] self.restart_retain()`，Windows 上走 `#[cfg(not(unix))] self.restart.retain(&ids)`（`serve/commands/adopt.rs:74`、`commands.rs` 的保存常驻那段）；② `RESTART_NOTE_ADOPTED` 只在 unix；③ rapp-term 第一次依赖 rapp-patrol，Windows 上要能链接；④ `tests/serve.rs` 整个文件 `#![cfg(unix)]`，**Windows 上接管没有任何自动测试** | 门禁的 clippy `-D warnings` 没有 dead_code / unused；`cargo test -p rapp-term` 过；真机：Windows Terminal（不在 rApp 里）跑 `rapp host adopt <编号>` 成功，`rapp term ls` 最后一列写「接管」，`rapp host status` 有「接管的终端」；`rapp host release <编号>` 还回。Windows 上没有常驻自动重开，接管的终端重启后不会自己回来，这是已知的 |
| rapp-service：AI 用量（agy） | 93c1c4651、9817f5a10 | `ai_usage/` 的 adapters、config、link、mod、price、quota、store；transcript 计 token、子代理并入父任务、`offsets.json` 存终端归属 | agy 的 transcript 目录和 `offsets.json` 的路径拼接（反斜杠、盘符）；`adapters.rs:133` 的 `#[cfg(not(unix))]` 分支（这次没改它，但新代码走它） | `cargo test -p rapp-service ai_usage`；`cargo test -p rapp-testkit --test ai_usage`（没加 cfg，Windows 上会跑）；装了 agy 的话 `rapp tokens tasks --json` 里 agy 任务有 token 和费用 |
| rapp-service：AI 用量（工时规则，Windows 门禁没跑，Host 同意先合） | fix/work-time-rules（15af9876b、6b77db300、a50b4e3b2） | `ai_usage/adapters.rs`（`Ev` 加 `wake`，Claude/agy 认定时回合）、`ai_usage/store.rs`（`Task` 加 `wakes`，`spans()` 改成返回 Vec）、`host/ledger.rs`（测试里补字段）；不带 `cfg` | 没有平台相关代码；`tasks.jsonl` 多一个可选字段 `wakes` | `cargo test -p rapp-service ai_usage`（新测试 7 个）；`cargo test -p rapp-testkit --test ai_usage`；clippy `-D warnings` |
| rapp-service：Host、接管请求 | 54a91ed94、93c1c4651、b9ecb87c1 | `host/adopt.rs`（新）、`host/component.rs`、`host/harness_models.rs`、`host/ledger.rs`、`ipc.rs`、`peer.rs`、`term.rs`、`term_cmd/far.rs` | 新 IPC 请求 `host_adopt`，界面和 CLI 都走它 | `cargo test -p rapp-service`；`rapp host status` 能跑 |
| rapp-cli | 54a91ed94、b9ecb87c1、93c1c4651 | `host.rs`（adopt / release / status）、`term.rs`（ls 标记列）、`statusline.rs` | 退出码（7 = 要东家点头） | `cargo test -p rapp-cli`；`rapp host adopt --help` |
| rapp-patrol | a27741067、b9ecb87c1、d7047c405 | `people.rs`（新）、`round.rs`、`terms.rs`、`install.rs`、`testdata/host_people.json`（新，362 行） | 样例 JSON 在 Windows 上换行（autocrlf）不影响解析 | `cargo test -p rapp-patrol` |
| rapp-hub、rapp-net | 1bef076ac、54a91ed94 | `hub/terms.rs`、`hub/lib.rs`；`net/msg.rs` 加字段 | 共用协议 | `cargo test -p rapp-hub -p rapp-net` |
| rapp-testkit | 54a91ed94、6efb0f44b、93c1c4651 | `tests/host_adopt.rs`（`#![cfg(target_os = "macos")]`，Windows 不编）、`tests/ai_usage.rs` | — | 门禁里自然会跑 |

## 三、todo.md 里没勾的 Windows 门禁条目

行号是本次提交后的 `tasks/todo.md`。

### 这次合进来的，必须跑门禁

- L5312〔接管终端第 1、2 段：真机验收〕Windows：门禁（`scripts/check-windows.ps1`）在 Mac 上跑不了，合进 main 前没跑；Windows 集成 session 合并后跑一次。

### 基线以前的（如果 `569d74693` 那次是完整门禁，这些都已经盖住，打勾即可）

- L173〔能力目录 `rapp who`：真机检查〕Windows 门禁待做：`rust/service/src/who/procs.rs` 的 `SUPPORTED`（`cfg!(any(target_os = "macos", target_os = "linux"))`）在 Windows 上是 false，`rapp who scan` 说「
- L609〔远程右键菜单「粘贴」〕0. **Windows 门禁**：改了 `rust/host-windows/src/win/uia.rs`（`cfg(windows)`），要在 Windows 机器上跑 `scripts/check-windows.ps1`。Mac 上只做了 `--target x86_64-pc-windo
- L733〔会话历史第 3 段：盘点清单〕11. Windows 机器同步这一段时跑一次 `scripts/check-windows.ps1`：`rust/term/src/pty/local.rs` 的 `Status::first`、`Status::started` 新加了 2 处 `cfg(not(unix))` 的分支（本机只用
- L746〔Host 能力分层第 1 段：`rapp host`、组件巡〕7 Windows 机器：`rapp host init/patrol --dry-run` 能跑，组件巡检能叫醒 Host（Windows 的门禁和真机）
- L767〔Host 档案第一期〕15 Windows 机器：过 `scripts/check-windows.ps1`，并做上面第 7、8、9 条（心跳和考勤在 Windows 上要能用）
- L3475〔macOS 系统级服务〕Windows 机器跑 `scripts/check-windows.ps1`：`spawn_host` 现在在 `spawn_blocking` 线程里调 `SvcHostSpawner::spawn`，这段是共用代码
- L3490〔macOS 系统级服务〕Windows 机器上跑一次 `scripts/check-windows.ps1`（共用的 `spawn_host` 改成了 `spawn_blocking`，prelogin 的 shares/labels/maps/sinks 改成只读加载）；Linux 上 `cargo check --wo
- L4383〔会话编号和终端历史，第 1 段〕**合并前**：改了 `cfg(windows)` 的代码，要在 Windows 机器上过 `scripts/check-windows.ps1`。这台 Mac 上只做过类型检查，没有链接、没有跑。Windows 上只换编号，不记历史
- L4609〔Host 设置页〕Windows 门禁：在 Windows 机器上跑 `scripts/check-windows.ps1`，过了再合并。
- L4703〔Host 目录改英文名：rename 和旧名提醒〕6. Windows 门禁（`scripts/check-windows.ps1`）过：rename 的测试在 Windows 上照样过（路径、改名重试）。
- L4882〔分享外链〕Windows 机器：跑 `scripts/check-windows.ps1`（走 curl.exe 的路径）
- L4998〔应用锁〕Windows：`scripts/check-windows.ps1`（涉及 service、svc-macos、cli 的 cmdkey、`unlock_channel.cpp`、`system_channel`、`flutter_window`）。
- L5018〔模型档位标记〕0. **Windows 门禁**：这次动了 `rust/term/tests/win_local.rs`（Status 加 `ai`、`need`）和 Host 启动行（`rust/service/src/host/plan.rs` 里 Windows 那条断言），要在 Windows 机器上跑 

### 不用做了

- L588–L603（SF-261213-08 的 Windows 部分）：12-16 的 `178379c64` 在 Mac 和共用代码里撤掉了「rApp 不操作自己」和批准按钮的合成点击拦截，分支 `fix/sf-261213-08-windows`（`a2c86ab8f`，没合进 main）不用再合。请 Windows 那边确认后删掉分支，在 todo.md 划掉这几行。

## 四、Mac 上交叉编译的结果

在本机 main `2ea3ef3d9`（加上这次只改 `tasks/` 的提交）上，用 `x86_64-pc-windows-gnu` 目标、Homebrew 的 mingw-w64 14.0.0_3，排除表和 `check-windows.ps1` 一样：

```
nice -n 19 cargo check -j 2 --workspace --exclude rapp-relay --exclude rapp-host-linux --exclude rapp-client-gtk --exclude rapp-hub-ffi --target x86_64-pc-windows-gnu
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.62s      → EXIT=0
nice -n 19 cargo clippy -j 2 --workspace --all-targets <同样的排除> --target x86_64-pc-windows-gnu -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 37.07s      → EXIT=0，没有警告
```

- ring 的 C 代码用 mingw 编过了（`target/x86_64-pc-windows-gnu/debug/build/ring-*/out/libring_core_0_17_14_.a`），不再卡在 C 依赖上。
- 编到的 crate 包括 rapp-term、rapp-service、rapp-cli、rapp-patrol、rapp-hub、rapp-net、rapp-host-windows、rapp-svc-windows、rapp-testkit（含 `--all-targets` 的测试代码）。
- 不排除时 `cargo check --workspace` 在 rapp-relay 上报错（`tokio::signal::unix`、`std::os::unix`、`admin::forward`），这是预期的：rapp-relay 本来就不在 Windows 上编，门禁也排除它。
- **这只是最低限度的证据**：gnu 目标不是 Windows 上真用的 msvc；没有链接，没有跑任何测试；C++（`gui/windows/runner/`、`unlock_channel.cpp`）和 Flutter 都没编。所以第一节的门禁照样要跑。
- 交叉编译没发现代码问题，所以分支 `fix/windows-align` 没有改 `rust/`。

## 五、Windows 真机验收（门禁过了以后）

真机条目全在 `tasks/device-check-2026-12-18.md` 的「Windows」一节，共 21 条。最要紧的几条：

- L173：Windows 机器合 origin/main 后跑 check-windows.ps1 通过；rapp who scan 说「这台还不支持」
- L411：Windows 上发版后 Host 被叫醒、照做 rapp update --yes 升到新版
- L465：Windows 上按计划 D Task 7 Step 3 验画布，做完打勾
- L600：Windows 电脑 app 上点别的设备和本机 Host 定时任务的「批准」，都批准了
- L611：远程 Windows 的记事本、资源管理器和 Edge 地址栏右键「粘贴」，粘出本机的字
- L5312：Windows 机器上跑 scripts/check-windows.ps1 门禁，全过
- 接管终端（这次新加的，见第二节 rapp-term 一行的「怎么验」）

## 补：dsh-tui 接入（SF-261218-09，Host 同意先合）

Mac 门禁过（cargo test 全量、clippy -D warnings、flutter analyze、flutter test），Windows 门禁没跑。改到 Windows 会编的共用代码：`rust/term`（pty/ask.rs、ps.rs、mod.rs、ai.rs、convo.rs、record.rs、resume.rs、holder.rs，gate/never.rs、kind.rs、words.rs，serve/commands/gated.rs，tests/serve.rs）、`rust/service`（host/check.rs、login.rs、settings.rs，outbox/diff.rs，ai_usage/adapters.rs、config.rs，diag/mod.rs）、`rust/patrol`（tools.rs、install.rs）。没有 `cfg(windows)` 里的改动。dsh-tui 本身没有 Windows 包。

## 补：一台设备只认一个 Host 终端（SF-261218-10，Host 同意先合）

合并提交 14879bbf1。Mac 门禁过（cargo test 全量、clippy -D warnings、flutter analyze、flutter test），Windows 门禁没跑。改到 Windows 会编的共用代码：`rust/term`（pty/fg.rs 加 `same_prog` 和别名表，serve/commands/gated.rs 的 `agent_in_front` 改用它）、`rust/service`（host/plan.rs、host/component.rs、ai_usage/mod.rs）。没有 `cfg(windows)` 里的改动，没有平台相关代码。怎么验：`cargo test -p rapp-term pty::fg`、`cargo test -p rapp-term gated`、`cargo test -p rapp-service host::plan`、`cargo test -p rapp-testkit --test ai_usage`；clippy `-D warnings`。
