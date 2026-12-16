#!/usr/bin/env python3
"""画布「在干活」：只放此刻在干活、等确认的会话，按大模块分泳道；停着等下一句的放右边「在等」，做完的不放。

用法：scripts/canvas-live-sessions.sh [--dry-run] [--canvas 画布文件]
- 会话来自这台和在线设备的 rapp term ls。每个会话推一条记录：kind「会话位置」，key「live:<泳道>:<设备>/<终端>」，
  layer personal，--session 指向那个会话，所以画布页把它画成会话卡片，点一下进那个终端（画布规格 §10.1）。
- 上一次推过、这一次不在了（或换了泳道）的，推同一个 id、带 gone 的一条，卡片消失。
- 画布文件整张重排：有会话的泳道才占一行，没有的收成底下一行字。没变就不写文件。
"""
import json, os, re, subprocess, sys, time

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# 会话多半开在主 checkout 里，worktree 也都在它下面；这个脚本自己可能在某个 worktree 里跑。
MAIN = REPO.split("/.worktrees/")[0]
SCOPE, KIND = "rapp", "会话位置"
AI = {"claude", "agy", "opencode", "codex", "gemini", "grok", "cursor-agent", "aider"}
# 泳道：键、名字、代码目录（最长的那个算）、屏幕和标题里的词。
LANES = [
    ("gui", "总览与界面", ["gui/"], r"总览|卡片|主题色|手机界面|平板"),
    ("term", "终端", ["gui/lib/term/", "rust/term/", "rust/service/src/term_cmd", "rust/cli/src/term"], r"终端|Ghostty"),
    ("service", "本机服务与文件", ["rust/service/", "rust/hub", "rust/svc-", "rust/rapp-", "services/", "rust/cli/src/res"], r"中心服务|本机服务|取文件"),
    ("stream", "串流与远程", ["Sources/", "rust/host-", "rust/relay/", "rust/client-gtk/"], r"串流|被控端|中转|远程桌面"),
    ("host", "Host 与命令行", ["rust/service/src/host", "rust/patrol/", "rust/cli/"], r"巡检|Host 组件|rapp host"),
    ("canvas", "画布", ["canvas/", "rust/canvas/", "rust/cli/src/canvas", "gui/lib/canvas/", "gui/pages/src/canvas/", "gui/pages/static/canvas", "scripts/canvas-"], r"画布|\.canvas\b"),
    ("release", "发版与官网", ["website/", "rust/update/", "scripts/package-", "scripts/build-", ".claude/skills/rapp-release/"], r"门禁|发版|官网|TestFlight"),
    ("other", "别的项目", [], None),
    ("unknown", "判断不出", [], None),
]
NAME = {k: n for k, n, _, _ in LANES}
CARD_W, GAP, PAD, ROW_H, SPACE, WAIT_W, MIN_CARDS = 200, 12, 20, 116, 12, 320, 3


def run(args, cwd=None):
    try:
        p = subprocess.run(args, cwd=cwd, capture_output=True, text=True, timeout=60)
        return p.returncode, p.stdout
    except Exception as e:  # noqa: BLE001
        return 1, str(e)


def rapp_json(*args):
    try:
        return json.loads(run(["rapp", *args, "--json"])[1])
    except Exception:  # noqa: BLE001
        return None


def sessions():
    """在干活、等确认、在等的 AI 会话，加上开它的那个终端的目录（找任务单用）。"""
    out, cwd_of = [], {}
    devs = [(d["id"], bool(d.get("local"))) for d in (rapp_json("load") or {}).get("devices", [])] or [("", True)]
    for dev, local in devs:
        ls = rapp_json("term", "ls") if local else rapp_json("term", "ls", dev)
        if not ls or not ls.get("ok"):
            print(f"读不到设备 {dev} 的终端，跳过", file=sys.stderr)
            continue
        dev = ls.get("device") or dev
        for t in ls.get("terms", []):
            if local:
                cwd_of[t["id"]] = t.get("cwd", "")
            ps = t.get("ps") or {}
            state = ps.get("state") or (t.get("st") or {}).get("state")
            prog = (t.get("ai") or {}).get("prog") or t.get("fg") or ""
            if state not in ("working", "blocked", "idle") or (prog not in AI and not ps.get("app")):
                continue
            out.append({"dev": dev, "local": local, "id": t["id"], "name": t.get("name", ""), "cwd": t.get("cwd", ""),
                        "state": state, "since": ps.get("since") or 0, "msg": ps.get("msg", ""), "note": t.get("note", ""),
                        "kids": [c.get("title", "") for c in ps.get("children", [])],
                        "host": bool(t.get("host_agent")), "by": (t.get("by") or {}).get("term", "")})
    for s in out:
        sheet = os.path.join(cwd_of.get(s["by"], ""), "crew", f'{s["name"]}-task.md') if s["by"] else ""
        s["sheet"] = sheet if sheet and os.path.isfile(sheet) else ""
    return out


def screen(s):
    return run(["rapp", "term", "read", s["id"] if s["local"] else f'{s["dev"]}/{s["id"]}', "--lines", "60"])[1]


def fixes():
    """tasks/small-fixes.md 里的编号和标题。"""
    path = os.path.join(REPO, "tasks", "small-fixes.md")
    text = open(path, encoding="utf-8").read() if os.path.isfile(path) else ""
    return {m.group(1): m.group(2).strip() for m in re.finditer(r"^- \[.\] (SF-\d{6}-\d+) \| [^|]* \| ([^|]*)", text, re.M)}


def task_of(s, text, known):
    """属于哪个任务：任务单标题，或小修编号和标题，或终端备注，或 Host 自己，或目录名。"""
    if s["host"]:
        return "Host：巡检、派活"
    if s["sheet"]:
        head = next((l for l in open(s["sheet"], encoding="utf-8") if l.strip()), "")
        return re.sub(r"^#+\s*", "", head).strip()
    m = re.search(r"SF-\d{6}-\d+", s["name"] + "\n" + s["note"], re.I) or re.search(r"SF-\d{6}-\d+", text)
    if m:
        return (m.group(0).upper() + " " + known.get(m.group(0).upper(), "")).strip()
    return s["note"] or f'{os.path.basename(s["cwd"].rstrip("/")) or "家目录"} 里的会话'


def lane_by_path(path):
    path = re.sub(r"^\./", "", path.strip())
    hits = [(len(d), k) for k, _, dirs, _ in LANES for d in dirs if path.startswith(d)]
    return max(hits)[1] if hits else None


def judge(s, text, task):
    """(泳道键, 依据)。线索打分，不到 3 分或两处一样多就是「判断不出」。"""
    if s["host"] or re.search(r"/rapp/agent/[^/]+/?$", s["cwd"]):
        return "host", "Host 自己的会话"
    if not re.search(r"[/\\]git[/\\]rapp([/\\]|$)", s["cwd"]):
        return "other", f'目录 {s["cwd"]} 不在 rapp 仓库里'
    score, why = {}, {}

    def add(k, n, said):
        score[k] = score.get(k, 0) + n
        why.setdefault(k, []).append(said)

    for k, _, _, pat in LANES:
        if pat and s["sheet"] and re.search(pat, task):
            add(k, 5, "任务单标题提到")
        n = len(re.findall(pat, text)) if pat else 0
        if n:
            add(k, min(n, 3), f"屏幕上说到 {n} 处")
    trees = set(re.findall(r"\.worktrees/([A-Za-z0-9._-]+)", s["cwd"] + "\n" + text)) if s["local"] else set()
    for tree in sorted(trees):
        wt = os.path.join(MAIN, ".worktrees", tree)
        if not os.path.isdir(wt):
            continue
        files = set()
        for args in (["git", "diff", "--name-only", "main...HEAD"], ["git", "diff", "--name-only", "HEAD"]):
            code, out = run(args, cwd=wt)
            files |= set(out.splitlines()) if code == 0 else set()
        n = {}
        for k in filter(None, map(lane_by_path, files)):
            n[k] = n.get(k, 0) + 1
        for k, c in n.items():
            add(k, 2 * min(c, 4), f"worktree {tree} 改了 {c} 个文件")
    n = {}
    for p in re.findall(r"(?:gui|rust|services|Sources|scripts|website|canvas)/[A-Za-z0-9_./-]+", text):
        k = lane_by_path(p)
        if k:
            n[k] = n.get(k, 0) + 1
    for k, c in n.items():
        add(k, min(c, 4), f"屏幕上有 {c} 处它的路径")
    top = sorted(score.items(), key=lambda kv: -kv[1])
    if not top or top[0][1] < 3 or (len(top) > 1 and top[0][1] == top[1][1]):
        return "unknown", "线索不够，或两处一样多"
    return top[0][0], "；".join(why[top[0][0]])


def doing(s):
    said = next((t.strip().split("\n")[0] for t in [s["msg"], *s["kids"]] if (t or "").strip()), "")
    return said[:80] or {"working": "在干活", "blocked": "在等人点头", "idle": "停着，等下一句"}[s["state"]]


def frame(key, label, x, y, w, h, template, color=None):
    n = {"id": f"live-{key}", "type": "group", "x": x, "y": y, "width": w, "height": h, "label": label}
    if color:
        n["color"] = color
    n["rapp"] = {"v": 1, "role": "frame", "template": f"templates/{template}.yaml",
                 "source": {"gather": {"layers": ["personal"], "kind": [KIND], "key": f"live:{key}:"}},
                 "rules": "由 scripts/canvas-live-sessions.sh 推：每个会话一条「会话位置」，带 --session；不在干活了推 gone。"}
    return n


def layout(count):
    """整张画布。count: {泳道键: 会话数}，「在等」的键是 wait。"""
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
    quiet = "、".join(n for k, n, *_ in LANES if not count.get(k) and k != "unknown")
    if quiet:
        nodes.append({"id": "quiet", "type": "text", "x": 0, "y": y, "width": w, "height": 48, "text": f"现在没人在做：{quiet}"})
        y += 48 + SPACE
    if count.get("wait"):
        # LABEL 40、卡片 56 高、间隔 12、底边 20
        h = max(y - SPACE, 40 + 68 * min(count["wait"], 6) - 12 + 20)
        nodes.append(frame("wait", "在等", w + SPACE, 0, WAIT_W, h, "live-waiting"))
    return {"rapp": {"v": 1, "kind": "source"}, "nodes": nodes, "edges": []}


def main(argv):
    path = argv[argv.index("--canvas") + 1] if "--canvas" in argv else os.path.join(REPO, "canvas", "在干活.canvas")
    now, known, recs, count, rows = int(time.time()), fixes(), [], {}, []
    for s in sessions():
        text = "\n".join([s["msg"], *s["kids"], screen(s)])
        task = task_of(s, text, known)
        lane, why = judge(s, text, task)
        key = "wait" if s["state"] == "idle" else lane
        sess = f'{s["dev"]}/{s["id"]}'
        count[key] = count.get(key, 0) + 1
        recs.append((sess, {
            "v": 1, "id": "live-" + re.sub(r"[^A-Za-z0-9]+", "-", f"{sess}-{key}"), "at": s["since"] or now, "layer": "personal",
            "kind": KIND, "title": task[:80], "key": f"live:{key}:{sess}", "state": s["state"],
            "text": f'{doing(s)} · {NAME[lane]}（{why}）'[:500], "fields": {"lane": lane, "session": sess, "name": s["name"]}}))
        rows.append({"session": sess, "name": s["name"], "state": s["state"], "lane": NAME[lane], "task": task, "doing": doing(s), "why": why})
    ids, gone = {r["id"] for _, r in recs}, []
    for line in run(["rapp", "gather", "ls", "--scope", SCOPE, "--kind", KIND, "--key", "live:", "--json"])[1].splitlines():
        try:
            r = json.loads(line)
        except ValueError:
            continue
        if r.get("id") and r["id"] not in ids and not r.get("gone"):
            g = {k: r[k] for k in ("v", "id", "layer", "kind", "title", "key", "state", "text", "fields") if k in r}
            gone.append(((r.get("ref") or {}).get("session") or "", {**g, "at": now, "gone": True}))
    failed = 0
    if "--dry-run" not in argv:
        for sess, rec in recs + gone:
            args = ["rapp", "gather", "add", "--stdin", "--scope", SCOPE, "--json"] + (["--session", sess] if sess else [])
            p = subprocess.run(args, input=json.dumps(rec, ensure_ascii=False) + "\n", capture_output=True, text=True)
            if p.returncode != 0:
                failed = 1
                print(f'没记上 {rec["id"]}：{p.stdout.strip()} {p.stderr.strip()}', file=sys.stderr)
        new = json.dumps(layout(count), ensure_ascii=False, indent=1) + "\n"
        old = open(path, encoding="utf-8").read() if os.path.isfile(path) else ""
        if new != old:
            with open(path, "w", encoding="utf-8") as f:
                f.write(new)
        print("画布改了" if new != old else "画布的泳道没变")
    print(json.dumps({"at": now, "sessions": rows, "gone": [g["id"] for _, g in gone]}, ensure_ascii=False, indent=1))
    return failed


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
