# 公共中转试用申请（设计）

日期：2026-12-11 · 分支 `feat/trial-queue`

## 要做什么

首页「自建中转」下面加一块：没有服务器的人可以申请试用公共中转（限 100 个名额，文案写明，不计数）。填邮箱提交；管理员用 `rapprelay-admin queue` 取回申请，逐个决定开通。

## 用户定下的（按对话顺序，后面的覆盖前面的）

- 提交进清单，不走 mailto；管理员在 `rapprelay-admin` 里处理（不做网页后台）。
- Cloudflare 不建数据库、不额外申请资源；用 Worker 已有的东西。
- 存储是一个**只追加、不修改**的文件：每行「申请时间 邮箱」。
- 读这个文件要 **Admin Key**；Key 放在环境变量（Worker secret `TRIAL_ADMIN_KEY`），不写进代码；`rapprelay-admin queue` 每次运行让管理员手动输入。
- 首页不显示剩余名额，不做计数，保持静态。
- 不经过中转（中途做过"存在中转硬盘上"的版本，已撤掉，见"放弃的方案"）。

## 设计

**Worker（`website/trial-api.mjs`）**

- `POST /api/trial`，JSON `{email}`：同源检查；限流复用 `ACTIVATE_LIMIT`（键前缀 `trial:`，与激活各算各的）；邮箱规则与 `rapprelay-admin check_email` 相同（共用 `website/trial-email-cases.json`）；追加一行 `<ISO 时间> <邮箱>`；回 `{ok:true}`。重复提交照样追加，由 CLI 去重。
- `GET /api/trial/file` + `Authorization: Bearer <Admin Key>`：回整个文件（text/plain，no-store）。Key 未设置或短于 32 个字符时谁都读不了；比较前先做 SHA-256，不泄露时间信息。
- 存储：Worker 自带的 Durable Object `TrialLog`（SQLite），在 Worker 配置的 `exports` 里声明，部署时自动建，不需要在账户里另建资源。只有 append 和 read 两个入口，没有改、删。上限 100000 行（防灌，不是名额）。

**首页（`website/trial.js`、`index.html`）**：静态块：标题、说明、邮箱框、「申请试用」按钮。成功后换成「已收到。开通后会收到一封激活信。」；格式不对、限流、网络错误给一句提示，表单保留。三种语言。

**`rapprelay-admin queue`**：输入 Admin Key（getpass，不回显、不保存）→ 取回文件 → 每行再校验时间和邮箱，去重 → 对每个邮箱查中转上的状态（未开通 / 已发激活信 / 已开通）→ 列表 → 对「未开通」的按申请顺序问 y/回车/q，y 走现有 `add` 的开通流程。状态不另存：以中转上的用户为准。跳过的人下次还会列出来。

**隐私页**：加「申请公共中继试用」一节；改掉"我们不运营转发这些内容的服务器"。

## 安全

- 传输：浏览器→Worker、CLI→Worker 都是 HTTPS。
- 写：任何人都能追加（这是功能），按 IP 限流 10 次/分钟，单行 ≤300 字符、不能含换行；灌满 100000 行后不再收。
- 读：只有持 Admin Key 的人。Key 是 256 位随机数，只在 Worker secret 和管理员手里。
- 存：邮箱明文存在 Cloudflare 的 Durable Object 里，只追加、不删除。
- 下游：CLI 对文件每一行都重新校验（时间格式、邮箱规则），防止被篡改的行进 Gmail 信头或终端。

## 补充（2026-12-27，公共中继）

这份规格里的申请块、清单和 `queue` 都已做完；首页的申请块和跳转链接一直是 `hidden`，等公共中继开起来。补了两处，详见 `2026-12-27-rapp-public-relay-design.md`：

- **打开申请的开关**【我定的】：`website/trial.js` 的 `TRIAL_OPEN`。`false`（现在）时首页和以前一样藏着；改成 `true` 再部署，申请块和跳转链接就出来。不用部署时的环境变量，免得哪次部署漏了。
- **公共中继防滥用**：relay 加了按用户的速度和每天流量、单条中继的时长、只转 TLS 记录四个上限，公共中继的取值在 `docker/relay/public/config.json`。中继本来就不存内容。
- 首页写的「限 100 个名额」不变；relay 上 `max_tenants` 设 200，留一倍给还没激活和重置的。

## 放弃的方案

- D1 / KV 存储：用户要求不额外申请资源。
- 存在中转硬盘（Worker 经激活 TCP 通道交给中转）：安全审查发现中转入口不认来人（可绕过网站直接灌）、Cloudflare 到中转是明文 TCP，修起来要共享密钥加加密；用户改为只追加文件方案。
- 剩余名额计数、排位：用户要求首页静态。
