"""画布「昨天今天接下来」：三栏按当天日期现算。由 canvas-live-sessions.py 顺带刷新，不单独跑。

- 昨天做完的、今天已经合进 main 的：main 上「merge: 说明（分支）」的合并、「release: 版本」（一天的几版合成一张）、
  small-fixes 里那天改成 [x] 而没有对应合并的，还不满再放直接提交到 main 的。
- 今天在做的：此刻在干活、等确认的 rapp 会话，由 canvas-live-sessions.py 判断好交过来（key「today:」的记录，点了进终端）。
- 接下来：todo 里有期限的、small-fixes 里没做的、分支还没合过的计划、真机检查（合成一张）、最近的 todo 尾巴。
- 每栏最多 6 张，每张第二行写出处。标题是提交和清单里的原话，去掉分支和括号，太长就留第一句。
"""
import datetime, glob, os, re, subprocess

TOP, MIN_DONE = 6, 3  # 一栏最多几张；今天这栏里，会话再多也给合并留几张
PLAN_DAYS, TODO_DAYS, DUE_DAYS = 14, 7, 60
W, CARD_W, CARD_H, STEP = 430, 390, 86, 96
MINOR = re.compile(r"clippy|编译|导入|门禁|测试|文档|规格|计划")
CHECK = re.compile(r"真机|实机|实机验证")
FIX = re.compile(r"^- \[(.)\] (SF-\d{6}-\d+) \| [^|]* \| ([^|]*)")


def git(repo, *args):
    p = subprocess.run(["git", "-c", "core.quotepath=off", *args], cwd=repo, capture_output=True, text=True, timeout=15)
    if p.returncode != 0:
        raise RuntimeError("git 读不出来：" + " ".join(p.stderr.split())[:120])
    return p.stdout


def lines(path):
    if not os.path.isfile(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [l.rstrip("\n") for l in f]  # 只按 LF 分行，U+2028 这些不算


def plain(s, most=42):
    """一句话标题：去掉代码记号，太长先留第一句，再长就截。"""
    s = re.sub(r"[`*]|^#+\s*", "", s).strip().rstrip("。；：")
    if len(s) > most:
        first = re.split(r"[，；。]", s)[0]
        s = first if len(first) >= 6 else s
    return s if len(s) <= most else s[: most - 1] + "…"


def heading(s):
    s = re.sub(r"^#+\s*", "", s)
    while re.search(r"（[^（）]*）", s):
        s = re.sub(r"（[^（）]*）", "", s)
    return s.strip()


def signature(repo, day):
    """这些都没变，算出来的就一样。"""
    files = [os.path.join(repo, "tasks", n) for n in ("small-fixes.md", "todo.md")] + [os.path.join(repo, "docs/superpowers/plans"), __file__]
    return " ".join(["days", repo, str(day), git(repo, "rev-parse", "main").strip(), *(str(os.stat(p).st_mtime_ns) for p in files if os.path.exists(p))])


def facts(repo, day):
    """{"yesterday": [...], "today": [...], "next": [[...], ...]}，每张 {"title", "from", "ids"}，要紧的在前。"""
    prev = day - datetime.timedelta(days=1)
    fixes = {}
    for i, l in enumerate(lines(os.path.join(repo, "tasks/small-fixes.md")), 1):
        m = FIX.match(l)
        if m:
            fixes[m.group(2)] = {"n": i, "done": m.group(1) == "x", "title": m.group(3).strip(), "line": l}
    return {"yesterday": done(repo, prev, fixes), "today": done(repo, day, fixes), "next": ahead(repo, day, fixes)}


def log(repo, day, *args):
    """那一天的提交，新的在前。前后多取一天再按本机日期筛，免得时区差半天。"""
    one = datetime.timedelta(days=1)
    out = git(repo, "log", "main", f"--since={day - one}T00:00:00", f"--until={day + one + one}T00:00:00", "--format=%x1e%h%x1f%ct%x1f%s%x1f", *args)
    got = [c.split("\x1f") for c in out.split("\x1e")[1:]]
    got = [c for c in got if datetime.date.fromtimestamp(int(c[1])) == day]
    return sorted(got, key=lambda c: -int(c[1]))


def done(repo, day, fixes):
    merges, versions, seen = {}, [], ""
    for h, _, s, _ in log(repo, day):
        v = re.match(r"release: (\d+\.\d+\.\d+)$", s)
        if v:
            versions.append((v.group(1), h))
        m = re.match(r"merge: (.+)（([\w./-]+)）$", s)
        if m and "/" in m.group(2):
            merges.setdefault(m.group(2), []).append((m.group(1), h))
    cards = []
    if versions:
        versions = sorted(set(versions), key=lambda v: [int(x) for x in v[0].split(".")])
        head = versions[0][0].rsplit(".", 1)[0] + "."
        names = [versions[0][0]] + [v.replace(head, "", 1) if v.startswith(head) else v for v, _ in versions[1:]]
        many = f"{len(versions)} 版" if len(versions) > 1 else ""
        hs = [h for _, h in versions]
        cards.append({"title": "发了 " + "、".join(names) + (f"，共 {many}" if many else ""), "from": " · ".join(hs[-4:]), "ids": []})
    big, small = [], []
    for branch, got in merges.items():
        fid = re.search(r"sf-\d{6}-\d+", branch, re.I)
        fid = fid.group(0).upper() if fid else ""
        seen += f" {fid} " + " ".join(h for _, h in got)
        where = ([f'small-fixes 第 {fixes[fid]["n"]} 行'] if fid in fixes else []) + [h for _, h in got[:3]]
        (small if MINOR.search(got[0][0]) else big).append({"title": plain(got[0][0]), "from": " · ".join(where), "ids": [branch, *[fid] * bool(fid)]})
    cards += big
    for fid, h in ticked(repo, day).items():
        f = fixes.get(fid)
        if f and f["done"] and fid not in seen and not any(x in f["line"] for x in seen.split()):
            cards.append({"title": plain(f["title"]), "from": f'small-fixes 第 {f["n"]} 行 · {h}', "ids": [fid]})
    cards += small
    for h, _, s, _ in log(repo, day, "--first-parent", "--no-merges"):
        if not re.match(r"merge|release|chore|test|ci|docs\((tasks|website)\)", s, re.I):
            cards.append({"title": plain(re.sub(r"^\w+(\([^)]*\))?[:：]\s*", "", s)), "from": h, "ids": []})
    return cards


def ticked(repo, day):
    """那天在 small-fixes 里从没勾变成 [x] 的：{编号: 提交}。"""
    out = {}
    for h, _, _, diff in log(repo, day, "-p", "-U0", "--no-merges", "--", "tasks/small-fixes.md"):
        was = set(re.findall(r"^-- \[x\] (SF-\d{6}-\d+)", diff, re.M))
        for fid in re.findall(r"^\+- \[x\] (SF-\d{6}-\d+)", diff, re.M):
            if fid not in was:
                out.setdefault(fid, h)
    return out


def ahead(repo, day, fixes):
    """接下来的，分五堆：有期限的、小修、计划、真机检查、todo 尾巴。"""
    open_ = sorted((f, fid) for fid, f in ((k, v) for k, v in fixes.items() if not v["done"]) for f in [("安全" not in f["title"], f["n"])])
    small = [{"title": plain(fixes[fid]["title"]), "from": f'small-fixes 第 {fixes[fid]["n"]} 行', "ids": [fid]} for _, fid in open_]

    merged, plans = git(repo, "log", "main", "--merges", "--format=%s"), []
    for p in sorted(glob.glob(os.path.join(repo, "docs/superpowers/plans/20*.md")), reverse=True):
        name = os.path.basename(p)[:-3]
        try:
            age = (day - datetime.date.fromisoformat(name[:10])).days
        except ValueError:
            continue
        if not 0 <= age <= PLAN_DAYS:
            continue
        text = "\n".join(lines(p))
        # 计划里的勾多半没人打，所以看分支合没合过；没写分支的说不准，不放。
        branch = re.search(r"\b(?:feat|fix)/[a-z0-9-]+", text)
        left = len(re.findall(r"^\s*- \[ \]", text, re.M))
        if not branch or not left or re.search(re.escape(branch.group(0)) + r"(?![\w-])", merged):
            continue
        title = re.sub(r"\s*(Implementation Plan|实现计划|实施计划)\s*$", "", text.split("\n")[0])
        plans.append({"title": plain(heading(title)), "from": f"计划 {name} · 剩 {left} 步", "ids": [branch.group(0)]})

    path = os.path.join(repo, "tasks/todo.md")
    secs, born = [], []
    if os.path.isfile(path):
        born = [int(t) for t in re.findall(r"^committer-time (\d+)$", git(repo, "blame", "--line-porcelain", "--", "tasks/todo.md"), re.M)]
    for i, l in enumerate(lines(path), 1):
        if re.match(r"#{2,3} ", l):
            secs.append({"title": l, "open": []})
        elif secs and re.match(r"\s*- \[ \]", l):
            secs[-1]["open"].append((i, born[i - 1] if i <= len(born) else 0))
    due, check, rest, had = [], [], [], set()
    for s in secs:
        if not s["open"] or s["title"] in had:
            continue
        had.add(s["title"])
        n, t = s["open"][0][0], max(t for _, t in s["open"])
        date = re.search(r"有期限：(20\d\d-\d\d-\d\d)", s["title"])
        card = {"title": plain(heading(s["title"]).replace("有期限：", "")), "from": f'todo 第 {n} 行 · 剩 {len(s["open"])} 条', "ids": []}
        if date:
            if (datetime.date.fromisoformat(date.group(1)) - day).days <= DUE_DAYS:
                due.append((date.group(1), card))
        elif (day - datetime.date.fromtimestamp(t)).days <= TODO_DAYS:
            (check if CHECK.search(s["title"]) else rest).append((-t, n, len(s["open"]), card))
    device = []
    if check:
        rows = sorted(n for _, n, _, _ in check)
        more = "、".join(map(str, rows[:3])) + (" 行等" if len(rows) > 3 else " 行")
        device = [{"title": f"最近改的 {len(check)} 处，到真机上过一遍", "from": f"todo 第 {more} · 共 {sum(c for _, _, c, _ in check)} 条", "ids": []}]
    rest = [{**c, "title": "收尾：" + c["title"]} for _, _, _, c in sorted(rest, key=lambda r: r[:2])]
    return [[c for _, c in sorted(due, key=lambda d: d[0])], small, plans, device, rest]


def choose(f, now):
    """三栏各放哪几张。now: 此刻在做的 [{"ids": 编号和分支, ...}]，要紧的在前。返回 (昨天, 会话, 今天, 接下来, 没放下的各几件)。"""
    busy = " ".join(i for s in now for i in s["ids"]).lower()

    def free(cards):
        return [c for c in cards if not any(re.search(re.escape(i.lower()) + r"(?![\w-])", busy) for i in c["ids"])]

    old, new = f["yesterday"], free(f["today"])
    live = now[: TOP - min(len(new), MIN_DONE)]
    piles = [free(p) for p in f["next"]]
    # 每堆先占几张，免得一堆把别的全挤掉；还空着再按顺序补。
    first = [c for p, n in zip(piles, (2, 3, 2, 1, 1)) for c in p[:n]][:TOP]
    plan = first + [c for p in piles for c in p if c not in first][: TOP - len(first)]
    left = (len(old) - TOP, len(now) - len(live), len(new) - (TOP - len(live)), sum(map(len, piles)) - len(plan))
    return old[:TOP], live, new[: TOP - len(live)], plan, [max(0, n) for n in left]


def layout(day, old, live, new, plan, left, kind):
    """整张画布。会话那几张由 key「today:」的记录画，这里只给框。"""
    prev = day - datetime.timedelta(days=1)
    more = lambda n: f" · 还有 {n} 件" if n else ""  # noqa: E731
    top = 40 + (48 + 68 * len(live) + 10 if live else 0)
    h = max(40 + TOP * STEP + 10, top + len(new) * STEP + 10)
    nodes = []
    cols = [(1, f"昨天做完的 · {prev:%m-%d}{more(left[0])}", None, old, 40, "昨天没有合并，也没有发版"),
            (2, f"今天在做的 · {day:%m-%d}{more(left[2])}", "4", new, top, "" if live else "今天还没有合并，也没有会话在干活"),
            (3, f"接下来的计划{more(left[3])}", "3", plan, 40, "清单里没有没做完的")]
    for i, label, color, cards, y, none in cols:
        x = (i - 1) * (W + 16)
        nodes.append({"id": f"col-{i}", "type": "group", "x": x, "y": 0, "width": W, "height": h, "label": label, **({"color": color} if color else {})})
        if i == 2 and live:
            nodes.append({"id": "now", "type": "group", "x": x + 20, "y": 40, "width": CARD_W, "height": 48 + 68 * len(live),
                          "label": "在做" + (f" · 另外 {left[1]} 个看「在干活」" if left[1] else ""),
                          "rapp": {"v": 1, "role": "frame", "template": "templates/live-waiting.yaml",
                                   "source": {"gather": {"layers": ["personal"], "kind": [kind], "key": "today:"}},
                                   "rules": "由 scripts/canvas-live-sessions.sh 推：此刻在干活的会话一条，带 ref.session；不在干活了推 gone。"}})
        texts = [f'### {c["title"]}\n{c["from"]}' for c in cards] or [none] * bool(none)
        for j, t in enumerate(texts):
            nodes.append({"id": f"c{i}-{j + 1}", "type": "text", "x": x + 20, "y": y + j * STEP, "width": CARD_W, "height": CARD_H, "text": t})
    return {"rapp": {"v": 1, "kind": "source"}, "nodes": nodes, "edges": []}
