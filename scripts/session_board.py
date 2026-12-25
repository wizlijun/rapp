#!/usr/bin/env python3
"""通用的会话运行看板（RAPP-261224-02，画布规格 §10.1.1）：使用方指定的画布和容器里，每个 agent 会话一张卡。

这一份只有不碰外面的部分（配置、分组、筛选、状态、要推的记录、模板、接容器），scripts/canvas-live-sessions.py 读终端、
推记录、写文件时调它；测试见 scripts/test-session-board.py。

- 分组：配置里的正则，会话名字里第一个匹配到的那一段就是组名；一个会话只进一组；匹配不上的进「未分组」。rApp 不带任何编号格式。
- 范围：会话的工作目录在 show.dirs 的某个目录下，设备在 show.devices 里（名字或编号）；不配就是全部。只是筛选，不是权限。
- 状态：在干活 working、等确认 blocked、空闲 idle（AI 程序一轮做完的 done 和出错停下的 error 都算空闲）、已结束 ended。
  终端关掉（或程序退出、回到命令行）算已结束：卡片变灰，写结束时间，按 keep 留着，到期推 gone。设备读不到时不算结束。
- 等确认：记录的 text 只在等确认时写程序的那一句；权限框里要跑的命令（ps.ask）从来不读，不进记录。
- 时间：记录的 at 是状态最后一次变化的时间。显示的状态没变就沿用上一条记录的 at；变了取 rapp 给的 since（它比上一条晚、不晚于
  现在时），没有就取看到变化的这一刻。上一条记录从中心服务读回来，看板自己不另存状态。
"""
import datetime, json, os, re

KIND = "会话位置"
STATES = ("working", "blocked", "idle")
RANK = {"blocked": 0, "working": 1, "idle": 2, "ended": 3}
SAME = ("layer", "kind", "title", "key", "state", "text", "fields")
RULES = "由 scripts/canvas-live-sessions.sh --config 推：每个 agent 会话一条「会话位置」，带 ref.session；关掉的变成已结束，到期推 gone。"


def slug(s):
    return re.sub(r"[^A-Za-z0-9]+", "-", s).strip("-")


def load(path):
    """读配置并补上默认值；不对就抛 ValueError，话是给人看的。canvas 按配置文件所在的目录算。"""
    try:
        with open(path, encoding="utf-8") as f:
            cfg = json.load(f)
    except OSError as e:
        raise ValueError(f"读不了配置 {path}：{e.strerror}") from None
    except ValueError as e:
        raise ValueError(f"配置 {path} 不是 JSON：{e}") from None
    if not isinstance(cfg, dict) or cfg.get("v") != 1:
        raise ValueError("配置的 v 要是 1")
    for k in ("canvas", "scope"):
        if not isinstance(cfg.get(k), str) or not cfg[k].strip():
            raise ValueError(f"配置里要写 {k}")
    cfg["canvas"] = os.path.join(os.path.dirname(os.path.abspath(path)), os.path.expanduser(cfg["canvas"]))
    group = cfg.setdefault("group", {})
    if not isinstance(group, dict):
        raise ValueError("group 要是一个对象")
    show = cfg.setdefault("show", {})
    if not isinstance(show, dict) or any(not isinstance(show.get(k, []), list) or not all(isinstance(x, str) for x in show.get(k, []))
                                         for k in ("dirs", "devices")):
        raise ValueError("show.dirs 和 show.devices 要是字符串的列表")
    show.setdefault("dirs", [])
    show.setdefault("devices", [])
    keep = cfg.setdefault("keep", "day")
    if keep != "day" and (not isinstance(keep, int) or isinstance(keep, bool) or keep < 0):
        raise ValueError('keep 要是 "day" 或者不小于 0 的秒数')
    if "container" in cfg:
        if not isinstance(cfg["container"], str) or not cfg["container"].strip():
            raise ValueError("container 要写画布里那个容器的 id")
        if not isinstance(group.get("pattern"), str) or not group["pattern"]:
            raise ValueError("group.pattern 要写一个正则，比如 ABC-\\d+")
        try:
            re.compile(group["pattern"])
        except re.error as e:
            raise ValueError(f"group.pattern 不是合法的正则：{e}") from None
        group.setdefault("none", "未分组")
        cfg["mode"] = "container"
    else:
        if not isinstance(group.get("lanes"), list) or not group["lanes"]:
            raise ValueError("不写 container 时，group.lanes 要列出泳道（整张画布由看板生成）")
        cfg["mode"] = "lanes"
    return cfg


def group_of(name, rx):
    """名字里第一个匹配到的那一段；没有就是 None。"""
    m = rx.search(name or "")
    return m.group(0) if m else None


def _norm(p):
    return (p or "").replace("\\", "/").rstrip("/")


HOME = r"(?:/Users/[^/]+|/home/[^/]+|/root|[A-Za-z]:/Users/[^/]+)"


def in_dirs(cwd, dirs):
    """cwd 在 dirs 的某一个下面（就是它也算）。~ 开头的在每台设备的家目录下找：Mac、Linux、Windows 都行。"""
    if not dirs:
        return True
    c = _norm(cwd)
    flags = re.I if re.match(r"^[A-Za-z]:/", c) else 0
    for d in map(_norm, dirs):
        if d == "~" or d.startswith("~/"):
            pat = HOME + re.escape(d[1:]) + r"(?:/|$)"
        elif d:
            pat = re.escape(d) + r"(?:/|$)"
        else:
            continue
        if re.match(pat, c, flags):
            return True
    return False


def on_devices(dev, name, devices):
    return not devices or dev in devices or (name or "") in devices


def expiry(end, keep):
    """已结束的卡片哪一刻消失：day 是结束那天的本地午夜之后（第二天不再出现），数字是结束后多少秒。"""
    if keep == "day":
        day = datetime.date.fromtimestamp(end) + datetime.timedelta(days=1)
        return int(datetime.datetime(day.year, day.month, day.day).timestamp())
    return end + keep


def rec_id(cid, sess):
    return f"board-{slug(cid)}-{slug(sess)}"


def shown_state(state):
    return "idle" if state in ("done", "error") else state


def card(cfg, t, prev, now):
    """一个在跑的会话的记录。t: {dev, device, id, name, cwd, state, since, msg}。"""
    cid, sess = cfg["container"], f'{t["dev"]}/{t["id"]}'
    state = shown_state(t["state"])
    if prev and prev.get("state") == state:
        at = prev.get("at") or now
    else:
        since, floor = int(t.get("since") or 0), int(prev.get("at") or 0) if prev else 0
        at = since if floor < since <= now else now
    group = group_of(t["name"], re.compile(cfg["group"]["pattern"])) or cfg["group"]["none"]
    return {"v": 1, "id": rec_id(cid, sess), "at": at, "layer": "personal", "kind": KIND,
            "title": f'{t["name"] or "没有名字的会话"} · {t["device"]}'[:80], "key": f"board:{cid}:{sess}", "state": state,
            "ref": {"session": sess}, "text": (t.get("msg") or "").strip()[:200] if state == "blocked" else "",
            "fields": {"group": group, "session": sess, "name": t["name"], "device": t["device"], "rank": RANK[state]}}


def gone_of(r, now):
    return {**{k: r[k] for k in ("v", "id", "ref", *SAME) if k in r}, "at": now, "gone": True}


def board(cfg, terms, readable, old, now):
    """(要推的记录, 要推的 gone, 现在图上的记录)。
    terms: 读到的设备上的每个终端，{dev, device, id, name, cwd, state, since, msg, agent, dead}；
    readable: 这一次读到终端的设备编号；old: 中心服务里还亮着的记录 {id: 记录}（别的看板的不算）。"""
    cid, show, keep = cfg["container"], cfg["show"], cfg["keep"]
    prefix = f"board:{cid}:"
    old = {i: r for i, r in old.items() if str(r.get("key", "")).startswith(prefix)}
    live, filtered = {}, set()
    for t in terms:
        sess = f'{t["dev"]}/{t["id"]}'
        if not (on_devices(t["dev"], t["device"], show["devices"]) and in_dirs(t["cwd"], show["dirs"])):
            filtered.add(sess)
        elif t.get("agent") and not t.get("dead") and shown_state(t["state"]) in STATES:
            r = card(cfg, t, old.get(rec_id(cid, sess)), now)
            live[r["id"]] = r
    push = [r for r in live.values() if any(r.get(k) != old.get(r["id"], {}).get(k) for k in SAME) or r["at"] != old.get(r["id"], {}).get("at")]
    gone, ended = [], []
    for i, r in old.items():
        if i in live:
            continue
        sess = (r.get("ref") or {}).get("session", "")
        dev, fields = sess.split("/")[0], r.get("fields") or {}
        if sess in filtered or not on_devices(dev, fields.get("device", ""), show["devices"]):
            gone.append(gone_of(r, now))
        elif dev not in readable:
            continue
        elif r.get("state") == "ended":
            (gone.append(gone_of(r, now)) if now >= expiry(r.get("at") or now, keep) else ended.append(r))
        elif now >= expiry(now, keep):
            gone.append(gone_of(r, now))
        else:
            e = {**{k: v for k, v in r.items() if k != "seq"}, "at": now, "state": "ended", "text": "",
                 "fields": {**fields, "rank": RANK["ended"], "badge": "已结束"}}
            push.append(e)
            ended.append(e)
    return push, gone, [*live.values(), *ended]


def natural(s):
    return [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", s)]


def groups(cfg, shown):
    """图上有卡片的组，按编号的自然顺序；「未分组」放最后。"""
    none = cfg["group"]["none"]
    got = sorted({(r.get("fields") or {}).get("group") or none for r in shown} - {none}, key=natural)
    return got + [none] * any(((r.get("fields") or {}).get("group") or none) == none for r in shown)


def template_name(cid):
    return f"session-board-{slug(cid) or 'x'}"


def template(cid, names):
    """这块看板的模板：组是行（只列图上有的，顺序就是 names），行里等确认的排最前，已结束的排最后；已结束的是 idle，画灰。"""
    q = lambda s: json.dumps(s, ensure_ascii=False)  # noqa: E731
    return "\n".join([
        f"# 由 scripts/canvas-live-sessions.sh --config 生成，组变了就重写；别手改。",
        f"id: {template_name(cid)}", "v: 1", "title: 会话运行看板", "unit: key", f"needs: {{ kind: [{KIND}] }}", "layout:",
        "  x: { order: fields.rank }", f"  y: {{ category: fields.group, values: [{', '.join(map(q, names))}] }}", "  structure: none",
        "card: { title: title, sub: text, badge: fields.badge }",
        "tone: { field: state, map: { working: ok, blocked: bad, idle: idle, ended: idle } }", "limits: { cards: 200 }", ""])


def wire(text, cid):
    """把容器 cid 接到看板上：模板和数据来源。位置、大小、名字都不动。没变就原样返回。"""
    doc = json.loads(text)
    for n in doc.get("nodes", []):
        if n.get("id") != cid:
            continue
        if n.get("type") != "group":
            raise ValueError(f"画布里 id 是 {cid} 的不是容器")
        want = {**(n.get("rapp") or {}), "v": 1, "role": "frame", "template": f"templates/{template_name(cid)}.yaml",
                "source": {"gather": {"layers": ["personal"], "kind": [KIND], "key": f"board:{cid}:"}}, "rules": RULES}
        if n.get("rapp") == want:
            return text
        n["rapp"] = want
        return json.dumps(doc, ensure_ascii=False, indent=1) + "\n"
    raise ValueError(f"画布里没有 id 是 {cid} 的容器：先在画布上放一个容器（rapp canvas add），把它的 id 写进配置的 container")
