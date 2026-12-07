# 连接串 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 被控端复制一整串，控制端粘贴一次就加好并连上这台设备。

**Architecture:** 编码、解码只在 `rapp-wire`。服务经本机接口给出串，`rapp connect` 和「本机」页取用；hub 收整串，先并发探地址，再逐个走现有的 `add_host_now`，最后试自己的中继。界面不碰加密。

**Tech Stack:** Rust（ring、data-encoding、serde_json、quinn、tokio）、Flutter。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-connect-string-design.md`

## Global Constraints

- 前缀 `rapp-connect:`，后面是小写 base32，不带填充。AES-256-GCM，钥匙 = HKDF-SHA256(盐, `rapp connect/1`)，前缀和头部算附加数据。
- 地址最多 8 个。串里不带中继和 key。
- 不改设备之间的协议和版本号；粘贴不碰控制端的中继和 key。
- 串和密码不进日志、不进错误信息；`Connect` 不实现 `Debug`。
- 界面文案照规格 §4 逐字用。
- 不加新依赖；不改版本号。

## Review Focus

1. 串后面紧跟别的字（“rapp-connect:… thanks”）：照样认出来 → Task 1，头部带长度。
2. 密码已经改过、设备有两个可达地址：只错一次，不把被控端的防猜锁推近 → Task 3。
3. 剪贴板里是很大的一段普通文字：不送进 hub，直接说没有连接串 → Task 4。
4. 服务比界面旧（刚升级、还没重启）：点「复制连接串」给出升级提示，不是英文错误 → Task 4。
5. 控制端有自己的中继和 key：粘贴后 `service.json` 一个字节不变 → Task 3。

---

### Task 1: 编码和解码

**Files:** Create `rust/wire/src/connect.rs`；Modify `rust/wire/src/lib.rs`

**Interfaces — Produces:**
- `pub struct Connect { pub name: String, pub id: String, pub addrs: Vec<SocketAddr>, pub password: String }`
- `Connect::encode(&self) -> String`，`Connect::decode(text: &str) -> Result<Connect, ConnectError>`
- `pub enum ConnectError { Missing, Incomplete, TooNew }`，Display 依次为 `no connect string`、`connect string incomplete`、`connect string too new`
- `PREFIX = "rapp-connect:"`，`MAX_ADDRS = 8`

字节：版本 1（1）｜密文加校验的长度（2，大端）｜盐（16）｜密文｜校验（16）。明文是 JSON `{"n","i","a","p"}`。每个盐只用一次，所以 nonce 全零。

- [ ] 先写测试：往返；固定盐 `[7;16]` 的样本；串里没有密码和 ID 的明文；同一内容两次编码不同；大写、换行、零宽空格、前后带字都能解；截断每一种长度都是 `Incomplete`；逐字符改一个都不成功；版本 2 是 `TooNew`；没有前缀是 `Missing`；第 9 个地址被丢掉；ID 不合法是 `Incomplete`。
- [ ] `cargo test -p rapp-wire connect` 失败 → 实现 → 通过 → 提交。

### Task 2: 服务和命令行给出串

**Files:** Modify `rust/service/src/ipc.rs`、`rust/cli/src/args.rs`、`rust/cli/src/main.rs`；Test `rust/testkit/tests/connect.rs`

**Interfaces — Produces:** 本机接口 `{"cmd":"connect"}` → `{"ok":true,"text":"rapp-connect:…"}`；`Cmd::Connect`。

- [ ] 测试：`connect` 的串解出来和 `status` 的名字、ID、密码、端口一致；改密码后新串带新密码；`service.log` 里没有串也没有密码；`rapp connect x` 报“多写了：x”。
- [ ] 实现。命令行把串打到标准输出，提醒打到标准错误，方便管道。通过后提交。

### Task 3: hub 收串并连接

**Files:** Modify `rust/hub/src/link.rs`、`rust/hub/src/lib.rs`；Test `rust/testkit/tests/connect.rs`

**Interfaces — Produces:**
- `{"cmd":"read_connect","text"}` → `{"event":"connect_read","id","name"}`，不连网
- `{"cmd":"add_connect","text"}` → 和 `add_host` 一样的 `host_added`；都连不上时错误 `connect unreachable`；密码不对时错误以 `bad password` 结尾

地址并发做 QUIC 握手，各等 1.5 秒；先应答的先走 `add_host_now`，成功就结束，密码不对也结束，别的失败看下一个。都不行且自己设了中继，再 `add_by_id`。

- [ ] 测试：没有 key；另一把 key，且 `service.json` 不变；第一个地址不通；密码改过时两个地址只错一次；重复添加只有一台；局域网不通时走共同的中继；都不通是 `connect unreachable`；`hub.log` 里没有串和密码。
- [ ] 失败 → 实现 → 通过 → 提交。

### Task 4: 界面

**Files:** Create `gui/lib/connect_text.dart`；Modify `gui/lib/service_client.dart`、`gui/lib/hub_client.dart`、`gui/lib/pages/local_section.dart`、`gui/lib/ui/add_device_form.dart`；Test 对应的四个测试文件

**Interfaces — Produces:** `String? connectText(String? s)`（去空白后从前缀截起，最多 4096 字；没有就 null）；`ServiceMonitor.connectString() → Future<String?>`（null：服务太旧）；`HubClient.readConnect`、`HubClient.addConnect`；控件 key `copy-connect`、`paste-connect`。

- [ ] 测试：规格 §4 的每一句提示；粘进 ID 格也连；大段普通文字不发给 hub；服务太旧时的提示；忙的时候不能再点。
- [ ] 失败 → 实现 → `flutter analyze` 和这几个测试通过 → 提交。

### Task 5: 文档、开通脚本、门禁、合并

**Files:** Modify `README.md`、`README.zh-CN.md`、`tasks/todo.md`；Add `scripts/probe-second-account/`

- [ ] README 多账户技巧加一条；待办写规格 §9 的实机检查；开通脚本的 `show` 在服务运行时以那个账户的身份跑 `rapp-cli connect`，打印连接串。
- [ ] 全部门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。
- [ ] 整个分支做一次独立评审，修掉真问题；合并 main 到分支，再按 CLAUDE.md 合并到本机 main。
