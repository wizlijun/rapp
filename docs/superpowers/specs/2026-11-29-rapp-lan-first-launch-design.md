# 首次打开不强制填接入点和 key（局域网优先）

2026-11-29，小改动，短设计。

## 意图

整个 App 要能只在局域网里用。iPhone / iPad / 安卓第一次打开时，原来整屏是「接入」页（接入点地址 + key），不填进不去。
同一个 Wi-Fi 下用 ID@IP + 密码直连本来就能用（hub `link.rs` 没 key、没 fp 时走 `rapp/1` 的 `Op::Auth{password}`；
服务端 `peer.rs` 只接受私网来的密码），所以拦这一道没有必要。

## 目标 / 非目标

- 目标：打开直接进全景（平板）或首页（手机）；没有设备时告诉用户两条路。
- 非目标：不改 Rust、不改协议、不放宽密码直连（仍只限私网）。
- 反目标：已经填过 key 的用户什么都不变。

## 方案

1. **接入页上加「先跳过」**：改动小，但第一屏仍是一张看不懂的表单，局域网用户还要找跳过。
2. **去掉接入页，直接进全景，空的时候给一张「还没有设备」卡片**（用户选的）。
3. 首次打开弹向导：多一套界面，且只在第一次有用。

## 做法

- `main_window.dart` / `phone_shell.dart` 去掉 `_needsAccess` 门；收到 access 时，key 从无到有就 `refreshDevices()`。
- `HubClient.hostsKnown`：第一次收到 `hosts` 之后才为真，避免列表还没回来时卡片闪一下。
- `MainState.noDevicesYet = hubInProcess && hostsKnown && hosts 为空`；`askAddDevice()` / `takeAddDeviceAsk()` 一次性请求，
  设备页（平板侧栏「设备」、手机「设备」页）收到后打开添加表单。首页内嵌的设备列表不接这个请求（`takesAsks: false`），
  并且没有设备时不显示（卡片代替它）。
- `LanStart` 卡片：「还没有设备」；「同一 Wi-Fi：[添加设备]」+ 提示「在电脑 rApp 的「本机」里能看到 ID、局域网地址和密码」；
  没 key 时再加「跨网络：[设置接入点和 key]」，打开 `openAccessPage`。
- 设置→本机里的按钮：没 key 叫「设置接入」，有 key 叫「修改接入」，都走 `openAccessPage`。

## 安全

密码直连绕过 relay 这道门，但这条路以前就在，这次没有放宽（见 security-posture：relay 是门）。

## 留给实现者

卡片宽度（平板最多 420）、手机按钮用 `PhoneButton`。
