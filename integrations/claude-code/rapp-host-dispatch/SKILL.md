---
name: rapp-host-dispatch
description: 东家交来一件要另开终端去做的活时用：用 rapp term 开一个终端，把任务送进去，等它做完，取回结果，再收回终端。只在 rapp 的终端里用。
---

# 开一个终端派活，再收回来

一圈 6 步，全部用 `rapp term`。

## 1 开终端，记下编号

```
rapp term open --name <短名字> --cwd <目录> -- claude
```

它打印新终端的**编号**。之后一律用编号，不用名字：名字会重，编号不会。

## 2 把任务送进去

```
rapp term send <编号> '<任务>'
```

- 任务里写明：「做完用 `rapp res add` 交出结果」。
- `send` 打印一个状态号，下一步要用。

## 3 等它停下

```
rapp term wait <编号> --after <状态号>
```

它打印停下时的状态。打印 `working` 是等超时了，再等一次。

## 4 看它停在哪

```
rapp term read <编号>
```

## 5 判断做完没有

- 没做完：再 `rapp term send <编号> '<下一步>'`，回到第 3 步。
- 停在确认框：`send` 会报退出码 4。这个终端是你开的，才可以答复：

```
rapp term send <编号> 1 --answer <状态号>
```

  状态号是 `rapp term ls` 的第 4 列。不知道该答什么，就在自己的终端里问东家。

## 6 取回结果，收回终端

```
rapp res ls <编号>
rapp res get <地址>
rapp term end <编号>
```

`rapp res get` 打印文件在本机的路径。

## 规则

- 只在环境变量 `RAPP_TERM` 有值时用。没有值就跳过。
- 同时开着的终端不超过 8 个。用完就 `end`。
- 不是你开的终端，不答复确认框，也不结束它（会报退出码 5）。
- 命令报退出码 3 是对方拒绝或连不上：先 `rapp term read` 看一眼，再决定要不要重来。
- 要东家定的事，在自己的终端里提问；做好的文档用 `rapp res add` 交出去。

## 安装（可选，rapp 不会替你装）

把 `rapp-host-dispatch` 这个文件夹复制到 **Host 的目录**下的 `.claude/skills/`。不要放进 `~/.claude/skills/`。
