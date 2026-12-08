# 会话资源第 4 段：卡片和大纲 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A long document opened on a phone offers a card of at most 100 characters and an outline written by the AI that made it, or asks that AI for a card.

**Architecture:** Two helper commands write companion files under `<data>/files/cards/<absolute path>` and hand both over with the existing `res_add`. The viewer finds them on the session's list by the end of their path, gets them by the existing get, and asks for a missing card with the existing `reply_term`. No change to the wire.

**Tech Stack:** Rust (CLI), Dart/Flutter, two Markdown files for AI tools.

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §7, §10 part 4, §16, §17

## Global Constraints

- 不改版本号，不打 tag，不推送，不发版。
- 不读出也不打印 `local/ipc.token`、`~/.ssh`、`~/.rapp` 的内容。
- 文件内容、终端里的文字、路径不进运行日志和访问记录。路径只进 `res-log`。
- All reads of a handed-over file go through `rust/service/src/res/local.rs::open` / `check.rs::may_read`. No second check.
- Wire changes are additive: an older device answers `unknown op` or ignores the field, and the app then shows no new button. New fields are left out of the wire when unset.
- New code compiles on macOS, Linux, Windows, iOS and Android. Nothing new inside `cfg(windows)`.
- UI texts are Chinese, short, in the words of the app; tokens only (`RappTokens`), phone taps at least `phoneTap` high.
- Comments say what the code cannot: follow the density and style of the file.
- Shared Mac: `nice -n 19` for builds and tests, one at a time. Flutter is `~/development/flutter/bin/flutter`.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- No wire change and no word "card" in rust/service, rust/conn, rust/net, rust/hub (spec §3: 核心里没有「卡片」这个概念), except the data directory's README.
- Nothing is written into a project directory.

## Review Focus

1. 「生成卡片」 while the AI asks a yes/no question, or with a shell in front: nothing is typed into the session. (Task 2)
2. A source path with blanks, quotes, `$`, Chinese, or a line break in the sentence that is typed: the command the AI is told to run still names that file, and nothing runs by itself. (Task 2)
3. `rapp res card` on a link, a deleted file, a denied place, or with nothing on stdin: nothing is written, and the reason is told. (Task 1)
4. The card comes while the page is closed, or the session ends while it waits: no timer goes on, no error page. (Task 2)
5. A card file that is huge, empty or not UTF-8: the sheet still opens and scrolls. (Task 2)

---

### Task 1: `rapp res card` and `rapp res toc`

**Files:**
- Create: `rust/cli/src/res_beside.rs`, `integrations/claude-code/rapp-files/SKILL.md`, `integrations/AGENTS-files.md`
- Modify: `rust/cli/src/{res,args,main}.rs`, `rust/net/src/datadir/README.md` and its Dart copy in `gui/lib/data_dir.dart`
- Test: beside the code; `rust/testkit/tests/res.rs`

**Interfaces:**
- Produces: `rapp res card <文件> [--json]`, `rapp res toc <文件> [--json]`: stdin → `<data>/files/cards/<canonical absolute path>.card.md` / `.toc.md` (the leading `/` goes, `C:\\a` becomes `C/a`, as `store::local_path` does); then `res_add` of the companion first and the file last. Prints the address of the companion; `--json`: `{"ok":true,"path","addr","file"}`.

- [ ] **Step 1: Failing tests.** Parsing: `card` and `toc` take exactly one file, and `USAGE` has both. Placing: `/t/a b.md` → `files/cards/t/a b.md.card.md`; a link is followed first. Testkit, in a terminal of a running service: after `printf '结论' | rapp res card a.md` the list has `a.md` and the card (`own`), the card's text is `结论`, the directory of `a.md` has nothing new; a second run replaces the text; the count of handed-over files is 1. Refusals write nothing: no stdin text 「没有内容，卡片要从标准输入传进来」, a directory, a missing file, a file in `~/.ssh`, outside a rApp terminal, over 64 KB (card) or 1 MB (toc), stdin not UTF-8. More than 100 characters without blanks: written, with 「卡片有 N 字，最好不超过 100 字」 on stderr.
- [ ] **Step 2: Run, see them fail.** `cd rust && nice -n 19 cargo test -p rapp-cli res && nice -n 19 cargo test -p rapp-testkit --test res`
- [ ] **Step 3: Implement.** The check of the file comes before anything is written: ask the service by a `res_add` of the file alone, and stop when it is skipped. A stdin that is a terminal is refused at once, not waited for. Directories under `files/cards` are this user's only; write to a temporary name beside it, then rename.
- [ ] **Step 4: The skill**, three things and no more (spec §7): `rapp res add <文件>` when a document for people is done; `rapp res card <文件>` behind it when it is longer than a screen, with a card in the form of the report-card spec (first line the conclusion, at most 100 characters and 6 lines); `rapp res add` of the results of work that was handed to it. Only where `RAPP_TERM` is set; a failure is no reason to stop; no secrets. With a here-document example whose delimiter is quoted. Installing as in `rapp-plan-points`. `AGENTS-files.md` is the same as a block for an instructions file.
- [ ] **Step 5: Run Step 2 again, clippy `-D warnings` for rapp-cli, the Dart test that compares the two READMEs.**
- [ ] **Step 6: Commit** `feat(res): rapp res card 和 toc，卡片和大纲放在数据目录里`

### Task 2: 「卡片」「大纲」「生成卡片」 on the viewer page

**Files:**
- Create: `gui/lib/view/beside.dart`
- Modify: `gui/lib/view/{viewer_page,show_copy}.dart`, `gui/lib/term/open_file.dart`, `gui/lib/ui/main_state.dart`

**Interfaces:**
- Consumes: `FilesApi.list/get`, `TermFile.own`, `HubClient.replyTerm(id, term, {seq, text, enter})`, `TermRow.ps/shell/reply`.
- Produces: `abstract class Beside { Future<({TermFile? card, TermFile? toc})> look(); Future<String> fetch(TermFile f); String? whyNotAsk(); Future<void> askForCard(); }` (`fetch` gives the path of the copy; `whyNotAsk` null: it can be asked); `ViewFile.beside` (null: no session to ask); `String cardRequest(String source)`.

- [ ] **Step 1: Failing tests.** `look`: an item `/d/rapp/files/cards/t/a.md.card.md` with `own` is the card of `/t/a.md`, not that of `/x/t/a.md`, and not without `own`; the Windows form `C:\\t\\a.md` ↔ `…\\files\\cards\\C\\t\\a.md.card.md`. The page: the text shows before `look` answers, and when it fails nothing is said; with a card 「卡片」, a tap shows it in a sheet drawn as Markdown; with a toc 「大纲」 shows it, and a `#标题` in it jumps in the document and closes the sheet; a companion older than the document (modification times of the copies) says 「文档后来改过」; no card on a Markdown file with `beside`: 「生成卡片」. `whyNotAsk`: `ps == null` or `shell != false` or `!reply` → 「那个会话里没有能写卡片的 AI 工具」; `ps.state == 'blocked'` → 「它在等你回答，先去回答」; session gone → 「那个会话已经结束」. `askForCard` sends once, with the row's `seq` and `enter: true`; a refusal (`changed`, `typed`) says 「那个会话正忙，等一下再试」. After it: 「已经请它写了，写好会出现在这里」; `look` every 5 s, 3 minutes at most; the card appears by itself; closing the page ends it; nothing in time: 「还没有写好，可以去那个会话看看」. `cardRequest`: one line, the path in single quotes with `'` as `'\\''`, control characters refused (then `whyNotAsk` says 「这个文件名没法写进命令」).
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** `cardRequest` is: `请给 <路径> 写一张卡片：第一行写结论，全文不超过 100 字、6 行。写好后把卡片内容从标准输入传给这条命令：rapp res card <路径>`. The page's bar must still fit at 320 wide: 「卡片」 or 「生成卡片」 stands in a row of its own under the bar.
- [ ] **Step 4: Run `flutter analyze`, the view, opener and phone tests, then the whole `flutter test`.**
- [ ] **Step 5: Commit** `feat(view): 查看页有卡片和大纲，没有卡片可以请那个会话写`

### After the tasks

- [ ] `tasks/todo.md`: section 「会话资源第 4 段」 with the real-machine checks of spec §10 part 4.
- [ ] Whole-branch review, full gate, merge into local `main`.
