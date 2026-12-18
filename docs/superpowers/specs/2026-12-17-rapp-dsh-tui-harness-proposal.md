# `dsh-tui` 作为 rApp DeepSeek Harness CLI 初步可行性摸底说明

- **作者**：高桥·健二（Host `537063009`）
- **日期**：2026-12-17
- **状态**：**初步可行性摸底草案（仅供后续重做与正式设计的 Agent 参考；本文只汇总已验证的可行性要点、注意事项与本机已下载资源，不限定具体实现方案）**
- **基线版本**：
  - `rApp`：`/Users/bruce/git/rapp`（提交 `5e429bb1`）
  - `homebrew-dsh-tui`：`0.3.0-rc.2-20261217.1`（提交 `c986943`）
  - `feuvan/deepseek-harness`：`@deepseek-ai/dsh@0.3.0-rc.2`（提交 `6a1e8a3`）

---

## 1. 初步结论

**可行，值得作为 rApp 的官方 DeepSeek Harness CLI 推进正式设计与接入。**

`dsh-tui` 不是第三方简易聊天脚本，而是基于官方 MIT 开源仓库 `deepseek-ai/deepseek-harness`（Cordis 全插件内核 + `@earendil-works/pi-tui@1.10.0`）打包的零依赖预构建终端发行版。经源码核对与隔离 `HOME` 下的真实 PTY 握手实测，它在 `OSC 7501` 状态上报、Inline 终端渲染、`.agents/skills` 与 `AGENTS.md` 自动加载、会话持久化等核心底座上均已具备接入条件。

---

## 2. 本机已下载与可直接复用的资源（设备 `537063009` / `Kenji Takahashi`）

后续接手重做调研或编写正式 Spec 的 Agent 可直接读取以下本地目录，无需从零重拉：

1. **Homebrew Tap 仓库（完整克隆）**
   - **本地路径**：`/Users/bruce/git/homebrew-dsh-tui`（当前 `HEAD`：`c986943`）
   - **远端地址**：`https://github.com/feuvan/homebrew-dsh-tui.git`
   - **关键文件**：
     - `Formula/dsh-tui.rb`：启动 Wrapper 脚本逻辑，以及 macOS（`arm64`/`x64`）与 Linux（`arm64`/`x64`）四平台预构建归档直链与 `sha256` 校验值。
     - `README.md`、`CHANGELOG.md`：桌面版共存说明与 Fork 历次迭代记录。

2. **上游 `deepseek-harness` 源码仓库（按需稀疏检出）**
   - **本地路径**：`/Users/bruce/git/deepseek-harness`（当前 `HEAD`：`6a1e8a3`）
   - **远端地址**：`https://github.com/feuvan/deepseek-harness.git`
   - **使用提示**：该仓库完整对象包较大（含 Web/Desktop 资源，单连接全量拉取易在 ~57 MB 处断流）。本机已采用 `--depth 1 --filter=blob:none` + `sparse-checkout` 检出核心 CLI 与 TUI 相关源码共 **857 个文件**（含 `apps/cli`、`packages/tui`、`packages/boot`、`packages/core`、`packages/llm`、`packages/skill`、`packages/interaction`、`packages/guard`、`packages/session`、`packages/session-query`、`packages/account`、`packages/credentials`、`packages/preset`、`packages/settings`、`packages/shell`、`packages/storage`、`packages/subagent`、`packages/team`、`packages/terminal`、`packages/workspace`、`.github/workflows/release-dsh-tui.yml` 等）。
   - **按需扩展检出命令**：若后续 Agent 需查看其余目录（如 `packages/bundle`、`apps/desktop` 或 `*.spec.ts` 测试文件），无需重拉仓库，直接按需追加路径即可秒级检出：
     ```sh
     arch -arm64 /usr/bin/git -C /Users/bruce/git/deepseek-harness sparse-checkout add '/packages/bundle/**'
     ```

3. **预构建二进制包获取方式与初探实测留档**
   - **macOS arm64 预构建包直链**（来自 `Formula/dsh-tui.rb`，约 `100 MB`，`sha256`：`357e43f086f808a29b437f61496944316b2544313d9f57e04ad28f3a424336f0`）：
     `https://github.com/feuvan/deepseek-harness/releases/download/dsh-tui-v0.3.0-rc.2-20261217.1/dsh-tui-0.3.0-rc.2-20261217.1-macos-arm64.tar.gz`
     *（注：单流下载较慢时建议分段并发 `curl -r` 拉取；实测时请用 `HOME=/tmp/... DSH_TUI_UPDATE_CHECK=0` 隔离，避免写入本机 `~/.dsh`。）*
   - **本轮初探原始实测报告（选读备查）**：
     `/Users/bruce/rapp/agent/537063009/crew/dsh-tui作为rApp的DeepSeek-Harness-CLI可行性评估报告.md`（内含隔离 PTY 握手的原始输出、`--help` 参数快照与 `~/.dsh` 落盘样本；后续 Agent 请以自行核查源码与实测为准）。

---

## 3. 已验证成立的可行性要点

1. **零运行时依赖与合规开源协议**
   - 上游与分发包均为 **MIT License**。
   - 预构建归档由 `@yao-pkg/pkg` 将 Node 24 运行时、Cordis 插件树、侧车 `dsh-tui-rg`（ripgrep）与 `dsh-tui-spawn-helper` 封装为单目录可执行体，目标机器无需预装 Node.js 或 pnpm。

2. **进程身份干净且与桌面版 `dsh` 互不冲突**
   - Homebrew Wrapper 末尾使用 `exec "$root/dsh-tui" tui "$@"`，无外层 `/bin/sh` 残留，PTY 前台进程名直接呈现为 `dsh-tui`，空闲时无常驻噪音子进程。
   - 只安装 `dsh-tui` 命令、不覆盖桌面版 `dsh`；默认使用独立的 `~/.dsh/profiles/tui` 配置目录，同时与桌面版共享 `~/.dsh/.credentials.yaml`（严格校验 `0600` 权限）和 `~/.dsh/sessions/`。

3. **原生支持 `OSC 7501` 程序状态协议与 Inline 终端交互**
   - 启动时主动向终端发送 `ESC ] 7501 ; ? BEL` 探测；收到标准应答后，自动随生命周期上报：
     - 空闲就绪：`state=idle:app=dsh`
     - 执行回合中：`state=working:app=dsh:msg=...`
     - 模态弹窗等待输入：`state=blocked:app=dsh:kind=question:msg=...`
     - 退出清理：`state=clear:app=dsh`
   - 默认采用 **Inline 渲染模式**（不进入 `?1049h` Alternate Screen，完整保留终端滚动历史）并开启 **Bracketed Paste（`?2004h`）**，实测通过分块粘贴加 `\r` 可稳定提交任务文本。

4. **原生支持 `AGENTS.md` 与 `.agents/skills/*/SKILL.md`（带热更新）**
   - 默认 `standard` 预设自动读取工作区 `AGENTS.md` / `CLAUDE.md`。
   - 内置 `@deepseek-ai/dsh-skill-filesystem` 自动向上定位 `.git` 根（无 `.git` 时取当前工作目录），按优先级扫描 `<projectRoot>/.dsh/skills`、`<projectRoot>/.agents/skills`、`~/.dsh/skills`、`~/.agents/skills` 下的 `<name>/SKILL.md`，且默认开启 Chokidar 文件监听，技能更新无需重启进程。

5. **官方双轨鉴权、会话 `--resume` 与明文投影缓存**
   - 原生支持**浏览器回调 DeepSeek 账号 OAuth 登录**（支持 `/account` 查余额）与 **`DEEPSEEK_API_KEY`**（支持 `DEEPSEEK_BASE_URL`）双路由。
   - 支持 `dsh-tui --resume session-<uuid>` 恢复会话，正常退出时亦会打印该恢复命令。
   - 会话主日志为 `~/.dsh/sessions/--<cwd-slug>--/session-<uuid>/session.v4.jsonl.zstd`，同时在 `~/.dsh/storages/session_projcache/sessions/session-<uuid>.json` 同步落盘**未压缩的明文 JSON**（含精确 `cwd`、`createdAt`、模型选择及输入/输出/缓存命中 Token 统计），外部无需引入 `zstd` 解压即可检索会话与统计 Token 用量。

6. **底层单文件同体内置多运行模式**
   - 解包后的底层二进制除 `tui` 外，还内置 `headless`（单次非交互任务，支持 `--json` NDJSON 流与 `--session-id`）、`acp`、`sdk`、`web` 等 Profile。

---

## 4. 后续重做与正式设计时需留意的差异点

以下为初探中观察到的客观边界与现状差异，留给后续负责正式设计与编码的 Agent 自行核实并决定取舍：

1. **权限审批框在 `OSC 7501` 中的 `kind` 区分问题**
   - 目前 TUI 弹窗宿主在弹出危险动作审批框（`ApprovalPanel`，快捷键 `a` 允许一次、`r` 拒绝，设计上无“始终允许”档）时，与普通提问框（`QuestionPanel`）一样统一上报 `kind=question`，设计接入时需留意不能让审批框绕过 rApp 的权限门禁。

2. **`dsh tui` 命令行参数范围与模型 ID 命名核对**
   - `dsh-tui --help`（即 `dsh tui`）当前仅接受 `--resume <id>` 与 `--preset <id>`，命令行尚未直接暴露 `--model` 与 `--effort` 参数；若使用顶层 `--patch <file>` 覆盖 `agent-default-model`，需注意其会整块替换 `config` 对象（含必填的 `provider` 字段）。
   - 上游 `llm-deepseek` 内置模型真实 ID 为 `deepseek-v4-pro` 与 **`deepseek-flash`**（推理强度为 `off`、`low`、`high`、`max`），需注意与 rApp 现有 `model_tiers.json` 中预置的 `"deepseek-v4.1-flash"` 字符串核对对齐。

3. **`.dsh` 配置目录与免审环境变量的安全边界**
   - `~/.dsh/profiles/*/cordis.patch.yml` 支持 `!!js` 动态脚本，环境变量 `DSH_PERMISSION_MODE=danger-full-access`（以及 `headless` 模式下的 `--permission-mode danger-full-access` / `--approval-policy never`）可直接关闭沙箱并跳过审批，设计安全门禁与 Host 启动自检时需纳入考虑。

4. **首次无凭据启动时的全屏向导状态**
   - 在既无 `.credentials.yaml` 又无 `DEEPSEEK_API_KEY` 的全新环境下启动时，TUI 会先进入全屏连接向导（`Connect a model` / `连接模型`），但此时 `OSC 7501` 仍上报 `state=idle:app=dsh`，需注意未登录检测以免向导界面被误投递任务文本。

5. **跨平台预构建覆盖面与 Wrapper 子命令转发**
   - 当前 Release 仅构建了 macOS（`arm64`/`x64`）与 Linux（`arm64`/`x64`）四个包，暂未提供 Windows `.exe` 预构建包（源码中已有部分 Windows 适配模块，但未入发布流水线）。
   - Homebrew 外层 Wrapper 目前除 `plugin` 外默认拼接 `tui "$@"`，若后续需要直接复用 `headless` 等同体子命令，需注意直调 `libexec/dsh-tui` 或调整 Wrapper 转发规则。
