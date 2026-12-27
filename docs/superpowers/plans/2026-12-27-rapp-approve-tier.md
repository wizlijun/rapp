# 审批分档（approve-tier）计划

规格：`docs/superpowers/specs/2026-12-27-rapp-approve-tier-design.md`。分支 `feat/approve-tier`。先写测试再写代码，一步一提交。

## 任务 1：规则文件 `rapp_net::approve`

- 新文件 `rust/net/src/approve.rs`：`Rule { id, scope, kind, project, term?, holder?, app?, since, device, text? }`、
  `load(root) -> (Vec<Rule>, Option<why>)`、`add(root, rules)`（同 id 覆盖）、`remove(root, |r| ..) -> Vec<Rule>`（删掉的）。
  `local/approve.json`，旁边 `approve.json.lock` 锁整个读改写，经本进程的临时文件写，权限 0600。
- `Rule::session_id` / `Rule::project_id` 生成 id。
- `audit` 加 `decision::{ALLOWED_SESSION, ALLOWED_PROJECT, ALLOWED_BY_RULE}`、`who::RULE`、`via::APPROVE`。
- 测试：没文件是空、坏文件是空并给原因、加了能读回、同 id 不重复、删按条件、两个线程同时加不丢。

## 任务 2：能不能分档 `gate::tier`

- `words::has_danger(line) -> bool`：任一段命中 `danger`。
- 新文件 `rust/term/src/gate/tier.rs`：`kinds(verdict, ps) -> Option<Vec<String>>`：Never、Literal、trust-dir、
  Bash 行里有撤不回的 → None；否则这一问的各类。`covered(kinds, rules, here) -> Vec<rule id>`：每一类都被盖住才返回用上的规则。
- 测试：底线五条每条一个例子；多类要全盖住；会话规则只认同终端同 holder 同工具；项目规则只认同项目目录。

## 任务 3：人放行（serve）

- `serve/gate.rs`：`ALLOW_SESSION`、`ALLOW_PROJECT`、`is_tier_key`；`service/src/origin.rs` 把它们算作「回答」。
- `Req::Reply` 收到分档键 → `Worker::allow_tier`：核对同一问、能分档、按 allow_keys 答，答上了写规则、记审计；
  不能分档回 `always ask`，问题变了回 `changed`。外部风险终端、Host 终端的项目档不给。
- 列表里给行加 `tier: {"project": <名字>}`（`TermRow.tier`），只在能分档时有。
- 测试（`rust/term/tests/serve.rs`，假 Claude Code 报 `approve Bash: cargo test`）：会话档答了并记规则、危险的回 always ask、
  列表上的 `tier` 有无。

## 任务 4：自动答（serve）

- 每秒一轮（有规则时）：`Worker::approve_round`：清失效会话规则；对盖住的权限问按 allow_keys 答（带 seq），每问只一次，审计 `allowed_by_rule`。
- 测试：放了会话档后再来一问同类自动答；别的类不答；危险的不答；终端回到提示符后会话规则没了；项目规则在同项目另一个终端也答。

## 任务 5：看和撤（service + hub）

- `trust_cmd`：`trust` 回复加 `approve`；新 `Op::SetApprove { id }`（`rapp_net::msg`）→ 删规则 + 审计 `via=approve, decision=closed`。
- `rust/hub/src/trust.rs` 接 `set_approve`。
- 测试：msg 序列化、service 回复带规则、撤掉后文件里没了。

## 任务 6：卡片上的两个按钮（gui）

- `hub_client.dart` `TermRow.tier`；`reply_model.dart` 的 `CardReply.tiers`（两个 `ReplyButton`）；
  `reply_card.dart`、`needs_you.dart` 显示；中英日三种文案。
- 测试：有 tier 才出两个按钮、按键对；有风险不出（设备本来就不给，app 也再挡一道）。

## 任务 7：放行页「审批放行」一节（gui）

- `trust_model.dart`：`ApproveRule`、`TrustView.approve`、本机读 `approve.json`、`TrustSource.revokeApprove`（本机写文件+审计；别的设备走 hub）。
- `trust_page.dart` 加一节，每条「撤掉」。
- 测试：解析、显示、撤掉。

## 任务 8：全量门禁与交付

- `cargo test -p rapp-net -p rapp-term -p rapp-service -p rapp-hub`、`cargo clippy --workspace --all-targets -- -D warnings`、
  `flutter analyze`、`flutter test`。
- git bundle → `/Users/bruce/rapp/agent/250068177/crew/approve-tier-win/`，报告 `approve-tier-report.md`。
