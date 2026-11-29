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

### 2. 展开写半句 → 合上 → 打开：过（第一次因 Mac 锁屏没测，Mac 开了「不锁屏」后补测）

- 占位会话：另一台模拟器（rapp-phone-36）开着「计算器」单 app 会话，整个补测期间一直连着，Mac 没再锁。
- 会话 X：折叠屏展开、平板界面，从「打开应用▾」开「TextEdit」单 app 会话（停在它的打开文件框）。点键盘按钮打开写字板（「写给 TextEdit」），输入 `half sentence t5 draft`，没按回车（`i2-4.png`）。
- 合上：手机界面，停在 X 的「会话里面」（顶上「返回」），写字板里半句话还在（`i2-5-fold.png`）。
  - 按 F6/F7 这是对的：落点看的是首页里「等你」类条目（`HomeKind.waiting`），当时是 0。
  - 但首页标题当时写「2 件等你」（一张「做完了」卡片、一行「资源 · mem」），见 `i2-8-home.png`。标题数的是首页所有条目，落点只数「等你」类，两处口径不同。代码在 main 上就是这样（`phone_shell.dart` 的 `waiting:`，iOS V1b 带来的），不是这个分支改的。要不要统一，留给产品定。
- 打开：回到平板，还在 X，半句话还在（`i2-6-unfold.png`）。
- 从手机首页打开也回到 X（F8：手机上没进别的会话，就回平板原来的地方），见 `i2-9-unfold-from-home.png`。
- resize：整个开合过程中，`service.log` 里 TextEdit 的 host 只记了开会话时的一次 `region: 320,88 848×648`，开合之后没有新的 `region` 行，也没有 `cause=resize`。也就是每次开合 0 次 resize，满足「最多一次」。
  - 作对照：半折时把屏幕转竖再转回，记了两行 `region`（840×792、848×648），说明真改了大小时这个日志会记。
- 测完删掉了写字板里的半句话（没发出去），关了折叠屏模拟器。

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
- 开着会话也测了，见下面「补测：开着会话」。

### 5. 开合 10 次：过（没开会话）

- 10 次开合进程都是同一个，没崩。
- PSS（KB）：开始 169184；每次后 173804、167772、167184、166644、165728、177108、167292、173864、170480、170716。上下浮动，没有一直涨。
- logcat 没有崩溃和异常。证据：`c5-cycles.txt`、`c5-after-10.png`。

### 补测：开着会话（第 4、5 条）

会话 X（TextEdit）开着，写字板里有那半句话。

- 半折：过。铰链 90°，HALF_OPENED。横着、竖着都还是平板界面，在 X 里，半句话在，进程没变，logcat 没有溢出和 Flutter 错误（`a4-half-session.png`、`a4-half-session-r1.png`）。
- 开合 5 次：过。同一个进程，没崩，每次都回到 X，半句话还在（`a5-after.png`）。
  - PSS（KB）：开始 340878；每次后 341759、346255、347523、341250、350162。上下浮动，没有一直涨。
  - 比没开会话时（约 170 MB）高，是因为多了远端画面。
  - 5 次里 `cause=resize` 没增加，TextEdit 也没有新的 `region` 行。数据在 `a5-cycles.txt`。

### 顺带看到的

- 外屏首页竖着时写「没有等你的。」，「做完没看的」下有一张做完；没多久转横后写「2 件等你」，也有一张做完卡片。
  看了代码：首页条目只有「做完」时，按 H7 显示「没有等你的。」加「做完没看的」；多出一条别的（比如「资源 · mem」）就改成按条目数写「N 件等你」，做完也算进去。所以多半是中间冒出了一条资源提醒，不是 bug。只是「N 件等你」里算了做完，和合上时的落点口径不一样（见第 2 条）。

### 文本终端为什么没出现在列表里（没查清）

- 直接在 Mac 上跑 `rapp-term run --name … --cwd <scratchpad>/…` 起的终端，socket 在 `~/rapp/local/term/pty/<pid>.sock`，和其他终端在同一个目录（默认目录就是 `$ROOT/local/term`）。saved 记录也写进了 `~/rapp/local/term/saved/`。
- 但 App 的会话页、概览卡片、「打开应用▾」、手机「设备」页都只列出用户那一个终端。`pty/` 下当时有十几个 socket，App 也只列一个。所以列表不是「目录里所有终端」，前面还有一层筛选，或者要靠别的登记。
- 没在 10 分钟里找到这层筛选。Task 6 要用临时终端发 `rapp emit`，建议改用 App 里「终端」→ 新建（工作目录要先确认在 scratchpad），或者先查清 `rapp-term serve` 列表的来源。

### 只有真机能看

- 三星 Z Fold 真机的内外屏尺寸（模拟器是 Pixel Fold 的尺寸）。
- 三星「外屏继续使用应用」设置关掉时合上的行为（模拟器合上就睡，相当于这个设置打开）。
- 真机合上时是不是也走一遍 paused → resumed。
- 三星键盘、DeX、弹出窗口下的界面。

## 手机对齐

（Task 6 写在这里。）
