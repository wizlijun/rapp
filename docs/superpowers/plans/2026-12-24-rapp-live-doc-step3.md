# 实时文档第 3 步：开发计划

日期：2026-12-24 · 规格：\`docs/superpowers/specs/2026-12-24-rapp-live-doc-step3-design.md\`（下称规格）

分支：\`feat/live-doc-3\`（总分支，从本机 main \`aee9e55cb\` 起）。各组从它开自己的分支和 worktree：\`feat/live-doc-3-a\`、\`-b\`、\`-c\`，做完合回 \`feat/live-doc-3\`。

规矩（每组都照）：

- 编译、测试一律 \`nice -n 19\`；\`flutter test --concurrency 2\`；同一时间只跑一件重活。各 worktree 编进自己的 \`rust/target\`，不碰 main 的。
- 先写会失败的测试，看到红，再改到绿。做不到的（边写边定接口的）在报告里照实写。
- §14.2 列的旧测试，断言一行不改。规格 §14.2 说的那一类（两边改同一段不同句子、旧断言是冲突的），只许把测试数据改成同一句，每一处列进报告。
- 不推送，不向线上接口发请求，不清理磁盘，不碰 sotvault（只读跑分句样本除外，见 Task 2）。

## 依赖

\`\`\`text
A（Task 1–3，纯计算 + 线上格式）──┬──> B（Task 4–9，电脑和命令）──┐
                                  └──> C（Task 10–14，手机）──────┴──> D（Task 15–17，合起来、压力、门禁）
\`\`\`

A 先做；A 交出 Task 1–3 后 B、C 同时开工。C 对着假电脑写，照第 2 步 C 组的做法；B 的线上格式以 Task 3 的为准。

## A 组

### Task 1：分句和三方合并（\`rust/docs/src/merge.rs\`）

- 规格 §4.1–4.3。\`pub fn units(block: &str) -> Vec<Range<usize>>\`（§4.2，拼回去逐字一样）、\`pub fn merge(base, now, mine) -> Merged\`。
- 块的分法复用 \`anchor.rs\` 已有的（第 2 步「段」）；没有现成的公共函数就在 \`merge.rs\` 里加一个，和 \`gui/pages/src/pieces.ts\` 对一遍样本（\`rust/docs/tests/fixtures/\` 已有的照用）。
- 标记：\`marks::plain\` 去掉，\`marks::restore\` 放回（§4.1 第 6 条）。
- 测试：规格 §16 第 1 条全部；性质测试（§15.1 第 6 条）放进单测，1000 轮；2 MB 基准用 \`#[ignore]\`。
- 验收：\`cargo test -p rapp-docs\` 全过，旧的一条不改。

### Task 2：对比两版（\`rust/docs/src/diff.rs\`）和分句样本

- 规格 §9.1：\`pub fn compare(a: &str, b: &str) -> Compared { parts, sum }\`，序列化成规格里的 JSON（\`serde\`）。
- \`pub fn parts(prev: &str, now: &str, most: usize) -> (Vec<PartRow>, usize)\`：给 \`doc_log\` 的 \`parts\`（§8.2）。
- 只读跑一遍本机 sotvault 的 Markdown（跳过所有 \`.notemd/\`）：每篇每块分句后拼回逐字一样，打印篇数和失败数；作为 \`#[ignore]\` 测试，路径从环境变量来，不进门禁。
- 验收：单测过；样本跑过，失败 0（有失败先修分句）。

### Task 3：线上格式和日志字段

- \`rust/docs/src/log.rs\`：\`Row\` 加 \`term: Option<String>\`、\`from: Option<String>\`，\`#[serde(default, skip_serializing_if = "Option::is_none")]\`。\`a_line_is_as_in_the_spec\` 不改也要过。
- \`rust/net/src/msg.rs\`：加 \`Op::DocUp { term, path, up, at, text }\`、\`Op::DocHold { term, path, part, off }\`、\`Op::DocFind { home }\`、\`Op::DocTake { term, path, from }\`、\`Op::DocMoved { term, path, to }\`；\`Op::DocPut\` 的 \`edit\` 改成可选并加 \`whole: Option<DocWhole>\`、\`exact: bool\`（默认 false）——**旧的请求行反序列化结果不变**，有测试：第 2 步的 \`doc_put\` 行逐字解析成同样的东西、再写出来逐字一样。\`doc_watch\` 的 \`v\` 认 3。都进 \`is_doc\`、\`once\` 等现有的分类（照 \`DocPut\` 那几处）。
- \`rust/hub/src/link.rs\`：新请求加进「失败了不断线」的名单。
- 访客名单（\`rust/service/src/peer.rs\`）一个都不加。
- 验收：\`cargo test -p rapp-net -p rapp-docs\`；全 workspace \`cargo check --all-targets\` 能编（B、C 之前的代码只需补 \`..\` 或 \`None\`）。

**A 交出：** Task 1–3 的提交号，\`merge\`、\`compare\`、\`parts\`、\`units\` 的签名，和一份 10 个样例的输入输出（写在报告里，B、C 照着用）。

## B 组：电脑和命令

### Task 4：整篇交（\`doc_up\`、\`doc_put\` 加 \`whole\`）

- \`rust/service/src/docs/up.rs\`（新）：片的收存、10 分钟过期、20 MB 上限（规格 §5.2）。
- \`put.rs\`：\`whole\` 走规格 §5.3 第 1–6 步；冲突不写，回 \`clashes\`；\`no base\`、\`stale\`、\`same\`、\`merged\`。
- \`write.rs\` 里「有人插进来写」的重算，整篇交的用 \`merge\` 重算（规格 §5.3 最后一段）。
- 测试：规格 §16 第 2、3 条里电脑这一侧的；底稿是现在、5 版前、清掉了；\`mid\` 重送 5 次只写一次；写入关着一个字节不写。

### Task 5：改一段、改一节先按句子合

- \`put.rs\` 的 \`edit\` 路（规格 §6.2）：找不到 \`old\` 时 \`region_of\` + \`merge\`；合成就写；部分冲突时写合好的、每处一份副本（\`Copy\` 加 \`para: Option<Para>\`），回 \`conflicts\`。
- \`doc_pick\` 对句子级副本照四种选法（规格 §10）；「两句都留」的拼法。
- 测试：两边改同一段不同句子→写进去；同一句→副本；第 2 步的冲突测试照 §14.2 处理并列出。

### Task 6：占着、自动补回、署名

- \`rust/service/src/docs/hold.rs\`（新）：规格 §6.3。命令交来的要改到占着的块就等，最多 30 秒，不拿锁等。
- \`put.rs\` 的 \`overwritten\` 之后：规格 §7 的自动补回（5 秒安静、一次、\`redo-<mid>\`、\`by:"rApp"\`、\`how:"merge"\`；退回和写入关着不补）；\`Kept\` 加 \`auto\`。
- 署名：\`Who\` 加 \`term\`、\`from\`；IPC 来的填终端名（\`serve.rs\` 的 \`row_of\` 已有 \`name\`），别的电脑来的填对方设备名；写进日志。\`doc_log\` 加 \`parts\`（用 A 的 \`parts\`，按 \`rev\` 存算好的）。
- \`doc_watch\` \`v:3\` 的 \`more\`：\`held\`、\`merge:true\`（\`home\`、\`moved\` 在 Task 8）。
- 测试：规格 §16 第 4、5、6 条。

### Task 7：命令（\`rapp doc get\`、\`put\`、\`--on\`、\`diff --from\`）

- \`rust/cli/src/doc.rs\`：规格 §5.1、§9.2 最后一条；\`--on\` 的本机找文件 → \`doc_find\` → 用对方路径。
- \`rust/service/src/docs/serve.rs\`：IPC 来的 \`doc_*\` 带 \`on\` 时，经 \`crate::pipe::request\` 转给那台（照 \`term_cmd/far.rs\`），72 秒总时长；那台电脑按「登录过的设备」查，只认登记过的文档，\`from\` 从连接认。
- \`integrations/claude-code/rapp-files/SKILL.md\`、\`integrations/AGENTS-files.md\`：加「交整篇」一节。
- 测试：testkit 里起两台服务（照已有的两设备测试），\`--on\` 的 get/put/冲突/未登记/未登录；退出码。

### Task 8：换一台为主（电脑这一侧）

- \`rust/service/src/docs/home.rs\`（新）：\`home\` 的认法（规格 §11.2）、\`homes.json\`、\`doc_find\`。
- \`doc_take\`、\`doc_moved\`、\`moved.json\`；被换走以后拒写回 \`moved\`；\`more\` 加 \`home\`、\`moved\`。
- 测试：临时目录搭两个「Vault」（\`.notemd/vault-id\`）和一个带 \`.git/config\` 的仓库（工作树的 \`.git\` 是文件也测）；\`ssot/\` 里的不能 take。

### Task 9：B 组全链路

- \`rust/testkit/tests/docs_step3.rs\`（新）：命令整篇交、两台电脑、占着、自动补回、换一台为主的电脑一侧，对着真服务和真文件。
- 验收：\`cargo test -p rapp-docs -p rapp-net -p rapp-service -p rapp-cli -p rapp-testkit -p rapp-hub --no-fail-fast\`；clippy \`-D warnings\`；\`cargo check --target x86_64-pc-windows-gnu --tests\`（改到的 crate）。

## C 组：手机

### Task 10：hub

- \`rust/hub/src/docs_out.rs\`、\`docs.rs\`：\`doc_read what:"compare"\`（取两版、\`compare\`、署名 \`who\` 最多看 50 版）；\`doc_hold\`（转给电脑，10 秒续一次由 app 驱动或 hub 自己续，二选一，写清）；\`doc_where\`、\`doc_switch\`、\`docs-moved.json\`、\`doc_moved\` 事件、待发队列挪过去；连上原来那台时发 \`doc_moved\`；\`doc_watch\` 带 \`v:3\`。
- 测试：对着假设备，规格 §16 第 7、9 条的 hub 一侧；断网时换、换了以后待发的送到新的那台、一条不少不重。

### Task 11：页面（\`gui/pages/src/\`）

- \`reader.ts\` 加 \`compare(parts, who, words)\`：只读，规格 §9.2；收起连着 3 块以上没变的。
- 「改这一节」的取法：外壳问页面「离屏幕顶最近的标题那一节的源码」（照第 2 步选字的问法，不开新的往外通道）。
- 测试：vitest；\`node build.mjs\` 重新生成随包页面；旧快照不变。

### Task 12：改一节、改整篇、占着

- \`gui/lib/view/\`：⋯ 菜单两项（规格 §6.1）、16 KB 的判断（改之前和改之后合计 32 KB，见规格 §6.1）、编辑框复用 \`editParagraph\` 的样子、打开时占着、关时放手；状态行「{设备} 正在改」。
- 不动安卓选字菜单（coloros-menu 已合进 main \`13da95c0b\`，合并前先并 main）。

### Task 13：版本、对比、句子级二选一、署名

- \`doc_versions.dart\`：每行的署名和 \`parts\`（规格 §8.3）；「和现在比」「和这一版比」→ 对比页。
- \`doc_asks.dart\`：有 \`para\` 的冲突整块显示、那一句并排；「两句都留」。
- 自动补回的提示和「不用了」。

### Task 14：换一台为主（手机）

- 不在线那一行的「换一台为主」→ 找 → 列表（差几处、没送出去的）→ 对比 → 确认两次 → 换；换过的提示；原来那台的「这篇现在以…为主」「拿过来」「换回去」。
- 三种语言整句测试（规格 §13.1 每一行）；截图交给子 agent 出、子 agent 看（\`scripts/shrink-image.sh\`），只报路径。
- 验收：\`flutter analyze\`；\`flutter test --concurrency 2\` 全量；iOS 模拟器编译 + RunnerTests（\`-jobs 2 -parallel-testing-enabled NO\`）；\`scripts/build-android.sh debug\`。

## D 组：合起来

### Task 15：合并和全链路

- A、B、C 合进 \`feat/live-doc-3\`；并入本机 main（含 coloros-menu）。
- \`rust/testkit/tests/docs_step3_phone.rs\`：hub 加 app 替身对着真服务：改一节、按句子合、句子级二选一、对比、换一台为主（两台真服务，一台中途停掉）。

### Task 16：压力

- 规格 §15.1 六条。\`several_writers\` 10000 轮、\`same_sentence\` 1000 轮、杀 200 次。丢字 0，数字写进报告。
- Linux（Docker，Ubuntu 20.04，普通用户）再跑 \`several_writers\` 和 \`four_thousand_rounds\` 各一遍。

### Task 17：门禁、审查、交 Windows

- 全量：\`cargo test --workspace --no-fail-fast\`、clippy \`-D warnings\`、windows-gnu check + clippy、\`flutter analyze\` + \`flutter test\`、pages vitest + build 比对、iOS、安卓。
- 新旧对连：组件关、写入关时和 0.15.258 一样（照第 2 步的做法，旧版从 \`v0.15.258\` 编）。
- 请一位没参与的审查者看整条分支，严重、重要的先红后绿地修。
- 动了 \`rust/\`：不合 main。打 bundle 放 \`/Users/bruce/rapp/agent/250068177/crew/live-doc-3-win/\`，写头提交和 sha256、要跑的测试（\`docs::\` 全部、\`docs_step3*\`、改到的 crate、clippy、flutter analyze 和指定的 flutter test），\`rapp host send --on 250068177\` 交给 Host 送 Windows 门禁。
- 真机步骤写进 \`tasks/todo.md\`。
