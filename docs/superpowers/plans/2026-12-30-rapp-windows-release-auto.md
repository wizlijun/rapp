# Windows 包跟着发版自动出（win-release-auto）

东家 12-29 定：「不要等 windows 门禁，macOS ios 等请直接发版。win linux android 等自己跟随代码即可。」Windows 不挡 macOS 发版，但每一版都要跟上。这份是给发版 session（现在是 zsh-3）的操作说明。

## 现在怎么跑

合进 main、推到 origin/main 以后生效（这次改了 `.github/workflows/`，推的时候要 `workflow` 权限，12-15 授权过）。

1. 发版 session 照常跑 `release.sh`。它 undraft `vX.Y.Z`（`--latest`）的那一刻，GitHub 发出 `release: published`，工作流 **Windows Release Build**（`.github/workflows/windows-release.yml`）在那个 tag 上自动跑。发版 session 不用等它。
2. `build-windows` 任务（windows-latest，第一次没缓存约 40–60 分钟）：
   - 检出 tag，核对 tag 里 `rust/Cargo.toml` 的版本就是这个版本，对不上就停；
   - 从同一个 release 里的 macOS `latest.json` 取 `notes` 和 `host`（没有就用 release 正文，不带 host），经环境变量交给 `package-windows.ps1`；
   - Flutter 编、`package-windows.ps1` 打包、`test-windows-package.ps1` 自检（里面用 rapp-update 的 `check_manifest` 按客户端规则解析清单）、`scripts/windows-manifest.mjs check` 再核一遍（版本对、地址指向 `vX.Y.Z` 的 zip、sha256 和大小与 zip 一致）；
   - 任何一步不过：整个运行变红，什么都不传，`update-windows` 不动。过了才把文件交给下一步（artifact 保留 14 天）。
3. `publish` 任务（ubuntu，几分钟；一次只跑一个）跑 `scripts/publish-windows-release.sh`：
   - `vX.Y.Z` 这个 release 要在、不是 draft；
   - 上传 `rapp-X.Y.Z-windows-x64-setup.exe`、`rapp-X.Y.Z-windows-x64.zip`、`rapp-X.Y.Z-windows-x64-SHA256SUMS`（`--clobber`），再不带 token 下载回来逐个比 sha256；
   - 读 `update-windows` 里现在的 `latest.json`：这一版比它新或相同才换上，比它旧（补旧版）就不动。读不到（不是 404）就停，不覆盖。换上后再下载回来比对；
   - 最后核对 Latest 还是一个 `vX.Y.Z` 的 release（它带着 macOS 的 `latest.json`），不是 `update-windows`。
4. 运行结果写在运行页的 Summary 里；失败时，按 GitHub 的默认通知设置，触发的人（undraft 的账号）会收到邮件。

## 每次发版要做的（改 `~/.rapp/release-session/release.sh` 和整点检查）

1. **部署官网之前**加一行（`site-deploy` worktree 里，`node build.mjs` 之前）：

   ```bash
   W=/Users/bruce/git/rapp/.worktrees/site-deploy
   "$W/scripts/sync-windows-manifest.sh" "$W/website" || echo "Windows 清单没同步，官网留着旧的（不挡发版）"
   ```

   它从 `update-windows` 取 `latest.json` 写到 `website/update/windows/latest.json`（`build.mjs` 原样带上）。取不到、内容坏、比官网那份旧，都不写，旧的留着（这个目录在 `.gitignore` 里，留在 site-deploy worktree 里不会被清掉）。
2. **整点检查**加一行看 Windows：

   ```bash
   gh run list --repo wizlijun/rapp --workflow windows-release.yml --limit 3
   ```

   红了：`gh run view <id> --repo wizlijun/rapp --log-failed | tail -80`，照 rapp-release 技能「失败怎么判」报给东家（Windows 失败不挡 macOS 发版）。修好以后用下面「补旧版」的办法重跑这一版。
3. **可选，让官网跟上**：整点检查时也跑一次第 1 步的 `sync-windows-manifest.sh`；输出 `wrote` 就重新 `node build.mjs && npx cf deploy --prebuilt`。输出 `same` / `kept` 或退出码 3 就不用部署。
4. 通知 Host 时带一句 Windows 的状态（跑完了、在跑、红了）。
5. rapp-release 技能（`.claude/skills/rapp-release/SKILL.md`）和 CLAUDE.md「Windows 集成 session（首发前）」一节还按手工发 Windows 写的，接手时照这份改。

## 补旧版、重跑

```bash
# 编并发布 0.15.301：传进 v0.15.301，update-windows 只在 0.15.301 不比它旧时才换
gh workflow run windows-release.yml --repo wizlijun/rapp --ref main -f version=0.15.301 -f publish=true
# 只编不发（看能不能编过，产物在运行页的 artifact 里）
gh workflow run windows-release.yml --repo wizlijun/rapp --ref main -f version=0.15.301 -f publish=false
gh run list --repo wizlijun/rapp --workflow windows-release.yml --limit 1   # 拿 id
gh run watch <id> --repo wizlijun/rapp
```

- 要求：GitHub 上有 tag `v0.15.301` 和它的 release（不是 draft），tag 里的 `rust/Cargo.toml` 是 0.15.301。
- 工作流文件和发布脚本用 `--ref` 那个分支上的（`.ci-tools` 另检出一份），编的是 tag 上的代码。所以补本改动之前的旧 tag 也行。
- 不写 version 就只编分支（`rust/Cargo.toml` 的版本），**不发布**。
- 0.15.286–0.15.300 不用逐个补：装着的 Windows 机器只看 `update-windows` 里最新那份。补最新一版就够了；想让旧 release 页也有 Windows 包再逐个补，清单不会往回退。
- 同一版重跑（比如上传一半失败）：再跑一次 `publish=true`，`--clobber` 覆盖；清单遇到同版本会换成新编的。
- 运行显示 cancelled：`publish` 一次只跑一个，排队时又来一个会把排着的挤掉。重跑被挤掉的那一版。

## 第一次在 GitHub 上真跑，看什么

1. 先 `publish=false` 编现在最新的已发版本（12-14 以后 CI 上没编过，最可能卡在 Flutter stable 版本或新依赖）。绿了，下载 artifact，应该有 5 个文件：setup.exe、zip、`-SHA256SUMS`、`latest.json`、`BUILD-INFO.json`。看 `latest.json` 的 `notes`、`host` 和 macOS 那份一样，`url` 是 `…/vX.Y.Z/rapp-X.Y.Z-windows-x64.zip`；`BUILD-INFO.json` 的 `commit` 是 tag 的提交。
2. 再 `publish=true` 跑同一版（或者等下一次发版自动跑）。日志里应有：三个 `vX.Y.Z/… ok`、`update-windows manifest now offers X.Y.Z`、`Latest is vX.Y.Z`（或更新的版本号）。
3. 自己核一遍：

   ```bash
   curl -sL https://github.com/wizlijun/rapp/releases/download/update-windows/latest.json
   gh release view vX.Y.Z --repo wizlijun/rapp --json assets --jq '.assets[].name'   # 多了 3 个 windows-x64
   curl -sL https://github.com/wizlijun/rapp/releases/latest/download/latest.json | grep -c macos-arm64   # 还是 macOS 的
   ```

4. 部署官网以后：`curl -s https://rapphub.com/update/windows/latest.json` 和 GitHub 那份一样。
5. 一台装着 0.15.285 的 Windows 机器：等它下一次检查（有 Host 的几分钟，没有的最长 20 小时），或在上面跑 `rapp update status`，应看到新版本并装上。
6. 第一次自动触发（下一个 macOS 版本）时，看运行是不是 `release` 事件触发、编的是那个 tag。

## 为什么这样定

- **触发用 `release: published`，不用推 `v*` tag**：要往里传包的 release 那时一定在、已经不是 draft，同一个 release 里的 macOS `latest.json` 也在（取 notes/host）。推 tag 时 release 可能还没建或还是 draft；别的机器推的 tag 不一定有 release。和 `release.sh` 里推 tag、undraft 的先后也无关。代价：release 建好后再改不会再触发，要重跑就手动 dispatch。
- **官网不由工作流去部署**：GitHub 上没有 Cloudflare 的凭据，也不该放。官网那份落后一版没关系：Windows 客户端先问官网，官网那份不比自己新就接着问 GitHub（`rust/update/src/fetch.rs` 的 `fetch_manifest_any`），多一次请求而已。而且 Windows 的包本来就只从 GitHub 下（`winpkg::address_allowed`）。所以每次发版顺手同步上一版，整点检查时可选地追上。
- **官网下载页**：`releases.json` 是发版时拍的快照，那时这一版还没有 Windows 包，下载页上的 Windows 按钮指向前一个带 setup.exe 的版本，下一次发版拍快照时跟上。
