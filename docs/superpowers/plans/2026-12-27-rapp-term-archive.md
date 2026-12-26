# 终端记录归档 实施计划

规格：`docs/superpowers/specs/2026-12-27-rapp-term-archive-design.md`。分支 `feat/term-archive`。每一步先写测试再写代码，一步一提交。

## 任务 1：`pty/archive.rs` 读写归档

- 依赖：`rust/term/Cargo.toml` 加 `flate2 = "1"`。
- `put(term_dir, &Snapshot)`：门牌 + 时间线压成 `archive/<编号>.jsonl.gz`，临时文件写完同步再改名；0600。
- `head(term_dir, key) -> Loaded`：只解第一行，拿门牌。
- `open(term_dir, key) -> (Snapshot, Vec<u8>)`：门牌和整份时间线（最多 `hist::MAX_LOG` + 4 MB）。
- `take(term_dir, key)`：解回 `hist/`、`saved/`，再删归档。`hist/` 里已有非空的时间线就不解，报错。
- `remove`、`list`（编号、大小、时间）、`trim(term_dir, max)`：超了按时间删最旧的。
- 测试：往返一致；坏文件、别的编号的文件当作坏的；`take` 后文件到位、归档没了；`trim` 删最旧的。

## 任务 2：`hist` 翻页能翻内存里的时间线

- 把 `page_with_starts` 里解析那一段拆成对一段字节的函数，加 `page_in(data, from, max)`。
- 测试：同一份内容，文件翻页和内存翻页每一页都一样（含 from 在行中间、超长行、最后一页）。

## 任务 3：`Index` 挪进归档、列出归档

- `Snapshot` 加 `#[serde(skip)] archived: bool`。
- `tidy`：超过 5000 份时 `archive_past`（一次最多 50 份），挪不成就 `stuck`；挪了以后或 10 分钟一次 `archive::trim`。
- `ended()`：加上归档里的（读第一行，按文件时间大小缓存），门牌在的以门牌为准，合起来按结束时间排。
- `delete`：归档的一起删。
- 改原来「超过 5000 删最旧的」的两个测试：现在是挪进归档，门牌、时间线都在归档里。
- 测试：挪不进（归档目录是个文件）就一份都不删；一次最多 50 份；列表里有归档的；删。

## 任务 4：命令层

- `read_record`：没有门牌和时间线时读归档，翻页用 `page_in`；`tail_from` 同理；回答里的 `snap` 带 `archived`。
- `ended_key`：归档里有也算。`resume_cmd`、`resume`：门牌从归档读；`resume_key` 在登记「恢复中」之后 `archive::take`。
- `ended_row`、`peer_row` 带 `archived`；`hist` 回答带 `archive` 份数、大小、上限。
- 测试（`serve.rs` 的测试里）：show、按名字找、record_for_peer、resume 都认归档的。

## 任务 5：CLI

- `rapp term hist`：归档用了八成以上多打一行提醒；`show` 的「结束」后面加「（在归档里）」。
- 测试：两处文字。

## 任务 6：全量和交付

- `cargo test -p rapp-term -p rapp-cli`、`cargo clippy --workspace --all-targets -- -D warnings`。
- git bundle 到 `/Users/bruce/rapp/agent/250068177/crew/term-archive-win/`，写 README 和 sha256。
- 报告 `/Users/bruce/rapp/agent/250068177/crew/term-archive-report.md`。
