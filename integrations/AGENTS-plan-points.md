效果待试：Codex、agy 没有 skill，计划卡片目前只有进去看（代定 2-1、2-6）

# 计划要点发到手机（Codex、agy、OpenCode）

把下面这段放进项目的 `AGENTS.md`（或你常用的说明文件）。rapp 不会替你装。

出计划之前，先跑一次：

```
rapp emit info "<三行，每行一句>" --key "plan:$RAPP_TERM"
```

- 只在环境变量 `RAPP_TERM` 有值时跑。没有值就跳过。
- 三行，每行一句，写计划里最要紧的三点。
- 命令跑失败了也不要紧，照常出计划。
- 不写密码和 token。
- 不写命令和链接。
