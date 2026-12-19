# rApp 术语表（中文、English、日本語）

- 2026-12-19，多语言第 0 段（i18n-base）。英文优先（峻哥 2026-12-19 定）：English 是主版本，中文、日文是翻译。三种语言的界面、系统授权框、README 都照这张表；翻译分片（规格 `2026-12-19-rapp-i18n-design.md` §4）不各自另起说法。
- **Host 那一组词（Host、东家、小弟、巡检、待定……）的唯一来源是 `2026-12-10-rapp-host-glossary.md`**，这里只抄过来、不改；要改去那里改。
- 日文一栏全部 **待母语审**：先用我（AI）的译法，等一位母语的人过一遍。审过的词在「审」一栏打 ✓。
- 「官网」一栏：`website/app.js`、`website/trial.js` 里同一个意思的用词。⚠ 是和 app 用词冲突、要定一个的。
- 界面上用户看到的专名（主题名 Hologram / Terminal / Carbon / Paper / Bull、产品名 rApp、Claude Code、TestFlight）三种语言都不译。

## 1. 设备和连接

| # | 中文 | English | 日本語 | 审 | 官网 | 说明 |
|---|---|---|---|---|---|---|
| 1 | 设备 | device | デバイス | | 一致（thisDevice「当前设备 / This device / このデバイス」） | 装了 rApp 的一台电脑、手机或平板 |
| 2 | 本机 | this device | このデバイス | | 一致 | 全景里自己这一台；不写 local |
| 3 | 被控端 | remote computer | 接続先 | | 官网写 remote Mac | Host 词表「相邻的词」定的；代码里的 host 都指它 |
| 4 | 添加设备 | Add device | デバイスを追加 | | — | 界面上的按钮和页名 |
| 5 | 扫码添加 | Scan to add | スキャンして追加 | | — | 手机「还没有设备」卡片的主按钮 |
| 6 | 连接串 | connect string | 接続文字列 | | — | 复制粘贴加设备用的那一串；等同于密码 |
| 7 | 二维码 | QR code | QR コード | | — | |
| 8 | 设备密码 | device password | デバイスのパスワード | | — | 被控端的 rApp 密码，不是开机密码 |
| 9 | 中继 | relay | 中継サーバー | | ⚠ trial.js 中文写「公共中转」，app.js 写「中继」 | 离开同一 Wi-Fi 时转发流量的服务器 |
| 10 | 公共中继 | public relay | 公開中継 | | ⚠ 同上「公共中转」；英日一致 | 我们开的那一台，要申请 |
| 11 | 端到端加密 | end-to-end encrypted | エンドツーエンド暗号化 | | 一致 | |
| 12 | 中心服务 | center service | センターサービス | | — | Host 词表定的；各台共用的那一个 rApp 服务 |
| 13 | 本机服务 | local service | 本機サービス | | — | Host 词表定的 |
| 14 | 连上 / 断开 | connected / disconnected | 接続中 / 切断 | | — | |
| 15 | 离线 | offline | オフライン | | — | |
| 16 | 激活 | activate | 有効化 | | 一致（有効化リンク） | 公共中继的激活信 |

## 2. 全景和卡片

| # | 中文 | English | 日本語 | 审 | 官网 | 说明 |
|---|---|---|---|---|---|---|
| 17 | 全景 | Overview | 全体ビュー | | — | 首页那一屏 |
| 18 | 卡片 | card | カード | | — | 全景里一个终端、桌面、Host 各是一张 |
| 19 | 需要你 | Needs you | 要対応 | | — | 等你答复的那一栏和那一类提醒（`common.needsYou`；日文 Host 12-19 确认） |
| 20 | 在干活 | Working | 作業中 | | — | 卡片状态 |
| 21 | 在等回答 | Waiting for an answer | 回答待ち | | — | 卡片状态；巡检里「停在 在等回答」是协议字，不译 |
| 22 | 出错了 | Error | エラー | | — | 卡片状态；同上 |
| 23 | 做完了 | Done | 完了 | | — | 卡片状态；同上 |
| 24 | 收起 | Hide | 折りたたむ | | — | 收起一张卡片（Host 12-19 确认） |
| 25 | 项目 | project | プロジェクト | | — | |
| 26 | 项目经理 | project manager | プロジェクトマネージャー | | — | 项目归哪台的 Host 管 |
| 27 | 上手 | getting started | はじめに | | — | 上手卡片；「上手完成」= All set |

## 3. 终端、桌面和会话

| # | 中文 | English | 日本語 | 审 | 官网 | 说明 |
|---|---|---|---|---|---|---|
| 28 | 终端 | terminal | ターミナル | | 官网写 Terminal（专名，指 macOS 的「终端」app 时不译） | rApp 开的文字终端 |
| 29 | 文字终端 | text terminal | テキストターミナル | | — | 和「像素终端」相对 |
| 30 | 像素终端 | pixel terminal | ピクセルターミナル | | — | 看画面的那种 |
| 31 | 新建 | New | 新規 | | — | 新建终端的按钮 |
| 32 | 桌面 | desktop | デスクトップ | | — | |
| 33 | 会话 | session | セッション | | 官网 ja「セッション」一致 | Host 词表定的；不是「对话」 |
| 34 | 对话 | conversation | 会話 | | — | AI 工具里的一段；Host 词表定的 |
| 35 | 常驻 | keep open | 常駐 | | — | 「常驻」终端；`rapp term ls` 输出里的「常驻」是协议字，不译 |
| 36 | 接管 | take over | 引き継ぎ | | — | 交给 Host 的终端；`rapp term ls` 里的「接管」同上 |
| 37 | 写作面板 | writing panel | 入力パネル | | — | 打字发给远端的那一块 |
| 38 | 快捷区 | quick bar | クイックバー | | — | |
| 39 | 常用语▾ | Phrases▾ | 定型文▾ | | — | 菜单名带 ▾ |
| 40 | 命令▾ | Commands▾ | コマンド▾ | | — | |
| 41 | 按键区 | key bar | キーバー | | — | iOS |
| 42 | 按住说话 | hold to talk | 押して話す | | — | 语音按钮 |
| 43 | 语音识别 | speech recognition | 音声認識 | | — | 设置项 |
| 44 | 远程剪贴板 | remote clipboard | リモートのクリップボード | | — | |
| 45 | 阅读页 | reader | リーダー | | — | 内置浏览器的阅读视图 |
| 46 | 画布 | canvas | キャンバス | | — | |

## 4. 确认框和放行

| # | 中文 | English | 日本語 | 审 | 官网 | 说明 |
|---|---|---|---|---|---|---|
| 47 | 确认框 | permission prompt | 確認ダイアログ | | — | AI 工具问「能不能做」的那个框 |
| 48 | 允许这一次 | Allow once | 今回だけ許可 | | — | 按钮（`common.allowOnce`） |
| 49 | 拒绝 | Deny | 拒否 | | — | 按钮（`common.deny`） |
| 50 | 总是允许 | Always allow | 常に許可 | | — | 按钮（`common.alwaysAllow`） |
| 51 | 放行 | auto-approve | 自動許可 | | — | 「全局设置 › 放行」：哪几类 Host 能自己批 |
| 52 | 外部风险 | external risk | 外部リスク | | — | 卡片标记；送给 Host 的「（外部风险：…）」是协议字，不译 |

## 5. Host（抄自 `2026-12-10-rapp-host-glossary.md`，不在这里改）

| # | 中文 | English | 日本語 | 审 | 官网 | 说明 |
|---|---|---|---|---|---|---|
| 53 | Host | Host | ホスト | | — | |
| 54 | 东家 | owner | オーナー | | — | |
| 55 | 机主 | device owner | 持ち主 | | — | |
| 56 | 小弟 | crew | 子分 | | — | 2026-12-11 定，不用「船员」 |
| 57 | 巡检 | patrol | パトロール（巡回） | | — | 界面词；送给 Host 的「巡检：」是协议字，不译 |
| 58 | 待定 | ASK | 確認待ち | | — | |
| 59 | 现状 | STATUS | ステータス（現況） | | — | |
| 60 | 经验 | LESSONS | 教訓 | | — | |
| 61 | 灵魂矩阵 | soul matrix | ソウル・マトリクス | | — | |
| 62 | 档案 | profile | プロフィール | | — | |
| 63 | 定时任务 | scheduled task | 定期タスク | | — | `rapp host cron`；Host 词表没有，新加 |
| 64 | 能力目录 | directory | 能力ディレクトリ | | — | |
| 65 | 组件 | component | コンポーネント | | — | 设置里的「组件」（Host 组件等） |

## 6. 设置和其它

| # | 中文 | English | 日本語 | 审 | 官网 | 说明 |
|---|---|---|---|---|---|---|
| 66 | 设置 | Settings | 設定 | | — | 手机的「设置」页 |
| 67 | 全局设置 | App settings | アプリの設定 | | — | 电脑侧栏下面那一组；英日不直译「全局」，免得和「设置」撞成一个词（Host 12-19 确认） |
| 68 | 语言 | Language | 言語 | | 官网没有切换项（按浏览器语言） | 本段新加 |
| 69 | 跟随系统 | Same as system | システムに合わせる | | — | 语言菜单第一项 |
| 70 | 主题 | Theme | テーマ | | 一致 | 主题名不译 |
| 71 | 应用锁 | App lock | アプリロック | | — | |
| 72 | 版本升级 | Updates | アップデート | | — | |
| 73 | 立即升级 | Update now | 今すぐアップデート | | — | |
| 74 | 回到上一版 | Go back to the previous version | 前のバージョンに戻す | | — | |
| 75 | 数据目录 | data folder | データフォルダー | | — | |
| 76 | 登录窗口 | login window | ログイン画面 | | — | macOS 开机后、登录前那一屏 |
| 77 | 汇报位置 | Report location | 位置を報告 | | — | 系统授权框里也用 |
| 78 | 分享外链 | share link | 共有リンク | | — | |
| 79 | 金库 | vault | 金庫 | | — | `rapp auth` 存凭据的那一台 |
| 80 | 找原因 | Find the cause | 原因を調べる | | — | 资源诊断 |
| 81 | 开源许可 | Open source licenses | オープンソースライセンス | | — | |
| 82 | 安卓 | Android | Android | | 一致（官网中文写「安卓」） | |

## 7. 和官网的冲突（要定）

| 词 | app | 官网 | 建议 |
|---|---|---|---|
| 中继 / 中转 | 中继（界面、README、规格都用） | `trial.js` 中文：「没有服务器？先用公共**中转**。」；`app.js` relayTitle：「自己的**中继**」 | 官网 `trial.js` 改成「中继」。英日两边已经一致（relay / 中継）。2026-12-19 Host 定：照推荐，已让 GTM 改 |
| 远程电脑的叫法 | 被控端 / remote computer / 接続先 | 官网英文 scene 写「a remote Mac」，日文「別の Mac」 | 官网说的是具体一台 Mac，不冲突，不改 |
| Agent | 界面里多写「AI」「AI 工具」 | 官网写 Agent / エージェント | 界面照旧写 AI 工具（Claude Code、Codex…）；官网营销语保留 Agent。不冲突 |
