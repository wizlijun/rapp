# 密钥只放一处：金库和通行证

真密钥只放在你的个人电脑上。别的主机上的 AI 照样能调用需要密钥的服务，但看不到密钥。哪台不用了，单独撤掉那一台。

这一页写给个人电脑上的 Host，也可以自己照着做。命令在 OneCLI 3.1.0、命令行 3.9.0 上跑过。

## 先分清 3 档

| 档 | 什么情况 | 怎么做 |
| --- | --- | --- |
| 代办（默认） | 偶尔做、后果重：云服务运维、发版、删东西 | 别的主机写好脚本和说明，交给个人电脑上的 Host 执行。别的主机什么都不拿 |
| 通行证 | AI 干活时经常调用：API key、用 key 的 MCP | 照下面做 |
| 各自登录 | 和这台机器或这个人绑定：AI 工具的账号、SSH 钥匙、只认 OAuth 的 MCP | 每台自己登录，不进金库 |

**代办时 Host 要做到：** 先读完脚本再执行；会删东西、花钱、发布的，先问用户；只把结果送回去，不送密钥。

## 1. 装金库

要先有 Docker。没有就停下来问用户，不要自己装。

1. 取 OneCLI 的 `v3.1.0`，在 `docker/` 里照 `docker-compose.yml` 开头的说明写好 `.env`，再 `docker compose up -d --wait`。
2. 电脑开着 fake-ip 代理（域名都解析成 `198.18.x.x`）时，在 `.env` 里加一行，否则公网请求全部是 403：

   ```
   GATEWAY_ALLOW_PRIVATE_DESTINATIONS=198.18.0.0/15
   ```

3. 核对 10254、10255、10256 都只在 `127.0.0.1` 上：

   ```
   lsof -nP -iTCP -sTCP:LISTEN | grep -E '1025[456]'
   ```

4. 装命令行 `onecli`，登录一次：

   ```
   export ONECLI_API_HOST=http://localhost:10256
   onecli login
   ```

## 2. 分钥匙组，加钥匙

一张通行证能用一个钥匙组（OneCLI 里叫 vault）里的**全部**钥匙。两台主机要用不同的钥匙，就建两组。一组只放那台用得到的。

```
onecli vaults create --name mini
onecli vaults items add --vault mini --name plain --host mcp.plain.com    # 钥匙从标准输入进
```

- 钥匙让用户自己输入或粘贴，不要写在命令里，那样会留在历史记录里。
- 默认写成 `Authorization: Bearer <钥匙>`。
- **会把请求头原样返回的接口不要加**（回显、调试一类）：金库不清洗回答，真密钥会进 AI 的对话。

从 `.env` 搬过来时，一次搬一把：加进金库，给出去，在用的那台试通，再把 `.env` 里的换成占位值。

## 3. 发一张通行证，做成通行包

下面的 `~/rapp` 是默认的数据目录，改过位置就换成你的。

先出一次性令牌，5 分钟内换成通行证。`--no-profile` 不能省，不写它会改 shell 的启动文件。

```
P=~/rapp/local/auth-src/mini-onecli    # OneCLI 写的
G=~/rapp/local/auth-src/mini           # 要给出去的
umask 077
mkdir -p "$P" "$G" && chmod 700 "$P" "$G"
onecli tokens create --vault mini --name mini --expires-in 5m    # 取输出里的 connect_token
ONECLI_HOME="$P" onecli connect - --no-profile --kind claude     # connect_token 从标准输入进
```

再改成 rapp 的写法：

```
sed -nE "s/^export ([A-Za-z0-9_]+)='(.*)'\$/\1=\2/p" "$P/agent.env" | grep -v '^ONECLI_' \
  | sed -e 's#127\.0\.0\.1:10255#{vault:10255}#' -e 's#=.*/gateway-ca\.pem$#={dir}/ca.pem#' -e 's#=.*/ca-bundle\.pem$#={dir}/roots-plus.pem#' \
  | sed -E '/^(NO_PROXY|no_proxy)=/s#$#,api.anthropic.com,http-intake.logs.us5.datadoghq.com#' > "$G/env"
cat "$P/gateway-ca.pem" > "$G/ca.pem"
echo mcp.plain.com > "$G/keys"
```

- `NO_PROXY` 里是不走金库的域名。放 3 类：模型的域名（金库中途睡了，正在跑的 AI 还能说话）、只认 OAuth 的 MCP、AI 工具的遥测。上面写的是 Claude Code 的，别家的自己加。
- `keys` 写这一组有哪几家的钥匙，一行一个域名。那台的 `rapp ctx ls` 会在 MCP 那行写「金库有钥匙」。可以不写。

## 4. 给出去

那台要用设备密码登录过这台。没有的话：在这台运行 `rapp connect`，把连接串粘贴到那台的「添加设备」里，连上一次。

```
rapp auth give mini ~/rapp/local/auth-src/mini --for 7d
```

- 名字要和那台的设备名一模一样，也可以写它指纹的前 8 位。不认 9 位 ID。写错了会列出登录过的设备。
- 不写 `--for` 就是 7 天，最长 90 天。
- 这台自己的 AI 也要用：`rapp auth give <本机名字> <目录>`。
- 给完把 `auth-src` 里这两个目录删掉，下次要给再发一张新的。

## 5. 在那台上用

```
rapp auth run -- claude
```

命令前面加上 `rapp auth run --` 就行。它每次先问一下金库那台：收回了、到期了、那台睡了，命令都不会运行，退出码是 125。

第一次它按中心服务的记录找金库，那台要在本机的设备列表里。找不到就写明：`rapp auth run --from <设备> -- claude`。之后它只认这一台。

MCP 的地址和占位值写在项目自己的配置里，比如 Claude Code 的 `.mcp.json`：

```json
{"mcpServers":{"plain":{"type":"http","url":"https://mcp.plain.com/mcp","headers":{"Authorization":"Bearer placeholder"}}}}
```

## 6. 到期和收回：两头都要做

```
rapp auth ls                              # 给了谁，哪台到期了
rapp auth take mini                       # rapp 这一头：不再送，线也断
onecli agents list                        # 找到那张通行证的 id
onecli agents disconnect <id> --yes       # 金库这一头：通行证作废
```

**金库这一头才是真的撤掉。** 通行证自己不会过期。`rapp auth ls` 写着「已到期，记得在金库里撤」的，都要去撤。

怀疑通行证漏了：先在金库里撤，再 `take`。

## 换一台电脑当金库

1. 旧的那台还在：逐台 `rapp auth take`，再在金库里撤掉通行证。
2. 新的那台装好金库，`rapp auth give <设备> <目录>`。旧的那台已经不在了，就加上 `--move`。
3. 每台用的主机运行一次 `rapp auth run --from <新的那台> -- <命令>`。它们不会自己换过去，这是有意的：免得别人改一条记录，就把它们引走。

## 看记录

- 谁来取过：`rapp auth ls --log`。
- 用了哪把钥匙、访问了哪里：在浏览器打开 `http://localhost:10254`，看那一组的 Activity。

## 不通的时候

| 看到什么 | 怎么办 |
| --- | --- |
| 金库那台连不上，可能睡了 | 唤醒个人电脑。要一直能用，就打开它的「不锁屏」，并让它不睡 |
| 命令跑到一半连接断开 | 多半也是那台睡了。醒来几秒后再试 |
| 407 | 通行证在金库里撤掉了，重新发一张 |
| 公网地址都是 403 | 见第 1 节第 2 步 |
| 端口别的电脑也连得到 | 让 OneCLI 只听 `127.0.0.1`：去掉 `.env` 里的 `ONECLI_BIND_HOST` |
| 上游说没有授权 | 这一组里没有这家的钥匙，或者 `--host` 写得不对 |

## 要知道的

- 个人电脑要醒着，别的主机才用得了金库里的钥匙。
- 拿着通行证，也能用个人电脑的网络出口上网。只给自己的设备。
- `rapp auth run` 在 Windows 上暂不支持。
