# Host 灵魂矩阵 实现计划

- 日期：2026-12-11。分支 `feat/host-soul`（worktree `.worktrees/host-soul`）。
- 规格：`docs/superpowers/specs/2026-12-10-rapp-host-soul-matrix-design.md`；设置页 §3.4、§3.5、§3.6；档案 P1。
- 原则：只写 SOUL.md 的文字（区块之外一个字节不动）；改了记 `.rapp-host/soul.jsonl`；产品只放原能力，生成的话要短。

## 任务

### T1 `rapp_patrol::soul`（Rust，表 + 读写）
- `GROUPS`：4 组 × 3 条，每条 `key / name / en / lines[5]`（规格 §3 的 60 句）。
- `levels(text)`：读 `<!-- soul:begin` … `<!-- soul:end -->` 里每行末尾的 `<!-- key=N -->`；缺的、不在 1–5 的不算（未设）。
- `block(levels)`：只写设了的条，组里一条都没设就不写组名。
- `apply(text, levels)`：有区块只换区块；没有区块：保留标题行，插入两句说明 + 区块，原正文整段挪到「## 补充」下；空文件出新样板。
- `read(dir)`：用 SOUL.md，没有就用旧名 `脾气.md`；`rev` 是整份的 FNV 标记（没有文件 = 空内容的标记）。
- `set(dir, rev, levels, now)`：查键和档位 → 锁 → 比 `rev`（不同回 Stale + 现状）→ 写临时文件再换上 → 追加 `soul.jsonl` 一行（只记真变了的条）。
- `changes(dir)`、`words(from,to)`（「话少 2→4」）。
- 测试：区块外字节不变（§11.1）；旧文件挪进补充、一字不少（§11.2）；stale 不写；坏键、坏档位拒；没变不写不记；样板 = 12 条第 3 档（§11.5）；Dart 那份表和这份一致（读 `gui/lib/host_soul.dart` 核对每句话）。

### T2 上岗样板
- `integrations/host/docs/SOUL.md` 换成带区块、12 条第 3 档的样子；测试核对它等于 `fresh(全 3)`。

### T3 档案（summary）
- `recent[i].soul`：那天改了什么（「话少 2→4」），同一天多次合并。
- `soul_last` `{date, words}`；`soul_compare` `{date, before, after, missing}`，每段 `{work_h, fill, asks}`：前 7 天 = 改的前一天往前 7 天；后 7 天 = 改的后一天起、只算已经过完的日子；`asks` 数 ASK 文件里日期落在这段的条目（模板写法 `- [ ] 日期 问题`）。
- `rapp host profile` 文字多一行「灵魂上次改：12-11，话少 2→4」。
- 测试：按天合并、前后各 7 天的数、还差 N 天、文字那一行。

### T4 协议和服务
- `Op::HostSet` 加 `soul: {rev, levels}`；只能单独发（和别的字段一起拒）。
- `host_get` 多回 `soul: {file, rev, levels}`（12 个键，未设为 null；读不了带 `error`）。
- `host_set` 带 `soul`：成功 `{ok, soul}`；对不上 `{ok:false, error:"stale", soul}`。
- 测试：msg 往返、get 有 soul、set 写入/ stale / 和别的字段一起拒、IPC op_of。

### T5 App 草稿和写入
- `gui/lib/host_soul.dart`：表（名、英文、组、短说法、整句）、雷达的组平均。
- `HostSettingsDraft`：`soul` 底（`levels/rev/file`），改动键 `s.<key>`，每条算一处；`pending().soul`；`writeDraft` 第三份：单独一个 `host_set {soul}`，stale 换底、成功换底。
- 测试：未设的读成 null；改了算一处、改回不算；pending 只带改了的键；写入成功/ stale /失败的说法。

### T6 设置页「灵魂矩阵」tab
- tab：竖屏 档案 / 灵魂矩阵 / 巡检 / 岗位；横屏 灵魂矩阵 / 巡检 / 岗位；tab 名后「实验」小标签。
- 左：4 组，每组左边竖线 + 两个字的组名，3 条 `StepSlider`；右：雷达（4 组平均，整组未设画在中间、虚线）、「实验」、一句「这些话 Host 会照着做，但不保证次次照做。」。
- `StepSlider` 加：`unset`（拨块在中间、颜色变淡、右边「未设」）、`detail`（点住浮出整句）、`height`（横屏放不下 12×48 时按可用高度缩，最小 40）。
- 旧版服务（`host_get` 没有 `soul`）：滑块灰着，写「这台设备的 rApp 版本太旧，升级后才能在这里改」。
- 测试：iPad 横竖屏不滚（§11.6）；拖一条 → 改了 1 处 → 写入发出 `{soul:{rev, levels:{brevity:4}}}`；未设显示；旧服务灰着；点住出整句。

### T7 档案页
- 14 天明细：改过灵魂的那天多一行小字「灵魂改了：话少 2→4」。
- 「上次改灵魂前后」：每天工时、用满率、新开待定，前 7 天 / 后 7 天；不满 7 天写「还差 N 天」。
- 测试：有这一行；有这一块和「还差 N 天」。

### T8 收尾
- 规格补实现时定的（状态、§4 样子、§7 窗口、§9）；`tasks/todo.md` 加真机验收。
- `cargo test -p rapp-patrol -p rapp-service -p rapp-net -p rapp-hub`、clippy、`flutter analyze`、相关 `flutter test`；最后整套。
