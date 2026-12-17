#!/usr/bin/env python3
"""画布「bpml」（红军版）：Host 派出去的每件活画成一条从左到右的流程，三条泳道是东家、外环 Host、内环小弟。

照 Host 的构思（lab/bpml-hongjun-concept.md）：每件活一个容器，远看只剩它的标题和一句状态；拉近是
交代 → 任务单 → 小弟 → 验收 → 结束，旁边是决策（小弟自己定的、等东家定的）和问题（外部 / 需求理解 / 决策三类）。
顶上一行：「现在 N 件在跑，最该看 3 件」。底下一行：各台 Host 在干什么。

用法：scripts/canvas-bpml.py [--project 项目]… [--repo 项目仓库目录] [--host-dir Host 目录] [--home 项目] [--dry-run]
      [--canvas 画布文件]（测试用：[--now 秒]；--host 和 --host-dir 一样）
- 哪些项目：写了 --project 就是这几个（可以写几次）；没写就是 rapp ctx ls --all 里本机有目录、目录里有
  canvas/templates/bpml-flow.yaml 的每个项目（放了模板就算要这张画布）；读不到项目时只画 rapp（本仓库）。
- 项目的仓库：--repo（只写了一个项目时），没写就用 rapp ctx ls 里本机的目录。画布写到 <仓库>/canvas/bpml.canvas，
  记录推进 scope <项目>。--canvas 只给测试和只画一个项目时用。
- Host 目录：--host-dir，没写就是这台 Host 终端的目录（rapp term ls 里 host_agent 的那个）。
- 活归哪个项目：任务单的标题、开头东家那句、RECORD 里这件活的几行（交代、派、合并、交回）写了项目名；或者任务单里写了
  项目仓库的路径；或者小弟的终端开在项目仓库（或它的 worktree）里。一件活可以归几个项目；哪个都不沾的归 --home（默认 rapp）。
- 几台 Host 往同一个项目推：记录的 key 带设备号（bpml:<设备号>:<活>:<哪张>），每件活还有一条 kind「bpml-task」的汇总
  （key bpml-task:<设备号>:<活>）。画布里放这台的活，加上同一个项目里别的 Host 推上来的活（照它们的汇总画容器，卡片按 key 取）。
  只收回（gone）自己设备号的记录，和旧版不带设备号的记录。记录的 id 在中心服务里是全局的，所以 id 带项目名
  （bpml-<项目>-<设备号>-<活>-<哪张>）：同一件活归两个项目时各是各的。
- 读（只读）：Host 目录的 crew/*-task.md、crew/*-report.md、RECORD.md、ASK.md、PREDICT.md；rapp term ls（这台）；
  别的设备的 Host 用 canvas-live-sessions.py 的 sessions() 读。只放最近 3 天、最多 8 件，在做的先放。
- 每张卡片是一条 kind「bpml」的记录（layer personal），key「bpml:<设备号>:<活>:<哪张>」，带出处（文件和行，或提交号）。
  小弟那张带 ref.session：终端还开着，点了进终端；结束了点开是它的汇报（报告的结论和路径）。决策、问题点开是报告里那一段。
  连线是 rel「bpml-flow」的关系记录。上一次推过、这一次没有的，推 gone。和上次一样的不推。
- 抽不出来的地方只放标题和出处，不编；不调模型。
- 画布文件是生成的，不进 git。没变就不写；出错什么都不推、不写，原来的画布不动。
"""
import datetime, fcntl, glob, importlib.util, json, os, re, subprocess, sys, tempfile, time, urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
KIND, TASK_KIND, REL, HOME = "bpml", "bpml-task", "bpml-flow", "rapp"
TEMPLATE = os.path.join("canvas", "templates", "bpml-flow.yaml")
DAYS, MOST, STEPS, NOTES, WAITS = 3, 8, 3, 3, 2
# 和 rust/canvas/src/derive.rs 的同名常量一样：容器的边、标题栏、栏头、行头、卡片。
PAD, LABEL, HEAD_H, HEAD_W, GAP, CARD_W, CARD_H = 20, 40, 32, 140, 12, 200, 56
COLS = ["start", "sheet", "crew", "gate", "end", "decide", "issue"]
COL_W, SPACE, TOP_H = 260, 60, 150
FRAME_W = PAD * 2 + HEAD_W + GAP + len(COLS) * COL_W
LOCK = os.path.join(tempfile.gettempdir(), f"rapp-canvas-bpml-{os.getuid()}.lock")
SAME = ("layer", "kind", "title", "key", "state", "text", "fields", "ref", "link", "at")


def load_live():
    """canvas-live-sessions.py 里的读法（rapp 命令、写文件、各台的会话）：文件名带横线，按路径载入。"""
    sys.path.insert(0, HERE)
    spec = importlib.util.spec_from_file_location("canvas_live", os.path.join(HERE, "canvas-live-sessions.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


live = load_live()
Stop = live.Stop


# ---- 读 Host 目录 ------------------------------------------------------------------------------------------------------

def lines_of(path):
    try:
        with open(path, encoding="utf-8") as f:
            return f.read().split("\n")
    except OSError:
        return []


def plain(s):
    """去掉 Markdown 的记号，留字。"""
    s = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", s)
    return re.sub(r"\s+", " ", re.sub(r"[*`]|^#+\s*", "", s)).strip()


def head(s, n=40):
    """一句话的开头：加粗的那段，或到第一个冒号、句号为止。"""
    m = re.match(r"\s*\*\*(.+?)\*\*", s)
    t = plain(m.group(1) if m else re.split(r"[：:。；;]", plain(s), maxsplit=1)[0])
    return t[:n] or plain(s)[:n]


def cut(s, n):
    return s if len(s) <= n else s[: n - 1] + "…"


def day_of(md, now):
    """「12-17」那天零点：今年的，在今天以后的算去年。只记到天，按零点算，免得把 3 天前那天整天算进来。"""
    today = datetime.date.fromtimestamp(now)
    m, d = map(int, md.split("-"))
    try:
        t = datetime.date(today.year, m, d)
    except ValueError:
        return 0
    if t > today:
        t = t.replace(year=today.year - 1)
    return int(datetime.datetime.combine(t, datetime.time(0, 0)).timestamp())


def record(host, now):
    """RECORD.md：每件活（任务单的名字）的派出、合并、交回，和派它之前东家交代的那条。"""
    rows = []
    for n, line in enumerate(lines_of(os.path.join(host, "RECORD.md")), 1):
        m = re.match(r"^- \[(接|办|结|还)\] (\d{1,2}-\d{1,2}) (.*)$", line.strip())
        if m:
            rows.append({"tag": m.group(1), "at": day_of(m.group(2), now), "text": m.group(3), "line": n})
    short = {}
    for r in rows:
        sheet = re.search(r"crew/([\w.-]+)-task\.md", r["text"])
        sent = re.search(r"(\S+) 派 (term:pty:[\w-]+)", r["text"])
        if r["tag"] == "办" and sheet:
            short[(sent.group(1) if sent else sheet.group(1)).lower()] = sheet.group(1)
    tasks = {}
    for i, r in enumerate(rows):
        if r["tag"] == "接":
            continue
        sheet = re.search(r"crew/([\w.-]+)-task\.md", r["text"])
        first = r["text"].split(" ", 1)[0].strip("，,：:").lower()
        slug = sheet.group(1) if sheet and r["tag"] == "办" else short.get(first) or (sheet.group(1) if sheet else first)
        t = tasks.setdefault(slug, {"sent": [], "ends": [], "asked": None})
        sent = re.search(r"派 (term:pty:[\w-]+)", r["text"])
        if r["tag"] == "办":
            t["sent"].append({**r, "term": sent.group(1) if sent else ""})
            if t["asked"] is None:
                t["asked"] = next((p for p in reversed(rows[:i]) if p["tag"] == "接"), False)
        else:
            t["ends"].append({**r, "commits": [c for c in re.findall(r"\b[0-9a-f]{7,40}\b", r["text"]) if re.search(r"\d", c)] if r["tag"] == "结" else []})
    return tasks


def sections(lines, pat):
    """标题合 pat 的节里第一层的条目：[(行号, 字)]。"""
    out, on = [], False
    for n, line in enumerate(lines, 1):
        h = re.match(r"^#{2,4}\s+(.*)", line)
        if h:
            on = bool(re.search(pat, h.group(1)))
            continue
        if on:
            m = re.match(r"^(?:- |\d+[.、] )(.*)", line)
            if m and plain(m.group(1)) and not re.fullmatch(r"(没有|无|没有卡住|不卡)[。.]?", plain(m.group(1))):
                out.append((n, m.group(1)))
    return out


def sheet_of(host, slug):
    path = os.path.join(host, "crew", f"{slug}-task.md")
    lines = lines_of(path)
    title = next((plain(l) for l in lines if l.startswith("# ")), slug)
    said = next(((n, m.group(1)) for n, l in enumerate(lines[:12], 1) for m in [re.match(r"^(?:东家|峻哥)[^：:\n]{0,24}[：:]\s*(.+)", l)] if m), None)
    return {"path": path, "title": title, "said": said, "steps": sections(lines, r"^要做"),
            "checks": sum(1 for l in lines if re.match(r"^- 验收[：:]", l)), "mtime": int(os.path.getmtime(path))}


def report_of(host, slug):
    path = os.path.join(host, "crew", f"{slug}-report.md")
    if not os.path.isfile(path):
        return None
    lines = lines_of(path)
    accept = next(((n, l) for n, l in reversed(list(enumerate(lines, 1))) if re.match(r"^验收（Host", l)), None)
    result = sections(lines, r"^(结果|结论)")
    if not result:
        # 「结果」下面不是条目的，取它下面第一段话。
        for i, l in enumerate(lines):
            if re.match(r"^#{2,3}\s+(结果|结论)", l):
                result = [(j + 1, lines[j]) for j in range(i + 1, min(i + 6, len(lines))) if lines[j].strip() and not lines[j].startswith("#")][:1]
                break
    return {"path": path, "mtime": int(os.path.getmtime(path)), "accept": accept, "result": result,
            "decide": sections(lines, r"定的|决定|说明"), "issue": sections(lines, r"卡在|没验证|没修|已知的边界|没做的")}


def asks(host):
    """ASK.md 里还没答复的：[(行号, 字)]。"""
    return [(n, l[6:]) for n, l in enumerate(lines_of(os.path.join(host, "ASK.md")), 1) if l.startswith("- [ ] ")]


EXT = r"网络|API|额度|超时|连不上|被拦|拒绝|auto mode|代理|不在线|密码|登录|负载|偶发|Windows 机器|真机|密钥|没订阅|权限"
NEED = r"理解|需求|误解|看错|原意|不是要|口径|范围|东家说|东家又说"


def kind_of(text):
    """问题按红军的三类：外部、需求理解、决策（执行或设计时定错了、没验证、没修）。"""
    return "外部" if re.search(EXT, text, re.I) else "需求理解" if re.search(NEED, text) else "决策"


# ---- 每件活 -----------------------------------------------------------------------------------------------------------

def rel(host, path):
    return os.path.relpath(path, host)


def url(path):
    return "file://" + urllib.parse.quote(path)


def where(host, path, n):
    return f"出处：{rel(host, path)} 第 {n} 行"


def dev_key(dev):
    """设备号放进 key 和 id：只留字母数字、横线、下划线。"""
    return re.sub(r"[^\w-]", "-", dev) or "dev"


def task(host, slug, rec, terms, dev, open_asks, now):
    """一件活的卡片、连线和状态。"""
    d = dev_key(dev)
    s = sheet_of(host, slug)
    rp = report_of(host, slug)
    sent = rec.get("sent") or []
    ends = rec.get("ends") or []
    last_sent = sent[-1] if sent else None
    end = ends[-1] if ends and (not last_sent or ends[-1]["line"] > last_sent["line"]) else None
    term = (last_sent or {}).get("term", "")
    t = terms.get(term) if term else None
    state = ((t or {}).get("ps") or {}).get("state") or ((t or {}).get("st") or {}).get("state") if t else None
    # 还列在 rapp term ls 里就是终端还开着（done 是说完一轮、停着）。
    alive = t is not None
    base = s["mtime"]
    cards, links = [], []

    def card(part, lane, col, title, state, text, src, ref=None, badge=None):
        r = {"v": 1, "id": f"bpml-{d}-{slug}-{part}", "at": base + len(cards), "layer": "personal", "kind": KIND,
             "title": cut(title, 80), "key": f"bpml:{d}:{slug}:{part}", "state": state,
             "text": cut(text + ("\n" + src if src else ""), 500), "fields": {"lane": lane, "col": col, "task": slug, "dev": d}}
        if badge:
            r["fields"]["badge"] = badge
        # 总要带一个 ref：没带的，rapp gather add 会记上推它的那个终端，画布就把这张当成那个终端的卡片。
        r["ref"] = ref or {"url": url(os.path.join(host, "RECORD.md"))}
        cards.append(r)
        return r["key"]

    def link(a, b, label=""):
        links.append({"v": 1, "type": "link", "id": f"bpml-{d}-{slug}-l{len(links) + 1}", "at": base, "layer": "personal",
                      "kind": KIND, "key": f"bpml:{d}:{slug}:link-{len(links) + 1}", "link": {"from": a, "to": b, "rel": REL},
                      "ref": {"url": url(s["path"])},
                      **({"text": label} if label else {})})

    # 东家交代：任务单开头东家的原话，没有就是派它之前 RECORD 里的那条。
    asked = rec.get("asked")
    if s["said"]:
        k_start = card("start", "owner", "start", "○ 东家交代", "过了", plain(s["said"][1]), where(host, s["path"], s["said"][0]), {"url": url(s["path"])})
    elif asked:
        k_start = card("start", "owner", "start", "○ 东家交代", "过了", plain(asked["text"]), where(host, os.path.join(host, "RECORD.md"), asked["line"]))
    else:
        k_start = card("start", "owner", "start", "○ 东家交代", "过了", "（任务单和记录里都没写东家的原话）", where(host, s["path"], 1), {"url": url(s["path"])})

    k_sheet = card("sheet", "host", "sheet", f"任务单 {slug}", "过了", s["title"], where(host, s["path"], 1), {"url": url(s["path"])})
    steps = s["steps"]
    shown = steps if len(steps) <= STEPS else steps[: STEPS - 1]
    # 步骤没有各自的状态可读，跟着整件活：合了是过了，交回是没过，派出去了是在做。
    st = ("过了" if end["tag"] == "结" else "没过") if end else "在做" if last_sent else "没开始"
    for i, (n, text) in enumerate(shown, 1):
        card(f"step-{i}", "crew", "sheet", f"{i}. {head(text)}", st, plain(text), where(host, s["path"], n), {"url": url(s["path"])})
    if len(steps) > len(shown):
        n = steps[len(shown)][0]
        card("step-more", "crew", "sheet", f"还有 {len(steps) - len(shown)} 步", st, "看任务单「要做」", where(host, s["path"], n), {"url": url(s["path"])})

    # 小弟：终端还开着就是在做（等人点头算被拦）；结束了点开是汇报。
    words = {"working": "在干活", "blocked": "在等人点头"}
    if end:
        cst, cword = ("过了" if end["tag"] == "结" else "没过"), ("做完了" if end["tag"] == "结" else "交回了")
    elif alive:
        cst, cword = ("被拦" if state == "blocked" else "在做"), words.get(state, "停着")
    elif rp:
        cst, cword = "在验", "交了报告"
    elif last_sent:
        cst, cword = "在做", "终端已结束，没交报告"
    else:
        cst, cword = "没开始", "还没派"
    name = (t or {}).get("name") or (re.search(r"(\S+) 派 term:", last_sent["text"]).group(1) if last_sent and " 派 term:" in last_sent["text"] else slug)
    # 终端还开着时卡片自己会显示它最后说的话（画布的「在干活」卡片），这里写死一句，免得每分钟都推一次。
    said = plain(rp["result"][0][1]) if rp and rp["result"] else "终端还开着，点了进终端" if alive else ""
    src = where(host, rp["path"], rp["result"][0][0]) if rp and rp["result"] else where(host, os.path.join(host, "RECORD.md"), last_sent["line"]) if last_sent else ""
    ref = {}
    if term:
        ref["session"] = f"{dev}/{term}"
    if rp:
        ref["url"] = url(rp["path"])
    k_crew = card("crew", "crew", "crew", f"小弟 {name} · {cword}", cst, said or ("报告：" + rel(host, rp["path"]) if rp else "还没交报告"), src, ref or None)

    # 验收网关：Host 收活写在报告末尾的那行；没有就看 RECORD 的合并、交回。
    acc = rp["accept"] if rp else None
    if acc:
        line = acc[1]
        said_ = line.split("：", 1)[-1]
        # 收活的结论：RECORD 里合了、交回了为准；没有就看这一行说的是「都过、过 N 行」还是「没过」。
        gst = ("过了" if end["tag"] == "结" else "没过") if end else "过了" if re.search(r"都过|过了|过 ?\d+ ?行|行都过", said_) else "没过" if re.search(r"没过|不过", said_) else "在验"
        k_gate = card("gate", "host", "gate", f"◇ 验收 · {gst}", gst, plain(line.split("：", 1)[-1]), where(host, rp["path"], acc[0]), {"url": url(rp["path"])})
    elif end:
        gst = "过了" if end["tag"] == "结" else "没过"
        k_gate = card("gate", "host", "gate", f"◇ 验收 · {gst}", gst, plain(end["text"]), where(host, os.path.join(host, "RECORD.md"), end["line"]))
    else:
        gst = "在验" if rp else "没开始"
        k_gate = card("gate", "host", "gate", "◇ 验收 · " + ("等 Host 验" if rp else "还没到"), gst, f"验收 {s['checks']} 行（任务单）", where(host, s["path"], 1), {"url": url(s["path"])})

    if end and end["tag"] == "结":
        c = end["commits"]
        k_end = card("end", "host", "end", "● 合并 " + c[0][:9] if c else "● 合并了", "过了", plain(end["text"]), where(host, os.path.join(host, "RECORD.md"), end["line"]) + (("；提交 " + "、".join(c)) if c else ""), {"commit": c[0]} if c else None)
    elif end:
        k_end = card("end", "host", "end", "● 交回，没合", "没过", plain(end["text"]), where(host, os.path.join(host, "RECORD.md"), end["line"]))
    else:
        k_end = card("end", "host", "end", "● 还没合并", "没开始", "做完、验收过了才合进本机 main", where(host, s["path"], 1), {"url": url(s["path"])})

    k_redo = None
    if gst == "没过":
        k_redo = card("redo", "crew", "gate", "↺ 没过，返工", "没过", plain(end["text"]) if end else "看验收那一行", where(host, os.path.join(host, "RECORD.md"), end["line"]) if end else "")

    # 等东家定：ASK.md 里提到这件活、还没答复的；验收那行和交回那行里的「待东家定」「等东家定」。
    waits = []
    for n, text in open_asks:
        if re.search(rf"crew/{re.escape(slug)}-|\b{re.escape(slug)}\b", text):
            waits.append((re.sub(r"^\d{4}-\d{2}-\d{2}(\s+\d{1,2}:\d{2})?\s*", "", plain(text)), where(host, os.path.join(host, "ASK.md"), n), url(os.path.join(host, "ASK.md"))))
    if acc and re.search(r"[待等]东家定", acc[1]):
        waits.append((plain(re.split(r"[待等]东家定[：:]?", acc[1], maxsplit=1)[1]) or "看验收那一行", where(host, rp["path"], acc[0]), url(rp["path"])))
    if end and re.search(r"[待等]东家定", end["text"]):
        waits.append((plain(end["text"]), where(host, os.path.join(host, "RECORD.md"), end["line"]), None))
    k_wait = None
    for i, (text, src, u) in enumerate(waits[:WAITS], 1):
        k_wait = card(f"wait-{i}", "owner", "gate", "等东家定：" + head(text, 30), "等东家", text, src, {"url": u} if u else None)

    # 决策：报告里「我自己定的」「几个决定和原因」「说明」；问题：「卡在哪」「没验证的」「没修」……；Host 验收时说没修、没验的。
    for i, (n, text) in enumerate((rp or {}).get("decide", [])[:NOTES], 1):
        card(f"dec-{i}", "crew", "decide", "◇ " + head(text, 30), "决策", plain(text), where(host, rp["path"], n), {"url": url(rp["path"])})
    for i, (n, text) in enumerate((rp or {}).get("issue", [])[:NOTES], 1):
        k = kind_of(text)
        card(f"issue-{i}", "crew", "issue", "⚠ " + head(text, 30), k, plain(text), where(host, rp["path"], n), {"url": url(rp["path"])}, badge=k)
    if acc:
        bits = [b for b in re.split(r"[；;。]", acc[1].split("：", 1)[-1]) if re.search(r"没修|没做|没验证|没在真|没看", b) and not re.search(r"[待等]东家定|^\s*没过", b)]
        for i, b in enumerate(bits[:WAITS], 1):
            k = kind_of(b)
            card(f"host-issue-{i}", "host", "issue", "⚠ " + head(b, 30), k, plain(b), where(host, rp["path"], acc[0]), {"url": url(rp["path"])}, badge=k)

    link(k_start, k_sheet, "交代")
    link(k_sheet, k_crew, "派")
    link(k_crew, k_gate, "交回")
    # 不写字的线，画布写它的关系名（bpml-flow）：都写字。
    link(k_gate, k_end, "过了" if gst == "过了" else "过了才合")
    if k_redo:
        link(k_gate, k_redo, "没过")
    if k_wait:
        link(k_wait, k_gate, "等你定")

    running = not end
    rank = 3 if waits else 2 if gst == "没过" or cst == "被拦" else 1 if running else 0
    why = ("等东家定：" + head(waits[0][0], 24)) if waits else ("没过：" + head(end["text"], 24) if end and gst == "没过" else "被拦：在等人点头" if cst == "被拦" else "")
    status = why or ("合并了 " + end["commits"][0][:9] if end and end["tag"] == "结" and end["commits"] else "合并了" if end and end["tag"] == "结" else
                     f"小弟{cword}" if running else "交回了")
    activity = max([s["mtime"], (rp or {}).get("mtime", 0)] + [r["at"] for r in sent + ends])
    started = (sent[0]["at"] if sent else s["mtime"])
    # 归项目用的字：标题、东家那句、RECORD 里这件活的几行；任务单全文（找仓库路径）；小弟终端的目录。
    said_ = [s["title"], s["said"][1] if s["said"] else "", asked["text"] if asked else ""] + [r["text"] for r in sent + ends]
    return {"slug": slug, "dev": d, "title": s["title"], "cards": cards, "links": links, "running": running, "rank": rank, "why": why,
            "status": status, "activity": activity, "started": min(started, s["mtime"]), "alive": alive, "mine": True,
            "sheet": s["path"], "words": " ".join(x for x in said_ if x), "cwd": (t or {}).get("cwd") or ""}


# ---- 归项目、几台 Host -------------------------------------------------------------------------------------------------

def projects_of(t, known):
    """这件活归哪几个项目（known：项目名 → 本机目录，几个）。抽不出来就是空的，归 --home。"""
    text = "\n".join(lines_of(t["sheet"]))
    home_dir = os.path.expanduser("~")
    hits = set()
    for name, dirs in known.items():
        if re.search(rf"(?<![A-Za-z0-9_.-]){re.escape(name)}(?![A-Za-z0-9_-])", t["words"], re.I):
            hits.add(name)
            continue
        for d in (x.rstrip("/") for x in dirs if x):
            forms = [d] + (["~" + d[len(home_dir):]] if d.startswith(home_dir + "/") else [])
            if any(re.search(rf"{re.escape(f)}(?![A-Za-z0-9_.-])", text) for f in forms) or \
                    (t["cwd"] and (t["cwd"] == d or t["cwd"].startswith(d + "/"))):
                hits.add(name)
                break
    return sorted(hits)


def summary(t, host_name):
    """一件活的汇总（kind bpml-task）：别的 Host 照它画这件活的容器。"""
    keep = ("title", "status", "why", "rank", "running", "started", "activity")
    return {"v": 1, "id": f"bpml-task-{t['dev']}-{t['slug']}", "at": t["activity"], "layer": "personal", "kind": TASK_KIND,
            "title": cut(t["title"], 80), "key": f"bpml-task:{t['dev']}:{t['slug']}", "state": "在跑" if t["running"] else "结束",
            "text": t["why"] or t["status"], "fields": {"dev": t["dev"], "task": t["slug"], "host": host_name, **{k: t[k] for k in keep}},
            "ref": {"url": url(t["sheet"])}}


def theirs(alive, dev, since):
    """同一个项目里别的 Host 推上来的活：照它们的汇总，卡片是它们推的 bpml 记录。"""
    out = []
    for r in alive.values():
        f = r.get("fields") or {}
        if r.get("kind") != TASK_KIND or not f.get("dev") or f["dev"] == dev or f.get("activity", 0) < since:
            continue
        pre = f"bpml:{f['dev']}:{f.get('task', '')}:"
        cards = [c for c in alive.values() if c.get("kind") == KIND and "link" not in c and str(c.get("key", "")).startswith(pre)
                 and (c.get("fields") or {}).get("lane")]
        out.append({"slug": f.get("task", ""), "dev": f["dev"], "host": f.get("host") or f["dev"], "title": f.get("title") or r.get("title", ""),
                    "status": f.get("status", ""), "why": f.get("why", ""), "rank": f.get("rank", 0), "running": bool(f.get("running")),
                    "started": f.get("started", 0), "activity": f.get("activity", 0), "cards": cards, "links": [], "mine": False})
    return out


# ---- 画布 -------------------------------------------------------------------------------------------------------------

def rows_needed(cards):
    cells = {}
    for c in cards:
        k = (c["fields"]["lane"], c["fields"]["col"])
        cells[k] = cells.get(k, 0) + 1
    return max(cells.values() or [1])


def frame_label(t, i):
    """容器名：别的 Host 的活前面写 Host 的名字。"""
    who = "" if t["mine"] else f"{cut(t['host'], 12)} · "
    return f"{i}. {who}{cut(t['status'], 40)} · {cut(t['title'], 28)}"


def frame(t, i, x, y):
    n = rows_needed(t["cards"])
    row_h = n * (CARD_H + GAP) + GAP
    h = LABEL + HEAD_H + GAP + 3 * row_h + PAD
    # 远看只剩容器名，按容器宽度截断：状态放前面，标题截短。
    label = frame_label(t, i)
    return {"id": f"bpml-{t['dev']}-{t['slug']}", "type": "group", "x": x, "y": y, "width": FRAME_W, "height": h, "label": label,
            **({"color": "1"} if t["rank"] == 3 else {"color": "2"} if t["rank"] == 2 else {}),
            "rapp": {"v": 1, "role": "frame", "template": "templates/bpml-flow.yaml",
                     "source": {"gather": {"layers": ["personal"], "kind": [KIND], "key": f"bpml:{t['dev']}:{t['slug']}:"}},
                     "rules": "由 scripts/canvas-bpml.py 推：一件活的交代、任务单、小弟、验收、结束、决策、问题各一条 bpml 记录，连线是 bpml-flow 关系。"}}


def top_line(tasks, pick, total):
    """顶上一行（超级秘书）：现在几件在跑，最该看哪 3 件。"""
    names = "；".join(cut(t["title"], 16) for t in pick)
    head_ = f"现在 {total} 件在跑，最该看 {len(pick)} 件" + (f"：{names}" if pick else "：没有要你看的")
    lines = [f"## {head_}"] + [f"{i}. **{t['title']}** — {t['why'] or t['status']}" for i, t in enumerate(pick, 1)]
    return head_, "\n".join(lines)


def layout(tasks, pick, total, hosts, notes):
    W = FRAME_W * 2 + SPACE
    head_, text = top_line(tasks, pick, total)
    nodes = [{"id": "top", "type": "group", "x": 0, "y": 0, "width": W, "height": TOP_H, "label": head_},
             {"id": "top-text", "type": "text", "x": PAD, "y": LABEL, "width": W - 2 * PAD, "height": TOP_H - LABEL - PAD // 2, "text": text}]
    y, col_y = TOP_H + SPACE, [TOP_H + SPACE, TOP_H + SPACE]
    for i, t in enumerate(tasks):
        c = col_y.index(min(col_y))
        f = frame(t, i + 1, c * (FRAME_W + SPACE), col_y[c])
        nodes.append(f)
        col_y[c] += f["height"] + SPACE
    if not tasks:
        nodes.append({"id": "nothing", "type": "text", "x": 0, "y": y, "width": W, "height": 80, "text": f"## 最近 {DAYS} 天没有派出去的活"})
        col_y = [y + 80 + SPACE] * 2
    y = max(col_y)
    rows = [f"- **{h['name']}**（{h['device']}）：{h['doing']}" for h in hosts] or ["- 读不到各台的 Host"]
    rows += [f"- {n}" for n in notes]
    hh = LABEL + 28 * len(rows) + PAD + 10
    nodes += [{"id": "hosts", "type": "group", "x": 0, "y": y, "width": W, "height": hh, "label": f"外环 · 各台的 Host（{len(hosts)} 台）"},
              {"id": "hosts-text", "type": "text", "x": PAD, "y": y + LABEL, "width": W - 2 * PAD, "height": hh - LABEL - PAD // 2, "text": "\n".join(rows)}]
    return {"rapp": {"v": 1, "kind": "source"}, "nodes": nodes, "edges": []}


# ---- 跑一次 -----------------------------------------------------------------------------------------------------------

def local_terms():
    ls = live.rapp_json("term", "ls")
    if not ls or not ls.get("ok"):
        raise Stop("读不到这台的终端")
    return ls.get("device") or "", {t["id"]: t for t in ls.get("terms", []) if t.get("id")}


def host_dir(terms, dev):
    for t in terms.values():
        if t.get("host_agent") and os.path.isfile(os.path.join(t.get("cwd", ""), "RECORD.md")):
            return t["cwd"]
    return os.path.expanduser(f"~/rapp/agent/{dev}")


def other_hosts():
    """各台的 Host 和它在干什么：canvas-live-sessions.py 的 sessions()。读不到不算出错，写一句。"""
    try:
        found, locked, away = live.sessions()
    except Exception as e:  # noqa: BLE001
        return [], [f"读不到各台的会话：{e or type(e).__name__}"]
    hosts = [{"name": s["name"], "device": s["device"] + ("，本机" if s["local"] else ""), "doing": cut(live.doing(s), 60)} for s in found if s["host"]]
    miss = [f'{"、".join(locked)}（要先登录）'] * bool(locked) + [f'{"、".join(away)}（不在线）'] * bool(away)
    return sorted(hosts, key=lambda h: ("本机" not in h["device"], h["device"], h["name"])), ["读不到：" + "；".join(miss)] * bool(miss)


def push_all(lines, scope):
    """一次推完。不带 RAPP_TERM：带着它，本机服务会给没有 ref.session 的记录记上推它的终端，画布就把卡片当成那个终端的。"""
    env = {k: v for k, v in os.environ.items() if k != "RAPP_TERM"}
    try:
        p = subprocess.run(["rapp", "gather", "add", "--stdin", "--scope", scope, "--json"], input=lines, env=env,
                           capture_output=True, text=True, timeout=30)
        return p.returncode, p.stdout
    except Exception as e:  # noqa: BLE001
        return 1, str(e)


def kept(scope):
    """这个项目里还在的 bpml、bpml-task 记录（所有 Host 推的）。"""
    code, out = live.run(["rapp", "gather", "ls", "--scope", scope, "--kind", KIND, "--kind", TASK_KIND, "--key", "bpml", "--json"], timeout=20)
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
    return {i: r for i, r in last.items() if not r.get("gone")}


def owned(r, dev):
    """这台推的（key 带这台的设备号），或者旧版推的（key 里没有设备号：bpml:<活>:<哪张>）。只收回这些。"""
    key = str(r.get("key", ""))
    return key.startswith((f"bpml:{dev}:", f"bpml-task:{dev}:")) or (r.get("kind") == KIND and key.startswith("bpml:") and key.count(":") == 2)


def ctx_projects():
    """rapp ctx ls --all：项目名 → 本机目录（没有入口表的项目也有目录）。读不到就是空的。"""
    got = live.rapp_json("ctx", "ls", "--all") or {}
    return {p["project"]["name"]: p.get("dir") or "" for p in got.get("projects") or []
            if isinstance(p, dict) and isinstance(p.get("project"), dict) and p["project"].get("name")}


def plan_of(want, repo, canvas, known, home):
    """要画的：[(项目, 仓库目录, 画布文件)]。"""
    if not want and (repo or canvas):
        want = [home]
    if want:
        if len(want) > 1 and (repo or canvas):
            raise Stop("--repo、--canvas 只能和一个 --project 一起用")
        out = []
        for p in want:
            d = repo or known.get(p) or (REPO if p == HOME else "")
            if not d and not canvas:
                raise Stop(f"不知道项目 {p} 的仓库在哪：加 --repo，或者先在中心服务登记（rapp ctx here {p} <目录>）")
            out.append((p, d, canvas or os.path.join(d, "canvas", "bpml.canvas")))
        return out
    picked = [(p, d, os.path.join(d, "canvas", "bpml.canvas")) for p, d in sorted(known.items()) if d and os.path.isfile(os.path.join(d, TEMPLATE))]
    return picked or [(HOME, REPO, os.path.join(REPO, "canvas", "bpml.canvas"))]


def scoped(rid, project):
    """bpml-<设备号>-… → bpml-<项目>-<设备号>-…（bpml-task- 同样）。"""
    pre = "bpml-task-" if rid.startswith("bpml-task-") else "bpml-"
    return f"{pre}{dev_key(project)}-{rid[len(pre):]}"


def draw(project, path, dry, mine_all, dev, home, hosts, notes0, now, host_name):
    """一个项目：推这台的记录、收回不要的、写画布。出错什么都不动。"""
    since = now - DAYS * 86400
    if not os.path.isdir(os.path.dirname(path) or "."):
        raise Stop(f"没有画布目录：{os.path.dirname(path)}")
    alive = kept(project)
    mine = [t for t in mine_all if project in t["projects"] or (not t["projects"] and project == home)]
    every = mine + theirs(alive, dev, since)
    # 在做的先放（开始得早的在前），再放等东家、没过的，再放别的（新的在前）；最多 8 件。
    every.sort(key=lambda t: (0 if t["running"] else 1 if t["rank"] else 2, t["started"] if t["running"] else -t["activity"], t["slug"], t["dev"]))
    shown = every[:MOST]
    total = sum(t["running"] for t in every)
    # 最该看：等东家的，没过或被拦的，在做最久的。
    pick = sorted([t for t in every if t["rank"]], key=lambda t: (-t["rank"], t["started"], t["slug"]))[:3]
    notes = list(notes0)
    if len(every) > MOST:
        notes.append(f"最近 {DAYS} 天还有 {len(every) - MOST} 件没放：" + "、".join(t["slug"] if t["mine"] else f"{t['host']}/{t['slug']}" for t in every[MOST:]))
    # 记录的 id 在中心服务里是全局的：同一件活归两个项目时，id 一样就会被后推的那个项目挪走，所以 id 带上项目名。
    recs = [{**r, "id": scoped(r["id"], project)} for t in shown if t["mine"] for r in t["cards"] + t["links"] + [summary(t, host_name)]]
    text = json.dumps(layout(shown, pick, total, hosts, notes), ensure_ascii=False, indent=1) + "\n"
    old = {i: r for i, r in alive.items() if owned(r, dev)}
    ids = {r["id"] for r in recs}
    push = [r for r in recs if any(r.get(k) != old.get(r["id"], {}).get(k) for k in SAME)]
    gone = [{**{k: r[k] for k in ("v", "type", "id", *SAME) if k in r}, "at": now, "gone": True} for i, r in old.items() if i not in ids]
    was = live.read(path)
    if not dry:
        if push or gone:
            lines = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in push + gone)
            code, out = push_all(lines, project)
            if code != 0:
                raise Stop("记录没推上：" + " ".join(out.split())[:200])
        if text != was:
            live.write(path, text)
    return {"project": project, "file": path, "top": top_line(shown, pick, total)[0],
            "tasks": [{"task": t["slug"], "dev": t["dev"], "frame": frame_label(t, i),
                       "cards": [f"{r['fields']['lane']}/{r['fields']['col']} {r['title']} | {r['state']} | {r.get('text', '').split(chr(10))[-1]}" for r in t["cards"]]}
                      for i, t in enumerate(shown, 1)],
            "hosts": hosts, "notes": notes, "push": len(push), "gone": [g["id"] for g in gone],
            "canvas": "变了" if text != was else "没变"}


def refresh(want, repo, canvas, dry, host, at, home):
    now = at or int(time.time())
    raw, terms = local_terms()
    dev = dev_key(raw)
    host = host or host_dir(terms, raw)
    if not os.path.isdir(os.path.join(host, "crew")):
        raise Stop(f"Host 目录里没有 crew/：{host}")
    host_name = next((t.get("name", "") for t in terms.values() if t.get("host_agent") and t.get("cwd") == host), "") or dev
    known = ctx_projects()
    plan = plan_of(want, repo, canvas, known, home)
    dirs = {p: [d] for p, d in known.items()}
    for p, d, _ in plan:
        dirs.setdefault(p, []).append(d)
    rec = record(host, now)
    open_asks = asks(host)
    since = now - DAYS * 86400
    mine_all = []
    for p in sorted(glob.glob(os.path.join(glob.escape(host), "crew", "*-task.md"))):
        slug = os.path.basename(p)[: -len("-task.md")]
        t = task(host, slug, rec.get(slug, {}), terms, raw, open_asks, now)
        if t["activity"] >= since:
            t["projects"] = projects_of(t, dirs)
            t["host"] = host_name
            mine_all.append(t)
    hosts, notes = other_hosts()
    done, bad = [], []
    for project, _, path in plan:
        try:
            done.append(draw(project, path, dry, mine_all, dev, home, hosts, notes, now, host_name))
        except Stop as e:
            bad.append(f"画布 bpml（{project}）没刷新：{e}")
    if done:
        out = {"at": now, "host": host, "dev": dev, **done[0]} if len(done) == 1 and len(plan) == 1 else {"at": now, "host": host, "dev": dev, "projects": done}
        print(json.dumps(out, ensure_ascii=False, indent=1))
    for b in bad:
        print(b, file=sys.stderr)
    return 1 if bad else 0


def main(argv):
    def opt(name, default):
        return argv[argv.index(name) + 1] if name in argv else default

    want = [argv[i + 1] for i, a in enumerate(argv[:-1]) if a == "--project"]
    lock = open(LOCK, "w")  # noqa: SIM115
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        print("上一次还没跑完，这次不跑", file=sys.stderr)
        return 0
    try:
        return refresh(want, opt("--repo", ""), opt("--canvas", ""), "--dry-run" in argv, opt("--host-dir", opt("--host", "")),
                       int(opt("--now", 0)), opt("--home", HOME))
    except Exception as e:  # noqa: BLE001
        print(f"画布 bpml 没刷新：{e or type(e).__name__}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
