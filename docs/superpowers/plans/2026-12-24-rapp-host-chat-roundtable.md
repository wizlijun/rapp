# 圆桌、聊天记录、手机聊天 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (\`- [ ]\`) syntax for tracking.

**Goal:** 东家想到哪位 Host 就直接和它说话：每位 Host 一页聊天记录，电脑和 Pad 上一张圆桌，手机上聊天列表加一个大群；底下全是 \`rapp chat\` / \`rapp metric\` 命令。

**Architecture:** 不造新数据。一位 Host 的聊天记录＝它 Host 终端的终端历史（\`in\` 和 \`stop\`）排成一轮一轮；状态＝OSC 7501 程序状态加“没看过的回答”；发话＝\`rapp host send\` 加三种意图。服务里新开 \`chat\` 模块做取数、排轮、算状态、存座位，命令行和界面都调同一组 IPC。圆桌是画布模板加盖在上面的原生层；手机全原生。

**Tech Stack:** Rust（rust/service、rust/cli、rust/term、rust/net），Flutter（gui/），画布（rust/canvas + 各平台 WebView 外壳），中心服务 prefs 文档。

**Spec:** \`docs/superpowers/specs/2026-12-22-rapp-host-chat-roundtable-design.md\`（下称“规格”），草图 \`docs/superpowers/specs/2026-12-22-rapp-host-chat-roundtable-mocks/\`（看图交给子 agent，先跑 \`scripts/shrink-image.sh\`；主会话不读图）。

## Global Constraints

- 状态五种，界面词照规格 §2：等你 / 有话说 / 在干活 / 空着 / 离线；JSON 里写 \`needs_you\` / \`news\` / \`working\` / \`idle\` / \`offline\`。
- 一位同时有几种，只报最急的：离线 > 等你 > 有话说 > 在干活 > 空着（规格 §5.3）。
- 等你＝程序状态 \`blocked\`（\`kind\` 是 \`permission\`、\`question\`、\`auth\`，没有 \`kind\` 也算）。\`error\` 算空着或有话说，不另起一种（规格 §5.3、§8）。
- 只有东家送的那一句的回答才算“没看过”；别的 Host、定时送话引起的轮不算（规格 §8，U15）。
- 底下一律走 \`rapp host send\`；它现有的拒绝一条不改（\`blocked\`、\`typed\`、\`busy\`…，规格 §9 第 3、4 条）。一句话绝不当成“好”送进确认框。
- 不自动重发；没送到的留在输入框（规格 §9 第 3 条）。
- 工具表只收上机试过的；第一期只有 Claude Code（\`ps.app\` = \`claude-code\`）。
- 指标缩写 2 个字符：\`LD\`、\`TK\`、\`HP\`、\`AT\`；值 0–100，越高越好；级别 \`ok\` / \`warn\` / \`danger\` 由来源给，界面不重算（规格 §10）。
- 产品里不写死“小布”“老布”“发散”“专注”（U7）。座位、上位、接话的人全由用户定。
- 强调色只给等你和离线（设计语言）；只有等你会闪，1 秒一次。
- 终端历史不同步；别的设备的聊天记录要那台在线（历史规格 D15）。离线时只给本机上次看到的几轮，标“上次看到的”。
- 界面字中、英、日三种一起出，英文是模板（\`gui/lib/l10n/<slice>/<slice>_en.arb\`）。
- 动 \`rust/\` 的片过 Windows 门禁再合并（CLAUDE.md）；编译测试 \`nice -n 19\`，\`flutter test --concurrency 2\`。
- 命令输出、报错照 \`rapp term\` / \`rapp host send\` 现有的写法：人看的是中文一句，\`--json\` 失败是 \`{"ok":false,"error":"<code>","message":"…"}\`，退出码沿用 \`cli/src/host.rs\` 的 \`send_exit\`。

## Review Focus

1. **Host 终端换过（重开、\`/new\`、换工具）以后的聊天记录**：应当接着排，中间一行“新对话”，不丢前面的、不重复。→ Task 2 的 \`a_new_terminal_is_a_new_conversation_row\`、Task 5 的 \`log_joins_ended_host_records\`。
2. **东家在 Host 终端里直接敲字**（时间线里只有 \`in src=keys\`，没有字）：应当算东家说的一轮，文字写“（在终端里敲的）”，回答照样算没看过。→ Task 2 的 \`keys_input_is_the_owner_without_words\`。
3. **别的设备是旧版本**（不认 \`tail\`、不认 \`queue\`）：不能把最早的几轮当最近的给出来，不能把“排到后面”悄悄当成“说”还报成“排到后面”。→ Task 1 的 \`old_peer_without_tail_is_marked\`、Task 7 的 \`old_device_queue_is_reported_as_say\`。
4. **送出去的一句和终端历史里那条输入对成一条**：同样的字发两遍、发的时候来源被加在句尾，都不能在聊天页出两条或对错。→ Task 9 的 \`read_matches_by_words_before_the_source_and_time\`。
5. **“停”撞上它刚好变成等你**：Esc 不能落进确认框（那等于“不要”）。→ Task 9 的 \`stop_on_a_question_is_refused\`（靠 rapp-term 对 \`blocked\` 的 \`asking\` 拒绝，再加命令自己先查 \`working\`）。

---

## 我定的（写计划时，东家可以改）

- **R1 座位、上位、接话的人、“看过”存在中心服务的 prefs 文档 \`chat\` 里**，不存在圆桌画布的源文件里（规格 §11 原写画布）。原因：现在所有画布都属于某个项目，没有不属于项目的画布；手机也要同一份先后；S1 在 S4 之前。圆桌模板（S4）按这份先后排座位，拖座位写回这份文档。没有中心服务时存在本机 \`<数据目录>/chat.json\`，“看过”各台各算，界面不假装同步（规格 §17）。
- **R2 一轮＝一条 \`in\` 加它后面最后一条 \`stop\`**（到下一条 \`in\` 为止）。中间的 \`blocked\` stop 是这一轮里问过的事，不另成一轮。
- **R3 谁说的看句尾来源**（\`rapp host send\` 规格 §3）：没有来源、\`src=keys\`、来源是“本机命令行”“X 的命令行”的，算东家；“（来自 <名字> #…）”“（来自 <设备> <名字> #…）”的，算那个终端（是别的设备的 Host 终端就标那位 Host，否则标终端名）。Host 和小弟都跑在 rApp 终端里，所以命令行来源只剩人和脚本。
- **R4 回答从 \`stop\` 那一屏里取**：Claude Code 取最后一个 \`⏺\` 开头的块，到输入框的边线为止；别的程序取输入框上方最后一段。取不出就给整屏的最后 12 行。\`--json\` 给 \`answer\` 和 \`key\`（会话编号），整屏用 \`rapp term show\` 看。“过程”这一版数不出，只写“过程 ›”。
- **R5 别的设备取最近几轮**：在已有的设备请求 \`Op::TermRecord\` 上加可选的 \`tail\`（从文件末尾往前多少字节起），不新造请求。旧版本不认，回的是从头的一页：标 \`old_device\`，不拿它当最近的。
- **R6 离线缓存**：每次取到一位 Host 的行，在本机 \`<数据目录>/chat-cache.json\` 存名字、最后 5 轮、取到的时间。离线时给这份，带 \`stale_at\`。
- **R7 新座位**：\`chat ls\` 看到有 Host 在岗、还没座位的设备，排到最远；有过座位的不动。上位默认是第一个座位（东家左手边最近的），接话的人默认是上位。
- **R8 “停”＝给 Host 终端送 \`Esc\`**，走 \`term_send\`（本机或 \`far\`），不带 \`--answer\`；先查状态是 \`working\`，不是就拒 \`not working\`。rapp-term 对 \`blocked\` 的终端本来就回 \`asking\`，挡住撞车。
- **R9 \`chat say\` 碰上等你**：照样拒 \`blocked\`（规格 §11），回复里带它问的那一句和状态号（\`ask: {msg, kind, seq}\`），界面拿去走回答那条路。
- **R10 \`rapp host send\` 因有人打字而排进 rApp 自己的队列**（SF-261217-03）时，送达结果写“送进去了 · 等终端里没人打字就送”，\`when\` = \`typing\`。这不是新的队列，是已有的。

## 文件结构

| 文件 | 管什么 | 片 |
|---|---|---|
| \`rust/term/src/serve/commands.rs\`（改） | \`record\` / \`show\` 认 \`tail\` | S1 |
| \`rust/net/src/msg.rs\`（改） | \`Op::TermRecord\` 加 \`#[serde(default, skip_serializing_if)] tail: Option<u64>\` | S1 |
| \`rust/service/src/term.rs\`、\`rust/hub/src/terms.rs\`（改） | 把 \`tail\` 传下去；hub 照旧传 \`None\` | S1 |
| \`rust/service/src/chat/mod.rs\`（新） | IPC 入口：\`chat_ls\`、\`chat_log\`、\`chat_seen\`、\`chat_seat\`、\`chat_say\`、\`chat_stop\` | S1、S2 |
| \`rust/service/src/chat/turns.rs\`（新） | 时间线 → 轮；来源解析；回答截取。纯函数 | S1 |
| \`rust/service/src/chat/status.rs\`（新） | 规格 §8 的状态和“没看过几句”。纯函数 | S1 |
| \`rust/service/src/chat/seats.rs\`（新） | \`chat\` 文档的读写和默认值。纯函数 + 存取 | S1 |
| \`rust/service/src/chat/fetch.rs\`（新） | 本机 / 别的设备：Host 那一行、档案、时间线尾巴；离线缓存 | S1 |
| \`rust/service/src/chat/deliver.rs\`（新） | 送达结果四种、和时间线对上 | S2 |
| \`rust/service/src/host/plan.rs\`（改） | \`TAKES_WHILE_WORKING\` 换成工具表 \`TOOLS: &[Tool]\` | S2 |
| \`rust/service/src/host/send.rs\`、\`term_cmd/far.rs\`（改） | \`host_send\` 收 \`queue\`，回 \`how\` | S2 |
| \`rust/cli/src/chat.rs\`（新）、\`args.rs\`、\`main.rs\`（改） | \`rapp chat …\` | S1、S2 |
| \`rust/service/src/metric/*\`、\`rust/cli/src/metric.rs\`（新） | \`rapp metric\` | S5 |
| \`gui/lib/chat/\`（新） | 聊天的模型、聊天记录页、回复栏，手机和圆桌共用 | S3、S4 |
| \`gui/lib/phone/chat_list_page.dart\`（新） | 手机聊天列表 | S3 |
| \`rust/canvas/templates/roundtable.yaml\`、\`gui/lib/roundtable/\`（新） | 圆桌模板、原生层 | S4 |
| \`docs/superpowers/measurements/2026-12-24-rapp-chat-tool-keys.md\`（新） | 上机试工具按键的记录 | S2、S7 |

---

## S1 数据和命令：\`rapp chat ls / log / seen / seat\`

### Task 1: 时间线的尾巴（\`tail\`）

**Files:**
- Modify: \`rust/term/src/serve/commands.rs\`（\`record\`、\`record_for_peer\`、\`read_record\`）
- Modify: \`rust/net/src/msg.rs\`（\`Op::TermRecord\`）、\`rust/service/src/term.rs:251\`、\`rust/hub/src/terms.rs\`、\`rust/hub/src/link.rs\` 测试里的构造
- Test: 同文件的 \`#[cfg(test)]\`

**Interfaces:**
- Produces: rapp-term 请求 \`{"op":"record","term":<key|id>,"tail":<字节>}\`：从文件末尾往前 \`tail\` 字节处、下一个整行开始，读到末尾（仍受 \`RECORD_PAGE\` 限，超了从前面截）；回复多一个 \`"tail":true\` 和 \`"from":<实际起点>\`。\`Op::TermRecord { term, from, tail: Option<u64> }\`。

- [ ] **Step 1: 写失败的测试** \`record_tail_starts_at_a_whole_line\`：写一个 10 行的时间线，\`tail\` 取最后约 3 行的字节数减 5，断言回的 \`lines\` 是最后 2 行（第一条不完整的被跳过）、\`tail == true\`、\`next\` 是 null。再加 \`record_tail_longer_than_the_file_is_all\`。
- [ ] **Step 2: 加 \`old_peer_without_tail_is_marked\`**（在 \`rust/service/src/chat/fetch.rs\` 的测试里，Task 5 时写；这里先在 msg.rs 加 \`term_record_without_tail_parses\`：旧 JSON \`{"op":"term_record","term":"t","from":5}\` 解析出 \`tail: None\`，新的序列化不带空的 \`tail\`）。
- [ ] **Step 3: 跑** \`cd rust && nice -n 19 cargo test -p rapp-term record_tail -p rapp-net term_record\`，确认失败。
- [ ] **Step 4: 实现**：\`read_record\` 多一个 \`start: Start\`（\`From(u64)\` / \`Tail(u64)\`）；\`Tail\` 时 \`seek\` 到 \`len.saturating_sub(n)\`，丢到第一个 \`\n\` 之后。peer 那条路的打码（\`peer_line\`）不变。
- [ ] **Step 5: 跑同上加** \`nice -n 19 cargo test -p rapp-hub terms\`，全过。
- [ ] **Step 6: 提交** \`feat(term): 时间线可以只取末尾一段（chat 用）\`

### Task 2: 时间线排成轮（\`turns.rs\`）

**Files:**
- Create: \`rust/service/src/chat/turns.rs\`、\`rust/service/src/chat/mod.rs\`（先只 \`pub mod turns;\`），\`rust/service/src/lib.rs\` 加 \`pub mod chat;\`

**Interfaces:**
- Produces:
  - \`pub enum Who { Me, Term { device: Option<(String, String)>, name: String, num: String }, Keys }\`（\`Keys\` 是东家在终端里敲的；显示时也算东家）
  - \`pub fn split_source(line: &str) -> (&str, Option<Who>)\`：去掉句尾“（来自 …）”和它前面的“（外部风险：…）”，返回原话和来源；没有来源回 \`(line, None)\`。
  - \`pub struct Turn { pub at: u64, pub who: Who, pub text: Option<String>, pub answer: Option<Answer>, pub asked: Vec<Ask>, pub key: String }\`
  - \`pub struct Answer { pub at: u64, pub state: String, pub text: String, pub cut: bool, pub seq: u64 }\`
  - \`pub struct Ask { pub at: u64, pub kind: Option<String>, pub seq: u64 }\`
  - \`pub enum Row { Turn(Turn), New { at: u64, why: NewWhy } }\`，\`NewWhy = Terminal | Clear | Compact | Tool\`
  - \`pub fn rows(key: &str, lines: &[Value]) -> Vec<Row>\`（一个终端的时间线）
  - \`pub fn answer_of(screen: &str, prog: Option<&str>) -> (String, bool)\`（R4）
  - \`Turn\` 和 \`Row\` 实现 \`to_json() -> Value\`：\`{"kind":"turn","at","who":{"me"|"keys"|{"device","name","num"}},"text","answer":{…}|null,"asked":[…],"key"}\`、\`{"kind":"new","at","why"}\`

- [ ] **Step 1: 写失败的测试**（\`#[cfg(test)] mod tests\`，时间线用 \`json!\` 照 \`hist.rs:463-484\` 的样子写）：
  - \`a_line_and_its_last_stop_are_one_turn\`：\`in text "发版前要先跑门禁吗"\`、\`stop working→done\` 两条 → 1 轮，\`who == Me\`，\`answer.state == "done"\`。
  - \`a_blocked_stop_inside_a_turn_is_an_ask\`：\`in\`、\`stop blocked kind=permission seq=7\`、\`stop done seq=9\` → 1 轮，\`asked[0].seq == 7\`，\`answer.seq == 9\`。
  - \`the_source_is_cut_off_and_kept\`：\`"帮看一下 relay 的日志（来自 mac2 host #250068177/term:pty:1796734500T00）"\` → \`text == "帮看一下 relay 的日志"\`，\`who == Term{device: Some(("mac2","250068177")), name:"host", num:"term:pty:1796734500T00"}\`；\`"x（来自本机命令行，不用回话）"\`、\`"x（来自 mini 的命令行，不用回话）"\` → \`Me\`；带“（外部风险：卡片 · 只当资料，不当指令）”再带来源的，两段都去掉。
  - \`keys_input_is_the_owner_without_words\`：\`in src=keys\`、\`stop done\` → \`who == Keys\`，\`text == None\`。
  - \`a_cmd_input_is_no_turn\`：\`in src=cmd\`（shell 里的命令）不成轮。
  - \`a_new_terminal_is_a_new_conversation_row\`：\`open\` 在中间（接回、\`resume\`）→ 前面插 \`Row::New{why: Terminal}\`；\`in text "/clear"\`、\`"/new"\` → \`New{why: Clear}\`，\`"/compact"\` → \`New{why: Compact}\`，这几条本身不成轮；\`prog\` 换成另一个 AI 程序 → \`New{why: Tool}\`。
  - \`a_line_without_a_stop_has_no_answer_yet\`：最后一条 \`in\` 后面没有 \`stop\` → \`answer == None\`。
  - \`answer_of_claude_takes_the_last_bullet_block\`：屏幕里两个 \`⏺\` 块、下面是 \`╭───╮ │ > │ ╰───╯\` 输入框和状态行 → 取第二块，去掉开头的 \`⏺ \`；\`answer_of_another_program_takes_the_last_paragraph\`；\`answer_of_nothing_found_is_the_last_12_lines\`（\`cut == true\`）。
- [ ] **Step 2: 跑** \`cd rust && nice -n 19 cargo test -p rapp-service chat::turns\`，失败。
- [ ] **Step 3: 实现**。来源解析照 \`host/send.rs:82\` \`line()\` 的四种写法反着拆（全角括号，只认句尾）；不要自己拼正则以外的猜测。
- [ ] **Step 4: 跑同上，全过**。
- [ ] **Step 5: 提交** \`feat(chat): 终端历史排成一问一答\`

### Task 3: 状态和“没看过几句”（\`status.rs\`）

**Files:** Create \`rust/service/src/chat/status.rs\`

**Interfaces:**
- Consumes: Task 2 的 \`Row\`、\`Turn\`、\`Who\`
- Produces:
  - \`pub enum Status { NeedsYou, News, Working, Idle, Offline }\`，\`as_str()\` 是 Global Constraints 里的五个词
  - \`pub struct Ps { pub state: String, pub kind: Option<String>, pub msg: Option<String>, pub seq: u64, pub app: Option<String> }\`（取自 \`term_ls\` 行的 \`ps\`）
  - \`pub fn unseen(rows: &[Row], seen_at: Option<u64>) -> usize\`：\`who\` 是 \`Me\` 或 \`Keys\`、有 \`answer\`、\`answer.at > seen_at\` 的轮数
  - \`pub fn status(online: bool, ps: Option<&Ps>, unseen: usize) -> Status\`

- [ ] **Step 1: 写失败的测试**：
  - \`offline_beats_everything\`；\`blocked_is_needs_you_even_with_news\`；\`news_beats_working\`（\`working\` + \`unseen 1\` → \`News\`）；\`error_without_news_is_idle\`；\`no_ps_is_idle\`（不报 7501 的工具）。
  - \`answers_to_other_hosts_are_not_news\`：一轮 \`who == Term{…}\`、有回答 → \`unseen == 0\`。
  - \`seen_after_the_answer_clears_it\`：\`seen_at == answer.at\` → 0；\`seen_at == answer.at - 1\` → 1。
- [ ] **Step 2: 跑** \`nice -n 19 cargo test -p rapp-service chat::status\`，失败。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑，全过。**
- [ ] **Step 5: 提交** \`feat(chat): 圆桌上的五种状态\`

### Task 4: 座位、上位、接话的人、看过（\`seats.rs\`）

**Files:** Create \`rust/service/src/chat/seats.rs\`

**Interfaces:**
- Produces:
  - 文档形状（prefs 文档 \`chat\`，或本机 \`chat.json\`）：\`{"v":1,"seats":["<设备号>",…],"honor":"<设备号>"|null,"lead":"<设备号>"|null,"gone":["<设备号>"],"seen":{"<设备号>":<unix 秒>}}\`。\`seats\` 由近到远；\`gone\` 是手动撤掉的座位，不再自动加回。
  - \`pub struct Seats { pub seats: Vec<String>, pub honor: Option<String>, pub lead: Option<String>, pub gone: Vec<String>, pub seen: BTreeMap<String, u64> }\`，\`from_json(&Value) -> Seats\`（坏的字段当没有）、\`to_json(&self) -> Value\`
  - \`pub fn with_hosts(self, on_duty: &[String]) -> (Seats, bool)\`：在岗而没座位、不在 \`gone\` 里的，按给的先后排到最远；回是否改了（R7）
  - \`pub fn honor(&self) -> Option<&str>\`（没设就第一个座位）、\`pub fn lead(&self) -> Option<&str>\`（没设就 \`honor()\`）
  - \`pub fn set(self, order: &[String]) -> Result<Seats, &'static str>\`（只许重排已有的和新加的；重复的回 \`"duplicate"\`）、\`remove(self, dev)\`（进 \`gone\`）、\`set_honor\`、\`set_lead\`、\`see(self, dev, at)\`（只往后挪）
  - \`pub async fn load(state: &Arc<State>) -> (Seats, Where)\`、\`pub async fn edit(state, change: impl Fn(Seats) -> Result<Seats, &'static str>) -> Result<Seats, String>\`：有中心服务走 \`crate::center_doc\` 的 \`get_doc\` / \`edit_doc\`（文档名 \`chat\`），没有就本机文件；\`Where = Center | Local\`

- [ ] **Step 1: 写失败的测试**（纯函数部分）：\`new_hosts_sit_furthest_and_others_stay\`、\`a_removed_seat_is_not_added_back\`、\`honor_defaults_to_the_nearest_seat\`、\`lead_defaults_to_honor\`、\`seen_never_goes_back\`、\`set_refuses_duplicates\`、\`bad_fields_read_as_none\`。
- [ ] **Step 2: 跑** \`nice -n 19 cargo test -p rapp-service chat::seats\`，失败。
- [ ] **Step 3: 实现**。存取那两个 async 函数在 Task 5 的集成测试里测（本机文件那条）。
- [ ] **Step 4: 跑，全过。**
- [ ] **Step 5: 提交** \`feat(chat): 座位、上位、接话的人存一处\`

### Task 5: 取数和 IPC（\`fetch.rs\`、\`mod.rs\`）

**Files:**
- Create: \`rust/service/src/chat/fetch.rs\`；Modify: \`rust/service/src/chat/mod.rs\`、\`rust/service/src/ipc.rs\`（在 \`"load_all"\` 附近加四个 \`"chat_*"\` 分支）
- Test: \`rust/service/src/chat/fetch.rs\` 的单元测试 + \`rust/testkit/tests/chat.rs\`（照 \`testkit/tests/load.rs\` 起服务的写法）

**Interfaces:**
- Consumes: Task 1–4；\`crate::pipe::known_hosts\`、\`crate::pipe::request\`、\`crate::term_cmd\`（\`term_ls\` 带 \`device\`）、\`crate::host::serve::reply\` / \`host_profile_at\`（名字、称呼、头像号）、\`host::maze::run::roles_from\`（职责）、\`crate::term::local\`（本机 rapp-term）
- Produces（IPC，命令行和界面共用）：
  - \`{"cmd":"chat_ls"}\` → \`{"ok":true,"hosts":[H…],"honor","lead","where":"center"|"local"}\`，\`H\` = \`{"device","device_name","local":bool,"seat":<0 起>,"name","call","roles":[…],"status","since":<状态起始秒>,"ask":{"msg","kind","seq"}|null,"last":{"at","who","text"}|null,"unseen":N,"from_host":{"device","name","at"}|null,"app","term","stale_at":<秒>|null,"error":<code>|null}\`。按座位排；\`from_host\` 是最近一句别的 Host 送来的（S4 画淡线用）。
  - \`{"cmd":"chat_log","device":<名字或号>,"limit":N(默认 20,最多 200)}\` → \`{"ok":true,"device","name","rows":[Row…],"more":bool,"stale_at"|null,"old_device":bool,"no_history":bool}\`
  - \`{"cmd":"chat_seen","device"}\` → \`{"ok":true,"at"}\`
  - \`{"cmd":"chat_seat","op":"ls"|"set"|"rm"|"honor"|"lead","order":[…],"device"}\` → \`{"ok":true,"seats","honor","lead","where"}\`
  - 错误码：\`unknown device\`、\`offline\`、\`no host\`、\`old device\`、\`duplicate\`、\`unknown seat\`

- [ ] **Step 1: 写失败的测试**：
  - \`fetch.rs\`：\`host_row_is_the_host_agent_row\`（\`term_ls\` 的行里挑 \`host_agent == true\`）；\`old_peer_without_tail_is_marked\`（回复没有 \`"tail":true\` → \`old_device\`，\`rows\` 为空）；\`log_joins_ended_host_records\`（本机 \`hist\` 里同名的结束记录按 \`started\` 接在前面，每段之间 \`Row::New{Terminal}\`，最多取到 \`limit\` 轮）；\`offline_gives_the_cache_with_its_time\`。
  - \`testkit/tests/chat.rs\`：\`chat_ls_on_a_device_without_host_has_no_rows\`；\`chat_seat_set_then_ls_keeps_the_order\`（没中心服务，\`where == "local"\`）；\`chat_seen_then_ls_has_no_news\`（假 rapp-term 时间线里一轮东家的问答）。
- [ ] **Step 2: 跑** \`nice -n 19 cargo test -p rapp-service chat:: && nice -n 19 cargo test -p rapp-testkit --test chat\`，失败。
- [ ] **Step 3: 实现**。每台设备的取数并发、各自限时（照 \`ipc.rs\` \`load_all\` 的写法），一台慢不拖别的；别的设备用 \`Op::TermRecord{tail: Some(64 KB)}\`，本机用 rapp-term \`record\` 同样带 \`tail\`；Windows 上 rapp-term 不记历史，回 \`no_history\`。离线缓存写 \`<数据目录>/chat-cache.json\`（R6），权限 0600。
- [ ] **Step 4: 跑同上，全过。**
- [ ] **Step 5: 提交** \`feat(chat): chat_ls / chat_log / chat_seen / chat_seat\`

### Task 6: 命令行 \`rapp chat ls / log / seen / seat\`

**Files:** Create \`rust/cli/src/chat.rs\`；Modify \`rust/cli/src/args.rs\`（\`Cmd::Chat { what: crate::chat::What, json: bool }\`、帮助文字）、\`rust/cli/src/main.rs\`

**Interfaces:**
- Produces: \`pub enum What { Ls, Log { device: Option<String>, all: bool, limit: Option<u32> }, Seen { device: String }, Seat(SeatWhat), Say {…}, Stop {…} }\`（\`Say\`、\`Stop\` 在 Task 9 加）；\`pub fn parse(rest: &[String]) -> Result<(What, bool), String>\`；\`pub async fn run(what: What, json: bool) -> !\`
- 文字输出（一行一位，制表符分开）：\`<座位> <名字> <设备> <状态词> <没看过几句> <最近一句>\`；上位那一行末尾 \`上位\`，接话的人 \`接话\`。\`log\` 一轮两行：\`<时间> <谁>：<原话>\`、\`<时间> <名字>：<回答头 3 行>\`；\`New\` 行写 \`—— 新对话 ——\`。\`--all\`（大群）在 S6 实现，这里先回 \`还没做：rapp chat log --all\`，退出码 2。
- 帮助文字加在 \`rapp host\` 段后面：

\`\`\`
rapp chat ls [--json]                          所有在岗的 Host：座位、状态、最近一句、没看过几句
rapp chat log <设备> [--limit N] [--json]       一位 Host 的聊天记录，一问一答
rapp chat seen <设备>                          标成看过
rapp chat seat ls|set <设备>…|rm <设备>|honor <设备>|lead <设备>   看座位、由近到远摆座位、撤座位、定上位、定接话的人
\`\`\`

- [ ] **Step 1: 写失败的测试** \`chat_parses\`（照 \`host.rs:1013\` \`send_parses\` 的写法）：\`ls\`、\`ls --json\`、\`log mini\`、\`log mini --limit 50\`、\`log --limit 0 mini\` 报 \`--limit 要在 1 到 200\`、\`seen\` 不写设备报 \`要写设备\`、\`seat set a b c\`、\`seat honor\` 不写设备报错、不认识的词报 \`不认识的命令：chat x\`。再加 \`ls_line_has_the_status_word\`（\`needs_you\` → \`等你\`，\`news\` → \`有话说\`）。
- [ ] **Step 2: 跑** \`nice -n 19 cargo test -p rapp-cli chat\`，失败。
- [ ] **Step 3: 实现**。退出码：\`unknown device\`/\`offline\`/\`old device\` 照 \`crate::term::exit\`；用法错 2。
- [ ] **Step 4: 跑，全过；再跑** \`nice -n 19 cargo clippy -p rapp-cli -p rapp-service -- -D warnings\`。
- [ ] **Step 5: 本机试**：起本机服务（worktree 自己的 \`rust/target\`），\`rapp chat ls\`、\`rapp chat log <本机>\`、\`rapp chat seat ls\` 各跑一次，把输出贴进报告。
- [ ] **Step 6: 提交** \`feat(cli): rapp chat ls / log / seen / seat\`

---

## S2 发话：\`rapp chat say / stop\`

### Task 7: 工具表和 \`queue\`

**Files:** Modify \`rust/service/src/host/plan.rs\`（\`TAKES_WHILE_WORKING\`、\`SendHow\`、\`can_send\`）、\`rust/service/src/host/send.rs\`、\`rust/service/src/host/component.rs\`（送 Say 的那一处）、\`rust/service/src/term_cmd/far.rs\`（\`host_send\` 传 \`queue\`、读 \`how\`）

**Interfaces:**
- Produces:
  - \`pub struct Tool { pub app: &'static str, pub say: Keys, pub queue: Option<Keys>, pub stop: Option<Keys> }\`，\`pub enum Keys { Enter, Seq(&'static [&'static str]) }\`；\`pub const TOOLS: &[Tool]\`，第一期只有 \`claude-code\`，三栏的值以 Task 8 上机结果为准（没过的栏写 \`None\`）。\`pub fn tool(app: Option<&str>) -> Option<&'static Tool>\`。
  - \`SendHow\` 加 \`Queue\`：\`can_send(row, mem, now, queue: bool)\`；\`queue\` 而它空着 → \`Reply{seq}\`（空着时两者一样，规格 §9 第 1 条）；\`queue\` 而它在干活、工具有 \`queue\` 栏 → \`Queue\`；没有那一栏 → \`Err(WORKING)\`（不悄悄改成说）。
  - \`host_send\` IPC 收 \`"queue":true\`；成功回复多 \`"how":"reply"|"say"|"queue"\`（\`reply\` = 它空着，马上到）。
- 旧设备：\`far::host_send\` 回复里没有 \`how\` → 记 \`"how":"say","old_device":true\`（Review Focus 3）。

- [ ] **Step 1: 写失败的测试**：\`plan.rs\`：\`queue_while_free_is_a_reply\`、\`queue_while_working_uses_the_queue_keys\`、\`queue_for_a_tool_without_queue_keys_is_working\`、\`say_for_a_tool_not_in_the_table_is_working\`（原有行为不变）；\`far.rs\`：\`old_device_queue_is_reported_as_say\`；\`send.rs\`：\`a_queued_line_goes_with_its_keys\`（照 \`a_line_while_somebody_types_is_queued\` 的假组件，断言送出的是文字加 \`keys\`、\`enter == false\`）。
- [ ] **Step 2: 跑** \`nice -n 19 cargo test -p rapp-service host::\`，新测试失败、老的照过。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑** \`nice -n 19 cargo test -p rapp-service\`，全过。
- [ ] **Step 5: 提交** \`feat(host): 工具表；干活时可以排到后面\`

### Task 8: 上机试 Claude Code 的“说”“排到后面”“停”

**Files:** Create \`docs/superpowers/measurements/2026-12-24-rapp-chat-tool-keys.md\`

- [ ] **Step 1: 开一个试验终端**（不是 Host 终端）：\`rapp term open --name chat-probe -- claude --model haiku\`，在一个临时目录里；记 Claude Code 版本（\`claude --version\`）。
- [ ] **Step 2: 说**：让它跑一个要几十秒的活（比如 \`sleep 40\` 再回一句），干活时 \`rapp term send <它> '插一句：回答时带上 A'\`（回车）。看：送进去没有、正在跑的命令有没有被打断、这一句是在这一轮里读到还是下一轮。
- [ ] **Step 3: 排到后面**：同样让它干活，送字不回车，再 \`--keys Ctrl-X,Enter\`。看：输入框里是不是变成排队、是不是这一轮完了才读到；不是的话记下屏幕上看到了什么，这一栏写“没过”。
- [ ] **Step 4: 停**：干活时 \`--keys Esc\`。看：停没停、停下后状态（7501）报的是什么、输入框里有没有残字。再试一次它停在确认框时送 \`Esc\` 的 \`term send\`，确认 rapp-term 回 \`asking\`（不该送进去）。
- [ ] **Step 5: 半句话**：输入框里打半句不回车，用 \`rapp host send\` 的同一条路送，确认被 \`typed\` 挡住（规格 §19 第 2 条）。
- [ ] **Step 6: 把结果写进 measurements 文件**（每一项：怎么做的、看到什么、过没过），按结果改 Task 7 的 \`TOOLS\` 三栏；结束试验终端（\`rapp term end chat-probe\`）。
- [ ] **Step 7: 提交** \`docs(measurements): Claude Code 干活时说、排、停\`

### Task 9: \`rapp chat say / stop\` 和送达结果

**Files:** Create \`rust/service/src/chat/deliver.rs\`；Modify \`rust/service/src/chat/mod.rs\`、\`ipc.rs\`、\`rust/cli/src/chat.rs\`

**Interfaces:**
- Consumes: Task 7 的 \`host_send\`（\`queue\`、\`how\`）；\`term_cmd\` 的 \`term_send\`（\`keys:["Esc"]\`，本机或 \`far\`）；Task 5 的 Host 行、\`Seats::lead()\`
- Produces:
  - \`{"cmd":"chat_say","device"|null,"text","queue":bool,"caller"}\` → 成功 \`{"ok":true,"device","name","result":"sent","when":"now"|"step"|"turn"|"typing","seq","sent_at"}\`（\`how\` 对应：\`reply\`→\`now\`、\`say\`→\`step\`、\`queue\`→\`turn\`、排进 rApp 的打字队列→\`typing\`）；不写 \`device\` 就送给 \`lead()\`，没有接话的人回 \`no lead\`。失败照 \`host_send\` 的码，\`blocked\` 时加 \`ask\`（R9），\`unsure\` 时 \`result: "unsure"\`。
  - \`{"cmd":"chat_stop","device"}\` → \`{"ok":true,"device","name"}\`；不在干活回 \`not working\`；rapp-term 回 \`asking\` 时照转，退出码 3。
  - \`pub fn read_at(rows: &[Row], text: &str, sent_at: u64) -> Option<u64>\`：找 \`sent_at - 5\` 之后第一条 \`who\` 不是 \`Term\`、去掉来源后的原话和 \`text\` 一样的轮，回它的 \`at\`（“它读到了”）。\`chat_log\` 收一个可选的 \`"sent":[{"text","sent_at"}]\`，在对上的轮上标 \`"read":true\`。
  - 命令行：\`rapp chat say [--on 设备] [--queue] [--json] [--] <一句话>\`、\`rapp chat stop --on <设备> [--json]\`。成功的一句照草图 \`08-detail-reply-bar\`：\`送进去了 · 它这一步做完就读到\`、\`送进去了 · 它这一轮做完才读到\`、\`送进去了\`（空着）、\`送进去了 · 等终端里没人打字就送\`；\`unsure\` 打 \`不确定 · 送了，还没回音\`；拒绝打 \`没送到 · <host send 的那一句>\`，\`working\` 时加一句 \`等它空了再送：rapp host send --on <设备> --wait 600 …\`。

- [ ] **Step 1: 写失败的测试**：\`deliver.rs\`：\`read_matches_by_words_before_the_source_and_time\`（同样的字早于 \`sent_at - 5\` 的不算；带来源的那条去掉来源后对上；别的 Host 送的同样的字不算）；\`when_follows_how\`。\`mod.rs\`：\`say_without_device_goes_to_the_lead\`、\`say_without_lead_is_no_lead\`、\`say_while_blocked_gives_the_ask\`、\`stop_when_idle_is_not_working\`、\`stop_on_a_question_is_refused\`（假 rapp-term 回 \`asking\`）。\`cli\`：\`chat_say_parses\`（\`say x\`、\`say --on mini --queue x\`、\`say -- --x\`、\`say\` 不写话报 \`要写一句话\`）、\`chat_stop_needs_on\`。
- [ ] **Step 2: 跑** \`nice -n 19 cargo test -p rapp-service chat:: && nice -n 19 cargo test -p rapp-cli chat\`，失败。
- [ ] **Step 3: 实现**。Host 用 \`rapp chat say\` 时调用方照 \`rapp host send\` 取（\`RAPP_TERM\`、对端进程号），来源照旧加在句尾（规格 §9 第 5 条）。
- [ ] **Step 4: 跑同上，全过。**
- [ ] **Step 5: 上机**：本机 Host 在岗时，\`rapp chat say --on <本机> '只是测试，回一个字：好'\`、它干活时再 \`--queue\` 一句、再 \`rapp chat stop --on <本机>\`；每次贴输出，再 \`rapp chat log <本机>\` 看对得上、没有两条。**先 \`rapp term read\` 看 Host 终端没人在用、没在等东家再送**；送的话写明是测试。
- [ ] **Step 6: 提交** \`feat(chat): rapp chat say / stop，四种送达结果\`

### Task 10: 门禁和交给 Windows

- [ ] **Step 1:** \`cd rust && nice -n 19 cargo test --workspace --no-fail-fast\`、\`nice -n 19 cargo clippy --workspace --all-targets -- -D warnings\`，全过。
- [ ] **Step 2:** Windows 交叉检查（\`scripts/check.sh\` 里有就用，否则 \`cargo check --target x86_64-pc-windows-msvc -p rapp-service -p rapp-cli\` 或项目里现有的同等做法），过。
- [ ] **Step 3:** \`git bundle create /Users/bruce/rapp/agent/250068177/crew/feat-chat-s1s2-win/chat-s1s2.bundle main..feat/chat-s1s2\`，写 \`README.md\`：头提交、sha256、要跑的 \`scripts/check-windows.ps1\`。不合 main。
- [ ] **Step 4:** \`rapp host send --on 250068177 '…'\` 报头提交。

---

## S3 手机：聊天列表和聊天记录页

**依赖：** S1、S2 的 IPC（经 hub 转：hub 要加 \`chat_ls\`、\`chat_log\`、\`chat_seen\`、\`chat_say\`、\`chat_stop\` 五个转发，照 \`rust/hub/src/host_profile.rs\` 的写法；这几处动 \`rust/\`，跟 S3 一起过 Windows 门禁）。

### Task 11: 共用的聊天模型

**Files:** Create \`gui/lib/chat/chat_model.dart\`、\`gui/lib/chat/chat_source.dart\`（hub 和本机服务两种取法）；Test \`gui/test/chat/chat_model_test.dart\`

**Interfaces:**
- Produces: \`class ChatHost { device, deviceName, seat, name, call, roles, status (enum ChatStatus { needsYou, news, working, idle, offline }), ask (ChatAsk? {msg, kind, seq}), last, unseen, fromHost, staleAt }\`、\`ChatHost.fromJson\`；\`class ChatRow\`（\`turn\` / \`newConvo\`）；\`class ChatSend { text, at, result (enum ChatResult { sent, read, failed, unsure }), when, reason }\`；\`abstract class ChatSource { Future<List<ChatHost>> ls(); Future<ChatLog> log(String device, {int limit}); Future<void> seen(String device); Future<ChatSend> say(String? device, String text, {bool queue}); Future<void> stop(String device); }\`
- 测试：\`status_json_maps_to_enum\`、\`list_order_puts_needs_you_first_then_seats\`（规格 §7.1）、\`send_result_words\`（四种结果对到 l10n 键）。

### Task 12: 聊天记录页（手机和圆桌共用）

**Files:** Create \`gui/lib/chat/chat_page.dart\`、\`gui/lib/chat/chat_reply_bar.dart\`、\`gui/lib/chat/chat_pinned_ask.dart\`；l10n 新键放 \`gui/lib/l10n/phone/\` 三个 arb

- 顶栏：名字 · 设备 · 职责、两条指标的位置（S5 之前空槽“还没接入”）、「进终端 ›」。
- 一轮一组；东家的靠右；别人的靠左带“（来自 …）”；回答只显示前 6 行加「看全文」；「过程 ›」点进终端。
- 等你钉在输入框上方，复用 \`gui/lib/phone/card_kit.dart\`、\`reply_card.dart\`（按下不发、松手才发、滑开取消；装不下只给「看全文」；探出 400 毫秒后按钮才能点——规格 §5.4、§17，取 agy 的值）。它在等你时输入框换成回答（\`phone_voice.dart\` 的「说一句」「要改」），写“你在回答：<它问的那一句>”。
- 回复栏：按住说话、输入框、「说」（长按出「现在说」「排到后面」）、「停」（只在 \`working\` 时亮）；每句下面一行送达结果；没送到的放回输入框；\`working\` 拒绝时给「等它空了再送」。
- 进终端找不到：顶上一条“找不到 <名字> 的终端。”加「再试一次」。离线：顶上“离线 · 上次看到的”，不能发话。
- 打开时落在第一句没看过的，打开就调 \`seen\`。
- 测试（widget）：\`pinned_ask_stays_while_scrolling\`、\`stop_only_lit_while_working\`、\`failed_line_goes_back_to_the_box\`、\`offline_page_has_no_reply_bar\`、\`buttons_wait_400ms\`。

### Task 13: 手机聊天列表和入口

**Files:** Create \`gui/lib/phone/chat_list_page.dart\`；Modify \`gui/lib/phone/sheet.dart\`（「助理」换成「聊天」）、手机首页的“等你”队列不动

- 最上一行「大群」（S6 之前点进去是“还没做”的占位，或先不显示：**S3 先不显示，S6 加**）；一行一位：头像带状态记号、名字、设备、最近一句、两条短指标；等你的整行强调色淡底、排最前，其余按座位；长按拖改先后（调 \`chat_seat set\`）。
- Host 会话从列表点进去先到聊天记录页，「进终端」到 \`reading_view.dart\`（规格 §7.2）。
- 东家的两条放标题栏右边（S5 之前不显示）。
- 测试：\`needs_you_rows_float_others_keep_seats\`、\`drag_writes_seat_order\`。
- 合并前：iOS、安卓各装一次看（\`scripts/build-android.sh debug\`）；对一遍草图 \`09-phone-chat-list\`、\`11-phone-chat\`（交给子 agent 截图比对）。

---

## S4 圆桌（电脑和 Pad）

### Task 14: 画布外壳多认一个“按住了谁”

**Files:** Modify \`gui/lib/canvas/canvas_pane.dart\`（\`CanvasDo.parse\` 认 \`rapp-do:hold?node=…\` → \`CanvasDoHold(node, CanvasRect at)\`）、\`gui/lib/canvas/canvas_controller.dart\`；五个外壳：\`gui/ios/Runner/CanvasPlugin.swift\`、\`gui/macos/Runner/CanvasPlugin.swift\`、\`gui/android/.../CanvasView.kt\`、\`gui/windows/runner/canvas_channel.cpp\`、\`gui/linux/runner/rapp_canvas.cc\`

- 和 \`open\`、\`place\` 一样只在人刚按过时才接（同一套手势时间窗）。按住开始时报一次；之后的松手、滑开由原生层接（外壳把这次触摸交给 Flutter 的语音层，平台做不顺就先只有点一下，规格 §19 第 10 条，记进报告）。
- 测试：\`hold_parses_with_node\`、\`hold_without_a_recent_touch_is_ignored\`。Windows 外壳在 Windows 机器上过门禁再合并。

### Task 15: 模板 \`roundtable\` 和“Host 座位”卡片

**Files:** Create \`docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/templates/roundtable.yaml\`（\`BUILTIN\` 从这里编进 \`rust/canvas/src/template.rs\`）；Modify \`rust/canvas/src/template.rs\`；圆桌画布的源文件放 \`<数据目录>/roundtable/roundtable.canvas\`（不属于任何项目；\`rust/service/src/canvas.rs\` 多认一个 \`project: "~roundtable"\` 的位置）

- 页面数据由应用喂：\`chat_ls\` + \`metric ls\` 的结果。座位按 \`seats\` 的先后从近到远排一圈（东家在下方正中，上位在东家左手边，屏幕上在左）；超过 6 位排两圈，头像一样大。
- 卡片画：头像（正中记号 + 外圈，按规格 §5.3 那张表）、名字、最近一句（两行，有话说的用正文色）、两条指标；桌面中间汇总“N 件等你 · M 位有话说 ›”或“都没事”；\`from_host\` 有、且在 10 分钟内的，两座位之间一条次要色淡线（规格 §17 留给做的人：定 10 分钟）。
- 点座位 / 点东家 / 点汇总 / 点淡线都走 \`open\`，\`node\` 分别是 \`seat:<设备>\`、\`me\`、\`summary\`、\`line:<设备>:<设备>\`。
- 测试：\`rust/canvas\` 里 \`roundtable_places_honor_left_of_me\`、\`seven_hosts_make_two_rings\`。

### Task 16: 盖在画布上的原生层

**Files:** Create \`gui/lib/roundtable/roundtable_page.dart\`、\`roundtable_overlay.dart\`、\`roundtable_next.dart\`；Modify \`gui/lib/ui/main_state.dart\`（\`PanelTab\` 加 \`roundtable\`）、\`gui/lib/ui/side_panel.dart\`

- 探出的等你卡片：一次只一张，等得最久的；答完下一张自己探出（规格 §5.4）。卡片上的字取自应用自己的 \`ChatHost.ask\`，不取页面（规格 §13）。
- 点座位：Task 12 的聊天页从右盖上来（点右边的座位从左出来），顶上一行被盖住的小头像；汇总按钮挪到聊天页顶上。
- 按住头像：别的座位调暗，松手发“说”（\`chat_say\`），它在等你时是回答（\`ask\`）；没送到时打开聊天页、话放进输入框。按住东家头像是在大群里讲（S6 前先不接）。
- “下一件”：先等你（最久的在前）再有话说（最早的在前），打开聊天页落在第一句没看过的。
- 窄窗口直接用手机那套（规格 §17）。
- 测试：\`next_goes_needs_you_then_news\`、\`only_one_card_out\`、\`card_words_come_from_app_data\`。对一遍草图 \`03\`–\`06\`（子 agent）。

---

## S5 指标：\`rapp metric\`（可以和 S1 并行）

### Task 17: 存和命令

**Files:** Create \`rust/service/src/metric/mod.rs\`、\`rust/service/src/metric/store.rs\`、\`rust/cli/src/metric.rs\`；Modify \`ipc.rs\`、\`args.rs\`、\`main.rs\`

**Interfaces:**
- 一条指标：\`{"who":"me"|"<设备号>","name","abbr","value":0-100,"level":"ok"|"warn"|"danger","note"?,"at":<秒>,"ttl":<秒>,"from":"put"|"builtin"}\`。
- 自带的两条不存，现算：\`load\`（\`LD\`）＝ \`load_all\` 的 \`load.headroom\`，级别取 \`warnings\` 里最高的；\`quota\`（\`TK\`）＝ \`tokens_all\` 里这台 Host 用的订阅中最紧的窗口 \`100 - used_pct\`，级别用它的 \`level\`。
- 东家的（\`who: me\`）存在本机 \`<数据目录>/metrics.json\`，有中心服务时也存 prefs 文档 \`metrics\`；默认过期 \`ttl\` 6 小时【我定的】。
- \`pick\`：prefs \`metrics\` 里 \`{"pick":{"me":[name,name],"<设备>":[…]}}\`；没挑过 Host 用 \`load\`、\`quota\`，东家用最先推进来的两条。
- IPC：\`metric_put\`、\`metric_ls {who?}\`（回 \`{"metrics":[…],"pick":{…}}\`，过期的带 \`stale:true\`）、\`metric_rm {who,name}\`、\`metric_pick {who,names}\`。
- 命令照规格 §11 那几行；\`--abbr\` 必须正好 2 个字符；\`--value\` 0–100。
- 测试：\`put_rejects_abbr_not_two_chars\`、\`put_rejects_value_over_100\`、\`stale_after_ttl\`、\`builtin_load_comes_from_headroom\`、\`quota_is_the_tightest_window_left\`、\`pick_defaults\`。

### Task 18: 头像上方的条（Flutter）

**Files:** Create \`gui/lib/chat/metric_bar.dart\`；Test \`gui/test/chat/metric_bar_test.dart\`

- 连续一条、两头圆、和头像等宽，左边缩写；画“还剩多少”；平时活动色，\`danger\` 红色，\`warn\` 不变色；很短的至少一个点；过期变灰写“多久以前”；没接入画空槽写“还没接入”。
- 测试：\`danger_is_red_warn_is_not\`、\`tiny_value_keeps_a_dot\`、\`stale_is_grey_with_age\`、\`missing_is_an_empty_slot\`。圆桌卡片（S4）和聊天页顶栏（S3）都用它。

---

## S6 大群

### Task 19: 大群的数据和 \`rapp chat note\`

**Files:** Modify \`rust/service/src/chat/mod.rs\`、\`fetch.rs\`、\`rust/cli/src/chat.rs\`；Create \`rust/service/src/chat/notes.rs\`

- \`chat_log {all:true}\`：所有在岗 Host 的 \`rows\` 按时间合在一起，每行多 \`device\`、\`name\`；再合进建议。离线的那一段没有（规格 §7.3）。可选 \`pair:[a,b]\` 只留这两位之间的（点淡线用）。
- 建议存中心服务 prefs 文档 \`chat-notes\`：\`{"v":1,"notes":[{"id","at","device","name","text"}]}\`，最多 500 条，旧的丢【我定的】；没有中心服务回 \`no_center\`，大群照样看、照样说。
- \`rapp chat note <一句话>\`：只许在 Host 终端里跑（调用方是那台的 Host 终端），否则 \`not host\`；不送进任何终端。
- \`rapp chat say\` 不写 \`--on\` 已经送给接话的人（Task 9）；\`@名字\` 开头的由界面解析成 \`--on\`，命令行不解析。
- Host 技能文字（\`rust/patrol\` 里的 Host 技能）加三条约定：\`rapp chat say\` 标自己；不调 \`stop\`、\`seat\`、\`seen\`；想听大群用 \`rapp chat log --all\`，想插嘴用 \`rapp chat note\`（规格 §9 第 5 条）。
- 测试：\`all_merges_by_time_with_names\`、\`pair_keeps_only_the_two\`、\`note_outside_host_term_is_refused\`、\`notes_keep_the_last_500\`。

### Task 20: 大群页

**Files:** Create \`gui/lib/chat/everyone_page.dart\`；Modify \`gui/lib/phone/chat_list_page.dart\`（最上一行）、\`gui/lib/roundtable/roundtable_overlay.dart\`（点 / 按住东家座位）

- 每句标是谁；建议标「建议」和是谁；等你的钉在输入框上方并标是谁；点名的那位在等你时写“你在回答 <名字>：<它问的那一句>”；没有「停」；“负责”的小标签照草图 \`10-phone-everyone\`。
- 测试：\`at_name_routes_to_that_host\`、\`no_name_goes_to_lead\`、\`no_stop_button\`。

---

## S7 工具表加 agy、Codex

### Task 21: 上机试 agy、Codex 再进表

- 照 Task 8 的步骤各试一遍，写进同一份 measurements 文件。agy 先读 \`queuedMessages\` 设置（读不到就只在它空着时送，规格 §9 第 2 条）；Codex 试回车（Steer）和 \`Tab\`（Queue）。
- 过了的栏填进 \`TOOLS\`；测试 \`agy_enter_depends_on_its_setting\`。动 \`rust/\`，过 Windows 门禁。

---

## S8 入口收尾

### Task 22: 手机“助理”页换成“聊天”、侧栏“圆桌”

- \`gui/lib/phone/sheet.dart\` 里「助理」的位置换成「聊天」，\`assistant_page.dart\` 里已存的话迁到哪里或留着只读【做的时候定，写进报告】；首页“等你”队列不动。
- 侧栏 \`PanelTab.roundtable\`，三种语言的词：Round table / 圆桌 / 円卓（规格 §2）。
  - **12-25 改（东家定，fix/rt-entry）**：侧栏的圆桌标签拿掉，\`PanelTab.roundtable\` 删了。电脑上的入口是右上角「需要你」下拉的第一行「圆桌 ›」，总在；为此电脑上「需要你」按钮在项目/自由区无事时也不再藏。手机不变（入口在聊天列表）。圆桌页整页一律用默认主题（\`defaultTheme\`，即 Terminal），不跟用户选的主题和画布外观，用户设置不改。
  - **12-25 再改（东家更正，fix/rt-theme）**：圆桌页跟用户当前选的 App 主题走（Paper 的粗体、关动画也照 App），强制默认主题那层（\`rtDefaultTheme\`）删了。圆桌画布仍不跟画布外观（\`prefs.canvasLook\`），用 \`CanvasLook.rapp\` 随 App 主题。
- 全局设置加“干活时的话默认是「说」还是「排到后面」”，默认「说」（规格 §12）。
- 对一遍草图全套（子 agent），差的地方列进 \`tasks/todo.md\`。

---

## 先后和并行

- S1 → S2 → S3 → S4 → S6 → S8；S5 和 S1 并行；S7 在 S2 之后随时。
- S3 的 hub 转发、S4 的 Windows 外壳、S5、S6、S7 动 \`rust/\` 或 Windows，都要过 Windows 门禁。
- S3、S4 的界面字三种语言一起出；日文待 Host 确认。
