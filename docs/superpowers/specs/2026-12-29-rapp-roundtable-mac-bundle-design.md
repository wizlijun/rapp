# rApp 带上圆桌的窗口（rt-mac-pack）

日期：2026-12-29　分支：`feat/rt-mac-pack`（从本机 main `402d55aed` 拉）　状态：方案定为 A，第一步做完，没合 main

峻哥 12-29：「macos 版本的 rapp 圆桌，我希望作为一个安装包安装到 rapp 中。并在同样的位置可以快捷的调出来。」接着说「要计划一下 windows 版和 linux 版了」。

「同样的位置」是 rApp「需要你」列表最上面那几项：原来的「圆桌」改名「圆桌画布」，上面新加「圆桌骑士」（改名和词条归 rt-ios-ra，见它的报告「词条」一节）。电脑上点「圆桌骑士」做什么，归这份规格。

产品方向（峻哥 12-29）：普通用户日常只用圆桌对话和手机 app 里的对话，不开终端。所以这份规格里，装圆桌、升级圆桌、打开圆桌都不能要用户敲命令（§8 列出现在还要开终端的地方）。

## 1. 现状

| 东西 | 在哪 | 出处 |
|---|---|---|
| 圆桌的窗口 | 另一个仓库 `~/git/rapp-roundtable`，Tauri 2，main `bd98f71`；`npm run build-app` 出 `target/release/bundle/macos/rapp-roundtable.app`，bundle id `app.rapp.roundtable` | `src-tauri/tauri.conf.json`、`package.json` |
| 大小 | 这台上的一份 32 MB：程序 19 MB，资源 13 MB（新人 5.2 MB、底图 6.0 MB、图标 1.5 MB） | `du -sh` |
| 怎么和外面打交道 | 只跑 `rapp` 命令。先看 `RAPP_ROUNDTABLE_RAPP`，再看 PATH，再看 `/usr/local/bin`、`/opt/homebrew/bin`、`~/.cargo/bin`、`~/.local/bin`；跑之前去掉 `RAPP_TERM`、`RAPP_HOST_DIR` | `src-tauri/src/rapp.rs` 的 `locate`、`command` |
| 私有素材 | `art/` 不进 git：底图（`art/v3-squad/table-bg.png` 等）由 `scripts/stage-art.sh` 在打包前拷进 `web/public/theme/`，打进 app 的 `Resources/theme/`；app 图标（老布的脸）由 `scripts/stage-icon.sh` 拷进来。七位角色包不在 app 里，`art/v3-squad/install.sh` 用 `rapp-roundtable wardrobe add` 装进 `~/.rapp-roundtable/` | 这几个脚本 |
| 没有私有素材时 | 新人（`characters/recruit/`，进 git）随 app 走，坐在每个没有角色包的 Host 的位子上；没有底图时窗口画 CSS 的桌子；没有图标集时用 git 里的 `src-tauri/icons/`。窗口照常能用：说话、看记录、批确认都不靠图 | rapp-roundtable README「新人」「主题」两节 |
| 新人的图的许可 | **待定**：`characters/recruit/NOTICE.md` 写着东家还没说这套图是否按 MIT 放出 | NOTICE.md |
| rApp 的 Mac 包 | `scripts/package-macos.sh`：一个 `rapp.app`（147 MB），里面 `Contents/MacOS/` 有 rapp-service、rapp-hub、rapp-cli 等；由里到外签名（Developer ID + hardened runtime），pkg 和 app 都公证；出 pkg、zip、`latest.json` | 脚本本身 |
| rApp 的自动升级 | 下载 zip，整个 `rapp.app` 换掉（系统模式下由 rapp-daemon 换，换之前验整个包的签名） | `rust/service/src/update_mac.rs`、`rust/svc-macos/src/update.rs` |
| 附带应用的机制 | 没有。`~/rapp/shared/apps.json` 是「被控端怎么对待别的应用」的表（发完回车、窗口隐藏、画面参数），和装附带程序无关；`Contents/Resources/app_actions.json` 同理 | apps.json、package-macos.sh |
| rApp 里打开圆桌 | 只有「需要你」列表第一行「圆桌 ›」，在 rApp 窗口里盖一页 Flutter 画的圆桌 | `gui/lib/ui/needs_you.dart`、`gui/lib/roundtable/roundtable_page.dart` |

## 2. 两种做法

```mermaid
flowchart LR
  subgraph A["A：放进 rapp.app"]
    A1["rapp-roundtable 公开版<br/>（zsh-5 出）"] --> A2["package-macos.sh<br/>查、拷进 Contents/Helpers、签名"]
    A2 --> A3["rapp.app 的 pkg / zip<br/>一起公证"]
    A3 --> A4["rapp update 换整个 rapp.app<br/>圆桌跟着换"]
  end
  subgraph B["B：rApp 里「安装圆桌」"]
    B1["rapp-roundtable 公开版 zip<br/>单独签名、单独公证"] --> B2["GitHub Release 或 latest.json<br/>多一项 roundtable-macos-arm64"]
    B2 --> B3["rApp 下载、验 sha256、<br/>解到 ~/Applications"]
    B3 --> B4["rApp 自己管版本：<br/>比对、换、失败退回"]
  end
```

| | A：放进 rapp.app | B：rApp 里「安装圆桌」 |
|---|---|---|
| 大小 | rapp.app 多约 26 MB（程序 19 MB + 新人 5.2 MB + 图标；不带底图），zip 估计多 10 MB 左右；不用圆桌的人也下 | rApp 不变；要圆桌的人另下约 10 MB |
| 签名公证 | 和 rapp.app 一起：先签 `Helpers/rapp-roundtable.app`，再签外面的 app；pkg 公证一次就盖住。验 `codesign --verify --deep --strict` 一起验 | 圆桌的 zip 要自己签 Developer ID、自己送公证、staple；下载下来带隔离属性，没公证好 Gatekeeper 就拦 |
| 升级 | 不用写新东西：rApp 怎么升级，圆桌就怎么升级（包括系统模式下的 rapp-daemon 换包、退回） | 要新写：查新版、下载、验、解压、窗口开着时怎么换、坏了怎么退回 |
| 两个仓库的版本 | rApp 每个版本带一个确定的圆桌版本；两边一起测过才发 | 两边各走各的，要写兼容表：哪个 rApp 配哪个圆桌 |
| 发版流程（zsh-3） | 多一步：打包前准备好圆桌公开版，设 `RAPP_ROUNDTABLE_APP` | 多两步：圆桌单独公证、上传、改清单；rApp 这边还要一套安装和升级的代码 |
| 用户 | 装了 rApp 就有，零操作 | 第一次点要等下载；断网、代理慢时装不上 |
| 峻哥自己的几台 | 优先开 `~/Applications` 或 `/Applications` 里他自己那份（带底图和老布的图标）；没有就开 rApp 带的公开版 | 同样要分「自己那份」和「下载的那份」 |

**推荐 A。** 代码少、升级零新增、版本天然对得上、普通用户零操作。多出的 10 MB 下载换来的是不需要第二条升级链路。B 的好处（圆桌能单独快发）现在用不上：发版 session 每次有合并就发，圆桌改了跟着下一个 rApp 补丁版本就出去了。

## 3. Mac：怎么放进去（A）

```
rapp.app/
  Contents/
    MacOS/        rapp（GUI）、rapp-cli、rapp-service …
    Helpers/
      rapp-roundtable.app      ← 圆桌公开版，原样一整个 app
    Resources/ …
```

`scripts/package-macos.sh`（第一步已经改好）：

1. 设了 `RAPP_ROUNDTABLE_APP=<rapp-roundtable.app>` 时，清空 `dist/` 之前先查（`scripts/lib/release.sh` 的 `roundtable_app_check`），过了拷到一边：
   - 目录名是 `rapp-roundtable.app`，bundle id 是 `app.rapp.roundtable`，有 `Contents/MacOS/rapp-roundtable`；
   - `Contents/Resources/rapp-public.json` 里 `"public": true`（圆桌那边的公开版打包写的，见 §9 清单第 1 条）；
   - `Resources/theme/` 里没有图（底图是私有的）；（12-31 改：公开版带默认主题和新人，图只认 `scripts/roundtable-art.json` 里的，见 `2026-12-31-rapp-roundtable-data-design.md`）
   - `Resources/` 里除了 `default/`（新人）以外没有 png / jpg / webp / p2lrt。
   不过就停下、不打包。这台上现在那份（带底图、没有 rapp-public.json）实测被拒。
2. 拷进 `Contents/Helpers/rapp-roundtable.app`；它的程序和别的程序一起查架构（`lipo -archs`），x86_64 的 rApp 要 x86_64 的圆桌。
3. 由里到外签名：圆桌的 app 用同一个身份、`-i app.rapp.roundtable`、hardened runtime，不加 entitlements（只是一个 WebKit 窗口，跑 rapp 命令）；然后照旧签 rapp.app，`codesign --verify --deep --strict` 一起验，公证一起过。
4. 没设：打印「!! no round table window」，照常打包，rapp.app 里没有圆桌（开发时的包就是这样）。

升级、卸载不用改：zip 里是整个 rapp.app，换了就换了；`uninstall-macos.sh` 删整个 rapp.app，`~/.rapp-roundtable/`（角色包、衣橱）留着，和现在一样。

### 3.1 私有素材

- 公开包只带新人和 CSS 的桌子，图标用 git 里的那个。窗口照常能用（§1 表里那一行）。
- 峻哥自己的几台：角色包照旧用 `install.sh` 装进 `~/.rapp-roundtable/`。这是数据，rApp 带的公开版也读得到，所以七位的样子在公开版里也在。
- 只差底图和图标。两条路，都不用 rApp 改：
  - 现在：他自己的那份放在 `~/Applications/rapp-roundtable.app`，「圆桌骑士」先开它（§4.1 的顺序）；
  - 更好（§9 清单第 3 条）：圆桌从 `~/.rapp-roundtable/theme/` 读底图，盖过 app 里的；`install.sh` 把底图也装到那里。这样他用 rApp 带的那份就行，跟着 rApp 升级，不用自己再打包。
- 新人的图要不要进公开包，要峻哥定（报告「要峻哥定的」第 1 条）。不让进，公开版就不带 `default/`，座位上是占位牌（圆桌已有的退路），`roundtable_app_check` 不用改。

## 4. 入口

```mermaid
flowchart TD
  T["点「圆桌骑士 ›」或按 ⌃⌘K"] --> C{"圆桌已经开着？<br/>（按 bundle id 找，哪一份都算）"}
  C -- 是 --> F["带到前面"]
  C -- 否 --> P{"按顺序找第一份在的"}
  P -- "~/Applications/rapp-roundtable.app" --> O["LaunchServices 打开<br/>环境加 RAPP_ROUNDTABLE_RAPP"]
  P -- "/Applications/rapp-roundtable.app" --> O
  P -- "rapp.app/Contents/Helpers/rapp-roundtable.app" --> O
  P -- "都没有" --> M["底下一行字：这个 rApp 里没有圆桌骑士，装上最新版的 rApp 就有了"]
  O -- "系统拒绝" --> X["底下一行字：圆桌骑士没打开：系统给的原因"]
```

### 4.1 Mac（第一步已经做好）

- 「需要你」列表：「圆桌骑士 ›」在「圆桌 ›」（rt-ios-ra 改名后叫「圆桌画布」）上面，电脑上才有（`state.phoneForm` 为假，且是 macOS / Windows / Linux）。点了先收起列表，再开窗口。
- 找的顺序（rt-update 12-30 改，见 §12）：rApp 自己带的 `Contents/Helpers/rapp-roundtable.app` → `~/Applications/rapp-roundtable.app` → `/Applications/rapp-roundtable.app`。后两个只在 rApp 没带（自己编的包）时用。
- 已经开着：开着的就是带的那份 → 带到前面（LaunchServices reopen）；开着的是另一份（升级前的旧版、自己另装的）→ 先问「先用开着的」还是「关掉，换成新的」，不问就不关（§12）。
- 开的时候环境里加 `RAPP_ROUNDTABLE_RAPP=<rapp.app>/Contents/MacOS/rapp-cli`（文件在才加）：窗口用的 rapp 和这个 rApp 同一个版本，不靠 `/usr/local/bin/rapp` 那条链接。
- 代码：Dart `gui/lib/roundtable/knights_window.dart`（找哪几处、环境、结果），Swift `gui/macos/Runner/MainFlutterWindow.swift` 的 `KnightsWindow`（`rapp/knights` 通道：找正在跑的、开、回结果）。只在主进程注册，连接管理器那个进程不注册。

### 4.2 词条

用 rt-ios-ra 定的：`charTable` = Round table knights / 圆桌骑士 / 円卓の騎士。这里另加两条：

| 键 | English | 中文 | 日本語 |
|---|---|---|---|
| `charTableMissing` | This rApp doesn't include Round table knights. Install the latest rApp to get it | 这个 rApp 里没有圆桌骑士，装上最新版的 rApp 就有了 | この rApp には円卓の騎士が入っていません。最新の rApp を入れると使えます |
| `charTableFailed` | Round table knights didn't open: {why} | 圆桌骑士没打开：{why} | 円卓の騎士を開けませんでした：{why} |

两个分支都加了 `charTable`（同一个键、同样的字）；合并时留一份。

### 4.3 快捷键

- Mac：rApp 窗口里 **⌃⌘K**。rApp 在 Mac 上只用 ⌃⌘ 开头的组合（⌘ 的归远端画面），⌃⌘K 没有被用过。
- Windows、Linux 暂时不给：那边 rApp 的组合是 Ctrl 开头，Ctrl+K 是终端里删到行尾的键，会抢走。以后要给，从 Ctrl+Shift 里挑一个没用过的。
- 全局快捷键（rApp 不在前面也能叫出来）这一步不做：要辅助功能权限或注册系统热键，另外排。

## 5. Windows、Linux

圆桌本身的 Windows、Linux 版由 zsh-5 在 rapp-roundtable 那边出计划，这里只写 rApp 这边怎么带、入口怎么开。和 Mac 一样走 A：随 rApp 的包走、跟着 rApp 升级。

| | Windows | Linux 桌面（Omarchy x86_64 的 pkg 和便携 tar） | 无界面 Linux ARM64 |
|---|---|---|---|
| 放哪 | 版本目录里的 `roundtable\rapp-roundtable.exe`（Inno Setup 已经把 `{app}\app-<版本>\` 整个目录拷过去，子目录跟着走） | 包里的 `roundtable/rapp-roundtable` | 不带：没有屏幕 |
| 打包 | `scripts/package-windows.ps1` 加一个参数，指向圆桌 Windows 公开版的目录；查法照 Mac：公开版标记、不带私有图 | `scripts/package-linux.sh` 同上；pkg 的 `depends` 加 `webkit2gtk-4.1` | — |
| 签名 | 和别的 exe 一样（Authenticode，有证书时） | 不签 | — |
| 运行库 | WebView2：Windows 11 自带，Windows 10 多数有；没有时 Inno Setup 装 WebView2 的引导安装器（要定是否带） | webkit2gtk-4.1：pkg 靠依赖装上；便携 tar 要系统里有，没有时「圆桌骑士没打开：…」写原因 | — |
| 升级 | 换版本目录，圆桌跟着换（`rust/update/src/winpkg.rs` 不用改） | 换包，跟着换 | — |
| 入口 | 「圆桌骑士 ›」：rApp 自己启动 `roundtable\rapp-roundtable.exe`（第一步已经写好，`knights_window.dart`），环境去掉 `RAPP_TERM`、`RAPP_HOST_DIR`，加 `RAPP_ROUNDTABLE_RAPP=<版本目录>\rapp-cli.exe` | 同左，`roundtable/rapp-roundtable` 和 `rapp-cli` | 没有这一项 |
| 已经开着 | 靠圆桌自己只开一个（Tauri 的 single-instance 插件：第二次启动把第一个带到前面，然后退出），§9 清单第 4 条 | 同左 | — |

## 6. 圆桌起 rapp 的规矩

- 窗口跑 rapp 时去掉 `RAPP_TERM`、`RAPP_HOST_DIR`（圆桌那边已经这样做，`rapp.rs` 的 `command`）。rApp 开窗口时也不给它这两个（Mac 由 LaunchServices 开，本来就不带 rApp 的环境；Windows、Linux 由 `knightsEnv` 去掉）。
- 东家在窗口里说话走 `rapp chat say --owner`，等 owner-say 发版（`fix/owner-say`，还没合）。rApp 这边不用改：窗口用的就是 rApp 带的那个 rapp-cli，owner-say 发了版，窗口就有。

## 7. 两个仓库的版本怎么对上

```mermaid
sequenceDiagram
  participant Z5 as zsh-5（rapp-roundtable）
  participant Z3 as zsh-3（发版）
  participant R as rApp 的包
  Z5->>Z5: 改完、测完，打 tag rr-x.y.z
  Z5->>Z3: 公开版产物（或 tag + 打包命令）
  Z3->>Z3: 发版门禁照旧 + 圆桌公开版的检查
  Z3->>R: RAPP_ROUNDTABLE_APP=… package-macos.sh
  R-->>Z3: rapp.app 里带 rapp-roundtable x.y.z
```

- 第一步：发版 session 每次发版用 rapp-roundtable main 最新的公开版（zsh-5 说哪个能发就用哪个），版本号写进 release 提交的说明里。
- 稳定以后：rapp 仓库里放一个钉住的文件（比如 `scripts/roundtable.pin`：圆桌的 tag 和公开版 zip 的 sha256），发版时按它取、对 sha256；圆桌出新版，改这个文件走一次合并。这一步等 zsh-5 的公开版产物定了再做。
- 窗口和 rApp 之间只有 rapp 命令（`chat ls`、`chat say` 这些），命令的输出不随便改，所以差一两个版本也不会坏；真的改了命令，在 rapp 这边先兼容旧的。

## 8. 还要开终端的地方

| 事 | 现在 | 在圆桌或手机对话里怎么做到 |
|---|---|---|
| 装圆桌、升级圆桌 | 不用：A 之后随 rApp 装、随 rApp 升级 | — |
| 打开圆桌 | 不用：「圆桌骑士 ›」或 ⌃⌘K | — |
| 给 Host 换上自己的角色包 | `bash art/v3-squad/install.sh`、`rapp-roundtable wardrobe add …`，而且要在东家自己的终端里跑（Host 的终端在沙箱里，写不了 `~/.rapp-roundtable`） | 在圆桌对话里对 Host 说「给你换上这套」，Host 把包交给窗口，窗口（以东家的身份跑，不在沙箱里）收下、检查、穿上。要圆桌那边加一个收包的口子，§9 清单第 5 条 |
| 换身、换回去、先别换 | 窗口里已经有「衣橱」按钮 | 已经不用终端 |
| 峻哥自己那份带底图的圆桌 | 自己 `npm run build-app` 再拷到 ~/Applications | 圆桌读 `~/.rapp-roundtable/theme/` 以后（§9 第 3 条）就用 rApp 带的那份，不用自己打包 |

## 9. 要 rapp-roundtable（zsh-5）配合的

1. **公开版打包**：一个命令（比如 `npm run build-public`）出不带任何私有素材的 `rapp-roundtable.app`：不跑 `stage-art`（`theme/` 只有 theme.json、outfits.json）、图标用 `src-tauri/icons/`、跳过 `check-theme`；在 `Contents/Resources/rapp-public.json` 写 `{"public": true, "version": "…", "commit": "…"}`。arm64 一份；要发 Intel 的 rApp 再出 x86_64 一份。
2. **版本号**：`tauri.conf.json` 的 `version` 每次给 rApp 用的版本都加一，打 tag；rApp 发版说明里写带的是哪一版。
3. **底图可以放在用户目录**：先读 `~/.rapp-roundtable/theme/` 的 table-bg / table-fg / table-chair，没有再用 app 里的；`install.sh` 顺带把底图装进去。图标没法这样换，公开版就用 git 里的那个。
4. **只开一个窗口**：Windows、Linux 上第二次启动把第一个带到前面然后退出（Tauri 的 single-instance 插件）；Mac 上窗口关了但程序还在时，再被打开要把窗口重新显示出来（Reopen 事件）。
5. **收包的口子**（为了不开终端）：让 Host 能把画好的角色包交给窗口，窗口检查、问东家一句、穿上。比如窗口盯一个 Host 写得进去的目录，或者走一个 rapp 命令转交。怎么做由 zsh-5 定。
6. **Windows、Linux 版**：计划由 zsh-5 出，和 §5 对一下放哪、叫什么名字（rApp 这边找的是 `roundtable\rapp-roundtable.exe` 和 `roundtable/rapp-roundtable`）、找 rapp 的顺序（先看 `RAPP_ROUNDTABLE_RAPP`）。

## 10. 发版（zsh-3）要加的步骤

在现在的第 3 步「打包」里，`package-macos.sh` 之前：

1. 取圆桌公开版：在 rapp-roundtable 的一个干净 checkout（不要用 `~/git/rapp-roundtable` 那个，它的 `art/` 里有私有图）里，切到 zsh-5 说能发的那个提交，跑公开版打包（§9 第 1 条）。
2. 打包命令加一个变量：`RAPP_ROUNDTABLE_APP=<…>/rapp-roundtable.app RAPP_LINUX_HEADLESS=… scripts/package-macos.sh <apk>`。脚本自己查公开版标记和私有图，不过就停。
3. 打包后核对 zip 里带上了：`unzip -l dist/rapp-<版本>-macos-arm64.zip | grep Helpers/rapp-roundtable.app/Contents/MacOS/rapp-roundtable`。
4. 发版说明里写一句带的圆桌是哪一版。
5. 第一次带圆桌的那一版，在真机上点一次「圆桌骑士」：开得了、再点带到前面、窗口里能说话。

Windows、Linux 的打包变量等 zsh-5 的 Windows、Linux 版出来再加（§5）。

## 11. 第一步做到哪

- [x] 方案（这份规格）
- [x] 电脑上「圆桌骑士 ›」：开、带到前面、找不到或打不开时写一句（Mac 用 LaunchServices；Windows、Linux 直接启动）；⌃⌘K
- [x] `package-macos.sh`：`RAPP_ROUNDTABLE_APP`、公开版检查、放进 Helpers、签名；`scripts/test-package.sh` 里的测试
- [ ] 圆桌公开版打包（zsh-5，§9 第 1 条）；有了以后在沙箱外打一次真的包，核对签名、公证、点开
- [ ] Windows、Linux 的打包（等圆桌的 Windows、Linux 版）
- [ ] 版本钉住文件（§7，等公开版产物定了）

## 12. 升级以后打开的一定是新的那份（rt-update，12-30）

峻哥 12-30：「rapp update 指令，除了更新安装包里的 rapp 外，rapp 圆桌也要一起更新」。

- 换包本来就换了圆桌：升级把整个 rapp.app 换掉，Helpers 里的圆桌跟着换。没跟上的是另外两处：
  1. 打开时先找 `~/Applications`、`/Applications` 里自己装的那份，它不跟着 rApp 升级。改成先开 Helpers 那份。底图已经从 `~/.rapp-roundtable/theme/` 读（§9 第 3 条，圆桌那边做了），只少了自己那份的图标。
  2. 窗口开着时：Helpers 里的圆桌算「rApp 的进程」，手动升级等它关、等不到就失败，自动升级一直等。改成不等它（`NEVER_BLOCK` 加 `rapp-roundtable`）：旧窗口接着跑，打的字不丢；rApp 重开后看到开着的不是带的那份，底下一行字「换成新的」，点了先问再关。
- `update_status` 多 `roundtable`（带的那份 `{path, version}`）和 `roundtable_others`（自己另装的）。`rapp update` 装完多一行「圆桌骑士：新版（原来 旧版）」；旧窗口还开着、另装的那份，各说一句。不删用户的文件。
- 认「开着的是哪一份」：用 `proc_pidpath`（程序现在的路径，升级把旧 rapp.app 挪到 previous/ 以后路径跟着变），版本从那个路径的 Info.plist 读。
