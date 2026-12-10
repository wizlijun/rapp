# 会话历史第 2 段：验收问题修复报告（未完成，WIP 暂停）

状态：协调方要求暂停（额度），停在测试辅助代码阶段。没有改任何产品代码，没有跑过任何 cargo 命令。

## 已做

- 提交了验收记录 docs/superpowers/measurements/2026-12-10-rapp-session-history-p2-acceptance.md。
- rust/term/tests/common/fake.rs：
  - fake()/fake_bin/fake_bin_waits/fake_claude 收到 `/rename <名字>` 时在屏上打 `renamed to <名字>`（模拟 claude、codex 的改名确认）。
  - 新增 fake_bin_unrenamed（收到 /rename 不显示确认）。
  - 新增 fake_codex_keys：raw 模式、开 bracketed paste（ESC[?2004h），每次 dd 读一块；整块里有 \r 以外的内容就当粘贴进框（\r 变换行，不执行），只有单独到来的 \r 才执行。
  - 这些改动还没编译过。

## 查清的原因（还没改代码）

1. codex /rename 没生效：park.rs 的 send_tag 直接写 `/rename rapp-<编号>\r` 一块，不包 bracketed paste；而 rapp term send 走 reply::bytes()，在程序开了 bracketed paste 时把文字包在 ESC[200~…ESC[201~ 里。codex 把一串快速到来的普通按键当粘贴，回车成了换行。settle 只等安静 300ms，不看是否生效。
   打算：文字走 reply::bytes(Some(text), false, &[], modes)（和 send 同样的包法），隔约 200ms 再单独送 \r（不 hear，免得记成 keys 让把手作废；中间有人打字就不按回车、不记 tag）；送前记下屏上含 `rapp-<编号>` 的行，之后等屏上出现新的含标签、不含 /rename 的行并且安静、非 working；3 秒内没看到就把 shared.convo.known 置空（tap.sync 后），接回走 latest。规格 §12 记 D54。
2. env 前缀丢失：saved::clean_cmd 用 strip_assignments 去掉了前面的 env 和 VAR=val（快照 cmd 就没了）。打算：前缀里没有密钥就整条保留，前缀有密钥才照旧去掉前缀。saved.rs 测试 "env FOO=x ls -l"、"A=x\ y B=..." 的期望要改。
3. pin/split_convo/asked/rewrite/by_handle 只看第一个词。打算：resume.rs 加一个找程序词位置的函数，跳过 env（遇到 env 的 - 选项就放弃）和 NAME=value，编号插在程序名后面，前缀原样保留。
4. park 回 ok 时 holder 还在（socket 在 drop(bound) 才删）。打算：serve/commands.rs park_cmd 成功后轮询 endpoint 文件不存在或 pid 不在，最多 6 秒，再回 ok。
5. 打算：hist::Line::Resume 加 cmd 字段 = fill.text 经 split_convo → clean_cmd → mask（不含对话编号）；cli show 的 resume 行显示 convo=… 和命令。

## 还没写的测试（计划）

- tests/park.rs：用 fake_codex_keys 收起，log 里要有 /rename 且门牌 tag；用 fake_bin_unrenamed 收起，门牌 convo 为 None。park.rs 单元测试：判断改名生效的纯函数。
- resume.rs 单元测试：FOO=1 claude --session-id U、env X=1 opencode 的 pin/split_convo/asked/prefill/fill。
- saved.rs：clean_cmd 保留干净的前缀。
- tests/serve.rs：open `env RAPP_X=1 claude --model haiku` → 带编号、park、resume 预填带 env、时间线 resume 行 cmd；park 回 ok 后立刻 resume 成功。
- cli/tests/term.rs：show 的 resume 行带 convo 和命令。
- tasks/todo.md 记「没有调用方时对开着的终端 resume 先回 live」；规格 §12 加 D54 起的条目。

## RED/GREEN

都没跑。
