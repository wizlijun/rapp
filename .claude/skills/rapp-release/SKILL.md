---
name: rapp-release
description: rApp 的 macOS / iOS / 安卓发版：每小时看一次本机 main 和 origin/main，有新代码就在 .worktrees/release 里跑门禁、发下一个补丁版本（GitHub Release + 官网 + TestFlight），发完通知本机 Host。接手发版 session、做整点发版检查、处理发版失败时用。
---

# rApp 发版（交接用）

规矩以仓库根目录 `CLAUDE.md` 的「合并与发版」一节为准；这里写的是怎么做、脚本在哪、踩过的坑。

## 角色和节奏

- 只有一个发版 session。其他 session 只合并到本机 main，不改版本号、不打 tag、不推。
- **节奏（东家 2026-12-14 定）：每小时检查一次 main**，有新合入就发新版；没有就一句话说没有。
  - 在本 session 里用 agy 的 `schedule` 工具建一个整点 cron（例：`17 * * * *`，避开 :00/:30）；换 session 要重建。token 充足时也可以不用定时，直接持续监控 main 的变化，有新合入就门禁、发版。
  - 上一次门禁或发版还在跑，就跳过这一轮。
  - 东家或本机 Host 说「有新的就构建」时，不等整点，马上做。
- **每发一个版，通知本机 Host「森·太一」**（东家 2026-12-14）：`rapp host send "<一句话>"`；失败就 `rapp term send 森·太一 "<一句话>"`。写版本号、主要内容、要真机点一下的地方。
- Duo 走 TestFlight，不再单独装包。
- 回复东家用中文，简短。要东家拍板的事，一次只问一件。

## 文件和目录

| 位置 | 用途 |
|---|---|
| `/Users/bruce/git/rapp` | 主 checkout，本机 main。别的 session 随时往里合。**里面有东家没提交的文档改动：不 stash、不 reset、不 checkout 掉。** |
| `.worktrees/release`（detached） | 门禁和打包都在这里做 |
| `.worktrees/release-ios`（detached） | iOS 包和 TestFlight 包在这里编 |
| `.worktrees/site-deploy` | 部署官网用 |
| `~/.rapp/release-session/` | 发版脚本（下表），不进仓库 |
| `~/.rapp/release-session/out-<版本>/` | 每个版本的产物和日志（ios.log、android.log、mac-*.log、store.log、upload.log） |

脚本（都在 `~/.rapp/release-session/`）：

| 脚本 | 做什么 |
|---|---|
| `gate-low.sh` | 完整门禁，低优先级、少并发：fixture、flutter analyze、flutter test、swift test、cargo test --workspace、clippy -D warnings、scripts/test-package.sh、website node --test。日志在 `$SP/gate-logs/`，汇总在 `summary`。用 `SP=~/.rapp/release-session/scratch nice -n 15 bash gate-low.sh` 跑，约 25–30 分钟 |
| `release.sh <版本> <build> <过了门禁的sha>` | 改版本号、提交 `release: x.y.z`、打 tag、iOS 设备包、安卓 release APK、macOS arm64+x86_64 包（签名+公证）、建 draft release、上传、核对 digest、undraft --latest、更新 website/releases.json、合 origin/main、推 main 和 tag、部署官网。读同目录的 `notes.txt`（发版说明）和 `relmsg.txt`（release 提交信息）。**做过的步骤会跳过，失败后修好直接重跑**。成功最后一行是 `DONE` |
| `testflight.sh <版本> <build>` | 用 `RAPP_STORE=1` 编商店包，经 Build Uploads API 上传，再调 `testflight-publish.sh`：加密问答、What to Test、加进外部组「rApp Beta」、送审。成功最后是 `DONE` |
| `tf-watch.sh` | 每 10 分钟看 TestFlight 审核状态；通过的自动进「rApp Beta」并通知测试员 |
| `watch.sh` | 每 60 秒看 main / origin/main / origin 上的分支（以前的实时节奏用的；现在整点检查就够） |
| `asc-api.mjs`、`asc.env` | App Store Connect API。**`.p8` 和 asc.env 的内容不打印、不提交** |
| `notarize.sh/.mjs` | 公证（package-macos.sh 通过 RAPP_NOTARIZE 调用） |
| `fwd.py` | 走 en0 的 CONNECT 代理，绕开 TUN 代理对大上传的限速 |
| `duo-wait.sh` | 已经是空壳（Duo 走 TestFlight） |

密钥：`~/.rapp/android-release.jks`、`~/.rapp/android-release.properties`、`~/.rapp/devid-installer/key.pem`、ASC 的 .p8、gh token —— **都不打印、不 cat、不进仓库**。

## 整点检查怎么做

`BASE` 是上次查过的 main（发版后就是发版推上去的 main；看过确认不用发的 Linux/Windows/文档提交之后也往前挪）。

```bash
cd /Users/bruce/git/rapp
git fetch -q origin --tags
git merge -q origin/main -m 'merge: origin/main'        # 冲突见「常见问题」
git log --oneline --no-merges $BASE..main
git diff --name-only $BASE main | grep -v -E '\.md$|^docs/|^tasks/|^website/releases\.json$|^gui/pubspec\.yaml$|^rust/Cargo\.(toml|lock)$|\.canvas$'
git rev-list --count origin/main..main                    # 本机有没推的
```

按改动分类（CLAUDE.md）：

- **没有改动**：一句话「没有」。
- **只改文档**（`*.md`、`docs/`、`tasks/`、`.canvas`）：不发版，马上推：
  `for i in 1 2 3; do git fetch -q origin; git merge-base --is-ancestor origin/main main || git merge -q -m "merge: origin/main" origin/main || exit 9; git -c http.version=HTTP/1.1 push -q origin main && echo pushed && break; sleep 10; done`
- **只影响 Linux**（`gui/linux/`、`scripts/*linux*`、`scripts/linux-headless/`、`cfg(target_os = "linux")`）或 **只影响 Windows**（`rust/host-windows/`、`rust/svc-windows/`、`gui/windows/`、Windows 脚本、`cfg(windows)`）：不发 macOS 版。共用 Dart 文件里只动了 Linux/Windows 那一段（比如 `platform_caps.dart` 的 `'linux' =>` 分支）也算。看 diff 确认。
- **其他（共用代码、Mac、iOS、安卓）**：发下一个补丁版本。

## 发版步骤

1. **门禁**（在 `.worktrees/release`）：
   ```bash
   S=$(git -C /Users/bruce/git/rapp rev-parse --short=8 main)
   cd /Users/bruce/git/rapp/.worktrees/release && git checkout -q -- gui/pubspec.lock && git checkout -q --detach $S
   cd ~/.rapp/release-session && SP=$PWD/scratch nice -n 15 bash gate-low.sh
   cat scratch/gate-logs/summary          # 全部 EXIT=0 才算过
   ```
   再跑无界面 Linux ARM64 包的冒烟测试（gate-low.sh 还没带上它时手动跑；colima 没起就 `colima start`）：
   ```bash
   cd /Users/bruce/git/rapp/.worktrees/release
   D=$HOME/.rapp/release-session/scratch/headless && rm -rf "$D" && mkdir -p "$D"
   DIST_DIR=$D nice -n 15 scripts/package-linux-headless.sh && scripts/test-linux-headless.sh "$D"/rapp-*-linux-arm64-headless.tar.gz
   ```
   最后一行是 `######## all passed` 才算过。第一次编要 20 分钟上下（Docker 卷 `rapp-headless-cargo`、`rapp-headless-target` 里有缓存以后快很多）。
   读结果：`grep -E "^test result" cargo.log | awk '{p+=$4; f+=$6} END {print p,f}'`、`grep -E "^test .* FAILED$" cargo.log`、`grep Executed swift.log | tail -1`、`tail -1 flutter.log`、`grep -A3 "^Failing tests" flutter.log`、`grep ^error clippy.log`。
2. **失败怎么判**：
   - 负载偶发：单独重跑 3 次。**必须经 cargo 跑**（直接跑测试二进制，testkit 会因环境失败）：
     `cd .worktrees/release/rust && cargo test -q -p <包> --lib|--test <文件> <测试名> -- --exact`。
     找包：`awk '/Running /{b=$0} /^test <名> .* FAILED$/{print b}' cargo.log`。flutter：`cd gui && flutter test <文件>`。
     3/3 过就算偶发，写进 `relmsg.txt`。常见的偶发：testkit 的 host_component、term_cmds the_ninth、rapp-term pty、hub-ffi（一个超时，另两个锁中毒连带）、res::link 分享测试、flutter local_section_test。
   - 真失败（编译错、clippy、重跑还挂）：**停下，告诉东家是哪个提交、哪一行、建议怎么修，等东家定**。东家同意了才改（在分支上改，照 CLAUDE.md 合进 main，再重跑门禁）。
3. **定版本号**：`git fetch origin --tags`，取 `max(origin 上 v0.15.* 的最大号, pubspec 版本号) + 1`；build 号 = pubspec 的 `+N` 再加 1。**Windows 机器也发版、会占号**：如果要发的号已经在 origin 上，就在 `.worktrees/release` 里 detach 到过了门禁的 sha、`git merge origin/main`，确认多出来的只有版本号/文档/Windows/Linux，再用下一个号发这个合并后的 sha。
4. **写说明**：`notes.txt` 照 CLAUDE.md「写给用户看的文字」：**一律英文优先（东家 2026-12-19 定，长期有效）：先写英文，中文附在后面**（GitHub Release、TestFlight What to Test、官网版本说明、changelog 均如此）；各一句话标题 + 不超过 5 条要点，用界面上的词，不写实现；界面上的词照用户屏幕上看到的写，界面还只有中文时，写中文原词加英文注，比如「全局设置」(Global settings)；末尾固定互通说明（`Compatible with 0.15.35 and later` / `和 0.15.35 以后的版本互通`）。写之前看提交确认范围。`relmsg.txt`：`release: x.y.z` + 门禁结果（偶发写清楚）+ `Co-Authored-By: Antigravity <noreply@google.com>`。

   `notes.txt` 的样子（英文在前，空一行，再中文）：

   ```
   One Host terminal per device, and agy is recognized as a Host too
   - A new terminal with the same name no longer takes the Host mark; the old Host has to quit first
   - When agy is the Host, it is seen as online even when its program shows as antigravity
   - Compatible with 0.15.35 and later

   一台设备只认一个 Host 终端，agy 当 Host 也能认出来
   - 同名新终端不会抢走 Host 标记，旧 Host 退出后才会认下仍在跑的那个
   - 使用 agy 当 Host 时，前台程序显示为 antigravity 也能正确认出 Host 在线
   - 和 0.15.35 以后的版本互通
   ```
5. **无界面 Linux ARM64 包**（东家 2026-12-18 定：R1 EDU 的 Jetson 等，自己在线升级）：release 提交打好 tag 以后、打 macOS 包以前，在 `.worktrees/release` 里跑 `scripts/package-linux-headless.sh`，出 `dist/rapp-<版本>-linux-arm64-headless.tar.gz` 和 `…-SHA256SUMS`；再 `RAPP_LINUX_HEADLESS=dist/rapp-<版本>-linux-arm64-headless.tar.gz scripts/package-macos.sh dist/rapp-<版本>-android-arm64.apk`，latest.json 里就多一项 `linux-arm64-headless`。上传时带上 tar.gz 和 SHA256SUMS；核对 digest 时 `plutil -extract assets.linux-arm64-headless.sha256 raw -o - dist/latest.json` 和 SHA256SUMS 对一遍。
   **`release.sh` 还没带上这几步**（它在 `~/.rapp/release-session/`，不在仓库里）。接手的发版 session 要改它四处：① 门禁后、打 macOS 包前调 `scripts/package-linux-headless.sh`；② 调 `package-macos.sh` 时设 `RAPP_LINUX_HEADLESS`；③ `gh release upload` 加 tar.gz 和 SHA256SUMS；④ 核对 digest 加 `linux-arm64-headless` 这一项。没改之前手动做这几步。
   发版说明不为这个包单写一条，除非这一版改了它。
6. **发版**：`cd ~/.rapp/release-session && nice -n 10 bash release.sh <版本> <build> <sha>`（约 15–25 分钟），看到 `DONE` 再 `CARGO_BUILD_JOBS=5 nice -n 5 bash testflight.sh <版本> <build>`。
7. **通知 Host**，再一句话告诉东家：版本、内容、TestFlight 状态。

## TestFlight

- App id 6842904230。内部组「rApp Team」`0bd2bc10-72b5-4775-b1a1-b2bfdb13a6dd`（不用审核，上传完就能装）；外部组「rApp Beta」`ac6e37a9-6503-469a-ba7e-1acbce8387d4`。
- **只留最新版在审**（东家 2026-12-18）：每次新 build 送审后，自动让更旧、还在 `WAITING_FOR_REVIEW` 的 build 过期（`testflight-publish.sh` 调 `tf-make-room.mjs` 做这件事，输出里的 `expired NNN`）；已审过、测试员能装的不动。
- What to Test 不收 ⚠、✕ 这类符号（409 INVALID_TEXT）：写一份去掉符号的 `whatsnew-<版本>.txt`，脚本会优先用它；已经传了的用 PATCH `/v1/betaBuildLocalizations/<id>` 改。
- API 路径以 `/v1/...` 开头；API key 不能给 CUSTOMER_SUPPORT 角色。不要动 Admin key「hemorydevops」。

## 常见问题

- **release.sh 报 `merge origin/main (aborted)`**：别的机器往 origin 推了冲突的东西。`git merge-tree --write-tree --name-only main origin/main` 看冲突文件，在主 checkout 里手动合：`tasks/*.md` 两边都留；`rust/Cargo.lock` 用本机的，再 `cargo metadata --offline --locked` 验；代码冲突看清楚两边，合完在 `.worktrees/release` 里跑相关测试和 `flutter analyze`。提交后直接重跑 release.sh，它会接着做。
- **tag 推不上去，报缺 `workflow` 权限**：要推的提交里有改 `.github/workflows/` 的。让东家运行 `!gh auth refresh -h github.com -s workflow`（`!` 前面不能有空格）。2026-12-15 已经授权过。
- **`app in the arm64 zip is not notarized`**：多半是公证检查偶发。手动验：解压 zip，`xcrun stapler validate` 和 `spctl -a -vvv -t exec` 都过就直接重跑 release.sh。
- **官网核对读到空**：CDN 刚部署完；隔一会儿 `curl -s https://rapphub.com/releases.json | head` 再看。
- **`cfg(windows)` 的代码在 Mac 上 clippy 报错**（多余导入、`..Default::default()` 多余）：是 Windows 机器的提交带来的真失败，照第 2 步报给东家。
- **门禁跑着又来了新代码**：开跑不到 10 分钟，可以停掉重跑：`pkill -f gate-low.sh; pkill -f "$WT/rust/target"; pkill -f "$WT/gui"; pkill -f "$WT/Sources"`（只杀自己的；别的 worktree 的 xcodebuild 不是你的）。跑了很久就让它跑完，新代码下一版带。
- **中途叫停发版**：停掉 release.sh 后，本机可能留下没推的 `v<版本>` tag；先 `git ls-remote --tags origin v<版本>` 确认 origin 上没有，再 `git tag -d v<版本>`，下次在新的 sha 上重跑门禁。
- **机器负载**：这台 Mac 是共用的，门禁和打包都用 nice，不要同时跑两份门禁。

## 问各 session 有没有没合的代码

`git worktree list` + `git rev-list --count main..<分支>` 看哪些分支比 main 多；`probe/*`、`spike/*` 是试验分支，不合。要问 session 就用 `manage_subagents` / `send_message`；问 Host 用 `rapp term send 森·太一 "..."`，等它回话用 `rapp term wait 森·太一 --after <状态号>` 再 `rapp term read 森·太一 --lines 25`。
