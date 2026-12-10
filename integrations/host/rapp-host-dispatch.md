---
name: rapp-host-dispatch
description: 东家交来一件要另开终端去做的活时用：用 rapp term 开一个终端，把任务送进去，等它做完，取回结果，再收回终端。只在 rapp 的终端里用。
---

# 开一个终端派船员（crew/），再收回来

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
- 停在确认框：`send` 会报退出码 4。先 `rapp term read <编号>` 看它问什么。
  - 觉得可以：

    ```
    rapp term send <编号> --allow-once --answer <状态号>
    ```

    rapp 让答就答了。报退出码 6，就是这件事要东家答：**不要换办法绕**。用 `--note` 附一句意见（它要做什么、你觉得行不行、为什么），然后接着等：

    ```
    rapp term send <编号> --note '<意见>' --answer <状态号>
    ```

  - 觉得不行：`rapp term send <编号> --deny --answer <状态号>`，再 `send` 告诉它换什么做法。
  - 状态号是 `rapp term ls` 的第 4 列。只有你开的终端能答复。
  - 哪几类你能自己答，由东家在 rApp 的「全局设置 › 放行」里放开；没放开的都会报 6。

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
- 往 shell 里送命令、带命令开终端，可能报退出码 7：在等东家在手机上点允许。用同样的参数再运行一次接着等；送的时候用 `--note '<为什么>'` 写明为什么。报 6 就是东家没同意，看输出里东家说的话。
- 派出去的终端停在 blocked、出错，巡检会报到东家手机上；你照常按第 5 步处理。
- 不直接往 rApp 数据目录的 `local/` 下的任何文件、终端的套接字里写；只用 `rapp` 的命令。
- 不改 Host 目录下 `.rapp-host/` 里的任何文件，也不改 `rapp-host.json` 里的 `profile`（名字、入职日、头像、版本是东家的设定，日账和考勤是 rapp 的记录）。想看自己的档案，运行 `rapp host profile`。
- 要东家定的事，写进 ASK.md（见 rapp-host-patrol 第 2 步）；做好的文档用 `rapp res add` 交出去。
