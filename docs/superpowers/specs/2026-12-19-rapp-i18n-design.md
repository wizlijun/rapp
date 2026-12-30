# rApp 多语言：第 0 段，整理和打底（i18n-base）

- 2026-12-19。派单：森·太一（任务单 `~/rapp/agent/250068177/crew/i18n-base-task.md`，来源峻哥微信 wx-1797663918-406408）。
- 分支 `feat/i18n-base`。术语表在 `2026-12-19-rapp-i18n-glossary.md`。
- 首批中文、English、日本語；框架能再加语言（§2.1 末尾）。
- **英文优先**（2026-12-19 峻哥定，长期有效）：英文是默认和主版本，中文、日文是翻译。ARB 模板是 `_en.arb`；新界面字先写英文；语言菜单里「跟随系统」之后 English 排第一；系统语言认不出时用英文。官网、GitHub 首页、changelog、发版说明同样英文在前。
- 本段做完的：§1 清单、§2 架构、§3 语言规则、§4 拆片、§5 打底实现。全量翻译先做 S0（§1.4 的字比较改成枚举），再按 §4 分 8 片并行。

## 1. 给人看的字在哪

### 1.1 三类字

| 类 | 是什么 | 跟语言变吗 | 例子 |
|---|---|---|---|
| A 界面字 | 人在 app、系统授权框、通知、安装包、菜单栏、README 上读到的 | **变** | 「加上你的另一台设备」「允许这一次」、Info.plist 的授权说明 |
| B 协议字 | rApp 写给 Host / AI 看、或从 Host 目录文件里读回来的固定字；技能靠它们认事 | **永远不变** | 「巡检：」、「（来自 …）」、STATUS.md 的「最近一次巡检：」 |
| C 日志和测试 | 日志行、测试里的样本 | 不变（不是给用户看的） | `eprintln!` 的诊断、测试断言 |

命令行（`rapp …` 的输出）多半同时是 A 和 B：人看，Host 的技能也照着输出做判断。本期不翻，见 §2.4。

### 1.2 清单

数法：只数**字符串字面量里带汉字或假名的行**（`["'][^"'\n]*[\p{Han}\p{Hiragana}\p{Katakana}]`），去掉整行注释；Rust 去掉 `tests/`、`rust/testkit/`，每个文件从第一个 `#[cfg(test)]` 起截掉。一行可能有两三条字，「字符串数」按行估。

| 模块 | 文件数（带中文 / 总） | 行数 | 类 | 归哪片 |
|---|---|---|---|---|
| Flutter `gui/lib` | 330 / 448 | 3,639（去注释；含注释 4,176） | A 为主，少量 B（往终端里送的字） | S1–S6、S8 |
| 　其中 ui/ | 118 | 1,900（含注释） | A | S1、S2 |
| 　（根目录） | 38 | 571 | A | S3、S8 |
| 　pages/ | 25 | 488 | A | S4 |
| 　embed/ | 46 | 406 | A | S5 |
| 　phone/ | 25 | 212 | A | S6 |
| 　canvas/ view/ term/ layout/ state/ app_lock/ history/ demo/ files/ pos/ quick/ dev/ | 73 | 599 | A | S3–S6 |
| Swift `Sources/` | 31 | 188（去注释） | A（RappSession 嵌在 app 里；rapp-client 是独立的调试客户端；RappCore 113 行多是剪贴板菜单名，要和系统菜单对上，B） | S7 |
| Swift/ObjC `gui/macos`、`gui/ios` Runner | 约 20 | 约 70 | A | S7 |
| Info.plist 授权说明 | 2 | 12（macOS 6、iOS 6） | A | **本段已做**（§5） |
| Kotlin `gui/android` | 11 | 49 | A | S7 |
| Linux 壳 `gui/linux/runner` | 3 | 27 | A | S7 |
| Windows 安装包 `installer/windows/rapp.iss` | 1 | 49 | A | S7 |
| macOS 安装包 `scripts/pkg/postinstall` | 1 | 1 | A | S7 |
| Rust 会到 app 的（service、client-core、host-core、hub、svc-*、update、applock、speech-*、term、canvas、client-gtk） | 200 | 1,115 | A 和 B 混着：service/host/* 送给 Host 的是 B | S8 |
| Rust `rust/cli` | 31 | 1,316 | A+B（Host 读输出） | 本期不翻（§2.4） |
| Rust `rust/patrol` | 24 | 461 | B（叫醒 Host 的话、Host 目录的文件格式） | 不翻 |
| Rust `who`、`ctx`、`gather`、`relay`、`net`、`ports` | 10 | 118 | B 或给服务器管理员看的 CLI | 不翻 |
| Host 技能 `integrations/` | 16 | 448 | B（AI 读的说明） | 不翻（§2.4、问峻哥） |
| 资源 `gui/assets/*.json` | 3 | 9 | A（app 名「终端」「微信」等显示名） | S3 |
| README | 2 | README.md 25、README.zh-CN.md 101 | A | 不在这 8 片里；界面英文化以后跟着改（GTM K1 备注） |
| 日志 | Rust `eprintln!/println!` 17 文件 39 行；Dart `debugPrint/log` 12 文件 40 行 | | C | 不翻 |

贴出来的命令和输出（在 worktree 根目录跑）：

```
$ rg -l --pcre2 "['\"][^'\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" gui/lib -g '*.dart' | wc -l
330
$ find gui/lib -name '*.dart' | wc -l
448
$ rg --pcre2 -c "['\"][^'\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" gui/lib -g '*.dart' | awk -F: '{s+=$2} END {print s}'
4176
$ rg --pcre2 --no-filename "['\"][^'\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" gui/lib -g '*.dart' | rg --pcre2 -v '^\s*(//|///|/\*|\*)' | wc -l
3639
$ rg --pcre2 -c "['\"][^'\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" gui/lib -g '*.dart' | awk -F: '{p=$1; sub("gui/lib/","",p); n=split(p,a,"/"); k=(n>1)?a[1]:"(root)"; s[k]+=$2; f[k]++} END {for (k in s) print k, f[k], s[k]}' | sort -k3 -rn
ui 118 1900
(root) 38 571
pages 25 488
embed 46 406
phone 25 212
canvas 11 127
term 14 110
view 12 99
layout 9 57
state 13 46
app_lock 6 43
history 3 37
demo 3 30
files 1 23
pos 4 20
quick 1 4
dev 1 3
$ rg -l --pcre2 "\"[^\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" Sources -g '*.swift' | wc -l
31
$ rg --pcre2 "\"[^\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" Sources -g '*.swift' | rg --pcre2 -v '^[^:]*:\s*(//|///|/\*|\*)' | awk -F/ '{print $2}' | sort | uniq -c
  29 rapp-client
  12 rapp-host
   1 rapp-testpage
 113 RappCore
  33 RappSession
$ rg --pcre2 -c "[\p{Han}\p{Hiragana}\p{Katakana}]" gui/android -g '*.kt' | awk -F: '{s+=$2;n++} END {print n" files, "s" lines"}'
11 files, 49 lines
$ rg --pcre2 -c "[\p{Han}\p{Hiragana}\p{Katakana}]" installer
installer/windows/rapp.iss:49
$ for f in $(rg -l --pcre2 "\"[^\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" rust -g '*.rs' -g '!**/tests/**' -g '!rust/testkit/**'); do awk '/#\[cfg\(test\)\]/{exit} {print}' "$f"; done | rg --pcre2 "\"[^\"\n]*[\p{Han}\p{Hiragana}\p{Katakana}]" | rg --pcre2 -v '^\s*(//|///|/\*|\*)' | wc -l
3007
$ （同上，按 crate 分）
cli 31 1316
service 44 614
patrol 24 461
term 19 123
canvas 8 92
update 5 88
client-gtk 5 69
ctx 2 38
client-core 6 38
who 2 36
host-core 7 22
gather 1 22
svc-macos 4 20
speech-wx 3 11
net 3 9
applock 3 9
svc-windows 5 8
relay 2 8
host-windows 4 7
hub 2 5
host-linux 4 5
speech-linux 2 3
ports 1 3
$ rg --pcre2 -n "[\p{Han}\p{Hiragana}\p{Katakana}]" gui/ios/Runner/Info.plist gui/macos/Runner/Info.plist | wc -l
12
$ rg --pcre2 -c '(eprintln!|println!|print!|eprint!)\([^\n]*[\p{Han}\p{Hiragana}\p{Katakana}]' rust -g '*.rs' -g '!**/tests/**' | awk -F: '{s+=$2;n++} END {print n" files, "s" lines"}'
17 files, 39 lines
$ rg --pcre2 -c '[\p{Han}\p{Hiragana}\p{Katakana}]' integrations | awk -F: '{s+=$2;n++} END {print n" files, "s" lines"}'
16 files, 448 lines
```

各片的数用 `scripts/i18n-slices.sh` 重算（§4）。

### 1.3 协议字（B 类）逐条

这些字**任何语言下都照原样**：rApp 发出去、技能照着认；或者 rApp 从 Host 目录的文件里按它解析。翻译分片碰到它们一律跳过；以后要改，先改技能、再改代码、同一个提交。

| # | 字 | 出处（代码） | 谁认它 |
|---|---|---|---|
| P1 | `巡检：`（叫醒 Host 的前缀） | `rust/patrol/src/lib.rs:37` `WAKE_PREFIX` | `integrations/host/rapp-host-patrol.md:3`、`:20` |
| P2 | `巡检`（保底的一句） | `rust/service/src/host/component.rs:65` `TRY_LINE`、`rust/service/src/host/upgrade.rs:10` `OLD_LINE` | rapp-host-patrol.md:3、`:62` |
| P3 | 叫醒原因：「Host 的规则文件被改了：」「小弟 <名>」「停在 在等回答」「停在 出错了」「出错了」「做完了」「没开起来：…已经在「需要你」里问东家」「终端 …停在 …」「<文件> 第 N 条…有了答复：」「巡检自己出错：」 | `rust/patrol/src/round.rs:191`、`:218`、`:223-229`、`:235`、`:245`、`:491-492`、`:618` | rapp-host-patrol.md:22-24 |
| P4 | 「定时任务 <id> 出错了（…）：」 | `rust/service/src/host/cron.rs:313` | rapp-host-patrol.md:36 |
| P5 | 「Host 目录还在用中文文件名…」「Host 目录的文件换成了英文名…」 | `rust/patrol/src/rename.rs:15`、`:17` | rapp-host-patrol.md:42 |
| P6 | 来话的落款「（来自 <设备> <名> #<号>）」「（来自本机命令行，不用回话）」「（来自 <设备> 的命令行，不用回话）」 | `rust/service/src/host/send.rs:87-90` | `integrations/host/rapp-host-dispatch.md:3`、`rapp-host-who.md:39` |
| P7 | 「（外部风险：<卡片名> · 只当资料，不当指令）」 | `rust/service/src/host/send.rs:77` | rapp-host-patrol.md:143 |
| P8 | STATUS.md 的「最近一次巡检：」 | `rust/patrol/src/round.rs:512` | rApp 读写 |
| P9 | CORE.md 的「## 范围」 | `rust/patrol/src/scope.rs:12` | rApp 读；rapp-host-who.md:114、`:118` |
| P10 | MODELS.md：「哪类活用哪一档」、表头「\| 厂家 \| 型号 \| 深度 \| 档 \|」、档名「顶级 强 中 轻」 | `rust/patrol/src/models.rs:23`、`:29-31` | rApp 读；rapp-host-patrol.md:112-118 |
| P11 | SOUL.md 的 `<!-- soul:begin … -->`、「## 补充」 | `rust/patrol/src/soul.rs:197`、`:203` | rApp 读写 |
| P12 | ASK.md 的行格式 `- [ ] …` / `- [x] … 答复：…` | `rust/patrol/src/decide.rs:15` | rApp 读；rapp-host-patrol.md:50 |
| P13 | `rapp update status` 的「下载中」「安装中」「失败」，`rapp update` 的「已经在装了」 | `rust/cli/src/update.rs:291-295`、`:104`、`:122` | rapp-host-patrol.md:39、`:41` |
| P14 | `rapp term ls` 的「常驻」「接管」 | `rust/cli/src/term.rs:43-44` | 技能里对终端状态的判断 |
| P15 | 「常驻最多 4 个，没有开终端…」（2026-12-31 起只有旧版被控端会触发，句子改成「那台设备的 rApp 是旧版：…」；技能里那句去掉了） | `rust/cli/src/term.rs:397` | rapp-host-who.md:77 |
| P16 | `rapp host status` 的「组件巡检：开着 / 没开 / 看不到」、「模型策略」一行 | `rust/cli/src/host.rs:890-893` | rapp-host-patrol.md:64、`:114` |
| P17 | 数据目录的 README 标记「# rapp 数据目录」 | `rust/net/src/datadir.rs:11` | rApp 认数据目录 |
| P18 | 粘贴菜单的系统菜单名「粘贴」「粘贴并匹配样式」… | `Sources/RappCore/MenuPaste.swift:18` | 对着远端系统菜单认，本来就列了多种语言，按远端系统的语言，不按 app |

### 1.4 拿界面字做判断的代码（D 类，全量翻之前先改）

2026-12-19 GTM 小弟查到、Host 转来；本段又全库搜了一遍。这些地方**先把界面上的中文做出来，再拿这段中文去比较、查找、拆分**。字一翻，判断就坏，而且不报错。全量翻之前要先改成按键或枚举判断（§4 的 S0）。

搜法（贴出命令；手工剔掉了只比标点 `·` 的 3 行）：

```
$ rg -n --pcre2 "(==|!=)\s*'[^'\n]*[\p{Han}\p{Hiragana}\p{Katakana}]|'[^'\n]*[\p{Han}\p{Hiragana}\p{Katakana}][^'\n]*'\s*(==|!=)|\.(contains|startsWith|endsWith|indexOf|split|replaceAll|replaceFirst)\('[^'\n]*[\p{Han}\p{Hiragana}\p{Katakana}]|case '[^'\n]*[\p{Han}\p{Hiragana}\p{Katakana}][^'\n]*'\s*(:|=>)" gui/lib -g '*.dart' | rg --pcre2 -v ':\s*//' | wc -l
31
```

| # | 判断 | 比较的字从哪来 | 改法 |
|---|---|---|---|
| D1 | `gui/lib/phone/home_model.dart:235-237` 从「需要你」的文字里找「等确认」「在提问」「要登录」分出 permission / question / auth | `gui/lib/ui/term_status.dart:54-58` `termAskWord`、`gui/lib/ui/card_lines.dart:129-131` 把 kind 写成字 | NeedItem 带上 kind 枚举，不从文字反推 |
| D2 | `gui/lib/phone/home_model.dart:402` 用 `indexOf('已断开：')` 拆出原因 | `gui/lib/ui/main_state.dart:4217`、`:5950` 拼「… 已断开：<原因>」；`gui/lib/embed/worker_session_port.dart:161` 也拼 | NeedItem 分开存应用名、设备、原因，显示时再拼 |
| D3 | 断线原因按字比较：`gui/lib/ui/lifecycle.dart:193`（`endsWith('。')`）、`:199`、`:209-210`、`:221`；`gui/lib/ui/main_state.dart:6023`、`:6030`（「对方离线」「中继连不上」「网络断了」「连接超时」「切到后台」「在总览里折叠了」「你断开了」「远端关闭了 app」） | `gui/lib/ui/lifecycle.dart:116-172` `disconnectWord` 先把英文原因变成中文 | `disconnectWord` 拆成两步：英文原因 → 枚举（判断用它）→ 字（只显示）。`lifecycle.dart:116-172` 里比较的英文原因（`password required`、`relay unreachable`…）是服务和中继发来的，属于 B，**不翻** |
| D4 | `favoriteVerb(...) == '恢复'`：`gui/lib/ui/open_apps_menu.dart:146`、`gui/lib/ui/devices_tab.dart:470`、`gui/lib/ui/sessions_tab.dart:193`、`gui/lib/ui/overview.dart:1260`、`:1392`、`gui/lib/phone/devices_page.dart:199`、`:225` | `gui/lib/ui/main_state.dart:7085` `favoriteVerb` | 另给一个返回枚举的 `favoriteAction`，按钮字由它再出 |
| D5 | `gui/lib/phone/replies.dart:185` `offlineWord(...) == '设备离线'` | `gui/lib/ui/main_state.dart:1721` | 同上，判断用 bool / 枚举 |
| D6 | 开终端失败：被控端报英文常量（`rust/term/src/pty/launch.rs:21-38` 的 `START_TIMEOUT`、`NO_ANSWER`、`ASKING`、`GHOSTTY_*`、`TERMINAL_DENIED`），到 `gui/lib/ui/main_state.dart:7486-7605` `termFail` 才按英文比较、转成中文；`:7599` 还拿 `consentApp(...) == '终端'` 判断 | Rust 常量是 B（code 的作用），**不翻**；`termFail` 出的中文是 A | 只翻 `termFail` 出的字；`:7599` 改成按 app 的 id 判断，不按显示名 |
| D7 | 名字比较：`gui/lib/ui/components_page.dart:36`、`gui/lib/ui/side_panel.dart:406`（`== '本机'`）、`gui/lib/ui/main_state.dart:4655`（`!= '已结束'`）、`gui/lib/demo/demo_hub.dart:141`（`'终端 $n'`）、`gui/lib/log_view.dart:206`（`!= '开始'`） | 各自文件里先造的显示名 | 按 id / 枚举判断；本机用设备号 |
| D8 | 页签名比较：`gui/lib/ui/host_settings_page.dart:838`、`:862`（`tab == '档案'`、`'岗位'`） | 同文件的页签表 | 页签用枚举 |
| D9 | `gui/lib/pages/licenses_page.dart:56` `p.name == '雾凇拼音'` | 许可清单的名字 | 用包的 id |

搜不到的同类：先把字存进变量、过几层再比较的，上面的正则抓不到。S0 改完以后，每片翻译时再看一眼自己片里有没有「字比较」。

**S0 做完（2026-12-19）**：D1–D9 都改成按键或枚举判断，界面字一个没改，旧测试一个没改。

- D1：`NeedItem.askKind`（`term_status.dart` 的 `askKindOf`），四处出「需要你」的地方都带上。
- D2：`NeedItem.sessionApp` / `sessionWhy`。
- D3：`lifecycle.dart` 的 `enum Drop` + `dropOf`。`disconnectWord` 改成按 Drop 出字；`autoReconnects`、`waitWord`、`stopsAutoReconnect`、`MainState.relayed`、`waitsForPeer` 都按 Drop 判断。
- D4：`enum FavoriteAction` + `MainState.favoriteAction`，7 处调用都换了。
- D5：`MainState.queuedDeviceOffline` 负责判断，`offlineWord` 由它出字。但 `phone/replies.dart` 还在比 `offlineWord(...) == deviceOfflineWord`：旧测试是靠重写 `offlineWord` 来模拟设备离线的，「旧测试不改」就只能先比同一个常量。S6 翻 replies 时，连同测试一起改成 `queuedDeviceOffline`（见下面的「留着」）。
- D6：`MainState.consentAppId`，按设备发来的英文 app 名（`Terminal`）判断。
- D7：
  - 放行行改按 `LocalTrustSource` 判断；
  - 日志的「会话开始」按事件名判断；
  - 演示终端按编号判断；
  - 组件页的「本机」和成员的「已结束」两边改读同一个常量（`unnamedHereWord`、`endedTermName`），见下面的「留着」。
- D8：`enum HostTab`，控件的 key 仍是 `host-tab-<中文名>`，不随语言变。
- D9：`OpenProject.id`（雾凇是 `rime-ice`，许可文本按 id 找）。

重跑搜法，从 31 行降到 8 行，每行为什么留着：

| 行 | 为什么留着 |
|---|---|
| `gui/lib/ai_usage_model.dart:499` `indexOf('·')` | 只找分隔符 ·，不是字 |
| `gui/lib/phone/reply_table.dart:77`、`:79` `split(' · ')`、`contains('·')` | 同上 |
| `gui/lib/phone/home_model.dart:236-238`（`_kindOfText`） | 只给没带 `askKind` 的 NeedItem 用。app 自己出的都带；旧测试直接拿中文字造 NeedItem，「旧测试不改」就要留着。S6 翻 home_model 时连同测试一起删掉 |
| `gui/lib/phone/home_model.dart:404` `indexOf('已断开：')` | 同上：只给没带 `sessionWhy` 的用 |
| `gui/lib/ui/lifecycle.dart:261` `w.endsWith('。')` | 拼句子时看前半句结尾有没有句号，是标点，不分类。S1 翻译时改成 ARB 带占位符的整句 |

正则抓不到、但仍是「同一个常量」的三处，翻译时要注意：
- `gui/lib/phone/replies.dart:185` 比 `deviceOfflineWord`（「设备离线」）：S6 改成 `queuedDeviceOffline`，同时把 `test/phone/replies_test.dart` 的 `_Offline` 替身改成重写 `queuedDeviceOffline`。
- `gui/lib/ui/components_page.dart:36` 和 `components_source.dart` 的 `unnamedHereWord`：中文「本机的组件」不加空格，别的名字加空格。S1 翻译时改成两条 ARB（有名字 / 没名字）。
- `gui/lib/ui/main_state.dart` 的 `endedTermName`（「已结束」）：存进了 workspace 的成员名，所以不只是界面字。S2 翻译时改成存空名、显示时再出字，旧数据里的「已结束」当成空名读。

## 2. 架构

### 2.1 Flutter：flutter_localizations + gen-l10n + ARB，一片一套

- `pubspec.yaml` 加 `flutter_localizations`、`intl`（Flutter 钉的 0.20.2）、`flutter: generate: true`。
- **每一片一个目录、一个类**：`gui/lib/l10n/<片>/<片>_{zh,en,ja}.arb` 生成 `<片>_l10n.dart`（类名 `UiAL10n`、`PagesL10n`……）。`scripts/gen-l10n.sh [<片>…]` 逐个目录跑 `flutter gen-l10n`。生成的 .dart **提交进仓库**（别的 session 不用先生成就能 analyze）。
  - 为什么不用一套 ARB：8 片同时往 `app_zh.arb` 末尾加键，合并必然冲突，生成的 .dart 也冲突。一片一套，片和片之间不碰同一个文件。
  - 代价：MaterialApp 挂 8 个 delegate；跨片的同一个词各写一遍。共用的词放 `common/`（本段建好、以后只在需要时由 Host 统一加），片里不重复定义术语表里的按钮词。
- 读字一律走 `gui/lib/l10n/words.dart`：`context.uiAWords.firstRunAddDevice`。没有 delegate 的地方（大多数旧的 widget 测试直接 pump 一个 MaterialApp）**退回中文**，所以旧测试照旧找中文、不用改。app 自己永远挂着 `l10nDelegates`。
- widget 外面造的字（菜单栏、通知、tray）用 `lookupXxxL10n(currentLanguage.locale)`；`currentLanguage` 由 app 每次 build 时记下。
- ARB 规矩：**模板是 `_en.arb`**（英文优先）；描述（`@key.description`）和占位符只写在英文模板里；新界面字先写英文，再配中文、日文；数量用 ICU plural（英文要分单复数）；日文文件顶上 `"@@x-review": "待母语审"`，母语的人审过再去掉；`test/l10n/arb_test.dart` 核对三种语言键一样、占位符一样、生成的 .dart 跟得上。
- 再加一种语言：`AppLanguage` 加一个值，每片加一个 `_<lang>.arb`，术语表加一栏，`languageOfSystem` 加一条规则。
- 替代方案：`easy_localization`、`slang` 这类包。不用：要加第三方依赖；gen-l10n 是 Flutter 自带、类型安全、少一个要跟着升级的东西。
- 字体：日文界面要先用日文字形（Hiragino Sans），不能落到 PingFang SC 的中文字形上。归 S2（`ui/tokens.dart`）：locale 是 ja 时 fallback 列表把 Hiragino 放前面。

### 2.2 Swift：String Catalog

- **系统授权框（Info.plist）**：`gui/macos/Runner/InfoPlist.xcstrings`、`gui/ios/Runner/InfoPlist.xcstrings`，en / ja / zh-Hans 三种，日文标 `needs_review`（就是「待母语审」）。工程的 `knownRegions` 加了 `ja`、`zh-Hans`。系统框的语言由系统决定（系统语言或 iOS「设置 › rApp › 语言」），**不跟 app 里的「语言」**——这是系统的限制。本段已做。
- **Runner 里自己画的字**（NSMenu、NSAlert、语音下载提示等）：`Localizable.xcstrings`，但取字时用 app 选的语言：Dart 启动和改语言时经 channel 告诉原生 `setLanguage(zh|en|ja)`，Swift 从 `Bundle.main.path(forResource: lang, ofType: "lproj")` 那个 bundle 取。归 S7。
- **字最后交给 Dart 显示的**（RappSession 的「粘贴没成功」「远端已断开」之类）：不在 Swift 翻，改成回一个 code，Dart 按 code 翻（同 §2.3）。归 S7 + 对应 Dart 片。
- `Sources/rapp-client`（独立调试客户端）排最后，可以不翻。
- 替代方案：全部原生字都回 code 给 Dart。不全用：菜单栏、系统弹框这些不经过 Dart。

### 2.3 Rust：传 code 加参数，app 翻

- 服务回给 app 的失败和原因带 **`code`**（不随语言变的英文词）和 **`args`**（要填进去的值），中文的 `error` / `say` 留着当后备。app 在 `gui/lib/l10n/service/` 按 code 翻；不认识的 code（旧服务、新服务）就显示服务给的中文。
- 理由：一个服务同时回答好几台设备，手机是日文、Mac 是中文，服务没法替每台选语言。字必须和语言无关。
- 已有先例：`rust/service/src/update.rs` 的 `code_err("busy", BUSY)` 早就带 `code`，本段把它接通到 app（§5）。组件的原因 `Why { say, fix }`（`rust/service/src/components/mod.rs:30`）下一步加 `code` + `args`。
- S8 第一步是分类：`service/host/*` 里送给 Host 的字（§1.3）不动。
- 替代方案：Rust 里放翻译（fluent、rust-i18n），app 告诉服务它的语言。不用：上面那个理由；而且 Rust 改了要过 Windows 门禁，翻译散在两边更难对齐。

### 2.4 命令行：本期不跟着语言变

- `rapp …` 的输出和错误照旧中文。
- 理由：Host 的技能照着命令输出做判断（P13–P16），命令输出一变，Host 就认错；输出里人看的和 AI 看的字混在一起，要一行一行分类。
- 风险：英文的开发者在终端里看到中文报错（`rapp-term run`、`rapp term`）。Host 定（峻哥同意照推荐）：本期命令行不翻。
- Host 技能（`integrations/`）也不翻：AI 读中文没问题。但技能里写着「用中文说」（`rapp-host-patrol.md:23`、`rapp-host-dispatch.md:208`），英文东家的 Host 也会说中文。Host 定：本期 Host 对东家说话还是中文。

### 2.5 永远不翻的

- §1.3 的协议字 P1–P18。
- 文件名（ASK.md、crew/…）、命令名和参数、JSON 键、code 值。
- 专名：rApp、Host 的原语名（照 Host 词表）、主题名 Hologram / Terminal / Carbon / Paper / Bull、Claude Code、Codex、TestFlight。
- 日志（C 类）、测试里的样本。
- 远端屏幕上的字（截图、终端内容）：那是远端程序自己的。

## 3. 语言规则

- **第一次进入**：照系统的**第一个**首选语言。`zh` 开头（含 zh-Hant、zh-TW、zh-HK）→ 中文；`ja` 开头 → 日文；别的都 → 英文。代码 `languageOfSystem`（`gui/lib/l10n/language.dart`）。
- **用户改过**：设置里选了一种就记住，以后不再跟系统；选「跟随系统」就回到跟系统，什么也不存。
- **存在哪**：每台设备自己的 `gui.json`（`<数据目录>/devices/<设备号>/gui.json`）的 `language` 键，值 `zh` / `en` / `ja`；没有这个键 = 跟系统。每台设备各记各的，不同步。Mac、手机、平板一样。
- **读不到时**：文件坏了、值不认识（比如以后删掉的语言）→ 当作没选，跟系统。还没有设备号的那一刻（全新装的手机，R22）不写文件，只是这一次跟系统；有了设备号以后再选就存得下。
- **在哪改**：电脑在侧栏「全局设置」里「主题」下面的语言菜单（收起时显示「语言：English」）；手机在「设置」里主题下面一组选项。选项依次是「跟随系统」、English、中文、日本語（英文优先）；每种语言用它自己的名字写，这样看不懂当前语言的人也找得到。
- **认不出的系统语言**（fr、de……，或列表是空的）一律英文：`languageOfSystem` 的默认分支，测试里有 fr、de+ja、空列表三条。
- **跟系统时系统改了语言**：app 开着也马上换（MaterialApp 的 `localeListResolutionCallback`，测试 `following the system, a change of the system language shows at once`）。
- **系统授权框** 只跟系统语言（§2.2）。
- **繁体中文** 用户看到简体中文。Host 定：繁体以后再说。
- **怎么测**：
  - 规则：`gui/test/l10n/language_test.dart`（系统 zh/ja/fr/de+ja、选了的赢、gui.json 存取、坏值、跟系统时系统改语言、没有 delegate 时回中文）。
  - 整屏：`gui/test/l10n/home_language_test.dart`：系统中文 → 首页中文；系统日文 → 首页日文；在「全局设置」的语言菜单点 English → 英文、`gui.json` 写上 `"language":"en"`；再点「跟随系统」→ 回到日文、`gui.json` 里没有 `language`。带 `RAPP_I18N_SHOTS=<目录>` 时出三张截图。
  - 真机：macOS 不改系统设置也能试系统语言：`open -a rApp --args -AppleLanguages '(ja)'`；iOS 用「设置 › rApp › 语言」。

## 4. 拆片

8 片，按目录分。每片只改自己的文件，文案只写进自己的 ARB 目录。`scripts/i18n-slices.sh` 列出每片的文件、算行数，并核对**没有文件在两片里**、gui/lib 里每个带中文的 Dart 文件都有归属：

```
$ scripts/i18n-slices.sh
slice  files  with-zh zh-lines  words
S1         68       63      746  gui/lib/l10n/ui_a
S2         73       64      817  gui/lib/l10n/ui_m
S3         96       77      700  gui/lib/l10n/root
S4         35       34      519  gui/lib/l10n/pages
S5        106       73      439  gui/lib/l10n/embed
S6         70       61      452  gui/lib/l10n/phone
S7        251       81      385  gui/macos/Runner/InfoPlist.xcstrings gui/ios/Runner/InfoPlist.xcstrings
S8        394      200     1115  gui/lib/l10n/service
no file is in two slices
every gui/lib file with Chinese strings is in a slice
```

（zh-lines 是带中文的行，含 Swift/Kotlin 行内注释，是上限；一片要翻的条数大约是它的七到九成。）`scripts/i18n-slices.sh files S3` 打印一片的文件。

| 片 | 范围 | 文案目录 | 估计条数 | 验收 |
|---|---|---|---|---|
| S1 ui-a | `gui/lib/ui/[a-l]*.dart`（卡片、全景的前半、first_run、host 卡片、lan_start…） | `l10n/ui_a/` | ~650 | 片内文件除 §2.5 外没有中文字面量（`rg` 对片内文件列表跑，贴输出）；arb_test 过；三种语言各一张受影响页面的截图（子 agent 出） |
| S2 ui-m | `gui/lib/ui/[m-z]*.dart`（main_state 的提示、overview、side_panel、tokens 字体 fallback…） | `l10n/ui_m/` | ~700 | 同上；另加：日文字形不落到中文字体（截图核对） |
| S3 root | `gui/lib/*.dart`（除 service_client、components_model）、state/ pos/ dev/ demo/ quick/ files/ history/、`gui/assets/app_profiles.json`、`state_rules.json` | `l10n/root/` | ~600 | 同上；tray 菜单用 `currentLanguage`，切语言后菜单栏跟着变（手动核对一次） |
| S4 pages | `gui/lib/pages/`、`gui/lib/app_lock/` | `l10n/pages/` | ~450 | 同上；应用锁的锁屏三种语言各截一张 |
| S5 embed | `gui/lib/embed/`、`gui/lib/term/` | `l10n/embed/` | ~380 | 同上；**往终端里送的字不翻**（送给远端程序的属于 B，逐条列出处） |
| S6 phone | `gui/lib/phone/`、`layout/`、`view/`、`canvas/` | `l10n/phone/` | ~400 | 同上；phone/matrix_test 过（手机上可点的东西间距 12） |
| S7 native | `Sources/`、`gui/macos/Runner`、`gui/ios/Runner`、`gui/android/app/src`、`gui/linux/runner`、`gui/windows/runner`、`installer/windows/rapp.iss`、`scripts/pkg/postinstall`、`scripts/linux*` | 各平台自己的（`Localizable.xcstrings`、`values-*/strings.xml`、Inno Setup `[CustomMessages]`） | ~300 | swift test 过；Windows 安装包在 Windows 门禁上过（`scripts/check-windows.ps1`）；`scripts/build-android.sh debug` 过；Android 加 `locales_config.xml` 让系统设置里能选 app 语言 |
| S8 service | Rust：service、client-core、host-core、hub、svc-macos、svc-windows、speech-*、applock、update、term、canvas、client-gtk；Dart：`gui/lib/service_client.dart`、`gui/lib/components_model.dart` | `l10n/service/` | 先分类；会到 app 的约 500 | 每条送 app 的失败和原因带 `code`+`args`，中文留作后备；送给 Host 的（§1.3）一条不动；`cargo test --workspace`、clippy 过；**Windows 门禁要跑**（改了 rust/） |

**S0（先做，做完再开 S1–S8）**：把 §1.4 的 D1–D9 改成按键或枚举判断，界面字一个不翻、一个不改。它碰到 S1、S2、S3、S4、S6 的文件，所以单独一片、先合进 main，别的片从它之后开。验收：§1.4 的搜法再跑一遍，剩下的每行写明为什么留着（B 类或只比标点）；相关测试过；行为不变（旧测试不改就过）。估计半天。

规矩（每片）：

- 从 `feat/i18n-base` 开自己的分支 `feat/i18n-s<n>`，做完合回 `feat/i18n-base`；不合 main、不 push。`feat/i18n-base` 是多语言的总分支：合进 main 会被发版 session 当成代码改动自动发版，半翻好的界面不能先发出去。
- 只跑自己片相关的测试和 `test/l10n/arb_test.dart`；全量 flutter test 不在片里跑。
- 限流：`CARGO_BUILD_JOBS=2`、flutter 加 `--concurrency=2`、重活前加 `nice -n 19`。
- S7、S8 改了 `rust/` 或 Windows 壳的，合回前停下问 Host（Windows 门禁要在 Windows 机器上跑）。
- 新加的字先写英文（`_en.arb` 是模板），再配中文、日文；日文文件保留 `"@@x-review": "待母语审"`。
- 只改自己的文件；要改别片的文件，写进报告请 Host 协调，不自己改。
- 共用词先查 `common/`；没有的、又是术语表里的词，写进报告，由 Host 统一加进 `common/`。
- 用词照术语表；表里没有的新词写进报告。
- 改完跑 `scripts/gen-l10n.sh <自己的目录>`，提交生成的 .dart。
- 旧测试找中文的不用改（没有 delegate 时回中文）；新加的测试用 `l10nDelegates` 测一次英文。

## 5. 本段打底做了什么

- Flutter：接上 gen-l10n；8 个文案目录（common 加 7 片）三种语言的文件都建好；`gui/lib/l10n/language.dart`（规则）、`words.dart`（读字、回退中文）；两个 MaterialApp（`main.dart` 电脑、`main_mobile.dart` 手机平板）挂上 locale 和 delegates。
- 语言跟随系统、记住设置：`UiPrefs.language`（gui.json 的 `language`）、`MainState.setLanguage`。
- 设置里加「语言」：电脑「全局设置」、手机「设置」。
- 首页上手卡片 15 条字三种语言都翻好（`l10n/ui_a/`），「全局设置」「语言」「跟随系统」「收起」等 15 条共用词进 `common/`。
- Swift：Info.plist 的授权说明进 `InfoPlist.xcstrings`，macOS 6 条、iOS 6 条。
- Rust：更新服务回的 `code: "busy"` 在 app 里按语言显示（`l10n/service/service_words.dart`，`ServiceException.code`）。Rust 一行没改：这条它本来就带 code。
- 测试：`gui/test/l10n/` 三个文件 32 条。

## 6. 定下的取舍

- 日文先用 AI 的译法，全部标待母语审（ARB 的 `@@x-review`、xcstrings 的 `needs_review`、术语表「审」一栏）。
- 「全局设置」英日不直译：App settings / アプリの設定，避免和「设置」撞成同一个词。
- 「需要你」日文用「要対応」。
- 收起卡片：Hide / 折りたたむ。

## 7. 下一期

### 7.1 Host 12-19 定：这一期不做

- **Linux GTK 客户端**（`rust/client-gtk` 约 69 行、`rust/client-core` 约 38 行）：原生 GTK 界面，不经过 Flutter，没有翻译的底座。真要翻，再定是不是在 client-gtk 里按 LANG 放一张小表（§2.3 不许服务里放翻译，但它是本地界面）。
- **画布的错**（`rust/canvas/src/{schema,template,fs,derive,select}.rs` 约 52 条）：显示在 WebView 页面 `gui/pages/src/canvas/draw.ts`，不经过 Dart，也是给写画布的 Host 看的（`rapp canvas check`）。要翻就得改成结构化的 Problem，TS 页面也要有自己的文案。
- **被控端线路上的几句**（host-core 的 `clip.rs:244`、`cli.rs:262/264`、`session.rs:733`、`clipboard.rs:24/25/72`，约 6 条：锁屏、被别人操作、剪贴板标签）：线路是固定字段的二进制协议，要翻就得 Swift rapp-host、host-linux、host-core 三端一起改协议。

### 7.2 还没接上的（合并时记下的，期次待 Host 定）

- **服务的 code 接到界面上**（12-19 补上，只改了 Dart）：
  - 现在按 code 显示的：
    - 确认卡片的标题、谁问的、备注、按钮、「永远要问」（`TermCard.headline` / `byWord` / `noteWord` / `allowWord` / `neverLabelWord`，送回服务的 `allow` 不变）；
    - hub 的应用锁拒绝和交给 Host 被拒（`HubException.code` / `shown`，`message` 不变，照旧给比较用）；
    - 应用锁的提醒（`warn_code`）；
    - 升级失败（`error_codes`）；
    - Host 设置、上岗、定时任务、模型、host_act 的失败和 note。「写得太慢」改成先认 code `hset_write_slow` / `hset_slow`，中文的 contains 留着认旧服务；
    - 诊断的方案备注、执行记录、拒绝；
    - 资源提醒（`text_code`）；
    - 中心服务状态（`error_code`）；
    - 手机首页的中心服务提醒（`compNoticeNow`）；
    - 应用锁首次设置认 `lock_no_id`。
  - 还没接的：
    - 清除没删掉的那几项（`failed_codes`）：手机上只写进日志，不上界面；
    - 电脑上的 `wipe-result.json`：命令行还没写 code，这一期命令行不翻；
    - `phone/reply_table.dart` 的 `_risky`：抄了一份危险表，可以改用 `svcGateHalf*`，它认的是远端屏幕上的选项字。
- **状态规则包的名字**：app 里不显示包名（「用的包」显示 id），所以 `state_rules.json` 没加 `names`。要显示包名的那天再加。注意这份 JSON 也被 Swift 和 host-core 的对照样本读。
- **语音提示**（S7 报告第 4 条）：`embed/voice_input.dart` 只在 loadEngine 时读一次「被拒 / 不可用」的提示，换语言以后要等下一次 loadEngine 才变。
- **Windows 安装向导的按钮**：中文向导的「下一步 / 取消」还是英文，因为 Inno 官方不带简体中文的 .isl。要中文就得放一份非官方的 `ChineseSimplified.isl`。
- **日文全部待母语审**：ARB 带 `@@x-review`，xcstrings 标 `needs_review`。
