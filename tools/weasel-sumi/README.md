# Windows Sumi 候选协议与小狼毫（Weasel / Rime）改造适配指南

对标 macOS 版 `fcitx5-macos`（`gui/macos/Runner/Sumi/candidates-bridge.h`）与 Linux 版 `fcitx5`（`SumiCandidates1` D-Bus），在 Windows 上为 **小狼毫（Weasel / Rime）** 提供零侵入、按需协商的 Sumi 内嵌候选条协议。

## 1. 协议与发现机制（`com.notemd.sumi.candidates.v1`）

- **窗口能力声明**：rApp 主窗口（`gui/windows/runner/sumi_candidates_channel.cpp`）仅在「当前有写作面板获得焦点且高度/宽度足够显示候选行」时，对顶层 `HWND` 设置 Win32 属性：
  ```cpp
  SetPropW(hwnd, L"com.notemd.sumi.candidates.v1", (HANDLE)1);
  ```
  离开写作面板、窗口失焦、隐藏或 Dart 心跳超时（> 1.5 s）时立即移除该属性并发送 `release`，不改动任何正在组字的文本。
- **传输层**：同用户本地命名管道 `\\.\pipe\com.notemd.sumi.candidates.v1.<pid>`（启用 `PIPE_REJECT_REMOTE_CLIENTS` 与当前用户 SID DACL），每条消息为一行 UTF-8 JSON（≤ 256 KB）。
- **消息流（v1）**：
  1. Weasel → rApp：`{"v":1,"type":"hello","context":"<session_id>"}`
  2. rApp → Weasel：`{"v":1,"type":"ready","context":"<session_id>","lease":"<lease>"}`
  3. Weasel → rApp：`{"v":1,"type":"snapshot","context":"...","lease":"...","serial":"1","cursor":0,"hasPrev":false,"hasNext":true,"candidates":[{"index":0,"label":"1","text":"你好","comment":""}]}`
  4. rApp → Weasel（Flutter 实际绘制完候选行后回执）：`{"v":1,"type":"rendered","context":"...","lease":"...","serial":"1"}`
  5. rApp → Weasel（点击选词 / 翻页）：
     - `{"v":1,"type":"select","context":"...","lease":"...","serial":"1","index":2}`
     - `{"v":1,"type":"page","context":"...","lease":"...","serial":"1","next":true}`
  6. 任一方终止接管：`{"v":1,"type":"release","context":"...","lease":"..."}`（Weasel 收到后立即恢复原生悬浮候选窗）。
- **普通应用与普通输入法零影响**：
  - 非 rApp 窗口没有 `com.notemd.sumi.candidates.v1` 属性，小狼毫直接走原有悬浮窗。
  - 微软拼音、搜狗或未改造的原版小狼毫不连管道，保留各自原有候选窗。

## 2. 小狼毫（`rime/weasel`）代码接入点

将本目录的 `SumiCandidatesClient.h` 与 `SumiCandidatesClient.cpp` 加入 `WeaselServer` 工程（`WeaselServer.vcxproj` / `CMakeLists.txt`），在 `WeaselServerImpl` / `RimeWithWeaselHandler` 中挂接三处：

1. **初始化成员**（绑定点击选词与翻页回调到 `RimeWithWeaselHandler`）：
   ```cpp
   weasel::SumiCandidatesClient sumi_client_{
       [this](int idx) { SelectCandidateOnCurrentPage(current_session_id_, idx); },
       [this](bool next) { ChangePage(current_session_id_, next); },
   };
   ```
2. **更新候选时**（`RimeWithWeaselHandler::_UpdateUI` / `WeaselUI::Update`）：
   - 将 `ctx.cinfo.candies`（最多 512 项）、`highlighted`、`ctx.cinfo.currentPage > 0`（`has_prev`）、`!ctx.cinfo.is_last_page`（`has_next`）填入 `weasel::SumiSnapshot`（UTF-8 编码）。
   - 调用 `bool taken = sumi_client_.Present(GetForegroundWindow(), std::to_string(session_id), snap);`。
   - 当 `taken == true` 且候选列表非空时，调用 `ui.Hide()` 隐藏小狼毫自带悬浮窗；否则照常 `ui.Show()`。
3. **隐藏 / 提交 / 切英文 / 失焦时**：
   - 调用 `sumi_client_.Release()`，确保租约及时释放。

## 3. 端到端冒烟验证（无需先编小狼毫）

启动 rApp 并打开任意会话的写作面板使其获得焦点，然后运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\weasel-sumi\test-sumi-pipe.ps1
```

脚本会自动查找 `rapp-gui.exe` 的 PID，连入 `\\.\pipe\com.notemd.sumi.candidates.v1.<pid>`，完成 `hello` → `ready` → `snapshot` → `rendered` 往返，并在 rApp 写作面板下方实时显示测试候选条。
