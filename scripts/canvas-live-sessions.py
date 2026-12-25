#!/usr/bin/env python3
"""画布「在干活」：只放 rapp 项目里此刻在干活、等确认的会话，跨设备，按大模块分泳道；停着等下一句的放右边「在等」，
做完的不放。每台设备的 Host 不管停没停都在「Host 与命令行」。

同一次顺带刷新旁边的「昨天今天接下来」，怎么算见 scripts/canvas_days.py。那张出错不影响这张。

用法：scripts/canvas-live-sessions.sh [--config 配置] [--dry-run] [--canvas 画布文件]（测试用：[--repo 仓库] [--now 秒]）
- 配置（JSON，字段见 docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md §10.1.1）：不写 --config 就是
  canvas/在干活.board.json，rapp 项目自己的「在干活」：泳道、范围、小修编号都在那份里，下面几条说的是它。
  配置里写了 container 的，是通用的会话运行看板（RAPP-261224-02）：只接使用方画布里的那一个容器，规则见 scripts/session_board.py。
- 设备：rapp load 列出的，加上中心服务设备名表里的（测试设备除外）。读不了的跳过，名字写在画布底部。
- 每个会话一条记录：kind「会话位置」，key「live:<泳道>:<设备>/<终端>」，layer personal，ref.session 指向那个会话，
  所以画布页把它画成会话卡片，点一下进那个终端（画布规格 §10.1）。实时卡片只留记录的标题，设备和 Host 因此写在标题里。
- 上一次推过、这一次不在了（或换了泳道）的，推同一个 id、带 gone 的一条，卡片消失。和上次一样的不推。
- 画布文件是生成的，不进 git（.gitignore）。有会话的泳道才占一行，没有的收成底下一行字。没变就不写。
- 可以每分钟跑：上一次没跑完就不再跑；屏幕和 git 的结果有缓存（临时目录里，删了也没事）。
"""
import datetime, fcntl, glob, hashlib, json, os, re, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

import canvas_days
import session_board

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# 会话多半开在主 checkout 里，worktree 也都在它下面；这个脚本自己可能在某个 worktree 里跑。
MAIN = REPO.split("/.worktrees/")[0]
KIND = session_board.KIND
AI = {"claude", "agy", "opencode", "codex", "gemini", "grok", "cursor-agent", "aider"}
CONFIG = os.path.join(REPO, "canvas", "在干活.board.json")
# 下面几个由配置给（configure）：项目（gather 的 scope）；泳道：键、名字、代码目录（最长的那个算）、屏幕和标题里的词；
# 判断不出、Host 自己的泳道键；小修编号的正则和清单文件。
SCOPE, LANES, NAME, NONE, HOSTS, FIX, FIXES = "", [], {}, "unknown", "host", None, ""
CARD_W, GAP, PAD, ROW_H, SPACE, WAIT_W, MIN_CARDS = 200, 12, 20, 116, 12, 320, 3


CACHE = os.path.join(tempfile.gettempdir(), f"rapp-canvas-live-{os.getuid()}.json")  # 别的配置各用一份，见 main
NAMES = os.path.expanduser(os.environ.get("RAPP_LOCAL", "~/rapp/local")) + "/device-names.json"
# rApp 的数据目录也叫 rapp（~/rapp/agent、~/rapp/diag…），它不是仓库。
DATA = r"agent|diag|files|devices|shared|local|clipboard"
cache = {}


class Stop(Exception):
    """这一次不做了：什么都还没推、没写。"""


def configure(cfg):
    """整张画布模式的配置：泳道和范围不再写死在这里（RAPP-261224-02）。"""
    global SCOPE, LANES, NAME, NONE, HOSTS, FIX, FIXES
    g = cfg["group"]
    SCOPE = cfg["scope"]
    LANES = [(l["key"], l["name"], l.get("dirs") or [], l.get("words")) for l in g["lanes"]]
    NAME = {k: n for k, n, _, _ in LANES}
    NONE, HOSTS = g.get("none", "unknown"), g.get("hosts", "host")
    if NONE not in NAME or HOSTS not in NAME:
        raise ValueError("group.none 和 group.hosts 要是 group.lanes 里的键")
    fx = cfg.get("fixes") or {}
    FIX, FIXES = (re.compile(fx["pattern"], re.I) if fx.get("pattern") else None), fx.get("file", "")


def run(args, cwd=None, timeout=8, stdin=None):
    try:
        p = subprocess.run(args, cwd=cwd, input=stdin, capture_output=True, text=True, timeout=timeout)
        return p.returncode, p.stdout
    except Exception as e:  # noqa: BLE001
        return 1, str(e)


def rapp_json(*args):
    """最后一行是 JSON 的那份回答（失败时前面还有一行给人看的话）。
    只按 LF 分行：splitlines 连 U+2028 这些也当换行，终端名里带一个，JSON 就断了。"""
    for line in reversed(run(["rapp", *args, "--json"])[1].split("\n")):
        try:
            return json.loads(line)
        except ValueError:
            continue
    return None


def cached(key, ttl, make):
    """缓存里没过期的，或者现算一份。"""
    hit = cache.get(key)
    if not hit or hit["at"] + ttl < time.time():
        hit = cache[key] = {"at": time.time(), "v": make()}
    return hit["v"]


def each(fn, items):
    with ThreadPoolExecutor(12) as pool:
        return list(pool.map(fn, items))


def devices():
    """[(编号, 名字, 是不是这台)]。rapp load 只列加过的设备；中心服务知道的其余设备在 rApp 缓存的设备名表里（只读）。"""
    out = {d["id"]: (d["id"], d.get("name") or d["id"], bool(d.get("local"))) for d in (rapp_json("load") or {}).get("devices", []) if d.get("id")}
    try:
        with open(NAMES, encoding="utf-8") as f:
            names = {i: (e.get("name") or "").strip() for i, e in json.load(f).get("names", {}).items()}
    except (OSError, ValueError, AttributeError):
        names = {}
    many = list(names.values())
    for i, n in names.items():
        # 同一个名字三台以上的，是自动测试留下的（test-a），不问。
        if n and many.count(n) < 3 and i not in out:
            out[i] = (i, n, False)
    return list(out.values()) or [("", "本机", True)]


def read_terms(want=lambda dev, name: True):
    """[(设备编号, 名字, 是不是这台, 终端列表)]，要先登录的设备名，不在线的设备名。want 说不要的设备不读。"""
    devs = [d for d in devices() if d[2] or want(d[0], d[1])]
    got = each(lambda d: rapp_json("term", "ls") if d[2] else rapp_json("term", "ls", d[0]), devs)
    out, locked, away = [], [], []
    for (dev, name, local), ls in zip(devs, got):
        if not ls or not ls.get("ok"):
            if local:
                raise Stop("读不到这台的终端")
            (locked if "密码" in (ls or {}).get("message", "") else away).append(name)
            continue
        out.append((ls.get("device") or dev, name, local, ls.get("terms", [])))
    return out, sorted(locked), sorted(away)


def sessions():
    """(会话, 要先登录的设备名, 不在线的设备名)。会话是在干活、等确认、在等的 AI 会话，和每台的 Host。"""
    read, locked, away = read_terms()
    out, terms = [], {}
    for dev, name, local, ls in read:
        for t in ls:
            terms[f'{dev}/{t["id"]}'] = t
            ps, st = t.get("ps") or {}, t.get("st") or {}
            state, host = ps.get("state") or st.get("state"), bool(t.get("host_agent"))
            prog = (t.get("ai") or {}).get("prog") or t.get("fg") or ""
            if not host and (state not in ("working", "blocked", "idle") or (prog not in AI and not ps.get("app"))):
                continue
            by = t.get("by") or {}
            out.append({"dev": dev, "device": name, "local": local, "id": t["id"], "name": t.get("name", ""), "cwd": t.get("cwd", ""),
                        "state": state or "idle", "since": ps.get("since") or 0, "msg": ps.get("msg", ""), "note": t.get("note", ""),
                        "seq": [ps.get("seq"), st.get("seq")], "kids": [c.get("title", "") for c in ps.get("children", [])],
                        "host": host, "by": f'{by.get("dev") or dev}/{by["term"]}' if by.get("term") else "", "by_name": by.get("name", "")})
    for s in out:
        boss = terms.get(s["by"], {})
        s["boss"] = (s["by_name"] or boss.get("name", "")) if boss.get("host_agent") else ""
        s["crew"] = os.path.join(boss.get("cwd", ""), "crew") if s["local"] and s["by"].startswith(s["dev"] + "/") and boss.get("cwd") else ""
    return out, locked, away


def screen(s):
    """这一屏的字。会话没动过（状态号、最后一句都一样）就用上次读的，最多 10 分钟。"""
    key = json.dumps(["screen", s["dev"], s["id"], s["seq"], s["msg"], s["state"]], ensure_ascii=False)

    def read():
        code, out = run(["rapp", "term", "read", s["id"] if s["local"] else f'{s["dev"]}/{s["id"]}', "--lines", "60"])
        return out if code == 0 else ""

    return cached(key, 600, read)


def sheet_of(s, text):
    """Host 写给它的任务单：crew/<名字>-task.md，或屏幕上提到的那份，或名字对得上的唯一一份。"""
    if not s["crew"]:
        return ""
    said = re.findall(r"crew/([A-Za-z0-9._-]+-task\.md)", text)
    near = glob.glob(os.path.join(glob.escape(s["crew"]), f'*{glob.escape(s["name"])}*-task.md')) if s["name"] else []
    tries = [os.path.join(s["crew"], n) for n in [f'{s["name"]}-task.md', *said[:1]]] + (near if len(near) == 1 else [])
    return next((p for p in tries if os.path.isfile(p)), "")


def slug(url):
    m = re.search(r"[:/]([^/:]+/[^/]+?)(?:\.git)?/?$", (url or "").strip())
    return m.group(1).lower() if m else ""


def project():
    """rapp 仓库的「所有者/名字」：rapp ctx 的登记，没有就看这个仓库的 origin。"""
    def ask():
        return slug((rapp_json("ctx", "ls", SCOPE) or {}).get("repo")) or slug(run(["git", "remote", "get-url", "origin"], cwd=MAIN)[1])
    return cached("project", 3600, ask)


def in_rapp(s, text, repo):
    """凭什么说它是 rapp 项目的；不是就是空串。"""
    if s["local"] and os.path.isdir(s["cwd"]):
        url = cached("remote " + s["cwd"], 3600, lambda: run(["git", "remote", "get-url", "origin"], cwd=s["cwd"])[1])
        if slug(url):
            return "目录的 git remote" if slug(url) == repo else ""
    if s["sheet"]:
        with open(s["sheet"], encoding="utf-8") as f:
            if re.search(r"git/rapp(?![\w-])|" + re.escape(repo), f.read()):
                return "任务单里写着 rapp 仓库"
    name = re.escape(repo.split("/")[-1])
    # 路径里有一段就叫 rapp，后面不是数据目录；家目录下的 ~/rapp 本身也不算。
    path = re.sub(r"^(/Users/[^/]+|/home/[^/]+|/root|[A-Za-z]:[/\\]Users[/\\][^/\\]+)[/\\]rapp(?=$|[/\\](" + DATA + r")([/\\]|$))", "", s["cwd"])
    if re.search(rf"[/\\]{name}([/\\]|$)", path, re.I):
        return "目录名"
    if re.search(re.escape(repo) + r"(?![\w-])", text, re.I):
        return "屏幕上有仓库地址"
    if FIX and FIX.search(s["name"] + "\n" + s["note"]):
        return "名字是小修编号"
    return ""


def fixes():
    """小修清单（配置的 fixes.file，rapp 是 tasks/small-fixes.md）里的编号和标题。"""
    path = os.path.join(REPO, FIXES) if FIX and FIXES else ""
    text = open(path, encoding="utf-8").read() if path and os.path.isfile(path) else ""
    return {m.group(1).upper(): m.group(2).strip() for m in re.finditer(r"^- \[.\] (" + FIX.pattern + r") \| [^|]* \| ([^|]*)", text, re.M | re.I)} if text else {}


def task_of(s, text, known):
    """属于哪个任务：Host 自己，或任务单标题，或小修编号和标题，或终端备注，或终端名字。"""
    if s["host"]:
        return f'Host {s["name"]}'
    if s["sheet"]:
        with open(s["sheet"], encoding="utf-8") as f:
            head = next((l for l in f if l.strip()), "")
        return re.sub(r"^#+\s*", "", head).strip()
    m = FIX and (FIX.search(s["name"] + "\n" + s["note"]) or FIX.search(text))
    if m:
        return (m.group(0).upper() + " " + known.get(m.group(0).upper(), "")).strip()
    return s["note"] or s["name"] or "没有名字的会话"


def title_of(s, task):
    return f'{s["device"]} · {s["boss"]} 派的：{task}' if s["boss"] else f'{s["device"]}：{task}'


def lane_by_path(path):
    path = re.sub(r"^\./", "", path.strip())
    hits = [(len(d), k) for k, _, dirs, _ in LANES for d in dirs if path.startswith(d)]
    return max(hits)[1] if hits else None


def changed(tree):
    """worktree 比 main 多改了哪些文件。"""
    wt = os.path.join(MAIN, ".worktrees", tree)
    files = set()
    for args in (["git", "diff", "--name-only", "main...HEAD"], ["git", "diff", "--name-only", "HEAD"]):
        code, out = run(args, cwd=wt)
        files |= set(filter(None, out.split("\n"))) if code == 0 else set()
    return sorted(files)


def judge(s, text, task):
    """(泳道键, 依据)。线索打分，不到 3 分是「判断不出」。一样多时先比强线索（任务单、名字、备注、正在做的那句、
    worktree），再比屏幕上一共说到几处；还一样才是「判断不出」。"""
    if s["host"]:
        return HOSTS, "Host 自己的会话"
    score, strong, seen, why = {}, {}, {}, {}

    def add(k, n, said, sure=False):
        score[k] = score.get(k, 0) + n
        strong[k] = strong.get(k, 0) + (n if sure else 0)
        why.setdefault(k, []).append(said)

    # 正在用的技能、正在跑的步骤在 msg 和 kids 里，比屏幕上滚过去的字可信。
    now = "\n".join([s["name"], s["note"], s["msg"], *s["kids"]])
    for k, _, _, pat in LANES:
        if not pat:
            continue
        if s["sheet"] and re.search(pat, task):
            add(k, 5, "任务单标题提到", True)
        if re.search(pat, now):
            add(k, 4, "名字或正在做的事提到", True)
        n = len(re.findall(pat, text))
        if n:
            add(k, min(n, 3), f"屏幕上说到 {n} 处")
            seen[k] = seen.get(k, 0) + n
    trees = set(re.findall(r"\.worktrees/([A-Za-z0-9._-]+)", s["cwd"] + "\n" + text)) if s["local"] else set()
    for tree in sorted(t for t in trees if t != "release" and os.path.isdir(os.path.join(MAIN, ".worktrees", t)))[:6]:
        n = {}
        for k in filter(None, map(lane_by_path, cached("tree " + tree, 300, lambda t=tree: changed(t)))):
            n[k] = n.get(k, 0) + 1
        for k, c in n.items():
            add(k, 2 * min(c, 4), f"worktree {tree} 改了 {c} 个文件", True)
    n = {}
    for p in re.findall(r"(?:gui|rust|services|Sources|scripts|website|canvas)/[A-Za-z0-9_./-]+", text):
        k = lane_by_path(p)
        if k:
            n[k] = n.get(k, 0) + 1
    for k, c in n.items():
        add(k, min(c, 4), f"屏幕上有 {c} 处它的路径")
        seen[k] = seen.get(k, 0) + c
    # 屏幕上说得最多、而且是第二名两倍以上的，再加 2 分：每条泳道封顶 3 分，分不出谁是主角。
    most = sorted(seen.items(), key=lambda kv: -kv[1])
    if most and most[0][1] >= 4 and (len(most) == 1 or most[0][1] >= 2 * most[1][1]):
        add(most[0][0], 2, "屏幕上说得最多")
    rank = {k: (v, strong.get(k, 0), seen.get(k, 0)) for k, v in score.items()}
    top = sorted(rank, key=lambda k: rank[k], reverse=True)
    if not top or score[top[0]] < 3 or (len(top) > 1 and rank[top[0]] == rank[top[1]]):
        return NONE, "线索不够，或两处一样多"
    return top[0], "；".join(why[top[0]])


def doing(s):
    said = next((t.strip().split("\n")[0] for t in [s["msg"], *s["kids"]] if (t or "").strip()), "")
    return said[:80] or {"working": "在干活", "blocked": "在等人点头", "idle": "停着，等下一句", "done": "停着，等下一句"}.get(s["state"], "停着")


def frame(key, label, x, y, w, h, template, color=None):
    n = {"id": f"live-{key}", "type": "group", "x": x, "y": y, "width": w, "height": h, "label": label}
    if color:
        n["color"] = color
    n["rapp"] = {"v": 1, "role": "frame", "template": f"templates/{template}.yaml",
                 "source": {"gather": {"layers": ["personal"], "kind": [KIND], "key": f"live:{key}:"}},
                 "rules": "由 scripts/canvas-live-sessions.sh 推：每个会话一条「会话位置」，带 ref.session；不在干活了推 gone。"}
    return n


def layout(count, notes):
    """整张画布。count: {泳道键: 会话数}，「在等」的键是 wait；notes: 画布底部的几行话。"""
    busy = [k for k, *_ in LANES if count.get(k)]
    cards = max([MIN_CARDS, *(count[k] for k in busy)])
    w = PAD * 2 + cards * CARD_W + (cards - 1) * GAP
    nodes, y = [], 0
    for k in busy:
        nodes.append(frame(k, NAME[k], 0, y, w, ROW_H, "live-session"))
        y += ROW_H + SPACE
    if not busy:
        nodes.append({"id": "nobody", "type": "text", "x": 0, "y": 0, "width": w, "height": ROW_H, "text": "## 现在没有会话在干活"})
        y = ROW_H + SPACE
    quiet = "、".join(n for k, n, *_ in LANES if not count.get(k) and k != NONE)
    for i, line in enumerate([f"现在没人在做：{quiet}"] * bool(quiet) + notes):
        nodes.append({"id": "quiet" if i == 0 and quiet else f"note-{i}", "type": "text", "x": 0, "y": y, "width": w, "height": 48, "text": line})
        y += 48 + SPACE
    if count.get("wait"):
        # LABEL 40、卡片 56 高、间隔 12、底边 20
        h = max(y - SPACE, 40 + 68 * min(count["wait"], 6) - 12 + 20)
        nodes.append(frame("wait", "在等", w + SPACE, 0, WAIT_W, h, "live-waiting"))
    return {"rapp": {"v": 1, "kind": "source"}, "nodes": nodes, "edges": []}


def kept():
    """中心那边现在还亮着的、这个脚本推的记录：{id: 记录}。读不到就停，免得把没变的全推一遍、该去掉的漏掉。"""
    got = each(lambda k: run(["rapp", "gather", "ls", "--scope", SCOPE, "--kind", KIND, "--key", k, "--json"]), ["live:", "today:"])
    if any(code != 0 for code, _ in got):
        raise Stop("读不到中心服务里的记录")
    last = {}
    for line in "\n".join(out for _, out in got).split("\n"):
        try:
            r = json.loads(line)
        except ValueError:
            continue
        if isinstance(r, dict) and r.get("id") and r.get("seq", 0) >= last.get(r["id"], {}).get("seq", 0):
            last[r["id"]] = r
    return {i: r for i, r in last.items() if not r.get("gone")}


def write(path, text):
    """先写旁边的临时文件再换过去：中途断了，原来那份还在。"""
    tmp = f"{path}.{os.getpid()}.tmp"
    try:
        with open(tmp, "w", encoding="utf-8") as f:
            f.write(text)
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.unlink(tmp)


SAME = ("layer", "kind", "title", "key", "state", "text", "fields")


def days(day, repo, active):
    """(要推的「在做」记录, 画布文字, 三栏里放了什么)。active: 此刻在干活的 rapp 会话，Host 自己的不算。"""
    facts = cached(canvas_days.signature(repo, day), 3600, lambda: canvas_days.facts(repo, day))
    old, live, new, plan, left = canvas_days.choose(facts, active)
    recs = [s["rec"] for s in live]
    text = json.dumps(canvas_days.layout(day, old, live, new, plan, left, KIND), ensure_ascii=False, indent=1) + "\n"
    show = lambda cards: [f'{c["title"]}（{c["from"]}）' for c in cards]  # noqa: E731
    return recs, text, {"昨天做完的": show(old), "今天在做的": [f'在做：{r["title"]}（{r["ref"]["session"]}）' for r in recs] + show(new),
                        "接下来的计划": show(plan), "没放下的": dict(zip(("昨天", "在做", "今天合并", "接下来"), left))}


def read(path):
    if not os.path.isfile(path):
        return ""
    with open(path, encoding="utf-8") as f:
        return f.read()


def refresh(path, dry, root, at, days_name="昨天今天接下来.canvas"):
    """返回「昨天今天接下来」没刷新的原因，刷新了就是空串。"""
    now, known, recs, count, rows, active = int(time.time()), fixes(), [], {}, [], []
    repo = project()
    found, locked, away = sessions()
    texts = each(lambda s: "" if s["host"] else "\n".join([s["msg"], *s["kids"], screen(s)]), found)
    others = 0
    for s, text in zip(found, texts):
        s["sheet"] = sheet_of(s, text)
        mine = "每台的 Host 都放" if s["host"] else in_rapp(s, text, repo)
        if not mine:
            others += 1
            continue
        task = task_of(s, text, known)
        lane, why = judge(s, text, task)
        key = "wait" if s["state"] == "idle" and not s["host"] else lane
        sess = f'{s["dev"]}/{s["id"]}'
        count[key] = count.get(key, 0) + 1
        recs.append({
            "v": 1, "id": "live-" + re.sub(r"[^A-Za-z0-9]+", "-", f"{sess}-{key}"), "at": s["since"] or now, "layer": "personal",
            "kind": KIND, "title": title_of(s, task)[:80], "key": f"live:{key}:{sess}", "state": s["state"], "ref": {"session": sess},
            "text": f'{doing(s)} · {NAME[lane]}（{why}）'[:500],
            "fields": {"lane": lane, "session": sess, "name": s["name"], "device": s["device"], "host": s["boss"]}})
        rows.append({"session": sess, "device": s["device"], "name": s["name"], "state": s["state"], "lane": NAME[lane],
                     "title": recs[-1]["title"], "doing": doing(s), "why": why, "rapp": mine})
        if s["state"] in ("working", "blocked") and not s["host"]:
            # 实时卡片第二行已经有设备名，标题先写 Host 和事情，设备放最后。没起名的终端（zsh-3）写它在做哪一块。
            what = NAME[lane] if re.fullmatch(r"(zsh|bash|fish|sh|pwsh|cmd)(-\d+)?", task) and lane != NONE else task
            title = (f'{s["boss"]} 派的：' if s["boss"] else "") + f'{what[:50]} · {s["device"]}'
            # 它在哪个分支上：worktree 的名字，或任务单的名字。已经合了一部分的，只留会话这张。
            trees = re.findall(r"\.worktrees[/\\]([\w.-]+)", s["cwd"]) + [os.path.basename(s["sheet"])[:-len("-task.md")]] * bool(s["sheet"])
            active.append({"ids": [s["name"], task, *(f"{k}/{t}" for t in trees for k in ("feat", "fix"))], "since": s["since"], "rec": {
                **recs[-1], "id": "today-" + re.sub(r"[^A-Za-z0-9]+", "-", sess), "title": title[:80], "key": f"today:{sess}"}})
    notes = [f"另有 {others} 个别的项目的会话没显示"] * bool(others)
    miss = [f'{"、".join(locked)}（要先登录）'] * bool(locked) + [f'{"、".join(away)}（不在线）'] * bool(away)
    notes += ["读不到：" + "；".join(miss)] * bool(miss)

    old = kept()
    # 等人点头的先放，再按开始得晚的。
    active.sort(key=lambda a: (a["rec"]["state"] != "blocked", -a["since"], a["rec"]["id"]))
    path2, text2, board, bad = os.path.join(os.path.dirname(os.path.abspath(path)), days_name or "-"), "", None, ""
    try:
        if days_name:
            more, text2, board = days(datetime.date.fromtimestamp(at or now), root, active)
            recs += more
    except Exception as e:  # noqa: BLE001
        bad = str(e) or type(e).__name__
    ids = {r["id"] for r in recs} | ({i for i in old if i.startswith("today-")} if bad else set())
    push = [r for r in recs if any(r.get(k) != old.get(r["id"], {}).get(k) for k in SAME)]
    gone = [{**{k: r[k] for k in ("v", "id", "ref", *SAME) if k in r}, "at": now, "gone": True} for i, r in old.items() if i not in ids]
    text = json.dumps(layout(count, notes), ensure_ascii=False, indent=1) + "\n"
    was, was2 = read(path), read(path2)
    if not dry:
        # 一次推完：要么都记上，要么一条都没记；记上了才写画布。
        if push or gone:
            lines = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in push + gone)
            code, out = run(["rapp", "gather", "add", "--stdin", "--scope", SCOPE, "--json"], stdin=lines)
            if code != 0:
                raise Stop("记录没推上：" + " ".join(out.split())[:200])
        if text != was:
            write(path, text)
        if days_name and not bad and text2 != was2:
            write(path2, text2)
    print(json.dumps({"at": now, "sessions": rows, "notes": notes, "push": len(push), "gone": [g["id"] for g in gone],
                      "canvas": "变了" if text != was else "没变", "days": board,
                      "days_canvas": "没刷新" if bad else "不画" if not days_name else "变了" if text2 != was2 else "没变"}, ensure_ascii=False, indent=1))
    return bad


def board_terms(cfg):
    """容器模式要的终端（读到的设备上的每一个）和读到了的设备编号。"""
    show = cfg["show"]
    read, locked, away = read_terms(lambda dev, name: session_board.on_devices(dev, name, show["devices"]))
    terms, readable = [], set()
    for dev, name, _, ls in read:
        readable.add(dev)
        for t in ls:
            ps, st = t.get("ps") or {}, t.get("st") or {}
            prog = (t.get("ai") or {}).get("prog") or t.get("fg") or ""
            # 权限框里的东西（ps.ask）不读：要跑的命令不送画布。
            terms.append({"dev": dev, "device": name, "id": t["id"], "name": t.get("name", ""), "cwd": t.get("cwd", ""),
                          "state": ps.get("state") or st.get("state") or "idle", "since": ps.get("since") or 0,
                          "msg": ps.get("msg", ""), "agent": prog in AI or bool(ps.get("app")), "dead": bool(t.get("dead"))})
    return terms, readable, locked, away


def refresh_board(cfg, path, dry, at):
    """容器模式：推这块看板的记录，接上容器，写模板。出错抛 Stop，什么都没推、没写。"""
    now, cid = at or int(time.time()), cfg["container"]
    was = read(path)
    if not was:
        raise Stop(f"没有画布 {path}")
    try:
        text = session_board.wire(was, cid)
    except ValueError as e:
        raise Stop(str(e)) from None
    terms, readable, locked, away = board_terms(cfg)
    code, out = run(["rapp", "gather", "ls", "--scope", cfg["scope"], "--kind", KIND, "--key", f"board:{cid}:", "--json"])
    if code != 0:
        raise Stop("读不到中心服务里的记录")
    last = {}
    for line in out.split("\n"):
        try:
            r = json.loads(line)
        except ValueError:
            continue
        if isinstance(r, dict) and r.get("id") and r.get("seq", 0) >= last.get(r["id"], {}).get("seq", 0):
            last[r["id"]] = r
    old = {i: r for i, r in last.items() if not r.get("gone")}
    push, gone, shown = session_board.board(cfg, terms, readable, old, now)
    tpl_path = os.path.join(os.path.dirname(os.path.abspath(path)), "templates", session_board.template_name(cid) + ".yaml")
    tpl, tpl_was = session_board.template(cid, session_board.groups(cfg, shown)), read(tpl_path)
    if not dry:
        if push or gone:
            lines = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in push + gone)
            code, out = run(["rapp", "gather", "add", "--stdin", "--scope", cfg["scope"], "--json"], stdin=lines)
            if code != 0:
                raise Stop("记录没推上：" + " ".join(out.split())[:200])
        if tpl != tpl_was:
            os.makedirs(os.path.dirname(tpl_path), exist_ok=True)
            write(tpl_path, tpl)
        if text != was:
            write(path, text)
    miss = [f'{"、".join(locked)}（要先登录）'] * bool(locked) + [f'{"、".join(away)}（不在线）'] * bool(away)
    rows = [{"session": r["ref"]["session"], "group": r["fields"]["group"], "state": r["state"], "at": r["at"], "title": r["title"],
             "text": r["text"]} for r in sorted(shown, key=lambda r: (session_board.natural(r["fields"]["group"]), r["fields"]["rank"], r["id"]))]
    print(json.dumps({"at": now, "sessions": rows, "notes": ["读不到：" + "；".join(miss)] * bool(miss), "push": len(push),
                      "gone": [g["id"] for g in gone], "canvas": "变了" if text != was else "没变",
                      "template": "变了" if tpl != tpl_was else "没变"}, ensure_ascii=False, indent=1))


def main(argv):
    def opt(name, default):
        return argv[argv.index(name) + 1] if name in argv else default

    global CACHE
    conf = os.path.abspath(opt("--config", CONFIG))
    try:
        cfg = session_board.load(conf)
        if cfg["mode"] == "lanes":
            configure(cfg)
    except (ValueError, KeyError, TypeError, re.error) as e:
        print(f"画布没刷新：配置不对：{e}", file=sys.stderr)
        return 1
    path = os.path.abspath(opt("--canvas", cfg["canvas"]))
    if conf != os.path.abspath(CONFIG):
        # 每份配置各有自己的锁和缓存：两块看板每分钟各跑各的，不互相挡。
        CACHE = CACHE[:-len(".json")] + "-" + hashlib.sha1(conf.encode()).hexdigest()[:10] + ".json"
    lock = open(CACHE + ".lock", "w")  # noqa: SIM115
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        print("上一次还没跑完，这次不跑", file=sys.stderr)
        return 0
    try:
        with open(CACHE, encoding="utf-8") as f:
            cache.update(json.load(f))
    except (OSError, ValueError):
        pass
    try:
        if cfg["mode"] == "container":
            refresh_board(cfg, path, "--dry-run" in argv, int(opt("--now", 0)))
            return 0
        bad = refresh(path, "--dry-run" in argv, opt("--repo", REPO), int(opt("--now", 0)), cfg.get("days"))
        if bad:
            print(f"「昨天今天接下来」没刷新：{bad}", file=sys.stderr)
            return 1
    except Exception as e:  # noqa: BLE001
        print(f"画布没刷新：{e or type(e).__name__}", file=sys.stderr)
        return 1
    finally:
        for k in [k for k, v in cache.items() if v["at"] + 3600 < time.time()]:
            del cache[k]
        try:
            write(CACHE, json.dumps(cache, ensure_ascii=False))
        except OSError:
            pass
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
