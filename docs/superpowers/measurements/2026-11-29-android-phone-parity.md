# 安卓手机对齐：模拟器检查记录（2026-11-29）

规格：`docs/superpowers/specs/2026-11-29-rapp-android-phone-parity-design.md` §6。
截图只在当次 session 的 scratchpad（`t5/`），不进仓库。

## 折叠屏

### 环境

- 包：`feat/android-phone` 上 `scripts/build-android.sh debug` 编出的 debug 包，`adb install -r` 装上。
- 接这台 Mac：照 P0 记录写 `files/rapp/local/hosts.json`（0600，冷启动），没写接入点和 key，没有 `route: "relay"`。
  - 和 P0 不同：只写 id/name 时 App 显示「这台 Mac 离线」（没有地址、没有密码，局域网也拨不出去）。
    这次补了 `lan`（Mac 局域网 IP + 22028）和 `password`（设备密码，从 `~/rapp/local/service.json` 用 jq 拷过去，没打印、没在界面输入），之后在线。
- AVD 都是 `hw.keyboard=no`、`hw.ramSize=4096`：`rapp-phone-36`、`rapp-small-36`、`rapp-phone-34`、`rapp-fold-36`，外加 `rapp-pfold-36`（见下）。
- **`7.6in Foldable`（rapp-fold-36）折不了。** `adb emu fold` 后 `cmd device_state state` 变 CLOSED，但屏幕一直是 1768x2208，`emu posture 1`、铰链角 0 也一样。
  - 它只有内屏：1768x2208 @420 = 673.5 x 841.1 dp。
  - 改用 `pixel_fold`（android-36）建的 `rapp-pfold-36`。它是两块屏（内屏 HWC 0，外屏 HWC 1），`emu fold`/`unfold` 真的切屏。下面的结果都出自它。
- 模拟器的两个习惯（真机不一定这样）：
  - 一合上就睡。`fold_lock_behavior_setting=stay_awake_on_fold_key` 也没用，醒来还要过锁屏。脚本里每次开合后发 `KEYCODE_WAKEUP` + `wm dismiss-keyguard`，之后 App 出现在外屏，相当于三星「外屏继续使用应用」打开的效果。
  - 合上时 App 先 paused 再 resumed，所以一次开合会走一遍「回前台清掉手动选择」。

### 1. 量尺寸：过

逻辑尺寸 = 像素 / 2.625（420 dpi）。

| 屏 | 方向 | 像素 | dp | 短边 |
|---|---|---|---|---|
| 内屏 | 横 | 2208x1840 | 841.1 x 701.0 | 701 ≥ 600 |
| 内屏 | 竖 | 1840x2208 | 701.0 x 841.1 | 701 ≥ 600 |
| 外屏 | 竖 | 1080x2092 | 411.4 x 797.0 | 411 < 600 |
| 外屏 | 横 | 2092x1080 | 797.0 x 411.4 | 411 < 600 |

外屏横着宽 797 ≥ 600，所以出「平板」按钮，和规格估的 797×411 一致。
证据：`m-fold-r0.png`、`m-fold-r1.png`、`measure-unfold-r0.png`、`measure-unfold-r1.png`。

### 2. 展开写半句 → 合上 → 打开：没测（Mac 锁屏）

- 这台 Mac 从准备阶段起一直是锁屏（`CGSSessionScreenIsLocked` = true），单 app 会话开不了，所以没测。
- 换成文本终端：在 Mac 上用 `rapp-term run --name t5-fold --cwd <scratchpad>/t5/term` 起了一个只 sleep、不收输入的终端，还发了 OSC 7501 状态。
  - 模拟器里一直看不到它：会话页、概览「这台 Mac」卡片、「打开应用▾」都只列出用户原有的那个终端。
  - 原因没查清，可能锁屏下新终端不进列表，也可能直接 `rapp-term run` 起的终端不归当前服务管。没继续挖。
- 测完已经结束这个终端，删掉了它留在 `~/rapp/local/term/saved/` 的三条记录（cwd 都在 scratchpad 里）。
- 还要补：Mac 解锁时，开一个单 app 会话（或 scratchpad 里的文本终端）补测。要看三件事：
  - 合上后按 F6/F7 落到哪里：有等你的事→首页加「刚才在：X」；没有→留在 X。
  - 打开后回到 X，半句话还在。
  - Mac 的 `service.log` 里 `[focus] … cause=resize` 最多一次。

### 3. 外屏横着点「平板」→ 打开 → 合上：过

1. 外屏横着，手机首页「rapp ▾」右边有「平板」（`m-fold-r1.png`）。
2. 点「平板」立刻变平板概览，全屏，顶栏全屏图标前有「手机界面」（`c3-1-outer-land-pad.png`）。
   安卓自己弹的「Viewing full screen」提示点了 Got it，不是 App 的。
3. 打开：还是平板，没有「手机界面」（`c3-2-unfold.png`）。
4. 合上：手机界面，状态栏在，不全屏（`c3-3-fold.png`；合上时方向回到竖着）。
5. 再把外屏转横：还是手机界面，「平板」按钮还在，没有残留的手动选择（`c3-4-fold-land.png`）。

### 4. 半折：过（只测了概览）

- 铰链角 90°，设备状态 HALF_OPENED。竖着、横着都还是平板界面，进程没变（pid 相同），没有溢出。
- logcat 里没有 `overflowed`，也没有 Flutter 异常。
- 证据：`c4-0-open.png`、`c4-1-half.png`、`c4-2-half-land.png`。
- 没测开着会话的半折（同第 2 条，Mac 锁屏）。

### 5. 开合 10 次：过（没开会话）

- 10 次开合进程都是同一个，没崩。
- PSS（KB）：开始 169184；每次后 173804、167772、167184、166644、165728、177108、167292、173864、170480、170716。上下浮动，没有一直涨。
- logcat 没有崩溃和异常。证据：`c5-cycles.txt`、`c5-after-10.png`。

### 顺带看到的

- 外屏首页竖着时写「没有等你的。」，「做完没看的」下有一张做完；没多久转横后写「2 件等你」，也有一张做完卡片。
  可能是两次之间用户那边的会话真的变了，也可能是两处数「等你」的口径不同。留给手机对齐那一节再看。

### 只有真机能看

- 三星 Z Fold 真机的内外屏尺寸（模拟器是 Pixel Fold 的尺寸）。
- 三星「外屏继续使用应用」设置关掉时合上的行为（模拟器合上就睡，相当于这个设置打开）。
- 真机合上时是不是也走一遍 paused → resumed。
- 三星键盘、DeX、弹出窗口下的界面。
- 第 2 条（写半句、落点、resize 次数），要等 Mac 不锁屏时补，模拟器也能测。

## 手机对齐

（Task 6 写在这里。）
