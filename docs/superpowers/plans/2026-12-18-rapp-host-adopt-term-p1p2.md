# 接管终端第 1、2 段实施计划（SF-261218-03）

- 规格：`docs/superpowers/specs/2026-12-18-rapp-host-adopt-term-design.md`（第二稿，e4af54c80）
- 分支：`feat/host-adopt-term`（已合本机 main 6b1e4e1ad）
- 合并：第 1、2 段都做完、测完，一次 `merge --no-ff` 合进本机 main（规格 §4，M5）
- 门禁：改到的 Rust 包 `cargo test -p …`、`cargo clippy --workspace --all-targets -- -D warnings`；没动 gui
- 测试都加 `nice -n 19`，一次只跑一组；不在真 rApp 上 adopt / release

## 实现上定下的几件事（规格留给实现定的）

1. 「Host 的人」的 Rust 函数放在 `rapp-patrol`（新模块 `people`），rapp-term 加依赖 rapp-patrol（它只依赖 serde、chrono 这些，没有环）。共用样例放 `rust/patrol/testdata/host_people.json`，第 3 段 Dart 读同一个文件。
2. 「Host 在岗」= serve 有 Host 标记（`mark_host`）。组件只在巡检开着时标（`plan.rs:183`），所以 serve 里查 `host` 有没有值就够，`no host` 在 serve 判。
3. 来源按进程认：服务把 IPC 对端的 pid 作为 `caller_pid` 交给 serve，serve 用 `run_in` 找它在哪个终端里；不信 `RAPP_TERM`。界面（hub 的 `adopt_term`，`via: app` 且不是 guest）带 `person: true`。
4. 等东家点头的卡：照「取消外部风险」的卡（`risk_off_card`），挂在要交的终端上，`ask.key = "adopt:on"`、按钮「允许交」；东家点「允许交」时在 `answer_card_at` 里就交（和取消外部风险一样，命令那边不在等也算数），交的时候照样数名额。
5. 回答码：`no host`（退出码 1，同 host send）；`adopt full`（3，同 term open 满了）；`cannot adopt` + `why`（2，各一句话）；`crew`（6，Host 的人自己收回）；`waiting`（7）；`denied`（6）；guest → `only person`（6）。已经是这个状态照成功答，`changed: false`。
6. 去掉一条的规则（§2.1.1 第 2 条）写成一个纯函数：记录文件在、没 `cleared`、`end` 没有或是 `signal` / `parked` 才留。
7. 名额只数「活着的 + 被带走且还会重开的（没停）」，放起来的不数（§2.1.2）。
8. 开机等 Host：最多 `host_wait`（默认 300 秒；测试用 `RAPP_TERM_HOST_WAIT_MS` 改短）。等的时候行上 `restart_ran: "host"`（第 3 段据此写「等 Host 上岗再接着跑」），比规格多一个值。
9. 巡检要的额外信息放在 `told`（`rapp term ls --json`）的顶层：`stopped`（停了的重开集合成员，带 `adopted`）、`adopt_bad`（名单文件坏了被改名的时间）。巡检从同一个回答里读。

## 第 1 段：名单、共用判断和命令

### 1.1 「Host 的人」共用判断
- 做：`rust/patrol/src/people.rs`：`Node { id, by_dev, by_term, host_agent, adopted, dead }`、`host_people(dev, rows, old) -> BTreeMap<id, Whose>`（`Whose::Host` / `Whose::Adopted`：沿路先碰到 adopted 就是 Adopted）；`testdata/host_people.json` 样例：Host 开的、隔两层、接管的、接管的开的、Host 死了、链离开设备、绕圈、上一轮的行、没有 Host。
- 验收：`cargo test -p rapp-patrol people` 样例全过。

### 1.2 `adopt.json`
- 做：`rust/term/src/serve/adopt.rs`：`load`（读不出来改名 `adopt.json.bad`、返回坏了的时间）、`save`（临时文件再改名）、`keeps(snapshot)` 去掉规则、`MAX_ADOPTED = 8`。
- 验收：单元测试：存了能读回；写坏 → `.bad` 在、原文件没了、返回 bad；`keeps` 对 ended / exited / cleared / 没记录 → 去掉，parked / signal / 活着 → 留。

### 1.3 serve：`adopt` 请求
- 做：`Req::Adopt(AdoptReq { term, off, person, caller_pid, here, hold, look })`；`adopt_cmd`：
  - adopt：Host 没标 → `no host`；目标是 Host、「Host 的人」、外部风险、链上有别的设备、没有 key → `cannot adopt`（`why` = host / crew / risk / far / old）；来源（`caller_pid` → `run_in`）不在任何终端、或 `person` → 直接交；来源在终端里 → 卡（来源是 Host 或 Host 的人时写「Host 想要接管 …」）；在 `opening` 锁里数名额、写名单。
  - release：`person`、不在终端里、Host、不是「Host 的人」的终端 → 直接收回；来源是 Host 的人 → `crew`。
  - `look`：接管名单里每个的 id、名字、alive / parked / restorable / stopped / restarted。
  - 列表行 `adopted`（list、watch、told）；`HostRow.adopt = true`；`set_risk(on)` 顺手去掉接管；每次 `restart_round` 和改名单时按 1.2 的规则清名单，变了写盘、发 rescan。
- 验收（`rust/term/tests/serve.rs`，假终端）：
  - 不在终端里 adopt 人开的终端 → ok，told 行 `adopted: true`，by 不变；serve 重启后还在。
  - 从人开的终端里 adopt → `waiting`，名单里没有；人答「允许交」后有；拒绝 → 没有；从 Host 终端 adopt → `waiting`，卡上「Host 想要接管」；Host 终端去答这张卡 → `only person`。
  - Host release → ok；接管的终端、Host 开的小弟自己 release → `crew`。
  - Host 对接管的终端 end / park / keep / `send --answer` → `not own`。
  - adopt Host、Host 的人、外部风险、别的设备开的、没 key 的老窗口、结束了的 → 各自拒绝；Host 没标 → `no host`。
  - 8 个活着的 → 第 9 个 `adopt full`；退出一个（`end` 记 ended）后名单里没了，第 9 个能交；放起来的留在名单、不占名额；两个并发 adopt 在上限边上只成一个。
  - 接管的被标外部风险 → 名单里没了。
  - 坏的 `adopt.json` → 改名 `.bad`、有日志行。

### 1.4 服务和协议
- 做：IPC `host_adopt { term, off, hold, look }`（按 IPC 对端进程带 `caller_pid`，走 `term::local_watched`，等 `hold`）；协议 `Op::AdoptTerm { term, off, via }`（`via: app` 且不是 guest → `person`；guest → `only person`）；转给别的设备的 `ROW` 补 `keep`、`adopted`、`restarted`、`restart_ran`。
- 验收（`rust/testkit/tests/host_adopt.rs`，真 rapp-cli、服务、rapp-term，测试自己的窗口）：命令行交、收回；从终端里交 → 退出码 7、卡；手机 `adopt_term via app` → 直接成功，`via: cli` → 卡；`term ls --on` 那一行带 `keep`、`adopted`（far.rs 单元测试）。

### 1.5 CLI
- 做：`rapp host adopt <会话>` / `release <会话>`（`--hold`、`--json`）；`term ls` 最后一列「常驻 / 接管 / 常驻,接管 / -」；`host status` 一段「接管的终端」+ JSON `adopted`。
- 验收：parse、出错的话和退出码单元测试；testkit 里 `host status --json` 有 `adopted`、`term ls` 标记列有「接管」。

## 第 2 段：重启恢复和叫醒

### 2.1 要重开的集合
- 做：`Worker::restart_set()` = kept ∪ adopted；五处改用它：`restart_round` 开头、记活着、挑要重开的、`restart_one` 锁里复查、`restart.retain` / `Book::stopped` / `stopped_rows`。
- 验收：接管的终端被杀掉 holder、serve 重启 → 回来，id、名字、目录一样，`adopted` 还在；没接管没常驻的不回来；给别的终端改常驻标 → 接管终端的 `restart.json` 次数不清零；10 分钟断 4 次 → 停，本机一行 `stopped` 有它；人 end、park、release 后的不回来；放起来的 resume 后仍是接管的。

### 2.2 过门禁
- 做：`restart_run` 里接管的：Host 标着 → `host = true`；没标 → 等最多 `host_wait`，等到了按 Host 的算，等不到按不是 Host 的出卡；行上 `restart_ran`：`convo` / `shell` / `waiting` / `host`。
- 验收：Host 标着、trust 放开的命令 → 自动敲进去，审计 `via: restart`、`host: true`；Host 没标 → 出卡、不跑；Host 在等的时间里标上 → 按 Host 的判断；等不到 → 出卡；对话拿不准 → 只开 shell，`restart_ran: "shell"`。

### 2.3 巡检
- 做：巡检用共用判断（Row 加 `adopted`、`risk`、`restart_ran`，设备 id 从回答的 `device` 来）；接管的人 blocked 留给东家、不叫醒 Host；做完 / 出错 / 没开起来 →「东家交给你的终端 X …」；重开只开了 shell、在等东家点头、停了、被标外部风险已还回、名单读不出来 → 各一条叫醒。
- 验收（`rapp-patrol` 单元测试）：接管的做完 / 出错 → 叫醒 Host、措辞是「东家交给你的终端」、不进东家汇报；接管的停在不算要人回答的 blocked → 给东家、Host 不收到；它开的终端同样；Host 开的小弟照旧；没有 Host 行 → 照旧给东家；那几种重开、停了、外部风险、坏文件的叫醒各一条。

### 2.4 Host 技能
- 做：`integrations/host/rapp-host-dispatch.md`、`rapp-host-patrol.md` 各加一段；更新 `rust/patrol/src/install.rs` 的 `SHIPPED`。
- 验收：技能指纹测试过。

### 2.5 合并
- 做：全部门禁过 → `git merge main` → 本机 main `merge --no-ff` → 在 main 上重跑新测试；真机步骤写 `tasks/todo.md`；`tasks/small-fixes.md` SF-261218-03 下加进度行。
- 验收：main 上新测试的输出贴进报告。
