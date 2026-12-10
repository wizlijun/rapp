# 卡片说人话 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every card that asks the person to approve something leads with one plain sentence rApp writes (who, what, which project, the danger), then 「Host 说」 with the Host's reasons, with the raw command folded under 「看命令」; and the Host's skills make every message it sends a person read the same way.

**Architecture:** rapp-term builds the headline from the gate's own classification (a new pure module `gate/words.rs`) and puts it in `ps.msg`, which every surface already shows, and in the window line. `CardView` gains `host` and `plain` so the app can label 「Host 说」 and tell a new headline from an old serve's 「X 要在 Y 里运行」. The app folds the command behind a shared `CommandFold` widget. The Host's skills carry the writing rules.

**Tech Stack:** Rust (rapp-term, rapp-cli), Dart/Flutter (gui), Markdown skills.

**Spec:** `docs/superpowers/specs/2026-12-11-rapp-card-plain-words-design.md`

## Global Constraints

- Headline form: `<谁>要[在 <项目>里]<做什么>[，<危险半句>]`; at most 40 characters; cut objects first, then the project, never the danger half.
- 谁: `Host` when the caller is the Host Agent terminal, else the caller's terminal name.
- Unknown (a `Verdict::Literal`, or no table row for a kind): `<谁>要在 <项目>里运行一条认不出的命令，先看命令再答`; never a guess, never the Host's note in its place.
- Danger half, always-asked: Delete 「删了找不回来」, Money 「会花钱」, Publish 「会以你的名义发出去」, Security 「会改安全设置」.
- Danger half, other can't-undo (same words as `gui/lib/phone/reply_table.dart` `_risky`): `rm`/`git clean`/`git reset --hard` 「删了找不回来」, `git push` 「推上去收不回来」, `npm publish`/`cargo publish` 「发布出去就收不回来」, `gh pr merge` 「合并以后要另做一次才能撤」, `gh release` 「发布了别人马上能看到」, a `curl` that sends data 「请求发出去就收不回来」.
- No danger: no danger half, and never words like 「安全」.
- Tone (spec §语气): no 「操作」「进行」「目标为」「为了确保」「请」「相关」; no pleasantries; facts (paths, names, numbers) copied as they are.
- 「Host 说：「<note>」」 under the headline; no note → 「Host 没说为什么」 in the muted colour; a note longer than 120 characters is cut.
- Window: `rApp：<headline> · <command> —— 按 y 允许这一次，按 n 拒绝`; a command that does not fit (or has a line break) gives `rApp：<headline> —— 按 n 拒绝，到手机或电脑「需要你」里看全文再答` and n only.
- An old serve's card (`plain` absent) shows as today: command unfolded, old lines.
- `nice -n 19`, `CARGO_BUILD_JOBS=2`; commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A line with several segments (`cd x && rm -rf build`): the headline names the segment that matters (the riskiest, else the first that is not `cd`), not `cd`. Test in Task 1.
2. A target directory outside any git repo, or none at all: the project falls back to the last path part, or is left out; never panics on `/`. Test in Task 1.
3. A headline over 40 characters with many file names: objects cut to 「等 N 个」, the danger half survives. Test in Task 1.
4. A card from an old device (no `plain`) on a new app: shown as today, nothing folded. Test in Task 3.
5. A literal command: 「看命令」 open by default on phone and desktop. Test in Task 3.

---

### Task 1: The headline (rapp-term `gate/words.rs`)

**Files:**
- Create: `rust/term/src/gate/words.rs`
- Modify: `rust/term/src/gate/mod.rs` (`pub mod words;`, re-export `headline`)

**Interfaces:**
- Produces: `pub struct Who<'a> { pub name: &'a str, pub host: bool }`; `pub fn project_of(cwd: Option<&Path>) -> Option<String>` (the name of the directory holding `.git` above or at `cwd`, else the last part of `cwd`, else None; `/` gives None); `pub fn headline(who: &Who, project: Option<&str>, line: &str, verdict: &Verdict) -> String`.

- [ ] **Step 1: Write the failing tests** in `words.rs`, table-driven:

```rust
// (line, verdict, expected) with who = Host, project = Some("rapp")
("rm -rf rust/target", Kinds(["rm"]), "Host 要在 rapp 里删 rust/target，删了找不回来"),
("git push origin main", Kinds(["git push"]), "Host 要在 rapp 里把改动推到 origin，推上去收不回来"),
("git commit -m x", Kinds(["git commit"]), "Host 要在 rapp 里提交改动"),
("npm install", Kinds(["npm install"]), "Host 要在 rapp 里装依赖"),
("ls -la && git status", Kinds(["ls","git status"]), "Host 要在 rapp 里看看文件和状态"),
("cd sub && rm -rf build", Kinds(["cd","rm"]), "Host 要在 rapp 里删 build，删了找不回来"),
("rm a b c d e", Kinds(["rm"]), "Host 要在 rapp 里删 a、b 等 5 个，删了找不回来"),
("rm -rf /", Never(Delete), "Host 要在 rapp 里删 /，删了找不回来"),
("curl -X POST https://api.example.com/x", Kinds(["curl"]), "Host 要在 rapp 里往 api.example.com 发请求，请求发出去就收不回来"),
("claude", Kinds(["claude"]), "Host 要在 rapp 里开一个 Claude Code"),
("echo $(date)", literal, "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
("frobnicate --x", Kinds(["frobnicate"]), "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
```

Plus: `headline` with `Who { name: "acc-1", host: false }` starts `acc-1 要`; project `None` drops 「在 … 里」; every Never variant's danger half (4 rows); a 60-file `rm` stays ≤ 40 chars and ends 「删了找不回来」; `project_of` for a dir inside a temp git repo, a dir outside, `/`, and None.

- [ ] **Step 2: Run** `cd rust && nice -n 19 cargo test -p rapp-term gate::words` — FAIL (not defined).
- [ ] **Step 3: Implement.** One `const` table of `(kind prefix, what-to-say)` for 「做什么」 (rm/rmdir/unlink 删, git push/commit/clean/reset --hard, npm|pip|cargo|pnpm|yarn install|add 装依赖, curl, claude/codex/opencode/agy 开一个 …, read-only kinds 「看看文件和状态」, write kinds 改) and one for the danger halves (Global Constraints, verbatim). Pick the segment: the first with a danger half, else the first whose kind is not `cd`. Objects: words after the program that are not options, as written; more than 2 → 「a、b 等 N 个」. Use `split::lex` for segments and `kind::kind_of` for kinds. Length cut per Global Constraints.
- [ ] **Step 4: Run** the same command — PASS. `cargo clippy -p rapp-term -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(term): 卡片标题按规则说人话（gate/words）`.

### Task 2: Cards and windows use it (rapp-term serve, rapp-cli)

**Files:**
- Modify: `rust/term/src/serve/gate.rs` (`Card` gains `caller_host: bool`; `ps()` msg = headline; `window_line` per Global Constraints; `CardView` gains `host: bool` and `plain: bool`, both `#[serde(default, skip_serializing_if = "is_false")]`)
- Modify: `rust/term/src/serve/commands/gated.rs` (set `caller_host` where both `Card`s are built, from `is_host` on the caller's status; `open` takes a note)
- Modify: `rust/cli/src/term.rs` (`("open", "--note")`, same checks as send; sent as `note`)
- Test: the `window_line_text` test and the `ps` tests in `gate.rs`; `rust/cli/src/term.rs` arg tests

**Interfaces:**
- Consumes: `gate::words::{headline, project_of, Who}`.
- Produces: `Ps.msg` is the headline; `CardView { …, host, plain: true }`; `rapp term open … --note '<why>'`.

- [ ] **Step 1: Update the tests first.** `window_line_text` expects `rApp：Host 要看看文件和状态 · cat /etc/hosts —— 按 y 允许这一次，按 n 拒绝（手机、电脑「需要你」里也能答）` (project None in the fixture) and, for `rm -rf /`, `rApp：Host 要删 /，删了找不回来 · rm -rf / —— …`; a 30-column window gives the n-only line starting `rApp：Host 要`. A `ps()` test: msg equals the headline; `view()` has `host == true`, `plain == true`. CLI: `open x --note 为什么 -- claude` parses the note; an empty note errors like send.
- [ ] **Step 2: Run** `nice -n 19 cargo test -p rapp-term serve::gate` and `-p rapp-cli term` — FAIL.
- [ ] **Step 3: Implement.** The project comes from `project_of(target.cwd)`. Keep `MSG_CHARS` as is. The open card's note goes in `Card.note` (cut at `NOTE_MAX`).
- [ ] **Step 4: Run** both, then `nice -n 19 cargo test -p rapp-testkit --test term_cmds_far --test trust_audit` (they match card text) and fix expected strings there. Clippy clean.
- [ ] **Step 5: Commit** `feat(term): 卡片和终端窗口用说人话的标题；open 也能带 --note`.

### Task 3: The app shows it (gui)

**Files:**
- Create: `gui/lib/ui/command_fold.dart` (`CommandFold({required String command, bool open = false, List<String> more = const []})`: a 「看命令 ▾」 row that opens to the command in mono plus `more` lines)
- Modify: `gui/lib/hub_client.dart` (`TermCard` gains `host`, `plain`)
- Modify: `gui/lib/phone/reply_model.dart` `_rapp`, `gui/lib/phone/reply_card.dart`, `gui/lib/ui/needs_you.dart`, `gui/lib/ui/rapp_card.dart` (`rappCardLines`, `RappCardPanel`), `gui/lib/ui/main_state.dart` `_termNeedText`
- Test: `gui/test/phone/reply_model_test.dart` (or the file that covers `_rapp`), `gui/test/needs_you_answer_test.dart`, a new `gui/test/command_fold_test.dart`

**Interfaces:**
- Consumes: `card.host`, `card.plain`, `ps.msg` (headline), `ps.ask.text` (command), `card.note`.
- Produces: `CardReply` gains `fold` (`({String command, bool open, List<String> more})?`) used instead of `quote` when `plain` is true; `hostSays(TermCard c) -> String` → `Host 说：「…」` / `Host 没说为什么` / `<by> 说：「…」`.

- [ ] **Step 1: Write the failing tests.** A plain card: `reply.plain == ps.msg`, `reply.quote == null`, `reply.fold!.command` is the command, `fold.open` false; `fold.more` has 「目录：…」 and 「种类：…」; note line is `Host 说：「磁盘只剩 3G…」`; no note → `Host 没说为什么`; a `lit:` kind → `fold.open` true; a 130-char note is cut to 120 plus 「…」. An old card (`plain` absent): unchanged from today (quote set, `fold` null). Desktop: the 需要你 row text is the headline for a plain card and today's 「X 想在 … 运行 … · 要你允许」 for an old one; tapping 「看命令」 shows the command (widget test).
- [ ] **Step 2: Run** `cd gui && ~/development/flutter/bin/flutter test <those files>` — FAIL.
- [ ] **Step 3: Implement.** Risk stripe and the two-tap allow for always-asked stay as they are. Answer buttons unchanged.
- [ ] **Step 4: Run** the tests — PASS; `flutter analyze` clean; `flutter test test/phone test/needs_you_answer_test.dart test/rapp_card_test.dart` (whichever exist) PASS.
- [ ] **Step 5: Commit** `feat(gui): 卡片先说人话，命令收进「看命令」，标出 Host 说的话`.

### Task 4: Same words for the agents' own prompts (gui `reply_table.dart`)

**Files:**
- Modify: `gui/lib/phone/reply_table.dart` (`_plain`, `_risky`, `plainWordsForTool`)
- Test: `gui/test/phone/reply_table_test.dart` (existing or new)

- [ ] **Step 1: Test** that `riskOf` gives the Global Constraints danger halves verbatim for rm, git push, npm publish, gh pr merge, gh release, curl POST, and that `plainWords` uses the same verbs as Task 1 (`rm` → 「想删文件」 stays; `git push` → 「想把改动推到远端」 stays). Change only phrases that differ from Task 1's table; list each change in the commit message.
- [ ] **Step 2–4:** fail, change, pass; analyze clean.
- [ ] **Step 5: Commit** `refactor(gui): 工具确认框的白话和卡片用同一套说法`.

### Task 5: The Host writes to people the same way (skills, rules, spec)

**Files:**
- Modify: `integrations/host/rapp-host-dispatch.md`, `integrations/host/rapp-host-patrol.md`
- Modify: `CLAUDE.md` §「写给用户看的文字」 (add: in-app strings rApp shows a person, such as cards, notices and component reasons, follow the same rule)
- Modify: `docs/superpowers/specs/2026-12-11-rapp-card-plain-words-design.md` (new §「所有给人的消息」, see below)

- [ ] **Step 1:** Add a section 「写给东家的话」 to both skills, covering every message the Host sends a person (`--note` on cards, 等你定, `rapp res add` summaries, status lines): the /bro rule in one sentence; the unslop items from spec §语气; 「先说结论」; the three sentences for `--note` (为什么做；不做会怎样；建议允许还是拒绝，每句不超过 25 字); two 「不要 / 要」 pairs. Make `rapp term open` examples carry `--note`.
- [ ] **Step 2:** Spec §「所有给人的消息」: the user's rule (2026-12-11): every message to a person gets this layer. Done here: cards; the Host's own messages through its skills; rApp's in-app strings through CLAUDE.md. Next, separate short design: inventory the other channels (notifications, component reasons, 等你定 rows, the agents' last-message lines on phone cards) and decide whether free agent text gets a /bro restatement through the local LLM gateway.
- [ ] **Step 3:** Commit `docs: Host 写给人的话按 /bro 和 unslop；规则扩到所有给人的消息`.

### Task 6: Gate, todo, merge

- [ ] **Step 1:** `cd rust && CARGO_BUILD_JOBS=2 nice -n 19 cargo test -p rapp-term -p rapp-cli`, the testkit tests from Task 2, `cargo clippy --workspace -- -D warnings`; `flutter analyze` and the Task 3–4 tests. All pass.
- [ ] **Step 2:** `tasks/todo.md`: a section 「卡片说人话」 with spec checks 1–5, and 「Host 目录里两份 skill 要重新复制」.
- [ ] **Step 3:** `git merge main` into the branch, check `git diff --name-only --diff-filter=U` is empty, re-run Step 1's Rust tests if main brought Rust changes; on main `git merge --no-ff feat/card-plain-words -m "merge: 卡片说人话（feat/card-plain-words）"`.
