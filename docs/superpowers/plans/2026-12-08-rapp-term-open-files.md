# 终端里的文件点一下就打开 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 终端画面上真实存在的文件路径有下划线，点一下就取到本机并打开；电脑、手机、平板都行。

**Architecture:** 管终端的程序（`rapp-term` worker）读当前一屏，给出像路径的写法和前台程序的目录；本机服务核对文件存在后放进会话的清单，随 `ls` 回答。界面按回答里的 `seen` 画下划线，点了走第 1 段已有的「取」。取文件的公共部分挪到 `rapp-conn`，让手机和平板的 hub 也能用。

**Tech Stack:** Rust（`rapp-term`、`rapp-service`、`rapp-conn`、`rapp-hub`、`testkit`），Flutter，iOS Swift（QuickLook），Android Kotlin（FileProvider）。不加第三方依赖。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md`，重点 §4.1、§4.4、§4.5、§5、§6.1、§6.2、§14。

## Global Constraints

- 不改版本号，不打 tag，不推送，不发版。只在 `.worktrees/term-open-files` 里改，分支 `feat/term-open-files`。
- 文件内容、终端里的文字、路径不进运行日志和访问记录。路径只进 `res-log`。
- 不读出也不打印 `local/ipc.token`、`~/.ssh`、`~/.rapp` 的内容。不读 `docs/archives/`。
- 所有读文件的请求只走 `res::local::open` → `check::may_read`。不另开一条读文件的路。
- 一屏最多 50 项（§5）；每个会话 500 项的上限不变。
- `ui: true` 只由人点一下的代码路径发出。
- 旧版本互通：对方回 `unknown op`，或者回答里没有 `seen`，界面上就没有下划线，不报错。
- 新代码在 macOS、Linux、Windows 上都能编译；移动端照旧能编译。
- 界面文字用中文，颜色只用 tokens。
- 工具：`~/.cargo/bin/cargo`，`~/development/flutter/bin/flutter`。长命令用 `nice -n 19`，不跑并行压力测试。

## Review Focus

1. Claude Code 干活时屏幕每秒都在变：不能每次变都问对方，也不能因为一直在变就永远不问。→ Task 4 `a_spinner_does_not_ask_again`、`asks_while_the_screen_keeps_changing`
2. 中文紧贴着路径（「写到docs/a.md了」）：路径要认得出来。→ Task 1 `chinese_next_to_a_path`
3. AI 先说出文件名、过一会儿才写出文件：写出来以后要变成可点。→ Task 4 `a_file_made_later_is_found`
4. 单击后 0.3 秒内画面滚动了：打开按下时的那个文件，不是滚到手指下面的那个。→ Task 5 `opens_what_was_pressed`
5. 正在取的时候又点同一个文件：不重复取，也不弹错误。→ Task 4 `a_second_tap_while_fetching_is_ignored`

---

### Task 1: worker 从当前一屏里找出像路径的写法

**Files:**
- Create: `rust/term/src/paths.rs`
- Modify: `rust/term/src/lib.rs`（挂模块）、`rust/term/src/serve.rs`（`Req`）、`rust/term/src/serve/commands.rs`（`read` 旁边）
- Test: 各文件内的 `mod tests`；worker 请求的测试放在现有 `read` 测试旁边

**Interfaces:**
- Consumes: `local::read(path, token, 0)` 的 `text`、`cols`；`Status.cwd`；`self.resolve`、`self.reach`。
- Produces:
  - `pub fn written(text: &str, cols: u16, windows: bool) -> Vec<String>`：候选写法，屏幕上靠下的在前，不重复，最多 400 个。
  - worker 请求 `{"op":"paths","term":"<编号>"}` → `{"ok":true,"term":"<编号>","cwd":"<目录>"|null,"paths":["…"]}`。错误沿用 `read` 的。只供本机服务用，不从别的设备转发。

规则：
- `read` 的文字没有折行标记，而已经开着的终端不会换新程序，所以不改 holder。一行的显示宽度等于 `cols` 时，接上下一行得到一个候选；同时保留不接的候选。真假由服务按文件在不在来定。
- 先取成对的 `` ` ``、`"`、`'` 里面的整段（可以有空格），再按空白和 `"'\`<>|()[]{}`、`（）「」『』《》【】，。；：、！？` 切开。
- 去掉结尾的 `.,;:!?`，去掉 `:12`、`:12:5`、`#L12`、`#L12-L20`。
- 留下：`/`、`~/`、`./`、`../` 开头的；有 `/` 且最后一段带扩展名的。`windows` 为真时再加 `C:\…`、`C:/…`，`\` 也算分隔符。
- 丢掉：含 `://` 的、`//` 开头的、长过 1024 字节的、以分隔符结尾的。
- 含非 ASCII 字的，除了整段，再给两个候选：去掉开头连续的非 ASCII 字；在最后一个 `.<1 到 10 个 ASCII 字母数字>` 后面截断；两样都做的也给。

- [ ] **Step 1: 写测试**

```rust
fn w(t: &str) -> Vec<String> { written(t, 80, false) }
#[test] fn the_four_ways_to_write_a_path() {
    for p in ["/tmp/a.md", "~/x", "./run", "../b/c", "docs/a.md"] { assert_eq!(w(&format!("see {p} now")), [p]); }
    for no in ["a.md", "and/or", "https://x.com/a.md", "//a/b.md", "docs/", "1/2"] { assert!(w(no).is_empty(), "{no}"); }
}
#[test] fn line_numbers_and_punctuation_go() {
    for t in ["src/a.rs:12", "src/a.rs:12:5", "src/a.rs#L3-L9", "(src/a.rs)", "src/a.rs.", "`src/a.rs`,", "Update(src/a.rs)"] { assert_eq!(w(t), ["src/a.rs"], "{t}"); }
}
#[test] fn a_quoted_path_may_have_blanks() { assert!(w("open 'my docs/a b.md' now").contains(&"my docs/a b.md".to_string())); }
#[test] fn chinese_next_to_a_path() {
    assert!(w("写到docs/a.md了").contains(&"docs/a.md".to_string()));
    assert!(w("看 文档/说明.md").contains(&"文档/说明.md".to_string()));
}
#[test] fn a_path_over_two_rows() {
    assert!(written("/tmp/abcd\nefg.md x", 9, false).contains(&"/tmp/abcdefg.md".to_string()));
    assert!(!written("/tmp/abcd\nefg.md x", 20, false).contains(&"/tmp/abcdefg.md".to_string()));
}
#[test] fn lowest_first_once_and_at_most_400() {
    assert_eq!(w("/a/1\n/a/2\n/a/1"), ["/a/1", "/a/2"]);
    let many: String = (0..500).map(|i| format!("/a/{i}\n")).collect();
    assert_eq!(w(&many).len(), 400);
}
#[test] fn windows_paths() {
    assert_eq!(written(r"in C:\a\b.md:3", 80, true), [r"C:\a\b.md"]);
    assert_eq!(written(r"src\a.rs", 80, true), [r"src\a.rs"]);
}
```

- [ ] **Step 2:** `cargo test -p rapp-term paths`，应当编译不过。
- [ ] **Step 3:** 实现 `written` 和 `Req::Paths { term: String }`。宽度用 crate 里已有的字宽算法。
- [ ] **Step 4:** 加 worker 请求的测试 `paths_of_a_running_terminal`：终端在临时目录里 `echo ./x.md`，回答的 `cwd` 是那个目录（解开链接后比较），`paths` 含 `./x.md`；没有这个会话时和 `read` 的错误相同。
- [ ] **Step 5:** `cargo test -p rapp-term`、`cargo clippy -p rapp-term --all-targets -- -D warnings` 通过。提交 `feat(term): 从当前一屏找出像路径的写法`。

### Task 2: 服务把认出来的文件放进清单

**Files:**
- Create: `rust/service/src/res/screen.rs`
- Modify: `rust/service/src/res/{mod,local,grants,serve,fetch}.rs`、`rust/cli/src/res.rs`（只在 `needs a person` 没有中文说法时）
- Test: 各文件内；`rust/testkit/tests/res.rs`

**Interfaces:**
- Consumes: Task 1 的 `paths` 请求，经 `crate::term::local(state, &json!({"op":"paths","term":term}), wait)`；`local::fit`；`Grants::add`。
- Produces:
  - `pub(super) fn resolve(written: &str, cwd: Option<&Path>, home: &Path) -> Option<PathBuf>`
  - `pub(super) async fn look(state: &Arc<State>, term: &str) -> HashMap<PathBuf, Vec<String>>`：把存在的文件加进清单（`How::Screen`，`by` 是终端编号，`seen` 是第一种写法），返回每个文件此刻的写法。worker 答不上来时返回空表，`ls` 照样成功。
  - `res_ls` 和设备间 `res_list` 的每一项多一个 `"seen": ["…"]`，没有就不写这个字段。`made_anew` 只收字符串，每项最多 8 个，每个最长 1024 字节。
  - `Grants::mark_ok(&self, term, path) -> bool`：这次才变成点过的。`Open` 多一个 `pub tapped: bool`。

规则：
- `local::list` 在 `alive` 之后调 `look`，等 worker 最多 3 秒。查文件在 `spawn_blocking` 里。最多 50 个不同的文件。
- 满 500 项时，`screen` 项只挤掉没点过的 `screen` 项；没有可挤的就不加。认屏幕不能把明说的挤掉。
- 没点过的 `screen` 项不写进 `res-lists.json`，加它也不算「有改动」。点过的要存。
- 重新认出来的没点过的 `screen` 项算最新的，挪到最后，免得正显示在屏幕上的先被挤掉。
- `tapped` 为真时，在文件所在的那台机器的留痕里写一行 `op:"ok"`，`dir` 是 `local` 或 `out`，`peer` 是点的那台设备，`how:"screen"`，`ui:true`，`bytes:0`，`result:"ok"`。`said`、`put` 项不写。
- `res_list` 的访问记录不变：没有路径，也没有写法。

- [ ] **Step 1: 写单测**：`resolve_table`（`~/a`、`./a`、`../a`、`d/a.md`、绝对路径；没有 `cwd` 时相对的是 None）；`screen_items_never_push_out_said_ones`（500 个 `Said` 后加 `Screen`，返回 false，清单不变）；`an_untapped_screen_item_is_not_saved`（加 `Screen` 后 `unsaved()` 为假；`mark_ok` 后为真，`load` 回来有它）；`made_anew_takes_only_text_as_seen`。
- [ ] **Step 2: 写 testkit 测试**（真终端，沿用 `common/live_term.rs`）：
  - `a_path_on_the_screen_is_listed`：终端里 `cd` 到临时目录，`echo docs/a.md`。`ls` 有它，`how` 是 `screen`，`seen` 是 `["docs/a.md"]`。
  - `a_screen_item_needs_a_person`：`res_get` 不带 `ui` 回 `needs a person`；带 `ui` 成功；再不带 `ui` 也成功；给出方的留痕里 `op:"ok"` 恰好一行。
  - `what_is_not_there_or_denied_is_not_listed`：不存在的、目录、测试用 HOME 下 `.ssh/` 里的，都不在清单里。
  - `a_said_file_on_the_screen_has_seen`：`add` 过的文件，`how` 仍是 `said`，`seen` 有写法。
- [ ] **Step 3:** 运行，应当失败。实现。再运行 `cargo test -p rapp-service res`、`cargo test -p rapp-testkit --test res`、clippy，通过。第 1 段的测试不改意思；只有断言「`Screen` 加了就要存」的那处按新规则改。
- [ ] **Step 4:** 提交 `feat(res): 屏幕上真实存在的文件进清单，人点过命令才能取`。

### Task 3: 手机和平板的 hub 能看清单、取文件

**Files:**
- Create: `rust/conn/src/res/{mod,store,name,fetch,log}.rs`（从 `rust/service/src/res/` 挪）、`rust/hub/src/res.rs`
- Modify: `rust/service/src/res/*`（改用挪走的）、`rust/hub/src/{lib,link}.rs`、`rust/conn/src/lib.rs`
- Test: 跟着代码挪；`rust/hub/src/res.rs`；`rust/testkit/tests/res.rs` 加 hub 的用例（照现有 hub 测试的起法）

**Interfaces:**
- Produces（`rapp_conn::res`）：`store`、`name` 原样；`fetch` 里是 `bring`、`receive`、`fill`、旧副本的判断和 `made_anew`，用一个 trait 或闭包去问对方，用闭包报告「有字节在动」和「不要了」；`log::write`。服务的对外行为和错误字样一个不变。
- Produces（hub 命令，`req` 照旧）：
  - `{"cmd":"res_ls","id","term"}` → `{"event":"res_ls","id","term","items":[…]}`；对方是旧版本 → `{"event":"res_ls","id","term","unsupported":true}`
  - `{"cmd":"res_get","id","addr"}` → `{"event":"res_get","id","path","bytes","fresh"}`，旧副本带 `"stale":true,"why","at"`。总是带 `ui:true` 去问，因为 hub 只有界面在用。地址里的设备不是 `id` 时回 `bad address`。
  - `{"cmd":"res_stop","addr"}` → `{"event":"res_stop"}`；那次 `res_get` 以 `broken off` 结束，已取到的部分留着。

规则：
- 落点是 hub 所在数据目录的 `files/from/`，和服务同一个 `store::local_path`。数据目录从 `HomeState.home` 得到，用 `rapp_net` 里现成的函数，`set_home` 之后跟着变。
- hub 的 `reply_limit` 对 `Op::ResList` 用和 `conn/dial.rs` 同一个常量。
- `Op::ResGet` 的读取在回答之后继续用 `Hub::request` 返回的 `Pipe`。应用进后台时连接会断，按 `broken off` 结束。
- 每次取在本机 `devices/<本机编号>/res-log/` 记一行 `dir:"in"`，字段和服务写的相同；还没有本机编号时不记。

- [ ] **Step 1:** 只挪代码，不改行为。`cargo test -p rapp-service res`、`-p rapp-conn`、`-p rapp-testkit --test res` 全过。单独提交 `refactor(res): 取文件的公共部分挪到 rapp-conn`。
- [ ] **Step 2: 写 hub 测试**：`hub_lists_and_gets_a_file`（逐字节相同，落点正确）、`hub_gets_the_old_copy_when_the_device_is_gone`（`stale`、`at` 都有）、`hub_stops_a_get`（只剩 `.rapp-part`，再取一次完整）、`an_address_of_another_device_is_refused`、`an_old_device_is_unsupported`。
- [ ] **Step 3:** 运行看到失败，实现，再运行通过；clippy 通过。
- [ ] **Step 4:** 移动端的 crate 做类型检查（装了对应 target 就 `cargo check -p rapp-hub-ffi --target aarch64-apple-ios`，安卓照 `scripts/build-android.sh` 的环境）。提交 `feat(hub): 看会话的清单、取文件`。

### Task 4: 界面的数据层：什么时候问、点了怎么办

**Files:**
- Create: `gui/lib/term/term_files.dart`（问清单）、`gui/lib/term/open_file.dart`（取和打开）
- Modify: `gui/lib/service_client.dart`、`gui/lib/hub_client.dart`、`gui/lib/system_open.dart`、`gui/lib/term/term_select.dart`、`gui/lib/ui/main_state.dart`（每个终端会话持有一个 `TermFiles`，会话没了就 dispose）
- Test: `gui/test/term/term_files_test.dart`、`gui/test/term/open_file_test.dart`、`gui/test/term/term_select_test.dart`、`gui/test/system_open_test.dart`、`gui/test/hub_client_test.dart`、`gui/test/service_client_test.dart`

**Interfaces:**
- Produces:

```dart
class TermFile { final String addr, path; final int? size; final List<String> seen; }
class GotFile { final String path; final bool stale; final String? why; final int? at; }

/// 电脑用服务（caps.hasService），手机和平板用 hub。
abstract class FilesApi {
  Future<List<TermFile>?> list(String device, String term); // null：对方版本太旧
  FileGet get(String device, String addr);
}
abstract class FileGet { Future<GotFile> get done; void stop(); }

class TermFiles extends ChangeNotifier {
  TermFiles({required TermModel model, required Future<List<TermFile>?> Function() ask});
  List<TermFile> get files;
  bool active; // 画面看得见时才问
}

sealed class TermTarget {}                       // 点得开的东西
class UrlTarget extends TermTarget { final String url; }
class FileTarget extends TermTarget { final TermFile file; }
class LinkSpan { final int y, x0, x1; final TermTarget target; }
List<LinkSpan> linksIn(int fromY, int toY, LineAt line, WrappedAt wrapped, {List<TermFile> files = const []});
List<({int start, int end, TermTarget target})> targetsIn(String text, {List<TermFile> files = const []});

const int askOver = 5 * 1024 * 1024;
bool runnable(String path, String os, {bool executable = false});
class FileOpener { // 一个会话一个
  Future<void> open(TermFile f);
  ValueListenable<String?> get note;   // 「正在取 a.md…」「连不上对方，这是 … 取的」
  void stop();
}
Future<bool> revealInFolder(String path, {String? os, …}); // system_open.dart
```

规则：
- **什么时候问。** 从当前一屏（折行接好）里用宽松的正则取出像路径的字。有没见过的：400 ms 后问；屏幕一直在变也照样问，计时不重来。都见过但有没认出来的，而且屏幕变过：离上次问满 10 秒再问一次。刚变成 `active` 时问一次。同时只有一次在路上。对方旧版本：这个会话不再问。失败：留着已有的 `files`，满 10 秒才可以再问。
- **匹配。** 长的写法优先，不重叠。前一个字是 `[A-Za-z0-9_.~/\\-]`，或后一个字是 `[A-Za-z0-9_/\\-]` 时不算；后面是 `.` 再接字母数字时也不算。网址优先于文件。
- **取。** 服务的 `res_get` 用单独的一条连接（它会占住连接），`ui: true`，`stop` 就是关掉这条连接。
- **打开。** `size > askOver` 先弹框：标题「a.mov 有 12 MB」，按钮「下载并打开」「取消」。取超过 300 ms 才显示「正在取 a.md…（点这里取消）」。取到后：`runnable` → 电脑 `revealInFolder` 并提示「这个文件能运行，没有直接打开」，手机和平板 `share`；否则电脑 `openWithSystem(path, OpenKind.file)`，手机和平板 `mobileChannel.openFile`，`no_app` 时改用 `share`。
- **`runnable` 的扩展名**（不分大小写）。都算：`command tool sh bash zsh fish csh ksh app pkg mpkg dmg jar apk exe msi bat cmd com scr ps1 vbs vbe wsf wsh hta lnk url reg cpl pif desktop appimage run deb rpm scpt scptd applescript workflow terminal webloc inetloc fileloc action prefpane mobileconfig`。只在 Windows 上算：`js jse py pyw pyz rb pl msc chm`。`executable`（本机文件带可执行位）也算；取来的副本没有这个位。
- **提示的说法**：`needs a person`、`not handed over` →「这个文件不在清单里了，等一下再点」；`gone` →「文件已经不在了」；`denied` →「这个位置的文件不能取」；`no space` →「本机空间不够」；`changed` →「文件正在被改写，等一下再点」；`broken off` →「传到一半断了，再点一次会接着传」；`offline` →「连不上对方」；`no session` →「那个终端已经结束」；自己点的取消不提示；其余 →「没有取到」。旧副本：前面的原因加「，这是 12月8日 13:20 取的」。

- [ ] **Step 1: 写测试**：`term_files_test`（fakeAsync）：`a_new_path_is_asked_for_after_400_ms`、`a_spinner_does_not_ask_again`（同样的路径，转圈 5 秒，只问一次）、`asks_while_the_screen_keeps_changing`（每 100 ms 变一次，400 ms 时照样问）、`a_file_made_later_is_found`（第一次回空，10 秒后屏幕变一次，再问，有了）、`not_active_never_asks`、`an_old_device_is_asked_once`、`a_failure_keeps_the_files`。`open_file_test`：小文件直接开；大文件先问，取消就不取；每种 `runnable` 不开只显示；`a_second_tap_while_fetching_is_ignored`；旧副本打开并有提示；取消没有提示；安卓 `no_app` 走 `share`。`term_select_test`：`x/a/b.md` 里的 `a/b.md` 不算；`a/b.md.bak` 不算；`a/b.md:12` 算；折行的路径两行都有；写法互相包含时取长的。
- [ ] **Step 2:** `flutter test test/term test/system_open_test.dart` 看到失败，实现，再通过；`flutter analyze` 干净。
- [ ] **Step 3:** 提交 `feat(app): 终端里的文件：问清单、取、打开`。

### Task 5: 终端画面：下划线和单击打开

**Files:**
- Modify: `gui/lib/term/term_stage.dart`（`_pressAt`、`_release`、`_updateHand`、建 `_links` 处、提示条）
- Test: `gui/test/term/term_stage_test.dart`

**Interfaces:**
- Consumes: Task 4 的 `TermFiles`、`FileOpener`、`linksIn`、`TermTarget`。

规则：
- 按下时记住按在哪个 `TermTarget` 上。松开时：第一下、没拖动、没按 Shift 和 Alt、没有选中文字、不是刚叫醒这一格的那一下 → 300 ms 后打开**按下时记住的那个**。这 300 ms 里又按下、开始滚动或双指、会话换了、组件没了，就不打开。
- 按着 ⌘ / Ctrl 点：立刻打开，和现在一样。
- 鼠标停在可点的字上就是手形，不用按键。
- 触屏走同一条路：`press` / `release`。放大后平移、双指、长按选字不打开。
- `files` 变了要重画下划线；看历史时用同一份 `files`。
- `FileOpener.note` 用现有的 `_Pill` 显示，正在取时点它就是取消。它和现有的 `term-note` 不叠在一起。
- `TermFiles.active` 跟着画面看不看得见走：应用在后台、断开、被别的页盖住时为假；手机的阅读视图盖着画面时仍为真。

- [ ] **Step 1: 写测试**：`a_click_opens_after_300_ms`（网址和文件各一次）、`a_double_click_selects_and_does_not_open`、`a_drag_selects_and_does_not_open`、`command_click_opens_at_once`、`opens_what_was_pressed`（按下后屏幕换了内容，打开的仍是原来的）、`a_scroll_in_between_cancels`、`the_waking_click_does_not_open`、`a_finger_tap_opens`、`the_hand_shows_without_a_key`、`a_tap_on_the_note_stops_the_get`。现有「点网址要按 ⌘」的测试按新规则改。
- [ ] **Step 2:** 看到失败，实现，`flutter test test/term test/layout` 通过，`flutter analyze` 干净。
- [ ] **Step 3:** 提交 `feat(app): 终端里的文件和网址点一下就打开`。

### Task 6: 手机的阅读视图和系统预览

**Files:**
- Modify: `gui/lib/phone/reading_view.dart`、`gui/lib/phone/session_view.dart`、`gui/lib/ios_channel.dart`、`gui/ios/Runner/IosPlugin.swift`、`gui/android/app/src/main/res/xml/file_paths.xml`
- Test: `gui/test/phone/reading_view_test.dart`、`gui/test/phone/session_reading_test.dart`、`gui/test/ios_channel_test.dart`

**Interfaces:**
- Consumes: `targetsIn(text, files:)`、`TermFiles`、`FileOpener`。
- Produces: `PhoneReadingView({…, List<TermFile> files, void Function(TermTarget)? onOpen})`；iOS 通道方法 `openFile {path}`：用 `QLPreviewController` 全屏打开；`canPreview` 为假时走现有的 `share`。

规则：
- 每种块里的网址和文件都有下划线，点一下立刻打开（这里没有双击选词，不用等）。手势识别器要 dispose。横向滚动的代码块里也能点。
- 取文件的提示在阅读视图里也看得见。
- 安卓的 `file_paths.xml` 只加 `rapp/files/from/`，不放开整个数据目录。
- iOS 的 `openFile` 只收数据目录 `files/from/` 里的文件，解开链接后再比较。

- [ ] **Step 1: 写测试**：`a_path_in_prose_can_be_tapped`、`a_url_in_a_tool_block_can_be_tapped`、`without_files_the_text_is_as_before`、`open_file_asks_ios_to_preview`。
- [ ] **Step 2:** 看到失败，实现，通过；`flutter analyze` 干净。
- [ ] **Step 3:** 编译 iOS（`scripts/build-ios.sh` 的模拟器或不装机的方式）和安卓（`scripts/build-android.sh debug`，CLAUDE.md 要求）。编不了就写明原因，不算通过。
- [ ] **Step 4:** 提交 `feat(phone): 阅读视图里的文件和网址点得开，iOS 用系统预览`。

### Task 7: 文档、门禁、合并

**Files:**
- Modify: `tasks/todo.md`，以及数据目录说明里写到 `files/from/`、`res-log` 的地方（手机和平板现在也有）

- [ ] **Step 1:** `tasks/todo.md` 加一节「终端里的文件点一下就打开」：规格 §14 的 7 条验收写成实机步骤，注明两边都要是新版本；第 1 段那一节里已经做完的「`ok` 留痕」勾掉；写上留给以后的：5 MB 的设置、在远端打开、Markdown 查看页、只有文件名的不认。
- [ ] **Step 2:** 先 `git merge main`，再跑门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`；Windows 和 Linux 做类型检查。已知在 main 上也失败的：`bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan`；`net_follows_the_relay` 偶发。别的失败要查清。
- [ ] **Step 3:** 整个分支评审，改完重要的问题。
- [ ] **Step 4:** 在 main 上 `git merge --no-ff feat/term-open-files`，信息 `merge: 终端里的文件点一下就打开（feat/term-open-files）`。删掉 worktree 和分支。
- [ ] **Step 5:** 向用户报告：能做什么、测试结果、和设计不一样的地方、要做的实机检查。
