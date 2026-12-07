# rapp emit 说明原因：实现计划

**Goal:** `rapp emit --json` 说明 3 种结果，`--strict` 让没进队列时退出码是 3。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-emit-why-design.md`（方案见任务单，不另等批准）

## Global Constraints

- 只改 `rust/cli/`。服务端不改。不改版本号、`Cargo.lock`。不改 `cfg(windows)` 里的代码。
- emit 的文字只进 IPC 的请求，不打印、不写日志。
- 用户看得到的文字：中文、短句、不讲实现。
- 门禁：`cargo test -p rapp-cli` 全过；`cargo clippy --workspace -- -D warnings` 通过。

### Task 1: why 和 --strict

**Files:**
- Modify: `rust/cli/src/emit.rs`、`rust/cli/src/args.rs`
- Create: `rust/cli/tests/emit.rs`

- [ ] **Step 1: 写失败的测试。** `rust/cli/tests/emit.rs` 像 `rust/cli/tests/update.rs` 那样跑真的 `rapp-cli` 程序（`RAPP_LOCAL` 指到临时目录，写好 `ipc.token` 和 `ports.json`），假服务只要会核对令牌行、读 1 条命令、回 1 行：
  - 端口没有人监听（先绑定再放掉一个端口）→ `--json` 输出正好是 `{"sink":false,"why":"no_service"}`；`--strict` 退出码 3，标准错误正好 1 行且不为空。
  - 服务回 `{"ok":true,"sink":false}` → `{"sink":false,"why":"no_center"}`；`--strict` 退出码 3，标准错误正好 1 行，和上一种的文字不同。
  - 服务回 `{"ok":true,"sink":true}` → `{"sink":true,"why":"queued"}`；`--strict` 退出码 0，标准错误为空。
  - 不带 `--strict` 时 3 种情况退出码都是 0；不带 `--json` 时标准输出为空，也没有标准错误。
  - 每种情况下标准输出和标准错误都不含 emit 的文字。
  - `args.rs` 的 `emit_parses`：`--strict` 解析成 `strict: true`，不写是 `false`；`USAGE` 含 `[--strict]`。
- [ ] **Step 2: 运行，确认失败。** `cargo test -p rapp-cli emit`。Expected: 编译不过或断言失败，原因是没有 `why` 和 `--strict`。
- [ ] **Step 3: 实现。** `Cmd::Emit` 加 `strict: bool`。`emit.rs` 里用一个小的枚举或函数把结果变成 `(sink, why)`，退出码 3 用 `out::exit_code("not_running")` 的同一个数值写成常量。标准错误的 2 句：`no_service` 是“没有送出：连不上这台电脑的 rApp 服务”；`no_center` 是“没有送出：没有中心服务可收”。文件开头的说明同步更新，保留“默认不算失败”的理由。
- [ ] **Step 4: 更新用法说明。** `rapp emit <done|ask|info|clear> "<文字>" [--key 键] [--json] [--strict]`，下一行用括号说明：sink 为 true 是已进发送队列；带 --strict 时没进队列退出码是 3。和 `USAGE` 里别的行对齐。
- [ ] **Step 5: 过门禁，提交。** Expected: 测试全过，clippy 没有警告。提交信息 `feat(cli): rapp emit 说明没送达的原因，可选 --strict`。
