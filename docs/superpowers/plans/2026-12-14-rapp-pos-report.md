# 汇报位置 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** iOS、安卓、macOS 的 rApp 在用户点卡片时（30 分钟最多一次）取位置，变了才交给中心服务新内置能力 `pos`，后者只追加地存成全局位置日志。

**Architecture:** 中心服务加内置能力 `pos`（照 `inputs`：按月 ndjson、全局 `seq`、按 `id` 去重）。app 侧一个 `PosReporter extends CenterPart` 管开关、节流、变化判定、本机队列和上传；原生侧一个 `rapp/pos` 通道（iOS/macOS Swift + CoreLocation，安卓 Kotlin + LocationManager）只负责「取一次」和「打开系统设置」。

**Tech Stack:** Rust（hyper，`services/center`），Flutter/Dart，Swift，Kotlin。

**Spec:** `docs/superpowers/specs/2026-12-14-rapp-pos-report-design.md`

## Global Constraints

- 端：iOS、安卓、macOS。Windows/Linux 上开关不显示、不建 `PosReporter`。
- 节流：成功后 30 分钟、失败后 5 分钟内不取；单次取位超时 15 秒；无地名时挪动 ≥ 200 米算变。
- 坐标 5 位小数；`acc` 取整米。
- 只申请「使用期间」定位；不开后台定位。
- 日志（中心服务、app）不记 `place`、`addr`、坐标。
- 界面文字照 CLAUDE.md「写给用户看的文字」；照抄 spec §5 的文案。
- 不改版本号、不打 tag、不推送（发版暂停中）。
- 编译/测试一律 `nice -n 19`，同时最多 1–2 个；不跑并发压力测试。
- flutter 在 `~/development/flutter/bin/flutter`。

## Review Focus

- 卡片连点十几下：只取一次（进行中不重入），卡片打开不等取位。→ Task 3 `in_flight_blocks_second_fetch`。
- 断网后攒了几条再连上：按 `at` 从早到晚一次交完，交成功才删，中途失败下次从同一处续交、不重复（中心服务按 `id` 跳过兜底）。→ Task 3 `queue_flushes_in_order_and_keeps_on_failure`。
- 换了中心服务（`store` 变了）：清掉「上一条」，下一次取到的照交。→ Task 3 `new_store_forgets_last`。
- 原生回了不认识的 `code` 或缺字段：按 `error` 处理，不崩。→ Task 3 `unknown_native_reply_is_error`。
- 中心服务重启：`seq` 接着涨，旧 `id` 仍去重；某一行坏了只跳过那一行。→ Task 1 `restart_keeps_seq_and_ids`、`a_bad_line_is_skipped`。

---

### Task 1: 中心服务内置能力 `pos`

**Files:**
- Create: `services/center/src/pos/mod.rs`、`services/center/src/pos/tests.rs`（可选，单测）
- Modify: `services/center/src/builtin.rs`（`table` 末尾加 `Arc::new(PosBlock::new())`）、`services/center/src/lib.rs`（`mod pos;`）；health 的 `size` 若不是按 table 自动生成就手动加 `pos`
- Create: `services/center/tests/pos.rs`、`services/center/api/pos.md`、`services/center/api/samples/pos.ndjson`
- Modify: `services/center/api/routes.md`、`services/center/api/http.md`（`size` 加 `pos`）

**Interfaces（HTTP，spec §10）:**
- `POST /pos/v1/add` body `{"records":[…]}`，≤ 500 条，body ≤ 2 MiB（超了 413）。每条：对象；`id` 非空字符串；`ts` 字符串；`device` 9 位数字且首位非 0 的字符串；`lat`、`lon` 数字。任一条不合格整批 400 `{"error":"bad request"}`，什么都不存。已有 `id` 跳过。回 200 `{"seq":<当前最大>,"added":<新加数>}`。`added > 0` 才推 watch `{"what":"pos.added","seq":n}`。
- `GET /pos/v1/since?seq=&limit=`：默认 1000、最大 5000；回 `{"store","seq","more","records":[{"seq","got","rec"}]}`，`seq` 规则同 `inputs`。
- `GET /pos/v1/months`：`{"months":[{"month","count","bytes"}]}`。
- 存：`pos/<YYYY-MM>.ndjson` 一行 `{"seq":n,"got":<unix 秒>,"rec":{…}}`；月份取 `rec.ts` 前 7 字符（复用 `inputs` 的 `is_month`；不合形按收到时间 `utc_month`）；`pos/meta.json` 存 `store`（`open_meta`）。0600，只追加。启动扫目录重建 `id` 集合和最大 `seq`，坏行跳过。
- `/v1/routes` 含 `{"name":"pos","kind":"builtin","v":1}`。
- 日志只记条数、`device`。

照 `services/center/src/inputs/mod.rs` 的结构写，能复用的函数就复用（必要时改成 `pub(crate)`），别复制一份。

- [ ] **Step 1: 写集成测试 `services/center/tests/pos.rs`**（用 `tests/common` 的 `get`、`post`、`start`、`watch`、`recv`）：
  - `routes_list_pos_v1`
  - `add_then_since`：两条 → `(200, {"seq":2,"added":2})`；`since?seq=0` 回两条，各带数字 `got` 和原样 `rec`。
  - `same_id_is_skipped`：同 `id` 再交 → `{"seq":2,"added":0}`，`since` 仍是原内容。
  - `bad_batch_is_400_and_stores_nothing`：缺 `lat`；`device` 为 `"12345678"`；`device` 为 `"012345678"`；`lat` 为字符串；501 条 → 都 400，之后 `since` 为空。
  - `watch_pushes_only_when_added`
  - `restart_keeps_seq_and_ids`：带数据目录起、交两条、停、再起：旧 `id` → `added:0`；新一条 `seq` = 3；`store` 不变。
  - `a_bad_line_is_skipped`
  - `months_by_ts`：`2026-11-30T23:00:00+08:00` 与 `2026-12-01T…` → 两个月份。
  - `health_size_has_pos`
- [ ] **Step 2:** `cd services/center && nice -n 19 cargo test --test pos` → 失败。
- [ ] **Step 3:** 实现 `PosBlock`（`Disk::Dir("pos")`、`name()="pos"`、`version()=1`）。
- [ ] **Step 4:** `nice -n 19 cargo test`（center 整个 crate）、`nice -n 19 cargo clippy --all-targets -- -D warnings` 全过。
- [ ] **Step 5:** 写 `api/pos.md`（英文，`inputs.md` 的风格）、`samples/pos.ndjson`，改 `routes.md`、`http.md`。
- [ ] **Step 6:** 提交 `feat(center): pos 内置能力：位置日志只追加、按 id 去重`。

### Task 2: app 纯函数 `pos_core.dart`

**Files:** Create `gui/lib/pos/pos_core.dart`、`gui/test/pos/pos_core_test.dart`

**Interfaces（Produces）:**
- `class PosPlace { final String country, province, city, poi; }`，`fromJson`/`toJson`（键同 spec §7.1）。
- `class PosFix { final double lat, lon; final int acc; final PosPlace? place; }`。
- `String formatAddr(PosPlace p)`：pos-log `format_address` 同规则；全空 `''`。
- `double distanceMeters(double lat1, double lon1, double lat2, double lon2)`：haversine，R = 6371000。
- `bool posChanged(Map<String, Object?>? last, Map<String, Object?> now)`：spec §8。`last == null` → true；两条都有非空 `addr` → 比 `addr`；否则距离 ≥ 200。
- `Map<String, Object?> posRecord({required PosFix fix, required String device, required DateTime now, required String os})`：spec §7.1 整条；`id` = 设备 id + `-` + `now` 的毫秒数；`ts` 本地时间带偏移、秒精度（`2026-12-14T09:30:12+08:00`）；`at` 毫秒；`lat`/`lon` 四舍五入 5 位；无地名或 `formatAddr` 为空时不带 `place`、`addr`。
- `enum PosFail { denied, off, timeout, error }`，`PosFail parsePosFail(Object? code)`（不认识 → `error`）。
- 常量 `posEvery = Duration(minutes: 30)`、`posRetry = Duration(minutes: 5)`、`posMoveMeters = 200.0`、`posQueueMax = 500`。

- [ ] **Step 1: 测试**：`formatAddr` 五例 → `中国-湖北-武汉 光谷软件园`、`中国-武汉 光谷软件园`、`中国-湖北-武汉`、`光谷软件园`、`''`；`distanceMeters` 同点 0、纬度差 0.0018° ≈ 200 m（±2）；`posChanged`：null→true、addr 同→false、addr 不同→true、缺 addr 且 ~199 m→false、~201 m→true；`posRecord`：`30.5076213`→`30.50762`、`ts` 形状、无地名不带 `place`/`addr`；`parsePosFail('zzz') == PosFail.error`。
- [ ] **Step 2:** `nice -n 19 flutter test test/pos/pos_core_test.dart` → 失败。
- [ ] **Step 3:** 实现。 **Step 4:** 通过。
- [ ] **Step 5:** 提交 `feat(pos): 位置记录的拼法和变化判定`。

### Task 3: `PosReporter` 与通道 Dart 侧

**Files:** Create `gui/lib/pos/pos_channel.dart`、`gui/lib/pos/pos_reporter.dart`、`gui/test/pos/pos_reporter_test.dart`

**Interfaces:**
- Consumes：Task 2；`CenterPart`、`StateLink`、`SyncItem`（`gui/lib/state/`）。
- Produces：
  - `abstract class PosSource { Future<Map<String, Object?>> fetch(); Future<void> openSettings(); }`；`class PosChannel implements PosSource`：`MethodChannel('rapp/pos')`，方法 `fetch`、`openSettings`。原生回复：成功 `{"ok":true,"lat","lon","acc","place"?:{country,province,city,poi}}`；失败 `{"ok":false,"code":"denied"|"off"|"timeout"|"error","detail"?}`。`PlatformException`/`MissingPluginException` → `error`；Dart 侧另套 30 秒总超时 → `timeout`（原生取位 15 秒 + 反查 10 秒）。
  - `class PosReporter extends CenterPart`：
    - `PosReporter({required String localDir, required String? Function() device, required String os, required PosSource source, required bool Function() canFetch, DateTime Function() clock = DateTime.now, void Function(String message)? onError})`。`canFetch` = 前台 && 应用锁没锁 && Mac 没锁屏，由调用方给。
    - `bool get enabled`；`Future<void> setEnabled(bool on)`：开 → 存盘并立刻取一次（不受节流，但受 `canFetch` 和进行中）；关 → 存盘，不清 `last`/队列。
    - `void onCardAction()`：spec §6 的门都过才开始取；不 await、不抛。
    - `PosStatus get status`，覆盖 spec §5.2 每一行：`idle`、`sent(at, addr 或坐标)`、`same(at, …)`、`queued(at, n)`、`oldCenter`、`failed(PosFail)`；同文件 `String posStatusText(PosStatus s)`、`bool posStatusIsError(PosStatus s)`，文字照抄 spec §5.2。
    - `Future<void> openSettings()`。
    - 存 `<localDir>/pos.json`（0600，临时文件 + rename）：`enabled`、`last`、`queue`、`store`、`lastOk`、`lastFail`、`fail`、`warned`（上次弹过的原因）。
    - CenterPart：`attach` 时判断有没有 `pos`（照 `InputsSync` 判断 supported 的写法）；有则 `GET /pos/v1/since?seq=<极大>&limit=1` 取 `store`，变了清 `last`；再 flush。`onPush` 忽略；`items` 回 `const []`。
    - flush：按 `at` 升序，每批 ≤ 500 `POST /pos/v1/add`，200 才删；失败留着，下次 `attach` 或下次入队再试。
    - `onError`：失败原因和 `warned` 不同才调一次，消息「位置没取到：<原因>」；成功一次清 `warned`。
- [ ] **Step 1: 测试**（假 `PosSource`、假 link，照 `gui/test/state/inputs_sync_test.dart` 的做法；假时钟；临时目录）：`off_by_default_and_no_fetch`、`enable_fetches_at_once_even_within_30_min`、`card_action_respects_30_min_after_ok`、`card_action_respects_5_min_after_fail`、`can_fetch_false_blocks`、`in_flight_blocks_second_fetch`、`unchanged_is_not_queued_and_status_same`、`changed_is_queued_then_sent`、`queue_flushes_in_order_and_keeps_on_failure`、`queue_caps_at_500_dropping_oldest`、`old_center_keeps_queue_and_status_old`、`new_store_forgets_last`、`same_reason_errors_only_once`（denied×2 → 1 次；成功后 denied → 再 1 次；换成 off → 再 1 次）、`unknown_native_reply_is_error`、`persists_across_restart`。
- [ ] **Step 2:** 失败 → **Step 3:** 实现 → **Step 4:** `nice -n 19 flutter test test/pos/`、`nice -n 19 flutter analyze` 通过。
- [ ] **Step 5:** 提交 `feat(pos): PosReporter 节流、去重、排队交给中心服务`。

### Task 4: 设置行与接线

**Files:**
- Create `gui/lib/pos/pos_settings_row.dart`、`gui/test/pos/pos_settings_row_test.dart`
- Modify `gui/lib/pages/global_sections.dart`（Pad/Mac「全局设置」）、`gui/lib/phone/settings_page.dart`（手机）、`gui/lib/ui/main_state.dart`（和 `InputsSync` 同处建 `PosReporter` 并注册成 CenterPart）、卡片单击与卡片菜单的共用入口（`gui/lib/ui/rapp_card.dart`、`gui/lib/ui/card_menu.dart`、手机首页 `_nav.enter`；挂在共用的一处）

**Interfaces:**
- Consumes：Task 3。
- Produces：`PosSettingsRow({required PosReporter reporter})`：标题「汇报位置」+ 开关；下一行灰字（关时 spec §5.1 说明，开时 `posStatusText`）；错误红字，`denied`/`off` 时带「去设置」。
- `canFetch` 用 main_state 已有的前台、应用锁状态，加 Mac 系统锁屏（`rapp/system_lock`，见 `gui/lib/app_lock/away.dart`）。
- `onError` 用 app 现有的底部提示条做法。
- `os`：`ios`/`android`/`macos`；其他平台不建、不显示。

- [ ] **Step 1:** widget 测试：关 → 说明文字；`failed(denied)` → 「取不到位置：没给 rApp 定位权限」+「去设置」；`failed(timeout)` 无「去设置」。
- [ ] **Step 2:** 失败 → 实现 → 通过。
- [ ] **Step 3:** 接线；`nice -n 19 flutter analyze`、`nice -n 19 flutter test`（全量）通过。
- [ ] **Step 4:** 提交 `feat(pos): 设置里的「汇报位置」开关，点卡片时记位置`。

### Task 5: iOS、macOS 原生 `rapp/pos`

**Files:**
- Create `gui/ios/Runner/PosPlugin.swift`、`gui/macos/Runner/PosPlugin.swift`（逻辑相同），加进两个 Xcode 工程
- Modify `gui/ios/Runner/AppDelegate.swift`、`gui/macos/Runner/MainFlutterWindow.swift`（注册）、`gui/ios/Runner/Info.plist`（`NSLocationWhenInUseUsageDescription`）、`gui/macos/Runner/Info.plist`（`NSLocationUsageDescription`、`NSLocationWhenInUseUsageDescription`）、`gui/macos/Runner/Release.entitlements`、`DebugProfile.entitlements`（`com.apple.security.personal-information.location` = true）

**Interfaces:**
- 通道 `rapp/pos`：`fetch` 回复同 Task 3；`openSettings`：iOS `UIApplication.openSettingsURLString`，macOS `x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices`。
- 用途文案：「打开「汇报位置」后，rApp 在你点卡片时记下所在位置，交给你自己的中心服务。」
- `fetch`：定位服务总开关关 → `off`；`notDetermined` → `requestWhenInUseAuthorization()` 并等授权回调；`denied`/`restricted` → `denied`；授权后 `desiredAccuracy = kCLLocationAccuracyHundredMeters`、`requestLocation()`，15 秒 → `timeout`；delegate 报 `kCLErrorDenied` → `denied`，其他 → `error`。取到后 `CLGeocoder.reverseGeocodeLocation`，10 秒；失败/超时不带 `place`。字段：`country`、`administrativeArea`、`locality`、POI = `areasOfInterest?.first ?? name`。同时只服务一个，第二个回 `{"ok":false,"code":"error","detail":"busy"}`。
- [ ] **Step 1:** 实现 + 注册 + plist + entitlements。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter build macos --debug`；`nice -n 19 ~/development/flutter/bin/flutter build ios --debug --no-codesign`（`rime requires 17.0` 之类已知超时按记忆处理）。
- [ ] **Step 3:** 提交 `feat(pos): iOS、macOS 取位置和反查地名`。

### Task 6: 安卓原生 `rapp/pos`

**Files:**
- Create `gui/android/app/src/main/kotlin/com/rapphub/rapp/PosHost.kt`
- Modify 注册处（`UnlockHost`/`SpeechHost` 在哪建就在哪建）、`gui/android/app/src/main/AndroidManifest.xml`（`ACCESS_COARSE_LOCATION`、`ACCESS_FINE_LOCATION`）

**Interfaces:**
- 同通道约定。`openSettings` → `Settings.ACTION_APPLICATION_DETAILS_SETTINGS`（`package:` URI）。
- `fetch`：没权限 → 两项一起申请（照项目现有的运行时权限申请写法，如麦克风）；拒 → `denied`；只给粗略也行。`isLocationEnabled` 假 → `off`。依次试 enabled 的 `NETWORK_PROVIDER` → `GPS_PROVIDER` → `FUSED_PROVIDER`，`getCurrentLocation`，总 15 秒 → `timeout`。地名：`Geocoder.isPresent()` 才 `getFromLocation(lat, lon, 1, listener)`，10 秒；`countryName`/`adminArea`/`locality`；POI = `featureName`（非空且不是纯数字）否则 `thoroughfare` 否则空。
- [ ] **Step 1:** 实现 + 注册 + manifest。
- [ ] **Step 2:** `nice -n 19 scripts/build-android.sh debug` 通过。
- [ ] **Step 3:** 提交 `feat(pos): 安卓取位置和反查地名`。

### Task 7: 收尾

- [ ] `tasks/todo.md` 加「汇报位置」真机检查项（spec §13 最后一条，逐台列）。
- [ ] 全量门禁：center `cargo test` + clippy `-D warnings`、`flutter analyze`、`flutter test`。
- [ ] 合并：分支先 `git merge main`，再在本机 main `git merge --no-ff feat/pos-report`，信息 `merge: 汇报位置：点卡片时记位置，交给中心服务的位置日志（feat/pos-report）`。不推送、不改版本号。
